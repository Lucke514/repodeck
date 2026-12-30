//! Elegir con qué agente empezar, con un `claude`, un `codex` y un `agy` de mentira.

mod comun;

use std::fs;
use std::path::Path;
use std::time::Duration;

use eframe::egui::{
    Event, Key, Modifiers,
    accesskit::{Role, Toggled},
};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use repodeck::app::App;
use repodeck::core::provider::Provider;

use comun::agentes::{arguments, install, saved};
use comun::inicio::save;
use comun::taller::Setup;
use comun::{Saved, choose, click, expect, has, on_screen, wait};

/// Lo que ya se usó: el agente y su carpeta, de lo más antiguo a lo más reciente.
fn used(root: &Path, folders: &[(Provider, &str)]) -> Saved {
    let mut saved = Saved::with_language("es");
    let conversations: Vec<_> = folders
        .iter()
        .enumerate()
        .map(|(date, (provider, folder))| {
            serde_json::json!({
                "id": date.to_string(), "title": "Antes", "workspace": root,
                "folder": root.join(folder), "branch": null, "date": date,
                "provider": provider.code(),
            })
            .to_string()
        })
        .collect();
    eframe::set_value(&mut saved, "agent_conversations", &conversations);
    saved
}

/// Deja a `program` sin sesión o sin poder comprobarla: la pregunta termina con `code`.
fn session_ends_with(setup: &Setup, program: &str, code: i32) {
    let text =
        format!("case \"$*\" in --version) echo '9.9.9' ;; *login*|*auth*) exit {code} ;; esac");
    setup.computer.program(program, &text);
}

/// Abre la ventana y espera a que se sepa de los tres.
fn new_agent(harness: &mut Harness<'_, App>) {
    click(harness, "Nuevo agente");
    expect(harness, "¿Qué quieres que haga?");
    let checked = wait(|| {
        harness.step();
        !has(harness, "Claude Code, Comprobando")
            && !has(harness, "Codex, Comprobando")
            && !has(harness, "Antigravity, Comprobando")
    });
    assert!(checked, "no terminó de comprobar");
    harness.run_steps(3);
}

/// Pulsa el botón de la ventana: el del inicio queda detrás.
fn open_settings(harness: &mut Harness<'_, App>) {
    let open = harness.get_all_by_label("Abrir Ajustes").last().unwrap();
    open.click();
    harness.run_steps(3);
}

fn is_on(harness: &Harness<'_, App>, card: &str) -> bool {
    let node = harness.get_by_label(card);
    node.accesskit_node().toggled() == Some(Toggled::True)
}

fn can_start(harness: &Harness<'_, App>) -> bool {
    let start = harness.get_all_by_label("Empezar").last().unwrap();
    !start.accesskit_node().is_disabled()
}

#[test]
fn nuevo_agente_recomienda_por_repo_y_por_workspace_y_respeta_lo_elegido() {
    let setup = Setup::new();
    install(&setup);
    let root = setup.workspace("ws", &["api", "web"]);
    let history = [(Provider::Codex, "api"), (Provider::Antigravity, "web")];
    let mut harness = setup.open_with(&used(&root, &history), &root);
    expect(
        &mut harness,
        "Recomendamos Antigravity: es el último que usaste en este workspace.",
    );
    new_agent(&mut harness);
    assert!(is_on(&harness, "Antigravity, Recomendado"));
    expect(&mut harness, "Es el último que usaste en este workspace.");

    choose(&mut harness, "Dónde trabaja", "api");
    assert!(is_on(&harness, "Codex, Recomendado"));
    expect(&mut harness, "Es el último que usaste en api.");

    click(&mut harness, "Claude Code, Listo");
    let chosen = "Elegiste Claude Code. Si cambias de repo, lo mantenemos.";
    expect(&mut harness, chosen);
    choose(&mut harness, "Dónde trabaja", "web");
    assert!(is_on(&harness, "Claude Code, Listo"));
    assert!(has(&harness, "Antigravity, Recomendado"));
    expect(&mut harness, chosen);
}

