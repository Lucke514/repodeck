//! La huella del contenido de un repo: el árbol de Git de todo lo que no se ignora, más la huella
//! de cada repo que tenga dentro. Da lo mismo antes y después de hacer commit. Se calcula con un
//! índice y unos objetos en una carpeta temporal, así que el repo no cambia.

use std::collections::BTreeSet;
use std::env;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::core::git;
use crate::services::tools::{Output, Tools};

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
/// Sin programas que miren o reaccionen, sin escribir un índice compartido en el repo y sin
/// negarse a preparar un archivo por sus finales de línea.
const INERT: [&str; 4] = [
    "core.hooksPath=/dev/null",
    "core.fsmonitor=false",
    "core.splitIndex=false",
    "core.safecrlf=false",
];
const COUNT: &str = "GIT_CONFIG_COUNT";

/// La huella del repo en `path`, en no más de `limit`. `None` si no se puede saber, también la de
/// un repo que tenga dentro: el repo cuenta como cambiado.
///
/// Si con el entorno de la app no se puede, se prueba con el de la terminal de la persona, que
/// encuentra los programas de sus filtros.
pub fn read(path: &Path, limit: Duration, tools: &Tools) -> Option<String> {
    let deadline = Instant::now() + limit;
    read_until(path, deadline, &[]).or_else(|| {
        // Lo que no está clonado no tiene nada que mirar.
        if !path.join(".git").exists() {
            return None;
        }
        read_until(path, deadline, &shell_env(tools, deadline)?)
    })
}

type Env = [(OsString, OsString)];

/// Las variables que ve un comando de la persona.
fn shell_env(tools: &Tools, deadline: Instant) -> Option<Vec<(OsString, OsString)>> {
    let output = tools.run_until(&["env", "-0"], deadline).ok();
    let output = output.filter(Output::ok)?;
    let entries = output.stdout.split(|&byte| byte == 0);
    let pairs = entries.filter_map(|entry| {
        let at = entry.iter().position(|&byte| byte == b'=')?;
        let text = |bytes: &[u8]| OsStr::from_bytes(bytes).to_owned();
        Some((text(&entry[..at]), text(&entry[at + 1..])))
    });
    Some(pairs.collect())
}

fn read_until(path: &Path, deadline: Instant, shell: &Env) -> Option<String> {
    if !path.join(".git").exists() {
        return None;
    }
    let temp = tempfile::tempdir().ok()?;
    let mut repo = Repo::new(path, deadline, shell);

    let found = repo.git(&[
        "rev-parse",
        "--path-format=absolute",
        "--git-path",
        "index",
        "--git-path",
        "objects",
        "--git-common-dir",
    ])?;
    let mut lines = found.out.split(|&byte| byte == b'\n');
    let mut next = || Some(PathBuf::from(OsString::from_vec(lines.next()?.to_vec())));
    let (index, objects, common) = (next()?, next()?, next()?);

    // Los hooks declarados en la configuración no dependen de `core.hooksPath`. Se apagan por
    // variables, porque `-c` parte un nombre con `=`; las que ya venían se conservan.
    let inherited = shell.iter().find(|(name, _)| name == COUNT);
    let inherited = inherited.map(|(_, count)| count.clone());
    let count: u32 = inherited
        .or_else(|| env::var_os(COUNT))
        .and_then(|count| count.to_str()?.parse().ok())
        .unwrap_or(0);
    let mut next = count;
    let config = repo.git(&["config", "--list", "--name-only", "-z"])?;
    for key in config.out.split(|&byte| byte == 0) {
        let key = str::from_utf8(key).unwrap_or_default();
        let hook = key
            .strip_prefix("hook.")
            .and_then(|key| key.strip_suffix(".event"));
        if let Some(name) = hook {
            let key = format!("hook.{name}.enabled");
            repo.set(format!("GIT_CONFIG_KEY_{next}"), key);
            repo.set(format!("GIT_CONFIG_VALUE_{next}"), "false");
            next += 1;
        }
    }
    if next > count {
        repo.set(COUNT, next.to_string());
    }

    let copy = temp.path().join("index");
    copy_index(&index, &copy)?;
    let added = temp.path().join("objects");
    fs::create_dir(&added).ok()?;
    repo.set("GIT_INDEX_FILE", copy);
    repo.set("GIT_OBJECT_DIRECTORY", added);
    repo.set(ALTERNATES, alternates(&objects));

    // De un repo dentro, Git solo anotaría su último commit, y de uno sin commits no puede anotar
    // nada: se sacan del árbol y se suma la huella de cada uno. Primero los ya anotados; entre lo
    // nuevo quedan los demás y, de esos, los que no están ignorados. Excluir uno ignorado sería
    // un error para Git.
    let staged = repo.git(&["ls-files", "--stage", "-z"])?;
    let mut nested = repo.repos_in(&staged.out, |entry| {
        let link = entry.strip_prefix(b"160000 ")?;
        link.splitn(2, |&byte| byte == b'\t').nth(1)
    });
    let mut remove = ["update-index", "--force-remove", "--"]
        .map(OsString::from)
        .to_vec();
    remove.extend(nested.iter().map(OsString::from));
    repo.git(&remove)?;
    // Git nombra como carpeta, sin entrar, un repo que no está anotado.
    let others = repo.git(&["ls-files", "--others", "--exclude-standard", "-z"])?;
    let untracked = repo.repos_in(&others.out, |entry| entry.strip_suffix(b"/"));
    // Con `--sparse`, lo que está fuera de un sparse checkout no es un error.
    let mut add = ["add", "--all", "--sparse", "--", "."]
        .map(OsString::from)
        .to_vec();
    add.extend(untracked.iter().map(|inner| {
        let mut exclude = OsString::from(":(exclude,literal)");
        exclude.push(inner);
        exclude
    }));
    nested.extend(untracked);
    // Para que se entienda lo que se excluye.
    repo.set("GIT_LITERAL_PATHSPECS", "0");
    let added = repo.git(&add)?;
    // Git termina bien aunque no haya podido entrar a una carpeta.
    if String::from_utf8_lossy(&added.err).contains("could not open directory") {
        return None;
    }
    let tree = repo.git(&["write-tree"])?;
    let mut print = String::from_utf8(tree.out).ok()?.trim().to_owned();
    for inner in nested {
        // Otro worktree de este mismo repo no cuenta: los comandos corren en esta carpeta.
        let inside = path.join(&inner);
        if Repo::new(&inside, deadline, shell).common_dir().as_ref() == Some(&common) {
            continue;
        }
        let found = read_until(&inside, deadline, shell)?;
        // Entre comillas y con la suya entre llaves, para que dos no se confundan.
        print.push_str(&format!(" {inner:?}{{{found}}}"));
    }
    Some(print)
}

