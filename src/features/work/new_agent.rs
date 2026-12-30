//! Empezar un agente: qué hacer, dónde y con qué ajustes. Es una ventana y también lo que se ve en
//! un workspace sin agentes, junto a las últimas conversaciones.

use std::borrow::Cow;

use eframe::egui::{
    self, Align, Context, Id, Key, Label, Layout, Modifiers, Response, RichText, TextEdit, Ui,
    UiBuilder, accesskit::Role,
};
use rust_i18n::t;

use super::{Desk, Parcel, settings};
use crate::core::conversations::Conversations;
use crate::core::conversations::{Conversation, now};
use crate::core::dates;
use crate::core::git::RepoState;
use crate::core::i18n;
use crate::core::provider::Provider;
use crate::core::recommendation::{Reason, Recommendation, State, recommend};
use crate::features::action::{Action, AgentAction};
use crate::services::agent::readiness::{Readiness, Statuses, dotted};
use crate::services::agent::{Catalog, Catalogs, Options, Start, defaults, modes};
use crate::services::tools::Tools;
use crate::ui::icons::Icon;
use crate::ui::style::{self, Closed};
use crate::ui::theme::colors;

/// Los renglones del pedido y el alto desde el que se desplaza.
const PROMPT: (usize, f32) = (3, 180.0);

/// Lo que el formulario necesita saber de los agentes.
pub struct Agents<'a> {
    pub readiness: &'a Statuses,
    pub catalogs: &'a mut Catalogs,
    pub conversations: &'a Conversations,
    pub tools: &'a Tools,
}

/// Con qué agente se empezaría, si alguno sirve, y cuál se recomienda.
#[derive(Clone, Copy)]
pub(super) struct Pick {
    pub agent: Option<Provider>,
    recommended: Option<Recommendation>,
}

/// Lo que cambia al seguir el trabajo de otro agente.
#[derive(Debug)]
pub(super) struct Passing {
    /// El que se deja.
    pub from: Provider,
    pub is_working: bool,
    /// Los que llegaron a su límite.
    pub limited: Vec<Provider>,
}

/// Lo que se va llenando.
#[derive(Debug, Default)]
pub struct Form {
    pub(super) prompt: String,
    /// El que eligió la persona. Sin elección, se sigue la recomendación.
    pub(super) chosen: Option<Provider>,
    /// De cuál son los ajustes.
    pub(super) provider: Provider,
    repo: Option<String>,
    pub(super) options: Options,
    /// Lo que rige si no se elige otra cosa.
    defaults: Options,
    /// La ventana ya le dio el foco al pedido.
    pub(super) is_ready: bool,
    pub(super) passing: Option<Passing>,
    /// Los comentarios que lleva el pedido.
    parcel: Option<Parcel>,
}

impl Form {
    pub fn new(desk: &Desk, repo: Option<String>) -> Self {
        let provider = Provider::default();
        Self {
            provider,
            repo,
            defaults: defaults(provider, &desk.workspace.root),
            ..Self::default()
        }
    }

    /// Con el pedido ya escrito: los comentarios de los cambios.
    pub fn with_comments(desk: &Desk, parcel: Parcel) -> Self {
        Self {
            prompt: parcel.message().to_owned(),
            parcel: Some(parcel),
            ..Self::new(desk, None)
        }
    }

    /// Pone el formulario en el agente que corresponde ahora. Los ajustes de otro no quedan.
    pub(super) fn follow(&mut self, ctx: &Context, desk: &Desk, agents: &mut Agents<'_>) -> Pick {
        let folder = self.repo.as_deref().map(|repo| desk.place(Some(repo)).cwd);
        let state = |provider| agents.readiness.state(provider);
        let root = &desk.workspace.root;
        // Ni el que se deja ni los que están en su límite se recomiendan.
        let passing = self.passing.as_ref();
        let is_from = |provider| passing.is_some_and(|it| it.from == provider);
        let offered = |provider| match passing {
            Some(it) if it.from == provider || it.limited.contains(&provider) => State::Unavailable,
            _ => state(provider),
        };
        let recommended = recommend(agents.conversations, root, folder.as_deref(), offered);
        // Lo que eligió se respeta, mientras se pueda abrir.
        let chosen = self
            .chosen
            .filter(|chosen| state(*chosen) != State::Unavailable && !is_from(*chosen));
        let agent = chosen.or(recommended.map(|recommended| recommended.provider));
        if let Some(agent) = agent {
            if agent != self.provider {
                self.provider = agent;
                self.options = Options::default();
                self.defaults = defaults(agent, root);
            }
            agents.catalogs.load(ctx, agents.tools, agent);
        }
        Pick { agent, recommended }
    }