#[test]
fn nuevo_agente_al_cambiar_no_deja_ajustes_del_anterior_y_abre_el_elegido() {
    let setup = Setup::new();
    install(&setup);
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    new_agent(&mut harness);
    assert!(is_on(&harness, "Claude Code, Recomendado"));
    expect(&mut harness, "Es el primero disponible.");
    choose(&mut harness, "Modelo", "Sonnet");
    choose(&mut harness, "Permisos", "Planifica");

    click(&mut harness, "Codex, Listo");
    assert!(is_on(&harness, "Codex, Listo"));
    assert!(!has(&harness, "Sonnet"));
    assert!(!has(&harness, "Planifica"));
    // Los modelos de Codex llegan de su programa, y cada uno tiene sus esfuerzos.
    choose(&mut harness, "Modelo", "GPT A");
    choose(&mut harness, "Esfuerzo", "Alto");
    choose(&mut harness, "Modelo", "GPT B");
    assert!(!has(&harness, "Alto"));
    harness.get_all_by_label("Empezar").last().unwrap().click();
    let opened = wait(|| {
        harness.step();
        !arguments(&setup, "codex", "ws").is_empty()
    });
    assert!(opened, "no se abrió Codex");
    let arguments = arguments(&setup, "codex", "ws");
    assert!(arguments.contains(&"gpt-b".to_owned()), "{arguments:?}");
    let has_effort = arguments.iter().any(|it| it.contains("reasoning_effort"));
    assert!(!has_effort, "{arguments:?}");
    assert!(
        !setup.computer.path("args-ws").exists(),
        "abrió Claude Code"
    );
}

#[test]
fn nuevo_agente_no_deja_elegir_el_que_falta_y_lleva_a_ajustes() {
    let setup = Setup::new();
    session_ends_with(&setup, "agy", 1);
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    new_agent(&mut harness);
    let missing = "Codex, No está instalado";
    for card in [missing, "Antigravity, Sin sesión"] {
        let node = harness.get_by_label(card);
        assert!(node.accesskit_node().is_disabled(), "{card}");
        node.click();
        harness.run_steps(3);
        assert!(!is_on(&harness, card));
    }
    assert!(is_on(&harness, "Claude Code, Recomendado"));
    expect(
        &mut harness,
        "Instala Codex o inicia sesión en Antigravity para usarlos.",
    );
    open_settings(&mut harness);
    expect(&mut harness, "Tu nombre");
    assert!(!has(
        &harness,
        "Puedes dejar el pedido vacío y escribirlo en la sesión."
    ));
}

#[test]
fn nuevo_agente_sin_ninguno_listo_no_deja_empezar() {
    let setup = Setup::new();
    session_ends_with(&setup, "claude", 1);
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    new_agent(&mut harness);
    expect(
        &mut harness,
        "Ningún agente está listo. Inicia sesión en uno para empezar.",
    );
    assert!(!can_start(&harness));
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    harness.run_steps(3);
    assert!(has(
        &harness,
        "Puedes dejar el pedido vacío y escribirlo en la sesión."
    ));
    assert!(!has(&harness, "Claude Code, Recomendado"));
    // En el inicio y en la ventana.
    open_settings(&mut harness);
    expect(&mut harness, "Tu nombre");
}

