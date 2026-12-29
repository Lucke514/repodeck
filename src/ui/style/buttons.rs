//! Botones.

use std::sync::Arc;

use eframe::egui::text::LayoutJob;
use eframe::egui::{
    Align, Button, Color32, FontId, Galley, Key, Layout, Painter, Popup, Rect, Response, RichText,
    Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, accesskit::Role, pos2, vec2,
};

use super::{ICON, RADIUS, check, focus_ring, font_of, line, strong};
use crate::ui::icons::Icon;
use crate::ui::theme::colors;

/// Alto de un botón, y de uno compacto.
pub const HEIGHT: f32 = 34.0;
const COMPACT: f32 = 26.0;
/// Lo que «…» suma al ancho de una fila de botones, con su espacio.
pub const MORE: f32 = HEIGHT + 8.0;

/// Dibuja un botón que solo muestra borde con el puntero encima o con el foco, y de qué color.
fn borderless(
    ui: &mut Ui,
    enabled: bool,
    line: Color32,
    height: f32,
    button: Button<'_>,
) -> Response {
    let before = ui.visuals().widgets.clone();
    let widgets = &mut ui.visuals_mut().widgets;
    widgets.inactive.bg_stroke = Stroke::NONE;
    for state in [&mut widgets.hovered, &mut widgets.active] {
        state.bg_stroke = Stroke::new(1.5, line);
    }
    let button = button.corner_radius(RADIUS).min_size(vec2(0.0, height));
    let response = ui.add_enabled(enabled, button);
    ui.visuals_mut().widgets = before;
    response
}

/// La acción principal de una pantalla. Hay una sola.
pub fn primary(ui: &mut Ui, enabled: bool, text: impl Into<String>) -> Response {
    primary_of(ui, enabled, text.into(), HEIGHT)
}

fn primary_of(ui: &mut Ui, enabled: bool, text: String, height: f32) -> Response {
    if enabled {
        let text = RichText::new(text).color(colors().on_accent);
        let button = Button::new(text).fill(colors().accent);
        return borderless(ui, true, colors().strong, height, button);
    }
    ui.add_enabled(
        false,
        Button::new(RichText::new(text).color(colors().text))
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::new(1.0, colors().control_line))
            .corner_radius(RADIUS)
            .min_size(vec2(0.0, height)),
    )
}

pub fn secondary(ui: &mut Ui, text: impl Into<String>) -> Response {
    secondary_of(ui, text.into(), HEIGHT)
}

fn secondary_of(ui: &mut Ui, text: String, height: f32) -> Response {
    let button = Button::new(strong(text)).fill(colors().button);
    borderless(ui, true, colors().accent, height, button)
}

/// El alto de los botones que van dentro de un texto, como los de un comentario.
pub const INLINE: f32 = 30.0;

/// Un botón principal y uno secundario de alto `INLINE`, en una fila que se llena desde la derecha.
/// Responde cuál se pulsó: el principal, el secundario o ninguno.
pub fn inline_pair(ui: &mut Ui, enabled: bool, main: String, other: String) -> (bool, bool) {
    ui.spacing_mut().interact_size.y = INLINE;
    let main = primary_of(ui, enabled, main, INLINE).clicked();
    (main, secondary_of(ui, other, INLINE).clicked())
}

/// Un botón secundario para agregar algo, con su signo.
pub fn add(ui: &mut Ui, text: impl Into<String>) -> Response {
    let text = text.into();
    let font = font_of(ui);
    let color = colors().strong;
    let shown = line(ui, &text, font, color, ui.available_width() - ICON - 36.0);
    let size = vec2(14.0 + ICON + 8.0 + shown.size().x + 14.0, HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, text.clone()));
    ui.painter().rect_filled(rect, RADIUS, colors().button);
    if response.hovered() || response.has_focus() {
        let lit = Stroke::new(1.5, colors().accent);
        ui.painter()
            .rect_stroke(rect, RADIUS, lit, StrokeKind::Inside);
    }
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    let middle = rect.center().y;
    let center = pos2(rect.left() + 14.0 + ICON / 2.0, middle);
    Icon::Add.paint(
        ui.painter(),
        Rect::from_center_size(center, Vec2::splat(ICON)),
        color,
    );
    let at = pos2(center.x + ICON / 2.0 + 8.0, middle - shown.size().y / 2.0);
    ui.painter().galley(at, shown, color);
    response
}

