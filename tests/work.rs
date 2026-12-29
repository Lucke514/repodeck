//! La pantalla de trabajo, con un `claude` de mentira que informa su estado como el de verdad.

mod comun;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use eframe::egui::{
    Key, Modifiers,
    accesskit::{Role, Toggled},
};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use repodeck::app::App;
use repodeck::core::provider::Provider;

use comun::agentes::{SAVED_ID, install, opened, saved};
use comun::reglas::real_git;
use comun::taller::{Setup, asks, result, sample, talk, used};
use comun::{
    Saved, choose, claude_row, click, contents, expect, has, on_screen, start_agent as start, wait,
};

/// Espera un texto que contenga `part`.
fn expect_part(harness: &mut Harness<'_, App>, part: &str) {
    let found = wait(|| {
        harness.step();
        on_screen(harness).iter().any(|text| text.contains(part))
    });
    assert!(found, "falta «{part}» entre {:#?}", on_screen(harness));
}

fn value_after<'a>(arguments: &'a [String], flag: &str) -> Option<&'a str> {
    let at = arguments.iter().position(|argument| argument == flag)?;
    arguments.get(at + 1).map(String::as_str)
}

fn save(harness: &mut Harness<'_, App>, saved: &mut Saved) {
    eframe::App::save(harness.state_mut(), saved);
}

#[test]
fn an_agent_starts_with_its_request_and_its_own_settings() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    click(&mut harness, "Nuevo agente");
    expect(&mut harness, "¿Qué quieres que haga?");
    choose(&mut harness, "Modelo", "Sonnet");
    choose(&mut harness, "Permisos", "Planifica");
    click(&mut harness, "Cancelar");

    // Lo que se eligió y se canceló no queda.
    start(&mut harness, "-- arregla $HOME; el «pago»", Some("api"));
    let arguments = setup.arguments(&mut harness, "api", 1);
    assert_eq!(value_after(&arguments, "--model"), None);
    assert_eq!(
        value_after(&arguments, "--"),
        Some("-- arregla $HOME; el «pago»")
    );
    assert!(arguments.contains(&"clave=si".to_owned()));
    let settings = value_after(&arguments, "--settings").unwrap();
    let settings: serde_json::Value = serde_json::from_str(settings).unwrap();
    assert_eq!(settings["theme"], "dark-ansi");
    // La clave no se ve en los argumentos, que puede leer cualquiera en el equipo.
    let hook = &settings["hooks"]["Stop"][0]["hooks"][0];
    assert_eq!(hook["headers"]["Authorization"], "Bearer $REPODECK_KEY");

    click(&mut harness, "Nuevo agente");
    choose(&mut harness, "Modelo", "Sonnet");
    choose(&mut harness, "Permisos", "Planifica");
    harness.get_all_by_label("Empezar").last().unwrap().click();
    let arguments = setup.arguments(&mut harness, "ws", 1);
    assert_eq!(value_after(&arguments, "--model"), Some("sonnet"));
    assert_eq!(value_after(&arguments, "--permission-mode"), Some("plan"));
    assert_eq!(value_after(&arguments, "--"), None);
}

#[test]
fn the_sidebar_says_what_each_agent_needs() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api", "web"]);
    let mut harness = setup.open(&root);
    start(&mut harness, "Moneda", Some("api"));
    start(&mut harness, "Pagos", Some("web"));
    for (order, state) in [
        ("trabaja", "Trabajando"),
        ("permiso", "Pide permiso"),
        ("pregunta", "Te hizo una pregunta"),
        // Borrar el estado informado no inventa otro.
        ("olvida", "Abierto"),
        ("trabaja", "Trabajando"),
        ("falla TGltaXRl", "Se cortó"),
        ("termina", "Terminó"),
    ] {
        setup.order("api", order);
        expect(
            &mut harness,
            &claude_row("Moneda", &format!("{state}, api")),
        );
        let waiting = has(&harness, "ws, 1 agente te espera");
        assert_eq!(
            waiting,
            state.contains("Pide") || state.contains("pregunta")
        );
    }
    // Al abrirlo deja de ser novedad.
    click(&mut harness, &claude_row("Moneda", "Terminó, api"));
    expect(&mut harness, &claude_row("Moneda", "Sin actividad, api"));

    setup.order("api", "titulo Moneda en los pedidos");
    expect(
        &mut harness,
        &claude_row("Moneda en los pedidos", "Sin actividad, api"),
    );
    let data = r#"datos {"model":{"id":"claude-opus-5-6","display_name":"Opus 5.6"},"effort":{"level":"high"},"context_window":{"used_percentage":42}}"#;
    setup.order("api", data);
    for text in ["Modelo Opus 5.6", "Esfuerzo Alto", "42%"] {
        expect(&mut harness, text);
    }
}

#[test]
fn two_workspaces_keep_working_side_by_side() {
    let setup = Setup::new();
    let (one, two) = (
        setup.workspace("uno", &["api"]),
        setup.workspace("dos", &["web"]),
    );
    let mut harness = setup.open(&one);
    start(&mut harness, "Moneda", Some("api"));
    setup.order("api", "trabaja");
    expect(&mut harness, &claude_row("Moneda", "Trabajando, api"));

    setup.computer.will_pick(&two);
    click(&mut harness, "Abrir otro workspace");
    click(&mut harness, "Abrir otra carpeta");
    expect(&mut harness, "dos");
    assert!(!has(&harness, &claude_row("Moneda", "Trabajando, api")));
    // Pide algo mientras se mira el otro.
    setup.order("api", "permiso");
    expect(&mut harness, "uno, 1 agente te espera");
    click(&mut harness, "uno, 1 agente te espera");
    expect(&mut harness, &claude_row("Moneda", "Pide permiso, api"));

    // Abrir uno que ya está abierto lleva a su pestaña.
    setup.computer.will_pick(&two);
    click(&mut harness, "Abrir otro workspace");
    click(&mut harness, "Abrir otra carpeta");
    harness.run_steps(3);
    let tabs = harness.get_all_by_role(Role::Tab).count();
    assert_eq!(tabs, 2);

    // Si desaparece una carpeta, lo dice, y el otro sigue igual.
    fs::rename(&two, setup.dir.path().join("movido")).unwrap();
    click(&mut harness, "Refrescar");
    expect(&mut harness, "La carpeta de este workspace ya no está");
    click(&mut harness, "uno, 1 agente te espera");
    expect(&mut harness, &claude_row("Moneda", "Pide permiso, api"));
}

