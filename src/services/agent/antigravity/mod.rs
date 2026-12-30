//! Antigravity: con qué se abre y qué se entiende de su línea de estado. Su estado lo informa por
//! OSC 7501, que lee la terminal, y sus conversaciones no se leen.

pub(super) mod options;

use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

use eframe::egui::Context;
use serde_json::{Value, json};

use crate::core::config_file;
use crate::core::theme;
use crate::services::agent::status_line::{StateFile, percentage, quote, text};
use crate::services::agent::{Catalog, Effort, Facts, Mode, Model, Notice, Options, Place, Start};
use crate::services::guard::Guard;
use crate::services::terminal::{Need, State, Status, Terminal};
use crate::services::tools::Tools;

/// La versión con que se probó. Una anterior puede no aceptar lo que RepoDeck le pide.
pub(super) const MIN_VERSION: [u32; 3] = [1, 6, 4];
/// Los ajustes de la persona, desde su carpeta personal.
const SETTINGS: &str = ".gemini/antigravity-cli/settings.json";
/// Al abrir puede pedir iniciar sesión aunque la haya, y corregirse enseguida.
const SIGN_IN_GRACE: Duration = Duration::from_secs(1);

/// La conexión con un Antigravity abierto.
#[derive(Default)]
pub(super) struct Link {
    /// Donde deja sus datos la línea de estado. Sin él, la sesión funciona y muestra menos.
    state: Option<StateFile>,
    /// Si se le eligió un permiso, su modo normal pregunta antes de los comandos.
    asks: bool,
    /// Ya dijo cuál es la conversación.
    has_id: bool,
    /// La conversación que se pidió retomar, mientras no informe ninguna.
    resuming: Option<String>,
    /// Ya no tiene la que se pidió: lo que informe es de otra.
    lost: bool,
    /// Desde cuándo pide iniciar sesión.
    signing_in: Option<Instant>,
}

impl Link {
    /// Entrega además el identificador de la conversación, que solo se sabe al retomar.
    pub(super) fn open(
        ctx: &Context,
        tools: &Tools,
        guard: &Guard,
        place: &Place,
        options: &Options,
        start: Start,
    ) -> io::Result<(Self, Terminal, Option<String>)> {
        let id = match &start {
            Start::Resume { id, .. } => Some(id.clone()),
            Start::New(_) | Start::Draft(_) => None,
        };
        let state = StateFile::new().ok();
        let mut settings = options::settings(options);
        if let Some(state) = &state {
            let own = std::env::home_dir().and_then(|home| own_line(&home));
            let line = status_line(guard.program(), &state.path(), own);
            settings.insert("statusLine".into(), line);
        }
        let argv = argv(options, settings.into(), start);
        let argv: Vec<_> = argv.iter().map(String::as_str).collect();
        let command = tools.command(&argv).drawn_for(theme::current());
        let terminal = guard.spawn(ctx, command, &place.root, &place.cwd)?;
        let link = Self {
            state,
            asks: options.mode.is_some(),
            resuming: id.clone(),
            ..Self::default()
        };
        Ok((link, terminal, id))
    }

    /// Lo que trajo la línea de estado desde la última vez, cuando ya dice con qué modelo trabaja:
    /// antes todavía está partiendo.
    pub(super) fn hear(
        &mut self,
        ctx: &Context,
        terminal: &Terminal,
    ) -> (Vec<Notice>, Option<Facts>) {
        self.watch_sign_in(ctx, terminal);
        // Antes que la pantalla: cuando informa la conversación nueva, el aviso ya está en ella.
        let data = self.state.as_mut().and_then(StateFile::changed);
        let informed = data
            .as_ref()
            .and_then(|data| text(&data["conversation_id"]));
        if let Some(id) = &self.resuming
            && (is_forgotten(&terminal.text(), id) || informed.is_some_and(|other| other != *id))
        {
            self.resuming = None;
            self.lost = true;
        }
        if self.lost {
            return Default::default();
        }
        data.map_or_else(Default::default, |data| self.understand(&data))
    }

    fn watch_sign_in(&mut self, ctx: &Context, terminal: &Terminal) {
        let report = terminal.report();
        let asks = report.is_some_and(|report| report.state == State::Blocked(Need::SignIn));
        self.signing_in = asks.then(|| self.signing_in.unwrap_or_else(Instant::now));
        let left = self
            .signing_in
            .and_then(|since| SIGN_IN_GRACE.checked_sub(since.elapsed()));
        if let Some(left) = left {
            ctx.request_repaint_after(left);
        }
    }

