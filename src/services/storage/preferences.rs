//! Dónde quedan guardadas las preferencias.

use eframe::Storage;

use crate::core::preferences::Preferences;
use crate::core::theme::Theme;

const LANGUAGE_KEY: &str = "language";
const THEME_KEY: &str = "theme";
const FOLDER_KEY: &str = "workspaces_folder";
const NOTICES_WAITING_KEY: &str = "notices_waiting";
const NOTICES_ENDED_KEY: &str = "notices_ended";
pub const KEYS: [&str; 5] = [
    LANGUAGE_KEY,
    THEME_KEY,
    FOLDER_KEY,
    NOTICES_WAITING_KEY,
    NOTICES_ENDED_KEY,
];

impl Preferences {
    /// Lo guardado. Lo que no se entienda cuenta como no elegido.
    pub fn load(storage: Option<&dyn Storage>) -> Self {
        let get = |key| storage.and_then(|storage| eframe::get_value::<String>(storage, key));
        Self {
            language: get(LANGUAGE_KEY),
            theme: get(THEME_KEY).and_then(|name| Theme::named(&name)),
            folder: get(FOLDER_KEY),
            notices_waiting: flag(storage, NOTICES_WAITING_KEY),
            notices_ended: flag(storage, NOTICES_ENDED_KEY),
        }
    }

    pub fn save(&self, storage: &mut dyn Storage) {
        for (key, value) in [
            (NOTICES_WAITING_KEY, self.notices_waiting),
            (NOTICES_ENDED_KEY, self.notices_ended),
        ] {
            match value {
                Some(value) => eframe::set_value(storage, key, &value),
                None => storage.remove_string(key),
            }
        }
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

fn flag(storage: Option<&dyn Storage>, key: &str) -> Option<bool> {
    storage.and_then(|storage| eframe::get_value(storage, key))
}
