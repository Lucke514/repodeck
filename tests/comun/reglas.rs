//! Repos con hooks propios y un programa de mentira en el lugar de `repodeck hook`, puesto como lo
//! pondrá RepoDeck: por variables de entorno.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use super::{git, origin};

/// Los que RepoDeck agrega.
pub const EVENTS: [&str; 4] = ["pre-commit", "pre-merge-commit", "commit-msg", "pre-push"];

/// Desde esta versión Git acepta hooks por configuración. Con una anterior las pruebas fallan: las
/// reglas no regirían, y omitirlas lo escondería.
pub fn require_git() {
    let output = Command::new("git").arg("--version").output().unwrap();
    let said = String::from_utf8_lossy(&output.stdout);
    let version = said.split_whitespace().nth(2).unwrap_or_default();
    let mut numbers = version.split('.').map(|n| n.parse::<u32>().unwrap_or(0));
    let found = (numbers.next().unwrap_or(0), numbers.next().unwrap_or(0));
    assert!(
        found >= (2, 54),
        "estas pruebas necesitan Git 2.54 o más nuevo, y aquí hay Git {version}"
    );
}

/// Un repo con un commit y su remoto, con hooks propios que anotan que corrieron.
pub struct Hooked {
    pub dir: tempfile::TempDir,
    pub repo: PathBuf,
    /// Con qué código termina el programa de mentira.
    exit: u8,
}

impl Hooked {
    /// Los hooks del repo van en `.git/hooks` o, con `hooks_path`, en esa carpeta suya.
    pub fn new(hooks_path: Option<&str>) -> Self {
        require_git();
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        origin(&repo);
        for (key, value) in [("user.name", "t"), ("user.email", "t@example.com")] {
            git(&repo, &["config", key, value]);
        }
        git(dir.path(), &["init", "-q", "--bare", "remoto.git"]);
        git(&repo, &["remote", "add", "origin", "../remoto.git"]);
        git(&repo, &["push", "-q", "origin", "main"]);
        let hooks = match hooks_path {
            Some(path) => {
                git(&repo, &["config", "core.hooksPath", path]);
                repo.join(path)
            }
            None => repo.join(".git/hooks"),
        };
        fs::create_dir_all(&hooks).unwrap();
        let hooked = Self { dir, repo, exit: 0 };
        for event in EVENTS {
            let path = hooks.join(event);
            let script = format!("#!/bin/sh\n{}", hooked.record("repo", event));
            fs::write(&path, script).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let fake = format!("{}exit \"$EXIT\"\n", hooked.record("repodeck", "$event"));
        let fake = format!("event=$1\nshift\n{fake}");
        fs::write(hooked.dir.path().join("repodeck.sh"), fake).unwrap();
        hooked
    }

    pub fn rejecting(mut self) -> Self {
        self.exit = 1;
        self
    }

    /// Anota quién corrió y en qué evento y, en `pre-push`, lo que recibió.
    fn record(&self, who: &str, event: &str) -> String {
        let dir = self.dir.path().display();
        format!(
            "echo \"{who} {event}\" >> '{dir}/corridos'\n\
             if [ \"{event}\" = pre-push ]; then {{ echo \"$@\"; cat; }} > '{dir}/{who}.entrada'; fi\n"
        )
    }

    /// Git en esta carpeta, con los hooks por variables de entorno y sin los ajustes de quien
    /// corre las pruebas.
    pub fn run(&self, dir: &Path, args: &[&str]) -> Output {
        let script = self.dir.path().join("repodeck.sh");
        let mut command = Command::new("git");
        command
            .arg("-C")
            .arg(dir)
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_EDITOR", "true")
            .env("EXIT", self.exit.to_string())
            .env("GIT_CONFIG_COUNT", (EVENTS.len() * 2).to_string());
        for (at, event) in EVENTS.iter().enumerate() {
            let run = format!("sh '{}' {event}", script.display());
            for (n, key, value) in [(at * 2, "event", *event), (at * 2 + 1, "command", &run)] {
                command
                    .env(
                        format!("GIT_CONFIG_KEY_{n}"),
                        format!("hook.repodeck-{event}.{key}"),
                    )
                    .env(format!("GIT_CONFIG_VALUE_{n}"), value);
            }
        }
        command.output().unwrap()
    }

    /// Lo mismo, y tiene que salir bien.
    pub fn ok(&self, dir: &Path, args: &[&str]) {
        let output = self.run(dir, args);
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{args:?}: {said}");
    }

    /// Un cambio listo para un commit.
    pub fn stage(&self, dir: &Path, name: &str) {
        fs::write(dir.join(name), name).unwrap();
        self.ok(dir, &["add", name]);
    }

    /// Los hooks que corrieron desde la última vez que se preguntó.
    pub fn ran(&self) -> Vec<String> {
        let log = self.dir.path().join("corridos");
        let ran = fs::read_to_string(&log).unwrap_or_default();
        let _ = fs::remove_file(log);
        ran.lines().map(str::to_owned).collect()
    }

    /// Lo que recibió `who` en `pre-push`.
    pub fn received(&self, who: &str) -> String {
        fs::read_to_string(self.dir.path().join(format!("{who}.entrada"))).unwrap()
    }
}
