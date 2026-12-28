//! Las specs del workspace.

use std::path::Path;

use repodeck::core::sdd;

use super::comun::taller::Setup;
use super::{Screen, ana, click_part, design, open, shot, usual, with_template, write};

fn spec(root: &Path, folder: &str, title: &str, status: &str) {
    let text = format!(
        "# Spec: {title}\n\n> Status: {status}\n\n## Objetivo\n\nLos pedidos guardan su moneda y \
         la web la muestra junto al total.\n\n## Requisitos\n\n- **R1** Cada pedido tiene una \
         moneda, CLP por defecto.\n- **R2** El total se muestra con su moneda.\n"
    );
    write(&root.join(folder).join("spec.md"), &text);
}

fn some_specs(root: &Path) {
    spec(
        root,
        "specs/backlog/pagos-en-cuotas",
        "Pagos en cuotas",
        "draft",
    );
    spec(
        root,
        "specs/backlog/exportar-ventas",
        "Exportar ventas",
        "draft",
    );
    spec(
        root,
        "specs/in-progress/moneda",
        "Moneda en los pedidos",
        "approved",
    );
    spec(root, "specs/archive/login", "Entrar con GitHub", "done");
    let folder = root.join("specs/in-progress/moneda");
    write(&folder.join("plan.md"), "# Plan\n\n1. Entidad.\n2. Web.\n");
    write(
        &folder.join("tasks.md"),
        "# Tareas\n\n- [x] Columna\n- [ ] Vista\n",
    );
}

/// El workspace del diseño, preparado por `prepare`, con sus specs a la vista.
fn specs(prepare: impl FnOnce(&Path)) -> (Setup, Screen) {
    let setup = Setup::new();
    let root = design(&setup).root;
    with_template(&root);
    prepare(&root);
    let environment = setup.computer.environment();
    let mut screen = open(&ana(), Some(root), environment);
    click_part(&mut screen, "Specs");
    (setup, screen)
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn board_and_detail() {
    let _theme = usual();
    let (_setup, mut screen) = specs(some_specs);
    shot(&mut screen, "SpecsTablero", "Pagos en cuotas");
    click_part(&mut screen, "Moneda en los pedidos");
    shot(&mut screen, "SpecDetalle", "Volver a Specs");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn unsorted() {
    let _theme = usual();
    let (_setup, mut screen) = specs(|root| {
        some_specs(root);
        spec(root, "specs/descuentos", "Descuentos por volumen", "draft");
    });
    shot(
        &mut screen,
        "SpecsSinOrdenar",
        "Pídele a Claude que las ordene",
    );
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn without_specs() {
    let _theme = usual();
    let (_setup, mut screen) = specs(|_| {});
    shot(&mut screen, "SpecsVacio", "Cuéntale tu idea a Claude");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn sdd_off() {
    let _theme = usual();
    let (_setup, mut screen) = specs(|root| {
        some_specs(root);
        sdd::turn_off(root).unwrap();
    });
    shot(
        &mut screen,
        "SpecsApagado",
        "SDD está apagado en este workspace",
    );
}
