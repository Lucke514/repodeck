//! Títulos, textos y avisos.

use std::ops::Range;
use std::sync::Arc;

use eframe::egui::text::{LayoutJob, TextFormat, TextWrapping};
use eframe::egui::{Color32, FontId, Galley, Response, RichText, Stroke, Ui};

use super::font_of;
use crate::ui::theme::colors;

pub fn title(ui: &mut Ui, text: impl Into<String>) {
    ui.label(RichText::new(text).size(22.0).color(colors().strong));
}

pub fn strong(text: impl Into<String>) -> RichText {
    RichText::new(text).color(colors().strong)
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

/// Una sola línea de texto, cortada con «…» si no cabe.
pub fn line(ui: &Ui, text: &str, font: FontId, color: Color32, width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = TextWrapping::truncate_at_width(width.max(0.0));
    ui.fonts_mut(|fonts| fonts.layout_job(job))
}

/// Como `line`, con los tramos de `marks`, en bytes y en orden, destacados con el acento. Sobre una
/// fila elegida el acento no se lee: van subrayados.
pub fn marked(
    ui: &Ui,
    text: &str,
    marks: &[Range<usize>],
    font: FontId,
    color: Color32,
    width: f32,
    on_selected: bool,
) -> Arc<Galley> {
    let mut job = LayoutJob {
        break_on_newline: false,
        wrap: TextWrapping::truncate_at_width(width.max(0.0)),
        ..LayoutJob::default()
    };
    let plain = TextFormat::simple(font.clone(), color);
    let mut marked = TextFormat::simple(font, colors().accent);
    if on_selected {
        marked.color = colors().strong;
        marked.underline = Stroke::new(1.0, colors().strong);
    }
    let mut put = |part: &str, format: &TextFormat| job.append(part, 0.0, format.clone());
    let mut done = 0;
    for mark in marks {
        put(&text[done..mark.start], &plain);
        put(&text[mark.clone()], &marked);
        done = mark.end;
    }
    put(&text[done..], &plain);
    ui.fonts_mut(|fonts| fonts.layout_job(job))
}

/// Lo que ocupa un texto en una sola línea.
pub fn text_width(ui: &Ui, text: &str) -> f32 {
    let text = line(ui, text, font_of(ui), colors().text, f32::INFINITY);
    text.size().x
}

/// Una sola línea con lo que pide atención al final, después de un punto medio. Si no cabe todo, se
/// corta antes `text` que el aviso. Responde también si se cortó algo.
pub fn warned(
    ui: &Ui,
    text: &str,
    (warning, color): (&str, Color32),
    width: f32,
) -> (Arc<Galley>, bool) {
    let font = font_of(ui);
    let fits = |start: &str| {
        let whole = format!("{start} · {warning}");
        line(ui, &whole, font.clone(), color, f32::INFINITY)
            .size()
            .x
            <= width
    };
    let mut shown = text.to_owned();
    if !fits(text) {
        let mut kept = text.to_owned();
        loop {
            shown = format!("{kept}…");
            if fits(&shown) || kept.pop().is_none() {
                break;
            }
        }
    }
    let mut job = LayoutJob::default();
    let format = |color| TextFormat::simple(font.clone(), color);
    job.append(&format!("{shown} · "), 0.0, format(colors().text));
    job.append(warning, 0.0, format(color));
    job.wrap = TextWrapping::truncate_at_width(width.max(0.0));
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let is_cut = shown != text || galley.elided;
    (galley, is_cut)
}

/// Un mensaje con su título, para los estados de una lista o de una operación.
pub fn message(ui: &mut Ui, title: impl Into<String>, detail: impl Into<String>) {
    ui.label(RichText::new(title).size(16.0).color(colors().strong));
    let detail = detail.into();
    if !detail.is_empty() {
        ui.label(detail);
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui;

    use super::*;

    #[test]
    fn a_warning_is_whole_and_the_rest_is_cut() {
        egui::__run_test_ui(|ui| {
            let (text, warning) = ("Sin actividad", "2 commits no cumplen");
            let (galley, is_cut) = warned(ui, text, (warning, Color32::RED), 240.0);
            assert!(is_cut);
            let drawn: String = galley.rows[0]
                .glyphs
                .iter()
                .map(|glyph| glyph.chr)
                .collect();
            assert!(drawn.ends_with(warning) && drawn.contains('…'), "{drawn}");
        });
    }
}
