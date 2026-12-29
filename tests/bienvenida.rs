//! La bienvenida: nombre, idioma, tema y carpeta, una sola vez.

mod comun;

use std::fs;
use std::sync::{Mutex, MutexGuard, PoisonError};

use comun::github::Computer;
use comun::inicio::save;
use comun::{Saved, app_with, click, expect, has, wait};
use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use repodeck::app::App;

const SIZE: [f32; 2] = [1280.0, 1000.0];

/// El idioma es uno para todo el programa: estas pruebas corren de a una.
fn one_at_a_time() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

fn open(computer: &Computer, saved: &Saved) -> Harness<'static, App> {
    app_with(saved, None, SIZE, computer.environment())
}

fn first_time() -> Saved {
    let mut saved = Saved::first_time();
    eframe::set_value(&mut saved, "language", &"es");
    saved
}

fn start_is_enabled(harness: &Harness<'_, App>) -> bool {
    let start = harness.get_by_role_and_label(Role::Button, "Empezar");
    !start.accesskit_node().is_disabled()
}

#[test]
fn starting_creates_the_chosen_folder_and_it_is_not_asked_again() {
    let _lock = one_at_a_time();
    let computer = Computer::signed_in();
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("mis/workspaces");
    let mut saved = first_time();
    eframe::set_value(
        &mut saved,
        "workspaces_folder",
        &folder.display().to_string(),
    );
    let mut harness = open(&computer, &saved);
    for text in ["Hola, Ana Rojas", "Carpeta para tus workspaces", "Tema"] {
        expect(&mut harness, text);
    }
    assert!(!folder.exists(), "solo al empezar");
    click(&mut harness, "Empezar");
    expect(&mut harness, "Hola, Ana Rojas. Armemos tu primer workspace");
    assert!(folder.is_dir());
    save(&mut harness, &mut saved);
    let mut again = open(&computer, &saved);
    expect(&mut again, "Hola, Ana Rojas. Armemos tu primer workspace");
    assert!(!has(&again, "Empezar"));
}

#[test]
fn a_folder_that_does_not_work_blocks_until_another_is_chosen() {
    let _lock = one_at_a_time();
    let computer = Computer::signed_in();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("archivo.txt");
    fs::write(&file, "").unwrap();
    let mut saved = first_time();
    eframe::set_value(&mut saved, "workspaces_folder", &file.display().to_string());
    let mut harness = open(&computer, &saved);
    expect(&mut harness, "Esto es un archivo. Elige una carpeta.");
    expect(&mut harness, "Elige otra carpeta para empezar.");
    assert!(!start_is_enabled(&harness));

    let good = dir.path().join("buena");
    fs::create_dir(&good).unwrap();
    computer.will_pick(&good);
    click(&mut harness, "Cambiar carpeta");
    expect(
        &mut harness,
        "Los nuevos se crean aquí. Puedes elegir otra cada vez.",
    );
    assert!(start_is_enabled(&harness));
    save(&mut harness, &mut saved);
    assert!(saved.dump().contains("buena"));
}

#[test]
fn the_language_changes_at_once_and_what_was_typed_is_kept() {
    let _lock = one_at_a_time();
    let computer = Computer::new();
    let mut saved = first_time();
    let mut harness = open(&computer, &saved);
    expect(&mut harness, "Conecta tu GitHub para empezar.");
    assert!(!start_is_enabled(&harness));
    let name = harness.get_by_role_and_label(Role::TextInput, "¿Cómo te llamas?");
    name.focus();
    harness.run_steps(2);
    let name = harness.get_by_role_and_label(Role::TextInput, "¿Cómo te llamas?");
    name.type_text("Anita");
    harness.run_steps(3);
    click(&mut harness, "English");
    expect(&mut harness, "Connect your GitHub to get started.");
    click(&mut harness, "Nord");

    // Cerrar a medias y volver: sigue lo que se alcanzó a escribir.
    save(&mut harness, &mut saved);
    let mut again = open(&computer, &saved);
    expect(&mut again, "Hi, Anita");
    assert!(has(&again, "Get started"));
    assert!(saved.dump().contains("Nord"));
}

/// Con sesión de GitHub y, de los agentes, solo estos.
fn with_agents(programs: &[&str]) -> Computer {
    let computer = Computer::signed_in();
    computer.install("claude", false);
    for program in programs {
        computer.program(program, "exit 0");
    }
    computer
}

fn in_language(code: &str) -> Saved {
    let mut saved = Saved::first_time();
    eframe::set_value(&mut saved, "language", &code);
    saved
}

#[test]
fn one_agent_is_enough_whichever_it_is() {
    let _lock = one_at_a_time();
    for (program, missing) in [("codex", "Antigravity"), ("agy", "Codex")] {
        for (code, start, optional, how) in [
            (
                "es",
                "Empezar",
                "Opcional, no está instalado",
                "Cómo instalarlo",
            ),
            (
                "en",
                "Get started",
                "Optional, not installed",
                "How to install",
            ),
        ] {
            let computer = with_agents(&[program]);
            let mut harness = open(&computer, &in_language(code));
            expect(&mut harness, &format!("{how}: Claude Code"));
            expect(&mut harness, &format!("{how}: {missing}"));
            assert_eq!(harness.query_all_by_label(optional).count(), 2);
            // La cuenta de GitHub se comprueba aparte y puede tardar más que los programas.
            let enabled = wait(|| {
                harness.step();
                let button = harness.get_by_role_and_label(Role::Button, start);
                !button.accesskit_node().is_disabled()
            });
            assert!(enabled, "{program} {code}");
            click(&mut harness, start);
            assert!(!has(&harness, start), "{program} {code}");
        }
    }
}

#[test]
fn without_any_agent_it_asks_for_one_and_links_to_all_three() {
    let _lock = one_at_a_time();
    let computer = with_agents(&[]);
    for (code, start, how, why) in [
        (
            "es",
            "Empezar",
            "Cómo instalarlo",
            "Falta al menos un agente. Instala lo que falta y vuelve a revisar.",
        ),
        (
            "en",
            "Get started",
            "How to install",
            "At least one agent is missing. Install what's missing, then check again.",
        ),
    ] {
        let mut harness = open(&computer, &in_language(code));
        expect(&mut harness, why);
        let button = harness.get_by_role_and_label(Role::Button, start);
        assert!(button.accesskit_node().is_disabled());
        for (agent, url) in [
            ("Claude Code", "https://code.claude.com/docs/en/setup"),
            ("Codex", "https://learn.chatgpt.com/docs/codex/cli"),
            ("Antigravity", "https://antigravity.google/docs/install/"),
        ] {
            let link = format!("{how}: {agent}");
            expect(&mut harness, &link);
            harness.get_by_label(&link).click();
            let opened = (0..5).any(|_| {
                harness.step();
                let commands = &harness.output().platform_output.commands;
                commands.iter().any(|command| {
                    matches!(command, eframe::egui::OutputCommand::OpenUrl(open) if open.url == url)
                })
            });
            assert!(opened, "{code}: {agent}");
        }
    }
}
