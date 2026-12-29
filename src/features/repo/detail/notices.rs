//! Lo que hay que resolver o saber: choques, un commit rechazado, un error.

use eframe::egui::{self, Align, Color32, Layout, RichText, Ui, vec2};
use rust_i18n::t;

use super::{Host, Operation, RepoView, ask_agent, shown_path, text};
use crate::core::i18n;
use crate::core::review::{Operation as Halted, Review};
use crate::features::action::Action;
use crate::services::pull::Pending;
use crate::ui::style;
use crate::ui::theme::colors;

#[derive(Clone, Copy)]
enum Press {
    Undo,
    Finish,
    MarkResolved,
    Dismiss,
    Close,
    /// Un agente, con este pedido.
    Agent,
}

struct Alert {
    color: Color32,
    title: String,
    detail: String,
    /// El mensaje de un programa, tal cual.
    output: Option<String>,
    /// La última es la principal.
    buttons: Vec<(String, Press)>,
    prompt: String,
}

pub fn show(ui: &mut Ui, view: &mut RepoView, host: &Host<'_>, actions: &mut Vec<Action>) {
    let failure = view.failure.as_ref().map(|(title, why)| Alert {
        color: colors().error,
        title: title.clone(),
        detail: String::new(),
        output: Some(why.clone()),
        buttons: vec![(t!("work.close").into_owned(), Press::Close)],
        prompt: String::new(),
    });
    let stuck = view
        .found()
        .and_then(|review| alert(review, view.pending.as_ref()));
    for alert in failure.into_iter().chain(stuck) {
        let Some(press) = draw(ui, &alert, !view.running.is_running()) else {
            continue;
        };
        match press {
            Press::Undo => view.ask_to_undo(),
            Press::Finish => view.run(ui.ctx(), host.tools, Operation::Finish),
            Press::MarkResolved => view.run(ui.ctx(), host.tools, Operation::MarkResolved),
            Press::Dismiss => {
                crate::services::pull::dismiss(&view.path);
                view.pending = None;
            }
            Press::Close => view.failure = None,
            Press::Agent => actions.push(ask_agent(host, alert.prompt.clone())),
        }
    }
}

fn draw(ui: &mut Ui, alert: &Alert, enabled: bool) -> Option<Press> {
    let mut pressed = None;
    text::boxed(ui, Color32::TRANSPARENT, alert.color, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        let words = |ui: &mut Ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            let title = RichText::new(&alert.title).size(16.0);
            ui.add(egui::Label::new(title.color(colors().strong)).wrap());
            if !alert.detail.is_empty() {
                ui.add(egui::Label::new(&alert.detail).wrap());
            }
        };
        let mut buttons = |ui: &mut Ui| {
            ui.spacing_mut().interact_size.y = 34.0;
            let last = alert.buttons.len().saturating_sub(1);
            for (at, (text, press)) in alert.buttons.iter().enumerate().rev() {
                let primary = at == last && matches!(press, Press::Agent | Press::Finish);
                let button = ui.add_enabled_ui(enabled, |ui| {
                    if primary {
                        style::primary(ui, true, text)
                    } else {
                        style::secondary(ui, text)
                    }
                });
                if button.inner.clicked() {
                    pressed = Some(*press);
                }
            }
        };
        // Al lado si caben; si no, debajo.
        if ui.available_width() >= 640.0 {
            style::trailing(ui, |ui| {
                buttons(ui);
                ui.add_space(12.0);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.vertical(words)
                });
            });
        } else {
            words(ui);
            style::trailing(ui, buttons);
        }
        if let Some(output) = &alert.output {
            egui::Frame::new()
                .fill(colors().card)
                .corner_radius(6)
                .inner_margin(egui::Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let area = egui::ScrollArea::vertical()
                        .id_salt(&alert.title)
                        .max_height(120.0);
                    style::scroll_in_margin(ui, vec2(14.0, 0.0), area, |ui| {
                        let output = RichText::new(output).monospace().size(13.0);
                        ui.add(egui::Label::new(output).wrap().selectable(true));
                    });
                });
        }
    });
    pressed
}

