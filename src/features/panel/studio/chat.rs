//! La conversación, en globos: lo que pidió la persona, lo que dice Claude y lo que pregunta.

use std::collections::BTreeSet;

use eframe::egui::text::LayoutJob;
use eframe::egui::{
    self, Align, Color32, Context, CornerRadius, FontId, Frame, Key, Label, Layout, Margin,
    RichText, Sense, Stroke, TextEdit, Ui, accesskit::Role, vec2,
};
use rust_i18n::t;

use super::super::{Cx, Held};
use super::talk::Talk;
use crate::core::place;
use crate::core::transcript::{Block, Kind, Question};
use crate::services::agent::{Ask, Demand, Response};
use crate::ui::icons::Icon;
use crate::ui::markdown;
use crate::ui::style;
use crate::ui::theme::colors;

/// Lo más ancho que es un globo, en proporción a la columna.
const BUBBLE: f32 = 0.88;
/// Alto de la línea donde se le escribe.
const FIELD: f32 = 40.0;

/// Lo que la persona está por responder.
#[derive(Default)]
pub(super) struct Reply {
    text: String,
    /// Las opciones marcadas, si se puede elegir más de una.
    picked: BTreeSet<usize>,
    /// La pregunta a la que corresponden.
    about: u64,
    /// Prefirió seguir en la conversación aunque Claude pida algo en su terminal.
    stays: bool,
}