#[test]
fn a_change_waits_for_claude_and_reopens_only_that_agent() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api", "web"]);
    let mut harness = setup.open(&root);
    start(&mut harness, "Pagos", Some("web"));
    start(&mut harness, "Moneda", Some("api"));
    let first = setup.arguments(&mut harness, "api", 1);
    let id = value_after(&first, "--session-id").unwrap().to_owned();
    setup.order("api", "trabaja");
    expect(&mut harness, &claude_row("Moneda", "Trabajando, api"));

    let change = |harness: &mut Harness<'_, App>| {
        click(harness, "Modelo de siempre");
        click(harness, "Sonnet. Tareas más livianas y acotadas");
        click(harness, "Bajo");
        click(harness, "Aplicar");
        expect(harness, "El cambio se aplica cuando Claude termine.");
    };
    change(&mut harness);
    click(&mut harness, "Cancelar el cambio");
    assert!(!has(&harness, "El cambio se aplica cuando Claude termine."));
    change(&mut harness);
    setup.order("api", "termina");
    let second = setup.arguments(&mut harness, "api", 2);
    assert_eq!(value_after(&second, "--resume"), Some(&*id));
    assert_eq!(value_after(&second, "--model"), Some("sonnet"));
    assert_eq!(value_after(&second, "--effort"), Some("low"));
    assert_eq!(value_after(&second, "--"), None);
    // El título sigue, y el otro agente no se enteró.
    expect(&mut harness, &claude_row("Moneda", "Sin actividad, api"));
    setup.arguments(&mut harness, "web", 1);

    // Claude Code dejó rigiendo otra cosa.
    let other = r#"datos {"model":{"id":"claude-haiku-5-5","display_name":"Haiku 5.5"},"effort":{"level":"low"}}"#;
    setup.order("api", other);
    expect(&mut harness, "Modelo Haiku 5.5");
    expect_part(&mut harness, "no aceptó todo lo que elegiste");
}

#[test]
fn restarting_keeps_the_conversation_or_starts_over() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    start(&mut harness, "Moneda", Some("api"));
    let first = setup.arguments(&mut harness, "api", 1);
    let id = value_after(&first, "--session-id").unwrap().to_owned();

    click(&mut harness, "Reiniciar");
    expect(&mut harness, "Reiniciar «Moneda»");
    harness
        .get_all_by_label("Reiniciar")
        .last()
        .unwrap()
        .click();
    let same = setup.arguments(&mut harness, "api", 2);
    assert_eq!(value_after(&same, "--resume"), Some(&*id));

    click(&mut harness, "Reiniciar");
    click(&mut harness, "Empezar de cero");
    harness
        .get_all_by_label("Reiniciar")
        .last()
        .unwrap()
        .click();
    let new = setup.arguments(&mut harness, "api", 3);
    assert_eq!(value_after(&new, "--resume"), None);
    assert_ne!(value_after(&new, "--session-id"), Some(&*id));

    // Sin nada conversado no hay qué retomar: Claude Code lo rechazaría.
    click(&mut harness, "Reiniciar");
    harness
        .get_all_by_label("Reiniciar")
        .last()
        .unwrap()
        .click();
    let empty = setup.arguments(&mut harness, "api", 4);
    assert_eq!(value_after(&empty, "--resume"), None);
}

#[test]
fn a_session_that_ends_can_be_resumed_now_or_later() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut saved = Saved::with_language("es");
    let mut harness = setup.open_with(&saved, &root);
    start(&mut harness, "Moneda", Some("api"));
    let first = setup.arguments(&mut harness, "api", 1);
    let id = value_after(&first, "--session-id").unwrap().to_owned();
    setup.order("api", "dice Llegaste al límite");
    setup.order("api", "sale 1");
    expect(&mut harness, "Esta sesión se cortó");
    expect_part(
        &mut harness,
        "Llegaste al límite. La conversación está guardada.",
    );
    click(&mut harness, "Retomar");
    let second = setup.arguments(&mut harness, "api", 2);
    assert_eq!(value_after(&second, "--resume"), Some(&*id));

    click(&mut harness, "Detener");
    expect(&mut harness, "Esta sesión se cerró");
    harness.get_all_by_label("Cerrar").last().unwrap().click();
    expect(&mut harness, "O retoma una conversación");
    save(&mut harness, &mut saved);
    drop(harness);

    // Se recuerda cuál es, nunca lo que se dijo.
    let kept = eframe::Storage::get_string(&saved, "conversations").unwrap();
    assert!(kept.contains(&id) && kept.contains("Moneda") && !kept.contains("límite"));
    let mut harness = setup.open_with(&saved, &root);
    expect(&mut harness, "Moneda");
    click(&mut harness, "Retomar");
    let third = setup.arguments(&mut harness, "api", 3);
    assert_eq!(value_after(&third, "--resume"), Some(&*id));
    expect(&mut harness, &claude_row("Moneda", "Sin actividad, api"));

    // Claude Code ya la borró.
    setup.order("api", "dice No conversation found with session ID: x");
    setup.order("api", "sale 1");
    expect(
        &mut harness,
        "Claude Code ya no tiene esta conversación. Puedes empezar una nueva con Claude Code en el mismo repo.",
    );
    click(&mut harness, "Quitar de la lista");
    expect(&mut harness, "¿En qué trabajamos?");
    assert!(!has(&harness, "Moneda"));
}

#[test]
fn closing_names_who_would_be_interrupted() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api", "web"]);
    let mut harness = setup.open(&root);
    start(&mut harness, "Moneda", Some("api"));
    start(&mut harness, "Pagos", Some("web"));
    setup.order("api", "trabaja");
    setup.order("web", "termina");
    expect(&mut harness, &claude_row("Moneda", "Trabajando, api"));
    expect(&mut harness, &claude_row("Pagos", "Sin actividad, web"));

    click(&mut harness, "Cerrar ws");
    expect(&mut harness, "Hay 1 agente sin terminar en ws");
    click(&mut harness, "Seguir trabajando");
    expect(&mut harness, &claude_row("Moneda", "Trabajando, api"));
    click(&mut harness, "Cerrar ws");
    click(&mut harness, "Detener y cerrar");
    expect(&mut harness, "Abrir otra carpeta");
}

#[test]
fn everything_works_without_a_mouse() {
    let setup = Setup::new();
    let (one, two) = (
        setup.workspace("uno", &["api"]),
        setup.workspace("dos", &["web"]),
    );
    let mut harness = setup.open(&one);
    let mods = if cfg!(target_os = "macos") {
        Modifiers::COMMAND
    } else {
        Modifiers::CTRL | Modifiers::SHIFT
    };
    let press = |harness: &mut Harness<'_, App>, mods, key| {
        harness.key_press_modifiers(mods, key);
        harness.run_steps(3);
    };
    // El foco parte en el pedido.
    for title in ["Moneda", "Pagos"] {
        press(&mut harness, mods, Key::T);
        harness.run_steps(3);
        harness.event(eframe::egui::Event::Text(title.into()));
        press(&mut harness, Modifiers::COMMAND, Key::Enter);
        expect_part(&mut harness, &format!("{title}. "));
    }
    let shown = |harness: &Harness<'_, App>| {
        let mut rows = harness.get_all_by_role(Role::Button);
        let on = rows.find(|node| node.accesskit_node().toggled() == Some(Toggled::True));
        on.unwrap().accesskit_node().label().unwrap()
    };
    assert!(shown(&harness).starts_with("Pagos"));
    press(&mut harness, mods, Key::Num1);
    assert!(shown(&harness).starts_with("Moneda"));

    setup.computer.will_pick(&two);
    click(&mut harness, "Abrir otro workspace");
    click(&mut harness, "Abrir otra carpeta");
    expect(&mut harness, "¿En qué trabajamos?");
    press(&mut harness, Modifiers::CTRL, Key::Tab);
    assert!(shown(&harness).starts_with("Moneda"));
    // Lo que se escribe va al agente: el foco volvió a su terminal.
    setup.order("uno", "termina");
    expect_part(
        &mut harness,
        "Claude Code, sin actividad, todo el workspace",
    );
    press(&mut harness, mods, Key::W);
    assert!(shown(&harness).starts_with("Pagos"));
}

