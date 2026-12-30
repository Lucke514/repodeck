//! Una sesión a la vista: su encabezado, su terminal y, si se cortó, qué hacer.

use std::borrow::Cow;

use eframe::egui::{self, Align, Id, Layout, Popup, ProgressBar, RichText, TextWrapMode, Ui, vec2};
use rust_i18n::t;

use super::{Desk, Session, check_results, conversation, settings};
use crate::core::provider::Provider;
use crate::features::action::{Action, AgentAction, Closing, NavAction};
use crate::services::agent::readiness::{Readiness, Statuses, dotted};
use crate::services::agent::{Activity, Catalogs, Session as AgentSession};
use crate::ui::icons::Icon;
use crate::ui::style;
use crate::ui::theme::colors;

/// Cómo se está mirando.
pub struct Look<'a> {
    pub readiness: &'a Statuses,
    /// En falso si hay una ventana encima.
    pub interactive: bool,
    /// Es una de las dos mitades.
    pub is_half: bool,
    /// Con cuáles se puede ver a la vez. Vacío si no hay o no caben.
    pub others: &'a [Other],
}

/// Otro agente, para elegirlo.
pub struct Other {
    pub id: u64,
    pub title: String,
    pub place: String,
}

/// El control que tiene el teclado cuando se le escribe a un agente.
pub fn keyboard(id: u64) -> Id {
    Id::unique(("terminal", id))
}

pub fn show(
    ui: &mut Ui,
    desk: &mut Desk,
    id: u64,
    catalogs: &Catalogs,
    look: &Look<'_>,
    actions: &mut Vec<Action>,
) {
    let Some(session) = desk.session(id) else {
        return;
    };
    let branch = session.repo.as_deref().and_then(|repo| desk.branch(repo));
    let branch = branch.map(ToString::to_string);
    let place = match &branch {
        _ if look.is_half => format!("{}, {}", desk.workspace.name(), session.named_place()),
        Some(branch) => {
            let place = session.named_place();
            t!("agent.place", place = place, branch = branch).into_owned()
        }
        None => session.named_place(),
    };
    let Some(session) = desk.sessions.iter_mut().find(|session| session.id == id) else {
        return;
    };
    let icon = check_results::icon(&desk.checks, session);
    header(ui, (session, icon), (&place, catalogs), look, actions);
    check_results::banner(ui, &desk.checks, session, actions);
    ended(ui, session, actions);
    conversation::demand(ui, session, look.is_half);
    let has_conversation = session.agent().is_some_and(AgentSession::has_conversation);
    if has_conversation && !session.chat.shows_terminal(look.is_half) {
        let scene = conversation::Scene {
            keyboard: keyboard(id),
            interactive: look.interactive,
            branch: branch.as_deref(),
        };
        if let Some(prompt) = conversation::show(ui, session, &scene) {
            actions.push(Action::Agent(AgentAction::ResumeWith(id, prompt)));
        }
        return;
    }
    egui::CentralPanel::no_frame().show(ui, |ui| {
        let terminal = session.terminal_mut();
        terminal.show(ui, keyboard(id), look.interactive);
    });
}

fn header(
    ui: &mut Ui,
    (session, icon): (&mut Session, Icon),
    (place, catalogs): (&str, &Catalogs),
    look: &Look<'_>,
    actions: &mut Vec<Action>,
) {
    let frame = egui::Frame::new()
        .fill(colors().panel)
        .inner_margin(egui::Margin::symmetric(
            if look.is_half { 16 } else { 20 },
            12,
        ));
    let id = Id::unique(("encabezado", session.id));
    let size = if look.is_half { 16.0 } else { 18.0 };
    egui::Panel::top(id).frame(frame).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                buttons(ui, session, look, actions);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    icon.show(ui);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        let title = RichText::new(session.title())
                            .size(size)
                            .color(colors().strong);
                        let line = |text| egui::Label::new(text).wrap_mode(TextWrapMode::Truncate);
                        ui.add(line(title));
                        ui.add(line(RichText::new(place)));
                    });
                });
            });
        });
        let (id, activity) = (session.id, session.reported());
        let chat = &mut session.chat;
        if let super::Work::Agent(agent) = &session.work {
            facts(ui, (id, agent), catalogs, chat, look.is_half, actions);
            if activity == Activity::Open && agent.terminal.is_running() {
                old_version(ui, agent, look.readiness, actions);
            }
        }
    });
}

