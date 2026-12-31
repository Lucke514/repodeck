//! La app con un sistema de mentira que anota lo que le piden.

use std::fs;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use eframe::egui::{Key, RawInput, ViewportCommand, ViewportId, accesskit::Role};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use repodeck::app::App;
use repodeck::core::checks::{self, Check, Checks};
use repodeck::services::accepted_checks::AcceptedChecks;
use repodeck::services::notices::{Click, Notice};

use crate::comun::taller::Setup;
use crate::comun::{Saved, click, expect, has, on_screen, start_agent, wait};
use crate::{button, is_open, mods, two_waiting};

/// La app pasa a segundo plano, o vuelve.
fn focus(harness: &mut Harness<'_, App>, focused: bool) {
    harness.input_mut().focused = focused;
    harness.run_steps(2);
}

/// Un agente que no hace nada, con la app en segundo plano.
fn away(setup: &Setup) -> Harness<'static, App> {
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    start_agent(&mut harness, "Moneda", Some("api"));
    expect(&mut harness, "Moneda. Claude Code, sin actividad, api");
    focus(&mut harness, false);
    harness
}

fn said(notices: &[Notice]) -> Vec<(&str, &str)> {
    notices
        .iter()
        .map(|notice| (notice.title.as_str(), notice.body.as_str()))
        .collect()
}

/// Espera hasta que haya a la vista avisos con estos cuerpos.
fn up(harness: &mut Harness<'_, App>, setup: &Setup, bodies: &[&str]) {
    let found = wait(|| {
        harness.step();
        let up = setup.computer.notices.up();
        up.iter()
            .map(|notice| notice.body.as_str())
            .eq(bodies.iter().copied())
    });
    assert!(found, "{:?}", setup.computer.notices.up());
}

fn commands(harness: &Harness<'_, App>) -> Vec<ViewportCommand> {
    harness.output().viewport_output[&ViewportId::ROOT]
        .commands
        .clone()
}

#[test]
fn a_waiting_agent_is_said_with_its_title_repo_and_workspace() {
    let setup = Setup::new();
    let mut harness = away(&setup);
    setup.order("api", "permiso");
    up(&mut harness, &setup, &["Pide permiso, api en ws"]);
    assert_eq!(
        said(&setup.computer.notices.shown()),
        [("Moneda", "Pide permiso, api en ws")]
    );
    setup.order("api", "pregunta");
    up(&mut harness, &setup, &["Te hizo una pregunta, api en ws"]);
    setup.order("api", "trabaja");
    up(&mut harness, &setup, &[]);
}

#[test]
fn finishing_and_being_cut_say_nothing_of_what_the_agent_wrote() {
    let setup = Setup::new();
    let mut harness = away(&setup);
    setup.order("api", "trabaja");
    setup.order("api", "dice secreto");
    setup.order("api", "termina");
    up(&mut harness, &setup, &["Terminó, api en ws"]);
    setup.order("api", "falla se rompió el secreto");
    up(&mut harness, &setup, &["Se cortó, api en ws"]);
}

#[test]
fn an_agent_of_the_whole_workspace_is_said_so() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    start_agent(&mut harness, "Moneda", None);
    focus(&mut harness, false);
    setup.order("ws", "termina");
    up(&mut harness, &setup, &["Terminó, en todo ws"]);
}

#[test]
fn in_the_foreground_nothing_arrives() {
    let setup = Setup::new();
    let mut harness = away(&setup);
    focus(&mut harness, true);
    setup.order("api", "permiso");
    expect(&mut harness, &button(1));
    // Más de lo que se espera antes de avisar.
    thread::sleep(Duration::from_millis(2500));
    harness.run_steps(4);
    setup.order("api", "termina");
    expect(&mut harness, "Todos los agentes");
    harness.run_steps(4);
    assert!(setup.computer.notices.shown().is_empty());
}

