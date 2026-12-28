//! La firma que Claude deja en los commits y los PR. Es siempre del equipo.

use std::path::Path;

use eframe::egui::Ui;
use rust_i18n::t;
use serde_json::{Map, Value, json};

use crate::core::claude_settings::{Edit, EditError};
use crate::core::rules::Signature;
use crate::core::settings_files::{self as files, Files, Scope};
use crate::ui::style;

type Object = Map<String, Value>;

const KEY: &str = "attribution";
const OLD_KEY: &str = "includeCoAuthoredBy";
const PARTS: [&str; 3] = ["commit", "pr", "sessionUrl"];

/// Lo que se elige en una parte. `None` en `value` es lo que trae Claude Code.
#[derive(Clone, Debug, Default, PartialEq)]
struct Part {
    value: Option<Value>,
    /// Lo que escribió la persona, aunque pase por otra opción.
    own: String,
}

#[derive(Clone, Debug, Default)]
pub struct Attribution {
    /// Lo que había en el archivo cuando se empezó a editar.
    seen: Object,
    parts: [Part; 3],
}

/// Las tres partes de un archivo, también si usa una forma anterior de apagarlas.
fn read(object: &Object) -> [Option<Value>; 3] {
    let hidden = [Some(json!("")), Some(json!("")), Some(json!(false))];
    match object.get(KEY) {
        Some(Value::Bool(false)) => hidden,
        attribution => {
            let parts = PARTS.map(|part| attribution?.get(part).cloned());
            if uses_old_key(object) {
                let [commit, pr, _] = hidden;
                return [commit, pr, parts[2].clone()];
            }
            parts
        }
    }
}

/// La clave antigua solo rige si nadie definió la firma de commits ni la de PR.
fn uses_old_key(object: &Object) -> bool {
    let defines = |part: &str| {
        object
            .get(KEY)
            .is_some_and(|value| value.get(part).is_some())
    };
    object.get(OLD_KEY) == Some(&Value::Bool(false)) && !defines("commit") && !defines("pr")
}

impl Attribution {
    pub fn load(&mut self, files: &Files) {
        self.seen = files.shared.clone();
        self.parts = read(&self.seen).map(|value| Part {
            own: match &value {
                Some(Value::String(text)) => text.clone(),
                _ => String::new(),
            },
            value,
        });
    }

    fn edits(&self) -> Vec<Edit> {
        let before = read(&self.seen);
        let now = self.parts.clone().map(|part| part.value);
        if before == now {
            return Vec::new();
        }
        let attribution = self.seen.get(KEY);
        if uses_old_key(&self.seen) || attribution.is_some_and(|value| !value.is_object()) {
            // Se pasa a la forma actual, con las tres partes equivalentes.
            let parts: Object = PARTS
                .iter()
                .zip(now)
                .filter_map(|(part, value)| Some(((*part).to_owned(), value?)))
                .collect();
            let old = Edit::Set {
                path: vec![OLD_KEY],
                was: self.seen.get(OLD_KEY).cloned(),
                now: None,
            };
            let all = Edit::Set {
                path: vec![KEY],
                was: attribution.cloned(),
                now: (!parts.is_empty()).then(|| parts.into()),
            };
            return vec![old, all];
        }
        PARTS
            .into_iter()
            .zip(before.into_iter().zip(now))
            .filter(|(_, (before, now))| before != now)
            .map(|(part, (was, now))| Edit::Set {
                path: vec![KEY, part],
                was,
                now,
            })
            .collect()
    }

    pub fn is_dirty(&self) -> bool {
        !self.edits().is_empty()
    }

    pub fn save(&self, root: &Path) -> Result<(), EditError> {
        files::save(
            root,
            [(Scope::Shared, self.edits()), (Scope::Mine, Vec::new())],
            false,
        )
        .map(|_| ())
    }

    /// La persona deja la suya sobre `shown`, lo que se le mostró del primer ajuste en conflicto:
    /// al guardar le gana solo a eso, y si volvió a cambiar se muestra otra vez.
    pub fn keep_mine(&mut self, root: &Path, shown: Option<&Value>) {
        let disk = Files::read(root);
        for edit in self.edits() {
            let Edit::Set { path, was, now } = edit else {
                continue;
            };
            let found = disk.get(Scope::Shared, &path).cloned();
            if found != was && found != now {
                if found.as_ref() == shown {
                    see(&mut self.seen, &path, found);
                }
                return;
            }
        }
    }