    /// Todavía no se sabe si de verdad falta iniciar sesión.
    pub(super) fn hides_sign_in(&self) -> bool {
        self.signing_in
            .is_none_or(|since| since.elapsed() < SIGN_IN_GRACE)
    }

    /// Ya no tiene la conversación que se pidió retomar, aunque siga abierto con una nueva.
    pub(super) fn is_lost(&self) -> bool {
        self.lost
    }

    fn understand(&mut self, data: &Value) -> (Vec<Notice>, Option<Facts>) {
        let Some(facts) = facts(data) else {
            return (Vec::new(), None);
        };
        let mode = match data["cycle_mode"].as_str() {
            Some(code) => options::mode_from_code(code),
            // Sin elegir ninguno, en el modo normal rigen los permisos de la persona.
            None => self.asks.then_some(Mode::Ask),
        };
        let mut notices = vec![Notice::Mode(mode)];
        // Otra conversación, que todavía no parte: la anterior ya no es la que está a la vista.
        let had_id = std::mem::replace(&mut self.has_id, facts.session.is_some());
        if self.has_id {
            self.resuming = None;
        }
        if had_id && !self.has_id {
            notices.push(Notice::Conversation(None));
        }
        (notices, Some(facts))
    }
}

/// Con qué se abre. No tiene opción de carpeta: trabaja donde parte. `-i` toma lo que le sigue tal
/// cual, aunque empiece con `-`. Un pedido sin enviar no se pasa: no tiene cómo dejarlo escrito.
fn argv(options: &Options, settings: Value, start: Start) -> Vec<String> {
    // Con un servidor compartido, los comandos no tendrían las variables de RepoDeck.
    let mut argv = vec!["agy".to_owned(), "--no-server".to_owned()];
    argv.extend(options::arguments(options));
    if settings != json!({}) {
        argv.extend(["--settings".into(), settings.to_string()]);
    }
    let prompt = match start {
        Start::New(prompt) => prompt.trim().to_owned(),
        Start::Draft(_) => String::new(),
        Start::Resume { id, prompt, .. } => {
            argv.extend(["--conversation".into(), id]);
            prompt
        }
    };
    if !prompt.is_empty() {
        argv.extend(["-i".into(), prompt]);
    }
    argv
}

/// La línea de estado de la persona, que solo se lee.
fn own_line(home: &Path) -> Option<Value> {
    let mut settings: Value = config_file::read_json(&home.join(SETTINGS)).ok()?;
    settings.get_mut("statusLine").map(Value::take)
}

/// El ajuste `statusLine` para esta sesión: guarda los datos en `file` y después corre la línea de
/// la persona, o deja la que trae Antigravity.
fn status_line(program: &Path, file: &Path, own: Option<Value>) -> Value {
    let quoted = |path: &Path| quote(&path.display().to_string());
    let keep = format!("{} status {}", quoted(program), quoted(file));
    let own = own.filter(|own| own["enabled"] != false);
    if let Some(mut line) = own
        && let Some(command) = text(&line["command"])
    {
        line["command"] = format!("{keep} | {{\n{command}\n}}").into();
        return line;
    }
    json!({
        "type": "command",
        "command": format!("{keep} > /dev/null"),
        // Puede tenerla apagada en sus ajustes.
        "enabled": true,
        "stack_with_default": true,
    })
}

/// Los datos de la sesión. Nada, mientras no diga con qué modelo trabaja.
fn facts(data: &Value) -> Option<Facts> {
    let model = &data["model"];
    let id = text(&model["id"])?;
    let name = text(&model["display_name"]);
    let session = text(&data["conversation_id"]);
    // Al partir pone por un momento el nombre visible donde va el identificador. Con una
    // conversación en curso ya no: es un modelo que se llama igual.
    if session.is_none() && name.as_ref() == Some(&id) {
        return None;
    }
    Some(Facts {
        session,
        name: text(&data["conversation_title"]),
        effort: model["effort"].as_str().and_then(Effort::from_code),
        model: Some(Model {
            name: name.unwrap_or_else(|| id.clone()),
            id,
        }),
        context: percentage(&data["context_window"]["used_percentage"]),
    })
}

/// Antigravity avisa en la terminal que ya no tiene la conversación que se le pidió retomar.
fn is_forgotten(screen: &str, id: &str) -> bool {
    screen.contains(&format!("warning: conversation \"{id}\" not found"))
}

