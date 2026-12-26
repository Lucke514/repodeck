//! Las skills de un workspace: cuáles hay, qué trae una antes de cargarla, y cómo cargarla,
//! apagarla o quitarla.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use rust_i18n::t;
use serde_json::{Map, Value};

use crate::core::claude_settings::{self, Edit};
use crate::core::frontmatter;
use crate::core::git;

pub const FOLDER: &str = ".claude/skills";
const MANIFEST: &str = "SKILL.md";
/// Nombres que Claude Code reserva para otras skills.
const RESERVED: [&str; 2] = ["synced", "anthropic-skills"];
/// Hasta dónde se buscan skills dentro de un repo.
const MAX_DEPTH: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power {
    On,
    /// Apagada en `settings.local.json`: solo para esta persona.
    OffForMe,
    /// Apagada en `settings.json`: para todo el equipo.
    OffForAll,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skill {
    /// La carpeta, que es también su comando.
    pub name: String,
    pub description: String,
    pub path: PathBuf,
    pub power: Power,
    /// La persona tiene una suya con el mismo nombre, y esa manda en su computador.
    pub shadowed: bool,
}

/// Lo que una skill puede ejecutar. Leerlo nunca ejecuta nada.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    /// Herramientas que usa sin preguntar.
    pub tools: Vec<String>,
    /// Comandos que corren cada vez que se usa.
    pub commands: Vec<String>,
    pub scripts: Vec<String>,
    pub hooks: bool,
    pub plugin: bool,
}

impl Marks {
    pub fn is_harmless(&self) -> bool {
        *self == Self::default()
    }
}

/// Un archivo de una skill, con su ruta dentro de ella. Sin texto si no es de texto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    pub path: PathBuf,
    pub text: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Review {
    pub name: String,
    /// De dónde se copia.
    pub source: PathBuf,
    pub files: Vec<File>,
    pub marks: Marks,
    /// Enlaces que apuntan fuera de la skill. No se copian.
    pub skipped: Vec<PathBuf>,
    /// Por qué Claude no sabrá cuándo usarla.
    pub warning: Option<String>,
}

/// Las del workspace, en orden. `personal` es la carpeta de Claude Code de la persona.
pub fn list(root: &Path, personal: Option<&Path>) -> Vec<Skill> {
    let off = |file: &str| overrides(&root.join(".claude").join(file));
    let (mine, shared) = (off("settings.local.json"), off("settings.json"));
    let is_off = |map: &Map<String, Value>, name: &str| map.get(name) == Some(&"off".into());
    folders(&root.join(FOLDER))
        .into_iter()
        .map(|(name, path)| {
            let power = if is_off(&mine, &name) {
                Power::OffForMe
            } else if is_off(&shared, &name) && !mine.contains_key(&name) {
                Power::OffForAll
            } else {
                Power::On
            };
            Skill {
                description: field(&path, "description").unwrap_or_default(),
                shadowed: personal
                    .is_some_and(|dir| dir.join("skills").join(&name).join(MANIFEST).is_file()),
                name,
                path,
                power,
            }
        })
        .collect()
}

/// Las skills personales, para cargar una en el workspace.
pub fn personal(dir: &Path) -> Vec<(String, PathBuf)> {
    folders(&dir.join("skills"))
}

/// Un campo de texto del encabezado de la skill que hay en `dir`.
pub fn field(dir: &Path, name: &str) -> Option<String> {
    let text = fs::read_to_string(dir.join(MANIFEST)).ok()?;
    let fields = frontmatter::parse(frontmatter::split(&text).0?).ok()?;
    fields.get(name)?.as_str().map(str::to_owned)
}

/// Un valor del `metadata` de la skill, que Claude Code deja para otras herramientas.
pub fn metadata(dir: &Path, key: &str) -> Option<String> {
    metadata_of(&fs::read_to_string(dir.join(MANIFEST)).ok()?, key)
}

pub fn metadata_of(manifest: &str, key: &str) -> Option<String> {
    let fields = frontmatter::parse(frontmatter::split(manifest).0?).ok()?;
    fields
        .get("metadata")?
        .get(key)?
        .as_str()
        .map(str::to_owned)
}

/// Si el equipo la tiene apagada, también cuando la carpeta ya no está.
pub fn is_off_for_all(root: &Path, name: &str) -> bool {
    overrides(&root.join(".claude/settings.json")).get(name) == Some(&"off".into())
}

