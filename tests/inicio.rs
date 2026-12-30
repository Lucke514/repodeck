//! El inicio en tarjetas: cómo va cada workspace y por dónde seguir.

mod comun;

use std::fs;
use std::path::PathBuf;

use comun::github::Computer;
use comun::inicio::{fake_claude, is_focused, save, saved_with, workspace};
use comun::{Saved, app_with, click, contents, expect, has, wait};
use eframe::egui::{self, Key};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use repodeck::app::App;
use repodeck::ui::brand::cropped_icon;

const SIZE: [f32; 2] = [1280.0, 1000.0];

/// Todas en español: el idioma es uno para todo el programa.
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
