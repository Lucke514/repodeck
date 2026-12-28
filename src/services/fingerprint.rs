//! La huella del contenido de un repo: el árbol de Git de todo lo que no se ignora. Da lo mismo
//! antes y después de hacer commit. Se calcula con un índice y unos objetos en una carpeta
//! temporal, así que el repo no cambia.

use std::env;
use std::ffi::OsString;
use std::fs::{self, File};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::core::git;

/// Lo que, heredado del entorno, haría mirar otro repo u otro índice.
const ELSEWHERE: [&str; 7] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_COMMON_DIR",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_NAMESPACE",
    "GIT_PREFIX",
];
const ALTERNATES: &str = "GIT_ALTERNATE_OBJECT_DIRECTORIES";
/// Sin programas que miren o reaccionen, y sin escribir un índice compartido en el repo.
const INERT: [&str; 3] = [
    "core.hooksPath=/dev/null",
    "core.fsmonitor=false",
    "core.splitIndex=false",
];

/// La huella del repo en `path`, en no más de `limit`. `None` si no se puede saber: el repo cuenta
/// como cambiado.
pub fn read(path: &Path, limit: Duration) -> Option<String> {
    if !path.join(".git").exists() {
        return None;
    }
    let deadline = Instant::now() + limit;
    let temp = tempfile::tempdir().ok()?;
    let mut repo = Repo {
        path,
        deadline,
        options: INERT.map(str::to_owned).to_vec(),
        env: Vec::new(),
    };

    let found = repo.git(&[
        "rev-parse",
        "--path-format=absolute",
        "--git-path",
        "index",
        "--git-path",
        "objects",
    ])?;
    let mut lines = found.out.split(|&byte| byte == b'\n');
    let mut next = || Some(PathBuf::from(OsString::from_vec(lines.next()?.to_vec())));
    let (index, objects) = (next()?, next()?);

    // Los hooks declarados en la configuración no dependen de `core.hooksPath`.
    let config = repo.git(&["config", "--list", "--name-only", "-z"])?;
    for key in config.out.split(|&byte| byte == 0) {
        let key = str::from_utf8(key).unwrap_or_default();
        let hook = key
            .strip_prefix("hook.")
            .and_then(|key| key.strip_suffix(".event"));
        if let Some(name) = hook {
            repo.options.push(format!("hook.{name}.enabled=false"));
        }
    }

    let copy = temp.path().join("index");
    copy_index(&index, &copy)?;
    let added = temp.path().join("objects");
    fs::create_dir(&added).ok()?;
    repo.env = vec![
        ("GIT_INDEX_FILE", copy.into()),
        ("GIT_OBJECT_DIRECTORY", added.into()),
        (ALTERNATES, alternates(&objects)),
    ];

    let added = repo.git(&["add", "--all"])?;
    // Git termina bien aunque no haya podido entrar a una carpeta.
    if String::from_utf8_lossy(&added.err).contains("could not open directory") {
        return None;
    }
    if repo.holds_another_repo()? {
        return None;
    }
    let tree = repo.git(&["write-tree"])?;
    Some(String::from_utf8(tree.out).ok()?.trim().to_owned())
}

struct Repo<'a> {
    path: &'a Path,
    deadline: Instant,
    /// Ajustes que van con `-c`.
    options: Vec<String>,
    env: Vec<(&'static str, OsString)>,
}

impl Repo<'_> {
    fn git(&self, args: &[&str]) -> Option<git::Output> {
        let options = self.options.iter().flat_map(|option| ["-c", option]);
        let args: Vec<_> = options.chain(args.iter().copied()).collect();
        let mut command = git::command(self.path, &args);
        for name in ELSEWHERE {
            command.env_remove(name);
        }
        // Los avisos en inglés, para reconocerlos.
        command
            .env("LC_ALL", "C")
            .envs(self.env.iter().map(|(name, value)| (name, value)));
        git::finish(command, self.deadline).ok()
    }

    /// Si hay un repo dentro que no es un submódulo declarado: Git solo anota su último commit, y
    /// sus cambios no se verían.
    fn holds_another_repo(&self) -> Option<bool> {
        let staged = self.git(&["ls-files", "--stage", "-z"])?;
        let mut links = staged
            .out
            .split(|&byte| byte == 0)
            .filter(|entry| entry.starts_with(b"160000 "))
            .filter_map(|entry| entry.splitn(2, |&byte| byte == b'\t').nth(1))
            .peekable();
        if links.peek().is_none() {
            return Some(false);
        }
        if !self.path.join(".gitmodules").is_file() {
            return Some(true);
        }
        let declared = self.git(&["config", "--file", ".gitmodules", "--list", "-z"])?;
        let declared: Vec<_> = declared
            .out
            .split(|&byte| byte == 0)
            .filter_map(|entry| {
                let mut parts = entry.splitn(2, |&byte| byte == b'\n');
                let (key, value) = (parts.next()?, parts.next()?);
                (key.starts_with(b"submodule.") && key.ends_with(b".path")).then_some(value)
            })
            .collect();
        Some(links.any(|link| !declared.contains(&link)))
    }
}

/// Copia el índice con su fecha: Git la compara con la de cada archivo para saber si tiene que
/// volver a leerlo. Un repo sin nada preparado todavía no tiene índice.
fn copy_index(index: &Path, copy: &Path) -> Option<()> {
    if !index.try_exists().ok()? {
        return Some(());
    }
    let written = fs::metadata(index).ok()?.modified().ok()?;
    fs::copy(index, copy).ok()?;
    let copy = File::options().write(true).open(copy).ok()?;
    copy.set_modified(written).ok()
}

/// Dónde más buscar objetos: en los del repo, con los que ellos a su vez nombren, y en lo que ya
/// venía en el entorno.
fn alternates(objects: &Path) -> OsString {
    let path = objects.as_os_str().as_bytes();
    let mut list = Vec::new();
    // Entre comillas, para que un `:` de la ruta no la parta.
    list.push(b'"');
    for &byte in path {
        if matches!(byte, b'"' | b'\\') {
            list.push(b'\\');
        }
        list.push(byte);
    }
    list.push(b'"');
    if let Some(more) = env::var_os(ALTERNATES) {
        list.push(b':');
        list.extend_from_slice(more.as_bytes());
    }
    OsString::from_vec(list)
}
