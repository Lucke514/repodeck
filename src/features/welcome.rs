//! La primera vez en RepoDeck: lo que hace falta tener y la cuenta de GitHub. No se puede omitir.

use eframe::egui::accesskit::Role;
use eframe::egui::{
    self, Align, Button, Color32, Context, Frame, Id, Layout, Margin, RichText, ScrollArea, Sense,
    Stroke, TextureHandle, Ui, Vec2, vec2,
};
use rust_i18n::t;

use crate::core::place;
use crate::core::preferences::Preferences;
use crate::core::profile::Profile;
use crate::core::provider::Provider;
use crate::services::github::{Connection, Failure, State};
use crate::services::task::Task;
use crate::services::tools::{Tool, Tools, needed};
use crate::ui::icons::Icon;
use crate::ui::signin::{Outcome, SignIn};
use crate::ui::theme::colors;
use crate::ui::{brand, style};

/// Ancho de los nombres de los programas, para que su estado quede alineado.
const TOOL: f32 = 98.0;
/// Lo que mide, más o menos, el recuadro para conectar con GitHub.
const SIGN_IN: f32 = 440.0;

/// Con menos ancho, la presentación va arriba y el formulario abajo.
const TWO_COLUMNS: f32 = 860.0;
const NARROW: f32 = 560.0;

pub struct Welcome {
    checking: Task<Result<Vec<Tool>, Failure>>,
    /// Lo que no está instalado, o por qué no se pudo revisar. `None` hasta la primera respuesta.
    absent: Option<Result<Vec<Tool>, Failure>>,
    signin: Option<SignIn>,
    /// No se pudo crear la carpeta elegida.
    failed: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Start,
    PickFolder,
}

/// Lo que la bienvenida muestra y deja elegir.
pub struct Fields<'a> {
    pub connection: &'a mut Connection,
    pub profile: &'a mut Profile,
    pub photo: Option<&'a TextureHandle>,
    pub preferences: &'a mut Preferences,
}

/// El nombre de un programa, seguido de donde va su estado.
pub fn tool_name(ui: &mut Ui, tool: Tool) {
    let at = ui.cursor().left();
    ui.label(style::strong(tool.name()));
    ui.add_space((at + TOOL - ui.cursor().left()).max(0.0));
}

impl Welcome {
    pub fn start(ctx: &Context, tools: &Tools) -> Self {
        let mut welcome = Self {
            checking: Task::default(),
            absent: None,
            signin: None,
            failed: None,
        };
        welcome.check(ctx, tools);
        welcome
    }

    fn check(&mut self, ctx: &Context, tools: &Tools) {
        let tools = tools.clone();
        self.checking = Task::spawn(ctx, move || tools.absent().map_err(Failure::from_run));
    }

    pub fn poll(&mut self, ctx: &Context, tools: &Tools, connection: &mut Connection) {
        let Some(answer) = self.checking.poll() else {
            return;
        };
        if matches!(&answer, Ok(absent) if !absent.contains(&Tool::GitHub)) {
            connection.check(ctx, tools);
        }
        self.absent = Some(answer);
    }

    fn has_everything(&self) -> bool {
        matches!(&self.absent, Some(Ok(absent)) if needed(absent.clone()).is_empty())
    }

