//! Actualizar un agente desde Ajustes, con un actualizador de mentira.

mod comun;

use std::fs;
use std::process::Command;
use std::sync::{PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

use comun::github::Computer;
use comun::inicio::is_focused;
use comun::taller::Setup;
use comun::{Saved, app_with, click, expect, has, on_screen, start_agent, wait};
use eframe::egui::{
    self, Key, Modifiers, OutputCommand, PointerButton, ViewportCommand, ViewportEvent, ViewportId,
    accesskit::Role, pos2,
};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use repodeck::app::App;
use repodeck::core::profile::Profile;

/// El idioma es uno para todo el programa: las pruebas en inglés corren solas.
static LANGUAGE: RwLock<()> = RwLock::new(());

fn spanish() -> RwLockReadGuard<'static, ()> {
    LANGUAGE.read().unwrap_or_else(PoisonError::into_inner)
}

fn english() -> RwLockWriteGuard<'static, ()> {
    LANGUAGE.write().unwrap_or_else(PoisonError::into_inner)
}

const OLD: &str = "0.150.0";
const NEW: &str = "0.180.0";

/// Un `codex` cuya versión es lo que diga `version-codex`, y cuyo `update` hace lo que se le
/// responda en la terminal. Siempre que termina bien dice que se actualizó.
const CODEX: &str = r#"
case "$*" in
--version) while [ -e ROOT/lento ]; do sleep 0.03; done; cat ROOT/version-codex; exit 0 ;;
'login status') [ ! -e ROOT/sin-sesion ]; exit ;;
update) echo "$*" >> ROOT/updates
    echo 'Updating Codex...'
    read -r answer
    echo "$answer" >> ROOT/heard
    case $answer in
    sube) echo 'codex-cli 0.180.0' > ROOT/version-codex ;;
    ilegible) : > ROOT/version-codex ;;
    falla) echo 'npm error EACCES'; exit 1 ;;
    espera) while [ ! -e ROOT/fin ]; do sleep 0.03; done; echo 'npm error EACCES'; exit 1 ;;
    medias) echo 'codex-cli 0.170.0' > ROOT/version-codex; echo $$ > ROOT/pid; exec sleep 60 ;;
    esac
    echo 'Update ran successfully' ;;
*) exec sleep 60 ;;
esac"#;

fn fake_codex(computer: &Computer, version: &str) {
    let root = computer.path("").display().to_string();
    computer.program("codex", &CODEX.replace("ROOT", root.trim_end_matches('/')));
    set_version(computer, version);
}

fn set_version(computer: &Computer, version: &str) {
    let text = format!("codex-cli {version}\n");
    fs::write(computer.path("version-codex"), text).unwrap();
}

/// Cuántas veces se corrió el actualizador.
fn updates(computer: &Computer) -> usize {
    let log = fs::read_to_string(computer.path("updates"));
    log.map_or(0, |text| text.lines().count())
}

fn person(code: &str) -> Saved {
    let mut saved = Saved::with_language(code);
    let profile = Profile {
        name: "Ana".into(),
        typed: true,
        login: Some("ana".into()),
        photo: None,
    };
    eframe::set_value(&mut saved, "profile", &profile);
    saved
}

/// El inicio, con Ajustes abierto.
fn settings(computer: &Computer) -> Harness<'static, App> {
    let size = [1280.0, 1000.0];
    let mut harness = app_with(&person("es"), None, size, computer.environment());
    click(&mut harness, "Ajustes de Ana");
    harness
}

/// Un workspace abierto, para tener agentes.
fn working(setup: &Setup) -> Harness<'static, App> {
    setup.computer.set("signed-in", true);
    let root = setup.workspace("ws", &["api"]);
    setup.open_with(&person("es"), &root)
}

fn start_codex(harness: &mut Harness<'_, App>) {
    click(harness, "Nuevo agente");
    click(harness, "Codex, Listo");
    harness.get_all_by_label("Empezar").last().unwrap().click();
    harness.run_steps(5);
}

fn settings_from_work(harness: &mut Harness<'_, App>) {
    click(harness, "@ana");
    click(harness, "Ajustes");
    expect(harness, "Tu nombre");
}

/// Responde en la terminal del actualizador, cuando ya partió.
fn answer(harness: &mut Harness<'_, App>, computer: &Computer, runs: usize, text: &str) {
    assert!(
        wait(|| {
            harness.step();
            updates(computer) == runs
        }),
        "no partió: {:#?}",
        on_screen(harness)
    );
    harness.run_steps(3);
    harness.event(egui::Event::Text(text.to_owned()));
    harness.key_press(Key::Enter);
    harness.run_steps(2);
}

