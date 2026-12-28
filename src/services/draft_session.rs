//! La sesión de Claude Code en la que se define un borrador.

use std::hash::{BuildHasher, RandomState};
use std::time::Instant;

use eframe::egui::Context;
use rust_i18n::t;

use crate::core::theme;
use crate::services::draft::Draft;
use crate::services::guard::Guard;
use crate::services::terminal::Terminal;
use crate::services::tools::Tools;

pub use crate::services::agent::claude::Dialogue;

pub fn open_claude(
    draft: &Draft,
    session: &[&str],
    prompt: Option<&str>,
    ctx: &Context,
    tools: &Tools,
    guard: &Guard,
    dialogue: &Dialogue,
) -> Result<Terminal, String> {
    let arguments = draft.arguments(session, prompt, dialogue.setting(&["PermissionRequest"]));
    let mut argv = vec!["claude"];
    argv.extend(arguments.iter().map(String::as_str));
    let mut command = tools.command(&argv).drawn_for(theme::current());
    if let Some((name, key)) = dialogue.variable() {
        command = command.env(name, key);
    }
    let terminal = guard.spawn(ctx, command, draft.root(), draft.root());
    terminal.map_err(|err| t!("error.terminal", err = err).into_owned())
}

/// Un identificador al azar, con la forma de un UUID versión 4.
pub fn new_id() -> String {
    let random = || RandomState::new().hash_one(Instant::now());
    let (a, b) = (random(), random());
    format!(
        "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
        a >> 32,
        (a >> 16) & 0xffff,
        a & 0xfff,
        0x8000 | ((b >> 48) & 0x3fff),
        b & 0xffff_ffff_ffff
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_ids_have_the_shape_claude_code_accepts() {
        let id = new_id();
        let lengths: Vec<_> = id.split('-').map(str::len).collect();
        assert_eq!(lengths, [8, 4, 4, 4, 12]);
        assert_eq!(&id[14..15], "4");
        assert!("89ab".contains(&id[19..20]), "{id}");
        assert_ne!(id, new_id());
    }
}