    fn start(&mut self, desk: &Desk, actions: &mut Vec<Action>) {
        // Solo se sigue a los que van en el pedido: la persona pudo quitarlos o cambiarlos.
        let parcel = self.parcel.take();
        if let Some(parcel) = parcel.and_then(|parcel| parcel.kept_in(&self.prompt)) {
            actions.push(Action::CommentsLeaving(parcel));
        }
        actions.push(Action::Agent(AgentAction::StartAgent {
            provider: self.provider,
            place: desk.place(self.repo.as_deref()),
            options: std::mem::take(&mut self.options),
            start: Start::New(std::mem::take(&mut self.prompt)),
        }));
        // El siguiente parte de la recomendación.
        self.chosen = None;
    }

    /// El campo del pedido, con sus renglones a la vista y el alto desde el que se desplaza.
    pub(super) fn prompt(
        &mut self,
        ui: &mut Ui,
        id: &'static str,
        hint: &str,
        (rows, height): (usize, f32),
    ) -> Response {
        let edit = TextEdit::multiline(&mut self.prompt)
            .id(Id::unique(id))
            .hint_text(hint)
            .text_color(colors().strong)
            .margin(egui::Margin::symmetric(12, 10))
            .desired_rows(rows)
            .desired_width(f32::INFINITY);
        egui::ScrollArea::vertical()
            .id_salt(id)
            .max_height(height)
            // La barra va en el margen del campo.
            .content_margin(0.0)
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

    fn model(&mut self, ui: &mut Ui, catalog: &Catalog, width: f32) -> Response {
        let shown = self.model_name(catalog);
        style::list(ui, "modelo", Closed::Field(width), shown, |ui| {
            self.models(ui, catalog);
        })
    }

    fn effort(&mut self, ui: &mut Ui, catalog: &Catalog, width: f32) -> Response {
        let shown = self.effort_name();
        style::list(ui, "esfuerzo", Closed::Field(width), shown, |ui| {
            self.efforts(ui, catalog);
        })
    }

    fn mode(&mut self, ui: &mut Ui, width: f32) -> Response {
        let shown = self.mode_name();
        style::list(ui, "permisos", Closed::Field(width), shown, |ui| {
            self.modes(ui);
        })
    }

    /// El modelo, el esfuerzo y los permisos en una sola lista, que cerrada los resume.
    fn all(&mut self, ui: &mut Ui, catalog: &Catalog, width: f32) -> Response {
        let Options {
            model,
            effort,
            mode,
        } = self.options.clone().or(self.defaults.clone());
        let known = [
            model
                .as_deref()
                .map(|id| settings::model(self.provider, catalog, id)),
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
            self.models(ui, catalog);
            ui.separator();
            ui.label(t!("settings.effort_title"));
            self.efforts(ui, catalog);
            ui.separator();
            ui.label(t!("settings.mode_title"));
            self.modes(ui);
        })
    }

    fn models(&mut self, ui: &mut Ui, catalog: &Catalog) {
        let default = usual(self.default_model(catalog));
        let options: Vec<_> = catalog
            .models
            .iter()
            .map(|model| {
                let name = settings::model(self.provider, catalog, &model.id);
                (model.id.clone(), name)
            })
            .collect();
        let before = self.options.model.clone();
        pick(ui, &mut self.options.model, &options, &default);
        if self.options.model != before {
            // El esfuerzo elegido puede no servir con este.
            let offered = catalog.efforts(self.provider, self.options.model.as_deref());
            let accepted = |effort: &_| offered.contains(effort);
            self.options.effort = self.options.effort.filter(accepted);
        }
    }

