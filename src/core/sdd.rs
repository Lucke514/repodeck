//! Desarrollo guiado por specs en un workspace: qué skill lo dirige, si está activada, y en qué
//! estado va cada spec.

use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

use rust_i18n::t;
use serde_json::{Map, Value, json};

use crate::core::claude_settings::{self, Edit, EditError};
use crate::core::config_file;
use crate::core::skills::{self, File, Power};
use crate::core::workspace::{SPEC_STATES, SPECS};

/// La skill que trae RepoDeck.
pub const DEFAULT: &str = "spec-driven";
const CONFIG: &str = ".claude/sdd.json";

macro_rules! bundled {
    ($file:literal) => {
        (
            $file,
            include_str!(concat!("../../.claude/skills/spec-driven/", $file)),
        )
    };
}

/// Es la misma copia con que se programa RepoDeck.
const BUNDLED: [(&str, &str); 19] = [
    bundled!("LICENSE"),
    bundled!("SKILL.md"),
    bundled!("assets/doc-template.md"),
    bundled!("assets/plan-template.md"),
    bundled!("assets/scope-template.md"),
    bundled!("assets/spec-template.md"),
    bundled!("assets/tasks-template.md"),
    bundled!("references/clean-code.md"),
    bundled!("references/data-and-delivery.md"),
    bundled!("references/dependencies.md"),
    bundled!("references/implement.md"),
    bundled!("references/lifecycle.md"),
    bundled!("references/sign-off.md"),
    bundled!("references/spec-folders.md"),
    bundled!("references/team-and-review.md"),
    bundled!("references/verification.md"),
    bundled!("references/writing-specs.md"),
    bundled!("scripts/organize.py"),
    bundled!("scripts/validate.py"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum State {
    Backlog,
    InProgress,
    Archive,
}

impl State {
    pub const ALL: [Self; 3] = [Self::Backlog, Self::InProgress, Self::Archive];

    /// Cómo se llama en `.claude/sdd.json` y en las carpetas de `spec-driven`.
    fn key(self) -> &'static str {
        SPEC_STATES[self as usize]
    }
}

/// Lo que dice el workspace sobre SDD.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sdd {
    /// La skill que rige, o la que regirá al activarlo.
    pub skill: String,
    pub on: bool,
    /// Está activado y falta la carpeta de la skill.
    pub missing: bool,
    /// Dónde deja sus specs, dentro del workspace. Un estado puede no tener carpeta.
    pub folders: Vec<(State, PathBuf)>,
    /// `.claude/sdd.json` está mal escrito.
    pub problem: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spec {
    pub slug: String,
    pub title: Option<String>,
    pub status: Option<String>,
    pub changed: Option<SystemTime>,
    pub folder: PathBuf,
    pub has_spec: bool,
    /// Un `scope.md` sin `spec.md`: algo grande dividido en partes.
    pub is_scope: bool,
    /// El mismo slug está en más de una carpeta.
    pub repeated: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Specs {
    pub by_state: Vec<(State, Vec<Spec>)>,
    /// Las que no están en la carpeta de ningún estado.
    pub unsorted: Vec<Spec>,
    /// Carpetas declaradas que no existen.
    pub missing: Vec<PathBuf>,
}

pub fn read(root: &Path) -> Sdd {
    let (config, problem) = match claude_settings::read_object(&root.join(CONFIG)) {
        Ok(config) => (config, None),
        Err(err) => (Map::new(), Some(err)),
    };
    let skill = config
        .get("skill")
        .and_then(Value::as_str)
        .filter(|name| skills::check_name(name).is_ok())
        .unwrap_or(DEFAULT)
        .to_owned();
    let found = skills::list(root, None)
        .into_iter()
        .find(|other| other.name == skill);
    let on = match &found {
        Some(found) => found.power != Power::OffForAll,
        None => config.contains_key("skill") && !skills::is_off_for_all(root, &skill),
    };
    let folders = match config.get("folders") {
        _ if problem.is_some() => Vec::new(),
        Some(folders) => State::ALL
            .into_iter()
            .filter_map(|state| Some((state, folders.get(state.key())?.as_str()?)))
            .filter(|(_, folder)| is_inside(root, Path::new(folder)))
            .map(|(state, folder)| (state, folder.into()))
            .collect(),
        None => default_folders(),
    };
    Sdd {
        missing: on && found.is_none(),
        skill,
        on,
        folders,
        problem,
    }
}

fn default_folders() -> Vec<(State, PathBuf)> {
    State::ALL
        .map(|state| (state, Path::new(SPECS).join(state.key())))
        .into()
}

/// Las carpetas que la skill declara en su `metadata`.
pub fn declared_folders(skill: &Path) -> Vec<(State, PathBuf)> {
    State::ALL
        .into_iter()
        .filter_map(|state| {
            let folder = skills::metadata(skill, &format!("sdd-{}", state.key()))?;
            Some((state, folder.into()))
        })
        .collect()
}

/// Una carpeta del workspace, también si pasa por un enlace.
pub fn is_inside(root: &Path, folder: &Path) -> bool {
    let is_plain = folder
        .components()
        .all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
    let real = fs::canonicalize(root.join(folder));
    let stays = match (real, fs::canonicalize(root)) {
        (Ok(real), Ok(root)) => real.starts_with(root),
        // Si todavía no existe, basta con cómo está escrita.
        _ => true,
    };
    is_plain && !folder.as_os_str().is_empty() && stays
}

/// Lo que falta en el workspace para activar SDD con `skill`.
pub fn to_create(root: &Path, skill: &str) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if skill == DEFAULT && !skills::exists(root, DEFAULT) {
        paths.push(Path::new(skills::FOLDER).join(DEFAULT));
    }
    let specs = root.join(SPECS);
    if skill == DEFAULT && !specs.is_file() && !specs.join(".git").exists() {
        let folders = default_folders().into_iter().map(|(_, folder)| folder);
        paths.extend(folders.filter(|folder| !root.join(folder).exists()));
    }
    paths.retain(|path| !root.join(path).exists());
    if !root.join(CONFIG).exists() {
        paths.push(CONFIG.into());
    }
    paths
}

/// Activa SDD con `skill`, y apaga la que regía. Sin `folders`, rigen las de `spec-driven`.
pub fn turn_on(
    root: &Path,
    skill: &str,
    folders: Option<&[(State, PathBuf)]>,
) -> Result<(), String> {
    let before = read(root);
    if let Some(problem) = before.problem {
        return Err(problem);
    }
    for path in to_create(root, skill) {
        if path == Path::new(skills::FOLDER).join(DEFAULT) {
            install_bundled(root)?;
        } else if path != Path::new(CONFIG) {
            config_file::write(&root.join(path).join(".gitkeep"), "")?;
        }
    }
    let folders = folders.map(|folders| {
        let mut all: Map<_, _> = State::ALL
            .map(|state| (state.key().to_owned(), Value::Null))
            .into_iter()
            .collect();
        for (state, folder) in folders {
            all.insert(state.key().into(), folder.display().to_string().into());
        }
        json!(all)
    });
    let set = |key, now| Edit::Set {
        path: vec![key],
        was: None,
        now,
    };
    let edits = [set("skill", Some(skill.into())), set("folders", folders)];
    claude_settings::apply(&root.join(CONFIG), &edits, true).map_err(message)?;
    skills::set_off(root, "settings.json", skill, false)?;
    if before.skill != skill && skills::exists(root, &before.skill) {
        skills::set_off(root, "settings.json", &before.skill, true)?;
    }
    Ok(())
}

pub fn turn_off(root: &Path) -> Result<(), String> {
    skills::set_off(root, "settings.json", &read(root).skill, true)
}

/// Copia al workspace la `spec-driven` que trae RepoDeck.
pub fn install_bundled(root: &Path) -> Result<(), String> {
    skills::write(
        root,
        DEFAULT,
        &BUNDLED.map(|(path, text)| (Path::new(path), text)),
    )
}

pub fn bundled() -> Vec<File> {
    BUNDLED
        .iter()
        .map(|(path, text)| File {
            path: path.into(),
            text: Some((*text).into()),
        })
        .collect()
}

/// Qué archivos cambiarían al pasar a la versión que trae RepoDeck. Vacío si no es más nueva.
pub fn update(root: &Path) -> Vec<PathBuf> {
    let installed = root.join(skills::FOLDER).join(DEFAULT);
    if !installed.join("SKILL.md").is_file() {
        return Vec::new();
    }
    let current = skills::metadata(&installed, "version").unwrap_or_default();
    if version(&current) >= version(&bundled_version()) {
        return Vec::new();
    }
    skills::differences(root, DEFAULT, &bundled())
}

pub fn bundled_version() -> String {
    let manifest = BUNDLED.iter().find(|(path, _)| *path == "SKILL.md");
    manifest
        .and_then(|(_, text)| skills::metadata_of(text, "version"))
        .unwrap_or_default()
}

fn version(text: &str) -> Vec<u32> {
    text.split('.')
        .map(|part| part.parse().unwrap_or(0))
        .collect()
}

/// Las specs del workspace, por estado. Solo lee.
pub fn specs(root: &Path, folders: &[(State, PathBuf)]) -> Specs {
    let inside: Vec<_> = folders
        .iter()
        .filter(|(_, folder)| is_inside(root, folder))
        .collect();
    let is_state = |path: &Path| inside.iter().any(|(_, folder)| root.join(folder) == path);
    let mut found = Specs {
        by_state: State::ALL
            .into_iter()
            .map(|state| {
                let folder = inside.iter().find(|(other, _)| *other == state);
                let specs = folder.map(|(_, folder)| in_folder(&root.join(folder)));
                (state, specs.unwrap_or_default())
            })
            .collect(),
        unsorted: in_folder(&root.join(SPECS)),
        missing: inside
            .iter()
            .map(|(_, folder)| folder.clone())
            .filter(|folder| !root.join(folder).is_dir())
            .collect(),
    };
    // La carpeta de un estado no es una spec suelta, ni tampoco una que la contiene.
    found.unsorted.retain(|spec| {
        let path = root.join(SPECS).join(&spec.slug);
        let holds_state = inside
            .iter()
            .any(|(_, folder)| root.join(folder).starts_with(&path));
        !is_state(&path) && !holds_state
    });
    let mut times = HashMap::new();
    for spec in found
        .by_state
        .iter()
        .flat_map(|(_, specs)| specs)
        .chain(&found.unsorted)
    {
        *times.entry(spec.slug.clone()).or_insert(0) += 1;
    }
    let sorted = found.by_state.iter_mut().flat_map(|(_, specs)| specs);
    for spec in sorted.chain(&mut found.unsorted) {
        spec.repeated = times[&spec.slug] > 1;
    }
    found
}

/// Cuántas specs del workspace están en proceso.
pub fn in_progress(root: &Path) -> usize {
    let found = specs(root, &read(root).folders);
    let doing = found.by_state.iter();
    doing
        .filter(|(state, _)| *state == State::InProgress)
        .map(|(_, specs)| specs.len())
        .sum()
}

fn in_folder(folder: &Path) -> Vec<Spec> {
    let mut specs: Vec<_> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .map(|entry| {
            (
                entry.file_name().to_string_lossy().into_owned(),
                entry.path(),
            )
        })
        .filter(|(slug, _)| !slug.starts_with('.'))
        .map(|(slug, path)| spec(slug, &path))
        .collect();
    specs.sort_by(|a, b| b.changed.cmp(&a.changed).then(a.slug.cmp(&b.slug)));
    specs
}

fn spec(slug: String, folder: &Path) -> Spec {
    let file = ["spec.md", "scope.md"]
        .map(|name| folder.join(name))
        .into_iter()
        .find(|path| path.is_file());
    let text = file.as_ref().and_then(|file| fs::read_to_string(file).ok());
    let text = text.unwrap_or_default();
    Spec {
        slug,
        title: title(&text),
        status: status(&text),
        changed: last_change(folder),
        is_scope: file.as_ref().is_some_and(|file| file.ends_with("scope.md")),
        has_spec: file.is_some_and(|file| file.ends_with("spec.md")),
        folder: folder.to_owned(),
        repeated: false,
    }
}

fn title(text: &str) -> Option<String> {
    let title = text.lines().find_map(|line| line.strip_prefix("# "))?;
    let title = ["Spec:", "Scope:"]
        .iter()
        .find_map(|kind| title.strip_prefix(kind))
        .unwrap_or(title);
    Some(title.trim().to_owned()).filter(|title| !title.is_empty())
}

/// El valor de la línea `> Status: …`.
fn status(text: &str) -> Option<String> {
    text.lines()
        .map(|line| line.trim_start_matches(['>', '*', ' ']))
        .find_map(|line| line.strip_prefix("Status:"))
        .map(|status| status.trim_matches(['*', ' ']).to_owned())
        .filter(|status| !status.is_empty())
}

fn last_change(folder: &Path) -> Option<SystemTime> {
    fs::read_dir(folder)
        .ok()?
        .flatten()
        .filter_map(|entry| entry.metadata().ok()?.modified().ok())
        .max()
}

fn message(err: EditError) -> String {
    match err {
        EditError::Failed(err) => err,
        EditError::Conflict(_) => t!("config.changed").into_owned(),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    fn write(path: &Path, text: &str) {
        config_file::write(path, text).unwrap();
    }

    #[test]
    fn the_bundled_skill_is_complete() {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join(skills::FOLDER);
        let review = skills::review(&source.join(DEFAULT)).unwrap();
        let files: BTreeSet<_> = review.files.iter().map(|file| file.path.clone()).collect();
        let copied = BUNDLED
            .iter()
            .map(|(path, _)| PathBuf::from(path))
            .collect();
        assert_eq!(files, copied);
        assert!(!bundled_version().is_empty());
    }

    #[test]
    fn turning_it_on_only_adds_what_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(&root.join("specs/backlog/una/spec.md"), "# Spec: Una\n");
        assert!(!read(root).on);
        let created = to_create(root, DEFAULT);
        assert_eq!(created.len(), 4, "{created:?}");
        turn_on(root, DEFAULT, None).unwrap();
        assert!(to_create(root, DEFAULT).is_empty());
        let sdd = read(root);
        assert!(sdd.on && !sdd.missing);
        assert!(!root.join("specs/backlog/.gitkeep").exists());
        assert!(root.join("specs/archive/.gitkeep").exists());
        assert!(update(root).is_empty());

        turn_off(root).unwrap();
        assert!(!read(root).on);
        assert!(
            root.join(skills::FOLDER)
                .join("spec-driven/LICENSE")
                .exists()
        );
        turn_on(root, DEFAULT, None).unwrap();
        let settings = fs::read_to_string(root.join(".claude/settings.json")).unwrap();
        assert!(!settings.contains("skillOverrides"), "{settings}");

        skills::remove(root, DEFAULT).unwrap();
        assert!(read(root).missing);
    }

    #[test]
    fn another_skill_takes_over_with_its_folders() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        turn_on(root, DEFAULT, None).unwrap();
        let other = "---\ndescription: x\nmetadata:\n  sdd-backlog: docs/ideas\n---\n";
        skills::write(root, "otra", &[(Path::new("SKILL.md"), other)]).unwrap();
        let folders = declared_folders(&root.join(skills::FOLDER).join("otra"));
        assert_eq!(folders, [(State::Backlog, PathBuf::from("docs/ideas"))]);
        turn_on(root, "otra", Some(&folders)).unwrap();
        let sdd = read(root);
        assert_eq!((sdd.skill.as_str(), sdd.on), ("otra", true));
        assert_eq!(sdd.folders, folders);
        assert_eq!(skills::list(root, None)[1].power, Power::OffForAll);

        turn_on(root, DEFAULT, None).unwrap();
        assert_eq!(read(root).folders, default_folders());
        assert_eq!(skills::list(root, None)[0].power, Power::OffForAll);
    }

    #[test]
    fn the_whole_skill_is_bundled() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join(skills::FOLDER);
        let review = skills::review(&folder.join(DEFAULT)).unwrap();
        let mut files: Vec<_> = review.files.into_iter().map(|file| file.path).collect();
        files.sort();
        assert_eq!(files, BUNDLED.map(|(path, _)| PathBuf::from(path)));
    }

    #[test]
    fn a_newer_bundled_version_is_offered_with_its_changes() {
        let dir = tempfile::tempdir().unwrap();
        install_bundled(dir.path()).unwrap();
        let manifest = dir.path().join(skills::FOLDER).join("spec-driven/SKILL.md");
        let old = "---\nmetadata:\n  version: \"2.9.10\"\n---\n";
        fs::write(&manifest, old).unwrap();
        assert_eq!(update(dir.path()), [PathBuf::from("SKILL.md")]);
        assert!(version("3.10.0") > version("3.9.1"));
    }

    #[test]
    fn specs_are_grouped_and_the_rest_is_explained() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let approved = "# Spec: Pagos\n\n> Status: approved\n";
        write(&root.join("specs/in-progress/pagos/spec.md"), approved);
        write(&root.join("specs/backlog/pagos/spec.md"), "nada");
        write(
            &root.join("specs/backlog/grande/scope.md"),
            "# Scope: Grande\n",
        );
        write(&root.join("specs/suelta/plan.md"), "");
        let found = specs(root, &default_folders());
        let backlog = &found.by_state[0].1;
        assert!(backlog.iter().any(|s| s.slug == "grande" && s.is_scope));
        assert!(backlog.iter().any(|s| s.repeated && s.status.is_none()));
        let pagos = &found.by_state[1].1[0];
        assert_eq!(pagos.title.as_deref(), Some("Pagos"));
        assert_eq!(pagos.status.as_deref(), Some("approved"));
        assert_eq!(found.unsorted.len(), 1);
        assert!(!found.unsorted[0].has_spec && !found.unsorted[0].is_scope);
        assert_eq!(found.missing, [PathBuf::from("specs/archive")]);
    }

    #[test]
    fn a_folder_outside_the_workspace_is_never_read() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("ws");
        write(&dir.path().join("ajena/una/spec.md"), "");
        fs::create_dir_all(&root).unwrap();
        std::os::unix::fs::symlink(dir.path().join("ajena"), root.join("enlace")).unwrap();
        for folder in ["../ajena", "/etc", "enlace", ""] {
            assert!(!is_inside(&root, Path::new(folder)), "{folder}");
        }
        let config = r#"{"folders": {"backlog": "enlace"}}"#;
        write(&root.join(CONFIG), config);
        assert!(read(&root).folders.is_empty());
        write(&root.join(CONFIG), "{");
        assert!(read(&root).problem.is_some());
        assert!(turn_on(&root, DEFAULT, None).is_err());
    }
}
