//! A quién se le envían los comentarios, por qué no se puede y qué pasó con lo enviado.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use eframe::egui::{self, FontId, Id, Painter, Rect, Response, Ui, WidgetInfo, accesskit::Role};
use rust_i18n::t;

use super::super::sidebar;
use super::super::{Hold, Seen, Session};
use super::ChangesView;
use crate::core::comments::{self, Comment, Comments, squeezed};
use crate::core::i18n;
use crate::core::transcript::Block;
use crate::features::action::Action;
use crate::services::agent::{Activity, Session as Agent};
use crate::services::terminal::Need;
use crate::ui::icons::Icon;
use crate::ui::style::{self, Closed};
use crate::ui::theme::colors;

/// Lo que se espera a que el agente reciba lo enviado, sin contar cuando espera a la persona.
const CONFIRM: Duration = Duration::from_secs(20);
/// El ancho de la lista de agentes cerrada, con lugar y en la ventana chica.
const LIST: [f32; 2] = [260.0, 190.0];
/// El de la lista abierta.
const OPTIONS: f32 = 308.0;
const GAP: f32 = 10.0;
/// El ícono del motivo con su espacio.
const MARK: f32 = 24.0;

/// A quién se envían.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Agent(u64),
    New,
}

/// Los comentarios que van en un mensaje, como iban.
#[derive(Debug)]
pub struct Parcel {
    message: String,
    /// El mensaje sin espacios, para buscarlo en lo que recibe el agente.
    squeezed: String,
    sent: Vec<(u64, String)>,
    /// Lo que cada uno de `sent` lleva en el mensaje.
    blocks: Vec<String>,
}

impl Parcel {
    fn of(comments: &Comments) -> Option<Self> {
        let added = comments.added().iter();
        let sent: Vec<_> = added.clone().map(|it| (it.id, it.text.clone())).collect();
        let blocks = added.map(Comment::block).collect();
        let message = comments.message();
        (!sent.is_empty()).then(|| Self {
            squeezed: squeezed(&message),
            message,
            sent,
            blocks,
        })
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    /// Lo que queda al enviar `prompt`, que la persona pudo editar: los comentarios que todavía
    /// van en él. Nada, si no va ninguno.
    pub fn kept_in(self, prompt: &str) -> Option<Self> {
        let kept = comments::kept_blocks(prompt, &self.blocks);
        let (sent, blocks): (Vec<_>, Vec<_>) = (self.sent.into_iter().zip(self.blocks))
            .zip(kept)
            .filter_map(|(it, is_kept)| is_kept.then_some(it))
            .unzip();
        (!sent.is_empty()).then(|| Self {
            message: prompt.to_owned(),
            squeezed: squeezed(prompt),
            sent,
            blocks,
        })
    }

    /// Si `prompt` lleva el mensaje entero.
    fn is_in(&self, prompt: &str) -> bool {
        squeezed(prompt).contains(&self.squeezed)
    }
}

/// Las veces que una conversación tiene el mensaje, según la última vez que se miró.
#[derive(Default)]
struct Received {
    len: usize,
    last: Option<Block>,
    times: usize,
}

impl Received {
    /// Solo se vuelve a buscar si la conversación cambió.
    fn times(&mut self, parcel: &Parcel, blocks: &[Block]) -> usize {
        if blocks.len() != self.len || blocks.last() != self.last.as_ref() {
            let found = blocks
                .iter()
                .filter(|block| matches!(block, Block::Prompt(text) if parcel.is_in(text)));
            self.times = found.count();
            self.len = blocks.len();
            self.last = blocks.last().cloned();
        }
        self.times
    }
}

/// Un envío que todavía no se confirma.
struct Delivery {
    /// Sin uno, va a un agente nuevo que todavía no aparece.
    to: Option<u64>,
    /// El menor número que puede tener el agente nuevo.
    from: u64,
    parcel: Parcel,
    /// Las veces que ya había recibido ese mismo mensaje.
    received: usize,
    /// Lo mirado de cada agente.
    looked: HashMap<u64, Received>,
    since: Instant,
}

impl Delivery {
    fn new(to: Option<u64>, from: u64, parcel: Parcel) -> Self {
        Self {
            to,
            from,
            parcel,
            received: 0,
            looked: HashMap::new(),
            since: Instant::now(),
        }
    }

