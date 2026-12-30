//! La vista de un repo, de punta a punta: repos y orígenes temporales, ni red ni cuentas.

mod comun;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::Duration;

use eframe::egui::{Key, ViewportId, accesskit::Role};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use repodeck::app::App;
use tempfile::TempDir;

use comun::github::Computer;
use comun::repos::{Remote, commit, lines, put};
use comun::{Saved, app_with, click, expect, has, on_screen, start_agent, wait};

/// Dice en qué está y espera, sin hacer nada más.
const FAKE: &str = r#"
case "$1" in --version|auth) exit 0 ;; esac
say() { printf '\033]7501;state=%s:app=claude-code%s\033\\' "$1" "$2"; }
printf '%s\n' "$@" > ROOT/args
say working
while :; do sleep 0.05; done
"#;

struct Setup {
    computer: Computer,
    dir: TempDir,
    root: PathBuf,
    remote: Remote,
}

fn setup() -> Setup {
    let computer = Computer::new();
    let folder = computer.path("").display().to_string();
    computer.program(
        "claude",
        &FAKE.replace("ROOT", folder.trim_end_matches('/')),
    );
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("ws");
    fs::create_dir(&root).unwrap();
    let root = root.canonicalize().unwrap();
    fs::write(root.join("workspace.repos"), "api u\n").unwrap();
    fs::write(root.join("repos.sh"), "sleep 60\n").unwrap();
    let remote = Remote::new(dir.path().join("origen"), root.join("api"));
    Setup {
        computer,
        dir,
        root,
        remote,
    }
}

impl Setup {
    fn open(&self) -> Harness<'static, App> {
        let environment = self.computer.environment();
        let saved = Saved::with_language("es");
        let root = Some(self.root.clone());
        app_with(&saved, root, [1280.0, 800.0], environment)
    }

    /// Abre la app y entra al repo.
    fn enter(&self) -> Harness<'static, App> {
        let mut harness = self.open();
        enter(&mut harness);
        harness
    }
}

fn enter(harness: &mut Harness<'static, App>) {
    let found = wait(|| {
        harness.step();
        harness
            .query_all_by_label_contains("api. main")
            .next()
            .is_some()
    });
    assert!(found, "{:#?}", on_screen(harness));
    harness.get_by_label_contains("api. main").click();
    harness.run_steps(3);
}

fn expect_part(harness: &mut Harness<'_, App>, part: &str) {
    let found = wait(|| {
        harness.step();
        on_screen(harness).iter().any(|text| text.contains(part))
    });
    assert!(found, "falta «{part}» entre {:#?}", on_screen(harness));
}

/// El de las ramas está apagado hasta la primera lectura del repo.
fn ready(harness: &mut Harness<'_, App>) {
    let found = wait(|| {
        harness.step();
        harness
            .query_all_by_label("Pull desde otra rama")
            .any(|node| !node.accesskit_node().is_disabled())
    });
    assert!(found, "{:#?}", on_screen(harness));
    harness.run_steps(3);
}

/// Cuánto espera la ventana para dibujar el cuadro siguiente.
fn delay(harness: &Harness<'_, App>) -> Duration {
    harness.output().viewport_output[&ViewportId::ROOT].repaint_delay
}

/// El «Pull» de la vista; el primero es el de la barra lateral.
fn pull(harness: &mut Harness<'_, App>) {
    ready(harness);
    harness.get_all_by_label("Pull").last().unwrap().click();
    harness.run_steps(3);
}

#[test]
fn the_changes_are_seen_and_follow_the_files() {
    let setup = setup();
    let mut harness = setup.enter();
    expect(&mut harness, "Todo está en commits");

    // Sin que la persona haga nada.
    put(&setup.remote.repo, "a.txt", &lines(&[(10, "diez")]));
    put(&setup.remote.repo, "logo.png", "\0\0\0");
    put(&setup.remote.repo, "nuevo.txt", "uno\ndos\n");
    expect(&mut harness, "en 3 archivos");
    expect(&mut harness, "+3");
    expect(&mut harness, "−1");
    expect(&mut harness, "a.txt. +1 −1");
    expect(&mut harness, "Desde la línea 7");
    expect(&mut harness, "+ diez");
    expect(&mut harness, "− 10");

    click(&mut harness, "logo.png. imagen");
    expect(&mut harness, "Esta imagen es nueva");
    expect(&mut harness, "Abrir en el editor");
    click(&mut harness, "nuevo.txt. +2 −0");
    expect(&mut harness, "+ dos");
}

