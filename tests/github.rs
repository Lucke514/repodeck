//! La conexión con GitHub de punta a punta, con un `gh` de mentira.

mod comun;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{Key, accesskit::Role};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use repodeck::app::App;
use repodeck::core::profile::Profile;
use repodeck::core::workspace::Workspace;
use repodeck::services::github;

use comun::github::{Computer, TOKEN};
use comun::{Saved, app_with, click, contents, expect, has, on_screen, start_agent, wait};

const SIZE: [f32; 2] = [1200.0, 760.0];

fn open(computer: &Computer, saved: &Saved, root: Option<PathBuf>) -> Harness<'static, App> {
    app_with(saved, root, SIZE, computer.environment())
}

fn spanish() -> Saved {
    Saved::with_language("es")
}

/// Alguien que abre RepoDeck por primera vez, en español.
fn first_time() -> Saved {
    let mut saved = Saved::first_time();
    eframe::set_value(&mut saved, "language", &"es");
    saved
}

fn workspace(computer: &Computer) -> PathBuf {
    let root = computer.path("ws");
    fs::create_dir(&root).unwrap();
    Workspace::create(&root).unwrap().root
}

fn enabled(harness: &Harness<'_, App>, label: &str) -> bool {
    let node = harness.get_by_label(label);
    !node.accesskit_node().is_disabled()
}

fn expect_enabled(harness: &mut Harness<'_, App>, label: &str) {
    expect(harness, label);
    assert!(
        wait(|| {
            harness.step();
            enabled(harness, label)
        }),
        "«{label}» sigue bloqueado: {:#?}",
        on_screen(harness)
    );
}

fn type_in(harness: &mut Harness<'_, App>, index: usize, text: &str) {
    let field = harness.get_all_by_role(Role::TextInput).nth(index).unwrap();
    field.focus();
    field.type_text(text);
    harness.run_steps(3);
}

fn save(harness: &mut Harness<'_, App>, saved: &mut Saved) {
    eframe::App::save(harness.state_mut(), saved);
}

fn manifest(root: &Path) -> Vec<(String, String)> {
    Workspace::open(root)
        .unwrap()
        .repos
        .into_iter()
        .map(|repo| (repo.name, repo.url))
        .collect()
}

/// Espera el código de `gh`, presiona Enter y deja que termine.
fn sign_in(harness: &mut Harness<'_, App>) {
    expect(harness, "Copiar código");
    // La terminal toma el teclado sola.
    harness.run_steps(3);
    harness.key_press(Key::Enter);
    harness.run_steps(3);
}

#[test]
fn nothing_starts_until_everything_is_ready() {
    let computer = Computer::new();
    // El workspace que se pasa al abrir tampoco se salta la bienvenida.
    let root = workspace(&computer);
    for (program, missing, how) in [
        (
            "claude",
            "Falta al menos un agente.",
            "Cómo instalarlo: Claude Code",
        ),
        ("gh", "Falta GitHub CLI.", "Cómo instalarlo"),
    ] {
        computer.install(program, false);
        computer.set("signed-in", true);
        let mut harness = open(&computer, &first_time(), Some(root.clone()));
        expect(
            &mut harness,
            &format!("{missing} Instala lo que falta y vuelve a revisar."),
        );
        expect(&mut harness, "No está instalado");
        expect(&mut harness, how);
        assert!(!enabled(&harness, "Empezar"));
        // Los atajos tampoco abren nada.
        harness.key_press_modifiers(
            eframe::egui::Modifiers::CTRL | eframe::egui::Modifiers::SHIFT,
            Key::T,
        );
        // Los botones quedan bajo la lista de agentes: hay que bajar para pulsarlos.
        harness.get_by_label("Empezar").scroll_to_me();
        harness.run_steps(4);
        harness.get_by_label("Empezar").click();
        harness.run_steps(5);
        assert!(!has(&harness, "Nuevo agente"));

        computer.install(program, true);
        click(&mut harness, "Volver a revisar");
        expect_enabled(&mut harness, "Empezar");
        computer.set("signed-in", false);
    }

    // Con los programas y sin sesión, tampoco.
    let mut harness = open(&computer, &first_time(), Some(root));
    expect(&mut harness, "Conecta tu GitHub para empezar.");
    assert!(!enabled(&harness, "Empezar"));
}

