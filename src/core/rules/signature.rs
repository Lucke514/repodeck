//! Las firmas que los agentes dejan en un mensaje de commit, y cómo quitarlas.

use std::borrow::Cow;

use crate::core::provider::Provider;

/// Cómo firma un agente. Sumar una firma es cambiar esta lista.
struct Agent {
    /// Como se nombra en «Generated with …».
    product: &'static str,
    /// El correo de su `Co-Authored-By`. Un coautor con otro correo es una persona.
    email: Option<&'static str>,
    /// Su nombre como coautor, cuando no se conoce un correo suyo.
    name: Option<&'static str>,
    /// Cómo empieza el enlace a una sesión.
    session: Option<&'static str>,
}

const AGENTS: [Agent; 3] = [
    Agent {
        product: Provider::Claude.name(),
        email: Some("noreply@anthropic.com"),
        name: None,
        session: Some("https://claude.ai/code/session_"),
    },
    Agent {
        product: "Codex",
        email: Some("noreply@openai.com"),
        name: None,
        session: None,
    },
    Agent {
        product: "Antigravity",
        email: None,
        name: Some("Antigravity"),
        session: None,
    },
];

/// La línea que separa el mensaje de lo que `git commit -v` muestra debajo.
const SCISSORS: &str = "# ------------------------ >8 ------------------------";

/// El mensaje y, aparte, lo que hay desde la línea de tijeras, que Git descarta.
pub(super) fn split_scissors(message: &str) -> (&str, &str) {
    let mut at = 0;
    for line in message.split_inclusive('\n') {
        if line.trim_end() == SCISSORS {
            break;
        }
        at += line.len();
    }
    message.split_at(at)
}

/// Vacía o comentario: no es parte del mensaje que escribe Git desde el editor.
fn is_filler(line: &str) -> bool {
    line.trim().is_empty() || line.starts_with('#')
}

/// El mensaje sin las firmas de los agentes. Lo demás queda byte a byte, salvo las líneas vacías
/// junto a una firma que quedarían al final.
pub fn strip(message: &str) -> Cow<'_, str> {
    let (written, cut) = split_scissors(message);
    let mut kept = Vec::new();
    // Cuántas líneas se habían conservado al quitar la última firma.
    let mut removed_at = None;
    for line in written.split_inclusive('\n') {
        if is_signature(line.trim_end()) {
            removed_at = Some(kept.len());
        } else {
            kept.push(line);
        }
    }
    let Some(removed_at) = removed_at else {
        return Cow::Borrowed(message);
    };
    let tail = &kept[removed_at..];
    if tail.iter().all(|line| is_filler(line)) {
        let blank = |line: &&str| line.trim().is_empty();
        let from = kept[..removed_at].iter().rposition(|line| !blank(line));
        // Las de después separan un comentario que se queda.
        let to = if tail.iter().all(blank) {
            kept.len()
        } else {
            removed_at
        };
        kept.drain(from.map_or(0, |last| last + 1)..to);
    }
    Cow::Owned(kept.concat() + cut)
}

/// `line` va sin los espacios del final. Con sangría es una cita, no una firma.
fn is_signature(line: &str) -> bool {
    is_co_author(line) || is_generated_with(line) || is_session(line)
}

fn is_co_author(line: &str) -> bool {
    const KEY: &str = "co-authored-by:";
    let Some((key, author)) = line.split_at_checked(KEY.len()) else {
        return false;
    };
    if !key.eq_ignore_ascii_case(KEY) {
        return false;
    }
    let (name, email) = author.split_once('<').unwrap_or((author, ""));
    let (name, email) = (name.trim(), email.trim_end_matches('>').trim());
    let is =
        |known: Option<&str>, found: &str| known.is_some_and(|k| k.eq_ignore_ascii_case(found));
    AGENTS
        .iter()
        .any(|agent| is(agent.email, email) || is(agent.name, name))
}

/// «🤖 Generated with [Claude Code](https://…)», con o sin emoji, enlace y punto.
fn is_generated_with(line: &str) -> bool {
    // Solo un emoji delante: con sangría es una cita y con `-` o `*`, un punto de una lista.
    let line = match line.trim_start_matches(is_emoji) {
        after if after.len() < line.len() => after.trim_start_matches(' '),
        all => all,
    };
    let Some(rest) = line.strip_prefix("Generated with ") else {
        return false;
    };
    let rest = rest.strip_suffix('.').unwrap_or(rest);
    AGENTS.iter().any(|agent| {
        let linked = rest
            .strip_prefix('[')
            .and_then(|rest| rest.strip_prefix(agent.product))
            .and_then(|rest| rest.strip_prefix("]("))
            .and_then(|rest| rest.strip_suffix(')'))
            .is_some_and(|url| url.starts_with("https://") && !url.contains([' ', ')']));
        linked || rest == agent.product
    })
}

