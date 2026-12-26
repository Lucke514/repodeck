//! Traducción de teclado, mouse y pegado a los bytes que espera un programa de terminal.

use alacritty_terminal::term::TermMode;
use eframe::egui::{Key, Modifiers};

/// Bytes de una tecla especial o combinación. `None` si la tecla ya llega como texto.
pub fn encode_key(key: Key, mods: Modifiers, mode: TermMode) -> Option<Vec<u8>> {
    if mods.mac_cmd {
        // Edición de línea habitual en macOS.
        return match key {
            Key::Backspace => Some(b"\x15".to_vec()),
            Key::ArrowLeft => Some(b"\x01".to_vec()),
            Key::ArrowRight => Some(b"\x05".to_vec()),
            _ => None,
        };
    }

    let only_alt = mods.alt && !mods.ctrl && !mods.shift;
    let bytes: &[u8] = match key {
        // Claude Code entiende ESC CR como salto de línea sin enviar.
        Key::Enter if mods.shift || mods.alt => b"\x1b\r",
        Key::Enter => b"\r",
        Key::Tab if mods.shift => b"\x1b[Z",
        Key::Tab => b"\t",
        Key::Backspace if mods.alt => b"\x1b\x7f",
        Key::Backspace if mods.ctrl => b"\x08",
        Key::Backspace => b"\x7f",
        Key::Escape => b"\x1b",
        Key::ArrowLeft if only_alt => b"\x1bb",
        Key::ArrowRight if only_alt => b"\x1bf",
        Key::ArrowUp => return Some(cursor_key('A', mods, mode)),
        Key::ArrowDown => return Some(cursor_key('B', mods, mode)),
        Key::ArrowRight => return Some(cursor_key('C', mods, mode)),
        Key::ArrowLeft => return Some(cursor_key('D', mods, mode)),
        Key::Home => return Some(cursor_key('H', mods, mode)),
        Key::End => return Some(cursor_key('F', mods, mode)),
        Key::Insert => return Some(tilde_key(2, mods)),
        Key::Delete => return Some(tilde_key(3, mods)),
        Key::PageUp => return Some(tilde_key(5, mods)),
        Key::PageDown => return Some(tilde_key(6, mods)),
        Key::F1 => return Some(function_key('P', mods)),
        Key::F2 => return Some(function_key('Q', mods)),
        Key::F3 => return Some(function_key('R', mods)),
        Key::F4 => return Some(function_key('S', mods)),
        Key::F5 => return Some(tilde_key(15, mods)),
        Key::F6 => return Some(tilde_key(17, mods)),
        Key::F7 => return Some(tilde_key(18, mods)),
        Key::F8 => return Some(tilde_key(19, mods)),
        Key::F9 => return Some(tilde_key(20, mods)),
        Key::F10 => return Some(tilde_key(21, mods)),
        Key::F11 => return Some(tilde_key(23, mods)),
        Key::F12 => return Some(tilde_key(24, mods)),
        _ if mods.ctrl => return control_key(key, mods.alt),
        _ => return None,
    };
    Some(bytes.to_vec())
}

fn control_key(key: Key, alt: bool) -> Option<Vec<u8>> {
    let code = match key {
        Key::Space => 0x00,
        Key::OpenBracket => 0x1b,
        Key::Backslash => 0x1c,
        Key::CloseBracket => 0x1d,
        Key::Minus | Key::Slash => 0x1f,
        _ => match key.name().as_bytes() {
            [letter @ b'A'..=b'Z'] => letter & 0x1f,
            _ => return None,
        },
    };
    Some(if alt { vec![0x1b, code] } else { vec![code] })
}

/// Parámetro de modificadores de xterm; 1 es «ninguno».
fn modifier_param(mods: Modifiers) -> u8 {
    1 + u8::from(mods.shift) + 2 * u8::from(mods.alt) + 4 * u8::from(mods.ctrl)
}

