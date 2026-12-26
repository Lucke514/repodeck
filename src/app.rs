//! La ventana: qué hay abierto, qué se ve y qué se hace con lo que pide cada pantalla.

use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::Duration;

use eframe::egui::{
    self, Align, Button, Context, Key, KeyboardShortcut, Layout, Modifiers, RichText,
    TextureHandle, Ui,
};
use rust_i18n::t;

use crate::claude::{self, Options, Place, Start};
use crate::conversations::{Conversation, Conversations, now};
use crate::github::{self, Connection, Failure, in_background};
use crate::i18n;
use crate::panel::{self, Panel};
use crate::profile::{self, Profile};
use crate::publish::{self, Identity, Trouble};
use crate::publish_dialog::{self, Publish, StateRequest};
use crate::repo_picker::{Picker, Request, UrlForm};
use crate::scripts::Reviewed;
use crate::signin::{Outcome, SignIn};
use crate::specs_view::{self, SpecsView};
use crate::style;
use crate::terminal::{Command, Terminal};
use crate::theme::{self, colors};
use crate::tools::{Tool, Tools};
use crate::update::{Channel, Reopen, Updater};
use crate::update_view::{self, Press};
use crate::welcome::{self, Welcome};
use crate::work::closing::{self, Restart};
use crate::work::new_agent::{self, Form};
use crate::work::profile_card::{self, Card};
use crate::work::{
    Action, Closing, Desk, REFRESH_EVERY, Session, View, Work, agent, overview, repo, settings,
    sidebar, tabs,
};
use crate::workspace::{NewRepo, Workspace, check_folders};

const MAX_RECENTS: usize = 8;
const RECENTS_KEY: &str = "recents";
const LANGUAGE_KEY: &str = "language";
const REVIEWED_KEY: &str = "reviewed_scripts";
/// Cada cuánto se mira a los agentes, aunque nada cambie en la pantalla.
const LOOK_EVERY: Duration = Duration::from_secs(1);

/// Con menos espacio que esto, dos agentes no caben uno al lado del otro.
const MIN_FOR_TWO: f32 = 760.0;

/// Lo que se pide desde el inicio.
enum HomeAction {
    Pick { create: bool },
    Open(PathBuf),
    Forget(PathBuf),
}

/// Una ventana encima de la pantalla.
enum Dialog {
    New(Form),
    Settings { id: u64, options: Options },
    Restart { id: u64, over: bool },
    Closing(Closing),
    SignIn(SignIn),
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
    pending: Pending,
}

enum Pending {
    Create,
    AddRepos { repos: Vec<NewRepo>, clone: bool },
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
    committing: Option<Receiver<FirstCommit>>,
    unsigned: Option<Unsigned>,
    nested: Option<Nested>,
    /// La carpeta que se aceptó aunque esté dentro de otro repo.
    accepted: Option<PathBuf>,
    desks: Vec<Desk>,
    /// El workspace a la vista. Ninguno, en el inicio.
    front: Option<usize>,
    /// Lo que se está escribiendo en la pantalla para empezar, por workspace.
    forms: Vec<Form>,
    conversations: Conversations,
    /// Qué scripts revisó la persona en este computador.
    reviewed: Reviewed,
    dialog: Option<Dialog>,
    /// Se ven los agentes de todos los workspaces, en lugar del de `front`.
    all: bool,
    /// El agente que se ve junto al del workspace a la vista.
    aside: Option<u64>,
    /// La tarjeta del perfil, si está abierta.
    card: Option<Card>,
    next_id: u64,
    /// En el inicio. Los de un workspace van en el suyo.
    error: Option<String>,
    quitting: bool,
    recents: Vec<PathBuf>,
    /// El que eligió la persona. Sin elección, la app sigue al sistema.
    language: Option<String>,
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
        style::install(ctx, theme::Theme::default());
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
            committing: None,
            unsigned: None,
            nested: None,
            accepted: None,
            desks: Vec::new(),
            front: None,
            forms: Vec::new(),
            conversations: Conversations::load(storage),
            reviewed: storage
                .and_then(|storage| eframe::get_value(storage, REVIEWED_KEY))
                .unwrap_or_default(),
            dialog: None,
            all: false,
            aside: None,
            card: None,
            next_id: 0,
            error: None,
            quitting: false,
            recents,
            language,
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

    /// Abre un workspace en su pestaña, o va a la que ya tiene.
    fn open(&mut self, ctx: &Context, result: Result<Workspace, String>) {
        let workspace = match result {
            Ok(workspace) => workspace,
            Err(err) => {
                self.error = Some(err);
                return;
            }
        };
        self.error = None;
        self.all = false;
        self.recents.retain(|path| *path != workspace.root);
        self.recents.insert(0, workspace.root.clone());
        self.recents.truncate(MAX_RECENTS);
        let is_open = |desk: &Desk| desk.workspace.root == workspace.root;
        if let Some(index) = self.desks.iter().position(is_open) {
            self.front = Some(index);
            return;
        }
        let desk = Desk::new(ctx, workspace);
        self.forms.push(Form::new(&desk, None));
        self.desks.push(desk);
        self.front = Some(self.desks.len() - 1);
    }