/// Lee una skill completa sin ejecutar nada de ella.
pub fn review(source: &Path) -> Result<Review, String> {
    let manifest = fs::read_to_string(source.join(MANIFEST))
        .map_err(|_| t!("skills.not_a_skill", file = MANIFEST).into_owned())?;
    let mut files = Vec::new();
    let mut skipped = Vec::new();
    collect(source, Path::new(""), &mut files, &mut skipped)
        .map_err(|err| t!("error.read", path = source.display(), err = err).into_owned())?;
    // Primero el SKILL.md y después el resto, en orden.
    files.sort_by_key(|file| (file.path != Path::new(MANIFEST), file.path.clone()));

    let (header, body) = frontmatter::split(&manifest);
    let fields = header.map(frontmatter::parse);
    let warning = match &fields {
        Some(Err(err)) => Some(t!("skills.bad_header", err = err).into_owned()),
        Some(Ok(fields)) if has_text(fields.get("description")) => None,
        _ => Some(t!("skills.no_description").into_owned()),
    };
    let fields = fields.and_then(Result::ok).unwrap_or_default();
    Ok(Review {
        name: source
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        source: source.to_owned(),
        marks: marks(&fields, body, &files),
        files,
        skipped,
        warning,
    })
}

/// Qué podrá ejecutar una skill con este encabezado, estas instrucciones y estos archivos.
pub fn marks(fields: &Map<String, Value>, body: &str, files: &[File]) -> Marks {
    let is_script = |file: &&File| {
        let known = [
            "py", "sh", "bash", "zsh", "js", "mjs", "ts", "rb", "pl", "rs", "ps1",
        ];
        let extension = file.path.extension().and_then(|ext| ext.to_str());
        let shebang = file
            .text
            .as_deref()
            .is_some_and(|text| text.starts_with("#!"));
        shebang || extension.is_some_and(|ext| known.contains(&ext))
    };
    Marks {
        tools: words(fields.get("allowed-tools")),
        commands: commands(body),
        scripts: files
            .iter()
            .filter(is_script)
            .map(|file| file.path.display().to_string())
            .collect(),
        hooks: fields.contains_key("hooks"),
        plugin: files
            .iter()
            .any(|file| file.path == Path::new(".claude-plugin/plugin.json")),
    }
}

/// Un nombre que Claude Code acepta como comando.
pub fn check_name(name: &str) -> Result<(), String> {
    let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_');
    if name.is_empty()
        || name.len() > 64
        || name.starts_with(['-', '_'])
        || !name.chars().all(allowed)
        || RESERVED.contains(&name)
    {
        return Err(t!("skills.bad_name", name = name).into_owned());
    }
    Ok(())
}

/// Lo que cambiaría en el workspace si estos archivos reemplazan a la skill que hay. Vacío si no
/// hay ninguna con ese nombre, o si es igual.
pub fn differences(root: &Path, name: &str, files: &[File]) -> Vec<PathBuf> {
    let target = root.join(FOLDER).join(name);
    let mut current = Vec::new();
    if collect(&target, Path::new(""), &mut current, &mut Vec::new()).is_err() {
        return Vec::new();
    }
    let paths: BTreeSet<_> = current.iter().chain(files).map(|file| &file.path).collect();
    let find = |list: &'_ [File], path: &Path| list.iter().find(|f| f.path == path).cloned();
    paths
        .into_iter()
        .filter(|path| find(&current, path) != find(files, path))
        .cloned()
        .collect()
}

pub fn exists(root: &Path, name: &str) -> bool {
    root.join(FOLDER).join(name).exists()
}

/// Copia la skill completa al workspace. Si ya hay una con ese nombre, la reemplaza.
pub fn install(root: &Path, name: &str, review: &Review) -> Result<(), String> {
    put(root, name, &|copy| {
        for file in &review.files {
            let to = copy.join(&file.path);
            fs::create_dir_all(to.parent().unwrap_or(copy))?;
            // Con sus permisos: un script tiene que seguir corriendo.
            fs::copy(review.source.join(&file.path), to)?;
        }
        Ok(())
    })
}

/// Escribe en el workspace una skill que no viene de una carpeta.
pub fn write(root: &Path, name: &str, files: &[(&Path, &str)]) -> Result<(), String> {
    put(root, name, &|copy| {
        for (path, text) in files {
            let to = copy.join(path);
            fs::create_dir_all(to.parent().unwrap_or(copy))?;
            fs::write(to, text)?;
        }
        Ok(())
    })
}

