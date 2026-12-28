use std::path::PathBuf;

use eframe::egui;
use repodeck::app::App;
use repodeck::services::git_hook;
use repodeck::services::update::{self, Channel, Reopen};

/// Marcas que deja una sesión de Claude Code en su entorno. Si RepoDeck se abre desde una,
/// las sesiones que lance no deben creerse anidadas.
const NESTED_SESSION_VARS: [&str; 4] = [
    "CLAUDECODE",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_SSE_PORT",
];

const ICON: &[u8] = include_bytes!("../packaging/repodeck.png");

fn main() -> eframe::Result {
    // Git llama a este programa como hook: revisa y termina, sin abrir nada.
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|arg| arg == "hook") {
        std::process::exit(git_hook::run(&args.collect::<Vec<_>>()));
    }
    for name in NESTED_SESSION_VARS {
        // SAFETY: todavía no se ha creado ningún otro hilo.
        unsafe { std::env::remove_var(name) };
    }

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