fn buttons(ui: &mut Ui, session: &Session, look: &Look<'_>, actions: &mut Vec<Action>) {
    let id = session.id;
    if look.is_half {
        let name = t!("agent.unpair", title = session.title());
        if Icon::Close.button(ui, &name).clicked() {
            actions.push(Action::Nav(NavAction::Unpair(id)));
        }
    }
    let running = session.terminal().is_running();
    if session.agent().is_none() || !running {
        if look.is_half {
            return;
        }
        if style::secondary(ui, t!("work.close")).clicked() {
            actions.push(Action::Nav(NavAction::Close(Closing::Session(id))));
        }
        pair(ui, look.others, actions);
        return;
    }
    if !look.is_half && style::secondary(ui, t!("agent.stop")).clicked() {
        actions.push(Action::Agent(AgentAction::Stop(id)));
    }
    let restart = style::secondary(ui, t!("agent.restart"));
    if restart.clicked() {
        actions.push(Action::Agent(AgentAction::AskRestart(id, Some(restart.id))));
    }
    pair(ui, look.others, actions);
}

/// Elige con cuál verlo a la vez.
fn pair(ui: &mut Ui, others: &[Other], actions: &mut Vec<Action>) {
    if others.is_empty() {
        return;
    }
    let button = style::secondary(ui, t!("agent.pair"));
    Popup::menu(&button).show(|ui| {
        for other in others {
            let text = format!("{}. {}", other.title, other.place);
            if ui.button(text).clicked() {
                actions.push(Action::Nav(NavAction::Pair(other.id)));
            }
        }
    });
}

/// El modelo, el esfuerzo, los permisos y el contexto usado.
fn facts(
    ui: &mut Ui,
    (id, agent): (u64, &AgentSession),
    catalogs: &Catalogs,
    chat: &mut conversation::Chat,
    is_half: bool,
    actions: &mut Vec<Action>,
) {
    let current = agent.current();
    // Mientras el agente no lo diga ni la persona lo elija, no se inventa.
    let unknown = || t!("settings.unknown").into_owned();
    let model = match &agent.facts().model {
        Some(model) => model.name.clone(),
        None => current.model.as_deref().map_or_else(unknown, |id| {
            let provider = agent.provider();
            settings::model(provider, catalogs.of(provider), id)
        }),
    };
    let running = agent.terminal.is_running();
    // El nombre del modelo de Antigravity ya dice el esfuerzo.
    let is_in_model = agent.provider() == Provider::Antigravity && current.model.is_some();
    let effort = current.effort.map(settings::effort);
    let mode = current.mode.map(settings::mode);
    if is_half {
        let effort = effort.map(|effort| t!("agent.effort", effort = effort.to_lowercase()));
        let rest = [effort.map(Into::into), mode.map(|mode| mode.to_lowercase())];
        let rest = rest.into_iter().flatten();
        let all: Vec<_> = std::iter::once(model).chain(rest).collect();
        // Si no se sabe nada de él, «de siempre» solo no se entiende.
        let name = if all == [unknown()] {
            t!("settings.model").into_owned()
        } else {
            String::new()
        };
        let button = ui.add_enabled_ui(running, |ui| style::selector(ui, &name, &all.join(", ")));
        if button.inner.clicked() {
            actions.push(Action::Agent(AgentAction::AskSettings(id)));
        }
        notes(ui, id, agent, actions);
        return;
    }
    let effort = (!is_in_model).then(|| {
        let effort = effort.unwrap_or_else(unknown);
        (t!("settings.effort_title"), effort)
    });
    let settings: Vec<_> = [
        Some((t!("settings.model"), model)),
        effort,
        Some((t!("settings.mode_title"), mode.unwrap_or_else(unknown))),
    ]
    .into_iter()
    .flatten()
    .collect();
    let used = agent.facts().context;
    let mut row = |ui: &mut Ui, settings: &[(Cow<'_, str>, String)]| {
        for (name, value) in settings {
            let button = ui.add_enabled_ui(running, |ui| style::selector(ui, name, value));
            if button.inner.clicked() {
                actions.push(Action::Agent(AgentAction::AskSettings(id)));
            }
        }
    };
    let mut rest = |ui: &mut Ui| {
        if let Some(used) = used {
            context(ui, used);
        }
        if agent.has_conversation() {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                conversation::views(ui, chat);
            });
        }
    };
    let gap = ui.spacing().item_spacing.x;
    let widths: Vec<_> = settings
        .iter()
        .map(|(name, value)| style::selector_widths(ui, name, value))
        .collect();
    let whole: f32 = widths.iter().map(|[whole, _]| whole + gap).sum();
    let context = used.map_or(0.0, |used| context_width(ui, used) + gap);
    let views = agent
        .has_conversation()
        .then(|| conversation::views_width(ui));
    let tail = context + views.unwrap_or_default();
    let room = ui.available_width();
    if whole + tail <= room {
        line(ui, |ui| {
            row(ui, &settings);
            rest(ui);
        });
    } else {
        // Con el contexto abajo no queda lugar para los permisos: arriba se cortan si alcanza.
        let above = fitting(&widths, room, gap, used.is_some());
        let below: f32 = widths[above..].iter().map(|[whole, _]| whole + gap).sum();
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            line(ui, |ui| row(ui, &settings[..above]));
            if below + tail <= room {
                line(ui, |ui| {
                    row(ui, &settings[above..]);
                    rest(ui);
                });
            } else {
                ui.horizontal_wrapped(|ui| row(ui, &settings[above..]));
                line(ui, rest);
            }
        });
    }
    notes(ui, id, agent, actions);
}