#[test]
fn one_notice_says_how_the_checks_went() {
    for (command, body) in [
        ("true", "Terminó, verificado, api en ws"),
        ("false", "Falla Pruebas, api en ws"),
    ] {
        let setup = Setup::new();
        let root = setup.workspace("ws", &["api"]);
        let list = vec![Check {
            name: "Pruebas".into(),
            command: command.into(),
        }];
        let declared = Checks {
            repos: [("api".to_owned(), list.clone())].into(),
        };
        let path = root.join(checks::PATH);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, checks::edited(None, &declared).unwrap()).unwrap();
        let accepted = AcceptedChecks::new(setup.computer.path("datos"));
        accepted.accept(&root, "api", &list).unwrap();
        let mut harness = setup.open(&root);
        start_agent(&mut harness, "Moneda", Some("api"));
        expect(&mut harness, "Moneda. Claude Code, sin actividad, api");
        focus(&mut harness, false);
        setup.order("api", "trabaja");
        expect(&mut harness, "Moneda. Claude Code, trabajando, api");
        let looked = wait(|| {
            harness.step();
            let checks = harness.state_mut().verification(&root).unwrap();
            !checks.is_looking()
        });
        assert!(looked);
        fs::write(root.join("api/nuevo"), "1\n").unwrap();
        setup.order("api", "termina");
        up(&mut harness, &setup, &[body]);
        harness.run_steps(4);
        assert_eq!(setup.computer.notices.shown().len(), 1);
    }
}

#[test]
fn what_the_person_stops_or_closes_leaves_no_notice() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api", "web"]);
    let mut harness = setup.open(&root);
    start_agent(&mut harness, "Moneda", Some("api"));
    start_agent(&mut harness, "Pagos", Some("web"));
    expect(&mut harness, "Pagos. Claude Code, sin actividad, web");
    focus(&mut harness, false);
    setup.order("api", "permiso");
    up(&mut harness, &setup, &["Pide permiso, api en ws"]);
    setup.order("web", "trabaja");
    expect(&mut harness, "Pagos. Claude Code, trabajando, web");
    // Va a la lista de todos, donde no los está viendo. Todo sin volver al primer plano.
    click(&mut harness, &button(1));
    click(&mut harness, "Ver todos los agentes");
    assert_eq!(setup.computer.notices.up().len(), 1);
    click(&mut harness, "Detener, Moneda");
    up(&mut harness, &setup, &[]);
    click(&mut harness, "Ir, Pagos");
    expect(&mut harness, "Pagos. Claude Code, trabajando, web");
    harness.key_press_modifiers(mods(), Key::W);
    harness.run_steps(4);
    click(&mut harness, "Detener y cerrar");
    harness.run_steps(6);
    assert!(!has(&harness, "Pagos. Claude Code, trabajando, web"));
    assert_eq!(setup.computer.notices.shown().len(), 1);
}

/// Cambia el modelo del agente que está a la vista; se aplica cuando termine.
fn change_model(harness: &mut Harness<'_, App>) {
    click(harness, "Modelo de siempre");
    click(harness, "Sonnet. Tareas más livianas y acotadas");
    click(harness, "Aplicar");
    expect(harness, "El cambio se aplica cuando Claude termine.");
}

#[test]
fn one_cut_with_a_change_of_settings_pending_is_said_to_be_cut() {
    let setup = Setup::new();
    let mut harness = away(&setup);
    setup.order("api", "trabaja");
    expect(&mut harness, "Moneda. Claude Code, trabajando, api");
    change_model(&mut harness);
    setup.order("api", "falla se rompió");
    setup.arguments(&mut harness, "api", 2);
    // Un corte se dice recién cuando se sabe que no fue por el límite.
    thread::sleep(Duration::from_millis(1100));
    harness.run_steps(6);
    let shown = setup.computer.notices.shown();
    assert_eq!(said(&shown), [("Moneda", "Se cortó, api en ws")]);
}

