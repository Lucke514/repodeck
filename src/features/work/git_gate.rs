//! Con reglas, abrir algo de un workspace pide un Git que las haga cumplir: antes se lee la versión
//! que ve su terminal y, si no alcanza, se explica cómo actualizarlo.

use std::path::PathBuf;

use eframe::egui::{Align, Context, Frame, Grid, Layout, Margin, Stroke, Ui};
use rust_i18n::t;

use crate::features::action::AgentAction;
use crate::features::welcome;
use crate::services::guard::MIN_GIT;
use crate::services::task::Task;
use crate::services::tools::{Tool, Tools};
use crate::ui::icons::Icon;
use crate::ui::style;
use crate::ui::theme::colors;

/// Algo que se pidió abrir y espera a saber qué Git hay.
pub struct Gate {
    pub wanted: AgentAction,
    /// El workspace donde se pidió.
    pub root: PathBuf,
    /// Dónde va la terminal para actualizar.
    pub cwd: PathBuf,
    reading: Task<Option<[u32; 3]>>,
    /// Lo que dijo Git. `None` si no se pudo leer.
    found: Option<[u32; 3]>,
    /// El aviso todavía no le da el teclado a su botón.
    focus: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Close,
    Again,
    Terminal,
}

impl Gate {
    pub fn check(
        ctx: &Context,
        tools: &Tools,
        wanted: AgentAction,
        root: PathBuf,
        cwd: PathBuf,
    ) -> Self {
        let mut gate = Self {
            wanted,
            root,
            cwd,
            reading: Task::default(),
            found: None,
            focus: true,
        };
        gate.read(ctx, tools);
        gate
    }

    /// La versión no se guarda: la persona pudo actualizar.
    pub fn read(&mut self, ctx: &Context, tools: &Tools) {
        let tools = tools.clone();
        self.reading = Task::spawn(ctx, move || tools.git_version());
    }

    /// Cuando llega la versión, responde si alcanza. Sin poder leerla, no.
    pub fn poll(&mut self) -> Option<bool> {
        self.found = self.reading.poll()?;
        Some(self.found.is_some_and(|found| found >= MIN_GIT))
    }

    fn title(&self) -> String {
        match self.wanted {
            AgentAction::StartShell(_) | AgentAction::CheckGit => t!("git_gate.title_terminal"),
            AgentAction::Script(_) | AgentAction::Run { .. } => t!("git_gate.title_script"),
            _ => t!("git_gate.title_agent"),
        }
        .into_owned()
    }

    /// Al pedir un agente dice también qué otra cosa no se puede hacer.
    fn detail(&self) -> String {
        match self.wanted {
            AgentAction::StartShell(_)
            | AgentAction::Script(_)
            | AgentAction::Run { .. }
            | AgentAction::CheckGit => t!("git_gate.detail"),
            _ => t!("git_gate.detail_agent"),
        }
        .into_owned()
    }

    pub fn dialog(&mut self, ctx: &Context) -> Option<Answer> {
        let modal = style::modal(ctx, "git-anterior", 472.0, |ui| {
            let mut answer = None;
            ui.spacing_mut().item_spacing.y = 12.0;
            style::trailing(ui, |ui| {
                if Icon::Close.button(ui, &t!("work.close")).clicked() {
                    answer = Some(Answer::Close);
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    style::title(ui, self.title());
                });
            });
            ui.label(self.detail());
            self.version(ui);
            how_to_update(ui);
            ui.label(t!("git_gate.terminal_note"));
            ui.add_space(4.0);
            style::trailing(ui, |ui| {
                let open = style::primary(ui, true, t!("git_gate.open_terminal"));
                if std::mem::take(&mut self.focus) {
                    open.request_focus();
                }
                if open.clicked() {
                    answer = Some(Answer::Terminal);
                }
                if style::secondary(ui, t!("welcome.check_again")).clicked() {
                    answer = Some(Answer::Again);
                }
            });
            answer
        });
        let dismissed = modal.should_close().then_some(Answer::Close);
        modal.inner.or(dismissed)
    }

    fn version(&self, ui: &mut Ui) {
        let short = |[major, minor, _]: [u32; 3]| format!("{major}.{minor}");
        let needed = short(MIN_GIT);
        let said = match self.found {
            Some(found) => t!("git_gate.version", found = short(found), needed = needed),
            None => t!("git_gate.unknown_version", needed = needed),
        };
        ui.horizontal(|ui| {
            style::error_icon(ui);
            welcome::tool_name(ui, Tool::Git);
            ui.colored_label(colors().error, said);
        });
    }
}

/// Solo lo del sistema en que corre la app.
fn how_to_update(ui: &mut Ui) {
    let frame = Frame::new()
        .stroke(Stroke::new(1.0, colors().control_line))
        .corner_radius(8)
        .inner_margin(Margin::symmetric(16, 12));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        Grid::new("actualizar git")
            .spacing([24.0, 8.0])
            .show(ui, |ui| {
                if cfg!(target_os = "macos") {
                    ui.label(style::strong("macOS"));
                    ui.label(style::code("brew install git"));
                } else {
                    ui.label(style::strong("Linux"));
                    ui.label(t!("git_gate.linux"));
                }
            });
    });
}
