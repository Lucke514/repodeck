//! Lectura del estado de un repo. Nunca modifica nada ni usa la red.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

use rust_i18n::t;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RepoState {
    /// Está en el manifiesto, pero todavía no se clona.
    Missing,
    Ready(Status),
    Error(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    /// `None` con el HEAD desacoplado.
    pub branch: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub changes: usize,
}

pub fn read(path: &Path) -> RepoState {
    if !path.join(".git").exists() {
        return RepoState::Missing;
    }
    // --no-optional-locks: no compite por index.lock con el git de una sesión de un agente.
    let output = Command::new("git")
        .arg("--no-optional-locks")
        .arg("-C")
        .arg(path)
        .args(["status", "--porcelain=v2", "--branch"])
        .output();
    match output {
        Ok(out) if out.status.success() => {
            RepoState::Ready(parse(&String::from_utf8_lossy(&out.stdout)))
        }
        Ok(out) => RepoState::Error(String::from_utf8_lossy(&out.stderr).trim().to_owned()),
        Err(err) => RepoState::Error(t!("error.run_git", err = err).into_owned()),
    }
}

/// Si `path` está en algún commit de su repo. Lo que no, se pierde al borrarlo.
pub fn is_committed(root: &Path, path: &Path) -> bool {
    answers(root, &["log", "-1", "--format=%h", "--"], path).is_some_and(|out| !out.is_empty())
}

/// Si git ignora `path`. Fuera de un repo no hay nada que ignorar.
pub fn is_ignored(root: &Path, path: &Path) -> bool {
    answers(root, &["check-ignore", "-q", "--"], path).is_some()
}

/// Lo que responde git, o nada si termina con error.
fn answers(root: &Path, args: &[&str], path: &Path) -> Option<String> {
    let output = Command::new("git")
        .arg("--no-optional-locks")
        .arg("-C")
        .arg(root)
        .args(args)
        .arg(path)
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    output.status.success().then_some(text)
}

pub(crate) fn parse(output: &str) -> Status {
    let mut status = Status::default();
    for line in output.lines() {
        if let Some(head) = line.strip_prefix("# branch.head ") {
            status.branch = (head != "(detached)").then(|| head.to_owned());
        } else if let Some(ab) = line.strip_prefix("# branch.ab ") {
            for part in ab.split(' ') {
                if let Some(n) = part.strip_prefix('+') {
                    status.ahead = n.parse().unwrap_or(0);
                } else if let Some(n) = part.strip_prefix('-') {
                    status.behind = n.parse().unwrap_or(0);
                }
            }
        } else if !line.starts_with('#') && !line.is_empty() {
            status.changes += 1;
        }
    }
    status
}

/// Lo que un repo tiene sin commit, preparado o no. Los archivos nuevos cuentan; los que Git
/// ignora, no.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    pub added: u64,
    pub removed: u64,
    pub files: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Pasó el límite sin terminar.
    Silent,
    Git(String),
}

/// El estado de un repo y las líneas que cambió, en no más de `limit`. `None` si no está clonado.
pub fn read_changes(path: &Path, limit: Duration) -> Result<Option<(Status, Changes)>, Failure> {
    if !path.join(".git").exists() {
        return Ok(None);
    }
    let deadline = Instant::now() + limit;
    let git = |args: &[&str]| run(path, args, deadline);
    let args = [
        "status",
        "--porcelain=v2",
        "--branch",
        "--untracked-files=normal",
    ];
    let output = git(&args)?;
    let output = String::from_utf8_lossy(&output);
    let status = parse(&output);
    let has = |marks: &[char]| output.lines().any(|line| line.starts_with(marks));

    let mut changes = Changes::default();
    if has(&['1', '2', 'u']) {
        // Un repo sin commits se compara con nada.
        let empty = has(&['#']) && output.lines().any(|line| line == "# branch.oid (initial)");
        let base = if empty {
            let tree = git(&["hash-object", "-t", "tree", "/dev/null"])?;
            String::from_utf8_lossy(&tree).trim().to_owned()
        } else {
            "HEAD".to_owned()
        };
        // Sin los programas que el repo o la persona configuren para mostrar diferencias.
        let output = git(&[
            "diff",
            "--numstat",
            "-z",
            "-M",
            "--no-ext-diff",
            "--no-textconv",
            "--no-relative",
            &base,
            "--",
        ])?;
        count_tracked(&output, &mut changes);
    }
    if has(&['?']) {
        let output = git(&["ls-files", "-z", "--others", "--exclude-standard"])?;
        for name in output.split(|&byte| byte == 0) {
            if name.is_empty() {
                continue;
            }
            let file = path.join(OsStr::from_bytes(name));
            changes.files += 1;
            // Si ya no está o no se puede leer, cuenta como archivo y sin líneas.
            changes.added += lines_of(&file, deadline)?.unwrap_or(0);
        }
    }
    Ok(Some((status, changes)))
}

