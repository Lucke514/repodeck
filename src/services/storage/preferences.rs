//! Dónde quedan guardadas las preferencias.

use eframe::Storage;

use crate::core::preferences::Preferences;
use crate::core::theme::Theme;

const LANGUAGE_KEY: &str = "language";
const THEME_KEY: &str = "theme";
const FOLDER_KEY: &str = "workspaces_folder";
pub const KEYS: [&str; 3] = [LANGUAGE_KEY, THEME_KEY, FOLDER_KEY];

impl Preferences {
    /// Lo guardado. Lo que no se entienda cuenta como no elegido.
    pub fn load(storage: Option<&dyn Storage>) -> Self {
        let get = |key| storage.and_then(|storage| eframe::get_value::<String>(storage, key));
        Self {
            language: get(LANGUAGE_KEY),
            theme: get(THEME_KEY).and_then(|name| Theme::named(&name)),
            folder: get(FOLDER_KEY),
        }
    }

    pub fn save(&self, storage: &mut dyn Storage) {
        let theme = self.theme.map(|theme| theme.name().to_owned());
        for (key, value) in [
            (LANGUAGE_KEY, &self.language),
            (THEME_KEY, &theme),
            (FOLDER_KEY, &self.folder),
        ] {
            match value {
                Some(value) => eframe::set_value(storage, key, value),
                None => storage.remove_string(key),
            }
        }
    }
}