#[test]
fn all_the_agents_are_together_and_each_can_be_handled_from_its_row() {
    let setup = Setup::new();
    let first = setup.workspace("uno", &["api"]);
    let second = setup.workspace("dos", &["web"]);
    let mut harness = setup.open(&first);
    start(&mut harness, "Moneda", Some("api"));
    setup.order("api", "permiso");
    click(&mut harness, "Abrir otro workspace");
    setup.computer.will_pick(&second);
    click(&mut harness, "Abrir otra carpeta");
    start(&mut harness, "Pagos", Some("web"));
    setup.order("web", "trabaja");

    click(&mut harness, "Todos los agentes, 1 agente te espera");
    click(&mut harness, "Ver todos los agentes");
    for text in ["Te esperan", "Trabajando", "Pide permiso", "uno", "recién"] {
        expect(&mut harness, text);
    }
    assert!(!has(&harness, "Terminaron"));

    click(&mut harness, "Detener, Pagos");
    expect(&mut harness, "Terminaron");
    click(&mut harness, "Retomar, Pagos");
    let arguments = setup.arguments(&mut harness, "web", 2);
    assert!(value_after(&arguments, "--resume").is_some());
    assert!(has(&harness, "Te esperan"), "sigue en la misma vista");

    // Va al agente, aunque sea de otro workspace.
    click(&mut harness, "Ir, Moneda");
    expect(&mut harness, "Claude Code en api, rama main");
}

#[test]
fn two_agents_of_different_workspaces_are_seen_at_once() {
    let setup = Setup::new();
    let first = setup.workspace("uno", &["api"]);
    let second = setup.workspace("dos", &["web"]);
    let mut harness = setup.open(&first);
    start(&mut harness, "Moneda", Some("api"));
    assert!(!has(&harness, "Ver dos a la vez"), "no hay con quién");
    click(&mut harness, "Abrir otro workspace");
    setup.computer.will_pick(&second);
    click(&mut harness, "Abrir otra carpeta");
    start(&mut harness, "Pagos", Some("web"));

    let pair = |harness: &mut Harness<'_, App>| {
        click(harness, "Ver dos a la vez");
        click(harness, "Moneda. uno, api");
        expect(harness, "uno, Claude Code en api");
        expect(harness, "dos, Claude Code en web");
    };
    pair(&mut harness);
    click(&mut harness, "Sacar «Moneda» de la vista");
    expect(&mut harness, "Claude Code en web, rama main");
    // Al sacarlo no se detiene.
    click(&mut harness, "uno");
    expect(&mut harness, &claude_row("Moneda", "Sin actividad, api"));
    click(&mut harness, "dos");

    pair(&mut harness);
    click(&mut harness, "Sacar «Pagos» de la vista");
    expect(&mut harness, "Claude Code en api, rama main");
    click(&mut harness, "dos");
    pair(&mut harness);
    // Ya no caben los dos: queda el de la izquierda, que tiene el teclado.
    harness.set_size([900.0, 700.0].into());
    expect(&mut harness, "Claude Code en web, rama main");
    assert!(!has(&harness, "Ver dos a la vez"));
}

#[test]
fn everything_is_reached_with_the_keyboard() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    start(&mut harness, "Moneda", Some("api"));
    let mods = if cfg!(target_os = "macos") {
        Modifiers::COMMAND
    } else {
        Modifiers::CTRL | Modifiers::SHIFT
    };
    // La terminal se queda con Tab; este atajo sale de ella.
    harness.key_press_modifiers(mods, Key::B);
    harness.run_steps(3);
    let new = harness.get_all_by_label("Nuevo agente").next().unwrap();
    assert!(new.is_focused());
    harness.key_press(Key::Tab);
    harness.run_steps(3);
    assert!(harness.get_by_label("Specs").is_focused());
    harness.key_press(Key::Escape);
    harness.run_steps(3);
    assert!(!harness.get_by_label("Specs").is_focused());
}

/// Lo que recibió Claude Code como respuesta.
fn decision(setup: &Setup, harness: &mut Harness<'_, App>) -> serde_json::Value {
    let path = setup.computer.path("respuesta-api");
    let answered = wait(|| {
        harness.step();
        path.exists()
    });
    assert!(answered, "sin respuesta: {:#?}", on_screen(harness));
    let answer: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    fs::remove_file(path).unwrap();
    answer["hookSpecificOutput"]["decision"].clone()
}

#[test]
fn the_conversation_shows_what_was_done_and_long_outputs_are_cut() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    start(&mut harness, "agrega moneda", Some("api"));
    // Lo que se pidió se ve antes de que Claude Code lo anote.
    expect_part(&mut harness, "> agrega moneda");
    let mut lines = sample(&root);
    let output: Vec<_> = (1..=140).map(|n| format!("linea {n}.")).collect();
    let command = serde_json::json!({"command": "npm test -- --verbose"});
    lines.push(used("5", "Bash", &command, &root.join("api")));
    lines.push(result("5", &output.join("\n"), serde_json::Value::Null));
    talk(&setup, &lines);
    for part in [
        "muéstralo en web",
        "Reviso primero",
        "Leer web/app/pedidos/page.tsx",
        "@Column({ default: 'CLP' })",
        "Ejecutar npm test",
        "sin errores",
        "linea 12.",
        "Faltan 128 líneas",
    ] {
        expect_part(&mut harness, part);
    }
    assert!(
        !on_screen(&harness)
            .iter()
            .any(|text| text.contains("linea 13."))
    );
    click(&mut harness, "Ver todo");
    expect_part(&mut harness, "linea 140.");
    click(&mut harness, "Ver menos");
    expect(&mut harness, "Faltan 128 líneas");
}

