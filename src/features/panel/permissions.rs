//! Cómo trabaja Claude en el workspace: modelo, idioma, modo con que parte y reglas de permisos.
//! Cada ajuste es del equipo o solo de la persona.

use std::path::Path;

use eframe::egui::{self, Align, Layout, Ui};
use rust_i18n::t;
use serde_json::Value;

use crate::core::claude_settings::{Edit, EditError};
use crate::core::settings_files::{self as files, Files, Scope};
use crate::ui::style;
use crate::ui::theme::colors;

const MODEL: &[&str] = &["model"];
const LANGUAGE: &[&str] = &["language"];
const MODE: &[&str] = &["permissions", "defaultMode"];

/// Los valores que se ofrecen, con su texto. `auto` y `bypassPermissions` no van: Claude Code no
/// los acepta desde un proyecto.
const MODELS: [(&str, &str); 4] = [
    ("opus", "Opus"),
    ("sonnet", "Sonnet"),
    ("haiku", "Haiku"),
    ("fable", "Fable"),
];
const LANGUAGES: [(&str, &str); 2] = [("spanish", "Español"), ("english", "English")];
const MODES: [&str; 4] = ["default", "acceptEdits", "plan", "dontAsk"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Allow,
    Ask,
    Deny,
}

impl Kind {
    const ALL: [Self; 3] = [Self::Allow, Self::Ask, Self::Deny];