/// Corre git hasta `deadline` y entrega su salida.
pub(crate) fn run<S: AsRef<OsStr>>(
    path: &Path,
    args: &[S],
    deadline: Instant,
) -> Result<Vec<u8>, Failure> {
    finish(command(path, args), deadline).map(|output| output.out)
}

/// Git sobre el repo `path`, listo para correr.
pub(crate) fn command<S: AsRef<OsStr>>(path: &Path, args: &[S]) -> Command {
    let mut command = Command::new("git");
    // --no-optional-locks: no compite por index.lock con el git de una sesión de un agente.
    command
        .arg("--no-optional-locks")
        .arg("-C")
        .arg(path)
        .args(args)
        // Los nombres de archivo van tal cual: un `*` no es un comodín.
        .env("GIT_LITERAL_PATHSPECS", "1");
    command
}

/// Lo que escribió un git que terminó bien.
pub(crate) struct Output {
    pub out: Vec<u8>,
    /// Los avisos.
    pub err: Vec<u8>,
}

/// Corre un git armado con `command` hasta `deadline`.
pub(crate) fn finish(mut command: Command, deadline: Instant) -> Result<Output, Failure> {
    let failed = |err: io::Error| Failure::Git(t!("error.run_git", err = err).into_owned());
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(failed)?;
    let (sender, receiver) = channel();
    if let (Some(mut stdout), Some(mut stderr)) = (child.stdout.take(), child.stderr.take()) {
        // Las dos salidas a la vez: una llena detendría a git antes de cerrar la otra.
        let errors = thread::spawn(move || {
            let mut text = Vec::new();
            let _ = stderr.read_to_end(&mut text);
            text
        });
        thread::spawn(move || {
            let mut output = Vec::new();
            let _ = stdout.read_to_end(&mut output);
            let errors = errors.join().unwrap_or_default();
            let _ = sender.send((output, errors));
        });
    }
    let left = deadline.saturating_duration_since(Instant::now());
    let Ok((output, errors)) = receiver.recv_timeout(left) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(Failure::Silent);
    };
    if child.wait().map_err(failed)?.success() {
        Ok(Output {
            out: output,
            err: errors,
        })
    } else {
        Err(Failure::Git(
            String::from_utf8_lossy(&errors).trim().to_owned(),
        ))
    }
}