    /// Dibuja la bienvenida y responde lo que la persona pide.
    pub fn show(&mut self, ui: &mut Ui, tools: &Tools, mut fields: Fields<'_>) -> Option<Request> {
        let name = fields.profile.name.trim().to_owned();
        let mut request = None;
        ScrollArea::vertical()
            .auto_shrink([false, false])
            // Un canal a cada lado, para que lo centrado no se corra.
            .content_margin(Margin::symmetric(style::CHANNEL, 0))
            .show(ui, |ui| {
                let width = ui.available_width();
                if width >= TWO_COLUMNS {
                    let gap = 72.0;
                    let right = ((width - gap) / 2.0).min(540.0);
                    let left = right.min(460.0);
                    ui.add_space(24.0);
                    ui.horizontal_top(|ui| {
                        ui.add_space(((width - left - right - gap) / 2.0).max(0.0));
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.allocate_ui(vec2(left, 0.0), |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(left);
                                ui.spacing_mut().item_spacing.x = 8.0;
                                // Centrada a lo alto, con la medida del cuadro anterior.
                                let id = Id::unique("alto de la presentación");
                                let height: f32 =
                                    ui.data(|data| data.get_temp(id)).unwrap_or_default();
                                let room = ui.ctx().content_rect().height() - height - 48.0;
                                ui.add_space((room / 2.0).max(0.0));
                                let used = ui.vertical(|ui| {
                                    header(ui, fields.preferences);
                                    introduction(ui, &name, true);
                                });
                                let height = used.response.rect.height();
                                ui.data_mut(|data| data.insert_temp(id, height));
                            });
                        });
                        ui.add_space(gap);
                        ui.allocate_ui(vec2(right, 0.0), |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(right);
                                ui.spacing_mut().item_spacing.x = 8.0;
                                // Lo de conectar es más bajo que la ventana, y va centrado.
                                if self.signin.is_some() {
                                    let room = ui.ctx().content_rect().height() - SIGN_IN;
                                    ui.add_space((room / 2.0 - 24.0).max(0.0));
                                }
                                request = self.form(ui, tools, &mut fields);
                            });
                        });
                    });
                    ui.add_space(24.0);
                } else {
                    ui.set_max_width(width.min(NARROW));
                    header(ui, fields.preferences);
                    introduction(ui, &name, false);
                    ui.add_space(8.0);
                    request = self.form(ui, tools, &mut fields);
                }
            });
        request
    }

    /// Algo que la persona tiene que saber antes de empezar.
    pub fn warn(&mut self, text: String) {
        self.failed = Some(text);
    }

    /// Al empezar, la carpeta elegida queda creada.
    fn start_in(&mut self, preferences: &Preferences) -> Option<Request> {
        self.failed = place::prepare(preferences.folder_text()).err();
        self.failed.is_none().then_some(Request::Start)
    }

    fn form(&mut self, ui: &mut Ui, tools: &Tools, fields: &mut Fields<'_>) -> Option<Request> {
        let frame = Frame::new()
            .fill(colors().card)
            .stroke(Stroke::new(1.0, colors().line))
            .corner_radius(10)
            .inner_margin(Margin::same(24));
        frame
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().interact_size.y = 34.0;
                if let Some(signin) = &mut self.signin {
                    match signin.show(ui, tools) {
                        Outcome::Pending => {}
                        Outcome::Done => {
                            self.signin = None;
                            fields.connection.check(ui.ctx(), tools);
                        }
                        Outcome::Cancelled => self.signin = None,
                    }
                    return None;
                }
                self.account(ui, tools, fields.connection, fields.photo);
                ui.add_space(8.0);
                let hint = t!("welcome.name_hint");
                let label = t!("welcome.name");
                let profile = &mut *fields.profile;
                let name = style::labeled_field(ui, "tu nombre", label, &mut profile.name, &hint);
                if name.changed() {
                    profile.typed = !profile.name.trim().is_empty();
                }
                ui.add_space(8.0);
                let pick = fields.preferences.folder_field(ui);
                if let Some(failed) = &self.failed {
                    ui.colored_label(colors().error, failed);
                }
                ui.add_space(8.0);
                fields.preferences.theme_picker(ui);
                ui.add_space(8.0);
                self.requirements(ui);
                ui.add_space(8.0);
                privacy(ui);
                ui.add_space(8.0);
                let start = self.finish(ui, tools, fields);
                if pick {
                    Some(Request::PickFolder)
                } else if start {
                    self.start_in(fields.preferences)
                } else {
                    None
                }
            })
            .inner
    }

    fn account(
        &mut self,
        ui: &mut Ui,
        tools: &Tools,
        connection: &mut Connection,
        photo: Option<&TextureHandle>,
    ) {
        if let Some(account) = connection.account() {
            account_box(ui, colors().line, |ui| {
                style::avatar(ui, photo, account.display_name(), 48.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add_space(4.0);
                    ui.label(style::strong(account.display_name()).size(16.0));
                    ui.label(
                        RichText::new(t!("welcome.on_github", login = account.login))
                            .color(colors().muted),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.colored_label(colors().ok, t!("welcome.connected"));
                    style::check_icon(ui);
                });
            });
            return;
        }
        let has_gh = matches!(&self.absent, Some(Ok(absent)) if !absent.contains(&Tool::GitHub));
        let ready = has_gh && !connection.is_checking();
        let connect = ui.add_enabled_ui(ready, |ui| style::github(ui, t!("github.connect")));
        if connect.inner.clicked() {
            self.signin = Some(SignIn::start(ui.ctx(), tools));
        }
        match connection.state() {
            // Sin sesión es lo normal la primera vez, no un error.
            State::Failed(failure) if *failure != Failure::SignedOut => {
                ui.colored_label(colors().error, failure.message());
                if style::secondary(ui, t!("github.retry")).clicked() {
                    connection.check(ui.ctx(), tools);
                }
            }
            _ => {
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(t!("welcome.connect_why")).color(colors().muted));
                });
            }
        }
    }

    fn requirements(&self, ui: &mut Ui) {
        ui.label(style::strong(t!("welcome.needs")));
        // Cada fila mide lo que un botón, para que todas queden alineadas, tengan uno o no.
        let gap = std::mem::replace(&mut ui.spacing_mut().item_spacing.y, 4.0);
        for tool in Tool::ALL {
            if tool == Tool::Agent(Provider::ALL[0]) {
                ui.add_space(4.0);
                ui.label(style::strong(t!("welcome.one_agent")));
            }
            self.requirement(ui, tool);
        }
        ui.spacing_mut().item_spacing.y = gap;
    }

    fn requirement(&self, ui: &mut Ui, tool: Tool) {
        ui.horizontal(|ui| {
            let state = match &self.absent {
                Some(Ok(absent)) if !absent.contains(&tool) => Some(Found::Installed),
                Some(Ok(absent)) if needed(absent.clone()).contains(&tool) => Some(Found::Missing),
                Some(Ok(_)) => Some(Found::Optional),
                _ => None,
            };
            match state {
                Some(Found::Installed) => style::check_icon(ui),
                Some(Found::Missing) => style::error_icon(ui),
                Some(Found::Optional) => {
                    let (place, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                    Icon::Idle.paint(ui.painter(), place, colors().muted);
                }
                None if self.checking.is_running() => style::working_icon(ui),
                None => ui.add_space(24.0),
            }
            tool_name(ui, tool);
            match state {
                Some(Found::Installed) => {
                    ui.label(t!("welcome.ready"));
                }
                Some(Found::Missing) => {
                    ui.colored_label(colors().error, t!("welcome.not_installed"));
                    install_button(ui, tool);
                }
                Some(Found::Optional) => {
                    ui.colored_label(colors().muted, t!("welcome.optional"));
                    install_button(ui, tool);
                }
                None if self.checking.is_running() => {
                    ui.label(t!("welcome.checking"));
                }
                None => {}
            }
        });
    }

    fn finish(&mut self, ui: &mut Ui, tools: &Tools, fields: &Fields<'_>) -> bool {
        let connection = &fields.connection;
        let complete = self.has_everything();
        let folder_is_fine = fields.preferences.folder_problem().is_none();
        let can_start = complete && connection.account().is_some() && folder_is_fine;
        let busy = self.checking.is_running();
        let mut start = false;
        ui.horizontal(|ui| {
            let count = if complete { 1.0 } else { 2.0 };
            let width = (ui.available_width() - 8.0 * (count - 1.0)) / count;
            ui.spacing_mut().interact_size = vec2(width, 40.0);
            start = ui
                .allocate_ui_with_layout(
                    vec2(width, 40.0),
                    Layout::centered_and_justified(egui::Direction::LeftToRight),
                    |ui| style::primary(ui, can_start, t!("welcome.start")).clicked(),
                )
                .inner;
            if !complete {
                let again = Button::new(style::strong(t!("welcome.check_again")));
                let size = vec2(width, 40.0);
                let again = ui.add_enabled_ui(!busy, |ui| ui.add_sized(size, again));
                if again.inner.clicked() {
                    self.check(ui.ctx(), tools);
                }
            }
        });
        let checking = busy || connection.is_checking();
        let why = match &self.absent {
            _ if checking => t!("welcome.checking").into_owned(),
            Some(Err(failure)) => failure.message(),
            Some(Ok(absent)) if !complete => {
                format!(
                    "{} {}",
                    say_missing(&needed(absent.clone())),
                    t!("welcome.install_and_check")
                )
            }
            _ if connection.account().is_none() => t!("welcome.connect_to_start").into_owned(),
            _ if !folder_is_fine => t!("welcome.choose_folder").into_owned(),
            _ => return start,
        };
        if checking {
            style::waiting(ui, RichText::new(why).color(colors().warn));
        } else {
            ui.colored_label(colors().warn, why);
        }
        start
    }
}

