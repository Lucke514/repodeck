//! La primera vez en RepoDeck: lo que hace falta tener y la cuenta de GitHub. No se puede omitir.

use std::sync::mpsc::Receiver;

use eframe::egui::{
    self, Align, Button, Color32, Context, Frame, Layout, Margin, RichText, ScrollArea, Stroke,
    TextureHandle, Ui, vec2,
};
use rust_i18n::t;

use crate::github::{Connection, Failure, State, in_background};
use crate::profile::Profile;
use crate::signin::{Outcome, SignIn};
use crate::style;
use crate::theme::colors;
use crate::tools::{Tool, Tools};

/// Con menos ancho, la presentación va arriba y el formulario abajo.
const TWO_COLUMNS: f32 = 860.0;
const NARROW: f32 = 560.0;

pub struct Welcome {
    checking: Option<Receiver<Result<Vec<Tool>, Failure>>>,
    /// Lo que falta, o por qué no se pudo revisar. `None` hasta la primera respuesta.
    missing: Option<Result<Vec<Tool>, Failure>>,
    signin: Option<SignIn>,
}

impl Welcome {
    pub fn start(ctx: &Context, tools: &Tools) -> Self {
        let mut welcome = Self {
            checking: None,
            missing: None,
            signin: None,
        };
        welcome.check(ctx, tools);
        welcome
    }

    fn check(&mut self, ctx: &Context, tools: &Tools) {
        self.checking = Some(check_tools(ctx, tools));
    }

    pub fn poll(&mut self, ctx: &Context, tools: &Tools, connection: &mut Connection) {
        let Some(answer) = self.checking.as_ref().and_then(|r| r.try_recv().ok()) else {
            return;
        };
        self.checking = None;
        if matches!(&answer, Ok(missing) if !missing.contains(&Tool::GitHub)) {
            connection.check(ctx, tools);
        }
        self.missing = Some(answer);
    }

    fn has_everything(&self) -> bool {
        matches!(&self.missing, Some(Ok(missing)) if missing.is_empty())
    }

