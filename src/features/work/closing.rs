//! Las preguntas antes de cerrar o reiniciar algo.

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{self, Context, FontId, Label, RichText, Ui};
use rust_i18n::t;

use super::{Desk, Session};
use crate::core::i18n;
use crate::core::provider::Provider;
use crate::features::action::Closing;
use crate::services::agent::{Session as AgentSession, reports_settings};
use crate::ui::icons::Icon;
use crate::ui::style;
use crate::ui::theme::colors;

/// Lo que interrumpiría un cierre.
pub fn interrupted(desks: &[Desk], target: Closing) -> Vec<&Session> {
    let sessions = desks.iter().enumerate().flat_map(|(index, desk)| {
        let sessions = desk.sessions.iter();
        sessions.filter(move |session| match target {
            Closing::Session(id) => session.id == id,
            Closing::Workspace(closed) => closed == index,
            Closing::App | Closing::Update | Closing::Erase => true,
        })
    });
    let is_cut = |session: &&Session| match target {
        // Al actualizar cuentan también las terminales: ahí puede haber un servidor corriendo.
        Closing::Update => session.terminal().is_running(),
        _ => session.is_busy(),
    };
    sessions.filter(is_cut).collect()
}

/// Los comentarios sin enviar de un workspace: su nombre y dónde está cada uno.
pub struct Unsent {
    workspace: String,
    places: Vec<String>,
}

/// Los comentarios que se perderían con un cierre.
pub fn unsent(desks: &[Desk], target: Closing) -> Vec<Unsent> {
    let desks = desks.iter().enumerate().filter(|(index, _)| match target {
        Closing::Session(_) => false,
        Closing::Workspace(closed) => closed == *index,
        Closing::App | Closing::Update | Closing::Erase => true,
    });
    let unsent = desks.map(|(_, desk)| Unsent {
        workspace: desk.workspace.name(),
        places: desk.changes.unsent(),
    });
    unsent.filter(|it| !it.places.is_empty()).collect()
}

/// Si antes de ese cierre hay algo que preguntar.
pub fn asks(desks: &[Desk], target: Closing) -> bool {
    !interrupted(desks, target).is_empty() || !unsent(desks, target).is_empty()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Keep,
    Close,
}

/// Nombra lo que se interrumpe y lo que se pierde, y pregunta. `updating` es el agente cuyo programa
/// se está actualizando, y `workspace`, si se cierra uno.
pub fn dialog(
    ctx: &Context,
    (busy, updating): (&[&Session], Option<Provider>),
    unsent: &[Unsent],
    workspace: Option<&str>,
) -> Option<Answer> {
    // Con los lugares de los comentarios, la ventana mide 520 contando sus márgenes.
    let width = if unsent.is_empty() { 440.0 } else { 472.0 };
    let modal = style::modal(ctx, "cerrar", width, |ui| {
        let interrupts = !busy.is_empty() || updating.is_some();
        if !interrupts {
            // Con un solo workspace, el título dice cuál.
            let only = match unsent {
                [one] => Some(one.workspace.as_str()),
                _ => None,
            };
            ui.spacing_mut().item_spacing.y += 3.0;
            heading(ui, titled(comments_title(unsent), only));
            places(ui, unsent);
        } else {
            if !busy.is_empty() {
                let title = i18n::count("closing.title", busy.len());
                heading(ui, titled(title, workspace));
                for session in busy {
                    ui.horizontal(|ui| {
                        session.icon().show(ui);
                        ui.label(style::strong(session.title()));
                        ui.label(session.state().to_lowercase());
                    });
                }
                ui.add_space(4.0);
                ui.label(t!("closing.detail"));
            }
            if let Some(provider) = updating {
                let title = t!("closing.updating", agent = provider.name()).into_owned();
                if busy.is_empty() {
                    heading(ui, title);
                } else {
                    style::rule(ui);
                    ui.label(style::strong(title));
                }
                ui.colored_label(colors().warn, t!("agent_update.warning"));
            }
            also_unsent(ui, unsent);
        }
        ui.add_space(4.0);
        style::trailing(ui, |ui| {
            let (keep, close) = if !interrupts {
                let count = places_in(unsent);
                let close = i18n::count("closing.lose", count);
                (t!("confirm.cancel"), close.into())
            } else {
                (t!("closing.keep"), t!("closing.close"))
            };
            let keep = style::primary(ui, true, keep);
            // Con comentarios que perder, el teclado parte en lo que no pierde nada.
            if ui.is_sizing_pass() && !unsent.is_empty() {
                keep.request_focus();
            }
            if keep.clicked() {
                return Some(Answer::Keep);
            }
            let close = style::danger(ui, close);
            close.clicked().then_some(Answer::Close)
        })
    });
    let dismissed = modal.should_close().then_some(Answer::Keep);
    modal.inner.or(dismissed)
}