/// Cuántos caben en una fila de ancho `room`, al menos uno. Cada uno trae lo que ocupa completo y lo
/// menos que puede ocupar. El último se puede cortar si `can_cut`.
fn fitting(widths: &[[f32; 2]], room: f32, gap: f32, can_cut: bool) -> usize {
    let mut used = 0.0;
    for (index, [whole, least]) in widths.iter().enumerate() {
        let is_last = index + 1 == widths.len();
        let needed = if is_last && can_cut { least } else { whole };
        if index > 0 && used + needed > room {
            return index;
        }
        used += whole + gap;
    }
    widths.len()
}

/// Una fila de controles, centrados entre sí.
fn line(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    const HEIGHT: f32 = 34.0;
    let size = vec2(ui.available_width(), HEIGHT);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), content);
}

/// Lo que hay que saber de sus ajustes.
fn notes(ui: &mut Ui, id: u64, agent: &AgentSession, actions: &mut Vec<Action>) {
    if agent.pending().is_some() {
        ui.horizontal(|ui| {
            let name = agent.provider().short_name();
            ui.label(t!("agent.pending", agent = name));
            if style::quiet(ui, t!("agent.cancel_change")).clicked() {
                actions.push(Action::Agent(AgentAction::CancelChange(id)));
            }
        });
    } else if agent.is_unmet() {
        let name = agent.provider().name();
        ui.colored_label(colors().warn, t!("agent.unmet", agent = name));
    }
    if let Some(warning) = &agent.warning {
        ui.colored_label(colors().error, warning);
    }
}

/// Una versión antigua no informa su estado: se dice cuál hace falta.
fn old_version(ui: &mut Ui, agent: &AgentSession, readiness: &Statuses, actions: &mut Vec<Action>) {
    let provider = agent.provider();
    let Some(Readiness::Outdated { found, needed }) = readiness.of(provider) else {
        return;
    };
    let (name, found, needed) = (provider.name(), dotted(found), dotted(needed));
    let text = t!(
        "readiness.silent",
        agent = name,
        found = found,
        needed = needed
    );
    let update = t!("agent_update.update");
    let room = style::width_of(ui, &[&update]);
    let content = |ui: &mut Ui| {
        let text = RichText::new(text).color(colors().warn);
        ui.add(egui::Label::new(text).wrap());
    };
    style::entry(ui, room, content, |ui| {
        let button = style::secondary(ui, update.clone());
        style::named_for(&button, &update, provider.name());
        if button.clicked() {
            actions.push(Action::UpdateAgent(provider, button.id));
        }
    });
}

/// El ancho de la barra del contexto usado.
const BAR: f32 = 72.0;

fn context_width(ui: &Ui, used: u8) -> f32 {
    let texts = [t!("agent.context").into_owned(), format!("{used}%")];
    let texts = texts.map(|text| style::text_width(ui, &text));
    texts.iter().sum::<f32>() + BAR + 2.0 * ui.spacing().item_spacing.x
}

fn context(ui: &mut Ui, used: u8) {
    ui.label(t!("agent.context"));
    let bar = ProgressBar::new(f32::from(used) / 100.0)
        .desired_width(BAR)
        .desired_height(6.0)
        .fill(colors().busy);
    style::own_fills(ui, |ui| ui.add(bar));
    let (text, hint) = (format!("{used}%"), t!("agent.context_hint"));
    ui.label(text).on_hover_text(hint);
}

