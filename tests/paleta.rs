//! La paleta de comandos, con un `claude` de mentira que informa su estado como el de verdad.

mod comun;

use std::fs;

use eframe::egui::{
    Key, Modifiers, Rect, Shape, ViewportEvent, ViewportId, accesskit::Role, epaint::TextShape,
};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use repodeck::app::App;

use comun::repos::{Remote, lines, text as git_text};
use comun::taller::Setup;
use comun::{
    Saved, app_with, click, expect, has, on_screen, start_agent as start, wait as wait_for,
};

const SEARCH: &str = "Busca un agente, un repo o una acción";

fn mods() -> Modifiers {
    if cfg!(target_os = "macos") {
        Modifiers::COMMAND
    } else {
        Modifiers::CTRL | Modifiers::SHIFT
    }
}

/// Un atajo como se escribe en este sistema.
fn keys(key: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("⌘{key}")
    } else {
        format!("Ctrl+Shift+{key}")
    }
}

fn press(harness: &mut Harness<'_, App>, key: Key) {
    harness.key_press(key);
    harness.run_steps(3);
}

fn shortcut(harness: &mut Harness<'_, App>) {
    harness.key_press_modifiers(mods(), Key::K);
    harness.run_steps(4);
}

fn is_open(harness: &Harness<'_, App>) -> bool {
    harness.query_all_by_label(SEARCH).next().is_some()
}

fn open(harness: &mut Harness<'_, App>) {
    shortcut(harness);
    assert!(is_open(harness), "{:#?}", on_screen(harness));
}

fn text(harness: &mut Harness<'_, App>, text: &str) {
    harness.event(eframe::egui::Event::Text(text.into()));
    harness.run_steps(3);
}

/// Lo que dice cada fila de la paleta, en orden.
fn rows(harness: &Harness<'_, App>) -> Vec<String> {
    let rows = harness.query_all_by_role(Role::ListBoxOption);
    rows.filter_map(|row| row.accesskit_node().label())
        .collect()
}

/// La fila elegida.
fn chosen(harness: &Harness<'_, App>) -> String {
    let on: Vec<_> = harness
        .query_all_by_role(Role::ListBoxOption)
        .filter(|row| {
            let node = row.accesskit_node();
            node.toggled() == Some(eframe::egui::accesskit::Toggled::True)
                || node.is_selected() == Some(true)
        })
        .filter_map(|row| row.accesskit_node().label())
        .collect();
    assert_eq!(on.len(), 1, "{:#?}", rows(harness));
    on.into_iter().next().unwrap()
}

/// Pulsa la fila que comienza así.
fn pick(harness: &mut Harness<'_, App>, start: &str) {
    let row = harness.query_all_by_role(Role::ListBoxOption).find(|row| {
        let label = row.accesskit_node().label();
        label.is_some_and(|label| label.starts_with(start))
    });
    let Some(row) = row else {
        panic!("falta «{start}» entre {:#?}", rows(harness));
    };
    row.click();
    harness.run_steps(4);
}

/// Los nombres de las filas, sin su detalle.
fn names(harness: &Harness<'_, App>) -> Vec<String> {
    let first = |row: String| row.split(". ").next().unwrap().to_owned();
    rows(harness).into_iter().map(first).collect()
}

fn until(harness: &mut Harness<'_, App>, what: &str, done: impl Fn(&Harness<'_, App>) -> bool) {
    let found = wait_for(|| {
        harness.step();
        done(harness)
    });
    assert!(found, "{what}: {:#?}", on_screen(harness));
}

fn expect_part(harness: &mut Harness<'_, App>, part: &str) {
    until(harness, part, |harness| {
        on_screen(harness).iter().any(|text| text.contains(part))
    });
}

fn expect_row(harness: &mut Harness<'_, App>, start: &str) {
    until(harness, start, |harness| {
        rows(harness).iter().any(|row| row.starts_with(start))
    });
}

/// Lo que dice el campo que tiene el teclado.
fn typed(harness: &Harness<'_, App>) -> Option<String> {
    let mut fields = harness.query_all_by_role(Role::MultilineTextInput);
    let focused = fields.find(|field| field.accesskit_node().is_focused())?;
    focused.accesskit_node().value()
}

