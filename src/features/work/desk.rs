//! Un workspace abierto y lo que se ve de él.

use std::collections::HashMap;
use std::time::Instant;

use eframe::egui::Context;

use super::broken_commits::Worked;
use super::checks::{Declared, Verification};
use super::new_agent::Form;
use super::review::ChangesView;
use super::{REFRESH_EVERY, Session, Work};
use crate::core::git::{self, RepoState};
use crate::core::provider::Provider;
use crate::core::rules::history::Cut;
use crate::core::sdd;
use crate::core::workspace::{Repo, Workspace};
use crate::features::action::{Action, AgentAction};
use crate::features::panel::Panel;
use crate::features::publish::state::WorkspaceState;
use crate::features::repo::detail::RepoView;
use crate::features::specs::SpecsView;
use crate::services::accepted_rules::AcceptedRules;
use crate::services::agent::{Activity, Options, Place, Session as AgentSession, Start};
use crate::services::changes_reader::{Counter, Tally};
use crate::services::guard::Guard;
use crate::services::task::Task;
use crate::services::terminal::Status;
use crate::services::tools::Tools;

/// Lo que se ve a la derecha de la barra lateral.
pub enum View {
    /// Empezar un agente o retomar una conversación.
    Start,
    Session(u64),
    Repo(String),
    Panel(Box<Panel>),
    Specs(Box<SpecsView>),
    /// Los cambios sin commit de todos los repos.
    Changes,
}

impl View {
    pub fn is_session(&self, id: u64) -> bool {
        matches!(self, Self::Session(shown) if *shown == id)
    }

    pub fn is_repo(&self, name: &str) -> bool {
        matches!(self, Self::Repo(shown) if shown == name)
    }
}

/// Lo que se lee del disco en otro hilo.
struct Reading {
    states: HashMap<String, RepoState>,
    specs_in_progress: usize,
    rules_changed: bool,
    has_claude_md: bool,
    checks: Declared,
}

/// Un workspace abierto.
pub struct Desk {
    pub workspace: Workspace,
    /// Lo que se está escribiendo en la pantalla para empezar.
    pub form: Form,
    pub states: HashMap<String, RepoState>,
    /// Los archivos sin commit de cada repo.
    tally: Tally,
    counter: Counter,
    /// La pantalla de esos cambios y sus comentarios. Se conserva al ver otra cosa.
    pub changes: ChangesView,
    /// La vista de cada repo que se ha abierto. Se conserva para que lo que está en marcha siga.
    pub repos: HashMap<String, RepoView>,
    /// El repo de la barra lateral que recibe el teclado la próxima vez que se dibuje.
    pub focus_repo: Option<String>,
    /// Si el workspace está solo en este computador o publicado.
    pub published: WorkspaceState,
    /// Cuántas specs están en proceso.
    pub specs_in_progress: usize,
    /// Si las reglas del archivo cambiaron y esperan que alguien las acepte.
    pub rules_changed: bool,
    /// Si tiene un `CLAUDE.md` en la raíz.
    pub has_claude_md: bool,
    accepted: AcceptedRules,
    refreshing: Task<Reading>,
    refreshed_at: Instant,
    pub sessions: Vec<Session>,
    /// Las verificaciones de sus repos y lo que dijeron.
    pub checks: Verification,
    /// Los agentes que se cerraron.
    pub closed: Vec<Worked>,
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
    pub fn new(ctx: &Context, workspace: Workspace, guard: &Guard) -> Self {
        let mut desk = Self {
            error: workspace.warning.clone(),
            workspace,
            form: Form::default(),
            states: HashMap::new(),
            tally: Tally::default(),
            counter: Counter::default(),
            changes: ChangesView::default(),
            repos: HashMap::new(),
            focus_repo: None,
            published: WorkspaceState::default(),
            specs_in_progress: 0,
            rules_changed: false,
            has_claude_md: false,
            accepted: guard.accepted(),
            checks: Verification::new(guard.accepted_checks()),
            refreshing: Task::default(),
            refreshed_at: Instant::now(),
            sessions: Vec::new(),
            closed: Vec::new(),
            view: View::Start,
            last: None,
            after_panel: None,
            enter_sidebar: false,
            is_gone: false,
        };
        desk.form = Form::new(&desk, None);
        desk.refresh(ctx);
        desk
    }

