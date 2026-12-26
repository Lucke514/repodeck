//! Pruebas de punta a punta: la app real, con procesos reales en sus terminales.

mod comun;

use std::fs;
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use egui_system_font_provider::SystemFontProvider;
use repodeck::app::App;
use repodeck::terminal::{Command, Status, Terminal};

use comun::{Saved, origin, wait};

#[test]
fn terminal_runs_a_process_and_reports_its_exit() {
    let dir = tempfile::tempdir().unwrap();
    let script = "read line; printf '\\033[31mrojo\\033[0m %s %s\\n' \"$line\" \"$TERM\"; exit 3";
    let command = Command::direct("/bin/sh", &["-c", script]);
    let mut terminal = Terminal::spawn(&egui::Context::default(), command, dir.path()).unwrap();
    terminal.send(b"eco\r".to_vec());

    assert!(wait(|| {
        terminal.poll();
        !terminal.is_running()
    }));
    assert_eq!(terminal.status(), Status::Exited(Some(3)));
    assert!(
        terminal.text().contains("rojo eco xterm-256color"),
        "{}",
        terminal.text()
    );
}

#[test]
fn login_shell_does_not_reinterpret_arguments() {
    let dir = tempfile::tempdir().unwrap();
    let command = Command::in_login_shell(&["/bin/echo", "a  b", "$HOME; exit 9"]);
    let mut terminal = Terminal::spawn(&egui::Context::default(), command, dir.path()).unwrap();
    assert!(wait(|| {
        terminal.poll();
        !terminal.is_running()
    }));
    assert!(
        terminal.text().contains("a  b $HOME; exit 9"),
        "{}",
        terminal.text()
    );
}

#[test]
fn clones_missing_repos_from_the_sidebar() {
    let dir = tempfile::tempdir().unwrap();
    let remote = dir.path().join("remotos/api");
    origin(&remote);
    let root = dir.path().join("ws");
    fs::create_dir(&root).unwrap();
    let mut workspace = repodeck::workspace::Workspace::create(&root).unwrap();
    workspace.add_repo(remote.to_str().unwrap(), "").unwrap();

    let saved = Saved::with_language("es");
    let mut harness = comun::app(&saved, Some(root.clone()), [1200.0, 760.0]);
    assert!(wait(|| {
        harness.step();
        harness
            .query_by_label_contains("Clonar los que faltan (1)")
            .is_some()
    }));
    harness
        .get_by_label_contains("Clonar los que faltan")
        .click();
    assert!(wait(|| {
        harness.step();
        harness.query_by_label("limpio").is_some()
    }));
    assert!(root.join("api/README.md").exists());
    assert!(
        harness
            .query_by_label_contains("repos · clone (listo)")
            .is_some()
    );
    assert!(harness.query_by_label("main").is_some());
}

/// Guarda una imagen de la ventana para mirarla:
/// `REPODECK_WS=<workspace> REPODECK_CLICK=Claude cargo test --test app -- --ignored`
#[test]
#[ignore = "genera una captura, no comprueba nada"]
fn screenshot() {
    let root = std::env::var_os("REPODECK_WS").map(Into::into);
    let mut harness = Harness::builder()
        .with_size([1200.0, 760.0])
        .with_pixels_per_point(2.0)
        .wgpu()
        .build_eframe(|cc| {
            // Lo mismo que instala eframe en la app real.
            cc.egui_ctx
                .add_font_provider(Arc::new(SystemFontProvider::new()));
            cc.egui_ctx
                .set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
            App::new(&cc.egui_ctx, Some(&Saved::with_language("es")), root)
        });
    let settle = |harness: &mut Harness<'_, App>, seconds: u64| {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(seconds) {
            harness.step();
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    settle(&mut harness, 1);
    for label in std::env::var("REPODECK_CLICK")
        .iter()
        .flat_map(|labels| labels.split('|'))
    {
        harness.get_all_by_label(label).next().unwrap().click();
        settle(&mut harness, 3);
    }
    harness
        .render()
        .unwrap()
        .save("target/captura.png")
        .unwrap();
}
