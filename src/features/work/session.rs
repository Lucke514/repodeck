//! Algo que corre en un workspace.

use std::time::Instant;

use eframe::egui::Context;
use rust_i18n::t;

use super::conversation::Chat;
use crate::services::agent::{Activity, Session as AgentSession};
use crate::services::terminal::{Need, Status, Terminal};
use crate::ui::icons::Icon;

pub enum Work {
    Claude(Box<AgentSession>),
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
    /// Cómo se está viendo su conversación.
    pub chat: Chat,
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

    pub fn claude(&self) -> Option<&AgentSession> {
        match &self.work {
            Work::Claude(session) => Some(session),
            _ => None,
        }
    }

    pub fn claude_mut(&mut self) -> Option<&mut AgentSession> {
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
        if self.claude().is_some_and(AgentSession::is_reopening) {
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