#[test]
fn a_permission_is_answered_in_the_conversation() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    start(&mut harness, "hola", Some("api"));
    setup.arguments(&mut harness, "api", 1);
    let edit = asks(
        "Edit",
        &serde_json::json!({"file_path": root.join("web/page.tsx"), "old_string": "a", "new_string": "b"}),
    );

    setup.order("api", &edit);
    expect_part(&mut harness, "¿Edito web/page.tsx?");
    click(&mut harness, "Sí");
    assert_eq!(decision(&setup, &mut harness)["behavior"], "allow");
    harness.run_steps(3);
    assert!(!has(&harness, "Sí"));

    // Con el teclado, y solo por esta sesión aunque Claude Code proponga guardarlo.
    setup.order("api", &edit);
    expect_part(&mut harness, "¿Edito web/page.tsx?");
    harness.key_press(Key::ArrowDown);
    harness.run_steps(2);
    harness.key_press(Key::Enter);
    let answer = decision(&setup, &mut harness);
    assert_eq!(answer["updatedPermissions"][0]["destination"], "session");

    // Lo que se escribe es un «no» con lo que hay que cambiar.
    setup.order("api", &edit);
    expect_part(&mut harness, "¿Edito web/page.tsx?");
    harness.event(eframe::egui::Event::Text("usa otro nombre".into()));
    harness.run_steps(2);
    harness.key_press(Key::Enter);
    let answer = decision(&setup, &mut harness);
    assert_eq!(answer["behavior"], "deny");
    assert_eq!(answer["message"], "usa otro nombre");
}

#[test]
fn several_questions_are_answered_one_by_one() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    start(&mut harness, "hola", Some("api"));
    setup.arguments(&mut harness, "api", 1);
    let option = |name: &str| serde_json::json!({"label": name, "description": "x"});
    let input = serde_json::json!({"questions": [
        {"question": "¿Dónde?", "options": [option("En cada pedido"), option("En la cuenta")]},
        {"question": "¿Cuáles?", "multiSelect": true, "options": [option("CLP"), option("USD"), option("EUR")]},
        {"question": "¿Cuándo?", "options": [option("Hoy"), option("Mañana")]},
    ]});
    setup.order("api", &asks("AskUserQuestion", &input));
    expect(&mut harness, "¿Dónde?");
    // El número de la opción también la elige.
    harness.event(eframe::egui::Event::Text("2".into()));
    expect(&mut harness, "¿Cuáles?");
    click(&mut harness, "EUR");
    click(&mut harness, "CLP");
    click(&mut harness, "Responder");
    expect(&mut harness, "¿Cuándo?");
    harness.event(eframe::egui::Event::Text("el lunes".into()));
    harness.run_steps(2);
    harness.key_press(Key::Enter);
    let answers = &decision(&setup, &mut harness)["updatedInput"]["answers"];
    let expected = serde_json::json!({"¿Dónde?": "En la cuenta", "¿Cuáles?": "CLP, EUR", "¿Cuándo?": "el lunes"});
    assert_eq!(*answers, expected);
}

#[test]
fn what_only_the_terminal_can_answer_takes_the_person_there_and_back() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    start(&mut harness, "hola", Some("api"));
    setup.arguments(&mut harness, "api", 1);
    let trust = "Responde aquí. Claude Code pide confiar en esta carpeta.";
    setup.order("api", "menu Do you trust the files in this folder?");
    expect(&mut harness, trust);
    setup.order("api", "limpia");
    let back = wait(|| {
        harness.step();
        !has(&harness, trust)
    });
    assert!(back);
    expect_part(&mut harness, "· claude");

    // Quien vuelve sin responder se queda en la conversación.
    setup.order("api", "menu Do you trust the files in this folder?");
    expect(&mut harness, trust);
    click(&mut harness, "Volver a la conversación");
    expect_part(&mut harness, "· claude");
    std::thread::sleep(Duration::from_millis(1200));
    harness.run_steps(5);
    assert!(!has(&harness, trust));
}

#[test]
fn a_request_written_in_the_conversation_reaches_claude() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    start(&mut harness, "hola", Some("api"));
    setup.arguments(&mut harness, "api", 1);
    setup.order("api", "escucha");
    harness.event(eframe::egui::Event::Text("sigue con web".into()));
    harness.run_steps(2);
    harness.key_press(Key::Enter);
    let heard = setup.computer.path("oido-api");
    let arrived = wait(|| {
        harness.step();
        heard.exists()
    });
    assert!(arrived);
    assert!(
        fs::read_to_string(heard)
            .unwrap()
            .ends_with("sigue con web")
    );
    expect_part(&mut harness, "> sigue con web");
    // La misma línea sirve para escribirle a la terminal cuando se elige verla.
    click(&mut harness, "Terminal");
    harness.run_steps(3);
    assert!(
        !on_screen(&harness)
            .iter()
            .any(|text| text.contains("· claude"))
    );
    click(&mut harness, "Conversación");
    expect_part(&mut harness, "· claude");
}

const TYPED: &str =
    "Hay algo escrito en la terminal del agente. Envíalo o bórralo antes de enviar esto.";

/// Deja a medio escribir `text` en la terminal del agente de `api`.
fn type_in_the_terminal(setup: &Setup, harness: &mut Harness<'_, App>, text: &str) {
    setup.order("api", &format!("escribe {text}"));
    assert!(wait(|| !setup.computer.path("orden-api").exists()));
    std::thread::sleep(Duration::from_millis(100));
    harness.run_steps(5);
}

fn write_and_send(harness: &mut Harness<'_, App>, text: &str) {
    harness.event(eframe::egui::Event::Text(text.into()));
    harness.run_steps(2);
    harness.key_press(Key::Enter);
    harness.run_steps(3);
}

fn wait_without(harness: &mut Harness<'_, App>, label: &str) {
    let is_gone = wait(|| {
        harness.step();
        !has(harness, label)
    });
    assert!(is_gone, "sigue «{label}»");
}

#[test]
fn a_request_from_the_conversation_does_not_erase_what_is_typed_in_the_terminal() {
    let setup = Setup::new();
    let root = setup.workspace(&"largo-".repeat(8), &["api"]);
    let mut harness = setup.open(&root);
    start(&mut harness, "hola", Some("api"));
    setup.arguments(&mut harness, "api", 1);
    type_in_the_terminal(&setup, &mut harness, "a medias");
    assert!(!has(&harness, TYPED));
    write_and_send(&mut harness, "sigue con web");
    expect(&mut harness, TYPED);
    assert!(!has(&harness, "> sigue con web"));
    // El aviso y el cuadro caben en la ventana más chica.
    harness.set_size([760.0, 460.0].into());
    harness.run_steps(4);
    for part in ["Ver la terminal", "Escribe para seguir"] {
        let right = harness.get_by_label(part).rect().right();
        assert!(right <= 741.0, "«{part}» llega a {right}");
    }

    // Desde el aviso se llega a la terminal, y lo escrito en el cuadro no se pierde.
    click(&mut harness, "Ver la terminal");
    wait_without(&mut harness, TYPED);
    setup.order("api", "limpia");
    click(&mut harness, "Conversación");
    wait_without(&mut harness, TYPED);
    setup.order("api", "escucha");
    harness.key_press(Key::Enter);
    let heard = setup.computer.path("oido-api");
    assert!(wait(|| {
        harness.step();
        heard.exists()
    }));
    let heard = fs::read_to_string(heard).unwrap();
    assert!(heard.ends_with("sigue con web"), "{heard:?}");
}

