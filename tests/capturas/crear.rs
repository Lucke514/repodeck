//! Definir una skill, un subagente o un script conversando con Claude.

use eframe::egui::accesskit::Role;

use super::comun::click;
use super::configurar::{Panel, panel, some_content, type_in};
use super::{shot, usual, with_template, write};

/// El panel en una sección, con la pantalla para pedirle algo a Claude.
fn create(section: &str) -> Panel {
    let mut case = panel(section, |root| {
        with_template(root);
        some_content(root);
    });
    click(&mut case.screen, "Crear con Claude");
    case
}

fn ask(case: &mut Panel, field: &str, prompt: &str) {
    type_in(&mut case.screen, Role::MultilineTextInput, field, prompt);
    click(&mut case.screen, "Conversar con Claude");
}

const SKILL: &str = "¿Qué quieres enseñarle a Claude?";
const AGENT: &str = "¿Qué rol necesitas en tu equipo?";
const SCRIPT: &str = "¿Qué debe hacer?";
/// Lo que pregunta el `claude` de mentira.
const QUESTION: &str = "data, error y meta";

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn a_skill() {
    let _theme = usual();
    let mut case = create("Skills");
    shot(&mut case.screen, "SkillNueva", SKILL);
    ask(&mut case, SKILL, "Tengo una duda sobre las respuestas");
    shot(&mut case.screen, "SkillCharla", QUESTION);
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn a_finished_skill() {
    let _theme = usual();
    // Un nombre libre: con `respuestas-api` ya en el workspace no se puede guardar.
    let mut case = panel("Skills", with_template);
    click(&mut case.screen, "Crear con Claude");
    ask(&mut case, SKILL, "Una skill para las respuestas de la API");
    shot(&mut case.screen, "SkillLista", "Guardar skill");
    click(&mut case.screen, "Descartar");
    shot(&mut case.screen, "CrearCancelar", "¿Sales sin guardar?");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn claude_closes() {
    let _theme = usual();
    let mut case = create("Skills");
    ask(&mut case, SKILL, "Esto falla");
    shot(&mut case.screen, "CrearError", "Claude se cerró");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn a_subagent() {
    let _theme = usual();
    let mut case = create("Subagentes");
    shot(&mut case.screen, "AgenteNuevo", AGENT);
    ask(&mut case, AGENT, "Tengo una duda sobre quién revisa");
    shot(&mut case.screen, "AgenteCharla", QUESTION);
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn a_finished_subagent() {
    let _theme = usual();
    let mut case = panel("Subagentes", with_template);
    click(&mut case.screen, "Crear con Claude");
    ask(&mut case, AGENT, "Un rol que revise la seguridad");
    shot(&mut case.screen, "AgenteLista", "Guardar subagente");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn a_script() {
    let _theme = usual();
    let mut case = create("Scripts");
    shot(&mut case.screen, "ScriptNuevo", SCRIPT);
    ask(&mut case, SCRIPT, "Tengo una duda sobre qué correr");
    shot(&mut case.screen, "ScriptCharla", QUESTION);
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn a_finished_script() {
    let _theme = usual();
    let mut case = create("Scripts");
    ask(&mut case, SCRIPT, "Un script que salude");
    shot(&mut case.screen, "ScriptListo", "Guardar script");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn loading_a_script() {
    let _theme = usual();
    let mut case = panel("Scripts", |_| {});
    let file = case.setup.dir.path().join("respaldar.sh");
    write(
        &file,
        "# Respalda la base de datos.\npg_dump tienda > tienda.sql\n",
    );
    let mut environment = case.setup.computer.environment();
    environment.pick_file = Box::new(move |_, _| Some(file.clone()));
    let mut screen = super::open(&super::ana(), Some(case.root.clone()), environment);
    click(&mut screen, "Configurar");
    click(&mut screen, "Scripts");
    click(&mut screen, "Cargar un archivo");
    case.screen = screen;
    shot(&mut case.screen, "ScriptCargar", "Cargar respaldar.sh");
}