/// Una acción que descarta o corta algo.
pub fn danger(ui: &mut Ui, text: impl Into<String>) -> Response {
    let text = RichText::new(text).color(colors().error);
    let button = Button::new(text).fill(colors().button);
    borderless(ui, true, colors().accent, HEIGHT, button)
}

/// Un botón chico con borde y sin fondo, para algo al lado de un texto.
pub fn compact(ui: &mut Ui, text: impl Into<String>) -> Response {
    let padding = ui.spacing().button_padding;
    ui.spacing_mut().button_padding = vec2(9.0, 0.0);
    let response = ui.add(
        Button::new(strong(text))
            .fill(Color32::TRANSPARENT)
            .corner_radius(RADIUS)
            .min_size(vec2(0.0, COMPACT)),
    );
    ui.spacing_mut().button_padding = padding;
    response
}

/// Una acción al final de una línea de texto, sin borde ni fondo.
pub fn small(ui: &mut Ui, text: impl Into<String>) -> Response {
    let text = RichText::new(text).size(12.0).color(colors().text);
    let padding = ui.spacing().button_padding;
    ui.spacing_mut().button_padding = vec2(8.0, 0.0);
    let button = Button::new(text).fill(Color32::TRANSPARENT);
    let button = button.stroke(Stroke::NONE).corner_radius(4);
    let response = ui.add(button.min_size(vec2(0.0, 18.0)));
    ui.spacing_mut().button_padding = padding;
    focus_ring(ui, response.rect, &response);
    response
}

/// Una pestaña de una pantalla.
pub fn tab(ui: &mut Ui, on: bool, text: impl Into<String>) -> Response {
    let color = if on { colors().strong } else { colors().text };
    let button = Button::selectable(on, RichText::new(text).color(color));
    let button = button.corner_radius(RADIUS).min_size(vec2(0.0, 32.0));
    ui.add(button)
}

/// Lo que ocupan de ancho estos botones, uno al lado del otro.
pub fn width_of(ui: &Ui, texts: &[&str]) -> f32 {
    let spacing = ui.spacing();
    let (padding, gap) = (spacing.button_padding.x * 2.0, spacing.item_spacing.x);
    let widths = texts.iter().map(|text| {
        let text = line(ui, text, font_of(ui), colors().strong, f32::INFINITY);
        text.size().x.ceil() + padding + gap
    });
    (widths.sum::<f32>() - gap).max(0.0)
}

/// El botón «…» con un menú de acciones. Devuelve cuál se eligió. `label` dice de qué son.
pub fn more(ui: &mut Ui, label: &str, options: &[&str]) -> Option<usize> {
    let button = Icon::More.button(ui, label);
    let was_open = button.id.with("abierto");
    let before = ui.data(|data| data.get_temp::<bool>(was_open).unwrap_or(false));
    let mut chosen = None;
    let menu = Popup::menu(&button).show(|ui| {
        for (index, text) in options.iter().enumerate() {
            let option = ui.button(strong(*text));
            // Al abrirlo, el teclado queda en la primera.
            if !before && index == 0 {
                option.request_focus();
            }
            if option.clicked() {
                chosen = Some(index);
                ui.close();
            }
        }
    });
    ui.data_mut(|data| data.insert_temp(was_open, menu.is_some()));
    if menu.is_some() && ui.input(|input| input.key_pressed(Key::Escape)) || chosen.is_some() {
        button.request_focus();
    }
    chosen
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

/// Volver a lo anterior, al comienzo de un título. `label` dice adónde.
pub fn back(ui: &mut Ui, label: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(HEIGHT), Sense::click());
    ui.painter().rect_filled(rect, RADIUS, colors().button);
    Icon::Back.paint(ui.painter(), rect, colors().strong);
    let line = Stroke::new(1.5, colors().accent);
    if response.hovered() || response.has_focus() {
        let shape = rect.shrink(0.75);
        ui.painter()
            .rect_stroke(shape, RADIUS, line, StrokeKind::Middle);
    }
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    response.on_hover_text(label)
}

