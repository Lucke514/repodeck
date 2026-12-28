//! El panel «Configurar» de punta a punta: lo que se elige en pantalla llega a los archivos.

mod comun;

use std::fs;
use std::num::NonZeroU32;
use std::path::Path;

use eframe::egui::{self, Key, Modifiers, accesskit::Role};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use repodeck::core::rules::{RuleSet, Rules, file};
use repodeck::core::scripts::Reviewed;
use repodeck::core::workspace::Workspace;
use repodeck::features::panel::{Host, Panel, Request, Section};
use repodeck::services::accepted_rules::{AcceptedRules, State as Accepted};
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
    open_sized(dir, section, [1000.0, 760.0])
}

fn open_sized(dir: &TempDir, section: Section, size: [f32; 2]) -> Screen {
    let state = State {
        panel: Panel::open(&dir.path().join("mi-workspace"), section),
        request: None,
        tools: Tools::default(),
        guard: Guard::new("repodeck", dir.path().join("datos"), None),
        reviewed: Reviewed::new(),
    };
    let mut harness = Harness::builder().with_size(size).wgpu().build_ui_state(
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
    let mut screen = open(&dir, Section::Rules);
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
    let mut screen = open(&dir, Section::Rules);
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
    let mut screen = open(&dir, Section::Rules);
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

/// La propuesta, como queda en el archivo.
const PROPOSAL: &str = r#"{
  "signature": "remove",
  "types": ["feat", "fix", "docs", "refactor", "test", "chore"],
  "maxFiles": 20,
  "protectedBranches": { "main": true }
}
"#;

/// Un workspace con este archivo de reglas, con la sección abierta.
fn with_rules(text: &str) -> (TempDir, Screen) {
    let dir = workspace();
    write_rules(&dir, text);
    let screen = open(&dir, Section::Rules);
    (dir, screen)
}

fn rules_file(dir: &TempDir) -> std::path::PathBuf {
    dir.path().join("mi-workspace").join(file::PATH)
}

fn write_rules(dir: &TempDir, text: &str) {
    write(&rules_file(dir), text);
}

fn rules(dir: &TempDir) -> Rules {
    file::parse(&read(dir, file::PATH)).unwrap()
}

/// Lo que rige en este computador.
fn accepted(dir: &TempDir) -> Accepted {
    let accepted = AcceptedRules::new(dir.path().join("datos"));
    accepted
        .read(&dir.path().join("mi-workspace"))
        .unwrap()
        .state
}

/// Al volver a la sección se mira el archivo, sin esperar.
fn look_again(screen: &mut Screen) {
    click(screen, "Scripts");
    click(screen, "Reglas");
}

fn shows(screen: &Screen, label: &str) -> bool {
    screen.query_all_by_label(label).next().is_some()
}

/// Reemplaza lo que dice un campo.
fn retype(screen: &mut Screen, label: &str, text: &str) {
    screen.get_by_label(label).focus();
    screen.run_steps(2);
    screen.key_press_modifiers(Modifiers::COMMAND, Key::A);
    screen.get_by_label(label).type_text(text);
    screen.run_steps(2);
}

/// Escribe en un campo de una lista y pulsa Enter.
fn add(screen: &mut Screen, label: &str, text: &str) {
    retype(screen, label, text);
    screen.key_press(Key::Enter);
    screen.run_steps(3);
}

fn press(screen: &mut Screen, label: &str, index: usize) {
    screen.get_all_by_label(label).nth(index).unwrap().click();
    screen.run_steps(4);
}

fn number(value: u32) -> Option<NonZeroU32> {
    NonZeroU32::new(value)
}

#[test]
fn reglas_se_activan_solo_cuando_se_pide() {
    let dir = workspace();
    let mut screen = open(&dir, Section::Rules);
    assert!(shows(&screen, "Propuesta para empezar"));
    assert!(!rules_file(&dir).exists());
    assert!(screen.state_mut().panel.ask_to_close());

    click(&mut screen, "Activar reglas");
    assert_eq!(rules(&dir).shared, RuleSet::proposed());
    assert!(read(&dir, ".claude/settings.json").contains("\"commit\": \"\""));
    assert_eq!(accepted(&dir), Accepted::InForce(rules(&dir)));
    assert!(shows(&screen, "Guardado"));
    assert!(shows(
        &screen,
        "Rigen para quien abra este workspace en RepoDeck."
    ));
    assert!(screen.state_mut().panel.ask_to_close());
}

#[test]
fn reglas_cada_una_se_cambia_y_se_guarda() {
    let (dir, mut screen) = with_rules(PROPOSAL);
    add(&mut screen, "Nuevo tipo", "perf");
    // Repetido, con espacios o con signos: no se agrega.
    add(&mut screen, "Nuevo tipo", "perf");
    add(&mut screen, "Nuevo tipo", "a b");
    add(&mut screen, "Nuevo tipo", "feat(api)");
    add(&mut screen, "Nuevo tipo", "");
    click(&mut screen, "Quitar docs");
    add(&mut screen, "Otra rama", "release");
    add(&mut screen, "Otra rama", "dos palabras");
    retype(&mut screen, "Máximo de archivos", "35");
    click(&mut screen, "La principal de cada repo");
    click(&mut screen, "La principal de este workspace");
    assert_eq!(rules(&dir).shared, RuleSet::proposed());
    click(&mut screen, "Guardar");

    let saved = rules(&dir).shared;
    let kinds = saved.types.unwrap();
    assert_eq!(*kinds, ["feat", "fix", "refactor", "test", "chore", "perf"]);
    assert_eq!(saved.max_files, number(35));
    let branches = saved.protected_branches.unwrap();
    assert!(!branches.main && branches.workspace);
    assert_eq!(Vec::from_iter(branches.others), ["release"]);
    assert_eq!(accepted(&dir), Accepted::InForce(rules(&dir)));

    // Cero y vacío no son un máximo.
    retype(&mut screen, "Máximo de archivos", "0");
    assert!(screen.state_mut().panel.ask_to_close());
    // Lo escrito y sin agregar también se guarda.
    retype(&mut screen, "Nuevo tipo", "build");
    click(&mut screen, "Guardar");
    assert!(
        rules(&dir)
            .shared
            .types
            .unwrap()
            .contains(&"build".to_owned())
    );
}

#[test]
fn reglas_la_firma_de_los_commits_es_un_solo_control() {
    let (dir, mut screen) = with_rules(PROPOSAL);
    press(&mut screen, "La de Claude Code", 0);
    click(&mut screen, "Guardar");
    assert_eq!(rules(&dir).shared.signature, None);
    click(&mut screen, "Quitarla");
    click(&mut screen, "Guardar");
    assert!(rules(&dir).shared.signature.is_some());
    assert!(read(&dir, ".claude/settings.json").contains("\"commit\": \"\""));
    press(&mut screen, "Escribir la mía", 0);
    // El campo del texto propio deja el pie fuera de la ventana.
    screen.key_press_modifiers(Modifiers::COMMAND, Key::S);
    screen.run_steps(3);
    assert_eq!(rules(&dir).shared.signature, None);
    assert!(read(&dir, ".claude/settings.json").contains("Hecho con ayuda de IA"));
}

#[test]
fn reglas_apagarlas_todas_es_valido() {
    let (dir, mut screen) = with_rules(PROPOSAL);
    press(&mut screen, "La de Claude Code", 0);
    click(&mut screen, "Mensajes con la forma tipo: descripción");
    click(&mut screen, "Máximo de archivos por commit");
    click(&mut screen, "La principal de cada repo");
    click(&mut screen, "Guardar");
    assert_eq!(rules(&dir), Rules::default());
    assert!(shows(&screen, "Propuesta para empezar"));
}

#[test]
fn reglas_las_excepciones_de_cada_repo() {
    let text = r#"{"maxFiles": 20, "types": ["fix"], "repos": {"viejo": {"maxFiles": 5}}}"#;
    let (dir, mut screen) = with_rules(text);
    assert!(shows(&screen, "Máximo 5 archivos"));
    click(&mut screen, "Cambiar excepciones");
    // Firma, formato, máximo y ramas, en ese orden.
    press(&mut screen, "Cambiar en api", 0);
    press(&mut screen, "Cambiar en api", 0);
    click(&mut screen, "Apagar en api");
    press(&mut screen, "Cambiar en api", 0);
    retype(&mut screen, "Máximo de archivos en api", "50");
    press(&mut screen, "Cambiar en api", 0);
    add(&mut screen, "Otra rama", "release");
    picture(&mut screen, "reglas-excepciones");
    click(&mut screen, "Guardar");

    let saved = rules(&dir);
    let api = saved.for_repo("api");
    assert!(api.signature.is_some() && api.types.is_none());
    assert_eq!(api.max_files, number(50));
    let branches = api.protected_branches.unwrap();
    assert!(branches.main && branches.others.contains("release"));
    assert_eq!(saved.for_repo("viejo").max_files, number(5));
    assert_eq!(saved.shared.max_files, number(20));

    // Volver a la del workspace quita la excepción; la del repo que ya no está se queda.
    while shows(&screen, "Usar el del workspace") {
        press(&mut screen, "Usar el del workspace", 0);
    }
    click(&mut screen, "Guardar");
    assert_eq!(Vec::from_iter(rules(&dir).repos.into_keys()), ["viejo"]);
}

#[test]
fn reglas_se_descartan() {
    let (dir, mut screen) = with_rules(PROPOSAL);
    retype(&mut screen, "Máximo de archivos", "99");
    click(&mut screen, "Volver a los agentes");
    assert!(screen.state().request.is_none());
    assert!(shows(
        &screen,
        "Si cierras ahora, se pierde lo que cambiaste en: Reglas."
    ));
    click(&mut screen, "Seguir editando");
    click(&mut screen, "Descartar cambios");
    assert!(screen.state_mut().panel.ask_to_close());
    assert_eq!(read(&dir, file::PATH), PROPOSAL);
}

#[test]
fn reglas_una_atribucion_antigua_queda_igual() {
    let dir = workspace();
    let old = "{\n  \"includeCoAuthoredBy\": false\n}\n";
    write(&dir.path().join("mi-workspace/.claude/settings.json"), old);
    write_rules(&dir, r#"{"maxFiles": 20}"#);
    let mut screen = open(&dir, Section::Rules);
    assert!(screen.state_mut().panel.ask_to_close());
    retype(&mut screen, "Máximo de archivos", "30");
    click(&mut screen, "Guardar");
    assert_eq!(read(&dir, ".claude/settings.json"), old);
    assert_eq!(rules(&dir).shared.signature, None);
}

#[test]
fn reglas_no_pisan_un_archivo_que_cambio_mientras_se_editaban() {
    let (dir, mut screen) = with_rules(PROPOSAL);
    let theirs = PROPOSAL.replace("20", "7");
    retype(&mut screen, "Máximo de archivos", "99");
    write_rules(&dir, &theirs);
    click(&mut screen, "Guardar");
    assert!(shows(&screen, "Las reglas cambiaron mientras las editabas"));
    assert!(shows(&screen, "El máximo pasa de 20 a 7 archivos."));
    assert_eq!(read(&dir, file::PATH), theirs);

    click(&mut screen, "Dejar la del archivo");
    assert!(shows(&screen, "Aceptar el cambio"));
    assert_eq!(read(&dir, file::PATH), theirs);

    let (dir, mut screen) = with_rules(PROPOSAL);
    retype(&mut screen, "Máximo de archivos", "99");
    write_rules(&dir, &theirs);
    click(&mut screen, "Guardar");
    click(&mut screen, "Dejar la mía");
    assert_eq!(rules(&dir).shared.max_files, number(99));
    assert_eq!(accepted(&dir), Accepted::InForce(rules(&dir)));
}

#[test]
fn reglas_externas_no_rigen_hasta_aceptarlas() {
    let (dir, mut screen) = with_rules(PROPOSAL);
    let before = rules(&dir);
    write_rules(
        &dir,
        r#"{"maxFiles": 200, "repos": {"api": {"types": ["x"]}}}"#,
    );
    look_again(&mut screen);
    picture(&mut screen, "reglas-cambio");
    for said in [
        "La firma de los agentes deja de quitarse.",
        "Los mensajes dejan de necesitar un tipo.",
        "El máximo pasa de 20 a 200 archivos.",
        "La rama principal de cada repo deja de estar protegida.",
        "En api: tipos x.",
    ] {
        assert!(shows(&screen, said), "falta «{said}»");
    }
    assert_eq!(accepted(&dir).in_force(), Ok(before));
    assert_eq!(screen.state().panel.rules_pending(), Some(true));

    click(&mut screen, "Aceptar el cambio");
    assert_eq!(accepted(&dir), Accepted::InForce(rules(&dir)));
    assert_eq!(screen.state().panel.rules_pending(), Some(false));
    assert!(shows(&screen, "Cambiar excepciones"));
}

#[test]
fn reglas_externas_rechazadas_vuelven_a_las_aceptadas() {
    let (dir, mut screen) = with_rules(PROPOSAL);
    write_rules(&dir, "{}");
    look_again(&mut screen);
    click(&mut screen, "Rechazar");
    assert_eq!(read(&dir, file::PATH), PROPOSAL);
    assert!(shows(
        &screen,
        "Rigen para quien abra este workspace en RepoDeck."
    ));
}

#[test]
fn reglas_externas_se_acepta_lo_que_se_vio() {
    let (dir, mut screen) = with_rules(PROPOSAL);
    write_rules(&dir, &PROPOSAL.replace("20", "30"));
    look_again(&mut screen);
    write_rules(&dir, &PROPOSAL.replace("20", "500"));
    click(&mut screen, "Aceptar el cambio");
    let in_force = accepted(&dir).in_force().unwrap();
    assert_eq!(in_force.shared.max_files, number(30));
    assert!(shows(&screen, "El máximo pasa de 30 a 500 archivos."));
}

#[test]
fn reglas_externas_el_archivo_borrado_tambien_se_acepta_o_se_rechaza() {
    let (dir, mut screen) = with_rules(PROPOSAL);
    fs::remove_file(rules_file(&dir)).unwrap();
    look_again(&mut screen);
    assert!(shows(&screen, "Se borró el archivo."));
    click(&mut screen, "Rechazar");
    assert_eq!(read(&dir, file::PATH), PROPOSAL);

    fs::remove_file(rules_file(&dir)).unwrap();
    look_again(&mut screen);
    click(&mut screen, "Aceptar el cambio");
    assert_eq!(accepted(&dir).in_force(), Ok(Rules::default()));
    assert!(shows(&screen, "Propuesta para empezar"));
}

#[test]
fn reglas_un_archivo_roto_muestra_su_linea_y_no_se_pisa() {
    let (dir, mut screen) = with_rules(PROPOSAL);
    let broken = PROPOSAL.replace("20,", "20");
    write_rules(&dir, &broken);
    look_again(&mut screen);
    picture(&mut screen, "reglas-error");
    assert!(shows(
        &screen,
        "tiene un error en la línea 4: falta una coma."
    ));
    assert!(shows(
        &screen,
        "Siguen rigiendo las últimas reglas que aceptaste. No guardamos nada encima."
    ));
    assert!(!shows(&screen, "Guardar"));
    click(&mut screen, "Abrir el archivo");
    let request = screen.state_mut().request.take();
    assert!(matches!(request, Some(Request::Edit(path)) if path.ends_with(file::PATH)));
    assert_eq!(read(&dir, file::PATH), broken);

    write_rules(&dir, PROPOSAL);
    click(&mut screen, "Volver a leer");
    assert!(shows(
        &screen,
        "Rigen para quien abra este workspace en RepoDeck."
    ));
}

#[test]
fn reglas_un_archivo_roto_sin_nada_aceptado() {
    let (_dir, screen) = with_rules("{");
    assert!(shows(
        &screen,
        "Hasta que se corrija, no se pueden hacer commits. No guardamos nada encima."
    ));
}

#[test]
fn reglas_caben_en_una_ventana_angosta() {
    let dir = workspace();
    write_rules(&dir, PROPOSAL);
    let width = 488.0;
    let mut screen = open_sized(&dir, Section::Rules, [width, 1400.0]);
    let fits = |screen: &Screen, name: &str| {
        for node in screen.root().children_recursive() {
            let node = node.accesskit_node();
            let Some(rect) = node.bounding_box() else {
                continue;
            };
            let label = node.label();
            assert!(
                rect.x1 <= f64::from(width) + 1.0,
                "{name}: {label:?} llega a {}",
                rect.x1
            );
        }
    };
    picture(&mut screen, "reglas-angosta");
    fits(&screen, "reglas");
    click(&mut screen, "Cambiar excepciones");
    press(&mut screen, "Cambiar en api", 2);
    press(&mut screen, "Cambiar en api", 2);
    picture(&mut screen, "reglas-excepciones-angosta");
    fits(&screen, "excepciones");
    write_rules(&dir, "{}");
    click(&mut screen, "Descartar cambios");
    look_again(&mut screen);
    picture(&mut screen, "reglas-cambio-angosta");
    fits(&screen, "cambio");
}

#[test]
fn reglas_externas_avisan_en_la_barra_lateral() {
    let dir = workspace();
    write_rules(&dir, PROPOSAL);
    let root = dir.path().join("mi-workspace");
    let saved = comun::Saved::with_language("es");
    let mut app = comun::app(&saved, Some(root), [1280.0, 800.0]);
    comun::expect(&mut app, "Refrescar");
    let notice = "Las reglas cambiaron. Revisar";
    assert!(!comun::has(&app, notice));

    write_rules(&dir, "{}");
    comun::click(&mut app, "Refrescar");
    comun::click(&mut app, notice);
    comun::click(&mut app, "Aceptar el cambio");
    comun::wait(|| {
        app.step();
        !comun::has(&app, notice)
    });
    assert!(!comun::has(&app, notice));
}

#[test]
fn reglas_lo_escrito_en_una_excepcion_no_sale_de_ella() {
    let text = r#"{"types": ["fix"], "protectedBranches": {"main": true}}"#;
    let shared = file::parse(text).unwrap().shared;
    for (row, field, typed) in [(1, "Nuevo tipo", "perf"), (3, "Otra rama", "release")] {
        for leave in ["Apagar en api", "Usar el del workspace"] {
            let (dir, mut screen) = with_rules(text);
            click(&mut screen, "Cambiar excepciones");
            press(&mut screen, "Cambiar en api", row);
            retype(&mut screen, field, typed);
            click(&mut screen, leave);
            // El pie no está en las excepciones de una ventana baja: se guarda con el teclado.
            screen.key_press_modifiers(Modifiers::COMMAND, Key::S);
            screen.run_steps(3);
            let saved = rules(&dir);
            assert_eq!(saved.shared, shared, "{field}, {leave}");
            let api = saved.for_repo("api");
            if leave == "Apagar en api" {
                let off = if row == 1 {
                    api.types.is_none()
                } else {
                    api.protected_branches.is_none()
                };
                assert!(off, "{field}, {leave}: {api:?}");
            } else {
                assert_eq!(api, shared, "{field}, {leave}");
            }
            assert!(screen.state_mut().panel.ask_to_close(), "{field}, {leave}");
        }
    }
}

const SETTING_CHANGED: &str = "Este ajuste cambió mientras lo editabas";
const RULES_CHANGED: &str = "Las reglas cambiaron mientras las editabas";

/// Cambia el máximo y la firma de los PR, sin guardar.
fn edit_max_and_prs(screen: &mut Screen) {
    retype(screen, "Máximo de archivos", "99");
    press(screen, "Ninguna", 0);
}

/// La firma de los PR que hay en los ajustes compartidos.
fn pr_signature(dir: &TempDir) -> Option<String> {
    let text = fs::read_to_string(dir.path().join("mi-workspace/.claude/settings.json"));
    let value: serde_json::Value = serde_json::from_str(&text.ok()?).unwrap();
    value["attribution"]["pr"].as_str().map(str::to_owned)
}

fn write_pr_signature(dir: &TempDir, text: &str) {
    let settings = dir.path().join("mi-workspace/.claude/settings.json");
    write(
        &settings,
        &format!(r#"{{"attribution": {{"pr": "{text}"}}}}"#),
    );
}

#[test]
fn reglas_dejar_la_mia_fuerza_solo_lo_que_se_mostro() {
    let (dir, mut screen) = with_rules(PROPOSAL);
    let theirs = PROPOSAL.replace("20", "7");
    edit_max_and_prs(&mut screen);
    write_rules(&dir, &theirs);
    write_pr_signature(&dir, "ajena");
    click(&mut screen, "Guardar");
    assert!(shows(&screen, RULES_CHANGED));

    // La firma de los PR no se había mostrado: tiene su propio conflicto, y nada se escribe.
    click(&mut screen, "Dejar la mía");
    assert!(shows(&screen, SETTING_CHANGED));
    assert_eq!(read(&dir, file::PATH), theirs);
    assert_eq!(pr_signature(&dir).as_deref(), Some("ajena"));

    // Lo mostrado volvió a cambiar: se muestra otra vez.
    write_pr_signature(&dir, "otra");
    click(&mut screen, "Dejar la mía");
    assert!(shows(&screen, SETTING_CHANGED));
    assert_eq!(pr_signature(&dir).as_deref(), Some("otra"));

    click(&mut screen, "Dejar la mía");
    assert_eq!(rules(&dir).shared.max_files, number(99));
    assert_eq!(pr_signature(&dir).as_deref(), Some(""));
}

#[test]
fn reglas_si_lo_mostrado_vuelve_a_cambiar_no_se_pisa() {
    let (dir, mut screen) = with_rules(PROPOSAL);
    retype(&mut screen, "Máximo de archivos", "99");
    write_rules(&dir, &PROPOSAL.replace("20", "7"));
    click(&mut screen, "Guardar");
    let again = PROPOSAL.replace("20", "8");
    write_rules(&dir, &again);
    click(&mut screen, "Dejar la mía");
    assert!(shows(&screen, "El máximo pasa de 20 a 8 archivos."));
    assert_eq!(read(&dir, file::PATH), again);
    click(&mut screen, "Dejar la mía");
    assert_eq!(rules(&dir).shared.max_files, number(99));
}

#[test]
fn reglas_dejar_la_del_archivo_conserva_lo_demas() {
    // Chocan las reglas: la firma de los PR sigue editada.
    let (dir, mut screen) = with_rules(PROPOSAL);
    edit_max_and_prs(&mut screen);
    write_rules(&dir, &PROPOSAL.replace("20", "7"));
    click(&mut screen, "Guardar");
    click(&mut screen, "Dejar la del archivo");
    click(&mut screen, "Aceptar el cambio");
    click(&mut screen, "Guardar");
    assert_eq!(rules(&dir).shared.max_files, number(7));
    assert_eq!(pr_signature(&dir).as_deref(), Some(""));

    // Choca la atribución: el máximo sigue editado.
    let (dir, mut screen) = with_rules(PROPOSAL);
    edit_max_and_prs(&mut screen);
    write_pr_signature(&dir, "ajena");
    click(&mut screen, "Guardar");
    click(&mut screen, "Dejar la del archivo");
    click(&mut screen, "Guardar");
    assert_eq!(rules(&dir).shared.max_files, number(99));
    assert_eq!(pr_signature(&dir).as_deref(), Some("ajena"));
}

#[test]
fn reglas_activar_conserva_la_firma_propia() {
    let dir = workspace();
    let own = r#"{"attribution": {"commit": "Hecho por el equipo"}}"#;
    write(&dir.path().join("mi-workspace/.claude/settings.json"), own);
    let mut screen = open(&dir, Section::Rules);
    assert!(!shows(&screen, "Quitar la firma de los agentes"));
    click(&mut screen, "Activar reglas");
    assert_eq!(read(&dir, ".claude/settings.json"), own);
    let mut expected = RuleSet::proposed();
    expected.signature = None;
    assert_eq!(rules(&dir).shared, expected);
}

/// Impide escribir el archivo de reglas: ocupa el nombre de la copia con que se reemplaza.
fn block_rules(dir: &TempDir) -> std::path::PathBuf {
    let name = format!("rules.json.repodeck-{}", std::process::id());
    let blocker = rules_file(dir).with_file_name(name);
    fs::create_dir_all(&blocker).unwrap();
    blocker
}

fn settings_text(dir: &TempDir) -> Option<String> {
    fs::read_to_string(dir.path().join("mi-workspace/.claude/settings.json")).ok()
}

#[test]
fn reglas_si_no_se_escriben_la_atribucion_queda_como_estaba() {
    let (dir, mut screen) = with_rules(PROPOSAL);
    let before = settings_text(&dir);
    edit_max_and_prs(&mut screen);
    let blocker = block_rules(&dir);
    click(&mut screen, "Guardar");
    assert!(shows(&screen, "No pudimos guardar"));
    assert_eq!(settings_text(&dir), before);
    fs::remove_dir(blocker).unwrap();
    click(&mut screen, "Guardar");
    assert_eq!(rules(&dir).shared.max_files, number(99));
    assert_eq!(pr_signature(&dir).as_deref(), Some(""));

    // Al activar, lo editado antes de los PR y el enlace no se descarta.
    let dir = workspace();
    let mut screen = open(&dir, Section::Rules);
    let before = settings_text(&dir);
    click(&mut screen, "No incluir");
    let blocker = block_rules(&dir);
    click(&mut screen, "Activar reglas");
    assert!(shows(&screen, "No pudimos guardar"));
    assert!(shows(&screen, "Propuesta para empezar"));
    assert_eq!(settings_text(&dir), before);
    fs::remove_dir(blocker).unwrap();
    click(&mut screen, "Guardar");
    let settings = settings_text(&dir).unwrap();
    assert!(settings.contains("\"sessionUrl\": false"), "{settings}");
    assert!(!settings.contains("\"commit\""), "{settings}");
    assert!(!rules_file(&dir).exists());
}

#[test]
fn reglas_la_nota_avisa_si_tambien_cambio_la_atribucion() {
    let later = "Vale para las sesiones que abras desde ahora.";
    let (_dir, mut screen) = with_rules(PROPOSAL);
    retype(&mut screen, "Máximo de archivos", "99");
    click(&mut screen, "Guardar");
    assert!(shows(&screen, "Guardado") && !shows(&screen, later));
    edit_max_and_prs(&mut screen);
    retype(&mut screen, "Máximo de archivos", "98");
    click(&mut screen, "Guardar");
    assert!(shows(&screen, "Guardado") && shows(&screen, later));
}

#[test]
fn reglas_sin_la_regla_y_sin_firma_de_claude_se_dice() {
    let quiet = "Claude Code no firma. Los demás agentes sí pueden.";
    for settings in [
        r#"{"attribution": {"commit": ""}}"#,
        r#"{"includeCoAuthoredBy": false}"#,
    ] {
        let dir = workspace();
        write(
            &dir.path().join("mi-workspace/.claude/settings.json"),
            settings,
        );
        write_rules(&dir, r#"{"maxFiles": 20}"#);
        let mut screen = open(&dir, Section::Rules);
        assert!(shows(&screen, quiet), "{settings}");
        click(&mut screen, "Quitarla");
        assert!(!shows(&screen, quiet), "{settings}");
    }
}

fn is_focused(screen: &Screen, label: &str) -> bool {
    screen.get_by_label(label).accesskit_node().is_focused()
}

#[test]
fn reglas_el_foco_sigue_a_las_excepciones() {
    let text = r#"{"types": ["fix", "feat"], "protectedBranches": {"others": ["a", "b"]}}"#;
    let (_dir, mut screen) = with_rules(text);
    click(&mut screen, "Quitar fix");
    assert!(is_focused(&screen, "Nuevo tipo"));
    click(&mut screen, "Quitar a");
    assert!(is_focused(&screen, "Otra rama"));

    click(&mut screen, "Cambiar excepciones");
    assert!(is_focused(&screen, "Volver a las reglas"));
    screen.key_press(Key::Escape);
    screen.run_steps(4);
    assert!(screen.state().request.is_none() && !screen.state().panel.is_leaving());
    assert!(is_focused(&screen, "Cambiar excepciones"));

    click(&mut screen, "Cambiar excepciones");
    click(&mut screen, "Volver a las reglas");
    assert!(is_focused(&screen, "Cambiar excepciones"));
}

#[test]
fn reglas_un_nombre_largo_se_corta_y_se_puede_quitar() {
    let long = "a".repeat(90);
    let text = format!(r#"{{"types": ["{long}"], "protectedBranches": {{"others": ["{long}"]}}}}"#);
    let dir = workspace();
    write_rules(&dir, &text);
    let width = 488.0;
    let screen = open_sized(&dir, Section::Rules, [width, 1400.0]);
    let remove = format!("Quitar {long}");
    for button in screen.get_all_by_label(&remove) {
        let rect = button.accesskit_node().bounding_box().unwrap();
        assert!(rect.x1 <= f64::from(width), "llega a {}", rect.x1);
    }
}
