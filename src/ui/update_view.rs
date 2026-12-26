//! El aviso de una versión nueva y la fila con la versión en uso.

use eframe::egui::{self, Align, Button, Color32, Layout, RichText, Ui};
use rust_i18n::t;

use crate::services::update::{Failure, State, Updater};
use crate::ui::style;
use crate::ui::theme::colors;

/// Lo que pidió la persona.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Search,
    Install,
    Restart,
}

/// El botón y su avance. No dibuja nada mientras no haya una versión nueva.
pub fn notice(ui: &mut Ui, updater: &Updater) -> Option<Press> {
    let version = &updater.offer()?.version;
    let mut press = None;
    match updater.state() {
        State::Available if !updater.is_packaged() => {
            failure(
                ui,
                updater,
                Failure::FromSource,
                version,
                ui.visuals().text_color(),
            );
        }
        State::Available => {
            ui.horizontal_wrapped(|ui| {
                let button = Button::new(t!("update.available", version = version))
                    .stroke(egui::Stroke::new(1.0, colors().accent));
                if ui.add(button).clicked() {
                    press = Some(Press::Install);
                }
                changes(ui, updater);
            });
        }
        State::Downloading(percent) => {
            ui.horizontal(|ui| {
                ui.label(t!("update.downloading"));
                match percent {
                    Some(percent) => {
                        let bar = egui::ProgressBar::new(f32::from(percent) / 100.0)
                            .desired_width(72.0)
                            .text(format!("{percent}%"));
                        ui.add(bar);
                    }
                    None => {
                        ui.spinner();
                    }
                }
            });
        }
        State::Verifying => waiting(ui, &t!("update.verifying")),
        State::Ready => {
            let button = Button::new(RichText::new(t!("update.restart")).color(colors().on_accent));
            if ui.add(button.fill(colors().accent)).clicked() {
                press = Some(Press::Restart);
            }
        }
        State::Failed(reason) if !reason.while_searching() => {
            press = failure(ui, updater, reason, version, colors().error);
        }
        State::Idle | State::Searching | State::UpToDate | State::Failed(_) => {}
    }
    press
}

/// La versión en uso, con el botón para buscar otra a la derecha.
pub fn version_row(ui: &mut Ui, updater: &Updater) -> Option<Press> {
    let mut press = None;
    ui.horizontal(|ui| {
        ui.set_min_height(34.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(style::strong(format!("RepoDeck {}", updater.current())));
            match updater.state() {
                State::UpToDate => {
                    ui.label(t!("update.up_to_date"));
                }
                State::Available => {
                    ui.label(t!("update.found"));
                }
                State::Failed(reason) if reason.while_searching() => {
                    ui.label(if reason == Failure::Offline {
                        t!("update.offline")
                    } else {
                        t!("update.no_answer")
                    });
                }
                _ => {}
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let mut search = |ui: &mut Ui, text: &str| {
                if style::secondary(ui, text).clicked() {
                    press = Some(Press::Search);
                }
            };
            match updater.state() {
                State::Idle => search(ui, &t!("update.search")),
                State::Searching => waiting(ui, &t!("update.searching")),
                State::UpToDate => search(ui, &t!("update.search_again")),
                State::Failed(reason) if reason.while_searching() => {
                    search(ui, &t!("update.retry"));
                }
                // El resto lo cuenta el aviso.
                _ => {}
            }
        });
    });
    press
}

fn waiting(ui: &mut Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.spinner();
        ui.label(text);
    });
}

fn changes(ui: &mut Ui, updater: &Updater) {
    if let Some(offer) = updater.offer() {
        ui.hyperlink_to(t!("update.changes"), offer.page());
    }
}

fn failure(
    ui: &mut Ui,
    updater: &Updater,
    reason: Failure,
    version: &str,
    color: Color32,
) -> Option<Press> {
    let (title, body) = match reason {
        Failure::Interrupted => (
            t!("update.interrupted.title"),
            t!("update.interrupted.body"),
        ),
        Failure::NoSpace => (t!("update.no_space.title"), t!("update.no_space.body")),
        Failure::Untrusted => (
            t!("update.untrusted.title", version = version),
            t!("update.untrusted.body"),
        ),
        Failure::Misplaced => (t!("update.misplaced.title"), t!("update.misplaced.body")),
        Failure::ReadOnly => (t!("update.read_only.title"), t!("update.read_only.body")),
        Failure::Rolled => (
            t!("update.rolled_back.title"),
            t!("update.rolled_back.body"),
        ),
        Failure::Busy => (t!("update.busy.title"), t!("update.busy.body")),
        Failure::FromSource => (
            t!("update.from_source.title"),
            t!("update.from_source.body"),
        ),
        Failure::Offline => (t!("update.failed"), t!("update.offline")),
        Failure::NoAnswer => (t!("update.failed"), t!("update.no_answer")),
    };
    let mut press = None;
    ui.vertical(|ui| {
        ui.colored_label(color, title);
        ui.label(body);
        if reason.can_retry() {
            if ui.button(t!("update.retry")).clicked() {
                press = Some(Press::Install);
            }
        } else if reason == Failure::ReadOnly {
            if let Some(offer) = updater.offer() {
                let text = t!("update.read_only.download", version = version);
                ui.hyperlink_to(text, offer.page());
            }
        } else if reason == Failure::FromSource {
            changes(ui, updater);
        }
    });
    press
}