fn press(harness: &mut Harness<'_, App>, key: Key) {
    harness.key_press(key);
    harness.run_steps(3);
}

fn click_outside(harness: &mut Harness<'_, App>) {
    let pos = pos2(8.0, 500.0);
    for pressed in [true, false] {
        harness.event(egui::Event::PointerMoved(pos));
        harness.event(egui::Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        harness.run_steps(2);
    }
}

/// Pide cerrar la ventana y responde lo que la app le contesta.
fn ask_to_close(harness: &mut Harness<'_, App>) -> Vec<ViewportCommand> {
    let viewports = &mut harness.input_mut().viewports;
    let root = viewports.entry(ViewportId::ROOT).or_default();
    root.events.push(ViewportEvent::Close);
    harness.step();
    let sent = commands(harness);
    for viewport in harness.input_mut().viewports.values_mut() {
        viewport.events.clear();
    }
    harness.run_steps(3);
    sent
}

fn commands(harness: &Harness<'_, App>) -> Vec<ViewportCommand> {
    harness.output().viewport_output[&ViewportId::ROOT]
        .commands
        .clone()
}

/// Avanza unos cuadros y responde si en alguno la app pidió cerrarse.
fn sends_close(harness: &mut Harness<'_, App>) -> bool {
    (0..10).fold(false, |sent, _| {
        harness.step();
        sent || commands(harness).contains(&ViewportCommand::Close)
    })
}

/// Deja que la actualización que espera falle, y responde si entretanto la app pidió cerrarse.
fn let_it_fail(harness: &mut Harness<'_, App>, computer: &Computer, question: &str) -> bool {
    computer.set("fin", true);
    let mut sent = false;
    let gone = wait(|| {
        harness.step();
        sent |= commands(harness).contains(&ViewportCommand::Close);
        !has(harness, question)
    });
    assert!(gone, "sigue la pregunta: {:#?}", on_screen(harness));
    sent || sends_close(harness)
}

/// Deja las instrucciones del workspace a medio escribir en «Configurar».
fn leave_unsaved(harness: &mut Harness<'_, App>) {
    click(harness, "Configurar");
    click(harness, "Instrucciones");
    assert!(wait(|| {
        harness.step();
        let mut fields = harness.query_all_by_role(Role::MultilineTextInput);
        fields.next().is_some()
    }));
    let mut fields = harness.query_all_by_role(Role::MultilineTextInput);
    fields.next().unwrap().focus();
    drop(fields);
    harness.run_steps(3);
    harness.event(egui::Event::Text("Algo nuevo".to_owned()));
    expect(harness, "Instrucciones •");
}

fn alive(computer: &Computer) -> bool {
    let pid = fs::read_to_string(computer.path("pid")).unwrap();
    // macOS no tiene `/proc`.
    let asked = Command::new("kill").args(["-0", pid.trim()]).output();
    asked.unwrap().status.success()
}

#[test]
fn agent_update_rows_show_the_version_and_the_button_with_and_without_a_session() {
    let _language = spanish();
    let computer = Computer::new();
    fake_codex(&computer, OLD);
    computer.program(
        "agy",
        "case \"$*\" in --version) echo 1.6.5 ;; 'login --status') exit 1 ;; *) exit 2 ;; esac",
    );
    computer.install("claude", false);
    let mut harness = settings(&computer);
    for text in [
        OLD,
        "1.6.5",
        "Actualizar: Codex",
        "Actualizar: Antigravity",
        "Iniciar sesión: Antigravity",
        "Cómo instalarlo: Claude Code",
    ] {
        expect(&mut harness, text);
    }
    assert!(!has(&harness, "Actualizar: Claude Code"));
    assert!(!has(&harness, "Cómo actualizarlo: Codex"));
    assert_eq!(updates(&computer), 0, "nada corre sin pulsar");
}

#[test]
fn agent_update_says_what_the_version_says_and_keeps_what_was_typed() {
    let _language = spanish();
    let computer = Computer::new();
    fake_codex(&computer, OLD);
    let mut harness = settings(&computer);
    expect(&mut harness, "Actualizar: Codex");
    let name = |harness: &Harness<'_, App>| {
        let field = harness.get_by_role_and_label(Role::TextInput, "Tu nombre");
        field.value().unwrap_or_default()
    };
    harness
        .get_by_role_and_label(Role::TextInput, "Tu nombre")
        .focus();
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::TextInput, "Tu nombre")
        .type_text(" María");
    harness.run_steps(3);
    let typed = name(&harness);

    click(&mut harness, "Actualizar: Codex");
    expect(&mut harness, "Actualizar Codex");
    expect(
        &mut harness,
        "Si el programa te pide algo, respóndelo aquí.",
    );
    expect(
        &mut harness,
        "Si lo detienes, el programa puede quedar a medias.",
    );
    answer(&mut harness, &computer, 1, "sube");
    expect(
        &mut harness,
        "Codex se actualizó de la 0.150.0 a la 0.180.0",
    );
    click(&mut harness, "Volver a Ajustes: Codex");
    expect(&mut harness, NEW);
    assert_eq!(name(&harness), typed);

    // Dice que se actualizó, pero la versión es la misma.
    click(&mut harness, "Actualizar: Codex");
    answer(&mut harness, &computer, 2, "igual");
    expect(&mut harness, "Codex sigue en la 0.180.0");
    assert!(
        !on_screen(&harness)
            .iter()
            .any(|it| it.contains("se actualizó"))
    );
    press(&mut harness, Key::Escape);
    expect(&mut harness, "Tu nombre");
    assert_eq!(name(&harness), typed);
}