/// Dos workspaces abiertos; queda a la vista el segundo.
fn two_workspaces(setup: &Setup) -> Harness<'static, App> {
    let one = setup.workspace("uno", &["api"]);
    let two = setup.workspace("dos", &["web"]);
    let mut harness = setup.open(&one);
    start(&mut harness, "Moneda", Some("api"));
    setup.computer.will_pick(&two);
    click(&mut harness, "Abrir otro workspace");
    click(&mut harness, "Abrir otra carpeta");
    start(&mut harness, "Pagos", Some("web"));
    harness
}

#[test]
fn the_shortcut_opens_over_the_terminal_and_nothing_reaches_it() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    start(&mut harness, "Moneda", Some("api"));
    setup.arguments(&mut harness, "api", 1);
    click(&mut harness, "Terminal");
    setup.order("api", "escucha");
    let heard = setup.computer.path("oido-api");
    let order = setup.computer.path("orden-api");
    assert!(wait_for(|| !order.exists()));

    open(&mut harness);
    text(&mut harness, "nada de esto");
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::Enter);
    assert!(is_open(&harness), "nada coincide: Enter no hace nada");
    shortcut(&mut harness);
    assert!(!is_open(&harness), "el atajo también la cierra");
    // El teclado volvió a la terminal.
    harness.run_steps(4);
    text(&mut harness, "fin");
    press(&mut harness, Key::Enter);
    until(&mut harness, "lo que oyó", |_| heard.exists());
    assert_eq!(fs::read_to_string(heard).unwrap(), "fin");
}

#[test]
fn closing_without_choosing_gives_the_keyboard_back_with_the_text() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    start(&mut harness, "Moneda", Some("api"));
    setup.arguments(&mut harness, "api", 1);
    until(&mut harness, "el campo", |harness| typed(harness).is_some());
    text(&mut harness, "quiero");
    for close in [Key::Escape, Key::K] {
        open(&mut harness);
        assert_eq!(typed(&harness), None);
        text(&mut harness, "api");
        match close {
            Key::Escape => press(&mut harness, Key::Escape),
            _ => shortcut(&mut harness),
        }
        assert!(!is_open(&harness));
        harness.run_steps(4);
        text(&mut harness, " más");
    }
    assert_eq!(typed(&harness).as_deref(), Some("quiero más más"));
    // También con un clic fuera.
    open(&mut harness);
    let at = eframe::egui::pos2(20.0, 780.0);
    harness.hover_at(at);
    harness.drag_at(at);
    harness.drop_at(at);
    harness.run_steps(6);
    assert!(!is_open(&harness));
    assert_eq!(typed(&harness).as_deref(), Some("quiero más más"));

    // A un botón, que no pide el teclado por su cuenta.
    harness.key_press_modifiers(mods(), Key::B);
    harness.run_steps(3);
    let is_on_new = |harness: &Harness<'_, App>| {
        let mut found = harness.query_all_by_label("Nuevo agente");
        found.next().unwrap().accesskit_node().is_focused()
    };
    assert!(is_on_new(&harness));
    open(&mut harness);
    assert!(!is_on_new(&harness));
    press(&mut harness, Key::Escape);
    harness.run_steps(4);
    assert!(is_on_new(&harness));
}

#[test]
fn the_keyboard_and_the_mouse_move_through_it() {
    let setup = Setup::new();
    let mut harness = two_workspaces(&setup);
    open(&mut harness);
    assert!(harness.get_by_label(SEARCH).accesskit_node().is_focused());
    // Sus estados ya no cambian solos.
    expect_row(&mut harness, "Pagos. Claude Code, sin actividad");
    expect_row(&mut harness, "Moneda. Claude Code, sin actividad");
    let all = rows(&harness);
    assert!(all.len() > 2, "{all:#?}");
    assert_eq!(chosen(&harness), all[0]);
    press(&mut harness, Key::ArrowUp);
    assert_eq!(chosen(&harness), *all.last().unwrap());
    press(&mut harness, Key::ArrowDown);
    assert_eq!(chosen(&harness), all[0]);
    press(&mut harness, Key::ArrowDown);
    assert_eq!(chosen(&harness), all[1]);
    // Al escribir se vuelve a la primera, y Enter la abre.
    text(&mut harness, "moneda");
    assert_eq!(chosen(&harness), rows(&harness)[0]);
    press(&mut harness, Key::Enter);
    assert!(!is_open(&harness));
    expect(&mut harness, "Claude Code en api, rama main");

    open(&mut harness);
    pick(&mut harness, "Pagos. ");
    assert!(!is_open(&harness));
    expect(&mut harness, "Claude Code en web, rama main");
}

