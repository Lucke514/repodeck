//! La ventana: arma las piezas, las mantiene al día y reparte lo que pide cada pantalla.

mod dispatch;
mod erase;
mod home;
mod notices;
mod overlays;
mod repos;
mod workspaces;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{self, Context, TextureHandle, Ui};
use rust_i18n::t;

use crate::core::account::Account;
use crate::core::conversations::Conversations;
use crate::core::i18n;
use crate::core::preferences::Preferences;
use crate::core::profile::Profile;
use crate::core::recents::Recents;
use crate::core::scripts::Reviewed;
use crate::features::action::{Action, Closing, NavAction};
use crate::features::home::{Banner, Home};
use crate::features::publish::creation::Creation;
use crate::features::repo::picker::UrlForm;
use crate::features::verification::Verification;
use crate::features::welcome::{self, Welcome};
use crate::features::work::dialog::{self, Dialog};
use crate::features::work::notices::Watcher;
use crate::features::work::{
    Page, REFRESH_EVERY, Workbench, broken_commits, check_results, closing, overview, screen, tabs,
};
pub use crate::services::environment::Environment;
use crate::services::github::{self, Connection, Failure};
use crate::services::publish::{Identity, Trouble};
use crate::services::storage::REVIEWED_KEY;
use crate::services::task::Task;
use crate::services::tools::Tool;
use crate::services::update::{Channel, Reopen, Updater};
use crate::ui::photo::load_photo;
use crate::ui::style;
use crate::ui::theme::{self, colors};

use overlays::Overlay;

/// Cada cuánto se mira a los agentes, aunque nada cambie en la pantalla.
const LOOK_EVERY: Duration = Duration::from_secs(1);

pub struct App {
    environment: Environment,
    connection: Connection,
    profile: Profile,
    photo: Option<TextureHandle>,
    loading_photo: Task<Option<Vec<u8>>>,
    /// La bienvenida, hasta completarla una vez.
    welcome: Option<Welcome>,
    /// Qué programas faltan, cuando algo que los usa falló.
    checking_tools: Task<Result<Vec<Tool>, Failure>>,
    /// Los workspaces abiertos, sus agentes y lo que se ve.
    bench: Workbench,
    /// Cómo estaba cada agente, para saber qué avisar.
    watcher: Watcher,
    overlay: Option<Overlay>,
    url_form: UrlForm,
    creation: Creation,
    conversations: Conversations,
    /// Qué scripts revisó la persona en este computador.
    reviewed: Reviewed,
    quitting: bool,
    recents: Recents,
    /// Lo guardado: idioma, tema y carpeta para los workspaces.
    preferences: Preferences,
    home: Home,
    /// El inicio está a la vista: al entrar se vuelve a leer.
    at_home: bool,
    /// Algo de una carpeta que el inicio pide resolver.
    banner: Option<Banner>,
    /// La carpeta que se movió, mientras se convierte en workspace la que se eligió.
    moving: Option<PathBuf>,
    /// El botón al que vuelve el teclado al cerrar Ajustes, y cuántos cuadros falta esperar.
    opener: Option<(egui::Id, u8)>,
    /// Se borraron los datos y falta escribirlo.
    erasing: bool,
    /// Cuándo revisar lo que quedó escrito.
    checking_erase: Option<Instant>,
    updater: Updater,
    reopen: Reopen,
    /// El idioma que quedó anotado para lo que muestra Git. Ninguno sin workspaces abiertos.
    noted_language: Option<String>,
}

impl App {
    pub fn new(
        ctx: &Context,
        storage: Option<&dyn eframe::Storage>,
        initial: Option<PathBuf>,
    ) -> Self {
        Self::with_environment(ctx, storage, initial, Environment::default())
    }

