//! La app real en cada idioma, y el cambio de uno a otro.

mod comun;
#[path = "comun/textos.rs"]
mod textos;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use eframe::egui::{self, Key, Modifiers, Rect, accesskit::Role, pos2};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::{Harness, Node};
use repodeck::app::App;
use repodeck::core::provider::Provider;
use repodeck::services::accepted_rules::AcceptedRules;

use comun::agentes::{SAVED_ID, install, saved};
use comun::github::Computer;
use comun::taller::Setup;
use comun::{
    Saved, app, app_with, click, contents, expect, git, has, on_screen, origin, start_agent, wait,
};

const SIZE: [f32; 2] = [1200.0, 760.0];
const MIN_SIZE: [f32; 2] = [760.0, 460.0];
const MIN_SIDEBAR: f32 = 220.0;
/// La franja de los workspaces, que va sobre la barra lateral.
const TABS: f32 = 44.0;

/// El idioma es uno solo para todo el proceso: estas pruebas corren de a una.
fn one_at_a_time() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Un workspace con un repo en cada estado (limpio, con 1 cambio, con 3, con el HEAD desacoplado,
/// sin clonar y roto) y un script que no termina.
fn workspace(dir: &Path) -> PathBuf {
    let root = dir.join("ws");
    fs::create_dir(&root).unwrap();
    let manifest = "alfa u\nbeta u\ngama u\ndelta u\nepsilon u\nzeta u\n";
    fs::write(root.join("workspace.repos"), manifest).unwrap();
    fs::write(root.join("repos.sh"), "sleep 60\n").unwrap();
    for name in ["alfa", "beta", "gama", "delta"] {
        origin(&root.join(name));
    }
    fs::write(root.join("beta/a"), "").unwrap();
    for name in ["a", "b", "c"] {
        fs::write(root.join("gama").join(name), "").unwrap();
    }
    git(&root.join("delta"), &["checkout", "-q", "--detach"]);
    fs::create_dir_all(root.join("zeta")).unwrap();
    fs::write(root.join("zeta/.git"), "no es un repo").unwrap();
    root
}

fn picker<'a>(harness: &'a Harness<'_, App>) -> Node<'a> {
    // En un workspace hay otras listas: esta es la que muestra un idioma.
    let names: Vec<_> = textos::all()
        .values()
        .map(|texts| texts["language.name"].clone())
        .collect();
    let is_language = |node: &Node<'_>| node.value().is_some_and(|value| names.contains(&value));
    let mut lists = harness.get_all_by_role(Role::ComboBox);
    lists.find(is_language).unwrap()
}

fn pick(harness: &mut Harness<'_, App>, language: &str) {
    picker(harness).click();
    harness.run_steps(3);
    click(harness, language);
}

/// Lo que en `code` se escribe distinto que en `other`, sin las variables.
fn only_in(code: &str, other: &str) -> Vec<String> {
    let all = textos::all();
    all[code]
        .iter()
        .flat_map(|(key, text)| {
            let translated = &all[other][key];
            text.split("%{")
                .map(|part| part.split_once('}').map_or(part, |(_, rest)| rest).trim())
                .filter(|part| part.chars().count() > 3 && !translated.contains(part))
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .collect()
}

fn assert_no_spanish(harness: &Harness<'_, App>) {
    let spanish = only_in("es", "en");
    for text in on_screen(harness) {
        // Cada idioma se ofrece con su propio nombre.
        if text == "Español" {
            continue;
        }
        let leftover = spanish.iter().find(|part| text.contains(*part));
        assert_eq!(leftover, None, "quedó en español: «{text}»");
    }
}

#[test]
fn nothing_is_left_in_spanish_when_the_app_is_in_english() {
    let _lock = one_at_a_time();
    let dir = tempfile::tempdir().unwrap();
    let root = workspace(dir.path());
    let mut saved = Saved::with_language("en");
    eframe::set_value(&mut saved, "recents", &vec![root.clone()]);

    // Inicio, con recientes y con el error de una carpeta que no es un workspace.
    let mut harness = app(&saved, Some(dir.path().to_owned()), SIZE);
    for label in ["Open another folder", "Create workspace", "Use a folder"] {
        expect(&mut harness, label);
    }
    let name = dir.path().file_name().unwrap().to_string_lossy();
    let title = format!("The “{name}” folder isn't a workspace yet");
    expect(&mut harness, &title);
    assert_no_spanish(&harness);
    click(&mut harness, "More options");
    expect(&mut harness, "Remove from recent");
    assert_no_spanish(&harness);

    // Barra lateral, con un repo en cada estado.
    let mut harness = app(&saved, Some(root), SIZE);
    for label in [
        "Clone the missing one",
        "alfa. main, clean",
        "beta. main, 1 change",
        "gama. main, 3 changes",
        "delta. detached HEAD, clean",
        "epsilon. not cloned",
        "zeta. git error",
        "What are we working on?",
    ] {
        expect(&mut harness, label);
    }
    click(&mut harness, "Add repo");
    expect(&mut harness, "Connect your GitHub to see your repos");
    click(&mut harness, "Missing a repo?");
    assert_no_spanish(&harness);
    click(&mut harness, "By URL");
    expect(&mut harness, "Add");
    assert_no_spanish(&harness);
    click(&mut harness, "Cancel");

    // Textos al pasar el mouse.
    for (label, hint) in [
        ("Close ws", "Close ws"),
        ("Pull", "Brings in each repo's changes, fast-forward only"),
        ("Refresh", "Reread the local state"),
    ] {
        harness.get_by_label(label).hover();
        expect(&mut harness, hint);
        assert_no_spanish(&harness);
    }

    // La paleta, sin nada escrito, con algo y sin coincidencias.
    let mods = if cfg!(target_os = "macos") {
        Modifiers::COMMAND
    } else {
        Modifiers::CTRL | Modifiers::SHIFT
    };
    harness.key_press_modifiers(mods, Key::K);
    harness.run_steps(4);
    for (typed, label) in [
        ("", "Recent"),
        ("alfa", "Pull in alfa"),
        ("zzz", "Nothing matches “alfazzz”"),
    ] {
        harness.event(egui::Event::Text(typed.to_owned()));
        harness.run_steps(3);
        let found = harness.query_all_by_label_contains(label).next();
        assert!(found.is_some(), "falta «{label}»");
        assert_no_spanish(&harness);
    }
    harness.key_press(Key::Escape);
    harness.run_steps(3);
    harness.key_press_modifiers(mods, Key::K);
    harness.run_steps(4);
    harness.event(egui::Event::Text("ws".to_owned()));
    expect(&mut harness, "ws. 6 repos");
    assert_no_spanish(&harness);
    harness.key_press(Key::Escape);
    harness.run_steps(3);

    // Un agente nuevo, uno que corre y el aviso al cerrar.
    click(&mut harness, "New agent");
    expect(&mut harness, "Where it works");
    assert_no_spanish(&harness);
    click(&mut harness, "Cancel");
    click(&mut harness, "Pull");
    expect(&mut harness, "repos.sh pull. Working, the whole workspace");
    click(&mut harness, "Close ws");
    expect(&mut harness, "1 agent isn't done in ws");
    assert_no_spanish(&harness);
}

#[test]
fn the_uncommitted_changes_screen_is_translated() {
    let _lock = one_at_a_time();
    let dir = tempfile::tempdir().unwrap();
    let root = workspace(dir.path());
    fs::write(root.join("beta/a"), "one\n").unwrap();
    let mut harness = app(&Saved::with_language("en"), Some(root), SIZE);
    click(&mut harness, "Changes. 4 files");
    expect(&mut harness, "Uncommitted changes");
    expect(&mut harness, "in 4 files across 2 repos");
    click(&mut harness, "Comment on line 1: + one");
    expect(&mut harness, "Cancel");
    assert_no_spanish(&harness);
    harness
        .get_by_role(Role::MultilineTextInput)
        .type_text("fix");
    harness.run_steps(3);
    click(&mut harness, "Add comment");
    expect(&mut harness, "a. +1 −0. 1 comment");
    expect(&mut harness, "beta/a:1. fix");
    assert_no_spanish(&harness);

    // El pie, la lista de destinos y la pregunta al cerrar.
    expect(&mut harness, "Send to");
    click(&mut harness, "Send to: New agent");
    expect(&mut harness, "New agent, Send to");
    assert_no_spanish(&harness);
    harness.key_press(Key::Escape);
    harness.run_steps(3);
    click(&mut harness, "Edit: beta/a:1");
    expect(&mut harness, "Cancel");
    assert_no_spanish(&harness);
    click(&mut harness, "Cancel");
    expect(&mut harness, "Remove: beta/a:1");
    click(&mut harness, "Close ws");
    expect(&mut harness, "1 unsent comment in ws");
    expect(&mut harness, "If you close, it's lost.");
    expect(&mut harness, "Close and lose it");
    assert_no_spanish(&harness);
}

#[test]
fn the_tray_of_waiting_agents_is_translated() {
    let _lock = one_at_a_time();
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open_with(&Saved::with_language("en"), &root);
    click(&mut harness, "New agent");
    expect(&mut harness, "Where it works");
    harness.run_steps(3);
    harness.get_all_by_label("Start").last().unwrap().click();
    harness.run_steps(3);
    // Trabaja en todo el workspace: su carpeta es esa.
    setup.order("ws", "permiso");
    click(&mut harness, "All agents, 1 agent is waiting for you");
    for label in ["Waiting for you", "Go, Claude", "View all agents"] {
        expect(&mut harness, label);
    }
    assert_no_spanish(&harness);
}

#[test]
fn the_notices_and_their_settings_are_translated() {
    let _lock = one_at_a_time();
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open_with(&Saved::with_language("en"), &root);
    click(&mut harness, "New agent");
    expect(&mut harness, "Where it works");
    harness.run_steps(3);
    harness.get_all_by_label("Start").last().unwrap().click();
    harness.run_steps(3);
    harness.input_mut().focused = false;
    for (order, body) in [
        ("permiso", "Needs permission, all of ws"),
        ("termina", "Finished, all of ws"),
    ] {
        setup.order("ws", order);
        let told = wait(|| {
            harness.step();
            let up = setup.computer.notices.up();
            up.iter().any(|notice| notice.body == body)
        });
        assert!(told, "{:?}", setup.computer.notices.up());
    }
    harness.input_mut().focused = true;
    // El ícono del perfil abre Ajustes desde el inicio.
    click(&mut harness, "RepoDeck");
    click(&mut harness, "Settings");
    for label in [
        "System notifications",
        "On",
        "When RepoDeck is in the background.",
        "When they're waiting for me",
        "When they finish",
    ] {
        expect(&mut harness, label);
    }
    assert_no_spanish(&harness);
}

/// Las pantallas de GitHub: en inglés no queda nada en español, y en la ventana más chica no se
/// corta ningún botón.
#[test]
fn the_github_screens_are_translated_and_fit() {
    let _lock = one_at_a_time();
    let window = Rect::from_min_size(pos2(0.0, 0.0), MIN_SIZE.into());
    for (code, texts) in textos::all() {
        let computer = Computer::signed_in();
        let root = computer.path("ws");
        fs::create_dir(&root).unwrap();
        repodeck::core::workspace::Workspace::create(&root).unwrap();
        git(&root, &["init", "-q"]);
        let open = |saved: &Saved, root: Option<&Path>| {
            let root = root.map(Path::to_owned);
            app_with(saved, root, MIN_SIZE, computer.environment())
        };
        let check = |harness: &mut Harness<'_, App>, keys: &[&str]| {
            harness.run_steps(8);
            if code == "en" {
                assert_no_spanish(harness);
            }
            let find = |harness: &Harness<'_, App>, area| -> Vec<_> {
                buttons(harness, area)
                    .into_iter()
                    .filter(|(text, _)| keys.iter().any(|key| texts[*key] == *text))
                    .collect()
            };
            let all = find(harness, Rect::EVERYTHING);
            assert_eq!(all.len(), keys.len(), "{code}: {all:?}");
            assert_buttons_fit(&code, Rect::EVERYTHING, &all);
            // Lo que no cabe de una vez se alcanza bajando, y entonces se ve entero.
            for key in keys {
                harness.get_by_label(&texts[*key]).scroll_to_me();
                harness.run_steps(4);
                let shown: Vec<_> = find(harness, window)
                    .into_iter()
                    .filter(|(text, _)| *text == texts[*key])
                    .collect();
                assert_buttons_fit(&code, window, &shown);
            }
        };

        let mut first = Saved::first_time();
        eframe::set_value(&mut first, "language", &code);
        computer.install("gh", false);
        let mut harness = open(&first, None);
        expect(&mut harness, &texts["welcome.not_installed"]);
        check(&mut harness, &["github.connect", "welcome.how_to_install"]);
        computer.install("gh", true);
        computer.set("signed-in", false);
        let mut harness = open(&first, None);
        expect(&mut harness, &texts["welcome.connect_to_start"]);
        click(&mut harness, &texts["github.connect"]);
        expect(&mut harness, &texts["signin.copy"]);
        if code == "en" {
            assert_no_spanish(&harness);
        }
        computer.set("signed-in", true);

        let mut harness = open(&Saved::with_language(&code), Some(&root));
        click(&mut harness, &texts["place.publish"]);
        expect(&mut harness, &texts["publish.owner"]);
        click(&mut harness, &texts["publish.public"]);
        check(&mut harness, &["publish.submit_public", "confirm.cancel"]);
    }
}

#[test]
fn quantities_have_singular_and_plural() {
    let _lock = one_at_a_time();
    let dir = tempfile::tempdir().unwrap();
    let root = workspace(dir.path());
    for (code, changes, running) in [
        (
            "es",
            ["beta. main, 1 cambio", "gama. main, 3 cambios"],
            [
                "Hay 1 agente sin terminar en ws",
                "Hay 2 agentes sin terminar en ws",
            ],
        ),
        (
            "en",
            ["beta. main, 1 change", "gama. main, 3 changes"],
            ["1 agent isn't done in ws", "2 agents aren't done in ws"],
        ),
    ] {
        let (close, keep) = match code {
            "es" => ("Cerrar ws", "Seguir trabajando"),
            _ => ("Close ws", "Keep working"),
        };
        let mut harness = app(&Saved::with_language(code), Some(root.clone()), SIZE);
        for label in changes {
            expect(&mut harness, label);
        }
        for label in running {
            click(&mut harness, "Pull");
            click(&mut harness, close);
            expect(&mut harness, label);
            click(&mut harness, keep);
        }
    }
}

#[test]
fn switching_keeps_the_session_and_the_form() {
    let _lock = one_at_a_time();
    let dir = tempfile::tempdir().unwrap();
    let root = workspace(dir.path());
    let mut harness = app(&Saved::with_language("es"), Some(root), SIZE);
    click(&mut harness, "Pull");
    click(&mut harness, "Agregar repo");
    click(&mut harness, "Por url");
    for (index, text) in ["-mala", "carpeta"].into_iter().enumerate() {
        let input = |harness: &Harness<'_, App>| {
            let field = harness.get_all_by_role(Role::TextInput).nth(index).unwrap();
            (field.focus(), field.type_text(text))
        };
        input(&harness);
        harness.run_steps(3);
    }
    click(&mut harness, "Agregar");
    expect(&mut harness, "La url del repo no es válida");
    click(&mut harness, "Cancelar");

    pick(&mut harness, "English");
    expect(&mut harness, "Add repo");
    // La sesión sigue.
    expect(&mut harness, "repos.sh pull. Working, the whole workspace");
    click(&mut harness, "Add repo");
    click(&mut harness, "By URL");
    let written: Vec<_> = harness
        .get_all_by_role(Role::TextInput)
        .map(|field| field.value().unwrap_or_default())
        .collect();
    assert_eq!(written, ["-mala", "carpeta"]);

    click(&mut harness, "Add");
    expect(&mut harness, "The repo URL isn't valid");
}

