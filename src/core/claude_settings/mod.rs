//! Los ajustes de Claude Code de una carpeta, y los del workspace que recibe cada repo.
//!
//! Claude Code lee los ajustes solo de la carpeta donde parte la sesión: dentro de un repo no ve
//! los del workspace. RepoDeck se los pasa al abrirla, sin tocar los archivos del repo.

mod edit;

use std::path::{Path, PathBuf};

use rust_i18n::t;
use serde_json::{Map, Value, json};

use crate::core::config_file;

pub use edit::{Edit, EditError, apply};
pub(crate) use edit::{find, input};

type Object = Map<String, Value>;

/// Lo que un repo hereda tal cual del workspace. La atribución va aparte, por sus tres partes.
const INHERITED: [&str; 2] = ["model", "language"];

const ATTRIBUTION: &str = "attribution";
/// La forma antigua de apagar la atribución de commits y de PR.
const OLD_ATTRIBUTION: &str = "includeCoAuthoredBy";

/// El complemento de Claude Code que lee `AGENTS.md`, con su id anterior y el actual. El anterior
/// lo entienden todas las versiones.
const AGENTS_PLUGIN: [&str; 2] = ["agents-md@builtin", "cc-plugin-agents-md@builtin"];

/// Los ajustes de una carpeta: los de la persona (`settings.local.json`), que mandan, y los
/// compartidos (`settings.json`).
#[derive(Debug, Default)]
pub struct Settings {
    layers: [Object; 2],
}

impl Settings {
    pub fn read(dir: &Path) -> Result<Self, String> {
        let file = |name| read_object(&dir.join(".claude").join(name));
        Ok(Self {
            layers: [file("settings.local.json")?, file("settings.json")?],
        })
    }

    fn get(&self, key: &str) -> Option<&Value> {
        self.layers.iter().find_map(|layer| layer.get(key))
    }

    /// Las partes de la atribución que alguien definió: `commit`, `pr` y `sessionUrl`.
    fn attribution(&self) -> Object {
        let mut parts = Object::new();
        for layer in self.layers.iter().rev() {
            match layer.get(ATTRIBUTION) {
                Some(Value::Object(own)) => parts.extend(own.clone()),
                Some(Value::Bool(false)) => {
                    hide_commit_and_pr(&mut parts);
                    parts.insert("sessionUrl".into(), false.into());
                }
                _ => {}
            }
        }
        let hidden = self.get(OLD_ATTRIBUTION) == Some(&Value::Bool(false));
        if hidden && !parts.contains_key("commit") && !parts.contains_key("pr") {
            hide_commit_and_pr(&mut parts);
        }
        parts
    }

    /// Lo que hereda un repo con sus propios ajustes: solo lo que no define.
    fn missing_in(&self, own: &Self) -> Object {
        let mut missing = Object::new();
        for key in INHERITED {
            if let Some(value) = self.get(key)
                && own.get(key).is_none()
            {
                missing.insert(key.into(), value.clone());
            }
        }
        let defined = own.attribution();
        let mut attribution = self.attribution();
        attribution.retain(|part, _| !defined.contains_key(part));
        if own.get(OLD_ATTRIBUTION).is_some() {
            attribution.retain(|part, _| part != "commit" && part != "pr");
        }
        if !attribution.is_empty() {
            missing.insert(ATTRIBUTION.into(), attribution.into());
        }
        missing
    }
}

/// Los ajustes para `claude --settings` en una sesión dentro de `repo`, vacíos si no hace falta
/// ninguno. `personal` es la carpeta de Claude Code de la persona.
pub fn for_repo(workspace: &Settings, repo: &Path, personal: Option<&Path>) -> Object {
    // Con un archivo mal escrito, Claude Code muestra su propio error al abrir.
    let Ok(own) = Settings::read(repo) else {
        return Object::new();
    };
    let mut settings = workspace.missing_in(&own);
    if only_has_agents(repo) && !personal.is_some_and(chose_instruction_files) {
        let both = json!({ "options": { "instructionFiles": "claude-md-and-agents-md" } });
        settings.insert("pluginConfigs".into(), json!({ AGENTS_PLUGIN[0]: both }));
    }
    settings
}

/// La carpeta de Claude Code de la persona.
pub fn personal_dir() -> Option<PathBuf> {
    std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|| Some(std::env::home_dir()?.join(".claude")))
}

fn hide_commit_and_pr(parts: &mut Object) {
    for part in ["commit", "pr"] {
        parts.insert(part.into(), "".into());
    }
}

/// Un repo con `AGENTS.md` y sin instrucciones propias para Claude. El `CLAUDE.md` del workspace
/// hace que Claude Code deje de leerlo.
fn only_has_agents(repo: &Path) -> bool {
    let has = |names: &[&str]| names.iter().any(|name| repo.join(name).is_file());
    has(&["AGENTS.md", ".claude/AGENTS.md"])
        && !has(&["CLAUDE.md", ".claude/CLAUDE.md", "CLAUDE.local.md"])
}

/// Si la persona ya eligió qué archivos de instrucciones lee Claude, manda su elección.
fn chose_instruction_files(personal: &Path) -> bool {
    let settings = read_object(&personal.join("settings.json")).unwrap_or_default();
    AGENTS_PLUGIN.iter().any(|plugin| {
        settings
            .get("pluginConfigs")
            .is_some_and(|configs| !configs[plugin]["options"]["instructionFiles"].is_null())
    })
}