/// Suma lo que dice `git diff --numstat -z`. Un archivo binario viene con guiones.
fn count_tracked(output: &[u8], changes: &mut Changes) {
    let mut fields = output.split(|&byte| byte == 0);
    let mut seen = BTreeSet::new();
    while let Some(field) = fields.next() {
        let mut parts = field.splitn(3, |&byte| byte == b'\t');
        let (Some(added), Some(removed), Some(mut name)) =
            (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        if name.is_empty() {
            // Uno con otro nombre: siguen el anterior y el nuevo.
            fields.next();
            name = fields.next().unwrap_or_default();
        }
        // Un archivo con conflictos puede venir dos veces.
        if !seen.insert(name) {
            continue;
        }
        let number = |text: &[u8]| str::from_utf8(text).ok().and_then(|n| n.parse().ok());
        changes.added += number(added).unwrap_or(0_u64);
        changes.removed += number(removed).unwrap_or(0_u64);
        changes.files += 1;
    }
}

/// Las líneas de un archivo nuevo, como las contaría git al agregarlo. `None` si no se puede leer.
fn lines_of(path: &Path, deadline: Instant) -> Result<Option<u64>, Failure> {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return Ok(None);
    };
    if metadata.is_symlink() {
        // Git guarda a dónde apunta, en una línea.
        return Ok(Some(1));
    }
    if !metadata.is_file() {
        return Ok(None);
    }
    let Ok(mut file) = File::open(path) else {
        return Ok(None);
    };
    let mut buffer = [0; 64 * 1024];
    let (mut lines, mut last, mut first) = (0, b'\n', true);
    loop {
        if Instant::now() >= deadline {
            return Err(Failure::Silent);
        }
        let read = match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => &buffer[..read],
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return Ok(None),
        };
        // El mismo criterio de git para saber si es binario.
        if first && read[..read.len().min(8000)].contains(&0) {
            return Ok(Some(0));
        }
        first = false;
        lines += read.iter().filter(|&&byte| byte == b'\n').count() as u64;
        last = read[read.len() - 1];
    }
    Ok(Some(lines + u64::from(last != b'\n')))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_branch_sync_and_changes() {
        let out = "# branch.oid abc\n# branch.head feature/x\n# branch.upstream origin/feature/x\n\
                   # branch.ab +2 -3\n1 .M N... 100644 100644 100644 a b src/a.rs\n? nuevo.txt\n";
        assert_eq!(
            parse(out),
            Status {
                branch: Some("feature/x".into()),
                ahead: 2,
                behind: 3,
                changes: 2
            }
        );
    }

    #[test]
    fn detached_head_without_upstream() {
        assert_eq!(
            parse("# branch.oid abc\n# branch.head (detached)\n"),
            Status::default()
        );
    }

    #[test]
    fn folder_without_git_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read(dir.path()), RepoState::Missing);
    }

    fn git(dir: &Path, args: &[&str]) {
        let identity = ["-c", "user.name=t", "-c", "user.email=t@example.com"];
        let output = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(identity)
            .args(args)
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{errors}");
    }

    fn changes(dir: &Path) -> (u64, u64, usize) {
        let (_, found) = read_changes(dir, Duration::from_secs(20)).unwrap().unwrap();
        (found.added, found.removed, found.files)
    }

    #[test]
    fn counts_staged_unstaged_and_new_lines() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        let write = |name: &str, content: &[u8]| fs::write(dir.join(name), content).unwrap();
        git(dir, &["init", "-q", "-b", "main"]);
        write("a.txt", b"1\n2\n3\n");
        write("b.txt", b"uno\n");
        write("moved.txt", b"igual\nigual\nigual\n");
        write("foto.png", b"\0antes");
        write(".gitignore", b"ignorado\n");

        // Sin ningún commit, todo es nuevo.
        git(dir, &["add", "a.txt"]);
        assert_eq!(changes(dir), (3 + 1 + 3 + 1, 0, 5));

        git(dir, &["add", "."]);
        git(dir, &["commit", "-qm", "inicial"]);
        assert_eq!(changes(dir), (0, 0, 0));

        write("a.txt", b"1\ndos\n3\n4\n");
        git(dir, &["add", "a.txt"]);
        write("b.txt", b"");
        git(dir, &["mv", "moved.txt", "con espacio.txt"]);
        write("foto.png", b"\0ahora");
        fs::create_dir(dir.join("nueva")).unwrap();
        write("nueva/ñandú.txt", b"1\n2");
        write("nueva/vacio", b"");
        write("nueva/binario", b"\0\n\n");
        write("ignorado", b"1\n2\n3\n");
        std::os::unix::fs::symlink("no-existe", dir.join("enlace")).unwrap();
        // a.txt +2 −1, b.txt −1, el movido, la foto, y cuatro nuevos.
        assert_eq!(changes(dir), (2 + 2 + 1, 2, 8));
    }

    #[test]
    fn reading_changes_nothing_and_runs_no_configured_program() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        let trap = dir.join("trampa");
        git(dir, &["init", "-q", "-b", "main"]);
        fs::write(dir.join("a.txt"), "1\n").unwrap();
        fs::write(dir.join(".gitattributes"), "*.txt diff=ajeno\n").unwrap();
        git(dir, &["add", "."]);
        git(dir, &["commit", "-qm", "inicial"]);
        let program = format!("touch {}; cat", trap.display());
        git(dir, &["config", "diff.external", &program]);
        git(dir, &["config", "diff.ajeno.textconv", &program]);
        git(dir, &["config", "status.showUntrackedFiles", "no"]);
        fs::write(dir.join("a.txt"), "1\n2\n").unwrap();
        fs::write(dir.join("b.txt"), "1\n").unwrap();

        let index = fs::read(dir.join(".git/index")).unwrap();
        assert_eq!(changes(dir), (2, 0, 2));
        assert!(!trap.exists());
        assert_eq!(fs::read(dir.join(".git/index")).unwrap(), index);
    }

    #[test]
    fn a_broken_or_silent_repo_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let limit = Duration::from_secs(20);
        assert_eq!(read_changes(dir.path(), limit), Ok(None));

        fs::write(dir.path().join(".git"), "esto no apunta a nada\n").unwrap();
        let broken = read_changes(dir.path(), limit);
        assert!(matches!(broken, Err(Failure::Git(err)) if err.contains("invalid gitfile format")));

        let repo = tempfile::tempdir().unwrap();
        git(repo.path(), &["init", "-q"]);
        // Git espera para siempre a quien escriba en este archivo de ajustes.
        let pipe = repo.path().join("tubo");
        assert!(
            Command::new("mkfifo")
                .arg(&pipe)
                .status()
                .unwrap()
                .success()
        );
        let include = format!("[include]\n\tpath = {}\n", pipe.display());
        fs::write(repo.path().join(".git/config"), include).unwrap();
        let started = Instant::now();
        let silent = read_changes(repo.path(), Duration::from_millis(300));
        assert_eq!(silent, Err(Failure::Silent));
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
