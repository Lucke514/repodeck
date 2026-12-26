//! Controles de las pantallas, según «Base visual» del diseño.

use std::collections::BTreeSet;
use std::sync::Arc;

use eframe::egui::style::Spacing;
use eframe::egui::text::{LayoutJob, TextFormat, TextWrapping};
use eframe::egui::{
    self, Align, Align2, Button, Color32, Context, CornerRadius, FontId, Frame, Galley, Id, Layout,
    Margin, Modal, ModalResponse, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind,
    TextEdit, TextureHandle, Ui, Vec2, WidgetInfo, accesskit::Role, pos2, vec2,
};

use crate::core::diff::{Change, Line};
use crate::ui::icons::Icon;
use crate::ui::theme::{self, Theme, colors};

const RADIUS: CornerRadius = CornerRadius::same(6);
const ICON: f32 = 16.0;

/// Los colores y las medidas de toda la app.
pub fn install(ctx: &Context, theme: Theme) {
    theme::select(ctx, theme);
    ctx.all_styles_mut(|style| measure(&mut style.spacing));
}

/// Las medidas de lo que se dibuje después en `ui`. Los colores los pone `theme::select`.
pub fn apply(ui: &mut Ui) {
    measure(ui.spacing_mut());
}

fn measure(spacing: &mut Spacing) {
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
            .align(eframe::egui::Align2::LEFT_CENTER)
            .desired_width(f32::INFINITY),
    )
}

/// El título de una sección.
pub fn heading(ui: &mut Ui, text: impl Into<String>) -> Response {
    ui.label(RichText::new(text).size(18.0).color(colors().strong))
}

pub fn code(text: impl Into<String>) -> RichText {
    RichText::new(text)
        .monospace()
        .size(13.0)
        .color(colors().strong)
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

/// Un texto largo en un máximo de líneas. Completo al pasar el puntero.
pub fn brief(ui: &mut Ui, text: &str, rows: usize) {
    let font = font_of(ui);
    let mut job = LayoutJob::simple(text.to_owned(), font, colors().text, ui.available_width());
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
        .fill(colors().card)
        .stroke(Stroke::new(1.0, colors().line))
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
                    let mut format = TextFormat::simple(FontId::monospace(13.0), colors().text);
                    if marked.contains(&(index + 1)) {
                        format.background = colors().ok.gamma_multiply(0.22);
                        format.color = colors().strong;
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
                        Change::Same => (' ', colors().text),
                        Change::Added => ('+', colors().ok),
                        Change::Removed => ('-', colors().error),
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
            add(line, colors().warn);
        } else if fenced {
            add(line, colors().warn);
        } else if start.starts_with('#') {
            add(line, colors().strong);
        } else {
            for (index, part) in split_code(line).into_iter().enumerate() {
                if index % 2 == 1 {
                    add(part, colors().warn);
                    continue;
                }
                let mut rest = part;
                while let Some((at, end)) = import(rest) {
                    add(&rest[..at], colors().text);
                    add(&rest[at..end], colors().ok);
                    rest = &rest[end..];
                }
                add(rest, colors().text);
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

/// Un número dentro de un círculo de acento, con el centro en `at`.
pub fn counter(painter: &egui::Painter, at: Pos2, count: usize) {
    let font = FontId::proportional(12.0);
    let text = painter.layout_no_wrap(count.to_string(), font, colors().on_accent);
    let size = vec2((text.size().x + 10.0).max(18.0), 18.0);
    painter.rect_filled(Rect::from_center_size(at, size), 9.0, colors().accent);
    painter.galley(at - text.size() / 2.0, text, colors().on_accent);
}

/// Una sola línea de texto, cortada con «…» si no cabe.
pub fn line(ui: &Ui, text: &str, font: FontId, color: Color32, width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = TextWrapping::truncate_at_width(width.max(0.0));
    ui.fonts_mut(|fonts| fonts.layout_job(job))
}

/// Una fila que se llena desde la derecha, como los botones al pie de una ventana.
pub fn trailing<T>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> T) -> T {
    let row = |ui: &mut Ui| {
        let layout = Layout::right_to_left(Align::Center);
        ui.with_layout(layout, content).inner
    };
    ui.horizontal(row).inner
}

/// Le pone nombre a un control que no tiene su texto al lado.
pub fn name(response: &Response, role: Role, name: &str) {
    response.widget_info(|| WidgetInfo::labeled(role, response.enabled(), name));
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

/// Marca el control que tiene el foco del teclado, y lo trae a la vista al recibirlo.
pub fn focus_ring(ui: &Ui, rect: Rect, response: &Response) {
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    if response.has_focus() {
        let ring = Stroke::new(1.5, colors().accent);
        ui.painter()
            .rect_stroke(rect.shrink(1.0), 4.0, ring, StrokeKind::Inside);
    }
}

pub fn check(painter: &egui::Painter, rect: Rect, color: Color32) {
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

/// «Atención», para poner antes de un texto.
pub fn warning_icon(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(ICON), Sense::hover());
    let at = |x: f32, y: f32| rect.center() + vec2(x, y);
    let stroke = Stroke::new(1.5, colors().warn);
    let triangle = vec![at(0.0, -5.5), at(6.0, 5.0), at(-6.0, 5.0)];
    ui.painter().add(egui::Shape::closed_line(triangle, stroke));
    ui.painter()
        .line_segment([at(0.0, -1.5), at(0.0, 1.0)], stroke);
    ui.painter().circle_filled(at(0.0, 3.0), 0.9, colors().warn);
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

/// El pie de una ventana: los botones, desde la derecha.
pub fn buttons(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    let size = vec2(ui.available_width(), ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), content);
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
        assert_eq!(colored(text, colors().ok), ["@docs/a.md", "@c.md"]);
        let code = colored(text, colors().warn);
        assert_eq!(code[..2], ["`@b.md`", "``x`y``"]);
        assert_eq!(code[2..].concat(), "```\n@d.md\n```\n");
        assert_eq!(colored("# `Título`\n", colors().strong), ["# `Título`\n"]);
        assert_eq!(colored("sin `cierre", colors().warn), [""; 0]);
    }
}