    fn efforts(&mut self, ui: &mut Ui, catalog: &Catalog) {
        let default = usual(self.defaults.effort.map(settings::effort));
        let chosen = self.options.model.as_deref();
        let options: Vec<_> = catalog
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
    fn default_model(&self, catalog: &Catalog) -> Option<String> {
        let id = self.defaults.model.as_deref()?;
        Some(settings::model(self.provider, catalog, id))
    }

    fn model_name(&self, catalog: &Catalog) -> String {
        let default = || usual(self.default_model(catalog)).into_owned();
        let chosen = self.options.model.as_deref();
        let name = |id| settings::model(self.provider, catalog, id);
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

    /// El modelo, el esfuerzo y los permisos, cada uno en su lista.
    pub(super) fn settings_row(&mut self, ui: &mut Ui, catalogs: &Catalogs) {
        let width = (ui.available_width() - 28.0) / 3.0;
        let catalog = catalogs.of(self.provider);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            labeled(ui, width, t!("settings.model"), |ui| {
                self.model(ui, catalog, width)
            });
            labeled(ui, width, t!("settings.effort_title"), |ui| {
                self.effort(ui, catalog, width)
            });
            labeled(ui, width, t!("settings.mode_title"), |ui| {
                self.mode(ui, width)
            });
        });
    }

    /// Lo que dice la tarjeta de un agente, y si se puede elegir.
    fn card(
        &self,
        readiness: &Statuses,
        provider: Provider,
        recommended: bool,
    ) -> (Cow<'static, str>, bool) {
        let enabled = readiness.state(provider) != State::Unavailable;
        if let Some(passing) = &self.passing {
            let is_from = passing.from == provider;
            let is_limited = passing.limited.contains(&provider);
            if is_limited && (is_from || enabled) {
                return (t!("continue.limit"), !is_from);
            }
            if is_from {
                let state = match passing.is_working {
                    true => t!("work.state.working"),
                    false => t!("continue.in_use"),
                };
                return (state, false);
            }
        }
        (status(readiness.of(provider), recommended), enabled)
    }