/// Un botón con borde y una casilla, para incluir algo o dejarlo fuera.
pub fn check_button(ui: &mut Ui, on: bool, text: &str) -> Response {
    let text = line(ui, text, font_of(ui), colors().strong, f32::INFINITY);
    let size = vec2(12.0 + ICON + 8.0 + text.size().x + 12.0, HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let lit = response.hovered() || response.has_focus();
    let (width, color) = match lit {
        true => (1.5, colors().accent),
        false => (1.0, colors().control_line),
    };
    let painter = ui.painter();
    let border = Stroke::new(width, color);
    painter.rect_stroke(rect.shrink(0.5), RADIUS, border, StrokeKind::Middle);
    let center = pos2(rect.left() + 12.0 + ICON / 2.0, rect.center().y);
    let mark = Rect::from_center_size(center, Vec2::splat(ICON));
    check_box(painter, mark, on);
    let at = pos2(mark.right() + 8.0, rect.center().y - text.size().y / 2.0);
    painter.galley(at, text, colors().strong);
    response
}

fn check_box(painter: &Painter, mark: Rect, on: bool) {
    if on {
        painter.rect_filled(mark, 3.0, colors().accent);
        check(painter, mark, colors().on_accent);
    } else {
        let line = Stroke::new(1.0, colors().control_line);
        painter.rect_stroke(mark.shrink(0.5), 3.0, line, StrokeKind::Middle);
    }
}

/// Una casilla con su texto, que puede traer letra de ancho fijo.
pub fn checkbox(ui: &mut Ui, on: bool, mut label: LayoutJob) -> Response {
    label.wrap.max_width = (ui.available_width() - ICON - 8.0).max(0.0);
    let name = label.text.clone();
    let text = ui.fonts_mut(|fonts| fonts.layout_job(label));
    let size = vec2(ICON + 8.0 + text.size().x, text.size().y.max(24.0));
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, on, name.clone()));
    let center = pos2(rect.left() + ICON / 2.0, rect.center().y);
    let mark = Rect::from_center_size(center, Vec2::splat(ICON));
    check_box(ui.painter(), mark, on);
    let at = pos2(mark.right() + 8.0, rect.center().y - text.size().y / 2.0);
    ui.painter().galley(at, text, colors().strong);
    focus_ring(ui, rect.expand(3.0), &response);
    response
}

/// Un valor de una lista, con su botón para quitarlo. `label` dice qué quita. Devuelve si se pulsó.
pub fn chip(ui: &mut Ui, value: &str, label: &str) -> bool {
    const BUTTON: f32 = 24.0;
    /// Lo que ocupa además del texto.
    const AROUND: f32 = 10.0 + 2.0 + BUTTON + 2.0;
    let font = FontId::monospace(13.0);
    // Uno largo se corta, para que el botón quede a la vista.
    let room = ui.max_rect().width() - AROUND;
    let text = line(ui, value, font, colors().strong, room);
    // Se reserva entero, para que una fila de estos pueda partir.
    let size = vec2(text.size().x + AROUND, 30.0);
    let (rect, whole) = ui.allocate_exact_size(size, Sense::hover());
    if text.elided {
        whole.on_hover_text(value);
    }
    let border = Stroke::new(1.0, colors().line);
    ui.painter()
        .rect(rect, RADIUS, colors().card, border, StrokeKind::Inside);
    let at = pos2(rect.left() + 10.0, rect.center().y - text.size().y / 2.0);
    ui.painter().galley(at, text, colors().strong);
    let center = pos2(rect.right() - 2.0 - BUTTON / 2.0, rect.center().y);
    let place = Rect::from_center_size(center, Vec2::splat(BUTTON));
    let response = ui.interact(place, ui.scope_id().with(label), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(place, RADIUS, colors().button);
    }
    focus_ring(ui, place, &response);
    Icon::Close.paint(ui.painter(), place, colors().text);
    response.on_hover_text(label).clicked()
}