#[test]
fn agent_update_that_fails_stays_in_sight_and_can_be_tried_again() {
    let _language = spanish();
    let computer = Computer::new();
    fake_codex(&computer, OLD);
    let mut harness = settings(&computer);
    click(&mut harness, "Actualizar: Codex");
    for runs in [1, 2] {
        answer(&mut harness, &computer, runs, "falla");
        expect(&mut harness, "No se pudo actualizar Codex.");
        for button in [
            "Volver a Ajustes: Codex",
            "Cómo actualizarlo: Codex",
            "Reintentar: Codex",
        ] {
            expect(&mut harness, button);
        }
        if runs == 1 {
            harness.get_by_label("Cómo actualizarlo: Codex").click();
            let opened = (0..5).any(|_| {
                harness.step();
                let sent = &harness.output().platform_output.commands;
                sent.iter().any(|command| {
                    matches!(command, OutputCommand::OpenUrl(open)
                        if open.url == "https://learn.chatgpt.com/docs/codex/cli")
                })
            });
            assert!(opened);
            click(&mut harness, "Reintentar: Codex");
        }
    }
    press(&mut harness, Key::Escape);
    expect(&mut harness, "Tu nombre");
}

#[test]
fn agent_update_with_an_unreadable_version_says_so_and_checks_again() {
    let _language = spanish();
    let computer = Computer::new();
    fake_codex(&computer, OLD);
    let mut harness = settings(&computer);
    click(&mut harness, "Actualizar: Codex");
    answer(&mut harness, &computer, 1, "ilegible");
    expect(&mut harness, "No se pudo comprobar la versión");
    set_version(&computer, NEW);
    click(&mut harness, "Volver a revisar: Codex");
    expect(
        &mut harness,
        "Codex se actualizó de la 0.150.0 a la 0.180.0",
    );
}

/// Sin haber podido leer la de antes, igual se ofrece actualizar y se dice en cuál quedó.
#[test]
fn agent_update_from_an_unknown_version_says_where_it_ended() {
    let _language = spanish();
    let computer = Computer::new();
    fake_codex(&computer, OLD);
    fs::write(computer.path("version-codex"), "").unwrap();
    let mut harness = settings(&computer);
    click(&mut harness, "Actualizar: Codex");
    answer(&mut harness, &computer, 1, "sube");
    expect(&mut harness, "Codex quedó en la 0.180.0");
}

#[test]
fn agent_update_in_progress_is_only_cut_with_stop_and_says_how_it_ended_up() {
    let _language = spanish();
    let computer = Computer::new();
    fake_codex(&computer, OLD);
    let mut harness = settings(&computer);
    click(&mut harness, "Actualizar: Codex");
    answer(&mut harness, &computer, 1, "medias");
    assert!(wait(|| computer.path("pid").exists()));

    click_outside(&mut harness);
    press(&mut harness, Key::Escape);
    assert!(
        has(&harness, "Detener: Codex"),
        "{:#?}",
        on_screen(&harness)
    );
    assert!(!has(&harness, "Tu nombre"));
    assert!(alive(&computer));
    // Sin mouse: Escape deja el teclado en «Detener».
    assert!(is_focused(&mut harness, "Detener: Codex"));
    press(&mut harness, Key::Escape);
    assert!(is_focused(&mut harness, "Detener: Codex"));
    press(&mut harness, Key::Enter);

    expect(
        &mut harness,
        "Codex se actualizó de la 0.150.0 a la 0.170.0",
    );
    expect(
        &mut harness,
        "Tienes la 0.170.0. Desde la 0.180.0 te mostramos su estado.",
    );
    assert!(wait(|| !alive(&computer)), "sigue corriendo");
}

