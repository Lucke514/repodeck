//! El panel «Configurar» de punta a punta: lo que se elige en pantalla llega a los archivos.

use std::fs;
use std::path::Path;

use eframe::egui::{Key, Modifiers, accesskit::Role};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use repodeck::panel::{Panel, Request, Section};
use repodeck::workspace::Workspace;
use tempfile::TempDir;

struct State {
    panel: Panel,
    request: Option<Request>,
}

type Screen = Harness<'static, State>;

fn workspace() -> TempDir {
    rust_i18n::set_locale("es");
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("mi-workspace")).unwrap();
    Workspace::create(&dir.path().join("mi-workspace")).unwrap();
    dir
}

fn open(dir: &TempDir, section: Section) -> Screen {
    let state = State {
        panel: Panel::open(&dir.path().join("mi-workspace"), section),
        request: None,
    };
    let mut harness = Harness::builder()
        .with_size([1000.0, 760.0])
        .wgpu()
        .build_ui_state(
            |ui, state: &mut State| {
                if let Some(request) = state.panel.show(ui) {
                    state.request = Some(request);
                }
            },
            state,
        );
    harness.run_steps(3);
    harness
}

/// Con `REPODECK_CAPTURAS=<carpeta>`, deja una imagen para mirarla.
fn picture(screen: &mut Screen, name: &str) {
    if let Some(folder) = std::env::var_os("REPODECK_CAPTURAS") {
        let path = Path::new(&folder).join(format!("{name}.png"));
        screen.render().unwrap().save(path).unwrap();
    }
}

fn click(screen: &mut Screen, label: &str) {
    screen
        .get_all_by_label(label)
        .next()
        .unwrap_or_else(|| panic!("falta «{label}»"))
        .click();
    screen.run_steps(4);
}

fn read(dir: &TempDir, file: &str) -> String {
    fs::read_to_string(dir.path().join("mi-workspace").join(file)).unwrap()
}

#[test]
fn hiding_the_commit_signature_changes_only_that() {
    let dir = workspace();
    let mut screen = open(&dir, Section::Attribution);
    picture(&mut screen, "atribucion");
    click(&mut screen, "Ninguna");
    click(&mut screen, "Guardar");
    picture(&mut screen, "atribucion-guardada");
    let settings = read(&dir, ".claude/settings.json");
    assert!(settings.contains("\"commit\": \"\""), "{settings}");
    assert!(!settings.contains("\"pr\"") && !settings.contains("sessionUrl"));
    assert!(screen.query_by_label("Guardado").is_some());
}

#[test]
fn leaving_with_changes_asks_first() {
    let dir = workspace();
    let mut screen = open(&dir, Section::Attribution);
    click(&mut screen, "No incluir");
    click(&mut screen, "Volver a los agentes");
    picture(&mut screen, "sin-guardar");
    assert!(screen.state().request.is_none());
    click(&mut screen, "Seguir editando");
    click(&mut screen, "Volver a los agentes");
    click(&mut screen, "Guardar y cerrar");
    assert_eq!(screen.state().request, Some(Request::Close));
    assert!(read(&dir, ".claude/settings.json").contains("\"sessionUrl\": false"));
}

#[test]
fn a_personal_model_stays_on_this_computer() {
    let dir = workspace();
    let mut screen = open(&dir, Section::Permissions);
    screen
        .get_all_by_role_and_label(Role::ComboBox, "Modelo")
        .next()
        .unwrap()
        .click();
    screen.run_steps(4);
    click(&mut screen, "Haiku");
    click(&mut screen, "Agregar regla");
    screen.get_by_label("Regla").focus();
    screen.run_steps(2);
    screen.get_by_label("Regla").type_text("Bash(npm test *)");
    screen.run_steps(2);
    picture(&mut screen, "permisos");
    click(&mut screen, "Agregar");
    click(&mut screen, "Guardar");
    picture(&mut screen, "permisos-guardados");
    assert!(read(&dir, ".claude/settings.local.json").contains("haiku"));
    assert!(read(&dir, ".claude/settings.json").contains("Bash(npm test *)"));
}

#[test]
fn instructions_are_saved_as_written() {
    let dir = workspace();
    let before = read(&dir, "CLAUDE.md");
    let mut screen = open(&dir, Section::Instructions);
    picture(&mut screen, "instrucciones");
    screen.get_by_role(Role::MultilineTextInput).focus();
    screen.run_steps(2);
    screen.key_press_modifiers(Modifiers::COMMAND, Key::End);
    screen
        .get_by_role(Role::MultilineTextInput)
        .type_text("@docs/a.md");
    screen.run_steps(3);
    screen.key_press_modifiers(Modifiers::COMMAND, Key::S);
    screen.run_steps(3);
    picture(&mut screen, "instrucciones-guardadas");
    assert_eq!(read(&dir, "CLAUDE.md"), before + "@docs/a.md");
}
