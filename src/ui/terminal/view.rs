//! Dibujo de la terminal en egui y manejo de su teclado y mouse.

use alacritty_terminal::event::WindowSize;
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::color::Colors;
use alacritty_terminal::term::{TermMode, viewport_to_point};
use alacritty_terminal::vte::ansi::{Color, CursorShape, NamedColor};
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    self, Color32, EventFilter, FontId, ImeEvent, Key, MouseWheelUnit, PointerButton, Pos2, Rect,
    Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};

use super::input::{Mouse, encode_key, encode_mouse, encode_paste};
use crate::services::terminal::Terminal;
use crate::ui::theme;

const FONT_SIZE: f32 = 13.0;
const PADDING: f32 = 8.0;

fn terminal() -> &'static theme::Terminal {
    &theme::colors().terminal
}

/// Color de un índice de la paleta de la terminal.
pub fn palette(index: usize) -> Color32 {
    match index {
        0..16 => terminal().ansi[index],
        16..232 => {
            let index = index - 16;
            let level = |n: usize| if n == 0 { 0 } else { (55 + 40 * n) as u8 };
            Color32::from_rgb(level(index / 36), level(index / 6 % 6), level(index % 6))
        }
        232..=255 => Color32::from_gray((8 + 10 * (index - 232)) as u8),
        257 | 268 => terminal().background,
        258 => terminal().cursor,
        259..=266 => dim(terminal().ansi[index - 259]),
        _ => terminal().text,
    }
}

fn dim(color: Color32) -> Color32 {
    terminal().background.lerp_to_gamma(color, 0.62)
}

/// Los blancos por los negros, para quien escribe pensando en el fondo contrario.
fn opposite(index: usize) -> usize {
    match index {
        0 | 7 | 8 | 15 => 15 - index,
        _ => index,
    }
}

fn resolve(color: Color, overrides: &Colors, inverted: bool) -> Color32 {
    let index = match color {
        Color::Spec(rgb) => return Color32::from_rgb(rgb.r, rgb.g, rgb.b),
        Color::Indexed(index) => index.into(),
        // El tono tenue se aplica después, con la marca DIM de la celda.
        Color::Named(NamedColor::DimForeground) => NamedColor::Foreground as usize,
        Color::Named(name) => name as usize,
    };
    overrides[index].map_or_else(
        || palette(if inverted { opposite(index) } else { index }),
        |rgb| Color32::from_rgb(rgb.r, rgb.g, rgb.b),
    )
}

#[derive(Clone, Copy, PartialEq)]
struct Style {
    fg: Color32,
    bold: bool,
    italic: bool,
    underline: bool,
    strikeout: bool,
}

/// Texto contiguo con el mismo estilo.
struct Run {
    line: usize,
    column: usize,
    columns: usize,
    text: String,
    style: Style,
}

#[derive(Default)]
struct Frame {
    backgrounds: Vec<(usize, usize, usize, Color32)>,
    runs: Vec<Run>,
    cursor: Option<(usize, usize, CursorShape)>,
}

impl Frame {
    fn background(&mut self, line: usize, column: usize, color: Color32) {
        match self.backgrounds.last_mut() {
            Some((l, start, len, c)) if *l == line && *start + *len == column && *c == color => {
                *len += 1;
            }
            _ => self.backgrounds.push((line, column, 1, color)),
        }
    }

    /// Solo se agrupa ASCII: el resto puede salir de otra fuente, con otro ancho, y se dibuja
    /// de a uno para que no corra las columnas siguientes.
    fn glyph(&mut self, line: usize, column: usize, c: char, extra: Option<&[char]>, style: Style) {
        let joinable = c.is_ascii() && extra.is_none();
        if joinable
            && let Some(run) = self.runs.last_mut()
            && run.line == line
            && run.column + run.columns == column
            && run.style == style
            && run.text.is_ascii()
        {
            run.text.push(c);
            run.columns += 1;
            return;
        }
        let mut text = String::from(c);
        text.extend(extra.into_iter().flatten());
        self.runs.push(Run {
            line,
            column,
            columns: 1,
            text,
            style,
        });
    }
}

/// Posición y tamaño de las celdas en la ventana.
#[derive(Clone, Copy)]
struct Metrics {
    origin: Pos2,
    cell: Vec2,
    columns: usize,
    lines: usize,
}

impl Metrics {
    fn rect(&self, line: usize, column: usize, columns: usize) -> Rect {
        let min = self.origin + vec2(column as f32 * self.cell.x, line as f32 * self.cell.y);
        Rect::from_min_size(min, vec2(columns as f32 * self.cell.x, self.cell.y))
    }

