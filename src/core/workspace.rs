//! Un workspace es una carpeta con un manifiesto `workspace.repos`: una línea
//! `<carpeta> <url>` por repo. Los repos se clonan adentro y el workspace los ignora en git.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use rust_i18n::t;

use crate::core::sdd;

pub const MANIFEST: &str = "workspace.repos";

/// Scripts que entienden `clone` y `pull`, en orden de preferencia.
const SCRIPTS: [&str; 2] = ["repos.sh", "workspace.sh"];

/// Las specs del workspace, por estado. Ningún repo puede usar esta carpeta: al agregarlo entraría
/// al .gitignore, y git dejaría de ver las specs nuevas.
pub const SPECS: &str = "specs";
pub const SPEC_STATES: [&str; 3] = ["backlog", "in-progress", "archive"];

/// Lo de Claude Code. Parte de lo que se escribe ahí sale de otras funciones.
const CLAUDE: &str = ".claude";

/// Lo que se escribe al crear un workspace.
const TEMPLATE: [(&str, &str); 5] = [
    (MANIFEST, include_str!("../../template/workspace.repos")),
    ("repos.sh", include_str!("../../template/repos.sh")),
    (".gitignore", include_str!("../../template/gitignore")),
    ("CLAUDE.md", include_str!("../../template/CLAUDE.md")),
    (
        ".claude/settings.json",
        include_str!("../../template/claude-settings.json"),
    ),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repo {
    pub name: String,
    pub url: String,
}

/// Un repo por agregar. Con `name` vacío, la carpeta sale de la url.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewRepo {
    pub url: String,
    pub name: String,
}

impl NewRepo {
    pub fn folder(&self) -> &str {
        match self.name.trim() {
            "" => name_from_url(self.url.trim()),
            name => name,
        }
    }
}

/// Un alta de varios repos que se cortó a la mitad.
#[derive(Debug)]
pub struct Unfinished {
    pub err: String,
    /// Las carpetas de los que faltaron.
    pub left: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Workspace {
    pub root: PathBuf,
    pub repos: Vec<Repo>,
    /// Algo que no se pudo preparar al crearlo. El workspace sirve igual.
    pub warning: Option<String>,
}

/// Por qué una carpeta no se puede leer como workspace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// La carpeta no existe, o está en un disco que no está conectado.
    Gone,
    NoPermission,
    /// Existe, pero no tiene el manifiesto.
    NotAWorkspace,
    /// El manifiesto tiene un error, o no se pudo leer.
    Broken(String),
}

impl Workspace {
    /// Los repos de `root`, o por qué no se sabe.
    pub fn probe(root: &Path) -> Result<Vec<Repo>, Problem> {
        let from = |err: &io::Error, missing| match err.kind() {
            io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => missing,
            io::ErrorKind::PermissionDenied => Problem::NoPermission,
            _ => Problem::Broken(err.to_string()),
        };
        let folder = fs::metadata(root).map_err(|err| from(&err, Problem::Gone))?;
        if !folder.is_dir() {
            return Err(Problem::NotAWorkspace);
        }
        let text = fs::read_to_string(root.join(MANIFEST))
            .map_err(|err| from(&err, Problem::NotAWorkspace))?;
        parse_manifest(&text).map_err(Problem::Broken)
    }

    pub fn open(root: &Path) -> Result<Self, String> {
        let root = root
            .canonicalize()
            .map_err(|err| t!("error.open", path = root.display(), err = err))?;
        let manifest = root.join(MANIFEST);
        let text = fs::read_to_string(&manifest).map_err(|err| match err.kind() {
            io::ErrorKind::NotFound => {
                t!(
                    "error.not_a_workspace",
                    path = root.display(),
                    file = MANIFEST
                )
            }
            _ => t!("error.read", path = manifest.display(), err = err),
        })?;
        Ok(Self {
            repos: parse_manifest(&text)?,
            root,
            warning: None,
        })
    }

    /// Prepara `root` como workspace. Los archivos que ya existan se conservan tal cual.
    pub fn create(root: &Path) -> Result<Self, String> {
        Ok(Self::create_listing(root)?.0)
    }

