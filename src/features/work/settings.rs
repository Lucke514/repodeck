//! El modelo, el esfuerzo y los permisos: cómo se nombran y cómo se eligen.

use eframe::egui::{Align, Context, Layout, RichText, Ui, vec2};
use rust_i18n::t;

use crate::core::provider::Provider;
use crate::services::agent::{Catalog, Effort, Mode, Options, catalog, is_model, modes};
use crate::ui::style;
use crate::ui::theme::colors;

/// El nombre de un modelo, desde su alias o desde lo que informa el agente.
pub fn model(provider: Provider, catalog: &Catalog, id: &str) -> String {
    let name = catalog
        .find(provider, id)
        .and_then(|model| model.name.clone());
    name.unwrap_or_else(|| id.to_owned())
}

fn about(model: &str) -> String {
    t!(format!("settings.about.{model}")).into_owned()
}

pub fn effort(effort: Effort) -> String {
    t!(format!("settings.effort.{}", effort.code())).into_owned()
}

fn key(mode: Mode) -> &'static str {
    match mode {
        Mode::Ask => "ask",
        Mode::AcceptEdits => "accept_edits",
        Mode::Plan => "plan",
        Mode::Auto => "auto",
    }
}

pub fn mode(mode: Mode) -> String {
    t!(format!("settings.mode.{}", key(mode))).into_owned()
}

fn about_mode(mode: Mode) -> String {
    t!(format!("settings.mode_detail.{}", key(mode))).into_owned()
}

/// Los tres controles, para un agente que ya existe o uno nuevo.
pub fn choose(ui: &mut Ui, provider: Provider, catalog: &Catalog, options: &mut Options) {
    ui.label(style::strong(t!("settings.model")));
    let width = (ui.available_width() - 6.0) / 2.0;
    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
    for pair in catalog.models.chunks(2) {
        ui.horizontal(|ui| {
            for offered in pair {
                let id = &offered.id;
                let chosen = options.model.as_deref();
                let on = chosen.is_some_and(|chosen| is_model(provider, chosen, id));
                let name = model(provider, catalog, id);
                let card = style::choice_card(ui, width, on, &name, &about(id));
                if card.clicked() {
                    options.model = Some(id.clone());
                }
            }
        });
    }
    ui.add_space(8.0);
    ui.label(style::strong(t!("settings.effort_title")));
    ui.label(t!("settings.effort_detail"));
    let offered = catalog.efforts(provider, options.model.as_deref());
    let names: Vec<_> = offered.iter().copied().map(effort).collect();
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let on = offered
        .iter()
        .position(|option| options.effort == Some(*option));
    if let Some(chosen) = style::choices(ui, &names, on) {
        options.effort = Some(offered[chosen]);
    }
    ui.add_space(8.0);
    ui.label(style::strong(t!("settings.mode_title")));
    if let Some(chosen) = options.mode {
        ui.label(about_mode(chosen));
    }
    let offered = modes(provider);
    let names: Vec<_> = offered.iter().copied().map(mode).collect();
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let on = offered
        .iter()
        .position(|option| options.mode == Some(*option));
    if let Some(chosen) = style::choices(ui, &names, on) {
        options.mode = Some(offered[chosen]);
    }
}

pub enum Answer {
    Cancel,
    Apply,
    /// Cambiarlos para todos, en la configuración del workspace.
    Workspace,
}

/// Los ajustes de un solo agente. `busy` si el agente está trabajando ahora.
pub fn dialog(
    ctx: &Context,
    provider: Provider,
    options: &mut Options,
    busy: bool,
) -> Option<Answer> {
    let modal = style::modal(ctx, "ajustes", 520.0, |ui| {
        ui.label(
            RichText::new(t!("settings.title"))
                .size(18.0)
                .color(colors().strong),
        );
        ui.label(t!("settings.detail"));
        ui.add_space(6.0);
        choose(ui, provider, &catalog(provider), options);
        ui.add_space(4.0);
        ui.separator();
        ui.label(if busy {
            t!("settings.when_done")
        } else {
            t!("settings.reopens")
        });
        style::trailing(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let apply = style::primary(ui, true, t!("settings.apply")).clicked();
            let cancel = style::secondary(ui, t!("confirm.cancel")).clicked();
            let link = Layout::left_to_right(Align::Center);
            let workspace = ui.with_layout(link, |ui| ui.link(t!("settings.for_workspace")));
            if apply {
                Some(Answer::Apply)
            } else if cancel {
                Some(Answer::Cancel)
            } else {
                workspace.inner.clicked().then_some(Answer::Workspace)
            }
        })
    });
    let closed = modal.should_close().then_some(Answer::Cancel);
    modal.inner.or(closed)
}
