//! Cómo va en un mensaje para un agente el texto que escribió otro: a la vista, delimitado y sin
//! `@` que adjunten archivos.

/// Si no se ve, o cambia cómo se lee lo que lo rodea: saltos de línea, caracteres de control, de
/// dirección, de ancho cero y espacios que no son el común.
fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{a0}'
                | '\u{ad}'
                | '\u{34f}'
                | '\u{61c}'
                | '\u{115f}'
                | '\u{1160}'
                | '\u{1680}'
                | '\u{17b4}'
                | '\u{17b5}'
                | '\u{180b}'..='\u{180f}'
                | '\u{2000}'..='\u{200f}'
                | '\u{2028}'..='\u{202f}'
                | '\u{205f}'..='\u{206f}'
                | '\u{2800}'
                | '\u{3000}'
                | '\u{3164}'
                | '\u{fe00}'..='\u{fe0f}'
                | '\u{feff}'
                | '\u{ffa0}'
                | '\u{fff0}'..='\u{fffb}'
                | '\u{1bca0}'..='\u{1bca3}'
                | '\u{1d173}'..='\u{1d17a}'
                | '\u{e0000}'..='\u{e0fff}'
        )
}

/// Cómo se dibuja un carácter que de otro modo no se vería.
pub fn escape(c: char) -> Option<String> {
    is_hidden(c).then(|| match c {
        '\n' => "‹\\n›".to_owned(),
        '\r' => "‹\\r›".to_owned(),
        '\t' => "‹\\t›".to_owned(),
        other => format!("‹U+{:04X}›", u32::from(other)),
    })
}

/// Una letra de otra escritura que se confunde con una latina, o se hace pasar por una.
fn is_lookalike(c: char) -> bool {
    c.is_alphabetic()
        && matches!(
            c,
            // Griego, cirílico y armenio.
            '\u{370}'..='\u{58f}'
                | '\u{13a0}'..='\u{13ff}'
                | '\u{1c80}'..='\u{1c8f}'
                | '\u{1f00}'..='\u{1fff}'
                | '\u{2100}'..='\u{214f}'
                | '\u{2c80}'..='\u{2cff}'
                | '\u{2de0}'..='\u{2dff}'
                | '\u{a4d0}'..='\u{a4ff}'
                | '\u{a640}'..='\u{a69f}'
                | '\u{ab70}'..='\u{abbf}'
                | '\u{ff00}'..='\u{ff5e}'
                | '\u{1d400}'..='\u{1d7ff}'
        )
}

/// El texto en trozos, con todo a la vista. Cada uno dice si es una marca: algo que no se vería,
/// un espacio de los extremos o, en un comando, el código de una letra que parece latina y no es.
pub fn drawn(text: &str, is_command: bool) -> Vec<(String, bool)> {
    let start = text.len() - text.trim_start_matches(' ').len();
    let end = text.trim_end_matches(' ').len();
    let code = |c: char| format!("‹U+{:04X}›", u32::from(c));
    let mut pieces = Vec::new();
    let mut plain = String::new();
    for (at, c) in text.char_indices() {
        let is_edge = c == ' ' && (at < start || at >= end);
        let mark = if is_edge {
            Some(code(c))
        } else if let Some(shown) = escape(c) {
            Some(shown)
        } else {
            plain.push(c);
            if !(is_command && is_lookalike(c)) {
                continue;
            }
            Some(code(c))
        };
        if !plain.is_empty() {
            pieces.push((std::mem::take(&mut plain), false));
        }
        pieces.extend(mark.map(|mark| (mark, true)));
    }
    pieces.push((plain, false));
    pieces
}

fn joined(text: &str, is_command: bool) -> String {
    let pieces = drawn(text, is_command).into_iter();
    pieces.map(|(piece, _)| piece).collect()
}

/// El texto con todo a la vista.
pub fn visible(text: &str) -> String {
    joined(text, false)
}

/// Un comando con todo a la vista.
pub fn visible_command(command: &str) -> String {
    joined(command, true)
}

/// El texto sin lo que no se ve, salvo los saltos de línea y las tabulaciones: se pega en una
/// terminal.
pub(crate) fn clean(text: &str) -> String {
    let kept = |c: &char| matches!(c, '\n' | '\t') || !is_hidden(*c);
    text.chars().filter(kept).collect()
}

/// Claude Code adjunta el archivo que nombre una `@`, salvo que siga a una letra o un número: a
/// las demás se les pone `\` delante.
pub(crate) fn without_mentions(text: &str) -> String {
    let mut safe = String::with_capacity(text.len());
    let mut before = None;
    for c in text.chars() {
        if c == '@' && !before.is_some_and(char::is_alphanumeric) {
            safe.push('\\');
        }
        safe.push(c);
        before = Some(c);
    }
    safe
}

/// Un bloque que su contenido no puede cerrar: la cerca es más larga que cualquiera que traiga.
pub(crate) fn fenced(content: &str) -> String {
    let longest = content.split(|c| c != '`').map(str::len).max();
    let fence = "`".repeat(longest.unwrap_or(0).max(2) + 1);
    format!("{fence}\n{content}\n{fence}")
}