    fn key(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Ask => "ask",
            Self::Deny => "deny",
        }
    }

    fn name(self) -> String {
        match self {
            Self::Allow => t!("panel.allow"),
            Self::Ask => t!("panel.ask"),
            Self::Deny => t!("panel.deny"),
        }
        .into_owned()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Rule {
    kind: Kind,
    text: String,
    scope: Scope,
}

/// Un ajuste con un solo valor, y de quién es.
#[derive(Clone, Debug, Default, PartialEq)]
struct Setting {
    value: Option<Value>,
    scope: Scope,
}

impl Setting {
    /// El de la persona rige sobre el del equipo. Uno nuevo parte solo para ella.
    fn read(files: &Files, path: &[&str]) -> Self {
        let shared = files.get(Scope::Shared, path);
        let mine = files.get(Scope::Mine, path);
        Self {
            value: mine.or(shared).cloned(),
            scope: if mine.is_none() && shared.is_some() {
                Scope::Shared
            } else {
                Scope::Mine
            },
        }
    }

    fn text(&self) -> Option<&str> {
        self.value.as_ref()?.as_str()
    }
}

#[derive(Debug, Default)]
pub struct Permissions {
    seen: Files,
    model: Setting,
    language: Setting,
    mode: Setting,
    rules: Vec<Rule>,
    /// La regla que se está agregando.
    new: Option<Rule>,
}

fn rules(files: &Files) -> Vec<Rule> {
    let mut rules = Vec::new();
    for scope in Scope::ALL {
        for kind in Kind::ALL {
            let list = files.get(scope, &["permissions", kind.key()]);
            let list = list.and_then(Value::as_array);
            rules.extend(list.into_iter().flatten().filter_map(|rule| {
                Some(Rule {
                    kind,
                    text: rule.as_str()?.to_owned(),
                    scope,
                })
            }));
        }
    }
    rules
}

impl Permissions {
    pub fn load(&mut self, files: &Files) {
        self.seen = files.clone();
        self.model = Setting::read(files, MODEL);
        self.language = Setting::read(files, LANGUAGE);
        self.mode = Setting::read(files, MODE);
        self.rules = rules(files);
        self.new = None;
    }

    fn edits(&self) -> [(Scope, Vec<Edit>); 2] {
        let mut all = Scope::ALL.map(|scope| (scope, Vec::new()));
        let mut add = |scope: Scope, edit| all[scope as usize].1.push(edit);
        for (path, now) in [
            (MODEL, &self.model),
            (LANGUAGE, &self.language),
            (MODE, &self.mode),
        ] {
            let before = Setting::read(&self.seen, path);
            let nothing = before.value.is_none() && now.value.is_none();
            if before == *now || nothing {
                continue;
            }
            let mut set = |scope, now| {
                let edit = Edit::Set {
                    path: path.to_vec(),
                    was: self.seen.get(scope, path).cloned(),
                    now,
                };
                add(scope, edit);
            };
            set(now.scope, now.value.clone());
            if before.scope != now.scope {
                set(before.scope, None);
            }
        }
        let before = rules(&self.seen);
        let mut item = |rule: &Rule, present| {
            let edit = Edit::Item {
                path: vec!["permissions", rule.kind.key()],
                text: rule.text.clone(),
                present,
            };
            add(rule.scope, edit);
        };
        for rule in before.iter().filter(|rule| !self.rules.contains(rule)) {
            item(rule, false);
        }
        for rule in self.rules.iter().filter(|rule| !before.contains(rule)) {
            item(rule, true);
        }
        all
    }

    pub fn is_dirty(&self) -> bool {
        self.edits().iter().any(|(_, edits)| !edits.is_empty())
            || self.new.as_ref().is_some_and(|new| !new.text.is_empty())
    }

    /// Devuelve un aviso si los ajustes de la persona ya están en un commit.
    pub fn save(&mut self, root: &Path, force: bool) -> Result<Option<String>, EditError> {
        // Una regla escrita y sin agregar también es algo que la persona quiere guardar.
        self.add_new();
        files::save(root, self.edits(), force)
    }

    fn add_new(&mut self) {
        if let Some(mut new) = self.new.take() {
            new.text = new.text.trim().to_owned();
            if !new.text.is_empty() && !self.rules.contains(&new) {
                self.rules.push(new);
            }
        }
    }

    pub fn show(&mut self, ui: &mut Ui) {
        let is_wide = ui.available_width() > 820.0;
        if is_wide {
            ui.columns(2, |columns| {
                columns[0].set_max_width(columns[0].available_width() - 16.0);
                self.settings(&mut columns[0]);
                self.rules(&mut columns[1]);
            });
        } else {
            self.settings(ui);
            ui.add_space(16.0);
            self.rules(ui);
        }
    }

    fn settings(&mut self, ui: &mut Ui) {
        style::heading(ui, t!("panel.how_claude_works"));
        ui.add_space(6.0);
        let modes = MODES.map(|mode| (mode, mode_name(mode)));
        let modes: Vec<_> = modes
            .iter()
            .map(|(mode, name)| (*mode, &name[..]))
            .collect();
        for (id, title, path, options, setting, free) in [
            (
                "modelo",
                t!("panel.model"),
                MODEL,
                &MODELS[..],
                &mut self.model,
                true,
            ),
            (
                "idioma de claude",
                t!("panel.language"),
                LANGUAGE,
                &LANGUAGES[..],
                &mut self.language,
                true,
            ),
            (
                "modo",
                t!("panel.mode"),
                MODE,
                &modes[..],
                &mut self.mode,
                false,
            ),
        ] {
            ui.horizontal(|ui| {
                ui.label(style::strong(title.clone()));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let names = Scope::ALL.map(scope_name);
                    let current = Some(setting.scope as usize);
                    let chosen = ui.push_id(id, |ui| {
                        style::small_choices(ui, &[&names[0], &names[1]], current)
                    });
                    if let Some(index) = chosen.inner {
                        setting.scope = Scope::ALL[index];
                    }
                });
            });
            value_choice(ui, id, &title, options, setting, free);
            let both = Scope::ALL.map(|scope| self.seen.get(scope, path));
            if let [Some(shared), Some(_)] = both {
                let shared = shared.as_str().map_or(shared.to_string(), str::to_owned);
                let name = options.iter().find(|(value, _)| *value == shared);
                let shared = name.map_or(&shared[..], |(_, name)| *name);
                ui.label(t!("panel.both_scopes", value = shared));
            }
            ui.add_space(10.0);
        }
    }

    fn rules(&mut self, ui: &mut Ui) {
        style::card(ui, |ui| {
            ui.horizontal(|ui| {
                style::heading(ui, t!("panel.rules"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let add = style::secondary(ui, t!("panel.add_rule"));
                    if add.clicked() && self.new.is_none() {
                        self.new = Some(Rule {
                            kind: Kind::Allow,
                            text: String::new(),
                            scope: Scope::Shared,
                        });
                    }
                });
            });
            if self.rules.is_empty() && self.new.is_none() {
                ui.label(t!("panel.no_rules"));
            }
            let mut removed = None;
            for (index, rule) in self.rules.iter_mut().enumerate() {
                ui.push_id(index, |ui| {
                    if rule_row(ui, rule) {
                        removed = Some(index);
                    }
                    ui.separator();
                });
            }
            if let Some(index) = removed {
                self.rules.remove(index);
            }
            self.new_rule(ui);
            let before = rules(&self.seen);
            let is_new = |rule: &&Rule| !before.contains(rule);
            let new = self.rules.iter().chain(&self.new).filter(is_new);
            if new
                .into_iter()
                .any(|rule| rule.kind == Kind::Allow && rule.scope == Scope::Shared)
            {
                ui.label(t!("panel.shared_allow"));
            }
        });
    }

    fn new_rule(&mut self, ui: &mut Ui) {
        let Some(new) = &mut self.new else { return };
        let mut done = false;
        let names = Kind::ALL.map(Kind::name);
        let names = [&names[0][..], &names[1], &names[2]];
        if let Some(kind) = style::choices(ui, &names, Some(new.kind as usize)) {
            new.kind = Kind::ALL[kind];
        }
        let label = t!("panel.rule");
        let field = style::labeled_field(ui, "regla", label, &mut new.text, "Bash(npm test *)");
        if field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
            done = true;
        }
        let mut cancel = false;
        ui.horizontal(|ui| {
            scope_choice(ui, &mut new.scope);
            done |= style::secondary(ui, t!("panel.add")).clicked();
            cancel = style::secondary(ui, t!("confirm.cancel")).clicked();
        });
        if done {
            self.add_new();
        } else if cancel {
            self.new = None;
        }
    }
}