/// Cómo se ve un botón de todo el ancho.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Look {
    Primary,
    Secondary,
    /// Con borde de acento y sin fondo, para lo que pasa por GitHub.
    Outlined,
    /// Con borde y el texto a la izquierda: una manera entre varias de hacer algo.
    Way,
}

/// Un botón de todo el ancho. El principal lleva el color de acento.
pub fn wide(
    ui: &mut Ui,
    is_primary: bool,
    icon: Option<Icon>,
    text: impl Into<String>,
) -> Response {
    let look = if is_primary {
        Look::Primary
    } else {
        Look::Secondary
    };
    full(ui, look, 36.0, icon, text.into())
}

/// Un botón de todo el ancho para conectar con GitHub o elegir repos de ahí.
pub fn github(ui: &mut Ui, text: impl Into<String>) -> Response {
    full(ui, Look::Outlined, 40.0, Some(Icon::Branch), text.into())
}

/// Una manera, entre varias, de agregar algo.
pub fn way(ui: &mut Ui, text: impl Into<String>) -> Response {
    full(ui, Look::Way, 40.0, None, text.into())
}

fn full(ui: &mut Ui, look: Look, height: f32, icon: Option<Icon>, text: String) -> Response {
    let (background, border, color) = match look {
        Look::Primary => (colors().accent, None, colors().on_accent),
        Look::Secondary => (colors().button, None, colors().strong),
        Look::Outlined => (Color32::TRANSPARENT, Some(colors().accent), colors().strong),
        Look::Way => (
            Color32::TRANSPARENT,
            Some(colors().control_line),
            colors().strong,
        ),
    };
    let size = vec2(ui.available_width(), height);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, text.clone()));
    let painter = ui.painter();
    painter.rect_filled(rect, RADIUS, background);
    let line_of = if response.hovered() || response.has_focus() {
        let lit = match look {
            Look::Primary | Look::Outlined => colors().strong,
            Look::Secondary | Look::Way => colors().accent,
        };
        Some(Stroke::new(1.5, lit))
    } else {
        border.map(|color| Stroke::new(1.0, color))
    };
    if let Some(line) = line_of {
        painter.rect_stroke(rect, RADIUS, line, StrokeKind::Inside);
    }
    let text = line(ui, &text, font_of(ui), color, rect.width() - 40.0);
    let mark = if icon.is_some() { ICON + 8.0 } else { 0.0 };
    let left = if look == Look::Way {
        rect.left() + 13.0
    } else {
        rect.center().x - (text.size().x + mark) / 2.0
    };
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

/// Los textos de un selector, cortados si no caben en `width`.
fn selector_texts(ui: &Ui, name: &str, value: &str, width: f32) -> [Arc<Galley>; 2] {
    let font = font_of(ui);
    let name = line(ui, name, font.clone(), colors().text, 200.0);
    let room = (width - name.size().x - ICON - 36.0).clamp(40.0, 400.0);
    [name, line(ui, value, font, colors().strong, room)]
}

/// Lo que ocupa un selector sin cortar su valor, y lo menos que puede ocupar.
pub fn selector_widths(ui: &Ui, name: &str, value: &str) -> [f32; 2] {
    [f32::INFINITY, 0.0].map(|room| {
        let texts = selector_texts(ui, name, value, room);
        texts.iter().map(|text| text.size().x).sum::<f32>() + ICON + 36.0
    })
}

/// Un botón que muestra un ajuste y lleva a cambiarlo.
pub fn selector(ui: &mut Ui, name: &str, value: &str) -> Response {
    let gap = if name.is_empty() { 0.0 } else { 8.0 };
    let [name_text, value_text] = selector_texts(ui, name, value, ui.available_width());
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
    let size = vec2(ui.available_width(), HEIGHT);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), content);
}
