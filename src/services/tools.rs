//! Programas que la persona ya tiene instalados (`git`, `claude`, `gh`), corridos sin pantalla y
//! con el entorno de su shell.

use std::io::{self, Read};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use crate::core::provider::Provider;
use crate::services::guard;
use crate::services::terminal::{self, login_shell, user_shell};

/// Separa lo que el shell imprime al abrirse de la salida del programa.
pub(crate) const MARK: &str = "__repodeck_7c1e4f__";
const SCRIPT: &str = "printf '%s\\n' __repodeck_7c1e4f__; \
                      printf '%s\\n' __repodeck_7c1e4f__ >&2; exec \"$@\"";

/// Cuánto se espera a un programa que no escribe nada.
const SILENCE: Duration = Duration::from_secs(20);

/// Con esto ningún programa se queda esperando una respuesta que nadie le va a dar.
const QUIET: [(&str, &str); 7] = [
    ("GH_PROMPT_DISABLED", "1"),
    ("GH_NO_UPDATE_NOTIFIER", "1"),
    ("GIT_TERMINAL_PROMPT", "0"),
    ("GIT_ASKPASS", "true"),
    ("SSH_ASKPASS", "true"),
    ("GCM_INTERACTIVE", "never"),
    ("NO_COLOR", "1"),
];

/// Deja un vigilante en el grupo y sigue como el programa que recibe en `$0`, sin entrada. El
/// vigilante espera que se cierre el pipe, y corta su propio grupo: mientras él exista, ese número
/// no puede ser de otro, y se va con el grupo. Parte desde un subshell que termina, para no quedar
/// como hijo del programa.
const WATCHED: &str = "exec 3<&0; ( { read -r _; kill -9 0; } <&3 >/dev/null 2>&1 & ); \
                       exec \"$0\" \"$@\" </dev/null 3<&-";

/// Los programas que RepoDeck usa. De los agentes basta con tener uno.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Git,
    /// El programa de un agente de programación.
    Agent(Provider),
    GitHub,
}

impl Tool {
    pub const ALL: [Self; 5] = [
        Self::Git,
        Self::GitHub,
        Self::Agent(Provider::Claude),
        Self::Agent(Provider::Codex),
        Self::Agent(Provider::Antigravity),
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Git => "Git",
            Self::Agent(provider) => provider.name(),
            Self::GitHub => "GitHub CLI",
        }
    }

    /// Dónde se explica cómo instalarlo.
    pub fn install_url(self) -> &'static str {
        match self {
            Self::Git => "https://git-scm.com/downloads",
            Self::Agent(Provider::Claude) => "https://code.claude.com/docs/en/setup",
            Self::Agent(Provider::Codex) => "https://learn.chatgpt.com/docs/codex/cli",
            Self::Agent(Provider::Antigravity) => "https://antigravity.google/docs/install/",
            Self::GitHub => "https://cli.github.com",
        }
    }
}

#[derive(Debug, Default)]
pub struct Output {
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: String,
}

impl Output {
    pub fn ok(&self) -> bool {
        self.code == Some(0)
    }

    /// El programa no está en el PATH de la persona.
    pub fn is_missing(&self) -> bool {
        self.code == Some(127)
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }
}

#[derive(Debug)]
pub enum Failure {
    /// Pasó el límite sin escribir nada o, en `run_brief`, sin terminar.
    Silent,
    /// Quien esperaba la respuesta ya no la quiere.
    Dropped,
    /// No se pudo correr, ni siquiera el shell.
    Shell(String),
}

/// Con qué shell se corren los programas.
#[derive(Clone, Debug)]
pub struct Tools {
    shell: String,
    silence: Duration,
}

impl Default for Tools {
    fn default() -> Self {
        Self::new(user_shell(), SILENCE)
    }
}

impl Tools {
    pub fn new(shell: String, silence: Duration) -> Self {
        Self { shell, silence }
    }

    /// Para lo que puede pasar un buen rato sin escribir: una firma, un hook o una subida.
    pub fn patient(&self) -> Self {
        Self::new(self.shell.clone(), self.silence * 6)
    }

    /// El programa en una terminal, para que la persona lo vea y le responda.
    pub fn command(&self, argv: &[&str]) -> terminal::Command {
        terminal::Command::with_shell(&self.shell, argv)
    }

    pub fn run(&self, argv: &[&str]) -> Result<Output, Failure> {
        self.stream(argv, |_| true)
    }

