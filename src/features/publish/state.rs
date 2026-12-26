//! Dónde está el workspace abierto, como se ve en la barra lateral.

use std::path::Path;

use eframe::egui::{self, Align, Context, Layout, RichText, Ui, accesskit::Role, vec2};
use rust_i18n::t;

use crate::core::git::Status;
use crate::core::i18n;
use crate::services::publish::{self, Overview, Place};
use crate::services::task::Task;
use crate::services::tools::Tools;
use crate::ui::icons::Icon;
use crate::ui::style;
use crate::ui::theme::colors;

/// Dónde está el workspace abierto, leído en otro hilo.
#[derive(Default)]
pub struct WorkspaceState {
    overview: Option<Overview>,
    reading: Task<Overview>,
    /// Si es privado, y de qué repo se preguntó.
    private: Option<(String, Option<bool>)>,
    asking: Task<Option<bool>>,
}

/// Lo que se puede pedir desde la barra lateral.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateRequest {
    StartGit,
    Publish,
    Retry,
}

impl WorkspaceState {
    pub fn refresh(&mut self, ctx: &Context, root: &Path) {
        let root = root.to_owned();
        self.reading = Task::spawn(ctx, move || publish::overview(&root));
    }

    pub fn poll(&mut self, ctx: &Context, tools: &Tools) {
        if let Some(private) = self.asking.poll()
            && let Some((_, answer)) = &mut self.private
        {
            *answer = private;
        }
        let Some(overview) = self.reading.poll() else {
            return;
        };
        // La visibilidad se pregunta una vez por repo: cambia muy poco y usa la red.
        if let Place::Remote {
            name,
            on_github: true,
            ..
        } = &overview.place
            && self.private.as_ref().is_none_or(|(asked, _)| asked != name)
        {
            self.private = Some((name.clone(), None));
            let (tools, name) = (tools.clone(), name.clone());
            self.asking = Task::spawn(ctx, move || publish::is_private(&tools, &name));
        }
        self.overview = Some(overview);
    }

    pub fn show(&self, ui: &mut Ui) -> Option<StateRequest> {
        let Some(overview) = &self.overview else {
            // El lugar queda reservado, para que lo de abajo no se mueva al llegar la respuesta.
            let height = ui.spacing().interact_size.y;
            ui.allocate_space(vec2(ui.available_width(), height));
            return None;
        };
        let mut request = None;
        let (text, action) = match &overview.place {
            Place::NoGit => (
                t!("place.no_git").into_owned(),
                Some((t!("place.start_git"), StateRequest::StartGit)),
            ),
            Place::Local => (
                t!("place.local").into_owned(),
                Some((t!("place.publish"), StateRequest::Publish)),
            ),
            Place::Remote {
                name,
                on_github,
                pending,
            } => {
                let owner = name.split('/').next().unwrap_or_default();
                let private = self.private.as_ref().and_then(|(_, private)| *private);
                let text = match private {
                    _ if !on_github => t!("place.elsewhere"),
                    Some(true) => t!("place.private", owner = owner),
                    Some(false) => t!("place.public", owner = owner),
                    None => t!("place.on_github", owner = owner),
                };
                let retry = pending.then(|| (t!("github.retry"), StateRequest::Retry));
                (text.into_owned(), retry)
            }
        };
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some((label, what)) = action
                    && style::compact(ui, label).clicked()
                {
                    request = Some(what);
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add_space(10.0);
                    let label = egui::Label::new(RichText::new(text).weak()).truncate();
                    let hover = match &overview.place {
                        Place::Remote { name, .. } => name.as_str(),
                        _ => "",
                    };
                    let label = ui.add(label);
                    if !hover.is_empty() {
                        label.on_hover_text(hover);
                    }
                });
            });
        });
        if let Place::Remote { pending, .. } = overview.place {
            if pending {
                ui.colored_label(colors().warn, t!("place.pending"));
            } else if let Some(status) = &overview.status {
                changes(ui, status);
            }
        }
        request
    }
}

/// Los cambios y los commits por subir o traer, como en cada repo.
pub fn changes(ui: &mut Ui, status: &Status) {
    ui.horizontal(|ui| {
        if status.changes == 0 {
            ui.colored_label(colors().ok, t!("repo.clean"));
        } else {
            let text = i18n::count("repo.changes", status.changes);
            ui.colored_label(colors().warn, text);
        }
        if status.ahead > 0 {
            commits(ui, Icon::Up, status.ahead, &t!("repo.ahead_hint"));
        }
        if status.behind > 0 {
            commits(ui, Icon::Down, status.behind, &t!("repo.behind_hint"));
        }
    });
}

fn commits(ui: &mut Ui, icon: Icon, count: u32, hint: &str) {
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 1.0;
        icon.show(ui);
        ui.label(count.to_string());
    });
    let arrow = if icon == Icon::Up { '↑' } else { '↓' };
    style::name(&row.response, Role::Label, &format!("{arrow}{count}"));
    row.response.on_hover_text(hint);
}
