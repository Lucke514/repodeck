//! Lo que se puede elegir para una sesión, y qué ofrece cada agente.

use std::path::Path;

use super::claude;
use crate::core::provider::Provider;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effort {
    Low,
    Medium,
    High,
    XHigh,
    Max,
}

impl Effort {
    pub const ALL: [Self; 5] = [Self::Low, Self::Medium, Self::High, Self::XHigh, Self::Max];

    /// Como se nombra en `locales/`. Claude Code usa los mismos.
    pub fn code(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::XHigh => "xhigh",
            Self::Max => "max",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|effort| effort.code() == code)
    }
}

/// Cuándo pregunta el agente antes de actuar. El modo que nunca pregunta no se ofrece.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Ask,
    AcceptEdits,
    Plan,
    Auto,
}

impl Mode {
    pub const ALL: [Self; 4] = [Self::Ask, Self::AcceptEdits, Self::Plan, Self::Auto];
}

/// Lo que no se elige queda como lo decida el agente.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub model: Option<String>,
    pub effort: Option<Effort>,
    pub mode: Option<Mode>,
}

impl Options {
    /// Lo elegido aquí y, en lo que falte, lo de `other`.
    pub fn or(self, other: Self) -> Self {
        Self {
            model: self.model.or(other.model),
            effort: self.effort.or(other.effort),
            mode: self.mode.or(other.mode),
        }
    }
}

/// Los modelos que se ofrecen, con el alias que entiende el agente.
pub fn models(provider: Provider) -> &'static [&'static str] {
    match provider {
        Provider::Claude => &claude::options::MODELS,
    }
}

pub fn efforts(provider: Provider) -> &'static [Effort] {
    match provider {
        Provider::Claude => &Effort::ALL,
    }
}

pub fn modes(provider: Provider) -> &'static [Mode] {
    match provider {
        Provider::Claude => &Mode::ALL,
    }
}

/// Lo que el workspace `root` define para todos.
pub fn defaults(provider: Provider, root: &Path) -> Options {
    match provider {
        Provider::Claude => claude::options::defaults(root),
    }
}

/// Si `id`, como lo informa el agente, es el modelo que nombra este alias.
pub fn is_model(provider: Provider, id: &str, alias: &str) -> bool {
    match provider {
        Provider::Claude => claude::options::is_model(id, alias),
    }
}