    /// Celda bajo el puntero, acotada a la pantalla, y en qué mitad cae.
    fn locate(&self, pos: Pos2) -> (usize, usize, Side) {
        let offset = (pos - self.origin) / self.cell;
        let column = offset.x.max(0.0);
        let side = if column.fract() < 0.5 {
            Side::Left
        } else {
            Side::Right
        };
        let line = (offset.y.max(0.0) as usize).min(self.lines - 1);
        if column as usize >= self.columns {
            return (line, self.columns - 1, Side::Right);
        }
        (line, column as usize, side)
    }
}

impl Terminal {
    /// Pega un texto, como lo haría la persona.
    pub fn paste(&self, text: &str) {
        let mode = *self.term.lock().mode();
        self.send(encode_paste(text, mode));
    }

    /// Dibuja la terminal en todo el espacio disponible. Con `interactive` en falso (hay un
    /// diálogo encima) no recibe teclado ni mouse.
    pub fn show(&mut self, ui: &mut Ui, id: egui::Id, interactive: bool) {
        let rect = ui.available_rect_before_wrap();
        let response = ui.allocate_rect(rect, Sense::hover());
        let response = response.union(ui.interact(rect, id, Sense::click_and_drag()));

        let font = FontId::monospace(FONT_SIZE);
        let cell = ui.fonts_mut(|f| vec2(f.glyph_width(&font, 'M'), f.row_height(&font).ceil()));
        let inner = rect.shrink(PADDING);
        let metrics = Metrics {
            origin: inner.min,
            cell,
            columns: ((inner.width() / cell.x) as usize).max(2),
            lines: ((inner.height() / cell.y) as usize).max(1),
        };
        self.resize(WindowSize {
            num_cols: metrics.columns as u16,
            num_lines: metrics.lines as u16,
            cell_width: cell.x as u16,
            cell_height: cell.y as u16,
        });

        if let Some(text) = self.clipboard.take() {
            ui.copy_text(text);
        }

        let mut focused = false;
        if interactive {
            let nothing_focused = ui.memory(|m| m.focused().is_none());
            if nothing_focused || (response.hovered() && ui.input(|i| i.pointer.any_pressed())) {
                ui.memory_mut(|m| m.request_focus(id));
            }
            focused = ui.memory(|m| m.has_focus(id));
            self.handle_mouse(ui, &response, &metrics);
        }
        if focused {
            let filter = EventFilter {
                tab: true,
                horizontal_arrows: true,
                vertical_arrows: true,
                escape: true,
            };
            ui.memory_mut(|m| m.set_focus_lock_filter(id, filter));
            self.handle_keyboard(ui);
        }

        let frame = self.frame();
        self.paint(ui, rect, &metrics, &font, &frame, focused);
    }

    /// Copia lo visible con el emulador tomado, para no retenerlo mientras se dibuja.
    fn frame(&self) -> Frame {
        let inverted = self
            .drawn_for
            .is_some_and(|started| started.is_light() != theme::current().is_light());
        let term = self.term.lock();
        let content = term.renderable_content();
        let offset = content.display_offset as i32;
        let mut frame = Frame::default();

        for indexed in content.display_iter {
            let (point, cell) = (indexed.point, indexed.cell);
            let line = (point.line.0 + offset) as usize;
            let column = point.column.0;
            let flags = cell.flags;

            let mut fg = resolve(cell.fg, content.colors, inverted);
            let mut bg = resolve(cell.bg, content.colors, inverted);
            if flags.contains(Flags::DIM) {
                fg = dim(fg);
            }
            if flags.contains(Flags::INVERSE) {
                std::mem::swap(&mut fg, &mut bg);
            }
            if content
                .selection
                .is_some_and(|selection| selection.contains(point))
            {
                bg = terminal().selection;
            }
            if bg != terminal().background {
                frame.background(line, column, bg);
            }

            let decorated = flags.intersects(Flags::ALL_UNDERLINES | Flags::STRIKEOUT);
            let spacer = Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER | Flags::HIDDEN;
            let blank = matches!(cell.c, ' ' | '\t' | '\0');
            if flags.intersects(spacer) || (blank && !decorated) {
                continue;
            }
            let style = Style {
                fg,
                bold: flags.contains(Flags::BOLD),
                italic: flags.contains(Flags::ITALIC),
                underline: flags.intersects(Flags::ALL_UNDERLINES),
                strikeout: flags.contains(Flags::STRIKEOUT),
            };
            let c = if blank { ' ' } else { cell.c };
            frame.glyph(line, column, c, cell.zerowidth(), style);
        }

        let cursor = content.cursor;
        let line = (cursor.point.line.0 + offset) as usize;
        if self.is_running() && cursor.shape != CursorShape::Hidden && line < term.screen_lines() {
            frame.cursor = Some((line, cursor.point.column.0, cursor.shape));
        }
        frame
    }

