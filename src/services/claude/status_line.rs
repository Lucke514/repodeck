//! El modelo, el esfuerzo y el contexto usado, que Claude Code solo le entrega al comando de la
//! línea de estado. RepoDeck pone uno que guarda esos datos en un archivo suyo y después corre el
//! de la persona, si tiene.

use std::fs;
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::{Value, json};

use super::options::Effort;
use crate::core::claude_settings;

/// Lo que informa Claude Code de la sesión.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    /// Cambia si la persona parte otra conversación en la misma sesión, por ejemplo con `/clear`.
    pub session: Option<String>,
    /// El nombre que la persona le puso con `/rename`.
    pub name: Option<String>,
    pub model: Option<Model>,
    pub effort: Option<Effort>,
    /// Porcentaje.
    pub context: Option<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    pub id: String,
    /// Como lo escribe Claude Code: «Opus 5.6».
    pub name: String,
}

/// El archivo donde quedan los datos. Se borra al soltarlo.
#[derive(Debug)]
pub struct StatusLine {
    folder: PathBuf,
    read_at: Option<SystemTime>,
}

impl StatusLine {
    /// `name` no se repite entre sesiones.
    pub fn new(name: &str) -> io::Result<Self> {
        let folder = std::env::temp_dir().join(format!("repodeck-{name}"));
        // Solo para esta persona: el equipo puede tener otras cuentas.
        fs::DirBuilder::new().mode(0o700).create(&folder)?;
        Ok(Self {
            folder,
            read_at: None,
        })
    }

    fn file(&self) -> PathBuf {
        self.folder.join("estado.json")
    }

    /// El ajuste `statusLine` para esta sesión, que conserva el de la persona.
    pub fn setting(&self, own: Option<Value>) -> Value {
        let file = quote(&self.file().display().to_string());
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
        let written = fs::metadata(self.file()).and_then(|file| file.modified());
        let written = written.ok()?;
        if self.read_at == Some(written) {
            return None;
        }
        // Si se está escribiendo, no se entiende todavía: se vuelve a leer después.
        let data = serde_json::from_slice(&fs::read(self.file()).ok()?).ok()?;
        self.read_at = Some(written);
        Some(facts(&data))
    }
}

impl Drop for StatusLine {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.file());
        let _ = fs::remove_dir(&self.folder);
    }
}

fn facts(data: &Value) -> Facts {
    let text = |value: &Value| {
        let text = value.as_str().map(str::trim);
        text.filter(|text| !text.is_empty()).map(str::to_owned)
    };
    let model = &data["model"];
    Facts {
        session: text(&data["session_id"]),
        name: text(&data["session_name"]),
        model: text(&model["id"]).map(|id| Model {
            name: text(&model["display_name"]).unwrap_or_else(|| id.clone()),
            id,
        }),
        effort: data["effort"]["level"].as_str().and_then(Effort::from_code),
        context: data["context_window"]["used_percentage"]
            .as_f64()
            .map(|used| used.round().clamp(0.0, 100.0) as u8),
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

/// Un texto para el shell, sin que lo interprete.
fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

#[cfg(test)]
mod tests {
    use std::io::Write;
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
        let mut line = StatusLine::new(&format!("prueba-{}", std::process::id())).unwrap();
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

        let folder = line.folder.clone();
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
