//! Definir algo conversando con Claude, con un `claude` de mentira que escribe en su borrador.

mod comun;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use eframe::egui::{MissingGlyphPolicy, accesskit::Role};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use repodeck::app::{App, Environment};
use repodeck::core::workspace::Workspace;
use repodeck::services::storage;
use repodeck::services::tools::Tools;
use tempfile::TempDir;

use comun::studio::FAKE_CLAUDE;
use comun::{Saved, click, expect, has, wait};

fn home() -> &'static Path {
    static HOME: OnceLock<TempDir> = OnceLock::new();
    HOME.get_or_init(|| {
        let home = tempfile::tempdir().unwrap();
        let claude = home.path().join("bin/claude");
        fs::create_dir(home.path().join("bin")).unwrap();
        fs::write(&claude, FAKE_CLAUDE).unwrap();
        fs::set_permissions(&claude, fs::Permissions::from_mode(0o755)).unwrap();
        let profile = "PATH=\"$HOME/bin:$PATH\"\n";
        fs::write(home.path().join(".bash_profile"), profile).unwrap();
        // SAFETY: cada prueba pasa por aquí antes de leer el entorno o abrir otro hilo.
        unsafe {
            std::env::set_var("HOME", home.path());
            std::env::set_var("SHELL", "/bin/bash");
            std::env::remove_var("XDG_DATA_HOME");
            std::env::remove_var("CLAUDE_CONFIG_DIR");
        }
        home
    })
    .path()
}

struct Case {
    root: PathBuf,
    screen: Harness<'static, App>,
    _dir: TempDir,
}