/// Arma la carpeta al lado y la cambia de nombre al final, para que nunca quede una a medias.
fn put(root: &Path, name: &str, fill: &dyn Fn(&Path) -> io::Result<()>) -> Result<(), String> {
    check_name(name)?;
    let target = root.join(FOLDER).join(name);
    let beside = |tag: &str| root.join(FOLDER).join(format!(".{name}.{tag}"));
    let (copy, old) = (beside("nueva"), beside("anterior"));
    let replace = || {
        for leftover in [&copy, &old] {
            if leftover.exists() {
                fs::remove_dir_all(leftover)?;
            }
        }
        fs::create_dir_all(&copy)?;
        fill(&copy)?;
        if target.exists() {
            fs::rename(&target, &old)?;
        }
        if let Err(err) = fs::rename(&copy, &target) {
            let _ = fs::rename(&old, &target);
            return Err(err);
        }
        if old.exists() {
            fs::remove_dir_all(&old)?;
        }
        Ok(())
    };
    replace().map_err(|err: io::Error| {
        let _ = fs::remove_dir_all(&copy);
        t!("error.write", path = target.display(), err = err).into_owned()
    })
}

pub fn remove(root: &Path, name: &str) -> Result<(), String> {
    let path = root.join(FOLDER).join(name);
    fs::remove_dir_all(&path)
        .map_err(|err| t!("error.remove", path = path.display(), err = err).into_owned())
}

/// Si al quitarla ya no se podrá recuperar.
pub fn is_unrecoverable(root: &Path, name: &str) -> bool {
    !git::is_committed(root, &Path::new(FOLDER).join(name))
}

/// Apaga o enciende una skill. `file` es `settings.local.json` para la persona o `settings.json`
/// para todos.
pub fn set_off(root: &Path, file: &str, name: &str, off: bool) -> Result<(), String> {
    let path = root.join(".claude").join(file);
    let mut all = overrides(&path);
    let was = (!all.is_empty()).then(|| Value::from(all.clone()));
    if off {
        all.insert(name.into(), "off".into());
    } else {
        all.remove(name);
    }
    let edit = Edit::Set {
        path: vec!["skillOverrides"],
        was,
        now: (!all.is_empty()).then(|| all.into()),
    };
    claude_settings::apply(&path, &[edit], true).map_err(|err| match err {
        claude_settings::EditError::Failed(err) => err,
        claude_settings::EditError::Conflict(_) => String::new(),
    })
}

/// Baja un repo de skills a `into`, con su último commit y sin preguntar credenciales.
pub fn download(url: &str, into: &Path) -> Result<Vec<PathBuf>, String> {
    let output = Command::new("git")
        .args(["clone", "--quiet", "--depth", "1", "--", url])
        .arg(into)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .output()
        .map_err(|err| t!("error.run_git", err = err).into_owned())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    let mut found = Vec::new();
    search(into, 0, &mut found);
    if found.is_empty() {
        return Err(t!("skills.none_in_repo").into_owned());
    }
    found.sort();
    Ok(found)
}

fn search(dir: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    if dir.join(MANIFEST).is_file() {
        found.push(dir.to_owned());
        return;
    }
    if depth == MAX_DEPTH {
        return;
    }
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let is_dir = entry.file_type().is_ok_and(|kind| kind.is_dir());
        if is_dir && entry.file_name() != ".git" {
            search(&entry.path(), depth + 1, found);
        }
    }
}

/// Las carpetas que tienen un `SKILL.md`, con su nombre.
fn folders(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut found: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| {
            (
                entry.file_name().to_string_lossy().into_owned(),
                entry.path(),
            )
        })
        .filter(|(name, path)| !name.starts_with('.') && path.join(MANIFEST).is_file())
        .collect();
    found.sort();
    found
}

