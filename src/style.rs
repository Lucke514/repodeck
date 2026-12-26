//! Colores y controles de las pantallas, según «Base visual» del diseño.

use std::collections::BTreeSet;

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    self, Align2, Button, Color32, Context, CornerRadius, FontId, Frame, Id, Margin, Modal,
    ModalResponse, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, TextEdit,
    TextureHandle, Ui, Vec2, WidgetInfo, accesskit::Role, pos2, vec2,
};

use crate::diff::{Change, Line};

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
/// El fondo de lo que se acaba de agregar.
const ADDED: Color32 = Color32::from_rgb(0x29, 0x44, 0x36);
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

/// El título de una sección.
pub fn heading(ui: &mut Ui, text: impl Into<String>) -> Response {
    ui.label(RichText::new(text).size(18.0).color(STRONG))
}

pub fn code(text: impl Into<String>) -> RichText {
    RichText::new(text).monospace().size(13.0).color(STRONG)
}

/// Una acción que descarta o corta algo.
pub fn danger(ui: &mut Ui, text: impl Into<String>) -> Response {
    let text = RichText::new(text).color(ERROR);
    ui.add(Button::new(text).fill(BUTTON).corner_radius(RADIUS))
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

pub fn card<T>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> T) -> T {
    Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, LINE))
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
        .fill(CARD)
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
                (SELECTED, ACCENT)
            } else {
                (Color32::TRANSPARENT, CONTROL_LINE)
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
        (ACCENT, ACCENT, Color32::BLACK)
    } else {
        (Color32::TRANSPARENT, CONTROL_LINE, TEXT)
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

/// Un texto largo en un máximo de líneas. Completo al pasar el puntero.
pub fn brief(ui: &mut Ui, text: &str, rows: usize) {
    let font = font_of(ui);
    let mut job = LayoutJob::simple(text.to_owned(), font, TEXT, ui.available_width());
    job.wrap.max_rows = rows;
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let is_cut = galley.elided;
    let label = ui.label(galley);
    if is_cut {
        label.on_hover_text(text);
    }
}

/// El fondo de lo que va en letra de ancho fijo: un archivo, un comando, un cambio.
pub fn code_block<T>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> T) -> T {
    Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(RADIUS)
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.0;
            content(ui)
        })
        .inner
}

/// Un archivo completo, con un alto máximo.
pub fn file_view(ui: &mut Ui, id: &str, text: &str, height: f32) {
    marked_file(ui, id, text, &BTreeSet::new(), height);
}

/// Un archivo con algunas líneas marcadas, contadas desde 1.
pub fn marked_file(ui: &mut Ui, id: &str, text: &str, marked: &BTreeSet<usize>, height: f32) {
    code_block(ui, |ui| {
        egui::ScrollArea::both()
            .id_salt(id)
            .max_height(height)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                let mut job = LayoutJob::default();
                for (index, line) in text.split_inclusive('\n').enumerate() {
                    let mut format = TextFormat::simple(FontId::monospace(13.0), TEXT);
                    if marked.contains(&(index + 1)) {
                        format.background = ADDED;
                        format.color = STRONG;
                    }
                    job.append(line, 0.0, format);
                }
                ui.add(egui::Label::new(job).extend().selectable(true));
            });
    });
}

/// Las líneas agregadas y quitadas. El signo dice lo mismo que el color.
pub fn diff_view(ui: &mut Ui, id: &str, lines: &[Line], height: f32) {
    code_block(ui, |ui| {
        egui::ScrollArea::both()
            .id_salt(id)
            .max_height(height)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                let mut before = 0;
                for line in lines {
                    if line.change != Change::Removed {
                        if before > 0 && line.number > before + 1 {
                            ui.label("…");
                        }
                        before = line.number;
                    }
                    let (sign, color) = match line.change {
                        Change::Same => (' ', TEXT),
                        Change::Added => ('+', OK),
                        Change::Removed => ('-', ERROR),
                    };
                    let text = format!("{:>4} {sign} {}", line.number, line.text);
                    let text = RichText::new(text).monospace().size(13.0).color(color);
                    ui.add(egui::Label::new(text).extend());
                }
            });
    });
}

