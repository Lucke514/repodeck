//! Un texto que falta en un idioma, con archivos de ejemplo: los reales no pueden tener faltas.

use rust_i18n::t;

rust_i18n::i18n!("tests/ejemplos", fallback = "es");

#[test]
fn a_missing_text_shows_in_spanish() {
    assert_eq!(t!("both", locale = "en"), "In both");
    assert_eq!(t!("only_spanish", locale = "en"), "Solo en español");
}