#[test]
fn pulling_brings_what_is_new_and_says_when_it_cannot() {
    let setup = setup();
    setup
        .remote
        .push("main", "b.txt", &lines(&[(1, "de GitHub")]));
    setup.remote.git(&["fetch", "-q"]);
    let mut harness = setup.enter();
    expect(&mut harness, "1 commit por traer de GitHub");
    pull(&mut harness);
    let arrived = wait(|| {
        harness.step();
        !has(&harness, "1 commit por traer de GitHub")
    });
    assert!(arrived);
    assert_eq!(setup.remote.read("b.txt"), lines(&[(1, "de GitHub")]));

    fs::rename(&setup.remote.origin, setup.dir.path().join("lejos")).unwrap();
    pull(&mut harness);
    expect(&mut harness, "No se pudieron traer los cambios");
    expect_part(&mut harness, "origen");

    // Sin rama en GitHub, «Pull» dice por qué no se puede.
    setup.remote.git(&["switch", "-qc", "solo-aqui"]);
    expect(
        &mut harness,
        "Pull. Esta rama no está en GitHub, así que no hay qué traer.",
    );
}

#[test]
fn while_pulling_from_the_repo_view_something_turns() {
    let setup = setup();
    // El origen tarda en contestar hasta que la prueba lo suelta.
    let go = setup.dir.path().join("seguir");
    let slow = setup.dir.path().join("origen-lento");
    let script = format!(
        "#!/bin/sh\nwhile [ ! -f '{}' ]; do sleep 0.05; done\nexec git-upload-pack \"$@\"\n",
        go.display()
    );
    fs::write(&slow, script).unwrap();
    fs::set_permissions(&slow, fs::Permissions::from_mode(0o755)).unwrap();
    let slow = slow.display().to_string();
    setup
        .remote
        .git(&["config", "remote.origin.uploadpack", &slow]);
    let mut harness = setup.enter();
    pull(&mut harness);
    expect(&mut harness, "Trayendo cambios…");
    let turning = harness
        .query_all_by_role(Role::ProgressIndicator)
        .next()
        .is_some();
    let asked = delay(&harness);
    // Antes de comprobar: si falla, git no queda esperando.
    fs::write(go, "").unwrap();
    assert!(turning, "{:#?}", on_screen(&harness));
    assert!(asked <= Duration::from_millis(33), "{asked:?}");
    let done = wait(|| {
        harness.step();
        !has(&harness, "Trayendo cambios…")
    });
    assert!(done);
}

#[test]
fn with_nothing_working_no_frames_are_asked_in_a_row() {
    let setup = setup();
    let mut harness = setup.enter();
    ready(&mut harness);
    let mut quiet = 0;
    let settled = wait(|| {
        harness.step();
        let waits = delay(&harness) >= Duration::from_secs(1);
        quiet = if waits { quiet + 1 } else { 0 };
        quiet >= 5
    });
    assert!(settled, "{:?}", delay(&harness));
}

