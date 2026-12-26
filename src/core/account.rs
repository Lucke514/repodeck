//! La cuenta de GitHub de la persona.

use serde::Deserialize;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Account {
    pub login: String,
    pub id: u64,
    pub name: Option<String>,
    pub avatar_url: Option<String>,
}

impl Account {
    /// El nombre público o, si no tiene, el usuario.
    pub fn display_name(&self) -> &str {
        let name = self.name.as_deref().unwrap_or_default().trim();
        if name.is_empty() { &self.login } else { name }
    }

    /// El correo que GitHub da para firmar commits sin mostrar el personal.
    pub fn private_email(&self) -> String {
        format!("{}+{}@users.noreply.github.com", self.id, self.login)
    }
}
