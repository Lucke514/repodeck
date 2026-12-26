//! Un repo del workspace.

use eframe::egui::{self, Align, Layout, RichText, Ui};
use rust_i18n::t;

use super::Desk;
use crate::core::git::RepoState;
use crate::features::action::{Action, AgentAction};
use crate::ui::style;
use crate::ui::theme::colors;

pub fn show(ui: &mut Ui, desk: &Desk, name: &str, actions: &mut Vec<Action>) {
    let Some(repo) = desk.repo(name) else {
        return;
    };
    let frame = egui::Frame::new()
        .fill(colors().panel)
        .inner_margin(egui::Margin::symmetric(20, 12));
    egui::Panel::top("repo").frame(frame).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(RichText::new(name).size(18.0).color(colors().strong));
                ui.label(desk.branch(name).unwrap_or(&repo.url));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if matches!(desk.states.get(name), Some(RepoState::Missing)) {
                    return;
                }
                if style::primary(ui, true, t!("work.new_agent")).clicked() {
                    actions.push(Action::Agent(AgentAction::AskNew(Some(name.to_owned()))));
                }
                if style::secondary(ui, t!("repo.open_terminal")).clicked() {
                    actions.push(Action::Agent(AgentAction::StartShell(
                        desk.workspace.path_of(repo),
                    )));
                }
            });
        });
    });
}
