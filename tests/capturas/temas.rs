//! El inicio y un agente con cada tema.

use super::comun::taller::{Setup, sample, talk};
use super::comun::{Saved, expect, start_agent};
use super::entrada::{recents, saved_with};
use super::{DATA, ana, design, open, shot, themed};

fn with_theme(mut saved: Saved, theme: &str) -> Saved {
    eframe::set_value(&mut saved, "theme", &theme);
    saved
}

/// Los tableros `Tema<name>` y `Sesion<name>`.
fn theme(name: &str, theme: &str) {
    let _theme = themed();
    let setup = Setup::new();
    setup.computer.set("signed-in", true);
    {
        let saved = with_theme(saved_with(&recents()), theme);
        let mut screen = open(&saved, None, setup.computer.environment());
        expect(&mut screen, "catalogo, main, limpio");
        shot(
            &mut screen,
            &format!("Tema{name}"),
            "¿En qué workspace seguimos?",
        );
    }
    let design = design(&setup);
    let saved = with_theme(ana(), theme);
    let environment = setup.computer.environment();
    let mut screen = open(&saved, Some(design.root.clone()), environment);
    start_agent(&mut screen, "Moneda en los pedidos", Some("api"));
    setup.arguments(&mut screen, "api", 1);
    setup.order("api", DATA);
    talk(&setup, &sample(&design.root));
    expect(&mut screen, "Modelo Opus 5.6");
    shot(&mut screen, &format!("Sesion{name}"), "Ejecutar npm test");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn darcula() {
    theme("Darcula", "Darcula");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn dracula() {
    theme("Dracula", "Dracula");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn nord() {
    theme("Nord", "Nord");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn mocha() {
    theme("Mocha", "Catppuccin Mocha");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn tokyo_night() {
    theme("TokyoNight", "Tokyo Night");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn latte() {
    theme("Latte", "Catppuccin Latte");
}
