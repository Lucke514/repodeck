//! Lo que comparten las pruebas de punta a punta.
#![allow(dead_code, reason = "cada prueba usa una parte")]

pub mod agentes;
pub mod avisos;
#[cfg(target_os = "linux")]
pub mod escritorio;
pub mod github;
pub mod inicio;
pub mod reglas;
pub mod repos;
pub mod studio;
pub mod taller;

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use eframe::Storage;
use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use repodeck::app::{App, Environment};
use repodeck::core::provider::Provider;
use repodeck::services::guard::Guard;

/// Los datos guardados de la app, en memoria.
pub struct Saved(HashMap<String, String>);

/// Los de alguien que ya pasó por la bienvenida.
impl Default for Saved {
    fn default() -> Self {
        let mut saved = Self::first_time();
        eframe::set_value(&mut saved, "welcomed", &true);
        saved
    }
}

impl Saved {
    /// Los de quien abre RepoDeck por primera vez.
    pub fn first_time() -> Self {
        let mut saved = Self(HashMap::new());
        // «Empezar» crea la carpeta para los workspaces: en las pruebas, nunca la personal.
        let folder = std::env::temp_dir().join(format!("repodeck-pruebas-{}", std::process::id()));
        eframe::set_value(
            &mut saved,
            "workspaces_folder",
            &folder.display().to_string(),
        );
        saved
    }

    /// Todo lo guardado, para buscar algo que no debería estar.
    pub fn dump(&self) -> String {
        format!("{:?}", self.0)
    }

    /// Los de alguien que ya eligió idioma. Sin elección, la app sigue al sistema y las pruebas
    /// dependerían del equipo donde corren.
    pub fn with_language(code: &str) -> Self {
        let mut saved = Self::default();
        eframe::set_value(&mut saved, "language", &code);
        saved
    }
}

impl Storage for Saved {
    fn get_string(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }

    fn set_string(&mut self, key: &str, value: String) {
        self.0.insert(key.to_owned(), value);
    }

    fn remove_string(&mut self, key: &str) {
        self.0.remove(key);
    }

    fn flush(&mut self) {}
}

pub fn git(dir: &Path, args: &[&str]) {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Repo con un commit, para clonarlo sin red.
pub fn origin(dir: &Path) {
    fs::create_dir_all(dir).unwrap();
    git(dir, &["init", "-q", "-b", "main"]);
    fs::write(dir.join("README.md"), "hola").unwrap();
    git(dir, &["add", "."]);
    let commit = [
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@example.com",
        "commit",
        "-qm",
        "inicial",
    ];
    git(dir, &commit);
}

pub fn wait(mut done: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(20) {
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    false
}

/// La app con programas de mentira: ninguna prueba usa la cuenta de quien la corre.
pub fn app(saved: &Saved, root: Option<PathBuf>, size: [f32; 2]) -> Harness<'static, App> {
    let computer = github::nobody();
    let mut environment = computer.environment();
    // Varias pruebas lo comparten a la vez: cada una anota sus reglas en su carpeta.
    let data = computer.path(&format!("datos-{:?}", std::thread::current().id()));
    environment.guard = Guard::new(env!("CARGO_BIN_EXE_repodeck"), data, None);
    app_with(saved, root, size, environment)
}

pub fn app_with(
    saved: &Saved,
    root: Option<PathBuf>,
    size: [f32; 2],
    environment: Environment,
) -> Harness<'static, App> {
    // Las flechas las dibuja una fuente del sistema, que las pruebas no cargan. Se avisa al armar
    // el arnés: después, el primer cuadro ya puede traer el estado de un repo.
    Harness::builder()
        .with_size(size)
        .allow_missing_glyphs()
        .build_eframe(|cc| App::with_environment(&cc.egui_ctx, Some(saved), root, environment))
}

pub fn has(harness: &Harness<'_, App>, label: &str) -> bool {
    harness.query_all_by_label(label).next().is_some()
}

/// Espera el texto y falla con lo que había en pantalla.
pub fn expect(harness: &mut Harness<'_, App>, label: &str) {
    let found = wait(|| {
        harness.step();
        has(harness, label)
    });
    assert!(found, "falta «{label}» entre {:#?}", on_screen(harness));
}

