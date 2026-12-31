//! Los workspaces abiertos y lo que se hace con ellos y con sus agentes.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::Instant;

use eframe::egui::{Context, Id, Key, KeyboardShortcut, Memory, Modifiers};
use rust_i18n::t;

use super::broken_commits::Undo;
use super::check_results::{self, Results};
use super::checks;
use super::closing::How;
use super::dialog::Dialog;
use super::git_gate::Gate;
use super::limits::Limits;
use super::new_agent::Form;
use super::profile_card::Card;
use super::tray::Tray;
use super::{Continuation, Desk, LastSeen, Parcel, Screen, Seen, Session, View, Work, agent};
use crate::core::conversations::{Conversation, Conversations, now};
use crate::core::git::RepoState;
use crate::core::provider::Provider;
use crate::core::workspace::Workspace;
use crate::features::action::{
    Action, AgentAction, ChecksAction, Closing, CommitsAction, NavAction, ViewAction,
};
use crate::features::panel::{Panel, Section};
use crate::features::specs::SpecsView;
use crate::services::agent::readiness::{Readiness, Statuses};
use crate::services::agent::{Catalogs, Options, Place, Session as AgentSession, Start};
use crate::services::environment::Environment;
use crate::services::guard::Guard;
use crate::services::terminal::Command;
use crate::services::tools::Tools;

/// Una pantalla sobre un agente.
struct Detail {
    id: u64,
    /// Se llegó desde el agente: al volver se ve él.
    from_row: bool,
    page: Page,
}

/// Lo que se ve de esa pantalla.
pub struct Shown<'a> {
    pub desk: &'a Desk,
    pub session: &'a Session,
    pub from_row: bool,
    pub page: &'a mut Page,
    /// Ya se le envió algo que todavía espera a Git.
    pub is_sent: bool,
}

pub enum Page {
    /// Sus commits que no cumplen.
    Commits,
    /// Las salidas de sus verificaciones.
    Checks(Box<Results>),
}

#[derive(Default)]
pub struct Workbench {
    pub desks: Vec<Desk>,
    pub screen: Screen,
    /// El agente que se ve junto al del workspace a la vista.
    aside: Option<u64>,
    next_id: u64,
    /// Un error en el inicio. Los de un workspace van en el suyo.
    pub error: Option<String>,
    /// La ventana de la pantalla de trabajo que está encima.
    pub dialog: Option<Dialog>,
    /// La tarjeta del perfil, si está abierta.
    pub card: Option<Card>,
    /// Los modelos de cada agente.
    pub catalogs: Catalogs,
    /// Si cada agente se puede usar.
    pub readiness: Statuses,
    /// La bandeja de los que esperan, si está abierta.
    pub tray: Option<Tray>,
    /// Lo que espera a saber qué Git hay, en el orden en que se pidió.
    checking: VecDeque<Gate>,
    /// Lo que se ve de un agente en lugar de la lista de todos.
    detail: Option<Detail>,
    /// El workspace al que le toca el próximo lugar para verificar.
    next_to_verify: usize,
    /// Los agentes y repos que la persona vio.
    pub seen: LastSeen,
    /// El agente de un aviso pulsado, al que todavía no se va. Se olvida si antes la persona va a
    /// otra parte.
    pub awaited: Option<u64>,
    /// Los programas que llegaron a su límite.
    pub limits: Limits,
}

/// Las teclas que acompañan a los atajos. Fuera de macOS, Ctrl+W o Ctrl+T le pertenecen al
/// programa de la terminal.
pub fn shortcut_mods() -> Modifiers {
    if cfg!(target_os = "macos") {
        Modifiers::COMMAND
    } else {
        Modifiers::CTRL | Modifiers::SHIFT
    }
}

impl Workbench {
    /// El workspace en que está la persona.
    pub fn front(&self) -> Option<usize> {
        self.screen.front()
    }

    pub fn desk(&mut self) -> Option<&mut Desk> {
        let front = self.front()?;
        self.desks.get_mut(front)
    }

    pub fn session(&mut self, id: u64) -> Option<&mut Session> {
        self.desks.iter_mut().find_map(|desk| desk.session_mut(id))
    }

    /// En qué workspace está la sesión.
    pub fn desk_of(&self, id: u64) -> Option<usize> {
        let mut desks = self.desks.iter();
        desks.position(|desk| desk.session(id).is_some())
    }

    /// El agente de una sesión. Mientras su trabajo pasa a otro, no se le hace nada.
    fn agent_mut(&mut self, id: u64) -> Option<&mut AgentSession> {
        let session = self.session(id)?;
        if session.is_handing() {
            return None;
        }
        session.agent_mut()
    }