#[test]
fn an_agent_at_its_limit_is_said_once_and_not_as_cut() {
    let setup = Setup::new();
    let mut harness = away(&setup);
    setup.order("api", "trabaja");
    expect(&mut harness, "Moneda. Claude Code, trabajando, api");
    // Claude Code avisa el motivo después de quedar cortado.
    setup.order("api", "falla c2luIGN1cG8=");
    expect(&mut harness, "Moneda. Claude Code, se cortó, api");
    let event = serde_json::json!({"hook_event_name": "StopFailure", "error": "rate_limit"});
    setup.order("api", &format!("avisa {event}"));
    up(
        &mut harness,
        &setup,
        &["Claude Code llegó a su límite, en api"],
    );
    thread::sleep(Duration::from_millis(1100));
    harness.run_steps(6);
    assert_eq!(
        said(&setup.computer.notices.shown()),
        [("Moneda", "Claude Code llegó a su límite, en api")]
    );
}

#[test]
fn restarting_a_working_agent_says_nothing() {
    let setup = Setup::new();
    let mut harness = away(&setup);
    setup.order("api", "trabaja");
    expect(&mut harness, "Moneda. Claude Code, trabajando, api");
    click(&mut harness, "Reiniciar");
    harness
        .get_all_by_label("Reiniciar")
        .last()
        .unwrap()
        .click();
    setup.arguments(&mut harness, "api", 2);
    expect(&mut harness, "Moneda. Claude Code, sin actividad, api");
    thread::sleep(Duration::from_millis(2500));
    harness.run_steps(6);
    assert!(
        setup.computer.notices.shown().is_empty(),
        "{:?}",
        setup.computer.notices.shown()
    );
}

#[test]
fn a_mute_agent_is_never_announced() {
    let setup = Setup::new();
    fs::write(setup.computer.path("mudo"), "").unwrap();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    start_agent(&mut harness, "Moneda", Some("api"));
    setup.arguments(&mut harness, "api", 1);
    focus(&mut harness, false);
    setup.order("api", "sale 3");
    expect(&mut harness, "Moneda. Claude Code, se cortó, api");
    harness.run_steps(4);
    assert!(setup.computer.notices.shown().is_empty());
}

#[test]
fn pressing_a_notice_brings_the_app_and_that_agent() {
    let setup = Setup::new();
    let mut harness = two_waiting(&setup);
    expect(&mut harness, "Claude Code en web, rama main");
    focus(&mut harness, false);
    // El de «uno», con «dos» a la vista y la paleta abierta.
    harness.key_press_modifiers(mods(), Key::K);
    harness.run_steps(3);
    assert!(has(&harness, "Esc Cerrar"), "{:#?}", on_screen(&harness));
    setup.computer.notices.click(Click::Agent(0));
    harness.step();
    let sent = commands(&harness);
    assert!(sent.contains(&ViewportCommand::Focus), "{sent:?}");
    assert!(
        sent.contains(&ViewportCommand::Minimized(false)),
        "{sent:?}"
    );
    expect(&mut harness, "Claude Code en api, rama main");
    assert!(!has(&harness, "Esc Cerrar"), "{:#?}", on_screen(&harness));
    assert!(!is_open(&harness));
}

#[test]
fn pressing_the_notice_of_a_closed_agent_only_brings_the_app() {
    let setup = Setup::new();
    let mut harness = two_waiting(&setup);
    for click in [Click::Agent(99), Click::Gone] {
        setup.computer.notices.click(click);
        harness.step();
        assert!(commands(&harness).contains(&ViewportCommand::Focus));
        harness.run_steps(3);
        assert!(has(&harness, "Claude Code en web, rama main"));
    }
}

#[test]
fn seeing_the_agent_withdraws_its_notice() {
    let setup = Setup::new();
    let mut harness = away(&setup);
    setup.order("api", "permiso");
    up(&mut harness, &setup, &["Pide permiso, api en ws"]);
    focus(&mut harness, true);
    up(&mut harness, &setup, &[]);
}

