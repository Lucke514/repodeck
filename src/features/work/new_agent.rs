//! Empezar un agente: qué hacer, dónde y con qué ajustes. Es una ventana y también lo que se ve en
//! un workspace sin agentes, junto a las últimas conversaciones.

use std::borrow::Cow;

use eframe::egui::{
    self, Align, Context, Id, Key, Layout, Modifiers, Response, RichText, TextEdit, Ui,
    accesskit::Role,
};
use rust_i18n::t;

use super::{Desk, settings};
use crate::core::conversations::{Conversation, now};
use crate::core::dates;
use crate::core::git::RepoState;
use crate::core::i18n;
use crate::core::provider::Provider;
use crate::features::action::{Action, AgentAction};
use crate::services::agent::{Catalog, Options, Start, catalog, defaults, modes};
use crate::ui::style::{self, Closed};
use crate::ui::theme::colors;

/// Lo que se va llenando.
#[derive(Debug, Default)]
pub struct Form {
    prompt: String,
    /// Con qué agente se empieza.
    provider: Provider,
    repo: Option<String>,
    options: Options,
    /// Los modelos de ese agente.
    catalog: Catalog,
    /// Lo que rige si no se elige otra cosa.
    defaults: Options,
    /// La ventana ya le dio el foco al pedido.
    is_ready: bool,
}

impl Form {
    pub fn new(desk: &Desk, repo: Option<String>) -> Self {
        let provider = Provider::default();
        Self {
            provider,
            repo,
            catalog: catalog(provider),
            defaults: defaults(provider, &desk.workspace.root),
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
        actions.push(Action::Agent(AgentAction::StartAgent {
            provider: self.provider,
            place: desk.place(self.repo.as_deref()),
            options: std::mem::take(&mut self.options),
            start: Start::New(std::mem::take(&mut self.prompt)),
        }));
    }

    fn prompt(&mut self, ui: &mut Ui, id: &'static str, hint: &str) -> Response {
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
        style::list(ui, "donde", Closed::Field(width), shown, |ui| {
            ui.selectable_value(&mut self.repo, None, &*whole);
            for repo in &desk.workspace.repos {
                // Los que no se han clonado no tienen carpeta donde trabajar.
                if !matches!(desk.states.get(&repo.name), Some(RepoState::Missing)) {
                    let value = Some(repo.name.clone());
                    ui.selectable_value(&mut self.repo, value, &repo.name);
                }
            }
        })
    }

    fn model(&mut self, ui: &mut Ui, width: f32) -> Response {
        let shown = self.model_name();
        style::list(ui, "modelo", Closed::Field(width), shown, |ui| {
            self.models(ui);
        })
    }

    fn effort(&mut self, ui: &mut Ui, width: f32) -> Response {
        let shown = self.effort_name();
        style::list(ui, "esfuerzo", Closed::Field(width), shown, |ui| {
            self.efforts(ui);
        })
    }

    fn mode(&mut self, ui: &mut Ui, width: f32) -> Response {
        let shown = self.mode_name();
        style::list(ui, "permisos", Closed::Field(width), shown, |ui| {
            self.modes(ui);
        })
    }

    /// El modelo, el esfuerzo y los permisos en una sola lista, que cerrada los resume.
    fn all(&mut self, ui: &mut Ui, width: f32) -> Response {
        let Options {
            model,
            effort,
            mode,
        } = self.options.clone().or(self.defaults.clone());
        let known = [
            model
                .as_deref()
                .map(|id| settings::model(self.provider, &self.catalog, id)),
            effort.map(|effort| {
                let effort = settings::effort(effort).to_lowercase();
                t!("agent.effort", effort = effort).into_owned()
            }),
            mode.map(|mode| settings::mode(mode).to_lowercase()),
        ];
        let known: Vec<_> = known.into_iter().flatten().collect();
        let shown = match known.is_empty() {
            true => t!("new_agent.usual_settings").into_owned(),
            false => known.join(", "),
        };
        style::list(ui, "ajustes", Closed::Several(width), shown, |ui| {
            ui.set_min_width(260.0);
            ui.label(t!("settings.model"));
            self.models(ui);
            ui.separator();
            ui.label(t!("settings.effort_title"));
            self.efforts(ui);
            ui.separator();
            ui.label(t!("settings.mode_title"));
            self.modes(ui);
        })
    }

    fn models(&mut self, ui: &mut Ui) {
        let default = usual(self.default_model());
        let options: Vec<_> = self
            .catalog
            .models
            .iter()
            .map(|model| {
                let name = settings::model(self.provider, &self.catalog, &model.id);
                (model.id.clone(), name)
            })
            .collect();
        pick(ui, &mut self.options.model, &options, &default);
    }

    fn efforts(&mut self, ui: &mut Ui) {
        let default = usual(self.defaults.effort.map(settings::effort));
        let chosen = self.options.model.as_deref();
        let options: Vec<_> = self
            .catalog
            .efforts(self.provider, chosen)
            .into_iter()
            .map(|effort| (effort, settings::effort(effort)))
            .collect();
        pick(ui, &mut self.options.effort, &options, &default);
    }

    fn modes(&mut self, ui: &mut Ui) {
        let default = self.usual_mode();
        let options: Vec<_> = modes(self.provider)
            .iter()
            .map(|mode| (*mode, settings::mode(*mode)))
            .collect();
        pick(ui, &mut self.options.mode, &options, &default);
    }

    /// El modelo que define el workspace, con su nombre.
    fn default_model(&self) -> Option<String> {
        let id = self.defaults.model.as_deref()?;
        Some(settings::model(self.provider, &self.catalog, id))
    }

    fn model_name(&self) -> String {
        let default = || usual(self.default_model()).into_owned();
        let chosen = self.options.model.as_deref();
        let name = |id| settings::model(self.provider, &self.catalog, id);
        chosen.map_or_else(default, name)
    }

    fn effort_name(&self) -> String {
        let default = || usual(self.defaults.effort.map(settings::effort)).into_owned();
        self.options.effort.map_or_else(default, settings::effort)
    }

    fn mode_name(&self) -> String {
        let default = || self.usual_mode().into_owned();
        self.options.mode.map_or_else(default, settings::mode)
    }

    fn usual_mode(&self) -> Cow<'static, str> {
        match self.defaults.mode.map(settings::mode) {
            Some(name) => t!("new_agent.from_workspace_mode", name = name),
            None => t!("new_agent.usual_mode"),
        }
    }
}

