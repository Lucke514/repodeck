//! El modelo, el esfuerzo y el contexto usado, que Claude Code solo le entrega al comando de la
//! línea de estado. RepoDeck pone uno que guarda esos datos en un archivo suyo y después corre el
//! de la persona, si tiene.

use std::io;
use std::path::Path;

use serde_json::{Value, json};

use crate::core::claude_settings;
use crate::services::agent::status_line::{StateFile, percentage, quote, text};
use crate::services::agent::{Effort, Facts, Model};

/// La línea de estado de una sesión, con el archivo donde deja los datos.
#[derive(Debug)]
pub struct StatusLine {
    state: StateFile,
}

impl StatusLine {
    pub fn new() -> io::Result<Self> {
        let state = StateFile::new()?;
        Ok(Self { state })
    }

    /// El ajuste `statusLine` para esta sesión, que conserva el de la persona.
    pub fn setting(&self, own: Option<Value>) -> Value {
        let file = quote(&self.state.path().display().to_string());
        let command = own.as_ref().and_then(|own| own["command"].as_str());
        let command = match command {
            Some(command) => format!("tee {file} | {{\n{command}\n}}"),
            None => format!("cat > {file}"),
        };
        let mut setting = own.unwrap_or_else(|| json!({ "type": "command" }));
        setting["command"] = command.into();
        setting
    }

    /// Los datos, si cambiaron desde la última vez.
    pub fn changed(&mut self) -> Option<Facts> {
        self.state.changed().map(|data| facts(&data))
    }
}

fn facts(data: &Value) -> Facts {
    let model = &data["model"];
    Facts {
        session: text(&data["session_id"]),
        name: text(&data["session_name"]),
        model: text(&model["id"]).map(|id| Model {
            name: text(&model["display_name"]).unwrap_or_else(|| id.clone()),
            id,
        }),
        effort: data["effort"]["level"].as_str().and_then(Effort::from_code),
        context: percentage(&data["context_window"]["used_percentage"]),
    }
}

/// La línea de estado que la persona tendría en `cwd` sin RepoDeck.
pub fn own(cwd: &Path, personal: Option<&Path>) -> Option<Value> {
    let project = cwd.join(".claude");
    let files = [
        Some(project.join("settings.local.json")),
        Some(project.join("settings.json")),
        personal.map(|personal| personal.join("settings.json")),
    ];
    files
        .into_iter()
        .flatten()
        .filter_map(|file| {
            claude_settings::read_object(&file)
                .ok()?
                .remove("statusLine")
        })
        .next()
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};

    use super::*;

    /// Lo que entregó Claude Code 2.1.358, recortado.
    const SENT: &str = r#"{"session_id":"1111","session_name":"mi nombre","effort":{"level":"high"},
        "model":{"id":"claude-opus-5-6","display_name":"Opus 5.6"},
        "context_window":{"context_window_size":1000000,"used_percentage":41.6}}"#;

    /// Corre el comando como lo hace Claude Code y entrega lo que se vería.
    fn shown(setting: &Value) -> String {
        let mut shell = Command::new("/bin/sh")
            .args(["-c", setting["command"].as_str().unwrap()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = shell.stdin.take().unwrap();
        stdin.write_all(SENT.as_bytes()).unwrap();
        drop(stdin);
        String::from_utf8(shell.wait_with_output().unwrap().stdout).unwrap()
    }

    #[test]
    fn keeps_the_data_and_the_line_of_the_person() {
        let mut line = StatusLine::new().unwrap();
        assert_eq!(line.changed(), None);
        assert_eq!(shown(&line.setting(None)), "");
        let facts = line.changed().unwrap();
        assert_eq!(
            facts,
            Facts {
                session: Some("1111".into()),
                name: Some("mi nombre".into()),
                model: Some(Model {
                    id: "claude-opus-5-6".into(),
                    name: "Opus 5.6".into()
                }),
                effort: Some(Effort::High),
                context: Some(42),
            }
        );
        assert_eq!(line.changed(), None);

        // La de la persona lee los mismos datos y conserva sus otras opciones.
        let own = json!({"type": "command", "command": "grep -c session_name # mía", "padding": 2});
        let setting = line.setting(Some(own));
        assert_eq!(shown(&setting), "1\n");
        assert_eq!(setting["padding"], 2);

        let folder = line.state.path().parent().unwrap().to_owned();
        drop(line);
        assert!(!folder.exists());
    }

    #[test]
    fn the_nearest_settings_win() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, home) = (dir.path().join("api"), dir.path().join("casa"));
        assert_eq!(own(&repo, Some(&home)), None);
        let write = |path: PathBuf, command: &str| {
            let text = json!({ "statusLine": { "command": command } }).to_string();
            crate::core::config_file::write(&path, &text).unwrap();
        };
        write(home.join("settings.json"), "persona");
        assert_eq!(own(&repo, Some(&home)).unwrap()["command"], "persona");
        write(repo.join(".claude/settings.json"), "repo");
        assert_eq!(own(&repo, Some(&home)).unwrap()["command"], "repo");
    }

    #[test]
    fn an_older_version_leaves_what_it_does_not_say_empty() {
        assert_eq!(facts(&json!({})), Facts::default());
        assert_eq!(
            facts(&json!({"effort": {"level": "nuevo"}})),
            Facts::default()
        );
    }
}
