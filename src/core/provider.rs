//! Los agentes de programación con los que trabaja RepoDeck.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Provider {
    #[default]
    Claude,
}

impl Provider {
    pub const ALL: [Self; 1] = [Self::Claude];

    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
        }
    }
}
