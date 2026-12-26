//! Campos, listas, interruptores y opciones para elegir.

use eframe::egui::{
    self, Align2, Button, Color32, Id, Margin, Response, Sense, Stroke, StrokeKind, TextEdit, Ui,
    WidgetInfo, accesskit::Role, pos2, vec2,
};

use super::{RADIUS, focus_ring, font_of, line, strong};
use crate::ui::theme::colors;

pub fn field(ui: &mut Ui, id: &'static str, text: &mut String, hint: &str) -> Response {
    ui.add(
        TextEdit::singleline(text)
            .id(Id::unique(id))
            .hint_text(hint)
            .text_color(colors().strong)
            .margin(Margin::symmetric(10, 7))
            .align(eframe::egui::Align2::LEFT_CENTER)
            .desired_width(f32::INFINITY),
    )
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
                .corner_radius(RADIUS);
            let response = ui.add(button);
            response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, *text));
            if response.clicked() && !on {
                chosen = Some(index);
            }
        }
    });
    chosen
}

/// Un interruptor. Cambia `on` cuando la persona lo pulsa.
pub fn switch(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(vec2(40.0, 22.0), Sense::click());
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
        .circle_filled(pos2(x, rect.center().y), radius - 5.0, dot);
    focus_ring(ui, rect.expand(3.0), &response);
    response
}

/// Una lista que se abre. `current` es lo que muestra cerrada.
pub fn select(
    ui: &mut Ui,
    id: &'static str,
    label: &str,
    current: &str,
    options: &[&str],
) -> Option<usize> {
    let mut chosen = None;
    let mut by_keyboard = false;
    let list = egui::ComboBox::from_id_salt(id)
        .width(ui.available_width())
        .selected_text(strong(current))
        .show_ui(ui, |ui| {
            for (index, text) in options.iter().enumerate() {
                if ui.selectable_label(*text == current, *text).clicked() {
                    by_keyboard = !ui.input(|input| input.pointer.any_click());
                    chosen = Some(index);
                }
            }
        })
        .response;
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
    let (rect, response) = ui.allocate_exact_size(vec2(width, 52.0), Sense::click());
    response.widget_info(|| {
        let label = format!("{text}. {detail}");
        WidgetInfo::selected(Role::RadioButton, true, on, label)
    });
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
    for (at, text, color) in [(8.0, text, colors().strong), (26.0, detail, colors().text)] {
        let text = line(ui, text, font_of(ui), color, room);
        painter.galley(rect.min + vec2(10.0, at), text, color);
    }
    response
}

/// Una opción entre varias, con su explicación.
pub fn option(ui: &mut Ui, on: bool, text: &str, detail: &str) -> Response {
    let size = vec2(ui.available_width(), 52.0);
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
    let left = rect.left() + 36.0;
    let font = font_of(ui);
    let at = |y| pos2(left, rect.top() + y);
    painter.text(
        at(18.0),
        Align2::LEFT_CENTER,
        text,
        font.clone(),
        colors().strong,
    );
    painter.text(at(36.0), Align2::LEFT_CENTER, detail, font, colors().text);
    response
}
