//! Ventana principal: repos del workspace a la izquierda y sesiones en pestañas a la derecha.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Button, Context, Key, KeyboardShortcut, Layout, Modifiers, RichText,
    TextureHandle, Ui,
};
use rust_i18n::t;

use crate::git::{self, RepoState};
use crate::github::{self, Connection, Failure, in_background};
use crate::i18n;
use crate::launch;
use crate::panel::{self, Panel, Section};
use crate::profile::{self, Profile};
use crate::publish::{self, Identity, Trouble};
use crate::publish_dialog::{self, Publish, StateRequest, WorkspaceState};
use crate::repo_picker::{Picker, Request, UrlForm};
use crate::scripts::Reviewed;
use crate::specs_view::{self, SpecsView};
use crate::style;
use crate::terminal::{Command, Status, Terminal};
use crate::theme::{self, colors};
use crate::tools::{Tool, Tools};
use crate::update::{Channel, Reopen, Updater};
use crate::update_view::{self, Press};
use crate::welcome::{self, Welcome};
use crate::workspace::{NewRepo, Repo, Workspace, check_folders};

const REFRESH_EVERY: Duration = Duration::from_secs(15);
const MAX_RECENTS: usize = 8;
const RECENTS_KEY: &str = "recents";
const LANGUAGE_KEY: &str = "language";
const REVIEWED_KEY: &str = "reviewed_scripts";
/// Si Claude termina antes de esto al abrirlo con un pedido escrito, no aceptó la opción.
const TOO_SOON: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Claude,
    Shell,
    /// Un comando del script del workspace; al terminar cambia el estado de los repos.
    Script,
}

struct Session {
    id: u64,
    kind: Kind,
    label: String,
    terminal: Terminal,
    /// El pedido con que se abrió, sin enviar, y desde cuándo.
    prefilled: Option<(String, Instant)>,
}

impl Session {
    /// Cerrarla ahora interrumpe trabajo. Un shell abierto no cuenta: casi siempre está ocioso.
    fn is_busy(&self) -> bool {
        self.terminal.is_running() && self.kind != Kind::Shell
    }
}

/// Cierres que interrumpen sesiones y esperan confirmación.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Closing {
    Session(u64),
    Workspace,
    App,
    /// Cerrar y abrir la versión que se acaba de instalar.
    Update,
}

/// Lo que pide la interfaz; se aplica después de dibujar.
enum Action {
    PickWorkspace {
        create: bool,
    },
    Open(PathBuf),
    Forget(PathBuf),
    Start(Kind, String, PathBuf),
    Script(&'static str),
    PickRepos,
    AddUrl,
    AddRepos {
        repos: Vec<NewRepo>,
        clone: bool,
    },
    /// Crear un workspace en esta carpeta.
    Create(PathBuf),
    Workspace(StateRequest),
    SetLanguage(String),
    Configure(Section),
    ShowSpecs,
    /// Claude en la raíz, con este pedido escrito y sin enviar.
    AskClaude(String),
    Update(Press),
    Refresh,
    Select(usize),
    Close(Closing),
}

/// Falta el nombre para firmar el primer commit de un workspace nuevo.
struct Unsigned {
    root: PathBuf,
    created: Vec<String>,
    identity: Identity,
}

/// Una carpeta que está dentro de otro repo, y lo que se iba a hacer en ella.
struct Nested {
    place: PathBuf,
    outer: PathBuf,
    action: Box<Action>,
}

type FirstCommit = (PathBuf, Vec<String>, Result<(), Trouble>);

type PickFolder = Box<dyn FnMut(&str, bool) -> Option<PathBuf>>;
type PickFile = Box<dyn FnMut(&str, &[&str]) -> Option<PathBuf>>;
type OpenFile = Box<dyn FnMut(&Path) -> std::io::Result<()>>;

/// Lo que la app toma del computador. Las pruebas ponen lo suyo.
pub struct Environment {
    pub tools: Tools,
    /// Pide una carpeta, con un título y si se puede crear una nueva.
    pub pick_folder: PickFolder,
    /// Pide un archivo, con un título y los tipos que sirven.
    pub pick_file: PickFile,
    /// Abre un archivo en el programa que la persona tiene para ese tipo.
    pub open_file: OpenFile,
}

impl Default for Environment {
    fn default() -> Self {
        Self {
            tools: Tools::default(),
            pick_folder: Box::new(|title, create| {
                rfd::FileDialog::new()
                    .set_title(title)
                    .set_can_create_directories(create)
                    .pick_folder()
            }),
            pick_file: Box::new(|title, kinds| {
                rfd::FileDialog::new()
                    .set_title(title)
                    .add_filter(kinds.join(", "), kinds)
                    .pick_file()
            }),
            open_file: Box::new(|path| {
                let opener = if cfg!(target_os = "macos") {
                    "open"
                } else {
                    "xdg-open"
                };
                let mut child = std::process::Command::new(opener).arg(path).spawn()?;
                // Espera en otro hilo, para no dejar un proceso terminado sin recoger.
                std::thread::spawn(move || child.wait());
                Ok(())
            }),
        }
    }
}

/// Lo que ocupa el lugar de las sesiones mientras está abierto.
enum View {
    Panel(Box<Panel>),
    Specs(Box<SpecsView>),
}

pub struct App {
    environment: Environment,
    connection: Connection,
    profile: Profile,
    photo: Option<TextureHandle>,
    loading_photo: Option<Receiver<Option<Vec<u8>>>>,
    /// La bienvenida, hasta completarla una vez.
    welcome: Option<Welcome>,
    /// Qué programas faltan, cuando algo que los usa falló.
    checking_tools: Option<Receiver<Result<Vec<Tool>, Failure>>>,
    picker: Option<Picker>,
    url_form: UrlForm,
    publish: Option<Publish>,
    workspace_state: WorkspaceState,
    committing: Option<Receiver<FirstCommit>>,
    unsigned: Option<Unsigned>,
    nested: Option<Nested>,
    /// La carpeta que se aceptó aunque esté dentro de otro repo.
    accepted: Option<PathBuf>,
    workspace: Option<Workspace>,
    states: HashMap<String, RepoState>,
    refreshing: Option<Receiver<HashMap<String, RepoState>>>,
    refreshed_at: Instant,
    sessions: Vec<Session>,
    active: usize,
    next_id: u64,
    error: Option<String>,
    confirm: Option<Closing>,
    quitting: bool,
    recents: Vec<PathBuf>,
    /// El que eligió la persona. Sin elección, la app sigue al sistema.
    language: Option<String>,
    view: Option<View>,
    /// Lo que se quería cerrar cuando el panel preguntó por los cambios sin guardar.
    after_panel: Option<Closing>,
    reviewed: Reviewed,
    updater: Updater,
    reopen: Reopen,
}

impl App {
    pub fn new(
        ctx: &Context,
        storage: Option<&dyn eframe::Storage>,
        initial: Option<PathBuf>,
    ) -> Self {
        Self::with_environment(ctx, storage, initial, Environment::default())
    }

