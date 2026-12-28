//! Busca versiones nuevas de RepoDeck, comprueba su firma y las instala.
//!
//! El programa se reemplaza con esta copia todavía corriendo: en macOS y Linux las sesiones
//! siguen, y la versión nueva parte la próxima vez que se abre la app.

use std::ffi::OsString;
use std::fs::{self, File, TryLockError};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::Context;
use self_update::backends::github;
use self_update::{Error, VerifyingKey};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES: &str = "https://github.com/Lucke514/repodeck/releases";

const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
const CHECK_TIMEOUT: Duration = Duration::from_secs(20);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const APP: &str = "RepoDeck.app";
const APP_PROGRAM: &str = "Contents/MacOS/repodeck";

/// El sistema, como lo nombran los archivos publicados. Sin nombre, no hay archivo para bajar.
pub const PLATFORM: Option<&str> = if cfg!(target_os = "macos") {
    Some("macos")
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    Some("linux-x86_64")
} else {
    None
};

/// De dónde salen las versiones y dónde se instalan.
#[derive(Clone)]
pub struct Channel {
    api: String,
    current: String,
    key: Option<VerifyingKey>,
    /// Nada si este programa se compiló desde el código: se actualiza con git.
    installed: Option<PathBuf>,
    lock: PathBuf,
}

impl Channel {
    /// Las versiones que publica el repo. Solo el workflow que publica define `REPODECK_RELEASE`.
    pub fn official() -> Self {
        let packaged = option_env!("REPODECK_RELEASE").is_some() && PLATFORM.is_some();
        Self {
            api: "https://api.github.com".into(),
            current: VERSION.into(),
            key: parse_key(include_str!("../../release-key.pub")),
            // Se lee al partir: después de reemplazarlo, Linux ya no sabe decir dónde estaba.
            installed: packaged.then(std::env::current_exe).and_then(Result::ok),
            lock: eframe::storage_dir("repodeck")
                .unwrap_or_else(std::env::temp_dir)
                .join("update.lock"),
        }
    }

    /// Un canal de prueba, con otro servidor, otra llave y otro programa.
    #[doc(hidden)]
    pub fn fake(
        api: &str,
        current: &str,
        key: Option<VerifyingKey>,
        installed: Option<PathBuf>,
        lock: PathBuf,
    ) -> Self {
        Self {
            api: api.into(),
            current: current.into(),
            key,
            installed,
            lock,
        }
    }

    fn github(&self, timeout: Duration) -> github::UpdateBuilder {
        let mut builder = github::Update::configure();
        builder
            .api_base_url(&self.api)
            .repo_owner("Lucke514")
            .repo_name("repodeck")
            .bin_name("repodeck")
            .current_version(&self.current)
            .timeout(timeout)
            .unattended();
        builder
    }

    fn search(&self) -> Result<Option<Offer>, Failure> {
        let search = || {
            let latest = self.github(CHECK_TIMEOUT).build()?.get_latest_release()?;
            let newer = latest.is_update_available()?;
            Ok(latest.into_vec().into_iter().find(|_| newer))
        };
        match search() {
            Ok(release) => Ok(release.map(|release| Offer {
                version: release.version().to_owned(),
            })),
            // Todavía no se publica ninguna versión.
            Err(Error::NotFound { .. }) => Ok(None),
            Err(Error::Transport(_) | Error::Io(_)) => Err(Failure::Offline),
            Err(_) => Err(Failure::NoAnswer),
        }
    }

    fn install(&self, version: &str, report: impl Fn(State) + Send + Sync + 'static) -> State {
        let Some(program) = &self.installed else {
            return State::Failed(Failure::FromSource);
        };
        let lock = match lock(&self.lock) {
            Ok(lock) => lock,
            Err(TryLockError::WouldBlock) => return State::Failed(Failure::Busy),
            Err(TryLockError::Error(_)) => return State::Failed(Failure::ReadOnly),
        };
        // Otra ventana de RepoDeck pudo instalarla antes.
        let state = if reported_version(program).as_deref() == Some(version) {
            State::Ready
        } else {
            match self.replace(program, version, report) {
                Ok(()) => State::Ready,
                Err(failure) => State::Failed(failure),
            }
        };
        // Cerrarlo no basta: un proceso recién lanzado puede tener todavía una copia.
        let _ = lock.unlock();
        state
    }

