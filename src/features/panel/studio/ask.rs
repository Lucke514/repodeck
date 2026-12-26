//! El pedido, antes de enviarlo, y lo que dice la pantalla según lo que se va a definir.

use eframe::egui::{self, Align, Key, KeyboardShortcut, Layout, Margin, Modifiers, Ui};
use rust_i18n::t;

use super::super::Cx;
use crate::services::draft::Goal;
use crate::services::task::Task;
use crate::ui::style;
use crate::ui::theme::colors;

/// El pedido, antes de enviarlo.
#[derive(Default)]
pub struct Ask {
    text: String,
    /// Si la terminal de la persona trae una clave de API, que se cobra aparte de su plan.
    has_key: Option<bool>,
    checking: Task<bool>,
}

impl Ask {
    /// El pedido completo, con su botón. Devuelve si la persona lo envió.
    pub fn show(&mut self, ui: &mut Ui, cx: &Cx<'_>, words: &Words, focus: bool) -> bool {
        let by_key = self.field(ui, cx, words, 26.0, focus);
        ui.add_space(16.0);
        let ready = !self.text().is_empty();
        let by_button = style::trailing(ui, |ui| {
            let sent = style::primary(ui, ready, &words.send).clicked();
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.label(t!("studio.cost"));
            });
            sent
        });
        by_button || by_key
    }

    /// El campo con sus ejemplos. Devuelve si la persona lo envió con el teclado.
    pub(super) fn field(
        &mut self,
        ui: &mut Ui,
        cx: &Cx<'_>,
        words: &Words,
        size: f32,
        focus: bool,
    ) -> bool {
        if self.has_key.is_none() && !self.checking.is_running() {
            let tools = cx.tools.clone();
            self.checking = Task::spawn(ui.ctx(), move || {
                let script = "test -n \"$ANTHROPIC_API_KEY\"";
                let answer = tools.run(&["/bin/sh", "-c", script]);
                answer.is_ok_and(|output| output.ok())
            });
        }
        if let Some(found) = self.checking.poll() {
            self.has_key = Some(found);
        }
        ui.label(style::strong(&words.question).size(size));
        ui.add_space((size - 14.0).max(8.0));
        let field = ui.add(
            egui::TextEdit::multiline(&mut self.text)
                .id(egui::Id::unique("pedido"))
                .hint_text(&words.hint)
                .lock_focus(false)
                .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter))
                .margin(Margin::symmetric(12, 10))
                .desired_rows(4)
                .desired_width(f32::INFINITY),
        );
        ui.ctx().accesskit_node_builder(field.id, |node| {
            node.set_label(words.question.clone());
        });
        if focus {
            field.request_focus();
        }
        let by_key = field.has_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        if !words.examples.is_empty() {
            ui.add_space(12.0);
            ui.horizontal_wrapped(|ui| {
                for example in &words.examples {
                    if style::secondary(ui, example).clicked() {
                        self.text.clone_from(example);
                        field.request_focus();
                    }
                }
            });
        }
        if self.has_key == Some(true) {
            ui.add_space(12.0);
            let detail = t!("studio.api_key_detail");
            style::notice(ui, colors().warn, t!("studio.api_key"), detail, &[]);
        }
        by_key && !self.text().is_empty()
    }

    pub fn text(&self) -> &str {
        self.text.trim()
    }
}

/// Lo que dice la pantalla según lo que se va a definir.
pub struct Words {
    pub(super) title: String,
    question: String,
    hint: String,
    examples: Vec<String>,
    pub(super) send: String,
}

impl Words {
    pub fn of(goal: &Goal, existing: Option<&str>) -> Self {
        let (title, question, examples) = match goal {
            Goal::Suggest => (t!("panel.suggestions"), t!("studio.ask_suggest"), None),
            Goal::Skill => (
                t!("studio.new_skill"),
                t!("studio.ask_skill"),
                Some(t!("studio.examples_skill")),
            ),
            Goal::Agent => (
                t!("agents.new"),
                t!("studio.ask_agent"),
                Some(t!("studio.examples_agent")),
            ),
            Goal::Script { .. } => (
                t!("studio.new_script"),
                t!("studio.ask_script"),
                Some(t!("studio.examples_script")),
            ),
        };
        let hint = match goal {
            Goal::Suggest => t!("studio.hint_suggest"),
            Goal::Skill => t!("studio.hint_skill"),
            Goal::Agent => t!("studio.hint_agent"),
            Goal::Script { .. } => t!("studio.hint_script"),
        };
        let send = match goal {
            Goal::Suggest => t!("studio.ask"),
            _ => t!("studio.talk"),
        };
        match existing {
            Some(name) => Self {
                title: t!("studio.change", name = name).into_owned(),
                question: t!("studio.ask_change").into_owned(),
                hint: String::new(),
                examples: Vec::new(),
                send: send.into_owned(),
            },
            None => Self {
                title: title.into_owned(),
                question: question.into_owned(),
                hint: hint.into_owned(),
                examples: examples
                    .iter()
                    .flat_map(|text| text.split('|'))
                    .map(str::to_owned)
                    .collect(),
                send: send.into_owned(),
            },
        }
    }
}