    /// Cuántas veces está en lo que el agente ya recibió.
    fn times(&mut self, id: u64, agent: &Agent) -> usize {
        let looked = self.looked.entry(id).or_default();
        looked.times(&self.parcel, agent.blocks())
    }
}

#[derive(Default)]
pub struct Sending {
    /// Lo que muestra la lista, y si lo eligió la persona.
    chosen: Option<(Target, bool)>,
    delivery: Option<Delivery>,
    /// Los comentarios del último envío que no se confirmó.
    unconfirmed: Vec<u64>,
}

fn is_open(sessions: &[Session], id: u64) -> bool {
    sessions
        .iter()
        .any(|it| it.id == id && it.agent().is_some())
}

/// El último agente visto que trabaja en un repo con comentarios; si no, uno de todo el
/// workspace; si tampoco, uno nuevo.
fn usual(comments: &Comments, sessions: &[Session], seen: &[Seen]) -> Target {
    let seen = seen.iter().filter_map(|it| match it {
        Seen::Agent(id) => Some(*id),
        Seen::Repo(..) => None,
    });
    let rest = sessions.iter().rev().map(|it| it.id);
    let recent: Vec<_> = seen.chain(rest).collect();
    let find = |fits: &dyn Fn(Option<&String>) -> bool| {
        recent.iter().copied().find(|&id| {
            let mut agents = sessions.iter().filter(|it| it.agent().is_some());
            agents.any(|it| it.id == id && fits(it.repo.as_ref()))
        })
    };
    let commented = |repo: Option<&String>| {
        repo.is_some_and(|repo| comments.added().iter().any(|it| it.repo == *repo))
    };
    let found = find(&commented).or_else(|| find(&|repo| repo.is_none()));
    found.map_or(Target::New, Target::Agent)
}

impl Sending {
    /// Lo elegido. Nada, si ese agente se cerró: no se salta solo a otro.
    fn target(
        &mut self,
        comments: &Comments,
        sessions: &[Session],
        seen: &[Seen],
    ) -> Option<Target> {
        match self.chosen {
            Some((Target::Agent(id), _)) if !is_open(sessions, id) => None,
            Some((target, true)) => Some(target),
            _ => {
                let target = usual(comments, sessions, seen);
                self.chosen = Some((target, false));
                Some(target)
            }
        }
    }

    /// Sin comentarios, lo que se eligió solo y lo cerrado se olvidan.
    fn forget(&mut self, sessions: &[Session]) {
        self.chosen.take_if(|(target, by_person)| {
            !*by_person || matches!(target, Target::Agent(id) if !is_open(sessions, *id))
        });
        self.unconfirmed.clear();
    }
}

/// Por qué no se le puede enviar ahora, con su marca.
fn blocked(session: &Session) -> Option<(Icon, String)> {
    let agent = session.agent().map_or("", |agent| agent.provider().name());
    let (icon, text) = match session.hold() {
        Some(Hold::Waiting) => {
            let text = match session.reported() {
                Activity::Waiting(Need::Permission) => t!("review.send.permission"),
                Activity::Waiting(Need::Question) => t!("review.send.question"),
                _ => t!("review.send.waiting"),
            };
            (Icon::Waiting, text)
        }
        Some(Hold::Working) => (Icon::Working, t!("review.send.working")),
        Some(Hold::Unknown) => (Icon::Alert, t!("review.send.unknown")),
        Some(Hold::Forgotten) => (Icon::Alert, t!("agent.forgotten", agent = agent)),
        None if session.is_unwritable() => {
            (Icon::Alert, t!("review.send.unreadable", agent = agent))
        }
        None if session.would_erase() => (Icon::Alert, t!("review.send.typed")),
        None => return None,
    };
    Some((icon, text.into_owned()))
}

impl ChangesView {
    /// Lo que lleva «Nuevo agente», si hay algo que enviar y nada en camino.
    pub fn parcel(&self) -> Option<Parcel> {
        let free = self.send.delivery.is_none();
        Parcel::of(&self.marks.comments).filter(|_| free)
    }

