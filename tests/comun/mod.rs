//! Lo que comparten las pruebas de punta a punta.
#![allow(dead_code, reason = "cada prueba usa una parte")]

pub mod github;
pub mod inicio;
pub mod repos;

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
    app_with(saved, root, size, github::nobody().environment())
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
