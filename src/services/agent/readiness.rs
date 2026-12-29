//! Si un agente se puede usar: instalado, en una versión que sirve y con la sesión iniciada.
//!
//! Lo que escriben sus programas puede traer el correo de la cuenta. De la sesión solo se mira el
//! código de salida y de la versión, el número: nada de ese texto sale de aquí.

use eframe::egui::Context;
use rust_i18n::t;

use super::{antigravity, codex};
use crate::core::provider::Provider;
use crate::core::recommendation::State;
use crate::services::guard;
use crate::services::task::Task;
use crate::services::tools::{Failure, Output, Tool, Tools, probe};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Readiness {
    Ready,
    /// Sin instalar.
    Missing,
    /// Sin sesión iniciada.
    SignedOut,
    Outdated {
        found: [u32; 3],
        needed: [u32; 3],
    },
    /// No se pudo comprobar.
    Unknown(Reason),
}

/// Por qué no se pudo comprobar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Slow,
    /// Terminó con un código que no dice si hay sesión.
    Code(i32),
    /// Lo cerró una señal.
    Stopped,
    Shell,
}

impl Reason {
    pub fn message(self) -> String {
        match self {
            Self::Slow => t!("readiness.slow"),
            Self::Code(code) => t!("readiness.code", code = code),
            Self::Stopped => t!("readiness.stopped"),
            Self::Shell => t!("readiness.shell"),
        }
        .into_owned()
    }
}

/// Lo último que se supo de cada agente, que se comprueba en segundo plano.
#[derive(Debug, Default)]
pub struct Statuses {
    answers: [Option<Readiness>; Provider::ALL.len()],
    asking: [Task<Readiness>; Provider::ALL.len()],
    /// Se pidió de nuevo mientras se preguntaba: la respuesta en camino puede ser vieja.
    again: [bool; Provider::ALL.len()],
}

impl Statuses {
    /// Vuelve a comprobar los tres a la vez. Del que ya se está preguntando se pregunta otra vez
    /// al terminar, y la respuesta anterior vale hasta que llegue la otra.
    pub fn check(&mut self, ctx: &Context, tools: &Tools) {
        for provider in Provider::ALL {
            self.ask_again(ctx, tools, provider);
        }
    }

    /// Como `check`, para uno solo, que hasta responder queda comprobando.
    pub fn recheck(&mut self, ctx: &Context, tools: &Tools, provider: Provider) {
        let index = provider as usize;
        self.answers[index] = None;
        // La respuesta en camino es de antes: se descarta.
        self.asking[index] = Task::default();
        self.again[index] = false;
        self.ask_again(ctx, tools, provider);
    }

    fn ask_again(&mut self, ctx: &Context, tools: &Tools, provider: Provider) {
        let index = provider as usize;
        if self.asking[index].is_running() {
            self.again[index] = true;
            return;
        }
        let tools = tools.clone();
        self.asking[index] = Task::spawn(ctx, move || check(&tools, provider));
    }

    pub fn poll(&mut self, ctx: &Context, tools: &Tools) {
        for provider in Provider::ALL {
            let index = provider as usize;
            if let Some(read) = self.asking[index].poll() {
                self.answers[index] = Some(read);
                if std::mem::take(&mut self.again[index]) {
                    self.ask_again(ctx, tools, provider);
                }
            }
        }
    }

    /// Nada, mientras no haya una primera respuesta.
    pub fn of(&self, provider: Provider) -> Option<Readiness> {
        self.answers[provider as usize]
    }

    /// Lo que la recomendación necesita saber. Uno antiguo se puede abrir.
    pub fn state(&self, provider: Provider) -> State {
        match self.of(provider) {
            None => State::Checking,
            Some(Readiness::Ready | Readiness::Outdated { .. }) => State::Ready,
            Some(Readiness::Unknown(_)) => State::Unknown,
            Some(Readiness::Missing | Readiness::SignedOut) => State::Unavailable,
        }
    }
}

/// Corre el programa del agente, así que bloquea: se llama desde un `Task`.
pub fn check(tools: &Tools, provider: Provider) -> Readiness {
    check_against(tools, provider, minimum(provider))
}

