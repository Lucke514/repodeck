//! Un borrador que Claude escribe conversando con la persona: una sugerencia para el workspace, o
//! una skill, un subagente o un script nuevos.
//!
//! La conversación es una sesión normal de Claude Code. Lee el workspace, pero solo puede escribir
//! en una carpeta aparte, y RepoDeck compara esa carpeta con lo que hay. Nada llega al workspace
//! hasta que la persona lo acepta.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use rust_i18n::t;
use serde_json::{Map, Value, json};

use crate::core::claude_settings;
use crate::core::config_file;
use crate::core::diff::{self, Piece};
use crate::core::scripts;
use crate::core::skills::{self, File, Review};
use crate::core::subagents;
use crate::services::agent::claude::launch;

const TURNS: &str = "turnos";
/// Donde Claude explica cada sugerencia, por el nombre de su archivo.
const ABOUT: &str = "resumen.json";

/// Lo único que puede usar esa sesión: leer, buscar, preguntar y escribir archivos.
const TOOLS: &str = "Read,Glob,Grep,Write,Edit,AskUserQuestion";

/// Un borrador que quedó de una vez en que la app se cerró mal se borra después de esto.
const ABANDONED: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// Los archivos que una sugerencia puede cambiar, con su lugar en el workspace.
const SUGGESTED: [(&str, &str); 2] = [
    ("CLAUDE.md", "CLAUDE.md"),
    ("settings.json", ".claude/settings.json"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Goal {
    Suggest,
    Skill,
    Agent,
    /// Los programas que faltan en este computador, para que Claude no los elija.
    Script {
        missing: Vec<&'static str>,
    },
}

/// Una carpeta propia para cada conversación. Desaparece al cerrarla.
#[derive(Debug)]
pub struct Draft {
    pub goal: Goal,
    root: PathBuf,
    /// Lo de esta conversación: el borrador, la copia que se revisa y los avisos de Claude Code.
    home: PathBuf,
    dir: PathBuf,
    /// Lo que había en el workspace al empezar, para no pisar un cambio hecho mientras tanto.
    base: Vec<File>,
    /// Lo que se está cambiando, si ya existía: el nombre de la skill o el archivo.
    pub existing: Option<String>,
}

/// Un archivo que cambia con una sugerencia.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion {
    /// Dentro del workspace.
    pub path: PathBuf,
    /// Lo que hay ahora, y cómo quedaría.
    pub before: String,
    pub after: String,
    /// Qué cambia, en una frase de Claude. Vacío, si no la escribió.
    pub about: String,
    /// Le da permisos a Claude, o le agrega algo que corre solo. Se acepta aparte.
    pub grants: Vec<Grant>,
    /// Por qué no se puede aceptar.
    pub problem: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grant {
    Allow,
    Hooks,
    Mcp,
    Environment,
}

/// Lo que Claude lleva escrito.
#[derive(Debug)]
pub enum Content {
    Empty,
    Suggestions(Vec<Suggestion>),
    Skill(Box<Review>),
    /// El nombre del archivo y su texto: un subagente o un script.
    File {
        name: String,
        text: String,
    },
    /// No sirve todavía, con el motivo.
    Problem(String),
}

impl Draft {
    /// El workspace en que se define.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// `existing` parte de algo que ya está en el workspace.
    pub fn new(
        root: &Path,
        data: &Path,
        goal: Goal,
        existing: Option<&str>,
    ) -> Result<Self, String> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("{}-{number}", std::process::id());
        let drafts = data.join("borradores");
        remove_abandoned(&drafts);
        let home = drafts.join(name);
        let dir = home.join("borrador");
        let fail = |err: io::Error| t!("error.write", path = dir.display(), err = err).into_owned();
        if home.exists() {
            fs::remove_dir_all(&home).map_err(fail)?;
        }
        fs::create_dir_all(&dir).map_err(fail)?;
        let home = fs::canonicalize(&home).map_err(fail)?;
        let mut draft = Self {
            goal,
            root: root.to_owned(),
            dir: home.join("borrador"),
            home,
            base: Vec::new(),
            existing: existing.map(str::to_owned),
        };
        draft.fill()?;
        Ok(draft)
    }

    /// Deja en el borrador lo que ya existe, para que Claude parta de ahí.
    fn fill(&mut self) -> Result<(), String> {
        let Some(name) = self.existing.clone() else {
            if self.goal == Goal::Suggest {
                for (name, _) in SUGGESTED {
                    if let Some(text) = config_file::read(&self.place(name))? {
                        self.write(Path::new(name), &text)?;
                        self.base.push(File {
                            path: name.into(),
                            text: Some(text),
                        });
                    }
                }
            }
            return Ok(());
        };
        if self.goal == Goal::Skill {
            let review = skills::review(&self.root.join(skills::FOLDER).join(&name))?;
            copy_files(&review, &self.dir.join(&name))?;
            self.base = review.files;
        } else if let Some(text) = config_file::read(&self.target(&name))? {
            self.write(Path::new(&name), &text)?;
            self.base = vec![File {
                path: name.into(),
                text: Some(text),
            }];
        }
        Ok(())
    }

    /// Dónde va en el workspace un subagente o un script.
    fn target(&self, name: &str) -> PathBuf {
        let folder = match self.goal {
            Goal::Agent => subagents::FOLDER,
            _ => scripts::FOLDER,
        };
        self.root.join(folder).join(name)
    }

    /// Dónde va en el workspace un archivo de una sugerencia. Las instrucciones pueden estar
    /// dentro de `.claude`.
    fn place(&self, name: &str) -> PathBuf {
        let inside = self.root.join(".claude/CLAUDE.md");
        if name == "CLAUDE.md" && inside.exists() && !self.root.join(name).exists() {
            return inside;
        }
        let path = SUGGESTED.iter().find(|(other, _)| *other == name);
        self.root.join(path.map_or(name, |(_, path)| path))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Lo que limita la sesión, para `--settings`. Prohibir gana sobre cualquier permiso que la
    /// persona tenga.
    fn settings(&self, asks: Option<Value>) -> Map<String, Value> {
        let dir = self.dir.display();
        let mut settings = Map::new();
        // Así RepoDeck sabe cuándo empieza y cuándo termina cada turno.
        let log = self.home.join(TURNS).display().to_string();
        let log = log.replace('\'', r"'\''");
        let note = |sign: char| {
            let command = format!("echo {sign} >> '{log}'");
            json!([{ "hooks": [{ "type": "command", "command": command }] }])
        };
        let mut hooks =
            json!({ "UserPromptSubmit": note('+'), "Stop": note('-'), "StopFailure": note('-') });
        if let (Some(hooks), Some(Value::Object(asks))) = (hooks.as_object_mut(), asks) {
            hooks.extend(asks);
        }
        settings.insert("hooks".into(), hooks);
        settings.insert(
            "permissions".into(),
            json!({
                "allow": [format!("Read(/{dir}/**)"), format!("Edit(/{dir}/**)")],
                "deny": [format!("Edit(/{}/**)", self.root.display())],
            }),
        );
        settings
    }

    /// Con qué se abre `claude`. `session` dice si la conversación empieza o se retoma, y `asks`,
    /// por dónde avisa que espera a la persona.
    pub fn arguments(
        &self,
        session: &[&str],
        prompt: Option<&str>,
        asks: Option<Value>,
    ) -> Vec<String> {
        let mut arguments: Vec<_> = session.iter().map(|part| (*part).to_owned()).collect();
        arguments.extend(self.options());
        // El tema de la sesión, como en las demás; lo que limita al borrador gana.
        let mut settings = launch::claude(&self.root, &self.root).settings;
        settings.extend(self.settings(asks));
        arguments.push("--settings".into());
        arguments.push(Value::from(settings).to_string());
        if let Some(prompt) = prompt {
            arguments.extend(["--".to_owned(), prompt.to_owned()]);
        }
        arguments
    }

    /// Las demás opciones, sin `--settings`.
    fn options(&self) -> Vec<String> {
        [
            // Sin los ajustes del workspace: sus hooks no corren y sus permisos no valen.
            "--setting-sources",
            "user",
            "--strict-mcp-config",
            "--tools",
            TOOLS,
            "--permission-mode",
            "default",
            "--append-system-prompt",
        ]
        .map(str::to_owned)
        .into_iter()
        .chain([self.guide()])
        .collect()
    }

    /// Lo que Claude tiene que saber para trabajar en el borrador.
    fn guide(&self) -> String {
        let dir = self.dir.display();
        let goal = match &self.goal {
            Goal::Suggest => t!("draft.guide_suggest", dir = dir).into_owned(),
            Goal::Skill => t!("draft.guide_skill", dir = dir).into_owned(),
            Goal::Agent => t!(
                "draft.guide_agent",
                dir = dir,
                role = t!("agents.role"),
                steps = t!("agents.steps"),
                result = t!("agents.result")
            )
            .into_owned(),
            Goal::Script { missing } => {
                let mut guide = t!("draft.guide_script", dir = dir).into_owned();
                if !missing.is_empty() {
                    guide.push(' ');
                    guide.push_str(&t!("draft.guide_missing", names = missing.join(", ")));
                }
                guide
            }
        };
        let common = t!("draft.guide", root = self.root.display(), dir = dir);
        let mut guide = format!("{common}\n\n{goal}");
        if let Some(name) = &self.existing {
            guide.push_str("\n\n");
            guide.push_str(&t!("draft.guide_existing", name = name));
        }
        guide
    }

    /// Cuántos pedidos recibió Claude, y si está respondiendo uno.
    pub fn turns(&self) -> (usize, bool) {
        let log = fs::read_to_string(self.home.join(TURNS)).unwrap_or_default();
        let asked = log.lines().filter(|line| *line == "+").count();
        (asked, log.lines().next_back() == Some("+"))
    }

    /// Cada archivo de texto del borrador, para saber qué cambió en un turno.
    pub fn texts(&self) -> BTreeMap<PathBuf, String> {
        let mut found = BTreeMap::new();
        let mut folders = vec![self.dir.clone()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
                let path = entry.path();
                if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                    folders.push(path);
                } else if let Ok(text) = fs::read_to_string(&path) {
                    let name = path.strip_prefix(&self.dir).unwrap_or(&path);
                    found.insert(name.to_owned(), text);
                }
            }
        }
        found
    }

    /// Lo que hay en el borrador ahora.
    pub fn read(&self) -> Content {
        match self.goal {
            Goal::Suggest => self.suggestions(),
            Goal::Skill => self.skill(),
            Goal::Agent => self.single(|path| path.extension().is_some_and(|ext| ext == "md")),
            Goal::Script { .. } => self.single(|path| scripts::Language::of(path).is_some()),
        }
    }

    fn suggestions(&self) -> Content {
        let mut found = Vec::new();
        let about = fs::read_to_string(self.dir.join(ABOUT)).unwrap_or_default();
        let about: Value = serde_json::from_str(&about).unwrap_or_default();
        for (name, _) in SUGGESTED {
            let place = self.place(name);
            let texts = config_file::read(&self.dir.join(name))
                .and_then(|draft| Ok((config_file::read(&place)?, draft)));
            let (now, draft) = match texts {
                Ok((now, Some(draft))) => (now.unwrap_or_default(), draft),
                Ok((_, None)) => continue,
                Err(err) => return Content::Problem(err),
            };
            // Lo que propone Claude es lo que cambió desde que empezó, no desde ahora.
            let base = self.base_of(name);
            if draft == base {
                continue;
            }
            let path = place.strip_prefix(&self.root).unwrap_or(&place).to_owned();
            let (before, after, mut problem) = match merged(base, &now, &draft) {
                Some(after) => (now, after, None),
                None => {
                    let file = path.display();
                    let problem = t!("studio.same_lines", file = file).into_owned();
                    (base.to_owned(), draft, Some(problem))
                }
            };
            if before == after {
                continue;
            }
            let mut marked = Vec::new();
            if problem.is_none() && name.ends_with(".json") {
                let old = claude_settings::parse_object(&place, &before).unwrap_or_default();
                match claude_settings::parse_object(&place, &after) {
                    Ok(new) => marked = grants(&old, &new),
                    Err(err) => problem = Some(err),
                }
            }
            found.push(Suggestion {
                path,
                before,
                after,
                about: about[name].as_str().unwrap_or_default().trim().to_owned(),
                grants: marked,
                problem,
            });
        }
        if found.is_empty() {
            Content::Empty
        } else {
            Content::Suggestions(found)
        }
    }

    fn skill(&self) -> Content {
        let folders = fs::read_dir(&self.dir).into_iter().flatten().flatten();
        let mut folders: Vec<_> = folders
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect();
        folders.sort_by_key(|path| !path.join("SKILL.md").is_file());
        match folders.first() {
            None => Content::Empty,
            Some(folder) if !folder.join("SKILL.md").is_file() => Content::Empty,
            Some(folder) => match skills::review(folder) {
                Ok(review) => Content::Skill(Box::new(review)),
                Err(err) => Content::Problem(err),
            },
        }
    }

    fn single(&self, fits: impl Fn(&Path) -> bool) -> Content {
        let files = fs::read_dir(&self.dir).into_iter().flatten().flatten();
        let mut files: Vec<_> = files
            .filter(|entry| fits(&entry.path()))
            .filter_map(|entry| {
                let changed = entry.metadata().ok()?.modified().ok()?;
                Some((changed, entry.path()))
            })
            .collect();
        // Si Claude le cambió el nombre y dejó el anterior, vale el último que escribió.
        files.sort();
        let Some((_, path)) = files.pop() else {
            return Content::Empty;
        };
        let name = path.file_name().unwrap_or_default();
        match config_file::read(&path) {
            Ok(text) => Content::File {
                name: name.to_string_lossy().into_owned(),
                text: text.unwrap_or_default(),
            },
            Err(err) => Content::Problem(err),
        }
    }

    /// Lo que la persona cambió a mano en el borrador. Claude sigue desde ahí.
    pub fn write(&self, name: &Path, text: &str) -> Result<(), String> {
        config_file::write(&self.dir.join(name), text)
    }

    /// Una copia de la skill tal como está ahora, para guardar justo lo que la persona revisó
    /// aunque Claude siga escribiendo.
    pub fn freeze(&self, review: &Review) -> Result<Review, String> {
        let copy = self.home.join("revision").join(&review.name);
        if copy.exists() {
            fs::remove_dir_all(&copy)
                .map_err(|err| t!("error.write", path = copy.display(), err = err).into_owned())?;
        }
        copy_files(review, &copy)?;
        skills::review(&copy)
    }

    pub fn save_skill(&self, review: &Review) -> Result<(), String> {
        let name = &review.name;
        if self.existing.as_ref() != Some(name) {
            if skills::exists(&self.root, name) {
                return Err(t!("draft.taken", name = name).into_owned());
            }
        } else if !skills::differences(&self.root, name, &self.base).is_empty() {
            return Err(t!("draft.changed", name = name).into_owned());
        }
        skills::install(&self.root, name, review)
    }

    /// Guarda un subagente o un script. Devuelve dónde quedó.
    pub fn save_file(&self, name: &str, text: &str) -> Result<PathBuf, String> {
        let path = self.target(name);
        if self.existing.as_deref() != Some(name) {
            return match self.goal {
                Goal::Agent => {
                    let stem = name.strip_suffix(".md").unwrap_or(name);
                    subagents::add(&self.root, stem, text).map(|()| path)
                }
                _ => scripts::create(&self.root, name, text),
            };
        }
        let now = config_file::read(&path)?.unwrap_or_default();
        let Some(text) = merged(self.base_text(), &now, text) else {
            return Err(t!("draft.changed", name = name).into_owned());
        };
        config_file::write(&path, &text)?;
        Ok(path)
    }

    /// Cómo era el subagente o el script al empezar.
    pub fn base_text(&self) -> &str {
        let text = self.base.first().and_then(|file| file.text.as_deref());
        text.unwrap_or_default()
    }

    /// Cómo era al empezar un archivo de una sugerencia. Vacío si no existía.
    fn base_of(&self, name: &str) -> &str {
        let file = self.base.iter().find(|file| file.path == Path::new(name));
        let text = file.and_then(|file| file.text.as_deref());
        text.unwrap_or_default()
    }

    /// Pone en el workspace una sugerencia aceptada, si el archivo sigue como se mostró. Si cambió
    /// en otra parte, une ambos cambios. `false` si tocan las mismas líneas.
    pub fn accept(&self, suggestion: &Suggestion) -> Result<bool, String> {
        if let Some(problem) = &suggestion.problem {
            return Err(problem.clone());
        }
        let path = self.root.join(&suggestion.path);
        let now = config_file::read(&path)?.unwrap_or_default();
        let Some(text) = merged(&suggestion.before, &now, &suggestion.after) else {
            return Ok(false);
        };
        if path.extension().is_some_and(|ext| ext == "json") {
            claude_settings::parse_object(&path, &text)?;
        }
        config_file::write(&path, &text)?;
        Ok(true)
    }
}