/// El panel abierto en una sección.
fn open(section: &str, files: &[(&str, &str)]) -> Case {
    home();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("mi-workspace");
    fs::create_dir(&root).unwrap();
    Workspace::create(&root).unwrap();
    for (file, text) in files {
        let path = root.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let saved = Saved::with_language("es");
    let environment = Environment::default();
    let size = [1280.0, 800.0];
    let mut screen = comun::app_with(&saved, Some(root.clone()), size, environment);
    // Un archivo puede traer signos que las fuentes de la prueba no tienen.
    screen
        .ctx
        .set_missing_glyph_policy(MissingGlyphPolicy::Tofu);
    click(&mut screen, "Configurar");
    click(&mut screen, section);
    Case {
        root,
        screen,
        _dir: dir,
    }
}

impl Case {
    fn ask(&mut self, field: &str, prompt: &str, button: &str) {
        let role = Role::MultilineTextInput;
        self.screen.get_by_role_and_label(role, field).focus();
        self.screen.run_steps(2);
        let input = self.screen.get_by_role_and_label(role, field);
        input.type_text(prompt);
        self.screen.run_steps(2);
        click(&mut self.screen, button);
    }

    /// Con qué abrieron Claude la última vez en este workspace.
    fn arguments(&self) -> String {
        let folder = self.root.parent().unwrap().file_name().unwrap();
        fs::read_to_string(home().join(folder)).unwrap_or_default()
    }

    fn read(&self, file: &str) -> String {
        fs::read_to_string(self.root.join(file)).unwrap_or_default()
    }

    /// Con `REPODECK_CAPTURAS=<carpeta>`, deja una imagen para mirarla.
    fn picture(&mut self, name: &str) {
        if let Some(folder) = std::env::var_os("REPODECK_CAPTURAS") {
            let path = Path::new(&folder).join(format!("{name}.png"));
            self.screen.render().unwrap().save(path).unwrap();
        }
    }
}

#[test]
fn a_skill_is_defined_by_talking_and_saved_after_reviewing_it() {
    let mut case = open("Skills", &[]);
    click(&mut case.screen, "Crear con Claude");
    case.picture("crear-pedido");
    case.ask(
        "¿Qué quieres enseñarle a Claude?",
        "una skill para las respuestas de la API",
        "Conversar con Claude",
    );
    expect(&mut case.screen, "Guardar skill");
    case.picture("crear-skill");
    assert_eq!(case.read(".claude/skills/respuestas-api/SKILL.md"), "");
    let arguments = case.arguments();
    assert!(arguments.contains("--strict-mcp-config"), "{arguments}");

    // Lo conversado se lee en globos, y se le puede pedir algo más.
    expect(&mut case.screen, "Claude: Listo, está en el borrador");
    let field = Role::TextInput;
    let message = case.screen.get_by_role_and_label(field, "Tu mensaje");
    message.focus();
    case.screen.run_steps(2);
    let message = case.screen.get_by_role_and_label(field, "Tu mensaje");
    message.type_text("agrega meta");
    case.screen.run_steps(2);
    click(&mut case.screen, "Enviar");
    assert!(wait(|| {
        case.screen.step();
        let changed = case.screen.query_by_label_contains("2. Agrega meta.");
        changed.is_some()
    }));
    expect(&mut case.screen, "Descartar");
    case.picture("crear-skill-cambio");

    // Salir con un borrador pregunta primero, y no pierde nada si la persona se arrepiente.
    click(&mut case.screen, "Descartar");
    click(&mut case.screen, "Seguir conversando");
    click(&mut case.screen, "Guardar skill");
    assert!(
        case.read(".claude/skills/respuestas-api/SKILL.md")
            .contains("data y error")
    );
    expect(&mut case.screen, "/respuestas-api");
}

#[test]
fn claude_asks_with_buttons_and_gets_the_answer() {
    let mut case = open("Skills", &[]);
    click(&mut case.screen, "Crear con Claude");
    case.ask(
        "¿Qué quieres enseñarle a Claude?",
        "tengo una duda",
        "Conversar con Claude",
    );
    expect(&mut case.screen, "data, error y meta");
    expect(&mut case.screen, "Tú: tengo una duda");
    case.picture("crear-pregunta");
    click(&mut case.screen, "data, error y meta");
    let drafts = storage::data_dir().unwrap();
    assert!(wait(|| {
        case.screen.step();
        let answers = std::process::Command::new("grep")
            .args(["-rl", "¿Cuál dejamos?\":\"data, error y meta"])
            .arg(&drafts)
            .output();
        answers.is_ok_and(|found| !found.stdout.is_empty())
    }));
}

#[test]
fn a_subagent_shows_its_card_and_can_be_edited_by_hand() {
    let mut case = open("Subagentes", &[]);
    click(&mut case.screen, "Crear con Claude");
    case.ask(
        "¿Qué rol necesitas en tu equipo?",
        "un rol que revise la seguridad",
        "Conversar con Claude",
    );
    expect(&mut case.screen, "Revisor de seguridad");
    case.picture("crear-subagente");
    click(&mut case.screen, "Editar");
    case.picture("crear-subagente-editar");
    click(&mut case.screen, "Listo");
    click(&mut case.screen, "Guardar subagente");
    assert!(
        case.read(".claude/agents/seguridad.md")
            .contains("Busca datos")
    );
}

#[test]
fn changing_a_script_shows_what_changes_and_keeps_the_rest() {
    let before = "# Saluda a todos.\nprint(\"hola\")\n";
    let mut case = open("Scripts", &[(".claude/scripts/saludar.py", before)]);
    click(&mut case.screen, "Más opciones de saludar.py");
    click(&mut case.screen, "Cambiar con Claude");
    case.ask(
        "¿Qué quieres cambiar?",
        "editar el saludo",
        "Conversar con Claude",
    );
    assert!(wait(|| {
        case.screen.step();
        case.screen.query_by_label_contains("chao").is_some()
    }));
    case.picture("cambiar-script");
    click(&mut case.screen, "Guardar script");
    case.picture("cambiar-script-revisar");
    assert_eq!(case.read(".claude/scripts/saludar.py"), before);
    click(&mut case.screen, "Guardar");
    assert!(case.read(".claude/scripts/saludar.py").contains("chao"));
}

#[test]
fn a_suggestion_that_gives_permissions_is_accepted_apart() {
    let mut case = open("Sugerencias", &[]);
    let (settings, instructions) = (case.read(".claude/settings.json"), case.read("CLAUDE.md"));
    case.picture("sugerencias");
    case.ask("Pídele un cambio a Claude", "dale permiso de push", "Pedir");
    // Solo el CLAUDE.md viene marcado.
    expect(&mut case.screen, "Aplicar 1 cambio");
    case.picture("sugerencia");
    assert_eq!(case.read("CLAUDE.md"), instructions);
    click(
        &mut case.screen,
        "Entiendo y quiero incluir .claude/settings.json",
    );
    click(&mut case.screen, "Incluir CLAUDE.md");
    click(&mut case.screen, "Aplicar 1 cambio");
    assert_ne!(case.read(".claude/settings.json"), settings);
    assert_eq!(case.read("CLAUDE.md"), instructions);
    assert!(has(&case.screen, "Guardado"));
}

#[test]
fn when_claude_closes_the_draft_stays_and_can_be_retried() {
    let mut case = open("Sugerencias", &[]);
    case.ask("Pídele un cambio a Claude", "falla", "Pedir");
    expect(&mut case.screen, "Claude se cerró");
    case.picture("crear-cortado");
    click(&mut case.screen, "Intentar de nuevo");
    assert!(wait(|| {
        case.screen.step();
        case.arguments().starts_with("--resume")
    }));
    click(&mut case.screen, "Cancelar");
    expect(&mut case.screen, "Pídele un cambio a Claude");
}

#[test]
fn continuing_in_a_session_asks_about_unsaved_changes() {
    let before = "uno\n";
    let mut case = open("Instrucciones", &[("CLAUDE.md", before)]);
    case.screen.get_by_role(Role::MultilineTextInput).focus();
    case.screen.run_steps(2);
    case.screen
        .get_by_role(Role::MultilineTextInput)
        .type_text("sin guardar ");
    case.screen.run_steps(2);
    click(&mut case.screen, "Sugerencias");
    case.ask("Pídele un cambio a Claude", "dale permiso de push", "Pedir");
    expect(&mut case.screen, "Aplicar 1 cambio");

    click(&mut case.screen, "Seguir en una sesión");
    expect(&mut case.screen, "Tienes cambios sin guardar");
    // Si se arrepiente, la conversación sigue donde estaba.
    click(&mut case.screen, "Seguir editando");
    expect(&mut case.screen, "Aplicar 1 cambio");
    click(&mut case.screen, "Seguir en una sesión");
    click(&mut case.screen, "Guardar y cerrar");
    assert!(case.read("CLAUDE.md").contains("sin guardar"));
    assert!(!has(&case.screen, "Aplicar 1 cambio"));
}

#[test]
fn what_cannot_be_saved_before_the_session_is_shown() {
    let mut case = open("Instrucciones", &[("CLAUDE.md", "uno\n")]);
    case.screen.get_by_role(Role::MultilineTextInput).focus();
    case.screen.run_steps(2);
    case.screen
        .get_by_role(Role::MultilineTextInput)
        .type_text("sin guardar ");
    case.screen.run_steps(2);
    click(&mut case.screen, "Sugerencias");
    case.ask("Pídele un cambio a Claude", "dale permiso de push", "Pedir");
    expect(&mut case.screen, "Aplicar 1 cambio");
    // Alguien cambió la misma línea: hay que elegir antes de seguir.
    fs::write(case.root.join("CLAUDE.md"), "otra\n").unwrap();
    click(&mut case.screen, "Seguir en una sesión");
    click(&mut case.screen, "Guardar y cerrar");
    expect(&mut case.screen, "CLAUDE.md cambió mientras lo editabas");
    assert_eq!(case.read("CLAUDE.md"), "otra\n");
}

#[test]
fn sin_claude_el_asistente_lo_dice_y_no_abre_nada() {
    let home = home();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("mi-workspace");
    fs::create_dir(&root).unwrap();
    Workspace::create(&root).unwrap();
    // Un shell que solo encuentra Codex, aunque este computador tenga otros agentes.
    let program = |name: &str, text: &str| {
        let path = dir.path().join(name);
        fs::write(&path, format!("#!/bin/sh\n{text}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path.display().to_string()
    };
    program("codex", "exit 0");
    let path = format!("PATH={}:/usr/bin:/bin", dir.path().display());
    let shell = program(
        "bash",
        &format!("{path}; export PATH; shift 2; exec /bin/sh \"$@\""),
    );
    let environment = Environment {
        tools: Tools::new(shell, Duration::from_secs(20)),
        ..Environment::default()
    };
    let saved = Saved::with_language("es");
    let size = [1280.0, 800.0];
    let mut screen = comun::app_with(&saved, Some(root), size, environment);
    // Ya se sabe qué hay instalado.
    assert!(wait(|| {
        screen.step();
        screen
            .query_by_label_contains("Claude Code y Antigravity")
            .is_some()
    }));
    click(&mut screen, "Configurar");
    click(&mut screen, "Skills");
    click(&mut screen, "Crear con Claude");
    let field = "¿Qué quieres enseñarle a Claude?";
    let role = Role::MultilineTextInput;
    screen.get_by_role_and_label(role, field).focus();
    screen.run_steps(2);
    screen
        .get_by_role_and_label(role, field)
        .type_text("una skill");
    screen.run_steps(2);
    click(&mut screen, "Conversar con Claude");
    expect(&mut screen, "Esto funciona con Claude Code");
    expect(
        &mut screen,
        "El asistente de Configurar usa Claude Code, y no está instalado. Lo demás funciona \
         con el agente que tienes.",
    );
    click(&mut screen, "Volver");
    assert!(!has(&screen, "Esto funciona con Claude Code"));
    // Lo escrito sigue ahí, y no se abrió ni falló nada.
    let value = screen.get_by_role_and_label(role, field).value();
    assert_eq!(value.as_deref(), Some("una skill"));
    assert!(!has(&screen, "Claude se cerró"));
    assert!(!home.join(dir.path().file_name().unwrap()).exists());
}