    /// Los tres agentes a la vista, con su estado.
    pub(super) fn agent_cards(&mut self, ui: &mut Ui, readiness: &Statuses, pick: Pick) {
        const GAP: f32 = 6.0;
        const LEAST: f32 = 170.0;
        let width = ((ui.available_width() - 2.0 * GAP) / 3.0)
            .floor()
            .max(LEAST);
        let label = ui.label(style::strong(t!("new_agent.agent")));
        let group = UiBuilder::new().accessibility_role(Role::RadioGroup);
        ui.scope_builder(group, |ui| {
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.push_labelled_by(label.id.accesskit_id());
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                for provider in Provider::ALL {
                    let recommended = pick.recommended.map(|it| it.provider) == Some(provider);
                    let (state, enabled) = self.card(readiness, provider, recommended);
                    let on = pick.agent == Some(provider);
                    let card = style::state_card(ui, width, on, enabled, provider.name(), &state);
                    if card.clicked() {
                        self.chosen = Some(provider);
                    }
                }
            });
        });
    }

    /// Los agentes en una lista.
    fn agent_list(
        &mut self,
        ui: &mut Ui,
        readiness: &Statuses,
        pick: Pick,
        width: f32,
    ) -> Response {
        let shown = match pick.agent {
            Some(agent) => agent.name().to_owned(),
            None => t!("new_agent.agent").into_owned(),
        };
        style::list(ui, "agente", Closed::Field(width), shown, |ui| {
            for provider in Provider::ALL {
                let enabled = readiness.state(provider) != State::Unavailable;
                let text = match enabled {
                    true => provider.name().to_owned(),
                    false => {
                        let state = status(readiness.of(provider), false);
                        format!("{}, {state}", provider.name())
                    }
                };
                let on = pick.agent == Some(provider);
                let option = egui::Button::selectable(on, text);
                if ui.add_enabled(enabled, option).clicked() {
                    self.chosen = Some(provider);
                }
            }
        })
    }

    /// Por qué está elegido ese agente, o qué pasa con él. En la ventana el agente ya se ve, y en
    /// el inicio (`named`) la frase lo nombra.
    pub(super) fn explain(&self, ui: &mut Ui, readiness: &Statuses, pick: Pick, named: bool) {
        let Some(agent) = pick.agent else {
            if self.passing.is_some() {
                warn(ui, t!("continue.none"));
                return;
            }
            let mut agents = Provider::ALL.into_iter();
            let none = agents.all(|agent| readiness.of(agent) == Some(Readiness::Missing));
            warn(
                ui,
                match none {
                    true => t!("new_agent.none_installed"),
                    false => t!("new_agent.none_ready"),
                },
            );
            return;
        };
        let name = agent.name();
        let found = readiness.of(agent);
        if matches!(found, Some(Readiness::Unknown(_))) {
            warn(ui, t!("new_agent.unchecked", agent = name));
        } else if self.chosen == Some(agent) {
            ui.label(match self.passing {
                Some(_) => t!("continue.chosen", agent = name),
                None => t!("new_agent.chosen", agent = name),
            });
        } else if let Some(recommended) = pick.recommended {
            let group = if named { "recommend" } else { "reason" };
            let key = match recommended.reason {
                Reason::Repo => "repo",
                Reason::Workspace => "workspace",
                Reason::Order => "order",
            };
            let repo = self.repo.as_deref().unwrap_or_default();
            // Después del que se deja, que es el último que se usó.
            let text = match &self.passing {
                Some(_) if recommended.reason != Reason::Order => {
                    t!(format!("continue.reason.{key}"))
                }
                _ => t!(format!("new_agent.{group}.{key}")),
            };
            let from = self.passing.as_ref().map_or("", |it| it.from.name());
            let text = text.replace("%{agent}", name).replace("%{repo}", repo);
            ui.label(text.replace("%{from}", from));
        }
        if let Some(Readiness::Outdated { found, needed }) = found {
            let (found, needed) = (dotted(found), dotted(needed));
            warn(ui, t!("readiness.outdated", found = found, needed = needed));
        }
    }
}

fn warn(ui: &mut Ui, text: Cow<'_, str>) {
    ui.label(RichText::new(text).color(colors().warn));
}

/// El renglón de un agente en el selector.
fn status(readiness: Option<Readiness>, recommended: bool) -> Cow<'static, str> {
    match readiness {
        None => t!("readiness.state.checking"),
        Some(Readiness::Missing) => t!("readiness.state.missing"),
        Some(Readiness::SignedOut) => t!("readiness.state.signed_out"),
        Some(Readiness::Unknown(_)) => t!("readiness.state.unknown"),
        Some(Readiness::Ready | Readiness::Outdated { .. }) if recommended => {
            t!("new_agent.recommended")
        }
        Some(Readiness::Ready | Readiness::Outdated { .. }) => t!("readiness.state.ready"),
    }
}

/// Lo que falta para usar los demás, con el botón para resolverlo. Responde dónde quedó el botón
/// si la persona lo pulsa. Sin ninguno listo no aparece: ya lo dice el formulario.
fn unavailable(ui: &mut Ui, readiness: &Statuses, pick: Pick) -> Option<Id> {
    pick.agent?;
    let lacking = |lack| {
        let agents = Provider::ALL.into_iter();
        let names: Vec<_> = agents
            .filter(|agent| readiness.of(*agent) == Some(lack))
            .map(Provider::name)
            .collect();
        let count = names.len();
        let joined = match names[..] {
            [first, second] => t!("new_agent.and", first = first, second = second).into_owned(),
            _ => names.concat(),
        };
        (count, joined)
    };
    let (missing, install) = lacking(Readiness::Missing);
    let (signed_out, sign_in) = lacking(Readiness::SignedOut);
    let text = match (missing, signed_out) {
        (0, 0) => return None,
        (count, 0) => i18n::count("new_agent.install", count).replace("%{names}", &install),
        (0, count) => i18n::count("new_agent.sign_in", count).replace("%{names}", &sign_in),
        _ => t!(
            "new_agent.install_or_sign_in",
            install = install,
            sign_in = sign_in
        )
        .into_owned(),
    };
    let open = t!("new_agent.open_settings");
    let room = style::width_of(ui, &[&open]);
    let content = |ui: &mut Ui| {
        ui.label(text);
    };
    style::entry(ui, room, content, |ui| {
        let button = style::secondary(ui, open);
        button.clicked().then_some(button.id)
    })
}

