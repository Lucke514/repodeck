//! Ventana principal: repos del workspace a la izquierda y sesiones en pestañas a la derecha.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Button, Color32, Context, Key, KeyboardShortcut, Layout, Modifiers, RichText, Ui,
};
use rust_i18n::t;

use crate::claude_settings::{self, Settings};
use crate::git::{self, RepoState};
use crate::i18n;
use crate::terminal::{Command, Status, Terminal};
use crate::update::{Channel, Reopen, Updater};
use crate::update_view::{self, Press};
use crate::workspace::{Repo, Workspace};

const REFRESH_EVERY: Duration = Duration::from_secs(15);
const MAX_RECENTS: usize = 8;
const RECENTS_KEY: &str = "recents";
const LANGUAGE_KEY: &str = "language";

const ACCENT: Color32 = Color32::from_rgb(0xe0, 0x8a, 0x5f);
const OK: Color32 = Color32::from_rgb(0x98, 0xc3, 0x79);
const WARN: Color32 = Color32::from_rgb(0xe5, 0xc0, 0x7b);
const ERROR: Color32 = Color32::from_rgb(0xe0, 0x6c, 0x75);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Claude,
    Shell,
    /// Un comando del script del workspace; al terminar cambia el estado de los repos.
    Script,
}

struct Session {
    id: u64,
    kind: Kind,
    label: String,
    terminal: Terminal,
}

impl Session {
    /// Cerrarla ahora interrumpe trabajo. Un shell abierto no cuenta: casi siempre está ocioso.
    fn is_busy(&self) -> bool {
        self.terminal.is_running() && self.kind != Kind::Shell
    }
}

/// Cierres que interrumpen sesiones y esperan confirmación.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Closing {
    Session(u64),
    Workspace,
    App,
    /// Cerrar y abrir la versión que se acaba de instalar.
    Update,
}

/// Lo que pide la interfaz; se aplica después de dibujar.
enum Action {
    PickWorkspace { create: bool },
    Open(PathBuf),
    Forget(PathBuf),
    Start(Kind, String, PathBuf),
    Script(&'static str),
    AddRepo,
    SetLanguage(String),
    Update(Press),
    Refresh,
    Select(usize),
    Close(Closing),
}

pub struct App {
    workspace: Option<Workspace>,
    states: HashMap<String, RepoState>,
    refreshing: Option<Receiver<HashMap<String, RepoState>>>,
    refreshed_at: Instant,
    sessions: Vec<Session>,
    active: usize,
    next_id: u64,
    new_url: String,
    new_name: String,
    error: Option<String>,
    confirm: Option<Closing>,
    quitting: bool,
    recents: Vec<PathBuf>,
    /// El que eligió la persona. Sin elección, la app sigue al sistema.
    language: Option<String>,
    updater: Updater,
    reopen: Reopen,
}

impl App {
    pub fn new(
        ctx: &Context,
        storage: Option<&dyn eframe::Storage>,
        initial: Option<PathBuf>,
    ) -> Self {
        ctx.set_theme(egui::Theme::Dark);
        let recents = storage
            .and_then(|storage| eframe::get_value(storage, RECENTS_KEY))
            .unwrap_or_default();
        let language: Option<String> =
            storage.and_then(|storage| eframe::get_value(storage, LANGUAGE_KEY));
        i18n::start(language.as_deref());
        let mut app = Self {
            workspace: None,
            states: HashMap::new(),
            refreshing: None,
            refreshed_at: Instant::now(),
            sessions: Vec::new(),
            active: 0,
            next_id: 0,
            new_url: String::new(),
            new_name: String::new(),
            error: None,
            confirm: None,
            quitting: false,
            recents,
            language,
            updater: Updater::new(ctx),
            reopen: Reopen::default(),
        };
        if let Some(path) = initial {
            app.open(ctx, Workspace::open(&path));
        }
        app
    }

    /// Busca versiones nuevas en `channel`. Al reiniciar para actualizar, `reopen` guarda qué abrir.
    pub fn watch_updates(&mut self, channel: Channel, automatic: bool, reopen: Reopen) {
        self.updater.watch(channel, automatic);
        self.reopen = reopen;
    }

