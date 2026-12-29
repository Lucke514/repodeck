//! Cómo se le dice a Antigravity lo que se eligió, y cómo informa su modo.

use serde_json::{Map, Value};

use crate::services::agent::{Catalog, Mode, ModelChoice, Options};

/// Los modelos de `agy models`, uno por línea: identificador, tabulador y nombre. El esfuerzo es
/// parte del modelo.
pub fn catalog(output: &[u8]) -> Catalog {
    let output = String::from_utf8_lossy(output);
    let models = output.lines().filter_map(|line| {
        let (id, name) = line.split_once('\t')?;
        Some(ModelChoice {
            id: id.trim().to_owned(),
            name: Some(name.trim().to_owned()),
            efforts: Vec::new(),
        })
    });
    Catalog {
        models: models.collect(),
    }
}

/// Cómo se llama cada modo. El normal, que pregunta antes de los comandos, no tiene nombre.
fn mode_code(mode: Mode) -> Option<&'static str> {
    match mode {
        Mode::Ask => None,
        Mode::AcceptEdits => Some("accept-edits"),
        Mode::Plan => Some("plan"),
        Mode::Auto => Some("auto"),
    }
}

/// El modo que informa.
pub fn mode_from_code(code: &str) -> Option<Mode> {
    let mut modes = Mode::ALL.into_iter();
    modes.find(|mode| mode_code(*mode) == Some(code))
}

/// Las opciones de `agy` para lo que se eligió. La que deja actuar sin ningún permiso no se pide
/// nunca.
pub fn arguments(options: &Options) -> Vec<String> {
    let mut arguments = Vec::new();
    // El esfuerzo es parte del modelo: con uno elegido no se pasa aparte.
    if let Some(model) = &options.model {
        arguments.extend(["--model".to_owned(), model.clone()]);
    } else if let Some(effort) = options.effort {
        arguments.extend(["--effort".to_owned(), effort.code().to_owned()]);
    }
    if let Some(code) = options.mode.and_then(mode_code) {
        arguments.extend(["--mode".to_owned(), code.to_owned()]);
    }
    arguments
}

/// Lo que solo se puede pedir en sus ajustes. Con cualquier permiso elegido, lo que ese modo no
/// apruebe se pregunta, y también todo si el modo no está disponible.
pub fn settings(options: &Options) -> Map<String, Value> {
    let mut settings = Map::new();
    if let Some(mode) = options.mode {
        settings.insert("toolPermission".into(), "request-review".into());
        if mode == Mode::Ask {
            settings.insert("agentMode".into(), "".into());
        }
    }
    settings
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::agent::Effort;

    #[test]
    fn no_combination_leaves_antigravity_without_limits() {
        let models = [None, Some("gemini-a".to_owned())];
        let efforts = Effort::ALL.map(Some).into_iter().chain([None]);
        for effort in efforts {
            for mode in Mode::ALL.map(Some).into_iter().chain([None]) {
                for model in models.clone() {
                    let options = Options {
                        model,
                        effort,
                        mode,
                    };
                    let said = arguments(&options).join(" ");
                    let said = format!("{said} {}", Value::from(settings(&options)));
                    for never in ["dangerously", "always-proceed"] {
                        assert!(!said.contains(never), "{said}");
                    }
                }
            }
        }
    }

    #[test]
    fn what_was_chosen_is_passed() {
        assert!(arguments(&Options::default()).is_empty());
        assert!(settings(&Options::default()).is_empty());
        let mut chosen = Options {
            model: Some("gemini-a".into()),
            effort: Some(Effort::High),
            mode: Some(Mode::AcceptEdits),
        };
        assert_eq!(
            arguments(&chosen).join(" "),
            "--model gemini-a --mode accept-edits"
        );
        let without_model = Options {
            model: None,
            ..chosen
        };
        assert_eq!(
            arguments(&without_model).join(" "),
            "--effort high --mode accept-edits"
        );
        assert_eq!(settings(&chosen)["toolPermission"], "request-review");
        assert_eq!(settings(&chosen).get("agentMode"), None);
        chosen.mode = Some(Mode::Ask);
        assert!(!arguments(&chosen).contains(&"--mode".to_owned()));
        assert_eq!(settings(&chosen)["toolPermission"], "request-review");
        assert_eq!(settings(&chosen)["agentMode"], "");
    }

    #[test]
    fn each_line_of_the_list_is_a_model() {
        let read = catalog(b"m-low\tM (Low)\n\nFetching...\nm-high\tM (High)\n");
        let said: Vec<_> = read
            .models
            .iter()
            .map(|model| (&*model.id, model.name.as_deref(), model.efforts.len()))
            .collect();
        assert_eq!(
            said,
            [
                ("m-low", Some("M (Low)"), 0),
                ("m-high", Some("M (High)"), 0)
            ]
        );
    }

    #[test]
    fn every_offered_mode_is_understood_back() {
        for mode in Mode::ALL {
            if let Some(code) = mode_code(mode) {
                assert_eq!(mode_from_code(code), Some(mode));
            }
        }
        assert_eq!(mode_from_code("otro"), None);
    }
}
