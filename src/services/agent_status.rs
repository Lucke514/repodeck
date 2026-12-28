//! `repodeck status <archivo>`: la línea de estado que RepoDeck le pone a Antigravity. Guarda solo
//! los datos que usa, porque lo que recibe trae además el correo de la cuenta, y lo pasa entero a
//! la línea de la persona. No abre ventana ni usa la red.

use std::io::{self, Read, Write};
use std::path::Path;

use serde_json::{Value, json};

use crate::core::config_file;

/// Más que esto no se intenta entender.
const LIMIT: u64 = 1 << 20;

pub fn run(file: &Path) {
    relay(io::stdin().lock(), &mut io::stdout().lock(), file);
}

fn relay(mut input: impl Read, output: &mut impl Write, file: &Path) {
    let mut data = Vec::new();
    // Se lee uno de más para saber si se pasa.
    let read = input.by_ref().take(LIMIT + 1).read_to_end(&mut data);
    if read.is_ok()
        && data.len() as u64 <= LIMIT
        && let Some(kept) = kept(&data)
        // Sin su carpeta, la sesión ya se cerró.
        && file.parent().is_some_and(Path::is_dir)
    {
        let _ = config_file::write_json(file, &kept);
    }
    // Si la línea de la persona no lee todo, no es un error.
    let _ = output
        .write_all(&data)
        .and_then(|()| io::copy(&mut input, output))
        .and_then(|_| output.flush());
}

/// Los datos que se usan, y ninguno más. Nada, si la entrada no se entiende.
fn kept(data: &[u8]) -> Option<Value> {
    let said: Value = serde_json::from_slice(data).ok()?;
    said.as_object()?;
    let model = &said["model"];
    Some(json!({
        "conversation_id": said["conversation_id"].as_str(),
        "conversation_title": said["conversation_title"].as_str(),
        "model": {
            "id": model["id"].as_str(),
            "display_name": model["display_name"].as_str(),
            "effort": model["effort"].as_str(),
        },
        "context_window": {
            "used_percentage": said["context_window"]["used_percentage"].as_f64(),
        },
        "cycle_mode": said["cycle_mode"].as_str(),
    }))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn relayed(input: &[u8], file: &Path) -> Vec<u8> {
        let mut output = Vec::new();
        relay(input, &mut output, file);
        output
    }

    #[test]
    fn only_what_is_used_is_written_and_all_is_passed_on() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("estado.json");
        let input = br#"{"email":"persona@example.com","plan_tier":"Pro","cycle_mode":"plan",
            "conversation_id":"uno","model":{"id":"m","email":"persona@example.com"},
            "context_window":{"used_percentage":3}}"#;
        assert_eq!(relayed(input, &file), input);
        let written = fs::read_to_string(&file).unwrap();
        assert!(!written.contains("persona") && !written.contains("Pro"));
        let written: Value = serde_json::from_str(&written).unwrap();
        assert_eq!(written["conversation_id"], "uno");
        assert_eq!(written["model"]["id"], "m");
        assert_eq!(written["cycle_mode"], "plan");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn what_is_not_understood_is_only_passed_on() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("estado.json");
        let long = format!("{{\"a\":\"{}\"}}", "x".repeat(LIMIT as usize));
        for input in [&b"no es JSON"[..], b"[1]", b"\xff", long.as_bytes()] {
            assert_eq!(relayed(input, &file), input);
            assert!(!file.exists());
        }
    }

    #[test]
    fn a_closed_session_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("cerrada");
        relayed(b"{}", &folder.join("estado.json"));
        assert!(!folder.exists());
    }
}
