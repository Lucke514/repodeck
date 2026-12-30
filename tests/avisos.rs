//! Los avisos: la bandeja de los que esperan, las notificaciones y cuándo se piden, con un `claude`
//! y un sistema de mentira.

mod comun;
#[cfg(target_os = "linux")]
#[path = "avisos/escritorio.rs"]
mod escritorio;
#[path = "avisos/sistema.rs"]
mod sistema;

use std::fs;

use eframe::egui::{Key, Modifiers, Pos2, Rect, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use repodeck::app::App;

use comun::taller::Setup;
use comun::{
    Saved, app_with, click, expect, has, on_screen, start_agent as start, wait as wait_for,
};

const SEE_ALL: &str = "Ver todos los agentes";

fn button(waiting: usize) -> String {
    match waiting {
        1 => "Todos los agentes, 1 agente te espera".to_owned(),
        count => format!("Todos los agentes, {count} agentes te esperan"),
    }
}

fn mods() -> Modifiers {
    if cfg!(target_os = "macos") {
        Modifiers::COMMAND
    } else {
        Modifiers::CTRL | Modifiers::SHIFT
    }
}

fn press(harness: &mut Harness<'_, App>, key: Key) {
    harness.key_press(key);
    harness.run_steps(4);
}

fn click_at(harness: &mut Harness<'_, App>, at: Pos2) {
    harness.hover_at(at);
    harness.drag_at(at);
    harness.drop_at(at);
    harness.run_steps(6);
}

fn is_open(harness: &Harness<'_, App>) -> bool {
    has(harness, SEE_ALL)
}

fn is_focused(harness: &Harness<'_, App>, label: &str) -> bool {
    let mut found = harness.query_all_by_label(label);
    found.any(|node| node.accesskit_node().is_focused())
}

fn rect(harness: &Harness<'_, App>, label: &str) -> Rect {
    harness.get_by_label(label).rect()
}

fn open(harness: &mut Harness<'_, App>, waiting: usize) {
    click(harness, &button(waiting));
    harness.run_steps(3);
    assert!(is_open(harness), "{:#?}", on_screen(harness));
}

/// Dos workspaces con un agente que espera en cada uno; queda a la vista el segundo. El de `uno`
/// lleva más tiempo esperando.
fn two_waiting(setup: &Setup) -> Harness<'static, App> {
    let one = setup.workspace("uno", &["api"]);
    let two = setup.workspace("dos", &["web"]);
    let mut harness = setup.open(&one);
    start(&mut harness, "Moneda", Some("api"));
    setup.order("api", "permiso");
    expect(&mut harness, &button(1));
    setup.computer.will_pick(&two);
    click(&mut harness, "Abrir otro workspace");
    click(&mut harness, "Abrir otra carpeta");
    start(&mut harness, "Pagos", Some("web"));
    setup.order("web", "pregunta");
    expect(&mut harness, &button(2));
    harness
}

/// Un agente que espera, con su terminal a la vista y a la escucha de una línea.
fn listening(setup: &Setup) -> Harness<'static, App> {
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    start(&mut harness, "Moneda", Some("api"));
    setup.arguments(&mut harness, "api", 1);
    click(&mut harness, "Terminal");
    setup.order("api", "permiso");
    expect(&mut harness, &button(1));
    setup.order("api", "escucha");
    let order = setup.computer.path("orden-api");
    assert!(wait_for(|| !order.exists()));
    harness
}

#[test]
fn the_tray_says_who_waits_without_changing_what_is_in_view() {
    let setup = Setup::new();
    let mut harness = two_waiting(&setup);
    open(&mut harness, 2);
    for text in [
        "Te esperan",
        "Pide permiso, recién",
        "uno, api",
        "Te hizo una pregunta, recién",
        "dos, web",
    ] {
        assert!(has(&harness, text), "{text}: {:#?}", on_screen(&harness));
    }
    // Lo que está a la vista sigue ahí.
    assert!(has(&harness, "Claude Code en web, rama main"));
    // Primero el que lleva más tiempo.
    let first = rect(&harness, "Ir, Moneda");
    assert!(first.bottom() < rect(&harness, "Ir, Pagos").top());

    click(&mut harness, SEE_ALL);
    expect(&mut harness, "Detener, Moneda");
    assert!(!is_open(&harness));
    // Ya en la pantalla de todos, el botón no abre nada.
    click(&mut harness, &button(2));
    assert!(!is_open(&harness));
    assert!(has(&harness, "Detener, Moneda"));
}

#[test]
fn going_shows_the_agent_of_any_workspace() {
    let setup = Setup::new();
    let mut harness = two_waiting(&setup);
    open(&mut harness, 2);
    click(&mut harness, "Ir, Moneda");
    expect(&mut harness, "Claude Code en api, rama main");
    assert!(!is_open(&harness));
}

#[test]
fn with_nobody_waiting_the_button_goes_to_all_the_agents() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    start(&mut harness, "Moneda", Some("api"));
    click(&mut harness, "Todos los agentes");
    expect(&mut harness, "Ningún agente te espera");
    assert!(!is_open(&harness));
}

#[test]
fn it_closes_when_they_stop_waiting() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    start(&mut harness, "Moneda", Some("api"));
    setup.order("api", "permiso");
    open(&mut harness, 1);
    setup.order("api", "trabaja");
    let closed = wait_for(|| {
        harness.step();
        !is_open(&harness)
    });
    assert!(closed, "{:#?}", on_screen(&harness));
    harness.run_steps(4);
    assert!(is_focused(&harness, "Todos los agentes"));
    // No queda abierta para cuando vuelvan a esperar.
    setup.order("api", "permiso");
    expect(&mut harness, &button(1));
    harness.run_steps(3);
    assert!(!is_open(&harness));
}

