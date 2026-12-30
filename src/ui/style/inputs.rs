//! Campos, listas, interruptores y opciones para elegir.

use std::fmt::Debug;
use std::hash::Hash;

use eframe::egui::{
    Align, Align2, Button, Color32, ComboBox, FontId, Frame, Id, Layout, Margin,
    PopupCloseBehavior, Response, Sense, Stroke, StrokeKind, TextEdit, Ui, WidgetInfo,
    accesskit::Role, pos2, vec2,
};

use super::{RADIUS, focus_ring, font_of, line, strong};
use crate::ui::icons::Icon;
use crate::ui::theme::colors;

pub fn field(ui: &mut Ui, id: impl Hash + Debug, text: &mut String, hint: &str) -> Response {
    ui.add(single_line(id, text, hint))
}

/// Un campo para un comando, en letra de ancho fijo.
pub fn code_field(ui: &mut Ui, id: impl Hash + Debug, text: &mut String, hint: &str) -> Response {
    ui.add(single_line(id, text, hint).font(FontId::monospace(13.0)))
}

fn single_line<'a>(id: impl Hash + Debug, text: &'a mut String, hint: &str) -> TextEdit<'a> {
    TextEdit::singleline(text)
        .id(Id::unique(id))
        .hint_text(hint.to_owned())
        .text_color(colors().strong)
        .margin(Margin::symmetric(12, 11))
        .align(Align2::LEFT_CENTER)
        .desired_width(f32::INFINITY)
}

/// Un campo de varias líneas, de al menos `height`, que crece con lo escrito. Tab sale de él.
pub fn text_area(ui: &mut Ui, id: Id, text: &mut String, height: f32) -> Response {
    let edit = TextEdit::multiline(text)
        .id(id)
        .text_color(colors().strong)
        .margin(Margin::symmetric(12, 8))
        .desired_rows(1)
        .min_size(vec2(0.0, height))
        .lock_focus(false)
        .desired_width(f32::INFINITY);
    ui.add(edit)
}

/// Un campo con su nombre arriba.
pub fn labeled_field(
    ui: &mut Ui,
    id: &'static str,
    label: impl Into<String>,
    text: &mut String,
    hint: &str,
) -> Response {
    let label = ui.label(strong(label));
    field(ui, id, text, hint).labelled_by(label.id)
}

/// Unas pocas opciones a la vista, con una marcada. Devuelve la que la persona elige.
pub fn choices(ui: &mut Ui, options: &[&str], current: Option<usize>) -> Option<usize> {
    choices_of(ui, options, current, 34.0)
}

/// Lo mismo que `choices`, para acompañar a un campo sin competir con él.
pub fn small_choices(ui: &mut Ui, options: &[&str], current: Option<usize>) -> Option<usize> {
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = vec2(9.0, 0.0);
        ui.spacing_mut().interact_size.y = 26.0;
        choices_of(ui, options, current, 26.0)
    })
    .inner
}

fn choices_of(ui: &mut Ui, options: &[&str], current: Option<usize>, height: f32) -> Option<usize> {
    let mut chosen = None;
    // En una fila que parte por la derecha, el orden que se lee sigue siendo el mismo.
    let backwards = ui.layout().prefer_right_to_left();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for index in 0..options.len() {
            let index = if backwards {
                options.len() - 1 - index
            } else {
                index
            };
            let text = &options[index];
            let on = current == Some(index);
            let (fill, line) = if on {
                (colors().selected, colors().accent)
            } else {
                (Color32::TRANSPARENT, colors().control_line)
            };
            let button = Button::new(strong(*text))
                .fill(fill)
                .stroke(Stroke::new(1.0, line))
                .corner_radius(RADIUS)
                .min_size(vec2(0.0, height));
            let response = ui.add(button);
            response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, *text));
            if response.clicked() && !on {
                chosen = Some(index);
            }
        }
    });
    chosen
}

/// El espacio a cada lado del texto de una de las opciones de `segmented`.
const SEGMENT_PADDING: f32 = 12.0;