/// El aviso de que Codex y Antigravity no reciben el `CLAUDE.md` del workspace.
pub(super) fn claude_md(ui: &mut Ui, desk: &Desk, pick: Pick) {
    let Some(agent) = pick.agent.filter(|agent| *agent != Provider::Claude) else {
        return;
    };
    if !desk.has_claude_md {
        return;
    }
    ui.horizontal_top(|ui| {
        Icon::Document.show(ui);
        let text = t!("new_agent.no_claude_md", agent = agent.name());
        ui.add(Label::new(text).wrap());
    });
}

/// Un control de la ventana con su nombre arriba.
fn labeled(ui: &mut Ui, width: f32, name: Cow<'_, str>, control: impl FnOnce(&mut Ui) -> Response) {
    ui.vertical(|ui| {
        ui.set_width(width);
        ui.spacing_mut().item_spacing.y = 6.0;
        let label = ui.label(style::strong(name));
        control(ui).labelled_by(label.id);
    });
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

/// La ventana. Responde `true` cuando hay que cerrarla.
pub fn dialog(
    ctx: &Context,
    form: &mut Form,
    desk: &Desk,
    mut agents: Agents<'_>,
    actions: &mut Vec<Action>,
) -> bool {
    let modal = style::modal(ctx, "nuevo-agente", 640.0, |ui| {
        ui.spacing_mut().item_spacing.y = 14.0;
        // En una ventana baja se desplaza lo de arriba: los botones quedan siempre a la vista.
        let room = ui.ctx().content_rect().height() - 144.0;
        let area = egui::ScrollArea::vertical()
            .max_height(room)
            // Sin esto, una ventana recién abierta se queda con un alto menor.
            .min_scrolled_height(room)
            .auto_shrink([false, true]);
        let (pick, mut open_settings) =
            style::scroll_in_modal(ui, area, |ui| dialog_form(ui, form, desk, &mut agents));
        ui.add_space(8.0);
        let can_start = pick.agent.is_some();
        let (mut start, mut cancel) = (submitted(ui) && can_start, false);
        style::trailing(ui, |ui| {
            if !can_start {
                open_settings |= style::primary(ui, true, t!("new_agent.open_settings")).clicked();
            }
            start |= style::primary(ui, can_start, t!("new_agent.start")).clicked();
            cancel = style::secondary(ui, t!("confirm.cancel")).clicked();
        });
        if start {
            form.start(desk, actions);
        }
        if open_settings {
            actions.push(Action::OpenSettings(None));
            // La ventana espera detrás de Ajustes: al volver, el foco parte otra vez en el pedido.
            form.is_ready = false;
        }
        start || cancel
    });
    modal.inner || modal.should_close()
}

/// Lo que va sobre los botones de la ventana. Responde además si pidieron abrir Ajustes.
fn dialog_form(ui: &mut Ui, form: &mut Form, desk: &Desk, agents: &mut Agents<'_>) -> (Pick, bool) {
    ui.spacing_mut().item_spacing.y = 14.0;
    ui.label(
        RichText::new(t!("work.new_agent"))
            .size(22.0)
            .color(colors().strong),
    );
    let prompt = ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        let label = ui.label(style::strong(t!("new_agent.what")));
        form.prompt(ui, "pedido", &t!("new_agent.example"), PROMPT)
            .labelled_by(label.id)
    });
    let prompt = prompt.inner;
    // El foco parte en el pedido, una sola vez.
    if prompt.has_focus() {
        form.is_ready = true;
    } else if !form.is_ready {
        prompt.request_focus();
    }
    let width = ui.available_width();
    labeled(ui, width, t!("new_agent.where"), |ui| {
        form.place(ui, desk, width)
    });
    // Después del repo, que cambia la recomendación.
    let pick = form.follow(ui.ctx(), desk, agents);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        form.agent_cards(ui, agents.readiness, pick);
    });
    let pick = form.follow(ui.ctx(), desk, agents);
    form.explain(ui, agents.readiness, pick, false);
    let open_settings = unavailable(ui, agents.readiness, pick).is_some();
    form.settings_row(ui, agents.catalogs);
    claude_md(ui, desk, pick);
    ui.label(t!("new_agent.note"));
    (pick, open_settings)
}

