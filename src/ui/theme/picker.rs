//! Las opciones de tema, cada una pintada con sus propios colores.

use eframe::egui::{
    Align2, FontId, Response, Sense, Stroke, StrokeKind, Ui, WidgetInfo, accesskit::Role, pos2,
    vec2,
};
use rust_i18n::t;

use super::{Theme, colors, current};
use crate::ui::style;

const HEIGHT: f32 = 48.0;
const GAP: f32 = 8.0;
/// Con menos ancho que esto por opción, los nombres no caben.
const NARROWEST: f32 = 128.0;

/// Muestra los temas y devuelve el que la persona elige.
pub fn show(ui: &mut Ui) -> Option<Theme> {
    let mut chosen = None;
    ui.label(style::strong(t!("theme.label")));
    let width = ui.available_width();
    let columns = (1..=3)
        .rev()
        .find(|&n| (width + GAP) / n as f32 - GAP >= NARROWEST)
        .unwrap_or(1);
    let each = (width + GAP) / columns as f32 - GAP;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        for row in Theme::ALL.chunks(columns) {
            ui.horizontal(|ui| {
                for &theme in row {
                    if option(ui, theme, each).clicked() {
                        chosen = Some(theme);
                    }
                }
            });
        }
    });
    chosen
}

fn option(ui: &mut Ui, theme: Theme, width: f32) -> Response {
    let on = theme == current();
    let (rect, response) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, theme.name()));
    let own = theme.colors();
    let line = if on || response.hovered() {
        colors().accent
    } else {
        colors().control_line
    };
    let painter = ui.painter_at(rect.expand(3.0));
    let stroke = Stroke::new(if on { 2.0 } else { 1.0 }, line);
    painter.rect(rect, 8.0, own.panel, stroke, StrokeKind::Inside);
    for (index, color) in [own.accent, own.brand, own.ok, own.error]
        .into_iter()
        .enumerate()
    {
        let x = rect.left() + 15.0 + 14.0 * index as f32;
        painter.circle_filled(pos2(x, rect.top() + 15.0), 5.0, color);
    }
    let name = pos2(rect.left() + 10.0, rect.bottom() - 8.0);
    let font = FontId::proportional(13.0);
    painter.text(name, Align2::LEFT_BOTTOM, theme.name(), font, own.strong);
    if on {
        // El borde solo se distingue por el color: la marca dice lo mismo sin él.
        let mark = eframe::egui::Rect::from_center_size(
            pos2(rect.right() - 16.0, rect.top() + 15.0),
            vec2(14.0, 14.0),
        );
        style::check(&painter, mark, own.strong);
    }
    style::focus_ring(ui, rect.expand(2.0), &response);
    response
}
