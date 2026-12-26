//! Los avisos que Claude Code envía en cada paso, por HTTP y solo dentro del computador.
//!
//! Cada sesión tiene su propio servidor y su propia clave: lo que llegue sin ella se descarta.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::Duration;

use serde_json::{Map, Value, json};

/// La variable con la clave. En los ajustes va solo su nombre, porque los argumentos de un
/// programa los puede ver cualquiera en el equipo.
pub const KEY: &str = "REPODECK_KEY";

/// Un aviso más grande que esto se descarta.
const MAX_BODY: usize = 64 << 20;
/// Cuánto se espera a quien se conecta y no escribe.
const SILENCE: Duration = Duration::from_secs(10);
/// Cada cuánto se mira si quien espera una respuesta ya se fue.
const STILL_THERE: Duration = Duration::from_millis(150);

/// Un paso de Claude Code.
#[derive(Debug)]
pub struct Event {
    pub name: String,
    pub data: Value,
    /// Solo los que esperan una respuesta de la persona.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "la usará la conversación en bloques")
    )]
    pub reply: Option<Reply>,
}

/// Por aquí se le responde a Claude Code. Al soltarlo sin responder, la pregunta queda en su
/// terminal.
#[derive(Debug)]
pub struct Reply {
    sender: Sender<Value>,
    gone: Arc<AtomicBool>,
}

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "la usará la conversación en bloques")
)]
impl Reply {
    pub fn send(self, answer: Value) {
        let _ = self.sender.send(answer);
    }

    /// Claude Code ya no espera: la pregunta se respondió en la terminal, o la sesión terminó.
    pub fn is_gone(&self) -> bool {
        self.gone.load(Ordering::Relaxed)
    }
}

#[derive(Debug)]
pub struct Hooks {
    address: SocketAddr,
    pub key: String,
    pub events: Receiver<Event>,
    closing: Arc<AtomicBool>,
}

impl Hooks {
    /// `on_event` avisa que hay algo en `events`.
    pub fn start(on_event: impl Fn() + Clone + Send + 'static) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let address = listener.local_addr()?;
        let key = random()?;
        let closing = Arc::new(AtomicBool::new(false));
        let (sender, events) = channel();
        let (expected, stop) = (format!("Bearer {key}"), closing.clone());
        thread::spawn(move || {
            for stream in listener.incoming() {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                let Ok(stream) = stream else { continue };
                let (sender, expected) = (sender.clone(), expected.clone());
                let on_event = on_event.clone();
                thread::spawn(move || {
                    let _ = attend(stream, &expected, &sender, on_event);
                });
            }
        });
        Ok(Self {
            address,
            key,
            events,
            closing,
        })
    }

    /// El ajuste `hooks` para que Claude Code avise de estos pasos. Se suman a los de la persona.
    pub fn setting(&self, events: &[&str]) -> Value {
        let hook = json!({
            "type": "http",
            "url": format!("http://{}/", self.address),
            "headers": { "Authorization": format!("Bearer ${KEY}") },
            "allowedEnvVars": [KEY],
            // Un permiso espera a la persona lo que haga falta.
            "timeout": 86_400,
        });
        let events: Map<_, _> = events
            .iter()
            .map(|event| ((*event).to_owned(), json!([{ "hooks": [hook] }])))
            .collect();
        events.into()
    }
}

impl Drop for Hooks {
    fn drop(&mut self) {
        self.closing.store(true, Ordering::Relaxed);
        // Despierta al que espera conexiones, para que termine.
        let _ = TcpStream::connect(self.address);
    }
}

/// Si el paso espera una respuesta de la persona.
fn needs_answer(name: &str) -> bool {
    name == "PermissionRequest"
}

fn attend(
    stream: TcpStream,
    expected: &str,
    events: &Sender<Event>,
    on_event: impl Fn(),
) -> io::Result<()> {
    stream.set_read_timeout(Some(SILENCE))?;
    let mut stream = BufReader::new(stream);
    // La conexión se reutiliza para varios avisos.
    while let Some((authorized, body)) = request(&mut stream, expected)? {
        if !authorized {
            return respond(stream.get_mut(), "401 Unauthorized", &json!({}));
        }
        let Ok(data) = serde_json::from_slice::<Value>(&body) else {
            return respond(stream.get_mut(), "400 Bad Request", &json!({}));
        };
        let name = data["hook_event_name"].as_str().unwrap_or_default();
        let name = name.to_owned();
        let mut answer = json!({});
        if needs_answer(&name) {
            let (sender, answers) = channel();
            let gone = Arc::new(AtomicBool::new(false));
            let reply = Some(Reply {
                sender,
                gone: gone.clone(),
            });
            let _ = events.send(Event { name, data, reply });
            on_event();
            match wait(stream.get_ref(), &answers)? {
                Some(chosen) => answer = chosen,
                None => {
                    gone.store(true, Ordering::Relaxed);
                    on_event();
                    return Ok(());
                }
            }
        } else {
            let reply = None;
            let _ = events.send(Event { name, data, reply });
            on_event();
        }
        respond(stream.get_mut(), "200 OK", &answer)?;
    }
    Ok(())
}