pub fn read_object(path: &Path) -> Result<Object, String> {
    config_file::read(path)?.map_or_else(|| Ok(Object::new()), |text| parse_object(path, &text))
}

pub fn parse_object(path: &Path, text: &str) -> Result<Object, String> {
    serde_json::from_str(text)
        .map_err(|err| t!("error.read", path = path.display(), err = err).into_owned())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn write(dir: &Path, name: &str, text: &str) {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn settings(shared: &str, personal: &str) -> Settings {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), ".claude/settings.json", shared);
        write(dir.path(), ".claude/settings.local.json", personal);
        Settings::read(dir.path()).unwrap()
    }

    #[test]
    fn personal_settings_win_key_by_key() {
        let both = settings(
            r#"{"model": "opus", "language": "spanish", "attribution": {"commit": "a", "pr": "b"}}"#,
            r#"{"model": "haiku", "attribution": {"pr": "", "sessionUrl": false}}"#,
        );
        assert_eq!(both.get("model"), Some(&json!("haiku")));
        assert_eq!(both.get("language"), Some(&json!("spanish")));
        assert_eq!(
            Value::from(both.attribution()),
            json!({"commit": "a", "pr": "", "sessionUrl": false})
        );
    }

    #[test]
    fn old_formats_mean_the_same_as_the_current_one() {
        let hidden = json!({"commit": "", "pr": "", "sessionUrl": false});
        let off = settings(r#"{"attribution": false}"#, "{}");
        assert_eq!(Value::from(off.attribution()), hidden);

        let old = settings(r#"{"includeCoAuthoredBy": false}"#, "{}");
        assert_eq!(
            Value::from(old.attribution()),
            json!({"commit": "", "pr": ""})
        );
        // El formato actual le gana al antiguo, y lo que no define vuelve al texto normal.
        let mixed = r#"{"includeCoAuthoredBy": false, "attribution": {"commit": "x"}}"#;
        assert_eq!(
            Value::from(settings(mixed, "{}").attribution()),
            json!({"commit": "x"})
        );
        let normal = settings(r#"{"includeCoAuthoredBy": true}"#, "{}");
        assert!(normal.attribution().is_empty());
    }

    #[test]
    fn broken_files_say_where_and_missing_ones_are_empty() {
        let dir = tempfile::tempdir().unwrap();
        assert!(Settings::read(dir.path()).unwrap().get("model").is_none());
        for (text, line) in [
            ("{\n  \"model\": \"opus\",\n}", "line 3"),
            ("{\n  // nota\n  \"model\": \"opus\"\n}", "line 2"),
            ("{\n  \"model\":", "line 2"),
            ("", "line 1"),
        ] {
            write(dir.path(), ".claude/settings.json", text);
            let err = Settings::read(dir.path()).unwrap_err();
            assert!(err.contains("settings.json") && err.contains(line), "{err}");
        }
    }

    #[test]
    fn a_repo_gets_only_what_it_does_not_define() {
        let workspace = settings(
            r#"{"model": "opus", "language": "spanish", "permissions": {"allow": ["Bash"]},
                "attribution": {"commit": "", "pr": "", "sessionUrl": false}}"#,
            "{}",
        );
        let passed = |own: Option<&str>| {
            let repo = tempfile::tempdir().unwrap();
            if let Some(own) = own {
                write(repo.path(), ".claude/settings.json", own);
            }
            Value::from(for_repo(&workspace, repo.path(), None))
        };
        let hidden = json!({"commit": "", "pr": "", "sessionUrl": false});
        assert_eq!(
            passed(None),
            json!({"model": "opus", "language": "spanish", "attribution": hidden})
        );
        assert_eq!(
            passed(Some(
                r#"{"model": "haiku", "attribution": {"commit": "x"}}"#
            )),
            json!({"language": "spanish", "attribution": {"pr": "", "sessionUrl": false}})
        );
        for old in ["true", "false"] {
            let own = format!(r#"{{"includeCoAuthoredBy": {old}, "model": "haiku"}}"#);
            assert_eq!(
                passed(Some(&own)),
                json!({"language": "spanish", "attribution": {"sessionUrl": false}})
            );
        }
        let all = r#"{"attribution": false, "model": "haiku", "language": "french"}"#;
        assert_eq!(passed(Some(all)), json!({}));
        assert_eq!(passed(Some("{,}")), json!({}));
    }

    #[test]
    fn agents_md_is_kept_when_it_is_all_the_repo_has() {
        let home = tempfile::tempdir().unwrap();
        let repo = tempfile::tempdir().unwrap();
        let passed = || for_repo(&Settings::default(), repo.path(), Some(home.path()));
        assert!(passed().is_empty());

        write(repo.path(), "AGENTS.md", "hola");
        let settings = Value::from(passed()).to_string();
        assert!(settings.contains("claude-md-and-agents-md"));

        for plugin in AGENTS_PLUGIN {
            let chosen =
                json!({"pluginConfigs": {plugin: {"options": {"instructionFiles": "claude-md"}}}});
            write(home.path(), "settings.json", &chosen.to_string());
            assert!(passed().is_empty());
        }
        write(home.path(), "settings.json", "{}");
        assert!(!passed().is_empty());

        write(repo.path(), ".claude/CLAUDE.md", "hola");
        assert!(passed().is_empty());
    }
}