/// Cómo está un programa en la lista.
#[derive(Clone, Copy)]
enum Found {
    Installed,
    Missing,
    /// Un agente sin instalar cuando ya hay otro.
    Optional,
}

/// «Cómo instalarlo», a la derecha de su fila.
fn install_button(ui: &mut Ui, tool: Tool) {
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let text = t!("welcome.how_to_install");
        let how = style::secondary(ui, text.clone());
        // Se repite en varios agentes: al escucharlo dice de cuál es.
        if matches!(tool, Tool::Agent(_)) {
            let named = t!("agent_signin.named", action = text, agent = tool.name());
            style::name(&how, Role::Button, &named);
        }
        if how.on_hover_text(tool.install_url()).clicked() {
            ui.ctx()
                .open_url(egui::OpenUrl::new_tab(tool.install_url()));
        }
    });
}

/// El recuadro de la cuenta de GitHub.
pub fn account_box(ui: &mut Ui, line: Color32, content: impl FnOnce(&mut Ui)) {
    Frame::new()
        .stroke(Stroke::new(1.0, line))
        .corner_radius(8)
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                content(ui);
            });
        });
}

/// Que lo de la persona no sale de su computador.
pub fn privacy(ui: &mut Ui) {
    ui.horizontal_top(|ui| {
        let (place, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
        Icon::Lock.paint(ui.painter(), place, colors().accent);
        let text = RichText::new(t!("welcome.privacy")).color(colors().muted);
        ui.add(egui::Label::new(text).wrap());
    });
}

/// El nombre de la app y el idioma.
fn header(ui: &mut Ui, preferences: &mut Preferences) {
    ui.horizontal(|ui| {
        // Lo que mide el selector de idioma, para que queden centrados entre sí.
        ui.set_min_height(38.0);
        brand::title(ui);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            preferences.language_choices(ui);
        });
    });
    ui.add_space(16.0);
}

