//! Claude Code: con qué se abre, qué se entiende de lo que avisa y cómo se le responde.

mod ask;
mod dialogue;
mod hooks;
pub mod launch;
mod log;
pub(super) mod options;
mod screen;
mod status_line;

use std::io;
use std::time::{Duration, Instant};

use eframe::egui::Context;
use serde_json::Value;

use crate::core::claude_settings;
use crate::core::theme;
use crate::services::agent::{Facts, Notice, Options, Place, Start};
use crate::services::guard::Guard;
use crate::services::terminal::Terminal;
use crate::services::tools::Tools;

use hooks::Event;
use status_line::StatusLine;

pub use dialogue::Dialogue;
pub use screen::{Typed, input};

/// Los pasos de los que Claude Code avisa.
const EVENTS: [&str; 4] = [
    "UserPromptSubmit",
    "Stop",
    "StopFailure",
    "PermissionRequest",
];
/// Cada cuánto se mira si la línea de estado trajo algo nuevo.
const LOOK_EVERY: Duration = Duration::from_millis(300);

/// La conexión con un Claude Code abierto.
pub(super) struct Link {
    pub(super) dialogue: Dialogue,
    status_line: Option<StatusLine>,
    /// Cuándo se miró por última vez.
    looked_at: Instant,
}

/// Lo que queda al abrirlo.
pub(super) struct Opened {
    pub link: Link,
    pub terminal: Terminal,
    /// El de la conversación, si ya se sabe al abrirlo.
    pub id: Option<String>,
    /// Algo no se pudo preparar.
    pub warning: Option<String>,
}

impl Link {
    pub(super) fn open(
        ctx: &Context,
        tools: &Tools,
        guard: &Guard,
        place: &Place,
        options: &Options,
        start: Start,
    ) -> io::Result<Opened> {
        let id = match &start {
            Start::New(_) | Start::Draft(_) => new_id()?,
            Start::Resume { id, .. } => id.clone(),
        };
        let mut launch = launch::claude(&place.root, &place.cwd);
        let settings = &mut launch.settings;
        // Sin alguno de estos dos la sesión funciona igual, y muestra menos.
        let mut dialogue = Dialogue::new(ctx);
        if let Some(setting) = dialogue.setting(&EVENTS) {
            settings.insert("hooks".into(), setting);
        }
        let status_line = StatusLine::new().ok();
        if let Some(line) = &status_line {
            let personal = claude_settings::personal_dir();
            let own = status_line::own(&place.cwd, personal.as_deref());
            settings.insert("statusLine".into(), line.setting(own));
        }

        let mut argv = vec!["claude".to_owned()];
        argv.extend(launch.arguments());
        argv.extend(options::arguments(options));
        let mut asked = String::new();
        match start {
            Start::Draft(prompt) => {
                argv.extend(["--session-id".into(), id.clone()]);
                argv.extend(["--prefill".into(), prompt]);
            }
            Start::New(prompt) => {
                argv.extend(["--session-id".into(), id.clone()]);
                let prompt = prompt.trim();
                if !prompt.is_empty() {
                    argv.extend(["--".into(), prompt.to_owned()]);
                    asked = prompt.to_owned();
                }
            }
            Start::Resume { id, prompt, .. } => {
                dialogue.recall(&id);
                argv.extend(["--resume".into(), id]);
                if !prompt.is_empty() {
                    argv.extend(["--".into(), prompt.clone()]);
                    asked = prompt;
                }
            }
        }
        let argv: Vec<_> = argv.iter().map(String::as_str).collect();
        let mut command = tools.command(&argv).drawn_for(theme::current());
        if let Some((name, key)) = dialogue.variable() {
            command = command.env(name, key);
        }
        let terminal = guard.spawn(ctx, command, &place.root, &place.cwd)?;
        dialogue.opened_with(&asked);
        Ok(Opened {
            link: Self {
                dialogue,
                status_line,
                looked_at: Instant::now(),
            },
            terminal,
            id: Some(id),
            warning: launch.warning,
        })
    }

    /// Recibe los avisos nuevos, y envía lo que se escribió.
    pub(super) fn hear(&mut self, terminal: &Terminal) -> Vec<Notice> {
        let events = self.dialogue.hear(terminal);
        events.iter().flat_map(notices).collect()
    }

