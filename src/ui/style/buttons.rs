//! Botones.

use eframe::egui::{
    Align, Button, Color32, Layout, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2,
    WidgetInfo, accesskit::Role, pos2, vec2,
};

use super::{ICON, RADIUS, focus_ring, font_of, line, strong};
use crate::ui::icons::Icon;
use crate::ui::theme::colors;

/// La acción principal de una pantalla. Hay una sola.
pub fn primary(ui: &mut Ui, enabled: bool, text: impl Into<String>) -> Response {
    let (fill, color, line) = if enabled {
        (colors().accent, colors().on_accent, Stroke::NONE)
    } else {
        (
            Color32::TRANSPARENT,
            colors().text,
            Stroke::new(1.0, colors().control_line),
        )
    };
    ui.add_enabled(
        enabled,
        Button::new(RichText::new(text).color(color))
            .fill(fill)
            .stroke(line)
            .corner_radius(RADIUS),
    )
}

pub fn secondary(ui: &mut Ui, text: impl Into<String>) -> Response {
    ui.add(
        Button::new(strong(text))
            .fill(colors().button)
            .corner_radius(RADIUS),
    )
}

/// Una acción que descarta o corta algo.
pub fn danger(ui: &mut Ui, text: impl Into<String>) -> Response {
    let text = RichText::new(text).color(colors().error);
    ui.add(
        Button::new(text)
            .fill(colors().button)
            .corner_radius(RADIUS),
    )
}

/// Un botón chico con un signo. `label` dice qué hace.
pub fn icon_button(ui: &mut Ui, sign: &str, label: &str) -> Response {
    let button = Button::new(strong(sign))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .corner_radius(RADIUS)
        .min_size(Vec2::splat(28.0));
    let response = ui.add(button).on_hover_text(label);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    response
}

/// Un botón de todo el ancho. El principal lleva el color de acento.
pub fn wide(
    ui: &mut Ui,
    is_primary: bool,
    icon: Option<Icon>,
    text: impl Into<String>,
) -> Response {
    let (background, color) = if is_primary {
        (colors().accent, colors().on_accent)
    } else {
        (colors().button, colors().strong)
    };
    let text = text.into();
    let size = vec2(ui.available_width(), 36.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, text.clone()));
    let painter = ui.painter();
    painter.rect_filled(rect, RADIUS, background);
    if response.hovered() || response.has_focus() {
        let line = Stroke::new(
            1.5,
            if is_primary {
                colors().strong
            } else {
                colors().accent
            },
        );
        painter.rect_stroke(rect, RADIUS, line, StrokeKind::Inside);
    }
    let text = line(ui, &text, font_of(ui), color, rect.width() - 40.0);
    let mark = if icon.is_some() { ICON + 8.0 } else { 0.0 };
    let left = rect.center().x - (text.size().x + mark) / 2.0;
    let middle = rect.center().y;
    if let Some(icon) = icon {
        let at = pos2(left + ICON / 2.0, middle);
        icon.paint(
            painter,
            Rect::from_center_size(at, Vec2::splat(ICON)),
            color,
        );
    }
    painter.galley(pos2(left + mark, middle - text.size().y / 2.0), text, color);
    response
}

/// Un botón sin fondo, para acciones menores.
pub fn quiet(ui: &mut Ui, text: impl Into<String>) -> Response {
    ui.add(
        Button::new(RichText::new(text).color(colors().text))
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::NONE)
            .corner_radius(RADIUS)
            .min_size(vec2(0.0, 26.0)),
    )
}

/// Un botón que muestra un ajuste y lleva a cambiarlo.
pub fn selector(ui: &mut Ui, name: &str, value: &str) -> Response {
    let font = font_of(ui);
    let name_text = line(ui, name, font.clone(), colors().text, 200.0);
    let room = (ui.available_width() - name_text.size().x - ICON - 36.0).clamp(60.0, 400.0);
    let value_text = line(ui, value, font, colors().strong, room);
    let gap = if name.is_empty() { 0.0 } else { 8.0 };
    let width = name_text.size().x + gap + value_text.size().x + ICON + 28.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, 32.0), Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| {
        WidgetInfo::labeled(
            Role::Button,
            enabled,
            format!("{name} {value}").trim().to_owned(),
        )
    });
    let border = if response.hovered() {
        colors().accent
    } else {
        colors().control_line
    };
    let painter = ui.painter();
    painter.rect_stroke(rect, RADIUS, Stroke::new(1.0, border), StrokeKind::Inside);
    focus_ring(ui, rect, &response);
    let middle = rect.center().y;
    let mut left = rect.left() + 10.0;
    let texts = [
        (name_text, colors().text, gap),
        (value_text, colors().strong, 8.0),
    ];
    for (text, color, gap) in texts {
        let size = text.size();
        painter.galley(pos2(left, middle - size.y / 2.0), text, color);
        left += size.x + gap;
    }
    let icon = Rect::from_center_size(pos2(left + ICON / 2.0, middle), Vec2::splat(ICON));
    Icon::Expand.paint(painter, icon, colors().text);
    response
}

/// El pie de una ventana: los botones, desde la derecha.
pub fn buttons(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    let size = vec2(ui.available_width(), ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), content);
}