    pub fn with_environment(
        ctx: &Context,
        storage: Option<&dyn eframe::Storage>,
        initial: Option<PathBuf>,
        environment: Environment,
    ) -> Self {
        theme::apply(ctx);
        let recents = storage
            .and_then(|storage| eframe::get_value(storage, RECENTS_KEY))
            .unwrap_or_default();
        let language: Option<String> =
            storage.and_then(|storage| eframe::get_value(storage, LANGUAGE_KEY));
        i18n::start(language.as_deref());
        let profile = Profile::load(storage);
        let welcome =
            (!profile::welcomed(storage)).then(|| Welcome::start(ctx, &environment.tools));
        let mut app = Self {
            environment,
            connection: Connection::default(),
            photo: load_photo(ctx, &profile),
            profile,
            loading_photo: None,
            welcome,
            checking_tools: None,
            picker: None,
            url_form: UrlForm::default(),
            publish: None,
            workspace_state: WorkspaceState::default(),
            committing: None,
            unsigned: None,
            nested: None,
            accepted: None,
            workspace: None,
            states: HashMap::new(),
            refreshing: None,
            refreshed_at: Instant::now(),
            sessions: Vec::new(),
            active: 0,
            next_id: 0,
            error: None,
            confirm: None,
            quitting: false,
            recents,
            language,
            view: None,
            after_panel: None,
            reviewed: storage
                .and_then(|storage| eframe::get_value(storage, REVIEWED_KEY))
                .unwrap_or_default(),
            updater: Updater::new(ctx),
            reopen: Reopen::default(),
        };
        if let Some(path) = initial {
            app.open(ctx, Workspace::open(&path));
        }
        app
    }

    /// Busca versiones nuevas en `channel`. Al reiniciar para actualizar, `reopen` guarda qué abrir.
    pub fn watch_updates(&mut self, channel: Channel, automatic: bool, reopen: Reopen) {
        self.updater.watch(channel, automatic);
        self.reopen = reopen;
    }

    fn open(&mut self, ctx: &Context, result: Result<Workspace, String>) {
        match result {
            Ok(workspace) => {
                self.recents.retain(|path| *path != workspace.root);
                self.recents.insert(0, workspace.root.clone());
                self.recents.truncate(MAX_RECENTS);
                self.error.clone_from(&workspace.warning);
                self.workspace = Some(workspace);
                self.workspace_state = WorkspaceState::default();
                self.states.clear();
                self.refreshing = None;
                self.refresh(ctx);
            }
            Err(err) => self.error = Some(err),
        }
    }

