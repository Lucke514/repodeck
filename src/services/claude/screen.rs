//! Lo que se entiende de la pantalla de Claude Code: si espera algo que solo se responde ahí.

/// Lo que pide en la terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Demand {
    /// Confiar en la carpeta.
    Trust,
    Other,
}

/// Una lista para elegir ocupa el lugar de la línea donde se escribe.
pub fn demand(text: &str) -> Option<Demand> {
    let mut lines = text.lines().map(str::trim_start).rev();
    let last = lines.find_map(|line| line.strip_prefix('❯'))?;
    let number: String = last
        .trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    let is_list = !number.is_empty() && last.trim_start()[number.len()..].starts_with('.');
    is_list.then(|| {
        if text.to_lowercase().contains("trust") {
            Demand::Trust
        } else {
            Demand::Other
        }
    })
}

/// Está la línea donde se escribe, bajo una raya.
pub fn has_input(text: &str) -> bool {
    let lines: Vec<_> = text.lines().map(str::trim).collect();
    lines
        .windows(2)
        .any(|pair| pair[0].starts_with('─') && pair[1].starts_with('❯'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_to_choose_from_is_told_apart_from_the_input() {
        let trust =
            "────\nDo you trust the files in this folder?\n\n❯ 1. Yes, proceed\n  2. No, exit";
        assert_eq!(demand(trust), Some(Demand::Trust));
        assert_eq!(
            demand("Elige\n ❯ 2. Dark mode\n   3. Light"),
            Some(Demand::Other)
        );
        // Lo que escribió la persona no es una lista: debajo sigue la línea donde se escribe.
        let talking = "❯ 1. arregla esto\n● listo\n────\n❯ \n────";
        assert_eq!(demand(talking), None);
        assert!(has_input(talking));
        assert!(!has_input(trust));
        assert_eq!(demand(""), None);
    }
}
