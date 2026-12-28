//! Lo que se entiende de la pantalla de Claude Code: si espera algo que solo se responde ahí.

use crate::services::agent::Demand;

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

/// La línea donde se escribe está a la vista y vacía: una sola línea, sin nada después de `❯`,
/// entre dos rayas. Con `!` al comienzo, un texto pegado o varias líneas no lo está.
pub fn is_input_empty(solid_text: &str) -> bool {
    let lines: Vec<_> = solid_text.lines().map(str::trim).collect();
    let mut boxes = lines.windows(3).rev();
    let input = boxes.find(|three| three[0].starts_with('─') && three[1].starts_with('❯'));
    input.is_some_and(|three| three[1] == "❯" && three[2].starts_with('─'))
}

/// Lo que hay a medio escribir.
#[derive(Debug, PartialEq, Eq)]
pub struct Typed {
    /// Con el `!` de un comando.
    pub text: String,
    /// Es más largo que la pantalla, y se ve una parte.
    pub is_cut: bool,
}

/// Lo que hay en la línea donde se escribe. Nada, si no está a la vista o está vacía.
pub fn typed(solid_text: &str) -> Option<Typed> {
    let lines: Vec<_> = solid_text.lines().map(str::trim).collect();
    let rules: Vec<_> = (0..lines.len())
        .filter(|at| lines[*at].starts_with('─'))
        .collect();
    // La raya dice cuántas líneas quedan fuera: `─── ↑ 3 more ───`.
    let hides = |at: usize| lines[at].contains(['↑', '↓']);
    let text = |inside: &str, is_cut| Typed {
        text: inside.trim().to_owned(),
        is_cut,
    };
    let input = rules.windows(2).rev().find_map(|pair| {
        let inside = lines[pair[0] + 1..pair[1]].join("\n");
        let is_cut = hides(pair[0]) || hides(pair[1]);
        match inside.strip_prefix('❯') {
            Some(rest) => Some(text(rest, is_cut)),
            None => (is_cut || inside.starts_with('!')).then(|| text(&inside, is_cut)),
        }
    });
    input.filter(|typed| !typed.text.is_empty())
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

    #[test]
    fn only_an_input_known_to_be_empty_is_free() {
        assert!(is_input_empty("● listo\n────\n❯\u{a0}   \n────\n  atajos"));
        for busy in [
            "────\n❯ a medias\n────",
            "────\n❯\n  segunda línea\n────",
            "────\n! ls\n────",
            "────\n❯ [Pasted text #1 +9 lines]\n────",
            // Lo dicho antes no es la línea donde se escribe.
            "❯ responde\n● listo",
            "",
        ] {
            assert!(!is_input_empty(busy), "{busy}");
        }
    }

    #[test]
    fn what_is_typed_is_read_only_from_the_input() {
        for (screen, expected) in [
            (
                "❯ responde\n────\n❯ a medias\n────\n  atajos",
                Some(("a medias", false)),
            ),
            ("────\n❯ una\n  dos\n────", Some(("una\ndos", false))),
            ("────\n! ls\n────", Some(("! ls", false))),
            ("────\n!\n────", Some(("!", false))),
            // Lo que no cabe se recorta, y el `❯` puede quedar fuera.
            (
                "─── ↑ 1 more ───\n  dos\n  tres\n────",
                Some(("dos\ntres", true)),
            ),
            ("────\n❯\u{a0}  \n────", None),
            // Sin la línea a la vista no se sabe, y una lista no lo es.
            ("❯ responde\n● listo", None),
            ("────\n¿Confías?\n❯ 1. Sí\n  2. No", None),
            ("", None),
        ] {
            let typed = typed(screen);
            let typed = typed.as_ref().map(|it| (&*it.text, it.is_cut));
            assert_eq!(typed, expected, "{screen}");
        }
    }
}
