//! Lectura del estado de un repo. Nunca modifica nada ni usa la red.

use std::path::Path;
use std::process::Command;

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
    // --no-optional-locks: no compite por index.lock con el git de una sesión de Claude.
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

fn parse(output: &str) -> Status {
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
}
