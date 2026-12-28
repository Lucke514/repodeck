//! Cómo llegan a cada repo las skills y los subagentes del workspace.
//!
//! Claude Code solo busca en la carpeta donde parte. Para una sesión dentro de un repo, RepoDeck
//! arma una carpeta suya con enlaces a los del workspace y se la agrega al abrir: así no escribe
//! nada en el repo.

use std::collections::BTreeMap;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use rust_i18n::t;
use serde_json::{Map, Value, json};

use crate::core::skills::{self, Power};
use crate::core::subagents;

/// Lo que hay que agregar a `claude` para una sesión en un repo.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Bridge {
    /// Para `--add-dir`. Nada si no hay qué llevar.
    pub folder: Option<PathBuf>,
    /// Para `--settings`.
    pub settings: Map<String, Value>,
}

/// Prepara lo que recibe `repo`. `data` es la carpeta de datos de RepoDeck, y `personal` la de
/// Claude Code de la persona.
pub fn prepare(
    root: &Path,
    repo: &Path,
    data: &Path,
    personal: Option<&Path>,
) -> Result<Bridge, String> {
    let (on, off): (Vec<_>, Vec<_>) = skills::list(root, personal)
        .into_iter()
        .partition(|skill| skill.power == Power::On);
    let skills: BTreeMap<_, _> = on
        .into_iter()
        .map(|skill| (PathBuf::from(skill.name), skill.path))
        .collect();
    let agents: BTreeMap<_, _> = subagents::list(root)
        .into_iter()
        .filter(|agent| agent.problem.is_none())
        .map(|agent| {
            let path = root.join(subagents::FOLDER).join(&agent.file);
            // En una sola carpeta, para no crear subcarpetas de enlaces.
            let name = agent.file.display().to_string().replace('/', "-");
            (PathBuf::from(name), path)
        })
        .collect();

    let mut settings = Map::new();
    // Apagada en el workspace es apagada también aquí, salvo que el repo traiga la suya.
    let hidden: Map<_, _> = off
        .into_iter()
        .filter(|skill| skill.shadowed && !skills::exists(repo, &skill.name))
        .map(|skill| (skill.name, "off".into()))
        .collect();
    if !hidden.is_empty() {
        settings.insert("skillOverrides".into(), hidden.into());
    }

    let folder = folder(root, data);
    let is_empty = skills.is_empty() && agents.is_empty();
    if !is_empty {
        // Una skill trae archivos que Claude lee mientras la usa. Están fuera del repo, y sin esto
        // preguntaría por cada uno.
        let real = fs::canonicalize(root.join(skills::FOLDER));
        let allow: Vec<_> = real
            .iter()
            .chain([&folder])
            .map(|path| format!("Read(/{}/**)", path.display()))
            .collect();
        settings.insert("permissions".into(), json!({ "allow": allow }));
    }
    if !is_empty || folder.exists() {
        let claude = folder.join(".claude");
        link(&claude.join("skills"), &skills)
            .and_then(|()| link(&claude.join("agents"), &agents))
            .map_err(|err| t!("error.write", path = folder.display(), err = err).into_owned())?;
    }
    Ok(Bridge {
        folder: (!is_empty).then_some(folder),
        settings,
    })
}

/// Con el nombre del workspace, porque Claude Code lo muestra si dos skills se llaman igual.
fn folder(root: &Path, data: &Path) -> PathBuf {
    let mut hasher = DefaultHasher::new();
    root.hash(&mut hasher);
    let name = root.file_name().unwrap_or("workspace".as_ref());
    data.join("enlaces")
        .join(format!("{:016x}", hasher.finish()))
        .join(name)
}

/// Deja en `folder` justo estos enlaces. Los que ya están bien no se tocan, porque otra sesión los
/// puede estar usando.
fn link(folder: &Path, wanted: &BTreeMap<PathBuf, PathBuf>) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        let name = path.file_name().map(PathBuf::from).unwrap_or_default();
        let is_right = fs::read_link(&path).ok().as_ref() == wanted.get(&name);
        if path.is_symlink() && !is_right {
            fs::remove_file(path)?;
        }
    }
    for (name, target) in wanted {
        let path = folder.join(name);
        if !path.is_symlink() {
            symlink(target, path)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, text: &str) {
        crate::core::config_file::write(path, text).unwrap();
    }

    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_repo_gets_what_is_on_and_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let (root, data) = (dir.path().join("ws"), dir.path().join("datos"));
        let (repo, home) = (root.join("api"), dir.path().join("casa"));
        fs::create_dir_all(&repo).unwrap();
        let empty = prepare(&root, &repo, &data, None).unwrap();
        assert_eq!(empty, Bridge::default());
        assert!(!data.exists());

        for skill in ["una", "dos"] {
            write(&root.join(skills::FOLDER).join(skill).join("SKILL.md"), "");
        }
        write(&home.join("skills/dos/SKILL.md"), "");
        let agent = "---\nname: a\ndescription: b\n---\n";
        write(&root.join(subagents::FOLDER).join("sub/a.md"), agent);
        write(&root.join(subagents::FOLDER).join("roto.md"), "");
        let all = prepare(&root, &repo, &data, Some(&home)).unwrap();
        let folder = all.folder.unwrap();
        assert!(folder.ends_with("ws"));
        assert_eq!(names(&folder.join(".claude/skills")), ["dos", "una"]);
        assert_eq!(names(&folder.join(".claude/agents")), ["sub-a.md"]);
        assert_eq!(all.settings.len(), 1);

        skills::set_off(&root, "settings.json", "dos", true).unwrap();
        let less = prepare(&root, &repo, &data, Some(&home)).unwrap();
        assert_eq!(names(&folder.join(".claude/skills")), ["una"]);
        assert_eq!(less.settings["skillOverrides"], json!({"dos": "off"}));

        // El repo trae la suya: ahí sigue activa.
        write(&repo.join(skills::FOLDER).join("dos/SKILL.md"), "");
        let own = prepare(&root, &repo, &data, Some(&home)).unwrap();
        assert!(!own.settings.contains_key("skillOverrides"));
        assert_eq!(names(&repo), [".claude"]);
    }
}