/// Lo que está a medias en el repo, si algo lo está.
fn alert(review: &Review, pending: Option<&Pending>) -> Option<Alert> {
    let unresolved: Vec<_> = review
        .unmerged
        .iter()
        .filter(|file| !file.resolved)
        .map(|file| shown_path(&file.path))
        .collect();
    let names: Vec<_> = review
        .unmerged
        .iter()
        .map(|file| shown_path(&file.path))
        .collect();
    let agent = |prompt: String| {
        (
            t!("repo.resolve_with_claude").into_owned(),
            Press::Agent,
            prompt,
        )
    };
    let undo = || (t!("repo.undo").into_owned(), Press::Undo);
    let mut alert = Alert {
        color: colors().warn,
        title: String::new(),
        detail: String::new(),
        output: None,
        buttons: Vec::new(),
        prompt: String::new(),
    };
    let ask = |alert: &mut Alert, prompt: String| {
        let (text, press, prompt) = agent(prompt);
        alert.buttons.push((text, press));
        alert.prompt = prompt;
    };

    if let Some(pending) = pending.filter(|pending| pending.kept) {
        alert.title = t!("repo.kept").into_owned();
        let label = t!("repo.stash_name", branch = pending.from);
        alert.detail = t!("repo.kept_detail", name = label).into_owned();
        let close = (t!("repo.understood").into_owned(), Press::Dismiss);
        alert.buttons.push(close);
        if !unresolved.is_empty() {
            let files = unresolved.join(", ");
            ask(
                &mut alert,
                t!("repo.prompt_kept", files = files).into_owned(),
            );
        } else if !names.is_empty() && review.operation.is_none() {
            let done = (t!("repo.mark_resolved").into_owned(), Press::MarkResolved);
            alert.buttons.push(done);
        }
        return Some(alert);
    }

    match &review.operation {
        Some(Halted::Merge { from }) => {
            let ours = pending.is_some();
            let from = pending.map_or(from, |pending| &pending.from);
            if ours {
                alert.buttons.push(undo());
            }
            if !unresolved.is_empty() {
                alert.title = t!(
                    format!("repo.conflict.{}", form(unresolved.len())),
                    branch = from,
                    count = unresolved.len()
                )
                .into_owned();
                let detail = if ours {
                    t!("repo.conflict_detail")
                } else {
                    t!("repo.merge_halted_detail")
                };
                alert.detail = detail.into_owned();
                let files = unresolved.join(", ");
                let prompt = t!("repo.prompt_conflict", branch = from, files = files);
                ask(&mut alert, prompt.into_owned());
            } else if let Some(output) = pending.and_then(|pending| pending.rejected.as_ref()) {
                alert.color = colors().error;
                alert.title = t!("repo.rejected", branch = from).into_owned();
                alert.detail = t!("repo.rejected_detail").into_owned();
                alert.output = Some(output.clone());
                let prompt = t!("repo.prompt_rejected", branch = from, output = output);
                ask(&mut alert, prompt.into_owned());
            } else {
                alert.title = t!("repo.resolved").into_owned();
                alert.detail = t!("repo.resolved_detail", branch = from).into_owned();
                let finish = (t!("repo.finish").into_owned(), Press::Finish);
                alert.buttons.push(finish);
            }
        }
        Some(Halted::Rebase { .. }) => {
            alert.title = t!("repo.rebase_halted").into_owned();
            alert.detail = if unresolved.is_empty() {
                t!("repo.rebase_halted_detail").into_owned()
            } else {
                i18n::count("repo.to_resolve_count", unresolved.len())
            };
            let files = unresolved.join(", ");
            ask(
                &mut alert,
                t!("repo.prompt_rebase", files = files).into_owned(),
            );
        }
        None if !names.is_empty() => {
            alert.title = t!("repo.unmerged").into_owned();
            if unresolved.is_empty() {
                let done = (t!("repo.mark_resolved").into_owned(), Press::MarkResolved);
                alert.buttons.push(done);
            } else {
                let files = unresolved.join(", ");
                ask(
                    &mut alert,
                    t!("repo.prompt_kept", files = files).into_owned(),
                );
            }
        }
        None => return None,
    }
    Some(alert)
}

fn form(count: usize) -> &'static str {
    if count == 1 { "one" } else { "other" }
}