    fn paint(
        &self,
        ui: &Ui,
        rect: Rect,
        metrics: &Metrics,
        font: &FontId,
        frame: &Frame,
        focused: bool,
    ) {
        let painter = ui.painter_at(rect);
        let ppp = ui.pixels_per_point();
        // Bordes en píxeles enteros: sin esto se ven costuras entre celdas contiguas.
        let snap = |r: Rect| {
            let round = |p: Pos2| pos2((p.x * ppp).round() / ppp, (p.y * ppp).round() / ppp);
            Rect::from_min_max(round(r.min), round(r.max))
        };
        painter.rect_filled(rect, 0.0, terminal().background);

        for &(line, column, columns, color) in &frame.backgrounds {
            painter.rect_filled(snap(metrics.rect(line, column, columns)), 0.0, color);
        }

        for run in &frame.runs {
            let cell = metrics.rect(run.line, run.column, run.columns);
            let first = run.text.chars().next().unwrap_or(' ');
            if let Some((parts, alpha)) = block_element(first) {
                for part in parts {
                    let part = Rect::from_min_max(
                        cell.min + part.min.to_vec2() * cell.size(),
                        cell.min + part.max.to_vec2() * cell.size(),
                    );
                    painter.rect_filled(snap(part), 0.0, run.style.fg.gamma_multiply(alpha));
                }
                continue;
            }
            let stroke = Stroke::new(1.0, run.style.fg);
            let line = |on: bool| if on { stroke } else { Stroke::NONE };
            let format = TextFormat {
                font_id: font.clone(),
                color: run.style.fg,
                italics: run.style.italic,
                underline: line(run.style.underline),
                strikethrough: line(run.style.strikeout),
                ..Default::default()
            };
            let mut job = LayoutJob::single_section(run.text.clone(), format);
            job.wrap.max_width = f32::INFINITY;
            let galley = ui.fonts_mut(|f| f.layout_job(job));
            painter.galley(cell.min, galley.clone(), run.style.fg);
            if run.style.bold {
                // egui no trae una monoespaciada en negrita: se engrosa el trazo.
                painter.galley(cell.min + vec2(0.4, 0.0), galley, run.style.fg);
            }
        }

        let Some((line, column, shape)) = frame.cursor else {
            return;
        };
        let cell = snap(metrics.rect(line, column, 1));
        match shape {
            _ if !focused => {
                painter.rect_stroke(
                    cell,
                    0.0,
                    Stroke::new(1.0, terminal().cursor),
                    StrokeKind::Inside,
                );
            }
            CursorShape::Beam => {
                painter.rect_filled(cell.with_max_x(cell.min.x + 2.0), 0.0, terminal().cursor);
            }
            CursorShape::Underline => {
                painter.rect_filled(cell.with_min_y(cell.max.y - 2.0), 0.0, terminal().cursor);
            }
            _ => {
                painter.rect_filled(cell, 0.0, terminal().cursor.gamma_multiply(0.6));
            }
        }
        if focused {
            if !self.preedit.is_empty() {
                let galley =
                    painter.layout_no_wrap(self.preedit.clone(), font.clone(), terminal().text);
                painter.rect_filled(
                    Rect::from_min_size(cell.min, galley.size()),
                    0.0,
                    terminal().selection,
                );
                painter.galley(cell.min, galley, terminal().text);
            }
            // Sin esto el sistema no compone tildes muertas (´ + a).
            ui.output_mut(|o| {
                o.ime = Some(egui::output::IMEOutput {
                    purpose: egui::IMEPurpose::Terminal,
                    rect,
                    cursor_rect: cell,
                    should_interrupt_composition: false,
                });
            });
        }
    }

