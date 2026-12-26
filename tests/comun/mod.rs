//! Lo que comparten las pruebas de punta a punta. Ninguna lo usa todo.
#![allow(dead_code)]

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use eframe::Storage;
use egui_kittest::Harness;
use repodeck::app::App;

/// Los datos guardados de la app, en memoria.
#[derive(Default)]
pub struct Saved(HashMap<String, String>);

impl Saved {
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

pub fn app(saved: &Saved, root: Option<PathBuf>, size: [f32; 2]) -> Harness<'static, App> {
    Harness::builder()
        .with_size(size)
        .build_eframe(|cc| App::new(&cc.egui_ctx, Some(saved), root))
}