    /// Lo mismo, y dice qué archivos escribió, con su ruta desde `root`, si el workspace es nuevo. En
    /// uno que ya existía no dice ninguno: lo que se le repone no es motivo para iniciar Git.
    pub fn create_listing(root: &Path) -> Result<(Self, Vec<String>), String> {
        let is_new = !root.join(MANIFEST).exists();
        let before = files_under(root, CLAUDE);
        let mut created = Vec::new();
        let mut write = |name: String, content: &str| {
            if create_file(&root.join(&name), content)? && !name.starts_with(CLAUDE) {
                created.push(name);
            }
            Ok::<_, String>(())
        };
        for (name, content) in TEMPLATE {
            write(name.to_owned(), content)?;
        }
        let mut workspace = Self::open(root)?;
        let specs = root.join(SPECS);
        let is_repo = specs.join(".git").exists()
            || workspace.repos.iter().any(|repo| is_reserved(&repo.name));
        if !is_repo && !specs.is_file() {
            for state in SPEC_STATES {
                // Git no guarda carpetas vacías.
                write(format!("{SPECS}/{state}/.gitkeep"), "")?;
            }
        }
        if is_new {
            // Si falla solo esto, el workspace sirve igual: queda con SDD apagado.
            workspace.warning = sdd::turn_on(root, sdd::DEFAULT, None).err();
        }
        created.extend(files_under(root, CLAUDE).difference(&before).cloned());
        if !is_new {
            created.clear();
        }
        Ok((workspace, created))
    }

    /// Los repos de `root` si ya es un workspace, sin crear nada.
    pub fn repos_in(root: &Path) -> Result<Vec<Repo>, String> {
        if root.join(MANIFEST).exists() {
            Ok(Self::open(root)?.repos)
        } else {
            Ok(Vec::new())
        }
    }

    pub fn name(&self) -> String {
        self.root.file_name().map_or_else(
            || self.root.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        )
    }

    pub fn path_of(&self, repo: &Repo) -> PathBuf {
        self.root.join(&repo.name)
    }

    pub fn script(&self) -> Option<PathBuf> {
        SCRIPTS
            .iter()
            .map(|name| self.root.join(name))
            .find(|path| path.is_file())
    }

    /// Agrega un repo al manifiesto y su carpeta al .gitignore. Con `name` vacío, la carpeta
    /// sale de la url.
    pub fn add_repo(&mut self, url: &str, name: &str) -> Result<(), String> {
        let repo = NewRepo {
            url: url.to_owned(),
            name: name.to_owned(),
        };
        let (url, name) = (repo.url.trim(), repo.folder());
        check_folder(name)?;
        validate_url(url)?;
        if self.repos.iter().any(|repo| repo.name == name) {
            return Err(t!("error.folder_taken", name = name).into_owned());
        }
        // Primero el .gitignore: si falla lo segundo, no queda un repo sin ignorar.
        append_line(&self.root.join(".gitignore"), &format!("/{name}/"))?;
        append_line(&self.root.join(MANIFEST), &format!("{name} {url}"))?;
        self.repos.push(Repo {
            name: name.to_owned(),
            url: url.to_owned(),
        });
        Ok(())
    }

    /// Si el repo ya está en el workspace, en cualquier carpeta y con cualquier forma de su url.
    pub fn has_repo(&self, url: &str) -> bool {
        contains(&self.repos, url)
    }

    /// Por qué no sirve la carpeta de cada repo, en el mismo orden. No escribe nada.
    pub fn check_folders(&self, repos: &[NewRepo]) -> Vec<Option<String>> {
        check_folders(Some(&self.root), &self.repos, repos)
    }

    /// Agrega varios repos a lo que hoy dice el manifiesto en disco. Los que ya están se saltan,
    /// así repetir un alta cortada no duplica nada.
    pub fn add_repos(&mut self, repos: &[NewRepo]) -> Result<(), Unfinished> {
        let fail = |err, left: &[NewRepo]| Unfinished {
            err,
            left: left.iter().map(|repo| repo.folder().to_owned()).collect(),
        };
        *self = Self::open(&self.root).map_err(|err| fail(err, repos))?;
        for (index, repo) in repos.iter().enumerate() {
            if !self.has_repo(&repo.url) {
                self.add_repo(&repo.url, &repo.name)
                    .map_err(|err| fail(err, &repos[index..]))?;
            }
        }
        Ok(())
    }
}

pub fn contains(repos: &[Repo], url: &str) -> bool {
    let wanted = identity(url);
    repos.iter().any(|repo| identity(&repo.url) == wanted)
}