    /// Lee en otro hilo el estado de cada repo. También relee el manifiesto, que se puede
    /// editar a mano o desde una sesión de Claude.
    fn refresh(&mut self, ctx: &Context) {
        if self.refreshing.is_some() {
            return;
        }
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        match Workspace::open(&workspace.root) {
            Ok(fresh) => *workspace = fresh,
            Err(err) => self.error = Some(err),
        }
        self.workspace_state.refresh(ctx, &workspace.root);
        let repos: Vec<_> = workspace
            .repos
            .iter()
            .map(|repo| (repo.name.clone(), workspace.path_of(repo)))
            .collect();
        let (sender, receiver) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let states = repos
                .into_iter()
                .map(|(name, path)| (name, git::read(&path)))
                .collect();
            let _ = sender.send(states);
            ctx.request_repaint();
        });
        self.refreshing = Some(receiver);
        self.refreshed_at = Instant::now();
    }

    fn start(&mut self, ctx: &Context, kind: Kind, label: String, command: Command, cwd: &Path) {
        match Terminal::spawn(ctx, command, cwd) {
            Ok(terminal) => {
                self.sessions.push(Session {
                    id: self.next_id,
                    kind,
                    label,
                    terminal,
                    prefilled: None,
                });
                self.next_id += 1;
                self.active = self.sessions.len() - 1;
            }
            Err(err) => self.error = Some(t!("error.terminal", err = err).into_owned()),
        }
    }

    /// Claude Code en `cwd`, con lo que recibe del workspace y, si hay, un pedido sin enviar.
    fn claude(&mut self, cwd: &Path, prompt: Option<&str>) -> Command {
        let launch = self
            .workspace
            .as_ref()
            .map(|workspace| launch::claude(&workspace.root, cwd))
            .unwrap_or_default();
        if launch.warning.is_some() {
            self.error.clone_from(&launch.warning);
        }
        let arguments = launch.arguments();
        let mut argv = vec!["claude"];
        argv.extend(arguments.iter().map(String::as_str));
        if let Some(prompt) = prompt {
            argv.extend(["--prefill", prompt]);
        }
        self.environment.tools.command(&argv)
    }

    fn apply(&mut self, ctx: &Context, action: Action) {
        match action {
            Action::PickWorkspace { create } => {
                let title = if create {
                    t!("home.create_title")
                } else {
                    t!("home.open")
                };
                let picked = (self.environment.pick_folder)(&title, create);
                match picked {
                    Some(path) if create => self.apply(ctx, Action::Create(path)),
                    Some(path) => self.open(ctx, Workspace::open(&path)),
                    None => {}
                }
            }
            Action::Create(path) => {
                if self.is_nested(&path, || Action::Create(path.clone())) {
                    return;
                }
                match Workspace::create_listing(&path) {
                    Ok((workspace, created)) => {
                        self.commit_first(ctx, workspace.root.clone(), created);
                        self.open(ctx, Ok(workspace));
                    }
                    Err(err) => self.error = Some(err),
                }
            }
            Action::Workspace(request) => self.change_workspace(ctx, request),
            Action::Open(path) => self.open(ctx, Workspace::open(&path)),
            Action::Forget(path) => self.recents.retain(|recent| *recent != path),
            Action::Start(kind, place, cwd) => {
                let (name, command) = match kind {
                    Kind::Claude => ("claude", self.claude(&cwd, None)),
                    _ => ("terminal", Command::shell()),
                };
                self.start(ctx, kind, format!("{name} · {place}"), command, &cwd);
            }
            Action::Script(name) => {
                let Some(workspace) = &self.workspace else {
                    return;
                };
                let root = workspace.root.clone();
                let Some(script) = workspace.script() else {
                    self.error = Some(t!("error.no_script").into_owned());
                    return;
                };
                let command =
                    self.environment
                        .tools
                        .command(&["/bin/sh", &script.to_string_lossy(), name]);
                self.start(ctx, Kind::Script, format!("repos · {name}"), command, &root);
            }
            Action::PickRepos => {
                let root = self.workspace.as_ref().map(|w| w.root.clone());
                if self.connection.account().is_none() {
                    self.connection.check(ctx, &self.environment.tools);
                }
                self.picker = Some(Picker::open(ctx, &self.environment.tools, root));
            }
            Action::AddUrl => {
                let (Some(workspace), Some(picker)) = (&mut self.workspace, &mut self.picker)
                else {
                    return;
                };
                match workspace.add_repo(&self.url_form.url, &self.url_form.folder) {
                    Ok(()) => {
                        self.url_form = UrlForm::default();
                        self.picker = None;
                        self.error = None;
                        self.reread(ctx);
                    }
                    Err(err) => picker.error = Some(err),
                }
            }
            Action::AddRepos { repos, clone } => self.add_repos(ctx, &repos, clone),
            Action::SetLanguage(code) => {
                i18n::set(&code);
                self.language = Some(code);
            }
            Action::Configure(section) => {
                if self.leave_view(None)
                    && let Some(workspace) = &self.workspace
                {
                    let panel = Panel::open(&workspace.root, section);
                    self.view = Some(View::Panel(Box::new(panel)));
                }
            }
            Action::ShowSpecs => {
                if self.leave_view(None)
                    && let Some(workspace) = &self.workspace
                {
                    let specs = SpecsView::open(&workspace.root);
                    self.view = Some(View::Specs(Box::new(specs)));
                }
            }
            Action::AskClaude(prompt) => {
                let Some(workspace) = &self.workspace else {
                    return;
                };
                let (name, root) = (workspace.name(), workspace.root.clone());
                let command = self.claude(&root, Some(&prompt));
                let count = self.sessions.len();
                self.start(
                    ctx,
                    Kind::Claude,
                    format!("claude · {name}"),
                    command,
                    &root,
                );
                if let Some(session) = self.sessions.get_mut(count) {
                    session.prefilled = Some((prompt, Instant::now()));
                }
                self.view = None;
            }
            Action::Update(Press::Search) => self.updater.search(),
            Action::Update(Press::Install) => self.updater.install(),
            Action::Update(Press::Restart) => self.restart_to_update(ctx),
            Action::Refresh => self.refresh(ctx),
            Action::Select(index) if index < self.sessions.len() => {
                if self.leave_view(None) {
                    self.view = None;
                    self.active = index;
                }
            }
            Action::Select(_) => {}
            Action::Close(target @ (Closing::Workspace | Closing::App | Closing::Update))
                if !self.leave_view(Some(target)) => {}
            Action::Close(target) => {
                let busy = match target {
                    Closing::Session(id) => self.sessions.iter().any(|s| s.id == id && s.is_busy()),
                    Closing::Workspace | Closing::App => self.sessions.iter().any(Session::is_busy),
                    Closing::Update => self.has_open_sessions(),
                };
                if busy {
                    self.confirm = Some(target);
                } else {
                    self.close(ctx, target);
                }
            }
        }
    }

    /// Si se puede dejar lo que está abierto. Con cambios sin guardar, el panel pregunta, y al
    /// resolverlo se cierra `then`.
    fn leave_view(&mut self, then: Option<Closing>) -> bool {
        if let Some(View::Panel(panel)) = &mut self.view
            && !panel.ask_to_close()
        {
            self.after_panel = then;
            return false;
        }
        true
    }

    /// Dibuja el panel o las specs, y cumple lo que piden.
    fn show_view(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let ctx = ui.ctx().clone();
        match &mut self.view {
            Some(View::Panel(panel)) => {
                let repos = self.workspace.iter().flat_map(|w| &w.repos);
                let repos: Vec<_> = repos.map(|repo| repo.name.clone()).collect();
                let mut host = panel::Host {
                    tools: &self.environment.tools,
                    repos: &repos,
                    reviewed: &mut self.reviewed,
                };
                let request = panel.show(ui, &mut host);
                if request.is_none() && !panel.is_leaving() {
                    self.after_panel = None;
                }
                match request {
                    Some(panel::Request::Close) => {
                        self.view = None;
                        if let Some(target) = self.after_panel.take() {
                            actions.push(Action::Close(target));
                        }
                    }
                    Some(panel::Request::PickFolder(title)) => {
                        panel.picked((self.environment.pick_folder)(&title, false));
                    }
                    Some(panel::Request::PickFile(title, kinds)) => {
                        panel.picked((self.environment.pick_file)(&title, kinds));
                    }
                    Some(panel::Request::Claude(prompt)) => {
                        // La conversación termina aquí: sigue en la sesión nueva.
                        self.view = None;
                        actions.push(Action::AskClaude(prompt));
                    }
                    Some(panel::Request::Run { label, argv }) => {
                        let Some(root) = self.workspace.as_ref().map(|w| w.root.clone()) else {
                            return;
                        };
                        let argv: Vec<_> = argv.iter().map(String::as_str).collect();
                        let command = self.environment.tools.command(&argv);
                        self.start(&ctx, Kind::Script, label, command, &root);
                        if self.leave_view(None) {
                            self.view = None;
                        }
                    }
                    None => {}
                }
            }
            Some(View::Specs(specs)) => match specs.show(ui) {
                Some(specs_view::Request::Close) => self.view = None,
                Some(specs_view::Request::Claude(prompt)) => {
                    actions.push(Action::AskClaude(prompt));
                }
                Some(specs_view::Request::Edit(path)) => {
                    if let Err(err) = (self.environment.open_file)(&path) {
                        let text = t!("error.open", path = path.display(), err = err);
                        self.error = Some(text.into_owned());
                    }
                }
                Some(specs_view::Request::Sdd) => actions.push(Action::Configure(Section::Sdd)),
                None => {}
            },
            None => {}
        }
    }

    /// A diferencia de `is_busy`, cuenta las terminales: ahí puede haber un servidor corriendo.
    fn has_open_sessions(&self) -> bool {
        self.sessions.iter().any(|s| s.terminal.is_running())
    }

    fn has_unsaved(&self) -> bool {
        matches!(&self.view, Some(View::Panel(panel)) if panel.is_unsaved())
    }

    fn restart_to_update(&mut self, ctx: &Context) {
        self.apply(ctx, Action::Close(Closing::Update));
    }

    /// Agrega los repos marcados al workspace abierto o, si no hay uno, a uno que crea.
    fn add_repos(&mut self, ctx: &Context, repos: &[NewRepo], clone: bool) {
        let Some(picker) = &mut self.picker else {
            return;
        };
        // Pase lo que pase, si la ventana sigue abierta es para corregir algo.
        picker.back_to_choosing();
        let mut target = match &picker.workspace {
            Some(_) => self.workspace.clone(),
            None => None,
        };
        let mut written = Vec::new();
        if target.is_none() {
            if picker.place.is_none() {
                picker.place = (self.environment.pick_folder)(&t!("home.create_title"), true);
            }
            let Some(place) = picker.place.clone() else {
                return;
            };
            // Antes de escribir nada: la carpeta puede tener ya otras cosas.
            let present = match Workspace::repos_in(&place) {
                Ok(present) => present,
                Err(err) => {
                    picker.error = Some(err);
                    picker.place = None;
                    return;
                }
            };
            let reasons = check_folders(Some(&place), &present, repos);
            if picker.set_clashes(&reasons) {
                return;
            }
            let again = || Action::AddRepos {
                repos: repos.to_vec(),
                clone,
            };
            if self.is_nested(&place, again) {
                return;
            }
            let Some(picker) = &mut self.picker else {
                return;
            };
            match Workspace::create_listing(&place) {
                Ok((workspace, files)) => {
                    target = Some(workspace);
                    written = files;
                }
                Err(err) => {
                    picker.error = Some(err);
                    picker.place = None;
                    return;
                }
            }
        }
        let Some(picker) = &mut self.picker else {
            return;
        };
        let Some(mut workspace) = target else { return };
        let result = workspace.add_repos(repos);
        let created = self.workspace.is_none();
        let root = workspace.root.clone();
        if let Err(unfinished) = result {
            let left = unfinished.left.join(", ");
            picker.error =
                Some(t!("picker.unfinished", err = unfinished.err, left = left).into_owned());
            // El workspace queda abierto con lo que se alcanzó a agregar.
            picker.workspace = Some(root.clone());
            self.show_added(ctx, workspace, created);
            if created {
                self.commit_first(ctx, root, written);
            }
            return;
        }
        self.picker = None;
        self.show_added(ctx, workspace, created);
        if created {
            // Después de agregar los repos, para que el primer commit ya los tenga.
            self.commit_first(ctx, root, written);
        }
        if clone {
            self.apply(ctx, Action::Script("clone"));
        }
    }

    /// Si la carpeta está dentro de otro repo, lo avisa y deja la acción esperando.
    fn is_nested(&mut self, place: &Path, action: impl FnOnce() -> Action) -> bool {
        if self.accepted.take().as_deref() == Some(place) || place.join(".git").exists() {
            return false;
        }
        let Some(outer) = publish::outer_repo(place) else {
            return false;
        };
        self.nested = Some(Nested {
            place: place.to_owned(),
            outer,
            action: Box::new(action()),
        });
        true
    }

    /// Lleva a Git un workspace nuevo, en otro hilo.
    fn commit_first(&mut self, ctx: &Context, root: PathBuf, created: Vec<String>) {
        let tools = self.environment.tools.clone();
        self.committing = Some(in_background(ctx, move || {
            let result = publish::first_commit(&tools, &root, &created);
            (root, created, result)
        }));
    }

    fn change_workspace(&mut self, ctx: &Context, request: StateRequest) {
        // Se publica lo guardado: antes hay que decidir qué pasa con lo que quedó a medias.
        if matches!(request, StateRequest::Publish) {
            if !self.leave_view(None) {
                return;
            }
            self.view = None;
        }
        let Some(workspace) = &self.workspace else {
            return;
        };
        let (root, name) = (&workspace.root, workspace.name());
        let tools = &self.environment.tools;
        match request {
            StateRequest::StartGit => {
                if let Err(err) = publish::init(root) {
                    self.error = Some(err);
                }
                self.reread(ctx);
            }
            StateRequest::Publish => {
                self.publish = Some(Publish::open(ctx, tools, root, &name, &workspace.repos));
            }
            StateRequest::Retry => {
                self.publish = Some(Publish::retry(ctx, tools, root, &name));
            }
        }
    }

    /// El aviso de la carpeta dentro de otro repo, y la firma que falta.
    fn workspace_dialogs(&mut self, ctx: &Context, actions: &mut Vec<Action>) {
        if let Some(nested) = &self.nested {
            let mut answer = None;
            let modal = style::modal(ctx, "dentro de otro repo", 460.0, |ui| {
                style::title(ui, t!("nested.title"));
                ui.label(t!("nested.detail", path = nested.outer.display()));
                publish_dialog::buttons(ui, |ui| {
                    if style::primary(ui, true, t!("nested.create")).clicked() {
                        answer = Some(true);
                    }
                    if style::secondary(ui, t!("confirm.cancel")).clicked() {
                        answer = Some(false);
                    }
                });
            });
            let answer = answer.or(modal.should_close().then_some(false));
            if let Some(go_on) = answer
                && let Some(nested) = self.nested.take()
            {
                if go_on {
                    self.accepted = Some(nested.place);
                    actions.push(*nested.action);
                } else if let Some(picker) = &mut self.picker {
                    picker.place = None;
                }
            }
        }
        if let Some(unsigned) = &mut self.unsigned {
            let mut answer = None;
            let modal = style::modal(ctx, "firma del commit", 560.0, |ui| {
                publish_dialog::ask_identity(ui, &mut unsigned.identity);
                publish_dialog::buttons(ui, |ui| {
                    let ready = unsigned.identity.is_complete();
                    if style::primary(ui, ready, t!("publish.sign_save")).clicked() {
                        answer = Some(true);
                    }
                    if style::secondary(ui, t!("publish.later")).clicked() {
                        answer = Some(false);
                    }
                });
            });
            let answer = answer.or(modal.should_close().then_some(false));
            if let Some(sign) = answer
                && let Some(unsigned) = self.unsigned.take()
                && sign
            {
                match publish::set_identity(&unsigned.root, &unsigned.identity) {
                    Ok(()) => self.commit_first(ctx, unsigned.root, unsigned.created),
                    Err(err) => self.error = Some(err),
                }
            }
        }
    }

    fn show_added(&mut self, ctx: &Context, workspace: Workspace, created: bool) {
        if created {
            self.open(ctx, Ok(workspace));
        } else {
            self.workspace = Some(workspace);
            self.error = None;
            self.reread(ctx);
        }
    }

    /// Relee los repos ahora, aunque haya una lectura en curso que empezó antes de un cambio.
    fn reread(&mut self, ctx: &Context) {
        self.refreshing = None;
        self.refresh(ctx);
    }

    /// Lo que llegó de GitHub y de las revisiones que corren en otros hilos.
    fn receive(&mut self, ctx: &Context) {
        let tools = &self.environment.tools;
        self.workspace_state.poll(ctx, tools);
        if let Some(answer) = self.committing.as_ref().and_then(|r| r.try_recv().ok()) {
            self.committing = None;
            let (root, created, result) = answer;
            match result {
                Ok(()) => {}
                Err(Trouble::NoIdentity) => {
                    let account = self.connection.account();
                    let identity = Identity {
                        name: self.profile.name.clone(),
                        email: account.map(|a| a.private_email()).unwrap_or_default(),
                    };
                    self.unsigned = Some(Unsigned {
                        root,
                        created,
                        identity,
                    });
                }
                Err(Trouble::Git(err)) => {
                    self.error = Some(t!("publish.commit_failed", err = err).into_owned());
                }
            }
            if let Some(workspace) = &self.workspace {
                self.workspace_state.refresh(ctx, &workspace.root);
            }
        }
        if let Some(welcome) = &mut self.welcome {
            welcome.poll(ctx, tools, &mut self.connection);
        }
        if let Some(account) = self.connection.poll() {
            self.profile.adopt(&account);
            self.photo = load_photo(ctx, &self.profile);
            let tools = tools.clone();
            self.loading_photo = Some(in_background(ctx, move || github::photo(&tools, &account)));
        }
        if let Some(photo) = self.loading_photo.as_ref().and_then(|r| r.try_recv().ok()) {
            self.loading_photo = None;
            if photo.is_some() {
                self.profile.photo = photo;
                self.photo = load_photo(ctx, &self.profile);
            }
        }
        if let Some(answer) = self.checking_tools.as_ref().and_then(|r| r.try_recv().ok()) {
            self.checking_tools = None;
            if let Ok(missing) = answer
                && !missing.is_empty()
            {
                let mut error = welcome::say_missing(&missing);
                for tool in missing {
                    error.push(' ');
                    error.push_str(&t!("tools.how_to", url = tool.install_url()));
                }
                self.error = Some(error);
            }
        }
    }

    fn close(&mut self, ctx: &Context, target: Closing) {
        match target {
            Closing::Session(id) => {
                let Some(index) = self.sessions.iter().position(|s| s.id == id) else {
                    return;
                };
                self.sessions.remove(index);
                if self.active > index || self.active == self.sessions.len() {
                    self.active = self.active.saturating_sub(1);
                }
            }
            Closing::Workspace => {
                self.sessions.clear();
                self.active = 0;
                self.workspace = None;
                self.refreshing = None;
                self.error = None;
                self.picker = None;
                self.publish = None;
                self.view = None;
            }
            Closing::App | Closing::Update => {
                if target == Closing::Update {
                    let root = self.workspace.as_ref().map(|w| w.root.clone());
                    self.reopen.request(root);
                }
                self.quitting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn shortcuts(&self, ctx: &Context, actions: &mut Vec<Action>) {
        // Fuera de macOS, Ctrl+W o Ctrl+T le pertenecen al programa de la terminal.
        let mods = if cfg!(target_os = "macos") {
            Modifiers::COMMAND
        } else {
            Modifiers::CTRL | Modifiers::SHIFT
        };
        let pressed =
            |key| ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(mods, key)));

        if let Some(workspace) = &self.workspace {
            if pressed(Key::T) {
                actions.push(start_claude(workspace, None));
            }
            if let Some(session) = self.sessions.get(self.active)
                && pressed(Key::W)
            {
                actions.push(Action::Close(Closing::Session(session.id)));
            }
        }
        let digits = [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
            Key::Num8,
            Key::Num9,
        ];
        for (index, key) in digits.into_iter().enumerate() {
            if pressed(key) {
                actions.push(Action::Select(index));
            }
        }
    }

    fn home(&self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let top = ui.available_height() * 0.2;
        let bar = ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                language_picker(ui, actions);
                update_notice(ui, &self.updater, actions);
            });
        });
        ui.add_space(top - bar.response.rect.height());
        ui.vertical_centered(|ui| {
            ui.heading(RichText::new("RepoDeck").size(28.0).color(colors().brand));
            ui.label(t!("home.tagline"));
            ui.add_space(20.0);
            if ui
                .add_sized([240.0, 32.0], Button::new(t!("home.open")))
                .clicked()
            {
                actions.push(Action::PickWorkspace { create: false });
            }
            if ui
                .add_sized([240.0, 32.0], Button::new(t!("home.create")))
                .clicked()
            {
                actions.push(Action::PickWorkspace { create: true });
            }
            if ui
                .add_sized([240.0, 32.0], Button::new(t!("home.pick_repos")))
                .clicked()
            {
                actions.push(Action::PickRepos);
            }
            if let Some(error) = &self.error {
                ui.add_space(12.0);
                ui.colored_label(colors().error, error);
            }
            if !self.recents.is_empty() {
                ui.add_space(24.0);
                ui.weak(t!("home.recents"));
                for path in &self.recents {
                    let link = ui.link(path.display().to_string());
                    if link.clicked() {
                        actions.push(Action::Open(path.clone()));
                    }
                    link.context_menu(|ui| {
                        if ui.button(t!("home.forget")).clicked() {
                            actions.push(Action::Forget(path.clone()));
                            ui.close();
                        }
                    });
                }
            }
        });
        egui::Panel::bottom("version")
            .show_separator_line(false)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let press = update_view::version_row(ui, &self.updater);
                    actions.extend(press.map(Action::Update));
                });
                ui.add_space(6.0);
            });
    }

    fn sidebar(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.heading(workspace.name())
                .on_hover_text(workspace.root.display().to_string());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .small_button(t!("sidebar.switch"))
                    .on_hover_text(t!("sidebar.switch_hint"))
                    .clicked()
                {
                    actions.push(Action::Close(Closing::Workspace));
                }
            });
        });
        if let Some(request) = self.workspace_state.show(ui) {
            actions.push(Action::Workspace(request));
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let claude = Button::new(RichText::new("Claude").color(colors().on_accent))
                .fill(colors().accent);
            if ui
                .add(claude)
                .on_hover_text(t!("sidebar.claude_hint"))
                .clicked()
            {
                actions.push(start_claude(workspace, None));
            }
            if ui
                .button(t!("sidebar.terminal"))
                .on_hover_text(t!("sidebar.terminal_hint"))
                .clicked()
            {
                actions.push(start_shell(workspace, None));
            }
        });
        ui.horizontal(|ui| {
            if ui.button(t!("sidebar.configure")).clicked() {
                actions.push(Action::Configure(Section::default()));
            }
            if ui.button(t!("specs.title")).clicked() {
                actions.push(Action::ShowSpecs);
            }
        });
        ui.separator();

        ui.horizontal(|ui| {
            ui.strong(t!("sidebar.repos"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .small_button(t!("sidebar.refresh"))
                    .on_hover_text(t!("sidebar.refresh_hint"))
                    .clicked()
                {
                    actions.push(Action::Refresh);
                }
                let pull = ui
                    .small_button(t!("sidebar.pull"))
                    .on_hover_text(t!("sidebar.pull_hint"));
                if pull.clicked() {
                    actions.push(Action::Script("pull"));
                }
            });
        });
        let missing = self
            .states
            .values()
            .filter(|state| matches!(state, RepoState::Missing))
            .count();
        if missing > 0 {
            let text = t!("sidebar.clone_missing", count = missing);
            if ui
                .add_sized([ui.available_width(), 26.0], Button::new(text))
                .clicked()
            {
                actions.push(Action::Script("clone"));
            }
        }
        if let Some(error) = &self.error {
            ui.colored_label(colors().error, error);
        }
        ui.add_space(4.0);

        egui::Panel::bottom("agregar")
            .show_separator_line(false)
            .show(ui, |ui| {
                let add = Button::new(t!("add_repo.title"));
                if ui.add_sized([ui.available_width(), 26.0], add).clicked() {
                    actions.push(Action::PickRepos);
                }
                ui.separator();
                update_notice(ui, &self.updater, actions);
                language_picker(ui, actions);
                ui.add_space(6.0);
            });

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if workspace.repos.is_empty() {
                    ui.weak(t!("sidebar.no_repos"));
                }
                for repo in &workspace.repos {
                    repo_row(ui, workspace, repo, self.states.get(&repo.name), actions);
                }
            });
    }

    fn tabs(&self, ui: &mut Ui, actions: &mut Vec<Action>) {
        egui::ScrollArea::horizontal().show(ui, |ui| {
            ui.horizontal(|ui| {
                for (index, session) in self.sessions.iter().enumerate() {
                    let text = match session.terminal.status() {
                        Status::Running => RichText::new(&session.label),
                        Status::Exited(Some(0)) => {
                            RichText::new(t!("sessions.done", name = session.label)).weak()
                        }
                        Status::Exited(Some(code)) => {
                            RichText::new(t!("sessions.failed", name = session.label, code = code))
                                .color(colors().error)
                        }
                        Status::Exited(None) => {
                            RichText::new(t!("sessions.interrupted", name = session.label))
                                .color(colors().error)
                        }
                    };
                    let mut tab = ui.selectable_label(index == self.active, text);
                    if let Some(title) = session.terminal.title() {
                        tab = tab.on_hover_text(title);
                    }
                    if tab.clicked() {
                        actions.push(Action::Select(index));
                    }
                    let close = ui.add(Button::new("×").small().frame(false));
                    if close.on_hover_text(t!("sessions.close")).clicked() || tab.middle_clicked() {
                        actions.push(Action::Close(Closing::Session(session.id)));
                    }
                    ui.add_space(6.0);
                }
            });
        });
    }

    fn confirm_dialog(&mut self, ctx: &Context) {
        let Some(target) = self.confirm else { return };
        let busy = self
            .sessions
            .iter()
            .filter(|session| session.is_busy())
            .count();
        if target == Closing::Update {
            self.confirm_restart(ctx);
            return;
        }
        let modal = egui::Modal::new(egui::Id::unique("confirmar")).show(ctx, |ui| {
            ui.set_width(340.0);
            ui.heading(t!("confirm.title"));
            ui.add_space(6.0);
            ui.label(match target {
                Closing::Session(_) => t!("confirm.this_session").into_owned(),
                _ => i18n::count("confirm.running", busy),
            });
            ui.weak(t!("confirm.resume"));
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                let cancel = ui.button(t!("confirm.cancel")).clicked();
                let close = ui
                    .button(RichText::new(t!("confirm.close")).color(colors().error))
                    .clicked();
                (cancel, close)
            })
            .inner
        });
        let (cancel, close) = modal.inner;
        if close {
            self.confirm = None;
            self.close(ctx, target);
        } else if cancel || modal.should_close() {
            self.confirm = None;
        }
    }

    fn confirm_restart(&mut self, ctx: &Context) {
        let running = |claude: bool| {
            let open = self.sessions.iter().filter(|s| s.terminal.is_running());
            open.filter(|s| (s.kind == Kind::Claude) == claude).count()
        };
        let (agents, terminals) = (running(true), running(false));
        let agents_text = i18n::count("update.confirm.agents", agents);
        let terminals_text = i18n::count("update.confirm.terminals", terminals);
        let modal = egui::Modal::new(egui::Id::unique("reiniciar")).show(ctx, |ui| {
            ui.set_width(340.0);
            ui.heading(t!("update.confirm.title"));
            ui.add_space(6.0);
            ui.label(match (agents, terminals) {
                (0, _) => t!("update.confirm.cuts", open = terminals_text),
                (_, 0) => t!("update.confirm.cuts", open = agents_text),
                _ => t!(
                    "update.confirm.cuts_both",
                    agents = agents_text,
                    terminals = terminals_text
                ),
            });
            ui.weak(t!("update.confirm.body"));
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                let stay = ui.button(t!("update.confirm.stay")).clicked();
                let restart = RichText::new(t!("update.confirm.restart")).color(colors().error);
                (stay, ui.button(restart).clicked())
            })
            .inner
        });
        let (stay, restart) = modal.inner;
        if restart {
            self.confirm = None;
            self.close(ctx, Closing::Update);
        } else if stay || modal.should_close() {
            self.confirm = None;
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.receive(ctx);
        if self.updater.poll() && !self.has_open_sessions() && !self.has_unsaved() {
            // Nada que cortar: el mismo clic que la pidió la deja abierta.
            self.close(ctx, Closing::Update);
        }

        let mut script_finished = false;
        let mut tool_failed = false;
        let mut refused = None;
        for session in &mut self.sessions {
            let was_running = session.terminal.is_running();
            session.terminal.poll();
            if !was_running || session.terminal.is_running() {
                continue;
            }
            if let Some((prompt, since)) = session.prefilled.take()
                && since.elapsed() < TOO_SOON
                && session.terminal.status() != Status::Exited(Some(0))
            {
                refused = Some((session.id, prompt));
            }
            script_finished |= session.kind == Kind::Script;
            tool_failed |= match session.terminal.status() {
                Status::Exited(Some(127)) => true,
                Status::Exited(code) => session.kind == Kind::Script && code != Some(0),
                Status::Running => false,
            };
        }
        if let Some((id, prompt)) = refused
            && let Some(workspace) = &self.workspace
        {
            // Una versión que no acepta un pedido ya escrito: se abre sin él, y queda copiado.
            let start = start_claude(workspace, None);
            self.close(ctx, Closing::Session(id));
            self.apply(ctx, start);
            ctx.copy_text(prompt);
            self.error = Some(t!("sessions.prompt_copied").into_owned());
        }
        if tool_failed {
            // Quizás desapareció un programa: si es eso, se dice cuál.
            let tools = &self.environment.tools;
            self.checking_tools = Some(welcome::check_tools(ctx, tools));
        }

        if let Some(states) = self
            .refreshing
            .as_ref()
            .and_then(|receiver| receiver.try_recv().ok())
        {
            self.states = states;
            self.refreshing = None;
        }
        if script_finished {
            // Una lectura en curso pudo empezar antes de que terminara el script.
            self.refreshing = None;
        }
        if script_finished || self.refreshed_at.elapsed() >= REFRESH_EVERY {
            self.refresh(ctx);
        }

        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting {
            if !self.leave_view(Some(Closing::App)) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            } else if self.sessions.iter().any(Session::is_busy) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.confirm = Some(Closing::App);
            }
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let mut actions = Vec::new();
        if let Some(welcome) = &mut self.welcome {
            let frame = egui::Frame::central_panel(ui.style()).fill(colors().panel);
            let start = egui::CentralPanel::default()
                .frame(frame.inner_margin(16))
                .show(ui, |ui| {
                    welcome.show(
                        ui,
                        &self.environment.tools,
                        &mut self.connection,
                        &mut self.profile,
                        self.photo.as_ref(),
                        |ui| language_picker(ui, &mut actions),
                    )
                })
                .inner;
            if start {
                self.welcome = None;
            }
            for action in actions {
                self.apply(&ctx, action);
                ctx.request_repaint();
            }
            return;
        }
        let interactive = self.confirm.is_none()
            && self.picker.is_none()
            && self.publish.is_none()
            && self.nested.is_none()
            && self.unsigned.is_none();
        if interactive {
            self.shortcuts(&ctx, &mut actions);
        }

        if self.workspace.is_none() {
            egui::CentralPanel::default().show(ui, |ui| self.home(ui, &mut actions));
        } else {
            ctx.request_repaint_after(REFRESH_EVERY);
            egui::Panel::left("repos")
                .default_size(280.0)
                .min_size(220.0)
                .show(ui, |ui| self.sidebar(ui, &mut actions));
            if !self.sessions.is_empty() {
                egui::Panel::top("sesiones").show(ui, |ui| self.tabs(ui, &mut actions));
            }
            egui::CentralPanel::no_frame().show(ui, |ui| {
                if self.view.is_some() {
                    self.show_view(ui, &mut actions);
                } else if let Some(session) = self.sessions.get_mut(self.active) {
                    let id = egui::Id::unique(("terminal", session.id));
                    session.terminal.show(ui, id, interactive);
                } else {
                    ui.centered_and_justified(|ui| {
                        ui.weak(t!("sessions.none"));
                    });
                }
            });
        }

        if let Some(picker) = &mut self.picker {
            let workspace = self.workspace.as_ref().map(|w| (w.name(), &w.repos[..]));
            let request = picker.show(
                &ctx,
                &self.environment.tools,
                &mut self.connection,
                &mut self.url_form,
                workspace.as_ref().map(|(name, repos)| (&name[..], *repos)),
            );
            match request {
                Some(Request::Close) => self.picker = None,
                Some(Request::AddUrl) => actions.push(Action::AddUrl),
                Some(Request::Add { repos, clone }) => {
                    actions.push(Action::AddRepos { repos, clone });
                }
                None => {}
            }
        }
        if let Some(publish) = &mut self.publish {
            let tools = &self.environment.tools;
            match publish.show(&ctx, tools, &mut self.connection) {
                Some(publish_dialog::Request::Close | publish_dialog::Request::Done) => {
                    self.publish = None;
                    self.reread(&ctx);
                }
                Some(publish_dialog::Request::AskClaude(prompt)) => {
                    self.publish = None;
                    actions.push(Action::AskClaude(prompt));
                }
                None => {}
            }
        }
        self.workspace_dialogs(&ctx, &mut actions);
        self.confirm_dialog(&ctx);
        for action in actions {
            self.apply(&ctx, action);
            ctx.request_repaint();
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, RECENTS_KEY, &self.recents);
        eframe::set_value(storage, REVIEWED_KEY, &self.reviewed);
        if let Some(language) = &self.language {
            eframe::set_value(storage, LANGUAGE_KEY, language);
        }
        self.profile.save(storage);
        profile::save_welcomed(storage, self.welcome.is_none());
    }
}