    /// Dibuja la bienvenida y responde si la persona puede y quiere empezar.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        tools: &Tools,
        connection: &mut Connection,
        profile: &mut Profile,
        photo: Option<&TextureHandle>,
        language: impl FnOnce(&mut Ui),
    ) -> bool {
        style::apply(ui);
        let name = profile.name.trim().to_owned();
        let mut start = false;
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("RepoDeck").size(22.0).color(colors().brand));
                    ui.with_layout(Layout::right_to_left(Align::Center), language);
                });
                ui.add_space(16.0);
                let width = ui.available_width();
                let mut form = |ui: &mut Ui| self.form(ui, tools, connection, &mut *profile, photo);
                if width >= TWO_COLUMNS {
                    let gap = 48.0;
                    let half = (width.min(1120.0) - gap) / 2.0;
                    ui.horizontal_top(|ui| {
                        ui.add_space((width - 2.0 * half - gap) / 2.0);
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.allocate_ui(vec2(half, 0.0), |ui| {
                            ui.set_width(half);
                            ui.vertical(|ui| {
                                ui.add_space(24.0);
                                introduction(ui, &name, true);
                            });
                        });
                        ui.add_space(gap);
                        ui.allocate_ui(vec2(half, 0.0), |ui| {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                start = form(ui);
                            });
                        });
                    });
                } else {
                    ui.set_max_width(width.min(NARROW));
                    introduction(ui, &name, false);
                    ui.add_space(8.0);
                    start = form(ui);
                }
            });
        start
    }

    fn form(
        &mut self,
        ui: &mut Ui,
        tools: &Tools,
        connection: &mut Connection,
        profile: &mut Profile,
        photo: Option<&TextureHandle>,
    ) -> bool {
        let frame = Frame::new()
            .fill(colors().card)
            .stroke(Stroke::new(1.0, colors().line))
            .corner_radius(10)
            .inner_margin(Margin::same(20));
        frame
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if let Some(signin) = &mut self.signin {
                    match signin.show(ui, tools) {
                        Outcome::Pending => {}
                        Outcome::Done => {
                            self.signin = None;
                            connection.check(ui.ctx(), tools);
                        }
                        Outcome::Cancelled => self.signin = None,
                    }
                    return false;
                }
                self.account(ui, tools, connection, photo);
                ui.add_space(6.0);
                let hint = t!("welcome.name_hint");
                let label = t!("welcome.name");
                let name = style::labeled_field(ui, "tu nombre", label, &mut profile.name, &hint);
                if name.changed() {
                    profile.typed = !profile.name.trim().is_empty();
                }
                ui.add_space(6.0);
                self.requirements(ui);
                ui.add_space(6.0);
                ui.label(t!("welcome.privacy"));
                ui.add_space(6.0);
                self.finish(ui, tools, connection)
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
            ui.horizontal(|ui| {
                style::avatar(ui, photo, account.display_name(), 44.0);
                ui.vertical(|ui| {
                    ui.label(style::strong(account.display_name()).size(16.0));
                    ui.label(t!("welcome.on_github", login = account.login));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.colored_label(colors().ok, t!("welcome.connected"));
                    style::check_icon(ui);
                });
            });
            return;
        }
        let has_gh = matches!(&self.missing, Some(Ok(missing)) if !missing.contains(&Tool::GitHub));
        let connect = Button::new(style::strong(t!("github.connect")))
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::new(1.0, colors().accent));
        let ready = has_gh && !connection.is_checking();
        let size = vec2(ui.available_width(), 40.0);
        let connect = ui.add_enabled_ui(ready, |ui| ui.add_sized(size, connect));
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
                ui.label(t!("welcome.connect_why"));
            }
        }
    }

    fn requirements(&self, ui: &mut Ui) {
        ui.label(style::strong(t!("welcome.needs")));
        for tool in Tool::ALL {
            ui.horizontal(|ui| {
                ui.set_min_height(30.0);
                let missing = match &self.missing {
                    Some(Ok(missing)) => Some(missing.contains(&tool)),
                    _ => None,
                };
                match missing {
                    Some(true) => style::error_icon(ui),
                    Some(false) => style::check_icon(ui),
                    None => ui.add_space(24.0),
                }
                ui.label(style::strong(tool.name()));
                match missing {
                    Some(true) => {
                        ui.colored_label(colors().error, t!("welcome.not_installed"));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            // Cada fila tiene el mismo botón: el nombre los distingue al escuchar.
                            let how = style::secondary(ui, t!("welcome.how_to_install"));
                            if how.on_hover_text(tool.install_url()).clicked() {
                                ui.ctx()
                                    .open_url(egui::OpenUrl::new_tab(tool.install_url()));
                            }
                        });
                    }
                    Some(false) => {
                        ui.label(t!("welcome.ready"));
                    }
                    None if self.checking.is_some() => {
                        ui.label(t!("welcome.checking"));
                    }
                    None => {}
                }
            });
        }
    }

    fn finish(&mut self, ui: &mut Ui, tools: &Tools, connection: &mut Connection) -> bool {
        let complete = self.has_everything();
        let can_start = complete && connection.account().is_some();
        let busy = self.checking.is_some();
        let mut start = false;
        ui.horizontal(|ui| {
            start = style::primary(ui, can_start, t!("welcome.start")).clicked();
            if !complete {
                let again = Button::new(style::strong(t!("welcome.check_again")));
                if ui.add_enabled(!busy, again).clicked() {
                    self.check(ui.ctx(), tools);
                }
            }
        });
        let why = match &self.missing {
            _ if busy || connection.is_checking() => t!("welcome.checking").into_owned(),
            Some(Err(failure)) => failure.message(),
            Some(Ok(missing)) if !missing.is_empty() => {
                format!(
                    "{} {}",
                    say_missing(missing),
                    t!("welcome.install_and_check")
                )
            }
            _ if !can_start => t!("welcome.connect_to_start").into_owned(),
            _ => return start,
        };
        ui.colored_label(colors().warn, why);
        start
    }
}

/// Revisa en otro hilo qué programas faltan.
pub fn check_tools(ctx: &Context, tools: &Tools) -> Receiver<Result<Vec<Tool>, Failure>> {
    let tools = tools.clone();
    in_background(ctx, move || tools.missing().map_err(Failure::from_run))
}

/// «Falta Git.» o «Faltan Git y GitHub CLI.»
pub fn say_missing(missing: &[Tool]) -> String {
    let names: Vec<_> = missing.iter().map(|tool| tool.name()).collect();
    match names.as_slice() {
        [name] => t!("tools.missing_one", name = name),
        [first @ .., last] => {
            t!("tools.missing_many", names = first.join(", "), last = last)
        }
        [] => return String::new(),
    }
    .into_owned()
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
        (
            t!("welcome.point_claude"),
            t!("welcome.point_claude_detail"),
        ),
        (t!("welcome.point_state"), t!("welcome.point_state_detail")),
    ] {
        ui.add_space(10.0);
        ui.label(RichText::new(title).size(16.0).color(colors().strong));
        ui.label(detail);
    }
}
