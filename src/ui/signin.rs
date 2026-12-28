//! Los inicios de sesión, de `gh` y de cada agente, en una terminal dentro de la pantalla que los
//! pidió.

use std::path::Path;

use eframe::egui::{Align2, Context, FontId, Frame, Id, RichText, Sense, Stroke, Ui, Vec2, vec2};
use rust_i18n::t;

use crate::core::provider::Provider;
use crate::services::agent::readiness;
use crate::services::github::LOGIN;
use crate::services::terminal::{Command, Status, Terminal};
use crate::services::tools::Tools;
use crate::ui::style;
use crate::ui::theme::{self, colors};

const TERMINAL_HEIGHT: f32 = 170.0;

pub struct SignIn {
    /// `Err` si no se pudo abrir la terminal.
    terminal: Result<Terminal, String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Pending,
    /// `gh` terminó bien.
    Done,
    Cancelled,
}

impl SignIn {
    pub fn start(ctx: &Context, tools: &Tools) -> Self {
        let terminal = open(ctx, tools.command(&LOGIN));
        Self { terminal }
    }

    pub fn show(&mut self, ui: &mut Ui, tools: &Tools) -> Outcome {
        let mut outcome = Outcome::Pending;
        let mut code = None;
        let mut failed = true;
        if let Ok(terminal) = &mut self.terminal {
            terminal.poll();
            match terminal.status() {
                Status::Exited(Some(0)) => return Outcome::Done,
                Status::Running => {
                    failed = false;
                    code = one_time_code(&terminal.text());
                }
                Status::Exited(_) => {}
            }
        }
        if failed {
            style::title(ui, t!("signin.failed"));
            ui.label(t!("signin.failed_detail"));
        } else {
            style::title(ui, t!("signin.title"));
            ui.label(t!("signin.detail"));
            for (index, step) in [
                t!("signin.step_copy"),
                t!("signin.step_enter"),
                t!("signin.step_paste"),
            ]
            .into_iter()
            .enumerate()
            {
                ui.spacing_mut().interact_size.y = 22.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
                    let line = Stroke::new(1.0, colors().accent);
                    ui.painter().circle_stroke(rect.center(), 10.5, line);
                    let number = (index + 1).to_string();
                    let font = FontId::proportional(14.0);
                    let color = colors().strong;
                    ui.painter()
                        .text(rect.center(), Align2::CENTER_CENTER, number, font, color);
                    ui.label(step);
                });
            }
        }
        ui.add_space(4.0);
        match &mut self.terminal {
            Ok(terminal) => {
                let size = vec2(ui.available_width(), TERMINAL_HEIGHT);
                ui.allocate_ui(size, |ui| {
                    terminal.show(ui, Id::unique("terminal de gh"), !failed);
                });
            }
            Err(err) => {
                ui.label(RichText::new(err.as_str()).color(colors().error));
            }
        }
        ui.label(if failed {
            t!("signin.kept")
        } else {
            t!("signin.privacy")
        });
        ui.add_space(4.0);
        style::buttons(ui, |ui| {
            if failed {
                if style::primary(ui, true, t!("github.retry")).clicked() {
                    *self = Self::start(ui.ctx(), tools);
                }
                if style::secondary(ui, t!("signin.back")).clicked() {
                    outcome = Outcome::Cancelled;
                }
            } else {
                if style::secondary(ui, t!("confirm.cancel")).clicked() {
                    outcome = Outcome::Cancelled;
                }
                if let Some(code) = code
                    && style::primary(ui, true, t!("signin.copy")).clicked()
                {
                    ui.ctx().copy_text(code);
                    // El siguiente paso es presionar Enter en la terminal.
                    ui.memory_mut(|m| m.request_focus(Id::unique("terminal de gh")));
                }
            }
        });
        outcome
    }
}

/// El inicio de sesión de un agente, con su propio programa. De lo que se escribe en su terminal no
/// se lee ni se guarda nada: solo importa con qué código termina.
pub struct AgentSignIn {
    provider: Provider,
    /// `Err` si no se pudo abrir la terminal.
    terminal: Result<Terminal, String>,
}

impl AgentSignIn {
    pub fn start(ctx: &Context, tools: &Tools, provider: Provider) -> Self {
        let command = tools.command(readiness::sign_in_command(provider));
        let terminal = open(ctx, command.drawn_for(theme::current()));
        Self { provider, terminal }
    }

    /// `Done` si el programa terminó bien. Con otro código queda la terminal, con su motivo.
    pub fn show(&mut self, ui: &mut Ui) -> Outcome {
        if let Ok(terminal) = &mut self.terminal {
            terminal.poll();
            if terminal.status() == Status::Exited(Some(0)) {
                return Outcome::Done;
            }
        }
        ui.spacing_mut().item_spacing.y = 12.0;
        let title = t!("agent_signin.title", agent = self.provider.name());
        ui.label(RichText::new(title).size(18.0).color(colors().strong));
        ui.label(t!("agent_signin.detail"));
        match &mut self.terminal {
            Ok(terminal) => {
                let height =
                    (ui.ctx().content_rect().height() - 240.0).clamp(TERMINAL_HEIGHT, 484.0);
                let running = terminal.is_running();
                Frame::new()
                    .stroke(Stroke::new(1.0, colors().line))
                    .corner_radius(6)
                    .inner_margin(1)
                    .show(ui, |ui| {
                        let size = vec2(ui.available_width(), height);
                        ui.allocate_ui(size, |ui| {
                            terminal.show(ui, Id::unique("terminal de un agente"), running);
                        });
                    });
            }
            Err(err) => {
                ui.label(RichText::new(err.as_str()).color(colors().error));
            }
        }
        let mut outcome = Outcome::Pending;
        style::buttons(ui, |ui| {
            if style::secondary(ui, t!("agent_signin.back")).clicked() {
                outcome = Outcome::Cancelled;
            }
        });
        outcome
    }
}

/// Una terminal de inicio de sesión, en la carpeta personal.
fn open(ctx: &Context, command: Command) -> Result<Terminal, String> {
    let home = std::env::home_dir().unwrap_or_else(|| Path::new("/").to_owned());
    Terminal::spawn(ctx, command, &home).map_err(|err| t!("error.terminal", err = err).into_owned())
}

/// El código que `gh` pide pegar en GitHub, como `AB12-CD34`.
fn one_time_code(screen: &str) -> Option<String> {
    screen
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
        .find(|word| {
            word.split_once('-').is_some_and(|(a, b)| {
                let half = |part: &str| {
                    part.len() == 4
                        && part
                            .chars()
                            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
                };
                half(a) && half(b)
            })
        })
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_code_gh_shows() {
        let screen = "! First copy your one-time code: 8F43-6FCF\nPress Enter to open \
                      https://github.com/login/device in your browser... ";
        assert_eq!(one_time_code(screen).as_deref(), Some("8F43-6FCF"));
        assert_eq!(one_time_code("one-time code, year 2026-2027x"), None);
    }
}
