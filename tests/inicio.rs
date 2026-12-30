//! El inicio en tarjetas: cómo va cada workspace y por dónde seguir.

mod comun;

use std::fs;
use std::path::PathBuf;
use std::sync::{PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

use comun::github::Computer;
use comun::inicio::{fake_claude, is_focused, save, saved_with, workspace};
use comun::taller::Setup;
use comun::{Saved, app_with, click, contents, expect, has, on_screen, wait};
use eframe::egui::{self, Key};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use repodeck::app::App;
use repodeck::core::conversations::{Conversation, Conversations};
use repodeck::core::provider::Provider;
use repodeck::ui::brand::cropped_icon;

const SIZE: [f32; 2] = [1280.0, 1000.0];

/// El idioma es uno para todo el programa: las que están en español corren juntas, y la que
/// cambia de idioma, sola.
static LANGUAGE: RwLock<()> = RwLock::new(());

fn spanish() -> RwLockReadGuard<'static, ()> {
    LANGUAGE.read().unwrap_or_else(PoisonError::into_inner)
}

fn any_language() -> RwLockWriteGuard<'static, ()> {
    LANGUAGE.write().unwrap_or_else(PoisonError::into_inner)
}

fn open(computer: &Computer, saved: &Saved) -> Harness<'static, App> {
    app_with(saved, None, SIZE, computer.environment())
}

/// El recorte sigue al PNG: si cambia su margen, el icono quedaría chico o cortado.
#[test]
fn the_icon_fills_its_box() {
    let icon = cropped_icon();
    let (last, middle) = (icon.width() - 1, icon.width() / 2);
    for (x, y) in [(middle, 0), (middle, last), (0, middle), (last, middle)] {
        assert_eq!(icon.get_pixel(x, y)[3], 255, "hay margen en {x}, {y}");
    }
}

#[test]
fn each_card_says_how_its_workspace_is() {
    let _language = spanish();
    let computer = Computer::new();
    let dir = tempfile::tempdir().unwrap();
    let full = workspace(dir.path(), "tienda", &["limpio", "api*", "falta?", "web*"]);
    let clean = workspace(dir.path(), "quieto", &["uno"]);
    let empty = workspace(dir.path(), "nuevo", &[]);
    let broken = workspace(dir.path(), "roto", &["a"]);
    fs::write(broken.join("workspace.repos"), "a u\n\n-mala u\n").unwrap();
    let bare = dir.path().join("pelada");
    fs::create_dir(&bare).unwrap();
    let gone = dir.path().join("se-fue");
    let all = [full, clean, empty, broken, bare, gone];
    let before = contents(dir.path());
    let mut saved = saved_with(&all);
    eframe::set_value(
        &mut saved,
        "profile",
        &repodeck::core::profile::Profile {
            name: "Ana".into(),
            typed: true,
            ..Default::default()
        },
    );
    let mut harness = open(&computer, &saved);
    for text in [
        "Hola, Ana. ¿En qué workspace seguimos?",
        // Las líneas y los archivos de todos sus repos, también de los que no se muestran.
        "+10 −2 líneas en 4 archivos",
        "falta, sin clonar",
        "api, main, +5 −1",
        "web, main, +5 −1",
        "Sin cambios locales",
        "uno, main, limpio",
        "Todavía sin repos",
        "Le falta la lista de sus repos",
        "No encontramos esta carpeta",
    ] {
        expect(&mut harness, text);
    }
    // Tres repos como máximo, y los que tienen algo que contar van antes.
    assert!(!has(&harness, "limpio, main, limpio"));
    assert!(
        harness
            .query_all_by_label_contains("tiene un error en la línea 3")
            .count()
            > 0
    );
    // Leer no cambia nada.
    assert_eq!(contents(dir.path()), before);

    // Al volver a la ventana se lee de nuevo.
    fs::write(all[1].join("uno/otro.txt"), "x\n").unwrap();
    harness.event(egui::Event::WindowFocused(true));
    expect(&mut harness, "uno, main, +1 −0");
}

