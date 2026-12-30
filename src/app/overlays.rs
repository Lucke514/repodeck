//! Lo que va encima de la pantalla: las ventanas y la bienvenida.

use eframe::egui::{self, Context, Key, KeyboardShortcut, Memory, Ui};
use rust_i18n::t;

use super::App;
use crate::core::provider::Provider;
use crate::features::action::{Action, Closing, NavAction};
use crate::features::palette::{self, Palette};
use crate::features::publish::creation::{Answer, Pending};
use crate::features::publish::dialog::{self as publish_dialog, Publish};
use crate::features::repo::picker::{Picker, Request};
use crate::features::settings::{self as preferences_screen, Settings};
use crate::features::welcome;
use crate::features::work::dialog::Dialog;
use crate::features::work::{View, shortcut_mods, tray};

/// La ventana que la persona abrió sobre la pantalla. Hay una a la vez.
pub(super) enum Overlay {
    Settings(Box<Settings>),
    Picker(Box<Picker>),
    Publish(Box<Publish>),
    Palette(Palette),
}

impl App {
    pub(super) fn is_in_settings(&self) -> bool {
        matches!(self.overlay, Some(Overlay::Settings(_)))
    }

    /// El agente que se está actualizando en Ajustes.
    pub(super) fn updating(&mut self) -> Option<Provider> {
        match &mut self.overlay {
            Some(Overlay::Settings(settings)) => settings.updating(),
            _ => None,
        }
    }

    /// «Nuevo agente» y «Seguir con otro agente» esperan a que se cierre Ajustes, con lo escrito y
    /// sin recibir teclas.
    pub(super) fn form_waits(&self) -> bool {
        let dialog = &self.bench.dialog;
        let is_form = matches!(dialog, Some(Dialog::New(_) | Dialog::Continue { .. }));
        self.is_in_settings() && is_form
    }

    /// Deja el teclado en `button` cuando ya no esté la ventana que lo tapaba.
    pub(super) fn focus_back(&mut self, ctx: &Context, button: egui::Id) {
        self.opener = Some((button, 0));
        self.give_back(ctx);
    }

    pub(super) fn open_settings(&mut self, ctx: &Context, opener: Option<egui::Id>) {
        self.bench.card = None;
        self.opener = opener.map(|button| (button, 0));
        self.bench.readiness.check(ctx, &self.environment.tools);
        let settings = Settings::open(
            ctx,
            &self.environment.tools,
            &mut self.connection,
            &self.profile,
            &self.preferences,
        );
        self.overlay = Some(Overlay::Settings(Box::new(settings)));
        self.environment.notices.recheck();
    }

    /// Vuelve a donde estaba la persona, con lo guardado.
    fn close_settings(&mut self, ctx: &Context) {
        if !self.is_in_settings() {
            return;
        }
        self.overlay = None;
        self.preferences.apply(ctx);
        self.give_back(ctx);
    }

    /// Deja pendiente devolver el teclado a donde estaba antes de abrir la ventana.
    fn give_back(&mut self, ctx: &Context) {
        if let Some((_, frames)) = &mut self.opener {
            *frames = 2;
        }
        ctx.request_repaint();
    }

    /// El atajo de la paleta y, con ella abierta, sus teclas. Va antes de dibujar, para que nada
    /// de esto llegue a una terminal ni a un cuadro de texto.
    pub(super) fn palette_keys(&mut self, ctx: &Context) {
        let shortcut = KeyboardShortcut::new(shortcut_mods(), Key::K);
        let pressed = ctx.input_mut(|input| input.consume_shortcut(&shortcut));
        // Lo que aparece encima manda. Al pedir cerrar la ventana, también la pregunta de un panel.
        let is_under = self.bench.dialog.is_some()
            || self.creation.is_asking()
            || ctx.input(|input| input.viewport().close_requested());
        if is_under && matches!(self.overlay, Some(Overlay::Palette(_))) {
            self.close_palette(ctx);
        }
        match &mut self.overlay {
            Some(Overlay::Palette(_)) if pressed => self.close_palette(ctx),
            Some(Overlay::Palette(palette)) => palette.take_keys(ctx),
            None if pressed => self.open_palette(ctx),
            _ => {}
        }
    }