/// Como `click`, para lo que puede quedar más abajo de lo que se ve.
pub fn reach(harness: &mut Harness<'_, App>, label: &str) {
    expect(harness, label);
    let found = harness.get_all_by_label(label).next().unwrap();
    found.scroll_to_me();
    harness.run_steps(20);
    click(harness, label);
}

pub fn click(harness: &mut Harness<'_, App>, label: &str) {
    settle(harness, label);
    harness.get_all_by_label(label).next().unwrap().click();
    harness.run_steps(3);
}

/// Pulsa el último con ese texto: el de la ventana de encima, si la pantalla de abajo lo repite.
pub fn click_last(harness: &mut Harness<'_, App>, label: &str) {
    settle(harness, label);
    harness.get_all_by_label(label).last().unwrap().click();
    harness.run_steps(3);
}

/// Lo que llega de otro hilo puede mover el botón: el clic espera a que se quede quieto.
fn settle(harness: &mut Harness<'_, App>, label: &str) {
    expect(harness, label);
    let mut quiet = (Vec::new(), 0);
    let settled = wait(|| {
        harness.run_steps(2);
        let nodes = harness.query_all_by_label(label);
        let places: Vec<_> = nodes.map(|it| it.rect()).collect();
        let still = !places.is_empty() && places == quiet.0;
        quiet = (places, if still { quiet.1 + 1 } else { 0 });
        quiet.1 >= 4
    });
    assert!(settled, "«{label}» no se queda quieto");
}

pub fn on_screen(harness: &Harness<'_, App>) -> Vec<String> {
    harness
        .root()
        .children_recursive()
        .flat_map(|node| {
            let node = node.accesskit_node();
            [node.label(), node.value()]
        })
        .flatten()
        .collect()
}

/// La fila de un agente de Claude Code: su título, su nombre y lo que sigue, que parte con su
/// estado.
pub fn claude_row(title: &str, detail: &str) -> String {
    let mut letters = detail.chars();
    let first = letters.next().into_iter().flat_map(char::to_lowercase);
    let detail: String = first.chain(letters).collect();
    format!("{title}. {}, {detail}", Provider::Claude.name())
}

/// Empieza un agente desde la ventana, con este pedido, en un repo o en todo el workspace.
pub fn start_agent(harness: &mut Harness<'_, App>, prompt: &str, repo: Option<&str>) {
    click(harness, "Nuevo agente");
    expect(harness, "¿Qué quieres que haga?");
    harness.run_steps(3);
    if !prompt.is_empty() {
        harness
            .get_all_by_role(Role::MultilineTextInput)
            .last()
            .unwrap()
            .type_text(prompt);
        harness.run_steps(2);
    }
    if let Some(repo) = repo {
        choose(harness, "Dónde trabaja", repo);
    }
    let start = harness.get_all_by_label("Empezar").last().unwrap();
    start.click();
    harness.run_steps(3);
}

/// Elige una opción de una lista de la ventana.
pub fn choose(harness: &mut Harness<'_, App>, list: &str, option: &str) {
    harness
        .get_all_by_label(list)
        // La pantalla de atrás tiene las mismas listas.
        .rfind(|node| node.accesskit_node().role() == Role::ComboBox)
        .unwrap()
        .click();
    harness.run_steps(3);
    // Los modelos de algunos agentes llegan de su programa, con la lista ya abierta.
    wait(|| {
        harness.step();
        has(harness, option)
    });
    harness.get_all_by_label(option).last().unwrap().click();
    harness.run_steps(3);
}

/// Todos los archivos de una carpeta, con su contenido.
pub fn contents(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(contents(&path));
        } else if path
            .file_name()
            .is_some_and(|name| name != "maintenance.lock")
        {
            // Ese lo crea y lo borra git por su cuenta, en segundo plano, después de un commit.
            files.insert(path.clone(), fs::read(path).unwrap());
        }
    }
    files
}

/// La mediana y el percentil 95 (el de la posición más cercana).
pub fn median_and_p95(mut times: Vec<Duration>) -> (Duration, Duration) {
    times.sort();
    let half = times.len() / 2;
    let median = (times[half] + times[(times.len() - 1) / 2]) / 2;
    (median, times[(times.len() * 95).div_ceil(100) - 1])
}