#[test]
fn the_picker_works_with_the_keyboard() {
    let _lock = one_at_a_time();
    let dir = tempfile::tempdir().unwrap();
    let root = workspace(dir.path());
    // En el inicio, y con una sesión abierta que también quiere el teclado.
    for root in [None, Some(root)] {
        let with_workspace = root.is_some();
        let mut harness = app(&Saved::with_language("es"), root, SIZE);
        harness.run_steps(3);
        if with_workspace {
            click(&mut harness, "Pull");
        }
        assert_eq!(picker(&harness).value().as_deref(), Some("Español"));
        picker(&harness).focus();
        harness.run_steps(2);
        harness.key_press(Key::Enter);
        harness.run_steps(3);
        assert!(has(&harness, "Español") && has(&harness, "English"));
        for _ in 0..10 {
            if harness.get_by_label("English").is_focused() {
                break;
            }
            harness.key_press(Key::Tab);
            harness.run_steps(2);
        }
        harness.key_press(Key::Enter);
        harness.run_steps(5);
        assert_eq!(picker(&harness).value().as_deref(), Some("English"));
        assert!(picker(&harness).is_focused(), "{with_workspace}");
    }
}

#[test]
fn the_choice_is_remembered_and_stays_out_of_the_workspace() {
    let _lock = one_at_a_time();
    let dir = tempfile::tempdir().unwrap();
    let root = workspace(dir.path());
    let before = contents(&root);

    // Sin elección no se guarda nada, para seguir al sistema si cambia.
    let mut saved = Saved::default();
    let mut harness = app(&saved, None, SIZE);
    harness.run_steps(2);
    eframe::App::save(harness.state_mut(), &mut saved);
    assert_eq!(eframe::get_value::<String>(&saved, "language"), None);

    for (language, code, label) in [
        ("English", "en", "New agent"),
        ("Español", "es", "Nuevo agente"),
    ] {
        let mut harness = app(&saved, Some(root.clone()), SIZE);
        harness.run_steps(3);
        pick(&mut harness, language);
        eframe::App::save(harness.state_mut(), &mut saved);
        assert_eq!(
            eframe::get_value::<String>(&saved, "language").as_deref(),
            Some(code)
        );
        let mut reopened = app(&saved, Some(root.clone()), SIZE);
        expect(&mut reopened, label);
    }
    assert_eq!(contents(&root), before);
}

