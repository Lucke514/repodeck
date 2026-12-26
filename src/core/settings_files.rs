//! Los dos archivos de ajustes que muestra el panel, y cómo se guardan los cambios.

use std::fs;
use std::path::{Path, PathBuf};

use rust_i18n::t;
use serde_json::{Map, Value};

use crate::core::claude_settings::{self, Edit, EditError};
use crate::core::config_file;
use crate::core::git;

type Object = Map<String, Value>;

/// De quién es un ajuste.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    #[default]
    Shared,
    Mine,
}

impl Scope {
    pub const ALL: [Self; 2] = [Self::Shared, Self::Mine];

    pub fn file(self) -> &'static str {
        match self {
            Self::Shared => "settings.json",
            Self::Mine => LOCAL,
        }
    }

    pub fn other(self) -> Self {
        match self {
            Self::Shared => Self::Mine,
            Self::Mine => Self::Shared,
        }
    }
}

const LOCAL: &str = "settings.local.json";

/// Lo que hay en disco.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Files {
    pub shared: Object,
    pub mine: Object,
    /// Uno está mal escrito. No se guarda nada encima.
    pub problem: Option<(PathBuf, String)>,
}

impl Files {
    pub fn read(root: &Path) -> Self {
        let mut files = Self::default();
        for scope in Scope::ALL {
            let path = path(root, scope);
            match claude_settings::read_object(&path) {
                Ok(object) => *files.of_mut(scope) = object,
                Err(err) => files.problem = files.problem.or(Some((path, err))),
            }
        }
        files
    }

    pub fn of(&self, scope: Scope) -> &Object {
        match scope {
            Scope::Shared => &self.shared,
            Scope::Mine => &self.mine,
        }
    }

    fn of_mut(&mut self, scope: Scope) -> &mut Object {
        match scope {
            Scope::Shared => &mut self.shared,
            Scope::Mine => &mut self.mine,
        }
    }

    pub fn get(&self, scope: Scope, path: &[&str]) -> Option<&Value> {
        let (first, rest) = path.split_first()?;
        let value = self.of(scope).get(*first)?;
        rest.iter().try_fold(value, |value, key| value.get(key))
    }
}

pub fn path(root: &Path, scope: Scope) -> PathBuf {
    root.join(".claude").join(scope.file())
}

/// Guarda los cambios de cada archivo. Devuelve un aviso si los de la persona ya están en un commit.
pub fn save(
    root: &Path,
    edits: [(Scope, Vec<Edit>); 2],
    force: bool,
) -> Result<Option<String>, EditError> {
    let mut warning = None;
    for (scope, edits) in edits {
        if edits.is_empty() {
            continue;
        }
        if scope == Scope::Mine {
            warning = keep_private(root).map_err(EditError::Failed)?;
        }
        claude_settings::apply(&path(root, scope), &edits, force)?;
    }
    Ok(warning)
}

/// Deja fuera de git los ajustes de la persona. Devuelve un aviso si ya estaban en un commit.
pub fn keep_private(root: &Path) -> Result<Option<String>, String> {
    let file = Path::new(".claude").join(LOCAL);
    let list = root.join(".gitignore");
    let line = format!("/{}", file.display());
    let text = config_file::read(&list)?.unwrap_or_default();
    let is_listed = text.lines().any(|other| other.trim() == line);
    if !is_listed && !git::is_ignored(root, &file) {
        let end = if text.is_empty() || text.ends_with('\n') {
            ""
        } else {
            "\n"
        };
        config_file::write(&list, &format!("{text}{end}{line}\n"))?;
    }
    Ok(git::is_committed(root, &file)
        .then(|| t!("panel.local_committed", file = file.display()).into_owned()))
}

/// Si el archivo existe, aunque sea un enlace roto.
pub fn exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use serde_json::json;

    use super::*;

    #[test]
    fn personal_settings_stay_out_of_git() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let git = |args: &[&str]| {
            let user = ["-c", "user.name=t", "-c", "user.email=t@example.com"];
            let mut git = Command::new("git");
            let done = git.current_dir(root).args(user).args(args).status();
            assert!(done.unwrap().success());
        };
        git(&["init", "-q"]);
        // Sin la lista global de quien corre la prueba, que puede traer ya este archivo.
        git(&["config", "core.excludesFile", "/dev/null"]);
        fs::write(root.join(".gitignore"), "/api/").unwrap();
        let edit = |value: &str| {
            let edit = Edit::Set {
                path: vec!["model"],
                was: None,
                now: Some(value.into()),
            };
            save(
                root,
                [(Scope::Mine, vec![edit]), (Scope::Shared, vec![])],
                true,
            )
        };
        assert_eq!(edit("opus"), Ok(None));
        assert_eq!(edit("haiku"), Ok(None));
        let ignored = fs::read_to_string(root.join(".gitignore")).unwrap();
        assert_eq!(ignored, "/api/\n/.claude/settings.local.json\n");
        assert_eq!(Files::read(root).mine["model"], json!("haiku"));
        assert!(!path(root, Scope::Shared).exists());

        git(&["add", "-f", ".claude"]);
        git(&["commit", "-qm", "x"]);
        assert!(edit("opus").unwrap().is_some());
    }
}