/// Lo que ocupan las opciones de `segmented`, sin su borde.
fn segments_width(ui: &Ui, options: &[&str]) -> f32 {
    let font = font_of(ui);
    let width = |text: &&str| {
        line(ui, text, font.clone(), colors().strong, f32::INFINITY)
            .size()
            .x
    };
    let texts: f32 = options.iter().map(width).map(f32::ceil).sum();
    let gaps = 2.0 * options.len().saturating_sub(1) as f32;
    texts + gaps + 2.0 * SEGMENT_PADDING * options.len() as f32
}

/// Lo que ocupa `segmented` con estas opciones.
pub fn segmented_width(ui: &Ui, options: &[&str]) -> f32 {
    // El borde y su margen, a cada lado.
    segments_width(ui, options) + 6.0
}

/// Pocas opciones dentro de un mismo borde, con una marcada. Devuelve la que la persona elige.
pub fn segmented(
    ui: &mut Ui,
    options: &[&str],
    current: Option<usize>,
    height: f32,
) -> Option<usize> {
    let mut chosen = None;
    let size = vec2(segments_width(ui, options), height);
    Frame::new()
        .stroke(Stroke::new(1.0, colors().control_line))
        .corner_radius(8)
        .inner_margin(Margin::same(2))
        .show(ui, |ui| {
            // El orden no depende de hacia dónde se llena la fila que lo contiene.
            let row = Layout::left_to_right(Align::Center);
            ui.allocate_ui_with_layout(size, row, |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.spacing_mut().interact_size.y = 0.0;
                ui.spacing_mut().button_padding = vec2(SEGMENT_PADDING, 0.0);
                for (index, text) in options.iter().enumerate() {
                    let on = current == Some(index);
                    let button = Button::selectable(on, strong(*text));
                    let button = button.corner_radius(RADIUS).min_size(vec2(0.0, height));
                    let response = ui.add(button);
                    response
                        .widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, *text));
                    if response.clicked() && !on {
                        chosen = Some(index);
                    }
                }
            });
        });
    chosen
}