impl Drop for Draft {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.home);
    }
}

/// Los dos cambios juntos, o nada si tocan las mismas líneas.
fn merged(base: &str, now: &str, new: &str) -> Option<String> {
    diff::merge(base, now, new)
        .into_iter()
        .map(|piece| match piece {
            Piece::Merged(part) => Some(part),
            Piece::Conflict { .. } => None,
        })
        .collect()
}

/// Copia una skill con sus permisos.
fn copy_files(review: &Review, to: &Path) -> Result<(), String> {
    for file in &review.files {
        let path = to.join(&file.path);
        fs::create_dir_all(path.parent().unwrap_or(to))
            .and_then(|()| fs::copy(review.source.join(&file.path), &path))
            .map_err(|err| t!("error.write", path = path.display(), err = err).into_owned())?;
    }
    Ok(())
}

fn remove_abandoned(drafts: &Path) {
    for entry in fs::read_dir(drafts).into_iter().flatten().flatten() {
        let modified = entry.metadata().and_then(|data| data.modified());
        let age = modified.ok().and_then(|time| time.elapsed().ok());
        if age.is_some_and(|age| age > ABANDONED) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// Qué le agrega a Claude este cambio de ajustes.
fn grants(old: &Map<String, Value>, new: &Map<String, Value>) -> Vec<Grant> {
    let permission = |settings: &Map<String, Value>, key: &str| {
        settings
            .get("permissions")
            .and_then(|permissions| permissions.get(key))
            .cloned()
            .unwrap_or_default()
    };
    let has_new = |key: &str| {
        let before = permission(old, key);
        let after = permission(new, key);
        let is_new = |item: &Value| !before.as_array().is_some_and(|items| items.contains(item));
        after
            .as_array()
            .map_or(!after.is_null() && after != before, |items| {
                items.iter().any(is_new)
            })
    };
    let lost = |key: &str| {
        let after = permission(new, key);
        let is_gone = |item: &Value| !after.as_array().is_some_and(|items| items.contains(item));
        permission(old, key)
            .as_array()
            .is_some_and(|items| items.iter().any(is_gone))
    };
    let changed = |keys: &[&str]| {
        keys.iter().any(|key| {
            new.get(*key)
                .is_some_and(|value| old.get(*key) != Some(value))
        })
    };
    let mut grants = Vec::new();
    // Quitar una regla que pregunta o bloquea también deja hacer más.
    if ["allow", "additionalDirectories", "defaultMode"]
        .into_iter()
        .any(has_new)
        || ["ask", "deny"].into_iter().any(lost)
    {
        grants.push(Grant::Allow);
    }
    // Estas claves también corren un programa.
    let runs = [
        "hooks",
        "statusLine",
        "apiKeyHelper",
        "awsAuthRefresh",
        "awsCredentialExport",
        "otelHeadersHelper",
        "fileSuggestion",
        "enabledPlugins",
        "extraKnownMarketplaces",
        "disableAllHooks",
    ];
    if changed(&runs) {
        grants.push(Grant::Hooks);
    }
    if changed(&[
        "mcpServers",
        "enableAllProjectMcpServers",
        "enabledMcpjsonServers",
        "allowedMcpServers",
    ]) {
        grants.push(Grant::Mcp);
    }
    if changed(&["env"]) {
        grants.push(Grant::Environment);
    }
    grants
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Case {
        dir: tempfile::TempDir,
    }

    impl Case {
        fn new() -> Self {
            Self {
                dir: tempfile::tempdir().unwrap(),
            }
        }

        fn write(&self, path: &str, text: &str) {
            config_file::write(&self.dir.path().join("ws").join(path), text).unwrap();
        }

        fn read(&self, path: &str) -> String {
            fs::read_to_string(self.dir.path().join("ws").join(path)).unwrap()
        }

        fn draft(&self, goal: Goal, existing: Option<&str>) -> Draft {
            let root = self.dir.path().join("ws");
            Draft::new(&root, &self.dir.path().join("datos"), goal, existing).unwrap()
        }
    }

    fn suggestions(draft: &Draft) -> Vec<Suggestion> {
        match draft.read() {
            Content::Suggestions(found) => found,
            Content::Empty => Vec::new(),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_suggestion_changes_nothing_until_it_is_accepted() {
        let case = Case::new();
        case.write("CLAUDE.md", "uno\ndos\ntres\n");
        let draft = case.draft(Goal::Suggest, None);
        assert!(suggestions(&draft).is_empty());
        draft
            .write(Path::new("CLAUDE.md"), "uno\ndos\ntres\ncuatro\n")
            .unwrap();
        let settings = r#"{"attribution": {"commit": ""}}"#;
        draft.write(Path::new("settings.json"), settings).unwrap();
        let found = suggestions(&draft);
        assert_eq!(found.len(), 2);
        assert_eq!(found[1].path, Path::new(".claude/settings.json"));
        assert!(
            found
                .iter()
                .all(|s| s.grants.is_empty() && s.problem.is_none())
        );
        assert_eq!(case.read("CLAUDE.md"), "uno\ndos\ntres\n");

        // El archivo cambió en otra parte mientras Claude pensaba.
        case.write("CLAUDE.md", "UNO\ndos\ntres\n");
        assert_eq!(draft.accept(&found[0]), Ok(true));
        assert_eq!(case.read("CLAUDE.md"), "UNO\ndos\ntres\ncuatro\n");
        case.write("CLAUDE.md", "uno\ndos\nTRES");
        assert_eq!(draft.accept(&found[0]), Ok(false));
        assert_eq!(case.read("CLAUDE.md"), "uno\ndos\nTRES");
        let dir = draft.dir().to_owned();
        drop(draft);
        assert!(!dir.exists());
    }

    #[test]
    fn a_suggestion_keeps_what_changed_after_it_started() {
        let case = Case::new();
        case.write("CLAUDE.md", "uno\ndos\ntres\n");
        let settings = "{\n  \"model\": \"opus\"\n}\n";
        case.write(".claude/settings.json", settings);
        let draft = case.draft(Goal::Suggest, None);
        // Después de empezar, la persona cambia los dos archivos. Claude solo agrega una línea.
        case.write("CLAUDE.md", "UNO\ndos\ntres\n");
        let changed = settings.replace("opus", "haiku");
        case.write(".claude/settings.json", &changed);
        assert!(
            suggestions(&draft).is_empty(),
            "Claude todavía no cambia nada"
        );
        draft
            .write(Path::new("CLAUDE.md"), "uno\ndos\ntres\ncuatro\n")
            .unwrap();
        for suggestion in suggestions(&draft) {
            assert_eq!(draft.accept(&suggestion), Ok(true));
        }
        assert_eq!(case.read("CLAUDE.md"), "UNO\ndos\ntres\ncuatro\n");
        assert_eq!(case.read(".claude/settings.json"), changed);
    }

    #[test]
    fn a_suggestion_for_lines_that_changed_meanwhile_cannot_be_applied() {
        let case = Case::new();
        case.write("CLAUDE.md", "uno\n");
        let draft = case.draft(Goal::Suggest, None);
        case.write("CLAUDE.md", "de la persona\n");
        draft.write(Path::new("CLAUDE.md"), "de Claude\n").unwrap();
        let found = suggestions(&draft).remove(0);
        assert!(found.problem.is_some());
        assert!(draft.accept(&found).is_err());
        assert_eq!(case.read("CLAUDE.md"), "de la persona\n");
    }

    #[test]
    fn what_gives_claude_more_power_is_marked() {
        let case = Case::new();
        let before = r#"{"permissions": {"allow": ["a"], "deny": ["b"]}, "env": {"X": "1"}}"#;
        case.write(".claude/settings.json", before);
        let draft = case.draft(Goal::Suggest, None);
        let marked = |text: &str| {
            draft.write(Path::new("settings.json"), text).unwrap();
            let found = suggestions(&draft).remove(0);
            (found.grants, found.problem.is_some())
        };
        let same = r#"{"permissions": {"allow": [], "deny": ["b", "c"]}, "env": {"X": "1"}}"#;
        assert_eq!(marked(same), (vec![], false));
        let more = r#"{"permissions": {"allow": ["a", "z"], "deny": ["b"]}, "hooks": {}}"#;
        assert_eq!(marked(more), (vec![Grant::Allow, Grant::Hooks], false));
        let unblocked = r#"{"permissions": {"allow": ["a"]}, "env": {}, "mcpServers": {}}"#;
        let all = vec![Grant::Allow, Grant::Mcp, Grant::Environment];
        assert_eq!(marked(unblocked), (all, false));
        assert_eq!(marked("{"), (vec![], true));
        let broken = suggestions(&draft).remove(0);
        assert!(draft.accept(&broken).is_err());
        assert_eq!(case.read(".claude/settings.json"), before);
    }

    #[test]
    fn a_new_skill_or_script_starts_empty_and_an_existing_one_does_not() {
        let case = Case::new();
        let draft = case.draft(Goal::Skill, None);
        assert!(matches!(draft.read(), Content::Empty));
        draft
            .write(Path::new("api/SKILL.md"), "---\ndescription: x\n---\n")
            .unwrap();
        assert!(matches!(draft.read(), Content::Skill(review) if review.name == "api"));

        case.write(".claude/scripts/a.sh", "echo uno\n");
        let goal = Goal::Script {
            missing: vec!["rustc"],
        };
        let draft = case.draft(goal, Some("a.sh"));
        let Content::File { name, text } = draft.read() else {
            panic!("no partió del que ya existe");
        };
        assert_eq!((&name[..], &text[..]), ("a.sh", "echo uno\n"));
        assert!(draft.guide().contains("rustc"));
    }

    #[test]
    fn the_session_can_only_write_in_the_draft() {
        let case = Case::new();
        let draft = case.draft(Goal::Agent, None);
        let settings = Value::from(draft.settings(None));
        let root = case.dir.path().join("ws");
        assert_eq!(
            settings["permissions"]["deny"],
            json!([format!("Edit(/{}/**)", root.display())])
        );
        let options = draft.options();
        assert!(options.contains(&"--strict-mcp-config".to_owned()));
        assert!(!options[4].contains("Bash"));
    }
}