#[test]
fn the_request_an_agent_opens_with_is_sent_unless_something_else_is_typed() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let spec = root.join("specs/in-progress/pagos/spec.md");
    fs::create_dir_all(spec.parent().unwrap()).unwrap();
    fs::write(
        &spec,
        "# Spec: Pagos\n\n> Status: approved\n\n- **R1** Paga\n",
    )
    .unwrap();
    let mut harness = setup.open(&root);
    click(&mut harness, "Specs. 1 en proceso");
    click(&mut harness, "Pagos");
    click(&mut harness, "Seguir con Claude");
    let arguments = setup.arguments(&mut harness, "ws", 1);
    let prompt = value_after(&arguments, "--prefill").unwrap().to_owned();
    let type_there = |text: &str, harness: &mut Harness<'_, App>| {
        setup.order("ws", &format!("escribe {text}"));
        assert!(wait(|| !setup.computer.path("orden-ws").exists()));
        std::thread::sleep(Duration::from_millis(100));
        harness.run_steps(5);
    };
    type_there(&format!("{prompt} y algo más"), &mut harness);
    harness.key_press(Key::Enter);
    expect(&mut harness, TYPED);
    // Acortarlo también es cambiarlo.
    let half: String = prompt.chars().take(prompt.chars().count() / 2).collect();
    type_there(&half, &mut harness);
    std::thread::sleep(Duration::from_millis(500));
    harness.run_steps(3);
    assert!(has(&harness, TYPED));
    type_there(&prompt, &mut harness);
    wait_without(&mut harness, TYPED);
    harness.key_press(Key::Enter);
    expect_part(&mut harness, &format!("> {prompt}"));
    assert!(!has(&harness, TYPED));
}

#[test]
fn half_a_view_goes_to_the_terminal_and_back() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api", "web"]);
    let mut harness = setup.open(&root);
    start(&mut harness, "Portada", Some("web"));
    start(&mut harness, "Moneda", Some("api"));
    setup.arguments(&mut harness, "api", 1);
    click(&mut harness, "Ver dos a la vez");
    click(&mut harness, "Portada. ws, web");
    type_in_the_terminal(&setup, &mut harness, "a medias");
    let field = |harness: &mut Harness<'_, App>| {
        let mut fields: Vec<_> = harness.get_all_by_role(Role::MultilineTextInput).collect();
        fields.sort_by(|a, b| a.rect().left().total_cmp(&b.rect().left()));
        fields[0].click();
        harness.run_steps(3);
    };
    field(&mut harness);
    write_and_send(&mut harness, "sigue");
    expect(&mut harness, TYPED);
    click(&mut harness, "Ver la terminal");
    expect(&mut harness, "Volver a la conversación");
    // Que quede vacía no la cierra: enviarlo pudo abrir algo ahí.
    setup.order("api", "limpia");
    assert!(wait(|| !setup.computer.path("orden-api").exists()));
    std::thread::sleep(Duration::from_millis(500));
    harness.run_steps(5);
    click(&mut harness, "Volver a la conversación");
    wait_without(&mut harness, "Volver a la conversación");
    wait_without(&mut harness, TYPED);
}

/// Las reglas de estas pruebas: formato, dos archivos como máximo y la rama principal.
const RULES: &str =
    r#"{"types": ["feat", "fix"], "maxFiles": 2, "protectedBranches": {"main": true}}"#;
/// Lo que dice la pantalla de los commits.
const FORMAT: &str = "El mensaje no tiene la forma tipo: descripción. Tipos: feat, fix.";
const UNDOABLE: &str = "Sin subir: se puede deshacer.";
const COVERED: &str = "Tiene otro commit encima: no se puede deshacer desde aquí.";
/// La fila del agente de todo el workspace, mientras lo está mirando.
const AUDITED: &str = "Revisar dependencias";

/// Un workspace cuyos repos tienen remoto y están en la rama `trabajo`, ya abierto con un agente
/// trabajando en todo él.
struct Audited {
    setup: Setup,
    root: PathBuf,
    harness: Harness<'static, App>,
}

fn run_git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new(real_git())
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{args:?}: {errors}");
    String::from_utf8_lossy(&output.stdout)
        .trim_end()
        .to_owned()
}

/// Escribe un archivo y lo suma a un commit con ese mensaje.
fn commit(dir: &Path, file: &str, message: &str) {
    fs::write(dir.join(file), message).unwrap();
    run_git(dir, &["add", "--", file]);
    run_git(dir, &["commit", "-qm", message]);
}

fn head(dir: &Path) -> String {
    run_git(dir, &["rev-parse", "HEAD"])
}

fn audited(rules: Option<&str>, repos: &[&str], before: impl FnOnce(&Setup, &Path)) -> Audited {
    let setup = Setup::new();
    // Las reglas piden Git 2.54: el shell de la persona usa el de las pruebas.
    let git = format!("exec '{}' \"$@\"", real_git().display());
    setup.computer.program("git", &git);
    let root = setup.workspace("ws", repos);
    for repo in repos {
        let (repo, remote) = (
            root.join(repo),
            setup.dir.path().join(format!("{repo}.git")),
        );
        run_git(
            &root,
            &[
                "init",
                "-q",
                "--bare",
                "-b",
                "main",
                remote.to_str().unwrap(),
            ],
        );
        run_git(
            &repo,
            &["remote", "add", "origin", remote.to_str().unwrap()],
        );
        run_git(&repo, &["push", "-q", "origin", "main"]);
        run_git(&repo, &["switch", "-qc", "trabajo"]);
    }
    if let Some(rules) = rules {
        fs::create_dir(root.join(".repodeck")).unwrap();
        fs::write(root.join(".repodeck/rules.json"), rules).unwrap();
    }
    before(&setup, &root);
    // Lo anterior queda en un segundo anterior al del agente: no es suyo.
    std::thread::sleep(Duration::from_millis(1100));
    let mut harness = setup.open(&root);
    start(&mut harness, AUDITED, None);
    setup.arguments(&mut harness, "ws", 1);
    setup.order("ws", "trabaja");
    expect_part(&mut harness, &claude_row(AUDITED, "Trabajando"));
    Audited {
        setup,
        root,
        harness,
    }
}

impl Audited {
    fn finish(&mut self) {
        self.setup.order("ws", "termina");
    }

    /// Termina y abre los commits desde la fila de la barra lateral.
    fn open_commits(&mut self, count: &str) {
        self.finish();
        self.open_row(count);
    }

    fn open_row(&mut self, part: &str) {
        let found = wait(|| {
            self.harness.step();
            self.harness
                .query_all_by_label_contains(part)
                .next()
                .is_some()
        });
        assert!(
            found,
            "falta «{part}» entre {:#?}",
            on_screen(&self.harness)
        );
        self.harness.run_steps(3);
        let row = self.harness.get_all_by_label_contains(part).next().unwrap();
        row.click();
        self.harness.run_steps(3);
        expect(&mut self.harness, "Volver");
    }

    /// Otro turno del agente, con un commit.
    fn work_again(&mut self, dir: &Path, file: &str, message: &str) {
        self.setup.order("ws", "trabaja");
        expect_part(&mut self.harness, &claude_row(AUDITED, "Trabajando"));
        commit(dir, file, message);
        self.finish();
    }