#[test]
fn a_saved_language_that_no_longer_exists_does_not_stop_the_app() {
    let _lock = one_at_a_time();
    let mut first = app(&Saved::default(), None, SIZE);
    first.run_steps(2);
    let system = picker(&first).value();

    let mut unreadable = Saved::default();
    eframe::Storage::set_string(&mut unreadable, "language", "(roto".into());
    for saved in [Saved::with_language("xx"), unreadable] {
        let mut harness = app(&saved, None, SIZE);
        harness.run_steps(2);
        assert_eq!(picker(&harness).value(), system);
    }
}

/// Los botones del área, con su texto. El fondo tapado por un diálogo no cuenta.
fn buttons(harness: &Harness<'_, App>, area: Rect) -> Vec<(String, Rect)> {
    harness
        .root()
        .children_recursive()
        .filter(|node| matches!(node.accesskit_node().role(), Role::Button | Role::ComboBox))
        .map(|node| {
            let kit = node.accesskit_node();
            let text = kit.label().or(kit.value()).unwrap_or_default();
            (text, node.rect())
        })
        .filter(|(_, rect)| area.intersects(*rect))
        .collect()
}

fn assert_buttons_fit(code: &str, area: Rect, buttons: &[(String, Rect)]) {
    assert!(!buttons.is_empty());
    for (index, (text, rect)) in buttons.iter().enumerate() {
        assert!(
            area.expand(0.5).contains_rect(*rect),
            "{code}: «{text}» queda cortado, {rect:?} en {area:?}"
        );
        for (other, other_rect) in &buttons[index + 1..] {
            let overlap = rect.intersect(*other_rect);
            assert!(
                overlap.width() < 0.5 || overlap.height() < 0.5,
                "{code}: «{text}» y «{other}» se enciman"
            );
        }
    }
}