/// Ctrl o Cmd con Enter, desde cualquier parte de la ventana.
pub(super) fn submitted(ui: &Ui) -> bool {
    ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::Enter))
}

/// Lo que se ve en un workspace cuando no hay nada elegido.
pub fn start_view(ui: &mut Ui, desk: &mut Desk, mut agents: Agents<'_>, actions: &mut Vec<Action>) {
    // El formulario es del workspace: se aparta mientras se dibuja, que también lo lee.
    let mut form = std::mem::take(&mut desk.form);
    start_form(ui, &mut form, desk, &mut agents, actions);
    desk.form = form;
}

fn start_form(
    ui: &mut Ui,
    form: &mut Form,
    desk: &Desk,
    agents: &mut Agents<'_>,
    actions: &mut Vec<Action>,
) {
    // El canal va en el margen de la página.
    let area = egui::ScrollArea::vertical().content_margin(0.0);
    area.show(ui, |ui| {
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
                style::card(ui, |ui| start_card(ui, form, desk, agents, actions));
                let last = agents.conversations.of_workspace(&desk.workspace.root);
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

fn start_card(
    ui: &mut Ui,
    form: &mut Form,
    desk: &Desk,
    agents: &mut Agents<'_>,
    actions: &mut Vec<Action>,
) {
    let prompt = form.prompt(ui, "pedido-inicio", &t!("new_agent.hint"), PROMPT);
    style::name(&prompt, Role::MultilineTextInput, &t!("new_agent.what"));
    let can_start = form.follow(ui.ctx(), desk, agents).agent.is_some();
    let start = t!("new_agent.start");
    let open = t!("new_agent.open_settings");
    let buttons: &[&str] = match can_start {
        true => &[&start],
        false => &[&start, &open],
    };
    let room = style::width_of(ui, buttons);
    let lists = |ui: &mut Ui| {
        ui.horizontal_wrapped(|ui| {
            let place = form.place(ui, desk, 190.0);
            style::name(&place, Role::ComboBox, &t!("new_agent.where"));
            let pick = form.follow(ui.ctx(), desk, agents);
            let agent = form.agent_list(ui, agents.readiness, pick, 150.0);
            style::name(&agent, Role::ComboBox, &t!("new_agent.agent"));
            form.follow(ui.ctx(), desk, agents);
            let catalog = agents.catalogs.of(form.provider);
            let settings = form.all(ui, catalog, 200.0);
            style::name(&settings, Role::ComboBox, &t!("new_agent.settings"));
        });
    };
    let (start, mut settings) = style::entry(ui, room, lists, |ui| {
        let start = style::primary(ui, can_start, start.clone()).clicked();
        let settings = (!can_start)
            .then(|| style::primary(ui, true, open.clone()))
            .and_then(|button| button.clicked().then_some(button.id));
        (start, settings)
    });
    let pick = form.follow(ui.ctx(), desk, agents);
    form.explain(ui, agents.readiness, pick, true);
    settings = settings.or(unavailable(ui, agents.readiness, pick));
    claude_md(ui, desk, pick);
    // Con una ventana encima, el atajo es de ella.
    let alone = ui.memory(|memory| memory.top_modal_layer().is_none());
    if start || (alone && submitted(ui) && pick.agent.is_some()) {
        form.start(desk, actions);
    }
    if let Some(button) = settings {
        actions.push(Action::OpenSettings(Some(button)));
    }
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
            let forget = Icon::Close.button(ui, &t!("agent.forget"));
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
                ui.add(Label::new(title).truncate());
            });
        });
    });
}
