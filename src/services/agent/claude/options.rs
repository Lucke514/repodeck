//! Cómo se le dice a Claude Code lo que se eligió, y lo que ya define el workspace.

use std::path::Path;

use serde_json::Value;

use crate::core::claude_settings;
use crate::services::agent::{Catalog, Effort, Mode, ModelChoice, Options};

/// Los modelos que se ofrecen, con el alias que entiende Claude Code. Todos aceptan cualquier
/// esfuerzo.
pub fn catalog() -> Catalog {
    let models = [
        ("opus", "Opus"),
        ("sonnet", "Sonnet"),
        ("haiku", "Haiku"),
        ("fable", "Fable"),
    ];
    let models = models.map(|(id, name)| ModelChoice {
        id: id.to_owned(),
        name: Some(name.to_owned()),
        efforts: Effort::ALL.to_vec(),
    });
    Catalog {
        models: models.into(),
    }
}

fn mode_code(mode: Mode) -> &'static str {
    match mode {
        Mode::Ask => "default",
        Mode::AcceptEdits => "acceptEdits",
        Mode::Plan => "plan",
        Mode::Auto => "auto",
    }
}

/// El modo que nunca pregunta no se reconoce: su documentación lo reserva para equipos aislados.
pub fn mode_from_code(code: &str) -> Option<Mode> {
    if code == "manual" {
        return Some(Mode::Ask);
    }
    Mode::ALL.into_iter().find(|mode| mode_code(*mode) == code)
}

/// Las opciones de `claude` para lo que se eligió.
pub fn arguments(options: &Options) -> Vec<String> {
    let mut arguments = Vec::new();
    let mut add = |flag: &str, value: Option<&str>| {
        arguments.extend(value.map(|value| [flag.to_owned(), value.to_owned()]));
    };
    add("--model", options.model.as_deref());
    add("--effort", options.effort.map(Effort::code));
    add("--permission-mode", options.mode.map(mode_code));
    arguments.concat()
}

/// Lo que dicen los ajustes de Claude Code en el workspace.
pub fn defaults(root: &Path) -> Options {
    let mut found = Options::default();
    for file in ["settings.local.json", "settings.json"] {
        let path = root.join(".claude").join(file);
        let settings = Value::from(claude_settings::read_object(&path).unwrap_or_default());
        found = found.or(Options {
            model: settings["model"].as_str().map(str::to_owned),
            effort: settings["effortLevel"].as_str().and_then(Effort::from_code),
            mode: settings["permissions"]["defaultMode"]
                .as_str()
                .and_then(mode_from_code),
        });
    }
    found
}

/// Si `id`, como `claude-opus-5-6`, es el modelo que nombra este alias.
pub fn is_model(id: &str, alias: &str) -> bool {
    id == alias || id.split('-').any(|part| part == alias)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_was_chosen_is_passed() {
        assert!(arguments(&Options::default()).is_empty());
        let chosen = Options {
            model: Some("sonnet".into()),
            effort: None,
            mode: Some(Mode::Ask),
        };
        assert_eq!(
            arguments(&chosen),
            ["--model", "sonnet", "--permission-mode", "default"]
        );
        let other = Options {
            model: Some("opus".into()),
            effort: Some(Effort::Max),
            mode: None,
        };
        let both = chosen.or(other);
        assert_eq!(both.model.as_deref(), Some("sonnet"));
        assert_eq!(both.effort, Some(Effort::Max));
    }

    #[test]
    fn the_mode_that_never_asks_is_unknown_here() {
        assert_eq!(mode_from_code("bypassPermissions"), None);
        assert_eq!(mode_from_code("manual"), Some(Mode::Ask));
    }

    #[test]
    fn an_alias_matches_its_model() {
        assert!(is_model("claude-opus-5-6", "opus"));
        assert!(!is_model("claude-sonnet-5-6", "opus"));
        assert!(is_model("sonnet", "sonnet"));
    }
}