/// Devuelve si la persona la quita.
fn rule_row(ui: &mut Ui, rule: &mut Rule) -> bool {
    let color = match rule.kind {
        Kind::Allow => colors().ok,
        Kind::Ask => colors().warn,
        Kind::Deny => colors().error,
    };
    ui.horizontal(|ui| {
        ui.colored_label(color, rule.kind.name());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let label = t!("panel.remove_rule", rule = rule.text);
            let remove = style::icon_button(ui, "×", &label).clicked();
            let scope = scope_name(rule.scope);
            let change = style::secondary(ui, scope);
            if change.on_hover_text(t!("panel.change_scope")).clicked() {
                rule.scope = rule.scope.other();
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(egui::Label::new(style::code(&rule.text)).truncate())
                    .on_hover_text(&rule.text);
            });
            remove
        })
        .inner
    })
    .inner
}

fn scope_name(scope: Scope) -> String {
    match scope {
        Scope::Shared => t!("panel.shared"),
        Scope::Mine => t!("panel.only_me"),
    }
    .into_owned()
}

fn scope_choice(ui: &mut Ui, scope: &mut Scope) {
    let names = Scope::ALL.map(scope_name);
    if let Some(index) = style::choices(ui, &[&names[0], &names[1]], Some(*scope as usize)) {
        *scope = Scope::ALL[index];
    }
}

