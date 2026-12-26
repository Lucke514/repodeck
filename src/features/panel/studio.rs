//! La pantalla para definir algo conversando con Claude: a un lado la conversación y al otro lo
//! que va escribiendo. Sirve igual para una skill, un subagente, un script o una sugerencia.

mod ask;
mod talk;
mod view;

use std::time::Duration;

use eframe::egui::{Align, Context, Layout, Ui};
use rust_i18n::t;

use super::{Cx, Note};
use crate::services::draft::{Content, Goal};
use crate::ui::style;

use talk::Talk;

pub use ask::{Ask, Words};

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

    /// Con el pedido ya escrito.
    pub fn start(goal: Goal, prompt: &str, ctx: &Context, cx: &mut Cx<'_>) -> Option<Self> {
        let mut studio = Self::open(goal, None);
        studio.talk(prompt, ctx, cx);
        studio.talk.is_some().then_some(studio)
    }

    /// Hay algo que se perdería al cerrarla.
    pub fn is_dirty(&self) -> bool {
        let Some(talk) = &self.talk else { return false };
        talk.is_working || !matches!(talk.content, Content::Empty)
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
        ui.horizontal(|ui| {
            ui.label(style::strong(&self.words.title).size(22.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(talk) = &mut self.talk {
                    talk.actions(ui, cx);
                }
                leave = style::secondary(ui, t!("studio.cancel")).clicked();
            });
        });
        ui.separator();
        ui.add_space(8.0);
        if let Some(note) = cx.note.as_ref() {
            style::notice(ui, note.color, &note.title, &note.detail, &[]);
            ui.add_space(8.0);
        }
        if let Some(talk) = &mut self.talk {
            talk.show(ui, cx, self.leaving);
            if talk.confirm(ui.ctx(), cx) || std::mem::take(&mut talk.applied) {
                outcome = Outcome::Saved;
            }
        } else {
            let mut sent = false;
            ui.vertical_centered(|ui| {
                ui.set_max_width(680.0);
                ui.add_space(40.0);
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    let focus = std::mem::take(&mut self.focus);
                    sent = self.ask.show(ui, cx, &self.words, focus);
                });
            });
            if sent {
                let prompt = self.ask.text().to_owned();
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
        ui.horizontal_wrapped(|ui| {
            if style::danger(ui, t!("studio.leave_anyway")).clicked() {
                answer = Some(true);
            }
            if style::primary(ui, true, t!("studio.keep_talking")).clicked() {
                answer = Some(false);
            }
        });
    });
    if modal.should_close() {
        answer = Some(false);
    }
    answer
}
