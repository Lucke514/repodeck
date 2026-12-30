//! Ajustes y «Borrar mis datos de este computador». Trabaja sobre una copia de lo guardado, y
//! devuelve lo que pidió la persona.

mod agent_update;
mod agents;
mod notices;

use eframe::egui::{
    self, Align, Button, Color32, Context, Id, Layout, RichText, ScrollArea, Stroke, TextureHandle,
    Ui, vec2,
};
use rust_i18n::t;

use crate::core::preferences::Preferences;
use crate::core::profile::Profile;
use crate::core::provider::Provider;
use crate::features::welcome;
use crate::features::work::Desk;
use crate::services::agent::readiness::Statuses;
use crate::services::github::{Connection, Failure, State};
use crate::services::notices::Support;
use crate::services::tools::Tools;
use crate::services::update::Updater;
use crate::ui::signin::{AgentSignIn, Outcome, SignIn};
use crate::ui::style;
use crate::ui::theme::colors;
use crate::ui::update_view::{self, Press};

const WIDTH: f32 = 492.0;

pub struct Settings {
    /// El nombre que se está escribiendo.
    pub name: String,
    /// Una copia: la guardada no cambia hasta «Guardar».
    pub preferences: Preferences,
    signin: Option<SignIn>,
    /// Reemplaza el contenido mientras la persona inicia sesión en un agente.
    agent_signin: Option<AgentSignIn>,
    /// Reemplaza el contenido mientras se actualiza un agente.
    agent_update: Option<agent_update::AgentUpdate>,
    confirming: bool,
    /// El botón al que vuelve el teclado al cerrar la confirmación.
    refocus: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Save,
    Cancel,
    PickFolder,
    /// Ya confirmado.
    Erase,
    Update(Press),
}

/// Lo que Ajustes muestra y no cambia por su cuenta.
pub struct Shown<'a> {
    pub tools: &'a Tools,
    pub connection: &'a mut Connection,
    pub readiness: &'a mut Statuses,
    pub profile: &'a Profile,
    pub photo: Option<&'a TextureHandle>,
    pub updater: &'a Updater,
    /// Si el sistema permite los avisos.
    pub notices: Support,
    /// Los workspaces abiertos, con sus agentes.
    pub desks: &'a [Desk],
    /// Hay una pregunta encima de Ajustes: las teclas son suyas.
    pub is_covered: bool,
}

impl Settings {
    pub fn open(
        ctx: &Context,
        tools: &Tools,
        connection: &mut Connection,
        profile: &Profile,
        preferences: &Preferences,
    ) -> Self {
        if connection.account().is_none() {
            connection.check(ctx, tools);
        }
        Self {
            name: profile.name.clone(),
            preferences: preferences.clone(),
            signin: None,
            agent_signin: None,
            agent_update: None,
            confirming: false,
            refocus: false,
        }
    }

    /// Pasa a la actualización de ese agente, como con su botón.
    pub fn update_agent(&mut self, ctx: &Context, provider: Provider) {
        self.agent_update = Some(agent_update::AgentUpdate::new(provider));
        ctx.request_repaint();
    }

    /// El agente cuyo programa se está actualizando ahora.
    pub fn updating(&mut self) -> Option<Provider> {
        self.agent_update.as_mut()?.running()
    }

    pub fn show(&mut self, ctx: &Context, shown: Shown<'_>) -> Option<Request> {
        if self.confirming {
            return self.confirm(ctx);
        }
        if self.agent_signin.is_some() {
            self.sign_in(ctx, shown);
            return None;
        }
        if self.agent_update.is_some() {
            self.update(ctx, shown);
            return None;
        }
        let modal = style::modal(ctx, "ajustes", WIDTH, |ui| {
            ui.spacing_mut().interact_size.y = 34.0;
            let room = ctx.content_rect().height() - 80.0;
            let area = ScrollArea::vertical()
                .max_height(room)
                .min_scrolled_height(room);
            style::scroll_in_modal(ui, area, |ui| self.content(ui, shown))
        });
        let dismissed = modal.should_close().then_some(Request::Cancel);
        modal.inner.or(dismissed)
    }