    fn desk(&mut self) -> Option<&mut Desk> {
        self.desks.get_mut(self.front?)
    }

    fn session(&mut self, id: u64) -> Option<&mut Session> {
        self.desks.iter_mut().find_map(|desk| desk.session_mut(id))
    }

    fn claude(&mut self, id: u64) -> Option<&mut claude::Session> {
        self.session(id)?.claude_mut()
    }

    /// Suma una sesión al workspace a la vista, y la muestra.
    fn add(&mut self, work: Work, repo: Option<String>) {
        let id = self.next_id;
        let Some(desk) = self.desk() else { return };
        desk.sessions.push(Session::new(id, work, repo));
        desk.view = View::Session(id);
        desk.error = None;
        self.all = false;
        self.next_id += 1;
    }

    /// Un error donde la persona está mirando.
    fn say(&mut self, error: String) {
        match self.desk() {
            Some(desk) => desk.error = Some(error),
            None => self.error = Some(error),
        }
    }

    fn start_claude(&mut self, ctx: &Context, place: Place, options: Options, start: Start) {
        // Una conversación abierta dos veces se pisaría a sí misma.
        if let Start::Resume { id, .. } = &start
            && let Some(open) = self.open_conversation(id)
        {
            self.select(open);
            return;
        }
        let repo = self.desk().and_then(|desk| desk.repo_at(&place.cwd));
        let tools = &self.environment.tools;
        match claude::Session::open(ctx, tools, place, options, start) {
            Ok(session) => self.add(Work::Claude(Box::new(session)), repo),
            Err(err) => self.say(err),
        }
    }

    fn open_conversation(&self, id: &str) -> Option<u64> {
        let mut sessions = self.desks.iter().flat_map(|desk| &desk.sessions);
        let open = |session: &&Session| {
            let claude = session.claude();
            claude.is_some_and(|claude| claude.id() == id && claude.terminal.is_running())
        };
        sessions.find(open).map(|session| session.id)
    }

    /// Un programa en la terminal, que no es Claude.
    fn run(&mut self, ctx: &Context, command: Command, cwd: PathBuf, label: Option<String>) {
        match Terminal::spawn(ctx, command, &cwd) {
            Ok(terminal) => {
                let repo = self.desk().and_then(|desk| desk.repo_at(&cwd));
                let work = match label {
                    Some(name) => Work::Script(name, terminal),
                    None => Work::Shell(terminal),
                };
                self.add(work, repo);
            }
            Err(err) => self.say(t!("error.terminal", err = err).into_owned()),
        }
    }

    /// Los dos agentes a la vista, si se están viendo dos.
    fn pair(&self) -> Option<(u64, u64)> {
        let shown = self.desks.get(self.front?)?.shown()?.id;
        let aside = self.aside?;
        let exists = self.desks.iter().any(|desk| desk.session(aside).is_some());
        (exists && shown != aside && !self.all).then_some((shown, aside))
    }

    /// Las sesiones que la persona está mirando.
    fn visible(&self) -> Vec<u64> {
        if self.all {
            return Vec::new();
        }
        if let Some((left, right)) = self.pair() {
            return vec![left, right];
        }
        let desk = self.front.and_then(|front| self.desks.get(front));
        let shown = desk.and_then(Desk::shown);
        shown.map(|session| session.id).into_iter().collect()
    }

    /// Saca una de la vista doble, y queda la otra.
    fn unpair(&mut self, id: u64) {
        if let Some((left, right)) = self.pair() {
            self.aside = None;
            if id == left {
                self.select(right);
            }
        }
    }

    fn select(&mut self, id: u64) {
        if self.aside == Some(id) {
            // Ya estaba a un lado: cambian de lugar.
            self.aside = self.pair().map(|(left, _)| left);
        }
        let found = self
            .desks
            .iter()
            .position(|desk| desk.session(id).is_some());
        if let Some(index) = found {
            self.front = Some(index);
            self.all = false;
            self.desks[index].view = View::Session(id);
        }
    }

    fn pick_folder(&mut self, ctx: &Context, create: bool) {
        let title = if create {
            t!("home.create_title")
        } else {
            t!("home.open")
        };
        let picked = (self.environment.pick_folder)(&title, create);
        if let Some(path) = picked {
            if create {
                self.create(ctx, path);
            } else {
                self.open(ctx, Workspace::open(&path));
            }
        }
    }