#[test]
fn a_long_list_scrolls_to_the_chosen_row_in_the_smallest_window() {
    let setup = Setup::new();
    let repos = ["a1", "a2", "a3", "a4", "a5", "a6", "a7", "a8", "a9", "a10"];
    let root = setup.workspace("ws", &repos);
    let environment = setup.computer.environment();
    let saved = Saved::with_language("es");
    let mut harness = app_with(&saved, Some(root), [760.0, 460.0], environment);
    expect(&mut harness, "Nuevo agente");
    open(&mut harness);
    text(&mut harness, "a");
    let screen = Rect::from_min_size(eframe::egui::Pos2::ZERO, eframe::egui::vec2(760.0, 460.0));
    let inside = |harness: &Harness<'_, App>, label: &str| {
        screen.contains_rect(harness.get_by_label(label).rect())
    };
    assert!(inside(&harness, SEARCH), "el buscador");
    assert!(inside(&harness, "Esc Cerrar"), "el pie");
    let count = rows(&harness).len();
    assert!(count > 30);
    press(&mut harness, Key::ArrowUp);
    harness.run_steps(10);
    let last = chosen(&harness);
    assert!(inside(&harness, &last), "la elegida queda a la vista");
    assert!(
        harness.get_by_label(&last).rect().bottom()
            < harness.get_by_label("Esc Cerrar").rect().top()
    );
    press(&mut harness, Key::ArrowDown);
    harness.run_steps(10);
    let first = chosen(&harness);
    assert!(inside(&harness, &first));
    assert!(
        harness.get_by_label(&first).rect().top() > harness.get_by_label(SEARCH).rect().bottom()
    );
}

#[test]
fn with_nothing_typed_it_lists_who_waits_and_what_was_seen() {
    let setup = Setup::new();
    let mut harness = two_workspaces(&setup);
    open(&mut harness);
    assert!(!has(&harness, "Te esperan"), "nadie espera");
    expect(&mut harness, "Lo último");
    // El último visto primero; el que está a la vista cuenta.
    assert_eq!(names(&harness), ["Pagos", "Moneda", "Nuevo agente"]);
    let new = rows(&harness).pop().unwrap();
    assert_eq!(new, format!("Nuevo agente. en dos. {}", keys("T")));
    press(&mut harness, Key::Escape);

    // El que espera hace más tiempo va primero, aunque se haya abierto después.
    setup.order("web", "permiso");
    expect(&mut harness, "dos, 1 agente te espera");
    setup.order("api", "pregunta");
    expect(&mut harness, "uno, 1 agente te espera");
    open(&mut harness);
    expect(&mut harness, "Te esperan");
    assert_eq!(
        rows(&harness)[..2],
        [
            format!(
                "Pagos. Claude Code, pide permiso, web en dos. {}",
                keys("1")
            ),
            "Moneda. Claude Code, te hizo una pregunta, api en uno".to_owned(),
        ]
    );
    // No se repiten en «Lo último».
    assert_eq!(names(&harness), ["Pagos", "Moneda", "Nuevo agente"]);
}

#[test]
fn what_was_seen_keeps_five_agents_and_repos() {
    let setup = Setup::new();
    let repos = ["a", "b", "c", "d", "e", "f"];
    let root = setup.workspace("ws", &repos);
    let mut harness = setup.open(&root);
    for repo in repos {
        let row = format!("{repo}. main, ");
        until(&mut harness, &row, |harness| {
            harness.query_all_by_label_contains(&row).next().is_some()
        });
        harness.get_by_label_contains(&row).click();
        harness.run_steps(3);
    }
    open(&mut harness);
    assert_eq!(names(&harness), ["f", "e", "d", "c", "b", "Nuevo agente"]);
    assert_eq!(rows(&harness)[0], "f. main, limpio");
}

