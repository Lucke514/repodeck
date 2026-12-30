//! La pantalla de trabajo y sus agentes.

use std::fs;
use std::time::Duration;

use eframe::egui;
use egui_kittest::kittest::Queryable;
use repodeck::core::provider::Provider;
use repodeck::core::workspace::Workspace;
use repodeck::services::notices::Support;

use super::comun::agentes::{install, opened, saved};
use super::comun::reglas::real_git;
use super::comun::repos::Remote;
use super::comun::taller::{Setup, asks, sample, talk};
use super::comun::{Saved, click, expect, git, start_agent, wait};
use super::{
    DATA, Screen, ana, click_part, commit, design, on_screen, open, put, shot, themed, usual,
};

/// El diseño con un agente en `api` que ya conversó.
fn talking() -> (Setup, super::Design, Screen) {
    let setup = Setup::new();
    let design = design(&setup);
    let environment = setup.computer.environment();
    let mut screen = open(&ana(), Some(design.root.clone()), environment);
    start_agent(&mut screen, "Moneda en los pedidos", Some("api"));
    setup.arguments(&mut screen, "api", 1);
    setup.order("api", "dice \u{1b}[31mrojo \u{1b}[32mverde \u{1b}[34mazul");
    setup.order("api", DATA);
    talk(&setup, &sample(&design.root));
    expect(&mut screen, "Modelo Opus 5.6");
    (setup, design, screen)
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn empty_and_new_agent() {
    let _theme = usual();
    let setup = Setup::new();
    let design = design(&setup);
    let environment = setup.computer.environment();
    let mut screen = open(&ana(), Some(design.root), environment);
    shot(&mut screen, "TallerVacio", "¿En qué trabajamos?");
    click(&mut screen, "Nuevo agente");
    shot(&mut screen, "NuevoAgente", "¿Qué quieres que haga?");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn several_agents() {
    let _theme = usual();
    let setup = Setup::new();
    let design = design(&setup);
    setup.computer.set("signed-in", true);
    let account = r#"{"login":"ana","id":7,"bio":"Construyo herramientas para equipos de producto. Valparaíso.","public_repos":24,"followers":132}"#;
    fs::write(setup.computer.path("account"), account).unwrap();
    let environment = setup.computer.environment();
    let mut screen = open(&ana(), Some(design.root.clone()), environment);
    start_agent(&mut screen, "Revisar dependencias", None);
    setup.order("mi-workspace", "trabaja");
    start_agent(&mut screen, "Pruebas de pago", Some("web"));
    setup.order("web", "trabaja");
    start_agent(&mut screen, "Textos de la portada", Some("landing"));
    setup.order("landing", "pregunta");
    start_agent(&mut screen, "Moneda en los pedidos", Some("api"));
    setup.arguments(&mut screen, "api", 1);
    setup.order("api", DATA);
    talk(&setup, &sample(&design.root));
    setup.order("api", "permiso");
    let page = design.root.join("web/app/pedidos/page.tsx");
    let page = serde_json::json!({"file_path": page, "old_string": "  <Total valor={pedido.total} />", "new_string": "  <Total valor={pedido.total} moneda={pedido.moneda} />"});
    setup.order("api", &asks("Edit", &page));
    setup.order("mi-workspace", "termina");
    shot(&mut screen, "Taller", "¿Edito web/app/pedidos/page.tsx?");

    click(&mut screen, "@ana");
    shot(&mut screen, "TallerPerfil", "Organizaciones");
    click(&mut screen, "@ana");
    click(&mut screen, "Todos los agentes, 2 agentes te esperan");
    click(&mut screen, "Ver todos los agentes");
    shot(&mut screen, "TallerAgentes", "Te esperan");
    click(&mut screen, "mi-workspace, 2 agentes te esperan");
    click(&mut screen, "Modelo Opus 5.6");
    shot(&mut screen, "TallerAjustes", "Solo para este agente");
    click(&mut screen, "Cancelar");
    click(&mut screen, "Reiniciar");
    shot(
        &mut screen,
        "TallerReiniciar",
        "Reiniciar «Moneda en los pedidos»",
    );
    click(&mut screen, "Cancelar");
    click(&mut screen, "Cerrar mi-workspace");
    shot(&mut screen, "TallerCierre", "sin terminar en mi-workspace");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn two_workspaces_at_once() {
    let _theme = usual();
    let (setup, _design, mut screen) = talking();
    let store = setup.workspace("tienda", &["catalogo"]);
    click(&mut screen, "Abrir otro workspace");
    setup.computer.will_pick(&store);
    click(&mut screen, "Abrir otra carpeta");
    start_agent(&mut screen, "Fichas del catálogo", Some("catalogo"));
    setup.order("catalogo", "trabaja");
    click(&mut screen, "Ver dos a la vez");
    click(&mut screen, "Moneda en los pedidos. mi-workspace, api");
    shot(
        &mut screen,
        "TallerDividido",
        "tienda, Claude Code en catalogo",
    );
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn one_agent_and_its_terminal() {
    let _theme = usual();
    let (setup, _design, mut screen) = talking();
    click(&mut screen, "Terminal");
    shot(&mut screen, "TallerTerminal", "Conversación");
    click(&mut screen, "Conversación");
    setup.order("api", "menu Do you trust the files in this folder?");
    shot(
        &mut screen,
        "TallerPideTerminal",
        "Claude Code pide confiar en esta carpeta",
    );
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn a_question() {
    let _theme = usual();
    let (setup, _design, mut screen) = talking();
    let option = |name: &str, about: &str| serde_json::json!({"label": name, "description": about});
    let input = serde_json::json!({"questions": [{
        "question": "¿Dónde guardamos la moneda?",
        "options": [
            option("En cada pedido", "Cada uno puede tener la suya"),
            option("En la cuenta", "Todos usan la misma"),
        ],
    }]});
    setup.order("api", &asks("AskUserQuestion", &input));
    shot(&mut screen, "TallerPregunta", "¿Dónde guardamos la moneda?");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn a_cut_session() {
    let _theme = usual();
    let (setup, _design, mut screen) = talking();
    setup.order("api", "dice Llegaste al límite de tu plan.");
    setup.order("api", "sale 1");
    shot(&mut screen, "TallerTerminada", "Esta sesión se cortó");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn the_repo_view() {
    let _theme = usual();
    let (_setup, _design, mut screen) = talking();
    click_part(&mut screen, "api. feature/moneda");
    shot(&mut screen, "TallerRepo", "Agentes en este repo");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn repos_in_different_states() {
    let _theme = usual();
    let setup = Setup::new();
    let design = design(&setup);
    // Uno con commits por subir, otro por traer, uno limpio y uno sin clonar.
    git(&design.api.repo, &["commit", "-qam", "feat: moneda"]);
    design
        .web
        .push("feature/moneda", "a.txt", "de otra persona\n");
    git(&design.web.repo, &["fetch", "-q"]);
    fs::remove_dir_all(design.root.join("infra")).unwrap();
    let environment = setup.computer.environment();
    let mut screen = open(&ana(), Some(design.root), environment);
    shot(&mut screen, "TallerRepos", "Clonar el que falta");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn a_new_workspace() {
    let _theme = usual();
    let setup = Setup::new();
    let root = setup.dir.path().join("mi-workspace");
    fs::create_dir(&root).unwrap();
    Workspace::create(&root).unwrap();
    let saved: Saved = ana();
    let mut screen = open(&saved, Some(root), setup.computer.environment());
    shot(&mut screen, "TallerNuevoWs", "Todavía no hay repos");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn commits_that_break_the_rules() {
    let _theme = usual();
    let setup = Setup::new();
    // Las reglas piden Git 2.54: el shell de la persona usa el de las pruebas.
    let git_run = format!("exec '{}' \"$@\"", real_git().display());
    setup.computer.program("git", &git_run);
    let design = design(&setup);
    let rules = r#"{"types": ["feat", "fix", "chore"], "maxFiles": 20}"#;
    let rules_file = design.root.join(".repodeck/rules.json");
    fs::create_dir(design.root.join(".repodeck")).unwrap();
    fs::write(&rules_file, rules).unwrap();
    // Los commits de antes quedan en un segundo anterior al del agente.
    std::thread::sleep(Duration::from_millis(1100));
    let environment = setup.computer.environment();
    let mut screen = open(&ana(), Some(design.root.clone()), environment);
    start_agent(&mut screen, "Moneda en los pedidos", Some("api"));
    setup.arguments(&mut screen, "api", 1);
    start_agent(&mut screen, "Pruebas de pago", Some("web"));
    setup.order("web", "trabaja");
    start_agent(&mut screen, "Textos de la portada", Some("landing"));
    setup.order("landing", "pregunta");
    start_agent(&mut screen, "Revisar dependencias", None);
    setup.order("mi-workspace", "trabaja");
    click(&mut screen, "Abrir una terminal en el workspace");

    let api = &design.api.repo;
    put(api, "package.json", "{}\n");
    git(api, &["add", "package.json"]);
    git(api, &["commit", "-qm", "actualiza dependencias"]);
    let web = &design.web.repo;
    for n in 0..33 {
        put(web, &format!("libreria-{n}.js"), "\n");
    }
    commit(web, "chore: sube las librerías");
    git(web, &["push", "-q"]);
    setup.order("mi-workspace", "termina");
    // Lo que el otro agente haga desde ahora ya no es a la vez que esos commits.
    std::thread::sleep(Duration::from_millis(1100));

    click(
        &mut screen,
        "Moneda en los pedidos. Claude Code, sin actividad, api",
    );
    setup.order("api", DATA);
    talk(&setup, &sample(&design.root));
    setup.order("api", "permiso");
    fs::write(&rules_file, rules.replace("20", "200")).unwrap();
    click(&mut screen, "Refrescar");
    shot(&mut screen, "ReglasAvisos", "Las reglas cambiaron");
    click_part(&mut screen, "Todos los agentes");
    click(&mut screen, "Ver todos los agentes");
    shot(
        &mut screen,
        "ReglasAvisoAgente",
        "2 commits no cumplen las reglas",
    );
    click(&mut screen, "Ver commits, Revisar dependencias");
    shot(&mut screen, "ReglasCommits", "Ya se subió");
    click(&mut screen, "Deshacer 1 commit");
    shot(&mut screen, "ReglasDeshacer", "¿Deshacer 1 commit?");
}

/// El encabezado del agente en la ventana más chica, en español y en inglés: recién abierto y
/// cuando ya se sabe cuánto contexto usa.
#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn the_agent_header_in_the_smallest_window() {
    let _theme = themed();
    let setup = Setup::new();
    let design = design(&setup);
    let environment = setup.computer.environment();
    let mut screen = open(&ana(), Some(design.root), environment);
    start_agent(&mut screen, "Moneda en los pedidos", Some("api"));
    setup.arguments(&mut screen, "api", 1);
    let both = |screen: &mut Screen, name: &str, proof: &str| {
        for (language, suffix) in [("es", ""), ("en", "EN")] {
            rust_i18n::set_locale(language);
            screen.set_size([760.0, 460.0].into());
            shot(screen, &format!("{name}{suffix}"), proof);
        }
        rust_i18n::set_locale("es");
    };
    both(&mut screen, "TallerAngostoNuevo", "· claude");
    setup.order("api", DATA);
    both(&mut screen, "TallerAngosto", "42%");
    setup.order("api", "escribe a medias");
    assert!(wait(|| !setup.computer.path("orden-api").exists()));
    screen.run_steps(10);
    screen.event(egui::Event::Text("sigue con web".into()));
    screen.run_steps(3);
    screen.key_press(egui::Key::Enter);
    both(&mut screen, "TallerNoBorra", "sigue con web");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn choosing_the_agent() {
    let _theme = usual();
    let setup = Setup::new();
    install(&setup);
    let design = design(&setup);
    fs::write(design.root.join("CLAUDE.md"), "reglas").unwrap();
    let saved = saved(&design.root, Provider::Codex, "es");
    let environment = setup.computer.environment();
    let mut screen = open(&saved, Some(design.root), environment);
    let workspace = "Recomendamos Codex: es el último que usaste en este workspace.";
    shot(&mut screen, "AgentesInicio", workspace);
    click(&mut screen, "Nuevo agente");
    shot(&mut screen, "AgentesNuevo", "Codex, Recomendado");
}

/// Tres agentes que esperan, en `tienda` y en `mi-workspace`, con `plataforma` también abierto.
/// Queda a la vista el que pide permiso.
fn three_waiting(setup: &Setup) -> Screen {
    let design = design(setup);
    put(&design.api.repo, "src/pedidos/total.ts", "export {};\n");
    let platform = setup.workspace("plataforma", &["pagos"]);
    let store = setup.workspace("tienda", &["catalogo"]);
    let checkout = Remote::new(
        setup.dir.path().join("origenes/checkout"),
        store.join("checkout"),
    );
    for name in ["a.txt", "b.txt"] {
        put(&checkout.repo, name, "reintentos\n");
        commit(&checkout.repo, "feat: reintentos");
    }
    fs::write(store.join("workspace.repos"), "catalogo u\ncheckout u\n").unwrap();

    let environment = setup.computer.environment();
    let mut screen = open(&ana(), Some(store), environment);
    start_agent(&mut screen, "Reintentos del checkout", Some("checkout"));
    setup.arguments(&mut screen, "checkout", 1);
    // Un aviso sin motivo: «Te espera».
    let waits = "dice \u{1b}]7501;state=blocked:app=claude-code\u{7}";
    setup.order("checkout", waits);
    expect(&mut screen, "tienda, 1 agente te espera");
    for root in [platform, design.root.clone()] {
        setup.computer.will_pick(&root);
        click(&mut screen, "Abrir otro workspace");
        click(&mut screen, "Abrir otra carpeta");
    }
    start_agent(&mut screen, "Moneda en los pedidos", Some("api"));
    setup.arguments(&mut screen, "api", 1);
    start_agent(&mut screen, "Pruebas de pago", Some("web"));
    setup.order("web", "trabaja");
    start_agent(&mut screen, "Textos de la portada", Some("landing"));
    setup.order("landing", "pregunta");
    expect(&mut screen, "mi-workspace, 1 agente te espera");
    click_part(&mut screen, "web. feature/moneda");
    click(&mut screen, "Pruebas de pago. Claude Code, trabajando, web");
    click(
        &mut screen,
        "Moneda en los pedidos. Claude Code, sin actividad, api",
    );
    setup.order("api", DATA);
    talk(setup, &sample(&design.root));
    setup.order("api", "permiso");
    let page = design.root.join("web/app/pedidos/page.tsx");
    let page = serde_json::json!({"file_path": page, "old_string": "a", "new_string": "b"});
    setup.order("api", &asks("Edit", &page));
    expect(&mut screen, "mi-workspace, 2 agentes te esperan");
    screen
}

/// Los tableros de la paleta: en reposo, buscando, sin coincidencias y con un workspace.
#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn the_palette() {
    let _theme = usual();
    let setup = Setup::new();
    let mut screen = three_waiting(&setup);

    let mods = if cfg!(target_os = "macos") {
        egui::Modifiers::COMMAND
    } else {
        egui::Modifiers::CTRL | egui::Modifiers::SHIFT
    };
    for (name, typed, proof) in [
        ("PropuestaPaleta", "", "Lo último"),
        ("PropuestaPaletaBusqueda", "api", "Pull en api"),
        ("PropuestaPaletaVacia", "facturas", "Nada coincide"),
        ("PropuestaPaletaWorkspaces", "tienda", "Workspaces"),
    ] {
        screen.key_press_modifiers(mods, egui::Key::K);
        screen.run_steps(4);
        if !typed.is_empty() {
            screen.event(egui::Event::Text(typed.to_owned()));
            screen.run_steps(3);
        }
        shot(&mut screen, name, proof);
        screen.key_press(egui::Key::Escape);
        screen.run_steps(3);
    }
}

/// La bandeja de los que esperan.
#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn the_notices_tray() {
    let _theme = usual();
    let setup = Setup::new();
    let mut screen = three_waiting(&setup);
    click(&mut screen, "Todos los agentes, 3 agentes te esperan");
    shot(
        &mut screen,
        "PropuestaAvisoBandeja",
        "Ver todos los agentes",
    );
}

/// Los avisos en Ajustes, y cuando el sistema no los puede mostrar en cada uno.
#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn the_notices_settings() {
    let _theme = themed();
    let setup = Setup::new();
    setup.computer.set("signed-in", true);
    let design = design(&setup);
    let mut saved = ana();
    eframe::set_value(&mut saved, "recents", &vec![design.root]);
    let notices = &setup.computer.notices;
    let mut screen = open(&saved, None, setup.computer.environment());
    click(&mut screen, "Ajustes de Ana Rojas");
    let scroll = |screen: &mut Screen, erase: &str| {
        expect(screen, erase);
        screen.get_by_label(erase).scroll_to_me();
        screen.run_steps(20);
    };
    scroll(&mut screen, "Borrar mis datos de este computador");
    shot(&mut screen, "PropuestaAvisoAjustes", "Avisos del sistema");
    for (language, suffix, erase, desktop) in [
        (
            "es",
            "",
            "Borrar mis datos de este computador",
            "escritorio",
        ),
        ("en", "EN", "Delete my data from this computer", "desktop"),
    ] {
        rust_i18n::set_locale(language);
        for (system, support, proof) in [
            ("", Support::Denied, "macOS"),
            ("Linux", Support::Missing, desktop),
        ] {
            notices.set_support(support);
            screen.run_steps(3);
            scroll(&mut screen, erase);
            let name = format!("PropuestaAvisoBloqueado{system}{suffix}");
            shot(&mut screen, &name, proof);
        }
    }
    rust_i18n::set_locale("es");
}

/// El diseño con un Claude Code en `api` que ya conversó, y Codex y Antigravity listos.
fn handing() -> (Setup, super::Design, Screen) {
    let setup = Setup::new();
    install(&setup);
    let design = design(&setup);
    let environment = setup.computer.environment();
    let mut screen = open(&ana(), Some(design.root.clone()), environment);
    start_agent(&mut screen, "Moneda en los pedidos", Some("api"));
    setup.arguments(&mut screen, "api", 1);
    setup.order("api", DATA);
    talk(&setup, &sample(&design.root));
    expect(&mut screen, "Modelo Opus 5.6");
    (setup, design, screen)
}

/// Claude Code avisa que llegó a su límite y queda cortado.
fn reach_limit(setup: &Setup, screen: &mut Screen) {
    let event = serde_json::json!({
        "hook_event_name": "StopFailure",
        "error": "rate_limit",
        "last_assistant_message": "You've hit your session limit · resets 3:45pm",
    });
    setup.order("api", "trabaja");
    setup.order("api", &format!("avisa {event}"));
    let answer = setup.computer.path("respuesta-api");
    assert!(wait(|| {
        screen.step();
        answer.exists()
    }));
    // El mismo texto, en base64.
    setup.order(
        "api",
        "falla WW91J3ZlIGhpdCB5b3VyIHNlc3Npb24gbGltaXQgwrcgcmVzZXRzIDM6NDVwbQ==",
    );
    expect(screen, "Claude Code llegó a su límite");
}

/// Lo que se ve cuando el mensaje ya está armado.
const WRITTEN: &str = "Revisa que no lleve nada privado.";

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn handing_over_at_the_limit() {
    let _theme = themed();
    let (setup, _design, mut screen) = handing();
    reach_limit(&setup, &mut screen);
    shot(
        &mut screen,
        "SeguirLimite",
        "La conversación está guardada.",
    );
    for (language, suffix, proof) in [
        ("es", "", "llegó a su límite"),
        ("en", "EN", "reached its limit"),
    ] {
        rust_i18n::set_locale(language);
        screen.set_size([760.0, 460.0].into());
        shot(&mut screen, &format!("SeguirAngosto{suffix}"), proof);
    }
    rust_i18n::set_locale("es");
    screen.set_size(super::SIZE.into());
    click(&mut screen, "Seguir con otro agente");
    shot(&mut screen, "SeguirVentana", WRITTEN);
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn handing_over_from_restart() {
    let _theme = usual();
    let (setup, _design, mut screen) = handing();
    setup.order("api", "permiso");
    click(&mut screen, "Reiniciar");
    click(&mut screen, "Con otro agente");
    shot(&mut screen, "SeguirReiniciar", "Se corta:");
    click(&mut screen, "Continuar");
    shot(&mut screen, "SeguirSinLimite", WRITTEN);
    setup.order("api", "trabaja");
    shot(&mut screen, "SeguirTrabajando", "se detiene donde esté");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn handing_over_without_luck() {
    let _theme = usual();
    let (setup, _design, mut screen) = handing();
    reach_limit(&setup, &mut screen);
    setup.computer.install("codex", false);
    setup.computer.install("agy", false);
    click(&mut screen, "Seguir con otro agente");
    shot(&mut screen, "SeguirSinOtro", "hace falta otro agente listo");
    click(&mut screen, "Cancelar");
    setup.computer.install("codex", true);
    setup.computer.install("agy", true);
    fs::write(setup.computer.path("antiguo"), "").unwrap();
    click(&mut screen, "Seguir con otro agente");
    assert!(wait(|| {
        screen.step();
        on_screen(&screen).iter().any(|text| text.contains(WRITTEN))
    }));
    screen.run_steps(5);
    click(&mut screen, "Seguir con Codex");
    shot(&mut screen, "SeguirNoAbre", "No se pudo abrir Codex.");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn handing_over_from_codex() {
    let _theme = usual();
    let setup = Setup::new();
    install(&setup);
    let design = design(&setup);
    let saved = saved(&design.root, Provider::Codex, "es");
    let environment = setup.computer.environment();
    let mut screen = open(&saved, Some(design.root), environment);
    start_agent(&mut screen, "Moneda en los pedidos", Some("api"));
    opened(&mut screen, &setup, "codex", "api");
    setup.order("api", "limite");
    expect(&mut screen, "Codex llegó a su límite");
    click(&mut screen, "Seguir con otro agente");
    shot(&mut screen, "SeguirDesdeCodex", WRITTEN);
}