    /// Desde un repo, el clic en la fila del agente lleva a su terminal y no a la lista.
    fn visit_repo_and_click_the_row(&mut self, warning: &str) {
        self.harness.get_by_label_contains("api. trabajo").click();
        self.harness.run_steps(3);
        let row = |harness: &Harness<'_, App>| {
            let row = harness.get_by_label_contains(warning);
            row.accesskit_node().toggled()
        };
        assert_eq!(row(&self.harness), Some(Toggled::False));
        self.harness.get_by_label_contains(warning).click();
        self.harness.run_steps(3);
        assert_eq!(row(&self.harness), Some(Toggled::True));
        assert!(!self.says("Volver"));
    }

    fn count(&self, label: &str) -> usize {
        self.harness.query_all_by_label(label).count()
    }

    fn says(&self, part: &str) -> bool {
        self.harness
            .query_all_by_label_contains(part)
            .next()
            .is_some()
    }

    /// Pulsa el botón de la ventana, que se llama como el de la pantalla.
    fn confirm(&mut self, button: &str) {
        click(&mut self.harness, button);
        expect(&mut self.harness, "Cancelar");
        self.harness
            .get_all_by_label(button)
            .last()
            .unwrap()
            .click();
        self.harness.run_steps(3);
    }
}

#[test]
fn reglas_marca_lo_hecho_aqui_y_no_lo_que_llego() {
    let mut test = audited(Some(RULES), &["api"], |_, root| {
        let api = root.join("api");
        run_git(&api, &["switch", "-qc", "vieja"]);
        commit(&api, "v", "viejo mal");
        run_git(&api, &["switch", "-q", "trabajo"]);
        run_git(&api, &["push", "-qu", "origin", "trabajo"]);
    });
    let (api, other) = (test.root.join("api"), test.setup.dir.path().join("otra"));
    let remote = test.setup.dir.path().join("api.git");
    let url = remote.to_str().unwrap();
    run_git(
        &test.root,
        &["clone", "-q", "-b", "trabajo", url, other.to_str().unwrap()],
    );
    commit(&other, "a", "llegado con pull mal");
    run_git(&other, &["push", "-q"]);
    run_git(&api, &["pull", "-q"]);

    commit(&api, "b", "primero mal");
    fs::write(api.join("b"), "otra").unwrap();
    run_git(
        &api,
        &["commit", "-qam", "queda mal", "--amend", "--no-verify"],
    );
    // Trae otro y vuelve a poner el propio encima: cuenta el nuevo y no el que llegó.
    commit(&other, "c", "llegado con rebase mal");
    run_git(&other, &["push", "-q"]);
    run_git(&api, &["pull", "-q", "--rebase"]);
    run_git(&api, &["cherry-pick", "vieja"]);
    commit(&api, "d", "feat: cumple");

    test.open_commits("2 commits no cumplen");
    expect(&mut test.harness, "2 commits no cumplen las reglas");
    assert_eq!(test.count(FORMAT), 2);
    assert!(
        test.says("queda mal") && test.says("viejo mal"),
        "{:?}",
        on_screen(&test.harness)
    );
    assert!(!test.says("primero mal") && !test.says("llegado") && !test.says("cumple."));
    assert_eq!(test.count(COVERED), 2);
    assert!(!test.says("Deshacer"));

    // Volver lleva al agente, y en «Todos los agentes» se entra con «Ver commits».
    click(&mut test.harness, "Volver");
    click(&mut test.harness, "Todos los agentes");
    expect_part(&mut test.harness, "2 commits no cumplen las reglas");
    click(&mut test.harness, "Ver commits, Revisar dependencias");
    expect(&mut test.harness, "2 commits no cumplen las reglas");
    click(&mut test.harness, "Volver");
    expect(&mut test.harness, "Terminaron");
    assert!(!test.says("Deshacer") && test.says("Ver commits"));
}

#[test]
fn reglas_la_fila_abre_la_lista_una_sola_vez() {
    let mut test = audited(Some(RULES), &["api"], |_, _| {});
    let api = test.root.join("api");
    commit(&api, "a", "primero mal");
    test.open_commits("1 commit no cumple");
    click(&mut test.harness, "Volver");

    // Desde otra vista, el segundo clic va directo al agente.
    test.visit_repo_and_click_the_row("1 commit no cumple");

    test.work_again(&api, "b", "segundo mal");
    test.open_row("2 commits no cumplen");
    click(&mut test.harness, "Volver");
    test.visit_repo_and_click_the_row("2 commits no cumplen");

    // Lo visto con «Ver commits» también cuenta.
    test.work_again(&api, "c", "tercero mal");
    expect_part(&mut test.harness, "3 commits no cumplen");
    click(&mut test.harness, "Todos los agentes");
    click(&mut test.harness, "Ver commits, Revisar dependencias");
    expect(&mut test.harness, "3 commits no cumplen las reglas");
    click(&mut test.harness, "Volver");
    click(&mut test.harness, "Ir, Revisar dependencias");
    test.visit_repo_and_click_the_row("3 commits no cumplen");
}

#[test]
fn reglas_sin_nada_que_decir_la_fila_se_ve_como_siempre() {
    for (rules, message) in [(None, "sin forma"), (Some(RULES), "feat: cumple")] {
        let mut test = audited(rules, &["api"], |_, _| {});
        commit(&test.root.join("api"), "a", message);
        test.finish();
        expect(
            &mut test.harness,
            &claude_row(AUDITED, "Sin actividad, todo el workspace"),
        );
        // Da tiempo a que llegue lo que se revisa en otro hilo.
        std::thread::sleep(Duration::from_millis(700));
        test.harness.run_steps(5);
        expect(
            &mut test.harness,
            &claude_row(AUDITED, "Sin actividad, todo el workspace"),
        );
    }
}

#[test]
fn reglas_dice_lo_subido_lo_cubierto_la_rama_y_lo_que_no_pudo_leer() {
    let mut test = audited(Some(RULES), &["api", "web", "infra"], |_, _| {});
    let (api, web) = (test.root.join("api"), test.root.join("web"));
    commit(&api, "a", "subido mal");
    run_git(&api, &["push", "-q", "origin", "trabajo"]);
    commit(&web, "a", "tapado mal");
    commit(&web, "b", "feat: cumple");
    // En la principal consta dónde se hizo; el que se rehace con un rebase, no.
    run_git(&api, &["switch", "-q", "main"]);
    commit(&api, "c", "fix: directo");
    fs::write(test.root.join("infra/.git/HEAD"), "roto").unwrap();

    test.finish();
    expect_part(&mut test.harness, "3 commits no cumplen");
    test.open_row("3 commits no cumplen");
    expect(
        &mut test.harness,
        "Ya se subió: no se puede deshacer desde aquí.",
    );
    expect(
        &mut test.harness,
        "Se hizo en la rama main, que está protegida.",
    );
    assert!(
        test.says("No se pudo revisar infra: "),
        "{:?}",
        on_screen(&test.harness)
    );
    assert_eq!(test.count(COVERED), 1);
    // El de la principal es el último de su rama.
    assert_eq!(test.count(UNDOABLE), 1);
    assert_eq!(test.count("Deshacer 1 commit"), 1);
}