#[test]
fn what_is_typed_is_grouped_and_each_action_is_found() {
    let setup = Setup::new();
    let one = setup.workspace("uno", &["api", "web"]);
    let two = setup.workspace("dos", &["api"]);
    let mut harness = setup.open(&one);
    start(&mut harness, "Revisar la api", Some("api"));
    start(&mut harness, "Portada", Some("web"));
    setup.computer.will_pick(&two);
    click(&mut harness, "Abrir otro workspace");
    click(&mut harness, "Abrir otra carpeta");
    expect(&mut harness, "¿En qué trabajamos?");
    open(&mut harness);
    text(&mut harness, "API");
    expect_row(&mut harness, "api. main, limpio, en uno");
    expect_row(&mut harness, "api. main, limpio, en dos");
    for title in ["Agentes", "Repos", "Acciones"] {
        assert!(has(&harness, title), "{title}");
    }
    assert_eq!(
        names(&harness),
        [
            "Revisar la api",
            "api",
            "api",
            "Nuevo agente en api",
            "Abrir una terminal en api",
            "Pull en api",
            "Nuevo agente en api",
            "Abrir una terminal en api",
            "Pull en api",
        ]
    );
    // Dos repos con el mismo nombre: cada fila dice su workspace.
    assert_eq!(
        rows(&harness)[1..3],
        ["api. main, limpio, en uno", "api. main, limpio, en dos"]
    );
    assert_eq!(rows(&harness)[3], "Nuevo agente en api. uno");

    // Primero lo que comienza con lo escrito.
    press(&mut harness, Key::Escape);
    open(&mut harness);
    text(&mut harness, "ab uno");
    assert_eq!(
        names(&harness),
        ["Abrir una terminal en api", "Abrir una terminal en web"]
    );
}

#[test]
fn a_workspace_is_found_by_its_name_and_enter_shows_its_tab() {
    let setup = Setup::new();
    let mut harness = two_workspaces(&setup);
    open(&mut harness);
    assert!(!has(&harness, "Workspaces"), "sin escribir no aparecen");
    text(&mut harness, "UNO");
    expect_row(&mut harness, "uno. 1 repo");
    assert!(has(&harness, "Workspaces"));
    assert!(!names(&harness).contains(&"dos".to_owned()));
    press(&mut harness, Key::Escape);

    // Si alguien espera ahí, la fila lo dice.
    setup.order("api", "pregunta");
    expect(&mut harness, "uno, 1 agente te espera");
    open(&mut harness);
    text(&mut harness, "uno");
    expect_row(&mut harness, "uno. 1 agente te espera");
    let at = names(&harness).iter().position(|name| name == "uno");
    for _ in 0..at.unwrap() {
        press(&mut harness, Key::ArrowDown);
    }
    assert_eq!(chosen(&harness), "uno. 1 agente te espera");
    press(&mut harness, Key::Enter);
    assert!(!is_open(&harness));
    expect(&mut harness, "Claude Code en api, rama main");
}

#[test]
fn nothing_that_closes_or_erases_is_offered() {
    let setup = Setup::new();
    let mut harness = two_workspaces(&setup);
    open(&mut harness);
    // Cada fila tiene una «e», una «a» o una «o».
    let mut all = Vec::new();
    for letter in ["a", "e", "o"] {
        text(&mut harness, letter);
        all.extend(names(&harness));
        press(&mut harness, Key::Escape);
        open(&mut harness);
    }
    for general in [
        "Nuevo agente",
        "Abrir una terminal",
        "Todos los agentes",
        "Configurar",
        "Specs",
        "Agregar repo",
        "Ajustes",
    ] {
        assert!(
            all.iter().any(|name| name == general),
            "{general}: {all:#?}"
        );
    }
    for word in [
        "Cerrar",
        "Detener",
        "Borrar",
        "Deshacer",
        "Quitar",
        "Reiniciar",
    ] {
        assert!(
            all.iter().all(|name| !name.contains(word)),
            "{word}: {all:#?}"
        );
    }
}