/// Minimizada o tapada, `eframe` corre solo `logic`: lo de la pantalla queda como estaba, con el
/// teclado incluido.
#[test]
fn it_announces_even_when_the_window_is_not_drawn() {
    let setup = Setup::new();
    let mut harness = away(&setup);
    focus(&mut harness, true);
    let ctx = harness.ctx.clone();
    let hidden = RawInput {
        focused: false,
        ..RawInput::default()
    };
    let mut frame = eframe::Frame::_new_kittest();
    // Sin nada que la mueva, la app se pide volver a mirar.
    let again = Arc::new(Mutex::new(Vec::new()));
    let (asked, here) = (again.clone(), thread::current().id());
    ctx.set_request_repaint_callback(move |request| {
        if thread::current().id() == here {
            asked.lock().unwrap().push(request.delay);
        }
    });
    setup.order("api", "permiso");
    let told = wait(|| {
        let _ = ctx.run_logic(&hidden, |ctx| {
            eframe::App::logic(harness.state_mut(), ctx, &mut frame);
        });
        !setup.computer.notices.shown().is_empty()
    });
    assert!(told);
    let soon = |delay: &Duration| !delay.is_zero() && *delay <= Duration::from_secs(1);
    assert!(again.lock().unwrap().iter().any(soon), "{again:?}");
}

#[test]
fn the_permission_is_asked_with_the_first_agent_and_not_on_opening() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    harness.run_steps(6);
    assert_eq!(setup.computer.notices.asked(), 0);
    start_agent(&mut harness, "Moneda", Some("api"));
    start_agent(&mut harness, "Pagos", Some("api"));
    harness.run_steps(4);
    assert_eq!(setup.computer.notices.asked(), 1);
}

#[test]
fn with_the_notices_off_the_tray_and_the_counters_stay() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut saved = Saved::with_language("es");
    for key in ["notices_waiting", "notices_ended"] {
        eframe::set_value(&mut saved, key, &false);
    }
    let mut harness = setup.open_with(&saved, &root);
    start_agent(&mut harness, "Moneda", Some("api"));
    focus(&mut harness, false);
    setup.order("api", "permiso");
    expect(&mut harness, &button(1));
    // Más de lo que se espera antes de avisar.
    thread::sleep(Duration::from_millis(2500));
    harness.run_steps(4);
    assert!(setup.computer.notices.shown().is_empty());
    assert_eq!(setup.computer.notices.asked(), 0);
    focus(&mut harness, true);
    click(&mut harness, &button(1));
    expect(&mut harness, "Ver todos los agentes");
    assert!(has(&harness, "Ir, Moneda"), "{:#?}", on_screen(&harness));
}

#[test]
fn under_a_window_the_agent_is_not_seen() {
    let setup = Setup::new();
    let mut harness = away(&setup);
    setup.order("api", "permiso");
    up(&mut harness, &setup, &["Pide permiso, api en ws"]);
    click(&mut harness, "Nuevo agente");
    expect(&mut harness, "¿Qué quieres que haga?");
    focus(&mut harness, true);
    harness.run_steps(4);
    assert_eq!(setup.computer.notices.up().len(), 1);
    click(&mut harness, "Cancelar");
    up(&mut harness, &setup, &[]);
}

/// Como si se pulsara el aviso, y lo que la app hace con eso.
fn press_notice(harness: &mut Harness<'_, App>, setup: &Setup, agent: u64) {
    setup.computer.notices.click(Click::Agent(agent));
    harness.step();
    assert!(commands(harness).contains(&ViewportCommand::Focus));
    harness.run_steps(4);
}