/// Markdown con color, para editarlo: `@archivo` en verde y el código en amarillo.
pub fn markdown(text: &str) -> LayoutJob {
    let font = FontId::monospace(13.0);
    let mut job = LayoutJob::default();
    let mut add = |text: &str, color| {
        let format = egui::TextFormat::simple(font.clone(), color);
        job.append(text, 0.0, format);
    };
    let mut fenced = false;
    for line in text.split_inclusive('\n') {
        let start = line.trim_start();
        if start.starts_with("```") || start.starts_with("~~~") {
            fenced = !fenced;
            add(line, WARN);
        } else if fenced {
            add(line, WARN);
        } else if start.starts_with('#') {
            add(line, STRONG);
        } else {
            for (index, part) in split_code(line).into_iter().enumerate() {
                if index % 2 == 1 {
                    add(part, WARN);
                    continue;
                }
                let mut rest = part;
                while let Some((at, end)) = import(rest) {
                    add(&rest[..at], TEXT);
                    add(&rest[at..end], OK);
                    rest = &rest[end..];
                }
                add(rest, TEXT);
            }
        }
    }
    job
}

/// La línea en partes: las impares van entre acentos graves, y los incluyen.
fn split_code(line: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut rest = line;
    while let Some(open) = rest.find('`') {
        let ticks = rest[open..].len() - rest[open..].trim_start_matches('`').len();
        let mark = &rest[open..open + ticks];
        let inside = &rest[open + ticks..];
        let Some(close) = inside.find(mark) else {
            break;
        };
        let end = open + ticks + close + ticks;
        parts.push(&rest[..open]);
        parts.push(&rest[open..end]);
        rest = &rest[end..];
    }
    parts.push(rest);
    parts
}

/// Dónde está la primera referencia que Claude Code carga: un `@` al comienzo de una palabra.
fn import(text: &str) -> Option<(usize, usize)> {
    text.match_indices('@').find_map(|(at, _)| {
        let before = text[..at].chars().next_back();
        let path = &text[at + 1..];
        let length = path.find(char::is_whitespace).unwrap_or(path.len());
        let is_start = before.is_none_or(char::is_whitespace);
        (is_start && length > 0).then_some((at, at + 1 + length))
    })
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

/// «Atención», para poner antes de un texto.
pub fn warning_icon(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(ICON), Sense::hover());
    let at = |x: f32, y: f32| rect.center() + vec2(x, y);
    let stroke = Stroke::new(1.5, WARN);
    let triangle = vec![at(0.0, -5.5), at(6.0, 5.0), at(-6.0, 5.0)];
    ui.painter().add(egui::Shape::closed_line(triangle, stroke));
    ui.painter()
        .line_segment([at(0.0, -1.5), at(0.0, 1.0)], stroke);
    ui.painter().circle_filled(at(0.0, 3.0), 0.9, WARN);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn colored(text: &str, color: Color32) -> Vec<String> {
        let job = markdown(text);
        assert_eq!(job.text, text);
        job.sections
            .iter()
            .filter(|section| section.format.color == color)
            .map(|section| {
                job.text[section.byte_range.start.0..section.byte_range.end.0].to_owned()
            })
            .collect()
    }

    #[test]
    fn imports_and_code_have_their_own_color() {
        let text = "Lee @docs/a.md y `@b.md`.\n@c.md\ncorreo a@b.cl y ``x`y``\n```\n@d.md\n```\n";
        assert_eq!(colored(text, OK), ["@docs/a.md", "@c.md"]);
        let code = colored(text, WARN);
        assert_eq!(code[..2], ["`@b.md`", "``x`y``"]);
        assert_eq!(code[2..].concat(), "```\n@d.md\n```\n");
        assert_eq!(colored("# `Título`\n", STRONG), ["# `Título`\n"]);
        assert_eq!(colored("sin `cierre", WARN), [""; 0]);
    }
}