    fn create(&mut self, ctx: &Context, path: PathBuf) {
        if self.is_nested(&path, || Pending::Create) {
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

    fn has_unsaved(&self) -> bool {
        let is_unsaved =
            |desk: &Desk| matches!(&desk.view, View::Panel(panel) if panel.is_unsaved());
        self.desks.iter().any(is_unsaved)
    }

    /// Con cambios sin guardar en un panel, se pregunta antes de hacer algo que lo cierre.
    fn may_leave(&mut self, action: Action) -> Option<Action> {
        let index = match &action {
            Action::Close(target @ (Closing::App | Closing::Update)) => {
                let unsaved = |desk: &mut Desk| desk.leave(Action::Close(*target)).is_none();
                let index = self.desks.iter_mut().position(unsaved);
                self.front = index.or(self.front);
                return index.is_none().then_some(action);
            }
            Action::Close(Closing::Workspace(index)) => Some(*index),
            Action::Select(id) => self
                .desks
                .iter()
                .position(|desk| desk.session(*id).is_some()),
            Action::StartClaude { .. }
            | Action::StartShell(_)
            | Action::Script(_)
            | Action::Run { .. }
            | Action::ShowRepo(_)
            | Action::Configure(_)
            | Action::ShowSpecs => self.front,
            _ => return Some(action),
        };
        let Some(desk) = index.and_then(|index| self.desks.get_mut(index)) else {
            return Some(action);
        };
        let action = desk.leave(action);
        if action.is_none() {
            self.front = index;
        }
        action
    }

    fn apply(&mut self, ctx: &Context, action: Action) {
        let Some(action) = self.may_leave(action) else {
            return;
        };
        match action {
            Action::Home => {
                self.front = None;
                self.all = false;
            }
            Action::Show(index) if index < self.desks.len() => {
                self.front = Some(index);
                self.all = false;
            }
            Action::Show(_) => {}
            Action::Close(target) => {
                if closing::interrupted(&self.desks, target).is_empty() {
                    self.close(ctx, target);
                } else {
                    self.dialog = Some(Dialog::Closing(target));
                }
            }
            Action::ShowAll => self.all = true,
            Action::Select(id) => self.select(id),
            Action::Pair(id) => self.aside = Some(id),
            Action::Unpair(id) => self.unpair(id),
            Action::EnterSidebar => {
                if let Some(desk) = self.desk() {
                    desk.enter_sidebar = true;
                }
            }
            Action::AskNew(repo) => {
                // Desde la vista de todos puede no haber uno a la vista.
                self.front = self.front.or((!self.desks.is_empty()).then_some(0));
                if let Some(desk) = self.desk() {
                    self.dialog = Some(Dialog::New(Form::new(desk, repo)));
                }
            }
            Action::StartClaude {
                place,
                options,
                start,
            } => self.start_claude(ctx, place, options, start),
            Action::StartShell(cwd) => self.run(ctx, Command::shell(), cwd, None),
            Action::Script(name) => self.run_script(ctx, name),
            Action::Run { label, argv } => {
                let Some(root) = self.desk().map(|desk| desk.workspace.root.clone()) else {
                    return;
                };
                let argv: Vec<_> = argv.iter().map(String::as_str).collect();
                let command = self.environment.tools.command(&argv);
                self.run(ctx, command, root, Some(label));
            }
            Action::Configure(section) => {
                if let Some(desk) = self.desk() {
                    let panel = Panel::open(&desk.workspace.root, section);
                    desk.view = View::Panel(Box::new(panel));
                }
            }
            Action::ShowSpecs => {
                if let Some(desk) = self.desk() {
                    let specs = SpecsView::open(&desk.workspace.root);
                    desk.view = View::Specs(Box::new(specs));
                }
            }
            Action::EditFile(path) => {
                if let Err(err) = (self.environment.open_file)(&path) {
                    let text = t!("error.open", path = path.display(), err = err);
                    self.say(text.into_owned());
                }
            }
            Action::ShowRepo(name) => {
                if let Some(desk) = self.desk() {
                    desk.view = View::Repo(name);
                }
            }
            Action::AskSettings(id) => {
                if let Some(claude) = self.claude(id) {
                    let options = claude.pending().cloned().unwrap_or(claude.current());
                    self.dialog = Some(Dialog::Settings { id, options });
                }
            }
            Action::Change(id, options) => {
                if let Some(claude) = self.claude(id)
                    && claude.current() != options
                {
                    claude.change(options);
                }
            }
            Action::CancelChange(id) => {
                self.claude(id).map(claude::Session::cancel_change);
            }
            Action::AskRestart(id) => self.dialog = Some(Dialog::Restart { id, over: false }),
            Action::Resume(id) => {
                self.claude(id).map(claude::Session::resume);
            }
            Action::StartOver(id) => {
                self.claude(id).map(claude::Session::start_over);
            }
            Action::Stop(id) => {
                self.claude(id).map(claude::Session::stop);
            }
            Action::ForgetConversation(id) => self.conversations.forget(&id),
            Action::PickRepos => {
                let root = self.desk().map(|desk| desk.workspace.root.clone());
                if self.connection.account().is_none() {
                    self.connection.check(ctx, &self.environment.tools);
                }
                self.picker = Some(Picker::open(ctx, &self.environment.tools, root));
            }
            Action::Refresh => {
                if let Some(desk) = self.desk() {
                    desk.error = None;
                    desk.reread(ctx);
                }
            }
            Action::Workspace(request) => self.change_workspace(ctx, request),
            Action::Update(Press::Search) => self.updater.search(),
            Action::Update(Press::Install) => self.updater.install(),
            Action::Update(Press::Restart) => self.apply(ctx, Action::Close(Closing::Update)),
            Action::SetLanguage(code) => {
                i18n::set(&code);
                self.language = Some(code);
            }
        }
    }

    fn run_script(&mut self, ctx: &Context, name: &'static str) {
        let Some(desk) = self.desk() else { return };
        let root = desk.workspace.root.clone();
        let Some(script) = desk.workspace.script() else {
            self.say(t!("error.no_script").into_owned());
            return;
        };
        let argv = ["/bin/sh", &script.to_string_lossy(), name];
        let command = self.environment.tools.command(&argv);
        self.run(ctx, command, root, Some(format!("repos.sh {name}")));
    }

    fn close(&mut self, ctx: &Context, target: Closing) {
        match target {
            Closing::Session(id) => {
                self.unpair(id);
                for desk in &mut self.desks {
                    desk.close(id);
                }
            }
            Closing::Workspace(index) if index < self.desks.len() => {
                self.desks.remove(index);
                self.forms.remove(index);
                self.picker = None;
                self.publish = None;
                self.front = match self.front {
                    Some(front) if front > index => Some(front - 1),
                    // Queda a la vista la que ocupó su lugar o, si era la última, la anterior.
                    Some(front) if front == index => {
                        self.desks.len().checked_sub(1).map(|last| last.min(index))
                    }
                    front => front,
                };
            }
            Closing::Workspace(_) => {}
            Closing::App | Closing::Update => {
                if target == Closing::Update {
                    let root = self.desk().map(|desk| desk.workspace.root.clone());
                    self.reopen.request(root);
                }
                self.quitting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn add_url(&mut self, ctx: &Context) {
        let (Some(index), Some(picker)) = (self.front, &mut self.picker) else {
            return;
        };
        let desk = &mut self.desks[index];
        match desk
            .workspace
            .add_repo(&self.url_form.url, &self.url_form.folder)
        {
            Ok(()) => {
                self.url_form = UrlForm::default();
                self.picker = None;
                desk.error = None;
                desk.reread(ctx);
            }
            Err(err) => picker.error = Some(err),
        }
    }

    /// Agrega los repos marcados al workspace abierto o, si no hay uno, a uno que crea.
    fn add_repos(&mut self, ctx: &Context, repos: &[NewRepo], clone: bool) {
        let Some(picker) = &mut self.picker else {
            return;
        };
        // Pase lo que pase, si la ventana sigue abierta es para corregir algo.
        picker.back_to_choosing();
        let mut target = match (&picker.workspace, self.front) {
            (Some(_), Some(index)) => Some(self.desks[index].workspace.clone()),
            _ => None,
        };
        let created = target.is_none();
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
            let pending = || Pending::AddRepos {
                repos: repos.to_vec(),
                clone,
            };
            if self.is_nested(&place, pending) {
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
    fn is_nested(&mut self, place: &Path, pending: impl FnOnce() -> Pending) -> bool {
        if self.accepted.take().as_deref() == Some(place) || place.join(".git").exists() {
            return false;
        }
        let Some(outer) = publish::outer_repo(place) else {
            return false;
        };
        self.nested = Some(Nested {
            place: place.to_owned(),
            outer,
            pending: pending(),
        });
        true
    }

    /// Lo que esperaba a que la persona aceptara la carpeta.
    fn go_on(&mut self, ctx: &Context, place: PathBuf, pending: Pending) {
        match pending {
            Pending::Create => self.create(ctx, place),
            Pending::AddRepos { repos, clone } => self.add_repos(ctx, &repos, clone),
        }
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
        if matches!(request, StateRequest::Publish)
            && let Some(desk) = self.desk()
        {
            if let View::Panel(panel) = &mut desk.view
                && !panel.ask_to_close()
            {
                return;
            }
            if matches!(desk.view, View::Panel(_) | View::Specs(_)) {
                desk.show_last();
            }
        }
        let Some(desk) = self.front.and_then(|front| self.desks.get_mut(front)) else {
            return;
        };
        let (root, name) = (&desk.workspace.root, desk.workspace.name());
        let tools = &self.environment.tools;
        match request {
            StateRequest::StartGit => {
                if let Err(err) = publish::init(root) {
                    desk.error = Some(err);
                }
                desk.reread(ctx);
            }
            StateRequest::Publish => {
                self.publish = Some(Publish::open(
                    ctx,
                    tools,
                    root,
                    &name,
                    &desk.workspace.repos,
                ));
            }
            StateRequest::Retry => {
                self.publish = Some(Publish::retry(ctx, tools, root, &name));
            }
        }
    }

    /// El aviso de la carpeta dentro de otro repo, y la firma que falta.
    fn workspace_dialogs(&mut self, ctx: &Context) {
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
                    self.accepted = Some(nested.place.clone());
                    self.go_on(ctx, nested.place, nested.pending);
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
                    Err(err) => self.say(err),
                }
            }
        }
    }

    fn show_added(&mut self, ctx: &Context, workspace: Workspace, created: bool) {
        if created {
            self.open(ctx, Ok(workspace));
        } else if let Some(desk) = self.desk() {
            desk.workspace = workspace;
            desk.error = None;
            desk.reread(ctx);
        }
    }

    /// Lo que llegó de GitHub y de las revisiones que corren en otros hilos.
    fn receive(&mut self, ctx: &Context) {
        for desk in &mut self.desks {
            desk.published.poll(ctx, &self.environment.tools);
        }
        if let Some(answer) = self.committing.as_ref().and_then(|r| r.try_recv().ok()) {
            self.committing = None;
            let (root, created, result) = answer;
            let mut desks = self.desks.iter_mut();
            if let Some(desk) = desks.find(|desk| desk.workspace.root == root) {
                desk.published.refresh(ctx, &root);
            }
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
                    self.say(t!("publish.commit_failed", err = err).into_owned());
                }
            }
        }
        let tools = &self.environment.tools;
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
                self.say(error);
            }
        }
    }