    fn open(&mut self, ctx: &Context, result: Result<Workspace, String>) {
        match result {
            Ok(workspace) => {
                self.recents.retain(|path| *path != workspace.root);
                self.recents.insert(0, workspace.root.clone());
                self.recents.truncate(MAX_RECENTS);
                self.workspace = Some(workspace);
                self.states.clear();
                self.error = None;
                self.refreshing = None;
                self.refresh(ctx);
            }
            Err(err) => self.error = Some(err),
        }
    }

    /// Lee en otro hilo el estado de cada repo. También relee el manifiesto, que se puede
    /// editar a mano o desde una sesión de Claude.
    fn refresh(&mut self, ctx: &Context) {
        if self.refreshing.is_some() {
            return;
        }
        let Some(workspace) = &mut self.workspace else {
            return;
        };
        match Workspace::open(&workspace.root) {
            Ok(fresh) => *workspace = fresh,
            Err(err) => self.error = Some(err),
        }
        let repos: Vec<_> = workspace
            .repos
            .iter()
            .map(|repo| (repo.name.clone(), workspace.path_of(repo)))
            .collect();
        let (sender, receiver) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let states = repos
                .into_iter()
                .map(|(name, path)| (name, git::read(&path)))
                .collect();
            let _ = sender.send(states);
            ctx.request_repaint();
        });
        self.refreshing = Some(receiver);
        self.refreshed_at = Instant::now();
    }

    fn start(&mut self, ctx: &Context, kind: Kind, label: String, command: Command, cwd: &Path) {
        match Terminal::spawn(ctx, command, cwd) {
            Ok(terminal) => {
                self.sessions.push(Session {
                    id: self.next_id,
                    kind,
                    label,
                    terminal,
                });
                self.next_id += 1;
                self.active = self.sessions.len() - 1;
            }
            Err(err) => self.error = Some(t!("error.terminal", err = err).into_owned()),
        }
    }

    /// Claude Code en `cwd`. Dentro de un repo lleva los ajustes del workspace que ese repo no
    /// define.
    fn claude(&mut self, cwd: &Path) -> Command {
        let mut argv = vec!["claude"];
        let settings = self
            .workspace
            .as_ref()
            .filter(|workspace| workspace.root != cwd)
            .and_then(|workspace| {
                let shared = Settings::read(&workspace.root).unwrap_or_else(|err| {
                    self.error = Some(err);
                    Settings::default()
                });
                let personal = claude_settings::personal_dir();
                claude_settings::for_repo(&shared, cwd, personal.as_deref())
            });
        if let Some(settings) = &settings {
            argv.extend(["--settings", settings]);
        }
        Command::in_login_shell(&argv)
    }

    fn apply(&mut self, ctx: &Context, action: Action) {
        match action {
            Action::PickWorkspace { create } => {
                let title = if create {
                    t!("home.create_title")
                } else {
                    t!("home.open")
                };
                let picked = rfd::FileDialog::new()
                    .set_title(title)
                    .set_can_create_directories(create)
                    .pick_folder();
                if let Some(path) = picked {
                    let result = if create {
                        Workspace::create(&path)
                    } else {
                        Workspace::open(&path)
                    };
                    self.open(ctx, result);
                }
            }
            Action::Open(path) => self.open(ctx, Workspace::open(&path)),
            Action::Forget(path) => self.recents.retain(|recent| *recent != path),
            Action::Start(kind, place, cwd) => {
                let (name, command) = match kind {
                    Kind::Claude => ("claude", self.claude(&cwd)),
                    _ => ("terminal", Command::shell()),
                };
                self.start(ctx, kind, format!("{name} · {place}"), command, &cwd);
            }
            Action::Script(name) => {
                let Some(workspace) = &self.workspace else {
                    return;
                };
                let root = workspace.root.clone();
                let Some(script) = workspace.script() else {
                    self.error = Some(t!("error.no_script").into_owned());
                    return;
                };
                let command =
                    Command::in_login_shell(&["/bin/sh", &script.to_string_lossy(), name]);
                self.start(ctx, Kind::Script, format!("repos · {name}"), command, &root);
            }
            Action::AddRepo => {
                let Some(workspace) = &mut self.workspace else {
                    return;
                };
                match workspace.add_repo(&self.new_url, &self.new_name) {
                    Ok(()) => {
                        self.new_url.clear();
                        self.new_name.clear();
                        self.error = None;
                        self.refresh(ctx);
                    }
                    Err(err) => self.error = Some(err),
                }
            }
            Action::SetLanguage(code) => {
                i18n::set(&code);
                self.language = Some(code);
            }
            Action::Update(Press::Search) => self.updater.search(),
            Action::Update(Press::Install) => self.updater.install(),
            Action::Update(Press::Restart) => self.restart_to_update(ctx),
            Action::Refresh => self.refresh(ctx),
            Action::Select(index) if index < self.sessions.len() => self.active = index,
            Action::Select(_) => {}
            Action::Close(target) => {
                let busy = match target {
                    Closing::Session(id) => self.sessions.iter().any(|s| s.id == id && s.is_busy()),
                    Closing::Workspace | Closing::App => self.sessions.iter().any(Session::is_busy),
                    Closing::Update => self.has_open_sessions(),
                };
                if busy {
                    self.confirm = Some(target);
                } else {
                    self.close(ctx, target);
                }
            }
        }
    }

    /// A diferencia de `is_busy`, cuenta las terminales: ahí puede haber un servidor corriendo.
    fn has_open_sessions(&self) -> bool {
        self.sessions.iter().any(|s| s.terminal.is_running())
    }

    fn restart_to_update(&mut self, ctx: &Context) {
        self.apply(ctx, Action::Close(Closing::Update));
    }

    fn close(&mut self, ctx: &Context, target: Closing) {
        match target {
            Closing::Session(id) => {
                let Some(index) = self.sessions.iter().position(|s| s.id == id) else {
                    return;
                };
                self.sessions.remove(index);
                if self.active > index || self.active == self.sessions.len() {
                    self.active = self.active.saturating_sub(1);
                }
            }
            Closing::Workspace => {
                self.sessions.clear();
                self.active = 0;
                self.workspace = None;
                self.refreshing = None;
                self.error = None;
            }
            Closing::App | Closing::Update => {
                if target == Closing::Update {
                    let root = self.workspace.as_ref().map(|w| w.root.clone());
                    self.reopen.request(root);
                }
                self.quitting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn shortcuts(&self, ctx: &Context, actions: &mut Vec<Action>) {
        // Fuera de macOS, Ctrl+W o Ctrl+T le pertenecen al programa de la terminal.
        let mods = if cfg!(target_os = "macos") {
            Modifiers::COMMAND
        } else {
            Modifiers::CTRL | Modifiers::SHIFT
        };
        let pressed =
            |key| ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(mods, key)));

        if let Some(workspace) = &self.workspace {
            if pressed(Key::T) {
                actions.push(start_claude(workspace, None));
            }
            if let Some(session) = self.sessions.get(self.active)
                && pressed(Key::W)
            {
                actions.push(Action::Close(Closing::Session(session.id)));
            }
        }
        let digits = [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
            Key::Num8,
            Key::Num9,
        ];
        for (index, key) in digits.into_iter().enumerate() {
            if pressed(key) {
                actions.push(Action::Select(index));
            }
        }
    }

    fn welcome(&self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let top = ui.available_height() * 0.2;
        let bar = ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                language_picker(ui, actions);
                update_notice(ui, &self.updater, actions);
            });
        });
        ui.add_space(top - bar.response.rect.height());
        ui.vertical_centered(|ui| {
            ui.heading(RichText::new("RepoDeck").size(28.0).color(ACCENT));
            ui.label(t!("home.tagline"));
            ui.add_space(20.0);
            if ui
                .add_sized([240.0, 32.0], Button::new(t!("home.open")))
                .clicked()
            {
                actions.push(Action::PickWorkspace { create: false });
            }
            if ui
                .add_sized([240.0, 32.0], Button::new(t!("home.create")))
                .clicked()
            {
                actions.push(Action::PickWorkspace { create: true });
            }
            if let Some(error) = &self.error {
                ui.add_space(12.0);
                ui.colored_label(ERROR, error);
            }
            if !self.recents.is_empty() {
                ui.add_space(24.0);
                ui.weak(t!("home.recents"));
                for path in &self.recents {
                    let link = ui.link(path.display().to_string());
                    if link.clicked() {
                        actions.push(Action::Open(path.clone()));
                    }
                    link.context_menu(|ui| {
                        if ui.button(t!("home.forget")).clicked() {
                            actions.push(Action::Forget(path.clone()));
                            ui.close();
                        }
                    });
                }
            }
        });
        egui::Panel::bottom("version")
            .show_separator_line(false)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let press = update_view::version_row(ui, &self.updater);
                    actions.extend(press.map(Action::Update));
                });
                ui.add_space(6.0);
            });
    }

    fn sidebar(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let Some(workspace) = &self.workspace else {
            return;
        };
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.heading(workspace.name())
                .on_hover_text(workspace.root.display().to_string());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .small_button(t!("sidebar.switch"))
                    .on_hover_text(t!("sidebar.switch_hint"))
                    .clicked()
                {
                    actions.push(Action::Close(Closing::Workspace));
                }
            });
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let claude = Button::new(RichText::new("Claude").color(Color32::BLACK)).fill(ACCENT);
            if ui
                .add(claude)
                .on_hover_text(t!("sidebar.claude_hint"))
                .clicked()
            {
                actions.push(start_claude(workspace, None));
            }
            if ui
                .button(t!("sidebar.terminal"))
                .on_hover_text(t!("sidebar.terminal_hint"))
                .clicked()
            {
                actions.push(start_shell(workspace, None));
            }
        });
        ui.separator();

        ui.horizontal(|ui| {
            ui.strong(t!("sidebar.repos"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .small_button(t!("sidebar.refresh"))
                    .on_hover_text(t!("sidebar.refresh_hint"))
                    .clicked()
                {
                    actions.push(Action::Refresh);
                }
                let pull = ui
                    .small_button(t!("sidebar.pull"))
                    .on_hover_text(t!("sidebar.pull_hint"));
                if pull.clicked() {
                    actions.push(Action::Script("pull"));
                }
            });
        });
        let missing = self
            .states
            .values()
            .filter(|state| matches!(state, RepoState::Missing))
            .count();
        if missing > 0 {
            let text = t!("sidebar.clone_missing", count = missing);
            if ui
                .add_sized([ui.available_width(), 26.0], Button::new(text))
                .clicked()
            {
                actions.push(Action::Script("clone"));
            }
        }
        if let Some(error) = &self.error {
            ui.colored_label(ERROR, error);
        }
        ui.add_space(4.0);

        egui::Panel::bottom("agregar")
            .show_separator_line(false)
            .show(ui, |ui| {
                // Con identificador propio: si saliera del título, cambiar de idioma lo cerraría.
                let add = egui::CollapsingHeader::new(t!("add_repo.title")).id_salt("agregar");
                add.show(ui, |ui| {
                    let url = egui::TextEdit::singleline(&mut self.new_url)
                        .hint_text("https://github.com/org/repo.git")
                        .desired_width(f32::INFINITY);
                    let name = egui::TextEdit::singleline(&mut self.new_name)
                        .hint_text(t!("add_repo.folder_hint"))
                        .desired_width(f32::INFINITY);
                    ui.add(url);
                    ui.add(name);
                    if ui
                        .add_enabled(
                            !self.new_url.trim().is_empty(),
                            Button::new(t!("add_repo.submit")),
                        )
                        .clicked()
                    {
                        actions.push(Action::AddRepo);
                    }
                });
                ui.separator();
                update_notice(ui, &self.updater, actions);
                language_picker(ui, actions);
                ui.add_space(6.0);
            });

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if workspace.repos.is_empty() {
                    ui.weak(t!("sidebar.no_repos"));
                }
                for repo in &workspace.repos {
                    repo_row(ui, workspace, repo, self.states.get(&repo.name), actions);
                }
            });
    }

    fn tabs(&self, ui: &mut Ui, actions: &mut Vec<Action>) {
        egui::ScrollArea::horizontal().show(ui, |ui| {
            ui.horizontal(|ui| {
                for (index, session) in self.sessions.iter().enumerate() {
                    let text = match session.terminal.status() {
                        Status::Running => RichText::new(&session.label),
                        Status::Exited(Some(0)) => {
                            RichText::new(t!("sessions.done", name = session.label)).weak()
                        }
                        Status::Exited(Some(code)) => {
                            RichText::new(t!("sessions.failed", name = session.label, code = code))
                                .color(ERROR)
                        }
                        Status::Exited(None) => {
                            RichText::new(t!("sessions.interrupted", name = session.label))
                                .color(ERROR)
                        }
                    };
                    let mut tab = ui.selectable_label(index == self.active, text);
                    if let Some(title) = session.terminal.title() {
                        tab = tab.on_hover_text(title);
                    }
                    if tab.clicked() {
                        actions.push(Action::Select(index));
                    }
                    let close = ui.add(Button::new("×").small().frame(false));
                    if close.on_hover_text(t!("sessions.close")).clicked() || tab.middle_clicked() {
                        actions.push(Action::Close(Closing::Session(session.id)));
                    }
                    ui.add_space(6.0);
                }
            });
        });
    }

    fn confirm_dialog(&mut self, ctx: &Context) {
        let Some(target) = self.confirm else { return };
        let busy = self
            .sessions
            .iter()
            .filter(|session| session.is_busy())
            .count();
        if target == Closing::Update {
            self.confirm_restart(ctx);
            return;
        }
        let modal = egui::Modal::new(egui::Id::unique("confirmar")).show(ctx, |ui| {
            ui.set_width(340.0);
            ui.heading(t!("confirm.title"));
            ui.add_space(6.0);
            ui.label(match target {
                Closing::Session(_) => t!("confirm.this_session").into_owned(),
                _ => i18n::count("confirm.running", busy),
            });
            ui.weak(t!("confirm.resume"));
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                let cancel = ui.button(t!("confirm.cancel")).clicked();
                let close = ui
                    .button(RichText::new(t!("confirm.close")).color(ERROR))
                    .clicked();
                (cancel, close)
            })
            .inner
        });
        let (cancel, close) = modal.inner;
        if close {
            self.confirm = None;
            self.close(ctx, target);
        } else if cancel || modal.should_close() {
            self.confirm = None;
        }
    }

    fn confirm_restart(&mut self, ctx: &Context) {
        let running = |claude: bool| {
            let open = self.sessions.iter().filter(|s| s.terminal.is_running());
            open.filter(|s| (s.kind == Kind::Claude) == claude).count()
        };
        let (agents, terminals) = (running(true), running(false));
        let agents_text = i18n::count("update.confirm.agents", agents);
        let terminals_text = i18n::count("update.confirm.terminals", terminals);
        let modal = egui::Modal::new(egui::Id::unique("reiniciar")).show(ctx, |ui| {
            ui.set_width(340.0);
            ui.heading(t!("update.confirm.title"));
            ui.add_space(6.0);
            ui.label(match (agents, terminals) {
                (0, _) => t!("update.confirm.cuts", open = terminals_text),
                (_, 0) => t!("update.confirm.cuts", open = agents_text),
                _ => t!(
                    "update.confirm.cuts_both",
                    agents = agents_text,
                    terminals = terminals_text
                ),
            });
            ui.weak(t!("update.confirm.body"));
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                let stay = ui.button(t!("update.confirm.stay")).clicked();
                let restart = RichText::new(t!("update.confirm.restart")).color(ERROR);
                (stay, ui.button(restart).clicked())
            })
            .inner
        });
        let (stay, restart) = modal.inner;
        if restart {
            self.confirm = None;
            self.close(ctx, Closing::Update);
        } else if stay || modal.should_close() {
            self.confirm = None;
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        if self.updater.poll() && !self.has_open_sessions() {
            // Nada que cortar: el mismo clic que la pidió la deja abierta.
            self.close(ctx, Closing::Update);
        }

        let mut script_finished = false;
        for session in &mut self.sessions {
            let was_running = session.terminal.is_running();
            session.terminal.poll();
            script_finished |=
                session.kind == Kind::Script && was_running && !session.terminal.is_running();
        }

        if let Some(states) = self
            .refreshing
            .as_ref()
            .and_then(|receiver| receiver.try_recv().ok())
        {
            self.states = states;
            self.refreshing = None;
        }
        if script_finished {
            // Una lectura en curso pudo empezar antes de que terminara el script.
            self.refreshing = None;
        }
        if script_finished || self.refreshed_at.elapsed() >= REFRESH_EVERY {
            self.refresh(ctx);
        }

        if ctx.input(|i| i.viewport().close_requested())
            && !self.quitting
            && self.sessions.iter().any(Session::is_busy)
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm = Some(Closing::App);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let mut actions = Vec::new();
        let interactive = self.confirm.is_none();
        if interactive {
            self.shortcuts(&ctx, &mut actions);
        }

        if self.workspace.is_none() {
            egui::CentralPanel::default().show(ui, |ui| self.welcome(ui, &mut actions));
        } else {
            ctx.request_repaint_after(REFRESH_EVERY);
            egui::Panel::left("repos")
                .default_size(280.0)
                .min_size(220.0)
                .show(ui, |ui| self.sidebar(ui, &mut actions));
            if !self.sessions.is_empty() {
                egui::Panel::top("sesiones").show(ui, |ui| self.tabs(ui, &mut actions));
            }
            egui::CentralPanel::no_frame().show(ui, |ui| {
                if let Some(session) = self.sessions.get_mut(self.active) {
                    let id = egui::Id::unique(("terminal", session.id));
                    session.terminal.show(ui, id, interactive);
                } else {
                    ui.centered_and_justified(|ui| {
                        ui.weak(t!("sessions.none"));
                    });
                }
            });
        }

        self.confirm_dialog(&ctx);
        for action in actions {
            self.apply(&ctx, action);
            ctx.request_repaint();
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, RECENTS_KEY, &self.recents);
        if let Some(language) = &self.language {
            eframe::set_value(storage, LANGUAGE_KEY, language);
        }
    }
}