#[test]
fn agent_update_asks_first_only_with_agents_of_that_program_open() {
    let _language = spanish();
    let setup = Setup::new();
    fake_codex(&setup.computer, NEW);
    let mut harness = working(&setup);
    start_agent(&mut harness, "Moneda", Some("api"));
    settings_from_work(&mut harness);
    // Solo hay uno de otro programa.
    click(&mut harness, "Actualizar: Codex");
    expect(&mut harness, "Detener: Codex");
    answer(&mut harness, &setup.computer, 1, "igual");
    click(&mut harness, "Volver a Ajustes: Codex");
    press(&mut harness, Key::Escape);

    for (open, question, detail) in [
        (
            1,
            "Hay 1 agente de Codex abierto.",
            "Sigue con la versión anterior hasta que lo reinicies, y podría cortarse.",
        ),
        (
            2,
            "Hay 2 agentes de Codex abiertos.",
            "Siguen con la versión anterior hasta que los reinicies, y podrían cortarse.",
        ),
    ] {
        start_codex(&mut harness);
        settings_from_work(&mut harness);
        click(&mut harness, "Actualizar: Codex");
        expect(&mut harness, question);
        expect(&mut harness, detail);
        assert!(has(&harness, "Actualizar igual: Codex"));
        assert_eq!(
            updates(&setup.computer),
            1,
            "con {open} no corre sin preguntar"
        );
        click(&mut harness, "Cancelar: Codex");
        expect(&mut harness, "Tu nombre");
        press(&mut harness, Key::Escape);
    }

    settings_from_work(&mut harness);
    click(&mut harness, "Actualizar: Codex");
    click(&mut harness, "Actualizar igual: Codex");
    answer(&mut harness, &setup.computer, 2, "igual");
    expect(&mut harness, "Codex sigue en la 0.180.0");
}

#[test]
fn agent_update_from_the_notice_of_the_work_screen() {
    let _language = spanish();
    let setup = Setup::new();
    fake_codex(&setup.computer, OLD);
    let mut harness = working(&setup);
    start_codex(&mut harness);
    expect(
        &mut harness,
        "Codex 0.150.0 no informa su estado. Actualízalo a la 0.180.0 para verlo aquí.",
    );
    click(&mut harness, "Actualizar: Codex");
    expect(&mut harness, "Hay 1 agente de Codex abierto.");
    assert_eq!(updates(&setup.computer), 0);
    click(&mut harness, "Actualizar igual: Codex");
    answer(&mut harness, &setup.computer, 1, "sube");
    expect(
        &mut harness,
        "Codex se actualizó de la 0.150.0 a la 0.180.0",
    );
    click(&mut harness, "Volver a Ajustes: Codex");
    expect(&mut harness, "Tu nombre");
}

#[test]
fn agent_update_in_progress_asks_before_closing_the_app() {
    let _language = spanish();
    let computer = Computer::new();
    fake_codex(&computer, OLD);
    let mut harness = settings(&computer);
    click(&mut harness, "Actualizar: Codex");
    answer(&mut harness, &computer, 1, "medias");
    assert!(wait(|| computer.path("pid").exists()));
    let title = "Codex se está actualizando";

    let sent = ask_to_close(&mut harness);
    assert!(sent.contains(&ViewportCommand::CancelClose), "{sent:?}");
    expect(&mut harness, title);
    // Escape responde la pregunta, y la actualización sigue.
    press(&mut harness, Key::Escape);
    assert!(!has(&harness, title));
    assert!(has(&harness, "Detener: Codex"));

    ask_to_close(&mut harness);
    click(&mut harness, "Seguir trabajando");
    assert!(has(&harness, "Detener: Codex"));

    ask_to_close(&mut harness);
    expect(&mut harness, title);
    harness.get_by_label("Detener y cerrar").click();
    assert!(sends_close(&mut harness));
    drop(harness);
    assert!(wait(|| !alive(&computer)), "sigue corriendo");
}

