//! Los agentes de programación con los que trabaja RepoDeck.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Provider {
    #[default]
    Claude,
}

impl Provider {
    pub const ALL: [Self; 1] = [Self::Claude];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
        }
    }

    /// Como se escribe en lo que la app guarda. No cambia entre versiones.
    pub const fn code(self) -> &'static str {
        match self {
            Self::Claude => "claude",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|provider| provider.code() == code)
    }
}
