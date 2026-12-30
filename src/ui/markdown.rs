//! Un documento Markdown con formato, para leerlo. Cubre lo que usan las specs: títulos, listas,
//! tablas, citas, código y negritas.

use eframe::egui::text::LayoutJob;
use eframe::egui::{self, Color32, FontFamily, FontId, TextFormat, Ui};

use crate::ui::style;
use crate::ui::theme::colors;

#[derive(Debug, PartialEq)]
enum Block<'a> {
    Heading(usize, &'a str),
    Text(String),
    /// Nivel, marca y texto.
    Item(usize, String, String),
    Quote(String),
    Code(String),
    /// Las celdas de cada fila. La primera es el encabezado.
    Table(Vec<Vec<&'a str>>),
    Rule,
}

/// Con qué letra se escribe.
#[derive(Clone, Copy)]
struct Look {
    size: f32,
    color: Color32,
    family: fn() -> FontFamily,
}

/// Para leerlo como documento.
pub fn show(ui: &mut Ui, text: &str) {
    show_in(ui, text, colors().text);
}

/// Como documento, con otro color para el texto.
pub fn show_in(ui: &mut Ui, text: &str, color: Color32) {
    let family = || FontFamily::Proportional;
    let look = Look {
        size: 14.0,
        color,
        family,
    };
    draw(ui, text, look);
}

/// Con letra de ancho fijo, como en la terminal.
pub fn show_fixed(ui: &mut Ui, text: &str) {
    let family = || FontFamily::Monospace;
    let look = Look {
        size: 13.0,
        color: colors().text,
        family,
    };
    draw(ui, text, look);
}

fn draw(ui: &mut Ui, text: &str, look: Look) {
    for (index, block) in blocks(text).into_iter().enumerate() {
        match block {
            Block::Heading(level, text) => {
                let is_document = (look.family)() == FontFamily::Proportional;
                let size = match level {
                    _ if !is_document => look.size,
                    1 => 22.0,
                    2 => 18.0,
                    _ => 16.0,
                };
                if index > 0 {
                    ui.add_space(8.0);
                }
                let job = inline(
                    text,
                    Look { size, ..look },
                    colors().strong,
                    ui.available_width(),
                );
                ui.label(job);
            }
            Block::Text(text) => {
                ui.label(inline(&text, look, look.color, ui.available_width()));
            }
            Block::Item(level, mark, text) => {
                ui.horizontal_top(|ui| {
                    ui.add_space(16.0 * level as f32);
                    ui.label(style::strong(mark));
                    let job = inline(&text, look, look.color, ui.available_width());
                    ui.label(job);
                });
            }
            Block::Quote(text) => {
                let job = inline(&text, look, look.color, ui.available_width() - 14.0);
                ui.indent(index, |ui| ui.label(job));
            }
            Block::Code(text) => {
                style::code_block(ui, |ui| {
                    ui.add(egui::Label::new(style::code(text)).wrap());
                });
            }
            Block::Table(rows) => table(ui, index, &rows, look),
            Block::Rule => {
                ui.separator();
            }
        }
    }
}

fn table(ui: &mut Ui, index: usize, rows: &[Vec<&str>], look: Look) {
    let columns = rows.iter().map(Vec::len).max().unwrap_or_default().max(1);
    let width = (ui.available_width() / columns as f32 - 16.0).max(90.0);
    egui::ScrollArea::horizontal()
        .id_salt(("tabla", index))
        // Su barra va abajo.
        .content_margin(egui::Margin {
            bottom: style::CHANNEL,
            ..egui::Margin::ZERO
        })
        .show(ui, |ui| {
            egui::Grid::new(("tabla", index))
                .num_columns(columns)
                .spacing([16.0, 6.0])
                .show(ui, |ui| {
                    for (row, cells) in rows.iter().enumerate() {
                        let color = if row == 0 {
                            colors().strong
                        } else {
                            colors().text
                        };
                        for cell in cells {
                            ui.vertical(|ui| {
                                ui.set_max_width(width);
                                ui.label(inline(cell, look, color, width));
                            });
                        }
                        ui.end_row();
                    }
                });
        });
}

fn blocks(text: &str) -> Vec<Block<'_>> {
    let mut blocks = Vec::new();
    let mut lines = text.lines().peekable();
    // Si la línea anterior estaba en blanco, la siguiente parte un párrafo.
    let mut is_apart = true;
    while let Some(line) = lines.next() {
        let start = line.trim_start();
        let indent = line.len() - start.len();
        if start.is_empty() {
            is_apart = true;
            continue;
        }
        if start.starts_with("<!--") {
            let mut last = start;
            while !last.contains("-->") {
                let Some(next) = lines.next() else { break };
                last = next;
            }
            continue;
        }
        let was_apart = std::mem::replace(&mut is_apart, false);
        if start.starts_with("```") || start.starts_with("~~~") {
            let fence = &start[..3];
            let code: Vec<_> = lines
                .by_ref()
                .take_while(|line| !line.trim_start().starts_with(fence))
                .collect();
            blocks.push(Block::Code(code.join("\n")));
            is_apart = true;
        } else if let Some((level, title)) = heading(start) {
            blocks.push(Block::Heading(level, title));
            is_apart = true;
        } else if start.starts_with('|') {
            let mut rows = vec![cells(start)];
            while let Some(next) = lines.next_if(|line| line.trim_start().starts_with('|')) {
                let is_divider = next.chars().all(|c| "|-: \t".contains(c));
                if !is_divider {
                    rows.push(cells(next.trim_start()));
                }
            }
            blocks.push(Block::Table(rows));
        } else if start.len() >= 3 && start.chars().all(|c| c == '-') {
            blocks.push(Block::Rule);
        } else if let Some((mark, text)) = item(start) {
            blocks.push(Block::Item(indent / 2, mark, text.to_owned()));
        } else if let Some(quote) = start.strip_prefix('>') {
            blocks.push(Block::Quote(quote.trim().to_owned()));
        } else {
            match blocks.last_mut() {
                // Una línea cortada sigue el párrafo o el punto de la lista.
                Some(Block::Text(last) | Block::Item(_, _, last)) if !was_apart => {
                    last.push(' ');
                    last.push_str(start);
                }
                _ => blocks.push(Block::Text(start.to_owned())),
            }
        }
    }
    blocks
}

