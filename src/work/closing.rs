//! Las preguntas antes de cerrar o reiniciar algo.

use eframe::egui::{Context, RichText, Ui};
use rust_i18n::t;

use super::{Closing, Desk, Session};
use crate::i18n;
use crate::icons::Icon;
use crate::style;
use crate::theme::colors;

/// Lo que interrumpiría un cierre.
pub fn interrupted(desks: &[Desk], target: Closing) -> Vec<&Session> {
    let sessions = desks.iter().enumerate().flat_map(|(index, desk)| {
        let sessions = desk.sessions.iter();
        sessions.filter(move |session| match target {
            Closing::Session(id) => session.id == id,
            Closing::Workspace(closed) => closed == index,
            Closing::App => true,
        })
    });
    sessions.filter(|session| session.is_busy()).collect()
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
                ui.label(session.state());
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
            let close = style::secondary(ui, t!("closing.close"));
            close.clicked().then_some(Answer::Close)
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
        let (same, new) = (t!("restart.same"), t!("restart.new"));
        if style::option(ui, !*over, &same, &t!("restart.same_detail")).clicked() {
            *over = false;
        }
        if style::option(ui, *over, &new, &t!("restart.new_detail")).clicked() {
            *over = true;
        }
        let (kept, cut) = if *over {
            (t!("restart.new_keeps"), t!("restart.new_cuts"))
        } else {
            (t!("restart.same_keeps"), t!("restart.same_cuts"))
        };
        for (icon, text) in [(Icon::Ready, kept), (Icon::Error, cut)] {
            ui.horizontal_top(|ui| {
                icon.show(ui);
                ui.add(eframe::egui::Label::new(text).wrap());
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
    ui.label(RichText::new(text).size(18.0).color(colors().strong));
    ui.add_space(2.0);
}