    /// El mensaje para `session`, si ahora se le puede enviar. Desde aquí se espera que lo reciba.
    pub fn send_to(&mut self, session: &Session) -> Option<String> {
        let agent = session.agent()?;
        if blocked(session).is_some() {
            return None;
        }
        let parcel = self.parcel()?;
        let message = parcel.message.clone();
        let mut delivery = Delivery::new(Some(session.id), 0, parcel);
        delivery.received = delivery.times(session.id, agent);
        self.send.unconfirmed.clear();
        self.send.delivery = Some(delivery);
        Some(message)
    }

    /// Un agente nuevo, con número `from` o mayor, se abre con estos.
    pub fn leave_with(&mut self, parcel: Parcel, from: u64) {
        self.send.unconfirmed.clear();
        self.send.delivery = Some(Delivery::new(None, from, parcel));
    }

    /// Borra lo enviado cuando el agente ya lo tiene, y lo suelta si no llega. `resuming` son los
    /// que esperan a Git para retomarse, e `is_starting` dice si uno nuevo lo espera.
    pub fn confirm(&mut self, sessions: &[Session], resuming: &[u64], is_starting: bool) {
        let Some(delivery) = &mut self.send.delivery else {
            return;
        };
        let from = delivery.from;
        let id = delivery.to.or_else(|| {
            let found = sessions.iter().find(|session| {
                let is_it = |agent: &Agent| {
                    agent.sent().any(|text| delivery.parcel.is_in(text))
                        || agent
                            .opening()
                            .is_some_and(|text| delivery.parcel.is_in(text))
                        || delivery.times(session.id, agent) > 0
                };
                session.id >= from && session.agent().is_some_and(is_it)
            });
            found.map(|session| session.id)
        });
        delivery.to = id;
        let session = sessions.iter().find(|session| Some(session.id) == id);
        let Some((session, agent)) = session.and_then(|it| Some((it, it.agent()?))) else {
            if id.is_none() && is_starting {
                // Mientras espera a Git, el plazo no corre.
                delivery.since = Instant::now();
            } else {
                self.send.delivery = None;
            }
            return;
        };
        // Mientras se retoma, lo que se ve es lo de antes.
        let is_open = !resuming.contains(&session.id) && !agent.is_reopening();
        let has_begun = is_open
            && agent
                .begun()
                .is_some_and(|text| delivery.parcel.is_in(text));
        if has_begun || delivery.times(session.id, agent) > delivery.received {
            self.marks.comments.delivered(&delivery.parcel.sent);
            self.send.delivery = None;
            // Lo elegido a mano valía para este envío.
            self.send.chosen = None;
        } else if resuming.contains(&session.id)
            || agent.is_reopening()
            || session.hold() == Some(Hold::Waiting)
        {
            delivery.since = Instant::now();
        } else if !agent.terminal.is_running() || delivery.since.elapsed() >= CONFIRM {
            self.send.unconfirmed = delivery.parcel.sent.iter().map(|(id, _)| *id).collect();
            self.send.delivery = None;
        }
    }
}

/// El pie: el motivo, a quién y el botón.
pub struct Footer {
    target: Option<Target>,
    current: String,
    reason: Option<(Icon, String)>,
    enabled: bool,
    button: String,
    list: f32,
    /// El motivo no cabe junto al botón y va arriba.
    above: Option<f32>,
}

impl Footer {
    pub fn new(
        ui: &Ui,
        view: &mut ChangesView,
        sessions: &[Session],
        seen: &[Seen],
        is_narrow: bool,
    ) -> Option<Self> {
        let count = view.marks.comments.added().len();
        if count == 0 {
            view.send.forget(sessions);
            return None;
        }
        let target = view.send.target(&view.marks.comments, sessions, seen);
        let chosen = sessions
            .iter()
            .find(|it| target == Some(Target::Agent(it.id)));
        let current = match target {
            Some(Target::New) => t!("work.new_agent").into_owned(),
            _ => chosen.map_or_else(|| t!("review.send.pick").into_owned(), Session::title),
        };
        let is_sending = view.send.delivery.is_some();
        let gone = || (Icon::Alert, t!("review.send.gone").into_owned());
        let why = match chosen {
            _ if is_sending => Some((Icon::Working, t!("review.send.sending").into_owned())),
            _ if target.is_none() => Some(gone()),
            Some(session) => blocked(session),
            None => None,
        };
        let enabled = why.is_none();
        let mut added = view.marks.comments.added().iter();
        let is_unconfirmed = added.any(|it| view.send.unconfirmed.contains(&it.id));
        let reason = why.or_else(|| {
            let text = is_unconfirmed.then(|| t!("review.send.unconfirmed").into_owned());
            text.map(|text| (Icon::Alert, text))
        });
        let button = i18n::count("review.send.button", count);
        let list = LIST[usize::from(is_narrow)];
        let width = ui.available_width();
        let controls = style::width_of(ui, &[&button]) + list + 2.0 * GAP + label_width(ui);
        let above = reason.as_ref().and_then(|(_, text)| {
            let fits = MARK + style::text_width(ui, text) + GAP <= width - controls;
            (!fits).then(|| {
                let font = FontId::proportional(14.0);
                let text = text.clone();
                let galley = ui
                    .painter()
                    .layout(text, font, colors().strong, width - MARK);
                galley.size().y.max(16.0)
            })
        });
        Some(Self {
            target,
            current,
            reason,
            enabled,
            button,
            list,
            above,
        })
    }