fn cursor_key(letter: char, mods: Modifiers, mode: TermMode) -> Vec<u8> {
    match modifier_param(mods) {
        1 if mode.contains(TermMode::APP_CURSOR) => format!("\x1bO{letter}"),
        1 => format!("\x1b[{letter}"),
        param => format!("\x1b[1;{param}{letter}"),
    }
    .into_bytes()
}

fn function_key(letter: char, mods: Modifiers) -> Vec<u8> {
    match modifier_param(mods) {
        1 => format!("\x1bO{letter}"),
        param => format!("\x1b[1;{param}{letter}"),
    }
    .into_bytes()
}

fn tilde_key(code: u8, mods: Modifiers) -> Vec<u8> {
    match modifier_param(mods) {
        1 => format!("\x1b[{code}~"),
        param => format!("\x1b[{code};{param}~"),
    }
    .into_bytes()
}

/// Texto pegado. En modo bracketed se quita ESC para que el contenido no pueda cerrar el
/// pegado y hacerse pasar por teclas.
pub fn encode_paste(text: &str, mode: TermMode) -> Vec<u8> {
    if mode.contains(TermMode::BRACKETED_PASTE) {
        format!("\x1b[200~{}\x1b[201~", text.replace('\x1b', "")).into_bytes()
    } else {
        text.replace("\r\n", "\r").replace('\n', "\r").into_bytes()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mouse {
    Press,
    Release,
    Drag,
    WheelUp,
    WheelDown,
}

/// Evento de mouse en formato SGR; columna y línea parten de cero.
pub fn encode_mouse(event: Mouse, column: usize, line: usize) -> Vec<u8> {
    let (button, end) = match event {
        Mouse::Press => (0, 'M'),
        Mouse::Release => (0, 'm'),
        Mouse::Drag => (32, 'M'),
        Mouse::WheelUp => (64, 'M'),
        Mouse::WheelDown => (65, 'M'),
    };
    format!("\x1b[<{button};{};{}{end}", column + 1, line + 1).into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHIFT: Modifiers = Modifiers::SHIFT;
    const CTRL: Modifiers = Modifiers::CTRL;
    const NONE: Modifiers = Modifiers::NONE;

    fn key(key: Key, mods: Modifiers) -> Option<Vec<u8>> {
        encode_key(key, mods, TermMode::empty())
    }

    #[test]
    fn enter_submits_and_shift_enter_adds_a_line() {
        assert_eq!(key(Key::Enter, NONE).unwrap(), b"\r");
        assert_eq!(key(Key::Enter, SHIFT).unwrap(), b"\x1b\r");
    }

    #[test]
    fn control_letters() {
        assert_eq!(key(Key::C, CTRL).unwrap(), [3]);
        assert_eq!(key(Key::V, CTRL).unwrap(), [22]);
        assert_eq!(key(Key::C, NONE), None);
    }

    #[test]
    fn arrows_respect_application_mode_and_modifiers() {
        assert_eq!(key(Key::ArrowUp, NONE).unwrap(), b"\x1b[A");
        assert_eq!(
            encode_key(Key::ArrowUp, NONE, TermMode::APP_CURSOR).unwrap(),
            b"\x1bOA"
        );
        assert_eq!(key(Key::ArrowUp, CTRL).unwrap(), b"\x1b[1;5A");
        assert_eq!(key(Key::Tab, SHIFT).unwrap(), b"\x1b[Z");
    }

    #[test]
    fn paste_cannot_break_out_of_the_brackets() {
        let pasted = encode_paste("a\x1b[201~\nrm", TermMode::BRACKETED_PASTE);
        assert_eq!(pasted, b"\x1b[200~a[201~\nrm\x1b[201~");
        assert_eq!(encode_paste("a\r\nb\n", TermMode::empty()), b"a\rb\r");
    }

    #[test]
    fn mouse_is_one_based() {
        assert_eq!(encode_mouse(Mouse::Press, 0, 4), b"\x1b[<0;1;5M");
        assert_eq!(encode_mouse(Mouse::Release, 0, 4), b"\x1b[<0;1;5m");
    }
}
