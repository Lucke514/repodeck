//! Un proceso en un PTY con su pantalla emulada por `alacritty_terminal`.

mod signals;

use std::borrow::Cow;
use std::collections::HashMap;
use std::io;
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex, OnceLock};

use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::event_loop::{EventLoop, EventLoopSender, Msg};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{self, Term};
use alacritty_terminal::tty::{self, Shell};
use alacritty_terminal::vte::ansi::Rgb;
use eframe::egui;

use signals::{Signal, Watched};

pub use signals::{Need, Report, State};

use crate::core::theme::Theme;

const INITIAL_SIZE: WindowSize = WindowSize {
    num_lines: 24,
    num_cols: 80,
    cell_width: 8,
    cell_height: 16,
};

/// Qué se ejecuta en la terminal.
#[derive(Clone, Debug)]
pub struct Command {
    program: String,
    args: Vec<String>,
    env: Vec<(String, String)>,
    /// El tema para el que el programa elige sus colores al partir. Sin uno, no le importa.
    drawn_for: Option<Theme>,
}

impl Command {
    /// Suma una variable de entorno.
    pub fn env(mut self, name: &str, value: &str) -> Self {
        self.env.push((name.to_owned(), value.to_owned()));
        self
    }

    /// Shell interactivo del usuario.
    pub fn shell() -> Self {
        Self {
            program: user_shell(),
            args: vec!["-l".into()],
            env: Vec::new(),
            drawn_for: None,
        }
    }

    /// Un programa con el entorno del shell del usuario. Una app abierta desde el Finder no
    /// hereda el PATH de la terminal, y ahí es donde suele estar `claude`.
    pub fn in_login_shell(argv: &[&str]) -> Self {
        Self::with_shell(&user_shell(), argv)
    }

    /// Lo mismo, con un shell determinado.
    pub fn with_shell(shell: &str, argv: &[&str]) -> Self {
        let (program, args) = login_shell(shell, "exec \"$@\"", argv);
        Self {
            program,
            args,
            env: Vec::new(),
            drawn_for: None,
        }
    }

    /// Para un programa que parte sabiendo si el fondo es claro u oscuro, y no lo vuelve a mirar.
    /// Si el tema cambia, su terminal lo compensa.
    pub fn drawn_for(mut self, theme: Theme) -> Self {
        self.drawn_for = Some(theme);
        self
    }

    /// Un programa tal cual, sin shell de por medio.
    pub fn direct(program: &str, args: &[&str]) -> Self {
        Self {
            program: program.to_owned(),
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
            env: Vec::new(),
            drawn_for: None,
        }
    }
}

/// Cómo correr `script` en el shell de la persona, con la configuración que carga al abrirse.
/// Los argumentos van como parámetros posicionales: el shell no los vuelve a interpretar.
pub fn login_shell(shell: &str, script: &str, argv: &[&str]) -> (String, Vec<String>) {
    let is_posix = matches!(shell.rsplit('/').next(), Some("zsh" | "bash" | "ksh"));
    let program = if is_posix { shell } else { "/bin/sh" };
    let args = ["-l", "-i", "-c", script, "repodeck"];
    let args = args.iter().chain(argv).map(|arg| (*arg).to_owned());
    (program.to_owned(), args.collect())
}

pub fn user_shell() -> String {
    std::env::var("SHELL")
        .ok()
        .filter(|shell| !shell.is_empty())
        .unwrap_or("/bin/sh".into())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Running,
    /// Terminó; el código falta si lo cerró una señal.
    Exited(Option<i32>),
}

/// Recibe los eventos del emulador, desde el hilo del PTY.
#[derive(Clone)]
pub(crate) struct Proxy {
    ctx: egui::Context,
    events: Sender<Event>,
    pty: Arc<OnceLock<EventLoopSender>>,
    size: Arc<Mutex<WindowSize>>,
}

impl Proxy {
    fn reply(&self, text: String) {
        if let Some(pty) = self.pty.get() {
            let _ = pty.send(Msg::Input(Cow::Owned(text.into_bytes())));
        }
    }
}

impl EventListener for Proxy {
    fn send_event(&self, event: Event) {
        match event {
            // Las respuestas al programa no esperan al próximo cuadro de la ventana.
            Event::PtyWrite(text) => self.reply(text),
            Event::ColorRequest(index, format) => {
                let color = crate::ui::terminal::palette(index);
                self.reply(format(Rgb {
                    r: color.r(),
                    g: color.g(),
                    b: color.b(),
                }));
            }
            Event::TextAreaSizeRequest(format) => {
                let size = *self.size.lock().unwrap();
                self.reply(format(size));
            }
            Event::Wakeup => self.ctx.request_repaint(),
            event => {
                let _ = self.events.send(event);
                self.ctx.request_repaint();
            }
        }
    }
}