/// Arrastra el borde de la barra lateral hasta que no se achica más.
fn shrink_sidebar(harness: &mut Harness<'_, App>) {
    let (from, to) = (pos2(272.0, 230.0), pos2(100.0, 230.0));
    harness.hover_at(from);
    harness.run_steps(2);
    harness.drag_at(from);
    harness.run_steps(2);
    harness.hover_at(to);
    harness.run_steps(2);
    harness.drop_at(to);
    harness.run_steps(3);
}

#[test]
fn buttons_fit_at_the_minimum_size() {
    let _lock = one_at_a_time();
    let dir = tempfile::tempdir().unwrap();
    let root = workspace(dir.path());
    let window = Rect::from_min_size(pos2(0.0, 0.0), MIN_SIZE.into());
    let sidebar = Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(MIN_SIDEBAR, MIN_SIZE[1]));

    for (code, texts) in textos::all() {
        let saved = Saved::with_language(&code);
        let mut harness = app(&saved, None, MIN_SIZE);
        harness.run_steps(3);
        assert_buttons_fit(&code, window, &buttons(&harness, window));

        let mut harness = app(&saved, Some(root.clone()), MIN_SIZE);
        expect(&mut harness, &texts["sidebar.clone_missing.one"]);
        shrink_sidebar(&mut harness);
        // Los agentes y los repos van en una lista que se desplaza por detrás del pie: se mira lo
        // que está entero a la vista.
        let foot = picker(&harness).rect().top() - 12.0;
        let seen: Vec<_> = buttons(&harness, sidebar)
            .into_iter()
            .filter(|(text, rect)| rect.bottom() < foot || *text == texts["language.label"])
            .filter(|(_, rect)| rect.top() > TABS)
            .collect();
        assert!(seen.len() > 5, "{code}: {seen:?}");
        assert_buttons_fit(&code, sidebar, &seen);

        harness
            .get_by_label(&texts["add_repo.title"])
            .scroll_to_me();
        harness.run_steps(3);
        click(&mut harness, &texts["add_repo.title"]);
        expect(&mut harness, &texts["picker.signed_out"]);
        let own = |harness: &Harness<'_, App>, keys: &[&str]| {
            let wanted: Vec<_> = keys.iter().map(|key| &texts[*key]).collect();
            let found: Vec<_> = buttons(harness, window)
                .into_iter()
                .filter(|(text, _)| wanted.contains(&text))
                .collect();
            assert_eq!(found.len(), keys.len(), "{code}: {found:?}");
            found
        };
        let keys = [
            "picker.from_github",
            "picker.by_url",
            "github.connect",
            "picker.missing",
            "add_repo.submit",
            "confirm.cancel",
        ];
        assert_buttons_fit(&code, window, &own(&harness, &keys));
        click(&mut harness, &texts["picker.by_url"]);
        assert_buttons_fit(&code, window, &own(&harness, &keys[4..]));
        click(&mut harness, &texts["confirm.cancel"]);

        harness.get_by_label(&texts["sidebar.pull"]).scroll_to_me();
        harness.run_steps(3);
        click(&mut harness, &texts["sidebar.pull"]);
        click(&mut harness, &texts["tabs.close"].replace("%{name}", "ws"));
        expect(&mut harness, &texts["closing.detail"]);
        let dialog = own(&harness, &["closing.close", "closing.keep"]);
        assert_buttons_fit(&code, window, &dialog);

        // La ventana más alta: la de un agente nuevo.
        click(&mut harness, &texts["closing.keep"]);
        click(&mut harness, &texts["work.new_agent"]);
        expect(&mut harness, &texts["new_agent.where"]);
        assert_buttons_fit(
            &code,
            window,
            &own(&harness, &["confirm.cancel", "new_agent.start"]),
        );
    }
}