#[test]
fn a_card_opens_its_workspace_with_or_without_claude() {
    let _language = spanish();
    let computer = Computer::new();
    let args = fake_claude(&computer);
    let dir = tempfile::tempdir().unwrap();
    let one = workspace(dir.path(), "uno", &["api"]);
    let two = workspace(dir.path(), "dos", &["web"]);
    let mut saved = saved_with(&[one.clone(), two.clone()]);
    let mut harness = open(&computer, &saved);
    harness
        .get_all_by_label("Abrir con Claude")
        .next()
        .unwrap()
        .click();
    assert!(wait(|| {
        harness.step();
        args.exists()
    }));
    // Parte en la raíz y sin pedido.
    let arguments = fs::read_to_string(&args).unwrap();
    assert!(!arguments.lines().any(|line| line == "--"), "{arguments}");

    click(&mut harness, "RepoDeck");
    expect(&mut harness, "Ir");
    // Abrir uno que ya está abierto lleva a su pestaña.
    click(&mut harness, "Ir");
    assert!(!has(&harness, "Abrir otra carpeta"));
    save(&mut harness, &mut saved);
    let recents: Vec<PathBuf> = eframe::get_value(&saved, "recents").unwrap();
    assert_eq!(recents, [one, two]);
}

#[test]
fn a_card_is_removed_with_the_keyboard_and_the_folder_stays() {
    let _language = spanish();
    let computer = Computer::new();
    let dir = tempfile::tempdir().unwrap();
    let one = workspace(dir.path(), "uno", &["api"]);
    let mut saved = saved_with(std::slice::from_ref(&one));
    let mut harness = open(&computer, &saved);
    expect(&mut harness, "api, main, limpio");
    let before = contents(&one);

    harness.get_by_label("Más opciones").focus();
    harness.run_steps(2);
    harness.key_press(Key::Enter);
    expect(&mut harness, "Quitar de recientes");
    harness.key_press(Key::Escape);
    harness.run_steps(3);
    assert!(is_focused(&mut harness, "Más opciones"));

    harness.key_press(Key::Enter);
    assert!(is_focused(&mut harness, "Quitar de recientes"));
    harness.key_press(Key::Enter);
    expect(&mut harness, "Armemos tu primer workspace");
    assert_eq!(contents(&one), before);
    save(&mut harness, &mut saved);
    assert!(!saved.dump().contains("uno"), "{}", saved.dump());
}

/// Quitar no deja el teclado perdido: pasa a la tarjeta que ocupa el lugar.
#[test]
fn removing_a_card_leaves_the_keyboard_on_the_one_that_takes_its_place() {
    let _language = spanish();
    let computer = Computer::new();
    let dir = tempfile::tempdir().unwrap();
    let one = workspace(dir.path(), "uno", &["api"]);
    let gone = dir.path().join("se-fue");
    let two = workspace(dir.path(), "dos", &["web"]);
    let mut saved = saved_with(&[one, gone, two.clone()]);
    let mut harness = open(&computer, &saved);
    expect(&mut harness, "api, main, limpio");
    expect(&mut harness, "web, main, limpio");
    expect(&mut harness, "No encontramos esta carpeta");

    // La primera: sigue la que no está, en su botón principal y no en «Quitar».
    harness
        .get_all_by_label("Más opciones")
        .next()
        .unwrap()
        .focus();
    harness.run_steps(2);
    harness.key_press(Key::Enter);
    assert!(is_focused(&mut harness, "Quitar de recientes"));
    harness.key_press(Key::Enter);
    assert!(is_focused(&mut harness, "Buscarla"));

    // «Quitar» con el teclado: queda en la siguiente.
    harness.key_press(Key::Tab);
    assert!(is_focused(&mut harness, "Quitar"));
    harness.key_press(Key::Enter);
    assert!(is_focused(&mut harness, "Abrir"));
    save(&mut harness, &mut saved);
    let recents: Vec<PathBuf> = eframe::get_value(&saved, "recents").unwrap();
    assert_eq!(recents, [two]);

    // La última: queda en la primera manera de tener otra.
    harness.key_press(Key::Tab);
    assert!(is_focused(&mut harness, "Más opciones"));
    harness.key_press(Key::Enter);
    assert!(is_focused(&mut harness, "Quitar de recientes"));
    harness.key_press(Key::Enter);
    expect(&mut harness, "Armemos tu primer workspace");
    assert!(is_focused(&mut harness, "Elegir repos de GitHub"));
}