    fn handle_keyboard(&mut self, ui: &Ui) {
        for event in ui.input(|i| i.events.clone()) {
            let mode = *self.term.lock().mode();
            match event {
                egui::Event::Text(text) => self.send(text.into_bytes()),
                egui::Event::Ime(ImeEvent::Preedit { text, .. }) => self.preedit = text,
                egui::Event::Ime(ImeEvent::Commit(text)) => {
                    self.preedit.clear();
                    self.send(text.into_bytes());
                }
                egui::Event::Paste(text) => self.send(encode_paste(&text, mode)),
                // Claude Code lee la imagen del portapapeles al recibir Ctrl+V.
                egui::Event::PasteImage(_) => self.send(vec![0x16]),
                egui::Event::Copy => {
                    let selected = self.term.lock().selection_to_string();
                    if let Some(text) = selected.filter(|text| !text.is_empty()) {
                        ui.copy_text(text);
                        self.term.lock().selection = None;
                    } else if !cfg!(target_os = "macos") {
                        // Fuera de macOS egui entrega Ctrl+C como «copiar».
                        self.send(vec![0x03]);
                    }
                }
                egui::Event::Cut if !cfg!(target_os = "macos") => self.send(vec![0x18]),
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    let page = match key {
                        Key::PageUp => Some(Scroll::PageUp),
                        Key::PageDown => Some(Scroll::PageDown),
                        _ => None,
                    };
                    if let Some(page) = page
                        && modifiers.shift
                        && !mode.contains(TermMode::ALT_SCREEN)
                    {
                        self.term.lock().scroll_display(page);
                    } else if let Some(bytes) = encode_key(key, modifiers, mode) {
                        self.send(bytes);
                    }
                }
                _ => {}
            }
        }
    }

    fn handle_mouse(&mut self, ui: &Ui, response: &egui::Response, metrics: &Metrics) {
        let mode = *self.term.lock().mode();
        let shift = ui.input(|i| i.modifiers.shift);
        // Con Shift se selecciona texto aunque el programa esté usando el mouse.
        let reporting =
            mode.intersects(TermMode::MOUSE_MODE) && mode.contains(TermMode::SGR_MOUSE) && !shift;

        if response.hovered() {
            ui.output_mut(|o| {
                o.cursor_icon = if reporting {
                    egui::CursorIcon::Default
                } else {
                    egui::CursorIcon::Text
                };
            });
            self.handle_wheel(ui, metrics, mode, reporting);
        }

        let Some(pos) = response.interact_pointer_pos().or(response.hover_pos()) else {
            return;
        };
        let (line, column, side) = metrics.locate(pos);

        if reporting {
            let (pressed, released, moved) = ui.input(|i| {
                (
                    i.pointer.button_pressed(PointerButton::Primary),
                    i.pointer.button_released(PointerButton::Primary),
                    i.pointer.is_moving(),
                )
            });
            if pressed && response.hovered() {
                self.write(encode_mouse(Mouse::Press, column, line));
            } else if response.dragged()
                && moved
                && mode.intersects(TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION)
            {
                self.write(encode_mouse(Mouse::Drag, column, line));
            }
            if released && (response.clicked() || response.drag_stopped()) {
                self.write(encode_mouse(Mouse::Release, column, line));
            }
            return;
        }

        let mut term = self.term.lock();
        let offset = term.grid().display_offset();
        let at = |line, column| viewport_to_point(offset, Point::new(line, Column(column)));
        if response.triple_clicked() {
            term.selection = Some(Selection::new(SelectionType::Lines, at(line, column), side));
        } else if response.double_clicked() {
            term.selection = Some(Selection::new(
                SelectionType::Semantic,
                at(line, column),
                side,
            ));
        } else if response.drag_started_by(PointerButton::Primary) {
            let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(pos);
            let (line, column, side) = metrics.locate(origin);
            term.selection = Some(Selection::new(
                SelectionType::Simple,
                at(line, column),
                side,
            ));
        } else if response.clicked() {
            term.selection = None;
        }
        if response.dragged_by(PointerButton::Primary)
            && let Some(selection) = &mut term.selection
        {
            selection.update(at(line, column), side);
        }
    }

    fn handle_wheel(&mut self, ui: &Ui, metrics: &Metrics, mode: TermMode, reporting: bool) {
        let delta: f32 = ui.input(|i| {
            i.events
                .iter()
                .map(|event| match event {
                    egui::Event::MouseWheel { unit, delta, .. } => match unit {
                        MouseWheelUnit::Point => delta.y / metrics.cell.y,
                        MouseWheelUnit::Line => delta.y * 3.0,
                        MouseWheelUnit::Page => delta.y * metrics.lines as f32,
                    },
                    _ => 0.0,
                })
                .sum()
        });
        self.scroll += delta;
        let lines = self.scroll.trunc() as i32;
        if lines == 0 {
            return;
        }
        self.scroll -= lines as f32;

        let times = lines.unsigned_abs() as usize;
        if reporting {
            let pos = ui
                .input(|i| i.pointer.hover_pos())
                .unwrap_or(metrics.origin);
            let (line, column, _) = metrics.locate(pos);
            let event = if lines > 0 {
                Mouse::WheelUp
            } else {
                Mouse::WheelDown
            };
            self.write(encode_mouse(event, column, line).repeat(times));
        } else if mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL) {
            let arrow: &[u8] = if lines > 0 { b"\x1bOA" } else { b"\x1bOB" };
            self.write(arrow.repeat(times));
        } else {
            self.term.lock().scroll_display(Scroll::Delta(lines));
        }
    }
}

