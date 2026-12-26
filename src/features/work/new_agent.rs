//! Empezar un agente: qué hacer, dónde y con qué ajustes. Es una ventana y también lo que se ve en
//! un workspace sin agentes, junto a las últimas conversaciones.

use std::borrow::Cow;
use std::path::Path;

use eframe::egui::{
    self, Align, ComboBox, Context, Id, Key, Layout, Modifiers, Response, RichText, TextEdit, Ui,
    accesskit::Role,
};
use rust_i18n::t;
use serde_json::Value;

use super::{Desk, settings};
use crate::core::claude_settings;
use crate::core::conversations::{Conversation, now};
use crate::core::dates;
use crate::core::git::RepoState;
use crate::features::action::{Action, AgentAction};
use crate::services::claude::{Effort, MODELS, Mode, Options, Start};
use crate::ui::style;
use crate::ui::theme::colors;

/// Lo que se va llenando.
#[derive(Debug, Default)]
pub struct Form {
    prompt: String,
    repo: Option<String>,
    options: Options,
    /// Lo que rige si no se elige otra cosa.
    defaults: Options,
    /// La ventana ya le dio el foco al pedido.
    is_ready: bool,
}

impl Form {
    pub fn new(desk: &Desk, repo: Option<String>) -> Self {
        Self {
            repo,
            defaults: defaults(&desk.workspace.root),
            ..Self::default()
        }
    }

    #[expect(
        dead_code,
        reason = "para abrir «Nuevo agente» con un pedido ya escrito"
    )]
    pub fn set_prompt(&mut self, prompt: String) {
        self.prompt = prompt;
    }

    fn start(&mut self, desk: &Desk, actions: &mut Vec<Action>) {
        actions.push(Action::Agent(AgentAction::StartClaude {
            place: desk.place(self.repo.as_deref()),
            options: std::mem::take(&mut self.options),
            start: Start::New(std::mem::take(&mut self.prompt)),
        }));
    }

    fn prompt(&mut self, ui: &mut Ui, id: &'static str) -> Response {
        let hint = t!("new_agent.hint");
        let edit = TextEdit::multiline(&mut self.prompt)
            .id(Id::unique(id))
            .hint_text(hint)
            .text_color(colors().strong)
            .margin(egui::Margin::symmetric(12, 10))
            .desired_rows(3)
            .desired_width(f32::INFINITY);
        egui::ScrollArea::vertical()
            .id_salt(id)
            .max_height(180.0)
            .show(ui, |ui| ui.add(edit))
            .inner
    }

    fn place(&mut self, ui: &mut Ui, desk: &Desk, width: f32) -> Response {
        let whole = t!("new_agent.whole");
        let shown = self.repo.clone().unwrap_or_else(|| whole.to_string());
        ComboBox::from_id_salt("donde")
            .width(width)
            .selected_text(style::strong(shown))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.repo, None, &*whole);
                for repo in &desk.workspace.repos {
                    // Los que no se han clonado no tienen carpeta donde trabajar.
                    if !matches!(desk.states.get(&repo.name), Some(RepoState::Missing)) {
                        let value = Some(repo.name.clone());
                        ui.selectable_value(&mut self.repo, value, &repo.name);
                    }
                }
            })
            .response
    }

    fn model(&mut self, ui: &mut Ui, width: f32) -> Response {
        let options = MODELS.map(|alias| (alias.to_owned(), settings::model(alias)));
        let default = usual(self.defaults.model.as_deref().map(settings::model));
        pick(
            ui,
            "modelo",
            width,
            &mut self.options.model,
            &options,
            &default,
        )
    }

    fn effort(&mut self, ui: &mut Ui, width: f32) -> Response {
        let options = Effort::ALL.map(|effort| (effort, settings::effort(effort)));
        let default = usual(self.defaults.effort.map(settings::effort));
        let effort = &mut self.options.effort;
        pick(ui, "esfuerzo", width, effort, &options, &default)
    }

    fn mode(&mut self, ui: &mut Ui, width: f32) -> Response {
        let options = Mode::ALL.map(|mode| (mode, settings::mode(mode)));
        let default = match self.defaults.mode.map(settings::mode) {
            Some(name) => t!("new_agent.from_workspace_mode", name = name),
            None => t!("new_agent.usual_mode"),
        };
        pick(
            ui,
            "permisos",
            width,
            &mut self.options.mode,
            &options,
            &default,
        )
    }
}

