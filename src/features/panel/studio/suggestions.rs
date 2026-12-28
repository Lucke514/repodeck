//! Pedirle a Claude, con palabras, un cambio en las instrucciones o en los ajustes compartidos, y
//! elegir qué se aplica de lo que sugiere.

use std::collections::BTreeSet;
use std::path::PathBuf;

use eframe::egui::{self, Align, Frame, Layout, Margin, Stroke, Ui, WidgetInfo, accesskit::Role};
use rust_i18n::t;

use super::super::{Cx, Held, Note, Request};
use super::talk::Talk;
use super::{Ask, Words};
use crate::core::diff;
use crate::services::draft::{Content, Goal, Grant, Suggestion};
use crate::ui::icons::Icon;
use crate::ui::style;
use crate::ui::theme::colors;

/// Lo más ancho que es el pedido.
const WIDTH: f32 = 720.0;

#[derive(Default)]
pub struct Suggestions {
    ask: Ask,
    talk: Option<Box<Talk>>,
    /// Lo que se pidió, como se le muestra a la persona.
    asked: String,
}

impl Suggestions {
    /// Hay algo que se perdería al cerrar.
    pub fn is_dirty(&self) -> bool {
        self.talk.as_ref().is_some_and(|talk| talk.is_dirty())
    }

    pub fn discard(&mut self) {
        self.talk = None;
    }

    pub fn show(&mut self, ui: &mut Ui, cx: &mut Cx<'_>, is_free: bool) {
        let Some(talk) = &mut self.talk else {
            self.request(ui, cx);
            return;
        };
        talk.poll(ui.ctx());
        let mut discard = false;
        if !talk.is_working && matches!(talk.content, Content::Suggestions(_)) {
            discard = results(talk, &self.asked, ui, cx);
        } else if talk.needs_person() {
            // Pregunta algo, no encontró qué cambiar o se cerró: eso se conversa.
            let bottom = Frame::new().inner_margin(Margin {
                top: 12,
                ..Margin::ZERO
            });
            egui::Panel::bottom("sugerencia en curso")
                .show_separator_line(false)
                .resizable(false)
                .min_size(34.0)
                .frame(bottom)
                .show(ui, |ui| discard = foot(ui, cx, &talk.prompt, true, |_| {}));
            talk.conversation(ui, cx, is_free, 0);
        } else {
            ui.scope(|ui| {
                ui.set_max_width(WIDTH);
                let words = Words::of(&Goal::Suggest, None);
                ui.add_enabled_ui(false, |ui| self.ask.field(ui, cx, &words, 18.0, false));
                ui.add_space(12.0);
                style::trailing(ui, |ui| {
                    discard = style::secondary(ui, t!("studio.cancel")).clicked();
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        Icon::Working.show(ui);
                        ui.label(style::strong(t!("studio.reading")));
                    });
                });
            });
        }
        if discard || std::mem::take(&mut talk.applied) {
            self.talk = None;
        }
    }

    /// El pedido, antes de enviarlo.
    fn request(&mut self, ui: &mut Ui, cx: &mut Cx<'_>) {
        let words = Words::of(&Goal::Suggest, None);
        let mut prompt = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_max_width(WIDTH);
                let by_key = self.ask.field(ui, cx, &words, 18.0, false);
                ui.add_space(12.0);
                let ready = !self.ask.text().is_empty();
                style::trailing(ui, |ui| {
                    if style::primary(ui, ready, &words.send).clicked() || by_key {
                        prompt = Some((self.ask.text().to_owned(), self.ask.text().to_owned()));
                    }
                    let improve = t!("studio.improve");
                    if style::secondary(ui, &*improve).clicked() {
                        let text = t!("studio.improve_prompt").into_owned();
                        prompt = Some((improve.into_owned(), text));
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.label(t!("studio.cost"));
                    });
                });
            });
        let prompt = prompt.map(|(asked, prompt)| Held::Suggest { asked, prompt });
        let Some(Held::Suggest { asked, prompt }) = cx.assist(prompt) else {
            return;
        };
        *cx.note = None;
        match Talk::start(Goal::Suggest, None, &prompt, ui.ctx(), cx) {
            Ok(talk) => {
                self.talk = Some(Box::new(talk));
                self.asked = asked;
            }
            Err(err) => *cx.note = Some(Note::error(t!("studio.cannot_start"), err)),
        }
    }
}

