//! Controles de las pantallas de GitHub, según «Base visual» del diseño.

use eframe::egui::{
    self, Align2, Button, Color32, Context, CornerRadius, FontId, Frame, Id, Margin, Modal,
    ModalResponse, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, TextEdit,
    TextureHandle, Ui, Vec2, WidgetInfo, accesskit::Role, pos2, vec2,
};

use crate::theme::colors;

const RADIUS: CornerRadius = CornerRadius::same(6);
const ICON: f32 = 16.0;

/// Las medidas de lo que se dibuje después en `ui`. Los colores los pone `theme::apply`.
pub fn apply(ui: &mut Ui) {
    let spacing = ui.spacing_mut();
    spacing.item_spacing = vec2(8.0, 8.0);
    spacing.button_padding = vec2(12.0, 6.0);
    spacing.interact_size.y = 30.0;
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

pub fn title(ui: &mut Ui, text: impl Into<String>) {
    ui.label(RichText::new(text).size(20.0).color(colors().strong));
}

pub fn strong(text: impl Into<String>) -> RichText {
    RichText::new(text).color(colors().strong)
}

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

pub fn field(ui: &mut Ui, id: &'static str, text: &mut String, hint: &str) -> Response {
    ui.add(
        TextEdit::singleline(text)
            .id(Id::unique(id))
            .hint_text(hint)
            .text_color(colors().strong)
            .margin(Margin::symmetric(10, 7))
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

/// Una fila que se marca completa, con una nota a la derecha.
pub struct Row<'a> {
    pub height: f32,
    pub on: bool,
    pub enabled: bool,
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
        if self.on && self.enabled {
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

fn font_of(ui: &Ui) -> FontId {
    egui::TextStyle::Body.resolve(ui.style())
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

fn focus_ring(ui: &Ui, rect: Rect, response: &Response) {
    if response.has_focus() {
        let ring = Stroke::new(1.5, colors().accent);
        ui.painter()
            .rect_stroke(rect.shrink(1.0), 4.0, ring, StrokeKind::Inside);
    }
}

fn check(painter: &egui::Painter, rect: Rect, color: Color32) {
    let at = |x: f32, y: f32| rect.lerp_inside(vec2(x, y));
    let points = vec![at(0.2, 0.52), at(0.42, 0.75), at(0.82, 0.28)];
    painter.line(points, Stroke::new(1.8, color));
}

/// «Listo», para poner antes de un texto.
pub fn check_icon(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(ICON), Sense::hover());
    check(ui.painter(), rect, colors().ok);
}

/// «Falta» o «falló», para poner antes de un texto.
pub fn error_icon(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(ICON), Sense::hover());
    let stroke = Stroke::new(1.5, colors().error);
    ui.painter().circle_stroke(rect.center(), 6.0, stroke);
    let arm = |x: f32, y: f32| -> Pos2 { rect.center() + vec2(x, y) };
    ui.painter()
        .line_segment([arm(-2.2, -2.2), arm(2.2, 2.2)], stroke);
    ui.painter()
        .line_segment([arm(2.2, -2.2), arm(-2.2, 2.2)], stroke);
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

/// Un mensaje con su título, para los estados de una lista o de una operación.
pub fn message(ui: &mut Ui, title: impl Into<String>, detail: impl Into<String>) {
    ui.label(RichText::new(title).size(16.0).color(colors().strong));
    let detail = detail.into();
    if !detail.is_empty() {
        ui.label(detail);
    }
}
