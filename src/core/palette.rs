//! La búsqueda de la paleta de comandos: qué filas coinciden con lo escrito, en qué orden y qué
//! tramos se destacan. No distingue mayúsculas ni tildes.

use std::ops::Range;

/// Una fila donde buscar. `group` manda en el orden.
pub struct Entry<'a, G> {
    pub group: G,
    pub name: &'a str,
    /// Vacío si la fila no es de un repo.
    pub repo: &'a str,
    pub workspace: &'a str,
}

/// Una fila que coincide, con los tramos de cada texto que se destacan, en bytes del original.
#[derive(Debug, PartialEq, Eq)]
pub struct Found {
    /// Su número entre las filas recibidas.
    pub at: usize,
    pub name: Vec<Range<usize>>,
    pub repo: Vec<Range<usize>>,
    pub workspace: Vec<Range<usize>>,
}

/// Las filas que tienen cada palabra escrita en su nombre, su repo o su workspace. Van por grupo
/// y, dentro de él, primero las que su nombre comienza con lo escrito; el resto conserva su orden.
pub fn search<G: Ord + Copy>(query: &str, entries: &[Entry<'_, G>]) -> Vec<Found> {
    let query = Folded::new(query).text;
    let words: Vec<_> = query.split_whitespace().collect();
    let start = words.join(" ");
    let mut found = Vec::new();
    for (at, entry) in entries.iter().enumerate() {
        let fields = [entry.name, entry.repo, entry.workspace].map(Folded::new);
        let is_in = |word: &&str| fields.iter().any(|field| field.text.contains(word));
        if !words.iter().all(is_in) {
            continue;
        }
        let later = !fields[0].text.starts_with(&start);
        let [name, repo, workspace] = fields.map(|field| field.ranges(&words));
        let row = Found {
            at,
            name,
            repo,
            workspace,
        };
        found.push(((entry.group, later), row));
    }
    found.sort_by_key(|(order, _)| *order);
    found.into_iter().map(|(_, row)| row).collect()
}

/// Un texto sin mayúsculas ni tildes, que recuerda de dónde salió cada letra.
struct Folded {
    text: String,
    /// Por cada byte de `text`, el tramo del original del que viene.
    from: Vec<Range<usize>>,
}

impl Folded {
    fn new(original: &str) -> Self {
        let mut text = String::with_capacity(original.len());
        let mut from: Vec<Range<usize>> = Vec::with_capacity(original.len());
        for (at, letter) in original.char_indices() {
            let end = at + letter.len_utf8();
            // Una tilde escrita aparte es parte de la letra anterior.
            if matches!(letter, '\u{300}'..='\u{302}' | '\u{308}') {
                let last = from.last().map(|last| last.start);
                for range in from.iter_mut().rev() {
                    if Some(range.start) != last {
                        break;
                    }
                    range.end = end;
                }
                continue;
            }
            let plain = plain(letter);
            text.push(plain);
            from.extend(std::iter::repeat_n(at..end, plain.len_utf8()));
        }
        Self { text, from }
    }

    /// Dónde están las palabras, en el original. Los tramos que se tocan van juntos.
    fn ranges(&self, words: &[&str]) -> Vec<Range<usize>> {
        let mut ranges: Vec<_> = words
            .iter()
            .flat_map(|word| {
                self.text
                    .match_indices(word)
                    .map(|(at, word)| self.from[at].start..self.from[at + word.len() - 1].end)
            })
            .collect();
        ranges.sort_by_key(|range| range.start);
        ranges.dedup_by(|next, kept| {
            let touches = next.start <= kept.end;
            if touches {
                kept.end = kept.end.max(next.end);
            }
            touches
        });
        ranges
    }
}

/// La minúscula sin tilde. La `ñ` es otra letra.
fn plain(letter: char) -> char {
    // «İ» en minúscula son dos caracteres: basta el primero.
    let lower = letter.to_lowercase().next().unwrap_or(letter);
    match lower {
        'á' | 'à' | 'â' | 'ä' | 'ã' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    fn entry<'a>(group: u8, name: &'a str, repo: &'a str, workspace: &'a str) -> Entry<'a, u8> {
        Entry {
            group,
            name,
            repo,
            workspace,
        }
    }

    fn order(query: &str, entries: &[Entry<'_, u8>]) -> Vec<usize> {
        search(query, entries).iter().map(|row| row.at).collect()
    }

    /// Lo que se destaca del nombre.
    fn marked<'a>(query: &str, name: &'a str) -> Vec<&'a str> {
        let found = search(query, &[entry(0, name, "", "")]);
        found[0].name.iter().map(|it| &name[it.clone()]).collect()
    }

    #[test]
    fn every_word_is_in_the_name_the_repo_or_the_workspace() {
        let entries = [
            entry(0, "Moneda en los pedidos", "api", "tienda"),
            entry(0, "Pruebas de pago", "web", "tienda"),
        ];
        assert_eq!(order("moneda", &entries), [0]);
        assert_eq!(order("api", &entries), [0]);
        assert_eq!(order("tienda", &entries), [0, 1]);
        assert_eq!(order("  pago   web tienda ", &entries), [1]);
        assert!(order("pago api", &entries).is_empty());
        // Los errores de escritura no se perdonan.
        assert!(order("pedios", &entries).is_empty());
    }

    #[test]
    fn capitals_and_accents_do_not_matter() {
        assert_eq!(marked("revision", "Revisión"), ["Revisión"]);
        assert_eq!(marked("ÚLTIMO", "lo ultimo"), ["ultimo"]);
        // Con la tilde escrita aparte.
        assert_eq!(marked("revision", "Revisio\u{301}n"), ["Revisio\u{301}n"]);
        assert_eq!(marked("o", "Revisio\u{301}"), ["o\u{301}"]);
        assert!(search("ano", &[entry(0, "año", "", "")]).is_empty());
    }

    #[test]
    fn what_is_marked_fits_the_original_text() {
        // Estas cambian de largo al pasar a minúscula.
        assert_eq!(marked("istanbul", "İstanbul ya"), ["İstanbul"]);
        assert_eq!(marked("api", "İİ api"), ["api"]);
        assert_eq!(marked("k api", "\u{212a} api"), ["\u{212a}", "api"]);
        assert_eq!(marked("ped edid", "Pedidos"), ["Pedid"]);
        assert_eq!(marked("a", "aba"), ["a", "a"]);
        let found = search("api ti", &[entry(0, "x", "api", "tienda")]);
        assert_eq!(found[0].repo, std::slice::from_ref(&(0..3)));
        assert_eq!(found[0].workspace, std::slice::from_ref(&(0..2)));
    }

    #[test]
    fn by_group_and_first_what_begins_with_it() {
        let entries = [
            entry(1, "api", "", ""),
            entry(0, "Revisar api", "", ""),
            entry(0, "Otra cosa", "api", ""),
            entry(0, "Ápi lenta", "", ""),
        ];
        assert_eq!(order("api", &entries), [3, 1, 2, 0]);
    }

    /// `cargo test --release --lib core::palette -- --ignored --nocapture`
    #[test]
    #[ignore = "mide cuánto tarda; no comprueba nada más"]
    fn how_long_five_hundred_rows_take() {
        let names: Vec<_> = (0..500)
            .map(|n| format!("Revisión de los pedidos número {n}"))
            .collect();
        let entries: Vec<_> = names
            .iter()
            .map(|name| entry(0, name, "servicio-de-pagos", "mi-workspace"))
            .collect();
        let queries = ["r", "revis", "pedidos pagos", "numero 4", "nada"];
        let mut times: Vec<_> = (0..200)
            .map(|n| {
                let start = Instant::now();
                std::hint::black_box(search(queries[n % queries.len()], &entries));
                start.elapsed()
            })
            .collect();
        times.sort();
        let median = (times[99] + times[100]) / 2;
        println!("mediana {median:?}, p95 {:?}", times[189]);
        assert!(times[189].as_millis() < 16);
    }
}
