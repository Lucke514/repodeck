//! Algo que corre en un workspace.

use std::time::Instant;

use eframe::egui::Context;
use rust_i18n::t;

use super::broken_commits::Audit;
use super::conversation::Chat;
use crate::core::dates;
use crate::services::agent::{Activity, Session as AgentSession};
use crate::services::terminal::{Need, Status, Terminal};
use crate::ui::icons::Icon;

pub enum Work {
    Agent(Box<AgentSession>),
    Shell(Terminal),
    /// Un comando con su nombre; al terminar pudo cambiar el estado de los repos.
    Script(String, Terminal),
}

/// Por qué su estado no deja enviarle algo a un agente.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// Espera una respuesta de la persona.
    Waiting,
    Working,
    /// Está abierta y no informa su estado.
    Unknown,
    /// Ya no tiene su conversación.
    Forgotten,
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
    /// Cómo se está viendo su conversación.
    pub chat: Chat,
    /// Los commits que hizo desde que se abrió y no cumplen. Solo de un agente.
    pub audit: Audit,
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
            chat: Chat::default(),
            audit: Audit::new(dates::now()),
        }
    }

    pub fn terminal(&self) -> &Terminal {
        match &self.work {
            Work::Agent(session) => &session.terminal,
            Work::Shell(terminal) | Work::Script(_, terminal) => terminal,
        }
    }

    pub fn terminal_mut(&mut self) -> &mut Terminal {
        match &mut self.work {
            Work::Agent(session) => &mut session.terminal,
            Work::Shell(terminal) | Work::Script(_, terminal) => terminal,
        }
    }

    pub fn agent(&self) -> Option<&AgentSession> {
        match &self.work {
            Work::Agent(session) => Some(session),
            _ => None,
        }
    }

    pub fn agent_mut(&mut self) -> Option<&mut AgentSession> {
        match &mut self.work {
            Work::Agent(session) => Some(session),
            _ => None,
        }
    }

    /// `visible` si la persona lo está mirando. Entrega lo que hacía un agente que se reabrió
    /// para aplicar un cambio.
    pub fn poll(&mut self, ctx: &Context, visible: bool) -> Option<Activity> {
        let before_change = match &mut self.work {
            Work::Agent(session) => session.poll(ctx),
            Work::Shell(terminal) | Work::Script(_, terminal) => {
                terminal.poll();
                None
            }
        };
        let activity = match &self.work {
            Work::Agent(session) => session.activity(),
            Work::Shell(terminal) | Work::Script(_, terminal) => match terminal.status() {
                Status::Running => Activity::Open,
                Status::Exited(Some(0)) => Activity::Closed,
                Status::Exited(_) => Activity::Cut,
            },
        };
        if activity != self.activity {
            let before = self.activity;
            self.activity = activity;
            self.since = Instant::now();
            self.unread = activity == Activity::Done;
            if matches!(self.work, Work::Agent(_)) {
                self.audit.note(before, activity, dates::now());
            }
        }
        if visible {
            self.unread = false;
        }
        before_change
    }

    /// Lo que informa, visto o no.
    pub fn reported(&self) -> Activity {
        self.activity
    }

    /// Lo que se le muestra a la persona. Lo terminado que ya vio queda sin actividad.
    pub fn activity(&self) -> Activity {
        if self.activity == Activity::Done && !self.unread {
            return Activity::Idle;
        }
        self.activity
    }

    /// Trabaja o espera: lo que ya hizo todavía no dice nada de él.
    pub fn is_working(&self) -> bool {
        let reopening = self.agent().is_some_and(AgentSession::is_reopening);
        matches!(self.activity, Activity::Working | Activity::Waiting(_)) || reopening
    }

    /// Nada, si no es un agente o si su estado permite enviarle algo. Cerrado, se retoma.
    pub fn hold(&self) -> Option<Hold> {
        let agent = self.agent()?;
        let is_asking = agent.ask().is_some() || agent.demand().is_some();
        if self.waits() || is_asking {
            Some(Hold::Waiting)
        } else if self.is_working() {
            Some(Hold::Working)
        } else if agent.terminal.is_running() && self.activity == Activity::Open {
            Some(Hold::Unknown)
        } else if agent.is_forgotten() {
            Some(Hold::Forgotten)
        } else {
            None
        }
    }

    /// Si escribirle borraría algo que tiene en su terminal.
    pub fn would_erase(&self) -> bool {
        let agent = self.agent();
        agent.is_some_and(|agent| agent.terminal.is_running() && !agent.is_input_empty())
    }

    /// Está abierto y no se sabe qué hay escrito en su terminal: no se le puede enviar nada.
    pub fn is_unwritable(&self) -> bool {
        let agent = self.agent();
        agent.is_some_and(|agent| agent.terminal.is_running() && !agent.has_conversation())
    }

    /// Cuántos segundos lleva así.
    pub fn seconds(&self) -> u64 {
        self.since.elapsed().as_secs()
    }

    pub fn waits(&self) -> bool {
        matches!(self.activity, Activity::Waiting(_))
    }

    /// Cerrarlo ahora interrumpe trabajo. Un shell abierto no cuenta: casi siempre está ocioso.
    /// Un agente que no informa su estado sí, porque no se sabe.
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
            Work::Agent(session) if session.title().is_empty() => {
                session.provider().short_name().to_owned()
            }
            Work::Agent(session) => session.title().to_owned(),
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
        if self.agent().is_some_and(AgentSession::is_reopening) {
            return t!("work.state.reopening").into_owned();
        }
        let text = match (&self.work, self.activity()) {
            (Work::Script(..), Activity::Open) => t!("work.state.working"),
            (Work::Script(..), Activity::Closed) => t!("work.state.done"),
            (_, Activity::Open) => t!("work.state.open"),
            (_, Activity::Idle) => t!("work.state.idle"),
            (_, Activity::Working) => t!("work.state.working"),
            (_, Activity::Waiting(Need::Permission | Need::Trust)) => t!("work.state.permission"),
            (_, Activity::Waiting(Need::Question)) => t!("work.state.question"),
            (_, Activity::Waiting(Need::SignIn)) => t!("work.state.sign_in"),
            (_, Activity::Waiting(Need::Other)) => t!("work.state.other"),
            (_, Activity::Done) => t!("work.state.done"),
            (_, Activity::Cut) => t!("work.state.cut"),
            (_, Activity::Closed) => t!("work.state.closed"),
        };
        text.into_owned()
    }

    /// El estado con el nombre de su agente, como va en su fila.
    pub fn named_state(&self) -> String {
        match self.agent() {
            Some(agent) => {
                let name = agent.provider().name();
                format!("{name}, {}", self.state().to_lowercase())
            }
            None => self.state(),
        }
    }

    /// Dónde trabaja y con qué agente, como va en su cabecera.
    pub fn named_place(&self) -> String {
        match self.agent() {
            Some(agent) => {
                let agent = agent.provider().name();
                t!("agent.in_place", agent = agent, place = self.place()).into_owned()
            }
            None => self.place(),
        }
    }

    /// Reabrirlo abre una conversación nueva porque no se sabe cuál es la que está a la vista.
    pub fn reopens_blank(&self) -> bool {
        self.agent()
            .is_some_and(|agent| !agent.has_conversation() && !agent.can_resume())
    }

    /// El repo, o que trabaja en todo.
    pub fn place(&self) -> String {
        let whole = || t!("work.whole").into_owned();
        self.repo.clone().unwrap_or_else(whole)
    }
}
