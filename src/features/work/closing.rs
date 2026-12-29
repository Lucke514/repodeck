//! Las preguntas antes de cerrar o reiniciar algo.

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{Context, FontId, RichText, Ui};
use rust_i18n::t;

use super::{Desk, Session};
use crate::core::i18n;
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Keep,
    Close,
}

/// Nombra lo que se interrumpe y pregunta. `workspace`, si se cierra uno.
pub fn dialog(ctx: &Context, busy: &[&Session], workspace: Option<&str>) -> Option<Answer> {
    let modal = style::modal(ctx, "cerrar", 440.0, |ui| {
        let count = i18n::count("closing.title", busy.len());
        heading(
            ui,
            match workspace {
                Some(name) => t!("closing.title_in", title = count, name = name).into_owned(),
                None => count,
            },
        );
        for session in busy {
            ui.horizontal(|ui| {
                session.icon().show(ui);
                ui.label(style::strong(session.title()));
                ui.label(session.state().to_lowercase());
            });
        }
        ui.add_space(4.0);
        ui.label(t!("closing.detail"));
        ui.add_space(4.0);
        style::trailing(ui, |ui| {
            let keep = style::primary(ui, true, t!("closing.keep"));
            if keep.clicked() {
                return Some(Answer::Keep);
            }
            let close = style::danger(ui, t!("closing.close"));
            close.clicked().then_some(Answer::Close)
        })
    });
    let dismissed = modal.should_close().then_some(Answer::Keep);
    modal.inner.or(dismissed)
}

/// Reiniciar para usar la versión nueva corta lo que esté abierto, de todos los workspaces.
pub fn update(ctx: &Context, desks: &[Desk]) -> Option<Answer> {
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
}

/// Cómo reiniciar un agente. `over` es lo elegido: empezar de cero o seguir.
pub fn restart(ctx: &Context, session: &Session, over: &mut bool) -> Option<Restart> {
    let modal = style::modal(ctx, "reiniciar", 480.0, |ui| {
        heading(ui, t!("restart.title", name = session.title()).into_owned());
        let provider = session.agent().map(AgentSession::provider);
        let agent = provider.map_or("", |provider| provider.short_name());
        let blank = session.reopens_blank();
        // Sin conversación que retomar no hay nada que elegir.
        if blank {
            *over = true;
            ui.label(t!("restart.unknown"));
        } else {
            let (same, new) = (t!("restart.same"), t!("restart.new"));
            let detail = match provider.is_none_or(reports_settings) {
                true => t!("restart.same_detail", agent = agent),
                false => t!("restart.same_detail_chosen", agent = agent),
            };
            if style::option(ui, !*over, &same, &detail).clicked() {
                *over = false;
            }
            if style::option(ui, *over, &new, &t!("restart.new_detail")).clicked() {
                *over = true;
            }
        }
        let (kept, cut) = if blank {
            (t!("restart.unknown_keeps"), t!("restart.same_cuts"))
        } else if *over {
            let cut = t!("restart.new_cuts", agent = agent);
            (t!("restart.new_keeps"), cut)
        } else {
            (t!("restart.same_keeps"), t!("restart.same_cuts"))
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
                ui.label(line);
            });
        }
        ui.add_space(4.0);
        style::trailing(ui, |ui| {
            let apply = style::primary(ui, true, t!("agent.restart")).clicked();
            let cancel = style::secondary(ui, t!("confirm.cancel")).clicked();
            match (apply, cancel) {
                (true, _) if *over => Some(Restart::StartOver),
                (true, _) => Some(Restart::Resume),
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