#[test]
fn the_general_actions_do_what_their_buttons_do() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    start(&mut harness, "Moneda", Some("api"));
    let run = |harness: &mut Harness<'_, App>, action: &str| {
        open(harness);
        text(harness, action);
        pick(harness, action);
        assert!(!is_open(harness));
    };
    run(&mut harness, "Nuevo agente");
    expect(&mut harness, "¿Qué quieres que haga?");
    click(&mut harness, "Cancelar");
    run(&mut harness, "Abrir una terminal");
    until(&mut harness, "la terminal", |harness| {
        harness
            .query_all_by_label_contains("Terminal. ")
            .next()
            .is_some()
    });
    run(&mut harness, "Todos los agentes");
    expect(&mut harness, "Ningún agente te espera");
    // Desde la vista de todos, lo del workspace lo pone a la vista.
    run(&mut harness, "Specs");
    expect(&mut harness, "Nueva spec");
    run(&mut harness, "Configurar");
    expect(&mut harness, "Reglas");
    run(&mut harness, "Agregar repo");
    expect_part(&mut harness, "Agregar repos a ws");
    click(&mut harness, "Cancelar");
    run(&mut harness, "Ajustes");
    expect(&mut harness, "Borrar mis datos de este computador");
}

#[test]
fn a_repo_of_another_workspace_opens_there_and_so_do_its_actions() {
    let setup = Setup::new();
    let mut harness = two_workspaces(&setup);
    let run = |harness: &mut Harness<'_, App>, start: &str| {
        open(harness);
        text(harness, "api");
        pick(harness, start);
        assert!(!is_open(harness));
    };
    run(&mut harness, "api. ");
    expect(&mut harness, "Agentes en este repo");
    expect(&mut harness, "Ir, Moneda");
    click(&mut harness, "dos");
    run(&mut harness, "Nuevo agente en api");
    expect(&mut harness, "¿Qué quieres que haga?");
    assert_eq!(rows(&harness), Vec::<String>::new());
    click(&mut harness, "Empezar");
    setup.arguments(&mut harness, "api", 2);
    click(&mut harness, "dos");
    run(&mut harness, "Abrir una terminal en api");
    until(&mut harness, "la terminal en api", |harness| {
        harness.query_all_by_label("Terminal. api").next().is_some()
    });
}

#[test]
fn pull_shows_the_repo_and_asks_while_an_agent_works() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &[]);
    fs::write(root.join("workspace.repos"), "api u\n").unwrap();
    let remote = Remote::new(setup.dir.path().join("origen"), root.join("api"));
    let arrived = |content: &str| remote.read("b.txt") == content;
    remote.push("main", "b.txt", &lines(&[(1, "uno")]));
    let mut harness = setup.open(&root);
    expect_part(&mut harness, "api. main");

    // Sin nadie trabajando, trae sin preguntar.
    open(&mut harness);
    text(&mut harness, "pull");
    press(&mut harness, Key::Enter);
    expect(&mut harness, "Pull desde otra rama");
    until(&mut harness, "lo traído", |_| {
        arrived(&lines(&[(1, "uno")]))
    });

    remote.push("main", "b.txt", &lines(&[(1, "dos")]));
    start(&mut harness, "Moneda", Some("api"));
    setup.order("api", "trabaja");
    expect(&mut harness, "Moneda. Claude Code, trabajando, api");
    open(&mut harness);
    text(&mut harness, "pull");
    press(&mut harness, Key::Enter);
    expect(&mut harness, "Hay un agente trabajando en api");
    assert!(arrived(&lines(&[(1, "uno")])));
    click(&mut harness, "Traer de todos modos");
    until(&mut harness, "lo traído", |_| {
        arrived(&lines(&[(1, "dos")]))
    });
}

/// Deja el panel de instrucciones con algo escrito y sin guardar.
fn leave_unsaved(harness: &mut Harness<'_, App>) {
    click(harness, "Configurar");
    click(harness, "Instrucciones");
    until(harness, "el campo", |harness| {
        harness
            .query_all_by_role(Role::MultilineTextInput)
            .next()
            .is_some()
    });
    let mut fields = harness.query_all_by_role(Role::MultilineTextInput);
    fields.next().unwrap().focus();
    drop(fields);
    harness.run_steps(3);
    text(harness, "Algo nuevo");
    expect(harness, "Instrucciones •");
}