#[test]
fn agent_update_and_agents_at_work_are_one_question_when_closing() {
    let _language = spanish();
    let setup = Setup::new();
    fake_codex(&setup.computer, OLD);
    let mut harness = working(&setup);
    start_agent(&mut harness, "Moneda", Some("api"));
    setup.order("api", "trabaja");
    settings_from_work(&mut harness);
    click(&mut harness, "Actualizar: Codex");
    answer(&mut harness, &setup.computer, 1, "espera");

    ask_to_close(&mut harness);
    expect(&mut harness, "Hay 1 agente sin terminar");
    expect(&mut harness, "Codex se está actualizando");
    // Al terminar la actualización se retira toda la pregunta.
    let question = "Hay 1 agente sin terminar";
    assert!(!let_it_fail(&mut harness, &setup.computer, question));
    expect(&mut harness, "No se pudo actualizar Codex.");
}

#[test]
fn agent_update_that_ends_while_closing_is_asked_leaves_the_app_open() {
    let _language = spanish();
    let computer = Computer::new();
    fake_codex(&computer, OLD);
    let mut harness = settings(&computer);
    click(&mut harness, "Actualizar: Codex");
    answer(&mut harness, &computer, 1, "espera");
    ask_to_close(&mut harness);
    let question = "Codex se está actualizando";
    expect(&mut harness, question);
    assert!(!let_it_fail(&mut harness, &computer, question), "se cerró");
    expect(&mut harness, "No se pudo actualizar Codex.");
}

#[test]
fn agent_update_is_also_asked_about_after_the_question_of_an_unsaved_panel() {
    let _language = spanish();
    let setup = Setup::new();
    fake_codex(&setup.computer, OLD);
    let mut harness = working(&setup);
    leave_unsaved(&mut harness);
    settings_from_work(&mut harness);
    click(&mut harness, "Actualizar: Codex");
    assert!(wait(|| {
        harness.step();
        updates(&setup.computer) == 1
    }));
    harness.run_steps(3);

    let sent = ask_to_close(&mut harness);
    assert!(sent.contains(&ViewportCommand::CancelClose), "{sent:?}");
    expect(&mut harness, "Cerrar sin guardar");
    // Lo que se teclea con la pregunta a la vista no llega al actualizador.
    harness.event(egui::Event::Text("colado".to_owned()));
    press(&mut harness, Key::Enter);
    let heard = setup.computer.path("heard");
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(!heard.exists(), "le llegó: {:?}", fs::read_to_string(heard));

    harness.get_by_label("Cerrar sin guardar").click();
    assert!(!sends_close(&mut harness), "se cerró sin preguntar");
    expect(&mut harness, "Codex se está actualizando");
}

/// Uno anterior a la 0.128.0 toma `update` como un pedido: no se corre ni se pregunta.
#[test]
fn agent_update_of_a_program_that_cannot_update_itself_runs_nothing() {
    let _language = spanish();
    let setup = Setup::new();
    fake_codex(&setup.computer, "0.125.0");
    let mut harness = working(&setup);
    start_codex(&mut harness);
    click(&mut harness, "Actualizar: Codex");
    expect(&mut harness, "Codex 0.125.0 no sabe actualizarse solo.");
    for button in ["Cómo actualizarlo: Codex", "Volver a Ajustes: Codex"] {
        expect(&mut harness, button);
    }
    assert!(!has(&harness, "Actualizar igual: Codex"));
    assert_eq!(updates(&setup.computer), 0);
    press(&mut harness, Key::Escape);
    expect(&mut harness, "Tu nombre");
}

/// La versión de antes es la de ahora, no la que se sabía al mostrar el aviso.
#[test]
fn agent_update_waits_for_the_version_before_asking() {
    let _language = spanish();
    let setup = Setup::new();
    fake_codex(&setup.computer, OLD);
    let mut harness = working(&setup);
    start_codex(&mut harness);
    expect(&mut harness, "Actualizar: Codex");
    // Se actualizó fuera de RepoDeck.
    set_version(&setup.computer, NEW);
    setup.computer.set("lento", true);
    click(&mut harness, "Actualizar: Codex");
    expect(&mut harness, "Comprobando");
    assert!(!has(&harness, "Actualizar igual: Codex"));
    setup.computer.set("lento", false);
    click(&mut harness, "Actualizar igual: Codex");
    answer(&mut harness, &setup.computer, 1, "igual");
    expect(&mut harness, "Codex sigue en la 0.180.0");
}

