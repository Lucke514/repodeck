//! Lo que RepoDeck lee de GitHub, siempre a través de `gh` y con la sesión que la persona ya tiene
//! ahí. RepoDeck nunca pide ni ve el token.

use std::sync::mpsc::{Receiver, channel};
use std::thread;

use eframe::egui::Context;
use rust_i18n::t;
use serde::Deserialize;

use crate::services::tools::{self, Output, Tools};

pub const HOST: &str = "github.com";

/// El inicio de sesión de `gh`, para correrlo en una terminal.
pub const LOGIN: [&str; 8] = [
    "gh",
    "auth",
    "login",
    "--hostname",
    HOST,
    "--git-protocol",
    "https",
    "--web",
];

/// Una foto más pesada que esto se descarta.
const MAX_PHOTO: &str = "1000000";
const PHOTO_SIDE: u32 = 96;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Account {
    pub login: String,
    pub id: u64,
    pub name: Option<String>,
    pub avatar_url: Option<String>,
}

impl Account {
    /// El nombre público o, si no tiene, el usuario.
    pub fn display_name(&self) -> &str {
        let name = self.name.as_deref().unwrap_or_default().trim();
        if name.is_empty() { &self.login } else { name }
    }

    /// El correo que GitHub da para firmar commits sin mostrar el personal.
    pub fn private_email(&self) -> String {
        format!("{}+{}@users.noreply.github.com", self.id, self.login)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Listed {
    pub full_name: String,
    pub clone_url: String,
    pub private: bool,
    pub archived: bool,
}

/// Por qué no se pudo leer algo de GitHub.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// `gh` no está instalado.
    NoTool,
    SignedOut,
    /// Pasó el límite sin respuesta.
    Silent,
    Offline,
    /// GitHub pide esperar antes de seguir consultando.
    Limited,
    /// El mensaje de `gh`, tal cual.
    Other(String),
}

impl Failure {
    pub fn message(&self) -> String {
        match self {
            Self::NoTool => t!("tools.missing_one", name = tools::Tool::GitHub.name()),
            Self::SignedOut => t!("github.signed_out"),
            Self::Silent => t!("github.silent"),
            Self::Offline => t!("github.offline"),
            Self::Limited => t!("github.limited"),
            Self::Other(message) => return message.clone(),
        }
        .into_owned()
    }

    pub fn from_run(failure: tools::Failure) -> Self {
        match failure {
            tools::Failure::Silent | tools::Failure::Dropped => Self::Silent,
            tools::Failure::Shell(message) => {
                Self::Other(t!("tools.shell", err = message).into_owned())
            }
        }
    }

    /// Qué falló, según cómo terminó `gh`.
    pub fn from_output(output: &Output) -> Self {
        let message = output.stderr.trim();
        let says = |parts: &[&str]| {
            let message = message.to_lowercase();
            parts.iter().any(|part| message.contains(part))
        };
        if output.is_missing() {
            Self::NoTool
        } else if output.code == Some(4) || says(&["http 401", "gh auth login"]) {
            Self::SignedOut
        } else if says(&["rate limit", "http 429"]) {
            Self::Limited
        } else if says(&[
            "error connecting to",
            "dial tcp",
            "no such host",
            "timeout",
            "http 502",
            "http 503",
            "http 504",
        ]) {
            Self::Offline
        } else {
            Self::Other(message.to_owned())
        }
    }
}

/// `gh api` contra github.com. Entrega cada línea apenas llega.
pub fn api(
    tools: &Tools,
    args: &[&str],
    on_line: impl FnMut(&str) -> bool,
) -> Result<Output, Failure> {
    let argv = [&["gh", "api", "--hostname", HOST], args].concat();
    let output = tools.stream(&argv, on_line).map_err(Failure::from_run)?;
    if output.ok() {
        Ok(output)
    } else {
        Err(Failure::from_output(&output))
    }
}

pub fn account(tools: &Tools) -> Result<Account, Failure> {
    let args = ["user", "--jq", "{login, id, name, avatar_url}"];
    let output = api(tools, &args, |_| true)?;
    parse(output.text().trim())
}

/// Lo que la tarjeta del perfil muestra y RepoDeck no guarda.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Details {
    pub bio: Option<String>,
    pub public_repos: usize,
    pub followers: usize,
    #[serde(skip)]
    pub organizations: Vec<String>,
}