/// La versión más antigua que sirve, si el agente pide una.
pub(super) fn minimum(provider: Provider) -> Option<[u32; 3]> {
    match provider {
        Provider::Claude => None,
        Provider::Codex => Some(codex::MIN_VERSION),
        Provider::Antigravity => Some(antigravity::MIN_VERSION),
    }
}

/// Cómo preguntarle al programa si hay sesión: responde con su código de salida.
fn session_question(provider: Provider) -> &'static [&'static str] {
    match provider {
        Provider::Claude => &["claude", "auth", "status"],
        Provider::Codex => &["codex", "login", "status"],
        Provider::Antigravity => &["agy", "login", "--status"],
    }
}

/// El comando con que la persona inicia sesión, en una terminal. Lo que ahí se escriba no se lee.
pub fn sign_in_command(provider: Provider) -> &'static [&'static str] {
    match provider {
        Provider::Claude => &["claude", "auth", "login"],
        Provider::Codex => &["codex", "login"],
        Provider::Antigravity => &["agy", "login"],
    }
}

/// Una versión como se escribe: `0.180.0`.
pub fn dotted(version: [u32; 3]) -> String {
    version.map(|part| part.to_string()).join(".")
}

fn check_against(tools: &Tools, provider: Provider, needed: Option<[u32; 3]>) -> Readiness {
    let version = match ask(tools, &probe(Tool::Agent(provider), false)) {
        Ok(output) if output.ok() => version(&output.text()),
        Ok(output) => return failed(&output),
        Err(reason) => return Readiness::Unknown(reason),
    };
    let session = match ask(tools, session_question(provider)) {
        Ok(output) if output.ok() => Readiness::Ready,
        Ok(output) if output.code == Some(1) => Readiness::SignedOut,
        Ok(output) => failed(&output),
        Err(reason) => Readiness::Unknown(reason),
    };
    match (version, needed) {
        // Sin sesión no sirve, sea cual sea su versión. Uno antiguo puede no entender la pregunta.
        (Some(found), Some(needed)) if found < needed && session != Readiness::SignedOut => {
            Readiness::Outdated { found, needed }
        }
        _ => session,
    }
}

fn ask(tools: &Tools, argv: &[&str]) -> Result<Output, Reason> {
    tools.run_brief(argv).map_err(|failure| match failure {
        Failure::Silent | Failure::Dropped => Reason::Slow,
        // Su texto es lo que escribió el shell: no se conserva.
        Failure::Shell(_) => Reason::Shell,
    })
}

/// Lo que dice un programa que no terminó bien.
fn failed(output: &Output) -> Readiness {
    if output.is_missing() {
        return Readiness::Missing;
    }
    Readiness::Unknown(output.code.map_or(Reason::Stopped, Reason::Code))
}