    /// Guarda la ventana para seguir con otro agente, con su mensaje. Con `shows`, vuelve sola.
    pub fn keep(&mut self, id: u64, form: Box<Continuation>, shows: bool) {
        if let Some(session) = self.session(id) {
            session.kept = Some((form, shows));
        }
    }

    /// Como `agent_mut`, para lo que la persona hace con él: del que dejó ya no hay a qué volver.
    fn taken_agent(&mut self, id: u64) -> Option<&mut AgentSession> {
        let session = self.session(id)?;
        if session.is_handing() {
            return None;
        }
        session.release();
        session.agent_mut()
    }

    fn ask_continue(&mut self, ctx: &Context, tools: &Tools, id: u64, opener: Option<Id>) {
        self.readiness.check(ctx, tools);
        self.catalogs.retry();
        let Some(index) = self.desk_of(id) else {
            return;
        };
        let desk = &mut self.desks[index];
        let kept = desk.session_mut(id).and_then(|session| session.kept.take());
        let Some(session) = desk.session(id).filter(|session| !session.is_handing()) else {
            return;
        };
        let form = match kept {
            Some((mut form, _)) => {
                form.reopen(opener);
                form
            }
            None => Continuation::new(ctx, desk, session, opener),
        };
        self.dialog = Some(Dialog::Continue { id, form });
    }

    /// Muestra la ventana que quedó guardada, cuando no hay otra encima.
    fn show_kept(&mut self) {
        if self.dialog.is_some() {
            return;
        }
        let mut sessions = self.desks.iter_mut().flat_map(|desk| &mut desk.sessions);
        let found = sessions.find_map(|session| {
            let (form, _) = session.kept.take_if(|(_, shows)| *shows)?;
            Some((session.id, form))
        });
        if let Some((id, form)) = found {
            self.dialog = Some(Dialog::Continue { id, form });
        }
    }

    /// Si se ve el inicio de un workspace.
    pub fn shows_start(&self) -> bool {
        let desk = self.front().and_then(|front| self.desks.get(front));
        !self.screen.is_overview() && desk.is_some_and(|desk| matches!(desk.view, View::Start))
    }

    /// Muestra un workspace en su pestaña, o va a la que ya tiene.
    pub fn show_workspace(&mut self, ctx: &Context, workspace: Workspace, guard: &Guard) {
        let is_open = |desk: &Desk| desk.workspace.root == workspace.root;
        let index = self.desks.iter().position(is_open);
        let index = index.unwrap_or_else(|| {
            self.desks.push(Desk::new(ctx, workspace, guard));
            self.desks.len() - 1
        });
        self.screen = Screen::Desk(index);
        self.awaited = None;
    }

    /// Suma una sesión al workspace a la vista, y la muestra.
    fn add(&mut self, work: Work, repo: Option<String>) {
        let id = self.next_id;
        let Some(desk) = self.desk() else { return };
        desk.sessions.push(Session::new(id, work, repo));
        desk.view = View::Session(id);
        desk.error = None;
        self.screen.leave_overview();
        self.next_id += 1;
        self.awaited = None;
    }

    /// Un error donde la persona está mirando.
    pub fn say(&mut self, error: String) {
        match self.desk() {
            Some(desk) => desk.error = Some(error),
            None => self.error = Some(error),
        }
    }

    /// Pone a la vista el workspace de esa carpeta. Responde si sigue abierto.
    pub fn show_root(&mut self, root: &Path) -> bool {
        let is_it = |desk: &Desk| desk.workspace.root == root;
        let index = self.desks.iter().position(is_it);
        if index.is_some() {
            self.screen.set_front(index);
        }
        index.is_some()
    }

    fn start_agent(
        &mut self,
        ctx: &Context,
        environment: &Environment,
        provider: Provider,
        place: Place,
        options: Options,
        start: Start,
    ) {
        // Una conversación abierta dos veces se pisaría a sí misma.
        if let Start::Resume { id, .. } = &start
            && let Some(open) = self.open_conversation(id)
        {
            self.select(open);
            return;
        }
        let repo = self.desk().and_then(|desk| desk.repo_at(&place.cwd));
        let (tools, guard) = (&environment.tools, &environment.guard);
        match AgentSession::open(ctx, tools, guard, provider, place, options, start) {
            Ok(session) => self.add(Work::Agent(Box::new(session)), repo),
            Err(err) => self.say(err),
        }
    }

    fn open_conversation(&self, id: &str) -> Option<u64> {
        let mut sessions = self.desks.iter().flat_map(|desk| &desk.sessions);
        let open = |session: &&Session| {
            let agent = session.agent();
            agent.is_some_and(|agent| agent.id() == Some(id) && agent.terminal.is_running())
        };
        sessions.find(open).map(|session| session.id)
    }

