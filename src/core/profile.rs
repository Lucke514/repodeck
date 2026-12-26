//! Quién usa este RepoDeck. Queda solo en los datos locales de la app, nunca en un workspace.

use eframe::Storage;
use serde::{Deserialize, Serialize};

use crate::services::github::Account;

const PROFILE_KEY: &str = "profile";
const WELCOMED_KEY: &str = "welcomed";
pub const KEYS: [&str; 2] = [PROFILE_KEY, WELCOMED_KEY];

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    /// La persona escribió el nombre: conectar GitHub no lo reemplaza.
    pub typed: bool,
    /// Su usuario de GitHub.
    pub login: Option<String>,
    /// En PNG.
    pub photo: Option<Vec<u8>>,
}

impl Profile {
    pub fn load(storage: Option<&dyn Storage>) -> Self {
        storage
            .and_then(|storage| eframe::get_value(storage, PROFILE_KEY))
            .unwrap_or_default()
    }

    pub fn save(&self, storage: &mut dyn Storage) {
        if *self == Self::default() {
            storage.remove_string(PROFILE_KEY);
        } else {
            eframe::set_value(storage, PROFILE_KEY, self);
        }
    }

    /// Toma los datos de la cuenta que se acaba de conectar.
    pub fn adopt(&mut self, account: &Account) {
        if !self.typed || self.name.trim().is_empty() {
            account.display_name().clone_into(&mut self.name);
            self.typed = false;
        }
        if self.login.as_ref() != Some(&account.login) {
            // La foto era de otra cuenta.
            self.photo = None;
            self.login = Some(account.login.clone());
        }
    }
}

/// Si la persona ya pasó por la bienvenida en este computador.
pub fn welcomed(storage: Option<&dyn Storage>) -> bool {
    storage
        .and_then(|storage| eframe::get_value(storage, WELCOMED_KEY))
        .unwrap_or_default()
}

pub fn save_welcomed(storage: &mut dyn Storage, welcomed: bool) {
    if welcomed {
        eframe::set_value(storage, WELCOMED_KEY, &welcomed);
    } else {
        storage.remove_string(WELCOMED_KEY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    struct Memory(HashMap<String, String>);

    impl Storage for Memory {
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

    fn account(login: &str, name: Option<&str>) -> Account {
        Account {
            login: login.into(),
            id: 1,
            name: name.map(Into::into),
            avatar_url: None,
        }
    }

    #[test]
    fn a_typed_name_is_kept_and_an_empty_one_is_filled() {
        let mut profile = Profile::default();
        profile.adopt(&account("ana", Some("Ana Rojas")));
        assert_eq!(profile.name, "Ana Rojas");

        "Anita".clone_into(&mut profile.name);
        profile.typed = true;
        profile.photo = Some(vec![1]);
        profile.adopt(&account("ana", Some("Ana Rojas")));
        assert_eq!(
            (profile.name.as_str(), &profile.photo),
            ("Anita", &Some(vec![1]))
        );

        profile.name.clear();
        profile.adopt(&account("beto", None));
        assert_eq!((profile.name.as_str(), &profile.photo), ("beto", &None));
    }

    #[test]
    fn it_is_saved_and_deleting_it_leaves_everything_else() {
        let mut memory = Memory::default();
        eframe::set_value(&mut memory, "recents", &vec!["/a".to_owned()]);
        let before = memory.get_string("recents");
        // Alguien que viene de una versión anterior.
        assert_eq!(Profile::load(Some(&memory)), Profile::default());
        assert!(!welcomed(Some(&memory)));

        let profile = Profile {
            name: "Ana".into(),
            typed: true,
            login: Some("ana".into()),
            photo: Some(vec![0, 200, 7]),
        };
        for _ in 0..2 {
            profile.save(&mut memory);
            save_welcomed(&mut memory, true);
            assert_eq!(Profile::load(Some(&memory)), profile);
            assert!(welcomed(Some(&memory)));
            memory.remove_string(PROFILE_KEY);
            memory.remove_string(WELCOMED_KEY);
            assert_eq!(Profile::load(Some(&memory)), Profile::default());
            assert_eq!(memory.get_string("recents"), before);
        }
    }
}
