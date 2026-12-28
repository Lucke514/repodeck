//! El panel «Configurar» de punta a punta: lo que se elige en pantalla llega a los archivos.

use std::fs;
use std::path::Path;

use eframe::egui::{self, Key, Modifiers, accesskit::Role};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use repodeck::core::scripts::Reviewed;
use repodeck::core::workspace::Workspace;
use repodeck::features::panel::{Host, Panel, Request, Section};
use repodeck::services::guard::Guard;
use repodeck::services::tools::Tools;
use tempfile::TempDir;

struct State {
    panel: Panel,
    request: Option<Request>,
    tools: Tools,
    guard: Guard,
    reviewed: Reviewed,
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
        tools: Tools::default(),
        guard: Guard::new("repodeck", dir.path().join("datos"), None),
        reviewed: Reviewed::new(),
    };
    let mut harness = Harness::builder()
        .with_size([1000.0, 760.0])
        .wgpu()
        .build_ui_state(
            |ui, state: &mut State| {
                // Un archivo puede traer signos que las fuentes de la app no tienen.
                ui.ctx()
                    .set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
                let mut host = Host {
                    tools: &state.tools,
                    guard: &state.guard,
                    repos: &["api".to_owned()],
                    reviewed: &mut state.reviewed,
                };
                if let Some(request) = state.panel.show(ui, &mut host) {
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

/// Espera algo que se hace en otro hilo.
fn expect(screen: &mut Screen, label: &str) {
    for _ in 0..200 {
        screen.run_steps(1);
        if screen.query_all_by_label(label).next().is_some() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    picture(screen, "falta");
    panic!("no apareció «{label}»");
}

fn type_in(screen: &mut Screen, label: &str, text: &str) {
    screen.get_by_label(label).focus();
    screen.run_steps(2);
    screen.get_by_label(label).type_text(text);
    screen.run_steps(2);
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

const DEPLOY: &str = "---\nname: desplegar\ndescription: Publica una versión.\n\
    allowed-tools: Bash(ssh *)\n---\nEstado: !`git status --short`\n";

#[test]
fn a_skill_is_reviewed_loaded_turned_off_and_removed() {
    let dir = workspace();
    let source = dir.path().join("desplegar");
    write(&source.join("SKILL.md"), DEPLOY);
    write(&source.join("publicar.sh"), "#!/bin/sh\n");
    let mut screen = open(&dir, Section::Skills);
    picture(&mut screen, "skills");
    click(&mut screen, "Desde una carpeta");
    assert!(matches!(
        screen.state().request,
        Some(Request::PickFolder(_))
    ));
    screen.state_mut().panel.picked(Some(source));
    screen.run_steps(3);
    picture(&mut screen, "skill-revision");
    let copied = dir.path().join("mi-workspace/.claude/skills/desplegar");
    assert!(!copied.exists());
    click(&mut screen, "Cargar skill");
    assert!(copied.join("publicar.sh").is_file());

    click(&mut screen, "Apagar para mí");
    assert!(read(&dir, ".claude/settings.local.json").contains("\"desplegar\": \"off\""));
    expect(&mut screen, "Apagada solo para ti");
    picture(&mut screen, "skills-lista");
    click(&mut screen, "Quitar");
    picture(&mut screen, "skill-quitar");
    assert!(copied.exists());
    let quit = screen.get_all_by_label("Quitar").last().unwrap();
    quit.click();
    screen.run_steps(4);
    assert!(!copied.exists());
}

#[test]
fn a_skill_comes_from_a_git_repo() {
    let dir = workspace();
    let repo = dir.path().join("skills.git");
    write(&repo.join("a/una/SKILL.md"), DEPLOY);
    write(&repo.join("a/dos/SKILL.md"), DEPLOY);
    for args in [
        &["init", "-q"][..],
        &["add", "."],
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "commit",
            "-qm",
            "x",
        ],
    ] {
        let mut git = std::process::Command::new("git");
        assert!(
            git.current_dir(&repo)
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    let mut screen = open(&dir, Section::Skills);
    click(&mut screen, "Desde un repo de Git");
    type_in(
        &mut screen,
        "Url del repo",
        &format!("file://{}", repo.display()),
    );
    click(&mut screen, "Ver qué trae");
    expect(&mut screen, "¿Cuáles quieres cargar?");
    click(&mut screen, "dos");
    click(&mut screen, "una");
    picture(&mut screen, "skills-elegir");
    click(&mut screen, "Revisar");
    click(&mut screen, "Cargar skill");
    click(&mut screen, "Cargar skill");
    for name in ["una", "dos"] {
        let path = dir.path().join("mi-workspace/.claude/skills").join(name);
        assert!(path.join("SKILL.md").is_file(), "{name}");
    }
}

#[test]
fn an_agent_is_written_and_explained() {
    let dir = workspace();
    let mut screen = open(&dir, Section::Agents);
    click(&mut screen, "Escribirlo yo");
    type_in(&mut screen, "Nombre", "seguridad-api");
    type_in(&mut screen, "Cuándo usarlo", "Antes de un pull request");
    picture(&mut screen, "subagente-editar");
    click(&mut screen, "Guardar");
    let text = read(&dir, ".claude/agents/seguridad-api.md");
    assert!(text.starts_with("---\nname: seguridad-api\n"), "{text}");
    assert!(text.contains("tools: Read, Grep, Glob"));
    picture(&mut screen, "subagentes");
    click(&mut screen, "Ver");
    picture(&mut screen, "subagente-ficha");
    assert!(screen.query_by_label("Solo puede leer y buscar").is_some());
}

#[test]
fn a_foreign_script_is_seen_before_it_runs() {
    let dir = workspace();
    let path = dir.path().join("mi-workspace/.claude/scripts/saluda.sh");
    write(&path, "# Saluda al equipo.\necho hola\n");
    let mut screen = open(&dir, Section::Scripts);
    picture(&mut screen, "scripts");
    click(&mut screen, "Correr");
    picture(&mut screen, "script-revision");
    assert!(
        screen
            .query_by_label("Revisa saluda.sh antes de correrlo")
            .is_some()
    );
    type_in(&mut screen, "Argumentos (opcional)", "a 'b c'");
    screen.get_all_by_label("Correr").last().unwrap().click();
    screen.run_steps(4);
    let Some(Request::Run { label, argv }) = screen.state().request.clone() else {
        panic!("no pidió correrlo");
    };
    assert_eq!(label, "saluda.sh");
    let path = path.canonicalize().unwrap().display().to_string();
    assert_eq!(argv[0], "sh");
    assert!(argv[1].ends_with("saluda.sh"), "{argv:?} {path}");
    assert_eq!(argv[2..], ["a", "b c"]);
    // Ya lo vio: la segunda vez no vuelve a mostrar el código.
    click(&mut screen, "Correr");
    assert!(screen.query_by_label("Correr saluda.sh").is_some());
}

#[test]
fn sdd_turns_off_and_another_skill_takes_over() {
    let dir = workspace();
    let other = dir.path().join("mi-workspace/.claude/skills/otra/SKILL.md");
    write(
        &other,
        "---\ndescription: x\nmetadata:\n  sdd-backlog: ideas\n---\n",
    );
    let mut screen = open(&dir, Section::Sdd);
    picture(&mut screen, "sdd");
    let switch = "Usar SDD en este workspace";
    screen.get_by_role_and_label(Role::Switch, switch).click();
    screen.run_steps(4);
    assert!(read(&dir, ".claude/settings.json").contains("\"spec-driven\": \"off\""));
    screen.get_by_role_and_label(Role::Switch, switch).click();
    screen.run_steps(4);
    assert!(!read(&dir, ".claude/settings.json").contains("spec-driven"));

    click(&mut screen, "Otra skill");
    screen
        .get_by_role_and_label(Role::ComboBox, "Skill")
        .click();
    screen.run_steps(4);
    click(&mut screen, "otra");
    picture(&mut screen, "sdd-otra");
    click(&mut screen, "Guardar");
    let config = read(&dir, ".claude/sdd.json");
    assert!(config.contains("\"backlog\": \"ideas\""), "{config}");
    assert!(read(&dir, ".claude/settings.json").contains("\"spec-driven\": \"off\""));
}

/// Cierra el panel como lo haría la app, con algo abierto, y elige guardar.
fn save_and_close(screen: &mut Screen) {
    assert!(!screen.state_mut().panel.ask_to_close());
    screen.run_steps(4);
    click(screen, "Guardar y cerrar");
}

/// Escribe en el editor de un script.
fn type_code(screen: &mut Screen, text: &str) {
    screen.get_by_role(Role::MultilineTextInput).focus();
    screen.run_steps(2);
    screen.get_by_role(Role::MultilineTextInput).type_text(text);
    screen.run_steps(2);
}

#[test]
fn saving_and_closing_keeps_the_open_subagent() {
    let dir = workspace();
    let mut screen = open(&dir, Section::Agents);
    click(&mut screen, "Escribirlo yo");
    type_in(&mut screen, "Nombre", "seguridad");
    type_in(&mut screen, "Cuándo usarlo", "Antes de publicar");
    save_and_close(&mut screen);
    assert_eq!(screen.state().request, Some(Request::Close));
    let text = read(&dir, ".claude/agents/seguridad.md");
    assert!(text.contains("Antes de publicar"), "{text}");
}

#[test]
fn a_subagent_that_cannot_be_saved_stays_open() {
    let dir = workspace();
    let mut screen = open(&dir, Section::Agents);
    click(&mut screen, "Escribirlo yo");
    type_in(&mut screen, "Nombre", "sin-descripcion");
    save_and_close(&mut screen);
    assert_eq!(screen.state().request, None);
    assert!(screen.query_by_label("Cuándo usarlo").is_some());
    let file = "mi-workspace/.claude/agents/sin-descripcion.md";
    assert!(!dir.path().join(file).exists());
}

#[test]
fn saving_and_closing_keeps_the_open_script() {
    let dir = workspace();
    let path = dir.path().join("mi-workspace/.claude/scripts/saluda.sh");
    write(&path, "echo hola\n");
    let mut screen = open(&dir, Section::Scripts);
    click(&mut screen, "Editar");
    type_code(&mut screen, "echo chao");
    save_and_close(&mut screen);
    assert_eq!(screen.state().request, Some(Request::Close));
    assert!(read(&dir, ".claude/scripts/saluda.sh").contains("echo chao"));
}

#[test]
fn a_script_changed_on_disk_is_chosen_before_closing() {
    let dir = workspace();
    let path = dir.path().join("mi-workspace/.claude/scripts/saluda.sh");
    write(&path, "echo hola\n");
    let mut screen = open(&dir, Section::Scripts);
    click(&mut screen, "Editar");
    type_code(&mut screen, "echo mio");
    write(&path, "echo ajeno\n");
    // La segunda vez ya se ven las dos versiones, y tampoco elige por la persona.
    for _ in 0..2 {
        save_and_close(&mut screen);
        assert_eq!(screen.state().request, None);
        assert_eq!(read(&dir, ".claude/scripts/saluda.sh"), "echo ajeno\n");
        assert!(screen.query_by_label("Tu versión").is_some());
    }
}

#[test]
fn broken_settings_show_where_and_are_read_again() {
    let dir = workspace();
    let path = dir.path().join("mi-workspace/.claude/settings.json");
    write(
        &path,
        "{\n  \"attribution\": {\n    \"commit\": \"\"\n    \"pr\": \"\"\n  }\n}\n",
    );
    let mut screen = open(&dir, Section::Attribution);
    picture(&mut screen, "ajustes-error");
    assert!(
        screen
            .query_by_label("tiene un error en la línea 3: falta una coma.")
            .is_some()
    );
    assert!(screen.query_by_label("Commits").is_none());
    click(&mut screen, "Volver a leer");
    screen.run_steps(3);
    click(&mut screen, "Abrir el archivo");
    screen.run_steps(3);
    let request = screen.state_mut().request.take();
    assert!(matches!(request, Some(Request::Edit(asked)) if asked == path));

    // Al corregirlo, el aviso se va solo.
    write(&path, "{}");
    screen.run_steps(3);
    assert!(screen.query_by_label("Volver a leer").is_none());
    assert!(screen.query_by_label("Commits").is_some());
}