#[test]
fn reglas_sigue_en_worktrees_y_submodulos() {
    let mut test = audited(Some(RULES), &["api"], |setup, root| {
        let library = setup.dir.path().join("lib");
        comun::origin(&library);
        let api = root.join("api");
        let url = library.to_str().unwrap();
        run_git(
            &api,
            &[
                "-c",
                "protocol.file.allow=always",
                "submodule",
                "add",
                "-q",
                url,
                "lib",
            ],
        );
        run_git(&api, &["commit", "-qm", "feat: suma la librería"]);
        run_git(&api.join("lib"), &["switch", "-qc", "propia"]);
    });
    let api = test.root.join("api");
    let tree = test.setup.dir.path().join("arbol");
    run_git(
        &api,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "aparte",
            tree.to_str().unwrap(),
        ],
    );
    commit(&tree, "a", "en el worktree mal");
    commit(&api.join("lib"), "b", "en el submodulo mal");

    test.open_commits("2 commits no cumplen");
    expect(&mut test.harness, "api · aparte");
    expect(&mut test.harness, "api/lib · propia");
    assert_eq!(test.count(UNDOABLE), 2);
    let (base_tree, base_lib) = (
        head(&api),
        run_git(&api.join("lib"), &["rev-parse", "HEAD~1"]),
    );
    test.confirm("Deshacer 2 commits");
    expect(&mut test.harness, "Todos los commits cumplen las reglas");
    assert_eq!(head(&tree), base_tree);
    assert_eq!(head(&api.join("lib")), base_lib);
    assert_eq!(run_git(&tree, &["diff", "--cached", "--name-only"]), "a");
    assert_eq!(
        run_git(&api.join("lib"), &["diff", "--cached", "--name-only"]),
        "b"
    );
}

#[test]
fn reglas_dos_agentes_a_la_vez_lo_dicen_y_no_dejan_deshacer() {
    let mut test = audited(Some(RULES), &["api"], |_, _| {});
    let api = test.root.join("api");
    start(&mut test.harness, "Pruebas de pago", Some("api"));
    test.setup.arguments(&mut test.harness, "api", 1);
    test.setup.order("api", "trabaja");
    expect_part(
        &mut test.harness,
        &claude_row("Pruebas de pago", "Trabajando"),
    );
    commit(&api, "a", "de cualquiera");
    let tip = head(&api);

    test.open_commits("1 commit no cumple");
    let note = "«Pruebas de pago» trabajó a la vez en api: puede ser de cualquiera de los dos.";
    expect(&mut test.harness, note);
    test.confirm("Deshacer 1 commit");
    expect(
        &mut test.harness,
        "No se deshizo nada en api: hay un agente trabajando ahí.",
    );
    assert_eq!(head(&api), tip);

    // Cerrado el otro, sigue constando que trabajó a la vez, y ya se puede.
    test.setup.order("api", "termina");
    click(&mut test.harness, "Volver");
    click(&mut test.harness, "Todos los agentes");
    click(&mut test.harness, "Cerrar, Pruebas de pago");
    click(&mut test.harness, "Ver commits, Revisar dependencias");
    expect(&mut test.harness, note);
    test.confirm("Deshacer 1 commit");
    expect(&mut test.harness, "Todos los commits cumplen las reglas");
    assert_eq!(run_git(&api, &["diff", "--cached", "--name-only"]), "a");
}

#[test]
fn deshacer_commits_conserva_los_cambios_en_cada_repo() {
    let mut test = audited(Some(RULES), &["api", "web"], |_, _| {});
    let (api, web) = (test.root.join("api"), test.root.join("web"));
    let (api_base, web_base) = (head(&api), head(&web));
    commit(&api, "uno", "uno mal");
    commit(&api, "dos", "dos mal");
    commit(&web, "tres", "tres mal");
    fs::write(api.join("preparado"), "preparado").unwrap();
    run_git(&api, &["add", "preparado"]);
    fs::write(api.join("uno"), "sin preparar").unwrap();
    fs::write(api.join("nuevo"), "sin seguir").unwrap();
    let files = contents(&api);
    let tip = head(&api);

    test.open_commits("3 commits no cumplen");
    assert_eq!(test.count(UNDOABLE), 3);
    click(&mut test.harness, "Deshacer 3 commits");
    expect(&mut test.harness, "¿Deshacer 3 commits?");
    test.harness.run_steps(3);
    let cancel = test.harness.get_by_label("Cancelar");
    assert!(cancel.accesskit_node().is_focused());
    // Con el teclado: «Cancelar» no toca nada.
    test.harness.key_press(Key::Enter);
    test.harness.run_steps(3);
    assert!(!test.says("¿Deshacer"));
    assert_eq!(head(&api), tip);

    test.confirm("Deshacer 3 commits");
    expect(&mut test.harness, "Todos los commits cumplen las reglas");
    assert_eq!((head(&api), head(&web)), (api_base, web_base));
    let staged = run_git(&api, &["diff", "--cached", "--name-only"]);
    assert_eq!(staged, "dos\npreparado\nuno");
    assert_eq!(run_git(&api, &["diff", "--name-only"]), "uno");
    assert_eq!(run_git(&api, &["show", ":uno"]), "uno mal");
    assert_eq!(run_git(&web, &["diff", "--cached", "--name-only"]), "tres");
    let after = contents(&api);
    for name in ["uno", "dos", "preparado", "nuevo"] {
        assert_eq!(after[&api.join(name)], files[&api.join(name)], "{name}");
    }
    // La fila y el estado del repo quedan al día.
    click(&mut test.harness, "Volver");
    expect(
        &mut test.harness,
        &claude_row(AUDITED, "Sin actividad, todo el workspace"),
    );
    expect_part(&mut test.harness, "web. trabajo, 1 cambio");
}

#[test]
fn deshacer_commits_no_toca_una_rama_que_cambio_y_dice_cual() {
    let mut test = audited(Some(RULES), &["api", "web", "infra"], |_, _| {});
    let [api, web, infra] = ["api", "web", "infra"].map(|repo| test.root.join(repo));
    let web_base = head(&web);
    commit(&api, "a", "api mal");
    commit(&web, "a", "web mal");
    commit(&infra, "a", "infra mal");

    test.open_commits("3 commits no cumplen");
    click(&mut test.harness, "Deshacer 3 commits");
    expect(&mut test.harness, "Cancelar");
    // Entre la pregunta y la respuesta, `api` avanza e `infra` queda a medias.
    commit(&api, "b", "feat: entre medio");
    fs::write(infra.join(".git/CHERRY_PICK_HEAD"), head(&infra)).unwrap();
    let (api_tip, infra_tip) = (head(&api), head(&infra));
    let button = test.harness.get_all_by_label("Deshacer 3 commits").last();
    button.unwrap().click();

    expect(
        &mut test.harness,
        "No se deshizo nada en api: la rama cambió desde que se mostró.",
    );
    expect(
        &mut test.harness,
        "No se deshizo nada en infra: hay un merge, rebase, cherry-pick o revert sin terminar.",
    );
    assert_eq!((head(&api), head(&infra)), (api_tip, infra_tip));
    assert_eq!(head(&web), web_base);
    assert_eq!(run_git(&web, &["diff", "--cached", "--name-only"]), "a");
}