fn heading(line: &str) -> Option<(usize, &str)> {
    let title = line.trim_start_matches('#');
    let level = line.len() - title.len();
    ((1..=6).contains(&level) && title.starts_with(' ')).then(|| (level, title.trim()))
}

fn item(line: &str) -> Option<(String, &str)> {
    let (mark, rest) = line.split_once(' ')?;
    let is_number = mark
        .strip_suffix('.')
        .is_some_and(|number| !number.is_empty() && number.chars().all(|c| c.is_ascii_digit()));
    if is_number {
        return Some((mark.to_owned(), rest));
    }
    if !matches!(mark, "-" | "*" | "+") {
        return None;
    }
    for (box_, mark) in [("[ ] ", "☐"), ("[x] ", "☑"), ("[X] ", "☑")] {
        if let Some(rest) = rest.strip_prefix(box_) {
            return Some((mark.to_owned(), rest));
        }
    }
    Some(("•".to_owned(), rest))
}

fn cells(line: &str) -> Vec<&str> {
    let line = line.trim().trim_start_matches('|').trim_end_matches('|');
    line.split('|').map(str::trim).collect()
}

/// Un tramo de texto con sus negritas, su código y sus enlaces. Un enlace muestra su texto: la spec
/// se lee aquí, y no abre direcciones.
fn inline(text: &str, look: Look, color: Color32, width: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    for (kind, part) in spans(text) {
        let (family, color) = match kind {
            Span::Plain => ((look.family)(), color),
            Span::Strong => ((look.family)(), colors().strong),
            Span::Code => (FontFamily::Monospace, colors().warn),
        };
        // Entre letras de otro ancho, la de ancho fijo se ve más grande.
        let is_mixed = family != (look.family)();
        let size = if is_mixed { look.size - 1.0 } else { look.size };
        let format = TextFormat::simple(FontId::new(size, family), color);
        job.append(part, 0.0, format);
    }
    job
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Span {
    Plain,
    Strong,
    Code,
}

fn spans(text: &str) -> Vec<(Span, &str)> {
    let mut spans = Vec::new();
    let mut plain = 0;
    let mut at = 0;
    while let Some(c) = text[at..].chars().next() {
        let rest = &text[at..];
        // Lo que abre aquí: el tipo, dónde empieza y termina su texto, y dónde sigue.
        let found = if c == '`' {
            let ticks = rest.len() - rest.trim_start_matches('`').len();
            let close = rest[ticks..].find(&rest[..ticks]);
            close.map(|end| (Span::Code, ticks, ticks + end, 2 * ticks + end))
        } else if let Some(inside) = rest.strip_prefix("**") {
            let close = inside.find("**").filter(|end| *end > 0);
            close.map(|end| (Span::Strong, 2, 2 + end, 4 + end))
        } else if c == '[' {
            rest.find("](").and_then(|middle| {
                let close = rest[middle..].find(')')?;
                (!rest[1..middle].contains('[')).then_some((
                    Span::Strong,
                    1,
                    middle,
                    middle + close + 1,
                ))
            })
        } else {
            None
        };
        match found {
            Some((kind, from, to, next)) => {
                if plain < at {
                    spans.push((Span::Plain, &text[plain..at]));
                }
                spans.push((kind, text[at + from..at + to].trim()));
                at += next;
                plain = at;
            }
            None => at += c.len_utf8(),
        }
    }
    if plain < text.len() {
        spans.push((Span::Plain, &text[plain..]));
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spec_is_split_in_its_blocks() {
        let text = "<!-- a\nb -->\n# Spec: Uno\n\n> Status: draft\n\nPrimera\nlínea.\n\nOtra.\n\n\
                    - [x] hecho\n- **R1** algo\n  largo\n  - dentro\n1. uno\n\n| a | b |\n|---|:-:|\n\
                    | 1 | 2 |\n\n```sh\nls\n```\n---\n";
        assert_eq!(
            blocks(text),
            [
                Block::Heading(1, "Spec: Uno"),
                Block::Quote("Status: draft".into()),
                Block::Text("Primera línea.".into()),
                Block::Text("Otra.".into()),
                Block::Item(0, "☑".into(), "hecho".into()),
                Block::Item(0, "•".into(), "**R1** algo largo".into()),
                Block::Item(1, "•".into(), "dentro".into()),
                Block::Item(0, "1.".into(), "uno".into()),
                Block::Table(vec![vec!["a", "b"], vec!["1", "2"]]),
                Block::Code("ls".into()),
                Block::Rule,
            ]
        );
    }

    #[test]
    fn marks_inside_a_line() {
        assert_eq!(
            spans("a **b** `c*` [d](https://x) ñ ` *"),
            [
                (Span::Plain, "a "),
                (Span::Strong, "b"),
                (Span::Plain, " "),
                (Span::Code, "c*"),
                (Span::Plain, " "),
                (Span::Strong, "d"),
                (Span::Plain, " ñ ` *"),
            ]
        );
        assert_eq!(spans("****"), [(Span::Plain, "****")]);
    }
}