/// Los controles de la fila de ajustes del agente a la vista.
fn header(harness: &Harness<'_, App>, texts: &BTreeMap<String, String>) -> Vec<(String, Rect)> {
    let settings = [
        "settings.model",
        "settings.effort_title",
        "settings.mode_title",
    ];
    let settings = settings.map(|key| format!("{} ", texts[key]));
    let views = ["chat.title", "work.terminal"].map(|key| texts[key].clone());
    harness
        .root()
        .children_recursive()
        .filter_map(|node| {
            let kit = node.accesskit_node();
            let text = kit.label()?;
            let is_control = match kit.role() {
                Role::Button => settings.iter().any(|name| text.starts_with(name)),
                Role::RadioButton => views.contains(&text),
                _ => false,
            };
            is_control.then(|| (text, node.rect()))
        })
        .collect()
}

/// Que las filas de controles del encabezado no se toquen, en cada idioma.
fn assert_header_fits(harness: &mut Harness<'_, App>, state: &str) {
    /// El borde del selector de vista, que rodea sus dos opciones.
    const BORDER: f32 = 3.0;
    let window = Rect::from_min_size(pos2(0.0, 0.0), MIN_SIZE.into());
    for (code, texts) in textos::all() {
        rust_i18n::set_locale(&code);
        harness.run_steps(4);
        let state = format!("{code}, {state}");
        let seen = header(harness, &texts);
        assert_eq!(seen.len(), 5, "{state}: {seen:?}");
        assert_buttons_fit(&state, window, &seen);
        let (settings, views) = seen.split_at(3);
        for (setting, above) in settings {
            for (view, below) in views {
                let below = below.expand(BORDER);
                let apart = (below.left() - above.right()).max(below.top() - above.bottom());
                assert!(
                    apart >= 7.5,
                    "{state}: «{view}» queda a {apart} de «{setting}»"
                );
            }
        }
    }
}

