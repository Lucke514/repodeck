//! Lo que se puede elegir para una sesión de Claude Code.

/// Los modelos que se ofrecen, con el alias que entiende Claude Code.
pub const MODELS: [&str; 4] = ["opus", "sonnet", "haiku", "fable"];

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

/// Cuándo pregunta Claude antes de actuar. El modo que nunca pregunta no se ofrece: su
/// documentación lo reserva para equipos aislados.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Ask,
    AcceptEdits,
    Plan,
    Auto,
}

impl Mode {
    pub const ALL: [Self; 4] = [Self::Ask, Self::AcceptEdits, Self::Plan, Self::Auto];

    pub fn code(self) -> &'static str {
        match self {
            Self::Ask => "default",
            Self::AcceptEdits => "acceptEdits",
            Self::Plan => "plan",
            Self::Auto => "auto",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        if code == "manual" {
            return Some(Self::Ask);
        }
        Self::ALL.into_iter().find(|mode| mode.code() == code)
    }
}

/// Lo que no se elige queda como lo decida Claude Code.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub model: Option<String>,
    pub effort: Option<Effort>,
    pub mode: Option<Mode>,
}

impl Options {
    pub fn arguments(&self) -> Vec<String> {
        let mut arguments = Vec::new();
        let mut add = |flag: &str, value: Option<&str>| {
            arguments.extend(value.map(|value| [flag.to_owned(), value.to_owned()]));
        };
        add("--model", self.model.as_deref());
        add("--effort", self.effort.map(Effort::code));
        add("--permission-mode", self.mode.map(Mode::code));
        arguments.concat()
    }

    /// Lo elegido aquí y, en lo que falte, lo de `other`.
    pub fn or(self, other: Self) -> Self {
        Self {
            model: self.model.or(other.model),
            effort: self.effort.or(other.effort),
            mode: self.mode.or(other.mode),
        }
    }
}

/// Si `id`, como `claude-opus-5-6`, es el modelo que nombra este alias.
pub fn is_model(id: &str, alias: &str) -> bool {
    id == alias || id.split('-').any(|part| part == alias)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_was_chosen_is_passed() {
        assert!(Options::default().arguments().is_empty());
        let chosen = Options {
            model: Some("sonnet".into()),
            effort: None,
            mode: Some(Mode::Ask),
        };
        assert_eq!(
            chosen.arguments(),
            ["--model", "sonnet", "--permission-mode", "default"]
        );
        let other = Options {
            model: Some("opus".into()),
            effort: Some(Effort::Max),
            mode: None,
        };
        let both = chosen.or(other);
        assert_eq!(both.model.as_deref(), Some("sonnet"));
        assert_eq!(both.effort, Some(Effort::Max));
    }

    #[test]
    fn the_mode_that_never_asks_is_unknown_here() {
        assert_eq!(Mode::from_code("bypassPermissions"), None);
        assert_eq!(Mode::from_code("manual"), Some(Mode::Ask));
    }

    #[test]
    fn an_alias_matches_its_model() {
        assert!(is_model("claude-opus-5-6", "opus"));
        assert!(!is_model("claude-sonnet-5-6", "opus"));
        assert!(is_model("sonnet", "sonnet"));
    }
}
