//! El panel «Configurar».

use std::path::{Path, PathBuf};

use eframe::egui::{Key, Modifiers, accesskit::Role};
use egui_kittest::kittest::Queryable;

use super::comun::studio::FAKE_CLAUDE;
use super::comun::taller::Setup;
use super::comun::{choose, click, expect};
use super::{Screen, ana, design, open, shot, usual, with_template, write};

const SKILL: &str = "---\nname: respuestas-api\ndescription: Da el mismo formato a las respuestas de \
    la API.\n---\n\n1. Responde con data y error.\n";
const DEPLOY: &str = "---\nname: desplegar\ndescription: Publica una versión.\n\
    allowed-tools: Bash(ssh *)\n---\nEstado: !`git status --short`\n";
const AGENT: &str = "---\nname: seguridad\ndescription: Antes de abrir un pull request.\ntools: \
    Read, Grep, Glob\n---\n\n## Rol\n\nRevisor de seguridad\n\n## Qué hace\n\n- Busca datos \
    sensibles\n\n## Qué entrega\n\nUna lista corta\n";
const SCRIPT: &str = "# Corre las pruebas de todos los repos.\necho pruebas\n";
const RULES: &str = r#"{
  "signature": "remove",
  "types": ["feat", "fix", "docs", "refactor", "test", "chore"],
  "maxFiles": 20,
  "protectedBranches": { "main": true, "workspace": false, "others": ["release"] }
}
"#;

/// El workspace del diseño con su panel abierto en `section`. Sin `full` no trae nada de Claude.
pub struct Panel {
    pub setup: Setup,
    pub root: PathBuf,
    pub screen: Screen,
}

/// Skills, un subagente y un script, para que las listas tengan qué mostrar.
pub fn some_content(root: &Path) {
    let claude = root.join(".claude");
    write(&claude.join("skills/respuestas-api/SKILL.md"), SKILL);
    write(&claude.join("agents/seguridad.md"), AGENT);
    write(&claude.join("scripts/probar.sh"), SCRIPT);
}

pub fn panel(section: &str, prepare: impl FnOnce(&Path)) -> Panel {
    let setup = Setup::new();
    setup.computer.program("claude", FAKE_CLAUDE);
    let root = design(&setup).root;
    prepare(&root);
    let environment = setup.computer.environment();
    let mut screen = open(&ana(), Some(root.clone()), environment);
    click(&mut screen, "Configurar");
    click(&mut screen, section);
    Panel {
        setup,
        root,
        screen,
    }
}

fn full(root: &Path) {
    with_template(root);
    some_content(root);
}

/// Escribe en el campo con ese rol y nombre.
pub fn type_in(screen: &mut Screen, role: Role, label: &str, text: &str) {
    expect(screen, label);
    screen.get_by_role_and_label(role, label).focus();
    screen.run_steps(2);
    screen.get_by_role_and_label(role, label).type_text(text);
    screen.run_steps(3);
}

