//! Un computador de mentira: el shell de la persona, `gh`, `git`, `claude` y `curl`, sin red.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use repodeck::app::Environment;
use repodeck::services::guard::Guard;
use repodeck::services::tools::Tools;

use super::avisos::Recorder;
use super::origin;

/// Lo que `gh` guarda y RepoDeck no debe ver nunca.
pub const TOKEN: &str = "gho_secreto1234567890";

pub const ACCOUNT: &str =
    r#"{"login":"ana","id":7,"name":"Ana Rojas","avatar_url":"https://127.0.0.1:1/u/7?v=4"}"#;

pub struct Computer {
    dir: tempfile::TempDir,
    pub silence: Duration,
    /// Las carpetas que elige la persona, en orden. Vacía: cancela.
    pub picks: Arc<Mutex<Vec<PathBuf>>>,
    /// Los avisos que pidió la app.
    pub notices: Recorder,
}

/// Aísla a las pruebas de lo de quien las corre: su configuración de git y su carpeta personal,
/// donde la app escribe al abrir Claude. La primera llamada decide si hay un nombre para firmar.
pub fn git_settings(signed: bool) {
    static SETTINGS: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
    SETTINGS.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gitconfig");
        let text = "[user]\nname = Prueba\nemail = prueba@example.com\n";
        fs::write(&path, if signed { text } else { "" }).unwrap();
        // SAFETY: es lo primero que hace cada prueba, antes de abrir otros hilos o procesos.
        unsafe {
            std::env::set_var("GIT_CONFIG_GLOBAL", path);
            std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
            // Sin enlaces: en macOS `/var` lo es, y las rutas no se acortarían a `~`.
            std::env::set_var("HOME", dir.path().canonicalize().unwrap());
            std::env::remove_var("XDG_DATA_HOME");
            std::env::remove_var("CLAUDE_CONFIG_DIR");
            for name in ["GIT_AUTHOR_NAME", "GIT_AUTHOR_EMAIL"] {
                std::env::remove_var(name);
            }
        }
        dir
    });
}

/// Sin sesión de GitHub.
pub fn nobody() -> &'static Computer {
    static NOBODY: std::sync::OnceLock<Computer> = std::sync::OnceLock::new();
    NOBODY.get_or_init(Computer::new)
}

impl Computer {
    /// Con todo instalado y sin sesión de GitHub.
    pub fn new() -> Self {
        git_settings(true);
        let computer = Self {
            dir: tempfile::tempdir().unwrap(),
            silence: Duration::from_secs(20),
            picks: Arc::default(),
            notices: Recorder::default(),
        };
        let root = computer.path("").display().to_string();
        let root = root.trim_end_matches('/');
        fs::create_dir_all(computer.path("bin")).unwrap();
        fs::create_dir_all(computer.path("remotes")).unwrap();
        fs::write(computer.path("account"), ACCOUNT).unwrap();
        fs::write(computer.path("repos"), "").unwrap();
        fs::write(computer.path("orgs"), "acme\nequipo-datos\n").unwrap();
        // Como el de una persona: suma su carpeta al PATH y saluda.
        computer.shell("echo buenas; ");
        computer.program(
            "claude",
            &format!("echo \"claude $PWD $*\" | tee -a {root}/calls"),
        );
        computer.program("gh", &GH.replace("ROOT", root).replace("TOKEN", TOKEN));
        computer.program("git", &GIT.replace("ROOT", root));
        computer.program(
            "curl",
            &format!("echo \"curl $*\" >> {root}/calls; cat {root}/photo 2>/dev/null || exit 22"),
        );
        computer
    }

    /// El shell de la persona, que hace `greeting` antes de lo que le pidan.
    pub fn shell(&self, greeting: &str) {
        let bin = self.path("bin").display().to_string();
        let text = format!(
            "PATH={bin}:/usr/bin:/bin; export PATH; {greeting}shift 2; exec /bin/sh \"$@\""
        );
        self.program("../bash", &text);
    }

    /// Sin el saludo, que en una captura sobra.
    pub fn quiet(&self) {
        self.shell("");
    }