    /// Como `run`, para una pregunta corta: el límite de silencio vale además para todo lo que
    /// tarda, y uno que sigue escribiendo también se corta.
    pub(crate) fn run_brief(&self, argv: &[&str]) -> Result<Output, Failure> {
        self.run_until(argv, Instant::now() + self.silence)
    }

    /// Abre el shell de la persona, que corre `script` con `argv`: en su propia sesión, sin entrada,
    /// sin preguntas y con las dos salidas por leer. `prepare` ajusta lo demás.
    pub(crate) fn start(
        &self,
        script: &str,
        argv: &[&str],
        prepare: impl FnOnce(&mut Command),
    ) -> io::Result<Group> {
        let (program, args) = login_shell(&self.shell, script, argv);
        let mut command = Command::new(program);
        command.args(args).stdin(Stdio::null());
        spawn(command, prepare)
    }

    /// Como `start`, pero el grupo también se corta si RepoDeck muere sin cerrarlo. Antes del
    /// shell de la persona parte un vigilante que lee un pipe de RepoDeck.
    pub(crate) fn start_watched(
        &self,
        script: &str,
        argv: &[&str],
        prepare: impl FnOnce(&mut Command),
    ) -> io::Result<Group> {
        let (program, args) = login_shell(&self.shell, script, argv);
        let mut command = Command::new("/bin/sh");
        // El otro extremo queda en el `Child` del grupo, sin que nadie escriba.
        command
            .args(["-c", WATCHED, &program])
            .args(args)
            .stdin(Stdio::piped());
        spawn(command, prepare)
    }

    /// Como `run`, pero sin pasar de `deadline`.
    pub fn run_until(&self, argv: &[&str], deadline: Instant) -> Result<Output, Failure> {
        self.read_lines(argv, Some(deadline), |_| true)
    }

    /// Corre un programa y entrega cada línea de su salida apenas llega. Si `on_line` responde
    /// `false`, lo corta.
    pub fn stream(
        &self,
        argv: &[&str],
        on_line: impl FnMut(&str) -> bool,
    ) -> Result<Output, Failure> {
        self.read_lines(argv, None, on_line)
    }