    pub fn height(&self) -> f32 {
        let above = self.above.map_or(0.0, |height| height + 6.0);
        above + 36.0
    }

    pub fn show(
        self,
        ui: &mut Ui,
        view: &mut ChangesView,
        sessions: &[Session],
        actions: &mut Vec<Action>,
    ) {
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(GAP, 6.0);
            if self.above.is_some()
                && let Some(reason) = &self.reason
            {
                ui.horizontal_top(|ui| said(ui, reason));
            }
            let width = ui.available_width();
            ui.horizontal(|ui| {
                ui.set_height(36.0);
                let start = ui.cursor().left();
                if self.above.is_none()
                    && let Some(reason) = &self.reason
                {
                    said(ui, reason);
                }
                let to = t!("review.send.to");
                let controls =
                    style::width_of(ui, &[&self.button]) + self.list + 2.0 * GAP + label_width(ui);
                let used = ui.cursor().left() - start;
                ui.add_space((width - used - controls).max(0.0));
                ui.label(&*to);
                self.list_of_agents(ui, view, sessions);
                if style::primary(ui, self.enabled, self.button.clone()).clicked() {
                    let to = match self.target {
                        Some(Target::Agent(id)) => Some(id),
                        _ => None,
                    };
                    actions.push(Action::SendComments(to));
                }
            });
        });
    }

    fn list_of_agents(&self, ui: &mut Ui, view: &mut ChangesView, sessions: &[Session]) {
        let open = Id::unique("destinos-abiertos");
        let was_open: bool = ui.data(|data| data.get_temp(open).unwrap_or(false));
        let mut chosen = None;
        let mut is_open = false;
        let look = Closed::Several(self.list);
        let list = style::list(ui, "destino", look, &*self.current, |ui| {
            is_open = true;
            chosen = options(ui, sessions, self.target, !was_open);
        });
        let name = format!("{}: {}", t!("review.send.to"), self.current);
        style::name(&list, Role::ComboBox, &name);
        ui.data_mut(|data| data.insert_temp(open, is_open));
        let escaped = is_open && ui.input(|input| input.key_pressed(egui::Key::Escape));
        if escaped || chosen.is_some() {
            list.request_focus();
        }
        if let Some(target) = chosen {
            if self.target != Some(target) {
                view.send.unconfirmed.clear();
            }
            view.send.chosen = Some((target, true));
            ui.ctx().request_repaint();
        }
    }
}

