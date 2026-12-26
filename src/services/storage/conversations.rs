//! Dónde quedan guardadas las conversaciones.

use eframe::Storage;

use crate::core::conversations::Conversations;

pub const KEY: &str = "conversations";

impl Conversations {
    pub fn load(storage: Option<&dyn Storage>) -> Self {
        Self(
            storage
                .and_then(|storage| eframe::get_value(storage, KEY))
                .unwrap_or_default(),
        )
    }

    pub fn save(&self, storage: &mut dyn Storage) {
        if self.0.is_empty() {
            storage.remove_string(KEY);
        } else {
            eframe::set_value(storage, KEY, &self.0);
        }
    }
}
