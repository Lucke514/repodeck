//! Ventanas, tarjetas y filas.

use eframe::egui::{
    Align, Align2, Color32, Context, FontId, Frame, Id, Layout, Margin, Modal, ModalResponse, Rect,
    Response, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, accesskit::Role, pos2, vec2,
};

use super::{RADIUS, apply, check, focus_ring, font_of, secondary, strong};
use crate::ui::theme::colors;

/// Una ventana sobre la app, del ancho pedido o lo que quepa.
pub fn modal<T>(
    ctx: &Context,
    id: &'static str,
    width: f32,
    content: impl FnOnce(&mut Ui) -> T,
) -> ModalResponse<T> {
    let frame = Frame::new()
        .fill(colors().card)
        .stroke(Stroke::new(1.0, colors().line))
        .corner_radius(10)
        .inner_margin(Margin::same(20));
    Modal::new(Id::unique(id))
        .frame(frame)
        .backdrop_color(Color32::from_black_alpha(128))
        .show(ctx, |ui| {
            apply(ui);
            ui.set_width(width.min(ctx.content_rect().width() - 72.0));
            content(ui)
        })
}

pub fn card<T>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> T) -> T {
    Frame::new()
        .fill(colors().card)
        .stroke(Stroke::new(1.0, colors().line))
        .corner_radius(10)
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui)
        })
        .inner
}

/// Algo que la persona tiene que saber, con lo que puede hacer al respecto. Devuelve cuál de los
/// botones pulsó.
pub fn notice(
    ui: &mut Ui,
    color: Color32,
    title: impl Into<String>,
    detail: impl Into<String>,
    buttons: &[&str],
) -> Option<usize> {
    Frame::new()
        .fill(colors().card)
        .stroke(Stroke::new(1.0, color))
        .corner_radius(RADIUS)
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(strong(title));
            let detail = detail.into();
            if !detail.is_empty() {
                ui.label(detail);
            }
            let mut pressed = None;
            if !buttons.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    for (index, text) in buttons.iter().enumerate() {
                        if secondary(ui, *text).clicked() {
                            pressed = Some(index);
                        }
                    }
                });
            }
            pressed
        })
        .inner
}

/// Una fila que se llena desde la derecha, como los botones al pie de una ventana.
pub fn trailing<T>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> T) -> T {
    let row = |ui: &mut Ui| {
        let layout = Layout::right_to_left(Align::Center);
        ui.with_layout(layout, content).inner
    };
    ui.horizontal(row).inner
}

/// Una fila que se marca completa, con una nota a la derecha.
pub struct Row<'a> {
    pub height: f32,
    pub on: bool,
    pub enabled: bool,
    /// Colorear la fila marcada. Sirve cuando lo normal es que haya pocas.
    pub highlight: bool,
    /// La parte del texto que va atenuada, al comienzo.
    pub prefix: &'a str,
    pub text: &'a str,
    pub note: &'a str,
    pub note_color: Color32,
    pub monospace: bool,
}

impl Row<'_> {
    pub fn show(&self, ui: &mut Ui) -> Response {
        let sense = if self.enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let size = vec2(ui.available_width(), self.height);
        let (rect, response) = ui.allocate_exact_size(size, sense);
        let label = format!("{}{}", self.prefix, self.text);
        response.widget_info(|| {
            WidgetInfo::selected(Role::CheckBox, self.enabled, self.on, label.clone())
        });
        if response.gained_focus() {
            response.scroll_to_me(None);
        }
        if !ui.is_rect_visible(rect) {
            return response;
        }
        let painter = ui.painter_at(rect);
        if self.on && self.highlight {
            painter.rect_filled(rect, 0.0, colors().selected);
        }
        focus_ring(ui, rect, &response);
        let middle = rect.center().y;
        let box_rect = Rect::from_center_size(pos2(rect.left() + 20.0, middle), Vec2::splat(14.0));
        painter.rect_stroke(
            box_rect,
            2.0,
            Stroke::new(1.4, colors().text),
            StrokeKind::Inside,
        );
        if self.on {
            check(&painter, box_rect.shrink(1.0), colors().accent);
        }
        let font = if self.monospace {
            FontId::monospace(13.0)
        } else {
            FontId::proportional(14.0)
        };
        let note = painter.layout_no_wrap(self.note.to_owned(), font_of(ui), self.note_color);
        let note_at = pos2(
            rect.right() - 12.0 - note.size().x,
            middle - note.size().y / 2.0,
        );
        // Un nombre largo se corta antes de la nota.
        let names = painter.with_clip_rect(Rect::from_min_max(
            rect.min,
            pos2(note_at.x - 10.0, rect.max.y),
        ));
        painter.galley(note_at, note, self.note_color);
        let start = pos2(rect.left() + 38.0, middle);
        let prefix = names.text(
            start,
            Align2::LEFT_CENTER,
            self.prefix,
            font.clone(),
            colors().text,
        );
        let color = if self.enabled {
            colors().strong
        } else {
            colors().text
        };
        names.text(
            pos2(prefix.right(), middle),
            Align2::LEFT_CENTER,
            self.text,
            font,
            color,
        );
        response
    }
}