/// Revisa en otro hilo qué falta para poder usar la app.
pub fn check_tools(ctx: &Context, tools: &Tools) -> Task<Result<Vec<Tool>, Failure>> {
    let tools = tools.clone();
    Task::spawn(ctx, move || tools.missing().map_err(Failure::from_run))
}

/// «Falta Git.», «Faltan Git y GitHub CLI.» o «Falta al menos un agente.» De `missing()`, donde los
/// agentes solo vienen si no hay ninguno.
pub fn say_missing(missing: &[Tool]) -> String {
    let is_agent = |tool: &&Tool| matches!(tool, Tool::Agent(_));
    let names: Vec<_> = missing
        .iter()
        .filter(|tool| !is_agent(tool))
        .map(|tool| tool.name())
        .collect();
    let mut said = match names.as_slice() {
        [name] => t!("tools.missing_one", name = name).into_owned(),
        [first @ .., last] => {
            t!("tools.missing_many", names = first.join(", "), last = last).into_owned()
        }
        [] => String::new(),
    };
    if missing.iter().any(|tool| is_agent(&tool)) {
        if !said.is_empty() {
            said.push(' ');
        }
        said.push_str(&t!("tools.no_agent"));
    }
    said
}

fn introduction(ui: &mut Ui, name: &str, with_points: bool) {
    let title = if name.is_empty() {
        t!("welcome.title")
    } else {
        t!("welcome.hello", name = name)
    };
    ui.label(RichText::new(title).size(30.0).color(colors().strong));
    ui.label(RichText::new(t!("welcome.subtitle")).size(16.0));
    if !with_points {
        return;
    }
    for (title, detail) in [
        (t!("welcome.point_repos"), t!("welcome.point_repos_detail")),
        (t!("welcome.point_agent"), t!("welcome.point_agent_detail")),
        (t!("welcome.point_state"), t!("welcome.point_state_detail")),
    ] {
        ui.add_space(10.0);
        ui.label(RichText::new(title).size(16.0).color(colors().strong));
        ui.label(detail);
    }
}
