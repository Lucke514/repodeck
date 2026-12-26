//! La pantalla de trabajo: los workspaces abiertos, sus agentes y sus repos.

pub mod agent;
pub mod closing;
pub mod new_agent;
pub mod overview;
pub mod profile_card;
pub mod repo;
pub mod settings;
pub mod sidebar;
pub mod tabs;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use eframe::egui::Context;
use rust_i18n::t;

use crate::core::git::{self, RepoState};
use crate::core::workspace::{Repo, Workspace};
use crate::features::panel::{Panel, Section};
use crate::features::publish::dialog::{StateRequest, WorkspaceState};
use crate::features::specs::SpecsView;
use crate::services::claude::{self, Activity, Options, Place, Start};
use crate::services::terminal::{Need, Status, Terminal};
use crate::ui::icons::Icon;
use crate::ui::update_view::Press;

pub const REFRESH_EVERY: Duration = Duration::from_secs(15);

/// Lo que pide la pantalla; se aplica después de dibujar.
pub enum Action {
    /// Al inicio, para abrir otro workspace.
    Home,
    /// Al workspace número tanto.
    Show(usize),
    Close(Closing),
    /// Los agentes de todos los workspaces.
    ShowAll,
    Select(u64),
    /// Ver este agente junto al que está a la vista.
    Pair(u64),
    /// Sacar este de la vista doble. Sigue trabajando.
    Unpair(u64),
    /// Llevar el teclado a la barra lateral.
    EnterSidebar,
    /// La pantalla para empezar un agente, con el repo ya elegido.
    AskNew(Option<String>),
    StartClaude {
        place: Place,
        options: Options,
        start: Start,
    },
    StartShell(PathBuf),
    /// Un comando del script del workspace.
    Script(&'static str),
    /// Otro programa del workspace, con su nombre y sus argumentos.
    Run {
        label: String,
        argv: Vec<String>,
    },
    ShowRepo(String),
    Configure(Section),
    ShowSpecs,
    EditFile(PathBuf),
    AskSettings(u64),
    Change(u64, Options),
    CancelChange(u64),
    AskRestart(u64),
    Resume(u64),
    StartOver(u64),
    Stop(u64),
    ForgetConversation(String),
    PickRepos,
    Refresh,
    /// Iniciar Git o publicar el workspace.
    Workspace(StateRequest),
    Update(Press),
}

/// Cierres que pueden interrumpir a alguien.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closing {
    Session(u64),
    /// El workspace número tanto.
    Workspace(usize),
    App,
    /// Cerrar y abrir la versión que se acaba de instalar.
    Update,
    /// Cerrar todo para borrar los datos de la persona.
    Erase,
}

/// Lo que se ve a la derecha de la barra lateral.
pub enum View {
    /// Empezar un agente o retomar una conversación.
    Start,
    Session(u64),
    Repo(String),
    Panel(Box<Panel>),
    Specs(Box<SpecsView>),
}

impl View {
    pub fn is_session(&self, id: u64) -> bool {
        matches!(self, Self::Session(shown) if *shown == id)
    }

    pub fn is_repo(&self, name: &str) -> bool {
        matches!(self, Self::Repo(shown) if shown == name)
    }
}

pub enum Work {
    Claude(Box<claude::Session>),
    Shell(Terminal),
    /// Un comando con su nombre; al terminar pudo cambiar el estado de los repos.
    Script(String, Terminal),
}

/// Algo que corre en un workspace.
pub struct Session {
    pub id: u64,
    pub work: Work,
    /// El repo donde trabaja. Sin uno, trabaja en todo el workspace.
    pub repo: Option<String>,
    /// Terminó y la persona todavía no lo ve.
    unread: bool,
    activity: Activity,
    /// Desde cuándo está así.
    pub since: Instant,
    /// Con qué título se recordó por última vez su conversación.
    pub noted: Option<(String, String)>,
}

impl Session {
    pub fn new(id: u64, work: Work, repo: Option<String>) -> Self {
        Self {
            id,
            work,
            repo,
            unread: false,
            activity: Activity::Open,
            since: Instant::now(),
            noted: None,
        }
    }

    pub fn terminal(&self) -> &Terminal {
        match &self.work {
            Work::Claude(session) => &session.terminal,
            Work::Shell(terminal) | Work::Script(_, terminal) => terminal,
        }
    }

    pub fn terminal_mut(&mut self) -> &mut Terminal {
        match &mut self.work {
            Work::Claude(session) => &mut session.terminal,
            Work::Shell(terminal) | Work::Script(_, terminal) => terminal,
        }
    }

    pub fn claude(&self) -> Option<&claude::Session> {
        match &self.work {
            Work::Claude(session) => Some(session),
            _ => None,
        }
    }

    pub fn claude_mut(&mut self) -> Option<&mut claude::Session> {
        match &mut self.work {
            Work::Claude(session) => Some(session),
            _ => None,
        }
    }