fn update_notice(ui: &mut Ui, updater: &Updater, actions: &mut Vec<Action>) {
    let press = update_view::notice(ui, updater, ACCENT, ERROR);
    actions.extend(press.map(Action::Update));
}

/// Muestra el idioma en uso y, al abrirlo, los que trae la app, cada uno con su propio nombre.
fn language_picker(ui: &mut Ui, actions: &mut Vec<Action>) {
    let current = i18n::current();
    let mut chosen_by_keyboard = false;
    let picker = egui::ComboBox::from_id_salt("idioma")
        .selected_text(i18n::name(&current))
        .show_ui(ui, |ui| {
            for code in i18n::available() {
                if ui
                    .selectable_label(code == current, i18n::name(&code))
                    .clicked()
                {
                    chosen_by_keyboard = !ui.input(|i| i.pointer.any_click());
                    actions.push(Action::SetLanguage(code));
                }
            }
        })
        .response
        .on_hover_text(t!("language.label"));
    if chosen_by_keyboard {
        // La opción desaparece con la lista; sin esto, el foco se iría a la terminal.
        picker.request_focus();
    }
}

fn start_claude(workspace: &Workspace, repo: Option<&Repo>) -> Action {
    start(Kind::Claude, workspace, repo)
}

fn start_shell(workspace: &Workspace, repo: Option<&Repo>) -> Action {
    start(Kind::Shell, workspace, repo)
}

