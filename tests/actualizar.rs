//! Buscar, comprobar e instalar una versión nueva, y lo que muestra la app en cada paso.

mod comun;
#[path = "comun/releases.rs"]
mod releases;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use eframe::egui::Context;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use repodeck::app::App;
use repodeck::services::update::{Channel, Failure, Reopen, State, Updater};
use tempfile::TempDir;

use comun::{Saved, wait};
use releases::{GitHub, Trick, installed, program, signing_key};

fn channel(api: &str, dir: &Path, program: Option<PathBuf>) -> Channel {
    let key = signing_key().verifying_key().to_bytes();
    Channel::fake(api, "0.1.0", Some(key), program, dir.join("update.lock"))
}

fn updater(channel: Channel, automatic: bool) -> Updater {
    let mut updater = Updater::new(&Context::default());
    updater.watch(channel, automatic);
    updater
}

fn settle(updater: &mut Updater, until: impl Fn(State) -> bool) -> State {
    assert!(
        wait(|| {
            updater.poll();
            until(updater.state())
        }),
        "quedó en {:?}",
        updater.state()
    );
    updater.state()
}

fn settled(state: State) -> bool {
    matches!(state, State::Ready | State::Failed(_))
}

/// Busca e instala `trick` sobre la 0.1.0 y devuelve cómo termina.
fn install(trick: Trick, program: &Path, dir: &Path) -> State {
    let github = GitHub::start("0.2.0", trick);
    let mut updater = updater(channel(&github.url, dir, Some(program.into())), true);
    settle(&mut updater, |s| s == State::Available);
    updater.install();
    settle(&mut updater, settled)
}

fn version(program: &Path) -> String {
    let output = Command::new(program).arg("--version").output().unwrap();
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

#[test]
fn installs_a_signed_version() {
    let dir = tempfile::tempdir().unwrap();
    let program = installed(dir.path());
    assert_eq!(install(Trick::None, &program, dir.path()), State::Ready);
    assert_eq!(version(&program), "RepoDeck 0.2.0");
}

#[test]
fn replaces_the_whole_mac_app() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("Aplicaciones/RepoDeck.app");
    let inside = app.join("Contents/MacOS/repodeck");
    program(&inside, "0.1.0");
    fs::write(app.join("Contents/viejo"), "").unwrap();
    assert_eq!(install(Trick::None, &inside, dir.path()), State::Ready);
    assert_eq!(version(&inside), "RepoDeck 0.2.0");
    assert!(!app.join("Contents/viejo").exists());
}

#[test]
fn anything_not_signed_by_the_project_is_rejected() {
    for (trick, expected) in [
        (Trick::Unsigned, Failure::Untrusted),
        (Trick::OtherKey, Failure::Untrusted),
        (Trick::Altered, Failure::Untrusted),
        (Trick::OtherVersion, Failure::Untrusted),
        (Trick::Cut, Failure::Interrupted),
        (Trick::Broken, Failure::Rolled),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let program = installed(dir.path());
        let state = install(trick, &program, dir.path());
        assert_eq!(state, State::Failed(expected), "{trick:?}");
        assert_eq!(version(&program), "RepoDeck 0.1.0", "{trick:?}");
        let left: Vec<_> = fs::read_dir(program.parent().unwrap()).unwrap().collect();
        assert_eq!(left.len(), 1, "{trick:?}: {left:?}");
    }
}

#[test]
fn without_a_project_key_nothing_is_installed() {
    let dir = tempfile::tempdir().unwrap();
    let program = installed(dir.path());
    let github = GitHub::start("0.2.0", Trick::None);
    let lock = dir.path().join("update.lock");
    let channel = Channel::fake(&github.url, "0.1.0", None, Some(program.clone()), lock);
    let mut updater = updater(channel, true);
    settle(&mut updater, |s| s == State::Available);
    updater.install();
    let state = settle(&mut updater, settled);
    assert_eq!(state, State::Failed(Failure::Untrusted));
    assert_eq!(version(&program), "RepoDeck 0.1.0");
}