#[test]
fn nuevo_agente_deja_abrir_el_que_no_se_pudo_comprobar() {
    let setup = Setup::new();
    install(&setup);
    session_ends_with(&setup, "claude", 1);
    session_ends_with(&setup, "codex", 1);
    // Contesta como el de siempre, salvo por la sesión.
    let agy = fs::read_to_string(setup.computer.path("bin/agy")).unwrap();
    let agy = agy.replace("'login --status') exit 0", "'login --status') exit 3");
    fs::write(setup.computer.path("bin/agy"), agy).unwrap();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    new_agent(&mut harness);
    assert!(is_on(&harness, "Antigravity, No se pudo comprobar"));
    expect(
        &mut harness,
        "Antigravity no respondió. Puedes abrirlo igual: si falta la sesión, te la pedirá en su terminal.",
    );
    assert!(can_start(&harness));
    harness.get_all_by_label("Empezar").last().unwrap().click();
    let opened = wait(|| {
        harness.step();
        !arguments(&setup, "agy", "ws").is_empty()
    });
    assert!(opened, "no se abrió Antigravity");
}

#[test]
fn nuevo_agente_parte_en_el_pedido_y_se_usa_con_el_teclado() {
    let setup = Setup::new();
    install(&setup);
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    new_agent(&mut harness);
    let prompt = harness
        .get_all_by_role(Role::MultilineTextInput)
        .last()
        .unwrap();
    assert!(prompt.accesskit_node().is_focused());

    let mut reached = false;
    for _ in 0..12 {
        harness.key_press(Key::Tab);
        harness.run_steps(2);
        if harness
            .get_by_label("Codex, Listo")
            .accesskit_node()
            .is_focused()
        {
            reached = true;
            break;
        }
    }
    assert!(reached, "no se llega con Tab");
    harness.key_press(Key::Space);
    harness.run_steps(3);
    assert!(is_on(&harness, "Codex, Listo"));
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
    let opened = wait(|| {
        harness.step();
        !arguments(&setup, "codex", "ws").is_empty()
    });
    assert!(opened, "no se abrió Codex");
}

#[test]
fn nuevo_agente_avisa_del_claude_md_a_codex_y_antigravity() {
    let setup = Setup::new();
    install(&setup);
    let notice = |name: &str| {
        format!(
            "No recibe el CLAUDE.md de este workspace. {name} lee sus propias instrucciones, como AGENTS.md."
        )
    };
    let without = setup.workspace("sin", &["api"]);
    let mut harness = setup.open(&without);
    new_agent(&mut harness);
    click(&mut harness, "Codex, Listo");
    assert!(!has(&harness, &notice("Codex")));
    drop(harness);

    let root = setup.workspace("con", &["api"]);
    fs::write(root.join("CLAUDE.md"), "reglas").unwrap();
    let mut harness = setup.open(&root);
    new_agent(&mut harness);
    assert!(!has(&harness, &notice("Claude Code")));
    for name in ["Codex", "Antigravity"] {
        click(&mut harness, &format!("{name}, Listo"));
        expect(&mut harness, &notice(name));
    }
    click(&mut harness, "Claude Code, Recomendado");
    assert!(!has(&harness, &notice("Antigravity")));
}

#[test]
fn nuevo_agente_antiguo_dice_en_su_cabecera_que_no_informa_su_estado() {
    let setup = Setup::new();
    setup.computer.program(
        "codex",
        "case \"$*\" in --version) echo 'codex-cli 0.150.0' ;; 'login status') exit 0 ;; \
         *) sleep 30 ;; esac",
    );
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    new_agent(&mut harness);
    click(&mut harness, "Codex, Listo");
    harness.get_all_by_label("Empezar").last().unwrap().click();
    expect(
        &mut harness,
        "Codex 0.150.0 no informa su estado. Actualízalo a la 0.180.0 para verlo aquí.",
    );
    assert!(has(&harness, "Actualizar: Codex"));
    // Su estado no se inventa.
    let open = harness.query_all_by_label_contains("Codex, abierto");
    assert!(open.count() > 0, "{:#?}", on_screen(&harness));
}

/// Espera a que `label` deje de verse.
fn gone(harness: &mut Harness<'_, App>, label: &str) -> bool {
    wait(|| {
        harness.step();
        !has(harness, label)
    })
}