fn label_width(ui: &Ui) -> f32 {
    style::text_width(ui, &t!("review.send.to"))
}

fn said(ui: &mut Ui, (icon, text): &(Icon, String)) {
    icon.show(ui);
    ui.add(egui::Label::new(style::strong(text)).wrap());
}

/// Los agentes abiertos y, al final, uno nuevo. Responde cuál se eligió.
fn options(
    ui: &mut Ui,
    sessions: &[Session],
    current: Option<Target>,
    is_new: bool,
) -> Option<Target> {
    ui.set_min_width(OPTIONS);
    ui.spacing_mut().item_spacing.y = 2.0;
    let mut chosen = None;
    let mut choose = |ui: &mut Ui, response: Response, target| {
        // Al abrirla, el teclado queda en lo elegido.
        if is_new && current == Some(target) {
            response.request_focus();
        }
        if response.clicked() {
            chosen = Some(target);
            ui.close();
        }
    };
    let room = (ui.ctx().content_rect().height() - 180.0).max(120.0);
    egui::ScrollArea::vertical()
        .id_salt("destinos")
        .max_height(room)
        .show(ui, |ui| {
            for session in sessions.iter().filter(|it| it.agent().is_some()) {
                let target = Target::Agent(session.id);
                let title = session.title();
                let detail = format!("{}, {}", session.named_state(), session.place());
                let row = sidebar::Row {
                    icon: Some(session.icon()),
                    title: &title,
                    detail: &detail,
                    warning: None,
                    on: current == Some(target),
                    height: 44.0,
                };
                let response = row.show(ui, ("destino", session.id));
                choose(ui, response, target);
            }
            if sessions.iter().any(|it| it.agent().is_some()) {
                style::rule(ui);
            }
            let name = t!("work.new_agent");
            let mark = |painter: &Painter, rect: Rect| {
                Icon::Add.paint(painter, rect, colors().text);
            };
            let on = current == Some(Target::New);
            let response = sidebar::menu_row(ui, mark, &name, colors().strong, "", on);
            response.widget_info(|| {
                let label = format!("{name}, {}", t!("review.send.to"));
                WidgetInfo::selected(Role::Button, true, on, label)
            });
            choose(ui, response, Target::New);
        });
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_conversation_is_searched_again_only_when_it_changes() {
        let parcel = Parcel {
            message: "cambia esto".into(),
            squeezed: "cambiaesto".into(),
            sent: Vec::new(),
            blocks: Vec::new(),
        };
        let prompt = |text: &str| Block::Prompt(text.into());
        let mut received = Received::default();
        let mut blocks = vec![prompt("otra cosa"), prompt("fin")];
        assert_eq!(received.times(&parcel, &blocks), 0);
        // Con el mismo largo y el mismo final, no se vuelve a mirar.
        blocks[0] = prompt("cambia\testo");
        assert_eq!(received.times(&parcel, &blocks), 0);
        blocks.push(prompt("más"));
        assert_eq!(received.times(&parcel, &blocks), 1);
        // Un pedido que reemplaza al último deja el mismo largo.
        blocks[2] = prompt("cambia esto");
        assert_eq!(received.times(&parcel, &blocks), 2);
    }
}
