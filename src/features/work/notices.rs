//! Qué avisar de cada agente, y cuándo. `Watcher` lo decide sin pantalla, con la hora que le pasan.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use rust_i18n::t;

use super::checks::{Summary, Verification};
use super::{Desk, Session, Workbench};
use crate::core::checks;
use crate::services::agent::{Activity, Session as Agent};
use crate::services::notices::{Notice, Notifications};
use crate::services::terminal::Need;

/// Cuánto tiene que llevar esperando un agente para avisar.
const PATIENCE: Duration = Duration::from_secs(2);
/// Cuánto se espera a saber si un corte fue por el límite: Claude Code lo avisa aparte.
const GRACE: Duration = Duration::from_secs(1);

/// Qué se sabe de las verificaciones de un turno que terminó.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Checks {
    /// Todavía no acaban.
    Running,
    /// No hay resultado que decir.
    Nothing,
    Passed,
    /// La primera que falló.
    Failed(String),
}

/// Un agente, como está ahora.
#[derive(Clone, Debug)]
pub struct Observed {
    pub id: u64,
    pub activity: Activity,
    /// Alguna vez dijo cómo está.
    pub informs: bool,
    /// Si se está cerrando para volver a abrirse, lo que hacía antes.
    pub reopening: Option<Activity>,
    pub checks: Checks,
    /// Está cortado porque llegó a su límite.
    pub is_limited: bool,
}

/// Lo que la persona quiere que se le avise.
#[derive(Clone, Copy, Debug)]
pub struct Wanted {
    pub waiting: bool,
    pub ended: bool,
}

/// Lo que dice un aviso.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum News {
    Waiting(Need),
    Done,
    Verified,
    Failed(String),
    Cut,
    /// Llegó a su límite.
    Limit,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Order {
    /// El permiso se pide al haber un primer agente.
    AskPermission,
    Show(u64, News),
    Withdraw(u64),
}

/// Lo que falta avisar de un agente.
#[derive(Clone, Copy, Default)]
enum Pending {
    #[default]
    Nothing,
    /// Desde cuándo espera, y por qué se avisó o se decidió no hacerlo.
    Waiting {
        since: Instant,
        decided: Option<Need>,
    },
    Done,
    Cut {
        since: Instant,
    },
}

/// El aviso que está a la vista.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Up {
    Waiting,
    Ended,
}

struct Track {
    activity: Activity,
    pending: Pending,
    up: Option<Up>,
}

impl Track {
    fn new() -> Self {
        Self {
            activity: Activity::Open,
            pending: Pending::Nothing,
            up: None,
        }
    }

    /// Anota lo que pasó a hacer. Responde si el aviso a la vista dejó de servir.
    fn change(&mut self, now: Instant, activity: Activity) -> bool {
        let before = std::mem::replace(&mut self.activity, activity);
        if before == activity {
            return false;
        }
        let waited = matches!(before, Activity::Waiting(_));
        match activity {
            // Si solo cambia lo que pide, sigue contando desde que empezó.
            Activity::Waiting(_) if waited => false,
            Activity::Waiting(_) => {
                self.pending = Pending::Waiting {
                    since: now,
                    decided: None,
                };
                true
            }
            Activity::Working | Activity::Closed => {
                self.pending = Pending::Nothing;
                true
            }
            Activity::Done => {
                self.pending = Pending::Done;
                self.up == Some(Up::Waiting)
            }
            Activity::Cut => {
                self.pending = Pending::Cut { since: now };
                false
            }
            // Terminado y sin actividad sigue terminado.
            Activity::Idle | Activity::Open => {
                if matches!(self.pending, Pending::Waiting { .. }) {
                    self.pending = Pending::Nothing;
                }
                self.up == Some(Up::Waiting)
            }
        }
    }

    /// Lo que ya toca avisar, una sola vez.
    fn due(&mut self, now: Instant, agent: &Observed) -> Option<News> {
        let news = match (&mut self.pending, self.activity) {
            (Pending::Waiting { since, decided }, Activity::Waiting(need)) => {
                if *decided == Some(need) || now.duration_since(*since) < PATIENCE {
                    return None;
                }
                *decided = Some(need);
                return Some(News::Waiting(need));
            }
            (Pending::Done, _) => match &agent.checks {
                Checks::Running => return None,
                Checks::Nothing => News::Done,
                Checks::Passed => News::Verified,
                Checks::Failed(check) => News::Failed(check.clone()),
            },
            // Aunque ya se haya vuelto a abrir: un cambio de ajustes lo reabre apenas se corta.
            (Pending::Cut { since }, _) => match agent.is_limited {
                true => News::Limit,
                false if now.duration_since(*since) < GRACE => return None,
                false => News::Cut,
            },
            _ => return None,
        };
        self.pending = Pending::Nothing;
        Some(news)
    }
}

/// Recuerda cómo estaba cada agente.
#[derive(Default)]
pub struct Watcher {
    agents: HashMap<u64, Track>,
    asked: bool,
}