    /// La sección de un workspace sin reglas.
    pub fn show(&mut self, ui: &mut Ui) {
        style::heading(ui, t!("panel.attribution"));
        ui.add_space(8.0);
        ui.push_id(0, |ui| {
            signature(ui, &t!("panel.commits"), &mut self.parts[0], None);
        });
        ui.add_space(12.0);
        self.rest(ui, &t!("panel.session_url_hint"));
    }

    /// La firma de los commits con reglas: un solo control para la regla y la atribución.
    pub fn commit_rule(&mut self, ui: &mut Ui, rule: &mut Option<Signature>) {
        let title = t!("rules.signature_in_commits");
        ui.push_id(0, |ui| {
            signature(ui, &title, &mut self.parts[0], Some(rule))
        });
    }

    /// Quita la de Claude Code de los commits, como la regla que quita las de los agentes.
    pub fn hide_in_commits(&mut self) {
        self.parts[0].value = Some("".into());
    }

    /// Si la de los commits es un texto de la persona.
    pub fn signs_with_own_text(&self) -> bool {
        matches!(&self.parts[0].value, Some(Value::String(text)) if !text.is_empty())
    }

    /// Los pull requests y el enlace a la sesión.
    pub fn rest(&mut self, ui: &mut Ui, hint: &str) {
        ui.push_id(1, |ui| {
            signature(ui, &t!("panel.prs"), &mut self.parts[1], None);
        });
        ui.add_space(12.0);
        ui.label(style::strong(t!("panel.session_url")))
            .on_hover_text(hint);
        let part = &mut self.parts[2];
        let current = match &part.value {
            None | Some(Value::Bool(true)) => Some(0),
            Some(Value::Bool(false)) => Some(1),
            Some(_) => None,
        };
        let options = [t!("panel.include"), t!("panel.leave_out")];
        match style::choices(ui, &[&options[0], &options[1]], current) {
            Some(0) => part.value = None,
            Some(_) => part.value = Some(false.into()),
            None => {}
        }
        unknown(ui, part, current);
        ui.label(hint);
    }
}

/// Anota en `object` lo que ahora dice el disco en esa ruta, de una o dos claves.
fn see(object: &mut Object, path: &[&str], value: Option<Value>) {
    match (path, value) {
        ([key], Some(value)) => {
            object.insert((*key).to_owned(), value);
        }
        ([key], None) => {
            object.remove(*key);
        }
        ([key, rest @ ..], value) => {
            let inner = object.entry(*key).or_insert_with(|| json!({}));
            if let Some(inner) = inner.as_object_mut() {
                see(inner, rest, value);
            }
        }
        ([], _) => {}
    }
}

/// Con `rule`, la primera opción quita la firma de todos los agentes; sin ella, «Ninguna» solo
/// quita la de Claude Code.
fn signature(ui: &mut Ui, title: &str, part: &mut Part, rule: Option<&mut Option<Signature>>) {
    ui.label(style::strong(title));
    let (quiet, claude) = if rule.is_some() { (0, 1) } else { (1, 0) };
    let mut options = [t!("panel.claudes_own"), t!("panel.no_signature")];
    if rule.is_some() {
        options = [t!("rules.remove_it"), t!("panel.claudes_own")];
    }
    let own = t!("panel.write_mine");
    let removing = rule.as_ref().is_some_and(|rule| rule.is_some());
    let current = match &part.value {
        _ if removing => Some(quiet),
        None => Some(claude),
        Some(Value::String(text)) if !text.is_empty() => Some(2),
        // Sin la regla, el texto vacío es «Ninguna»; con ella, no es ninguna de las opciones.
        Some(Value::String(_)) => rule.is_none().then_some(quiet),
        Some(_) => None,
    };
    // Con el texto propio vacío, la opción marcada sigue siendo «escribir la mía».
    let id = ui.scope_id().with("escribiendo");
    let mut writing = ui.data(|data| data.get_temp(id)).unwrap_or(false);
    let is_empty = matches!(&part.value, Some(Value::String(text)) if text.is_empty());
    let shown = if writing && is_empty && !removing {
        Some(2)
    } else {
        current
    };
    if let Some(chosen) = style::choices(ui, &[&options[0], &options[1], &own], shown) {
        writing = chosen == 2;
        if writing && part.own.is_empty() {
            part.own = t!("panel.signature_example").into_owned();
        }
        part.value = match chosen {
            2 => Some(part.own.clone().into()),
            chosen if chosen == claude => None,
            _ => Some("".into()),
        };
        if let Some(rule) = rule {
            *rule = (chosen == quiet).then_some(Signature::Remove);
        }
    } else if shown == Some(quiet) {
        writing = false;
    }
    if shown == Some(2) || writing {
        let label = t!("panel.own_text");
        let field = style::field(ui, "firma propia", &mut part.own, &label);
        if field.changed() {
            writing = true;
            part.value = Some(part.own.clone().into());
        }
    }
    ui.data_mut(|data| data.insert_temp(id, writing));
    // Sin la regla, «Ninguna» de Claude Code no es ninguna de las opciones.
    if shown.is_none() && is_empty {
        ui.label(t!("rules.only_claude_quiet"));
    }
    unknown(ui, part, current);
}

