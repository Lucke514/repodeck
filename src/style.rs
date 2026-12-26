//! Colores y controles de las pantallas de GitHub, según «Base visual» del diseño.

use eframe::egui::{
    self, Align2, Button, Color32, Context, CornerRadius, FontId, Frame, Id, Margin, Modal,
    ModalResponse, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, TextEdit,
    TextureHandle, Ui, Vec2, WidgetInfo, accesskit::Role, pos2, vec2,
};

pub const PANEL: Color32 = Color32::from_rgb(0x3c, 0x3f, 0x41);
pub const CARD: Color32 = Color32::from_rgb(0x2b, 0x2b, 0x2b);
const FIELD: Color32 = Color32::from_rgb(0x45, 0x49, 0x4a);
const BUTTON: Color32 = Color32::from_rgb(0x4c, 0x50, 0x52);
pub const LINE: Color32 = Color32::from_rgb(0x5e, 0x60, 0x60);
const CONTROL_LINE: Color32 = Color32::from_rgb(0x8b, 0x99, 0x9f);
pub const TEXT: Color32 = Color32::from_rgb(0xbb, 0xbb, 0xbb);
pub const STRONG: Color32 = Color32::WHITE;
pub const ACCENT: Color32 = Color32::from_rgb(0x73, 0xad, 0xf7);
const SELECTED: Color32 = Color32::from_rgb(0x36, 0x58, 0x80);
pub const BRAND: Color32 = Color32::from_rgb(0xda, 0x9e, 0x6b);
pub const OK: Color32 = Color32::from_rgb(0x4f, 0xc4, 0x14);
pub const WARN: Color32 = Color32::from_rgb(0xe5, 0xbf, 0x00);
pub const ERROR: Color32 = Color32::from_rgb(0xff, 0x86, 0x83);

const RADIUS: CornerRadius = CornerRadius::same(6);
const ICON: f32 = 16.0;

/// Viste con estos colores todo lo que se dibuje después en `ui`.
pub fn apply(ui: &mut Ui) {
    let visuals = ui.visuals_mut();
    visuals.override_text_color = Some(TEXT);
    visuals.weak_text_color = Some(TEXT);
    visuals.hyperlink_color = ACCENT;
    visuals.panel_fill = PANEL;
    visuals.window_fill = CARD;
    visuals.window_stroke = Stroke::new(1.0, LINE);
    visuals.extreme_bg_color = FIELD;
    visuals.selection.bg_fill = SELECTED;
    visuals.selection.stroke = Stroke::new(1.0, ACCENT);
    let widgets = &mut visuals.widgets;
    widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    for (state, fill, line) in [
        (&mut widgets.inactive, BUTTON, CONTROL_LINE),
        (&mut widgets.hovered, FIELD, ACCENT),
        (&mut widgets.active, SELECTED, ACCENT),
        (&mut widgets.open, FIELD, ACCENT),
    ] {
        state.weak_bg_fill = fill;
        state.bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0, line);
        state.fg_stroke = Stroke::new(1.0, STRONG);
        state.corner_radius = RADIUS;
        state.expansion = 0.0;
    }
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
        .fill(CARD)
        .stroke(Stroke::new(1.0, LINE))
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
    ui.label(RichText::new(text).size(20.0).color(STRONG));
}

pub fn strong(text: impl Into<String>) -> RichText {
    RichText::new(text).color(STRONG)
}

/// La acción principal de una pantalla. Hay una sola.
pub fn primary(ui: &mut Ui, enabled: bool, text: impl Into<String>) -> Response {
    let (fill, color, line) = if enabled {
        (ACCENT, Color32::BLACK, Stroke::NONE)
    } else {
        (Color32::TRANSPARENT, TEXT, Stroke::new(1.0, CONTROL_LINE))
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
    ui.add(Button::new(strong(text)).fill(BUTTON).corner_radius(RADIUS))
}

pub fn field(ui: &mut Ui, id: &'static str, text: &mut String, hint: &str) -> Response {
    ui.add(
        TextEdit::singleline(text)
            .id(Id::unique(id))
            .hint_text(hint)
            .text_color(STRONG)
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
            painter.rect_filled(rect, 0.0, SELECTED);
        }
        focus_ring(ui, rect, &response);
        let middle = rect.center().y;
        let box_rect = Rect::from_center_size(pos2(rect.left() + 20.0, middle), Vec2::splat(14.0));
        painter.rect_stroke(box_rect, 2.0, Stroke::new(1.4, TEXT), StrokeKind::Inside);
        if self.on {
            check(&painter, box_rect.shrink(1.0), ACCENT);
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
        let prefix = names.text(start, Align2::LEFT_CENTER, self.prefix, font.clone(), TEXT);
        let color = if self.enabled { STRONG } else { TEXT };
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
    let line = if on { ACCENT } else { CONTROL_LINE };
    painter.rect_stroke(rect, 6.0, Stroke::new(1.0, line), StrokeKind::Inside);
    focus_ring(ui, rect, &response);
    let dot = pos2(rect.left() + 20.0, rect.top() + 18.0);
    painter.circle_stroke(dot, 6.5, Stroke::new(1.4, TEXT));
    if on {
        painter.circle_filled(dot, 3.5, ACCENT);
    }
    let left = rect.left() + 36.0;
    let font = font_of(ui);
    let at = |y| pos2(left, rect.top() + y);
    painter.text(at(18.0), Align2::LEFT_CENTER, text, font.clone(), STRONG);
    painter.text(at(36.0), Align2::LEFT_CENTER, detail, font, TEXT);
    response
}

fn focus_ring(ui: &Ui, rect: Rect, response: &Response) {
    if response.has_focus() {
        let ring = Stroke::new(1.5, ACCENT);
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
    check(ui.painter(), rect, OK);
}

/// «Falta» o «falló», para poner antes de un texto.
pub fn error_icon(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(ICON), Sense::hover());
    let stroke = Stroke::new(1.5, ERROR);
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
                .circle_filled(rect.center(), side / 2.0, SELECTED);
            let initials: String = name
                .split_whitespace()
                .filter_map(|word| word.chars().next())
                .take(2)
                .flat_map(char::to_uppercase)
                .collect();
            let font = FontId::proportional(side * 0.38);
            ui.painter()
                .text(rect.center(), Align2::CENTER_CENTER, initials, font, STRONG);
        }
    }
}

/// Un mensaje con su título, para los estados de una lista o de una operación.
pub fn message(ui: &mut Ui, title: impl Into<String>, detail: impl Into<String>) {
    ui.label(RichText::new(title).size(16.0).color(STRONG));
    let detail = detail.into();
    if !detail.is_empty() {
        ui.label(detail);
    }
}