    /// `visible` si la persona lo está mirando.
    pub fn poll(&mut self, ctx: &Context, visible: bool) {
        match &mut self.work {
            Work::Claude(session) => session.poll(ctx),
            Work::Shell(terminal) | Work::Script(_, terminal) => terminal.poll(),
        }
        let activity = match &self.work {
            Work::Claude(session) => session.activity(),
            Work::Shell(terminal) | Work::Script(_, terminal) => match terminal.status() {
                Status::Running => Activity::Open,
                Status::Exited(Some(0)) => Activity::Closed,
                Status::Exited(_) => Activity::Cut,
            },
        };
        if activity != self.activity {
            self.activity = activity;
            self.since = Instant::now();
            self.unread = activity == Activity::Done;
        }
        if visible {
            self.unread = false;
        }
    }

    /// Lo que se le muestra a la persona. Lo terminado que ya vio queda sin actividad.
    pub fn activity(&self) -> Activity {
        if self.activity == Activity::Done && !self.unread {
            return Activity::Idle;
        }
        self.activity
    }

    pub fn waits(&self) -> bool {
        matches!(self.activity, Activity::Waiting(_))
    }

    /// Cerrarlo ahora interrumpe trabajo. Un shell abierto no cuenta: casi siempre está ocioso.
    /// Un Claude que no informa su estado sí, porque no se sabe.
    pub fn is_busy(&self) -> bool {
        match self.work {
            Work::Shell(_) => false,
            _ => matches!(
                self.activity,
                Activity::Open | Activity::Working | Activity::Waiting(_)
            ),
        }
    }

    pub fn title(&self) -> String {
        match &self.work {
            Work::Claude(session) if session.title().is_empty() => t!("work.untitled").into_owned(),
            Work::Claude(session) => session.title().to_owned(),
            Work::Shell(_) => t!("work.terminal").into_owned(),
            Work::Script(name, _) => name.clone(),
        }
    }

    pub fn icon(&self) -> Icon {
        match (&self.work, self.activity()) {
            (_, Activity::Cut) => Icon::Error,
            (Work::Shell(_), _) => Icon::Terminal,
            (Work::Script(..), Activity::Closed) => Icon::Ready,
            (Work::Script(..), _) => Icon::Working,
            (_, Activity::Waiting(_)) => Icon::Waiting,
            (_, Activity::Working) => Icon::Working,
            (_, Activity::Done) => Icon::Ready,
            (_, Activity::Open | Activity::Idle | Activity::Closed) => Icon::Idle,
        }
    }

    /// Su estado, en palabras.
    pub fn state(&self) -> String {
        if self.claude().is_some_and(claude::Session::is_reopening) {
            return t!("work.state.reopening").into_owned();
        }
        let text = match (&self.work, self.activity()) {
            (Work::Script(..), Activity::Open) => t!("work.state.working"),
            (Work::Script(..), Activity::Closed) => t!("work.state.done"),
            (_, Activity::Open) => t!("work.state.open"),
            (_, Activity::Idle) => t!("work.state.idle"),
            (_, Activity::Working) => t!("work.state.working"),
            (_, Activity::Waiting(Need::Permission)) => t!("work.state.permission"),
            (_, Activity::Waiting(Need::Question)) => t!("work.state.question"),
            (_, Activity::Waiting(Need::SignIn)) => t!("work.state.sign_in"),
            (_, Activity::Waiting(Need::Other)) => t!("work.state.other"),
            (_, Activity::Done) => t!("work.state.done"),
            (_, Activity::Cut) => t!("work.state.cut"),
            (_, Activity::Closed) => t!("work.state.closed"),
        };
        text.into_owned()
    }

    /// El repo, o que trabaja en todo.
    pub fn place(&self) -> String {
        let whole = || t!("work.whole").into_owned();
        self.repo.clone().unwrap_or_else(whole)
    }
}

/// Un workspace abierto.
pub struct Desk {
    pub workspace: Workspace,
    pub states: HashMap<String, RepoState>,
    /// Si el workspace está solo en este computador o publicado.
    pub published: WorkspaceState,
    refreshing: Option<Receiver<HashMap<String, RepoState>>>,
    refreshed_at: Instant,
    pub sessions: Vec<Session>,
    pub view: View,
    /// La última sesión que se vio, para volver a ella.
    last: Option<u64>,
    /// Lo que se pidió cuando el panel preguntó por los cambios sin guardar.
    pub after_panel: Option<Action>,
    pub error: Option<String>,
    /// El teclado va a la barra lateral la próxima vez que se dibuje.
    pub enter_sidebar: bool,
    /// La carpeta ya no está.
    pub is_gone: bool,
}

impl Desk {
    pub fn new(ctx: &Context, workspace: Workspace) -> Self {
        let mut desk = Self {
            error: workspace.warning.clone(),
            workspace,
            states: HashMap::new(),
            published: WorkspaceState::default(),
            refreshing: None,
            refreshed_at: Instant::now(),
            sessions: Vec::new(),
            view: View::Start,
            last: None,
            after_panel: None,
            enter_sidebar: false,
            is_gone: false,
        };
        desk.refresh(ctx);
        desk
    }