    fn read_lines(
        &self,
        argv: &[&str],
        deadline: Option<Instant>,
        mut on_line: impl FnMut(&str) -> bool,
    ) -> Result<Output, Failure> {
        let mut child = self
            .start(SCRIPT, argv, |_| {})
            .map_err(|err| Failure::Shell(err.to_string()))?;

        let (sender, receiver) = channel();
        read(child.0.stdout.take(), Chunk::Out, sender.clone());
        read(child.0.stderr.take(), Chunk::Err, sender);

        let (mut out, mut err) = (Vec::new(), Vec::new());
        // Desde dónde falta entregar líneas. Nada, hasta que aparece la marca.
        let mut next: Option<usize> = None;
        loop {
            let left = deadline.map(|at| at.saturating_duration_since(Instant::now()));
            // Con el plazo cumplido no se lee más, aunque siga llegando salida.
            let chunk = match left {
                Some(Duration::ZERO) => Err(RecvTimeoutError::Timeout),
                _ => {
                    receiver.recv_timeout(left.map_or(self.silence, |left| left.min(self.silence)))
                }
            };
            match chunk {
                Ok(Chunk::Out(bytes)) => {
                    out.extend(bytes);
                    next = next.or_else(|| after_mark(&out));
                    while let Some(at) = next
                        && let Some(length) = out[at..].iter().position(|byte| *byte == b'\n')
                    {
                        next = Some(at + length + 1);
                        if !on_line(&String::from_utf8_lossy(&out[at..at + length])) {
                            return Err(Failure::Dropped);
                        }
                    }
                }
                Ok(Chunk::Err(bytes)) => err.extend(bytes),
                Err(RecvTimeoutError::Timeout) => {
                    // Con plazo se corta todo el grupo, aunque el que lo encabeza ya haya salido.
                    if deadline.is_some() {
                        child.kill();
                    }
                    return Err(Failure::Silent);
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        // Puede haber cerrado sus salidas y seguir corriendo: el plazo también vale para eso.
        while let Some(at) = deadline
            && !child.has_ended()
        {
            if Instant::now() >= at {
                return Err(Failure::Silent);
            }
            thread::sleep(Duration::from_millis(10));
        }
        let status = child
            .0
            .wait()
            .map_err(|err| Failure::Shell(err.to_string()))?;
        let Some(start) = after_mark(&out) else {
            return Err(Failure::Shell(
                String::from_utf8_lossy(&err).trim().to_owned(),
            ));
        };
        let err = &err[after_mark(&err).unwrap_or(0)..];
        Ok(Output {
            code: status.code(),
            stdout: out[start..].to_vec(),
            stderr: String::from_utf8_lossy(err).trim().to_owned(),
        })
    }

    /// La versión del Git que ve una terminal de la persona, si se puede leer.
    pub fn git_version(&self) -> Option<[u32; 3]> {
        let output = self.run(&probe(Tool::Git, cfg!(target_os = "macos")));
        guard::git_version(&output.ok().filter(Output::ok)?.text())
    }

    /// Los que no están instalados, también los agentes que no hacen falta.
    pub fn absent(&self) -> Result<Vec<Tool>, Failure> {
        let checks = Tool::ALL.map(|tool| {
            let tools = self.clone();
            thread::spawn(move || tools.run(&probe(tool, cfg!(target_os = "macos"))))
        });
        let mut absent = Vec::new();
        let mut failed = None;
        let mut any_agent = false;
        for (tool, check) in Tool::ALL.into_iter().zip(checks) {
            let output = check
                .join()
                .unwrap_or_else(|_| Err(Failure::Shell(String::new())));
            let is_agent = matches!(tool, Tool::Agent(_));
            match output {
                Ok(output) if output.ok() => any_agent |= is_agent,
                Ok(_) => absent.push(tool),
                // Un agente que no responde cuenta como ausente: con otro se puede trabajar.
                Err(failure) if is_agent => {
                    failed = Some(failure);
                    absent.push(tool);
                }
                Err(failure) => return Err(failure),
            }
        }
        match failed {
            Some(failure) if !any_agent => Err(failure),
            _ => Ok(absent),
        }
    }

    /// Lo que falta para poder usar la app.
    pub fn missing(&self) -> Result<Vec<Tool>, Failure> {
        self.absent().map(needed)
    }
}

/// De los que no están, los que de verdad faltan: Git, GitHub CLI y, solo si no hay ningún agente,
/// los agentes.
pub fn needed(mut absent: Vec<Tool>) -> Vec<Tool> {
    let is_agent = |tool: &Tool| matches!(tool, Tool::Agent(_));
    if absent.iter().filter(|tool| is_agent(tool)).count() < Provider::ALL.len() {
        absent.retain(|tool| !is_agent(tool));
    }
    absent
}

fn spawn(mut command: Command, prepare: impl FnOnce(&mut Command)) -> io::Result<Group> {
    command
        .envs(QUIET)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    prepare(&mut command);
    // Sesión propia: un shell interactivo le quitaría la terminal a quien abrió RepoDeck desde
    // una, y así se puede cortar junto con lo que haya lanzado.
    // SAFETY: setsid se puede llamar entre fork y exec, y no toca memoria.
    unsafe {
        command.pre_exec(|| match libc::setsid() {
            -1 => Err(io::Error::last_os_error()),
            _ => Ok(()),
        });
    }
    command.spawn().map(Group)
}

/// Cómo saber si un programa está y funciona. El `git` de Apple es un señuelo hasta que se instalan
/// sus herramientas, y llamarlo antes abre un diálogo del sistema.
pub(crate) fn probe(tool: Tool, apple: bool) -> Vec<&'static str> {
    const APPLE_GIT: &str = "case \"$(command -v git)\" in \
         /usr/bin/git) xcode-select -p >/dev/null 2>&1 || exit 127 ;; esac; exec git --version";
    match tool {
        Tool::Git if apple => vec!["/bin/sh", "-c", APPLE_GIT],
        Tool::Git => vec!["git", "--version"],
        Tool::Agent(Provider::Claude) => vec!["claude", "--version"],
        Tool::Agent(Provider::Codex) => vec!["codex", "--version"],
        Tool::Agent(Provider::Antigravity) => vec!["agy", "--version"],
        Tool::GitHub => vec!["gh", "--version"],
    }
}

/// Dónde empieza lo que escribió el programa: después de la línea de la marca.
pub(crate) fn after_mark(output: &[u8]) -> Option<usize> {
    let line = [MARK.as_bytes(), b"\n"].concat();
    output
        .windows(line.len())
        .position(|window| window == line)
        .map(|at| at + line.len())
}

enum Chunk {
    Out(Vec<u8>),
    Err(Vec<u8>),
}

fn read(
    pipe: Option<impl Read + Send + 'static>,
    wrap: fn(Vec<u8>) -> Chunk,
    sender: Sender<Chunk>,
) {
    let Some(mut pipe) = pipe else { return };
    thread::spawn(move || {
        let mut buffer = [0; 8192];
        while let Ok(length @ 1..) = pipe.read(&mut buffer) {
            if sender.send(wrap(buffer[..length].to_vec())).is_err() {
                break;
            }
        }
    });
}

/// Un proceso que encabeza su propia sesión. Al soltarlo se corta con todo lo que lanzó.
pub(crate) struct Group(pub(crate) Child);

impl Group {
    /// Si el proceso que encabeza ya terminó. No lo recoge: su número sigue siendo suyo y el grupo
    /// todavía se puede cortar.
    pub(crate) fn has_ended(&self) -> bool {
        let id = libc::id_t::from(self.0.id());
        // SAFETY: `siginfo_t` es una estructura de C que vale llena de ceros.
        let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
        let options = libc::WEXITED | libc::WNOHANG | libc::WNOWAIT;
        // SAFETY: `info` es válido mientras dura la llamada.
        let failed = unsafe { libc::waitid(libc::P_PID, id, &mut info, options) } != 0;
        // SAFETY: después de `waitid`, el número es cero si nada terminó.
        failed || unsafe { info.si_pid() } != 0
    }

    /// Corta el grupo entero. Solo antes de recoger al que lo encabeza.
    pub(crate) fn kill(&self) {
        kill_group(self.0.id());
    }
}

/// Corta el grupo que encabeza el proceso `id`, que todavía no se ha recogido.
pub(crate) fn kill_group(id: u32) {
    if let Ok(pid) = libc::pid_t::try_from(id) {
        // SAFETY: sin recoger al proceso, su número no se ha reutilizado.
        unsafe { libc::kill(-pid, libc::SIGKILL) };
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        if let Ok(None) = self.0.try_wait() {
            self.kill();
            let _ = self.0.wait();
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;
    use std::time::Instant;

    pub(crate) fn script(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, format!("#!/bin/sh\n{text}\n")).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// Un shell que, como el de una persona, agrega una carpeta al PATH e imprime un saludo.
    pub(crate) fn tools(dir: &Path) -> Tools {
        let shell = dir.join("bash");
        let bin = dir.join("bin");
        fs::create_dir_all(&bin).unwrap();
        script(
            &shell,
            &format!(
                "PATH={}:/usr/bin:/bin; export PATH; echo hola; echo aviso >&2; shift 2; \
                 exec /bin/sh \"$@\"",
                bin.display()
            ),
        );
        // Con el límite de siempre: macOS revisa cada programa nuevo la primera vez que se corre, y
        // con varias pruebas a la vez eso solo ya toma más que un límite corto.
        Tools::new(shell.display().to_string(), SILENCE)
    }

    #[test]
    fn finds_programs_only_the_shell_knows_and_ignores_its_greeting() {
        let dir = tempfile::tempdir().unwrap();
        let tools = tools(dir.path());
        script(
            &dir.path().join("bin/solo-aqui"),
            "printf '%s|' \"$@\"; echo mal >&2; exit 3",
        );
        let output = tools.run(&["solo-aqui", "a  b", "$HOME; exit 9"]).unwrap();
        assert_eq!(output.text(), "a  b|$HOME; exit 9|");
        assert_eq!(output.stderr, "mal");
        assert_eq!(output.code, Some(3));
        assert!(tools.run(&["no-existe"]).unwrap().is_missing());
    }

    #[test]
    fn a_program_that_goes_silent_is_cut_with_its_children() {
        let dir = tempfile::tempdir().unwrap();
        let tools = Tools {
            silence: Duration::from_millis(700),
            ..tools(dir.path())
        };
        let alive = dir.path().join("vivo");
        script(
            &dir.path().join("bin/lento"),
            &format!("(sleep 2; touch {}) & sleep 60", alive.display()),
        );
        let start = Instant::now();
        assert!(matches!(tools.run(&["lento"]), Err(Failure::Silent)));
        assert!(start.elapsed() < Duration::from_secs(2));
        thread::sleep(Duration::from_millis(2500));
        assert!(!alive.exists());

        // Uno que tarda más que el límite, pero sigue escribiendo, termina. El límite es más holgado,
        // para que el arranque de un programa nuevo no cuente como silencio.
        let tools = Tools {
            silence: Duration::from_secs(5),
            ..tools
        };
        let slow = "for i in 1 2 3 4 5 6; do echo $i; sleep 1; done";
        script(&dir.path().join("bin/constante"), slow);
        assert_eq!(
            tools.run(&["constante"]).unwrap().text(),
            "1\n2\n3\n4\n5\n6\n"
        );
    }

    #[test]
    fn a_brief_question_is_cut_even_if_it_keeps_writing_or_closes_its_outputs() {
        let dir = tempfile::tempdir().unwrap();
        let tools = Tools {
            silence: Duration::from_secs(2),
            ..tools(dir.path())
        };
        let alive = dir.path().join("vivo");
        let late = format!("(sleep 3; touch {}) &", alive.display());
        for (name, text) in [
            ("hablador", "while :; do echo x; sleep 0.1; done"),
            ("callado", "exec >/dev/null 2>&1; sleep 60"),
        ] {
            script(
                &dir.path().join("bin").join(name),
                &format!("{late}\n{text}"),
            );
            let start = Instant::now();
            assert!(matches!(tools.run_brief(&[name]), Err(Failure::Silent)));
            assert!(start.elapsed() < Duration::from_secs(3), "{name}");
        }
        thread::sleep(Duration::from_millis(3500));
        assert!(!alive.exists());
    }

    #[test]
    fn lines_arrive_as_they_are_written_and_can_be_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let tools = tools(dir.path());
        script(&dir.path().join("bin/filas"), "echo a; echo b; sleep 60");
        let mut lines = Vec::new();
        let result = tools.stream(&["filas"], |line| {
            lines.push(line.to_owned());
            line != "b"
        });
        assert!(matches!(result, Err(Failure::Dropped)));
        assert_eq!(lines, ["a", "b"]);
    }

    #[test]
    fn says_what_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let tools = tools(dir.path());
        script(&dir.path().join("bin/git"), "echo git version 2");
        script(&dir.path().join("bin/gh"), "echo gh version 2");
        let agents = Provider::ALL.map(Tool::Agent);
        assert_eq!(tools.missing().unwrap(), agents);
        // Con uno basta, sea cual sea: los otros no faltan, aunque no estén.
        script(&dir.path().join("bin/codex"), "echo 2");
        assert!(tools.missing().unwrap().is_empty());
        assert_eq!(tools.absent().unwrap(), [agents[0], agents[2]]);
    }

    #[test]
    fn an_agent_that_does_not_answer_counts_as_absent_if_another_does() {
        let dir = tempfile::tempdir().unwrap();
        let tools = Tools {
            // Holgado: macOS revisa cada programa nuevo la primera vez que se corre.
            silence: Duration::from_secs(5),
            ..tools(dir.path())
        };
        let program = |name: &str, text: &str| script(&dir.path().join("bin").join(name), text);
        program("git", "echo git version 2");
        program("gh", "echo gh version 2");
        program("codex", "sleep 60");
        // Ninguno responde bien y uno falla: no se sabe qué falta.
        assert!(matches!(tools.absent(), Err(Failure::Silent)));
        program("claude", "echo 2");
        let [_, codex, antigravity] = Provider::ALL.map(Tool::Agent);
        assert_eq!(tools.absent().unwrap(), [codex, antigravity]);
        // De Git o GitHub CLI, en cambio, sí se avisa.
        program("gh", "sleep 60");
        assert!(matches!(tools.absent(), Err(Failure::Silent)));
    }

    #[test]
    fn apple_git_without_its_tools_counts_as_missing() {
        let dir = tempfile::tempdir().unwrap();
        let tools = tools(dir.path());
        let installed = || tools.run(&probe(Tool::Git, true)).unwrap().ok();
        script(&dir.path().join("bin/xcode-select"), "exit 2");
        assert!(!installed());
        script(&dir.path().join("bin/xcode-select"), "exit 0");
        assert!(installed());
        // Con otro git antes en el PATH, el de Apple no importa.
        script(&dir.path().join("bin/xcode-select"), "exit 2");
        script(&dir.path().join("bin/git"), "echo git version 2");
        assert!(installed());
    }

    #[test]
    fn a_shell_that_does_not_open_is_reported() {
        let tools = Tools::new("/no/existe/bash".into(), SILENCE);
        assert!(matches!(tools.run(&["true"]), Err(Failure::Shell(_))));
    }
}