fn start(kind: Kind, workspace: &Workspace, repo: Option<&Repo>) -> Action {
    match repo {
        Some(repo) => Action::Start(kind, repo.name.clone(), workspace.path_of(repo)),
        None => Action::Start(kind, workspace.name(), workspace.root.clone()),
    }
}

fn repo_row(
    ui: &mut Ui,
    workspace: &Workspace,
    repo: &Repo,
    state: Option<&RepoState>,
    actions: &mut Vec<Action>,
) {
    ui.push_id(&repo.name, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(&repo.name).strong())
                .on_hover_text(&repo.url);
            if matches!(state, Some(RepoState::Ready(_) | RepoState::Error(_))) {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button(t!("sidebar.terminal")).clicked() {
                        actions.push(start_shell(workspace, Some(repo)));
                    }
                    if ui.small_button("Claude").clicked() {
                        actions.push(start_claude(workspace, Some(repo)));
                    }
                });
            }
        });
        match state {
            None => {
                ui.weak(t!("repo.reading"));
            }
            Some(RepoState::Missing) => {
                ui.weak(t!("repo.missing"));
            }
            Some(RepoState::Error(err)) => {
                ui.colored_label(ERROR, t!("repo.error")).on_hover_text(err);
            }
            Some(RepoState::Ready(status)) => {
                ui.horizontal(|ui| {
                    let detached = t!("repo.detached");
                    let branch = status.branch.as_deref().unwrap_or(&detached);
                    ui.add(egui::Label::new(RichText::new(branch).weak()).truncate());
                });
                ui.horizontal(|ui| {
                    if status.changes == 0 {
                        ui.colored_label(OK, t!("repo.clean"));
                    } else {
                        ui.colored_label(WARN, i18n::count("repo.changes", status.changes));
                    }
                    if status.ahead > 0 {
                        ui.label(format!("↑{}", status.ahead))
                            .on_hover_text(t!("repo.ahead_hint"));
                    }
                    if status.behind > 0 {
                        ui.label(format!("↓{}", status.behind))
                            .on_hover_text(t!("repo.behind_hint"));
                    }
                });
            }
        }
        ui.add_space(8.0);
    });
}