/// Agrega al final del único editor que hay en pantalla.
fn append(screen: &mut Screen, text: &str) {
    screen.get_by_role(Role::MultilineTextInput).focus();
    screen.run_steps(2);
    screen.key_press_modifiers(Modifiers::COMMAND, Key::End);
    screen.get_by_role(Role::MultilineTextInput).type_text(text);
    screen.run_steps(3);
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn rules_off_and_unsaved_changes() {
    let _theme = usual();
    let mut case = panel("Reglas", full);
    shot(&mut case.screen, "ReglasApagadas", "Propuesta para empezar");
    click(&mut case.screen, "Ninguna");
    click(&mut case.screen, "Volver a los agentes");
    shot(&mut case.screen, "SinGuardar", "Tienes cambios sin guardar");
}

/// Las reglas del diseño, con la firma que escribe la app al activarlas.
fn with_rules(root: &Path, rules: &str) {
    full(root);
    write(&root.join(".repodeck/rules.json"), rules);
    let settings = r#"{"attribution": {"commit": ""}}"#;
    write(&root.join(".claude/settings.json"), settings);
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn rules_on_and_per_repo() {
    let _theme = usual();
    let rules = RULES.replace(r#", "others": ["release"]"#, "");
    let mut case = panel("Reglas", |root| with_rules(root, &rules));
    // La excepción de `api` se elige en pantalla: así quedan cambios por guardar.
    click(&mut case.screen, "Cambiar excepciones");
    click(&mut case.screen, "Volver a las reglas");
    type_in(&mut case.screen, Role::TextInput, "Otra rama", "release");
    case.screen.key_press(Key::Enter);
    case.screen.run_steps(3);
    click(&mut case.screen, "Cambiar excepciones");
    case.screen
        .get_all_by_label("Cambiar en api")
        .nth(2)
        .unwrap()
        .click();
    case.screen.run_steps(3);
    case.screen
        .get_by_role_and_label(Role::TextInput, "Máximo de archivos en api")
        .focus();
    case.screen.run_steps(2);
    case.screen.key_press_modifiers(Modifiers::COMMAND, Key::A);
    case.screen
        .get_by_role_and_label(Role::TextInput, "Máximo de archivos en api")
        .type_text("50");
    case.screen.run_steps(3);
    shot(&mut case.screen, "ReglasPorRepo", "El workspace permite 20");
    click(&mut case.screen, "Volver a las reglas");
    shot(&mut case.screen, "ReglasActivas", "Máximo 50 archivos");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn rules_changed_outside() {
    let _theme = usual();
    let mut case = panel("Reglas", |root| with_rules(root, RULES));
    let changed = RULES
        .replace("20", "200")
        .replace(r#""main": true"#, r#""main": false"#);
    write(&case.root.join(".repodeck/rules.json"), &changed);
    click(&mut case.screen, "Scripts");
    click(&mut case.screen, "Reglas");
    shot(&mut case.screen, "ReglasCambioExterno", "Aceptar el cambio");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn broken_rules() {
    let _theme = usual();
    let mut case = panel("Reglas", |root| with_rules(root, RULES));
    let broken = RULES.replace("20,", "20");
    write(&case.root.join(".repodeck/rules.json"), &broken);
    click(&mut case.screen, "Scripts");
    click(&mut case.screen, "Reglas");
    shot(&mut case.screen, "ReglasError", "falta una coma");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn permissions() {
    let _theme = usual();
    let mut case = panel("Modelo y permisos", |root| {
        full(root);
        let rules = r#"{"permissions": {"allow": ["Bash(npm test *)"], "ask": ["Bash(git push *)"], "deny": ["Read(./.env)"]}}"#;
        write(&root.join(".claude/settings.json"), rules);
    });
    shot(&mut case.screen, "PanelPermisos", "Reglas de permisos");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn instructions() {
    let _theme = usual();
    let mut case = panel("Instrucciones", full);
    shot(
        &mut case.screen,
        "PanelInstrucciones",
        "Instrucciones del workspace",
    );
    append(&mut case.screen, "Mi línea.");
    write(
        &case.root.join("CLAUDE.md"),
        "Otra persona escribió esto.\n",
    );
    case.screen.key_press_modifiers(Modifiers::COMMAND, Key::S);
    case.screen.run_steps(3);
    shot(
        &mut case.screen,
        "InstruccionesConflicto",
        "cambió mientras lo editabas",
    );
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn broken_settings() {
    let _theme = usual();
    let mut case = panel("Reglas", |root| {
        full(root);
        let broken = "{\n  \"attribution\": {\n    \"commit\": \"\"\n    \"pr\": \"\"\n  }\n}\n";
        write(&root.join(".claude/settings.json"), broken);
    });
    shot(&mut case.screen, "AjustesError", "falta una coma");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn skills() {
    let _theme = usual();
    let mut case = panel("Skills", full);
    shot(&mut case.screen, "PanelSkills", "respuestas-api");
    let source = case.setup.dir.path().join("desplegar");
    write(&source.join("SKILL.md"), DEPLOY);
    write(&source.join("publicar.sh"), "#!/bin/sh\n");
    case.setup.computer.will_pick(&source);
    click(&mut case.screen, "Desde una carpeta");
    shot(&mut case.screen, "SkillRevision", "Revisa «desplegar»");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn without_skills_nor_scripts() {
    let _theme = usual();
    let mut case = panel("Skills", |_| {});
    shot(
        &mut case.screen,
        "SkillsVacio",
        "Este workspace todavía no tiene skills",
    );
    click(&mut case.screen, "Scripts");
    shot(&mut case.screen, "ScriptsVacio", "Todavía no hay scripts");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn subagents() {
    let _theme = usual();
    let mut case = panel("Subagentes", full);
    shot(&mut case.screen, "PanelSubagentes", "seguridad");
    click(&mut case.screen, "Ver");
    shot(&mut case.screen, "AgenteFicha", "Solo puede leer y buscar");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn writing_a_subagent() {
    let _theme = usual();
    let mut case = panel("Subagentes", full);
    click(&mut case.screen, "Escribirlo yo");
    type_in(&mut case.screen, Role::TextInput, "Nombre", "seguridad-api");
    type_in(
        &mut case.screen,
        Role::TextInput,
        "Cuándo usarlo",
        "Antes de un pull request",
    );
    shot(&mut case.screen, "SubagenteEditar", "Nuevo subagente");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn scripts() {
    let _theme = usual();
    let mut case = panel("Scripts", full);
    shot(&mut case.screen, "PanelScripts", "probar.sh");
    click(&mut case.screen, "Correr");
    shot(
        &mut case.screen,
        "ScriptRevision",
        "Revisa probar.sh antes de correrlo",
    );
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn sdd() {
    let _theme = usual();
    let mut case = panel("SDD", |root| {
        full(root);
        let other = root.join(".claude/skills/otra/SKILL.md");
        write(
            &other,
            "---\ndescription: x\nmetadata:\n  sdd-backlog: ideas\n---\n",
        );
    });
    shot(&mut case.screen, "PanelSdd", "Activado");
    click(&mut case.screen, "Otra skill");
    choose(&mut case.screen, "Skill", "otra");
    shot(&mut case.screen, "SddOtra", "¿Dónde guarda sus specs?");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn sdd_off() {
    let _theme = usual();
    let mut case = panel("SDD", |_| {});
    shot(&mut case.screen, "SddApagado", "Apagado");
    case.screen
        .get_by_role_and_label(Role::Switch, "Usar SDD en este workspace")
        .click();
    case.screen.run_steps(4);
    shot(&mut case.screen, "SddActivar", "Se agrega esto.");
}

fn suggestion(prompt: &str) -> Panel {
    let mut case = panel("Sugerencias", full);
    type_in(
        &mut case.screen,
        Role::MultilineTextInput,
        "Pídele un cambio a Claude",
        prompt,
    );
    click(&mut case.screen, "Pedir");
    case
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn suggestions() {
    let _theme = usual();
    let mut case = panel("Sugerencias", full);
    shot(&mut case.screen, "PanelPedir", "Pídele un cambio a Claude");
    let mut case = suggestion("Agrega una regla para los commits");
    shot(&mut case.screen, "PanelSugerencia", "Aplicar 1 cambio");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn a_suggestion_on_the_way() {
    let _theme = usual();
    let mut case = suggestion("Revisa todo despacio");
    shot(
        &mut case.screen,
        "SugerenciaEspera",
        "Claude está leyendo tu configuración",
    );
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn a_suggestion_that_gives_permissions() {
    let _theme = usual();
    let mut case = suggestion("Dale permiso de push");
    shot(
        &mut case.screen,
        "SugerenciaPermiso",
        "sin preguntar. Vale para todo el equipo.",
    );
}