#[test]
fn unsaved_changes_are_asked_about_and_then_it_goes_on() {
    let setup = Setup::new();
    let mut harness = two_workspaces(&setup);
    leave_unsaved(&mut harness);

    // A un agente de este workspace.
    open(&mut harness);
    text(&mut harness, "pagos");
    press(&mut harness, Key::Enter);
    expect(&mut harness, "Cerrar sin guardar");
    click(&mut harness, "Seguir editando");
    expect(&mut harness, "Instrucciones •");
    open(&mut harness);
    text(&mut harness, "pagos");
    press(&mut harness, Key::Enter);
    click(&mut harness, "Cerrar sin guardar");
    expect(&mut harness, "Claude Code en web, rama main");

    // Y desde otro workspace, a un repo de este.
    leave_unsaved(&mut harness);
    click(&mut harness, "uno");
    open(&mut harness);
    text(&mut harness, "web");
    pick(&mut harness, "web. ");
    expect(&mut harness, "Cerrar sin guardar");
    click(&mut harness, "Cerrar sin guardar");
    expect(&mut harness, "Agentes en este repo");

    // «Pull» también cierra el panel.
    leave_unsaved(&mut harness);
    open(&mut harness);
    text(&mut harness, "pull web");
    press(&mut harness, Key::Enter);
    expect(&mut harness, "Cerrar sin guardar");
    click(&mut harness, "Cerrar sin guardar");
    expect(&mut harness, "Pull desde otra rama");
}

#[test]
fn nothing_matching_is_said_and_enter_does_nothing() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    open(&mut harness);
    text(&mut harness, "facturas");
    expect(&mut harness, "Nada coincide con «facturas»");
    expect(
        &mut harness,
        "Prueba con el nombre de un agente, un repo o una acción.",
    );
    assert!(!has(&harness, "Enter Abrir"));
    press(&mut harness, Key::Enter);
    press(&mut harness, Key::ArrowDown);
    assert!(is_open(&harness));
    assert!(harness.get_by_label(SEARCH).accesskit_node().is_focused());
}

#[test]
fn what_disappears_leaves_the_list_and_the_next_is_chosen() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["a1", "a2", "a3", "a4"]);
    // Cada «repos.sh» espera su turno, y al terminar el workspace se relee.
    let script = "n=1; [ -e uno ] && n=2; : > uno\nwhile [ ! -e sigue$n ]; do sleep 0.05; done\n";
    fs::write(root.join("repos.sh"), script).unwrap();
    let mut harness = setup.open(&root);
    expect_part(&mut harness, "a4. main");
    for turn in ["uno", "dos"] {
        click(&mut harness, "Pull");
        let started = wait_for(|| root.join("uno").exists());
        assert!(started, "{turn}");
    }
    open(&mut harness);
    text(&mut harness, "a");
    expect_row(&mut harness, "a3. main");
    // La elegida no es la que se va: se conserva.
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::ArrowDown);
    let third = chosen(&harness);
    assert!(third.starts_with("a3. "), "{third}");
    let remove = |kept: &str, turn: u8, gone: &str, harness: &mut Harness<'_, App>| {
        fs::write(root.join("workspace.repos"), kept).unwrap();
        fs::write(root.join(format!("sigue{turn}")), "").unwrap();
        until(harness, gone, |harness| {
            !rows(harness).iter().any(|row| row.starts_with(gone))
        });
    };
    remove("a2 u\na3 u\na4 u\n", 1, "a1. main", &mut harness);
    assert_eq!(chosen(&harness), third);
    // Se va la elegida: queda la siguiente.
    remove("a2 u\na4 u\n", 2, "a3. main", &mut harness);
    assert!(chosen(&harness).starts_with("a4. "), "{}", chosen(&harness));
}