#[test]
fn the_agent_header_fits_at_the_minimum_size() {
    let _lock = one_at_a_time();
    let setup = Setup::new();
    let root = setup.workspace("ws", &["api"]);
    let mut harness = setup.open(&root);
    start_agent(&mut harness, "hola", Some("api"));
    setup.arguments(&mut harness, "api", 1);
    harness.set_size(MIN_SIZE.into());
    assert_header_fits(&mut harness, "recién abierto");
    let models = [
        ("Opus 5.6", "high"),
        ("Opus 5.6", "xhigh"),
        ("Opus 5.6 (1M context)", "xhigh"),
        ("us.anthropic.claude-opus-5-6-v1:0", "high"),
    ];
    for (index, (model, effort)) in models.into_iter().enumerate() {
        let used = 40 + index;
        let data = serde_json::json!({
            "model": {"id": "claude-opus-5-6", "display_name": model},
            "effort": {"level": effort},
            "context_window": {"used_percentage": used},
        });
        setup.order("api", &format!("datos {data}"));
        expect(&mut harness, &format!("{used}%"));
        assert_header_fits(&mut harness, model);
    }
}

#[test]
fn the_rules_keep_the_language_in_view_and_the_git_notice_follows_it() {
    let _lock = one_at_a_time();
    let computer = Computer::new();
    computer.program("git", "echo git version 2.43.0");
    let dir = tempfile::tempdir().unwrap();
    let root = workspace(dir.path());
    fs::create_dir_all(root.join(".repodeck")).unwrap();
    fs::write(root.join(".repodeck/rules.json"), r#"{"maxFiles": 2}"#).unwrap();
    let accepted = AcceptedRules::new(computer.path("datos"));
    let saved = Saved::with_language("es");
    let mut harness = app_with(&saved, Some(root), SIZE, computer.environment());
    harness.run_steps(3);
    assert_eq!(accepted.language().unwrap().as_deref(), Some("es"));

    pick(&mut harness, "English");
    harness.run_steps(3);
    assert_eq!(accepted.language().unwrap().as_deref(), Some("en"));

    click(&mut harness, "Open a shell in the workspace");
    expect(&mut harness, "Update Git to use the rules");
    assert!(has(&harness, "You have version 2.43 and 2.54 is needed"));
    assert_no_spanish(&harness);
}

/// Ni lo visible ni los nombres para lectores de pantalla hablan de Claude. No hay excepciones: en
/// este workspace no se abre nada que solo exista en Claude Code.
fn assert_no_claude(harness: &mut Harness<'_, App>) {
    harness.run_steps(3);
    for text in on_screen(harness) {
        assert!(!text.contains("Claude"), "nombra a Claude: «{text}»");
    }
}

/// El botón del modelo, que además dice cuál es.
fn open_settings(harness: &mut Harness<'_, App>, texts: &BTreeMap<String, String>) {
    let start = format!("{} ", texts["settings.model"]);
    let button = on_screen(harness)
        .into_iter()
        .find(|text| text.starts_with(&start));
    click(harness, &button.unwrap());
    expect(harness, &texts["settings.apply"]);
}

#[test]
fn a_session_of_another_agent_never_says_claude() {
    let _lock = one_at_a_time();
    let others = [
        (Provider::Codex, "api", "No saved session found with ID"),
        (
            Provider::Antigravity,
            "agy-api",
            "warning: conversation \"SAVED\" not found",
        ),
    ];
    for (code, texts) in textos::all() {
        for (provider, orders, lost) in others {
            let name = provider.name();
            let text = |key: &str| texts[key].replace("%{agent}", name);
            let setup = Setup::new();
            install(&setup);
            let root = setup.workspace("ws", &["api"]);
            let open = || setup.open_with(&saved(&root, provider, &code), &root);
            let state = |key: &str| format!("{name}, {}, api", texts[key].to_lowercase());
            let title = "Moneda en los pedidos";
            let row = |key: &str| format!("{title}. {}", state(key));

            let mut harness = open();
            expect(&mut harness, name);
            assert_no_claude(&mut harness);
            click(&mut harness, &texts["agent.resume"]);
            expect(&mut harness, &row("work.state.idle"));
            assert_no_claude(&mut harness);

            setup.order(orders, "permiso");
            expect(&mut harness, &text("chat.permission"));
            assert_no_claude(&mut harness);
            open_settings(&mut harness, &texts);
            expect(&mut harness, &text("settings.when_done"));
            assert_no_claude(&mut harness);
            click(&mut harness, &texts["confirm.cancel"]);
            click(&mut harness, &texts["agent.restart"]);
            // El detalle de cada opción va pintado: no está entre lo que se puede leer.
            expect(&mut harness, &texts["restart.same"]);
            assert_no_claude(&mut harness);
            click(&mut harness, &texts["restart.new"]);
            expect_part(&mut harness, &text("restart.new_cuts"));
            assert_no_claude(&mut harness);
            click(&mut harness, &texts["confirm.cancel"]);
            click(&mut harness, &texts["tabs.close"].replace("%{name}", "ws"));
            expect(&mut harness, &texts["closing.detail"]);
            assert_no_claude(&mut harness);
            click(&mut harness, &texts["closing.keep"]);
            let waiting = texts["tabs.waiting.one"].replace("%{count}", "1");
            click(
                &mut harness,
                &format!("{}, {waiting}", texts["overview.title"]),
            );
            expect(&mut harness, &format!("{}, {title}", texts["overview.go"]));
            assert_no_claude(&mut harness);
            click(&mut harness, &format!("{}, {title}", texts["overview.go"]));

            // Una conversación nueva, de la que todavía no hay nada que retomar.
            setup.order(orders, "trabaja");
            expect(&mut harness, &row("work.state.working"));
            click(&mut harness, &texts["agent.restart"]);
            click(&mut harness, &texts["restart.new"]);
            let restart = harness.get_all_by_label(&texts["agent.restart"]).last();
            restart.unwrap().click();
            let fresh = format!("{name}. {}", state("work.state.idle"));
            expect(&mut harness, &fresh);
            assert_no_claude(&mut harness);
            click(&mut harness, &texts["agent.restart"]);
            expect(&mut harness, &texts["restart.unknown"]);
            assert!(!has(&harness, &texts["restart.same"]));
            assert_no_claude(&mut harness);
            click(&mut harness, &texts["confirm.cancel"]);
            open_settings(&mut harness, &texts);
            expect(&mut harness, &texts["settings.reopens_new"]);
            assert!(!has(&harness, &texts["settings.for_workspace"]));
            assert_no_claude(&mut harness);
            click(&mut harness, &texts["confirm.cancel"]);

            setup.order(orders, "sale 1");
            expect(&mut harness, &texts["agent.was_cut"]);
            assert_no_claude(&mut harness);
            drop(harness);

            fs::write(
                setup.computer.path("falla"),
                lost.replace("SAVED", SAVED_ID),
            )
            .unwrap();
            let mut harness = open();
            click(&mut harness, &texts["agent.resume"]);
            expect(&mut harness, &texts["agent.start_new"]);
            expect_part(&mut harness, &text("agent.forgotten"));
            assert_no_claude(&mut harness);
        }
    }
}

fn expect_part(harness: &mut Harness<'_, App>, part: &str) {
    let found = wait(|| {
        harness.step();
        on_screen(harness).iter().any(|text| text.contains(part))
    });
    assert!(found, "falta «{part}» entre {:#?}", on_screen(harness));
}