fn update_notice(ui: &mut Ui, updater: &Updater, actions: &mut Vec<Action>) {
    let press = update_view::notice(ui, updater);
    actions.extend(press.map(Action::Update));
}

fn load_photo(ctx: &Context, profile: &Profile) -> Option<TextureHandle> {
    let photo = image::load_from_memory(profile.photo.as_deref()?).ok()?;
    let photo = photo.to_rgba8();
    let size = [photo.width() as usize, photo.height() as usize];
    let pixels = egui::ColorImage::from_rgba_unmultiplied(size, &photo);
    Some(ctx.load_texture("foto", pixels, egui::TextureOptions::LINEAR))
}

/// Muestra el idioma en uso y, al abrirlo, los que trae la app, cada uno con su propio nombre.
fn language_picker(ui: &mut Ui, actions: &mut Vec<Action>) {
    let current = i18n::current();
    let mut chosen_by_keyboard = false;
    let picker = egui::ComboBox::from_id_salt("idioma")
        .selected_text(i18n::name(&current))
        .show_ui(ui, |ui| {
            for code in i18n::available() {
                if ui
                    .selectable_label(code == current, i18n::name(&code))
                    .clicked()
                {
                    chosen_by_keyboard = !ui.input(|i| i.pointer.any_click());
                    actions.push(Action::SetLanguage(code));
                }
            }
        })
        .response
        .on_hover_text(t!("language.label"));
    if chosen_by_keyboard {
        // La opción desaparece con la lista; sin esto, el foco se iría a la terminal.
        picker.request_focus();
    }
}