/// Lo que Claude sugiere. Devuelve si la persona lo descartó.
fn results(talk: &mut Talk, asked: &str, ui: &mut Ui, cx: &mut Cx<'_>) -> bool {
    let count = talk.chosen().len();
    let (mut discard, mut apply) = (false, false);
    let frame = Frame::new().inner_margin(Margin {
        top: 16,
        ..Margin::ZERO
    });
    let bar = egui::Panel::bottom("aplicar sugerencias")
        .show_separator_line(false)
        .resizable(false)
        .min_size(34.0)
        .frame(frame)
        .show(ui, |ui| {
            discard = foot(ui, cx, &talk.prompt, false, |ui| {
                let text = match count {
                    0 => t!("studio.nothing_to_apply"),
                    1 => t!("studio.apply_one"),
                    _ => t!("studio.apply_many", count = count),
                };
                apply = style::primary(ui, count > 0, text).clicked();
            });
        });
    let line = Stroke::new(1.0, colors().line);
    let top = bar.response.rect.top();
    ui.painter().hline(ui.clip_rect().x_range(), top, line);
    egui::ScrollArea::vertical()
        .id_salt("sugerencias")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let Content::Suggestions(found) = &talk.content else {
                return;
            };
            ui.spacing_mut().item_spacing.y = 6.0;
            style::heading(
                ui,
                match found.len() {
                    1 => t!("studio.one_change"),
                    count => t!("studio.many_changes", count = count),
                },
            );
            ui.label(t!("studio.you_asked", text = asked));
            ui.label(egui::RichText::new(t!("studio.nothing_yet")).color(colors().muted));
            if let Some(err) = &talk.error {
                style::notice(ui, colors().error, t!("panel.not_saved"), err.clone(), &[]);
            }
            for suggestion in found {
                ui.add_space(14.0);
                let card = Card {
                    left_out: &mut talk.left_out,
                    granted: &mut talk.granted,
                };
                card.show(ui, suggestion);
            }
            ui.add_space(20.0);
        });
    if apply {
        talk.apply(cx);
    }
    discard
}

/// El pie: seguir en una sesión a la izquierda y lo demás a la derecha. Devuelve si la descartó.
fn foot(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    prompt: &str,
    is_running: bool,
    more: impl FnOnce(&mut Ui),
) -> bool {
    let mut discard = false;
    style::buttons(ui, |ui| {
        more(ui);
        let text = match is_running {
            true => t!("studio.cancel"),
            false => t!("studio.discard"),
        };
        discard = style::secondary(ui, text).clicked();
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            if style::secondary(ui, t!("studio.in_session")).clicked() {
                *cx.request = Some(Request::Claude(prompt.to_owned()));
            }
        });
    });
    discard
}

/// Una sugerencia para un archivo, con sus cambios y si se incluye.
struct Card<'a> {
    left_out: &'a mut BTreeSet<PathBuf>,
    granted: &'a mut BTreeSet<PathBuf>,
}

impl Card<'_> {
    fn show(self, ui: &mut Ui, suggestion: &Suggestion) {
        let path = suggestion.path.display().to_string();
        let gives = !suggestion.grants.is_empty();
        let chosen = if gives { self.granted } else { self.left_out };
        // Lo que da permisos empieza fuera; lo demás, dentro.
        let is_on = chosen.contains(&suggestion.path) == gives;
        let mut change = false;
        let frame = Frame::new()
            .fill(colors().card)
            .stroke(Stroke::new(1.0, colors().line))
            .corner_radius(10);
        ui.push_id(&path, |ui| {
            frame.show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 0.0;
                let around = Frame::new().inner_margin(Margin::symmetric(16, 12));
                around.show(ui, |ui| {
                    let text = t!("studio.include");
                    let room = style::width_of(ui, &[&text]) + 24.0;
                    let about = |ui: &mut Ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.label(style::code(&path).color(colors().strong));
                        if !suggestion.about.is_empty() {
                            ui.label(&suggestion.about);
                        }
                    };
                    if gives || suggestion.problem.is_some() {
                        ui.vertical(about);
                    } else {
                        style::entry(ui, room, about, |ui| {
                            let name = t!("studio.include_file", file = path);
                            change = include(ui, is_on, &text, &name);
                        });
                    }
                });
                if let Some(problem) = &suggestion.problem {
                    style::rule(ui);
                    around.show(ui, |ui| {
                        ui.colored_label(colors().error, t!("studio.cannot_apply"));
                        ui.label(problem);
                    });
                } else if gives {
                    style::rule(ui);
                    around.show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 10.0;
                        for grant in &suggestion.grants {
                            let text = match grant {
                                Grant::Allow => t!("studio.grants_allow"),
                                Grant::Hooks => t!("studio.grants_hooks"),
                                Grant::Mcp => t!("studio.grants_mcp"),
                                Grant::Environment => t!("studio.grants_env"),
                            };
                            ui.colored_label(colors().warn, text);
                        }
                        let text = t!("studio.include_anyway");
                        let name = t!("studio.include_anyway_file", file = path);
                        change = include(ui, is_on, &text, &name);
                    });
                }
                let lines = diff::changes(&suggestion.before, &suggestion.after, 2);
                style::diff_lines(ui, &lines);
                ui.add_space(8.0);
            });
        });
        if change && !chosen.remove(&suggestion.path) {
            chosen.insert(suggestion.path.clone());
        }
    }
}

/// Un botón con su casilla. `name` dice además de qué archivo es.
fn include(ui: &mut Ui, on: bool, text: &str, name: &str) -> bool {
    let response = style::check_button(ui, on, text);
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, on, name));
    response.clicked()
}