#[test]
fn a_moved_folder_is_found_again_and_keeps_its_place() {
    let _language = spanish();
    let computer = Computer::new();
    let dir = tempfile::tempdir().unwrap();
    let one = workspace(dir.path(), "uno", &["api"]);
    let two = workspace(dir.path(), "dos", &["web"]);
    let mut saved = saved_with(&[one.clone(), two.clone()]);
    eframe::set_value(
        &mut saved,
        "opened",
        &std::collections::BTreeMap::from([(two.clone(), 1_000_000_000_u64)]),
    );
    let moved = two.with_file_name("movido");
    fs::rename(&two, &moved).unwrap();
    let mut harness = open(&computer, &saved);
    expect(&mut harness, "No encontramos esta carpeta");
    computer.will_pick(&moved);
    click(&mut harness, "Buscarla");
    expect(&mut harness, "web, main, limpio");
    save(&mut harness, &mut saved);
    let recents: Vec<PathBuf> = eframe::get_value(&saved, "recents").unwrap();
    assert_eq!(recents, [one, moved.clone()]);
    assert!(saved.dump().contains("1000000000"), "conserva su fecha");

    // Si vuelve sola, por ejemplo al conectar un disco, la tarjeta se arregla.
    fs::rename(&moved, moved.with_file_name("lejos")).unwrap();
    harness.event(egui::Event::WindowFocused(true));
    expect(&mut harness, "No encontramos esta carpeta");
    fs::rename(moved.with_file_name("lejos"), &moved).unwrap();
    harness.event(egui::Event::WindowFocused(true));
    expect(&mut harness, "web, main, limpio");
}

#[test]
fn a_folder_that_is_not_a_workspace_is_explained_and_can_become_one() {
    let _language = spanish();
    let computer = Computer::new();
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().canonicalize().unwrap().join("descargas");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("mio.txt"), "mío").unwrap();
    let mut saved = Saved::with_language("es");
    let mut harness = open(&computer, &saved);
    // Sin workspaces, el inicio ofrece las tres maneras de tener el primero.
    for text in [
        "Armemos tu primer workspace",
        "Desde GitHub",
        "En una carpeta",
    ] {
        expect(&mut harness, text);
    }
    assert!(!has(&harness, "Abrir otra carpeta"));
    computer.will_pick(&folder);
    click(&mut harness, "Abrir carpeta");
    expect(
        &mut harness,
        "La carpeta «descargas» todavía no es un workspace",
    );
    assert!(!folder.join("workspace.repos").exists());
    click(&mut harness, "Convertirla en workspace");
    expect(&mut harness, "¿En qué trabajamos?");
    assert!(folder.join("workspace.repos").is_file());
    assert_eq!(fs::read_to_string(folder.join("mio.txt")).unwrap(), "mío");
    save(&mut harness, &mut saved);
    assert!(saved.dump().contains("descargas"));
}

#[test]
fn the_folder_of_all_workspaces_asks_for_one_inside() {
    let _language = spanish();
    let computer = Computer::new();
    let dir = tempfile::tempdir().unwrap();
    let all = dir.path().canonicalize().unwrap();
    let mut saved = Saved::with_language("es");
    eframe::set_value(&mut saved, "workspaces_folder", &all.display().to_string());
    let mut harness = open(&computer, &saved);
    computer.will_pick(&all);
    click(&mut harness, "Usar una carpeta");
    expect(&mut harness, "Cada workspace necesita su carpeta");
    assert_eq!(fs::read_dir(&all).unwrap().count(), 0, "no escribe nada");
    harness
        .get_by_role(egui::accesskit::Role::TextInput)
        .focus();
    harness.run_steps(2);
    harness
        .get_by_role(egui::accesskit::Role::TextInput)
        .type_text("mi-tienda");
    harness.run_steps(3);
    click(&mut harness, "Crear carpeta");
    expect(&mut harness, "¿En qué trabajamos?");
    assert!(all.join("mi-tienda/workspace.repos").is_file());
    assert!(!all.join("workspace.repos").exists());
}

const EMAIL: &str = "persona@example.com";

