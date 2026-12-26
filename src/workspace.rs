//! Un workspace es una carpeta con un manifiesto `workspace.repos`: una línea
//! `<carpeta> <url>` por repo. Los repos se clonan adentro y el workspace los ignora en git.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use rust_i18n::t;

pub const MANIFEST: &str = "workspace.repos";

/// Scripts que entienden `clone` y `pull`, en orden de preferencia.
const SCRIPTS: [&str; 2] = ["repos.sh", "workspace.sh"];

/// Lo que se escribe al crear un workspace.
const TEMPLATE: [(&str, &str); 4] = [
    (MANIFEST, include_str!("../template/workspace.repos")),
    ("repos.sh", include_str!("../template/repos.sh")),
    (".gitignore", include_str!("../template/gitignore")),
    ("CLAUDE.md", include_str!("../template/CLAUDE.md")),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repo {
    pub name: String,
    pub url: String,
}

#[derive(Clone, Debug)]
pub struct Workspace {
    pub root: PathBuf,
    pub repos: Vec<Repo>,
}

impl Workspace {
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
        })
    }

    /// Prepara `root` como workspace. Los archivos que ya existan se conservan tal cual.
    pub fn create(root: &Path) -> Result<Self, String> {
        for (name, content) in TEMPLATE {
            let path = root.join(name);
            let created = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path);
            match created.and_then(|mut file| io::Write::write_all(&mut file, content.as_bytes())) {
                Err(err) if err.kind() != io::ErrorKind::AlreadyExists => {
                    return Err(t!("error.create", path = path.display(), err = err).into_owned());
                }
                _ => {}
            }
        }
        Self::open(root)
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
        let url = url.trim();
        let name = match name.trim() {
            "" => name_from_url(url),
            name => name,
        };
        validate_name(name)?;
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

/// La carpeta queda siempre directamente dentro del workspace.
fn validate_name(name: &str) -> Result<(), String> {
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
    if name.is_empty() || name.starts_with(['-', '.']) || !name.chars().all(allowed) {
        return Err(t!("error.folder_invalid", name = name).into_owned());
    }
    Ok(())
}

fn validate_url(url: &str) -> Result<(), String> {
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

fn append_line(path: &Path, line: &str) -> Result<(), String> {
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
        crate::i18n::set("en");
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
    fn urls_with_credentials_or_options_are_rejected() {
        assert!(validate_url("https://user:token@github.com/o/a.git").is_err());
        assert!(validate_url("--upload-pack=x").is_err());
        assert!(validate_url("git@github.com:o/a.git").is_ok());
        assert!(validate_url("ssh://git@github.com/o/a.git").is_ok());
    }
}