    fn replace(
        &self,
        program: &Path,
        version: &str,
        report: impl Fn(State) + Send + Sync + 'static,
    ) -> Result<(), Failure> {
        let (Some(platform), Some(key)) = (PLATFORM, self.key) else {
            return Err(Failure::Untrusted);
        };
        let app = app_bundle(program);
        let place = app.as_deref().unwrap_or(program);
        let misplaced = is_misplaced(place);
        if !can_replace(place) {
            return Err(if misplaced {
                Failure::Misplaced
            } else {
                Failure::ReadOnly
            });
        }
        let folder = format!("repodeck-{version}-{platform}");
        let archive = format!("{folder}.tar.gz");
        let verified = Arc::new(AtomicBool::new(false));

        let mut builder = self.github(DOWNLOAD_TIMEOUT);
        builder
            .release_tag(format!("v{version}"))
            .asset_matcher(move |assets| {
                assets.iter().find(|asset| asset.name() == archive).cloned()
            })
            .verifying_keys([key])
            .progress_callback(move |done, total| {
                report(match total {
                    Some(total) if done >= total => State::Verifying,
                    Some(total) => State::Downloading(Some((done * 100 / total) as u8)),
                    None => State::Downloading(None),
                });
            })
            .verify_archive({
                let verified = verified.clone();
                move |_| {
                    verified.store(true, Ordering::Relaxed);
                    Ok(())
                }
            });

        match &app {
            Some(app) => builder.bundle_path_in_archive(APP).bundle_install_path(app),
            None => builder
                .bin_path_in_archive(format!("{folder}/repodeck"))
                .bin_install_path(program),
        };
        let is_app = app.is_some();
        let expected = version.to_owned();
        builder.verify_binary(move |new| {
            // Un programa que no parte en este computador no reemplaza a uno que sí.
            let found = if is_app {
                reported_version(&new.join(APP_PROGRAM))
            } else {
                reported_version(new)
            };
            match found {
                Some(found) if found == expected => Ok(()),
                _ => Err(Error::verification_rejected("la versión nueva no parte")),
            }
        });

        let result = builder.build().and_then(|update| update.update());
        result.map(|_| ()).map_err(|error| {
            Failure::installing(&error, verified.load(Ordering::Relaxed), misplaced)
        })
    }
}

/// Una versión más nueva que la que está corriendo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub version: String,
}

impl Offer {
    /// La página con sus cambios y sus archivos.
    pub fn page(&self) -> String {
        format!("{RELEASES}/tag/v{}", self.version)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Idle,
    Searching,
    UpToDate,
    Available,
    /// Con el porcentaje, si el servidor dijo cuánto pesa.
    Downloading(Option<u8>),
    Verifying,
    /// Instalada: parte la próxima vez que se abra RepoDeck.
    Ready,
    Failed(Failure),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Al buscar: no hay conexión, o GitHub no quiso responder.
    Offline,
    NoAnswer,
    /// Al instalar. En todos los casos sigue la versión que estaba.
    Interrupted,
    NoSpace,
    Untrusted,
    Misplaced,
    ReadOnly,
    Rolled,
    /// Otra ventana de RepoDeck la está instalando.
    Busy,
    FromSource,
}

impl Failure {
    fn installing(error: &Error, verified: bool, misplaced: bool) -> Self {
        match error {
            Error::AppTranslocated { .. } => Self::Misplaced,
            Error::InstallPathNotWritable { .. } if misplaced => Self::Misplaced,
            Error::InstallPathNotWritable { .. } => Self::ReadOnly,
            Error::Io(io) if io.kind() == ErrorKind::StorageFull => Self::NoSpace,
            Error::Signature(_)
            | Error::NoSignatures(_)
            | Error::ChecksumMismatch { .. }
            | Error::InvalidAssetName { .. } => Self::Untrusted,
            _ if verified => Self::Rolled,
            _ => Self::Interrupted,
        }
    }

    pub fn while_searching(self) -> bool {
        matches!(self, Self::Offline | Self::NoAnswer)
    }