impl Talk {
    /// La columna de la conversación. `is_free` dice si el teclado puede ir a ella.
    pub(super) fn conversation(&mut self, ui: &mut Ui, cx: &mut Cx<'_>, is_free: bool, margin: i8) {
        let demand = self.dialogue.demand();
        if demand.is_none() {
            self.reply.stays = false;
        }
        if let Some(demand) = demand.filter(|_| !self.reply.stays) {
            self.only_there(ui, demand, is_free);
            return;
        }
        let around = Margin {
            top: 12,
            bottom: 16,
            left: margin,
            right: margin,
        };
        let border = Stroke::new(1.0, colors().line);
        let bar = egui::Panel::bottom(ui.scope_id().with("tu mensaje"))
            .show_separator_line(false)
            .frame(Frame::new().inner_margin(around))
            .show(ui, |ui| self.message(ui, cx, is_free));
        let rect = bar.response.rect;
        ui.painter().hline(rect.x_range(), rect.top(), border);
        let mut again = false;
        let mut area = egui::ScrollArea::vertical()
            .id_salt("conversación")
            .auto_shrink([false, false])
            .stick_to_bottom(true);
        // Con margen a los lados, el canal va dentro de él.
        if margin >= style::CHANNEL {
            area = area.content_margin(0.0);
        }
        area.show(ui, |ui| {
            Frame::new()
                .inner_margin(Margin::symmetric(margin, 20))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 12.0;
                    again = self.bubbles(ui);
                });
        });
        if again {
            let last = self.last_prompt();
            self.ask_for(&last, ui, cx);
        }
        // Lo que se pidió con la conversación cerrada y esperaba a Git.
        self.reopen(None, ui.ctx(), cx);
    }

    /// Vuelve a abrir Claude si se pidió; con reglas, cuando la app lo deja.
    fn reopen(&mut self, asked: Option<Option<&str>>, ctx: &Context, cx: &mut Cx<'_>) {
        let asked = asked.map(|more| Held::Retry(more.map(str::to_owned)));
        if let Some(Held::Retry(more)) = cx.assist(asked) {
            // Lo escrito sale del campo recién cuando se va a enviar.
            if more.as_deref() == Some(self.reply.text.trim()) {
                self.reply.text.clear();
            }
            self.retry(more.as_deref(), ctx, cx);
        }
    }

    /// Le pide algo, aunque se haya cerrado.
    fn ask_for(&mut self, text: &str, ui: &Ui, cx: &mut Cx<'_>) {
        if self.terminal.is_running() {
            self.dialogue.say(ui.ctx(), &self.terminal, text, "");
        } else {
            self.reopen(Some(Some(text)), ui.ctx(), cx);
        }
    }

    /// Lo que solo se responde en la terminal de Claude Code.
    fn only_there(&mut self, ui: &mut Ui, demand: Demand, is_free: bool) {
        let why = match demand {
            Demand::Trust => t!("chat.trust"),
            Demand::Other => t!("chat.only_there"),
        };
        let mut back = false;
        Frame::new()
            .fill(colors().card)
            .inner_margin(Margin::symmetric(20, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    Icon::Waiting.show(ui);
                    ui.add(Label::new(style::strong(why)).wrap());
                });
                back = style::secondary(ui, t!("chat.back")).clicked();
            });
        let id = egui::Id::unique("terminal del borrador");
        self.terminal.show(ui, id, is_free);
        self.reply.stays |= back;
    }

    /// Devuelve si la persona quiere repetir lo último que pidió.
    fn bubbles(&mut self, ui: &mut Ui) -> bool {
        let mut again = false;
        let blocks = self.dialogue.blocks();
        for (index, block) in blocks.iter().enumerate() {
            ui.push_id(index, |ui| match block {
                Block::Prompt(text) | Block::LocalCommand(text) => mine(ui, text),
                Block::Text(text) | Block::LocalOutput(text) => theirs(ui, text),
                Block::Interrupted => {
                    ui.label(t!("chat.interrupted"));
                }
                Block::Error(text) if index + 1 == blocks.len() => {
                    again = failed(ui, text);
                }
                Block::Error(text) => {
                    ui.add(Label::new(RichText::new(text).color(colors().error)).wrap());
                }
                Block::Tool(tool) => {
                    // Lo que lee y escribe se ve al lado: aquí van solo sus preguntas.
                    if let (Kind::Questions(questions), Some(_)) = (&tool.kind, &tool.outcome) {
                        questions.iter().for_each(|question| answered(ui, question));
                    }
                }
            });
        }
        for text in self.dialogue.sent() {
            mine(ui, text);
        }
        let mut response = None;
        if let Some(ask) = self.dialogue.ask() {
            if self.reply.about != ask.number {
                self.reply.about = ask.number;
                self.reply.picked.clear();
            }
            response = asked(ui, ask, &mut self.reply.picked);
        }
        if let Some(response) = response {
            self.respond(response);
        }
        again && self.dialogue.sent().next().is_none()
    }

    /// Lo último que pidió la persona.
    fn last_prompt(&self) -> String {
        let mut blocks = self.dialogue.blocks().iter().rev();
        let last = blocks.find_map(|block| match block {
            Block::Prompt(text) | Block::LocalCommand(text) => Some(text.clone()),
            _ => None,
        });
        last.unwrap_or_else(|| self.prompt.clone())
    }

    fn respond(&mut self, response: Response) {
        self.dialogue.respond(response);
        self.reply.text.clear();
        self.reply.picked.clear();
    }

    /// Donde se le escribe.
    fn message(&mut self, ui: &mut Ui, cx: &mut Cx<'_>, is_free: bool) {
        if !self.terminal.is_running() {
            let retry = t!("studio.retry");
            let detail = t!("studio.closed_detail");
            let title = t!("studio.closed");
            if style::notice(ui, colors().warn, title, detail, &[&retry]).is_some() {
                self.reopen(Some(None), ui.ctx(), cx);
            }
            ui.add_space(4.0);
        }
        let is_ready = self.is_ready();
        let hint = match is_ready {
            true => t!("studio.ask_for_change"),
            false => t!("studio.reply"),
        };
        let can_send = !self.reply.text.trim().is_empty() || !self.reply.picked.is_empty();
        let mut sends = false;
        let size = vec2(ui.available_width(), FIELD);
        ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
            let send = ui.scope(|ui| {
                ui.spacing_mut().button_padding.y = 11.0;
                style::primary(ui, can_send, t!("studio.send")).clicked()
            });
            sends = send.inner;
            let id = egui::Id::unique("mensaje a Claude");
            let field = ui.add(
                TextEdit::singleline(&mut self.reply.text)
                    .id(id)
                    .hint_text(&*hint)
                    .align(egui::Align2::LEFT_CENTER)
                    .margin(Margin::symmetric(12, 0))
                    .min_size(vec2(0.0, FIELD))
                    .desired_width(f32::INFINITY),
            );
            ui.ctx().accesskit_node_builder(field.id, |node| {
                node.set_role(Role::TextInput);
                node.set_label(t!("studio.message").into_owned());
            });
            sends |= field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
            // Como en cualquier chat: si nadie tiene el teclado, se le escribe a Claude.
            if is_free && ui.memory(|memory| memory.focused().is_none()) {
                field.request_focus();
            }
        });
        if sends && can_send {
            self.send(ui, cx);
        }
    }

    fn send(&mut self, ui: &Ui, cx: &mut Cx<'_>) {
        let text = self.reply.text.trim().to_owned();
        let Some(ask) = self.dialogue.ask() else {
            if text.is_empty() {
                return;
            }
            if self.terminal.is_running() {
                self.reply.text.clear();
            }
            self.ask_for(&text, ui, cx);
            return;
        };
        let response = match ask.question() {
            Some(question) if text.is_empty() => {
                let names = self.reply.picked.iter();
                let names: Vec<_> = names
                    .filter_map(|at| Some(&*question.options.get(*at)?.0))
                    .collect();
                Response::Answer(names.join(", "))
            }
            Some(_) => Response::Answer(text),
            None => Response::Deny(text),
        };
        self.respond(response);
    }
}