    pub fn with_environment(
        ctx: &Context,
        storage: Option<&dyn eframe::Storage>,
        initial: Option<PathBuf>,
        mut environment: Environment,
    ) -> Self {
        environment.notices.wake(ctx);
        style::install(ctx, theme::Theme::default());
        let preferences = Preferences::load(storage);
        preferences.apply(ctx);
        let profile = Profile::load(storage);
        let welcome = (!crate::services::storage::profile::welcomed(storage))
            .then(|| Welcome::start(ctx, &environment.tools));
        let mut app = Self {
            environment,
            connection: Connection::default(),
            photo: load_photo(ctx, &profile),
            profile,
            loading_photo: Task::default(),
            welcome,
            checking_tools: Task::default(),
            bench: Workbench::default(),
            watcher: Watcher::default(),
            overlay: None,
            url_form: UrlForm::default(),
            creation: Creation::default(),
            conversations: Conversations::load(storage),
            reviewed: storage
                .and_then(|storage| eframe::get_value(storage, REVIEWED_KEY))
                .unwrap_or_default(),
            quitting: false,
            recents: Recents::load(storage),
            preferences,
            home: Home::default(),
            at_home: false,
            banner: None,
            moving: None,
            opener: None,
            erasing: false,
            checking_erase: None,
            updater: Updater::new(ctx),
            reopen: Reopen::default(),
            noted_language: None,
        };
        app.bench.readiness.check(ctx, &app.environment.tools);
        if let Some(path) = initial {
            app.open_path(ctx, &path);
        }
        app
    }

    /// Busca versiones nuevas en `channel`. Al reiniciar para actualizar, `reopen` guarda qué abrir.
    pub fn watch_updates(&mut self, channel: Channel, automatic: bool, reopen: Reopen) {
        self.updater.watch(channel, automatic);
        self.reopen = reopen;
    }

    /// Anota el idioma que se ve, para que los hooks contesten en él. Solo importa con algún
    /// workspace abierto; al borrar los datos se cierran todos, y vuelve a anotarse al abrir uno.
    fn note_language(&mut self) {
        let current = (!self.bench.desks.is_empty()).then(i18n::current);
        if current == self.noted_language {
            return;
        }
        if let Some(code) = &current
            && let Err(err) = self.environment.guard.accepted().set_language(code)
        {
            self.bench.say(err);
        }
        self.noted_language = current;
    }

    /// Las verificaciones del workspace de `root`. Para `tests/verificaciones.rs`.
    #[doc(hidden)]
    pub fn verification(&mut self, root: &Path) -> Option<&mut Verification> {
        let mut desks = self.bench.desks.iter_mut();
        let desk = desks.find(|desk| desk.workspace.root == root)?;
        Some(&mut desk.checks)
    }

    /// Lo que llegó de GitHub y de las revisiones que corren en otros hilos.
    fn receive(&mut self, ctx: &Context) {
        for desk in &mut self.bench.desks {
            desk.published.poll(ctx, &self.environment.tools);
        }
        if let Some((root, created, result)) = self.creation.poll() {
            let mut desks = self.bench.desks.iter_mut();
            if let Some(desk) = desks.find(|desk| desk.workspace.root == root) {
                desk.published.refresh(ctx, &root);
            }
            match result {
                Ok(()) => {}
                Err(Trouble::NoIdentity) => {
                    let account = self.connection.account();
                    let identity = Identity {
                        name: self.profile.name.clone(),
                        email: account.map(Account::private_email).unwrap_or_default(),
                    };
                    self.creation.ask_signature(root, created, identity);
                }
                Err(Trouble::Git(err)) => {
                    self.bench
                        .say(t!("publish.commit_failed", err = err).into_owned());
                }
            }
        }
        let tools = &self.environment.tools;
        if let Some(welcome) = &mut self.welcome {
            welcome.poll(ctx, tools, &mut self.connection);
        }
        if let Some(account) = self.connection.poll() {
            self.profile.adopt(&account);
            self.photo = load_photo(ctx, &self.profile);
            let tools = tools.clone();
            self.loading_photo = Task::spawn(ctx, move || github::photo(&tools, &account));
        }
        if let Some(photo) = self.loading_photo.poll()
            && photo.is_some()
        {
            self.profile.photo = photo;
            self.photo = load_photo(ctx, &self.profile);
        }
        if let Some(Ok(missing)) = self.checking_tools.poll()
            && !missing.is_empty()
        {
            let mut error = welcome::say_missing(&missing);
            for tool in missing {
                error.push(' ');
                let url = tool.install_url();
                error.push_str(&match tool {
                    // De varios agentes hay que saber cuál es cada dirección.
                    Tool::Agent(_) => t!("tools.where", name = tool.name(), url = url),
                    _ => t!("tools.how_to", url = url),
                });
            }
            self.bench.say(error);
        }
    }

