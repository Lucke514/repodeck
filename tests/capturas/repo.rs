//! La vista de un repo: sus cambios, traer los de otra rama y sus conversaciones.

use std::fs;
use std::os::unix::fs::PermissionsExt;

use egui_kittest::kittest::{NodeT, Queryable};

use super::comun::repos::{commit, put};
use super::comun::taller::Setup;
use super::comun::{click, expect, git, start_agent, wait};
use super::{
    Design, ENTITY, Screen, ana, clean_design, click_part, design, entity, open, shot, usual, write,
};

fn enter(setup: &Setup, design: &Design) -> Screen {
    let environment = setup.computer.environment();
    let mut screen = open(&ana(), Some(design.root.clone()), environment);
    click_part(&mut screen, "api. feature/moneda");
    screen
}

/// `main` tiene un commit que `api` no.
fn main_moved(design: &Design, file: &str, text: &str) {
    write(&design.api.origin.join(file), text);
    commit(&design.api.origin, "feat: cambio en main");
}

/// Abre las ramas, que están apagadas hasta la primera lectura del repo.
fn branches(screen: &mut Screen) {
    let ready = wait(|| {
        screen.step();
        screen
            .query_all_by_label("Pull desde otra rama")
            .any(|node| !node.accesskit_node().is_disabled())
    });
    assert!(ready, "las ramas siguen bloqueadas");
    click(screen, "Pull desde otra rama");
}

/// Abre las ramas y elige `main`.
fn choose_main(screen: &mut Screen) {
    branches(screen);
    click_part(screen, "main. ");
}

/// El «Pull» de la vista; el primero es el de la barra lateral.
fn pull(screen: &mut Screen) {
    screen.get_all_by_label("Pull").last().unwrap().click();
    screen.run_steps(3);
}