/// Un interruptor. Cambia `on` cuando la persona lo pulsa.
pub fn switch(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(vec2(44.0, 24.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response.widget_info(|| WidgetInfo::selected(Role::Switch, true, *on, label));
    let (fill, line, dot) = if *on {
        (colors().accent, colors().accent, colors().on_accent)
    } else {
        (Color32::TRANSPARENT, colors().control_line, colors().text)
    };
    let radius = rect.height() / 2.0;
    let stroke = Stroke::new(1.0, line);
    ui.painter()
        .rect(rect, radius, fill, stroke, StrokeKind::Inside);
    let x = if *on {
        rect.right() - radius
    } else {
        rect.left() + radius
    };
    ui.painter()
        .circle_filled(pos2(x, rect.center().y), radius - 4.0, dot);
    focus_ring(ui, rect.expand(3.0), &response);
    response
}

/// Cómo se ve una lista cerrada.
#[derive(Clone, Copy)]
pub enum Closed {
    /// Un campo de este ancho.
    Field(f32),
    /// Un campo con varias cosas para elegir: sigue abierto hasta que se pulse afuera.
    Several(f32),
    /// Un botón, para un ajuste de toda la app.
    Button,
}

/// Una lista que se abre, con `options` adentro. `current` es lo que muestra cerrada.
pub fn list(
    ui: &mut Ui,
    id: &str,
    look: Closed,
    current: impl Into<String>,
    options: impl FnOnce(&mut Ui),
) -> Response {
    let before = ui.style().clone();
    let style = ui.style_mut();
    let closed = &mut style.visuals.widgets.inactive;
    let height = match look {
        Closed::Field(_) | Closed::Several(_) => {
            closed.weak_bg_fill = colors().field;
            closed.bg_fill = colors().field;
            36.0
        }
        Closed::Button => {
            closed.bg_stroke = Stroke::NONE;
            34.0
        }
    };
    style.spacing.interact_size.y = height;
    style.spacing.button_padding.x = 12.0;
    let mut list = ComboBox::from_id_salt(id)
        .selected_text(strong(current))
        .icon(|ui, rect, _, _| Icon::Expand.paint(ui.painter(), rect, colors().text));
    if let Closed::Field(width) | Closed::Several(width) = look {
        list = list.width(width).truncate();
    }
    if matches!(look, Closed::Several(_)) {
        list = list
            .height(520.0)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside);
    }
    let inside = before.clone();
    let show = |ui: &mut Ui| {
        let shown = list.show_ui(ui, |ui| {
            ui.set_style(inside);
            options(ui);
        });
        shown.response
    };
    let response = match look {
        // Un texto largo se corta en el ancho pedido: sin esto usa todo el que haya.
        Closed::Field(width) | Closed::Several(width) => {
            let within = |ui: &mut Ui| {
                ui.set_max_width(width.min(ui.available_width()));
                show(ui)
            };
            ui.scope(within).inner
        }
        Closed::Button => show(ui),
    };
    ui.set_style(before);
    response
}

/// Una lista de textos del ancho que haya. Devuelve cuál elige la persona.
pub fn select(
    ui: &mut Ui,
    id: &'static str,
    label: &str,
    current: &str,
    options: &[&str],
) -> Option<usize> {
    let mut chosen = None;
    let mut by_keyboard = false;
    let closed = Closed::Field(ui.available_width());
    let list = list(ui, id, closed, current, |ui| {
        for (index, text) in options.iter().enumerate() {
            if ui.selectable_label(*text == current, *text).clicked() {
                by_keyboard = !ui.input(|input| input.pointer.any_click());
                chosen = Some(index);
            }
        }
    });
    list.widget_info(|| {
        let mut info = WidgetInfo::labeled(Role::ComboBox, true, label);
        info.current_text_value = Some(current.to_owned());
        info
    });
    if by_keyboard {
        // La opción desaparece con la lista, y el foco no puede quedar en nada.
        list.request_focus();
    }
    chosen
}

/// Una opción con su explicación, del ancho pedido.
pub fn choice_card(ui: &mut Ui, width: f32, on: bool, text: &str, detail: &str) -> Response {
    let label = match detail {
        "" => text.to_owned(),
        _ => format!("{text}. {detail}"),
    };
    card_of(ui, width, (on, true), (text, detail), label)
}

/// Una opción con su estado debajo. La que no se puede elegir se ve atenuada.
pub fn state_card(
    ui: &mut Ui,
    width: f32,
    on: bool,
    enabled: bool,
    text: &str,
    state: &str,
) -> Response {
    let label = format!("{text}, {state}");
    card_of(ui, width, (on, enabled), (text, state), label)
}

fn card_of(
    ui: &mut Ui,
    width: f32,
    (on, enabled): (bool, bool),
    (text, detail): (&str, &str),
    label: String,
) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(width, 52.0), sense);
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, enabled, on, label.clone()));
    let (background, border) = if on {
        (colors().selected, colors().accent)
    } else {
        (Color32::TRANSPARENT, colors().control_line)
    };
    let painter = ui.painter();
    painter.rect(
        rect,
        RADIUS,
        background,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    focus_ring(ui, rect, &response);
    let room = width - 20.0;
    let title = if enabled {
        colors().strong
    } else {
        colors().text
    };
    for (at, text, color) in [(8.0, text, title), (26.0, detail, colors().text)] {
        let text = line(ui, text, font_of(ui), color, room);
        painter.galley(rect.min + vec2(10.0, at), text, color);
    }
    response
}

/// Una opción entre varias, con su explicación.
pub fn option(ui: &mut Ui, on: bool, text: &str, detail: &str) -> Response {
    const LEFT: f32 = 36.0;
    let width = ui.available_width();
    let room = width - LEFT - 12.0;
    let detail = detail.to_owned();
    let detail = ui
        .painter()
        .layout(detail, font_of(ui), colors().text, room);
    let size = vec2(width, 27.0 + detail.size().y + 9.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, text));
    let painter = ui.painter_at(rect);
    let line = if on {
        colors().accent
    } else {
        colors().control_line
    };
    painter.rect_stroke(rect, 6.0, Stroke::new(1.0, line), StrokeKind::Inside);
    focus_ring(ui, rect, &response);
    let dot = pos2(rect.left() + 20.0, rect.top() + 18.0);
    painter.circle_stroke(dot, 6.5, Stroke::new(1.4, colors().text));
    if on {
        painter.circle_filled(dot, 3.5, colors().accent);
    }
    let left = rect.left() + LEFT;
    let title = pos2(left, rect.top() + 18.0);
    let font = font_of(ui);
    painter.text(title, Align2::LEFT_CENTER, text, font, colors().strong);
    painter.galley(pos2(left, rect.top() + 27.0), detail, colors().text);
    response
}