/// Los signos y pictogramas, con lo que los une o les cambia el aspecto.
fn is_emoji(c: char) -> bool {
    matches!(c, '\u{200D}' | '\u{FE0F}' | '\u{2600}'..='\u{27BF}' | '\u{1F000}'..='\u{1FAFF}')
}

/// El enlace solo en su línea, o como `Claude-Session:`.
fn is_session(line: &str) -> bool {
    let url = line.strip_prefix("Claude-Session: ").unwrap_or(line);
    AGENTS
        .iter()
        .filter_map(|agent| agent.session)
        .any(|start| {
            url.strip_prefix(start)
                .is_some_and(|id| !id.is_empty() && !id.contains(char::is_whitespace))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_known_signature_is_removed() {
        for line in [
            "Co-Authored-By: Claude <noreply@anthropic.com>",
            "co-authored-by: Claude Opus 4.5 (1M context) <noreply@anthropic.com>",
            "CO-AUTHORED-BY: Codex <noreply@openai.com>",
            "Co-authored-by: Antigravity <algo@example.com>",
            "Co-authored-by: Antigravity",
            "🤖 Generated with [Claude Code](https://claude.com/claude-code)",
            "Generated with [Claude Code](https://claude.ai/code)",
            "Generated with Claude Code",
            "Generated with [Codex](https://openai.com/codex/).",
            "Generated with Codex.",
            "Generated with Antigravity",
            "Claude-Session: https://claude.ai/code/session_01Ab",
            "https://claude.ai/code/session_01Ab",
        ] {
            let message = format!("feat: algo\n\n{line}\n");
            assert_eq!(strip(&message), "feat: algo\n", "{line}");
        }
    }

    #[test]
    fn people_and_prose_stay() {
        for line in [
            "Co-Authored-By: Ana <ana@example.com>",
            "Co-Authored-By: Claude <claude@example.com>",
            "Co-Authored-By: Claude Dupont <claude.dupont@anthropic.com>",
            "    Co-Authored-By: Claude <noreply@anthropic.com>",
            "Se quita Co-Authored-By: Claude <noreply@anthropic.com>",
            "Generated with protoc",
            "- Generated with Claude Code",
            "* Generated with [Codex](https://openai.com/codex/)",
            "• Generated with Claude Code",
            "Generated with Claude Code and then edited by hand",
            "Ver https://claude.ai/code/session_01Ab antes",
            "ñandú",
        ] {
            let message = format!("feat: algo\n\n{line}\n");
            assert!(matches!(strip(&message), Cow::Borrowed(_)), "{line}");
        }
    }

    #[test]
    fn the_rest_is_kept_byte_by_byte() {
        let message = "feat: algo  \r\n\r\n\tcuerpo\r\n\r\n🤖 Generated with [Claude Code](https://claude.com/claude-code)\r\n\r\nCo-Authored-By: Claude <noreply@anthropic.com>\r\nCo-Authored-By: Ana <ana@example.com>\r\n";
        assert_eq!(
            strip(message),
            "feat: algo  \r\n\r\n\tcuerpo\r\n\r\n\r\nCo-Authored-By: Ana <ana@example.com>\r\n"
        );
        let last = "fix: x\n\ncuerpo\n\n🤖 Generated with Claude Code\n\nCo-Authored-By: Claude <noreply@anthropic.com>";
        assert_eq!(strip(last), "fix: x\n\ncuerpo\n");
        assert_eq!(
            strip("Co-Authored-By: Claude <noreply@anthropic.com>\n"),
            ""
        );
        // Las líneas vacías que ya estaban no se tocan si no quedan al final.
        assert_eq!(strip("a\n\n\n"), "a\n\n\n");
    }

    #[test]
    fn only_the_blank_lines_next_to_a_signature_go_with_it() {
        let signature = "Co-Authored-By: Claude <noreply@anthropic.com>";
        let message = format!("fix: x\n\n#123\n\n{signature}\n");
        assert_eq!(strip(&message), "fix: x\n\n#123\n");
        let message = format!("fix: x\n\n{signature}\n\n#123\n");
        assert_eq!(strip(&message), "fix: x\n\n#123\n");
    }

    #[test]
    fn git_comments_and_what_is_below_the_scissors_stay() {
        let message = format!(
            "feat: x\n\nCo-Authored-By: Claude <noreply@anthropic.com>\n# comentario\n{SCISSORS}\ndiff\nCo-Authored-By: Claude <noreply@anthropic.com>\n"
        );
        let expected = format!(
            "feat: x\n# comentario\n{SCISSORS}\ndiff\nCo-Authored-By: Claude <noreply@anthropic.com>\n"
        );
        assert_eq!(strip(&message), expected);
    }
}
