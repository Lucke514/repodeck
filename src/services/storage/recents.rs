//! Dónde quedan guardados los workspaces del inicio.

use std::collections::BTreeMap;
use std::path::PathBuf;

use eframe::Storage;

use crate::core::recents::Recents;

/// Las rutas, en el orden del inicio. El formato no cambia: también lo leen versiones anteriores.
const PATHS_KEY: &str = "recents";
const OPENED_KEY: &str = "opened";
pub const KEYS: [&str; 2] = [PATHS_KEY, OPENED_KEY];

impl Recents {
    pub fn load(storage: Option<&dyn Storage>) -> Self {
        let Some(storage) = storage else {
            return Self::default();
        };
        Self {
            paths: eframe::get_value(storage, PATHS_KEY).unwrap_or_default(),
            opened: eframe::get_value(storage, OPENED_KEY).unwrap_or_default(),
        }
    }

    pub fn save(&self, storage: &mut dyn Storage) {
        // Una ruta que no es texto no se puede guardar, y se llevaría a las demás.
        let is_text = |path: &&PathBuf| path.to_str().is_some();
        let paths: Vec<_> = self.paths.iter().filter(is_text).collect();
        let opened: BTreeMap<_, _> = self
            .opened
            .iter()
            .filter(|(path, _)| is_text(path))
            .collect();
        if paths.is_empty() {
            storage.remove_string(PATHS_KEY);
        } else {
            eframe::set_value(storage, PATHS_KEY, &paths);
        }
        if opened.is_empty() {
            storage.remove_string(OPENED_KEY);
        } else {
            eframe::set_value(storage, OPENED_KEY, &opened);
        }
    }
}
