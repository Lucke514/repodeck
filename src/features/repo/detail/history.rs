//! Las conversaciones anteriores del repo, agrupadas por cuándo fueron.

use eframe::egui::{
    self, Align, Frame, Key, Layout, Margin, Modifiers, RichText, Sense, Stroke, Ui,
    accesskit::Role, vec2,
};
use rust_i18n::t;

use super::{Host, RepoView, header};
use crate::core::conversations::{Conversation, now};
use crate::core::dates;
use crate::features::action::{Action, AgentAction};
use crate::services::agent::{Options, Start};
use crate::ui::icons::Icon;
use crate::ui::style;
use crate::ui::theme::colors;

#[derive(Default)]
pub struct History {
    search: String,
    is_ready: bool,
}

/// Responde si la persona volvió al repo.
pub fn show(
    ui: &mut Ui,
    view: &mut RepoView,
    name: &str,
    host: &Host<'_>,
    actions: &mut Vec<Action>,
) -> bool {
    let Some(history) = &mut view.history else {
        return false;
    };
    let alone = ui.memory(|memory| memory.top_modal_layer().is_none());
    let mut back = alone && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
    egui::ScrollArea::vertical()
        .id_salt(("historial", name))
        .auto_shrink([false, false])
        // El canal va en el margen de la página.
        .content_margin(0.0)
        .show(ui, |ui| {
            Frame::new()
                .inner_margin(Margin::symmetric(20, 16))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 20.0;
                    back |= title(ui, history, name);
                    list(ui, history, host, actions);
                    ui.label(t!("repo.history_note"));
                });
        });
    if back {
        view.history = None;
    }
    back
}

/// Responde si se pulsó volver.
fn title(ui: &mut Ui, history: &mut History, name: &str) -> bool {
    let mut back = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        let button = header::icon_button(ui, Icon::Back, &t!("repo.back", name = name));
        if !history.is_ready {
            button.request_focus();
            history.is_ready = true;
        }
        back = button.clicked();
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let title = RichText::new(t!("repo.history")).size(26.0);
            ui.label(title.color(colors().strong));
            ui.label(t!("repo.in_repo", name = name));
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let width = ui.available_width().min(280.0);
            ui.allocate_ui(vec2(width, 34.0), |ui| {
                let hint = t!("repo.search");
                let search = style::field(ui, "conversacion-buscar", &mut history.search, &hint);
                style::name(&search, Role::TextInput, &t!("repo.search_conversations"));
            });
        });
    });
    back
}

/// En qué grupo va una conversación y con qué se dice cuándo fue.
fn when(date: u64, now: u64) -> (&'static str, String) {
    let day = dates::day(date, now);
    if day == t!("dates.today") {
        ("repo.today", dates::hour(date))
    } else if day == t!("dates.yesterday") {
        ("repo.yesterday", dates::hour(date))
    } else if (0..7).any(|weekday| day == t!(format!("dates.weekday_{weekday}"))) {
        ("repo.this_week", day)
    } else {
        ("repo.before", day)
    }
}

fn list(ui: &mut Ui, history: &History, host: &Host<'_>, actions: &mut Vec<Action>) {
    let wanted = history.search.trim().to_lowercase();
    let mut found: Vec<_> = host
        .conversations
        .iter()
        .filter(|known| known.title.to_lowercase().contains(&wanted))
        .collect();
    found.sort_by_key(|known| std::cmp::Reverse(known.date));
    if found.is_empty() {
        let text = if host.conversations.is_empty() {
            t!("repo.no_conversations")
        } else {
            t!("repo.no_conversation_found")
        };
        ui.label(text);
        return;
    }
    let now = now();
    let found: Vec<_> = found
        .into_iter()
        .map(|known| (when(known.date, now), known))
        .collect();
    for group in found.chunk_by(|a, b| a.0.0 == b.0.0) {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            style::heading(ui, t!(group[0].0.0));
            Frame::new()
                .fill(colors().card)
                .stroke(Stroke::new(1.0, colors().line))
                .corner_radius(10)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (index, ((_, time), known)) in group.iter().enumerate() {
                        if index > 0 {
                            let size = vec2(ui.available_width(), 1.0);
                            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                            ui.painter().rect_filled(rect, 0.0, colors().line);
                        }
                        ui.push_id(&known.id, |ui| row(ui, known, time, host, actions));
                    }
                });
        });
    }
}

fn row(ui: &mut Ui, known: &Conversation, time: &str, host: &Host<'_>, actions: &mut Vec<Action>) {
    Frame::new()
        .inner_margin(Margin::symmetric(14, 8))
        .show(ui, |ui| {
            ui.spacing_mut().interact_size.y = 34.0;
            style::trailing(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                let resume = style::secondary(ui, t!("agent.resume"));
                // La misma palabra se repite en cada fila: se lee también de cuál es.
                let label = format!("{}, {}", t!("agent.resume"), known.title);
                style::name(&resume, Role::Button, &label);
                if resume.clicked() {
                    actions.push(Action::Agent(AgentAction::StartAgent {
                        provider: known.provider,
                        place: host.place.clone(),
                        options: Options::default(),
                        start: Start::Resume {
                            id: known.id.clone(),
                            title: known.title.clone(),
                            prompt: String::new(),
                        },
                    }));
                }
                if let Some(branch) = &known.branch {
                    header::branch_chip(ui, branch);
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        let title = style::strong(&known.title);
                        ui.add(egui::Label::new(title).truncate());
                        let detail = format!("{}, {time}", known.provider.name());
                        ui.add(egui::Label::new(detail).truncate());
                    });
                });
            });
        });
}
