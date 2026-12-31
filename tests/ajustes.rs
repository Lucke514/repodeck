//! Ajustes y «Borrar mis datos de este computador».

mod comun;

use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use comun::github::Computer;
use comun::inicio::{fake_claude, is_focused, save, saved_with, workspace};
use comun::taller::Setup;
use comun::{Saved, app_with, click, contents, expect, has, reach, start_agent, wait};
use eframe::egui::{self, Key, accesskit::Role};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use repodeck::app::{App, Environment};
use repodeck::core::profile::Profile;
use repodeck::services::accepted_rules::AcceptedRules;
use repodeck::services::guard::Guard;
use repodeck::services::notices::Support;

const SIZE: [f32; 2] = [1280.0, 1000.0];
const DELETE: &str = "Borrar mis datos de este computador";
/// Todo lo que la app guarda de la persona.
const KEYS: [&str; 12] = [
    "recents",
    "opened",
    "language",
    "theme",
    "workspaces_folder",
    "profile",
    "welcomed",
    "reviewed_scripts",
    "conversations",
    "agent_conversations",
    "notices_waiting",
    "notices_ended",
];

/// El idioma y el tema son uno para todo el programa: estas pruebas corren de a una.
fn one_at_a_time() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

fn open(saved: &Saved, environment: Environment) -> Harness<'static, App> {
    app_with(saved, None, SIZE, environment)
}

fn person(recents: &[PathBuf]) -> Saved {
    let mut saved = saved_with(recents);
    let profile = Profile {
        name: "Ana".into(),
        typed: true,
        login: Some("ana".into()),
        photo: None,
    };
    eframe::set_value(&mut saved, "profile", &profile);
    eframe::set_value(&mut saved, "theme", &"Nord");
    saved
}

fn type_name(harness: &mut Harness<'_, App>, text: &str) {
    expect(harness, "Tu nombre");
    let field = harness.get_by_role_and_label(Role::TextInput, "Tu nombre");
    field.focus();
    harness.run_steps(2);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, Key::A);
    harness.run_steps(2);
    let field = harness.get_by_role_and_label(Role::TextInput, "Tu nombre");
    field.type_text(text);
    harness.run_steps(3);
}

#[test]
fn saving_changes_the_greeting_and_cancelling_leaves_everything() {
    let _lock = one_at_a_time();
    let computer = Computer::new();
    let mut saved = person(&[]);
    let mut harness = open(&saved, computer.environment());
    click(&mut harness, "Ajustes de Ana");
    type_name(&mut harness, "Anita");
    click(&mut harness, "English");
    expect(&mut harness, "Your name");
    click(&mut harness, "Cancel");
    expect(&mut harness, "Hola, Ana. Armemos tu primer workspace");

    click(&mut harness, "Ajustes de Ana");
    type_name(&mut harness, "Ana María");
    click(&mut harness, "Guardar");
    expect(&mut harness, "Hola, Ana María. Armemos tu primer workspace");
    assert!(is_focused(&mut harness, "Ajustes de Ana María"));
    save(&mut harness, &mut saved);
    assert!(saved.dump().contains("Ana María"));
}

#[test]
fn a_new_folder_holds_from_then_on_and_a_bad_one_cannot_be_saved() {
    let _lock = one_at_a_time();
    let computer = Computer::new();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("archivo.txt");
    fs::write(&file, "").unwrap();
    let mut saved = person(&[]);
    let mut harness = open(&saved, computer.environment());
    click(&mut harness, "Ajustes de Ana");
    computer.will_pick(&file);
    click(&mut harness, "Cambiar carpeta");
    expect(&mut harness, "Esto es un archivo. Elige una carpeta.");
    let save_button = harness.get_by_role_and_label(Role::Button, "Guardar");
    assert!(save_button.accesskit_node().is_disabled());
    computer.will_pick(dir.path());
    click(&mut harness, "Cambiar carpeta");
    click(&mut harness, "Guardar");
    save(&mut harness, &mut saved);
    let folder: String = eframe::get_value(&saved, "workspaces_folder").unwrap();
    assert_eq!(folder, dir.path().display().to_string());
}