/// Un agente de mentira. Tiene sesión si existe `in-<programa>`, y al preguntarle escribe el correo
/// de la cuenta. Su inicio de sesión espera una línea: con `mal` termina con error.
fn fake_agent(computer: &Computer, program: &str, login: &str, version: &str) {
    let root = computer.path("").display().to_string();
    let text = r#"
case "$*" in
--version) while [ -e ROOTlento-PROGRAM ]; do sleep 0.03; done; echo 'VERSION' ;;
'LOGIN --status'|'LOGIN status') echo EMAIL; echo asked >> ROOTasked-PROGRAM
    [ -e ROOTraro-PROGRAM ] && exit 3; [ -e ROOTin-PROGRAM ] ;;
'LOGIN') echo "$*" >> ROOTlogin-PROGRAM
    read -r answer
    [ "$answer" = mal ] && { echo 'cuenta rechazada'; touch ROOTfailed-PROGRAM; exit 3; }
    touch ROOTin-PROGRAM ;;
*) exit 2 ;;
esac"#;
    let text = text
        .replace("ROOT", &root)
        .replace("PROGRAM", program)
        .replace("VERSION", version)
        .replace("LOGIN", login)
        .replace("EMAIL", EMAIL);
    computer.program(program, &text);
}

/// El inicio de Ana, con Ajustes abierto.
fn open_agents(computer: &Computer, code: &str) -> (Harness<'static, App>, Saved) {
    let mut saved = Saved::with_language(code);
    let profile = repodeck::core::profile::Profile {
        name: "Ana".into(),
        typed: true,
        ..Default::default()
    };
    eframe::set_value(&mut saved, "profile", &profile);
    let mut harness = open(computer, &saved);
    let settings = match code {
        "es" => "Ajustes de Ana",
        _ => "Settings for Ana",
    };
    click(&mut harness, settings);
    (harness, saved)
}

/// Cuántas veces se le preguntó por la sesión.
fn asked(computer: &Computer, program: &str) -> usize {
    let asked = fs::read_to_string(computer.path(&format!("asked-{program}")));
    asked.map_or(0, |text| text.lines().count())
}

fn gone(harness: &mut Harness<'_, App>, label: &str) {
    let gone = wait(|| {
        harness.step();
        !has(harness, label)
    });
    assert!(gone, "sigue «{label}» en {:#?}", on_screen(harness));
}

fn type_line(harness: &mut Harness<'_, App>, text: &str) {
    harness.run_steps(3);
    harness.event(egui::Event::Text(text.to_owned()));
    harness.key_press(Key::Enter);
    harness.run_steps(2);
}

#[test]
fn agentes_los_cinco_estados_se_leen_en_los_dos_idiomas() {
    let _language = any_language();
    let texts = [
        [
            "es",
            "Comprobando",
            "Listo",
            "No está instalado",
            "Sin sesión",
            "No se pudo comprobar: terminó con el código 3.",
            "Tienes la 0.150.0. Desde la 0.180.0 te mostramos su estado.",
            "Cómo instalarlo: Codex",
            "Iniciar sesión: Antigravity",
            "Volver a revisar: Antigravity",
            "Cómo actualizarlo: Codex",
        ],
        [
            "en",
            "Checking",
            "Ready",
            "Not installed",
            "Not signed in",
            "Couldn't check: it ended with code 3.",
            "You have 0.150.0. From 0.180.0 on, we show its state.",
            "How to install: Codex",
            "Sign in: Antigravity",
            "Check again: Antigravity",
            "How to update: Codex",
        ],
    ];
    for [
        code,
        checking,
        ready,
        missing,
        out,
        unknown,
        old,
        install,
        sign_in,
        again,
        update,
    ] in texts
    {
        let computer = Computer::new();
        fake_agent(&computer, "claude", "auth", "2.1.0");
        fake_agent(&computer, "agy", "login", "1.6.4");
        computer.set("in-claude", true);
        computer.set("lento-claude", true);
        let (mut harness, _) = open_agents(&computer, code);
        for text in [checking, missing, out, install, sign_in] {
            expect(&mut harness, text);
        }
        computer.set("lento-claude", false);
        expect(&mut harness, ready);

        // Se instala uno antiguo, y el otro deja de poder comprobarse.
        fake_agent(&computer, "codex", "login", "codex-cli 0.150.0");
        computer.set("in-codex", true);
        computer.set("raro-agy", true);
        harness.event(egui::Event::WindowFocused(true));
        for text in [old, update, unknown, again] {
            expect(&mut harness, text);
        }
        computer.set("raro-agy", false);
        computer.set("in-agy", true);
        click(&mut harness, again);
        gone(&mut harness, unknown);
        gone(&mut harness, again);
    }
}