    /// Con la sesión iniciada y git ya con acceso.
    pub fn signed_in() -> Self {
        let computer = Self::new();
        computer.set("signed-in", true);
        computer.set("git-ready", true);
        computer
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    pub fn program(&self, name: &str, text: &str) {
        let path = self.path("bin").join(name);
        fs::write(&path, format!("#!/bin/sh\n{text}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// Quita o devuelve un programa. El que tenga de verdad este computador tampoco aparece.
    pub fn install(&self, name: &str, installed: bool) {
        let (program, away) = (self.path("bin").join(name), self.path(name));
        if installed {
            fs::rename(away, program).unwrap();
        } else {
            fs::rename(program, away).unwrap();
            self.program(name, "exit 127");
        }
    }

    /// Una marca que miran los programas, como `signed-in`, `git-ready` u `offline`.
    pub fn set(&self, mark: &str, on: bool) {
        if on {
            fs::write(self.path(mark), "").unwrap();
        } else {
            let _ = fs::remove_file(self.path(mark));
        }
    }

    pub fn is_set(&self, mark: &str) -> bool {
        self.path(mark).exists()
    }

    /// Agrega un repo a la cuenta, con un origen que se puede clonar.
    pub fn repo(&self, full_name: &str, private: bool, archived: bool) {
        origin(&self.path("remotes").join(format!("{full_name}.git")));
        self.list(full_name, private, archived);
    }

    /// Lo mismo, sin origen.
    pub fn list(&self, full_name: &str, private: bool, archived: bool) {
        let line = format!(
            r#"{{"full_name":"{full_name}","clone_url":"https://github.com/{full_name}.git","private":{private},"archived":{archived}}}"#
        );
        let path = self.path("repos");
        let text = fs::read_to_string(&path).unwrap();
        fs::write(path, format!("{text}{line}\n")).unwrap();
    }

    /// Todo lo que se llamó, una línea por vez.
    pub fn calls(&self) -> String {
        fs::read_to_string(self.path("calls")).unwrap_or_default()
    }

    pub fn tools(&self) -> Tools {
        Tools::new(self.path("bash").display().to_string(), self.silence)
    }

    pub fn environment(&self) -> Environment {
        let picks = self.picks.clone();
        Environment {
            tools: self.tools(),
            guard: Guard::new(env!("CARGO_BIN_EXE_repodeck"), self.path("datos"), None),
            pick_folder: Box::new(move |_, _, _| {
                let mut picks = picks.lock().unwrap();
                (!picks.is_empty()).then(|| picks.remove(0))
            }),
            pick_file: Box::new(|_, _| None),
            open_file: Box::new(|_| Ok(())),
            data_file: None,
            notices: Box::new(self.notices.clone()),
        }
    }

    pub fn will_pick(&self, folder: &Path) {
        self.picks.lock().unwrap().push(folder.to_owned());
    }
}

const GH: &str = r#"
echo "gh $*" >> ROOT/calls
case "$1 $2" in
"--version "*) echo "gh version 2.89.0"; exit ;;
"auth login")
    [ -e ROOT/offline ] && { echo "error connecting to github.com"; exit 1; }
    echo "! First copy your one-time code: AB12-CD34"
    printf 'Press Enter to open https://github.com/login/device in your browser... '
    read -r _
    touch ROOT/signed-in
    echo "Logged in as ana"
    exit ;;
"auth setup-git") touch ROOT/git-ready; exit ;;
"auth token") echo TOKEN; exit ;;
esac
[ -e ROOT/stuck ] && sleep 60
[ -e ROOT/offline ] && { echo "error connecting to api.github.com" >&2; exit 1; }
[ -e ROOT/signed-in ] || { echo "To get started with GitHub CLI, please run:  gh auth login" >&2; exit 4; }
case "$*" in
*"--method POST"*)
    owner=ana
    for part in "$@"; do case $part in
    orgs/*) owner=${part#orgs/}; owner=${owner%/repos} ;;
    name=*) name=${part#name=} ;;
    private=*) private=${part#private=} ;;
    esac; done
    remote=ROOT/remotes/$owner/$name.git
    if [ -e "$remote" ]; then
        echo '{"message":"Repository creation failed.","errors":[{"message":"name already exists on this account"}]}'
        echo "gh: Repository creation failed. (HTTP 422)" >&2; exit 1
    fi
    if [ -e ROOT/no-public ] && [ $owner != ana ] && [ $private = false ]; then
        echo "gh: Members can't create public repositories. (HTTP 403)" >&2; exit 1
    fi
    [ -e ROOT/wrong-visibility ] && private=false
    /usr/bin/env PATH=/usr/bin:/bin git init -q --bare -b main "$remote"
    echo $private > "$remote/private"
    echo "{\"clone_url\":\"https://github.com/$owner/$name.git\",\"private\":$private}" ;;
*user/orgs*) cat ROOT/orgs ;;
*" repos/"*" --jq .private") cat "ROOT/remotes/${4#repos/}.git/private" ;;
*user/repos*) [ -e ROOT/slow ] && { head -n 300 ROOT/repos; while [ -e ROOT/slow ]; do sleep 0.05; done; tail -n +301 ROOT/repos; exit; }
    cat ROOT/repos ;;
*user/orgs*) cat ROOT/orgs 2>/dev/null || { echo "gh: Forbidden (HTTP 403)" >&2; exit 1; } ;;
*" user --jq"*) cat ROOT/account ;;
*) echo "gh: Not Found (HTTP 404)" >&2; exit 1 ;;
esac
"#;

const GIT: &str = r#"
echo "git $*" >> ROOT/calls
case "$1" in
ls-remote)
    [ -e ROOT/git-ready ] || { echo "fatal: could not read Username for 'https://github.com': terminal prompts disabled" >&2; exit 128; } ;;
esac
case " $* " in
*" push "*) [ -e ROOT/push-fails ] && { echo "fatal: unable to access 'https://github.com/'" >&2; exit 128; } ;;
esac
PATH=${PATH#ROOT/bin:}
exec git -c "url.ROOT/remotes/.insteadOf=https://github.com/" "$@"
"#;