fn collect(
    base: &Path,
    inside: &Path,
    files: &mut Vec<File>,
    skipped: &mut Vec<PathBuf>,
) -> io::Result<()> {
    for entry in fs::read_dir(base.join(inside))? {
        let entry = entry?;
        let path = inside.join(entry.file_name());
        let kind = entry.file_type()?;
        if entry.file_name() == ".git" {
            continue;
        }
        if kind.is_symlink() {
            let real = fs::canonicalize(entry.path()).unwrap_or_default();
            let is_inside = fs::canonicalize(base).is_ok_and(|base| real.starts_with(base));
            if !is_inside || !real.is_file() {
                skipped.push(path);
                continue;
            }
        } else if kind.is_dir() {
            collect(base, &path, files, skipped)?;
            continue;
        }
        let text = String::from_utf8(fs::read(entry.path())?).ok();
        files.push(File { path, text });
    }
    Ok(())
}

/// Los comandos entre `` !` `` y `` ` ``, y los de los bloques `` ```! ``.
fn commands(body: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut lines = body.lines();
    while let Some(line) = lines.next() {
        if line.trim() == "```!" {
            let block: Vec<_> = lines.by_ref().take_while(|l| l.trim() != "```").collect();
            found.push(block.join("\n"));
            continue;
        }
        let mut rest = line;
        while let Some((_, after)) = rest.split_once("!`") {
            let Some((command, tail)) = after.split_once('`') else {
                break;
            };
            found.push(command.to_owned());
            rest = tail;
        }
    }
    found
}

/// Una lista de herramientas, escrita como lista de YAML o separada por comas o espacios.
pub fn words(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|item| item.as_str().map(str::to_owned))
            .collect(),
        Some(Value::String(text)) => {
            let mut depth = 0;
            let is_separator = |c: char| {
                match c {
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    _ => {}
                }
                depth == 0 && matches!(c, ',' | ' ')
            };
            text.split(is_separator)
                .map(str::trim)
                .filter(|word| !word.is_empty())
                .map(str::to_owned)
                .collect()
        }
        _ => Vec::new(),
    }
}

fn has_text(value: Option<&Value>) -> bool {
    value
        .and_then(Value::as_str)
        .is_some_and(|text| !text.trim().is_empty())
}

