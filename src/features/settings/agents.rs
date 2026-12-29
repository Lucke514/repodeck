//! La sección «Agentes» de Ajustes: cómo está cada uno, qué hacer si no está listo, y su inicio de
//! sesión.

use std::borrow::Cow;

use eframe::egui::accesskit::Role;
use eframe::egui::{self, Align, Color32, Context, Key, Label, Layout, Modifiers, RichText, Ui};
use rust_i18n::t;

use super::{Settings, Shown, WIDTH};
use crate::core::provider::Provider;
use crate::features::welcome;
use crate::services::agent::readiness::{Readiness, Statuses, dotted};
use crate::services::tools::{Tool, Tools};
use crate::ui::signin::Outcome;
use crate::ui::style;
use crate::ui::theme::colors;

/// Lo que se puede hacer con uno que no está listo.
#[derive(Clone, Copy)]
enum Step {
    Install,
    SignIn,
    Recheck,
    Update,
}

/// Una fila por agente. Responde en cuál pidió la persona iniciar sesión.
pub(super) fn section(ui: &mut Ui, readiness: &mut Statuses, tools: &Tools) -> Option<Provider> {
    ui.label(style::strong(t!("agent_signin.agents")));
    let mut sign_in = None;
    for provider in Provider::ALL {
        match row(ui, provider, readiness.of(provider)) {
            Some(Step::SignIn) => sign_in = Some(provider),
            Some(Step::Recheck) => readiness.recheck(ui.ctx(), tools, provider),
            Some(Step::Install | Step::Update) => {
                let url = Tool::Agent(provider).install_url();
                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
            }
            None => {}
        }
    }
    sign_in
}

fn row(ui: &mut Ui, provider: Provider, found: Option<Readiness>) -> Option<Step> {
    let mut pressed = None;
    ui.horizontal(|ui| {
        match found {
            None => style::working_icon(ui),
            Some(Readiness::Ready) => style::check_icon(ui),
            Some(Readiness::Missing) => style::error_icon(ui),
            Some(_) => style::caution_icon(ui),
        }
        welcome::tool_name(ui, Tool::Agent(provider));
        let (text, color, step) = described(found);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if let Some(step) = step
                && button(ui, step, provider)
            {
                pressed = Some(step);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(Label::new(RichText::new(text).color(color)).wrap());
            });
        });
    });
    pressed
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
        Some(Readiness::Outdated { found, needed }) => {
            let (found, needed) = (dotted(found), dotted(needed));
            let text = t!("readiness.outdated", found = found, needed = needed);
            (text, warn, Some(Step::Update))
        }
    }
}

fn button(ui: &mut Ui, step: Step, provider: Provider) -> bool {
    let text = match step {
        Step::Install => t!("welcome.how_to_install"),
        Step::SignIn => t!("agent_signin.sign_in"),
        Step::Recheck => t!("agent_signin.recheck"),
        Step::Update => t!("readiness.update"),
    };
    let button = style::secondary(ui, text.clone());
    // Se repite en varias filas: al escucharlo dice de qué agente es.
    let named = t!("agent_signin.named", action = text, agent = provider.name());
    style::name(&button, Role::Button, &named);
    button.clicked()
}

impl Settings {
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
