//! El workspace como repo de Git: su primer commit, lo que se publicaría y la primera subida a
//! GitHub. Después de publicar, RepoDeck no hace commits ni push.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use rust_i18n::t;
use serde::Deserialize;

use crate::core::git::{self, RepoState, Status};
use crate::core::workspace::{Repo, append_line};
use crate::services::github::{self, Failure, HOST};
use crate::services::tools::{self, Output, Tools};

/// Ajustes de RepoDeck en el `.git/config` del workspace.
const FIRST: &str = "repodeck.first";
const PENDING: &str = "repodeck.pending";

/// Los ajustes de Claude Code de cada persona nunca se publican.
const PERSONAL: &str = ".claude/settings.local.json";

/// Dónde está el workspace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// La carpeta no es un repo de Git.
    NoGit,
    /// Solo en este computador.
    Local,
    Remote {
        /// `dueño/nombre` si está en GitHub; si no, la url.
        name: String,
        on_github: bool,
        /// Falta la primera subida.
        pending: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Overview {
    pub place: Place,
    pub status: Option<Status>,
}

/// Lee dónde está el workspace, sin red.
pub fn overview(root: &Path) -> Overview {
    let status = match git::read(root) {
        RepoState::Ready(status) => Some(status),
        _ => None,
    };
    let place = if !root.join(".git").exists() {
        Place::NoGit
    } else {
        match remote(root) {
            None => Place::Local,
            Some(url) => {
                let name = on_github(&url);
                Place::Remote {
                    on_github: name.is_some(),
                    name: name.unwrap_or(url),
                    pending: config(root, PENDING).is_some(),
                }
            }
        }
    };
    Overview { place, status }
}

/// La url del remoto: `origin` o, si no existe, el primero.
fn remote(root: &Path) -> Option<String> {
    let names = git(root, &["remote"]).ok()?;
    let name = names
        .lines()
        .find(|name| *name == "origin")
        .or_else(|| names.lines().next())?;
    config(root, &format!("remote.{name}.url"))
}

fn on_github(url: &str) -> Option<String> {
    let rest = [
        "https://github.com/",
        "git@github.com:",
        "ssh://git@github.com/",
    ]
    .iter()
    .find_map(|start| url.strip_prefix(start))?;
    let rest = rest.trim_end_matches('/');
    Some(rest.strip_suffix(".git").unwrap_or(rest).to_owned())
}

/// Un comando corto de git, sin red. Devuelve su salida o su error.
fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        // Los nombres de archivo van tal cual: un `*` no es un comodín.
        .env("GIT_LITERAL_PATHSPECS", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .map_err(|err| t!("error.run_git", err = err).into_owned())?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

fn config(root: &Path, key: &str) -> Option<String> {
    let value = git(root, &["config", "--get", key]).ok()?;
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

/// El repo que contiene a `path`, si no es la misma carpeta.
pub fn outer_repo(path: &Path) -> Option<PathBuf> {
    let path = path.canonicalize().ok()?;
    let top = PathBuf::from(
        git(&path, &["rev-parse", "--show-toplevel"])
            .ok()?
            .trim_end(),
    );
    let top = top.canonicalize().ok()?;
    (top != path).then_some(top)
}

pub fn init(root: &Path) -> Result<(), String> {
    git(root, &["init", "--quiet", "--initial-branch=main"]).map(|_| ())
}

/// Con qué nombre se firman los commits.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Identity {
    pub name: String,
    pub email: String,
}

impl Identity {
    pub fn is_complete(&self) -> bool {
        !self.name.trim().is_empty() && self.email.contains('@')
    }
}

pub fn identity(root: &Path) -> Option<Identity> {
    let from_env = |name| std::env::var(name).ok().filter(|value| !value.is_empty());
    Some(Identity {
        name: config(root, "user.name").or_else(|| from_env("GIT_AUTHOR_NAME"))?,
        email: config(root, "user.email").or_else(|| from_env("GIT_AUTHOR_EMAIL"))?,
    })
}

/// La guarda solo para este workspace.
pub fn set_identity(root: &Path, identity: &Identity) -> Result<(), String> {
    for (key, value) in [
        ("user.name", &identity.name),
        ("user.email", &identity.email),
    ] {
        git(root, &["config", "--local", key, value.trim()])?;
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// Git no sabe con qué nombre firmar.
    NoIdentity,
    Git(String),
}

impl From<String> for Trouble {
    fn from(err: String) -> Self {
        Self::Git(err)
    }
}

/// Deja un workspace recién creado en Git, con un commit de los archivos que escribió RepoDeck. Si
/// la carpeta ya era un repo, o no se escribió ningún archivo, no toca nada.
pub fn first_commit(tools: &Tools, root: &Path, created: &[String]) -> Result<(), Trouble> {
    if created.is_empty() {
        return Ok(());
    }
    if !root.join(".git").exists() {
        init(root)?;
        // Marca que este repo lo inició RepoDeck: si falta la firma, el commit se hace después.
        git(root, &["config", "--local", FIRST, "pending"])?;
    }
    if config(root, FIRST).as_deref() != Some("pending") {
        return Ok(());
    }
    if identity(root).is_none() {
        return Err(Trouble::NoIdentity);
    }
    // Con --force: son archivos nuestros, aunque la persona ignore `.claude` en todos sus repos.
    let mut args = vec!["add", "--force", "--"];
    args.extend(created.iter().map(String::as_str));
    git(root, &args)?;
    commit_staged(tools, root, &t!("publish.first_commit"))?;
    let head = git(root, &["rev-parse", "HEAD"])?;
    git(root, &["config", "--local", FIRST, head.trim()])?;
    Ok(())
}

/// Hace el commit con el entorno de la persona, por si firma o tiene hooks.
fn commit_staged(tools: &Tools, root: &Path, message: &str) -> Result<(), String> {
    let root = root.display().to_string();
    let argv = [
        "git",
        "-C",
        &root,
        "commit",
        "--quiet",
        "--message",
        message,
    ];
    let output = tools
        .patient()
        .run(&argv)
        .map_err(|failure| Failure::from_run(failure).message())?;
    if output.ok() {
        Ok(())
    } else {
        Err(last_lines(&output))
    }
}

fn last_lines(output: &Output) -> String {
    let text = if output.stderr.is_empty() {
        output.text()
    } else {
        output.stderr.clone()
    };
    let lines: Vec<_> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    lines[lines.len().saturating_sub(4)..].join("\n")
}

/// Un archivo que subiría.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    pub path: String,
    /// Ya está en un commit: dejarlo fuera de la lista no lo saca de ahí.
    pub in_history: bool,
    /// Por su nombre, puede tener una llave o una contraseña.
    pub secret: bool,
}

/// Lo que hay que saber antes de publicar.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Contents {
    pub files: Vec<File>,
    /// Commits que RepoDeck no hizo y que se publican también.
    pub commits: u32,
}

/// Todo lo que subiría: lo que hay en la carpeta y lo que está en la historia. Los repos clonados
/// quedan fuera.
pub fn contents(root: &Path, repos: &[Repo]) -> Result<Contents, String> {
    let has_commits = git(root, &["rev-parse", "--verify", "--quiet", "HEAD"]).is_ok();
    let (mut history, mut commits) = (BTreeSet::new(), 0);
    if has_commits {
        let log = [
            "-c",
            "log.showRoot=true",
            "log",
            "-m",
            "--no-renames",
            "--name-only",
            "--format=",
            "-z",
        ];
        history = split(&git(root, &log)?);
        let count = git(root, &["rev-list", "--count", "HEAD"])?;
        commits = count.trim().parse().unwrap_or(0);
        let ours = config(root, FIRST).is_some_and(|first| {
            git(root, &["merge-base", "--is-ancestor", &first, "HEAD"]).is_ok()
        });
        commits -= u32::from(ours && commits > 0);
    }
    let mut present = split(&git(root, &["ls-files", "-z"])?);
    present.extend(split(&git(
        root,
        &["ls-files", "--others", "--exclude-standard", "-z"],
    )?));
    present.retain(|path| !is_in_a_repo(path, repos) && path != PERSONAL);
    let mut files: Vec<_> = history
        .union(&present)
        .map(|path| File {
            path: path.clone(),
            in_history: history.contains(path),
            secret: is_secret(path),
        })
        .collect();
    // Primero lo que hay que mirar. Las skills van al final, porque traen muchos archivos.
    files.sort_by_key(|file| (!file.secret, file.path.starts_with(".claude/skills/")));
    Ok(Contents { files, commits })
}

fn split(output: &str) -> BTreeSet<String> {
    output
        .split('\0')
        .map(|path| path.trim_start_matches('\n'))
        .filter(|path| !path.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Los repos clonados salen como `api/`, si el .gitignore no los nombra, o como sus archivos.
fn is_in_a_repo(path: &str, repos: &[Repo]) -> bool {
    let folder = path.split('/').next().unwrap_or_default();
    path.ends_with('/') || (path != folder && repos.iter().any(|repo| repo.name == folder))
}

fn is_secret(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or_default().to_lowercase();
    let example = [".example", ".sample", ".template", ".dist"]
        .iter()
        .any(|end| name.ends_with(end));
    let key = ["id_rsa", "id_dsa", "id_ecdsa", "id_ed25519", ".netrc"].contains(&name.as_str());
    let kind = [".pem", ".key", ".p12", ".pfx", ".keystore"]
        .iter()
        .any(|end| name.ends_with(end));
    let env = name == ".env" || name.starts_with(".env.") || name.ends_with(".env");
    path == PERSONAL || key || kind || (env && !example)
}

/// Agrega al .gitignore lo que la persona dejó fuera y hace un commit con el resto, si hay algo
/// nuevo. `chosen` son los archivos marcados.
pub fn commit(
    tools: &Tools,
    root: &Path,
    repos: &[Repo],
    contents: &Contents,
    chosen: &BTreeSet<String>,
) -> Result<(), Trouble> {
    if identity(root).is_none() {
        return Err(Trouble::NoIdentity);
    }
    let ignore = root.join(".gitignore");
    append_line(&ignore, PERSONAL)?;
    for repo in repos {
        append_line(&ignore, &format!("/{}/", repo.name))?;
    }
    for file in &contents.files {
        if !chosen.contains(&file.path) && !file.in_history {
            append_line(&ignore, &ignored(&file.path))?;
        }
    }
    // Lo que ya estuviera preparado para un commit y no se eligió sale de ahí.
    let staged: Vec<_> = split(&git(root, &["ls-files", "-z"])?)
        .into_iter()
        .filter(|path| {
            let known = contents.files.iter().find(|file| file.path == *path);
            known.is_none_or(|file| !file.in_history && !chosen.contains(path))
        })
        .collect();
    let list = root.join(".git").join("repodeck-files");
    let from_list = format!("--pathspec-from-file={}", list.display());
    let write = |paths: &mut dyn Iterator<Item = &String>| {
        let text: String = paths.map(|path| format!("{path}\0")).collect();
        fs::write(&list, text)
            .map_err(|err| t!("error.write", path = list.display(), err = err).into_owned())
    };
    let result = (|| {
        if !staged.is_empty() {
            write(&mut staged.iter())?;
            let args = [
                "rm",
                "--cached",
                "--quiet",
                &from_list,
                "--pathspec-file-nul",
            ];
            git(root, &args)?;
        }
        let known = split(&git(root, &["ls-files", "-z"])?);
        let mut add: BTreeSet<_> = chosen
            .iter()
            // Uno que solo queda en la historia ya no está en la carpeta ni en el índice.
            .filter(|path| known.contains(*path) || root.join(path).symlink_metadata().is_ok())
            .cloned()
            .collect();
        let left_out = |path: &str| {
            let file = contents.files.iter().find(|file| file.path == path);
            file.is_some() && !chosen.contains(path)
        };
        if !left_out(".gitignore") {
            add.insert(".gitignore".to_owned());
        }
        write(&mut add.iter())?;
        git(root, &["add", "--force", &from_list, "--pathspec-file-nul"])?;
        Ok::<_, String>(())
    })();
    let _ = fs::remove_file(&list);
    result?;
    let nothing_new = git(root, &["diff", "--cached", "--quiet"]).is_ok();
    let has_commits = git(root, &["rev-parse", "--verify", "--quiet", "HEAD"]).is_ok();
    if !nothing_new || !has_commits {
        commit_staged(tools, root, &t!("publish.commit"))?;
    }
    Ok(())
}

/// La línea del .gitignore que nombra solo ese archivo.
fn ignored(path: &str) -> String {
    let mut line = String::from("/");
    for c in path.chars() {
        match c {
            '*' | '?' | '[' | ']' | '\\' => line.extend(['\\', c]),
            // No se puede escribir en una línea: que valga cualquiera.
            '\n' | '\r' => line.push('?'),
            c => line.push(c),
        }
    }
    if line.ends_with(' ') {
        line.pop();
        line.push_str("\\ ");
    }
    line
}

/// Las organizaciones donde la cuenta podría crear el repo.
pub fn organizations(tools: &Tools) -> Result<Vec<String>, Failure> {
    let args = ["--paginate", "user/orgs?per_page=100", "--jq", ".[].login"];
    let output = github::api(tools, &args, |_| true)?;
    Ok(output.text().lines().map(str::to_owned).collect())
}

/// El repo por crear.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    pub owner: String,
    /// El dueño es una organización y no el perfil.
    pub organization: bool,
    pub name: String,
    pub public: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    NameTaken,
    /// La organización no deja, con el mensaje de GitHub.
    NotAllowed(String),
    /// GitHub lo creó con otra visibilidad: no se sube nada.
    WrongVisibility,
    Failed(Failure),
}

#[derive(Deserialize)]
struct Created {
    clone_url: String,
    private: bool,
}

/// Crea el repo vacío y devuelve su url.
pub fn create(tools: &Tools, order: &Order) -> Result<String, Refusal> {
    let endpoint = if order.organization {
        format!("orgs/{}/repos", order.owner)
    } else {
        "user/repos".to_owned()
    };
    let argv = [
        "gh",
        "api",
        "--hostname",
        HOST,
        "--method",
        "POST",
        &endpoint,
        "--raw-field",
        &format!("name={}", order.name),
        "--field",
        &format!("private={}", !order.public),
        "--jq",
        "{clone_url, private}",
    ];
    let output = tools
        .run(&argv)
        .map_err(|failure| Refusal::Failed(Failure::from_run(failure)))?;
    if !output.ok() {
        return Err(refusal(&output, order));
    }
    let created: Created = serde_json::from_str(output.text().trim()).map_err(|err| {
        let message = t!("github.unreadable", err = err).into_owned();
        Refusal::Failed(Failure::Other(message))
    })?;
    if created.private == order.public {
        return Err(Refusal::WrongVisibility);
    }
    Ok(created.clone_url)
}

fn refusal(output: &Output, order: &Order) -> Refusal {
    let all = format!("{} {}", output.text(), output.stderr).to_lowercase();
    if all.contains("already exists") {
        return Refusal::NameTaken;
    }
    match Failure::from_output(output) {
        Failure::Other(message)
            if order.organization
                && ["http 403", "http 404", "http 422"]
                    .iter()
                    .any(|code| all.contains(code)) =>
        {
            Refusal::NotAllowed(message)
        }
        failure => Refusal::Failed(failure),
    }
}

/// Conecta el workspace con su repo nuevo. Queda marcado hasta la primera subida.
pub fn connect(root: &Path, url: &str) -> Result<(), String> {
    git(root, &["config", "--local", PENDING, "true"])?;
    git(root, &["remote", "add", "origin", url]).map(|_| ())
}

/// La primera subida. Usa la sesión de `gh` solo en este comando, sin tocar la configuración de
/// git de la persona.
pub fn push(tools: &Tools, root: &Path) -> Result<(), String> {
    let branch = git(root, &["symbolic-ref", "--short", "HEAD"])?;
    let folder = root.display().to_string();
    let argv = [
        "git",
        "-C",
        &folder,
        "-c",
        "credential.https://github.com.helper=",
        "-c",
        "credential.https://github.com.helper=!gh auth git-credential",
        "push",
        "--progress",
        "--set-upstream",
        "origin",
        branch.trim(),
    ];
    let output = tools
        .patient()
        .run(&argv)
        .map_err(|failure| match failure {
            tools::Failure::Silent => t!("publish.push_silent").into_owned(),
            failure => Failure::from_run(failure).message(),
        })?;
    if !output.ok() {
        return Err(last_lines(&output));
    }
    git(root, &["config", "--local", "--unset", PENDING]).map(|_| ())
}

/// Si el repo es privado. `None` si no se pudo saber.
pub fn is_private(tools: &Tools, name: &str) -> Option<bool> {
    let endpoint = format!("repos/{name}");
    let output = github::api(tools, &[&endpoint, "--jq", ".private"], |_| true).ok()?;
    output.text().trim().parse().ok()
}

/// Un nombre que GitHub acepta, a partir del de la carpeta.
pub fn suggested_name(folder: &str) -> String {
    let name: String = folder
        .chars()
        .map(|c| if is_name_char(c) { c } else { '-' })
        .take(100)
        .collect();
    let name = name.trim_matches('-');
    if is_valid_name(name) {
        name.to_owned()
    } else {
        "workspace".to_owned()
    }
}

pub fn is_valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 100
        && !matches!(name, "." | "..")
        && name.chars().all(is_name_char)
}

fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::workspace::Workspace;

    /// Git sin la configuración de quien corre las pruebas no se puede fijar por proceso: se firma
    /// en cada carpeta.
    fn sign(root: &Path) {
        let identity = Identity {
            name: "Ana".into(),
            email: "ana@example.com".into(),
        };
        set_identity(root, &identity).unwrap();
    }

    fn write(root: &Path, name: &str, text: &str) {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn tracked(root: &Path) -> Vec<String> {
        let files = git(root, &["ls-tree", "-r", "--name-only", "-z", "HEAD"]).unwrap();
        split(&files).into_iter().collect()
    }

    fn paths(contents: &Contents) -> Vec<&str> {
        contents.files.iter().map(|f| f.path.as_str()).collect()
    }

    fn all(contents: &Contents) -> BTreeSet<String> {
        contents.files.iter().map(|f| f.path.clone()).collect()
    }

    /// Un workspace nuevo en Git, con sus archivos en el primer commit.
    fn workspace(dir: &Path) -> (Workspace, Tools) {
        let (workspace, created) = Workspace::create_listing(dir).unwrap();
        let tools = Tools::default();
        init(&workspace.root).unwrap();
        git(&workspace.root, &["config", FIRST, "pending"]).unwrap();
        sign(&workspace.root);
        first_commit(&tools, &workspace.root, &created).unwrap();
        (workspace, tools)
    }

    #[test]
    fn a_new_workspace_gets_one_commit_with_its_own_files() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("notas.md"), "mías").unwrap();
        fs::write(dir.path().join("CLAUDE.md"), "mío").unwrap();
        let (workspace, tools) = workspace(dir.path());
        let root = &workspace.root;
        let (skill, rest): (Vec<_>, Vec<_>) = tracked(root)
            .into_iter()
            .partition(|path| path.starts_with(".claude/skills/spec-driven/"));
        assert!(!skill.is_empty());
        assert_eq!(
            rest,
            [
                ".claude/sdd.json",
                ".claude/settings.json",
                ".gitignore",
                "repos.sh",
                "specs/archive/.gitkeep",
                "specs/backlog/.gitkeep",
                "specs/in-progress/.gitkeep",
                "workspace.repos"
            ]
        );
        assert_eq!(overview(root).place, Place::Local);
        assert_eq!(contents(root, &[]).unwrap().commits, 0);
        // Repetirlo no hace otro.
        first_commit(&tools, root, &["notas.md".into()]).unwrap();
        assert_eq!(git(root, &["rev-list", "--count", "HEAD"]).unwrap(), "1\n");
    }

    #[test]
    fn a_folder_already_in_git_keeps_its_history() {
        let dir = tempfile::tempdir().unwrap();
        init(dir.path()).unwrap();
        sign(dir.path());
        write(dir.path(), "a", "1");
        git(dir.path(), &["add", "a"]).unwrap();
        git(dir.path(), &["commit", "-qm", "mío"]).unwrap();
        let (_, created) = Workspace::create_listing(dir.path()).unwrap();
        first_commit(&Tools::default(), dir.path(), &created).unwrap();
        assert_eq!(tracked(dir.path()), ["a"]);
        assert_eq!(contents(dir.path(), &[]).unwrap().commits, 1);

        assert_eq!(overview(dir.path()).place, Place::Local);
        for (url, name, on_github) in [
            ("git@github.com:o/ws.git", "o/ws", true),
            ("https://gitlab.com/o/ws", "https://gitlab.com/o/ws", false),
        ] {
            git(dir.path(), &["remote", "add", "origin", url]).unwrap();
            let place = Place::Remote {
                name: name.into(),
                on_github,
                pending: false,
            };
            assert_eq!(overview(dir.path()).place, place);
            git(dir.path(), &["remote", "remove", "origin"]).unwrap();
        }
    }

    #[test]
    fn a_folder_inside_another_repo_is_noticed() {
        let dir = tempfile::tempdir().unwrap();
        let inside = dir.path().join("a/b");
        fs::create_dir_all(&inside).unwrap();
        assert_eq!(outer_repo(&inside), None);
        init(dir.path()).unwrap();
        assert_eq!(outer_repo(&inside), dir.path().canonicalize().ok());
        assert_eq!(outer_repo(dir.path()), None);
        assert_eq!(overview(&inside).place, Place::NoGit);
    }

    #[test]
    fn the_list_has_everything_that_goes_up_and_no_cloned_repo() {
        let dir = tempfile::tempdir().unwrap();
        let (mut workspace, _) = workspace(dir.path());
        let root = workspace.root.clone();
        workspace.add_repo("https://x/o/api.git", "").unwrap();
        // Uno clonado que nadie ignora, y otro que sí.
        for repo in ["api", "suelto"] {
            write(&root, &format!("{repo}/README.md"), "x");
            init(&root.join(repo)).unwrap();
        }
        for name in [
            ".env",
            ".env.example",
            "deploy.pem",
            "llaves/id_ed25519",
            ".claude/agents/revisor.md",
            ".claude/settings.local.json",
            "con espacio y ñ.md",
        ] {
            write(&root, name, "x");
        }
        let contents = contents(&root, &workspace.repos).unwrap();
        let paths = paths(&contents);
        for name in [
            "CLAUDE.md",
            ".claude/settings.json",
            ".claude/agents/revisor.md",
            "con espacio y ñ.md",
        ] {
            assert!(paths.contains(&name), "falta {name} en {paths:?}");
        }
        assert!(!paths.iter().any(|path| path.starts_with("api")
            || path.starts_with("suelto")
            || path.contains("local")));
        let secrets: Vec<_> = contents
            .files
            .iter()
            .filter(|file| file.secret)
            .map(|file| file.path.as_str())
            .collect();
        assert_eq!(secrets, [".env", "deploy.pem", "llaves/id_ed25519"]);
        assert_eq!(paths[..3], secrets);
        assert!(paths.last().unwrap().starts_with(".claude/skills/"));
    }

    #[test]
    fn what_is_left_out_is_ignored_and_the_rest_is_committed() {
        let dir = tempfile::tempdir().unwrap();
        let (mut workspace, tools) = workspace(dir.path());
        let root = workspace.root.clone();
        workspace.add_repo("https://x/o/api.git", "").unwrap();
        write(&root, "api/README.md", "x");
        let odd = "raro [1]*.md";
        for name in [
            ".env",
            odd,
            "raro 1x.md",
            "sí.md",
            ".claude/settings.local.json",
        ] {
            write(&root, name, "x");
        }
        // Ya estaban preparados para un commit.
        git(&root, &["add", "--force", ".env", "api/README.md"]).unwrap();

        let contents = contents(&root, &workspace.repos).unwrap();
        let mut chosen = all(&contents);
        chosen.remove(".env");
        chosen.remove(odd);
        commit(&tools, &root, &workspace.repos, &contents, &chosen).unwrap();
        let tracked = tracked(&root);
        assert!(tracked.contains(&"sí.md".to_owned()));
        assert!(tracked.contains(&"raro 1x.md".to_owned()));
        for name in [".env", odd, "api/README.md", ".claude/settings.local.json"] {
            assert!(!tracked.contains(&name.to_owned()), "subió {name}");
            assert!(root.join(name).exists());
        }
        assert_eq!(overview(&root).status.unwrap().changes, 0);
        // Sin nada nuevo no hay otro commit.
        let again = super::contents(&root, &workspace.repos).unwrap();
        commit(&tools, &root, &workspace.repos, &again, &all(&again)).unwrap();
        assert_eq!(git(&root, &["rev-list", "--count", "HEAD"]).unwrap(), "2\n");
        assert_eq!(again.commits, 1);
    }

    #[test]
    fn a_file_deleted_later_is_still_in_the_list() {
        let dir = tempfile::tempdir().unwrap();
        let (workspace, tools) = workspace(dir.path());
        let root = &workspace.root;
        write(root, ".env", "CLAVE=1");
        git(root, &["add", ".env"]).unwrap();
        git(root, &["commit", "-qm", "sin querer"]).unwrap();
        git(root, &["rm", "-q", ".env"]).unwrap();
        git(root, &["commit", "-qm", "lo saco"]).unwrap();
        let contents = contents(root, &[]).unwrap();
        let env = contents.files.iter().find(|f| f.path == ".env").unwrap();
        assert!(env.in_history && env.secret);
        commit(&tools, root, &[], &contents, &all(&contents)).unwrap();
        assert!(!tracked(root).contains(&".env".to_owned()));
    }

    #[test]
    fn names_are_what_github_accepts() {
        assert_eq!(suggested_name("Mi workspace"), "Mi-workspace");
        assert_eq!(suggested_name("ñandú"), "and");
        assert_eq!(suggested_name("¡¿"), "workspace");
        assert!(is_valid_name("a.b_c-1") && !is_valid_name("a b") && !is_valid_name(".."));
    }
}