#[test]
fn a_folder_without_permission_is_reported_before_downloading() {
    let dir = tempfile::tempdir().unwrap();
    let program = installed(dir.path());
    let folder = &program.parent().unwrap().to_owned();
    fs::set_permissions(folder, fs::Permissions::from_mode(0o555)).unwrap();
    if fs::write(folder.join("prueba"), "").is_ok() {
        // Como root no hay carpeta sin permiso.
        return;
    }
    let github = GitHub::start("0.2.0", Trick::None);
    let mut updater = updater(channel(&github.url, dir.path(), Some(program)), true);
    settle(&mut updater, |s| s == State::Available);
    updater.install();
    let state = settle(&mut updater, settled);
    assert_eq!(state, State::Failed(Failure::ReadOnly));
    assert_eq!(github.downloads(), 0);
    fs::set_permissions(folder, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn searching_sends_nothing_about_the_person_and_downloads_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let github = GitHub::start("0.2.0", Trick::None);
    let program = installed(dir.path());
    let mut updater = updater(channel(&github.url, dir.path(), Some(program)), true);
    settle(&mut updater, |s| s == State::Available);
    assert_eq!(updater.offer().unwrap().version, "0.2.0");

    let requests = github.requests.lock().unwrap();
    assert_eq!(requests.len(), 1, "{requests:#?}");
    let request = requests[0].to_lowercase();
    assert!(request.starts_with("get /repos/lucke514/repodeck/releases/latest "));
    let headers: Vec<_> = request
        .lines()
        .skip(1)
        .filter_map(|line| line.split_once(':').map(|(name, _)| name))
        .collect();
    let known = ["host", "user-agent", "accept", "accept-encoding"];
    assert!(headers.iter().all(|h| known.contains(h)), "{headers:?}");
}

#[test]
fn an_automatic_search_fails_in_silence_and_a_requested_one_says_why() {
    let closed = "http://127.0.0.1:1";
    let limited = GitHub::start("0.2.0", Trick::RateLimited);
    for (api, expected) in [
        (closed, Failure::Offline),
        (limited.url.as_str(), Failure::NoAnswer),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut updater = updater(channel(api, dir.path(), None), true);
        for _ in 0..20 {
            updater.poll();
            assert_eq!(updater.state(), State::Idle);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        updater.search();
        let state = settle(&mut updater, settled);
        assert_eq!(state, State::Failed(expected));
    }
}

#[test]
fn an_older_or_equal_version_and_none_at_all_mean_up_to_date() {
    for (published, trick) in [
        ("0.1.0", Trick::None),
        ("0.0.9", Trick::None),
        ("0.2.0", Trick::NothingPublished),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let github = GitHub::start(published, trick);
        let mut updater = updater(channel(&github.url, dir.path(), None), false);
        updater.search();
        settle(&mut updater, |s| s == State::UpToDate);
    }
}

#[test]
fn two_windows_install_it_only_once() {
    let dir = tempfile::tempdir().unwrap();
    let program = installed(dir.path());
    let github = GitHub::start("0.2.0", Trick::None);
    let open = || {
        updater(
            channel(&github.url, dir.path(), Some(program.clone())),
            true,
        )
    };
    let (mut first, mut second) = (open(), open());
    for updater in [&mut first, &mut second] {
        settle(updater, |s| s == State::Available);
    }
    first.install();
    settle(&mut first, settled);
    second.install();
    assert_eq!(settle(&mut second, settled), State::Ready);
    assert_eq!(github.downloads(), 1);
}

#[test]
fn a_second_window_waits_while_the_first_one_installs() {
    let dir = tempfile::tempdir().unwrap();
    let program = installed(dir.path());
    let github = GitHub::start("0.2.0", Trick::None);
    let mut updater = updater(channel(&github.url, dir.path(), Some(program)), true);
    settle(&mut updater, |s| s == State::Available);
    let held = fs::File::create(dir.path().join("update.lock")).unwrap();
    held.lock().unwrap();
    updater.install();
    let state = settle(&mut updater, settled);
    assert_eq!(state, State::Failed(Failure::Busy));
    held.unlock().unwrap();
    updater.install();
    assert_eq!(settle(&mut updater, settled), State::Ready);
}

struct Window {
    harness: Harness<'static, App>,
    reopen: Reopen,
    program: PathBuf,
    root: PathBuf,
    _dir: TempDir,
    _github: GitHub,
}

/// La app en español con la 0.2.0 publicada, y con un workspace si se pide.
fn window(with_workspace: bool, packaged: bool) -> Window {
    let dir = tempfile::tempdir().unwrap();
    let github = GitHub::start("0.2.0", Trick::None);
    let program = installed(dir.path());
    let root = dir.path().join("ws");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("workspace.repos"), "").unwrap();
    let mut harness = comun::app(
        &Saved::with_language("es"),
        with_workspace.then(|| root.clone()),
        [1100.0, 700.0],
    );
    let reopen = Reopen::default();
    let channel = channel(&github.url, dir.path(), packaged.then(|| program.clone()));
    harness
        .state_mut()
        .watch_updates(channel, true, reopen.clone());
    Window {
        harness,
        reopen,
        program,
        root,
        _dir: dir,
        _github: github,
    }
}

impl Window {
    fn expect(&mut self, label: &str) {
        let harness = &mut self.harness;
        let found = wait(|| {
            harness.step();
            harness.query_all_by_label(label).next().is_some()
        });
        assert!(found, "no apareció «{label}»");
    }

    fn click(&mut self, label: &str) {
        self.expect(label);
        // Lo que recién aparece termina de ubicarse en los cuadros siguientes.
        self.harness.run_steps(3);
        self.harness.get_by_label(label).click();
        self.harness.run_steps(3);
    }
}

#[test]
fn one_click_updates_and_reopens_the_same_workspace() {
    let mut window = window(true, true);
    window.expect("Ver cambios");
    assert_eq!(window.reopen.requested(), None);
    window.click("Actualizar a 0.2.0");
    let (harness, reopen) = (&mut window.harness, &window.reopen);
    let asked = wait(|| {
        harness.step();
        reopen.requested().is_some()
    });
    assert!(asked, "no se reinició: {:#?}", comun::on_screen(harness));
    let root = fs::canonicalize(&window.root).unwrap();
    let asked = window.reopen.requested().unwrap().unwrap();
    assert_eq!(fs::canonicalize(asked).unwrap(), root);
    assert_eq!(version(&window.program), "RepoDeck 0.2.0");
}

#[test]
fn an_open_terminal_is_never_cut_without_asking() {
    let mut window = window(true, true);
    window.click("Abrir una terminal en el workspace");
    window.click("Actualizar a 0.2.0");
    window.expect("Reiniciar para actualizar");
    assert_eq!(version(&window.program), "RepoDeck 0.2.0");
    assert_eq!(window.reopen.requested(), None);

    window.click("Reiniciar para actualizar");
    window.expect("Se corta 1 terminal.");
    window.click("Seguir trabajando");
    assert_eq!(window.reopen.requested(), None);

    window.click("Reiniciar para actualizar");
    window.click("Reiniciar y actualizar");
    assert!(window.reopen.requested().is_some());
}

#[test]
fn updating_asks_before_losing_comments() {
    let mut window = window(true, true);
    let api = window.root.join("api");
    comun::origin(&api);
    fs::write(api.join("a.txt"), "uno\n").unwrap();
    fs::write(window.root.join("workspace.repos"), "api u\n").unwrap();
    window.click("Refrescar");
    window.click("Cambios. 1 archivo");
    window.click("Comentar la línea 1: + uno");
    window.expect("Comentario");
    window
        .harness
        .get_by_label("Comentario")
        .type_text("cambia");
    window.click("Agregar comentario");

    window.click("Actualizar a 0.2.0");
    window.click("Reiniciar para actualizar");
    window.expect("Hay 1 comentario sin enviar en ws");
    window.click("Cancelar");
    assert_eq!(window.reopen.requested(), None);

    // Con algo abierto, una sola pregunta dice las dos cosas.
    window.click("Abrir una terminal en el workspace");
    window.click("Reiniciar para actualizar");
    window.expect("Se corta 1 terminal.");
    window.expect("Hay 1 comentario sin enviar");
    window.expect("api/a.txt:1");
    window.click("Reiniciar y actualizar");
    assert!(window.reopen.requested().is_some());
}

#[test]
fn updating_never_drops_unsaved_changes() {
    let mut window = window(true, true);
    window.click("Configurar");
    window.click("No incluir");
    window.click("Actualizar a 0.2.0");
    // La deja instalada sin interrumpir, y pregunta recién cuando le piden reiniciar.
    window.click("Reiniciar para actualizar");
    window.expect("Seguir editando");
    assert_eq!(window.reopen.requested(), None);
    window.click("Guardar y cerrar");
    assert!(window.reopen.requested().is_some());
    let settings = fs::read_to_string(window.root.join(".claude/settings.json")).unwrap();
    assert!(settings.contains("\"sessionUrl\": false"), "{settings}");
}

#[test]
fn a_build_from_source_points_to_git() {
    let mut window = window(false, false);
    window.expect("Compilaste RepoDeck desde el código");
    window.expect("Actualízalo con git pull.");
    let button = window.harness.query_by_label("Actualizar a 0.2.0");
    assert!(button.is_none());
}

#[test]
fn settings_show_the_version_and_search_on_request() {
    let dir = tempfile::tempdir().unwrap();
    let github = GitHub::start("0.1.0", Trick::None);
    let mut harness = comun::app(&Saved::with_language("es"), None, [760.0, 460.0]);
    let channel = channel(&github.url, dir.path(), None);
    harness
        .state_mut()
        .watch_updates(channel, false, Reopen::default());
    harness.step();
    comun::click(&mut harness, "Ajustes");
    harness.get_by_label("RepoDeck 0.1.0");
    harness
        .get_by_label("Buscar actualizaciones")
        .scroll_to_me();
    comun::click(&mut harness, "Buscar actualizaciones");
    assert!(wait(|| {
        harness.step();
        harness.query_by_label("Estás al día").is_some()
    }));
}
