//! El modelo, el esfuerzo y los permisos: cómo se nombran y cómo se eligen.

use eframe::egui::{Align, Context, Layout, RichText, Ui, vec2};
use rust_i18n::t;

use crate::core::provider::Provider;
use crate::services::agent::{Effort, Mode, Options, efforts, is_model, models, modes};
use crate::ui::style;
use crate::ui::theme::colors;

/// El nombre de un modelo, desde su alias o desde lo que informa el agente.
pub fn model(provider: Provider, id: &str) -> String {
    let mut aliases = models(provider).iter();
    let alias = aliases.find(|alias| is_model(provider, id, alias));
    let Some(alias) = alias else {
        return id.to_owned();
    };
    let (first, rest) = alias.split_at(1);
    first.to_uppercase() + rest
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
pub fn choose(ui: &mut Ui, provider: Provider, options: &mut Options) {
    ui.label(style::strong(t!("settings.model")));
    let width = (ui.available_width() - 6.0) / 2.0;
    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
    for pair in models(provider).chunks(2) {
        ui.horizontal(|ui| {
            for alias in pair {
                let chosen = options.model.as_deref();
                let on = chosen.is_some_and(|id| is_model(provider, id, alias));
                let name = model(provider, alias);
                let card = style::choice_card(ui, width, on, &name, &about(alias));
                if card.clicked() {
                    options.model = Some((*alias).to_owned());
                }
            }
        });
    }
    ui.add_space(8.0);
    ui.label(style::strong(t!("settings.effort_title")));
    ui.label(t!("settings.effort_detail"));
    let offered = efforts(provider);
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
        choose(ui, provider, options);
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
