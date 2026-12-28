//! La conexión con GitHub, elegir repos y publicar el workspace.

use std::fs;

use super::comun::github::Computer;
use super::comun::{Saved, click, expect, git};
use super::{Screen, ana, click_part, open, shot, usual, with_template, write};

/// Los repos de la cuenta.
fn account() -> Computer {
    let computer = Computer::signed_in();
    for (name, private) in [
        ("ana/api", true),
        ("ana/web", true),
        ("acme/landing", false),
        ("acme/infra", true),
        ("equipo-datos/reportes", true),
    ] {
        computer.list(name, private, false);
    }
    computer.list("ana/prototipo", true, true);
    computer
}

/// Un workspace en Git con su primer commit, abierto.
fn workspace(computer: &Computer) -> Screen {
    let root = computer.path("mi-workspace");
    fs::create_dir(&root).unwrap();
    with_template(&root);
    git(&root, &["init", "-q", "-b", "main"]);
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-qm", "chore: crea el workspace"]);
    open(&ana(), Some(root), computer.environment())
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn picking_repos() {
    let _theme = usual();
    let computer = account();
    let mut screen = open(&ana(), None, computer.environment());
    click(&mut screen, "Elegir repos de GitHub");
    click(&mut screen, "ana/api");
    click(&mut screen, "ana/web");
    shot(&mut screen, "ReposGitHub", "2 repos marcados");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn adding_repos() {
    let _theme = usual();
    let computer = account();
    let mut screen = workspace(&computer);
    click(&mut screen, "Agregar repo");
    click(&mut screen, "acme/landing");
    shot(&mut screen, "ReposAgregar", "Agregar 1 repo");
}

fn signing_in(computer: &Computer) -> Screen {
    let mut saved = Saved::first_time();
    eframe::set_value(&mut saved, "language", &"es");
    eframe::set_value(&mut saved, "workspaces_folder", &"~/workspaces");
    let mut screen = open(&saved, None, computer.environment());
    click(&mut screen, "Conectar con GitHub");
    screen
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn connecting() {
    let _theme = usual();
    let computer = Computer::new();
    let mut screen = signing_in(&computer);
    expect(&mut screen, "Copiar código");
    shot(&mut screen, "ConexionGitHub", "Conecta tu GitHub");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn a_failed_connection() {
    let _theme = usual();
    let computer = Computer::new();
    computer.quiet();
    computer.set("offline", true);
    let mut screen = signing_in(&computer);
    shot(
        &mut screen,
        "ConexionError",
        "No pudimos conectar tu GitHub",
    );
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn publishing() {
    let _theme = usual();
    let computer = Computer::signed_in();
    let mut screen = workspace(&computer);
    let root = computer.path("mi-workspace");
    shot(&mut screen, "WorkspaceLocal", "Solo en este computador");
    click(&mut screen, "Publicar");
    expect(&mut screen, "CLAUDE.md");
    shot(&mut screen, "PublicarPrivado", "Publicar como privado");
    click_part(&mut screen, "Público");
    click(&mut screen, "Entiendo y lo quiero público");
    shot(&mut screen, "PublicarPublico", "Publicar como público");
    click_part(&mut screen, "Privado");
    click(&mut screen, "Publicar como privado");
    expect(&mut screen, "Privado en ana");
    // Después de publicar: un cambio en un commit por subir y otro sin commit.
    write(&root.join("CLAUDE.md"), "# Tienda\n");
    git(&root, &["commit", "-qam", "docs: instrucciones"]);
    write(&root.join("notas.md"), "Pendientes\n");
    click(&mut screen, "Refrescar");
    shot(&mut screen, "WorkspacePublicado", "↑1");
}