#[test]
fn settings_open_over_the_work_screen_from_the_profile_card() {
    let _lock = one_at_a_time();
    let computer = Computer::signed_in();
    let dir = tempfile::tempdir().unwrap();
    let root = workspace(dir.path(), "uno", &["api"]);
    let saved = person(&[]);
    let mut harness = app_with(&saved, Some(root), SIZE, computer.environment());
    click(&mut harness, "@ana");
    click(&mut harness, "Ajustes");
    expect(&mut harness, "@ana en GitHub");
    expect(
        &mut harness,
        concat!("RepoDeck ", env!("CARGO_PKG_VERSION")),
    );
    harness.key_press(Key::Escape);
    harness.run_steps(3);
    assert!(!has(&harness, DELETE));
    assert!(has(&harness, "¿En qué trabajamos?"), "vuelve donde estaba");
}

/// Ajustes abierto desde la tarjeta del perfil: al cerrar, el teclado vuelve a quien la abre.
#[test]
fn closing_settings_from_the_profile_card_returns_the_keyboard_to_the_profile() {
    let _lock = one_at_a_time();
    let computer = Computer::signed_in();
    let dir = tempfile::tempdir().unwrap();
    let root = workspace(dir.path(), "uno", &["api"]);
    let saved = person(&[]);
    let mut harness = app_with(&saved, Some(root), SIZE, computer.environment());
    expect(&mut harness, "@ana");
    for close in ["Escape", "Cancelar", "Guardar"] {
        harness.get_by_role_and_label(Role::Button, "@ana").focus();
        harness.run_steps(2);
        harness.key_press(Key::Enter);
        expect(&mut harness, "Ajustes");
        harness
            .get_by_role_and_label(Role::Button, "Ajustes")
            .focus();
        harness.run_steps(2);
        harness.key_press(Key::Enter);
        expect(&mut harness, "@ana en GitHub");
        if close == "Escape" {
            harness.key_press(Key::Escape);
        } else {
            click(&mut harness, close);
        }
        assert!(is_focused(&mut harness, "@ana"), "{close}");
    }
}

#[test]
fn deleting_asks_first_and_then_nothing_of_the_person_is_left() {
    let _lock = one_at_a_time();
    let computer = Computer::new();
    let dir = tempfile::tempdir().unwrap();
    let root = workspace(dir.path(), "uno", &["api"]);
    let before = contents(&root);
    let mut saved = person(std::slice::from_ref(&root));
    for key in ["notices_waiting", "notices_ended"] {
        eframe::set_value(&mut saved, key, &false);
    }
    let accepted = AcceptedRules::new(dir.path().join("datos"));
    accepted.set_language("es").unwrap();
    let mut environment = computer.environment();
    environment.data_file = Some(dir.path().join("datos/app.ron"));
    environment.guard = Guard::new("repodeck", dir.path().join("datos"), None);
    let mut harness = open(&saved, environment);
    click(&mut harness, "Ajustes de Ana");
    reach(&mut harness, DELETE);
    expect(&mut harness, "¿Borrar tus datos de este computador?");
    for text in ["Se borra", "No se toca", "Después vuelves a la bienvenida."] {
        expect(&mut harness, text);
    }
    click(&mut harness, "Cancelar");
    assert!(is_focused(&mut harness, DELETE));
    save(&mut harness, &mut saved);
    assert!(saved.dump().contains("ana") && saved.dump().contains("Nord"));
    assert!(accepted.path().exists());

    reach(&mut harness, DELETE);
    click(&mut harness, "Borrar mis datos");
    // Vuelve la bienvenida, con el idioma del equipo.
    assert!(wait(|| {
        harness.step();
        has(&harness, "Empezar") || has(&harness, "Get started")
    }));
    save(&mut harness, &mut saved);
    for key in KEYS {
        let left = eframe::Storage::get_string(&saved, key);
        assert_eq!(left, None, "{key}");
    }
    assert!(!accepted.path().exists());
    assert_eq!(contents(&root), before);
}