/// Lo que el workspace define para todos.
fn defaults(root: &Path) -> Options {
    let mut found = Options::default();
    for file in ["settings.local.json", "settings.json"] {
        let path = root.join(".claude").join(file);
        let settings = Value::from(claude_settings::read_object(&path).unwrap_or_default());
        found = found.or(Options {
            model: settings["model"].as_str().map(str::to_owned),
            effort: settings["effortLevel"].as_str().and_then(Effort::from_code),
            mode: settings["permissions"]["defaultMode"]
                .as_str()
                .and_then(Mode::from_code),
        });
    }
    found
}

/// Lo que rige sin elegir nada: lo del workspace o lo de la persona.
fn usual(from_workspace: Option<String>) -> Cow<'static, str> {
    match from_workspace {
        Some(name) => t!("new_agent.from_workspace", name = name),
        None => t!("new_agent.usual"),
    }
}

/// Una lista para elegir, con lo del workspace como primera opción.
fn pick<T: Clone + PartialEq>(
    ui: &mut Ui,
    id: &str,
    width: f32,
    chosen: &mut Option<T>,
    options: &[(T, String)],
    default: &str,
) -> Response {
    let shown = chosen
        .as_ref()
        .and_then(|chosen| options.iter().find(|(value, _)| value == chosen))
        .map_or_else(|| default.to_owned(), |(_, name)| name.clone());
    ComboBox::from_id_salt(id)
        .width(width)
        .selected_text(style::strong(shown))
        .show_ui(ui, |ui| {
            ui.selectable_value(chosen, None, default);
            for (value, name) in options {
                ui.selectable_value(chosen, Some(value.clone()), name);
            }
        })
        .response
}

/// La ventana. Responde `true` cuando hay que cerrarla.
pub fn dialog(ctx: &Context, form: &mut Form, desk: &Desk, actions: &mut Vec<Action>) -> bool {
    let modal = style::modal(ctx, "nuevo-agente", 520.0, |ui| {
        ui.label(
            RichText::new(t!("work.new_agent"))
                .size(18.0)
                .color(colors().strong),
        );
        let label = ui.label(style::strong(t!("new_agent.what")));
        let prompt = form.prompt(ui, "pedido").labelled_by(label.id);
        // El foco parte en el pedido, una sola vez.
        if prompt.has_focus() {
            form.is_ready = true;
        } else if !form.is_ready {
            prompt.request_focus();
        }
        ui.add_space(4.0);
        egui::Grid::new("ajustes")
            .num_columns(2)
            .spacing([12.0, 8.0])
            .show(ui, |ui| {
                let width = 300.0;
                let mut row = |name, control: &mut dyn FnMut(&mut Ui) -> Response| {
                    let label = ui.label(style::strong(name));
                    control(ui).labelled_by(label.id);
                    ui.end_row();
                };
                row(t!("new_agent.where"), &mut |ui| form.place(ui, desk, width));
                row(t!("settings.model"), &mut |ui| form.model(ui, width));
                row(t!("settings.effort_title"), &mut |ui| {
                    form.effort(ui, width)
                });
                row(t!("settings.mode_title"), &mut |ui| form.mode(ui, width));
            });
        ui.add_space(8.0);
        let (mut start, mut cancel) = (submitted(ui), false);
        style::trailing(ui, |ui| {
            start |= style::primary(ui, true, t!("new_agent.start")).clicked();
            cancel = style::secondary(ui, t!("confirm.cancel")).clicked();
        });
        if start {
            form.start(desk, actions);
        }
        start || cancel
    });
    modal.inner || modal.should_close()
}