#[test]
fn the_welcome_connects_the_account_and_shows_once() {
    let computer = Computer::new();
    let mut photo = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(120, 120)
        .write_to(&mut photo, image::ImageFormat::Jpeg)
        .unwrap();
    fs::write(computer.path("photo"), photo.into_inner()).unwrap();

    let mut saved = first_time();
    let mut harness = open(&computer, &saved, None);
    expect_enabled(&mut harness, "Conectar con GitHub");
    click(&mut harness, "Conectar con GitHub");
    sign_in(&mut harness);
    expect(&mut harness, "@ana en GitHub");
    expect(&mut harness, "Hola, Ana Rojas");
    assert!(wait(|| {
        harness.step();
        save(&mut harness, &mut saved);
        saved.dump().contains("photo:Some")
    }));
    assert!(
        computer
            .calls()
            .contains("--url https://127.0.0.1:1/u/7?v=4&s=96")
    );

    // Hasta pulsar «Empezar», la próxima vez sigue la bienvenida.
    let mut again = open(&computer, &saved, None);
    expect(&mut again, "Lo que necesitas instalado");

    // Con la lista de agentes, el botón queda más abajo de lo que se ve de una vez.
    harness.get_by_label("Empezar").scroll_to_me();
    click(&mut harness, "Empezar");
    expect(&mut harness, "Abrir carpeta");
    save(&mut harness, &mut saved);
    let mut again = open(&computer, &saved, None);
    expect(&mut again, "Abrir carpeta");
    assert!(!has(&again, "Empezar"));
}

#[test]
fn a_typed_name_is_kept_and_a_photo_that_fails_does_not_matter() {
    let computer = Computer::signed_in();
    let account = r#"{"login":"ana","id":7,"name":null,"avatar_url":"https://127.0.0.1:1/u/7"}"#;
    fs::write(computer.path("account"), account).unwrap();
    // Sin nombre público queda el usuario.
    let mut harness = open(&computer, &first_time(), None);
    expect(&mut harness, "Hola, ana");
    expect_enabled(&mut harness, "Empezar");

    computer.set("signed-in", false);
    let mut harness = open(&computer, &first_time(), None);
    expect_enabled(&mut harness, "Conectar con GitHub");
    type_in(&mut harness, 0, "Anita");
    click(&mut harness, "Conectar con GitHub");
    sign_in(&mut harness);
    expect(&mut harness, "@ana en GitHub");
    assert!(has(&harness, "Hola, Anita"));
}

#[test]
fn a_failed_sign_in_can_be_tried_again() {
    let computer = Computer::new();
    let mut harness = open(&computer, &first_time(), None);
    expect_enabled(&mut harness, "Conectar con GitHub");
    computer.set("offline", true);
    click(&mut harness, "Conectar con GitHub");
    expect(&mut harness, "No pudimos conectar tu GitHub");
    computer.set("offline", false);
    click(&mut harness, "Reintentar");
    sign_in(&mut harness);
    expect(&mut harness, "@ana en GitHub");
    expect_enabled(&mut harness, "Empezar");
}

