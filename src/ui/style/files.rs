//! Archivos, cambios y Markdown en letra de ancho fijo.

use std::collections::BTreeSet;

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{self, Color32, FontId, Frame, Margin, RichText, Stroke, Ui, Vec2};

use super::{RADIUS, scroll_in_margin};

use crate::core::checks;
use crate::core::diff::{Change, Line};
use crate::ui::theme::colors;

/// Un comando en letra de ancho fijo, entero y con lo que no se ve a la vista, en otro color.
pub fn command(text: &str, color: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    for (piece, is_mark) in checks::drawn(text, true) {
        let font = FontId::monospace(13.0);
        let mut format = TextFormat::simple(font, color);
        if is_mark {
            format.color = colors().warn;
            // Con su fondo: se lee igual sobre una línea teñida.
            format.background = colors().card;
        }
        job.append(&piece, 0.0, format);
    }
    job
}

const CODE_MARGIN: i8 = 12;

/// El fondo de lo que va en letra de ancho fijo: un archivo, un comando, un cambio.
pub fn code_block<T>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> T) -> T {
    Frame::new()
        .fill(colors().card)
        .stroke(Stroke::new(1.0, colors().line))
        .corner_radius(RADIUS)
        .inner_margin(Margin::same(CODE_MARGIN))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.0;
            content(ui)
        })
        .inner
}

/// Lo que se desplaza dentro de un `code_block`, con las barras en su margen.
fn in_code_margin(ui: &mut Ui, id: &str, height: f32, content: impl FnOnce(&mut Ui)) {
    let margin = f32::from(CODE_MARGIN);
    let area = egui::ScrollArea::both()
        .id_salt(id)
        .max_height(height + margin)
        .auto_shrink([false, true]);
    scroll_in_margin(ui, Vec2::splat(margin), area, content);
}

/// Un archivo completo, con un alto máximo.
pub fn file_view(ui: &mut Ui, id: &str, text: &str, height: f32) {
    marked_file(ui, id, text, &BTreeSet::new(), height);
}

/// Un archivo con algunas líneas marcadas, contadas desde 1.
pub fn marked_file(ui: &mut Ui, id: &str, text: &str, marked: &BTreeSet<usize>, height: f32) {
    code_block(ui, |ui| {
        in_code_margin(ui, id, height, |ui| {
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
        in_code_margin(ui, id, height, |ui| {
            ui.set_min_width(ui.available_width());
            diff_lines(ui, lines);
        });
    });
}

/// Las líneas de un cambio, de lado a lado y con el color de lo que les pasó.
pub fn diff_lines(ui: &mut Ui, lines: &[Line]) {
    let code = |text: String, color| RichText::new(text).monospace().size(13.0).color(color);
    let mut before = 0;
    ui.spacing_mut().item_spacing.y = 0.0;
    for line in lines {
        if line.change != Change::Removed {
            if before > 0 && line.number > before + 1 {
                ui.label("…");
            }
            before = line.number;
        }
        let (sign, color) = match line.change {
            Change::Same => ("", colors().text),
            Change::Added => ("+", colors().ok),
            Change::Removed => ("-", colors().error),
        };
        let fill = match line.change {
            Change::Same => Color32::TRANSPARENT,
            _ => colors().card.lerp_to_gamma(color, 0.18),
        };
        Frame::new().fill(fill).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.label(code(format!("{:>4} ", line.number), colors().muted));
                ui.label(code(format!("{sign:<2}"), color));
                ui.vertical(|ui| ui.add(egui::Label::new(code(line.text.clone(), color)).wrap()));
            });
        });
    }
}

/// Lo que Claude lleva escrito, completo y con lo que cambió recién marcado de lado a lado. Las
/// líneas se cuentan desde 1.
pub fn draft_view(ui: &mut Ui, text: &str, marked: &BTreeSet<usize>, is_markdown: bool) {
    let mut job = if is_markdown {
        markdown(text)
    } else {
        let mut format = TextFormat::simple(FontId::monospace(13.0), colors().text);
        format.line_height = Some(20.0);
        LayoutJob::single_section(text.to_owned(), format)
    };
    Frame::new()
        .fill(colors().card)
        .corner_radius(RADIUS)
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            job.wrap.max_width = ui.available_width();
            let galley = ui.painter().layout_job(job);
            let marks = ui.painter().add(egui::Shape::Noop);
            let label = ui.add(egui::Label::new(galley.clone()).selectable(true));
            let fill = colors().card.lerp_to_gamma(colors().ok, 0.18);
            let mut shapes = Vec::new();
            let mut number = 1;
            for row in &galley.rows {
                if marked.contains(&number) {
                    let y = row.rect().y_range();
                    let y = egui::Rangef::new(label.rect.top() + y.min, label.rect.top() + y.max);
                    let rect = egui::Rect::from_x_y_ranges(ui.max_rect().x_range(), y);
                    shapes.push(egui::Shape::rect_filled(rect, 0.0, fill));
                }
                number += usize::from(row.ends_with_newline);
            }
            ui.painter().set(marks, egui::Shape::Vec(shapes));
        });
}

/// Markdown con color, para editarlo: los títulos y las viñetas en azul, `@archivo` en verde y
/// subrayado, y el código en amarillo.
pub fn markdown(text: &str) -> LayoutJob {
    let font = FontId::monospace(13.0);
    let mut job = LayoutJob::default();
    let mut add = |text: &str, color| {
        let mut format = TextFormat::simple(font.clone(), color);
        format.line_height = Some(20.0);
        if color == colors().ok {
            format.underline = Stroke::new(1.0, color);
        }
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
            add(line, colors().accent);
        } else {
            let mut line = line;
            if ["- ", "* ", "+ "]
                .iter()
                .any(|mark| start.starts_with(mark))
            {
                let (mark, rest) = line.split_at(line.len() - start.len() + 1);
                add(mark, colors().accent);
                line = rest;
            }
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
        assert_eq!(colored("# `Título`\n", colors().accent), ["# `Título`\n"]);
        assert_eq!(colored("  - `uno`\n", colors().accent), ["  -"]);
        assert_eq!(colored("sin `cierre", colors().warn), [""; 0]);
    }
}