    /// Ya toca mirar de nuevo la línea de estado y la terminal.
    pub(super) fn is_due(&mut self) -> bool {
        let is_due = self.looked_at.elapsed() >= LOOK_EVERY;
        if is_due {
            self.looked_at = Instant::now();
        }
        is_due
    }

    /// Lo que informa la línea de estado, si cambió.
    pub(super) fn facts(&mut self) -> Option<Facts> {
        self.status_line.as_mut().and_then(StatusLine::changed)
    }
}

fn notices(event: &Event) -> impl Iterator<Item = Notice> {
    let is_prompt = event.name == "UserPromptSubmit";
    let asked = is_prompt.then(|| Notice::Asked(event.data["prompt"].as_str().map(str::to_owned)));
    let mode = event.data["permission_mode"].as_str();
    let mode = mode.map(|code| Notice::Mode(options::mode_from_code(code)));
    let failure = (event.name == "StopFailure").then(|| failure(&event.data));
    asked.into_iter().chain(mode).chain(failure)
}

/// Por qué falló un turno: un límite de la cuenta, con el texto si lo trae, u otra causa.
fn failure(data: &Value) -> Notice {
    if !matches!(data["error"].as_str(), Some("rate_limit" | "billing_error")) {
        return Notice::NoLimit;
    }
    let text = data["last_assistant_message"].as_str().map(str::trim);
    Notice::Limit(text.filter(|text| !text.is_empty()).map(str::to_owned))
}

/// Claude Code avisa en la terminal que ya no tiene la conversación que se le pidió retomar.
pub(super) fn is_forgotten(screen: &str) -> bool {
    screen.contains("No conversation found")
}

/// El título que Claude Code le puso a la terminal, sin su adorno. Nada, si es el genérico.
pub(super) fn own_title(title: &str) -> Option<&str> {
    if !title.chars().any(char::is_alphanumeric) {
        return None;
    }
    let title = title.trim();
    let title = match title.split_once(' ') {
        Some((mark, rest)) if !mark.chars().any(char::is_alphanumeric) => rest.trim(),
        _ => title,
    };
    let generic = ["claude", "claude code"].contains(&&*title.to_lowercase());
    (!generic).then_some(title)
}

/// Un identificador como los que pide Claude Code: un UUID versión 4.
fn new_id() -> io::Result<String> {
    let hex = hooks::random()?;
    Ok(format!(
        "{}-{}-4{}-8{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[13..16],
        &hex[17..20],
        &hex[20..]
    ))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_generic_title_is_no_title() {
        assert_eq!(own_title("✳ Claude Code"), None);
        assert_eq!(own_title("claude"), None);
        assert_eq!(
            own_title("⠂ Moneda en los pedidos"),
            Some("Moneda en los pedidos")
        );
        assert_eq!(
            own_title("Moneda en los pedidos"),
            Some("Moneda en los pedidos")
        );
        assert_eq!(own_title("✳ "), None);
    }

    /// Lo que se entiende del límite en un aviso.
    fn limit(name: &str, data: Value) -> Option<Option<Option<String>>> {
        let event = Event {
            name: name.into(),
            data,
            reply: None,
        };
        notices(&event).find_map(|notice| match notice {
            Notice::Limit(text) => Some(Some(text)),
            Notice::NoLimit => Some(None),
            _ => None,
        })
    }

    #[test]
    fn only_an_account_limit_is_a_limit() {
        let text = "API Error: Request rejected (429) · sin cupo";
        let failed = |error: &str| json!({"error": error, "last_assistant_message": text});
        for error in ["rate_limit", "billing_error"] {
            let said = limit("StopFailure", failed(error));
            assert_eq!(said, Some(Some(Some(text.to_owned()))), "{error}");
        }
        for error in ["server_error", "authentication_failed", "unknown"] {
            assert_eq!(limit("StopFailure", failed(error)), Some(None), "{error}");
        }
        let bare = json!({"error": "rate_limit"});
        assert_eq!(limit("StopFailure", bare), Some(Some(None)));
        assert_eq!(limit("Stop", failed("rate_limit")), None);
        assert!(EVENTS.contains(&"StopFailure"));
    }

    #[test]
    fn ids_look_like_uuids_and_never_repeat() {
        let id = new_id().unwrap();
        let parts: Vec<_> = id.split('-').map(str::len).collect();
        assert_eq!(parts, [8, 4, 4, 4, 12]);
        assert_eq!(id.as_bytes()[14], b'4');
        assert_ne!(id, new_id().unwrap());
    }
}
