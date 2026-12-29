//! Los temas: se eligen en la bienvenida y en Ajustes, rigen al momento y se recuerdan.

mod comun;

use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

use comun::github::Computer;
use comun::{Saved, app_with, click, expect, has, wait};
use eframe::egui::{Context, Key};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use repodeck::app::App;
use repodeck::services::terminal::Terminal;

const SIZE: [f32; 2] = [1280.0, 1000.0];
/// Cada tema con el fondo de su terminal, como lo pregunta un programa.
const THEMES: [(&str, &str); 6] = [
    ("Darcula", "2b2b/2b2b/2b2b"),
    ("Dracula", "2121/2222/2c2c"),
    ("Nord", "2e2e/3434/4040"),
    ("Catppuccin Mocha", "1818/1818/2525"),
    ("Tokyo Night", "1616/1616/1e1e"),
    ("Catppuccin Latte", "e6e6/e9e9/efef"),
];

/// El tema es uno para todo el programa: estas pruebas corren de a una.
fn one_at_a_time() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

fn open(computer: &Computer, saved: &Saved) -> Harness<'static, App> {
    app_with(saved, None, SIZE, computer.environment())
}

fn save(harness: &mut Harness<'_, App>, saved: &mut Saved) {
    eframe::App::save(harness.state_mut(), saved);
}

/// Si el selector marca este tema como el que está en uso.
fn is_on(harness: &Harness<'_, App>, theme: &str) -> bool {
    let node = harness.get_by_label(theme);
    node.accesskit_node().toggled() == Some(eframe::egui::accesskit::Toggled::True)
}

/// Lo que responde una terminal cuando un programa le pregunta el color de fondo.
fn background(computer: &Computer) -> String {
    let script = "stty raw -echo; printf '\\033]11;?\\007'; \
                  dd bs=1 count=23 2>/dev/null | tr -d '\\033'";
    let command = computer.tools().command(&["/bin/sh", "-c", script]);
    let dir = tempfile::tempdir().unwrap();
    let mut terminal = Terminal::spawn(&Context::default(), command, dir.path()).unwrap();
    let mut answer = String::new();
    wait(|| {
        terminal.poll();
        let text = terminal.text();
        let found = text
            .split_once("rgb:")
            .map(|(_, rest)| rest.trim().to_owned());
        answer = found.unwrap_or_default();
        answer.len() >= 14
    });
    answer
}

#[test]
fn each_theme_is_applied_at_once_and_remembered() {
    let _lock = one_at_a_time();
    let computer = Computer::signed_in();
    let mut saved = Saved::first_time();
    eframe::set_value(&mut saved, "language", &"es");
    let mut harness = open(&computer, &saved);
    expect(&mut harness, "Tema");
    assert!(is_on(&harness, "Darcula"), "sin elegir, Darcula");
    for (theme, color) in THEMES.into_iter().rev() {
        click(&mut harness, theme);
        assert!(is_on(&harness, theme));
        assert_eq!(background(&computer), color, "{theme}");
        save(&mut harness, &mut saved);
        assert!(saved.dump().contains(theme), "{theme}");
        let again = open(&computer, &saved);
        assert_eq!(background(&computer), color, "{theme}, al volver");
        drop(again);
    }
}

#[test]
fn an_unknown_theme_leaves_darcula() {
    let _lock = one_at_a_time();
    let computer = Computer::new();
    let mut saved = Saved::with_language("es");
    eframe::set_value(&mut saved, "theme", &"Un tema que ya no está");
    let _harness = open(&computer, &saved);
    assert_eq!(background(&computer), THEMES[0].1);
}

#[test]
fn settings_preview_a_theme_and_cancel_puts_the_saved_one_back() {
    let _lock = one_at_a_time();
    let computer = Computer::new();
    let mut saved = Saved::with_language("es");
    eframe::set_value(&mut saved, "theme", &"Nord");
    let mut harness = open(&computer, &saved);
    click(&mut harness, "Ajustes");
    click(&mut harness, "Catppuccin Latte");
    assert_eq!(background(&computer), THEMES[5].1);
    // Mientras no se guarde, lo guardado no cambia.
    save(&mut harness, &mut saved);
    assert!(saved.dump().contains("Nord") && !saved.dump().contains("Latte"));
    click(&mut harness, "Cancelar");
    assert_eq!(background(&computer), THEMES[2].1);

    click(&mut harness, "Ajustes");
    click(&mut harness, "Dracula");
    click(&mut harness, "Guardar");
    save(&mut harness, &mut saved);
    assert!(saved.dump().contains("Dracula"));
    assert_eq!(background(&computer), THEMES[1].1);
}

#[test]
fn the_keyboard_picks_a_theme_in_both_languages_without_losing_what_was_typed() {
    let _lock = one_at_a_time();
    let computer = Computer::new();
    for (language, settings, name, cancel) in [
        ("es", "Ajustes", "Tu nombre", "Cancelar"),
        ("en", "Settings", "Your name", "Cancel"),
    ] {
        let mut harness = open(&computer, &Saved::with_language(language));
        click(&mut harness, settings);
        expect(&mut harness, name);
        let field = harness.get_by_role_and_label(eframe::egui::accesskit::Role::TextInput, name);
        field.focus();
        harness.run_steps(2);
        let field = harness.get_by_role_and_label(eframe::egui::accesskit::Role::TextInput, name);
        field.type_text("Anita");
        harness.run_steps(3);
        harness.get_by_label("Tokyo Night").focus();
        harness.run_steps(2);
        harness.key_press(Key::Enter);
        harness.run_steps(3);
        assert!(is_on(&harness, "Tokyo Night"), "{language}");
        let field = harness.get_by_role_and_label(eframe::egui::accesskit::Role::TextInput, name);
        assert_eq!(field.value().as_deref(), Some("Anita"));
        click(&mut harness, cancel);
        assert!(!has(&harness, name));
        assert_eq!(background(&computer), THEMES[0].1);
    }
}

#[test]
fn claude_opens_with_the_colors_of_the_theme() {
    let _lock = one_at_a_time();
    let computer = Computer::new();
    let dir = tempfile::tempdir().unwrap();
    repodeck::core::workspace::Workspace::create(dir.path()).unwrap();
    let args = computer.path("args");
    computer.program(
        "claude",
        &format!(
            "case \"$1\" in --version|auth) exit 0 ;; esac; printf '%s\\n' \"$@\" > {}; sleep 30",
            args.display()
        ),
    );
    for (theme, variant) in [("Dracula", "dark-ansi"), ("Catppuccin Latte", "light-ansi")] {
        let _ = std::fs::remove_file(&args);
        let mut saved = Saved::with_language("es");
        eframe::set_value(&mut saved, "theme", &theme);
        let root = Some(Path::to_owned(dir.path()));
        let mut harness = app_with(&saved, root, SIZE, computer.environment());
        click(&mut harness, "Empezar");
        let expected = format!("\"theme\":\"{variant}\"");
        let found = wait(|| {
            harness.step();
            std::fs::read_to_string(&args).is_ok_and(|text| text.contains(&expected))
        });
        assert!(found, "{theme}: {:?}", std::fs::read_to_string(&args));
    }
}