#[test]
fn a_new_workspace_starts_with_the_marked_repos_cloned() {
    let computer = Computer::signed_in();
    computer.repo("ana/api", true, false);
    computer.repo("orga/web", true, false);
    computer.repo("orga/infra", false, false);
    computer.repo("orga/viejo", true, true);
    let root = computer.path("nuevo");
    fs::create_dir(&root).unwrap();

    let mut saved = spanish();
    let mut harness = open(&computer, &saved, None);
    click(&mut harness, "Elegir repos de GitHub");
    expect(&mut harness, "Conectada como @ana");
    for name in ["ana/api", "orga/web", "orga/infra"] {
        click(&mut harness, name);
    }
    expect(&mut harness, "3 repos marcados");

    // Cancelar la carpeta no escribe nada, y los repos siguen marcados.
    click(&mut harness, "Elegir carpeta y crear");
    assert!(wait(|| {
        harness.step();
        computer.calls().contains("ls-remote")
    }));
    harness.run_steps(20);
    expect(&mut harness, "3 repos marcados");
    assert!(contents(&root).is_empty());

    computer.will_pick(&root);
    expect_enabled(&mut harness, "Elegir carpeta y crear");
    click(&mut harness, "Elegir carpeta y crear");
    expect(&mut harness, "repos.sh clone. Terminó, todo el workspace");
    let url = |name: &str| format!("https://github.com/{name}.git");
    assert_eq!(
        manifest(&root),
        [
            ("api".to_owned(), url("ana/api")),
            ("web".to_owned(), url("orga/web")),
            ("infra".to_owned(), url("orga/infra")),
        ]
    );
    for (name, _) in manifest(&root) {
        assert!(root.join(name).join("README.md").exists());
    }
    let ignored = fs::read_to_string(root.join(".gitignore")).unwrap();
    for name in ["/api/", "/web/", "/infra/"] {
        assert!(ignored.lines().any(|line| line == name));
    }
    assert!(root.join("CLAUDE.md").exists() && root.join("specs/backlog").exists());

    // Claude trabaja en la carpeta local.
    expect(&mut harness, "api. main, limpio");
    start_agent(&mut harness, "", Some("api"));
    let inside = format!("claude {}/api", root.canonicalize().unwrap().display());
    assert!(wait(|| {
        harness.step();
        computer.calls().contains(&inside)
    }));

    // Ni el token ni los repos que no se agregaron quedan en ninguna parte.
    save(&mut harness, &mut saved);
    let mut everything = saved.dump();
    everything.push_str(&on_screen(&harness).join("\n"));
    for (_, bytes) in contents(&root) {
        everything.push_str(&String::from_utf8_lossy(&bytes));
    }
    assert!(everything.contains("orga/web") && !everything.contains("viejo"));
    assert!(!everything.contains(TOKEN));
    let calls = computer.calls();
    assert!(!calls.contains("auth token") && !calls.contains("--show-token"));
    assert!(!calls.contains("setup-git"));
}

#[test]
fn a_folder_that_already_is_a_workspace_keeps_its_files() {
    let computer = Computer::signed_in();
    computer.repo("ana/api", false, false);
    let root = workspace(&computer);
    fs::write(root.join("CLAUDE.md"), "mío").unwrap();
    let mut ws = Workspace::open(&root).unwrap();
    // Un origen que falla al instante: con red, GitLab pediría la clave y la terminal esperaría.
    ws.add_repo("https://127.0.0.1:1/otro/api.git", "").unwrap();

    computer.will_pick(&root);
    let mut harness = open(&computer, &spanish(), None);
    click(&mut harness, "Elegir repos de GitHub");
    click(&mut harness, "ana/api");
    click(&mut harness, "Elegir carpeta y crear");
    // La carpeta está ocupada por el otro repo: pide un nombre antes de escribir.
    expect(&mut harness, "Ya hay un repo en la carpeta «api»");
    assert_eq!(manifest(&root).len(), 1);
    click(&mut harness, "Agregar 1 repo");
    expect(&mut harness, "repos.sh clone. Se cortó, todo el workspace");
    assert_eq!(manifest(&root)[1].0, "api-ana");
    assert!(root.join("api-ana/README.md").exists());
    assert_eq!(fs::read_to_string(root.join("CLAUDE.md")).unwrap(), "mío");
}