#[test]
fn agentes_iniciar_sesion_abre_el_programa_de_cada_uno_y_al_terminar_queda_listo() {
    let _language = spanish();
    for (program, login, version, name, command) in [
        ("claude", "auth", "2.1.0", "Claude Code", "auth login"),
        ("codex", "login", "codex-cli 0.180.0", "Codex", "login"),
        ("agy", "login", "1.6.4", "Antigravity", "login"),
    ] {
        let computer = Computer::new();
        fake_agent(&computer, program, login, version);
        // El comando de Claude Code para iniciar sesión es `auth login`.
        if program == "claude" {
            let path = computer.path("bin/claude");
            let text = fs::read_to_string(&path).unwrap();
            let text = text.replace("'auth') echo", "'auth login') echo");
            fs::write(path, text).unwrap();
        }
        let (mut harness, _) = open_agents(&computer, "es");
        let button = format!("Iniciar sesión: {name}");
        click(&mut harness, &button);
        expect(&mut harness, &format!("Iniciar sesión en {name}"));
        expect(
            &mut harness,
            "Es el inicio del propio programa. RepoDeck no ve ni guarda tu cuenta.",
        );
        let log = computer.path(&format!("login-{program}"));
        assert!(wait(|| log.exists()), "no se abrió {program}");
        assert_eq!(fs::read_to_string(&log).unwrap().trim(), command);
        type_line(&mut harness, "bien");
        // Vuelve solo a Ajustes.
        expect(&mut harness, "Tu nombre");
        gone(&mut harness, &button);
    }
}

#[test]
fn agentes_un_inicio_que_falla_queda_a_la_vista_y_volver_comprueba() {
    let _language = spanish();
    let computer = Computer::new();
    fake_agent(&computer, "agy", "login", "1.6.4");
    let (mut harness, _) = open_agents(&computer, "es");
    expect(&mut harness, "Iniciar sesión: Antigravity");
    // Lo escrito sin guardar sigue al volver.
    let name = |harness: &Harness<'_, App>| {
        let field = harness.get_by_role_and_label(egui::accesskit::Role::TextInput, "Tu nombre");
        field.value().unwrap_or_default()
    };
    harness
        .get_by_role_and_label(egui::accesskit::Role::TextInput, "Tu nombre")
        .focus();
    harness.run_steps(2);
    harness
        .get_by_role_and_label(egui::accesskit::Role::TextInput, "Tu nombre")
        .type_text(" María");
    harness.run_steps(3);

    click(&mut harness, "Iniciar sesión: Antigravity");
    type_line(&mut harness, "mal");
    let failed = computer.path("failed-agy");
    assert!(wait(|| failed.exists()));
    std::thread::sleep(std::time::Duration::from_millis(300));
    harness.run_steps(5);
    assert!(has(&harness, "Volver a Ajustes"));
    assert!(!has(&harness, "Tu nombre"));

    let before = asked(&computer, "agy");
    computer.set("in-agy", true);
    click(&mut harness, "Volver a Ajustes");
    expect(&mut harness, "Tu nombre");
    gone(&mut harness, "Iniciar sesión: Antigravity");
    assert!(asked(&computer, "agy") > before);
    assert!(name(&harness).contains("María"), "{}", name(&harness));
}

#[test]
fn agentes_al_volver_a_la_ventana_se_comprueba_de_nuevo() {
    let _language = spanish();
    let computer = Computer::new();
    fake_agent(&computer, "agy", "login", "1.6.4");
    let (mut harness, _) = open_agents(&computer, "es");
    expect(&mut harness, "Sin sesión");
    computer.set("in-agy", true);
    harness.event(egui::Event::WindowFocused(true));
    gone(&mut harness, "Sin sesión");
}