#[test]
fn deshacer_commits_no_se_ofrece_para_el_primero_un_merge_ni_dos_ramas() {
    let mut test = audited(
        Some(r#"{"types": ["feat"], "signature": "remove"}"#),
        &["api", "web", "infra"],
        |_, root| {
            fs::remove_dir_all(root.join("web/.git")).unwrap();
            run_git(&root.join("web"), &["init", "-q", "-b", "main"]);
        },
    );
    let [api, web, infra] = ["api", "web", "infra"].map(|repo| test.root.join(repo));
    commit(&web, "a", "el primero mal");
    run_git(&api, &["switch", "-qc", "lado", "main"]);
    commit(&api, "l", "feat: lado");
    run_git(&api, &["switch", "-q", "trabajo"]);
    commit(&api, "t", "feat: trabajo");
    let signed = "Merge lado\n\nCo-Authored-By: Claude <noreply@anthropic.com>";
    run_git(&api, &["merge", "-q", "--no-ff", "lado", "-m", signed]);
    commit(&infra, "a", "en dos ramas mal");
    run_git(&infra, &["branch", "copia"]);

    test.open_commits("3 commits no cumplen");
    expect(&mut test.harness, "Lleva la firma de un agente.");
    expect(
        &mut test.harness,
        "Une dos ramas: no se puede deshacer desde aquí.",
    );
    expect(
        &mut test.harness,
        "Es el primer commit del repo: no se puede deshacer desde aquí.",
    );
    expect(
        &mut test.harness,
        "Está en más de una rama: no se puede deshacer desde aquí.",
    );
    assert!(!test.says("Deshacer"));
}

/// Los que no son Claude Code, con el nombre de su programa y lo que escriben al no tener una
/// conversación.
fn others() -> [(Provider, &'static str, String); 2] {
    // El de Codex suma el identificador a lo que escribe.
    let codex = "No saved session found with ID".to_owned();
    let agy = format!("warning: conversation \"{SAVED_ID}\" not found");
    [
        (Provider::Codex, "codex", codex),
        (Provider::Antigravity, "agy", agy),
    ]
}

/// La orden para el programa de mentira que trabaja en `api`.
fn tell(setup: &Setup, program: &str, order: &str) {
    match program {
        "agy" => setup.order("agy-api", order),
        _ => setup.order("api", order),
    }
}

#[test]
fn nombra_al_agente_en_la_fila_y_la_cabecera_y_pide_en_su_terminal() {
    for (provider, program, _) in others() {
        let name = provider.name();
        let setup = Setup::new();
        install(&setup);
        let root = setup.workspace("ws", &["api"]);
        fs::write(setup.computer.path("desconfia"), "").unwrap();
        let mut harness = setup.open_with(&saved(&root, provider, "es"), &root);
        click(&mut harness, "Retomar");
        let trust = format!("Responde aquí. {name} pide confiar en esta carpeta.");
        expect(&mut harness, &trust);
        // El nombre de la conversación puede llegar recién después.
        expect_part(&mut harness, &format!(". {name}, pide permiso, api"));
        expect(&mut harness, &format!("{name} en api, rama main"));
        // Responde la persona, en su terminal.
        assert!(!has(&harness, "Volver a la conversación"));
        harness.key_press(Key::Enter);
        let title = "Moneda en los pedidos";
        expect(
            &mut harness,
            &format!("{title}. {name}, sin actividad, api"),
        );
        assert!(!has(&harness, &trust));

        tell(&setup, program, "permiso");
        let permission = format!("Responde aquí. {name} pide permiso en su terminal.");
        expect(&mut harness, &permission);
        tell(&setup, program, "trabaja");
        expect(&mut harness, &format!("{title}. {name}, trabajando, api"));
        assert!(!has(&harness, &permission));

        // Junto a uno de Claude Code, solo este muestra su conversación. Se recomienda el último
        // que se usó, así que hay que elegirlo.
        click(&mut harness, "Nuevo agente");
        click(&mut harness, "Claude Code, Listo");
        click(&mut harness, "Empezar");
        setup.arguments(&mut harness, "ws", 1);
        expect(&mut harness, "Conversación");
        click(&mut harness, "Ver dos a la vez");
        click(&mut harness, &format!("{title}. ws, api"));
        expect(&mut harness, &format!("ws, {name} en api"));
        expect(&mut harness, "ws, Claude Code en todo el workspace");
        assert!(!has(&harness, "Conversación"));
        tell(&setup, program, "permiso");
        expect(&mut harness, &permission);
    }
}

#[test]
fn nombra_al_agente_de_cada_conversacion_y_retoma_ese() {
    for (provider, program, _) in others() {
        let name = provider.name();
        let setup = Setup::new();
        install(&setup);
        let root = setup.workspace("ws", &["api"]);
        let mut harness = setup.open_with(&saved(&root, provider, "es"), &root);
        expect(&mut harness, name);

        click(&mut harness, "api. main, limpio");
        click(&mut harness, "Conversaciones anteriores");
        expect_part(&mut harness, &format!("{name}, "));
        expect_part(&mut harness, "cada agente vuelve con todo lo conversado");
        click(&mut harness, "Retomar, Moneda");
        expect(&mut harness, &format!("{name} en api, rama main"));
        let said = opened(&mut harness, &setup, program, "api");
        assert!(said.iter().any(|argument| argument == SAVED_ID), "{said:?}");
    }
}

#[test]
fn nombra_al_agente_que_perdio_la_conversacion_y_abre_otra_con_el() {
    for (provider, program, lost) in others() {
        let name = provider.name();
        let setup = Setup::new();
        install(&setup);
        let root = setup.workspace("ws", &["api"]);
        let flag = setup.computer.path("falla");
        fs::write(&flag, lost).unwrap();
        let mut harness = setup.open_with(&saved(&root, provider, "es"), &root);
        click(&mut harness, "Retomar");
        expect(
            &mut harness,
            &format!(
                "{name} ya no tiene esta conversación. Puedes empezar una nueva con {name} en el mismo repo."
            ),
        );
        assert!(!has(&harness, "Retomar"));
        fs::remove_file(&flag).unwrap();
        click(&mut harness, "Empezar una nueva");
        expect(&mut harness, &format!("{name} en api, rama main"));
        expect_part(&mut harness, &format!(". {name}, sin actividad, api"));
        // Es el mismo agente, sin la conversación de antes.
        let said = opened(&mut harness, &setup, program, "api");
        assert!(
            !said.iter().any(|argument| argument == SAVED_ID),
            "{said:?}"
        );
    }
}
