//! El encabezado: el nombre, la rama, los commits por subir y por traer, y lo que se puede hacer.

use eframe::egui::{
    self, Align, Button, CornerRadius, Layout, Response, RichText, Sense, Stroke, StrokeKind, Ui,
    Vec2, WidgetInfo, accesskit::Role, pos2, vec2,
};
use rust_i18n::t;

use super::{Host, Operation, RepoView, branches, history};
use crate::core::i18n;
use crate::core::review::{Operation as Halted, Review};
use crate::features::action::{Action, AgentAction};
use crate::ui::icons::Icon;
use crate::ui::style;
use crate::ui::theme::colors;

/// Con menos ancho que esto, los botones van debajo del nombre.
const MIN_FOR_ONE_ROW: f32 = 640.0;

pub fn show(
    ui: &mut Ui,
    view: &mut RepoView,
    name: &str,
    host: &Host<'_>,
    actions: &mut Vec<Action>,
) {
    if ui.available_width() < MIN_FOR_ONE_ROW {
        ui.vertical(|ui| {
            title(ui, view, name, host);
            ui.horizontal_wrapped(|ui| buttons(ui, view, name, host, actions, false));
        });
        return;
    }
    ui.horizontal_top(|ui| {
        let room = ui.available_width() - 420.0;
        ui.allocate_ui_with_layout(vec2(room, 64.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(room);
            title(ui, view, name, host);
        });
        let size = vec2(ui.available_width(), 34.0);
        ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
            buttons(ui, view, name, host, actions, true);
        });
    });
}

fn title(ui: &mut Ui, view: &RepoView, name: &str, host: &Host<'_>) {
    ui.spacing_mut().item_spacing.y = 8.0;
    let title = RichText::new(name).size(26.0).color(colors().strong);
    ui.add(egui::Label::new(title).truncate())
        .on_hover_text(host.url);
    let Some(review) = view.found() else {
        if view.review.is_none() {
            style::waiting(ui, t!("repo.reading"));
        }
        return;
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        branch_chip(ui, &branch_name(review));
        for (count, icon, key) in [
            (review.ahead, Icon::Up, "repo.to_push"),
            (review.behind, Icon::Down, "repo.to_pull"),
        ] {
            if count > 0 {
                commits(ui, count, icon, &i18n::count(key, count as usize));
            }
        }
    });
}

/// La rama o, sin una, el commit.
fn branch_name(review: &Review) -> String {
    match (&review.branch, &review.operation) {
        (Some(branch), _) => branch.clone(),
        (None, Some(Halted::Rebase { branch })) if !branch.is_empty() => branch.clone(),
        _ => t!("repo.commit", hash = review.commit).into_owned(),
    }
}

/// El nombre de una rama, con su ícono.
pub fn branch_chip(ui: &mut Ui, name: &str) {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let room = (ui.available_width() - 36.0).clamp(20.0, 320.0);
    let text = style::line(ui, name, font, colors().strong, room);
    let size = vec2(text.size().x + 43.0, 26.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, name));
    let stroke = Stroke::new(1.0, colors().control_line);
    ui.painter()
        .rect_stroke(rect, 13.0, stroke, StrokeKind::Inside);
    let middle = rect.center().y;
    let icon = egui::Rect::from_center_size(pos2(rect.left() + 17.0, middle), Vec2::splat(16.0));
    Icon::Branch.paint(ui.painter(), icon, colors().accent);
    let elided = text.elided;
    let at = pos2(rect.left() + 32.0, middle - text.size().y / 2.0);
    ui.painter().galley(at, text, colors().strong);
    if elided {
        response.on_hover_text(name);
    }
}

/// Un número con su flecha. Qué es se dice al pasar el puntero o con el foco.
fn commits(ui: &mut Ui, count: u32, icon: Icon, meaning: &str) {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let text = style::line(ui, &count.to_string(), font, colors().strong, 80.0);
    let size = vec2(text.size().x + 33.0, 26.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::focusable_noninteractive());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, meaning));
    style::focus_ring(ui, rect, &response);
    let middle = rect.center().y;
    let left = rect.left() + 6.0;
    let width = text.size().x;
    let at = pos2(left, middle - text.size().y / 2.0);
    ui.painter().galley(at, text, colors().strong);
    let arrow = egui::Rect::from_center_size(pos2(left + width + 13.0, middle), Vec2::splat(16.0));
    icon.paint(ui.painter(), arrow, colors().strong);
    if response.has_focus() {
        response.show_tooltip_text(meaning);
    }
    response.on_hover_text(meaning);
}

/// Por qué no se puede traer, si no se puede.
fn no_pull(review: Option<&Review>) -> Option<String> {
    let review = review?;
    let why = if review.is_stuck() {
        t!("repo.stuck_already")
    } else if review.branch.is_none() {
        t!("repo.no_branch")
    } else if review.remote.is_none() || review.upstream.is_none() {
        t!("repo.no_upstream")
    } else {
        return None;
    };
    Some(why.into_owned())
}

