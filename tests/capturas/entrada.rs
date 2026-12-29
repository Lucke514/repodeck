//! La bienvenida, el inicio y Ajustes.

use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;

use egui_kittest::kittest::Queryable;

use super::comun::github::Computer;
use super::comun::inicio::{fake_claude, workspace};

use super::comun::{Saved, click, expect, git};
use super::{BRANCH, Screen, ana, open, shot, usual};

const DELETE: &str = "Borrar mis datos de este computador";

/// La carpeta personal de mentira, para que las rutas se lean `~/…`.
fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap())
}

/// Los workspaces de `~/workspaces`, que las pruebas del inicio solo leen.
pub fn recents() -> Vec<PathBuf> {
    static RECENTS: OnceLock<Vec<PathBuf>> = OnceLock::new();
    let make = || {
        let folder = home().join("workspaces");
        fs::create_dir_all(&folder).unwrap();
        let repos = ["api*", "web*", "landing", "infra"];
        let main = workspace(&folder, "mi-workspace", &repos);
        for repo in ["api", "web"] {
            git(&main.join(repo), &["switch", "-qc", BRANCH]);
        }
        let store = workspace(&folder, "tienda", &["catalogo", "pagos?"]);
        let docs = workspace(&folder, "documentacion", &["sitio"]);
        vec![main, store, docs]
    };
    RECENTS.get_or_init(make).clone()
}

/// El inicio de quien ya abrió estos.
pub fn saved_with(recents: &[PathBuf]) -> Saved {
    let mut saved = ana();
    eframe::set_value(&mut saved, "recents", &recents.to_vec());
    saved
}

