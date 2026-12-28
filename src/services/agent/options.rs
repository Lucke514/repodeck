//! Lo que se puede elegir para una sesión, y qué ofrece cada agente.

use std::path::Path;

use eframe::egui::Context;

use super::{claude, codex};
use crate::core::provider::Provider;
use crate::services::task::Task;
use crate::services::tools::Tools;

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

/// Un modelo que se puede elegir.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelChoice {
    /// Como lo entiende el agente.
    pub id: String,
    /// Para mostrarlo; si no tiene, se muestra `id`.
    pub name: Option<String>,
    /// Los esfuerzos que acepta.
    pub efforts: Vec<Effort>,
}

/// Los modelos que ofrece un agente. Vacío, solo queda lo que él decida.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Catalog {
    pub models: Vec<ModelChoice>,
}

impl Catalog {
    /// El que nombra `id`, sea como se ofrece o como lo informa el agente.
    pub fn find(&self, provider: Provider, id: &str) -> Option<&ModelChoice> {
        let mut models = self.models.iter();
        models.find(|model| is_model(provider, id, &model.id))
    }

    /// Los esfuerzos que se ofrecen con el modelo elegido. Sin uno que esté en la lista, los que
    /// aceptan todos.
    pub fn efforts(&self, provider: Provider, chosen: Option<&str>) -> Vec<Effort> {
        if let Some(model) = chosen.and_then(|id| self.find(provider, id)) {
            return model.efforts.clone();
        }
        if self.models.is_empty() {
            return Vec::new();
        }
        let mut common = Effort::ALL.to_vec();
        common.retain(|effort| {
            self.models
                .iter()
                .all(|model| model.efforts.contains(effort))
        });
        common
    }
}

/// Los modelos que se conocen sin preguntarle nada al programa.
pub fn catalog(provider: Provider) -> Catalog {
    match provider {
        Provider::Claude => claude::options::catalog(),
        // Los de Antigravity solo se pueden preguntar con sesión, y su formato no se conoce.
        Provider::Codex | Provider::Antigravity => Catalog::default(),
    }
}

/// Los modelos de cada agente. Los de Codex se le preguntan a su programa, una sola vez y cuando
/// hacen falta; mientras no responde, o si falla, su lista está vacía.
#[derive(Debug)]
pub struct Catalogs {
    claude: Catalog,
    codex: Catalog,
    antigravity: Catalog,
    reading: Option<Task<Catalog>>,
}

impl Default for Catalogs {
    fn default() -> Self {
        Self {
            claude: catalog(Provider::Claude),
            codex: catalog(Provider::Codex),
            antigravity: catalog(Provider::Antigravity),
            reading: None,
        }
    }
}

impl Catalogs {
    pub fn of(&self, provider: Provider) -> &Catalog {
        match provider {
            Provider::Claude => &self.claude,
            Provider::Codex => &self.codex,
            Provider::Antigravity => &self.antigravity,
        }
    }

    /// Pide en segundo plano los de `provider`, si hay que preguntarlos y no se ha hecho.
    pub fn load(&mut self, ctx: &Context, tools: &Tools, provider: Provider) {
        if provider == Provider::Codex && self.reading.is_none() {
            let tools = tools.clone();
            self.reading = Some(Task::spawn(ctx, move || codex::read_catalog(&tools)));
        }
    }

    pub fn poll(&mut self) {
        if let Some(read) = self.reading.as_mut().and_then(Task::poll) {
            self.codex = read;
        }
    }
}

pub fn modes(provider: Provider) -> &'static [Mode] {
    match provider {
        Provider::Claude | Provider::Antigravity => &Mode::ALL,
        Provider::Codex => &codex::options::MODES,
    }
}

/// Lo que el workspace `root` define para todos.
pub fn defaults(provider: Provider, root: &Path) -> Options {
    match provider {
        Provider::Claude => claude::options::defaults(root),
        // No leen nada de `.claude/`, y lo suyo lo aplica cada uno.
        Provider::Codex | Provider::Antigravity => Options::default(),
    }
}

/// Si `id`, como lo informa el agente, es el modelo que nombra este alias.
pub fn is_model(provider: Provider, id: &str, alias: &str) -> bool {
    match provider {
        Provider::Claude => claude::options::is_model(id, alias),
        Provider::Codex | Provider::Antigravity => id == alias,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_catalog_offers_nothing() {
        let empty = Catalog::default();
        assert_eq!(empty.find(Provider::Claude, "opus"), None);
        assert_eq!(empty.efforts(Provider::Claude, None), []);
        assert_eq!(empty.efforts(Provider::Claude, Some("opus")), []);
    }

    #[test]
    fn the_efforts_depend_on_the_chosen_model() {
        let model = |id: &str, efforts: &[Effort]| ModelChoice {
            id: id.to_owned(),
            name: None,
            efforts: efforts.to_vec(),
        };
        let catalog = Catalog {
            models: vec![
                model("opus", &[Effort::Low, Effort::High]),
                model("sonnet", &[Effort::High, Effort::Max]),
            ],
        };
        let efforts = |chosen| catalog.efforts(Provider::Claude, chosen);
        assert_eq!(
            efforts(Some("claude-sonnet-5-6")),
            [Effort::High, Effort::Max]
        );
        assert_eq!(efforts(None), [Effort::High]);
        assert_eq!(efforts(Some("otro")), [Effort::High]);
    }
}