#[test]
fn agent_update_runs_the_command_of_each_agent() {
    let _language = spanish();
    let computer = Computer::new();
    fake_codex(&computer, NEW);
    for (program, session, version) in [
        ("claude", "auth status", "2.1.358"),
        ("agy", "login --status", "1.6.5"),
    ] {
        let ran = computer.path(&format!("ran-{program}"));
        computer.program(
            program,
            &format!(
                "case \"$*\" in --version) echo {version} ;; '{session}') ;; \
                 *) echo \"$*\" >> {} ;; esac",
                ran.display()
            ),
        );
    }
    let mut harness = settings(&computer);
    for (program, name, version) in [
        ("claude", "Claude Code", "2.1.358"),
        ("agy", "Antigravity", "1.6.5"),
    ] {
        click(&mut harness, &format!("Actualizar: {name}"));
        expect(&mut harness, &format!("{name} sigue en la {version}"));
        let ran = fs::read_to_string(computer.path(&format!("ran-{program}")));
        assert_eq!(ran.unwrap(), "update\n", "{program}");
        click(&mut harness, &format!("Volver a Ajustes: {name}"));
    }
    click(&mut harness, "Actualizar: Codex");
    answer(&mut harness, &computer, 1, "igual");
    let ran = fs::read_to_string(computer.path("updates"));
    assert_eq!(ran.unwrap(), "update\n");
}

#[test]
fn agent_update_is_seen_by_the_new_agent_window() {
    let _language = spanish();
    let setup = Setup::new();
    fake_codex(&setup.computer, OLD);
    let mut harness = working(&setup);
    let outdated = "Tienes la 0.150.0. Desde la 0.180.0 te mostramos su estado.";
    click(&mut harness, "Nuevo agente");
    click(&mut harness, "Codex, Listo");
    expect(&mut harness, outdated);
    press(&mut harness, Key::Escape);

    settings_from_work(&mut harness);
    click(&mut harness, "Actualizar: Codex");
    answer(&mut harness, &setup.computer, 1, "sube");
    click(&mut harness, "Volver a Ajustes: Codex");
    press(&mut harness, Key::Escape);

    click(&mut harness, "Nuevo agente");
    click(&mut harness, "Codex, Listo");
    expect(&mut harness, "Empezar");
    assert!(!has(&harness, outdated), "{:#?}", on_screen(&harness));
}

#[test]
fn agent_update_buttons_say_their_agent_in_english() {
    let _language = english();
    let computer = Computer::new();
    fake_codex(&computer, OLD);
    let size = [1280.0, 1000.0];
    let mut harness = app_with(&person("en"), None, size, computer.environment());
    click(&mut harness, "Settings for Ana");
    click(&mut harness, "Update: Codex");
    for text in [
        "Update Codex",
        "If the program asks you for something, answer here.",
        "If you stop it, the program may be left half updated.",
        "Stop: Codex",
    ] {
        expect(&mut harness, text);
    }
    answer(&mut harness, &computer, 1, "falla");
    for text in [
        "Couldn't update Codex.",
        "Back to Settings: Codex",
        "How to update: Codex",
        "Try again: Codex",
    ] {
        expect(&mut harness, text);
    }
}

/// En una ventana baja, Ajustes se desplaza y la barra va en el margen de la ventana: no pisa los
/// botones ni los campos, y el contenido no se angosta.
#[test]
fn the_scroll_bar_of_the_settings_stays_off_the_content() {
    let _language = spanish();
    let computer = Computer::new();
    fake_codex(&computer, OLD);
    let mut harness = settings(&computer);
    harness.set_size([1280.0, 500.0].into());
    expect(&mut harness, "Actualizar: Codex");
    harness.run_steps(5);
    let field = harness.get_by_role_and_label(Role::TextInput, "Tu nombre");
    let field = field.rect();
    let button = harness.get_by_label("Actualizar: Codex").rect();
    assert!((field.width() - 492.0).abs() < 1.0, "{field:?}");
    // La barra de Ajustes es la que está junto a sus campos.
    let bars: Vec<_> = harness
        .query_all_by_role(Role::ScrollBar)
        .map(|bar| bar.rect())
        .filter(|bar| (bar.center().x - field.right()).abs() < 24.0)
        .collect();
    assert_eq!(bars.len(), 1, "{bars:?}");
    assert!(bars[0].left() > field.right(), "{bars:?} y {field:?}");
    assert!(bars[0].left() > button.right(), "{bars:?} y {button:?}");
}