    fn content(&mut self, ui: &mut Ui, shown: Shown<'_>) -> Option<Request> {
        ui.spacing_mut().item_spacing.y = 8.0;
        ui.label(
            RichText::new(t!("settings_screen.title"))
                .size(22.0)
                .color(colors().strong),
        );
        if let Some(signin) = &mut self.signin {
            match signin.show(ui, shown.tools) {
                Outcome::Pending => {}
                Outcome::Done => {
                    self.signin = None;
                    shown.connection.check(ui.ctx(), shown.tools);
                }
                Outcome::Cancelled => self.signin = None,
            }
            return None;
        }
        let mut request = None;
        ui.add_space(6.0);
        let label = t!("settings_screen.name");
        let hint = t!("welcome.name_hint");
        style::labeled_field(ui, "nombre en ajustes", label, &mut self.name, &hint);
        ui.add_space(6.0);
        self.account(
            ui,
            shown.tools,
            shown.connection,
            shown.profile,
            shown.photo,
        );
        ui.add_space(6.0);
        if let Some(pick) = agents::section(ui, shown.readiness, shown.tools) {
            self.pick(ui.ctx(), pick, shown.tools);
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(style::strong(t!("language.label")));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.preferences.language_choices(ui);
            });
        });
        ui.add_space(6.0);
        if self.preferences.folder_field(ui) {
            request = Some(Request::PickFolder);
        }
        ui.add_space(6.0);
        self.preferences.theme_picker(ui);
        ui.add_space(6.0);
        notices::show(ui, &mut self.preferences, shown.notices);
        ui.add_space(6.0);
        if let Some(press) = update_view::version_row(ui, shown.updater) {
            request = Some(Request::Update(press));
        }
        if let Some(press) = update_view::notice(ui, shown.updater) {
            request = Some(Request::Update(press));
        }
        welcome::privacy(ui);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let can_save = self.preferences.folder_problem().is_none();
            let width = ui.available_width() - 108.0;
            let save = ui.allocate_ui_with_layout(
                vec2(width, 40.0),
                Layout::centered_and_justified(egui::Direction::LeftToRight),
                |ui| style::primary(ui, can_save, t!("settings_screen.save")),
            );
            if save.inner.clicked() {
                request = Some(Request::Save);
            }
            let cancel = Button::new(style::strong(t!("confirm.cancel"))).fill(colors().button);
            if ui.add_sized(vec2(100.0, 40.0), cancel).clicked() {
                request = Some(Request::Cancel);
            }
        });
        let erase = RichText::new(t!("settings_screen.delete")).color(colors().error);
        let erase = Button::new(erase)
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::NONE);
        let erase = ui.add_sized(vec2(ui.available_width(), 34.0), erase);
        if std::mem::take(&mut self.refocus) {
            erase.request_focus();
        }
        if erase.clicked() {
            self.confirming = true;
        }
        request
    }

    fn account(
        &mut self,
        ui: &mut Ui,
        tools: &Tools,
        connection: &mut Connection,
        profile: &Profile,
        photo: Option<&TextureHandle>,
    ) {
        let account = connection.account();
        let expired = matches!(connection.state(), State::Failed(Failure::SignedOut));
        let line = if expired {
            colors().warn
        } else {
            colors().line
        };
        let name = account.map_or(profile.name.as_str(), |account| account.display_name());
        let (mut connect, mut retry) = (false, false);
        welcome::account_box(ui, line, |ui| {
            style::avatar(ui, photo, name, 48.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.add_space(4.0);
                ui.label(style::strong(name).size(16.0));
                match connection.state() {
                    State::Connected(account) => {
                        let text = t!("welcome.on_github", login = account.login);
                        ui.label(RichText::new(text).color(colors().muted));
                    }
                    State::Failed(Failure::SignedOut) => {
                        ui.colored_label(colors().warn, t!("settings_screen.expired"));
                    }
                    State::Failed(failure) => {
                        ui.colored_label(colors().error, failure.message());
                    }
                    State::Unknown => {
                        ui.label(t!("welcome.checking"));
                    }
                }
            });
            ui.with_layout(
                Layout::right_to_left(Align::Center),
                |ui| match connection.state() {
                    State::Connected(_) => {
                        ui.colored_label(colors().ok, t!("welcome.connected"));
                        style::check_icon(ui);
                    }
                    State::Failed(Failure::SignedOut) => {
                        connect = style::secondary(ui, t!("github.connect")).clicked();
                    }
                    State::Failed(_) => {
                        retry = style::secondary(ui, t!("github.retry")).clicked();
                    }
                    State::Unknown => {
                        ui.spinner();
                    }
                },
            );
        });
        if connect {
            self.signin = Some(SignIn::start(ui.ctx(), tools));
        }
        if retry {
            connection.check(ui.ctx(), tools);
        }
    }

    fn confirm(&mut self, ctx: &Context) -> Option<Request> {
        let lists = [
            (
                t!("erase.deleted"),
                vec![
                    t!("erase.deleted_profile"),
                    t!("erase.deleted_folder"),
                    t!("erase.deleted_github"),
                    t!("erase.deleted_lists"),
                ],
            ),
            (
                t!("erase.kept"),
                vec![
                    t!("erase.kept_workspaces"),
                    t!("erase.kept_conversations"),
                    t!("erase.kept_github"),
                ],
            ),
        ];
        let modal = style::modal(ctx, "borrar mis datos", WIDTH, |ui| {
            ui.spacing_mut().interact_size.y = 34.0;
            let title = RichText::new(t!("erase.title")).size(22.0);
            ui.label(title.color(colors().strong));
            ui.add_space(8.0);
            ui.columns(2, |columns| {
                for (ui, (title, items)) in columns.iter_mut().zip(&lists) {
                    ui.label(style::strong(title.as_ref()));
                    for item in items {
                        ui.horizontal_top(|ui| {
                            ui.label("•");
                            ui.add(egui::Label::new(item.as_ref()).wrap());
                        });
                    }
                }
            });
            ui.add_space(8.0);
            ui.label(t!("erase.then"));
            ui.add_space(8.0);
            style::trailing(ui, |ui| {
                // Cancelar es la acción principal y la que recibe el teclado.
                let cancel = style::primary(ui, true, t!("confirm.cancel"));
                if ui.memory(|memory| memory.focused().is_none()) {
                    cancel.request_focus();
                }
                let erase = style::danger(ui, t!("erase.confirm"));
                (erase.clicked(), cancel.clicked())
            })
        });
        let (erase, cancel) = modal.inner;
        if erase {
            self.confirming = false;
            return Some(Request::Erase);
        }
        if cancel || modal.should_close() {
            self.confirming = false;
            self.refocus = true;
            ctx.memory_mut(|memory| memory.surrender_focus(Id::NULL));
        }
        None
    }
}