impl Watcher {
    /// `focused` si alguna ventana de la app tiene el teclado; `seen`, los agentes a la vista.
    pub fn step(
        &mut self,
        now: Instant,
        focused: bool,
        wanted: Wanted,
        seen: &[u64],
        agents: &[Observed],
    ) -> Vec<Order> {
        let mut orders = Vec::new();
        if !self.asked && !agents.is_empty() && (wanted.waiting || wanted.ended) {
            self.asked = true;
            orders.push(Order::AskPermission);
        }
        self.agents.retain(|id, track| {
            let is_open = agents.iter().any(|agent| agent.id == *id);
            if !is_open && track.up.is_some() {
                orders.push(Order::Withdraw(*id));
            }
            is_open
        });
        for agent in agents {
            let track = self.agents.entry(agent.id).or_insert_with(Track::new);
            let activity = match agent.reopening {
                None => agent.activity,
                Some(before)
                    if matches!(track.activity, Activity::Working | Activity::Waiting(_)) =>
                {
                    match before {
                        // Solo se reabre así si la persona lo reinicia: es como cerrarlo.
                        Activity::Working | Activity::Waiting(_) => Activity::Closed,
                        Activity::Cut => Activity::Cut,
                        // Un cambio de ajustes lo reabre apenas termina.
                        _ => Activity::Done,
                    }
                }
                Some(_) => continue,
            };
            let mut is_stale = track.change(now, activity);
            let news = agent.informs.then(|| track.due(now, agent));
            let mut shown = None;
            if let Some(news) = news.flatten() {
                let (up, is_wanted) = match news {
                    News::Waiting(_) => (Up::Waiting, wanted.waiting),
                    _ => (Up::Ended, wanted.ended),
                };
                if is_wanted && !focused {
                    track.up = Some(up);
                    shown = Some(news);
                } else {
                    is_stale = true;
                }
            }
            let is_seen = focused && seen.contains(&agent.id);
            if let Some(news) = shown {
                orders.push(Order::Show(agent.id, news));
            } else if (is_stale || is_seen) && track.up.take().is_some() {
                orders.push(Order::Withdraw(agent.id));
            }
        }
        orders
    }
}

fn checks_of(verification: &Verification, id: u64) -> Checks {
    if verification.is_comparing(id) {
        return Checks::Running;
    }
    match verification.summary(id) {
        Summary::Verifying => Checks::Running,
        Summary::Passed => Checks::Passed,
        Summary::Failed { check, .. } => Checks::Failed(check),
        Summary::None | Summary::Unaccepted => Checks::Nothing,
    }
}

fn observed(desk: &Desk, session: &Session, agent: &Agent) -> Observed {
    Observed {
        id: session.id,
        // Al pasar a otro, el anterior es como si se cerrara: no hay nada que avisar de él.
        activity: match session.is_handing() {
            true => Activity::Closed,
            false => session.reported(),
        },
        informs: agent.terminal.report().is_some(),
        reopening: agent.reopening(),
        checks: checks_of(&desk.checks, session.id),
        is_limited: agent.limit().is_some(),
    }
}

/// El título, qué pasó, el repo y el workspace. Nada de lo que respondió el agente.
fn notice(desks: &[Desk], id: u64, news: &News) -> Option<Notice> {
    let mut desks = desks.iter();
    let (desk, session) = desks.find_map(|desk| Some((desk, desk.session(id)?)))?;
    // El del límite es una frase completa.
    let what = match news {
        News::Waiting(_) => session.state(),
        News::Done => t!("work.state.done").into_owned(),
        News::Verified => t!("notices.verified").into_owned(),
        News::Failed(check) => t!("checks.row.failed", check = checks::visible(check)).into_owned(),
        News::Cut => t!("work.state.cut").into_owned(),
        News::Limit => String::new(),
    };
    let workspace = desk.workspace.name();
    let body = match &session.repo {
        _ if *news == News::Limit => {
            let agent = session.agent()?.provider().name();
            t!("notices.limit", agent = agent, place = session.place())
        }
        Some(repo) => t!(
            "notices.body",
            what = what,
            repo = repo,
            workspace = workspace
        ),
        None => t!("notices.body_whole", what = what, workspace = workspace),
    };
    Some(Notice {
        agent: id,
        title: session.title(),
        body: body.into_owned(),
    })
}

/// Mira los agentes de `bench` y le pide al sistema lo que toque. Con algo encima, no se da a
/// ninguno por visto.
pub fn update(
    watcher: &mut Watcher,
    bench: &Workbench,
    (focused, is_covered, wanted): (bool, bool, Wanted),
    system: &mut dyn Notifications,
) {
    let agents: Vec<_> = bench
        .desks
        .iter()
        .flat_map(|desk| {
            let sessions = desk.sessions.iter();
            sessions.filter_map(move |session| Some(observed(desk, session, session.agent()?)))
        })
        .collect();
    let seen = if is_covered {
        Vec::new()
    } else {
        bench.seen_now()
    };
    for order in watcher.step(Instant::now(), focused, wanted, &seen, &agents) {
        match order {
            Order::AskPermission => system.ask_permission(),
            Order::Show(id, news) => {
                if let Some(notice) = notice(&bench.desks, id, &news) {
                    system.show(notice);
                }
            }
            Order::Withdraw(id) => system.withdraw(id),
        }
    }
}

#[cfg(test)]
mod tests;
