//! Pedirle a Claude, con palabras, un cambio en las instrucciones o en los ajustes compartidos.

use eframe::egui::Ui;
use rust_i18n::t;

use super::Cx;
use super::studio::{Ask, Studio, Words};
use crate::services::draft::Goal;
use crate::ui::style;

#[derive(Default)]
pub struct Suggestions {
    ask: Ask,
}

impl Suggestions {
    pub fn show(&mut self, ui: &mut Ui, cx: &mut Cx<'_>) {
        let words = Words::of(&Goal::Suggest, None);
        let mut prompt = None;
        if self.ask.show(ui, cx, &words, false) {
            prompt = Some(self.ask.text().to_owned());
        }
        ui.add_space(16.0);
        ui.separator();
        ui.add_space(8.0);
        ui.label(t!("studio.improve_detail"));
        if style::secondary(ui, t!("studio.improve")).clicked() {
            prompt = Some(t!("studio.improve_prompt").into_owned());
        }
        if let Some(prompt) = prompt {
            *cx.note = None;
            let studio = Studio::start(Goal::Suggest, &prompt, ui.ctx(), cx);
            *cx.studio = studio;
        }
    }
}