    /// Lee en otro hilo el estado de cada repo. También relee el manifiesto, que se puede editar a
    /// mano o desde una sesión de Claude.
    pub fn refresh(&mut self, ctx: &Context) {
        if self.refreshing.is_some() {
            return;
        }
        self.refreshed_at = Instant::now();
        self.is_gone = !self.workspace.root.is_dir();
        if self.is_gone {
            return;
        }
        match Workspace::open(&self.workspace.root) {
            Ok(fresh) => self.workspace = fresh,
            Err(err) => self.error = Some(err),
        }
        self.published.refresh(ctx, &self.workspace.root);
        let repos: Vec<_> = self
            .workspace
            .repos
            .iter()
            .map(|repo| (repo.name.clone(), self.workspace.path_of(repo)))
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
    }

    /// Relee los repos ahora, aunque haya una lectura en curso que empezó antes de un cambio.
    pub fn reread(&mut self, ctx: &Context) {
        self.refreshing = None;
        self.refresh(ctx);
    }

    /// Pone todo al día. `visible` son las sesiones a la vista. Responde si quizás falta un
    /// programa: algo terminó como terminan los que no están.
    pub fn poll(&mut self, ctx: &Context, visible: &[u64]) -> bool {
        if let View::Session(id) = self.view {
            self.last = Some(id);
        }
        let (mut script_ended, mut tool_failed) = (false, false);
        for session in &mut self.sessions {
            let was_running = session.terminal().is_running();
            session.poll(ctx, visible.contains(&session.id));
            if !was_running || session.terminal().is_running() {
                continue;
            }
            let is_script = matches!(session.work, Work::Script(..));
            script_ended |= is_script;
            tool_failed |= match session.terminal().status() {
                Status::Exited(Some(127)) => true,
                Status::Exited(code) => is_script && code != Some(0),
                Status::Running => false,
            };
        }
        let states = self.refreshing.as_ref().and_then(|r| r.try_recv().ok());
        if let Some(states) = states {
            self.states = states;
            self.refreshing = None;
        }
        if script_ended {
            self.reread(ctx);
        } else if self.refreshed_at.elapsed() >= REFRESH_EVERY {
            self.refresh(ctx);
        }
        tool_failed
    }

    pub fn waiting(&self) -> usize {
        self.sessions
            .iter()
            .filter(|session| session.waits())
            .count()
    }

    pub fn session(&self, id: u64) -> Option<&Session> {
        self.sessions.iter().find(|session| session.id == id)
    }

    pub fn session_mut(&mut self, id: u64) -> Option<&mut Session> {
        self.sessions.iter_mut().find(|session| session.id == id)
    }

    /// La sesión que se ve.
    pub fn shown(&self) -> Option<&Session> {
        match self.view {
            View::Session(id) => self.session(id),
            _ => None,
        }
    }

    pub fn repo(&self, name: &str) -> Option<&Repo> {
        self.workspace.repos.iter().find(|repo| repo.name == name)
    }

    /// Dónde se trabaja: en un repo o, sin uno, en la raíz.
    pub fn place(&self, repo: Option<&str>) -> Place {
        let root = self.workspace.root.clone();
        let cwd = repo.map_or_else(|| root.clone(), |repo| root.join(repo));
        Place { root, cwd }
    }

    /// El repo de una carpeta del workspace.
    pub fn repo_at(&self, folder: &std::path::Path) -> Option<String> {
        let mut repos = self.workspace.repos.iter();
        let found = repos.find(|repo| self.workspace.path_of(repo) == folder);
        found.map(|repo| repo.name.clone())
    }

    /// La rama en que está un repo.
    pub fn branch(&self, repo: &str) -> Option<&str> {
        match self.states.get(repo) {
            Some(RepoState::Ready(status)) => status.branch.as_deref(),
            _ => None,
        }
    }

    /// Vuelve de una pantalla del workspace a la última sesión o, sin ninguna, al comienzo.
    pub fn show_last(&mut self) {
        let last = self.last.and_then(|id| self.session(id));
        let last = last.or(self.sessions.last());
        self.view = last.map_or(View::Start, |last| View::Session(last.id));
    }

    /// Si se puede dejar lo que está a la vista. Con cambios sin guardar, el panel pregunta, y al
    /// resolverlo se hace lo de `then`.
    pub fn leave(&mut self, then: Action) -> Option<Action> {
        if let View::Panel(panel) = &mut self.view
            && !panel.ask_to_close()
        {
            self.after_panel = Some(then);
            return None;
        }
        Some(then)
    }

    pub fn close(&mut self, id: u64) {
        let Some(index) = self.sessions.iter().position(|s| s.id == id) else {
            return;
        };
        self.sessions.remove(index);
        if self.view.is_session(id) {
            // La que ocupó su lugar o, si era la última, la anterior.
            let next = self.sessions.get(index).or(self.sessions.last());
            self.view = next.map_or(View::Start, |next| View::Session(next.id));
        }
    }
}