#[test]
fn another_branch_is_previewed_pulled_and_undone_with_the_keyboard() {
    let setup = setup();
    setup
        .remote
        .push("otra", "a.txt", &lines(&[(10, "de la otra")]));
    put(&setup.remote.repo, "a.txt", &lines(&[(10, "mío")]));
    commit(&setup.remote.repo, "mío");
    put(&setup.remote.repo, "b.txt", &lines(&[(3, "sin commit")]));
    let mut harness = setup.enter();
    let press = |harness: &mut Harness<'_, App>, key| {
        harness.key_press(key);
        harness.run_steps(3);
    };
    let focus = |harness: &mut Harness<'_, App>, label: &str| {
        expect(harness, label);
        harness.get_all_by_label(label).last().unwrap().focus();
        harness.run_steps(3);
    };

    ready(&mut harness);
    focus(&mut harness, "Pull desde otra rama");
    press(&mut harness, Key::Enter);
    expect(&mut harness, "¿De qué rama traes los cambios?");
    assert!(
        harness
            .get_by_role_and_label(Role::TextInput, "Buscar rama")
            .is_focused()
    );
    expect(&mut harness, "main. Esta rama al día");
    focus(&mut harness, "otra.  1 por traer");
    press(&mut harness, Key::Enter);
    expect(&mut harness, "Se une 1 commit de otra a tu rama.");
    expect(
        &mut harness,
        "Choca con tu rama en 1 archivo. Lo puedes resolver con Claude o deshacer todo.",
    );
    focus(&mut harness, "Traer de otra");
    press(&mut harness, Key::Enter);

    expect(&mut harness, "otra choca con tu rama en 1 archivo");
    for text in [
        "Falta resolver",
        "1 archivo",
        "Lo tuyo, en main",
        "Lo que llega de otra",
    ] {
        expect(&mut harness, text);
    }
    expect(&mut harness, "+ mío");
    expect(&mut harness, "− de la otra");
    focus(&mut harness, "Deshacer el pull");
    press(&mut harness, Key::Enter);
    expect(&mut harness, "¿Deshacer el pull?");
    assert!(harness.get_by_label("Cancelar").is_focused());
    // El de la confirmación es el último.
    focus(&mut harness, "Deshacer el pull");
    press(&mut harness, Key::Enter);
    expect(&mut harness, "Cambios sin commit");
    expect(&mut harness, "b.txt. +1 −1");
    assert_eq!(setup.remote.read("a.txt"), lines(&[(10, "mío")]));

    // Escape cierra la lista y el teclado vuelve a su botón.
    ready(&mut harness);
    focus(&mut harness, "Pull desde otra rama");
    press(&mut harness, Key::Enter);
    expect(&mut harness, "¿De qué rama traes los cambios?");
    press(&mut harness, Key::Escape);
    assert!(!has(&harness, "¿De qué rama traes los cambios?"));
    let mut found = harness.query_all_by_label("Pull desde otra rama");
    assert!(found.any(|node| node.is_focused()));
}

#[test]
fn separate_commits_are_offered_to_be_merged() {
    let setup = setup();
    setup
        .remote
        .push("main", "a.txt", &lines(&[(10, "de GitHub")]));
    put(&setup.remote.repo, "b.txt", &lines(&[(1, "mío")]));
    commit(&setup.remote.repo, "mío");
    let mut harness = setup.enter();
    pull(&mut harness);
    expect(
        &mut harness,
        "Tu rama y la de GitHub tienen commits distintos. Se une 1 commit de main a tu rama.",
    );
    click(&mut harness, "Traer de main");
    expect(&mut harness, "2 commits por subir a GitHub");
    assert_eq!(setup.remote.read("a.txt"), lines(&[(10, "de GitHub")]));
}

#[test]
fn a_working_agent_is_listed_and_pulling_asks_first() {
    let setup = setup();
    setup
        .remote
        .push("main", "b.txt", &lines(&[(1, "de GitHub")]));
    let mut harness = setup.open();
    start_agent(&mut harness, "Moneda", Some("api"));
    expect(&mut harness, "Moneda. Claude Code, trabajando, api");
    enter(&mut harness);
    expect(&mut harness, "Agentes en este repo");
    expect(&mut harness, "Ir, Moneda");
    // Su arco gira, sin dibujar a toda velocidad.
    let turning = wait(|| {
        harness.step();
        let asked = delay(&harness);
        asked > Duration::ZERO && asked <= Duration::from_millis(33)
    });
    assert!(turning, "{:?}", delay(&harness));

    pull(&mut harness);
    expect(&mut harness, "Hay un agente trabajando en api");
    click(&mut harness, "Cancelar");
    assert_eq!(setup.remote.read("b.txt"), lines(&[]));
    pull(&mut harness);
    click(&mut harness, "Traer de todos modos");
    let arrived = wait(|| {
        harness.step();
        setup.remote.read("b.txt") == lines(&[(1, "de GitHub")])
    });
    assert!(arrived);
}

