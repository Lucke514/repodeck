//! Cómo se le dice a Codex lo que se eligió, y cómo se leen sus modelos.

use serde_json::Value;

use crate::services::agent::{Catalog, Effort, Mode, ModelChoice, Options};

/// Los permisos que se ofrecen: Codex no tiene un modo que solo planifique.
pub const MODES: [Mode; 3] = [Mode::Ask, Mode::AcceptEdits, Mode::Auto];

/// El que deja sin aislar al agente no se pide nunca.
fn mode_arguments(mode: Mode) -> &'static [&'static str] {
    match mode {
        // `Plan` no se ofrece: si llega, rige el que menos deja hacer.
        Mode::Ask | Mode::Plan => &["-s", "read-only", "-a", "on-request"],
        Mode::AcceptEdits => &["-s", "workspace-write", "-a", "on-request"],
        Mode::Auto => &["--approve-for-me"],
    }
}

/// Las opciones de `codex` para lo que se eligió.
pub fn arguments(options: &Options) -> Vec<String> {
    let mut arguments = Vec::new();
    if let Some(model) = &options.model {
        arguments.extend(["-m".to_owned(), model.clone()]);
    }
    if let Some(effort) = options.effort {
        let effort = format!("model_reasoning_effort=\"{}\"", effort.code());
        arguments.extend(["-c".to_owned(), effort]);
    }
    let mode = options.mode.map(mode_arguments).unwrap_or_default();
    arguments.extend(mode.iter().map(|argument| (*argument).to_owned()));
    arguments
}

/// Los modelos de `codex debug models` que Codex muestra en su lista, con los esfuerzos que
/// RepoDeck conoce. Vacío, si no se entiende.
pub fn catalog(json: &[u8]) -> Catalog {
    let said: Value = serde_json::from_slice(json).unwrap_or_default();
    let models = said["models"].as_array().into_iter().flatten();
    let listed = models.filter(|model| model["visibility"] == "list");
    let models = listed.filter_map(|model| {
        let efforts = model["supported_reasoning_levels"].as_array();
        let efforts = efforts.into_iter().flatten();
        Some(ModelChoice {
            id: model["slug"].as_str()?.to_owned(),
            name: model["display_name"].as_str().map(str::to_owned),
            efforts: efforts
                .filter_map(|level| level["effort"].as_str().and_then(Effort::from_code))
                .collect(),
        })
    });
    Catalog {
        models: models.collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_combination_leaves_codex_without_limits() {
        let models = [None, Some("gpt".to_owned())];
        let efforts = std::iter::once(None).chain(Effort::ALL.map(Some));
        for effort in efforts {
            for mode in std::iter::once(None).chain(Mode::ALL.map(Some)) {
                for model in models.clone() {
                    let options = Options {
                        model,
                        effort,
                        mode,
                    };
                    let said = arguments(&options).join(" ");
                    assert!(!said.contains("danger"), "{said}");
                }
            }
        }
    }

    #[test]
    fn what_was_chosen_is_passed() {
        assert!(arguments(&Options::default()).is_empty());
        let chosen = Options {
            model: Some("gpt".into()),
            effort: Some(Effort::High),
            mode: Some(Mode::AcceptEdits),
        };
        assert_eq!(
            arguments(&chosen).join(" "),
            "-m gpt -c model_reasoning_effort=\"high\" -s workspace-write -a on-request"
        );
    }

    #[test]
    fn only_listed_models_and_known_efforts_are_offered() {
        let json = br#"{"models":[
            {"slug":"b","display_name":"B","visibility":"list",
             "supported_reasoning_levels":[{"effort":"low"},{"effort":"ultra"},{"effort":"max"}]},
            {"slug":"oculto","visibility":"hide"},
            {"slug":"a","visibility":"list"}]}"#;
        let models = catalog(json).models;
        let ids: Vec<_> = models.iter().map(|model| model.id.as_str()).collect();
        assert_eq!(ids, ["b", "a"]);
        assert_eq!(models[0].efforts, [Effort::Low, Effort::Max]);
        assert_eq!(catalog(b"no es JSON"), Catalog::default());
    }
}