    /// No se abre en la bienvenida ni con otra ventana, diálogo o pregunta encima.
    fn open_palette(&mut self, ctx: &Context) {
        let covered = self.welcome.is_some()
            || self.bench.dialog.is_some()
            || self.creation.is_asking()
            || ctx.memory(|memory| memory.top_modal_layer().is_some());
        if covered {
            return;
        }
        // Si todavía se estaba devolviendo el teclado, es a ese control.
        let pending = self.opener.map(|(control, _)| control);
        // Con la bandeja abierta, que se cierra, es a su botón.
        let tray = self.bench.tray.take().map(|_| tray::button_id());
        let focused = tray.or_else(|| ctx.memory(Memory::focused)).or(pending);
        self.opener = focused.map(|control| (control, 0));
        self.bench.card = None;
        self.overlay = Some(Overlay::Palette(Palette::default()));
    }

    fn close_palette(&mut self, ctx: &Context) {
        self.overlay = None;
        self.give_back(ctx);
    }

    pub(super) fn show_palette(&mut self, ctx: &Context, actions: &mut Vec<Action>) {
        let Some(Overlay::Palette(palette)) = &mut self.overlay else {
            return;
        };
        let shown = palette::Shown {
            desks: &self.bench.desks,
            front: self.bench.front(),
            seen: self.bench.seen.list(),
        };
        match palette.show(ctx, &shown) {
            None => {}
            Some(palette::Request::Close) => self.close_palette(ctx),
            Some(palette::Request::Settings) => {
                self.overlay = None;
                let opener = self.opener.take().map(|(control, _)| control);
                self.open_settings(ctx, opener);
            }
            // Lo elegido decide a dónde va el teclado.
            Some(palette::Request::Do(chosen)) => {
                self.overlay = None;
                self.opener = None;
                actions.extend(chosen);
                ctx.request_repaint();
            }
        }
    }

    /// Devuelve el teclado cuando el fondo ya no está tapado por Ajustes: recién al segundo cuadro.
    /// Si quedó una pregunta abierta, como al borrar con agentes trabajando, espera a que se cierre.
    pub(super) fn return_focus(&mut self, ctx: &Context) {
        if self.is_in_settings() || self.bench.dialog.is_some() {
            return;
        }
        if let Some((button, frames)) = &mut self.opener
            && *frames > 0
        {
            *frames -= 1;
            if *frames == 0 {
                ctx.memory_mut(|memory| memory.request_focus(*button));
                self.opener = None;
            }
            ctx.request_repaint();
        }
    }

    pub(super) fn show_settings(&mut self, ctx: &Context, actions: &mut Vec<Action>) {
        let asks = self.bench.dialog.is_some() && !self.form_waits();
        let desk = self.bench.front().and_then(|at| self.bench.desks.get(at));
        let panel_asks =
            desk.is_some_and(|desk| matches!(&desk.view, View::Panel(panel) if panel.is_leaving()));
        let is_covered = asks || panel_asks || self.creation.is_asking();
        let Some(Overlay::Settings(settings)) = &mut self.overlay else {
            return;
        };
        let shown = preferences_screen::Shown {
            tools: &self.environment.tools,
            connection: &mut self.connection,
            readiness: &mut self.bench.readiness,
            profile: &self.profile,
            photo: self.photo.as_ref(),
            updater: &self.updater,
            notices: self.environment.notices.support(),
            desks: &self.bench.desks,
            is_covered,
        };
        match settings.show(ctx, shown) {
            None => {}
            Some(preferences_screen::Request::Cancel) => self.close_settings(ctx),
            Some(preferences_screen::Request::Save) => {
                self.preferences = settings.preferences.clone();
                let name = settings.name.clone();
                self.profile.rename(name, self.connection.account());
                self.close_settings(ctx);
            }
            Some(preferences_screen::Request::PickFolder) => {
                let start = settings.preferences.start_folder();
                let title = t!("folder.label");
                let picked = (self.environment.pick_folder)(&title, true, start.as_deref());
                if let Some(path) = picked {
                    settings.preferences.set_folder(&path);
                }
            }
            Some(preferences_screen::Request::Update(press)) => actions.push(Action::Update(press)),
            Some(preferences_screen::Request::Erase) => {
                // Sin Ajustes encima: un panel con cambios o un agente pueden tener que preguntar.
                self.close_settings(ctx);
                actions.push(Action::Nav(NavAction::Close(Closing::Erase)));
            }
        }
    }