#[test]
fn a_conflict_is_handed_to_claude_without_sending_it() {
    let setup = setup();
    setup
        .remote
        .push("otra", "a.txt", &lines(&[(10, "de la otra")]));
    put(&setup.remote.repo, "a.txt", &lines(&[(10, "mío")]));
    commit(&setup.remote.repo, "mío");
    setup.remote.git(&["fetch", "-q"]);
    setup.remote.git(&["merge", "-q", "origin/otra"]);
    let mut harness = setup.enter();
    expect(&mut harness, "otra choca con tu rama en 1 archivo");
    // Un merge que no partió la app no se deshace desde aquí.
    assert!(!has(&harness, "Deshacer el pull"));
    click(&mut harness, "Resolver con Claude");
    let args = setup.computer.path("args");
    assert!(wait(|| {
        harness.step();
        args.exists()
    }));
    let text = fs::read_to_string(args).unwrap();
    assert!(!text.lines().any(|line| line == "--"), "{text}");

    enter(&mut harness);
    put(&setup.remote.repo, "a.txt", &lines(&[(10, "los dos")]));
    click(&mut harness, "Terminar el merge");
    expect(&mut harness, "Todo está en commits");
}

#[test]
fn cancelling_the_undo_leaves_the_merge_unfinished() {
    let setup = setup();
    setup
        .remote
        .push("otra", "a.txt", &lines(&[(10, "de la otra")]));
    put(&setup.remote.repo, "b.txt", &lines(&[(1, "mío")]));
    commit(&setup.remote.repo, "mío");
    // El merge no choca, pero el proyecto rechaza el commit.
    let hook = setup.remote.repo.join(".git/hooks/pre-merge-commit");
    fs::create_dir_all(hook.parent().unwrap()).unwrap();
    fs::write(&hook, "#!/bin/sh\nexit 1\n").unwrap();
    fs::set_permissions(hook, fs::Permissions::from_mode(0o755)).unwrap();
    let mut harness = setup.enter();
    ready(&mut harness);
    click(&mut harness, "Pull desde otra rama");
    click(&mut harness, "otra.  1 por traer");
    click(&mut harness, "Traer de otra");
    expect(&mut harness, "El proyecto rechazó el commit que une otra");
    let merging = setup.remote.repo.join(".git/MERGE_HEAD");

    for way in [Some(Key::Escape), Some(Key::Enter), None] {
        click(&mut harness, "Deshacer el pull");
        expect(&mut harness, "¿Deshacer el pull?");
        match way {
            Some(key) => harness.key_press(key),
            None => click(&mut harness, "Cancelar"),
        }
        harness.run_steps(5);
        assert!(!has(&harness, "¿Deshacer el pull?"), "{way:?}");
        assert!(merging.exists(), "{way:?}");
    }
    expect(&mut harness, "El proyecto rechazó el commit que une otra");
}

#[test]
fn previous_conversations_are_found_and_resumed() {
    let setup = setup();
    let mut harness = setup.open();
    start_agent(&mut harness, "Validar los totales", Some("api"));
    expect(
        &mut harness,
        "Validar los totales. Claude Code, trabajando, api",
    );
    enter(&mut harness);
    expect(&mut harness, "Conversaciones anteriores");
    click(&mut harness, "Conversaciones anteriores");
    expect(&mut harness, "En api");
    expect(&mut harness, "Hoy");
    expect(&mut harness, "Retomar, Validar los totales");
    expect_part(&mut harness, "El código está como lo tienes ahora");
    let search = harness.get_by_role_and_label(Role::TextInput, "Buscar conversaciones");
    search.focus();
    harness.run_steps(2);
    harness
        .get_by_role_and_label(Role::TextInput, "Buscar conversaciones")
        .type_text("nada");
    expect(&mut harness, "Ninguna conversación coincide.");

    harness.key_press(Key::Escape);
    harness.run_steps(5);
    expect(&mut harness, "Cambios sin commit");
    // Al volver, el teclado queda en el repo de la barra lateral.
    assert!(harness.get_by_label_contains("api. main").is_focused());

    click(&mut harness, "Conversaciones anteriores");
    click(&mut harness, "Retomar, Validar los totales");
    // Ya está abierta: va a ella.
    expect(&mut harness, "Claude Code en api, rama main");
}
