//! Repos con hooks propios y un programa de mentira en el lugar de `repodeck hook`, puesto como lo
//! pondrá RepoDeck: por variables de entorno.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use repodeck::core::i18n;
use repodeck::core::rules::{RuleSet, Rules, file};
use repodeck::services::accepted_rules::AcceptedRules;
use repodeck::services::guard;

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

/// El Git con que corren las pruebas, por su ruta: un shell de la persona puede preferir otro.
pub fn real_git() -> PathBuf {
    require_git();
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut found = std::env::split_paths(&path).map(|dir| dir.join("git"));
    found.find(|git| git.is_file()).unwrap()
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

/// Un workspace con los repos `api` y `web`, sus remotos y las variables que arma RepoDeck. Las
/// carpetas llevan espacios y comillas, como pueden llevarlos las de una persona.
pub struct Guarded {
    pub dir: tempfile::TempDir,
    pub root: PathBuf,
    pub data: PathBuf,
    pub api: PathBuf,
    /// El programa que llaman los hooks: un enlace al de verdad.
    pub program: PathBuf,
}

/// Lo que Git no debe leer de quien corre las pruebas, y con qué firma.
const ISOLATED: [(&str, &str); 7] = [
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
    ("GIT_EDITOR", "true"),
    ("GIT_AUTHOR_NAME", "t"),
    ("GIT_AUTHOR_EMAIL", "t@example.com"),
    ("GIT_COMMITTER_NAME", "t"),
    ("GIT_COMMITTER_EMAIL", "t@example.com"),
];

/// Git solo, sin reglas ni los ajustes de quien corre las pruebas.
pub fn plain_command(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(dir)
        .args(args)
        .env_remove("GIT_CONFIG_COUNT")
        .envs(ISOLATED);
    command
}

/// Git sin reglas, para preparar el terreno.
pub fn plain(dir: &Path, args: &[&str]) -> Output {
    let output = plain_command(dir, args).output().unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{args:?}: {said}");
    output
}

/// Un repo vacío con su remoto vacío.
pub fn empty(repo: &Path, remote: &Path) {
    fs::create_dir_all(repo).unwrap();
    fs::create_dir_all(remote).unwrap();
    plain(repo, &["init", "-q", "-b", "main"]);
    plain(remote, &["init", "-q", "--bare", "-b", "main"]);
    let url = remote.to_str().unwrap();
    plain(repo, &["remote", "add", "origin", url]);
}

impl Guarded {
    /// Con esas reglas en el archivo del workspace, o sin él. Cada repo parte con un commit ya
    /// subido y en la rama `trabajo`.
    pub fn new(rules: Option<&str>) -> Self {
        require_git();
        // El idioma de la app, con el que `guard` escribe su aviso.
        i18n::set("es");
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().canonicalize().unwrap().join("de l'equipo");
        let root = base.join("mi workspace");
        let program = base.join("la app's/repodeck");
        fs::create_dir_all(program.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_repodeck"), &program).unwrap();
        for name in ["api", "web"] {
            let repo = root.join(name);
            empty(&repo, &base.join(format!("{name}.git")));
            fs::write(repo.join("README.md"), "hola").unwrap();
            plain(&repo, &["add", "."]);
            plain(&repo, &["commit", "-qm", "chore: inicial"]);
            plain(&repo, &["push", "-q", "origin", "main"]);
            plain(&repo, &["switch", "-q", "-c", "trabajo"]);
        }
        fs::write(root.join("workspace.repos"), "api u\nweb u\n").unwrap();
        let guarded = Self {
            api: root.join("api"),
            data: base.join("los datos"),
            root,
            program,
            dir,
        };
        if let Some(rules) = rules {
            guarded.write_rules(rules);
        }
        AcceptedRules::new(&guarded.data)
            .set_language("es")
            .unwrap();
        guarded
    }

    pub fn write_rules(&self, rules: &str) {
        let path = self.root.join(file::PATH);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, rules).unwrap();
    }

    pub fn accepted(&self) -> AcceptedRules {
        AcceptedRules::new(&self.data)
    }

    /// Como «Activar reglas»: guarda la propuesta completa.
    pub fn activate_proposal(&self) {
        let shown = self.accepted().open(&self.root).unwrap();
        let proposal = Rules {
            shared: RuleSet::proposed(),
            ..Rules::default()
        };
        self.accepted().save(&self.root, &shown, &proposal).unwrap();
    }

    /// Git como en una terminal del workspace.
    pub fn command(&self, dir: &Path, args: &[&str]) -> Command {
        let mut command = Command::new("git");
        command
            .arg("-C")
            .arg(dir)
            .args(args)
            .envs(ISOLATED)
            .envs(guard::variables(
                &self.program,
                &self.root,
                &self.data,
                None,
            ));
        command
    }

    /// Tiene que salir bien, y RepoDeck no decir nada.
    pub fn ok(&self, dir: &Path, args: &[&str]) {
        let output = self.command(dir, args).output().unwrap();
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{args:?}: {said}");
        assert!(!said.contains("RepoDeck"), "{args:?}: {said}");
    }

    /// Tiene que fallar. Entrega lo que se vio.
    pub fn rejected(&self, dir: &Path, args: &[&str]) -> String {
        let output = self.command(dir, args).output().unwrap();
        let said = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(!output.status.success(), "{args:?}: {said}");
        said
    }

    /// Archivos nuevos, ya preparados.
    pub fn stage(&self, dir: &Path, names: &[&str]) {
        for name in names {
            fs::write(dir.join(name), name).unwrap();
        }
        let mut args = vec!["add", "--"];
        args.extend(names);
        plain(dir, &args);
    }
}