#[test]
fn escape_and_a_click_outside_close_it_and_give_the_keyboard_to_the_button() {
    let setup = Setup::new();
    let mut harness = listening(&setup);
    let heard = setup.computer.path("oido-api");
    let outside = pos2(700.0, 600.0);

    open(&mut harness, 1);
    press(&mut harness, Key::Escape);
    assert!(!is_open(&harness));
    assert!(is_focused(&harness, &button(1)));

    open(&mut harness, 1);
    click_at(&mut harness, outside);
    assert!(!is_open(&harness));
    assert!(is_focused(&harness, &button(1)));

    // El botón también la cierra.
    open(&mut harness, 1);
    click(&mut harness, &button(1));
    assert!(!is_open(&harness));
    assert!(is_focused(&harness, &button(1)));

    // Nada de eso llegó a la terminal.
    click_at(&mut harness, outside);
    harness.event(eframe::egui::Event::Text("fin".into()));
    harness.run_steps(3);
    press(&mut harness, Key::Enter);
    let done = wait_for(|| {
        harness.step();
        heard.exists()
    });
    assert!(done, "{:#?}", on_screen(&harness));
    assert_eq!(fs::read_to_string(heard).unwrap(), "fin");
}

#[test]
fn escape_reaches_only_the_tray() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    start(&mut harness, "Moneda", Some("api"));
    setup.order("api", "permiso");
    expect(&mut harness, &button(1));
    // Las conversaciones anteriores de un repo se cierran con Esc, tenga quien tenga el teclado.
    click(&mut harness, "api. main, limpio");
    click(&mut harness, "Conversaciones anteriores");
    expect(&mut harness, "Volver a api");
    open(&mut harness, 1);
    press(&mut harness, Key::Escape);
    assert!(!is_open(&harness));
    assert!(has(&harness, "Volver a api"), "{:#?}", on_screen(&harness));
}

#[test]
fn everything_is_reached_with_the_keyboard() {
    let setup = Setup::new();
    let mut harness = two_waiting(&setup);
    open(&mut harness, 2);
    assert!(is_focused(&harness, "Ir, Moneda"));
    press(&mut harness, Key::Tab);
    assert!(is_focused(&harness, "Ir, Pagos"));
    press(&mut harness, Key::Tab);
    assert!(is_focused(&harness, SEE_ALL));
    press(&mut harness, Key::Enter);
    expect(&mut harness, "Detener, Moneda");
    assert!(!is_open(&harness));
}

#[test]
fn the_palette_and_the_dialogs_go_first() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    start(&mut harness, "Moneda", Some("api"));
    setup.order("api", "permiso");

    open(&mut harness, 1);
    harness.key_press_modifiers(mods(), Key::K);
    harness.run_steps(4);
    assert!(!is_open(&harness));
    press(&mut harness, Key::Escape);
    harness.run_steps(4);
    assert!(!is_open(&harness));
    assert!(is_focused(&harness, &button(1)));

    // Cerrar un agente que espera pregunta antes.
    open(&mut harness, 1);
    harness.key_press_modifiers(mods(), Key::W);
    harness.run_steps(4);
    expect(&mut harness, "Seguir trabajando");
    assert!(!is_open(&harness), "{:#?}", on_screen(&harness));
}

#[test]
fn a_long_list_scrolls_in_the_smallest_window() {
    let setup = Setup::new();
    let repos = ["a1", "a2", "a3", "a4", "a5"];
    let root = setup.workspace("ws", &repos);
    let size = [760.0, 460.0];
    let environment = setup.computer.environment();
    let saved = Saved::with_language("es");
    let mut harness = app_with(&saved, Some(root), size, environment);
    let long = "Un título tan largo que no cabe en la bandeja ni de lejos, por más que se quiera";
    for (index, repo) in repos.iter().enumerate() {
        start(&mut harness, repo, Some(repo));
        if index == 0 {
            setup.order(repo, &format!("titulo {long}"));
            expect(
                &mut harness,
                &format!("{long}. Claude Code, sin actividad, {repo}"),
            );
        }
        setup.order(repo, "permiso");
        expect(&mut harness, &button(index + 1));
    }
    open(&mut harness, repos.len());
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(size[0], size[1]));
    let all = rect(&harness, SEE_ALL);
    assert!(screen.contains_rect(all), "{all:?}");
    // El título se corta antes de «Ir».
    let go = rect(&harness, &format!("Ir, {long}"));
    let titles = harness.query_all_by_label(long);
    let title = titles.map(|node| node.rect()).find(|it| it.top() > 44.0);
    let title = title.unwrap();
    assert!(title.right() < go.left(), "{title:?} {go:?}");
    // La última no se ve hasta llegar a ella.
    let last = "Ir, a5";
    assert!(rect(&harness, last).bottom() > all.top());
    for _ in 1..repos.len() {
        press(&mut harness, Key::Tab);
    }
    harness.run_steps(20);
    assert!(is_focused(&harness, last));
    assert!(rect(&harness, last).bottom() < all.top());
    assert_eq!(rect(&harness, SEE_ALL), all);
}

#[test]
fn any_change_of_screen_closes_the_tray_also_with_a_shortcut() {
    let setup = Setup::new();
    let mut harness = two_waiting(&setup);
    // Al workspace siguiente y, ahí, a su primer agente.
    for (modifiers, key, shown) in [
        (Modifiers::CTRL, Key::Tab, "Claude Code en api, rama main"),
        (mods(), Key::Num1, "Claude Code en api, rama main"),
    ] {
        open(&mut harness, 2);
        harness.key_press_modifiers(modifiers, key);
        harness.run_steps(4);
        assert!(!is_open(&harness), "{key:?}: {:#?}", on_screen(&harness));
        expect(&mut harness, shown);
    }
}