/// La lista de valores. `free` agrega la opción de escribir otro.
fn value_choice(
    ui: &mut Ui,
    id: &'static str,
    label: &str,
    options: &[(&str, &str)],
    setting: &mut Setting,
    free: bool,
) {
    let default = t!("panel.default_value");
    let other = t!("panel.other_value");
    let raw = setting.value.as_ref().map(|value| match value {
        Value::String(text) => text.clone(),
        value => value.to_string(),
    });
    let known = options
        .iter()
        .find(|(value, _)| Some(*value) == setting.text())
        .map(|(_, name)| *name);
    let writing = egui::Id::unique((id, "otro"));
    let mut is_writing = ui.data(|data| data.get_temp(writing)).unwrap_or(false);
    let current = match (&raw, known) {
        _ if is_writing => &other[..],
        (_, Some(name)) => name,
        (Some(raw), None) => raw,
        (None, None) => &default,
    };
    let mut names = vec![&default[..]];
    names.extend(options.iter().map(|(_, name)| *name));
    if free {
        names.push(&other);
    }
    if let Some(index) = style::select(ui, id, label, current, &names) {
        is_writing = index > options.len();
        setting.value = match index {
            0 => None,
            index if is_writing || index > options.len() => setting.value.take(),
            index => Some(options[index - 1].0.into()),
        };
    }
    if is_writing {
        let mut text = setting.text().unwrap_or_default().to_owned();
        if style::field(ui, id, &mut text, label).changed() {
            setting.value = (!text.trim().is_empty()).then(|| text.trim().into());
        }
    }
    ui.data_mut(|data| data.insert_temp(writing, is_writing));
}

pub fn mode_name(mode: &str) -> String {
    match mode {
        "default" => t!("panel.mode_default"),
        "acceptEdits" => t!("panel.mode_accept_edits"),
        "plan" => t!("panel.mode_plan"),
        _ => t!("panel.mode_dont_ask"),
    }
    .into_owned()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn opened(shared: &str, mine: &str) -> (tempfile::TempDir, Permissions) {
        let dir = tempfile::tempdir().unwrap();
        for (scope, text) in [(Scope::Shared, shared), (Scope::Mine, mine)] {
            crate::core::config_file::write(&files::path(dir.path(), scope), text).unwrap();
        }
        let mut permissions = Permissions::default();
        permissions.load(&Files::read(dir.path()));
        assert!(!permissions.is_dirty());
        (dir, permissions)
    }

    #[test]
    fn a_setting_moves_from_the_team_to_the_person() {
        let (dir, mut permissions) = opened(r#"{"model": "opus", "x": 1}"#, "{}");
        assert_eq!(permissions.model.scope, Scope::Shared);
        assert_eq!(permissions.language.scope, Scope::Mine);
        permissions.model.scope = Scope::Mine;
        permissions.language.scope = Scope::Shared;
        permissions.save(dir.path(), false).unwrap();
        let files = Files::read(dir.path());
        assert_eq!(Value::from(files.shared), json!({"x": 1}));
        assert_eq!(Value::from(files.mine), json!({"model": "opus"}));
    }

    #[test]
    fn rules_are_added_and_removed_one_by_one() {
        let shared = r#"{"permissions": {"allow": ["a", "b"], "x": 1}}"#;
        let (dir, mut permissions) = opened(shared, r#"{"permissions": {"deny": ["c"]}}"#);
        permissions.rules.retain(|rule| rule.text != "a");
        permissions.rules[1].scope = Scope::Shared;
        permissions.new = Some(Rule {
            kind: Kind::Ask,
            text: " d ".into(),
            scope: Scope::Mine,
        });
        permissions.save(dir.path(), false).unwrap();
        let files = Files::read(dir.path());
        assert_eq!(
            Value::from(files.shared),
            json!({"permissions": {"allow": ["b"], "x": 1, "deny": ["c"]}})
        );
        assert_eq!(files.mine["permissions"]["ask"], json!(["d"]));
        assert!(files.mine["permissions"].get("deny").is_none());
    }

    #[test]
    fn with_both_the_personal_one_is_shown_and_edited() {
        let (dir, mut permissions) = opened(r#"{"model": "opus"}"#, r#"{"model": "haiku"}"#);
        assert_eq!(permissions.model.text(), Some("haiku"));
        permissions.model.value = Some("sonnet".into());
        permissions.save(dir.path(), false).unwrap();
        let files = Files::read(dir.path());
        assert_eq!(files.shared["model"], "opus");
        assert_eq!(files.mine["model"], "sonnet");
    }
}