#[test]
fn a_workspace_without_git_gets_neither_a_commit_nor_an_error() {
    let computer = Computer::signed_in();
    computer.repo("ana/web", false, false);
    let root = workspace(&computer);
    // Con un archivo de la plantilla borrado, RepoDeck lo repone: tampoco es motivo para un commit.
    for missing in [false, true] {
        if missing {
            fs::remove_file(root.join("repos.sh")).unwrap();
        }
        computer.will_pick(&root);
        let mut harness = open(&computer, &spanish(), None);
        click(&mut harness, "Elegir repos de GitHub");
        if !missing {
            click(&mut harness, "ana/web");
        }
        click(&mut harness, "Elegir carpeta y crear");
        // El commit iría en otro hilo: se le da tiempo de fallar.
        for _ in 0..50 {
            harness.step();
            std::thread::sleep(Duration::from_millis(20));
        }
        let said = on_screen(&harness);
        assert!(
            !said.iter().any(|text| text.contains("commit:")),
            "{said:#?}"
        );
        // Iniciar Git lo decide la persona.
        assert!(!root.join(".git").exists());
    }
}

#[test]
fn repos_that_need_another_folder_ask_for_it_first() {
    let computer = Computer::signed_in();
    for name in ["orga/api", "orgb/api", "orga/.github", "orga/specs"] {
        computer.repo(name, false, false);
    }
    let root = workspace(&computer);
    let before = contents(&root);
    let mut harness = open(&computer, &spanish(), Some(root.clone()));
    click(&mut harness, "Agregar repo");
    for name in ["orga/api", "orgb/api", "orga/.github", "orga/specs"] {
        click(&mut harness, name);
    }
    click(&mut harness, "Agregar 4 repos");
    expect(&mut harness, "Estos repos necesitan otra carpeta");
    assert_eq!(contents(&root), before);
    let suggested: Vec<_> = harness
        .get_all_by_role(Role::TextInput)
        .filter_map(|field| field.value())
        .filter(|value| !value.is_empty())
        .collect();
    assert_eq!(suggested, ["github-orga", "specs-orga", "api-orgb"]);
    click(&mut harness, "Agregar 4 repos");
    expect(&mut harness, "repos.sh clone. Terminó, todo el workspace");
    let folders: Vec<_> = manifest(&root).into_iter().map(|(name, _)| name).collect();
    assert_eq!(folders, ["api", "api-orgb", "github-orga", "specs-orga"]);
}

#[test]
fn git_uses_the_session_of_gh_only_if_the_person_says_so() {
    for accept in [false, true] {
        let computer = Computer::signed_in();
        computer.set("git-ready", false);
        computer.repo("ana/api", true, false);
        let root = workspace(&computer);
        let mut harness = open(&computer, &spanish(), Some(root.clone()));
        click(&mut harness, "Agregar repo");
        click(&mut harness, "ana/api");
        click(&mut harness, "Agregar 1 repo");
        expect(
            &mut harness,
            "Git todavía no puede clonar tus repos privados",
        );
        assert!(!computer.calls().contains("setup-git"));
        assert!(manifest(&root).is_empty());
        if accept {
            click(&mut harness, "Sí, usarla");
            expect(&mut harness, "repos.sh clone. Terminó, todo el workspace");
        } else {
            click(&mut harness, "Ahora no");
            expect(&mut harness, "api. sin clonar");
            expect(&mut harness, "Clonar el que falta");
            expect(&mut harness, "Ninguno por ahora");
        }
        assert_eq!(manifest(&root).len(), 1);
        assert_eq!(computer.calls().contains("setup-git"), accept);
        assert_eq!(root.join("api").exists(), accept);
    }
}

#[test]
fn a_thousand_repos_load_without_stopping_the_window() {
    let computer = Computer::signed_in();
    let line = |index: usize| {
        let private = index.is_multiple_of(2);
        format!(
            r#"{{"full_name":"orga/repo-{index:04}","clone_url":"https://github.com/orga/repo-{index:04}.git","private":{private},"archived":false}}"#
        ) + "\n"
    };
    fs::write(
        computer.path("repos"),
        (0..1000).map(line).collect::<String>(),
    )
    .unwrap();
    computer.set("slow", true);
    let root = workspace(&computer);
    let mut harness = open(&computer, &spanish(), Some(root));
    click(&mut harness, "Agregar repo");
    expect(&mut harness, "Trayendo tus repos, van 300");
    // Sigue dibujando mientras falta el resto.
    let start = Instant::now();
    harness.run_steps(30);
    assert!(start.elapsed() < Duration::from_secs(3));
    assert!(has(&harness, "Trayendo tus repos, van 300"));
    computer.set("slow", false);
    expect(&mut harness, "orga/repo-0000");
    expect(&mut harness, "Marca uno o más");
    // Dibuja solo lo que se ve.
    let rows = harness.get_all_by_role(Role::CheckBox).count();
    assert!(rows < 20, "{rows}");
    type_in(&mut harness, 0, "ORGA 0999");
    expect(&mut harness, "orga/repo-0999");
    assert_eq!(harness.get_all_by_role(Role::CheckBox).count(), 1);

    let mut seen = Vec::new();
    github::repos(&computer.tools(), |repo| {
        seen.push(repo);
        true
    })
    .unwrap();
    assert_eq!(seen.len(), 1000);
    assert!(seen.iter().filter(|repo| repo.private).count() == 500);
}