/// Por qué Claude no pudo seguir, como cuando se acaba el plan. Devuelve si se intenta de nuevo.
fn failed(ui: &mut Ui, text: &str) -> bool {
    let frame = Frame::new()
        .stroke(Stroke::new(1.0, colors().error))
        .corner_radius(10)
        .inner_margin(Margin::same(14));
    frame
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 10.0;
            ui.add(Label::new(style::strong(text)).wrap());
            ui.label(t!("studio.closed_detail"));
            style::primary(ui, true, t!("studio.retry")).clicked()
        })
        .inner
}

/// Un globo a un lado de la columna. `spoken` es lo que oye quien usa un lector de pantalla.
fn bubble(ui: &mut Ui, align: Align, fill: Color32, spoken: &str, content: impl FnOnce(&mut Ui)) {
    let widest = (ui.available_width() * BUBBLE).floor();
    ui.with_layout(Layout::top_down(align), |ui| {
        ui.set_max_width(ui.available_width());
        let frame = Frame::new()
            .fill(fill)
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::symmetric(14, 10));
        let shown = frame.show(ui, |ui| {
            ui.set_max_width(widest - 28.0);
            content(ui);
        });
        ui.ctx().accesskit_node_builder(shown.response.id, |node| {
            node.set_role(Role::ListItem);
            node.set_label(spoken);
        });
    });
}

fn mine(ui: &mut Ui, text: &str) {
    let spoken = t!("studio.you", text = text);
    bubble(ui, Align::Max, colors().selected, &spoken, |ui| {
        // Las líneas parten de la izquierda, aunque el globo vaya a la derecha.
        let mut job = LayoutJob::simple(
            text.to_owned(),
            FontId::proportional(14.0),
            colors().strong,
            ui.available_width(),
        );
        job.halign = Align::Min;
        let text = ui.painter().layout_job(job);
        let (rect, _) = ui.allocate_exact_size(text.size(), Sense::hover());
        ui.painter().galley(rect.min, text, colors().strong);
    });
}

fn theirs(ui: &mut Ui, text: &str) {
    let spoken = t!("studio.claude", text = text);
    bubble(ui, Align::Min, colors().card, &spoken, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        markdown::show_in(ui, text, colors().strong);
    });
}

/// Una pregunta que ya se respondió, con las opciones que tenía.
fn answered(ui: &mut Ui, question: &Question) {
    theirs(ui, &question.text);
    ui.add_enabled_ui(false, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for (name, _) in &question.options {
                let _ = style::secondary(ui, name);
            }
        });
    });
    if let Some(answer) = &question.answer {
        mine(ui, answer);
    }
}

/// Lo que Claude espera que la persona decida.
fn asked(ui: &mut Ui, ask: &Ask, picked: &mut BTreeSet<usize>) -> Option<Response> {
    let mut response = None;
    if let Some(question) = ask.question() {
        theirs(ui, &question.text);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for (index, (name, detail)) in question.options.iter().enumerate() {
                let button = if question.many {
                    style::tab(ui, picked.contains(&index), name)
                } else {
                    style::secondary(ui, name)
                };
                let button = match detail.is_empty() {
                    true => button,
                    false => button.on_hover_text(detail),
                };
                if !button.clicked() {
                    continue;
                }
                if !question.many {
                    response = Some(Response::Answer(name.clone()));
                } else if !picked.remove(&index) {
                    picked.insert(index);
                }
            }
        });
        return response;
    }
    let (text, what) = match &ask.kind {
        Kind::Edit { path, .. } => (t!("chat.ask_edit"), place::shorten(path.as_ref())),
        Kind::Read(path) => (t!("chat.ask_read"), place::shorten(path.as_ref())),
        Kind::Run(command) => (t!("chat.ask_run"), command.clone()),
        Kind::Search(what) => (t!("chat.ask_search"), what.clone()),
        Kind::Plan(_) | Kind::Questions(_) => (t!("chat.ask_plan"), String::new()),
        Kind::Other { name, .. } => (t!("chat.ask_other"), name.clone()),
    };
    theirs(ui, &text.replace("{}", &format!("`{what}`")));
    ui.horizontal_wrapped(|ui| {
        if style::secondary(ui, t!("chat.yes")).clicked() {
            response = Some(Response::Allow);
        }
        if style::secondary(ui, t!("chat.no")).clicked() {
            response = Some(Response::Deny(String::new()));
        }
    });
    response
}
