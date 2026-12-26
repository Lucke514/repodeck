//! Quién usa este RepoDeck. Queda solo en los datos locales de la app, nunca en un workspace.

use serde::{Deserialize, Serialize};

use crate::core::account::Account;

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
    /// El nombre que se escribió en Ajustes. Vacío deja el de GitHub.
    pub fn rename(&mut self, name: String, account: Option<&Account>) {
        if name == self.name {
            return;
        }
        self.typed = !name.trim().is_empty();
        self.name = match account {
            Some(account) if !self.typed => account.display_name().to_owned(),
            _ => name,
        };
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