pub fn details(tools: &Tools) -> Result<Details, Failure> {
    let args = ["user", "--jq", "{bio, public_repos, followers}"];
    let output = api(tools, &args, |_| true)?;
    let mut details: Details = parse(output.text().trim())?;
    let args = ["--paginate", "user/orgs?per_page=100", "--jq", ".[].login"];
    // Una sesión sin permiso para verlas muestra el resto igual.
    if let Ok(output) = api(tools, &args, |_| true) {
        details.organizations = output.text().lines().map(str::to_owned).collect();
    }
    Ok(details)
}

/// Todos los repos a los que la cuenta tiene acceso, a medida que llegan. `on_repo` responde si
/// todavía los quiere.
pub fn repos(tools: &Tools, mut on_repo: impl FnMut(Listed) -> bool) -> Result<(), Failure> {
    let mut broken = None;
    let args = [
        "--paginate",
        "user/repos?per_page=100&sort=full_name",
        "--jq",
        ".[] | {full_name, clone_url, private, archived}",
    ];
    api(tools, &args, |line| match parse(line) {
        Ok(repo) => on_repo(repo),
        Err(err) => {
            broken = Some(err);
            false
        }
    })
    .map_err(|err| broken.unwrap_or(err))?;
    Ok(())
}

fn parse<T: for<'a> Deserialize<'a>>(line: &str) -> Result<T, Failure> {
    serde_json::from_str(line)
        .map_err(|err| Failure::Other(t!("github.unreadable", err = err).into_owned()))
}

/// La foto de la cuenta, en PNG y chica. `None` si no se pudo: nada depende de ella.
pub fn photo(tools: &Tools, account: &Account) -> Option<Vec<u8>> {
    let url = account.avatar_url.as_deref()?;
    if !url.starts_with("https://") {
        return None;
    }
    let join = if url.contains('?') { '&' } else { '?' };
    let url = format!("{url}{join}s={PHOTO_SIDE}");
    let argv = [
        "curl",
        "--fail",
        "--silent",
        "--location",
        "--proto",
        "=https",
        "--max-time",
        "20",
        "--max-filesize",
        MAX_PHOTO,
        "--url",
        &url,
    ];
    let output = tools.run(&argv).ok().filter(Output::ok)?;
    shrink(&output.stdout)
}

fn shrink(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    reader.limits(limits);
    let photo = reader.decode().ok()?.thumbnail(PHOTO_SIDE, PHOTO_SIDE);
    let mut png = std::io::Cursor::new(Vec::new());
    photo.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(png.into_inner())
}

/// Si git puede leer ese repo privado sin preguntar nada. Ante una falla que no es de permisos
/// responde que sí: el error de verdad lo muestra el clone.
pub fn git_can_read(tools: &Tools, url: &str) -> bool {
    let argv = ["git", "ls-remote", "--quiet", "--", url, "HEAD"];
    let Ok(output) = tools.run(&argv) else {
        return true;
    };
    let denied = [
        "could not read username",
        "could not read password",
        "authentication failed",
        "repository not found",
        "403",
    ];
    let message = output.stderr.to_lowercase();
    output.ok() || !denied.iter().any(|part| message.contains(part))
}

/// Hace que git use la sesión de `gh`. Cambia la configuración global de git: solo se llama si la
/// persona lo aceptó.
pub fn lend_session_to_git(tools: &Tools) -> Result<(), Failure> {
    let argv = ["gh", "auth", "setup-git", "--hostname", HOST];
    let output = tools.run(&argv).map_err(Failure::from_run)?;
    if output.ok() {
        Ok(())
    } else {
        Err(Failure::from_output(&output))
    }
}