#[test]
fn a_working_agent_is_named_before_deleting() {
    let _lock = one_at_a_time();
    let computer = Computer::new();
    let args = fake_claude(&computer);
    let dir = tempfile::tempdir().unwrap();
    let root = workspace(dir.path(), "uno", &["api"]);
    let mut saved = person(&[root]);
    let mut harness = open(&saved, computer.environment());
    click(&mut harness, "Abrir con Claude");
    assert!(wait(|| {
        harness.step();
        args.exists()
            && harness
                .query_all_by_label_contains("Claude Code, trabajando")
                .count()
                > 0
    }));
    click(&mut harness, "RepoDeck");
    click(&mut harness, "Ajustes de Ana");
    reach(&mut harness, DELETE);
    click(&mut harness, "Borrar mis datos");
    expect(&mut harness, "Hay 1 agente sin terminar");
    click(&mut harness, "Seguir trabajando");
    save(&mut harness, &mut saved);
    assert!(saved.dump().contains("Nord"), "no se borró nada");
    assert!(has(&harness, "Ir"), "el agente sigue");

    click(&mut harness, "Ajustes de Ana");
    reach(&mut harness, DELETE);
    click(&mut harness, "Borrar mis datos");
    click(&mut harness, "Detener y cerrar");
    assert!(wait(|| {
        harness.step();
        has(&harness, "Empezar") || has(&harness, "Get started")
    }));
}