/// Elementos de bloque (U+2580–U+259F) como rectángulos en la celda unitaria, con su
/// opacidad. Dibujados con la fuente no llenan la celda y quedan rayas entre ellos.
fn block_element(c: char) -> Option<(Vec<Rect>, f32)> {
    let area = |x0, y0, x1, y1| Rect::from_min_max(pos2(x0, y0), pos2(x1, y1));
    let code = c as u32;
    let single = |rect| Some((vec![rect], 1.0));
    match code {
        0x2580 => single(area(0.0, 0.0, 1.0, 0.5)),
        0x2581..=0x2588 => single(area(0.0, 1.0 - (code - 0x2580) as f32 / 8.0, 1.0, 1.0)),
        0x2589..=0x258f => single(area(0.0, 0.0, (0x2590 - code) as f32 / 8.0, 1.0)),
        0x2590 => single(area(0.5, 0.0, 1.0, 1.0)),
        0x2591..=0x2593 => Some((
            vec![area(0.0, 0.0, 1.0, 1.0)],
            (code - 0x2590) as f32 * 0.25,
        )),
        0x2594 => single(area(0.0, 0.0, 1.0, 0.125)),
        0x2595 => single(area(0.875, 0.0, 1.0, 1.0)),
        0x2596..=0x259f => {
            // Bits: superior izquierdo, superior derecho, inferior izquierdo, inferior derecho.
            const QUADRANTS: [u8; 10] = [
                0b0010, 0b0001, 0b1000, 0b1011, 0b1001, 0b1110, 0b1101, 0b0100, 0b0110, 0b0111,
            ];
            let bits = QUADRANTS[(code - 0x2596) as usize];
            let corners = [
                (0b1000, 0.0, 0.0),
                (0b0100, 0.5, 0.0),
                (0b0010, 0.0, 0.5),
                (0b0001, 0.5, 0.5),
            ];
            let parts = corners
                .into_iter()
                .filter(|(bit, ..)| bits & bit != 0)
                .map(|(_, x, y)| area(x, y, x + 0.5, y + 0.5))
                .collect();
            Some((parts, 1.0))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_covers_cube_and_grays() {
        assert_eq!(palette(16), Color32::from_rgb(0, 0, 0));
        assert_eq!(palette(196), Color32::from_rgb(255, 0, 0));
        assert_eq!(palette(255), Color32::from_gray(238));
        assert_eq!(palette(257), terminal().background);
    }

    #[test]
    fn block_elements_fill_the_right_part() {
        let rects = |c| block_element(c).unwrap().0;
        assert_eq!(
            rects('█'),
            [Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))]
        );
        assert_eq!(
            rects('▌'),
            [Rect::from_min_max(pos2(0.0, 0.0), pos2(0.5, 1.0))]
        );
        assert_eq!(
            rects('▄'),
            [Rect::from_min_max(pos2(0.0, 0.5), pos2(1.0, 1.0))]
        );
        assert_eq!(rects('▛').len(), 3);
        assert!(block_element('a').is_none());
    }

    #[test]
    fn pointer_is_clamped_to_the_screen() {
        let metrics = Metrics {
            origin: pos2(10.0, 10.0),
            cell: vec2(8.0, 16.0),
            columns: 80,
            lines: 24,
        };
        assert_eq!(metrics.locate(pos2(0.0, 0.0)), (0, 0, Side::Left));
        assert_eq!(
            metrics.locate(pos2(10.0 + 8.0 * 2.7, 10.0 + 16.0)),
            (1, 2, Side::Right)
        );
        assert_eq!(metrics.locate(pos2(9999.0, 9999.0)), (23, 79, Side::Right));
    }
}