#[test]
fn it_does_not_open_over_another_window_or_in_the_welcome() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    for (button, shown) in [
        ("Ajustes", "Borrar mis datos de este computador"),
        ("Nuevo agente", "¿Qué quieres que haga?"),
        ("Agregar repo", "Agregar repos a ws"),
    ] {
        if button == "Ajustes" {
            click(&mut harness, "GitHub sin conectar");
        }
        click(&mut harness, button);
        expect_part(&mut harness, shown);
        shortcut(&mut harness);
        assert!(!is_open(&harness), "{button}");
        // Ajustes es más alto que la ventana: su «Cancelar» se alcanza desplazando.
        if button == "Ajustes" {
            harness.get_by_label("Cancelar").scroll_to_me();
            harness.run_steps(20);
        }
        click(&mut harness, "Cancelar");
    }
    // Una pregunta de una pantalla del workspace.
    leave_unsaved(&mut harness);
    click(&mut harness, "Volver a los agentes");
    expect(&mut harness, "Cerrar sin guardar");
    shortcut(&mut harness);
    assert!(!is_open(&harness));
    click(&mut harness, "Cerrar sin guardar");

    // La pregunta antes de cerrar.
    start(&mut harness, "Moneda", Some("api"));
    setup.order("api", "trabaja");
    expect(&mut harness, "Moneda. Claude Code, trabajando, api");
    click(&mut harness, "Cerrar ws");
    expect_part(&mut harness, "sin terminar");
    shortcut(&mut harness);
    assert!(!is_open(&harness));

    let environment = setup.computer.environment();
    // El idioma es uno para todo el programa: las pruebas de este archivo van en el mismo.
    let mut saved = Saved::first_time();
    eframe::set_value(&mut saved, "language", &"es");
    let mut welcome = app_with(&saved, None, [1280.0, 800.0], environment);
    welcome.run_steps(5);
    shortcut(&mut welcome);
    assert!(
        welcome
            .query_all_by_role(Role::ListBoxOption)
            .next()
            .is_none()
    );
}

#[test]
fn without_a_workspace_in_view_only_what_makes_sense_is_offered() {
    let setup = Setup::new();
    let environment = setup.computer.environment();
    let saved = Saved::with_language("es");
    let mut harness = app_with(&saved, None, [1280.0, 800.0], environment);
    expect(&mut harness, "Ajustes");
    open(&mut harness);
    assert_eq!(rows(&harness), ["Ajustes"]);
    text(&mut harness, "nuevo");
    assert!(rows(&harness).is_empty());

    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    click(&mut harness, "RepoDeck");
    open(&mut harness);
    assert_eq!(names(&harness), ["Todos los agentes", "Ajustes"]);
}

/// Cómo se pintó cada tramo de texto de una fila: su color y si va subrayado.
fn painted(harness: &Harness<'_, App>, row: Rect) -> Vec<(eframe::egui::Color32, bool)> {
    fn texts<'a>(shape: &'a Shape, found: &mut Vec<&'a TextShape>) {
        match shape {
            Shape::Text(text) => found.push(text),
            Shape::Vec(shapes) => shapes.iter().for_each(|shape| texts(shape, found)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    for clipped in &harness.output().shapes {
        texts(&clipped.shape, &mut found);
    }
    let inside = found.into_iter().filter(|text| row.contains(text.pos));
    inside
        .flat_map(|text| &text.galley.job.sections)
        .map(|part| (part.format.color, part.format.underline.width > 0.0))
        .collect()
}

#[test]
fn everything_in_the_chosen_row_is_written_to_be_read_on_it() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    start(&mut harness, "Moneda", Some("api"));
    open(&mut harness);
    text(&mut harness, "api");
    harness.run_steps(3);
    let rects: Vec<Rect> = harness
        .query_all_by_role(Role::ListBoxOption)
        .map(|row| row.rect())
        .collect();
    // La elegida: el agente, con su atajo y con «api» en el detalle.
    let on = painted(&harness, rects[0]);
    assert!(on.len() > 2, "{on:?}");
    // Todo del color del nombre, que es el que se lee sobre su fondo.
    let strong = on[0].0;
    assert!(on.iter().all(|(color, _)| *color == strong), "{on:?}");
    assert!(on.iter().any(|(_, underlined)| *underlined), "{on:?}");
    // Las demás quedan como estaban.
    let off = painted(&harness, rects[1]);
    let others = off.iter().filter(|(color, _)| *color != strong);
    let others: std::collections::HashSet<_> = others.map(|(color, _)| color).collect();
    assert_eq!(others.len(), 2, "el acento y el del texto: {off:?}");
    assert!(off.iter().all(|(_, underlined)| !underlined), "{off:?}");
}

#[test]
fn pull_from_the_palette_looks_at_the_repo_again() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &[]);
    fs::write(root.join("workspace.repos"), "api u\n").unwrap();
    let api = root.join("api");
    let remote = Remote::new(setup.dir.path().join("origen"), api.clone());
    remote.push("main", "b.txt", &lines(&[(1, "uno")]));
    git_text(&api, &["checkout", "--detach"]);
    let mut harness = setup.open(&root);
    expect_part(&mut harness, "api. ");
    let pull = |harness: &mut Harness<'_, App>| {
        open(harness);
        text(harness, "pull api");
        press(harness, Key::Enter);
    };
    // Se ve el repo sin rama, y se sale de él.
    pull(&mut harness);
    expect_part(&mut harness, "Pull. ");
    click(&mut harness, "Todos los agentes");
    expect(&mut harness, "Ningún agente te espera");

    // Ya en una rama, trae.
    git_text(&api, &["checkout", "main"]);
    pull(&mut harness);
    until(&mut harness, "lo traído", |_| {
        remote.read("b.txt") == lines(&[(1, "uno")])
    });
    expect(&mut harness, "Pull desde otra rama");

    // Y al revés: se vio con rama y ya no la tiene, así que se ve por qué no se puede.
    click(&mut harness, "Todos los agentes");
    expect(&mut harness, "Ningún agente te espera");
    git_text(&api, &["checkout", "--detach"]);
    pull(&mut harness);
    expect_part(&mut harness, "Pull. ");
    harness.run_steps(6);
    assert!(!has(&harness, "No se trajeron los cambios"));
}

