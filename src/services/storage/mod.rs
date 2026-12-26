//! Lo que la app guarda entre una vez y otra, con sus claves.

use std::path::Path;

pub mod conversations;
pub mod preferences;
pub mod profile;
pub mod recents;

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