/// Corre `work` en otro hilo y despierta la ventana al terminar.
pub fn in_background<T: Send + 'static>(
    ctx: &Context,
    work: impl FnOnce() -> T + Send + 'static,
) -> Receiver<T> {
    let (sender, receiver) = channel();
    let ctx = ctx.clone();
    thread::spawn(move || {
        let _ = sender.send(work());
        ctx.request_repaint();
    });
    receiver
}

/// La sesión de GitHub, vista desde la app.
#[derive(Debug, Default)]
pub struct Connection {
    state: State,
    checking: Option<Receiver<Result<Account, Failure>>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Unknown,
    Connected(Account),
    Failed(Failure),
}

impl Connection {
    /// Consulta de nuevo. Mientras responde, se conserva lo último que se supo.
    pub fn check(&mut self, ctx: &Context, tools: &Tools) {
        let tools = tools.clone();
        self.checking = Some(in_background(ctx, move || account(&tools)));
    }

    /// Recibe la respuesta. Devuelve la cuenta cuando se acaba de confirmar.
    pub fn poll(&mut self) -> Option<Account> {
        let answer = self.checking.as_ref()?.try_recv().ok()?;
        self.checking = None;
        match answer {
            Ok(account) => {
                self.state = State::Connected(account.clone());
                Some(account)
            }
            Err(failure) => {
                self.state = State::Failed(failure);
                None
            }
        }
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn is_checking(&self) -> bool {
        self.checking.is_some()
    }

    pub fn account(&self) -> Option<&Account> {
        match &self.state {
            State::Connected(account) => Some(account),
            _ => None,
        }
    }

    /// Una consulta posterior descubrió que la sesión ya no sirve.
    pub fn lost(&mut self, failure: Failure) {
        self.state = State::Failed(failure);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failed(code: i32, stderr: &str) -> Failure {
        Failure::from_output(&Output {
            code: Some(code),
            stderr: stderr.into(),
            ..Output::default()
        })
    }

    #[test]
    fn each_way_to_fail_is_told_apart() {
        for (code, stderr, expected) in [
            (127, "gh: not found", Failure::NoTool),
            (
                4,
                "To get started with GitHub CLI, please run:  gh auth login",
                Failure::SignedOut,
            ),
            (1, "gh: Bad credentials (HTTP 401)", Failure::SignedOut),
            (
                1,
                "gh: API rate limit exceeded for user ID 1. (HTTP 403)",
                Failure::Limited,
            ),
            (
                1,
                "error connecting to api.github.com\ncheck your internet connection or \
                 https://githubstatus.com",
                Failure::Offline,
            ),
            (
                1,
                "gh: Not Found (HTTP 404)",
                Failure::Other("gh: Not Found (HTTP 404)".into()),
            ),
        ] {
            assert_eq!(failed(code, stderr), expected);
        }
    }

    #[test]
    fn an_account_without_a_public_name_uses_its_login() {
        let account = |name: Option<&str>| Account {
            login: "ana".into(),
            id: 7,
            name: name.map(Into::into),
            avatar_url: None,
        };
        assert_eq!(account(Some("Ana Rojas")).display_name(), "Ana Rojas");
        assert_eq!(account(Some(" ")).display_name(), "ana");
        assert_eq!(account(None).display_name(), "ana");
        assert_eq!(
            account(None).private_email(),
            "7+ana@users.noreply.github.com"
        );
    }

    #[test]
    fn photos_come_out_small_and_anything_else_is_discarded() {
        let mut jpeg = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(300, 200)
            .write_to(&mut jpeg, image::ImageFormat::Jpeg)
            .unwrap();
        let small = image::load_from_memory(&shrink(&jpeg.into_inner()).unwrap()).unwrap();
        assert_eq!((small.width(), small.height()), (96, 64));
        assert_eq!(shrink(b"<html>no</html>"), None);
        assert_eq!(shrink(b""), None);
    }
}