    /// Un programa en la terminal, que no es un agente.
    fn run(
        &mut self,
        ctx: &Context,
        guard: &Guard,
        command: Command,
        cwd: PathBuf,
        label: Option<String>,
    ) {
        let Some(desk) = self.desk() else { return };
        match guard.spawn(ctx, command, &desk.workspace.root, &cwd) {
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

    /// Un comando del script del workspace a la vista.
    fn run_script(&mut self, ctx: &Context, environment: &Environment, name: &'static str) {
        let Some(desk) = self.desk() else { return };
        let root = desk.workspace.root.clone();
        let Some(script) = desk.workspace.script() else {
            self.say(t!("error.no_script").into_owned());
            return;
        };
        let argv = ["/bin/sh", &script.to_string_lossy(), name];
        let command = environment.tools.command(&argv);
        let label = Some(format!("repos.sh {name}"));
        self.run(ctx, &environment.guard, command, root, label);
    }

    /// Los dos agentes a la vista, si se están viendo dos.
    pub fn pair(&self) -> Option<(u64, u64)> {
        let shown = self.desks.get(self.front()?)?.shown()?.id;
        let aside = self.aside?;
        let exists = self.desks.iter().any(|desk| desk.session(aside).is_some());
        (exists && shown != aside && !self.screen.is_overview()).then_some((shown, aside))
    }

    /// Las sesiones que la persona está mirando.
    fn visible(&self) -> Vec<u64> {
        if self.screen.is_overview() {
            return Vec::new();
        }
        if let Some((left, right)) = self.pair() {
            return vec![left, right];
        }
        let desk = self.front().and_then(|front| self.desks.get(front));
        let shown = desk.and_then(Desk::shown);
        shown.map(|session| session.id).into_iter().collect()
    }

    /// Los agentes que la persona está viendo, también en sus resultados.
    pub(super) fn seen_now(&self) -> Vec<u64> {
        let detail = self.detail.as_ref().filter(|_| self.screen.is_overview());
        let mut seen = self.visible();
        seen.extend(detail.map(|detail| detail.id));
        seen
    }

    /// Los agentes y el repo que están a la vista.
    fn on_view(&self) -> Vec<Seen> {
        let mut on_view: Vec<_> = self.visible().into_iter().map(Seen::Agent).collect();
        let desk = self.front().and_then(|front| self.desks.get(front));
        if let Some(desk) = desk.filter(|_| !self.screen.is_overview())
            && let View::Repo(name) = &desk.view
        {
            on_view.push(Seen::Repo(desk.workspace.root.clone(), name.clone()));
        }
        on_view
    }

    /// Saca una de la vista doble, y queda la otra.
    pub fn unpair(&mut self, id: u64) {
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
        if let Some(index) = self.desk_of(id) {
            self.screen = Screen::Desk(index);
            self.desks[index].view = View::Session(id);
        }
    }

    pub fn has_unsaved(&self) -> bool {
        let is_unsaved =
            |desk: &Desk| matches!(&desk.view, View::Panel(panel) if panel.is_unsaved());
        self.desks.iter().any(is_unsaved)
    }

    /// Con cambios sin guardar en un panel, se pregunta antes de hacer algo que lo cierre.
    pub fn may_leave(&mut self, action: Action) -> Option<Action> {
        let index = match &action {
            Action::Nav(NavAction::Close(
                target @ (Closing::App | Closing::Update | Closing::Erase),
            )) => {
                let unsaved =
                    |desk: &mut Desk| desk.leave(Action::Nav(NavAction::Close(*target))).is_none();
                let index = self.desks.iter_mut().position(unsaved);
                self.screen.set_front(index.or(self.front()));
                return index.is_none().then_some(action);
            }
            Action::Nav(NavAction::Close(Closing::Workspace(index))) => Some(*index),
            Action::Nav(NavAction::Select(id))
            | Action::SendFailures(id)
            | Action::SendComments(Some(id))
            | Action::Checks(ChecksAction::Review(id)) => self.desk_of(*id),
            Action::Agent(
                AgentAction::StartAgent { .. }
                | AgentAction::StartShell(_)
                | AgentAction::UpdateShell(_)
                | AgentAction::Script(_)
                | AgentAction::Run { .. },
            )
            | Action::View(
                ViewAction::ShowRepo(_)
                | ViewAction::PullRepo(_)
                | ViewAction::Configure(_)
                | ViewAction::ShowSpecs
                | ViewAction::ShowChanges,
            ) => self.front(),
            _ => return Some(action),
        };
        let Some(desk) = index.and_then(|index| self.desks.get_mut(index)) else {
            return Some(action);
        };
        let action = desk.leave(action);
        if action.is_none() {
            self.screen.set_front(index);
        }
        action
    }

    /// Moverse entre workspaces y agentes. Los cierres llegan por `close_session` y
    /// `close_workspace`, porque algunos son de toda la app.
    pub fn navigate(&mut self, action: NavAction) {
        self.detail = None;
        match action {
            NavAction::Home => self.screen = Screen::Home,
            NavAction::Show(index) if index < self.desks.len() => {
                self.screen = Screen::Desk(index);
            }
            NavAction::Show(_) | NavAction::Close(_) => {}
            NavAction::ShowAll => self.screen = Screen::Overview(self.front()),
            NavAction::Select(id) => self.select(id),
            NavAction::Pair(id) => self.aside = Some(id),
            NavAction::Unpair(id) => self.unpair(id),
            NavAction::EnterSidebar => {
                if let Some(desk) = self.desk() {
                    desk.enter_sidebar = true;
                }
            }
        }
    }

    /// La pantalla sobre un agente que está a la vista, con su workspace y si se llegó desde él.
    pub fn detail(&mut self) -> Option<Shown<'_>> {
        let is_sent = self
            .detail
            .as_ref()
            .is_some_and(|detail| self.awaits_git(detail.id));
        let detail = self.detail.as_mut()?;
        let mut desks = self.desks.iter();
        let (desk, session) = desks.find_map(|desk| Some((desk, desk.session(detail.id)?)))?;
        Some(Shown {
            desk,
            session,
            from_row: detail.from_row,
            page: &mut detail.page,
            is_sent,
        })
    }

    /// Retomar a este agente con lo que falló todavía espera saber qué Git hay.
    fn awaits_git(&self, id: u64) -> bool {
        let asked = match &self.dialog {
            Some(Dialog::Git(gate)) => Some(&**gate),
            _ => None,
        };
        let mut gates = self.checking.iter().chain(asked);
        gates.any(|gate| matches!(gate.wanted, AgentAction::ResumeWith(to, _) if to == id))
    }

    fn show_detail(&mut self, id: u64, from_row: bool, page: Page) -> Option<&mut Session> {
        let index = self.desk_of(id)?;
        self.screen = Screen::Overview(Some(index));
        self.detail = Some(Detail { id, from_row, page });
        self.desks[index].session_mut(id)
    }

    /// La pantalla de commits se dibujó: lo que muestra queda visto.
    pub fn see_commits(&mut self) {
        if let Some(Detail {
            id,
            page: Page::Commits,
            ..
        }) = self.detail
            && let Some(session) = self.session(id)
        {
            session.audit.see();
        }
    }

    pub fn attend_checks(&mut self, action: ChecksAction) {
        match action {
            ChecksAction::Show { id, from_row } => {
                self.show_detail(id, from_row, Page::Checks(Box::default()));
            }
            ChecksAction::VerifyNow(id) => {
                for desk in &mut self.desks {
                    desk.checks.verify_now(id);
                }
            }
            ChecksAction::Review(id) => {
                if let Some(index) = self.desk_of(id) {
                    self.detail = None;
                    self.screen = Screen::Desk(index);
                    let desk = &mut self.desks[index];
                    let panel = Panel::open(&desk.workspace.root, Section::Checks);
                    desk.view = View::Panel(Box::new(panel));
                }
            }
        }
    }

    /// Le envía al agente lo que falló, o retoma su conversación con eso, y vuelve a él.
    pub fn send_failures(
        &mut self,
        ctx: &Context,
        environment: &Environment,
        conversations: &mut Conversations,
        id: u64,
    ) {
        let is_sent = self.awaits_git(id);
        let Some(index) = self.desk_of(id) else {
            return;
        };
        let desk = &mut self.desks[index];
        let Some(text) = check_results::message(desk, id, is_sent) else {
            return;
        };
        let Some(agent) = desk.session_mut(id).and_then(Session::agent_mut) else {
            return;
        };
        if agent.terminal.is_running() {
            agent.say(ctx, &text);
        } else {
            let resume = AgentAction::ResumeWith(id, text);
            self.agent(ctx, environment, conversations, resume);
        }
        self.navigate(NavAction::Select(id));
    }

    /// Envía los comentarios del workspace a la vista a ese agente, retomándolo si está cerrado, y
    /// va a él. Sin uno, abre «Nuevo agente» con el mensaje escrito.
    pub fn send_comments(
        &mut self,
        ctx: &Context,
        environment: &Environment,
        conversations: &mut Conversations,
        to: Option<u64>,
    ) {
        let is_waiting = to.is_some_and(|id| self.awaits_git(id));
        let Some(desk) = self.desk() else { return };
        let Some(id) = to else {
            if let Some(parcel) = desk.changes.parcel() {
                let form = Form::with_comments(desk, parcel);
                self.dialog = Some(Dialog::New(form));
                self.readiness.check(ctx, &environment.tools);
            }
            return;
        };
        let session = desk.sessions.iter_mut().find(|session| session.id == id);
        let Some(session) = session.filter(|_| !is_waiting) else {
            return;
        };
        let Some(text) = desk.changes.send_to(session) else {
            return;
        };
        let Some(agent) = session.agent_mut() else {
            return;
        };
        if agent.terminal.is_running() {
            agent.say(ctx, &text);
        } else {
            let resume = AgentAction::ResumeWith(id, text);
            self.agent(ctx, environment, conversations, resume);
        }
        self.navigate(NavAction::Select(id));
    }

    /// El agente que se está por abrir lleva estos comentarios.
    pub fn follow_comments(&mut self, parcel: Parcel) {
        let next = self.next_id;
        if let Some(desk) = self.desk() {
            desk.changes.leave_with(parcel, next);
        }
    }

    /// Borra los comentarios que un agente ya recibió.
    fn confirm_comments(&mut self) {
        let asked = match &self.dialog {
            Some(Dialog::Git(gate)) => Some(&**gate),
            _ => None,
        };
        let gates = self.checking.iter().chain(asked);
        let (mut resuming, mut is_starting) = (Vec::new(), false);
        for gate in gates {
            match gate.wanted {
                AgentAction::ResumeWith(id, _) => resuming.push(id),
                AgentAction::StartAgent { .. } => is_starting = true,
                _ => {}
            }
        }
        for desk in &mut self.desks {
            desk.changes.confirm(&desk.sessions, &resuming, is_starting);
        }
    }

    pub fn attend_commits(&mut self, ctx: &Context, action: CommitsAction) {
        match action {
            CommitsAction::Show { id, from_row } => {
                // Desde que terminó pudo haberse subido algo.
                if let Some(session) = self.show_detail(id, from_row, Page::Commits) {
                    session.audit.reread();
                }
            }
            CommitsAction::AskUndo(id) => {
                if let Some(session) = self.session(id) {
                    self.dialog = Some(Dialog::Undo(Undo::of(session)));
                }
            }
            CommitsAction::Undo(id, cuts) => {
                if let Some(index) = self.desk_of(id) {
                    self.desks[index].undo_commits(ctx, id, cuts);
                }
            }
        }
    }

    /// La raíz del workspace y la carpeta donde se va a abrir algo, si la acción abre algo.
    fn opens(&self, action: &AgentAction) -> Option<(PathBuf, PathBuf)> {
        let front = || {
            let desk = self.desks.get(self.front()?)?;
            Some(desk.workspace.root.clone())
        };
        let agent = |id| {
            let mut desks = self.desks.iter();
            desks.find_map(|desk| desk.session(id))?.agent()
        };
        let place = |place: &Place| (place.root.clone(), place.cwd.clone());
        match action {
            AgentAction::StartAgent {
                place: at, start, ..
            } => match start {
                // Ya está abierta: solo se va a ella.
                Start::Resume { id, .. } if self.open_conversation(id).is_some() => None,
                _ => Some(place(at)),
            },
            AgentAction::StartShell(cwd) => Some((front()?, cwd.clone())),
            AgentAction::Script(_)
            | AgentAction::Run { .. }
            | AgentAction::Assistant
            | AgentAction::CheckGit => front().map(|root| (root.clone(), root)),
            AgentAction::Resume(id)
            | AgentAction::ResumeWith(id, _)
            | AgentAction::StartOver(id)
            | AgentAction::ContinueWith { id, .. } => agent(*id).map(|agent| place(agent.place())),
            AgentAction::Change(id, options) => agent(*id)
                .filter(|agent| agent.current() != *options)
                .map(|agent| place(agent.place())),
            _ => None,
        }
    }

    /// Si la acción abre Claude Code y se sabe que no está instalado. Con cualquier otro estado,
    /// también mientras se comprueba, se intenta abrir.
    fn lacks_claude(&self, action: &AgentAction) -> bool {
        let is_claude = |id| {
            let mut desks = self.desks.iter();
            let session = desks.find_map(|desk| desk.session(id));
            let agent = session.and_then(Session::agent);
            agent.is_some_and(|agent| agent.provider() == Provider::Claude)
        };
        let wants_claude = match action {
            AgentAction::StartAgent { provider, .. } => *provider == Provider::Claude,
            AgentAction::ContinueWith { form, .. } => form.provider() == Provider::Claude,
            AgentAction::Assistant => true,
            AgentAction::Resume(id)
            | AgentAction::ResumeWith(id, _)
            | AgentAction::StartOver(id) => is_claude(*id),
            _ => false,
        };
        // Ir a una conversación ya abierta no abre nada.
        wants_claude
            && self.readiness.of(Provider::Claude) == Some(Readiness::Missing)
            && self.opens(action).is_some()
    }

    /// Lo que se hace con un agente, una terminal o una conversación. Con reglas, lo que abre algo
    /// espera antes a saber si el Git que hay las hace cumplir.
    pub fn agent(
        &mut self,
        ctx: &Context,
        environment: &Environment,
        conversations: &mut Conversations,
        action: AgentAction,
    ) {
        if self.lacks_claude(&action) {
            let assistant = matches!(action, AgentAction::Assistant);
            self.dialog = Some(Dialog::NeedsClaude { assistant });
            // Pudo instalarse desde la última vez: la ventana se cierra sola.
            self.readiness.check(ctx, &environment.tools);
            if let AgentAction::ContinueWith { id, form } = action {
                self.keep(id, form, true);
            }
            return;
        }
        if let Some((root, cwd)) = self.opens(&action)
            && environment.guard.has_rules(&root)
        {
            let gate = Gate::check(ctx, &environment.tools, action, root, cwd);
            self.checking.push_back(gate);
            return;
        }
        self.perform(ctx, environment, conversations, action);
    }

    /// Sigue con lo que esperaba la versión de Git, o avisa que no alcanza.
    pub fn poll_git(
        &mut self,
        ctx: &Context,
        environment: &Environment,
        conversations: &mut Conversations,
    ) {
        let mut ready = Vec::new();
        while let Some(enough) = self.checking.front_mut().and_then(Gate::poll) {
            match self.checking.pop_front() {
                Some(gate) if enough => ready.push(gate),
                Some(gate) => self.dialog = Some(Dialog::Git(Box::new(gate))),
                None => break,
            }
        }
        if let Some(Dialog::Git(gate)) = &mut self.dialog
            && gate.poll() == Some(true)
            && let Some(Dialog::Git(gate)) = self.dialog.take()
        {
            ready.push(*gate);
        }
        for gate in ready {
            self.resume(ctx, environment, conversations, gate);
        }
    }

    fn resume(
        &mut self,
        ctx: &Context,
        environment: &Environment,
        conversations: &mut Conversations,
        gate: Gate,
    ) {
        // Lo que suma una sesión va al workspace donde se pidió, si sigue abierto.
        let adds = matches!(
            gate.wanted,
            AgentAction::StartAgent { .. }
                | AgentAction::StartShell(_)
                | AgentAction::Script(_)
                | AgentAction::Run { .. }
                | AgentAction::Assistant
        );
        if !adds || self.show_root(&gate.root) {
            self.perform(ctx, environment, conversations, gate.wanted);
        }
    }

    fn perform(
        &mut self,
        ctx: &Context,
        environment: &Environment,
        conversations: &mut Conversations,
        action: AgentAction,
    ) {
        let (tools, guard) = (&environment.tools, &environment.guard);
        match action {
            AgentAction::AskNew(repo) => {
                // Desde la vista de todos puede no haber uno a la vista.
                let first = (!self.desks.is_empty()).then_some(0);
                self.screen.set_front(self.front().or(first));
                self.readiness.check(ctx, tools);
                self.catalogs.retry();
                if let Some(desk) = self.desk() {
                    let form = Form::new(desk, repo);
                    self.dialog = Some(Dialog::New(form));
                }
            }
            AgentAction::StartAgent {
                provider,
                place,
                options,
                start,
            } => self.start_agent(ctx, environment, provider, place, options, start),
            AgentAction::StartShell(cwd) | AgentAction::UpdateShell(cwd) => {
                self.run(ctx, guard, Command::shell(), cwd, None);
            }
            AgentAction::Script(name) => self.run_script(ctx, environment, name),
            AgentAction::Assistant => {
                if let Some(desk) = self.desk()
                    && let View::Panel(panel) = &mut desk.view
                {
                    panel.allow_assistant();
                }
            }
            AgentAction::Run { label, argv } => {
                let Some(root) = self.desk().map(|desk| desk.workspace.root.clone()) else {
                    return;
                };
                let argv: Vec<_> = argv.iter().map(String::as_str).collect();
                let command = tools.command(&argv);
                self.run(ctx, guard, command, root, Some(label));
            }
            AgentAction::AskSettings(id) => {
                if let Some(agent) = self.agent_mut(id) {
                    let options = agent.pending().cloned().unwrap_or(agent.current());
                    let provider = agent.provider();
                    self.catalogs.retry();
                    self.catalogs.load(ctx, tools, provider);
                    self.dialog = Some(Dialog::Settings { id, options });
                }
            }
            AgentAction::Change(id, options) => {
                if let Some(agent) = self.taken_agent(id)
                    && agent.current() != options
                {
                    agent.change(options);
                }
            }
            AgentAction::CancelChange(id) => {
                self.agent_mut(id).map(AgentSession::cancel_change);
            }
            AgentAction::AskRestart(id, opener) => {
                let how = How::default();
                self.dialog = Some(Dialog::Restart { id, how, opener });
            }
            AgentAction::AskContinue(id, opener) => self.ask_continue(ctx, tools, id, opener),
            AgentAction::ContinueWith { id, form } => {
                // La conversación que se deja queda guardada antes de cambiar.
                self.note_conversations(conversations);
                if let Some(session) = self.session(id) {
                    session.hand_over(form);
                }
            }
            AgentAction::Resume(id) => {
                self.taken_agent(id).map(AgentSession::resume);
            }
            AgentAction::ResumeWith(id, prompt) => {
                if let Some(agent) = self.taken_agent(id) {
                    agent.resume_with(prompt);
                }
            }
            AgentAction::StartOver(id) => {
                // Es otra conversación: el mensaje guardado era de la anterior.
                if let Some(session) = self.session(id) {
                    session.kept = None;
                }
                self.taken_agent(id).map(AgentSession::start_over);
            }
            AgentAction::Stop(id) => {
                self.taken_agent(id).map(AgentSession::stop);
            }
            AgentAction::ForgetConversation(id) => conversations.forget(&id),
            // Solo pedía saber si el Git alcanza.
            AgentAction::CheckGit => {}
        }
    }

    /// Lo que se ve a la derecha de la barra lateral.
    pub fn view(&mut self, ctx: &Context, environment: &mut Environment, action: ViewAction) {
        self.awaited = None;
        match action {
            ViewAction::Configure(section) => {
                if let Some(desk) = self.desk() {
                    let panel = Panel::open(&desk.workspace.root, section);
                    desk.view = View::Panel(Box::new(panel));
                }
            }
            ViewAction::ShowSpecs => {
                if let Some(desk) = self.desk() {
                    let specs = SpecsView::open(&desk.workspace.root);
                    desk.view = View::Specs(Box::new(specs));
                }
            }
            ViewAction::ShowChanges => {
                if let Some(desk) = self.desk() {
                    desk.view = View::Changes;
                }
            }
            ViewAction::EditFile(path) => {
                if let Err(err) = (environment.open_file)(&path) {
                    let text = t!("error.open", path = path.display(), err = err);
                    self.say(text.into_owned());
                }
            }
            ViewAction::ShowRepo(name) => {
                if let Some(desk) = self.desk() {
                    desk.show_repo(name);
                }
            }
            ViewAction::PullRepo(name) => {
                if let Some(desk) = self.desk() {
                    desk.show_repo(name.clone());
                    if let Some(view) = desk.repos.get_mut(&name) {
                        view.ask_to_pull();
                    }
                }
            }
            ViewAction::Refresh => {
                if let Some(desk) = self.desk() {
                    desk.error = None;
                    desk.reread(ctx);
                }
            }
        }
    }

    pub fn close_session(&mut self, id: u64) {
        self.unpair(id);
        for desk in &mut self.desks {
            desk.close(id);
        }
    }

    /// Responde si había un workspace con ese número.
    pub fn close_workspace(&mut self, index: usize) -> bool {
        if index >= self.desks.len() {
            return false;
        }
        self.desks.remove(index);
        let front = match self.front() {
            Some(front) if front > index => Some(front - 1),
            // Queda a la vista la que ocupó su lugar o, si era la última, la anterior.
            Some(front) if front == index => {
                self.desks.len().checked_sub(1).map(|last| last.min(index))
            }
            front => front,
        };
        self.screen.set_front(front);
        true
    }

    /// Cierra todo, al borrar los datos de la persona.
    pub fn clear(&mut self) {
        self.desks.clear();
        self.screen = Screen::Home;
        self.aside = None;
        self.card = None;
        // «Nuevo agente» puede estar esperando detrás de Ajustes, con su pedido.
        self.dialog = None;
        self.error = None;
        self.checking.clear();
        self.seen = LastSeen::default();
        self.limits = Limits::default();
    }

    /// Pone al día cada workspace. Responde si quizás falta un programa.
    pub fn poll(&mut self, ctx: &Context, tools: &Tools) -> bool {
        self.catalogs.poll();
        self.readiness.poll(ctx, tools);
        let visible = self.visible();
        let mut tool_failed = false;
        for desk in &mut self.desks {
            tool_failed |= desk.poll(ctx, tools, &visible);
        }
        self.note_limits();
        self.start_checks(ctx, tools);
        self.confirm_comments();
        self.show_kept();
        let on_view = self.on_view();
        self.seen.note(&self.desks, on_view);
        tool_failed
    }

    fn note_limits(&mut self) {
        let sessions = self.desks.iter_mut().flat_map(|desk| &mut desk.sessions);
        for (provider, reached) in sessions.filter_map(Session::limit_news) {
            self.limits.note(provider, reached, Instant::now());
        }
    }

    /// Ocupa los lugares libres para verificar, por turnos entre los workspaces.
    fn start_checks(&mut self, ctx: &Context, tools: &Tools) {
        let count = self.desks.len();
        let running: usize = self.desks.iter().map(|desk| desk.checks.running()).sum();
        for _ in running..checks::AT_ONCE {
            let mut order = (0..count).map(|step| (self.next_to_verify + step) % count);
            let started = order.find(|&index| {
                let desk = &mut self.desks[index];
                desk.checks.start_next(ctx, tools, &desk.workspace)
            });
            let Some(index) = started else { return };
            self.next_to_verify = index + 1;
        }
    }

    /// El pedido que el agente no recibió queda copiado, para pegarlo.
    pub fn copy_refused_drafts(&mut self, ctx: &Context) {
        for desk in &mut self.desks {
            let agents = desk.sessions.iter_mut().filter_map(Session::agent_mut);
            let mut refused = agents.filter_map(|agent| {
                let prompt = agent.take_refused_draft()?;
                Some((agent.provider(), prompt))
            });
            if let Some((provider, prompt)) = refused.next() {
                ctx.copy_text(prompt);
                let text = match provider {
                    Provider::Claude => t!("agent.prompt_copied"),
                    _ => t!("agent.prompt_unsupported", agent = provider.name()),
                };
                desk.error = Some(text.into_owned());
            }
        }
    }

    pub fn has_agent(&self) -> bool {
        let mut sessions = self.desks.iter().flat_map(|desk| &desk.sessions);
        sessions.any(|session| session.agent().is_some())
    }

    /// Recuerda las conversaciones que ya tienen algo, para poder retomarlas.
    pub fn note_conversations(&mut self, conversations: &mut Conversations) {
        for desk in &mut self.desks {
            let (root, states) = (&desk.workspace.root, &desk.states);
            for session in &mut desk.sessions {
                // El que se está abriendo todavía puede no quedar.
                let agent = session.agent().filter(|_| !session.is_handing());
                let Some(agent) = agent else {
                    continue;
                };
                let Some(id) = agent.id().filter(|_| agent.can_resume()) else {
                    continue;
                };
                let title = match (agent.title(), agent.provider()) {
                    // Sin pedido pueden no dar título nunca: se guardan con el nombre del agente.
                    ("", provider @ (Provider::Codex | Provider::Antigravity)) => provider.name(),
                    (title, _) => title,
                };
                let seen = (id.to_owned(), title.to_owned());
                if seen.1.is_empty() || session.noted.as_ref() == Some(&seen) {
                    continue;
                }
                let branch = session
                    .repo
                    .as_ref()
                    .and_then(|repo| match states.get(repo) {
                        Some(RepoState::Ready(status)) => status.branch.clone(),
                        _ => None,
                    });
                conversations.note(Conversation {
                    id: seen.0.clone(),
                    title: seen.1.clone(),
                    workspace: root.clone(),
                    folder: agent.place().cwd.clone(),
                    branch,
                    date: now(),
                    provider: agent.provider(),
                });
                session.noted = Some(seen);
            }
        }
    }

    pub fn shortcuts(&self, ctx: &Context, actions: &mut Vec<Action>) {
        let mods = shortcut_mods();
        let pressed =
            |mods, key| ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(mods, key)));
        let nav = |action| Action::Nav(action);