#[test]
fn the_list_says_what_is_there_and_what_is_not() {
    let computer = Computer::signed_in();
    let root = workspace(&computer);
    let mut harness = open(&computer, &spanish(), Some(root.clone()));
    click(&mut harness, "Agregar repo");
    expect(&mut harness, "Tu cuenta todavía no tiene repos");
    click(&mut harness, "¿Falta un repo?");
    expect(
        &mut harness,
        "Quizás su organización limita las aplicaciones que ven sus repos. Igual lo puedes \
         agregar por su url.",
    );
    click(&mut harness, "Cancelar");

    computer.list("org/api-pagos", false, false);
    computer.list("org/web", true, false);
    let mut ws = Workspace::open(&root).unwrap();
    ws.add_repo("git@github.com:org/web.git", "sitio").unwrap();
    click(&mut harness, "Refrescar");
    click(&mut harness, "Agregar repo");
    // El que ya está, aunque su url sea otra, no se puede marcar.
    expect(&mut harness, "org/web");
    click(&mut harness, "org/web");
    expect(&mut harness, "Marca uno o más");
    type_in(&mut harness, 0, "PAGOS org");
    expect(&mut harness, "org/api-pagos");
    assert!(!has(&harness, "org/web"));
    type_in(&mut harness, 0, " nada");
    expect(&mut harness, "Ningún repo coincide con tu búsqueda.");
}

#[test]
fn github_down_or_silent_changes_nothing_and_can_be_retried() {
    let mut computer = Computer::signed_in();
    computer.repo("ana/api", false, false);
    let root = workspace(&computer);
    let before = contents(&root);
    for (mark, reason) in [
        ("offline", "No hay conexión con GitHub."),
        ("stuck", "GitHub no respondió en 20 segundos."),
    ] {
        // Solo el que se queda mudo corre con un límite corto: a un programa sin conexión, un
        // computador ocupado podría tomarlo por mudo.
        computer.silence = Duration::from_secs(if mark == "stuck" { 3 } else { 20 });
        computer.set(mark, true);
        let mut harness = open(&computer, &spanish(), Some(root.clone()));
        click(&mut harness, "Agregar repo");
        expect(&mut harness, "No pudimos traer tus repos");
        assert!(has(
            &harness,
            &format!("{reason} Lo que ya tienes en tus workspaces sigue igual.")
        ));
        assert_eq!(contents(&root), before);
        computer.set(mark, false);
        click(&mut harness, "Reintentar");
        expect(&mut harness, "ana/api");
    }
}

#[test]
fn an_expired_session_only_blocks_what_needs_github() {
    let computer = Computer::new();
    computer.set("git-ready", true);
    computer.repo("ana/api", false, false);
    let root = workspace(&computer);
    let mut harness = open(&computer, &spanish(), Some(root));
    // La app abre directo en el workspace, y Claude y las terminales siguen ahí.
    start_agent(&mut harness, "", None);
    expect(&mut harness, "Esta sesión se cerró");
    click(&mut harness, "Agregar repo");
    expect(&mut harness, "Conecta tu GitHub para ver tus repos");
    click(&mut harness, "Conectar con GitHub");
    sign_in(&mut harness);
    expect(&mut harness, "ana/api");
    expect(&mut harness, "Conectada como @ana");
}