struct Repo<'a> {
    path: &'a Path,
    deadline: Instant,
    /// El entorno de la terminal de la persona, si hace falta.
    shell: &'a Env,
    /// Lo que se agrega para mirar, en orden: lo último gana.
    env: Vec<(OsString, OsString)>,
}

impl<'a> Repo<'a> {
    fn new(path: &'a Path, deadline: Instant, shell: &'a Env) -> Self {
        Self {
            path,
            deadline,
            shell,
            env: Vec::new(),
        }
    }

    fn set(&mut self, name: impl Into<OsString>, value: impl Into<OsString>) {
        self.env.push((name.into(), value.into()));
    }

    /// Donde guarda el repo lo que comparten sus worktrees.
    fn common_dir(&self) -> Option<PathBuf> {
        let args = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
        let mut out = self.git(&args)?.out;
        out.pop_if(|byte| *byte == b'\n');
        Some(PathBuf::from(OsString::from_vec(out)))
    }

    fn git<S: AsRef<OsStr>>(&self, args: &[S]) -> Option<git::Output> {
        let options = INERT.iter().flat_map(|option| ["-c", option]);
        let options = options.map(OsStr::new);
        let args: Vec<_> = options.chain(args.iter().map(AsRef::as_ref)).collect();
        let mut command = git::command(self.path, &args);
        // Primero lo de la terminal, para que no traiga de vuelta lo que se quita.
        command.envs(self.shell.iter().map(|(name, value)| (name, value)));
        for name in ELSEWHERE {
            command.env_remove(name);
        }
        // Los avisos en inglés, para reconocerlos.
        command
            .env("LC_ALL", "C")
            .envs(self.env.iter().map(|(name, value)| (name, value)));
        git::finish(command, self.deadline).ok()
    }

    /// Los repos que hay dentro, entre lo que Git listó y `name` reconoce. Uno sin clonar no
    /// está: cuenta por el commit que tiene anotado.
    fn repos_in(&self, listed: &[u8], name: impl Fn(&[u8]) -> Option<&[u8]>) -> BTreeSet<PathBuf> {
        listed
            .split(|&byte| byte == 0)
            .filter_map(name)
            .map(|name| PathBuf::from(OsStr::from_bytes(name)))
            .filter(|inner| self.path.join(inner).join(".git").exists())
            .collect()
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
