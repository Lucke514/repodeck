//! Una sesión a la vista: su encabezado, su terminal y, si se cortó, qué hacer.

use eframe::egui::{self, Align, Id, Layout, ProgressBar, RichText, TextWrapMode, Ui};
use rust_i18n::t;

use super::{Action, Closing, Desk, Session, settings};
use crate::claude::{self, Activity};
use crate::style;
use crate::theme::colors;

/// `interactive` en falso si hay una ventana encima.
pub fn show(ui: &mut Ui, desk: &mut Desk, id: u64, interactive: bool, actions: &mut Vec<Action>) {
    let Some(session) = desk.session(id) else {
        return;
    };
    let branch = session.repo.as_deref().and_then(|repo| desk.branch(repo));
    let place = match branch {
        Some(branch) => t!("agent.place", place = session.place(), branch = branch).into_owned(),
        None => session.place(),
    };
    header(ui, session, &place, actions);
    ended(ui, session, actions);
    let Some(session) = desk.session_mut(id) else {
        return;
    };
    egui::CentralPanel::no_frame().show(ui, |ui| {
        let id = Id::unique(("terminal", id));
        session.terminal_mut().show(ui, id, interactive);
    });
}

fn header(ui: &mut Ui, session: &Session, place: &str, actions: &mut Vec<Action>) {
    let frame = egui::Frame::new()
        .fill(colors().panel)
        .inner_margin(egui::Margin::symmetric(20, 12));
    egui::Panel::top("encabezado").frame(frame).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                buttons(ui, session, actions);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    session.icon().show(ui);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        let title = RichText::new(session.title())
                            .size(18.0)
                            .color(colors().strong);
                        let line = |text| egui::Label::new(text).wrap_mode(TextWrapMode::Truncate);
                        ui.add(line(title));
                        ui.add(line(RichText::new(place)));
                    });
                });
            });
        });
        if let Some(claude) = session.claude() {
            facts(ui, session.id, claude, actions);
        }
    });
}

fn buttons(ui: &mut Ui, session: &Session, actions: &mut Vec<Action>) {
    let id = session.id;
    let running = session.terminal().is_running();
    if session.claude().is_none() || !running {
        if style::secondary(ui, t!("work.close")).clicked() {
            actions.push(Action::Close(Closing::Session(id)));
        }
        return;
    }
    if style::secondary(ui, t!("agent.stop")).clicked() {
        actions.push(Action::Stop(id));
    }
    if style::secondary(ui, t!("agent.restart")).clicked() {
        actions.push(Action::AskRestart(id));
    }
}

/// El modelo, el esfuerzo, los permisos y el contexto usado.
fn facts(ui: &mut Ui, id: u64, claude: &claude::Session, actions: &mut Vec<Action>) {
    let current = claude.current();
    // Mientras Claude Code no lo diga ni la persona lo elija, no se inventa.
    let unknown = || t!("settings.unknown").into_owned();
    let model = match &claude.facts().model {
        Some(model) => model.name.clone(),
        None => current
            .model
            .as_deref()
            .map_or_else(unknown, settings::model),
    };
    let running = claude.terminal.is_running();
    ui.horizontal_wrapped(|ui| {
        for (name, value) in [
            (t!("settings.model"), model),
            (
                t!("settings.effort_title"),
                current.effort.map_or_else(unknown, settings::effort),
            ),
            (
                t!("settings.mode_title"),
                current.mode.map_or_else(unknown, settings::mode),
            ),
        ] {
            let button = ui.add_enabled_ui(running, |ui| style::selector(ui, &name, &value));
            if button.inner.clicked() {
                actions.push(Action::AskSettings(id));
            }
        }
        if let Some(used) = claude.facts().context {
            context(ui, used);
        }
    });
    if claude.pending().is_some() {
        ui.horizontal(|ui| {
            ui.label(t!("agent.pending"));
            if style::quiet(ui, t!("agent.cancel_change")).clicked() {
                actions.push(Action::CancelChange(id));
            }
        });
    } else if claude.is_unmet() {
        ui.colored_label(colors().warn, t!("agent.unmet"));
    }
    if let Some(warning) = &claude.warning {
        ui.colored_label(colors().error, warning);
    }
}

fn context(ui: &mut Ui, used: u8) {
    ui.label(t!("agent.context"));
    let bar = ProgressBar::new(f32::from(used) / 100.0)
        .desired_width(72.0)
        .desired_height(6.0)
        .fill(colors().busy);
    ui.add(bar);
    let (text, hint) = (format!("{used}%"), t!("agent.context_hint"));
    ui.label(text).on_hover_text(hint);
}

/// Lo que se puede hacer con un agente que ya no sigue.
fn ended(ui: &mut Ui, session: &Session, actions: &mut Vec<Action>) {
    let Some(claude) = session.claude() else {
        return;
    };
    let activity = session.activity();
    if claude.is_reopening() || !matches!(activity, Activity::Cut | Activity::Closed) {
        return;
    }
    let forgotten = claude.is_forgotten();
    let title = match activity {
        Activity::Cut => t!("agent.was_cut"),
        _ => t!("agent.was_closed"),
    };
    let detail = if forgotten {
        t!("agent.forgotten").into_owned()
    } else {
        let reason = (activity == Activity::Cut)
            .then(|| claude.reason())
            .flatten();
        let saved = claude
            .has_talked()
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
    egui::Panel::bottom("cortada").frame(frame).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            session.icon().show(ui);
            ui.label(style::strong(title));
            ui.label(detail);
        });
        ui.horizontal(|ui| {
            let id = session.id;
            if style::secondary(ui, t!("work.close")).clicked() {
                actions.push(Action::Close(Closing::Session(id)));
            }
            if forgotten && style::secondary(ui, t!("agent.forget")).clicked() {
                actions.push(Action::ForgetConversation(claude.id().to_owned()));
                actions.push(Action::Close(Closing::Session(id)));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let can_resume = claude.has_talked() && !forgotten;
                if can_resume && style::primary(ui, true, t!("agent.resume")).clicked() {
                    actions.push(Action::Resume(id));
                }
                if style::secondary(ui, t!("agent.start_over")).clicked() {
                    actions.push(Action::StartOver(id));
                }
            });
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