fn ask_to_close(harness: &mut Harness<'_, App>) {
    let viewports = &mut harness.input_mut().viewports;
    let root = viewports.entry(ViewportId::ROOT).or_default();
    root.events.push(ViewportEvent::Close);
    harness.run_steps(4);
}

#[test]
fn a_question_that_appears_on_top_takes_the_place_of_the_palette() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    start(&mut harness, "Moneda", Some("api"));
    setup.order("api", "trabaja");
    expect(&mut harness, "Moneda. Claude Code, trabajando, api");

    // La pregunta antes de cerrar la app.
    open(&mut harness);
    ask_to_close(&mut harness);
    expect(&mut harness, "Seguir trabajando");
    assert!(!is_open(&harness), "{:#?}", on_screen(&harness));
    press(&mut harness, Key::Escape);
    assert!(
        !has(&harness, "Seguir trabajando"),
        "{:#?}",
        on_screen(&harness)
    );

    // La de un panel con cambios sin guardar.
    leave_unsaved(&mut harness);
    open(&mut harness);
    ask_to_close(&mut harness);
    expect(&mut harness, "Cerrar sin guardar");
    assert!(!is_open(&harness), "{:#?}", on_screen(&harness));
    press(&mut harness, Key::Escape);
    assert!(
        !has(&harness, "Cerrar sin guardar"),
        "{:#?}",
        on_screen(&harness)
    );
}

/// Con más filas que alto, la paleta se desplaza y las filas terminan antes de la barra.
#[test]
fn the_rows_end_before_the_scroll_bar() {
    let setup = Setup::new();
    setup.computer.set("signed-in", true);
    let root = setup.workspace(
        "ws",
        &["repo1", "repo2", "repo3", "repo4", "repo5", "repo6"],
    );
    let mut harness = setup.open(&root);
    harness.set_size([1280.0, 360.0].into());
    harness.run_steps(5);
    open(&mut harness);
    text(&mut harness, "repo");
    let rows: Vec<Rect> = harness
        .query_all_by_role(Role::ListBoxOption)
        .map(|row| row.rect())
        .collect();
    let bars: Vec<Rect> = harness
        .query_all_by_role(Role::ScrollBar)
        .map(|bar| bar.rect())
        .filter(|bar| bar.x_range().intersects(rows[0].x_range().expand(12.0)))
        .filter(|bar| bar.y_range().intersects(rows[0].y_range()))
        .collect();
    assert_eq!(bars.len(), 1, "{bars:?}");
    for row in rows {
        assert!(row.right() <= bars[0].left(), "{row:?} y {:?}", bars[0]);
    }
}