/// La respuesta de la persona, o nada si Claude Code dejó de esperar.
fn wait(stream: &TcpStream, answers: &Receiver<Value>) -> io::Result<Option<Value>> {
    stream.set_read_timeout(Some(Duration::from_millis(1)))?;
    let answer = loop {
        match answers.recv_timeout(STILL_THERE) {
            Ok(answer) => break Some(answer),
            // Sin decisión: que siga la pregunta de la terminal.
            Err(RecvTimeoutError::Disconnected) => break Some(json!({})),
            Err(RecvTimeoutError::Timeout) => match stream.peek(&mut [0]) {
                Ok(0) => break None,
                Err(err)
                    if !matches!(
                        err.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    break None;
                }
                _ => {}
            },
        }
    };
    stream.set_read_timeout(Some(SILENCE))?;
    Ok(answer)
}

/// Un pedido HTTP: si trae la clave, y su contenido. Nada, si se cerró la conexión.
fn request(
    stream: &mut BufReader<TcpStream>,
    expected: &str,
) -> io::Result<Option<(bool, Vec<u8>)>> {
    let mut headers = stream.by_ref().take(64 << 10);
    let mut line = String::new();
    if headers.read_line(&mut line)? == 0 {
        return Ok(None);
    }
    let (mut authorized, mut length) = (false, 0);
    loop {
        line.clear();
        if headers.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        let Some((name, value)) = line.trim_end().split_once(':') else {
            break;
        };
        let value = value.trim();
        if name.eq_ignore_ascii_case("authorization") {
            authorized = value == expected;
        } else if name.eq_ignore_ascii_case("content-length") {
            length = value.parse().unwrap_or(0);
        }
    }
    // Sin la clave no se lee nada más.
    if !authorized || length > MAX_BODY {
        return Ok(Some((false, Vec::new())));
    }
    let mut body = vec![0; length];
    stream.read_exact(&mut body)?;
    Ok(Some((true, body)))
}

fn respond(stream: &mut TcpStream, status: &str, answer: &Value) -> io::Result<()> {
    let body = answer.to_string();
    let head = format!(
        "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n",
        body.len()
    );
    stream.write_all(&[head.as_bytes(), body.as_bytes()].concat())
}

/// 32 cifras al azar.
pub fn random() -> io::Result<String> {
    let mut bytes = [0; 16];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn post(hooks: &Hooks, key: &str, body: &str) -> TcpStream {
        let mut stream = TcpStream::connect(hooks.address).unwrap();
        write!(
            stream,
            "POST / HTTP/1.1\r\nHost: x\r\nauthorization: Bearer {key}\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        stream
    }

    fn answer(stream: TcpStream) -> String {
        let mut stream = BufReader::new(stream);
        let mut text = String::new();
        while !text.ends_with("\r\n\r\n") {
            stream.read_line(&mut text).unwrap();
        }
        let mut body = [0; 256];
        let read = stream.read(&mut body).unwrap();
        text + std::str::from_utf8(&body[..read]).unwrap()
    }

    fn next(hooks: &Hooks) -> Event {
        hooks.events.recv_timeout(Duration::from_secs(5)).unwrap()
    }

    #[test]
    fn only_a_session_with_the_key_is_heard() {
        let hooks = Hooks::start(|| {}).unwrap();
        let body = r#"{"hook_event_name": "Stop"}"#;
        assert!(answer(post(&hooks, "otra", body)).contains("401"));
        assert!(answer(post(&hooks, &hooks.key, body)).contains("200"));
        let event = next(&hooks);
        assert_eq!(event.name, "Stop");
        assert!(event.reply.is_none());
        assert!(hooks.events.try_recv().is_err());
    }

    #[test]
    fn a_permission_waits_for_the_person() {
        let hooks = Hooks::start(|| {}).unwrap();
        let body = r#"{"hook_event_name": "PermissionRequest"}"#;
        let waiting = post(&hooks, &hooks.key, body);
        next(&hooks).reply.unwrap().send(json!({"ok": true}));
        assert!(answer(waiting).ends_with(r#"{"ok":true}"#));

        // La persona respondió en la terminal: Claude Code corta la conexión.
        let waiting = post(&hooks, &hooks.key, body);
        let reply = next(&hooks).reply.unwrap();
        assert!(!reply.is_gone());
        drop(waiting);
        let gone = (0..100).any(|_| {
            thread::sleep(Duration::from_millis(20));
            reply.is_gone()
        });
        assert!(gone);

        // Nadie va a responder: la pregunta queda en la terminal.
        let waiting = post(&hooks, &hooks.key, body);
        drop(next(&hooks));
        assert!(answer(waiting).ends_with("{}"));
    }

    #[test]
    fn it_stops_listening_when_the_session_closes() {
        let hooks = Hooks::start(|| {}).unwrap();
        let address = hooks.address;
        drop(hooks);
        let closed = (0..100).any(|_| {
            thread::sleep(Duration::from_millis(20));
            TcpStream::connect(address).is_err()
        });
        assert!(closed);
    }
}
