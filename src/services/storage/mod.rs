//! Lo que la app guarda entre una vez y otra, con sus claves.

use std::path::{Path, PathBuf};

pub mod conversations;
pub mod preferences;
pub mod profile;
pub mod recents;

/// Un almacenamiento en memoria, para las pruebas.
#[cfg(test)]
#[derive(Default)]
struct Memory(std::collections::HashMap<String, String>);

#[cfg(test)]
impl eframe::Storage for Memory {
    fn get_string(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }
    fn set_string(&mut self, key: &str, value: String) {
        self.0.insert(key.into(), value);
    }
    fn remove_string(&mut self, key: &str) {
        self.0.remove(key);
    }
    fn flush(&mut self) {}
}

/// Donde RepoDeck guarda lo suyo en este computador.
pub fn data_dir() -> Option<PathBuf> {
    eframe::storage_dir("repodeck")
}

/// Los scripts que la persona revisó.
pub const REVIEWED_KEY: &str = "reviewed_scripts";

/// Lo que sigue escrito de la persona, después de un borrado.
pub fn keys_left(file: &Path) -> Vec<&'static str> {
    let Ok(text) = std::fs::read_to_string(file) else {
        // Sin archivo no queda nada. Si no se puede leer, no hay cómo saber qué quedó.
        return Vec::new();
    };
    let others = [REVIEWED_KEY];
    recents::KEYS
        .into_iter()
        .chain(preferences::KEYS)
        .chain(profile::KEYS)
        .chain([conversations::KEY])
        .chain(others)
        .filter(|key| text.contains(&format!("\"{key}\":")))
        .collect()
}