    /// Hay una ventana, un diálogo o una pregunta encima de la pantalla.
    fn is_covered(&self) -> bool {
        self.bench.dialog.is_some() || self.overlay.is_some() || self.creation.is_asking()
    }

    /// Todos los agentes a la vez.
    fn show_overview(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let frame = egui::Frame::new().fill(colors().panel);
        let content = egui::CentralPanel::default().frame(frame);
        content.show(ui, |ui| {
            match self.bench.detail() {
                Some(detail) => {
                    let back = check_results::back(detail.session.id, detail.from_row);
                    match detail.page {
                        Page::Commits => {
                            broken_commits::show(ui, detail.desk, detail.session, back, actions);
                        }
                        Page::Checks(results) => {
                            let session = (detail.session, detail.is_sent);
                            results.show(ui, detail.desk, session, back, actions);
                        }
                    }
                }
                None => overview::show(ui, &self.bench.desks, actions),
            }
            self.bench.see_commits();
        });
    }

    fn show_desk(
        &mut self,
        ui: &mut Ui,
        index: usize,
        interactive: bool,
        actions: &mut Vec<Action>,
    ) {
        let shell = screen::Shell {
            environment: &mut self.environment,
            updater: &self.updater,
            profile: &self.profile,
            photo: self.photo.as_ref(),
            preferences: &mut self.preferences,
            conversations: &self.conversations,
            reviewed: &mut self.reviewed,
        };
        let opener = screen::show(ui, &mut self.bench, shell, index, interactive, actions);
        if opener.is_some() {
            self.open_settings(ui.ctx(), opener);
        }
    }