    /// Lee en otro hilo el estado de cada repo. También relee el manifiesto, que se puede editar a
    /// mano o desde una sesión de un agente.
    pub fn refresh(&mut self, ctx: &Context) {
        if self.refreshing.is_running() {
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
        let root = self.workspace.root.clone();
        let accepted = self.accepted.clone();
        let checks = self.checks.accepted().clone();
        self.refreshing = Task::spawn(ctx, move || {
            let states = repos
                .into_iter()
                .map(|(name, path)| (name, git::read(&path)))
                .collect();
            Reading {
                states,
                specs_in_progress: sdd::in_progress(&root),
                rules_changed: accepted
                    .read(&root)
                    .is_ok_and(|reading| reading.state.awaits_acceptance()),
                has_claude_md: root.join("CLAUDE.md").is_file(),
                checks: checks.read(&root),
            }
        });
    }

    /// Relee los repos ahora, aunque haya una lectura en curso que empezó antes de un cambio.
    pub fn reread(&mut self, ctx: &Context) {
        self.refreshing = Task::default();
        self.refresh(ctx);
    }

    /// Pone todo al día. `visible` son las sesiones a la vista. Responde si quizás falta un
    /// programa: algo terminó como terminan los que no están.
    pub fn poll(&mut self, ctx: &Context, tools: &Tools, visible: &[u64]) -> bool {
        if let View::Session(id) = self.view {
            self.last = Some(id);
        }
        let (mut script_ended, mut tool_failed) = (false, false);
        let mut undone = false;
        for session in &mut self.sessions {
            let was_running = session.terminal().is_running();
            let was_reopening = session.agent().is_some_and(AgentSession::is_reopening);
            let before_change = session.poll(ctx, visible.contains(&session.id));
            if let Some(agent) = session.agent() {
                let (id, repo) = (session.id, session.repo.as_deref());
                // Reabrirlo corta lo que hacía, aunque alcance a abrirse de una vez. Con un
                // cambio de ajustes, antes se anota que había terminado.
                let reopens = agent.is_reopening();
                let was_cut = was_reopening || reopens || before_change.is_some();
                let now = if reopens {
                    Activity::Cut
                } else {
                    session.reported()
                };
                let seen = [before_change, was_cut.then_some(Activity::Cut), Some(now)];
                for activity in seen.into_iter().flatten() {
                    self.checks
                        .observe(ctx, tools, &self.workspace, id, repo, activity);
                }
            }
            undone |= session
                .audit
                .poll(ctx, &self.accepted, &self.workspace.root);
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
        if let Some(reading) = self.refreshing.poll() {
            self.states = reading.states;
            self.count_files(ctx);
            self.specs_in_progress = reading.specs_in_progress;
            self.rules_changed = reading.rules_changed;
            self.has_claude_md = reading.has_claude_md;
            self.checks.declare(reading.checks);
            self.checks.follow(&self.workspace);
        }
        self.checks.poll(ctx, tools);
        for one in self.counter.poll() {
            self.tally.keep(&one.repo, one.files, one.at);
        }
        self.changes.poll(&mut self.tally);
        let mut pulled = false;
        for view in self.repos.values_mut() {
            pulled |= view.poll();
        }
        if script_ended || pulled || undone {
            self.reread(ctx);
        } else if self.refreshed_at.elapsed() >= REFRESH_EVERY {
            self.refresh(ctx);
        }
        tool_failed
    }

    /// Manda a contar los archivos de los repos con cambios, según su estado recién leído.
    fn count_files(&mut self, ctx: &Context) {
        for repo in &self.workspace.repos {
            match self.states.get(&repo.name) {
                // `git status` cuenta una carpeta nueva como un solo cambio: se cuentan sus
                // archivos.
                Some(RepoState::Ready(status)) if status.changes > 0 => {
                    let path = self.workspace.path_of(repo);
                    self.counter.ask(ctx, &repo.name, path);
                }
                Some(RepoState::Ready(_) | RepoState::Missing) => {
                    self.tally.keep(&repo.name, Some(0), self.refreshed_at);
                }
                _ => {}
            }
        }
    }

    /// Los archivos sin commit del workspace, según lo último que se supo de cada repo.
    pub fn uncommitted_files(&self) -> usize {
        let repos = self.workspace.repos.iter();
        self.tally.total(repos.map(|repo| repo.name.as_str()))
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

    /// Deshace commits de un agente, salvo donde otro esté trabajando.
    pub fn undo_commits(&mut self, ctx: &Context, id: u64, cuts: Vec<Cut>) {
        let busy: Vec<_> = self
            .sessions
            .iter()
            .filter(|session| session.agent().is_some() && session.is_busy())
            .map(|session| session.repo.clone())
            .collect();
        let (accepted, root) = (&self.accepted, &self.workspace.root);
        let Some(session) = self.sessions.iter_mut().find(|session| session.id == id) else {
            return;
        };
        // Uno de todo el workspace también toca sus repos.
        let is_busy = |cut: &Cut| {
            let mut busy = busy.iter();
            busy.any(|repo| repo.is_none() || *repo == cut.member)
        };
        session.audit.undo(ctx, accepted, root, cuts, is_busy);
    }

    /// La sesión que se ve.
    pub fn shown(&self) -> Option<&Session> {
        match self.view {
            View::Session(id) => self.session(id),
            _ => None,
        }
    }

    /// Un agente en la raíz del workspace, con este pedido escrito y sin enviar.
    pub fn ask(&self, prompt: String) -> Action {
        Action::Agent(AgentAction::StartAgent {
            provider: Provider::default(),
            place: self.place(None),
            options: Options::default(),
            start: Start::Draft(prompt),
        })
    }

    /// Muestra un repo, desde sus cambios.
    pub fn show_repo(&mut self, name: String) {
        if let Some(repo) = self.repo(&name) {
            let path = self.workspace.path_of(repo);
            let view = self.repos.entry(name.clone());
            view.or_insert_with(|| RepoView::new(path)).enter();
            self.view = View::Repo(name);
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
        let session = self.sessions.remove(index);
        if session.agent().is_some() {
            self.closed.push(Worked::of(&session));
            self.checks.forget(id);
        }
        if self.view.is_session(id) {
            // La que ocupó su lugar o, si era la última, la anterior.
            let next = self.sessions.get(index).or(self.sessions.last());
            self.view = next.map_or(View::Start, |next| View::Session(next.id));
        }
    }
}
