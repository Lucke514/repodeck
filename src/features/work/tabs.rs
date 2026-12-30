//! La franja de arriba: una pestaña por workspace abierto.

use eframe::egui::{
    self, Align, FontId, Layout, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
    accesskit::Role, pos2, vec2,
};
use rust_i18n::t;

use super::tray::{self, Tray};
use super::{Desk, overview};
use crate::core::i18n;
use crate::features::action::{Action, Closing, NavAction};
use crate::ui::icons::Icon;
use crate::ui::theme::colors;
use crate::ui::{brand as mark, style};

const HEIGHT: f32 = 44.0;

/// `front` es el workspace a la vista; ninguno, en el inicio.
/// `all` si se ven los agentes de todos los workspaces; `covered` si hay algo encima de la pantalla,
/// que va antes que la bandeja.
pub fn show(
    ui: &mut Ui,
    desks: &[Desk],
    front: Option<usize>,
    all: bool,
    (open, covered): (&mut Option<Tray>, bool),
    actions: &mut Vec<Action>,
) {
    ui.spacing_mut().item_spacing.x = 0.0;
    ui.horizontal(|ui| {
        ui.set_height(HEIGHT);
        let home = brand(ui, front.is_none() && !all);
        if home.on_hover_text(t!("tabs.home")).clicked() {
            actions.push(Action::Nav(NavAction::Home));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(12.0);
            let button = all_agents(ui, overview::waiting(desks), all, open.is_some());
            tray::show(&button, open, desks, (all, covered), actions);
            ui.add_space(12.0);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                workspaces(ui, desks, front, actions);
            });
        });
    });
}

fn workspaces(ui: &mut Ui, desks: &[Desk], front: Option<usize>, actions: &mut Vec<Action>) {
    egui::ScrollArea::horizontal()
        .id_salt("workspaces")
        // Sin canal, para que las pestañas no crezcan: la barra va en su borde de abajo, sin texto.
        .content_margin(0.0)
        .show(ui, |ui| {
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                for (index, desk) in desks.iter().enumerate() {
                    ui.push_id(&desk.workspace.root, |ui| {
                        tab(ui, desk, index, front == Some(index), actions);
                    });
                }
                let add = Icon::Add.button(ui, &t!("tabs.open_other"));
                if add.clicked() {
                    actions.push(Action::Nav(NavAction::Home));
                }
            });
        });
}

/// El acceso a los agentes de todos los workspaces, con cuántos esperan. `open` si tiene su
/// bandeja abierta.
fn all_agents(ui: &mut Ui, waiting: usize, on: bool, open: bool) -> Response {
    let text = t!("overview.title");
    let font = FontId::proportional(14.0);
    let name = ui
        .painter()
        .layout_no_wrap(text.to_string(), font, colors().strong);
    let badge = if waiting > 0 { 26.0 } else { 0.0 };
    let size = vec2(name.size().x + badge + 24.0, 32.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let response = ui.interact(rect, tray::button_id(), Sense::click());
    let on = on || open;
    response.widget_info(|| {
        let label = match waiting {
            0 => text.to_string(),
            count => format!("{text}, {}", i18n::count("tabs.waiting", count)),
        };
        WidgetInfo::selected(Role::Button, true, on, label)
    });
    let color = if on {
        colors().selected
    } else {
        colors().button
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 6.0, color);
    if open {
        let lit = Stroke::new(1.0, colors().accent);
        painter.rect_stroke(rect, 6.0, lit, StrokeKind::Inside);
    }
    let middle = rect.center().y;
    let right = rect.left() + 12.0 + name.size().x;
    let at = pos2(rect.left() + 12.0, middle - name.size().y / 2.0);
    painter.galley(at, name, colors().strong);
    if waiting > 0 {
        style::counter(painter, pos2(right + 17.0, middle), waiting);
    }
    style::focus_ring(ui, rect, &response);
    response
}

fn brand(ui: &mut Ui, on: bool) -> Response {
    let font = FontId::proportional(16.0);
    let name = ui
        .painter()
        .layout_no_wrap("RepoDeck".into(), font, colors().brand);
    let (side, gap) = (20.0, 8.0);
    let size = vec2(16.0 + side + gap + name.size().x + 16.0, HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, on, "RepoDeck"));
    if on {
        ui.painter().rect_filled(rect, 0.0, colors().card);
        let line = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 2.0), rect.max);
        ui.painter().rect_filled(line, 0.0, colors().accent);
    }
    style::focus_ring(ui, rect, &response);
    let middle = rect.center().y;
    let square = Rect::from_min_size(
        pos2(rect.left() + 16.0, middle - side / 2.0),
        Vec2::splat(side),
    );
    mark::icon(ui.painter(), square);
    let at = pos2(square.right() + gap, middle - name.size().y / 2.0);
    ui.painter().galley(at, name, colors().brand);
    response
}

fn tab(ui: &mut Ui, desk: &Desk, index: usize, on: bool, actions: &mut Vec<Action>) {
    let name = desk.workspace.name();
    let waiting = desk.waiting();
    let color = if on { colors().strong } else { colors().text };
    let text = ui
        .painter()
        .layout_no_wrap(name.clone(), FontId::proportional(14.0), color);
    let badge = if waiting > 0 { 26.0 } else { 0.0 };
    let size = vec2(14.0 + text.size().x + badge + 4.0 + 32.0, HEIGHT);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let (label_rect, close_rect) = rect.split_left_right_at_x(rect.right() - 32.0);
    let response = ui.interact(label_rect, ui.scope_id().with("abrir"), Sense::click());
    response.widget_info(|| {
        let label = match waiting {
            0 => name.clone(),
            count => format!("{name}, {}", i18n::count("tabs.waiting", count)),
        };
        WidgetInfo::selected(Role::Tab, true, on, label)
    });
    let painter = ui.painter();
    if on {
        painter.rect_filled(rect, 0.0, colors().card);
        let line = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 2.0), rect.max);
        painter.rect_filled(line, 0.0, colors().accent);
    }
    let middle = rect.center().y;
    painter.galley(
        pos2(rect.left() + 14.0, middle - text.size().y / 2.0),
        text.clone(),
        color,
    );
    if waiting > 0 {
        let at = pos2(rect.left() + 14.0 + text.size().x + 17.0, middle);
        style::counter(painter, at, waiting);
    }
    style::focus_ring(ui, label_rect, &response);
    let root = desk.workspace.root.display().to_string();
    let response = response.on_hover_text(root);
    if response.clicked() {
        actions.push(Action::Nav(NavAction::Show(index)));
    }
    let mut corner = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(Rect::from_center_size(
                close_rect.center(),
                Vec2::splat(28.0),
            ))
            .layout(Layout::left_to_right(Align::Center)),
    );
    let close = Icon::Close.sized_button(&mut corner, &t!("tabs.close", name = name), 28.0);
    if close.clicked() || response.middle_clicked() {
        actions.push(Action::Nav(NavAction::Close(Closing::Workspace(index))));
    }
}