struct Size {
    columns: usize,
    lines: usize,
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.lines
    }

    fn screen_lines(&self) -> usize {
        self.lines
    }

    fn columns(&self) -> usize {
        self.columns
    }
}

/// Se desconecta cuando el proceso terminó. Lo comparten todos los que lo detuvieron, para que
/// detenerlo de nuevo no lo dé por terminado antes.
type Ended = Arc<Mutex<Receiver<()>>>;

pub struct Terminal {
    pub(crate) term: Arc<FairMutex<Term<Proxy>>>,
    pub(crate) pty: EventLoopSender,
    events: Receiver<Event>,
    reports: Receiver<Option<Report>>,
    ended: Ended,
    pub(crate) size: Arc<Mutex<WindowSize>>,
    pub(crate) status: Status,
    title: Option<String>,
    report: Option<Report>,
    /// Texto que el programa pidió copiar (OSC 52), pendiente de pasar al portapapeles.
    pub(crate) clipboard: Option<String>,
    /// Fracción de línea acumulada al desplazar con trackpad.
    pub(crate) scroll: f32,
    /// Composición en curso del teclado (tildes muertas, IME).
    pub(crate) preedit: String,
    pub(crate) drawn_for: Option<Theme>,
}

impl Terminal {
    pub fn spawn(ctx: &egui::Context, command: Command, cwd: &Path) -> io::Result<Self> {
        let mut env = HashMap::from(
            [
                ("TERM", "xterm-256color"),
                ("COLORTERM", "truecolor"),
                ("TERM_PROGRAM", "repodeck"),
            ]
            .map(|(key, value)| (key.to_owned(), value.to_owned())),
        );
        env.extend(command.env);
        let options = tty::Options {
            shell: Some(Shell::new(command.program, command.args)),
            working_directory: Some(cwd.to_owned()),
            drain_on_exit: true,
            env,
        };
        let pty = tty::new(&options, INITIAL_SIZE, 0)?;

        let (sender, events) = channel();
        let size = Arc::new(Mutex::new(INITIAL_SIZE));
        let proxy = Proxy {
            ctx: ctx.clone(),
            events: sender,
            pty: Arc::default(),
            size: size.clone(),
        };
        let grid = Size {
            columns: INITIAL_SIZE.num_cols.into(),
            lines: INITIAL_SIZE.num_lines.into(),
        };
        let term = Term::new(term::Config::default(), &grid, proxy.clone());
        let term = Arc::new(FairMutex::new(term));

        let (report, reports) = channel();
        let (gone, ended) = channel();
        let answering = proxy.clone();
        let pty = Watched::new(pty, gone, move |signal| match signal {
            Signal::Query => answering.reply(signals::SUPPORTED.to_owned()),
            Signal::Report(new) => {
                let _ = report.send(new);
                answering.ctx.request_repaint();
            }
        })?;
        let event_loop = EventLoop::new(term.clone(), proxy.clone(), pty, true, false)?;
        let pty = event_loop.channel();
        let _ = proxy.pty.set(event_loop.channel());
        event_loop.spawn();

        Ok(Self {
            term,
            pty,
            events,
            reports,
            ended: Arc::new(Mutex::new(ended)),
            size,
            status: Status::Running,
            title: None,
            report: None,
            clipboard: None,
            scroll: 0.0,
            preedit: String::new(),
            drawn_for: command.drawn_for,
        })
    }