/// Por qué no sirve la carpeta de cada repo nuevo, junto a los que ya están en `root`. Sin `root`
/// mira solo los nuevos entre sí.
pub fn check_folders(
    root: Option<&Path>,
    present: &[Repo],
    repos: &[NewRepo],
) -> Vec<Option<String>> {
    // En macOS, `API` y `api` son la misma carpeta.
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    repos
        .iter()
        .enumerate()
        .map(|(index, repo)| {
            let name = repo.folder();
            if let Err(err) = check_folder(name) {
                return Some(err);
            }
            let taken = present.iter().any(|repo| same(&repo.name, name))
                || root.is_some_and(|root| root.join(name).symlink_metadata().is_ok());
            if taken {
                return Some(t!("error.folder_taken", name = name).into_owned());
            }
            let repeated = repos[..index]
                .iter()
                .any(|other| same(other.folder(), name));
            repeated.then(|| t!("error.folder_twice", name = name).into_owned())
        })
        .collect()
}

/// Qué repo es una url: `servidor/dueño/nombre`, igual en HTTPS y en SSH. Una que no tenga esa
/// forma solo es igual a sí misma.
fn identity(url: &str) -> String {
    let url = url.trim();
    let (host, path) = match url.split_once("://") {
        Some((_, rest)) => rest.split_once('/').unwrap_or((rest, "")),
        // La forma corta de SSH. Una ruta del disco no lleva «:» antes de la primera barra.
        None => match url.split_once(':') {
            Some((host, path)) if !host.contains('/') => (host, path),
            _ => return url.to_owned(),
        },
    };
    let host = host.rsplit('@').next().unwrap_or_default();
    let host = match host.split(':').next().unwrap_or_default() {
        "ssh.github.com" | "www.github.com" => "github.com",
        host => host,
    };
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    format!("{host}/{path}").to_lowercase()
}

/// Los archivos de una carpeta y las que tenga adentro, con su ruta desde `root`.
fn files_under(root: &Path, folder: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for entry in fs::read_dir(root.join(folder))
        .into_iter()
        .flatten()
        .flatten()
    {
        let name = format!("{folder}/{}", entry.file_name().to_string_lossy());
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            found.extend(files_under(root, &name));
        } else {
            found.insert(name);
        }
    }
    found
}

/// Escribe un archivo nuevo, con sus carpetas. Si ya existe, lo deja como está y responde `false`.
fn create_file(path: &Path, content: &str) -> Result<bool, String> {
    let create = || {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)?;
        io::Write::write_all(&mut file, content.as_bytes())
    };
    match create() {
        Err(err) if err.kind() != io::ErrorKind::AlreadyExists => {
            Err(t!("error.create", path = path.display(), err = err).into_owned())
        }
        result => Ok(result.is_ok()),
    }
}

/// En macOS y Windows, `Specs` y `specs` son la misma carpeta.
fn is_reserved(name: &str) -> bool {
    name.eq_ignore_ascii_case(SPECS)
}

fn parse_manifest(text: &str) -> Result<Vec<Repo>, String> {
    let mut repos: Vec<Repo> = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let mut fields = line
            .split('#')
            .next()
            .unwrap_or_default()
            .split_whitespace();
        let Some(name) = fields.next() else { continue };
        let at = |err: String| {
            t!(
                "error.manifest_line",
                file = MANIFEST,
                line = index + 1,
                err = err
            )
            .into_owned()
        };
        validate_name(name).map_err(at)?;
        if repos.iter().any(|repo| repo.name == name) {
            return Err(at(t!("error.folder_repeated", name = name).into_owned()));
        }
        let url = fields.next().unwrap_or_default();
        repos.push(Repo {
            name: name.to_owned(),
            url: url.to_owned(),
        });
    }
    Ok(repos)
}

/// En qué línea tiene su error la lista de repos de `root`, si lo tiene.
pub fn broken_line(root: &Path) -> Option<usize> {
    let text = fs::read_to_string(root.join(MANIFEST)).ok()?;
    let lines: Vec<_> = text.lines().collect();
    (1..=lines.len()).find(|&count| parse_manifest(&lines[..count].join("\n")).is_err())
}

/// Si un repo nuevo puede usar esta carpeta.
fn check_folder(name: &str) -> Result<(), String> {
    validate_name(name)?;
    if is_reserved(name) {
        return Err(t!("error.folder_reserved", name = name).into_owned());
    }
    Ok(())
}