#[test]
fn agentes_nada_de_la_cuenta_se_muestra_ni_se_guarda() {
    let _language = spanish();
    let computer = Computer::new();
    fake_agent(&computer, "claude", "auth", "2.1.0");
    fake_agent(&computer, "agy", "login", "1.6.4");
    computer.set("in-claude", true);
    let (mut harness, mut saved) = open_agents(&computer, "es");
    expect(&mut harness, "Sin sesión");
    expect(&mut harness, "Listo");
    assert!(asked(&computer, "agy") > 0);
    let shown = on_screen(&harness);
    assert!(!shown.iter().any(|text| text.contains(EMAIL)), "{shown:#?}");
    click(&mut harness, "Guardar");
    save(&mut harness, &mut saved);
    assert!(!saved.dump().contains(EMAIL), "{}", saved.dump());
    let data = computer.path("datos");
    if data.exists() {
        for (path, content) in contents(&data) {
            let content = String::from_utf8_lossy(&content).into_owned();
            assert!(!content.contains(EMAIL), "{}", path.display());
        }
    }
}

#[test]
fn agentes_al_cerrar_ajustes_vuelve_nuevo_agente_con_el_pedido() {
    const NOTE: &str = "Puedes dejar el pedido vacío y escribirlo en la sesión.";
    let _language = spanish();
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    click(&mut harness, "Nuevo agente");
    expect(&mut harness, NOTE);
    harness.run_steps(3);
    let prompt = |harness: &Harness<'_, App>| {
        let fields = harness.get_all_by_role(egui::accesskit::Role::MultilineTextInput);
        let field = fields.last().unwrap();
        (field.value().unwrap_or_default(), field.is_focused())
    };
    harness
        .get_all_by_role(egui::accesskit::Role::MultilineTextInput)
        .last()
        .unwrap()
        .type_text("Agrega la moneda");
    harness.run_steps(3);
    expect(&mut harness, "Instala Codex y Antigravity para usarlos.");
    harness
        .get_all_by_label("Abrir Ajustes")
        .last()
        .unwrap()
        .click();
    expect(&mut harness, "Tu nombre");
    gone(&mut harness, NOTE);
    // La ventana de abajo no recibe el teclado.
    harness.key_press_modifiers(egui::Modifiers::COMMAND, Key::Enter);
    harness.run_steps(5);
    assert!(!setup.computer.path("args-ws").exists(), "abrió un agente");

    harness.key_press(Key::Escape);
    expect(&mut harness, NOTE);
    harness.run_steps(3);
    assert!(!has(&harness, "Tu nombre"));
    assert_eq!(prompt(&harness), ("Agrega la moneda".to_owned(), true));
}

#[test]
fn without_claude_code_its_buttons_say_so_instead_of_opening() {
    let _language = spanish();
    let computer = Computer::new();
    computer.install("claude", false);
    computer.program("codex", "exit 0");
    let dir = tempfile::tempdir().unwrap();
    let root = workspace(dir.path(), "uno", &["api"]);
    let mut saved = saved_with(std::slice::from_ref(&root));
    let conversation = Conversation {
        id: "vieja".into(),
        title: "Moneda".into(),
        workspace: root.clone(),
        folder: root,
        branch: None,
        date: 0,
        provider: Provider::Claude,
    };
    let mut conversations = Conversations::default();
    conversations.note(conversation);
    conversations.save(&mut saved);
    let mut harness = open(&computer, &saved);
    // Ajustes muestra cuándo ya se sabe qué hay instalado.
    click(&mut harness, "Ajustes");
    expect(&mut harness, "Cómo instalarlo: Claude Code");
    click(&mut harness, "Cancelar");

    let title = "Esto funciona con Claude Code";
    let why =
        "Esto usa Claude Code, y no está instalado. Lo demás funciona con el agente que tienes.";
    click(&mut harness, "Abrir con Claude");
    expect(&mut harness, why);
    click(&mut harness, "Volver");
    assert!(!has(&harness, title));
    click(&mut harness, "Retomar");
    expect(&mut harness, title);

    // Instalado desde fuera, al volver ya no hay nada que decir.
    computer.install("claude", true);
    harness.event(egui::Event::WindowFocused(true));
    assert!(wait(|| {
        harness.step();
        !has(&harness, title)
    }));
    // No se abrió ni se retomó ninguna conversación.
    let calls = computer.calls();
    assert!(
        !calls.contains("--session-id") && !calls.contains("--resume"),
        "{calls}"
    );
}