    /// Recuerda las conversaciones que ya tienen algo, para poder retomarlas.
    fn note_conversations(&mut self) {
        for desk in &mut self.desks {
            let (root, states) = (&desk.workspace.root, &desk.states);
            for session in &mut desk.sessions {
                let Some(claude) = session.claude() else {
                    continue;
                };
                let seen = (claude.id().to_owned(), claude.title().to_owned());
                if !claude.has_talked()
                    || seen.1.is_empty()
                    || session.noted.as_ref() == Some(&seen)
                {
                    continue;
                }
                let branch = session
                    .repo
                    .as_ref()
                    .and_then(|repo| match states.get(repo) {
                        Some(crate::git::RepoState::Ready(status)) => status.branch.clone(),
                        _ => None,
                    });
                self.conversations.note(Conversation {
                    id: seen.0.clone(),
                    title: seen.1.clone(),
                    workspace: root.clone(),
                    folder: claude.place().cwd.clone(),
                    branch,
                    date: now(),
                });
                session.noted = Some(seen);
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
            |mods, key| ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(mods, key)));

        // El siguiente workspace o el anterior. Con mayúsculas primero, porque es más específico.
        let count = self.desks.len();
        if count > 0 {
            let front = self.front;
            if pressed(Modifiers::CTRL | Modifiers::SHIFT, Key::Tab) {
                let before = front.map_or(count - 1, |front| (front + count - 1) % count);
                actions.push(Action::Show(before));
            } else if pressed(Modifiers::CTRL, Key::Tab) {
                actions.push(Action::Show(front.map_or(0, |front| (front + 1) % count)));
            }
        }
        let Some(desk) = self.front.and_then(|front| self.desks.get(front)) else {
            return;
        };
        if pressed(mods, Key::B) {
            actions.push(Action::EnterSidebar);
        }
        if pressed(mods, Key::T) {
            actions.push(Action::AskNew(None));
        }
        let focused = ctx.memory(|memory| memory.focused());
        let visible = self.visible();
        // De dos a la vista, el que tiene el teclado.
        let current = visible
            .iter()
            .find(|id| focused == Some(agent::keyboard(**id)))
            .or(visible.first());
        if let Some(id) = current
            && pressed(mods, Key::W)
        {
            actions.push(Action::Close(Closing::Session(*id)));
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
        for (session, key) in desk.sessions.iter().zip(digits) {
            if pressed(mods, key) {
                actions.push(Action::Select(session.id));
            }
        }
    }

    fn show_home(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let mut asked = None;
        egui::CentralPanel::default().show(ui, |ui| self.home(ui, actions, &mut asked));
        let ctx = ui.ctx().clone();
        match asked {
            Some(HomeAction::Pick { create }) => self.pick_folder(&ctx, create),
            Some(HomeAction::Open(path)) => self.open(&ctx, Workspace::open(&path)),
            Some(HomeAction::Forget(path)) => self.recents.retain(|recent| *recent != path),
            None => {}
        }
    }

    fn home(&self, ui: &mut Ui, actions: &mut Vec<Action>, asked: &mut Option<HomeAction>) {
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
                *asked = Some(HomeAction::Pick { create: false });
            }
            if ui
                .add_sized([240.0, 32.0], Button::new(t!("home.create")))
                .clicked()
            {
                *asked = Some(HomeAction::Pick { create: true });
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
                        *asked = Some(HomeAction::Open(path.clone()));
                    }
                    link.context_menu(|ui| {
                        if ui.button(t!("home.forget")).clicked() {
                            *asked = Some(HomeAction::Forget(path.clone()));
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

    /// Dos agentes, uno al lado del otro.
    fn show_pair(
        &mut self,
        ui: &mut Ui,
        pair: (u64, u64),
        interactive: bool,
        actions: &mut Vec<Action>,
    ) {
        let rect = ui.available_rect_before_wrap();
        let (left, right) = rect.split_left_right_at_fraction(0.5);
        let look = agent::Look {
            interactive,
            is_half: true,
            others: &[],
        };
        for (id, half) in [(pair.0, left), (pair.1, right)] {
            let mut desks = self.desks.iter_mut();
            if let Some(desk) = desks.find(|desk| desk.session(id).is_some()) {
                let half = egui::UiBuilder::new().id_salt(id).max_rect(half);
                ui.scope_builder(half, |ui| agent::show(ui, desk, id, &look, actions));
            }
        }
        let line = egui::Stroke::new(1.0, colors().line);
        ui.painter().vline(rect.center().x, rect.y_range(), line);
    }

    /// Los demás agentes, para ver uno a la vez que `id`.
    fn others(&self, id: u64) -> Vec<agent::Other> {
        let sessions = self
            .desks
            .iter()
            .flat_map(|desk| desk.sessions.iter().map(move |session| (desk, session)));
        sessions
            .filter(|(_, session)| session.id != id && session.claude().is_some())
            .map(|(desk, session)| agent::Other {
                id: session.id,
                title: session.title(),
                place: format!("{}, {}", desk.workspace.name(), session.place()),
            })
            .collect()
    }

    /// El pie de la barra lateral: quién usa la app y en qué idioma.
    fn footer(
        ui: &mut Ui,
        profile: &Profile,
        photo: Option<&TextureHandle>,
        card: Option<&mut Card>,
        actions: &mut Vec<Action>,
    ) -> Option<profile_card::Request> {
        style::trailing(ui, |ui| {
            language_picker(ui, actions);
            let width = ui.available_width();
            profile_card::show(ui, width, profile, photo, card)
        })
    }

    /// La pantalla de un workspace: su barra lateral y lo que se eligió ver.
    fn show_desk(
        &mut self,
        ui: &mut Ui,
        index: usize,
        interactive: bool,
        actions: &mut Vec<Action>,
    ) {
        let desk = &mut self.desks[index];
        let updater = &self.updater;
        let mut asked = None;
        egui::Panel::left("repos")
            .default_size(272.0)
            .min_size(220.0)
            .show(ui, |ui| {
                let mut footer = |ui: &mut Ui, actions: &mut Vec<Action>| {
                    update_notice(ui, updater, actions);
                    let (photo, card) = (self.photo.as_ref(), self.card.as_mut());
                    asked = Self::footer(ui, &self.profile, photo, card, actions);
                };
                sidebar::show(ui, desk, &mut footer, actions);
            });
        match asked {
            Some(profile_card::Request::Open) => {
                self.card = Some(Card::open(ui.ctx(), &self.environment.tools));
            }
            Some(profile_card::Request::Close) => self.card = None,
            Some(profile_card::Request::Connect) => {
                self.card = None;
                let signin = SignIn::start(ui.ctx(), &self.environment.tools);
                self.dialog = Some(Dialog::SignIn(signin));
            }
            None => {}
        }
        let frame = egui::Frame::new().fill(colors().panel);
        let content = egui::CentralPanel::default().frame(frame);
        let fits_two = ui.available_width() >= MIN_FOR_TWO;
        if let Some(pair) = self.pair() {
            if fits_two {
                content.show(ui, |ui| self.show_pair(ui, pair, interactive, actions));
                return;
            }
            // Al achicarse la ventana queda el que tiene el teclado.
            let right = agent::keyboard(pair.1);
            let has_right = ui.memory(|memory| memory.has_focus(right));
            self.unpair(if has_right { pair.0 } else { pair.1 });
        }
        let index = self.front.unwrap_or(index);
        let shown = self.desks[index].shown().map(|session| session.id);
        let others = shown.filter(|_| fits_two).map(|id| self.others(id));
        let others = others.unwrap_or_default();
        let desk = &mut self.desks[index];
        content.show(ui, |ui| match &mut desk.view {
            _ if desk.is_gone => agent::gone(ui, desk),
            View::Session(id) => {
                let id = *id;
                let look = agent::Look {
                    interactive,
                    is_half: false,
                    others: &others,
                };
                agent::show(ui, desk, id, &look, actions);
            }
            View::Repo(name) => {
                let name = name.clone();
                repo::show(ui, desk, &name, actions);
            }
            View::Start => {
                let form = &mut self.forms[index];
                let last = self.conversations.of_workspace(&desk.workspace.root);
                new_agent::start_view(ui, form, desk, last, actions);
            }
            View::Panel(_) => {
                show_panel(ui, desk, &mut self.environment, &mut self.reviewed, actions);
            }
            View::Specs(specs) => match specs.show(ui) {
                Some(specs_view::Request::Close) => desk.show_last(),
                Some(specs_view::Request::Claude(prompt)) => actions.push(ask(desk, prompt)),
                Some(specs_view::Request::Edit(path)) => actions.push(Action::EditFile(path)),
                Some(specs_view::Request::Sdd) => {
                    actions.push(Action::Configure(panel::Section::Sdd));
                }
                None => {}
            },
        });
    }

    fn show_dialog(&mut self, ctx: &Context, actions: &mut Vec<Action>) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let keep = match &mut dialog {
            Dialog::New(form) => {
                let desk = self.front.and_then(|front| self.desks.get(front));
                desk.is_some_and(|desk| !new_agent::dialog(ctx, form, desk, actions))
            }
            Dialog::Settings { id, options } => {
                let id = *id;
                let Some(session) = self.session(id) else {
                    return;
                };
                match settings::dialog(ctx, options, session.is_busy()) {
                    Some(settings::Answer::Apply) => {
                        actions.push(Action::Change(id, options.clone()));
                        false
                    }
                    Some(settings::Answer::Cancel) => false,
                    Some(settings::Answer::Workspace) => {
                        let mut desks = self.desks.iter();
                        self.front = desks.position(|desk| desk.session(id).is_some());
                        actions.push(Action::Configure(panel::Section::Permissions));
                        false
                    }
                    None => true,
                }
            }
            Dialog::Restart { id, over } => {
                let id = *id;
                let Some(session) = self.session(id) else {
                    return;
                };
                match closing::restart(ctx, session, over) {
                    Some(Restart::Resume) => actions.push(Action::Resume(id)),
                    Some(Restart::StartOver) => actions.push(Action::StartOver(id)),
                    Some(Restart::Cancel) => {}
                    None => {
                        self.dialog = Some(dialog);
                        return;
                    }
                }
                false
            }
            Dialog::SignIn(signin) => {
                let tools = &self.environment.tools;
                let modal = style::modal(ctx, "conectar", 520.0, |ui| signin.show(ui, tools));
                if modal.inner == Outcome::Done {
                    self.connection.check(ctx, tools);
                    self.card = Some(Card::open(ctx, tools));
                }
                modal.inner == Outcome::Pending
            }
            Dialog::Closing(target) => {
                let target = *target;
                let busy = closing::interrupted(&self.desks, target);
                let name = match target {
                    Closing::Workspace(index) => {
                        self.desks.get(index).map(|desk| desk.workspace.name())
                    }
                    _ => None,
                };
                // Si mientras tanto terminaron, ya no hay nada que preguntar.
                let answer = if busy.is_empty() {
                    Some(closing::Answer::Close)
                } else if target == Closing::Update {
                    closing::update(ctx, &busy)
                } else {
                    closing::dialog(ctx, &busy, name.as_deref())
                };
                if answer == Some(closing::Answer::Close) {
                    self.close(ctx, target);
                }
                answer.is_none()
            }
        };
        if keep {
            self.dialog = Some(dialog);
        }
    }

    fn show_publish(&mut self, ctx: &Context, actions: &mut Vec<Action>) {
        let Some(publish) = &mut self.publish else {
            return;
        };
        let request = publish.show(ctx, &self.environment.tools, &mut self.connection);
        if request.is_some() {
            self.publish = None;
        }
        let Some(desk) = self.desk() else { return };
        match request {
            Some(publish_dialog::Request::Close | publish_dialog::Request::Done) => {
                desk.reread(ctx);
            }
            Some(publish_dialog::Request::AskClaude(prompt)) => actions.push(ask(desk, prompt)),
            None => {}
        }
    }

    fn show_picker(&mut self, ctx: &Context) {
        let Some(picker) = &mut self.picker else {
            return;
        };
        let desk = self.front.and_then(|front| self.desks.get(front));
        let name = desk.map(|desk| desk.workspace.name());
        let repos = desk.map(|desk| &desk.workspace.repos[..]);
        let request = picker.show(
            ctx,
            &self.environment.tools,
            &mut self.connection,
            &mut self.url_form,
            name.as_deref().zip(repos),
        );
        match request {
            Some(Request::Close) => self.picker = None,
            Some(Request::AddUrl) => self.add_url(ctx),
            Some(Request::Add { repos, clone }) => self.add_repos(ctx, &repos, clone),
            None => {}
        }
    }

    fn show_welcome(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let Some(welcome) = &mut self.welcome else {
            return;
        };
        let start = egui::CentralPanel::default()
            .show(ui, |ui| {
                welcome.show(
                    ui,
                    &self.environment.tools,
                    &mut self.connection,
                    &mut self.profile,
                    self.photo.as_ref(),
                    |ui| language_picker(ui, actions),
                )
            })
            .inner;
        if start {
            self.welcome = None;
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.receive(ctx);
        let is_free = self.dialog.is_none()
            && !self.has_unsaved()
            && closing::interrupted(&self.desks, Closing::Update).is_empty();
        if self.updater.poll() && is_free {
            // Nada que cortar: el mismo clic que la pidió la deja abierta.
            self.apply(ctx, Action::Close(Closing::Update));
        }
        let visible = self.visible();
        let mut tool_failed = false;
        for desk in &mut self.desks {
            tool_failed |= desk.poll(ctx, &visible);
        }
        if tool_failed {
            // Quizás desapareció un programa: si es eso, se dice cuál.
            let tools = &self.environment.tools;
            self.checking_tools = Some(welcome::check_tools(ctx, tools));
        }
        for desk in &mut self.desks {
            let mut claudes = desk.sessions.iter_mut().filter_map(Session::claude_mut);
            if let Some(prompt) = claudes.find_map(claude::Session::take_refused_draft) {
                ctx.copy_text(prompt);
                desk.error = Some(t!("agent.prompt_copied").into_owned());
            }
        }
        self.note_conversations();
        let mut sessions = self.desks.iter().flat_map(|desk| &desk.sessions);
        if sessions.any(|session| session.claude().is_some()) {
            ctx.request_repaint_after(LOOK_EVERY);
        } else if !self.desks.is_empty() {
            ctx.request_repaint_after(REFRESH_EVERY);
        }

        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting {
            let close = Action::Close(Closing::App);
            let may_leave = self.may_leave(close).is_some();
            let busy = !closing::interrupted(&self.desks, Closing::App).is_empty();
            if !may_leave || busy {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
            if may_leave && busy {
                self.dialog = Some(Dialog::Closing(Closing::App));
            }
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let mut actions = Vec::new();
        if self.welcome.is_some() {
            self.show_welcome(ui, &mut actions);
        } else {
            let interactive = self.dialog.is_none()
                && self.picker.is_none()
                && self.publish.is_none()
                && self.nested.is_none()
                && self.unsigned.is_none();
            if interactive {
                self.shortcuts(&ctx, &mut actions);
            }
            if !self.desks.is_empty() {
                let frame = egui::Frame::new().fill(colors().panel);
                egui::Panel::top("workspaces").frame(frame).show(ui, |ui| {
                    let front = self.front.filter(|_| !self.all);
                    tabs::show(ui, &self.desks, front, self.all, &mut actions);
                });
            }
            match self.front {
                _ if self.all && !self.desks.is_empty() => {
                    let frame = egui::Frame::new().fill(colors().panel);
                    let content = egui::CentralPanel::default().frame(frame);
                    content.show(ui, |ui| overview::show(ui, &self.desks, &mut actions));
                }
                Some(index) => self.show_desk(ui, index, interactive, &mut actions),
                None => self.show_home(ui, &mut actions),
            }
            self.show_picker(&ctx);
            self.show_publish(&ctx, &mut actions);
            self.workspace_dialogs(&ctx);
            self.show_dialog(&ctx, &mut actions);
        }
        for action in actions {
            self.apply(&ctx, action);
            ctx.request_repaint();
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, RECENTS_KEY, &self.recents);
        if let Some(language) = &self.language {
            eframe::set_value(storage, LANGUAGE_KEY, language);
        }
        self.profile.save(storage);
        self.conversations.save(storage);
        eframe::set_value(storage, REVIEWED_KEY, &self.reviewed);
        profile::save_welcomed(storage, self.welcome.is_none());
    }
}

/// Claude en la raíz del workspace, con este pedido escrito y sin enviar.
fn ask(desk: &Desk, prompt: String) -> Action {
    Action::StartClaude {
        place: desk.place(None),
        options: Options::default(),
        start: Start::Draft(prompt),
    }
}

fn show_panel(
    ui: &mut Ui,
    desk: &mut Desk,
    environment: &mut Environment,
    reviewed: &mut Reviewed,
    actions: &mut Vec<Action>,
) {
    let repos = desk.workspace.repos.iter();
    let repos: Vec<_> = repos.map(|repo| repo.name.clone()).collect();
    let View::Panel(panel) = &mut desk.view else {
        return;
    };
    let mut host = panel::Host {
        tools: &environment.tools,
        repos: &repos,
        reviewed,
    };
    let request = panel.show(ui, &mut host);
    if request.is_none() && !panel.is_leaving() {
        desk.after_panel = None;
    }
    match request {
        Some(panel::Request::Close) => {
            desk.show_last();
            actions.extend(desk.after_panel.take());
        }
        Some(panel::Request::PickFolder(title)) => {
            panel.picked((environment.pick_folder)(&title, false));
        }
        Some(panel::Request::PickFile(title, kinds)) => {
            panel.picked((environment.pick_file)(&title, kinds));
        }
        Some(panel::Request::Claude(prompt)) => {
            // La conversación termina aquí: sigue en la sesión nueva.
            desk.show_last();
            actions.push(ask(desk, prompt));
        }
        Some(panel::Request::Run { label, argv }) => actions.push(Action::Run { label, argv }),
        None => {}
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
