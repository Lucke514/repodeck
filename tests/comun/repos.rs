//! Un repo clonado de un origen que avanza, sin red.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::{git, origin};

/// El origen, donde «otra persona» hace commits, y la copia en que se trabaja.
pub struct Remote {
    pub origin: PathBuf,
    pub repo: PathBuf,
}

pub fn text(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

pub fn lines(changed: &[(usize, &str)]) -> String {
    let mut all: Vec<_> = (1..=20).map(|n| n.to_string()).collect();
    for (at, line) in changed {
        all[at - 1] = (*line).to_owned();
    }
    all.join("\n") + "\n"
}

pub fn put(dir: &Path, name: &str, content: &str) {
    fs::write(dir.join(name), content).unwrap();
}

pub fn commit(dir: &Path, message: &str) {
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-qm", message]);
}

impl Remote {
    /// Clona en `repo` un origen con `a.txt` y `b.txt`.
    pub fn new(origin_dir: PathBuf, repo: PathBuf) -> Self {
        origin(&origin_dir);
        put(&origin_dir, "a.txt", &lines(&[]));
        put(&origin_dir, "b.txt", &lines(&[]));
        commit(&origin_dir, "base");
        let output = Command::new("git")
            .args(["clone", "-q"])
            .arg(&origin_dir)
            .arg(&repo)
            .output()
            .unwrap();
        assert!(output.status.success());
        Self {
            origin: origin_dir,
            repo,
        }
    }

    /// Un commit en el origen, en esta rama.
    pub fn push(&self, branch: &str, name: &str, content: &str) {
        if text(&self.origin, &["rev-parse", "--verify", "--quiet", branch]).is_empty() {
            git(&self.origin, &["branch", branch, "main"]);
        }
        git(&self.origin, &["switch", "-q", branch]);
        put(&self.origin, name, content);
        commit(&self.origin, "de otra persona");
        git(&self.origin, &["switch", "-q", "main"]);
    }

    pub fn read(&self, name: &str) -> String {
        fs::read_to_string(self.repo.join(name)).unwrap()
    }

    pub fn git(&self, args: &[&str]) -> String {
        text(&self.repo, args)
    }
}
