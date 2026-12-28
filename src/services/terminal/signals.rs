//! El estado que un programa le informa a su terminal, con el protocolo abierto OSC 7501.
//!
//! El emulador descarta los códigos que no conoce, así que se lee la salida del proceso antes de
//! entregársela. El programa pregunta primero si la terminal lo entiende.

use std::fs::File;
use std::io::{self, Read};
use std::sync::Arc;
use std::sync::mpsc::Sender;

use alacritty_terminal::event::{OnResize, WindowSize};
use alacritty_terminal::tty::{ChildEvent, EventedPty, EventedReadWrite, Pty};
use polling::{Event, PollMode, Poller};

/// Lo que pide el protocolo: un aviso más largo se descarta.
const MAX: usize = 4096;
const START: &[u8] = b"7501;";

/// La respuesta a la pregunta del programa: qué estados y qué motivos de espera se muestran.
pub const SUPPORTED: &str = "\x1b]7501;?:states=idle,working,done,blocked,error:\
                             kinds=permission,question,auth\x1b\\";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Idle,
    Working,
    Done,
    Blocked(Need),
    Error,
}

/// Qué espera de la persona.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    Permission,
    Question,
    SignIn,
    /// Confiar en la carpeta: se pide como un permiso, con su propio identificador.
    Trust,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub state: State,
    /// Qué hace o qué pide, en pocas palabras.
    pub message: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Signal {
    /// Pregunta si la terminal entiende el protocolo.
    Query,
    /// Informa un estado, o nada si borra el que había informado.
    Report(Option<Report>),
}

/// Reconoce los avisos aunque lleguen cortados en cualquier punto.
#[derive(Debug, Default)]
struct Scanner {
    phase: Phase,
    code: Vec<u8>,
}

#[derive(Debug, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Text,
    Escape,
    Code,
    /// Un ESC dentro del código: si sigue «\», terminó.
    CodeEscape,
}

impl Scanner {
    fn scan(&mut self, mut bytes: &[u8], mut on_signal: impl FnMut(Signal)) {
        while !bytes.is_empty() {
            if self.phase == Phase::Text {
                let Some(at) = bytes.iter().position(|byte| *byte == 0x1b) else {
                    return;
                };
                self.phase = Phase::Escape;
                bytes = &bytes[at + 1..];
                continue;
            }
            let byte = bytes[0];
            bytes = &bytes[1..];
            self.phase = match (&self.phase, byte) {
                (Phase::Escape, b']') => {
                    self.code.clear();
                    Phase::Code
                }
                (_, 0x1b) if self.phase != Phase::Code => Phase::Escape,
                (Phase::Code, 0x1b) => Phase::CodeEscape,
                (Phase::Code, 0x07) | (Phase::CodeEscape, b'\\') => {
                    if let Some(signal) = parse(&self.code) {
                        on_signal(signal);
                    }
                    Phase::Text
                }
                (Phase::Code, byte) if self.accepts(byte) => {
                    self.code.push(byte);
                    Phase::Code
                }
                _ => Phase::Text,
            };
        }
    }

    /// Deja de juntar apenas se sabe que el código es otro, o que no sirve.
    fn accepts(&self, byte: u8) -> bool {
        let at = self.code.len();
        at < MAX && byte >= 0x20 && START.get(at).is_none_or(|expected| *expected == byte)
    }
}

fn parse(code: &[u8]) -> Option<Signal> {
    let text = std::str::from_utf8(code.strip_prefix(START)?).ok()?;
    if text == "?" {
        return Some(Signal::Query);
    }
    let field = |name: &str| {
        text.split(':')
            .find_map(|part| part.strip_prefix(name)?.strip_prefix('='))
    };
    let state = match field("state")? {
        "idle" => State::Idle,
        "working" => State::Working,
        "done" => State::Done,
        "error" => State::Error,
        "clear" => return Some(Signal::Report(None)),
        "blocked" => State::Blocked(match field("kind") {
            Some("permission") if field("id") == Some("startup/trust") => Need::Trust,
            Some("permission") => Need::Permission,
            Some("question") => Need::Question,
            Some("auth") => Need::SignIn,
            _ => Need::Other,
        }),
        _ => return None,
    };
    let message = field("msg")
        .and_then(decode)
        .filter(|message| !message.trim().is_empty());
    Some(Signal::Report(Some(Report { state, message })))
}

/// Base64, sin exigir el relleno del final.
fn decode(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len() * 3 / 4);
    let (mut buffer, mut bits) = (0_u32, 0);
    for byte in text.trim_end_matches('=').bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        buffer = buffer << 6 | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((buffer >> bits) as u8);
        }
    }
    let text = String::from_utf8(bytes).ok()?;
    // Va a la pantalla: nada de saltos de línea ni códigos de control.
    Some(
        text.chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect(),
    )
}

/// Un PTY que además entrega los avisos que pasan por él.
pub struct Watched {
    pty: Pty,
    reader: Reader,
    /// Se suelta cuando el proceso ya terminó: `Pty` lo espera al soltarse, y va antes.
    _gone: Sender<()>,
}

