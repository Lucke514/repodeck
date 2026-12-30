//! La pantalla para definir algo conversando con Claude: a un lado la conversación y al otro lo
//! que va escribiendo. Sirve igual para una skill, un subagente o un script. Las
//! sugerencias usan la misma conversación, dentro de su sección.

mod ask;
mod chat;
mod suggestions;
mod talk;
mod view;

use std::time::Duration;

use eframe::egui::{self, Align, Context, Frame, Layout, Margin, Ui};
use rust_i18n::t;

use super::{Cx, Held, Note, Section};
use crate::services::draft::Goal;
use crate::ui::style;

use talk::Talk;

pub use suggestions::Suggestions;

use ask::{Ask, Words};

/// El ancho de la pregunta con que empieza.
const WIDTH: f32 = 632.0;
/// Cada cuánto se mira el borrador.
const READ_EVERY: Duration = Duration::from_millis(500);

pub struct Studio {
    goal: Goal,
    existing: Option<String>,
    words: Words,
    ask: Ask,
    talk: Option<Box<Talk>>,
    /// Pidió salir con un borrador sin guardar.
    leaving: bool,
    focus: bool,
}

/// Cómo terminó.
pub enum Outcome {
    /// Sigue abierta.
    Open,
    Closed,
    Saved,
}

impl Studio {
    pub fn open(goal: Goal, existing: Option<String>) -> Self {
        Self {
            words: Words::of(&goal, existing.as_deref()),
            goal,
            existing,
            ask: Ask::default(),
            talk: None,
            leaving: false,
            focus: true,
        }
    }

    /// Hay algo que se perdería al cerrarla.
    pub fn is_dirty(&self) -> bool {
        self.talk.as_ref().is_some_and(|talk| talk.is_dirty())
    }

    /// La sección a la que se vuelve.
    fn place(&self) -> String {
        match self.goal {
            Goal::Agent => Section::Agents,
            Goal::Script { .. } => Section::Scripts,
            _ => Section::Skills,
        }
        .name()
    }

    fn talk(&mut self, prompt: &str, ctx: &Context, cx: &mut Cx<'_>) {
        match Talk::start(self.goal.clone(), self.existing.as_deref(), prompt, ctx, cx) {
            Ok(talk) => self.talk = Some(Box::new(talk)),
            Err(err) => *cx.note = Some(Note::error(t!("studio.cannot_start"), err)),
        }
    }

    pub fn show(&mut self, ui: &mut Ui, cx: &mut Cx<'_>) -> Outcome {
        let mut outcome = Outcome::Open;
        let mut leave = false;
        if let Some(talk) = &mut self.talk {
            talk.poll(ui.ctx());
        }
        ui.spacing_mut().item_spacing.y = 0.0;
        let header = Frame::new().inner_margin(Margin::symmetric(20, 14));
        header.show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                leave = style::back(ui, &t!("studio.back", place = self.place())).clicked();
                ui.label(style::strong(&self.words.title).size(22.0));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some(talk) = &mut self.talk {
                        leave |= talk.actions(ui, cx);
                    }
                });
            });
        });
        style::rule(ui);
        if let Some(note) = cx.note.as_ref() {
            Frame::new()
                .inner_margin(Margin::symmetric(20, 12))
                .show(ui, |ui| {
                    style::notice(ui, note.color, &note.title, &note.detail, &[]);
                });
        }
        if let Some(talk) = &mut self.talk {
            talk.show(ui, cx, self.leaving);
            if talk.confirm(ui.ctx(), cx) || std::mem::take(&mut talk.applied) {
                outcome = Outcome::Saved;
            }
        } else {
            let mut sent = false;
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                // El canal va en el margen de los lados: el pedido no se corre.
                .content_margin(0.0)
                .show(ui, |ui| {
                    style::apply(ui);
                    let side = ((ui.available_width() - WIDTH) / 2.0).max(24.0);
                    ui.add_space(72.0);
                    ui.horizontal_top(|ui| {
                        ui.add_space(side);
                        ui.vertical(|ui| {
                            ui.set_width((ui.available_width() - 24.0).min(WIDTH));
                            let focus = std::mem::take(&mut self.focus);
                            sent = self.ask.show(ui, cx, &self.words, focus);
                        });
                    });
                });
            let asked = sent.then(|| Held::Start(self.ask.text().to_owned()));
            if let Some(Held::Start(prompt)) = cx.assist(asked) {
                self.talk(&prompt, ui.ctx(), cx);
            }
        }
        if leave {
            if self.is_dirty() {
                self.leaving = true;
            } else {
                outcome = Outcome::Closed;
            }
        }
        if self.leaving {
            match confirm_leaving(ui.ctx()) {
                Some(true) => outcome = Outcome::Closed,
                Some(false) => self.leaving = false,
                None => {}
            }
        }
        outcome
    }
}

/// Pregunta antes de perder el borrador. `Some(true)` si la persona sale igual.
pub fn confirm_leaving(ctx: &Context) -> Option<bool> {
    let mut answer = None;
    let modal = style::modal(ctx, "salir del borrador", 440.0, |ui| {
        style::title(ui, t!("studio.leave"));
        ui.label(t!("studio.leave_detail"));
        ui.add_space(8.0);
        style::buttons(ui, |ui| {
            if style::primary(ui, true, t!("studio.keep_talking")).clicked() {
                answer = Some(false);
            }
            if style::danger(ui, t!("studio.leave_anyway")).clicked() {
                answer = Some(true);
            }
        });
    });
    if modal.should_close() {
        answer = Some(false);
    }
    answer
}