#[test]
fn the_profile_card_asks_github_and_keeps_nothing() {
    let computer = Computer::new();
    let mut saved = spanish();
    let profile = Profile {
        name: "Anita".into(),
        typed: true,
        login: Some("ana".into()),
        photo: None,
    };
    eframe::set_value(&mut saved, "profile", &profile);
    let root = workspace(&computer);
    let mut harness = open(&computer, &saved, Some(root));
    // La sesión venció: queda lo guardado, y se puede conectar de nuevo.
    click(&mut harness, "@ana");
    expect(&mut harness, "No hay una sesión de GitHub iniciada.");
    assert!(has(&harness, "Anita"));
    let account = r#"{"login":"ana","id":7,"name":"Ana Rojas","bio":"Hago mapas","public_repos":1,"followers":132}"#;
    fs::write(computer.path("account"), account).unwrap();
    fs::write(computer.path("orgs"), "acme\n").unwrap();
    click(&mut harness, "Conectar de nuevo");
    sign_in(&mut harness);
    for text in ["Hago mapas", "1 repo público", "132 seguidores", "acme"] {
        expect(&mut harness, text);
    }
    click(&mut harness, "@ana");
    assert!(!has(&harness, "Hago mapas"));
    save(&mut harness, &mut saved);
    assert!(!saved.dump().contains("Hago mapas") && !saved.dump().contains("acme"));

    // Sin permiso para ver las organizaciones, el resto se ve igual.
    fs::remove_file(computer.path("orgs")).unwrap();
    click(&mut harness, "@ana");
    expect(&mut harness, "Hago mapas");
    assert!(!has(&harness, "Organizaciones"));
}

#[test]
fn an_answer_for_a_closed_workspace_is_dropped() {
    let computer = Computer::signed_in();
    computer.repo("ana/api", false, false);
    let first = workspace(&computer);
    let second = computer.path("otro");
    fs::create_dir(&second).unwrap();
    Workspace::create(&second).unwrap();
    computer.set("slow", true);
    let mut harness = open(&computer, &spanish(), Some(first.clone()));
    click(&mut harness, "Agregar repo");
    expect(&mut harness, "Trayendo tus repos…");
    click(&mut harness, "Cancelar");
    click(&mut harness, "Cerrar ws");
    computer.will_pick(&second);
    click(&mut harness, "Abrir otra carpeta");
    expect(&mut harness, "otro");
    computer.set("slow", false);
    harness.run_steps(20);
    assert!(!has(&harness, "ana/api"));
    assert!(manifest(&first).is_empty() && manifest(&second).is_empty());
}

#[test]
fn a_repo_by_url_works_as_before() {
    let computer = Computer::new();
    let root = workspace(&computer);
    let mut harness = open(&computer, &spanish(), Some(root.clone()));
    click(&mut harness, "Agregar repo");
    click(&mut harness, "Por url");
    type_in(&mut harness, 0, "https://gitlab.com/org/app.git");
    click(&mut harness, "Agregar");
    expect(&mut harness, "app. sin clonar");
    let url = "https://gitlab.com/org/app.git".to_owned();
    assert_eq!(manifest(&root), [("app".to_owned(), url)]);
}