pub struct Reader {
    file: File,
    scanner: Scanner,
    on_signal: Box<dyn FnMut(Signal) + Send>,
}

impl Watched {
    pub fn new(
        pty: Pty,
        gone: Sender<()>,
        on_signal: impl FnMut(Signal) + Send + 'static,
    ) -> io::Result<Self> {
        let reader = Reader {
            file: pty.file().try_clone()?,
            scanner: Scanner::default(),
            on_signal: Box::new(on_signal),
        };
        Ok(Self {
            pty,
            reader,
            _gone: gone,
        })
    }
}

impl Read for Reader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let read = match self.file.read(buffer) {
            // En Linux, leer cuando el programa ya cerró su lado da `EIO`. El emulador lo tomaría
            // como un error y soltaría lo leído que aún no llegó a la pantalla. En macOS da cero.
            Err(err) if err.raw_os_error() == Some(libc::EIO) => 0,
            read => read?,
        };
        self.scanner.scan(&buffer[..read], &mut self.on_signal);
        Ok(read)
    }
}

impl EventedReadWrite for Watched {
    type Reader = Reader;
    type Writer = File;

    unsafe fn register(
        &mut self,
        poll: &Arc<Poller>,
        interest: Event,
        mode: PollMode,
    ) -> io::Result<()> {
        // SAFETY: las mismas condiciones, que cumple quien llama.
        unsafe { self.pty.register(poll, interest, mode) }
    }

    fn reregister(
        &mut self,
        poll: &Arc<Poller>,
        interest: Event,
        mode: PollMode,
    ) -> io::Result<()> {
        self.pty.reregister(poll, interest, mode)
    }

    fn deregister(&mut self, poll: &Arc<Poller>) -> io::Result<()> {
        self.pty.deregister(poll)
    }

    fn reader(&mut self) -> &mut Reader {
        &mut self.reader
    }

    fn writer(&mut self) -> &mut File {
        self.pty.writer()
    }
}

impl EventedPty for Watched {
    fn next_child_event(&mut self) -> Option<ChildEvent> {
        self.pty.next_child_event()
    }
}

impl OnResize for Watched {
    fn on_resize(&mut self, size: WindowSize) {
        self.pty.on_resize(size);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signals(chunks: &[&[u8]]) -> Vec<Signal> {
        let mut scanner = Scanner::default();
        let mut found = Vec::new();
        for chunk in chunks {
            scanner.scan(chunk, |signal| found.push(signal));
        }
        found
    }

    fn report(state: State, message: Option<&str>) -> Signal {
        Signal::Report(Some(Report {
            state,
            message: message.map(Into::into),
        }))
    }

    #[test]
    fn reads_what_claude_code_sends() {
        let output = b"hola\x1b]7501;?\x1b\\\x1b[31m\x1b]7501;state=working:app=claude-code\x07\
            \x1b]0;titulo\x07\x1b]7501;state=blocked:app=claude-code:kind=permission:\
            msg=QmFzaCDCv3PDrT8=\x1b\\";
        let expected = [
            Signal::Query,
            report(State::Working, None),
            report(State::Blocked(Need::Permission), Some("Bash ¿sí?")),
        ];
        assert_eq!(signals(&[output]), expected);
        // Cortado en cualquier punto, y también byte por byte.
        for at in 0..output.len() {
            let (one, two) = output.split_at(at);
            assert_eq!(signals(&[one, two]), expected, "{at}");
        }
        let bytes: Vec<&[u8]> = output.chunks(1).collect();
        assert_eq!(signals(&bytes), expected);
    }

    #[test]
    fn clear_takes_back_the_state() {
        let output = b"\x1b]7501;state=done\x07\x1b]7501;state=clear:app=codex\x1b\\";
        let expected = [report(State::Done, None), Signal::Report(None)];
        assert_eq!(signals(&[output]), expected);
        let bytes: Vec<&[u8]> = output.chunks(1).collect();
        assert_eq!(signals(&bytes), expected);
    }

    #[test]
    fn anything_else_is_ignored() {
        let long = [
            b"\x1b]7501;state=done:msg=",
            &*vec![b'A'; 5000],
            b"\x1b\\\x1b]7501;state=idle\x07",
        ]
        .concat();
        assert_eq!(signals(&[&long]), [report(State::Idle, None)]);
        for other in [
            &b"\x1b]7501;state=otro\x07"[..],
            b"\x1b]7501;state=done\x18\x07",
            b"\x1b]75010;state=done\x07",
            b"]7501;state=done\x07",
            b"\x1b]7501;\xff\x07",
        ] {
            assert_eq!(signals(&[other]), []);
        }
        let unreadable = signals(&[b"\x1b]7501;state=blocked:kind=nuevo:msg=%%%\x07"]);
        assert_eq!(unreadable, [report(State::Blocked(Need::Other), None)]);
    }

    #[test]
    fn a_message_never_brings_control_codes() {
        // «a\n\x1b[31mb»
        assert_eq!(decode("YQobWzMxbWI").unwrap(), "a  [31mb");
    }
}