/// Lo que se puede hacer con un agente que ya no sigue.
fn ended(ui: &mut Ui, session: &Session, actions: &mut Vec<Action>) {
    let Some(agent) = session.agent() else {
        return;
    };
    let activity = session.activity();
    if session.is_reopening() || !matches!(activity, Activity::Cut | Activity::Closed) {
        return;
    }
    let forgotten = agent.is_forgotten();
    let limit = agent.limit();
    let is_limited = limit.is_some();
    let title = match activity {
        _ if is_limited => t!("agent.was_limited", agent = agent.provider().name()),
        Activity::Cut => t!("agent.was_cut"),
        _ => t!("agent.was_closed"),
    };
    let detail = if forgotten {
        let name = agent.provider().name();
        let mut text = t!("agent.forgotten", agent = name).into_owned();
        if session.repo.is_some() {
            text = format!("{text} {}", t!("agent.start_new_with", agent = name));
        }
        text
    } else {
        let reason = limit
            .or_else(|| {
                (activity == Activity::Cut)
                    .then(|| agent.reason())
                    .flatten()
            })
            .filter(|text| !text.is_empty());
        let saved = agent
            .can_resume()
            .then(|| t!("agent.is_saved").into_owned());
        let reason = reason.map(|text| match text.ends_with(['.', '!', '?', '…']) {
            true => text,
            false => text + ".",
        });
        let parts: Vec<_> = [reason, saved].into_iter().flatten().collect();
        parts.join(" ")
    };
    let frame = egui::Frame::new()
        .fill(colors().panel)
        .inner_margin(egui::Margin::symmetric(20, 14));
    let id = Id::unique(("cortada", session.id));
    egui::Panel::bottom(id).frame(frame).show(ui, |ui| {
        let id = session.id;
        let can_resume = agent.can_resume() && !forgotten;
        let forgettable = agent.id().filter(|_| forgotten);
        let resume = match is_limited {
            true => t!("continue.retry"),
            false => t!("agent.resume"),
        };
        // En su límite, empezar de cero solo si no hay nada que reintentar.
        let start_over = (!is_limited || !can_resume).then(|| match forgotten {
            true => t!("agent.start_new"),
            false => t!("agent.start_over"),
        });
        // Para el límite que no se reconoce, cuando ya no se puede pulsar «Reiniciar».
        let other = match activity {
            _ if is_limited => Some(t!("continue.title")),
            Activity::Cut => Some(t!("restart.other")),
            // El otro no se pudo abrir: su mensaje sigue guardado.
            _ => session.kept.as_ref().map(|_| t!("restart.other")),
        };
        let names = [
            can_resume.then(|| resume.clone()),
            start_over.clone(),
            other.clone(),
            forgettable.map(|_| t!("agent.forget")),
            Some(t!("work.close")),
        ];
        let shown: Vec<_> = names.iter().flatten().map(|name| &**name).collect();
        let room = style::width_of(ui, &shown);
        let text = |ui: &mut Ui| {
            ui.horizontal(|ui| {
                session.icon().show(ui);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(style::strong(title));
                    ui.add(egui::Label::new(detail).wrap());
                });
            });
        };
        style::entry(ui, room, text, |ui| {
            if style::secondary(ui, t!("work.close")).clicked() {
                actions.push(Action::Nav(NavAction::Close(Closing::Session(id))));
            }
            if let Some(conversation) = forgettable
                && style::secondary(ui, t!("agent.forget")).clicked()
            {
                actions.push(Action::Agent(AgentAction::ForgetConversation(
                    conversation.to_owned(),
                )));
                actions.push(Action::Nav(NavAction::Close(Closing::Session(id))));
            }
            if let Some(text) = start_over
                && style::secondary(ui, text).clicked()
            {
                actions.push(Action::Agent(AgentAction::StartOver(id)));
            }
            let mut asked = None;
            // En su límite, seguir con otro es lo principal y va al final.
            if !is_limited && let Some(text) = other.clone() {
                asked = Some(style::secondary(ui, text));
            }
            if can_resume {
                let button = match is_limited {
                    true => style::secondary(ui, resume),
                    false => style::primary(ui, true, resume),
                };
                if button.clicked() {
                    actions.push(Action::Agent(AgentAction::Resume(id)));
                }
            }
            if is_limited && let Some(text) = other {
                asked = Some(style::primary(ui, true, text));
            }
            if let Some(button) = asked.filter(egui::Response::clicked) {
                let ask = AgentAction::AskContinue(id, Some(button.id));
                actions.push(Action::Agent(ask));
            }
        });
    });
}

/// La carpeta del workspace ya no está.
pub fn gone(ui: &mut Ui, desk: &Desk) {
    egui::Frame::new().inner_margin(40).show(ui, |ui| {
        style::title(ui, t!("work.gone"));
        ui.label(t!("work.gone_detail", path = desk.workspace.root.display()));
    });
}