fn start_claude(workspace: &Workspace, repo: Option<&Repo>) -> Action {
    start(Kind::Claude, workspace, repo)
}

fn start_shell(workspace: &Workspace, repo: Option<&Repo>) -> Action {
    start(Kind::Shell, workspace, repo)
}

fn start(kind: Kind, workspace: &Workspace, repo: Option<&Repo>) -> Action {
    match repo {
        Some(repo) => Action::Start(kind, repo.name.clone(), workspace.path_of(repo)),
        None => Action::Start(kind, workspace.name(), workspace.root.clone()),
    }
}

fn repo_row(
    ui: &mut Ui,
    workspace: &Workspace,
    repo: &Repo,
    state: Option<&RepoState>,
    actions: &mut Vec<Action>,
) {
    ui.push_id(&repo.name, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(&repo.name).strong())
                .on_hover_text(&repo.url);
            if matches!(state, Some(RepoState::Ready(_) | RepoState::Error(_))) {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button(t!("sidebar.terminal")).clicked() {
                        actions.push(start_shell(workspace, Some(repo)));
                    }
                    if ui.small_button("Claude").clicked() {
                        actions.push(start_claude(workspace, Some(repo)));
                    }
                });
            }
        });
        match state {
            None => {
                ui.weak(t!("repo.reading"));
            }
            Some(RepoState::Missing) => {
                ui.weak(t!("repo.missing"));
            }
            Some(RepoState::Error(err)) => {
                ui.colored_label(colors().error, t!("repo.error"))
                    .on_hover_text(err);
            }
            Some(RepoState::Ready(status)) => {
                ui.horizontal(|ui| {
                    let detached = t!("repo.detached");
                    let branch = status.branch.as_deref().unwrap_or(&detached);
                    ui.add(egui::Label::new(RichText::new(branch).weak()).truncate());
                });
                ui.horizontal(|ui| {
                    if status.changes == 0 {
                        ui.colored_label(colors().ok, t!("repo.clean"));
                    } else {
                        ui.colored_label(
                            colors().warn,
                            i18n::count("repo.changes", status.changes),
                        );
                    }
                    if status.ahead > 0 {
                        ui.label(format!("↑{}", status.ahead))
                            .on_hover_text(t!("repo.ahead_hint"));
                    }
                    if status.behind > 0 {
                        ui.label(format!("↓{}", status.behind))
                            .on_hover_text(t!("repo.behind_hint"));
                    }
                });
            }
        }
        ui.add_space(8.0);
    });
}