/// Lo que rige sin elegir nada: lo del workspace o lo de la persona.
fn usual(from_workspace: Option<String>) -> Cow<'static, str> {
    match from_workspace {
        Some(name) => t!("new_agent.from_workspace", name = name),
        None => t!("new_agent.usual"),
    }
}

/// Lo que se puede elegir, con lo del workspace como primera opción.
fn pick<T: Clone + PartialEq>(
    ui: &mut Ui,
    chosen: &mut Option<T>,
    options: &[(T, String)],
    default: &str,
) {
    ui.selectable_value(chosen, None, default);
    for (value, name) in options {
        ui.selectable_value(chosen, Some(value.clone()), name);
    }
}

/// Uno de los ajustes del formulario, del ancho que se le dé.
type Control = fn(&mut Form, &mut Ui, &Desk, f32) -> Response;

/// La ventana. Responde `true` cuando hay que cerrarla.
pub fn dialog(ctx: &Context, form: &mut Form, desk: &Desk, actions: &mut Vec<Action>) -> bool {
    let modal = style::modal(ctx, "nuevo-agente", 640.0, |ui| {
        ui.spacing_mut().item_spacing.y = 14.0;
        ui.label(
            RichText::new(t!("work.new_agent"))
                .size(22.0)
                .color(colors().strong),
        );
        let prompt = ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            let label = ui.label(style::strong(t!("new_agent.what")));
            form.prompt(ui, "pedido", &t!("new_agent.example"))
                .labelled_by(label.id)
        });
        let prompt = prompt.inner;
        // El foco parte en el pedido, una sola vez.
        if prompt.has_focus() {
            form.is_ready = true;
        } else if !form.is_ready {
            prompt.request_focus();
        }
        let width = (ui.available_width() - 14.0) / 2.0;
        let mut row = |controls: [(Cow<'_, str>, Control); 2]| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                for (name, control) in controls {
                    ui.vertical(|ui| {
                        ui.set_width(width);
                        ui.spacing_mut().item_spacing.y = 6.0;
                        let label = ui.label(style::strong(name));
                        control(form, ui, desk, width).labelled_by(label.id);
                    });
                }
            });
        };
        row([
            (t!("new_agent.where"), Form::place),
            (t!("settings.model"), |form, ui, _, width| {
                form.model(ui, width)
            }),
        ]);
        row([
            (t!("settings.effort_title"), |form, ui, _, width| {
                form.effort(ui, width)
            }),
            (t!("settings.mode_title"), |form, ui, _, width| {
                form.mode(ui, width)
            }),
        ]);
        let note = i18n::count("new_agent.note", desk.workspace.repos.len());
        ui.label(note.replace("%{agent}", form.provider.short_name()));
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
                    let hint = t!("new_agent.hint", agent = form.provider.short_name());
                    let prompt = form.prompt(ui, "pedido-inicio", &hint);
                    style::name(&prompt, Role::MultilineTextInput, &t!("new_agent.what"));
                    let start = t!("new_agent.start");
                    let room = style::width_of(ui, &[&start]);
                    let lists = |ui: &mut Ui| {
                        ui.horizontal_wrapped(|ui| {
                            let place = form.place(ui, desk, 210.0);
                            style::name(&place, Role::ComboBox, &t!("new_agent.where"));
                            let settings = form.all(ui, 210.0);
                            style::name(&settings, Role::ComboBox, &t!("new_agent.settings"));
                        });
                    };
                    let start = style::entry(ui, room, lists, |ui| {
                        style::primary(ui, true, start.clone()).clicked()
                    });
                    // Con una ventana encima, el atajo es de ella.
                    let alone = ui.memory(|memory| memory.top_modal_layer().is_none());
                    if start || (alone && submitted(ui)) {
                        form.start(desk, actions);
                    }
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
                actions.push(Action::Agent(AgentAction::StartAgent {
                    provider: conversation.provider,
                    place: desk.place(repo.as_deref()),
                    options: Options::default(),
                    start: Start::Resume {
                        id: conversation.id.clone(),
                        title: conversation.title.clone(),
                        prompt: String::new(),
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
            ui.label(conversation.provider.name());
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let title = style::strong(&conversation.title);
                ui.add(egui::Label::new(title).truncate());
            });
        });
    });
}