#[test]
fn nuevo_agente_vuelve_a_comprobar_al_volver_a_la_app() {
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    let line = "Instala Codex y Antigravity para usarlos.";
    expect(&mut harness, line);
    install(&setup);
    let focused = Event::WindowFocused(true);
    harness.input_mut().events.push(focused);
    assert!(gone(&mut harness, line));
}

#[test]
fn nuevo_agente_comprueba_de_nuevo_al_terminar_la_bienvenida() {
    let setup = Setup::new();
    setup.computer.set("signed-in", true);
    setup.computer.set("git-ready", true);
    let asked = setup.computer.path("preguntado");
    let missing = format!("touch {}; exit 127", asked.display());
    setup.computer.program("codex", &missing);
    let root = setup.workspace("ws", &["api"]);
    let mut saved = Saved::first_time();
    eframe::set_value(&mut saved, "language", &"es");
    let mut harness = setup.open_with(&saved, &root);
    expect(&mut harness, "Hola, Ana Rojas");
    assert!(wait(|| {
        harness.step();
        asked.exists()
    }));
    // Que la app alcance a recibir esa respuesta.
    std::thread::sleep(Duration::from_millis(500));
    harness.run_steps(3);
    install(&setup);
    click(&mut harness, "Empezar");
    expect(&mut harness, "¿Qué quieres que haga?");
    assert!(gone(
        &mut harness,
        "Instala Codex y Antigravity para usarlos."
    ));
    assert!(!has(&harness, "Instala Codex para usarlo."));
}

#[test]
fn nuevo_agente_quita_el_aviso_de_claude_si_ya_esta_instalado() {
    let setup = Setup::new();
    install(&setup);
    setup.computer.install("claude", false);
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open_with(&saved(&root, Provider::Claude, "es"), &root);
    expect(&mut harness, "Instala Claude Code para usarlo.");
    setup.computer.install("claude", true);
    click(&mut harness, "Retomar");
    assert!(gone(&mut harness, "Esto funciona con Claude Code"));
}

#[test]
fn nuevo_agente_sin_ninguno_instalado_pide_instalar_uno() {
    let setup = Setup::new();
    setup.computer.install("claude", false);
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    expect(
        &mut harness,
        "Ningún agente está instalado. Instala uno para empezar.",
    );
}

#[test]
fn nuevo_agente_guarda_un_codex_sin_titulo_y_le_pone_el_que_llega() {
    let setup = Setup::new();
    install(&setup);
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    new_agent(&mut harness);
    click(&mut harness, "Codex, Listo");
    harness.get_all_by_label("Empezar").last().unwrap().click();
    let saved_as = |harness: &mut Harness<'_, App>, title: &str| {
        let mut saved = Saved::with_language("es");
        wait(|| {
            harness.step();
            save(harness, &mut saved);
            let kept = eframe::get_value::<Vec<String>>(&saved, "agent_conversations");
            let title = format!(r#""title":"{title}""#);
            kept.is_some_and(|kept| kept.iter().any(|it| it.contains(&title)))
        })
    };
    setup.order("ws", "trabaja");
    assert!(saved_as(&mut harness, "Codex"));
    setup.order("ws", "nombre Moneda");
    assert!(saved_as(&mut harness, "Moneda"));
}

#[test]
fn nuevo_agente_dice_que_los_ajustes_cortan_al_que_no_informa_su_estado() {
    let setup = Setup::new();
    install(&setup);
    // Uno que se abre y no informa nada.
    setup.computer.program(
        "codex",
        "case \"$*\" in --version) echo 'codex-cli 0.180.0' ;; 'login status') ;; \
         *) sleep 60 ;; esac",
    );
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open_with(&saved(&root, Provider::Codex, "es"), &root);
    click(&mut harness, "Retomar");
    click(&mut harness, "Permisos de siempre");
    expect(
        &mut harness,
        "La sesión se cierra ahora y se vuelve a abrir con la misma conversación. Se corta lo que esté haciendo. Los permisos que diste para esta sesión se piden de nuevo.",
    );
}