    /// Repetir puede servir sin que la persona haga otra cosa antes.
    pub fn can_retry(self) -> bool {
        !matches!(self, Self::Untrusted | Self::Misplaced | Self::ReadOnly)
            && self != Self::FromSource
    }
}

enum Event {
    Found(Result<Option<Offer>, Failure>),
    Install(State),
}

/// El estado de la actualización, que avanza en otro hilo.
pub struct Updater {
    channel: Option<Channel>,
    ctx: Context,
    state: State,
    offer: Option<Offer>,
    events: Option<Receiver<Event>>,
    /// La persona pidió la búsqueda en curso: si falla, se le dice por qué.
    asked: bool,
    searched_at: Option<Instant>,
    automatic: bool,
}

impl Updater {
    /// Sin canal no busca nada.
    pub fn new(ctx: &Context) -> Self {
        Self {
            channel: None,
            ctx: ctx.clone(),
            state: State::Idle,
            offer: None,
            events: None,
            asked: false,
            searched_at: None,
            automatic: false,
        }
    }

    /// `automatic` busca al abrir y cada 24 horas; si no, solo cuando la persona lo pide.
    pub fn watch(&mut self, channel: Channel, automatic: bool) {
        self.channel = Some(channel);
        self.automatic = automatic;
        self.poll();
    }

    pub fn state(&self) -> State {
        self.state
    }

    pub fn offer(&self) -> Option<&Offer> {
        self.offer.as_ref()
    }

    pub fn current(&self) -> &str {
        self.channel.as_ref().map_or(VERSION, |c| &c.current)
    }

    /// Recoge lo que avanzó el otro hilo y dice si la versión nueva acaba de quedar instalada.
    pub fn poll(&mut self) -> bool {
        let before = self.state;
        while let Some(event) = self.events.as_ref().and_then(|e| e.try_recv().ok()) {
            match event {
                Event::Found(found) => {
                    self.events = None;
                    self.found(found);
                }
                Event::Install(state) => {
                    self.state = state;
                    if matches!(state, State::Ready | State::Failed(_)) {
                        self.events = None;
                    }
                }
            }
        }
        let due = self
            .searched_at
            .is_none_or(|at| at.elapsed() >= CHECK_EVERY);
        // Con una versión ya ofrecida se vuelve a buscar igual: puede haber salido otra.
        if self.automatic
            && due
            && matches!(self.state, State::Idle | State::UpToDate | State::Available)
        {
            self.start_search(false);
        }
        before != State::Ready && self.state == State::Ready
    }

    pub fn search(&mut self) {
        self.start_search(true);
    }

    fn start_search(&mut self, asked: bool) {
        let Some(channel) = self.channel.clone().filter(|_| self.events.is_none()) else {
            return;
        };
        self.asked = asked;
        self.searched_at = Some(Instant::now());
        self.ctx.request_repaint_after(CHECK_EVERY);
        if asked {
            self.state = State::Searching;
        }
        self.run(move |events| {
            let _ = events.send(Event::Found(channel.search()));
        });
    }

    fn found(&mut self, found: Result<Option<Offer>, Failure>) {
        self.state = match found {
            Ok(Some(offer)) => {
                self.offer = Some(offer);
                State::Available
            }
            Ok(None) => {
                self.offer = None;
                State::UpToDate
            }
            Err(failure) if self.asked => State::Failed(failure),
            Err(_) if self.offer.is_some() => State::Available,
            Err(_) => State::Idle,
        };
    }

    /// Descarga, comprueba e instala la versión ofrecida.
    pub fn install(&mut self) {
        let (Some(channel), Some(offer)) = (self.channel.clone(), self.offer.clone()) else {
            return;
        };
        if matches!(
            self.state,
            State::Downloading(_) | State::Verifying | State::Ready
        ) {
            return;
        }
        // Una búsqueda automática en curso ya no importa.
        self.events = None;
        self.state = State::Downloading(None);
        let ctx = self.ctx.clone();
        self.run(move |events| {
            let progress = events.clone();
            let last = channel.install(&offer.version, move |state| {
                let _ = progress.send(Event::Install(state));
                ctx.request_repaint();
            });
            let _ = events.send(Event::Install(last));
        });
    }