/// Le pregunta a Antigravity qué modelos tiene, así que bloquea: se llama desde un `Task`.
pub(super) fn read_catalog(tools: &Tools) -> Catalog {
    match tools.run_brief(&["agy", "models"]) {
        Ok(output) if output.ok() => options::catalog(&output.stdout),
        _ => Catalog::default(),
    }
}

/// Terminó porque no conoce una de las opciones con que se abrió.
pub(super) fn is_outdated(status: Status, screen: &str) -> bool {
    status == Status::Exited(Some(2)) && screen.contains("flags provided but not defined")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_person_writes_goes_after_its_option() {
        let options = Options::default();
        let new = argv(&options, json!({}), Start::New(" --yolo ".into()));
        assert_eq!(new, ["agy", "--no-server", "-i", "--yolo"]);
        let start = Start::Resume {
            id: "uno".into(),
            title: String::new(),
            prompt: "-h".into(),
        };
        let resumed = argv(&options, json!({}), start);
        assert_eq!(
            resumed,
            ["agy", "--no-server", "--conversation", "uno", "-i", "-h"]
        );
        let draft = argv(&options, json!({}), Start::Draft("secreto".into()));
        assert_eq!(draft, ["agy", "--no-server"]);
    }

    #[test]
    fn the_line_of_the_person_is_kept_unless_it_is_off() {
        let program = Path::new("/mis apps/repo'deck");
        let file = Path::new("/tmp/estado.json");
        let keep = r"'/mis apps/repo'\''deck' status '/tmp/estado.json'";
        let line = |own| status_line(program, file, own);

        let own = json!({"type": "command", "command": "mia # suya", "padding": 2});
        let kept = line(Some(own));
        assert_eq!(kept["command"], format!("{keep} | {{\nmia # suya\n}}"));
        assert_eq!(kept["padding"], 2);
        assert_eq!(kept.get("stack_with_default"), None);

        let off = json!({"command": "mia", "enabled": false});
        for own in [None, Some(off), Some(json!({"padding": 2}))] {
            let alone = line(own);
            assert_eq!(alone["command"], format!("{keep} > /dev/null"));
            assert_eq!(alone["stack_with_default"], true);
        }
    }

    #[test]
    fn unreadable_settings_are_as_having_none() {
        let home = tempfile::tempdir().unwrap();
        assert_eq!(own_line(home.path()), None);
        let file = home.path().join(SETTINGS);
        config_file::write(&file, "no es JSON").unwrap();
        assert_eq!(own_line(home.path()), None);
        config_file::write(&file, r#"{"statusLine":{"command":"mia"}}"#).unwrap();
        assert_eq!(own_line(home.path()).unwrap()["command"], "mia");
    }

    #[test]
    fn nothing_is_known_until_there_is_a_model() {
        assert_eq!(facts(&json!({"conversation_id": "uno"})), None);
        let data = json!({"conversation_id": "", "model": {"id": "m", "effort": "none"}});
        let said = facts(&data).unwrap();
        assert_eq!((said.session, said.effort), (None, None));
        let parting = json!({"model": {"id": "M (Low)", "display_name": "M (Low)"}});
        assert_eq!(facts(&parting), None);
        let mut named_alike = parting;
        named_alike["conversation_id"] = json!("c");
        assert!(facts(&named_alike).is_some());
    }

    #[test]
    fn the_mode_and_the_conversation_are_said_only_when_known() {
        let heard = |link: &mut Link, data: Value| {
            let (notices, _) = link.understand(&data);
            let said = notices.into_iter().map(|notice| match notice {
                Notice::Mode(mode) => format!("{mode:?}"),
                Notice::Conversation(id) => format!("conversación {id:?}"),
                Notice::Asked(_) | Notice::Named(_) | Notice::Limit(_) | Notice::NoLimit => {
                    unreachable!()
                }
            });
            said.collect::<Vec<_>>()
        };
        let link = |asks| Link {
            asks,
            ..Link::default()
        };
        let model = json!({"id": "m"});
        assert!(heard(&mut link(true), json!({"model": null})).is_empty());
        assert_eq!(
            heard(&mut link(true), json!({"model": model})),
            ["Some(Ask)"]
        );
        let mut usual = link(false);
        let plan = json!({"model": model, "cycle_mode": "plan", "conversation_id": "uno"});
        assert_eq!(heard(&mut usual, json!({"model": model})), ["None"]);
        assert_eq!(heard(&mut usual, plan), ["Some(Plan)"]);
        let empty = json!({"model": model, "conversation_id": ""});
        assert_eq!(heard(&mut usual, empty), ["None", "conversación None"]);
    }
}