/// La carpeta queda siempre directamente dentro del workspace.
fn validate_name(name: &str) -> Result<(), String> {
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
    if name.is_empty() || name.starts_with(['-', '.']) || !name.chars().all(allowed) {
        return Err(t!("error.folder_invalid", name = name).into_owned());
    }
    Ok(())
}

pub fn validate_url(url: &str) -> Result<(), String> {
    if url.is_empty()
        || url.starts_with('-')
        || url.contains(|c: char| c.is_whitespace() || c == '#')
    {
        return Err(t!("error.url_invalid").into_owned());
    }
    // El manifiesto se versiona: un token en la url terminaría publicado.
    if let Some((scheme, rest)) = url.split_once("://")
        && scheme.starts_with("http")
        && rest
            .split('/')
            .next()
            .is_some_and(|host| host.contains('@'))
    {
        return Err(t!("error.url_credentials").into_owned());
    }
    Ok(())
}

fn name_from_url(url: &str) -> &str {
    let last = url
        .trim_end_matches('/')
        .rsplit(['/', ':'])
        .next()
        .unwrap_or_default();
    last.strip_suffix(".git").unwrap_or(last)
}

pub fn append_line(path: &Path, line: &str) -> Result<(), String> {
    let fail = |err: io::Error| t!("error.write", path = path.display(), err = err).into_owned();
    let mut text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == io::ErrorKind::NotFound => String::new(),
        Err(err) => return Err(fail(err)),
    };
    if text.lines().any(|existing| existing.trim() == line) {
        return Ok(());
    }
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(line);
    text.push('\n');
    fs::write(path, text).map_err(fail)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_ignores_comments_and_blank_lines() {
        let repos =
            parse_manifest("# nota\n\napi  https://x/api.git # la api\nweb git@x:o/web.git\n");
        let names: Vec<_> = repos
            .unwrap()
            .into_iter()
            .map(|r| (r.name, r.url))
            .collect();
        assert_eq!(
            names,
            [
                ("api".to_owned(), "https://x/api.git".to_owned()),
                ("web".to_owned(), "git@x:o/web.git".to_owned())
            ]
        );
    }

    #[test]
    fn manifest_rejects_folders_outside_the_workspace() {
        for line in [
            "../fuera https://x/a",
            "/tmp/a https://x/a",
            "a/b https://x/a",
            ".git https://x/a",
        ] {
            assert!(parse_manifest(line).is_err(), "{line}");
        }
        assert!(parse_manifest("a u\na u\n").is_err());
    }

    #[test]
    fn name_comes_from_the_url() {
        assert_eq!(name_from_url("https://github.com/o/mi-api.git"), "mi-api");
        assert_eq!(name_from_url("git@github.com:web.git"), "web");
        assert_eq!(name_from_url("https://github.com/o/web/"), "web");
    }

    #[test]
    fn create_keeps_existing_files_and_add_repo_persists() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("CLAUDE.md"), "mío").unwrap();
        fs::write(dir.path().join(".gitignore"), "/target").unwrap();

        let mut ws = Workspace::create(dir.path()).unwrap();
        assert!(ws.repos.is_empty());
        assert!(ws.script().unwrap().ends_with("repos.sh"));
        ws.add_repo("https://github.com/o/api.git", "").unwrap();
        assert!(ws.add_repo("https://github.com/o/api.git", "").is_err());

        assert_eq!(Workspace::open(dir.path()).unwrap().repos, ws.repos);
        assert_eq!(
            fs::read_to_string(dir.path().join("CLAUDE.md")).unwrap(),
            "mío"
        );
        assert_eq!(
            fs::read_to_string(dir.path().join(".gitignore")).unwrap(),
            "/target\n/api/\n"
        );
    }

    #[test]
    fn errors_keep_names_and_system_messages_as_they_are() {
        let _language = crate::core::i18n::testing("en");
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mi carpeta");
        let system = path.canonicalize().unwrap_err();
        assert_eq!(
            Workspace::open(&path).unwrap_err(),
            format!("Couldn't open {}: {system}", path.display())
        );
        assert_eq!(
            parse_manifest("año u").unwrap_err(),
            "workspace.repos, line 1: invalid folder “año”: use letters, numbers, “-”, “_” or \
             “.”, and don't start with “-” or “.”"
        );
    }

    #[test]
    fn a_new_workspace_keeps_its_structure_when_cloned() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("ws");
        fs::create_dir(&root).unwrap();
        Workspace::create(&root).unwrap();

        let git = |args: &[&str]| {
            let done = std::process::Command::new("git")
                .current_dir(&root)
                .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
                .args(args)
                .status();
            assert!(done.unwrap().success(), "{args:?}");
        };
        git(&["init", "-q"]);
        git(&["add", "."]);
        git(&["commit", "-qm", "inicial"]);
        git(&["clone", "-q", ".", "../copia"]);

        let copy = dir.path().join("copia");
        for (name, content) in TEMPLATE {
            assert_eq!(fs::read_to_string(copy.join(name)).unwrap(), content);
        }
        for state in SPEC_STATES {
            assert!(copy.join(SPECS).join(state).is_dir(), "{state}");
        }
        let sdd = sdd::read(&copy);
        assert!(sdd.on && !sdd.missing && sdd.skill == sdd::DEFAULT);
    }

    #[test]
    fn opening_an_older_workspace_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(MANIFEST), "specs https://x/specs.git\n").unwrap();
        assert_eq!(Workspace::open(dir.path()).unwrap().repos[0].name, "specs");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn create_keeps_a_specs_folder_that_was_already_there() {
        let created = |prepare: &dyn Fn(&Path)| {
            let dir = tempfile::tempdir().unwrap();
            prepare(dir.path());
            Workspace::create(dir.path()).unwrap();
            assert!(dir.path().join(".claude/settings.json").is_file());
            dir
        };
        let own = created(&|root| {
            fs::create_dir_all(root.join("specs/backlog")).unwrap();
            fs::write(root.join("specs/backlog/.gitkeep"), "mío").unwrap();
        });
        let kept = fs::read_to_string(own.path().join("specs/backlog/.gitkeep"));
        assert_eq!(kept.unwrap(), "mío");
        assert!(own.path().join("specs/archive").is_dir());

        let file = created(&|root| fs::write(root.join("specs"), "mío").unwrap());
        assert!(file.path().join("specs").is_file());

        let repo = created(&|root| fs::create_dir_all(root.join("specs/.git")).unwrap());
        assert!(!repo.path().join("specs/backlog").exists());

        let listed = created(&|root| fs::write(root.join(MANIFEST), "specs u\n").unwrap());
        assert!(!listed.path().join("specs").exists());
    }

    #[test]
    fn a_repo_cannot_take_the_specs_folder() {
        let dir = tempfile::tempdir().unwrap();
        let mut ws = Workspace::create(dir.path()).unwrap();
        for name in ["specs", "Specs"] {
            assert!(ws.add_repo("https://github.com/o/a.git", name).is_err());
        }
        assert!(ws.add_repo("https://github.com/o/specs.git", "").is_err());
        assert!(
            ws.add_repo("https://github.com/o/specs.git", "api-specs")
                .is_ok()
        );
        let ignored = fs::read_to_string(dir.path().join(".gitignore")).unwrap();
        assert!(!ignored.contains("/specs/"));
    }

    #[test]
    fn urls_with_credentials_or_options_are_rejected() {
        assert!(validate_url("https://user:token@github.com/o/a.git").is_err());
        assert!(validate_url("--upload-pack=x").is_err());
        assert!(validate_url("git@github.com:o/a.git").is_ok());
        assert!(validate_url("ssh://git@github.com/o/a.git").is_ok());
    }

    fn new(url: &str, name: &str) -> NewRepo {
        NewRepo {
            url: url.into(),
            name: name.into(),
        }
    }

    #[test]
    fn a_repo_is_the_same_in_https_and_ssh() {
        let dir = tempfile::tempdir().unwrap();
        let mut ws = Workspace::create(dir.path()).unwrap();
        ws.add_repo("git@github.com:org/web.git", "otra").unwrap();
        for url in [
            "https://github.com/org/web.git",
            "https://github.com/Org/Web",
            "https://github.com/org/web/",
            "ssh://git@github.com/org/web.git",
            "ssh://git@ssh.github.com:443/org/web.git",
        ] {
            assert!(ws.has_repo(url), "{url}");
        }
        for url in [
            "https://gitlab.com/org/web.git",
            "https://github.com/org/web2",
            "https://github.com/otra/web",
            "/org/web",
        ] {
            assert!(!ws.has_repo(url), "{url}");
        }
    }

    #[test]
    fn several_repos_are_added_with_the_same_format() {
        let dir = tempfile::tempdir().unwrap();
        let mut ws = Workspace::create(dir.path()).unwrap();
        let repos = [
            new("https://github.com/o/api.git", ""),
            new("https://github.com/o/web.git", "sitio"),
        ];
        assert_eq!(ws.check_folders(&repos), [None, None]);

        // Una sesión de Claude cambia el manifiesto con el panel abierto.
        let manifest = dir.path().join(MANIFEST);
        let text = fs::read_to_string(&manifest).unwrap();
        fs::write(&manifest, format!("{text}infra https://x/o/infra.git\n")).unwrap();

        ws.add_repos(&repos).unwrap();
        ws.add_repos(&repos).unwrap();
        let names: Vec<_> = ws.repos.iter().map(|repo| repo.name.as_str()).collect();
        assert_eq!(names, ["infra", "api", "sitio"]);
        let lines = fs::read_to_string(&manifest).unwrap();
        assert!(lines.ends_with(
            "infra https://x/o/infra.git\napi https://github.com/o/api.git\n\
             sitio https://github.com/o/web.git\n"
        ));
        let ignored = fs::read_to_string(dir.path().join(".gitignore")).unwrap();
        assert!(ignored.ends_with("/api/\n/sitio/\n"));
    }

    #[test]
    fn folders_that_cannot_be_used_are_found_before_writing() {
        let dir = tempfile::tempdir().unwrap();
        let mut ws = Workspace::create(dir.path()).unwrap();
        ws.add_repo("https://github.com/o/web.git", "").unwrap();
        fs::create_dir(dir.path().join("docs")).unwrap();
        let before = fs::read_to_string(dir.path().join(MANIFEST)).unwrap();
        let url = "https://github.com/x/";
        let repos: Vec<_> = ["api", "Web", "docs", ".github", "specs", "libre"]
            .iter()
            .map(|name| new(&format!("{url}{name}"), ""))
            .chain([new("https://github.com/y/api", "")])
            .collect();
        let usable: Vec<_> = ws
            .check_folders(&repos)
            .iter()
            .map(Option::is_none)
            .collect();
        assert_eq!(usable, [true, false, false, false, false, true, false]);
        assert_eq!(
            fs::read_to_string(dir.path().join(MANIFEST)).unwrap(),
            before
        );
    }

    #[test]
    fn a_write_that_fails_names_what_is_left_and_can_be_repeated() {
        let dir = tempfile::tempdir().unwrap();
        let mut ws = Workspace::create(dir.path()).unwrap();
        // La segunda url no se puede escribir en el manifiesto.
        let mut repos = [
            new("https://github.com/o/api.git", ""),
            new("https://t@github.com/o/web.git", ""),
            new("https://github.com/o/infra.git", ""),
        ];
        let unfinished = ws.add_repos(&repos).unwrap_err();
        assert_eq!(unfinished.left, ["web", "infra"]);
        assert_eq!(ws.repos.len(), 1);

        repos[1].url = "https://github.com/o/web.git".into();
        ws.add_repos(&repos).unwrap();
        let count = |file: &str, line: &str| {
            let text = fs::read_to_string(dir.path().join(file)).unwrap();
            text.lines().filter(|other| *other == line).count()
        };
        assert_eq!(count(MANIFEST, "api https://github.com/o/api.git"), 1);
        assert_eq!(count(".gitignore", "/api/"), 1);
        assert_eq!(Workspace::open(dir.path()).unwrap().repos.len(), 3);
    }

    #[test]
    fn a_folder_that_cannot_be_read_says_which_problem_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("ws");
        assert_eq!(Workspace::probe(&root), Err(Problem::Gone));
        fs::write(&root, "").unwrap();
        assert_eq!(Workspace::probe(&root), Err(Problem::NotAWorkspace));
        assert_eq!(Workspace::probe(&root.join("a")), Err(Problem::Gone));
        fs::remove_file(&root).unwrap();
        fs::create_dir(&root).unwrap();
        assert_eq!(Workspace::probe(&root), Err(Problem::NotAWorkspace));
        fs::write(root.join(MANIFEST), "api u\nweb u\n").unwrap();
        assert_eq!(Workspace::probe(&root).unwrap().len(), 2);
        fs::write(root.join(MANIFEST), "api u\napi u\n").unwrap();
        assert!(matches!(Workspace::probe(&root), Err(Problem::Broken(_))));
        assert_eq!(broken_line(&root), Some(2));
    }
}