fn overrides(path: &Path) -> Map<String, Value> {
    claude_settings::read_object(path)
        .ok()
        .and_then(|settings| settings.get("skillOverrides")?.as_object().cloned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{PermissionsExt, symlink};

    use super::*;

    const DEPLOY: &str = "---\nname: desplegar\ndescription: Publica una versión.\nallowed-tools: Bash(ssh *), Bash(docker *)\nhooks: {}\n---\nEstado: !`git status --short`\n\n```!\nls\npwd\n```\n";

    fn skill(dir: &Path, name: &str, manifest: &str) -> PathBuf {
        let path = dir.join(name);
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join(MANIFEST), manifest).unwrap();
        path
    }

    #[test]
    fn the_review_shows_what_a_skill_can_run() {
        let dir = tempfile::tempdir().unwrap();
        let source = skill(dir.path(), "desplegar", DEPLOY);
        fs::create_dir_all(source.join("scripts")).unwrap();
        fs::write(source.join("scripts/publicar"), "#!/bin/sh\n").unwrap();
        fs::write(source.join("logo.png"), [0xff, 0xfe]).unwrap();
        fs::create_dir(source.join(".git")).unwrap();
        fs::write(source.join(".git/config"), "").unwrap();
        symlink("/etc/hosts", source.join("fuera")).unwrap();
        symlink("SKILL.md", source.join("dentro.md")).unwrap();

        let review = review(&source).unwrap();
        assert_eq!(
            review.marks,
            Marks {
                tools: vec!["Bash(ssh *)".into(), "Bash(docker *)".into()],
                commands: vec!["git status --short".into(), "ls\npwd".into()],
                scripts: vec!["scripts/publicar".into()],
                hooks: true,
                plugin: false,
            }
        );
        assert_eq!(review.skipped, [PathBuf::from("fuera")]);
        assert_eq!(review.warning, None);
        let files: Vec<_> = review
            .files
            .iter()
            .map(|file| file.path.to_str().unwrap())
            .collect();
        assert_eq!(
            files,
            ["SKILL.md", "dentro.md", "logo.png", "scripts/publicar"]
        );
        assert_eq!(review.files[2].text, None);
    }

    #[test]
    fn a_folder_without_a_manifest_is_not_a_skill() {
        let dir = tempfile::tempdir().unwrap();
        assert!(review(dir.path()).is_err());
        let harmless = skill(dir.path(), "simple", "Haz esto");
        let found = review(&harmless).unwrap();
        assert!(found.marks.is_harmless() && found.warning.is_some());
        let broken = skill(dir.path(), "rota", "---\ndescription: [\n---\n");
        assert!(review(&broken).unwrap().warning.is_some());
    }

    #[test]
    fn installing_copies_everything_and_replacing_shows_the_changes() {
        let (dir, ws) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let source = skill(dir.path(), "desplegar", DEPLOY);
        let script = source.join("correr.sh");
        fs::write(&script, "#!/bin/sh\n").unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        let first = review(&source).unwrap();
        assert!(!exists(ws.path(), "desplegar"));
        install(ws.path(), "desplegar", &first).unwrap();
        let copy = ws.path().join(FOLDER).join("desplegar");
        let mode = fs::metadata(copy.join("correr.sh")).unwrap().permissions();
        assert_eq!(mode.mode() & 0o111, 0o111);
        assert!(differences(ws.path(), "desplegar", &first.files).is_empty());

        fs::remove_file(&script).unwrap();
        fs::write(source.join("nuevo.md"), "").unwrap();
        let second = review(&source).unwrap();
        assert_eq!(
            differences(ws.path(), "desplegar", &second.files),
            [PathBuf::from("correr.sh"), PathBuf::from("nuevo.md")]
        );
        install(ws.path(), "desplegar", &second).unwrap();
        assert!(!copy.join("correr.sh").exists());
        let left = fs::read_dir(ws.path().join(FOLDER)).unwrap().count();
        assert_eq!(left, 1);
    }

    #[test]
    fn a_failed_copy_leaves_the_previous_skill() {
        let ws = tempfile::tempdir().unwrap();
        write(ws.path(), "una", &[(Path::new(MANIFEST), "antes")]).unwrap();
        let failed = put(ws.path(), "una", &|_| Err(io::Error::other("sin espacio")));
        assert!(failed.is_err());
        let kept = fs::read_to_string(ws.path().join(FOLDER).join("una/SKILL.md"));
        assert_eq!(kept.unwrap(), "antes");
        assert_eq!(fs::read_dir(ws.path().join(FOLDER)).unwrap().count(), 1);
    }

    #[test]
    fn lists_each_skill_with_who_turned_it_off() {
        let (ws, home) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        for name in ["a", "b", "c"] {
            skill(
                &ws.path().join(FOLDER),
                name,
                "---\ndescription: Una\n---\n",
            );
        }
        fs::create_dir_all(ws.path().join(FOLDER).join("sin-manifiesto")).unwrap();
        skill(&home.path().join("skills"), "c", "x");
        set_off(ws.path(), "settings.local.json", "a", true).unwrap();
        set_off(ws.path(), "settings.json", "b", true).unwrap();

        let found: Vec<_> = list(ws.path(), Some(home.path()))
            .into_iter()
            .map(|s| (s.name, s.power, s.shadowed))
            .collect();
        assert_eq!(
            found,
            [
                ("a".to_owned(), Power::OffForMe, false),
                ("b".to_owned(), Power::OffForAll, false),
                ("c".to_owned(), Power::On, true)
            ]
        );
        set_off(ws.path(), "settings.local.json", "a", false).unwrap();
        assert_eq!(list(ws.path(), None)[0].power, Power::On);
        assert_eq!(personal(home.path()).len(), 1);
    }

    #[test]
    fn names_that_claude_code_rejects() {
        for name in [
            "",
            "synced",
            "anthropic-skills",
            "Con Espacio",
            "../a",
            "-a",
            ".a",
        ] {
            assert!(check_name(name).is_err(), "{name}");
        }
        assert!(check_name("respuestas-api").is_ok());
    }

    #[test]
    fn finds_every_skill_of_a_repo() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        skill(&repo.join("skills"), "una", DEPLOY);
        skill(&repo.join("otras/mas"), "dos", DEPLOY);
        for args in [
            &["init", "-q"][..],
            &["add", "."],
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.com",
                "commit",
                "-qm",
                "x",
            ],
        ] {
            let done = Command::new("git").current_dir(&repo).args(args).status();
            assert!(done.unwrap().success());
        }
        let url = format!("file://{}", repo.display());
        let found = download(&url, &dir.path().join("copia")).unwrap();
        let names: Vec<_> = found.iter().map(|p| p.file_name().unwrap()).collect();
        assert_eq!(names, ["dos", "una"]);
        assert!(download("file:///no/existe", &dir.path().join("otra")).is_err());
    }
}
