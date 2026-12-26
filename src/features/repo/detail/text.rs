//! Cantidades y tamaños como se leen, y las cajas de la vista.

use eframe::egui::{Color32, Frame, Margin, Stroke, Ui};
use rust_i18n::t;

/// Una caja con borde, del ancho disponible.
pub fn boxed<T>(
    ui: &mut Ui,
    fill: Color32,
    line: Color32,
    content: impl FnOnce(&mut Ui) -> T,
) -> T {
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, line))
        .corner_radius(10)
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui)
        })
        .inner
}

/// Con separador de miles.
pub fn number(value: u64) -> String {
    let digits = value.to_string();
    let separator = t!("number.thousands");
    let mut text = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            text.push_str(&separator);
        }
        text.push(digit);
    }
    text
}

/// El tamaño de un archivo, en la unidad que se lee mejor.
pub fn size(bytes: u64) -> String {
    let kilo = 1024;
    if bytes < kilo {
        format!("{bytes} B")
    } else if bytes < kilo * kilo {
        format!("{} KB", number((bytes + kilo / 2) / kilo))
    } else {
        let tenths = (bytes * 10 + kilo * kilo / 2) / (kilo * kilo);
        let decimal = t!("number.decimal");
        format!("{}{decimal}{} MB", number(tenths / 10), tenths % 10)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_sizes_follow_the_language() {
        let _language = crate::core::i18n::testing("es");
        assert_eq!(number(987), "987");
        assert_eq!(number(12_201), "12.201");
        assert_eq!(number(1_000_000), "1.000.000");
        assert_eq!(size(12), "12 B");
        assert_eq!(size(48 * 1024), "48 KB");
        assert_eq!(size(3 * 1024 * 1024 / 2), "1,5 MB");
    }
}
