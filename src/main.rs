use std::path::{Path, PathBuf};

use eframe::egui;
use repodeck::app::App;
use repodeck::services::update::{self, Channel, Reopen};
use repodeck::services::{agent_status, git_hook};

/// Marcas que deja una sesión de Claude Code en su entorno. Si RepoDeck se abre desde una,
/// las sesiones que lance no deben creerse anidadas.
const NESTED_SESSION_VARS: [&str; 4] = [
    "CLAUDECODE",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_SSE_PORT",
];

/// Lo que Git deja a sus hooks sobre el repo en que corren. Una app abierta desde uno no debe
/// heredarlo: Git miraría ese repo en vez del que se le pide.
const GIT_VARS: [&str; 6] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_PREFIX",
];

const ICON: &[u8] = include_bytes!("../packaging/repodeck.png");

fn main() -> eframe::Result {
    // Git llama a este programa como hook, y Antigravity como línea de estado: hace lo suyo y
    // termina, sin abrir nada.
    let mut args = std::env::args_os().skip(1);
    match args.next() {
        Some(arg) if arg == "hook" => {
            std::process::exit(git_hook::run(&args.collect::<Vec<_>>()));
        }
        Some(arg) if arg == "status" => {
            if let Some(file) = args.next() {
                agent_status::run(Path::new(&file));
            }
            return Ok(());
        }
        _ => {}
    }
    forget_inherited();

    let initial = std::env::args_os().nth(1).map(PathBuf::from);
    if initial
        .as_deref()
        .is_some_and(|arg| arg.as_os_str() == "--version")
    {
        println!("{}", update::version_line());
        return Ok(());
    }

    let channel = Channel::official();
    let reopen = Reopen::default();
    let (watched, reopened) = (channel.clone(), reopen.clone());
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("RepoDeck")
            .with_icon(eframe::icon_data::from_png_bytes(ICON).unwrap_or_default())
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([760.0, 460.0]),
        ..Default::default()
    };
    eframe::run_native(
        "repodeck",
        options,
        Box::new(|cc| {
            let mut app = App::new(&cc.egui_ctx, cc.storage, initial);
            // Al desarrollar, `dev.sh` reabre la app a cada rato: ahí solo busca si se le pide.
            app.watch_updates(watched, !cfg!(debug_assertions), reopened);
            Ok(Box::new(app))
        }),
    )?;

    // La ventana ya terminó y guardó sus datos.
    if let Some(workspace) = reopen.requested() {
        update::open_installed(&channel, workspace.as_deref())
            .map_err(|err| eframe::Error::AppCreation(err.into()))?;
    }
    Ok(())
}

/// Quita del entorno lo de quien abrió la app. Se llama antes de crear ningún hilo.
fn forget_inherited() {
    for name in NESTED_SESSION_VARS.into_iter().chain(GIT_VARS) {
        // SAFETY: todavía no se ha creado ningún otro hilo.
        unsafe { std::env::remove_var(name) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Es la única prueba de este programa: nadie más lee el entorno mientras lo cambia.
    #[test]
    fn what_a_git_hook_leaves_behind_is_forgotten() {
        let names = [
            "GIT_DIR",
            "GIT_WORK_TREE",
            "GIT_INDEX_FILE",
            "GIT_COMMON_DIR",
            "GIT_OBJECT_DIRECTORY",
            "GIT_PREFIX",
        ];
        for name in names {
            // SAFETY: no hay otro hilo que lea el entorno.
            unsafe { std::env::set_var(name, "/otro") };
        }
        forget_inherited();
        for name in names {
            assert_eq!(std::env::var_os(name), None, "{name}");
        }
    }
}
