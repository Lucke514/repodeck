//! Actualizar un agente con su propio programa, en lugar de Ajustes: leer la versión que hay,
//! preguntar, correrlo, leer la que quedó y decir qué pasó.

use std::borrow::Cow;
use std::time::Duration;

use eframe::egui::{self, Context, Key, Modifiers, RichText, Ui};
use rust_i18n::t;

use super::agents::outdated;
use super::{Settings, Shown, WIDTH};
use crate::core::provider::Provider;
use crate::features::work::Desk;
use crate::services::agent::readiness::{self, Readiness, Statuses, dotted};
use crate::services::terminal::{Status, Stopping};
use crate::services::tools::{Tool, Tools};
use crate::ui::signin::AgentTerminal;
use crate::ui::style;
use crate::ui::theme::colors;

const TERMINAL_HEIGHT: f32 = 220.0;

pub(super) struct AgentUpdate {
    provider: Provider,
    /// La versión que había al correr el actualizador.
    before: Option<[u32; 3]>,
    step: Step,
}

enum Step {
    /// Falta pedir la versión que hay ahora.
    Start,
    Reading,
    /// Esa versión no tiene actualizador: no se corre nada.
    Unsupported([u32; 3]),
    /// Si no hay agentes de ese programa abiertos, parte sin preguntar.
    Ask,
    Running(AgentTerminal),
    /// Detenido: para leer la versión falta que el proceso termine.
    Stopping(Stopping),
    Failed(AgentTerminal),
    /// Se comprueba la versión y se dice el resultado.
    Finished,
}

impl AgentUpdate {
    pub(super) fn new(provider: Provider) -> Self {
        Self {
            provider,
            before: None,
            step: Step::Start,
        }
    }

    /// El agente, mientras su programa se está actualizando.
    pub(super) fn running(&mut self) -> Option<Provider> {
        let Step::Running(terminal) = &mut self.step else {
            return None;
        };
        (terminal.status() == Some(Status::Running)).then_some(self.provider)
    }

    /// Pasa al paso que toque según lo que pasó desde el último cuadro.
    fn advance(&mut self, ctx: &Context, tools: &Tools, readiness: &mut Statuses, open: usize) {
        match &mut self.step {
            Step::Start => {
                readiness.recheck(ctx, tools, self.provider);
                self.step = Step::Reading;
            }
            Step::Reading if readiness.of(self.provider).is_some() => {
                let cannot = readiness
                    .version(self.provider)
                    .filter(|version| !readiness::updates_itself(self.provider, *version));
                self.step = cannot.map_or(Step::Ask, Step::Unsupported);
                self.advance(ctx, tools, readiness, open);
            }
            Step::Ask if open == 0 => self.run(ctx, tools, readiness),
            Step::Running(terminal) => {
                let status = terminal.status();
                if status == Some(Status::Running) {
                    return;
                }
                // La terminal que queda a la vista no retiene el teclado.
                ctx.memory_mut(|memory| memory.surrender_focus(AgentTerminal::keyboard()));
                readiness.recheck(ctx, tools, self.provider);
                let step = std::mem::replace(&mut self.step, Step::Finished);
                if status != Some(Status::Exited(Some(0)))
                    && let Step::Running(terminal) = step
                {
                    self.step = Step::Failed(terminal);
                }
            }
            Step::Stopping(stopping) if stopping.is_done() => {
                readiness.recheck(ctx, tools, self.provider);
                self.step = Step::Finished;
            }
            Step::Stopping(_) => ctx.request_repaint_after(Duration::from_millis(100)),
            _ => {}
        }
    }

    /// Corre el actualizador.
    fn run(&mut self, ctx: &Context, tools: &Tools, readiness: &Statuses) {
        self.before = readiness.version(self.provider);
        let command = readiness::update_command(self.provider);
        self.step = Step::Running(AgentTerminal::start(ctx, tools, command));
        ctx.request_repaint();
    }

    /// Responde si la persona vuelve a Ajustes.
    fn show(
        &mut self,
        ui: &mut Ui,
        tools: &Tools,
        readiness: &mut Statuses,
        (open, is_covered): (usize, bool),
    ) -> bool {
        let provider = self.provider;
        ui.spacing_mut().item_spacing.y = 12.0;
        let title = t!("agent_update.title", agent = provider.name());
        ui.label(RichText::new(title).size(18.0).color(colors().strong));
        let mut back = false;
        match &mut self.step {
            Step::Start | Step::Reading => back = checking(ui, provider),
            Step::Unsupported(version) => {
                let (agent, version) = (provider.name(), dotted(*version));
                let text = t!("agent_update.cannot", agent = agent, version = version);
                failure(ui, text);
                style::buttons(ui, |ui| {
                    if primary(ui, &t!("agent_update.how"), provider) {
                        open_how(ui, provider);
                    }
                    back = secondary(ui, &t!("agent_signin.back"), provider);
                });
            }
            Step::Ask => {
                let form = if open == 1 { "one" } else { "other" };
                let agent = provider.name();
                let count = t!(
                    format!("agent_update.open.{form}"),
                    count = open,
                    agent = agent
                );
                ui.label(style::strong(count));
                ui.label(t!(format!("agent_update.open_detail.{form}")));
                let mut anyway = false;
                style::buttons(ui, |ui| {
                    anyway = primary(ui, &t!("agent_update.anyway"), provider);
                    back = secondary(ui, &t!("confirm.cancel"), provider);
                });
                if anyway {
                    self.run(ui.ctx(), tools, readiness);
                }
            }
            Step::Running(terminal) => {
                ui.label(t!("agent_update.detail"));
                // Escape no corta nada ni le llega al programa: pasa el teclado a «Detener», que
                // si no, con la terminal quedándose con Tab, no se alcanza.
                let escape = !is_covered
                    && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
                terminal.show(ui, TERMINAL_HEIGHT, !is_covered);
                ui.colored_label(colors().warn, t!("agent_update.warning"));
                let mut stop = false;
                style::buttons(ui, |ui| {
                    let text = t!("agent.stop");
                    let button = style::secondary(ui, text.clone());
                    style::named_for(&button, &text, provider.name());
                    if escape {
                        button.request_focus();
                    }
                    stop = button.clicked();
                });
                if stop && let Some(stopping) = terminal.stop() {
                    self.step = Step::Stopping(stopping);
                    ui.ctx().request_repaint();
                }
            }
            Step::Stopping(_) => back = checking(ui, provider),
            Step::Failed(terminal) => {
                failure(ui, t!("agent_update.failed", agent = provider.name()));
                terminal.show(ui, TERMINAL_HEIGHT, false);
                let mut retry = false;
                style::buttons(ui, |ui| {
                    retry = primary(ui, &t!("github.retry"), provider);
                    if secondary(ui, &t!("agent_update.how"), provider) {
                        open_how(ui, provider);
                    }
                    back = secondary(ui, &t!("agent_signin.back"), provider);
                });
                if retry {
                    self.step = Step::Start;
                    ui.ctx().request_repaint();
                }
            }
            Step::Finished => match readiness.of(provider) {
                None => back = checking(ui, provider),
                Some(found) => back = self.result(ui, tools, readiness, found),
            },
        }
        back
    }