/// Un valor que RepoDeck no conoce se muestra tal cual, y no cambia si nadie elige otro.
fn unknown(ui: &mut Ui, part: &Part, current: Option<usize>) {
    if let (None, Some(value)) = (current, &part.value)
        && !value.is_string()
    {
        ui.label(style::code(value.to_string()));
    }
}

/// Si en este computador rige otra, escrita en los ajustes de la persona.
pub fn is_overridden(files: &Files) -> bool {
    files.mine.contains_key(KEY) || files.mine.get(OLD_KEY) == Some(&Value::Bool(false))
}

pub fn remove_mine(root: &Path) -> Result<(), EditError> {
    let remove = |key| Edit::Set {
        path: vec![key],
        was: None,
        now: None,
    };
    let edits = vec![remove(KEY), remove(OLD_KEY)];
    files::save(
        root,
        [(Scope::Mine, edits), (Scope::Shared, Vec::new())],
        true,
    )
    .map(|_| ())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// Guarda las partes elegidas sobre un archivo y devuelve cómo queda.
    fn saved(text: &str, change: impl FnOnce(&mut [Part; 3])) -> String {
        let dir = tempfile::tempdir().unwrap();
        let path = files::path(dir.path(), Scope::Shared);
        crate::core::config_file::write(&path, text).unwrap();
        let mut attribution = Attribution::default();
        attribution.load(&Files::read(dir.path()));
        assert!(!attribution.is_dirty());
        change(&mut attribution.parts);
        attribution.save(dir.path()).unwrap();
        fs::read_to_string(path).unwrap()
    }

    #[test]
    fn only_the_chosen_part_is_written() {
        let text = "{\n  \"hooks\": {},\n  \"model\": \"x\"\n}\n";
        let hidden = saved(text, |parts| parts[0].value = Some("".into()));
        let expected = json!({"hooks": {}, "model": "x", "attribution": {"commit": ""}});
        assert_eq!(serde_json::from_str::<Value>(&hidden).unwrap(), expected);
        assert!(hidden.starts_with("{\n  \"hooks\": {},\n  \"model\": \"x\""));
        assert_eq!(saved(&hidden, |parts| parts[0].value = None), text);
    }

    #[test]
    fn older_forms_are_shown_as_what_they_mean() {
        let now = |text: &str| {
            let new = saved(text, |parts| parts[2].value = None);
            serde_json::from_str::<Value>(&new).unwrap()
        };
        let hidden = json!({"attribution": {"commit": "", "pr": ""}});
        assert_eq!(now(r#"{"attribution": false}"#), hidden);
        let old = r#"{"includeCoAuthoredBy": false, "attribution": {"sessionUrl": false}}"#;
        assert_eq!(now(old), hidden);
        // Con la forma actual, la clave antigua no manda y no se toca.
        let both = r#"{"includeCoAuthoredBy": false, "attribution": {"pr": "x", "sessionUrl": 1}}"#;
        let kept = json!({"includeCoAuthoredBy": false, "attribution": {"pr": "x"}});
        assert_eq!(now(both), kept);
    }

    #[test]
    fn the_personal_one_is_removed_only_when_asked() {
        let dir = tempfile::tempdir().unwrap();
        let path = files::path(dir.path(), Scope::Mine);
        crate::core::config_file::write(&path, r#"{"attribution": {"pr": ""}, "model": "x"}"#)
            .unwrap();
        assert!(is_overridden(&Files::read(dir.path())));
        remove_mine(dir.path()).unwrap();
        let files = Files::read(dir.path());
        assert!(!is_overridden(&files) && files.mine.contains_key("model"));
    }
}
