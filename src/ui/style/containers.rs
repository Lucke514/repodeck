//! Ventanas, tarjetas y filas.

use eframe::egui::{
    Align, Align2, Color32, Context, FontId, Frame, Id, Layout, Margin, Modal, ModalResponse, Rect,
    Response, ScrollArea, Sense, Shadow, Shape, Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
    accesskit::Role, pos2, vec2,
};

use super::buttons::HEIGHT;
use super::{
    RADIUS, apply, check, focus_ring, font_of, scroll_in_margin, secondary, strong, warning_icon,
};
use crate::ui::theme::colors;

const MODAL_MARGIN: i8 = 24;

/// Lo que se desplaza a todo el ancho de una `modal`, con la barra en su margen.
pub fn scroll_in_modal<T>(ui: &mut Ui, area: ScrollArea, content: impl FnOnce(&mut Ui) -> T) -> T {
    let margin = vec2(f32::from(MODAL_MARGIN), 0.0);
    scroll_in_margin(ui, margin, area, content)
}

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
        .inner_margin(Margin::same(MODAL_MARGIN));
    Modal::new(Id::unique(id))
        .frame(frame)
        .backdrop_color(Color32::from_black_alpha(128))
        .show(ctx, |ui| {
            apply(ui);
            ui.set_width(width.min(ctx.content_rect().width() - 72.0));
            content(ui)
        })
}

/// Una ventana sobre la app que cuelga a `top` del borde de arriba y crece hacia abajo. El
/// contenido llega hasta sus bordes.
pub fn top_modal<T>(
    ctx: &Context,
    id: &'static str,
    width: f32,
    top: f32,
    content: impl FnOnce(&mut Ui) -> T,
) -> ModalResponse<T> {
    let id = Id::unique(id);
    Modal::new(id)
        .area(Modal::default_area(id).anchor(Align2::CENTER_TOP, vec2(0.0, top)))
        .frame(floating())
        .backdrop_color(Color32::from_black_alpha(128))
        .show(ctx, |ui| {
            apply(ui);
            ui.set_width(width.min(ctx.content_rect().width() - 32.0));
            content(ui)
        })
}

/// El marco de lo que flota sobre la pantalla, con su sombra.
pub fn floating() -> Frame {
    Frame::new()
        .fill(colors().card)
        .stroke(Stroke::new(1.0, colors().control_line))
        .corner_radius(10)
        .shadow(Shadow {
            offset: [6, 10],
            blur: 24,
            spread: 0,
            color: Color32::from_black_alpha(128),
        })
}

/// Una línea de lado a lado de la pantalla, aunque el contenido tenga margen.
pub fn rule_across(ui: &mut Ui) {
    ui.add_space(4.0);
    let y = ui.cursor().top();
    let stroke = Stroke::new(1.0, colors().line);
    ui.painter().hline(ui.clip_rect().x_range(), y, stroke);
    ui.add_space(4.0);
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
    notice_frame(color)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(strong(title));
            let detail = detail.into();
            if !detail.is_empty() {
                // Uno muy largo se desplaza, sin sacar los botones de la ventana.
                let room = ui.ctx().content_rect().height() * 0.3;
                let area = ScrollArea::vertical()
                    .id_salt("detalle del aviso")
                    .max_height(room);
                scroll_in_margin(ui, vec2(14.0, 0.0), area, |ui| ui.label(detail));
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

/// El aviso de algo que anda mal, con su ícono y sin botones.
pub fn warning_box(ui: &mut Ui, title: impl Into<String>, detail: impl Into<String>) {
    notice_frame(colors().warn).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            warning_icon(ui);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.label(strong(title));
                ui.label(detail.into());
            });
        });
    });
}

fn notice_frame(color: Color32) -> Frame {
    Frame::new()
        .fill(colors().card)
        .stroke(Stroke::new(1.0, color))
        .corner_radius(RADIUS)
        .inner_margin(Margin::symmetric(14, 10))
}

/// Una fila que se llena desde la derecha, como los botones al pie de una ventana.
pub fn trailing<T>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> T) -> T {
    let row = |ui: &mut Ui| {
        let layout = Layout::right_to_left(Align::Center);
        ui.with_layout(layout, content).inner
    };
    ui.horizontal(row).inner
}

/// La línea que separa dos filas, sin espacio propio.
pub fn rule(ui: &mut Ui) {
    let size = vec2(ui.available_width(), 1.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, 0.0, colors().line);
}

/// Un marco punteado, para el lugar donde todavía no hay nada.
pub fn blank(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    let frame = Frame::new().inner_margin(Margin::same(24)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        // Dentro de columnas justificadas, el texto se estiraría.
        ui.vertical(content);
    });
    let rect = frame.response.rect.shrink(0.5);
    let corners = [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
        rect.left_top(),
    ];
    let line = Stroke::new(1.0, colors().control_line);
    ui.painter()
        .extend(Shape::dashed_line(&corners, line, 4.0, 3.0));
}

/// Lo que hay a la izquierda y cómo agregar más a la derecha. Si no caben, uno bajo el otro.
pub fn beside<S>(
    ui: &mut Ui,
    state: &mut S,
    main: impl FnOnce(&mut Ui, &mut S),
    side: impl FnOnce(&mut Ui, &mut S),
) {
    const MAIN: f32 = 480.0;
    const SIDE: f32 = 280.0;
    const GAP: f32 = 24.0;
    let spare = ui.available_width() - MAIN - SIDE - GAP;
    if spare < 0.0 {
        main(ui, state);
        ui.add_space(16.0);
        card(ui, |ui| side(ui, state));
        return;
    }
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        ui.vertical(|ui| {
            apply(ui);
            ui.set_width((MAIN + spare / 2.0).floor());
            main(ui, state);
        });
        ui.vertical(|ui| {
            apply(ui);
            card(ui, |ui| side(ui, state));
        });
    });
}

/// Una fila de una lista: qué es a la izquierda y sus acciones a la derecha, que ocupan `room`.
/// Si no caben, van debajo.
pub fn entry<T>(
    ui: &mut Ui,
    room: f32,
    content: impl FnOnce(&mut Ui),
    actions: impl FnOnce(&mut Ui) -> T,
) -> T {
    const GAP: f32 = 16.0;
    let width = ui.available_width() - room - GAP;
    let content = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        content(ui);
    };
    if width < 200.0 {
        ui.scope(content);
        return ui.horizontal_wrapped(actions).inner;
    }
    let row = ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_width(width);
            // Lo que es más bajo que los botones queda centrado, con la medida del cuadro anterior.
            let id = ui.next_auto_id().with("alto");
            let height: f32 = ui.data(|data| data.get_temp(id)).unwrap_or(HEIGHT);
            ui.add_space(((HEIGHT - height) / 2.0).max(0.0));
            let used = ui.scope(content).response.rect.height();
            ui.data_mut(|data| data.insert_temp(id, used));
        });
        ui.add_space(GAP - ui.spacing().item_spacing.x);
        actions(ui)
    });
    row.inner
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
