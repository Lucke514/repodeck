//! Un computador donde Git no tiene nombre ni correo. Va aparte: esa configuración es una sola para
//! todo el proceso.

mod comun;

use std::process::Command;

use eframe::egui::accesskit::Role;
use egui_kittest::kittest::Queryable;

use comun::github::{Computer, git_settings};
use comun::{Saved, app_with, click, expect, wait};

#[test]
fn the_name_is_asked_and_kept_only_in_that_workspace() {
    git_settings(false);
    let computer = Computer::signed_in();
    let root = computer.path("ws");
    std::fs::create_dir(&root).unwrap();
    let read = |args: &[&str]| {
        let mut git = Command::new("git");
        let output = git.arg("-C").arg(&root).args(args).output().unwrap();
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    };
    let saved = Saved::with_language("es");
    let mut harness = app_with(&saved, None, [1200.0, 900.0], computer.environment());
    computer.will_pick(&root);
    click(&mut harness, "Usar una carpeta");
    expect(&mut harness, "Con qué nombre firmamos el commit");
    // Se puede dejar para después: el workspace queda abierto igual.
    click(&mut harness, "Más tarde");
    expect(&mut harness, "Solo en este computador");
    assert_eq!(read(&["rev-list", "--all", "--count"]), "0");

    // Al publicar vienen sugeridos los de la cuenta, con el correo privado de GitHub.
    click(&mut harness, "Publicar");
    expect(&mut harness, "Con qué nombre firmamos el commit");
    let values: Vec<_> = harness
        .get_all_by_role(Role::TextInput)
        .filter_map(|field| field.value())
        .collect();
    assert!(values.contains(&"Ana Rojas".to_owned()), "{values:?}");
    assert!(values.contains(&"7+ana@users.noreply.github.com".to_owned()));
    click(&mut harness, "Publicar como privado");
    expect(&mut harness, "Privado en ana");
    assert_eq!(
        read(&["log", "-1", "--format=%an <%ae>"]),
        "Ana Rojas <7+ana@users.noreply.github.com>"
    );
    assert_eq!(read(&["config", "--global", "user.name"]), "");

    // Con el nombre puesto de una vez, el primer commit se hace solo.
    let other = computer.path("otro");
    std::fs::create_dir(&other).unwrap();
    let mut harness = app_with(&saved, None, [1200.0, 900.0], computer.environment());
    computer.will_pick(&other);
    click(&mut harness, "Usar una carpeta");
    expect(&mut harness, "Con qué nombre firmamos el commit");
    for (index, text) in ["Beto", "beto@example.com"].into_iter().enumerate() {
        let field = harness.get_all_by_role(Role::TextInput).nth(index).unwrap();
        field.focus();
        field.type_text(text);
        harness.run_steps(3);
    }
    click(&mut harness, "Guardar y seguir");
    assert!(wait(|| {
        harness.step();
        let mut git = Command::new("git");
        let log = git.arg("-C").arg(&other).args(["log", "--format=%an"]);
        log.output().unwrap().stdout == b"Beto\n"
    }));
}