/// Ctrl o Cmd con Enter, desde cualquier parte de la ventana.
fn submitted(ui: &Ui) -> bool {
    ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::Enter))
}

/// Lo que se ve en un workspace cuando no hay nada elegido.
pub fn start_view<'a>(
    ui: &mut Ui,
    desk: &mut Desk,
    last: impl Iterator<Item = &'a Conversation>,
    actions: &mut Vec<Action>,
) {
    // El formulario es del workspace: se aparta mientras se dibuja, que también lo lee.
    let mut form = std::mem::take(&mut desk.form);
    start_form(ui, &mut form, desk, last, actions);
    desk.form = form;
}

fn start_form<'a>(
    ui: &mut Ui,
    form: &mut Form,
    desk: &Desk,
    last: impl Iterator<Item = &'a Conversation>,
    actions: &mut Vec<Action>,
) {
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(40, 40))
            .show(ui, |ui| {
                ui.set_max_width(760.0);
                ui.label(
                    RichText::new(t!("new_agent.title"))
                        .size(28.0)
                        .color(colors().strong),
                );
                if desk.sessions.is_empty() {
                    ui.label(t!("new_agent.none_open"));
                }
                ui.add_space(12.0);
                style::card(ui, |ui| {
                    let prompt = form.prompt(ui, "pedido-inicio");
                    style::name(&prompt, Role::MultilineTextInput, &t!("new_agent.what"));
                    ui.horizontal_wrapped(|ui| {
                        let list = |response: &Response, name: &str| {
                            style::name(response, Role::ComboBox, name);
                        };
                        list(&form.place(ui, desk, 170.0), &t!("new_agent.where"));
                        list(&form.model(ui, 170.0), &t!("settings.model"));
                        list(&form.effort(ui, 150.0), &t!("settings.effort_title"));
                        list(&form.mode(ui, 150.0), &t!("settings.mode_title"));
                    });
                    style::trailing(ui, |ui| {
                        let start = style::primary(ui, true, t!("new_agent.start")).clicked();
                        // Con una ventana encima, el atajo es de ella.
                        let alone = ui.memory(|memory| memory.top_modal_layer().is_none());
                        if start || (alone && submitted(ui)) {
                            form.start(desk, actions);
                        }
                    });
                });
                let last: Vec<_> = last.take(3).collect();
                if last.is_empty() {
                    return;
                }
                ui.add_space(16.0);
                ui.label(
                    RichText::new(t!("new_agent.resume"))
                        .size(18.0)
                        .color(colors().strong),
                );
                style::card(ui, |ui| {
                    for conversation in last {
                        conversation_row(ui, desk, conversation, actions);
                    }
                });
            });
    });
}

/// Una conversación que se puede retomar o quitar de la lista.
pub fn conversation_row(
    ui: &mut Ui,
    desk: &Desk,
    conversation: &Conversation,
    actions: &mut Vec<Action>,
) {
    let repo = desk.repo_at(&conversation.folder);
    ui.push_id(&conversation.id, |ui| {
        style::trailing(ui, |ui| {
            if style::secondary(ui, t!("agent.resume")).clicked() {
                actions.push(Action::Agent(AgentAction::StartClaude {
                    place: desk.place(repo.as_deref()),
                    options: Options::default(),
                    start: Start::Resume {
                        id: conversation.id.clone(),
                        title: conversation.title.clone(),
                    },
                }));
            }
            let forget = crate::ui::icons::Icon::Close.button(ui, &t!("agent.forget"));
            if forget.clicked() {
                actions.push(Action::Agent(AgentAction::ForgetConversation(
                    conversation.id.clone(),
                )));
            }
            ui.label(dates::day(conversation.date, now()));
            let whole = || t!("work.whole").into_owned();
            ui.label(repo.clone().unwrap_or_else(whole));
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let title = style::strong(&conversation.title);
                ui.add(egui::Label::new(title).truncate());
            });
        });
    });
}