#[test]
fn the_panel_works_with_the_keyboard_alone() {
    let computer = Computer::signed_in();
    computer.repo("ana/api", false, false);
    computer.repo("ana/web", false, false);
    let root = workspace(&computer);
    let mut harness = open(&computer, &spanish(), Some(root.clone()));
    // Una sesión abierta, que también quiere el teclado.
    click(&mut harness, "Abrir una terminal en el workspace");
    expect(&mut harness, "Terminal. todo el workspace");
    harness.get_by_label("Agregar repo").focus();
    harness.run_steps(2);
    harness.key_press(Key::Enter);
    harness.run_steps(3);
    expect(&mut harness, "ana/web");
    harness.run_steps(3);
    let focused = |harness: &Harness<'_, App>| {
        harness
            .root()
            .children_recursive()
            .find(|node| node.accesskit_node().is_focused())
            .map(|node| {
                let node = node.accesskit_node();
                (node.role(), node.label().unwrap_or_default())
            })
    };
    assert_eq!(
        focused(&harness).map(|(role, _)| role),
        Some(Role::TextInput)
    );
    harness.event(eframe::egui::Event::Text("web".into()));
    harness.run_steps(3);
    assert!(!has(&harness, "ana/api"));
    let tab_to = |harness: &mut Harness<'_, App>, label: &str| {
        for _ in 0..12 {
            if focused(harness).is_some_and(|(_, found)| found == label) {
                return;
            }
            harness.key_press(Key::Tab);
            harness.run_steps(2);
        }
        panic!(
            "no se llega a «{label}» con Tab, foco en {:?}",
            focused(harness)
        );
    };
    tab_to(&mut harness, "ana/web");
    harness.key_press(Key::Space);
    harness.run_steps(2);
    tab_to(&mut harness, "Agregar 1 repo");
    harness.key_press(Key::Enter);
    expect(&mut harness, "repos.sh clone. Terminó, todo el workspace");
    assert_eq!(manifest(&root)[0].0, "web");
    assert!(!has(&harness, "¿Falta un repo?"));

    // Escape lo cierra, y el teclado vuelve a la sesión que estaba a la vista.
    click(&mut harness, "Terminal. todo el workspace");
    click(&mut harness, "Agregar repo");
    expect(&mut harness, "¿Falta un repo?");
    harness.key_press(Key::Escape);
    harness.run_steps(5);
    assert!(!has(&harness, "¿Falta un repo?"));
    harness.event(eframe::egui::Event::Text("touch llegó".into()));
    harness.key_press(Key::Enter);
    assert!(wait(|| {
        harness.step();
        root.join("llegó").exists()
    }));
}

#[test]
fn a_tool_that_disappears_is_named_when_it_is_used() {
    let computer = Computer::signed_in();
    let asked = computer.path("asked");
    let note = format!(
        "case \"$*\" in *claude*) echo >> {} ;; esac; ",
        asked.display()
    );
    computer.shell(&note);
    let root = workspace(&computer);
    let mut harness = open(&computer, &spanish(), Some(root));
    // Desaparece con el formulario ya listo: si se sabe antes, no deja empezar.
    click(&mut harness, "Nuevo agente");
    assert!(wait(|| {
        harness.step();
        let start = harness.query_all_by_label("Empezar").last();
        start.is_some_and(|start| !start.accesskit_node().is_disabled())
    }));
    // Al abrirse, la ventana vuelve a preguntar por los agentes: espera a que termine.
    let mut last = (0, Instant::now());
    assert!(wait(|| {
        harness.step();
        let count = fs::read(&asked).map_or(0, |text| text.len());
        if count != last.0 {
            last = (count, Instant::now());
        }
        last.1.elapsed() > Duration::from_secs(2)
    }));
    computer.install("claude", false);
    harness.get_all_by_label("Empezar").last().unwrap().click();
    expect(
        &mut harness,
        "Falta al menos un agente. Claude Code: https://code.claude.com/docs/en/setup \
         Codex: https://learn.chatgpt.com/docs/codex/cli \
         Antigravity: https://antigravity.google/docs/install/",
    );
}

/// Compara lo que RepoDeck espera con lo que responde GitHub. Usa el `gh` y la cuenta de quien la
/// corre, solo para leer: `cargo test --test github -- --ignored gh_real`
#[test]
#[ignore = "usa la cuenta de GitHub de quien la corre"]
fn gh_real() {
    let tools = repodeck::services::tools::Tools::default();
    assert_eq!(tools.missing().unwrap(), []);
    let account = github::account(&tools).unwrap();
    assert!(!account.login.is_empty());
    let start = Instant::now();
    let mut count = 0;
    github::repos(&tools, |repo| {
        assert!(repo.clone_url.starts_with("https://github.com/"));
        count += 1;
        true
    })
    .unwrap();
    println!("{count} repos en {:?}", start.elapsed());
    assert!(github::photo(&tools, &account).is_some());
}