    fn run(&mut self, work: impl FnOnce(&Sender<Event>) + Send + 'static) {
        let (sender, receiver) = channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            work(&sender);
            ctx.request_repaint();
        });
        self.events = Some(receiver);
    }

    pub fn is_packaged(&self) -> bool {
        self.channel.as_ref().is_some_and(|c| c.installed.is_some())
    }
}

/// Lo que se abre cuando la ventana termina, si la persona reinicia para actualizar.
#[derive(Clone, Default)]
pub struct Reopen(Arc<Mutex<Option<Option<PathBuf>>>>);

impl Reopen {
    pub fn request(&self, workspace: Option<PathBuf>) {
        *self.0.lock().unwrap() = Some(workspace);
    }

    /// El workspace con que hay que volver a abrir, si se pidió.
    pub fn requested(&self) -> Option<Option<PathBuf>> {
        self.0.lock().unwrap().clone()
    }
}

/// Abre el programa instalado en `channel`, ya en su versión nueva.
pub fn open_installed(channel: &Channel, workspace: Option<&Path>) -> io::Result<()> {
    let Some(program) = &channel.installed else {
        return Ok(());
    };
    let (opener, args) = opening(program, workspace);
    Command::new(opener).args(args).spawn().map(|_| ())
}

fn opening(program: &Path, workspace: Option<&Path>) -> (OsString, Vec<OsString>) {
    let workspace = workspace.map(OsString::from);
    match app_bundle(program) {
        // Con `open`, macOS la trata igual que abierta desde el Finder.
        Some(app) => {
            let mut args = vec!["-n".into(), app.into()];
            if let Some(workspace) = workspace {
                args.extend(["--args".into(), workspace]);
            }
            ("/usr/bin/open".into(), args)
        }
        None => (program.into(), workspace.into_iter().collect()),
    }
}

/// La `.app` que contiene al programa.
fn app_bundle(program: &Path) -> Option<PathBuf> {
    let app = program.ancestors().nth(3)?;
    (app.extension()? == "app" && program == app.join(APP_PROGRAM)).then(|| app.to_owned())
}

/// Abierta desde el dmg, o desde donde macOS la aísla mientras no se mueva a Aplicaciones.
fn is_misplaced(place: &Path) -> bool {
    let isolated = place.iter().any(|part| part == "AppTranslocation");
    place.extension().is_some_and(|e| e == "app") && (isolated || place.starts_with("/Volumes"))
}

/// Reemplazar un archivo cambia su carpeta: no basta con poder escribir en el archivo.
fn can_replace(place: &Path) -> bool {
    let probe = place.with_file_name(format!(".repodeck-{}", std::process::id()));
    let result = File::create(&probe).and_then(|_| fs::remove_file(&probe));
    !result.is_err_and(|err| {
        matches!(
            err.kind(),
            ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem
        )
    })
}

fn reported_version(program: &Path) -> Option<String> {
    let mut tries = 0;
    let output = loop {
        match Command::new(program).arg("--version").output() {
            // Un proceso que se está lanzando puede tener abierto por un instante lo recién escrito.
            Err(err) if err.kind() == ErrorKind::ExecutableFileBusy && tries < 50 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(20));
            }
            result => break result.ok()?,
        }
    };
    let text = String::from_utf8(output.stdout).ok()?;
    let version = text.trim().strip_prefix("RepoDeck ")?;
    output.status.success().then(|| version.to_owned())
}

/// Lo que responde `repodeck --version`.
pub fn version_line() -> String {
    format!("RepoDeck {VERSION}")
}

fn lock(path: &Path) -> Result<File, TryLockError> {
    let open = || {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path)
    };
    let file = open().map_err(TryLockError::Error)?;
    file.try_lock()?;
    Ok(file)
}

/// La llave pública, escrita en hexadecimal. Sin sus 64 cifras, no hay llave.
fn parse_key(text: &str) -> Option<VerifyingKey> {
    let text = text.trim();
    if text.len() != 64 || !text.is_ascii() {
        return None;
    }
    let mut key = VerifyingKey::default();
    for (index, byte) in key.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[index * 2..index * 2 + 2], 16).ok()?;
    }
    Some(key)
}
