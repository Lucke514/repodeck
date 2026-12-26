//! El encabezado YAML de una skill o un subagente, y el texto que lo sigue.

use serde_json::{Map, Value};

/// Encabezado y cuerpo. Sin encabezado, todo es cuerpo.
pub fn split(text: &str) -> (Option<&str>, &str) {
    let rest = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"));
    let Some(rest) = rest else {
        return (None, text);
    };
    let mut at = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end() == "---" {
            return (Some(&rest[..at]), &rest[at + line.len()..]);
        }
        at += line.len();
    }
    (None, text)
}

pub fn parse(header: &str) -> Result<Map<String, Value>, String> {
    if header.trim().is_empty() {
        return Ok(Map::new());
    }
    serde_saphyr::from_str(header).map_err(|err| err.to_string())
}

/// Cambia un campo del encabezado, o lo quita con `None`. El resto queda tal como estaba, también
/// los campos que RepoDeck no conoce.
pub fn set(text: &str, field: &str, value: Option<&str>) -> String {
    let (header, body) = split(text);
    let mut out = String::from("---\n");
    let new = value.map(|value| format!("{field}: {}\n", scalar(value)));
    let mut written = false;
    let mut skipping = false;
    for line in header.unwrap_or_default().split_inclusive('\n') {
        let top_level = !line.starts_with([' ', '\t', '-', '#']) && !line.trim().is_empty();
        if top_level {
            skipping = line
                .split_once(':')
                .is_some_and(|(key, _)| key.trim() == field);
            if skipping && !written {
                out.push_str(new.as_deref().unwrap_or_default());
                written = true;
            }
        }
        if !skipping {
            out.push_str(line);
        }
    }
    if !written {
        out.push_str(new.as_deref().unwrap_or_default());
    }
    out + "---\n" + body
}

/// Un valor de texto en YAML, entre comillas solo si hace falta.
fn scalar(value: &str) -> String {
    let plain = !value.is_empty()
        && value.trim() == value
        && value.starts_with(|c: char| c.is_alphabetic())
        && !value.contains(['\n', '\t', '"', '\\', '#', '{', '}', '[', ']'])
        && !value.contains(": ")
        && !value.ends_with(':')
        && !["true", "false", "null", "yes", "no", "on", "off"]
            .contains(&value.to_lowercase().as_str());
    if plain {
        value.to_owned()
    } else {
        // Un texto entre comillas de JSON significa lo mismo en YAML.
        Value::from(value).to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AGENT: &str =
        "---\nname: revisor\n# nota\ntools:\n  - Read\n  - Grep\nhooks: {}\n---\nHola\n";

    #[test]
    fn splits_header_and_body() {
        let (header, body) = split(AGENT);
        assert_eq!(body, "Hola\n");
        let fields = parse(header.unwrap()).unwrap();
        assert_eq!(fields["name"], "revisor");
        assert_eq!(fields["tools"], serde_json::json!(["Read", "Grep"]));
        assert_eq!(split("Hola\n---\n"), (None, "Hola\n---\n"));
        assert_eq!(split("---\nname: x\n").0, None);
        assert_eq!(split("---\r\nname: x\r\n---\r\nHola").1, "Hola");
        assert!(parse("name: [").is_err());
    }

    #[test]
    fn changing_a_field_keeps_the_others() {
        assert_eq!(
            set(AGENT, "tools", Some("Read, Bash")),
            AGENT.replace("tools:\n  - Read\n  - Grep\n", "tools: Read, Bash\n")
        );
        assert_eq!(
            set(AGENT, "tools", None),
            AGENT.replace("tools:\n  - Read\n  - Grep\n", "")
        );
        assert_eq!(
            set(AGENT, "model", Some("opus")),
            AGENT.replace("hooks: {}\n", "hooks: {}\nmodel: opus\n")
        );
        assert_eq!(set("Hola", "name", Some("x")), "---\nname: x\n---\nHola");
    }

    #[test]
    fn any_text_survives_the_round_trip() {
        for text in [
            "Revisa: todo, siempre",
            "",
            "true",
            "- uno",
            "con \"comillas\" y \\",
            "dos\nlíneas",
            "¿Úsala? Sí #1",
            "termina:",
            " espacios ",
            "@algo",
        ] {
            let written = set("", "description", Some(text));
            let fields = parse(split(&written).0.unwrap()).unwrap();
            assert_eq!(fields["description"], text, "{written}");
        }
    }
}
