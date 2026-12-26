//! Pruebas de punta a punta: la app real, con procesos reales en sus terminales.

mod comun;

use std::fs;

use eframe::egui;
use egui_kittest::kittest::Queryable;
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
        harness.query_by_label("Clonar el que falta").is_some()
    }));
    harness.get_by_label("Clonar el que falta").click();
    assert!(wait(|| {
        harness.step();
        harness.query_by_label("api. main, limpio").is_some()
    }));
    assert!(root.join("api/README.md").exists());
    assert!(
        harness
            .query_by_label("repos.sh clone. Terminó, todo el workspace")
            .is_some()
    );
}