/// El primer número de tres partes, como en `codex-cli 0.180.0`.
fn version(text: &str) -> Option<[u32; 3]> {
    text.split_whitespace().find_map(|word| {
        let (major, minor, patch) = guard::dotted(word)?;
        Some([major, minor, patch?])
    })
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use super::*;
    use crate::services::tools::tests::{script, tools};

    const EMAIL: &str = "persona@example.com";

    /// Un `claude` de mentira que escribe el correo en las dos salidas, haga lo que haga.
    fn claude(dir: &Path, version: &str, session: &str) {
        script(
            &dir.join("bin/claude"),
            &format!(
                "echo {EMAIL}; echo {EMAIL} >&2\n\
                 case \"$*\" in\n\
                 --version) {version} ;;\n\
                 'auth status') {session} ;;\n\
                 *) exit 2 ;;\n\
                 esac"
            ),
        );
    }

    fn checked(tools: &Tools, needed: Option<[u32; 3]>) -> Readiness {
        let readiness = check_against(tools, Provider::Claude, needed);
        assert!(!format!("{readiness:?}").contains('@'), "{readiness:?}");
        readiness
    }

    #[test]
    fn only_the_exit_code_says_if_there_is_a_session() {
        let dir = tempfile::tempdir().unwrap();
        let tools = tools(dir.path());
        assert_eq!(checked(&tools, None), Readiness::Missing);
        for (session, readiness) in [
            ("exit 0", Readiness::Ready),
            ("exit 1", Readiness::SignedOut),
            ("exit 127", Readiness::Missing),
            ("exit 3", Readiness::Unknown(Reason::Code(3))),
            ("kill -9 $$", Readiness::Unknown(Reason::Stopped)),
        ] {
            claude(dir.path(), "echo '2.1.0 (Claude Code)'", session);
            assert_eq!(checked(&tools, None), readiness, "{session}");
        }
        claude(dir.path(), "exit 4", "exit 0");
        assert_eq!(checked(&tools, None), Readiness::Unknown(Reason::Code(4)));
    }

    #[test]
    fn an_old_version_is_said_only_if_it_can_be_read() {
        let dir = tempfile::tempdir().unwrap();
        let tools = tools(dir.path());
        let needed = [0, 180, 0];
        let old = Readiness::Outdated {
            found: [0, 179, 9],
            needed,
        };
        for (said, readiness) in [
            ("codex-cli 0.179.9", old),
            ("codex-cli 0.180.0", Readiness::Ready),
            ("codex-cli 1.0.0", Readiness::Ready),
            ("codex-cli 0.1", Readiness::Ready),
            ("sin número", Readiness::Ready),
        ] {
            claude(dir.path(), &format!("echo '{said}'"), "exit 0");
            assert_eq!(checked(&tools, Some(needed)), readiness, "{said}");
        }
        for (session, readiness) in [("exit 1", Readiness::SignedOut), ("exit 2", old)] {
            claude(dir.path(), "echo 'codex-cli 0.179.9'", session);
            assert_eq!(checked(&tools, Some(needed)), readiness, "{session}");
        }
    }

    #[test]
    fn codex_is_asked_with_its_own_command_and_needs_its_version() {
        let dir = tempfile::tempdir().unwrap();
        let tools = tools(dir.path());
        let codex = |version: &str| {
            script(
                &dir.path().join("bin/codex"),
                &format!(
                    "case \"$*\" in\n\
                     --version) echo 'codex-cli {version}' ;;\n\
                     'login status') exit 0 ;;\n\
                     *) exit 2 ;;\n\
                     esac"
                ),
            );
        };
        codex("0.180.0");
        assert_eq!(check(&tools, Provider::Codex), Readiness::Ready);
        codex("0.179.0");
        let old = Readiness::Outdated {
            found: [0, 179, 0],
            needed: [0, 180, 0],
        };
        assert_eq!(check(&tools, Provider::Codex), old);
    }

    #[test]
    fn one_that_does_not_answer_is_unknown() {
        let dir = tempfile::tempdir().unwrap();
        // El límite es holgado, para que el arranque de un programa nuevo no lo agote.
        tools(dir.path());
        let shell = dir.path().join("bash").display().to_string();
        let tools = Tools::new(shell, Duration::from_secs(2));
        claude(dir.path(), "echo 2.1.0", "sleep 60");
        assert_eq!(checked(&tools, None), Readiness::Unknown(Reason::Slow));
    }

    #[test]
    fn a_shell_that_does_not_open_is_unknown() {
        let tools = Tools::new("/no/existe/bash".into(), Duration::from_secs(20));
        assert_eq!(checked(&tools, None), Readiness::Unknown(Reason::Shell));
    }

    #[test]
    fn antigravity_is_asked_with_its_own_command_and_needs_its_version() {
        let dir = tempfile::tempdir().unwrap();
        let tools = tools(dir.path());
        let agy = |version: &str| {
            script(
                &dir.path().join("bin/agy"),
                &format!(
                    "case \"$*\" in\n\
                     --version) echo '{version}' ;;\n\
                     'login --status') echo '{EMAIL}'; exit 0 ;;\n\
                     *) exit 2 ;;\n\
                     esac"
                ),
            );
        };
        agy("1.6.4");
        assert_eq!(check(&tools, Provider::Antigravity), Readiness::Ready);
        agy("1.6.3");
        let (found, needed) = ([1, 6, 3], [1, 6, 4]);
        let old = Readiness::Outdated { found, needed };
        assert_eq!(check(&tools, Provider::Antigravity), old);
    }
}