fn titled(title: String, workspace: Option<&str>) -> String {
    match workspace {
        Some(name) => t!("closing.title_in", title = title, name = name).into_owned(),
        None => title,
    }
}

fn places_in(unsent: &[Unsent]) -> usize {
    unsent.iter().map(|it| it.places.len()).sum()
}

fn comments_title(unsent: &[Unsent]) -> String {
    i18n::count("closing.comments", places_in(unsent))
}

/// Dónde está cada comentario y que se pierden.
fn places(ui: &mut Ui, unsent: &[Unsent]) {
    let room = ui.ctx().content_rect().height() * 0.3;
    let area = egui::ScrollArea::vertical()
        .id_salt("comentarios sin enviar")
        .max_height(room);
    style::scroll_in_modal(ui, area, |ui| {
        for it in unsent {
            if unsent.len() > 1 {
                ui.label(style::strong(&it.workspace));
            }
            for place in &it.places {
                ui.label(style::code(place));
            }
        }
    });
    ui.add_space(4.0);
    ui.label(i18n::count("closing.lost", places_in(unsent)));
}

/// Los comentarios, dentro de una pregunta que ya es por otra cosa.
fn also_unsent(ui: &mut Ui, unsent: &[Unsent]) {
    if unsent.is_empty() {
        return;
    }
    style::rule(ui);
    ui.label(style::strong(comments_title(unsent)));
    places(ui, unsent);
}

/// Reiniciar para usar la versión nueva corta lo que esté abierto, de todos los workspaces.
pub fn update(ctx: &Context, desks: &[Desk], unsent: &[Unsent]) -> Option<Answer> {
    let open = |desks| interrupted(desks, Closing::Update);
    let modal = style::modal(ctx, "actualizar", 480.0, |ui| {
        heading(ui, t!("update.confirm.title").into_owned());
        let all = open(desks);
        ui.label(match all.len() {
            1 => t!("update.confirm.cuts_one", open = count(&all)),
            _ => t!("update.confirm.cuts_many", open = count(&all)),
        });
        ui.add_space(4.0);
        for desk in desks {
            let sessions = open(std::slice::from_ref(desk));
            if sessions.is_empty() {
                continue;
            }
            let has = |icon: Icon| sessions.iter().any(|session| session.icon() == icon);
            let icons = [Icon::Waiting, Icon::Working];
            let icon = icons.into_iter().find(|icon| has(*icon));
            ui.horizontal(|ui| {
                icon.unwrap_or_else(|| sessions[0].icon()).show(ui);
                ui.label(style::strong(desk.workspace.name()));
                style::trailing(ui, |ui| ui.label(count(&sessions)));
            });
        }
        ui.add_space(4.0);
        ui.label(t!("update.confirm.body"));
        also_unsent(ui, unsent);
        ui.add_space(4.0);
        style::trailing(ui, |ui| {
            let stay = style::primary(ui, true, t!("update.confirm.stay")).clicked();
            let restart = style::danger(ui, t!("update.confirm.restart")).clicked();
            match (stay, restart) {
                (true, _) => Some(Answer::Keep),
                (_, true) => Some(Answer::Close),
                _ => None,
            }
        })
    });
    let dismissed = modal.should_close().then_some(Answer::Keep);
    modal.inner.or(dismissed)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Restart {
    Cancel,
    Resume,
    StartOver,
    Other,
}

/// Lo elegido para reiniciar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum How {
    /// Seguir la misma conversación.
    #[default]
    Same,
    /// Empezar de cero.
    Over,
    /// Con otro agente.
    Other,
}