    fn show_dialog(&mut self, ctx: &Context, actions: &mut Vec<Action>) {
        let tools = &self.environment.tools;
        let connection = &mut self.connection;
        if let Some(target) = dialog::show(
            ctx,
            &mut self.bench,
            tools,
            connection,
            &self.conversations,
            actions,
        ) {
            self.close(ctx, target);
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        self.receive(ctx);
        self.finish_erasing(ctx, frame);
        let is_free = self.bench.dialog.is_none()
            && !self.is_in_settings()
            && !self.bench.has_unsaved()
            && !closing::asks(&self.bench.desks, Closing::Update);
        if self.updater.poll() && is_free {
            // Nada que cortar: el mismo clic que la pidió la deja abierta.
            self.apply(ctx, Action::Nav(NavAction::Close(Closing::Update)));
        }
        self.note_language();
        self.bench
            .poll_git(ctx, &self.environment, &mut self.conversations);
        if self.bench.poll(ctx, &self.environment.tools) {
            // Quizás desapareció un programa: si es eso, se dice cuál.
            let tools = &self.environment.tools;
            self.checking_tools = welcome::check_tools(ctx, tools);
        }
        self.bench.copy_refused_drafts(ctx);
        self.bench.note_conversations(&mut self.conversations);
        self.attend_notices(ctx);
        if self.bench.has_agent() {
            ctx.request_repaint_after(LOOK_EVERY);
        } else if !self.bench.desks.is_empty() {
            ctx.request_repaint_after(REFRESH_EVERY);
        }

        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting {
            let close = Action::Nav(NavAction::Close(Closing::App));
            let may_leave = self.bench.may_leave(close).is_some();
            let asks = closing::asks(&self.bench.desks, Closing::App);
            if !may_leave || asks {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
            if may_leave && asks {
                self.bench.dialog = Some(Dialog::closing(&self.bench.desks, Closing::App));
            }
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let mut actions = Vec::new();
        // Sin workspaces abiertos no hay vista de todos: se ve el inicio.
        let overview = self.bench.screen.is_overview() && !self.bench.desks.is_empty();
        let at_home = self.welcome.is_none() && self.bench.front().is_none() && !overview;
        let returned = ctx.input(|i| {
            let focused = |event: &egui::Event| matches!(event, egui::Event::WindowFocused(true));
            i.events.iter().any(focused)
        });
        if returned {
            // Quizás vuelve de dar o quitar el permiso de los avisos.
            self.environment.notices.recheck();
        }
        if at_home && (!self.at_home || returned) {
            self.home.reread();
        }
        self.at_home = at_home;
        // La persona pudo instalar o iniciar sesión fuera de RepoDeck.
        let needs_claude = matches!(self.bench.dialog, Some(Dialog::NeedsClaude { .. }));
        if returned && (self.is_in_settings() || needs_claude || self.bench.shows_start()) {
            self.bench.readiness.check(&ctx, &self.environment.tools);
        }
        self.return_focus(&ctx);
        self.palette_keys(&ctx);
        if self.welcome.is_some() {
            self.show_welcome(ui);
        } else {
            let interactive = !self.is_covered();
            if interactive {
                self.bench.shortcuts(&ctx, &mut actions);
            }
            if !self.bench.desks.is_empty() {
                let frame = egui::Frame::new().fill(colors().panel);
                egui::Panel::top("workspaces").frame(frame).show(ui, |ui| {
                    let all = self.bench.screen.is_overview();
                    let front = self.bench.front().filter(|_| !all);
                    let covered = !interactive || ctx.memory(|m| m.top_modal_layer().is_some());
                    let tray = (&mut self.bench.tray, covered);
                    tabs::show(ui, &self.bench.desks, front, all, tray, &mut actions);
                });
            }
            // Un atajo de este cuadro no cambia lo que se ve hasta aplicarlo.
            let overview = self.bench.screen.is_overview() && !self.bench.desks.is_empty();
            match self.bench.front() {
                _ if overview => self.show_overview(ui, &mut actions),
                Some(index) => self.show_desk(ui, index, interactive, &mut actions),
                None => self.show_home(ui, &mut actions),
            }
            self.show_settings(&ctx, &mut actions);
            self.show_picker(&ctx);
            self.show_publish(&ctx, &mut actions);
            self.show_creation(&ctx);
            self.show_palette(&ctx, &mut actions);
            // «Nuevo agente» espera a que se cierre Ajustes, con lo escrito y sin recibir teclas.
            let waits = self.is_in_settings() && matches!(self.bench.dialog, Some(Dialog::New(_)));
            if !waits {
                self.show_dialog(&ctx, &mut actions);
            }
        }
        for action in actions {
            self.apply(&ctx, action);
            ctx.request_repaint();
        }
        // La ventana que hacía esperar pudo cerrarse en este cuadro.
        self.go_to_awaited(&ctx);
    }

    fn on_exit(&mut self) {
        self.environment.notices.withdraw_all();
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.recents.save(storage);
        self.preferences.save(storage);
        self.profile.save(storage);
        self.conversations.save(storage);
        if self.reviewed.is_empty() {
            storage.remove_string(REVIEWED_KEY);
        } else {
            eframe::set_value(storage, REVIEWED_KEY, &self.reviewed);
        }
        crate::services::storage::profile::save_welcomed(storage, self.welcome.is_none());
    }
}
