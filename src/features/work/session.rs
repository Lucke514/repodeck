//! Algo que corre en un workspace.

use std::time::{Duration, Instant};

use eframe::egui::Context;
use rust_i18n::t;

use super::Continuation;
use super::broken_commits::Audit;
use super::conversation::Chat;
use crate::core::dates;
use crate::core::provider::Provider;
use crate::services::agent::{Activity, CLOSING, Session as AgentSession, TOO_SOON};
use crate::services::terminal::{Need, Status, Stopping, Terminal};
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

/// El paso de su trabajo a otro agente, que queda en su mismo lugar.
struct Handover {
    form: Box<Continuation>,
    since: Instant,
    phase: Phase,
}

enum Phase {
    /// El anterior se está cerrando: hasta que termine, no se abre el otro.
    Stopping(Stopping),
    /// El otro ya se abrió. El anterior se guarda hasta que el otro empiece a trabajar.
    Opening {
        previous: Box<AgentSession>,
        /// El otro ya informó algo.
        has_informed: bool,
        /// Ya se ve como un agente más.
        is_settled: bool,
    },
}

/// Qué hacer con el agente anterior.
#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    /// El otro anda, o se cerró por su cuenta: se suelta.
    Release,
    /// El otro no se abrió: vuelve.
    Revert,
    /// Todavía no se sabe.
    Wait { is_settled: bool },
}

/// Cuánto puede tardar el otro en decir algo para que su cierre cuente como que no se abrió.
const NOTHING_SAID: Duration = Duration::from_secs(60);