    pub(super) fn show_publish(&mut self, ctx: &Context, actions: &mut Vec<Action>) {
        let Some(Overlay::Publish(publish)) = &mut self.overlay else {
            return;
        };
        let request = publish.show(ctx, &self.environment.tools, &mut self.connection);
        if request.is_some() {
            self.overlay = None;
        }
        let Some(desk) = self.bench.desk() else {
            return;
        };
        match request {
            Some(publish_dialog::Request::Close | publish_dialog::Request::Done) => {
                desk.reread(ctx);
            }
            Some(publish_dialog::Request::AskAgent(prompt)) => actions.push(desk.ask(prompt)),
            None => {}
        }
    }

    pub(super) fn show_picker(&mut self, ctx: &Context) {
        let front = self.bench.front();
        let Some(Overlay::Picker(picker)) = &mut self.overlay else {
            return;
        };
        let desk = front.and_then(|front| self.bench.desks.get(front));
        let name = desk.map(|desk| desk.workspace.name());
        let repos = desk.map(|desk| &desk.workspace.repos[..]);
        let request = picker.show(
            ctx,
            &self.environment.tools,
            &mut self.connection,
            &mut self.url_form,
            name.as_deref().zip(repos),
        );
        match request {
            Some(Request::Close) => self.overlay = None,
            Some(Request::AddUrl) => self.add_url(ctx),
            Some(Request::Add { repos, clone }) => self.add_repos(ctx, &repos, clone),
            None => {}
        }
    }

    /// El aviso de la carpeta dentro de otro repo, y la firma que falta.
    pub(super) fn show_creation(&mut self, ctx: &Context) {
        match self.creation.show_nested(ctx) {
            Some(Answer::Go(place, Pending::Create)) => self.create(ctx, place),
            // La carpeta ya está en la ventana de repos, que sigue abierta.
            Some(Answer::Go(_, Pending::AddRepos { repos, clone })) => {
                self.add_repos(ctx, &repos, clone);
            }
            Some(Answer::Cancel) => {
                if let Some(picker) = self.picker() {
                    picker.place = None;
                }
            }
            None => {}
        }
        if let Some(err) = self.creation.show_signature(ctx, &self.environment.tools) {
            self.bench.say(err);
        }
    }

    pub(super) fn show_welcome(&mut self, ui: &mut Ui) {
        let Some(welcome) = &mut self.welcome else {
            return;
        };
        let fields = welcome::Fields {
            connection: &mut self.connection,
            profile: &mut self.profile,
            photo: self.photo.as_ref(),
            preferences: &mut self.preferences,
        };
        let request = egui::CentralPanel::default()
            .show(ui, |ui| welcome.show(ui, &self.environment.tools, fields))
            .inner;
        match request {
            Some(welcome::Request::Start) => {
                self.welcome = None;
                // Durante la bienvenida la persona pudo instalar un agente.
                for provider in Provider::ALL {
                    let tools = &self.environment.tools;
                    self.bench.readiness.recheck(ui.ctx(), tools, provider);
                }
                ui.ctx().request_repaint();
            }
            Some(welcome::Request::PickFolder) => {
                let title = t!("folder.label");
                if let Some(path) = self.ask_folder(&title, true, None) {
                    self.preferences.set_folder(&path);
                }
            }
            None => {}
        }
    }
}