/// Cómo reiniciar un agente.
pub fn restart(ctx: &Context, session: &Session, how: &mut How) -> Option<Restart> {
    let modal = style::modal(ctx, "reiniciar", 480.0, |ui| {
        heading(ui, t!("restart.title", name = session.title()).into_owned());
        let provider = session.agent().map(AgentSession::provider);
        let agent = provider.map_or("", |provider| provider.short_name());
        let blank = session.reopens_blank();
        // Sin conversación que retomar no se puede seguir la misma.
        if blank && *how == How::Same {
            *how = How::Over;
        }
        if blank {
            ui.label(t!("restart.unknown"));
        }
        let same = t!("restart.same");
        let same_detail = match provider.is_none_or(reports_settings) {
            true => t!("restart.same_detail", agent = agent),
            false => t!("restart.same_detail_chosen", agent = agent),
        };
        let new_detail = match blank {
            true => t!("restart.unknown_detail"),
            false => t!("restart.new_detail"),
        };
        let others = Provider::ALL.into_iter();
        let mut others = others.filter(|other| Some(*other) != provider);
        let mut name = || others.next().map_or("", Provider::name);
        let other_detail = t!("restart.other_detail", first = name(), second = name());
        let options = [
            (!blank).then_some((How::Same, same, same_detail)),
            Some((How::Over, t!("restart.new"), new_detail)),
            Some((How::Other, t!("restart.other"), other_detail)),
        ];
        for (option, text, detail) in options.into_iter().flatten() {
            if style::option(ui, *how == option, &text, &detail).clicked() {
                *how = option;
            }
        }
        let can_resume = session.agent().is_some_and(AgentSession::can_resume);
        let (kept, cut) = match *how {
            How::Same => (t!("restart.same_keeps"), t!("restart.same_cuts")),
            How::Over if blank => (t!("restart.unknown_keeps"), t!("restart.same_cuts")),
            How::Over => {
                let cut = t!("restart.new_cuts", agent = agent);
                (t!("restart.new_keeps"), cut)
            }
            How::Other if can_resume => {
                let name = provider.map_or("", Provider::name);
                let kept = t!("restart.other_keeps", agent = name);
                (kept, t!("restart.other_cuts"))
            }
            How::Other => (t!("restart.unknown_keeps"), t!("restart.other_cuts")),
        };
        for (icon, title, text) in [
            (Icon::Ready, t!("restart.keeps"), kept),
            (Icon::Error, t!("restart.cuts"), cut),
        ] {
            ui.horizontal_top(|ui| {
                icon.show(ui);
                let mut line = LayoutJob::default();
                line.wrap.max_width = ui.available_width();
                let font = FontId::proportional(14.0);
                let format = |color| TextFormat::simple(font.clone(), color);
                line.append(&title, 0.0, format(colors().strong));
                line.append(&text, 4.0, format(colors().text));
                ui.add(Label::new(line).wrap());
            });
        }
        ui.add_space(4.0);
        style::trailing(ui, |ui| {
            let apply = match *how {
                How::Other => t!("restart.other_apply"),
                How::Same | How::Over => t!("agent.restart"),
            };
            let apply = style::primary(ui, true, apply).clicked();
            let cancel = style::secondary(ui, t!("confirm.cancel")).clicked();
            match (apply, cancel) {
                (true, _) => Some(match *how {
                    How::Same => Restart::Resume,
                    How::Over => Restart::StartOver,
                    How::Other => Restart::Other,
                }),
                (_, true) => Some(Restart::Cancel),
                _ => None,
            }
        })
    });
    let dismissed = modal.should_close().then_some(Restart::Cancel);
    modal.inner.or(dismissed)
}

fn heading(ui: &mut Ui, text: String) {
    ui.label(RichText::new(text).size(22.0).color(colors().strong));
    ui.add_space(2.0);
}

/// «4 agentes y 1 terminal».
fn count(open: &[&Session]) -> String {
    let agents = open.iter().filter(|session| session.agent().is_some());
    let agents = agents.count();
    let terminals = open.len() - agents;
    let agents_text = i18n::count("update.confirm.agents", agents);
    let terminals_text = i18n::count("update.confirm.terminals", terminals);
    match (agents, terminals) {
        (0, _) => terminals_text,
        (_, 0) => agents_text,
        _ => t!(
            "update.confirm.both",
            agents = agents_text,
            terminals = terminals_text
        )
        .into_owned(),
    }
}
