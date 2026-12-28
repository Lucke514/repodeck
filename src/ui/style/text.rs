//! Títulos, textos y avisos.

use std::sync::Arc;

use eframe::egui::text::{LayoutJob, TextFormat, TextWrapping};
use eframe::egui::{Color32, FontId, Galley, Response, RichText, Ui};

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

/// Una sola línea con lo que pide atención al final, después de un punto medio.
pub fn warned(ui: &Ui, text: &str, warning: &str, width: f32) -> Arc<Galley> {
    let font = font_of(ui);
    let mut job = LayoutJob::default();
    let format = |color| TextFormat::simple(font.clone(), color);
    job.append(&format!("{text} · "), 0.0, format(colors().text));
    job.append(warning, 0.0, format(colors().warn));
    job.wrap = TextWrapping::truncate_at_width(width.max(0.0));
    ui.fonts_mut(|fonts| fonts.layout_job(job))
}

/// Un mensaje con su título, para los estados de una lista o de una operación.
pub fn message(ui: &mut Ui, title: impl Into<String>, detail: impl Into<String>) {
    ui.label(RichText::new(title).size(16.0).color(colors().strong));
    let detail = detail.into();
    if !detail.is_empty() {
        ui.label(detail);
    }
}