    /// Procesa lo que llegó del PTY desde la última vez. Entrega todos los títulos que puso el
    /// programa, en orden: `title` se queda solo con el último.
    pub fn poll(&mut self) -> Vec<String> {
        let mut titles = Vec::new();
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::Title(title) => {
                    titles.push(title.clone());
                    self.title = Some(title);
                }
                Event::ResetTitle => self.title = None,
                Event::ClipboardStore(_, text) => self.clipboard = Some(text),
                Event::ChildExit(status) => self.status = Status::Exited(status.code()),
                Event::Exit if self.is_running() => self.status = Status::Exited(None),
                _ => {}
            }
        }
        if let Some(report) = self.reports.try_iter().last() {
            self.report = report;
        }
        titles
    }

    /// El último estado que informó el programa, si entiende el protocolo y no lo borró.
    pub fn report(&self) -> Option<&Report> {
        self.report.as_ref()
    }

    /// Termina el proceso, como al cerrar cualquier terminal. Su última pantalla sigue a la vista.
    pub fn stop(&mut self) -> Stopping {
        let _ = self.pty.send(Msg::Shutdown);
        self.status = Status::Exited(Some(0));
        Stopping(self.ended.clone())
    }

    pub fn status(&self) -> Status {
        self.status
    }

    pub fn is_running(&self) -> bool {
        self.status == Status::Running
    }

    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    /// Texto de la pantalla, sin el historial.
    pub fn text(&self) -> String {
        let term = self.term.lock();
        let end = Point::new(term.bottommost_line(), term.last_column());
        term.bounds_to_string(Point::new(Line(0), Column(0)), end)
    }

    /// La pantalla sin lo que va en gris, como el texto de ejemplo de un campo vacío. El cursor
    /// dibujado sobre ese texto tampoco está.
    pub fn solid_text(&self) -> String {
        let term = self.term.lock();
        let lines = 0..=term.bottommost_line().0;
        let lines = lines.map(|line| {
            let row = &term.grid()[Line(line)];
            let is_gray = |column: usize| {
                column <= term.last_column().0 && row[Column(column)].flags.contains(Flags::DIM)
            };
            let cells = (0..=term.last_column().0).map(|column| {
                let cell = &row[Column(column)];
                let is_cursor = cell.flags.contains(Flags::INVERSE) && is_gray(column + 1);
                if is_gray(column) || is_cursor {
                    ' '
                } else {
                    cell.c
                }
            });
            cells.collect::<String>()
        });
        lines.collect::<Vec<_>>().join("\n")
    }

    /// Escribe en el proceso como si lo tecleara el usuario.
    pub fn send(&self, bytes: Vec<u8>) {
        {
            let mut term = self.term.lock();
            term.selection = None;
            term.scroll_display(Scroll::Bottom);
        }
        self.write(bytes);
    }

    pub(crate) fn write(&self, bytes: Vec<u8>) {
        if self.is_running() {
            let _ = self.pty.send(Msg::Input(Cow::Owned(bytes)));
        }
    }

    pub(crate) fn resize(&self, new: WindowSize) {
        {
            let mut size = self.size.lock().unwrap();
            if size.num_cols == new.num_cols && size.num_lines == new.num_lines {
                return;
            }
            *size = new;
        }
        self.term.lock().resize(Size {
            columns: new.num_cols.into(),
            lines: new.num_lines.into(),
        });
        if self.is_running() {
            let _ = self.pty.send(Msg::Resize(new));
        }
    }
}

/// Un proceso que se está cerrando.
pub struct Stopping(Ended);

impl Stopping {
    /// El proceso ya terminó y no va a escribir nada más.
    pub fn is_done(&self) -> bool {
        let ended = self.0.lock().unwrap();
        ended.try_recv() == Err(TryRecvError::Disconnected)
    }
}

impl Drop for Terminal {
    /// Al salir, el hilo del PTY le manda SIGHUP al proceso, como al cerrar cualquier terminal.
    fn drop(&mut self) {
        let _ = self.pty.send(Msg::Shutdown);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    use super::*;

    /// Corre un programa que escribe y termina enseguida, leyendo la pantalla sin parar, y
    /// devuelve cómo quedó.
    fn run_while_reading() -> (Status, String) {
        let command = Command::direct("/bin/sh", &["-c", "echo hola-final; exit 1"]);
        let mut terminal =
            Terminal::spawn(&egui::Context::default(), command, Path::new("/")).unwrap();
        let ended = terminal.ended.clone();
        let done = AtomicBool::new(false);
        let term = &terminal.term;
        std::thread::scope(|scope| {
            scope.spawn(|| {
                while !done.load(Ordering::Relaxed) {
                    let term = term.lock();
                    let end = Point::new(term.bottommost_line(), term.last_column());
                    term.bounds_to_string(Point::new(Line(0), Column(0)), end);
                }
            });
            // Se desconecta cuando el hilo del PTY ya no tiene nada más que entregar.
            let ended = ended.lock().unwrap().recv_timeout(Duration::from_secs(20));
            done.store(true, Ordering::Relaxed);
            assert_eq!(ended, Err(std::sync::mpsc::RecvTimeoutError::Disconnected));
        });
        terminal.poll();
        (terminal.status(), terminal.text())
    }

    #[test]
    fn keeps_the_last_output_of_a_program_that_ends_right_away() {
        const TIMES: usize = 300;
        let mut lost = 0;
        for _ in 0..TIMES {
            let (status, text) = run_while_reading();
            assert_eq!(status, Status::Exited(Some(1)));
            lost += usize::from(!text.contains("hola-final"));
        }
        assert_eq!(lost, 0, "se perdió {lost} de {TIMES} veces");
    }
}