fn buttons(
    ui: &mut Ui,
    view: &mut RepoView,
    name: &str,
    host: &Host<'_>,
    actions: &mut Vec<Action>,
    backwards: bool,
) {
    ui.spacing_mut().interact_size.y = 34.0;
    ui.spacing_mut().item_spacing.x = 8.0;
    let mut parts: [u8; 4] = [0, 1, 2, 3];
    // Desde la derecha se ponen al revés, y se leen en el mismo orden.
    if backwards {
        parts.reverse();
    }
    for part in parts {
        match part {
            0 => {
                if style::primary(ui, true, t!("repo.new_agent")).clicked() {
                    let repo = Some(name.to_owned());
                    actions.push(Action::Agent(AgentAction::AskNew(repo)));
                }
            }
            1 => {
                if style::secondary(ui, t!("repo.terminal")).clicked() {
                    let folder = host.place.cwd.clone();
                    actions.push(Action::Agent(AgentAction::StartShell(folder)));
                }
            }
            2 => pull_buttons(ui, view, host),
            _ => {
                let label = t!("repo.history");
                let history = icon_button(ui, Icon::History, &label);
                hint(&history, &label);
                if history.clicked() {
                    view.history = Some(history::History::default());
                    view.branches = None;
                }
            }
        }
    }
}

/// «Pull» y, pegado, el que abre las ramas.
fn pull_buttons(ui: &mut Ui, view: &mut RepoView, host: &Host<'_>) {
    // Lo pedido desde fuera espera a saber en qué está el repo.
    let asked = view.review.is_some() && std::mem::take(&mut view.pull_asked);
    let review = view.found();
    let idle = review.is_some() && !view.running.is_running();
    let reason = no_pull(review);
    // Sin rama en GitHub todavía se puede traer otra.
    let others = review.is_some_and(|review| {
        !review.is_stuck() && review.branch.is_some() && review.remote.is_some()
    });
    let (can_pull, can_choose) = (idle && reason.is_none(), idle && others);

    let size = vec2(54.0, 34.0);
    let chevron_size = vec2(32.0, 34.0);
    ui.allocate_ui_with_layout(
        vec2(size.x + chevron_size.x + 1.0, 34.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            let pull = ui.add_enabled(
                can_pull,
                Button::new(style::strong(t!("sidebar.pull")))
                    .fill(colors().button)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius {
                        nw: 6,
                        sw: 6,
                        ne: 0,
                        se: 0,
                    })
                    .min_size(size),
            );
            if let Some(reason) = &reason {
                // El motivo también se lee sin puntero.
                let label = format!("{}. {reason}", t!("sidebar.pull"));
                style::name(&pull, Role::Button, &label);
                pull.on_disabled_hover_text(reason);
            } else if pull.clicked() || (asked && can_pull) {
                view.ask(ui.ctx(), host, Operation::Pull);
            }
            let chevron = chevron(ui, can_choose, chevron_size);
            if std::mem::take(&mut view.refocus_branches) {
                chevron.request_focus();
            }
            if chevron.clicked() {
                view.branches = match view.branches {
                    Some(_) => None,
                    None => Some(branches::Popup::open(ui.ctx(), host.tools, &view.path)),
                };
            }
            if std::mem::take(&mut view.offer_merge) {
                let popup = branches::Popup::diverged(ui.ctx(), host.tools, &view.path);
                view.branches = Some(popup);
            }
            let anchor = chevron.rect.right_bottom() + vec2(0.0, 8.0);
            branches::show(ui.ctx(), view, host, anchor, chevron.rect);
        },
    );
}

fn chevron(ui: &mut Ui, enabled: bool, size: Vec2) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let label = t!("repo.pull_other");
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, &*label));
    let corners = CornerRadius {
        nw: 0,
        sw: 0,
        ne: 6,
        se: 6,
    };
    ui.painter().rect_filled(rect, corners, colors().button);
    let color = if enabled {
        colors().text
    } else {
        colors().line
    };
    let icon = egui::Rect::from_center_size(rect.center(), Vec2::splat(16.0));
    Icon::Expand.paint(ui.painter(), icon, color);
    style::focus_ring(ui, rect, &response);
    hint(&response, &label);
    response.on_hover_text(label)
}

/// Un botón cuadrado con un ícono, con fondo. Qué hace se dice al pasar el puntero.
pub fn icon_button(ui: &mut Ui, icon: Icon, label: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    ui.painter().rect_filled(rect, 6.0, colors().button);
    let area = egui::Rect::from_center_size(rect.center(), Vec2::splat(16.0));
    icon.paint(ui.painter(), area, colors().strong);
    if response.hovered() {
        let stroke = Stroke::new(1.0, colors().accent);
        ui.painter()
            .rect_stroke(rect, 6.0, stroke, StrokeKind::Inside);
    }
    style::focus_ring(ui, rect, &response);
    response.on_hover_text(label)
}

/// Con el foco del teclado se dice lo mismo que al pasar el puntero.
fn hint(response: &Response, text: &str) {
    if response.has_focus() {
        response.show_tooltip_text(text);
    }
}