fn verdict(has_started: bool, has_informed: bool, is_exited: bool, waited: Duration) -> Verdict {
    if has_started {
        Verdict::Release
    } else if !is_exited {
        let is_settled = has_informed || waited >= TOO_SOON;
        Verdict::Wait { is_settled }
    } else if has_informed || waited < NOTHING_SAID {
        Verdict::Revert
    } else {
        Verdict::Release
    }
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
    handover: Option<Handover>,
    /// La ventana para seguir con otro agente, guardada con su mensaje. `true` si hay que
    /// mostrarla apenas no haya otra encima.
    pub kept: Option<(Box<Continuation>, bool)>,
    was_limited: bool,
    /// Llegó a su límite (`true`) o volvió a trabajar, y todavía no se anota.
    limit_news: Option<bool>,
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
            handover: None,
            kept: None,
            was_limited: false,
            limit_news: None,
        }
    }

    /// Detiene a su agente para que otro siga el trabajo. Si ya está en eso, no hace nada.
    pub fn hand_over(&mut self, form: Box<Continuation>) {
        if self.is_handing() {
            return;
        }
        let Some(agent) = self.agent_mut() else {
            return;
        };
        let phase = Phase::Stopping(agent.stop());
        self.handover = Some(Handover {
            form,
            since: Instant::now(),
            phase,
        });
    }

    /// Su trabajo está pasando a otro agente.
    pub fn is_handing(&self) -> bool {
        self.handover.as_ref().is_some_and(|handover| {
            let is_settled = matches!(
                handover.phase,
                Phase::Opening {
                    is_settled: true,
                    ..
                }
            );
            !is_settled
        })
    }

    /// La persona hizo algo con el agente que está: del anterior ya no hay a qué volver.
    pub fn release(&mut self) {
        self.handover = None;
    }

    /// Lo que cambió de su límite desde la última vez que se preguntó.
    pub fn limit_news(&mut self) -> Option<(Provider, bool)> {
        let reached = self.limit_news.take()?;
        Some((self.agent()?.provider(), reached))
    }

    /// Se está volviendo a abrir, con el mismo agente o con otro.
    pub fn is_reopening(&self) -> bool {
        self.is_handing() || self.agent().is_some_and(AgentSession::is_reopening)
    }

    /// Abre el otro agente cuando el anterior termina, y vuelve a él si el otro no se abre.
    fn advance(&mut self, ctx: &Context) {
        let Some(mut handover) = self.handover.take() else {
            return;
        };
        let Work::Agent(agent) = &mut self.work else {
            return;
        };
        let waited = handover.since.elapsed();
        match handover.phase {
            Phase::Stopping(stopping) if stopping.is_done() => {
                let form = &handover.form;
                let (provider, options) = (form.provider(), form.options());
                match agent.hand_over(ctx, provider, options, form.message()) {
                    Ok(next) => {
                        let previous = Box::new(std::mem::replace(&mut **agent, next));
                        handover.phase = Phase::Opening {
                            previous,
                            has_informed: false,
                            is_settled: false,
                        };
                        handover.since = Instant::now();
                        self.handover = Some(handover);
                        self.begin_again();
                    }
                    Err(_) => self.fail(handover.form),
                }
            }
            // Nunca corren los dos: sin que el anterior termine, el otro no se abre.
            Phase::Stopping(_) if waited >= CLOSING => {
                agent.warn_still_closing();
                self.fail(handover.form);
            }
            phase @ Phase::Stopping(_) => {
                ctx.request_repaint_after(Duration::from_millis(30));
                handover.phase = phase;
                self.handover = Some(handover);
            }
            Phase::Opening {
                previous,
                mut has_informed,
                ..
            } => {
                has_informed |= agent.terminal.report().is_some();
                let is_exited = !agent.terminal.is_running();
                match verdict(agent.has_started(), has_informed, is_exited, waited) {
                    Verdict::Release => {}
                    Verdict::Revert => {
                        **agent = *previous;
                        self.begin_again();
                        self.fail(handover.form);
                    }
                    Verdict::Wait { is_settled } => {
                        if !is_settled {
                            ctx.request_repaint_after(Duration::from_millis(30));
                        }
                        handover.phase = Phase::Opening {
                            previous,
                            has_informed,
                            is_settled,
                        };
                        self.handover = Some(handover);
                    }
                }
            }
        }
    }

    /// Lo que se veía y se recordaba era de otro agente.
    fn begin_again(&mut self) {
        self.chat = Chat::default();
        self.noted = None;
        self.unread = false;
        self.since = Instant::now();
        self.was_limited = false;
    }

    fn fail(&mut self, mut form: Box<Continuation>) {
        form.fail();
        self.kept = Some((form, true));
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
        self.advance(ctx);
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
            if activity == Activity::Working {
                // Siguió por su cuenta: el mensaje guardado quedó viejo.
                self.kept = None;
                self.limit_news = Some(false);
            }
        }
        let is_limited = self.agent().is_some_and(|agent| agent.limit().is_some());
        if is_limited && !self.was_limited {
            self.limit_news = Some(true);
        }
        self.was_limited = is_limited;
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
        matches!(self.activity, Activity::Working | Activity::Waiting(_)) || self.is_reopening()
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
            _ if self.is_handing() => true,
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
        if self.is_reopening() {
            return t!("work.state.reopening").into_owned();
        }
        let is_limited = || self.agent().is_some_and(|agent| agent.limit().is_some());
        let text = match (&self.work, self.activity()) {
            (_, Activity::Cut) if is_limited() => t!("work.state.limit"),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_previous_agent_returns_only_if_the_other_never_started() {
        let seconds = Duration::from_secs;
        let wait = |is_settled| Verdict::Wait { is_settled };
        // Empezó a trabajar.
        assert_eq!(verdict(true, true, false, seconds(1)), Verdict::Release);
        // Sigue abierto: se ve como uno más apenas informa, o a los 5 s.
        assert_eq!(verdict(false, false, false, seconds(1)), wait(false));
        assert_eq!(verdict(false, true, false, seconds(1)), wait(true));
        assert_eq!(verdict(false, false, false, seconds(5)), wait(true));
        // Se cerró sin empezar.
        assert_eq!(verdict(false, true, true, seconds(600)), Verdict::Revert);
        assert_eq!(verdict(false, false, true, seconds(59)), Verdict::Revert);
        assert_eq!(verdict(false, false, true, seconds(60)), Verdict::Release);
    }
}
