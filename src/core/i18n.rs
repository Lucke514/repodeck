//! Idiomas de la interfaz. Cada archivo de `locales/` es un idioma y se llama como su código;
//! agregar uno no requiere tocar el código.

use rust_i18n::t;

/// Para quien tiene el sistema en un idioma que la app no trae.
const DEFAULT: &str = "en";

/// Idioma con que parte la app: el que eligió la persona o, si no hay, el del sistema.
pub fn start(chosen: Option<&str>) {
    set(&initial(chosen, sys_locale::get_locale().as_deref()));
}

pub fn set(code: &str) {
    rust_i18n::set_locale(code);
}

pub fn current() -> String {
    rust_i18n::locale().to_owned()
}

/// Códigos de los idiomas que trae la app.
pub fn available() -> Vec<String> {
    rust_i18n::available_locales!()
        .into_iter()
        .map(|code| code.to_string())
        .collect()
}

/// Cómo se llama un idioma en ese mismo idioma.
pub fn name(code: &str) -> String {
    t!("language.name", locale = code).into_owned()
}

/// Varios nombres en una frase: «a, b y c».
pub fn list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [only] => only.clone(),
        [first @ .., last] => t!("list.and", first = first.join(", "), last = last).into_owned(),
    }
}

/// Un texto con cantidad. En los JSON, `key` tiene una forma `one` y otra `other`.
pub fn count(key: &str, count: usize) -> String {
    let form = if count == 1 { "one" } else { "other" };
    t!(format!("{key}.{form}"), count = count).into_owned()
}

fn initial(chosen: Option<&str>, system: Option<&str>) -> String {
    let available = available();
    let find = |code: &str| available.iter().find(|a| a.eq_ignore_ascii_case(code));
    // El sistema informa también el país, y a veces la codificación: «es-CL», «es_CL.UTF-8».
    let system = system.map(|locale| {
        locale
            .split('.')
            .next()
            .unwrap_or_default()
            .replace('_', "-")
    });
    chosen
        .and_then(find)
        .or_else(|| {
            let locale = system.as_deref()?;
            find(locale).or_else(|| find(locale.split('-').next()?))
        })
        .map_or_else(|| DEFAULT.to_owned(), Clone::clone)
}

/// El idioma es uno solo para todo el proceso: las pruebas que lo cambian van de a una.
#[cfg(test)]
pub fn testing(code: &str) -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let lock = LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    set(code);
    lock
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_system_until_someone_chooses() {
        for (system, expected) in [
            (Some("es_CL.UTF-8"), "es"),
            (Some("es-ES"), "es"),
            (Some("es"), "es"),
            (Some("en-US"), "en"),
            (Some("fr-FR"), "en"),
            (Some("C"), "en"),
            (None, "en"),
        ] {
            assert_eq!(initial(None, system), expected, "{system:?}");
        }
        assert_eq!(initial(Some("en"), Some("es-CL")), "en");
        assert_eq!(initial(Some("es"), Some("en-US")), "es");
    }

    #[test]
    fn an_unknown_choice_counts_as_none() {
        assert_eq!(initial(Some("xx"), Some("es-CL")), "es");
        assert_eq!(initial(Some(""), None), "en");
    }
}
