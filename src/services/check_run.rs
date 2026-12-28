//! El comando de una verificación, corrido sin terminal ni entrada: con el entorno del shell de la
//! persona, en su propio grupo, y con el final de lo que escribe a la vista mientras corre.

use std::fs::File;
use std::io::{self, Read};
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::ExitStatus;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::Context;

use crate::services::guard;
use crate::services::tools::{Group, MARK, Tools, after_mark, kill_group};

/// Cuánto puede tardar un comando.
pub const LIMIT: Duration = Duration::from_secs(10 * 60);
/// Cuánto se conserva de la salida: su final.
pub const KEPT: usize = 256 * 1024;
/// Cada cuánto se mira si terminó, se pidió detenerlo o se acabó el tiempo.
const STEP: Duration = Duration::from_millis(20);
/// Cortado el grupo, cuánto se espera lo que quedó por leer. Un proceso que se fue a otro grupo
/// puede tener la salida abierta para siempre.
const QUIET_AFTER: Duration = Duration::from_millis(100);
const DRAIN: Duration = Duration::from_secs(1);
/// Cuánto se conserva de lo que dice el shell, por si no llega a correr el comando.
const SHELL_SAID: usize = 4096;

/// Cómo terminó.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    /// Con este código: 0 es que pasó.
    Exited(i32),
    /// Lo cerró esta señal.
    Signaled(i32),
    TimedOut,
    /// Se detuvo por pedido: no es un fallo.
    Stopped,
    /// El comando no llegó a correr. Trae lo que dijo el sistema o el shell.
    NotStarted(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finished {
    pub end: End,
    pub took: Duration,
}

/// Lo que escribió, sin secuencias de escape.
#[derive(Debug)]
pub struct Log {
    pub text: String,
    /// Falta el comienzo.
    pub cut: bool,
}

#[derive(Default)]
struct Shared {
    tail: Mutex<Tail>,
    stop: AtomicBool,
    /// El grupo del comando, mientras su número siga siendo suyo.
    group: Mutex<Option<u32>>,
    finished: OnceLock<Finished>,
}

/// Un comando corriendo o ya terminado. Al soltarlo se detiene.
pub struct CheckRun {
    /// Distinto en cada corrida de la app.
    serial: u64,
    started: Instant,
    shared: Arc<Shared>,
}

impl CheckRun {
    /// Corre `command` con `/bin/sh` en `cwd`, en otro hilo, por no más de `limit`.
    pub fn start(ctx: &Context, tools: &Tools, cwd: &Path, command: &str, limit: Duration) -> Self {
        static SERIAL: AtomicU64 = AtomicU64::new(0);
        let shared = Arc::new(Shared::default());
        let started = Instant::now();
        {
            let (ctx, tools, shared) = (ctx.clone(), tools.clone(), shared.clone());
            let (cwd, command) = (cwd.to_owned(), command.to_owned());
            thread::spawn(move || {
                let end = run(&ctx, &tools, &cwd, &command, started + limit, &shared);
                let took = started.elapsed();
                let _ = shared.finished.set(Finished { end, took });
                ctx.request_repaint();
            });
        }
        Self {
            serial: SERIAL.fetch_add(1, Ordering::Relaxed),
            started,
            shared,
        }
    }

    /// Cuánto lleva desde que partió.
    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }

    /// Cambia cuando cambia la salida, o si es otra corrida: así no se copia en cada cuadro.
    pub fn revision(&self) -> (u64, u64) {
        (self.serial, self.shared.tail.lock().unwrap().received)
    }

    pub fn log(&self) -> Log {
        self.shared.tail.lock().unwrap().log()
    }

    /// Cómo terminó, cuando ya no queda nada corriendo.
    pub fn finished(&self) -> Option<&Finished> {
        self.shared.finished.get()
    }

    /// Pide detenerlo, sin esperar.
    pub fn stop(&self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for CheckRun {
    /// No espera, para no detener la ventana. El grupo se corta aquí mismo, porque al cerrar la
    /// app el hilo puede no alcanzar; lo demás lo hace el hilo.
    fn drop(&mut self) {
        self.stop();
        if let Some(group) = *self.shared.group.lock().unwrap() {
            kill_group(group);
        }
    }
}

fn run(
    ctx: &Context,
    tools: &Tools,
    cwd: &Path,
    command: &str,
    deadline: Instant,
    shared: &Shared,
) -> End {
    let (mut group, mut pipes) = match start(tools, cwd, command) {
        Ok(started) => started,
        Err(err) => return End::NotStarted(err.to_string()),
    };
    *shared.group.lock().unwrap() = Some(group.0.id());
    let mut output = Output::default();
    let interrupted = loop {
        if pipes.read(STEP, &mut output, shared) {
            ctx.request_repaint();
        }
        if group.has_ended() {
            break None;
        } else if shared.stop.load(Ordering::Relaxed) {
            break Some(End::Stopped);
        } else if Instant::now() >= deadline {
            break Some(End::TimedOut);
        }
    };
    // Terminado o no, lo que haya dejado corriendo se corta con él.
    group.kill();
    let drained = Instant::now() + DRAIN;
    while pipes.is_open() && Instant::now() < drained {
        if !pipes.read(QUIET_AFTER, &mut output, shared) {
            break;
        }
    }
    // Recogido, su número puede pasar a ser de otro.
    *shared.group.lock().unwrap() = None;
    let status = group.0.wait();
    match (interrupted, status) {
        (Some(end), _) => end,
        (None, Ok(status)) if output.started => ended(status),
        (None, Ok(_)) => {
            let said = String::from_utf8_lossy(&output.errors);
            End::NotStarted(said.trim().to_owned())
        }
        (None, Err(err)) => End::NotStarted(err.to_string()),
    }
}

fn ended(status: ExitStatus) -> End {
    match status.code() {
        Some(code) => End::Exited(code),
        None => End::Signaled(status.signal().unwrap_or_default()),
    }
}

/// El shell de la persona, que marca dónde empieza el comando y junta sus dos salidas en una.
fn start(tools: &Tools, cwd: &Path, command: &str) -> io::Result<(Group, Pipes)> {
    let cwd = cwd.canonicalize()?;
    let Some(cwd) = cwd.to_str() else {
        return Err(io::Error::from(io::ErrorKind::InvalidFilename));
    };
    let script = format!("printf '%s\\n' {MARK}; exec \"$@\" 2>&1");
    // El perfil de la persona puede cambiar de carpeta: se vuelve después de cargarlo.
    let enter = "cd \"$1\" && exec /bin/sh -c \"$2\"";
    let argv = ["/bin/sh", "-c", enter, "sh", cwd, command];
    // Como una terminal, el shell parte en la carpeta: hay perfiles que eligen ahí las versiones.
    let mut group = tools.start_watched(&script, &argv, |shell| {
        shell.current_dir(cwd);
        guard::unhook(shell);
    })?;
    let out = group.0.stdout.take().map(OwnedFd::from);
    let err = group.0.stderr.take().map(OwnedFd::from);
    let pipes = Pipes([out.map(File::from), err.map(File::from)]);
    Ok((group, pipes))
}

/// Lo leído del shell: antes de la marca, lo que dice al abrirse.
#[derive(Default)]
struct Output {
    started: bool,
    before: Vec<u8>,
    errors: Vec<u8>,
}

impl Output {
    fn out(&mut self, bytes: &[u8], shared: &Shared) {
        if self.started {
            shared.tail.lock().unwrap().push(bytes);
            return;
        }
        self.before.extend_from_slice(bytes);
        if let Some(at) = after_mark(&self.before) {
            self.started = true;
            shared.tail.lock().unwrap().push(&self.before[at..]);
            self.before = Vec::new();
        } else {
            // Basta con lo que podría ser el comienzo de la marca.
            keep_end(&mut self.before, MARK.len() + 1);
        }
    }

    fn error(&mut self, bytes: &[u8]) {
        self.errors.extend_from_slice(bytes);
        keep_end(&mut self.errors, SHELL_SAID);
    }
}

fn keep_end(bytes: &mut Vec<u8>, length: usize) {
    let extra = bytes.len().saturating_sub(length);
    bytes.drain(..extra);
}

/// La salida y los errores del shell, mientras estén abiertos.
struct Pipes([Option<File>; 2]);

impl Pipes {
    fn is_open(&self) -> bool {
        self.0.iter().any(Option::is_some)
    }

    /// Espera hasta `wait` y lee lo que haya. Dice si llegó algo.
    fn read(&mut self, wait: Duration, output: &mut Output, shared: &Shared) -> bool {
        let mut polled = self.0.each_ref().map(|pipe| libc::pollfd {
            // Uno negativo no se mira.
            fd: pipe.as_ref().map_or(-1, AsRawFd::as_raw_fd),
            events: libc::POLLIN,
            revents: 0,
        });
        let wait = i32::try_from(wait.as_millis()).unwrap_or(i32::MAX);
        // SAFETY: `polled` tiene las dos entradas que se dicen.
        if unsafe { libc::poll(polled.as_mut_ptr(), 2, wait) } <= 0 {
            return false;
        }
        let mut buffer = [0; 64 * 1024];
        let mut arrived = false;
        for (index, (pipe, polled)) in self.0.iter_mut().zip(polled).enumerate() {
            if polled.revents == 0 {
                continue;
            }
            let Some(open) = pipe else { continue };
            match open.read(&mut buffer) {
                Ok(length @ 1..) => {
                    let bytes = &buffer[..length];
                    if index == 0 {
                        output.out(bytes, shared);
                    } else {
                        output.error(bytes);
                    }
                    arrived = true;
                }
                Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
                _ => *pipe = None,
            }
        }
        arrived
    }
}

/// Dónde va una secuencia de escape, que puede llegar partida.
#[derive(Clone, Copy, Default)]
enum Escape {
    #[default]
    Outside,
    Started,
    /// Con bytes intermedios: falta el último.
    Intermediate,
    /// `ESC [`: parámetros hasta una letra.
    Control,
    /// Un texto para la terminal, como el título de la ventana.
    Text,
    /// `ESC` dentro del texto: con `\` lo termina.
    TextEnd,
}

/// El final de la salida, ya limpio.
#[derive(Default)]
struct Tail {
    bytes: Vec<u8>,
    dropped: bool,
    /// Cuántos bytes han llegado.
    received: u64,
    escape: Escape,
    /// Llegó un retorno: si no sigue un salto de línea, lo siguiente reemplaza la línea.
    returned: bool,
}

impl Tail {
    fn push(&mut self, bytes: &[u8]) {
        self.received += bytes.len() as u64;
        for &byte in bytes {
            self.byte(byte);
        }
        if self.bytes.len() > 2 * KEPT {
            keep_end(&mut self.bytes, KEPT);
            self.dropped = true;
        }
    }

    fn byte(&mut self, byte: u8) {
        const ESC: u8 = 0x1b;
        const BELL: u8 = 0x07;
        self.escape = match (self.escape, byte) {
            (Escape::Outside, ESC) => Escape::Started,
            (Escape::Outside, _) => return self.plain(byte),
            // Ninguna secuencia cruza una línea: una sin terminar no se come lo que sigue.
            (_, b'\n') => {
                self.plain(byte);
                Escape::Outside
            }
            (Escape::Text, BELL) => Escape::Outside,
            (Escape::Text, ESC) => Escape::TextEnd,
            (Escape::Text, _) => Escape::Text,
            (Escape::TextEnd, b'\\') => Escape::Outside,
            (_, ESC) => Escape::Started,
            (Escape::Started | Escape::TextEnd, b'[') => Escape::Control,
            (Escape::Started | Escape::TextEnd, b']' | b'P' | b'X' | b'^' | b'_') => Escape::Text,
            (Escape::Started | Escape::TextEnd | Escape::Intermediate, 0x20..=0x2f) => {
                Escape::Intermediate
            }
            (Escape::Started | Escape::TextEnd | Escape::Intermediate, _) => Escape::Outside,
            (Escape::Control, 0x20..=0x3f) => Escape::Control,
            (Escape::Control, _) => Escape::Outside,
        };
    }

    fn plain(&mut self, byte: u8) {
        match byte {
            b'\r' => self.returned = true,
            b'\n' => {
                self.returned = false;
                self.bytes.push(byte);
            }
            b'\t' | b' '.. if byte != 0x7f => {
                if std::mem::take(&mut self.returned) {
                    let line = self.bytes.iter().rposition(|&byte| byte == b'\n');
                    self.bytes.truncate(line.map_or(0, |end| end + 1));
                }
                self.bytes.push(byte);
            }
            _ => {}
        }
    }

    fn log(&self) -> Log {
        let mut start = self.bytes.len().saturating_sub(KEPT);
        let cut = self.dropped || start > 0;
        let continues = |byte: &u8| byte & 0xc0 == 0x80;
        if cut {
            start += self.bytes[start..]
                .iter()
                .take_while(|b| continues(b))
                .count();
        }
        let kept = &self.bytes[start..];
        // Un carácter a medio llegar todavía no se muestra.
        let last = kept.utf8_chunks().last().map(|chunk| chunk.invalid());
        let half =
            last.filter(|bytes| str::from_utf8(bytes).is_err_and(|err| err.error_len().is_none()));
        let end = kept.len() - half.map_or(0, <[u8]>::len);
        Log {
            text: String::from_utf8_lossy(&kept[..end]).into_owned(),
            cut,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lo que queda al recibir `text` partido en cualquier parte.
    fn cleaned(text: &[u8]) -> String {
        let whole = {
            let mut tail = Tail::default();
            tail.push(text);
            tail.log().text
        };
        for at in 0..text.len() {
            let mut tail = Tail::default();
            tail.push(&text[..at]);
            tail.log();
            tail.push(&text[at..]);
            assert_eq!(tail.log().text, whole, "partido en {at}");
        }
        whole
    }

    #[test]
    fn escape_sequences_are_removed_even_in_two_pieces() {
        let text = "\x1b[1;32mbien\x1b[0m \x1b[?25l\x1b]0;título\x07ñandú\x1b]8;;http://x\x1b\\ \
                    enlace\x1b]8;;\x1b\\ \x1b(B\x1b=fin\x07\n";
        assert_eq!(cleaned(text.as_bytes()), "bien ñandú enlace fin\n");
        assert_eq!(cleaned(b"\x1b]0;sin fin\nsigue\x1b[3\nmas"), "\nsigue\nmas");
    }

    #[test]
    fn a_return_rewrites_its_line() {
        assert_eq!(cleaned(b"a\r\n10%\r50%\r\x1b[2K100%\nb\r"), "a\n100%\nb");
    }

    #[test]
    fn a_character_split_in_two_is_never_shown_broken() {
        let mut tail = Tail::default();
        tail.push(&"año".as_bytes()[..2]);
        assert_eq!(tail.log().text, "a");
        tail.push(&"año".as_bytes()[2..]);
        assert_eq!(tail.log().text, "año");
        tail.push(b"\xff");
        assert_eq!(tail.log().text, "año\u{fffd}");
    }

    #[test]
    fn only_the_end_of_a_long_output_is_kept() {
        let mut tail = Tail::default();
        for _ in 0..KEPT {
            tail.push("ñandú\n".as_bytes());
        }
        tail.push(b"fin");
        assert!(tail.bytes.capacity() <= 5 * KEPT);
        let log = tail.log();
        assert!(log.cut && log.text.len() <= KEPT && log.text.ends_with("fin"));
        assert!(!log.text.starts_with('\u{fffd}'));
    }
}