        // El siguiente workspace o el anterior. Con mayúsculas primero, porque es más específico.
        let count = self.desks.len();
        if count > 0 {
            let front = self.front();
            if pressed(Modifiers::CTRL | Modifiers::SHIFT, Key::Tab) {
                let before = front.map_or(count - 1, |front| (front + count - 1) % count);
                actions.push(nav(NavAction::Show(before)));
            } else if pressed(Modifiers::CTRL, Key::Tab) {
                let next = front.map_or(0, |front| (front + 1) % count);
                actions.push(nav(NavAction::Show(next)));
            }
        }
        let Some(desk) = self.front().and_then(|front| self.desks.get(front)) else {
            return;
        };
        if pressed(mods, Key::B) {
            actions.push(nav(NavAction::EnterSidebar));
        }
        if pressed(mods, Key::T) {
            actions.push(Action::Agent(AgentAction::AskNew(None)));
        }
        let focused = ctx.memory(Memory::focused);
        let visible = self.visible();
        // De dos a la vista, el que tiene el teclado.
        let current = visible
            .iter()
            .find(|id| focused == Some(agent::keyboard(**id)))
            .or(visible.first());
        if let Some(id) = current
            && pressed(mods, Key::W)
        {
            actions.push(nav(NavAction::Close(Closing::Session(*id))));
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
                actions.push(nav(NavAction::Select(session.id)));
            }
        }
    }
}