/// Un merge que choca en la entidad de los pedidos.
fn conflict() -> (Setup, Design, Screen) {
    let setup = Setup::new();
    let design = clean_design(&setup);
    let field = |name: &str| format!("\n  @Column()\n  {name}: string;\n");
    main_moved(&design, ENTITY, &entity(&field("divisa")));
    put(&design.api.repo, ENTITY, &entity(&field("moneda")));
    commit(&design.api.repo, "feat: moneda");
    let mut screen = enter(&setup, &design);
    choose_main(&mut screen);
    click(&mut screen, "Traer de main");
    expect(&mut screen, "Falta resolver");
    (setup, design, screen)
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn changed_files() {
    let _theme = usual();
    let setup = Setup::new();
    let design = design(&setup);
    // Además del código, una imagen que cambió y un archivo con demasiadas líneas para mostrarlas.
    write(&design.api.repo.join("docs/logo.png"), "\0\0\0");
    git(&design.api.repo, &["add", "docs/logo.png"]);
    git(&design.api.repo, &["commit", "-qm", "feat: logo"]);
    git(&design.api.repo, &["push", "-q"]);
    put(&design.api.repo, "docs/logo.png", "\0\0\0\0\0\0");
    let rows: String = (1..=6000).map(|n| format!("{n},CLP\n")).collect();
    put(&design.api.repo, "docs/pedidos.csv", &rows);
    let mut screen = enter(&setup, &design);
    click_part(&mut screen, "pedidos.csv. ");
    shot(
        &mut screen,
        "RepoArchivos",
        "El cambio es muy largo para verlo aquí",
    );
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn a_clean_repo() {
    let _theme = usual();
    let setup = Setup::new();
    let design = clean_design(&setup);
    let mut screen = enter(&setup, &design);
    shot(&mut screen, "RepoLimpio", "Todo está en commits");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn pulling_from_another_branch() {
    let _theme = usual();
    let setup = Setup::new();
    let design = design(&setup);
    main_moved(
        &design,
        "src/pedidos/estado.ts",
        "export type Estado = 'pendiente';\n",
    );
    let mut screen = enter(&setup, &design);
    choose_main(&mut screen);
    shot(
        &mut screen,
        "RepoPull",
        "Se une 1 commit de main a tu rama.",
    );
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn separate_branches() {
    let _theme = usual();
    let setup = Setup::new();
    let design = clean_design(&setup);
    // Un commit propio, otro en GitHub y algo más sin commit.
    put(
        &design.api.repo,
        "src/pedidos/total.ts",
        "export const total = 0;\n",
    );
    commit(&design.api.repo, "feat: total");
    let state = "export type Estado = 'pendiente';\n";
    design
        .api
        .push("feature/moneda", "src/pedidos/estado.ts", state);
    git(&design.api.repo, &["fetch", "-q"]);
    let field = "\n  @Column()\n  moneda: string;\n";
    put(&design.api.repo, ENTITY, &entity(field));
    let mut screen = enter(&setup, &design);
    expect(&mut screen, "1 commit por traer de GitHub");
    pull(&mut screen);
    shot(&mut screen, "HoyRepoRamas", "tienen commits distintos");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn a_conflict() {
    let _theme = usual();
    let (_setup, _design, mut screen) = conflict();
    shot(&mut screen, "RepoConflicto", "choca con tu rama");
    click(&mut screen, "Deshacer el pull");
    shot(&mut screen, "HoyRepoDeshacer", "¿Deshacer el pull?");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn a_rejected_commit() {
    let _theme = usual();
    let setup = Setup::new();
    let design = clean_design(&setup);
    main_moved(
        &design,
        "src/pedidos/estado.ts",
        "export type Estado = 'pendiente';\n",
    );
    put(
        &design.api.repo,
        "src/pedidos/total.ts",
        "export const total = 0;\n",
    );
    commit(&design.api.repo, "feat: moneda");
    let hook = design.api.repo.join(".git/hooks/pre-merge-commit");
    let message = "echo 'eslint: 2 errores en src/pedidos'; exit 1";
    write(&hook, &format!("#!/bin/sh\n{message}\n"));
    fs::set_permissions(hook, fs::Permissions::from_mode(0o755)).unwrap();
    let mut screen = enter(&setup, &design);
    choose_main(&mut screen);
    click(&mut screen, "Traer de main");
    shot(&mut screen, "RepoRechazo", "El proyecto rechazó el commit");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn pulling_with_a_working_agent() {
    let _theme = usual();
    let setup = Setup::new();
    let design = design(&setup);
    design
        .api
        .push("feature/moneda", "b.txt", "de otra persona\n");
    git(&design.api.repo, &["fetch", "-q"]);
    let environment = setup.computer.environment();
    let mut screen = open(&ana(), Some(design.root), environment);
    start_agent(&mut screen, "Moneda en los pedidos", Some("api"));
    setup.arguments(&mut screen, "api", 1);
    setup.order("api", "trabaja");
    expect(
        &mut screen,
        "Moneda en los pedidos. Claude Code, trabajando, api",
    );
    click_part(&mut screen, "api. feature/moneda");
    expect(&mut screen, "1 commit por traer de GitHub");
    pull(&mut screen);
    shot(
        &mut screen,
        "HoyRepoAgente",
        "Hay un agente trabajando en api",
    );
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn previous_conversations() {
    let _theme = usual();
    let setup = Setup::new();
    let design = design(&setup);
    let environment = setup.computer.environment();
    let mut screen = open(&ana(), Some(design.root), environment);
    for (times, title) in ["Validar los totales", "Moneda en los pedidos"]
        .into_iter()
        .enumerate()
    {
        start_agent(&mut screen, title, Some("api"));
        setup.arguments(&mut screen, "api", times + 1);
        expect(
            &mut screen,
            &format!("{title}. Claude Code, sin actividad, api"),
        );
    }
    click_part(&mut screen, "api. feature/moneda");
    click(&mut screen, "Conversaciones anteriores");
    shot(&mut screen, "RepoHistorial", "Retomar, Validar los totales");
}
