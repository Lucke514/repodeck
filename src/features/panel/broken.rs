//! El aviso de que un archivo está mal escrito, con las líneas donde falla.

use std::path::Path;

use eframe::egui::{Frame, Margin, Stroke, Ui};
use rust_i18n::t;
use serde_json::Value;

use crate::core::config_file;
use crate::ui::style;
use crate::ui::theme::colors;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Open,
    ReadAgain,
}

/// Dónde está el error, contando desde 1.
#[derive(Debug, PartialEq, Eq)]
struct Place {
    line: usize,
    /// Lo que falta es una coma.
    comma: bool,
}

/// `file` es como se nombra y `path`, dónde está. `err` se muestra si no es un error de escritura.
pub fn show(ui: &mut Ui, file: &Path, path: &Path, err: &str) -> Option<Answer> {
    let text = config_file::read(path).ok().flatten();
    let known = text.as_deref().map(serde_json::from_str::<Value>);
    if matches!(known, Some(Ok(Value::Object(_)))) {
        // Ya lo corrigieron.
        return Some(Answer::ReadAgain);
    }
    let place = text.as_deref().and_then(find);
    let text = text.unwrap_or_default();
    let message = match &place {
        Some(place) => mistake(place.line, place.comma),
        None => err.to_owned(),
    };
    Broken {
        title: t!("panel.cannot_read_settings").into_owned(),
        file,
        message,
        excerpt: place.map(|place| around(&text, place.line)),
        footnote: t!("panel.settings_untouched").into_owned(),
    }
    .show(ui)
}

/// Qué se dice de un error en esa línea.
pub fn mistake(line: usize, comma: bool) -> String {
    let text = if comma {
        t!("panel.missing_comma", line = line)
    } else {
        t!("panel.error_at_line", line = line)
    };
    text.into_owned()
}

/// El recuadro de un archivo que no se pudo leer.
pub struct Broken<'a> {
    pub title: String,
    pub file: &'a Path,
    pub message: String,
    /// Las líneas donde falla.
    pub excerpt: Option<String>,
    pub footnote: String,
}

impl Broken<'_> {
    pub fn show(&self, ui: &mut Ui) -> Option<Answer> {
        let frame = Frame::new()
            .fill(colors().panel.lerp_to_gamma(colors().error, 0.06))
            .stroke(Stroke::new(1.0, colors().error))
            .corner_radius(10)
            .inner_margin(Margin::same(20));
        let shown = frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 12.0;
            style::heading(ui, &self.title);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(style::code(self.file.display().to_string()));
                ui.label(&self.message);
            });
            if let Some(excerpt) = &self.excerpt {
                style::file_view(ui, "archivo mal escrito", excerpt, 120.0);
            }
            ui.label(&self.footnote);
            let mut answer = None;
            ui.horizontal_wrapped(|ui| {
                if style::primary(ui, true, t!("panel.open_file")).clicked() {
                    answer = Some(Answer::Open);
                }
                if style::secondary(ui, t!("panel.read_again")).clicked() {
                    answer = Some(Answer::ReadAgain);
                }
            });
            answer
        });
        shown.inner
    }
}

fn find(text: &str) -> Option<Place> {
    let err = serde_json::from_str::<Value>(text).err()?;
    let lines: Vec<_> = text.lines().collect();
    let comma = err.to_string().starts_with("expected `,`");
    let mut line = err.line().max(1);
    // La coma falta donde termina lo anterior, y el error se nota recién al leer lo que sigue.
    let is_first = |line: usize| {
        let before = lines.get(line - 1)?.get(..err.column().saturating_sub(1))?;
        Some(before.trim().is_empty())
    };
    if comma && is_first(line) == Some(true) {
        let previous = (1..line).rev();
        let mut written = previous.filter(|line| !lines[line - 1].trim().is_empty());
        line = written.next().unwrap_or(line);
    }
    Some(Place { line, comma })
}

/// La línea y las que la rodean, con su número.
pub fn around(text: &str, line: usize) -> String {
    let lines = text
        .lines()
        .enumerate()
        .map(|(index, text)| (index + 1, text));
    let near = lines.filter(|(number, _)| (line.saturating_sub(1)..=line + 2).contains(number));
    let near: Vec<_> = near
        .map(|(number, text)| format!("{number:<4} {text}"))
        .collect();
    near.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const NO_COMMA: &str =
        "{\n  \"attribution\": {\n    \"commit\": \"\"\n    \"pr\": \"\"\n  }\n}\n";

    #[test]
    fn a_missing_comma_is_where_the_previous_value_ends() {
        let place = find(NO_COMMA).unwrap();
        assert_eq!((place.line, place.comma), (3, true));
        assert_eq!(
            around(NO_COMMA, 3),
            "2      \"attribution\": {\n3        \"commit\": \"\"\n4        \"pr\": \"\"\n5      }"
        );
    }

    #[test]
    fn other_mistakes_say_their_line() {
        let place = find("{\n  \"a\": nada\n}").unwrap();
        assert_eq!((place.line, place.comma), (2, false));
        assert_eq!(find("{}"), None);
    }
}
