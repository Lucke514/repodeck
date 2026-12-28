//! Lo que muestra la app cuando hay una versión nueva.

use repodeck::services::update::{Channel, Reopen};
use tempfile::TempDir;

use super::comun::github::Computer;
use super::comun::taller::Setup;
use super::comun::{click, expect, start_agent};
use super::entrada::{recents, saved_with};
use super::releases::{GitHub, Trick, installed, signing_key};
use super::{Screen, ana, design, open, shot, usual};

const OFFER: &str = "Actualizar a 0.2.0";

/// La versión publicada: se sirve mientras esto viva.
struct Release {
    github: GitHub,
    dir: TempDir,
}

impl Release {
    fn new() -> Self {
        Self {
            github: GitHub::start("0.2.0", Trick::None),
            dir: tempfile::tempdir().unwrap(),
        }
    }

    fn watch(&self, screen: &mut Screen) {
        let channel = Channel::fake(
            &self.github.url,
            "0.1.0",
            Some(signing_key().verifying_key().to_bytes()),
            Some(installed(self.dir.path())),
            self.dir.path().join("update.lock"),
        );
        screen
            .state_mut()
            .watch_updates(channel, true, Reopen::default());
    }
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn from_home() {
    let _theme = usual();
    let computer = Computer::signed_in();
    let release = Release::new();
    let saved = saved_with(&recents());
    let mut screen = open(&saved, None, computer.environment());
    release.watch(&mut screen);
    expect(&mut screen, "catalogo, main, limpio");
    shot(&mut screen, "ActInicio", OFFER);
    click(&mut screen, "Ajustes de Ana Rojas");
    shot(&mut screen, "ActAjustes", "RepoDeck 0.1.0");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn from_the_work_screen() {
    let _theme = usual();
    let setup = Setup::new();
    let release = Release::new();
    let root = design(&setup).root;
    let mut screen = open(&ana(), Some(root), setup.computer.environment());
    release.watch(&mut screen);
    start_agent(&mut screen, "Moneda en los pedidos", Some("api"));
    setup.arguments(&mut screen, "api", 1);
    setup.order("api", "trabaja");
    shot(&mut screen, "ActTaller", OFFER);
    click(&mut screen, OFFER);
    click(&mut screen, "Reiniciar para actualizar");
    shot(&mut screen, "ActReiniciar", "Se corta 1 agente.");
}