#[test]
fn what_could_not_be_deleted_is_said() {
    let _lock = one_at_a_time();
    let computer = Computer::new();
    let dir = tempfile::tempdir().unwrap();
    // Como si el archivo de datos no se hubiera podido escribir de nuevo.
    let data = dir.path().join("app.ron");
    fs::write(&data, r#"{"profile":"(name:\"Ana\")","recents":"[]"}"#).unwrap();
    let mut environment = computer.environment();
    environment.data_file = Some(data);
    let mut harness = open(&person(&[]), environment);
    click(&mut harness, "Ajustes de Ana");
    reach(&mut harness, DELETE);
    click(&mut harness, "Borrar mis datos");
    assert!(wait(|| {
        harness.step();
        harness
            .query_all_by_label_contains("recents, profile")
            .count()
            > 0
    }));
}

/// Cómo está marcado el interruptor o una casilla.
fn is_on(harness: &Harness<'_, App>, role: Role, label: &str) -> bool {
    let node = harness.get_by_role_and_label(role, label);
    node.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
}

/// El interruptor y las dos casillas.
fn notices(harness: &Harness<'_, App>) -> [bool; 3] {
    [
        is_on(harness, Role::Switch, "Avisos del sistema"),
        is_on(harness, Role::CheckBox, "Cuando me esperan"),
        is_on(harness, Role::CheckBox, "Cuando terminan"),
    ]
}

/// Con el teclado: el control toma el foco y se pulsa.
fn press_on(harness: &mut Harness<'_, App>, role: Role, label: &str, key: Key) {
    harness.get_by_role_and_label(role, label).focus();
    harness.run_steps(2);
    harness.key_press(key);
    harness.run_steps(3);
}

#[test]
fn the_notices_start_on_and_what_is_chosen_holds_from_saving() {
    let _lock = one_at_a_time();
    let computer = Computer::new();
    let mut saved = person(&[]);
    let mut harness = open(&saved, computer.environment());
    let settings = "Ajustes de Ana";
    click(&mut harness, settings);
    expect(&mut harness, "Cuando RepoDeck está en segundo plano.");
    expect(&mut harness, "Activados");
    assert_eq!(notices(&harness), [true, true, true]);

    // Cancelar no cambia nada.
    press_on(&mut harness, Role::CheckBox, "Cuando terminan", Key::Space);
    assert_eq!(notices(&harness), [true, true, false]);
    click(&mut harness, "Cancelar");
    save(&mut harness, &mut saved);
    for key in ["notices_waiting", "notices_ended"] {
        assert_eq!(eframe::Storage::get_string(&saved, key), None, "{key}");
    }

    click(&mut harness, settings);
    assert_eq!(notices(&harness), [true, true, true]);
    press_on(&mut harness, Role::CheckBox, "Cuando terminan", Key::Enter);
    click(&mut harness, "Guardar");
    save(&mut harness, &mut saved);
    // Se conserva al cerrar la app.
    let mut harness = open(&saved, computer.environment());
    click(&mut harness, settings);
    assert_eq!(notices(&harness), [true, true, false]);

    // El interruptor apaga los dos, y los vuelve a encender.
    press_on(&mut harness, Role::Switch, "Avisos del sistema", Key::Space);
    expect(&mut harness, "Desactivados");
    assert_eq!(notices(&harness), [false, false, false]);
    press_on(&mut harness, Role::Switch, "Avisos del sistema", Key::Space);
    assert_eq!(notices(&harness), [true, true, true]);
    press_on(
        &mut harness,
        Role::CheckBox,
        "Cuando me esperan",
        Key::Space,
    );
    assert_eq!(notices(&harness), [true, false, true]);
    click(&mut harness, "Guardar");
    save(&mut harness, &mut saved);
    let kept = |key| eframe::get_value::<bool>(&saved, key);
    assert_eq!(kept("notices_waiting"), Some(false));
    assert_eq!(kept("notices_ended"), Some(true));
}

#[test]
fn settings_say_when_the_system_cannot_show_the_notices() {
    let _lock = one_at_a_time();
    let computer = Computer::new();
    let spanish = [
        "Ajustes",
        "Avisos del sistema",
        "macOS no permite los avisos de RepoDeck.",
        "Para permitirlos, abre Configuración del Sistema, Notificaciones, RepoDeck y activa \
         «Permitir notificaciones».",
        "Este escritorio no tiene un servicio de notificaciones.",
        "Para recibirlos, instala o activa uno. La bandeja y los números de las pestañas siguen \
         funcionando.",
    ];
    let english = [
        "Settings",
        "System notifications",
        "macOS doesn't allow RepoDeck notifications.",
        "To allow them, open System Settings, Notifications, RepoDeck and turn on \
         “Allow notifications”.",
        "This desktop has no notification service.",
        "To get them, install or turn one on. The tray and the tab numbers keep working.",
    ];
    for (language, texts) in [("es", spanish), ("en", english)] {
        let [settings, switch, denied, allow, missing, install] = texts;
        computer.notices.set_support(Support::Ready);
        let saved = Saved::with_language(language);
        let mut harness = open(&saved, computer.environment());
        click(&mut harness, settings);
        expect(&mut harness, switch);
        for support in [Support::Unknown, Support::Ready, Support::NoClicks] {
            computer.notices.set_support(support);
            harness.run_steps(3);
            assert!(!has(&harness, denied) && !has(&harness, missing));
        }
        for (support, title, how) in [
            (Support::Denied, denied, allow),
            (Support::Missing, missing, install),
        ] {
            computer.notices.set_support(support);
            expect(&mut harness, title);
            expect(&mut harness, how);
            // Apagados, no hay nada que decir.
            press_on(&mut harness, Role::Switch, switch, Key::Space);
            assert!(!has(&harness, title) && !has(&harness, how));
            press_on(&mut harness, Role::Switch, switch, Key::Space);
            assert!(has(&harness, title));
        }
    }
}

#[test]
fn the_permission_is_read_again_on_opening_settings_and_on_coming_back() {
    let _lock = one_at_a_time();
    let computer = Computer::new();
    let mut harness = open(&person(&[]), computer.environment());
    expect(&mut harness, "Ajustes de Ana");
    let before = computer.notices.rechecked();
    click(&mut harness, "Ajustes de Ana");
    assert_eq!(computer.notices.rechecked(), before + 1);
    harness.event(egui::Event::WindowFocused(true));
    harness.run_steps(3);
    assert_eq!(computer.notices.rechecked(), before + 2);
}

#[test]
fn once_saved_off_no_more_notices_arrive() {
    let _lock = one_at_a_time();
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open_with(&person(&[]), &root);
    start_agent(&mut harness, "Moneda", Some("api"));
    expect(&mut harness, "Moneda. Claude Code, sin actividad, api");
    harness.input_mut().focused = false;
    setup.order("api", "permiso");
    let arrived = wait(|| {
        harness.step();
        !setup.computer.notices.up().is_empty()
    });
    assert!(arrived);

    click(&mut harness, "@ana");
    click(&mut harness, "Ajustes");
    expect(&mut harness, "Activados");
    press_on(&mut harness, Role::Switch, "Avisos del sistema", Key::Space);
    harness.get_by_label("Guardar").scroll_to_me();
    harness.run_steps(20);
    click(&mut harness, "Guardar");
    assert!(!has(&harness, "Activados") && !has(&harness, "Desactivados"));

    setup.order("api", "trabaja");
    expect(&mut harness, "Moneda. Claude Code, trabajando, api");
    setup.order("api", "pregunta");
    expect(
        &mut harness,
        "Moneda. Claude Code, te hizo una pregunta, api",
    );
    // Más de lo que se espera antes de avisar.
    std::thread::sleep(std::time::Duration::from_millis(2500));
    harness.run_steps(4);
    setup.order("api", "termina");
    expect(&mut harness, "Todos los agentes");
    harness.run_steps(4);
    assert_eq!(setup.computer.notices.shown().len(), 1);
}
