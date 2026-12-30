//! Marcas e imágenes chicas, y el foco del teclado.

use eframe::egui::{
    self, Align2, Color32, EventFilter, FontId, Id, Key, Modifiers, Pos2, Rect, Response, Sense,
    Stroke, StrokeKind, TextureHandle, Ui, Vec2, WidgetInfo, WidgetText, accesskit::Role, vec2,
};

use rust_i18n::t;

use super::ICON;
use crate::ui::icons::Icon;
use crate::ui::theme::colors;

/// Le pone nombre a un control que no tiene su texto al lado.
pub fn name(response: &Response, role: Role, name: &str) {
    response.widget_info(|| WidgetInfo::labeled(role, response.enabled(), name));
}

/// El nombre de un botón que se repite, para que al escucharlo se sepa de quién es.
pub fn named_for(response: &Response, action: &str, whose: &str) {
    let text = t!("agent_signin.named", action = action, agent = whose);
    name(response, Role::Button, &text);
}

/// Lo mismo para un campo de texto, que así conserva lo que dice su valor.
pub fn field_name(ui: &Ui, response: &Response, name: &str) {
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_label(name);
    });
}

/// Cuánto baja o sube cada flecha al recorrer algo con el teclado.
const STEP: f32 = 17.0;

/// Deja recorrer con las flechas, AvPág, Inicio y Fin lo que se desplaza en `area`. Responde el
/// control que toma el foco, para marcarlo, y cuánto mover en este cuadro con `scroll_with_delta`.
pub fn scroll_keys(ui: &mut Ui, id: Id, area: Rect, name: &str) -> (Response, f32) {
    let focus = ui.interact(area, id, Sense::focusable_noninteractive());
    focus.widget_info(|| WidgetInfo::labeled(Role::Group, true, name));
    let mut delta = 0.0;
    if focus.has_focus() {
        ui.memory_mut(|memory| {
            let filter = EventFilter {
                vertical_arrows: true,
                ..EventFilter::default()
            };
            memory.set_focus_lock_filter(id, filter);
        });
        let page = area.height() - STEP;
        for (key, step) in [
            (Key::ArrowUp, STEP),
            (Key::ArrowDown, -STEP),
            (Key::PageUp, page),
            (Key::PageDown, -page),
            (Key::Home, f32::MAX),
            (Key::End, f32::MIN),
        ] {
            if ui.input_mut(|input| input.consume_key(Modifiers::NONE, key)) {
                delta = step;
            }
        }
    }
    (focus, delta)
}

/// Marca el control que tiene el foco del teclado, y lo trae a la vista al recibirlo.
pub fn focus_ring(ui: &Ui, rect: Rect, response: &Response) {
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    if response.has_focus() {
        let ring = Stroke::new(1.5, colors().accent);
        ui.painter()
            .rect_stroke(rect.shrink(1.0), 4.0, ring, StrokeKind::Inside);
    }
}

pub fn check(painter: &egui::Painter, rect: Rect, color: Color32) {
    let at = |x: f32, y: f32| rect.lerp_inside(vec2(x, y));
    let points = vec![at(0.2, 0.52), at(0.42, 0.75), at(0.82, 0.28)];
    painter.line(points, Stroke::new(1.8, color));
}

/// Algo que está en marcha: el ícono que gira y qué es.
pub fn waiting(ui: &mut Ui, text: impl Into<WidgetText>) {
    ui.horizontal(|ui| {
        working_icon(ui);
        ui.label(text);
    });
}

/// «En marcha», para poner antes de un texto.
pub fn working_icon(ui: &mut Ui) {
    let icon = Icon::Working.show(ui);
    icon.widget_info(|| WidgetInfo::new(Role::ProgressIndicator));
}

/// «Listo», para poner antes de un texto.
pub fn check_icon(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(ICON), Sense::hover());
    check(ui.painter(), rect, colors().ok);
}

/// Como `check_icon`, para lo que terminó sin cambiar nada.
pub fn quiet_check_icon(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(ICON), Sense::hover());
    check(ui.painter(), rect, colors().muted);
}

/// «Falta» o «falló», para poner antes de un texto.
pub fn error_icon(ui: &mut Ui) {
    cross(ui, colors().error);
}

/// «Falta algo para usarlo», para poner antes de un texto.
pub fn caution_icon(ui: &mut Ui) {
    cross(ui, colors().warn);
}

fn cross(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(ICON), Sense::hover());
    let stroke = Stroke::new(1.5, color);
    ui.painter().circle_stroke(rect.center(), 6.0, stroke);
    let arm = |x: f32, y: f32| -> Pos2 { rect.center() + vec2(x, y) };
    ui.painter()
        .line_segment([arm(-2.2, -2.2), arm(2.2, 2.2)], stroke);
    ui.painter()
        .line_segment([arm(2.2, -2.2), arm(-2.2, 2.2)], stroke);
}

/// «Atención», para poner antes de un texto.
pub fn warning_icon(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(ICON), Sense::hover());
    warning(ui.painter(), rect);
}

pub fn warning(painter: &egui::Painter, rect: Rect) {
    let at = |x: f32, y: f32| rect.center() + vec2(x, y);
    let stroke = Stroke::new(1.5, colors().warn);
    let triangle = vec![at(0.0, -5.5), at(6.0, 5.0), at(-6.0, 5.0)];
    painter.add(egui::Shape::closed_line(triangle, stroke));
    painter.line_segment([at(0.0, -1.5), at(0.0, 1.0)], stroke);
    painter.circle_filled(at(0.0, 3.0), 0.9, colors().warn);
}

/// Un punto de color, a la altura de la primera línea de un texto.
pub fn dot(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(10.0, 18.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 5.0, color);
}

/// Un número dentro de un círculo de acento, con el centro en `at`.
pub fn counter(painter: &egui::Painter, at: Pos2, count: usize) {
    let font = FontId::proportional(12.0);
    let text = painter.layout_no_wrap(count.to_string(), font, colors().on_accent);
    let size = vec2((text.size().x + 10.0).max(18.0), 18.0);
    painter.rect_filled(Rect::from_center_size(at, size), 9.0, colors().accent);
    painter.galley(at - text.size() / 2.0, text, colors().on_accent);
}

/// La foto de la persona o, si no hay, sus iniciales.
pub fn avatar(ui: &mut Ui, photo: Option<&TextureHandle>, name: &str, side: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
    match photo {
        Some(photo) => {
            egui::Image::new((photo.id(), Vec2::splat(side)))
                .corner_radius(side / 2.0)
                .paint_at(ui, rect);
        }
        None => {
            ui.painter()
                .circle_filled(rect.center(), side / 2.0, colors().selected);
            let initials: String = name
                .split_whitespace()
                .filter_map(|word| word.chars().next())
                .take(2)
                .flat_map(char::to_uppercase)
                .collect();
            let font = FontId::proportional(side * 0.38);
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                initials,
                font,
                colors().strong,
            );
        }
    }
}