fn welcome(computer: &Computer, folder: &str) -> Screen {
    let mut saved = Saved::first_time();
    eframe::set_value(&mut saved, "language", &"es");
    eframe::set_value(&mut saved, "workspaces_folder", &folder);
    open(&saved, None, computer.environment())
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn welcome_without_github() {
    let _theme = usual();
    let computer = Computer::new();
    let mut screen = welcome(&computer, "~/workspaces");
    shot(&mut screen, "Bienvenida", "Conecta tu GitHub para empezar.");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn welcome_missing_a_program() {
    let _theme = usual();
    let computer = Computer::signed_in();
    computer.install("gh", false);
    let mut screen = welcome(&computer, "~/workspaces");
    shot(&mut screen, "BienvenidaFalta", "Falta GitHub CLI.");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn welcome_with_a_bad_folder() {
    let _theme = usual();
    let computer = Computer::signed_in();
    fs::write(home().join("notas.txt"), "").unwrap();
    let mut screen = welcome(&computer, "~/notas.txt");
    expect(&mut screen, "Hola, Ana Rojas");
    shot(
        &mut screen,
        "BienvenidaCarpeta",
        "Elige otra carpeta para empezar.",
    );
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn welcome_ready() {
    let _theme = usual();
    let computer = Computer::signed_in();
    let mut screen = welcome(&computer, "~/workspaces");
    expect(&mut screen, "Conectada");
    shot(&mut screen, "BienvenidaGitHub", "Hola, Ana Rojas");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn home_without_workspaces() {
    let _theme = usual();
    let computer = Computer::signed_in();
    let mut screen = open(&ana(), None, computer.environment());
    shot(&mut screen, "InicioVacio", "Armemos tu primer workspace");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn home_with_workspaces() {
    let _theme = usual();
    let computer = Computer::signed_in();
    fake_claude(&computer);
    let saved = saved_with(&recents());
    let mut screen = open(&saved, None, computer.environment());
    expect(&mut screen, "catalogo, main, limpio");
    shot(&mut screen, "Inicio", "¿En qué workspace seguimos?");
    click(&mut screen, "Más opciones");
    shot(&mut screen, "InicioMenu", "Quitar de recientes");
    screen.key_press(eframe::egui::Key::Escape);
    screen.run_steps(3);
    click(&mut screen, "Idioma");
    shot(&mut screen, "IdiomaInicio", "English");
    screen.key_press(eframe::egui::Key::Escape);
    screen.run_steps(3);
    click(&mut screen, "Abrir con Claude");
    expect(&mut screen, "Nuevo agente");
    click(&mut screen, "RepoDeck");
    shot(&mut screen, "InicioAbiertos", "Ir");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn home_with_a_folder_to_solve() {
    let _theme = usual();
    let computer = Computer::signed_in();
    let other = home().join("descargas");
    fs::create_dir_all(&other).unwrap();
    let saved = saved_with(&recents());
    let mut screen = open(&saved, None, computer.environment());
    computer.will_pick(&other);
    click(&mut screen, "Abrir otra carpeta");
    shot(&mut screen, "InicioError", "todavía no es un workspace");
    computer.will_pick(&home().join("workspaces"));
    click(&mut screen, "Usar una carpeta");
    shot(
        &mut screen,
        "InicioContenedora",
        "Cada workspace necesita su carpeta",
    );
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn settings() {
    let _theme = usual();
    let computer = Computer::signed_in();
    let saved = saved_with(&recents());
    let mut screen = open(&saved, None, computer.environment());
    click(&mut screen, "Ajustes de Ana Rojas");
    shot(&mut screen, "Ajustes", "@ana en GitHub");
    // En esta ventana, Ajustes se desplaza hasta llegar al último botón.
    screen.get_by_label(DELETE).scroll_to_me();
    screen.run_steps(20);
    click(&mut screen, DELETE);
    shot(
        &mut screen,
        "AjustesBorrar",
        "¿Borrar tus datos de este computador?",
    );
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn settings_over_the_work_screen() {
    let _theme = usual();
    let computer = Computer::signed_in();
    let root = recents().remove(0);
    let mut screen = open(&ana(), Some(root), computer.environment());
    click(&mut screen, "@ana");
    click(&mut screen, "Ajustes");
    shot(&mut screen, "AjustesTrabajo", "@ana en GitHub");
}

#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn settings_agents() {
    let _theme = usual();
    let computer = Computer::signed_in();
    computer.program(
        "agy",
        "case \"$*\" in --version) echo 1.6.4 ;; 'login --status') exit 1 ;; \
         login) echo 'Select login method:'; read -r _ ;; esac",
    );
    let saved = saved_with(&recents());
    let mut screen = open(&saved, None, computer.environment());
    click(&mut screen, "Ajustes de Ana Rojas");
    expect(&mut screen, "No está instalado");
    expect(&mut screen, "Sin sesión");
    shot(&mut screen, "AgentesAjustes", "@ana en GitHub");
    click(&mut screen, "Iniciar sesión: Antigravity");
    shot(&mut screen, "AgentesAjustesEstados", "Volver a Ajustes");
}

/// Los tres agentes instalados, y la actualización de uno a mitad de camino.
#[test]
#[ignore = "genera capturas, no comprueba nada"]
fn settings_agent_update() {
    let _theme = usual();
    let computer = Computer::signed_in();
    computer.program(
        "claude",
        "case \"$*\" in --version) echo '2.1.358 (Claude Code)' ;; 'auth status') ;; esac",
    );
    computer.program(
        "codex",
        "case \"$*\" in --version) echo 'codex-cli 0.158.0' ;; 'login status') ;; \
         update) echo 'Updating Codex via npm install -g @openai/codex...'; exec sleep 60 ;; esac",
    );
    computer.program(
        "agy",
        "case \"$*\" in --version) echo 1.6.5 ;; 'login --status') exit 1 ;; esac",
    );
    let saved = saved_with(&recents());
    let mut screen = open(&saved, None, computer.environment());
    click(&mut screen, "Ajustes de Ana Rojas");
    expect(&mut screen, "Sin sesión");
    expect(&mut screen, "2.1.358");
    shot(&mut screen, "ActualizarAgentes", "@ana en GitHub");
    click(&mut screen, "Actualizar: Codex");
    shot(&mut screen, "ActualizarAgentesEstados", "Detener");
}
