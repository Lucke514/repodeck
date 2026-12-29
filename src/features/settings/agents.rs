//! La sección «Agentes» de Ajustes: la versión de cada uno, cómo está, qué hacer si no está listo,
//! y su inicio de sesión.

use std::borrow::Cow;

use eframe::egui::{self, Align, Color32, Context, Key, Label, Layout, Modifiers, RichText, Ui};
use rust_i18n::t;

use super::{Settings, Shown, WIDTH};
use crate::core::provider::Provider;
use crate::services::agent::readiness::{Readiness, Statuses, dotted};
use crate::services::tools::{Tool, Tools};
use crate::ui::signin::{AgentSignIn, Outcome};
use crate::ui::style;
use crate::ui::theme::colors;

/// El ancho del nombre y la versión, para que los estados queden alineados.
const NAME: f32 = 146.0;

/// Lo que se puede hacer con uno que no está listo.
#[derive(Clone, Copy)]
enum Step {
    Install,
    SignIn,
    Recheck,
}

/// Lo que la persona pidió y reemplaza el contenido de Ajustes.
pub(super) enum Pick {
    SignIn(Provider),
    Update(Provider),
}

/// Una fila por agente.
pub(super) fn section(ui: &mut Ui, readiness: &mut Statuses, tools: &Tools) -> Option<Pick> {
    ui.label(style::strong(t!("agent_signin.agents")));
    let mut picked = None;
    for provider in Provider::ALL {
        let found = (readiness.of(provider), readiness.version(provider));
        let (step, update) = row(ui, provider, found);
        if update {
            picked = Some(Pick::Update(provider));
        }
        match step {
            Some(Step::SignIn) => picked = Some(Pick::SignIn(provider)),
            Some(Step::Recheck) => readiness.recheck(ui.ctx(), tools, provider),
            Some(Step::Install) => {
                let url = Tool::Agent(provider).install_url();
                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
            }
            None => {}
        }
    }
    picked
}

/// Responde el paso pulsado y si se pidió actualizar.
fn row(
    ui: &mut Ui,
    provider: Provider,
    (found, version): (Option<Readiness>, Option<[u32; 3]>),
) -> (Option<Step>, bool) {
    let mut pressed = None;
    let mut update = false;
    ui.horizontal(|ui| {
        match found {
            None => style::working_icon(ui),
            Some(Readiness::Ready) => style::check_icon(ui),
            Some(Readiness::Missing) => style::error_icon(ui),
            Some(_) => style::caution_icon(ui),
        }
        let at = ui.cursor().left();
        ui.label(style::strong(provider.name()));
        if let Some(version) = version {
            ui.label(RichText::new(dotted(version)).color(colors().muted));
        }
        ui.add_space((at + NAME - ui.cursor().left()).max(0.0));
        let (text, color, step) = described(found);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            // Uno instalado se puede actualizar, se haya podido leer su versión o no.
            if found.is_some_and(|found| found != Readiness::Missing) {
                update = button(ui, t!("agent_update.update"), provider);
            }
            if let Some(step) = step
                && button(ui, label(step), provider)
            {
                pressed = Some(step);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(Label::new(RichText::new(text).color(color)).wrap());
            });
        });
    });
    (pressed, update)
}

/// El estado en palabras, su color y lo que se puede hacer.
fn described(found: Option<Readiness>) -> (Cow<'static, str>, Color32, Option<Step>) {
    let (plain, error, warn) = (colors().text, colors().error, colors().warn);
    match found {
        None => (t!("readiness.state.checking"), plain, None),
        Some(Readiness::Ready) => (t!("readiness.state.ready"), plain, None),
        Some(Readiness::Missing) => (t!("readiness.state.missing"), error, Some(Step::Install)),
        Some(Readiness::SignedOut) => (t!("readiness.state.signed_out"), warn, Some(Step::SignIn)),
        Some(Readiness::Unknown(reason)) => {
            let text = t!("readiness.unknown_because", reason = reason.message());
            (text, warn, Some(Step::Recheck))
        }
        Some(Readiness::Outdated { found, needed }) => (outdated(found, needed), warn, None),
    }
}

/// Lo que se dice de una versión que no informa su estado.
pub(super) fn outdated(found: [u32; 3], needed: [u32; 3]) -> Cow<'static, str> {
    let (found, needed) = (dotted(found), dotted(needed));
    t!("readiness.outdated", found = found, needed = needed)
}

fn label(step: Step) -> Cow<'static, str> {
    match step {
        Step::Install => t!("welcome.how_to_install"),
        Step::SignIn => t!("agent_signin.sign_in"),
        Step::Recheck => t!("agent_signin.recheck"),
    }
}

fn button(ui: &mut Ui, text: Cow<'_, str>, provider: Provider) -> bool {
    let button = style::secondary(ui, text.clone());
    style::named_for(&button, &text, provider.name());
    button.clicked()
}

impl Settings {
    /// Hace lo pedido en la sección «Agentes».
    pub(super) fn pick(&mut self, ctx: &Context, pick: Pick, tools: &Tools) {
        match pick {
            Pick::SignIn(provider) => {
                self.agent_signin = Some(AgentSignIn::start(ctx, tools, provider));
            }
            Pick::Update(provider) => self.update_agent(ctx, provider),
        }
    }

    /// El inicio de sesión, en lugar de Ajustes. Lo que no se ha guardado sigue como estaba.
    pub(super) fn sign_in(&mut self, ctx: &Context, shown: Shown<'_>) {
        let Some(signin) = &mut self.agent_signin else {
            return;
        };
        let modal = style::modal(ctx, "ajustes", WIDTH, |ui| signin.show(ui));
        // Escape también vuelve: la terminal se queda con Tab. Un clic fuera no, que al volver del
        // navegador cortaría el inicio.
        let escape = ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
        if modal.inner != Outcome::Pending || escape {
            self.agent_signin = None;
            shown.readiness.check(ctx, shown.tools);
        }
    }
}