    /// Compara la versión de antes con la que se lee ahora, diga lo que diga el programa.
    fn result(
        &self,
        ui: &mut Ui,
        tools: &Tools,
        readiness: &mut Statuses,
        found: Readiness,
    ) -> bool {
        let provider = self.provider;
        let agent = provider.name();
        let version = readiness.version(provider);
        ui.horizontal(|ui| match (self.before, version) {
            (_, None) => {
                style::caution_icon(ui);
                ui.colored_label(colors().warn, t!("agent_update.unreadable"));
            }
            (Some(before), Some(after)) if before == after => {
                style::quiet_check_icon(ui);
                let version = dotted(after);
                let text = t!("agent_update.same", agent = agent, version = version);
                ui.label(style::strong(text));
            }
            (Some(before), Some(after)) => {
                style::check_icon(ui);
                let (before, after) = (dotted(before), dotted(after));
                let text = t!(
                    "agent_update.updated",
                    agent = agent,
                    before = before,
                    after = after
                );
                ui.label(style::strong(text));
            }
            (None, Some(after)) => {
                style::quiet_check_icon(ui);
                let version = dotted(after);
                let text = t!("agent_update.now", agent = agent, version = version);
                ui.label(style::strong(text));
            }
        });
        if version.is_some()
            && let Readiness::Outdated { found, needed } = found
        {
            ui.colored_label(colors().warn, outdated(found, needed));
        }
        let (mut back, mut again) = (false, false);
        style::buttons(ui, |ui| {
            if version.is_none() {
                again = primary(ui, &t!("agent_signin.recheck"), provider);
            }
            back = secondary(ui, &t!("agent_signin.back"), provider);
        });
        if again {
            readiness.recheck(ui.ctx(), tools, provider);
        }
        back
    }
}

fn failure(ui: &mut Ui, text: Cow<'_, str>) {
    ui.horizontal(|ui| {
        style::error_icon(ui);
        ui.colored_label(colors().error, text);
    });
}

/// Abre la página oficial que explica cómo actualizarlo.
fn open_how(ui: &Ui, provider: Provider) {
    let url = Tool::Agent(provider).install_url();
    ui.ctx().open_url(egui::OpenUrl::new_tab(url));
}

/// Mientras no se sabe qué versión hay.
fn checking(ui: &mut Ui, provider: Provider) -> bool {
    style::waiting(ui, t!("readiness.state.checking"));
    let mut back = false;
    style::buttons(ui, |ui| {
        back = secondary(ui, &t!("agent_signin.back"), provider);
    });
    back
}

fn primary(ui: &mut Ui, text: &str, provider: Provider) -> bool {
    let button = style::primary(ui, true, text);
    style::named_for(&button, text, provider.name());
    button.clicked()
}

fn secondary(ui: &mut Ui, text: &str, provider: Provider) -> bool {
    let button = style::secondary(ui, text);
    style::named_for(&button, text, provider.name());
    button.clicked()
}

/// Los agentes de ese programa que siguen abiertos, en cualquier workspace.
fn open_agents(desks: &[Desk], provider: Provider) -> usize {
    let sessions = desks.iter().flat_map(|desk| &desk.sessions);
    let open = sessions.filter(|session| {
        let is_theirs = session
            .agent()
            .is_some_and(|agent| agent.provider() == provider);
        is_theirs && session.terminal().is_running()
    });
    open.count()
}

impl Settings {
    /// La actualización, en lugar de Ajustes. Lo que no se ha guardado sigue como estaba.
    pub(super) fn update(&mut self, ctx: &Context, shown: Shown<'_>) {
        let Some(update) = &mut self.agent_update else {
            return;
        };
        let open = open_agents(shown.desks, update.provider);
        update.advance(ctx, shown.tools, shown.readiness, open);
        let is_covered = shown.is_covered;
        let modal = style::modal(ctx, "ajustes", WIDTH, |ui| {
            update.show(ui, shown.tools, shown.readiness, (open, is_covered))
        });
        // Mientras corre, solo «Detener» la corta: ni Escape ni un clic fuera.
        let escape = !is_covered
            && !matches!(update.step, Step::Running(_))
            && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
        if modal.inner || escape {
            self.agent_update = None;
            shown.readiness.check(ctx, shown.tools);
        }
    }
}