#[test]
fn a_notice_waits_for_the_window_on_top_to_close() {
    let setup = Setup::new();
    let mut harness = two_waiting(&setup);
    click(&mut harness, "Nuevo agente");
    expect(&mut harness, "¿Qué quieres que haga?");
    harness.run_steps(3);
    harness
        .get_all_by_role(Role::MultilineTextInput)
        .last()
        .unwrap()
        .type_text("algo a medias");
    harness.run_steps(2);
    press_notice(&mut harness, &setup, 0);
    // Ni se cambia lo de abajo ni se pierde lo escrito.
    assert!(
        has(&harness, "Claude Code en web, rama main"),
        "{:#?}",
        on_screen(&harness)
    );
    let mut fields = harness.get_all_by_role(Role::MultilineTextInput);
    let field = fields.next_back().unwrap();
    assert_eq!(field.value().as_deref(), Some("algo a medias"));
    drop(fields);
    click(&mut harness, "Cancelar");
    expect(&mut harness, "Claude Code en api, rama main");
}

#[test]
fn the_last_notice_pressed_is_the_one_that_counts() {
    let setup = Setup::new();
    let mut harness = two_waiting(&setup);
    // El último, del que ya está a la vista o de uno cerrado, deja lo que se ve.
    for last in [1, 99] {
        click(&mut harness, "Nuevo agente");
        expect(&mut harness, "¿Qué quieres que haga?");
        press_notice(&mut harness, &setup, 0);
        press_notice(&mut harness, &setup, last);
        click(&mut harness, "Cancelar");
        harness.run_steps(4);
        assert!(
            has(&harness, "Claude Code en web, rama main"),
            "{:#?}",
            on_screen(&harness)
        );
    }
}

#[test]
fn a_window_that_takes_the_person_elsewhere_drops_the_notice() {
    let setup = Setup::new();
    let mut harness = two_waiting(&setup);
    click(&mut harness, "Nuevo agente");
    expect(&mut harness, "¿Qué quieres que haga?");
    press_notice(&mut harness, &setup, 0);
    harness.get_all_by_label("Empezar").last().unwrap().click();
    harness.run_steps(8);
    assert!(has(&harness, "Todos los agentes, 2 agentes te esperan"));
    assert!(
        !has(&harness, "Claude Code en api, rama main"),
        "{:#?}",
        on_screen(&harness)
    );
    assert!(!has(&harness, "¿Qué quieres que haga?"));
}

#[test]
fn closing_the_app_withdraws_its_notices() {
    let setup = Setup::new();
    let mut harness = away(&setup);
    setup.order("api", "permiso");
    up(&mut harness, &setup, &["Pide permiso, api en ws"]);
    eframe::App::on_exit(harness.state_mut());
    assert!(setup.computer.notices.up().is_empty());
}

#[test]
fn a_question_about_unsaved_changes_drops_the_notice() {
    let setup = Setup::new();
    let mut harness = two_waiting(&setup);
    click(&mut harness, "Configurar");
    click(&mut harness, "Instrucciones");
    let found = wait(|| {
        harness.step();
        let mut fields = harness.query_all_by_role(Role::MultilineTextInput);
        fields.next().is_some()
    });
    assert!(found, "{:#?}", on_screen(&harness));
    let mut fields = harness.query_all_by_role(Role::MultilineTextInput);
    fields.next().unwrap().focus();
    drop(fields);
    harness.run_steps(3);
    harness.event(eframe::egui::Event::Text("Algo nuevo".into()));
    expect(&mut harness, "Instrucciones •");

    // Lo confirmado en la ventana tiene que preguntar antes: la persona se queda a responder.
    harness.key_press_modifiers(mods(), Key::T);
    expect(&mut harness, "¿Qué quieres que haga?");
    press_notice(&mut harness, &setup, 0);
    harness.get_all_by_label("Empezar").last().unwrap().click();
    harness.run_steps(8);
    assert!(
        has(&harness, "Cerrar sin guardar"),
        "{:#?}",
        on_screen(&harness)
    );
    assert!(
        !has(&harness, "Claude Code en api, rama main"),
        "{:#?}",
        on_screen(&harness)
    );
}
