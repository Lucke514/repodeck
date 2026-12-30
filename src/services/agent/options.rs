//! Lo que se puede elegir para una sesión, y qué ofrece cada agente.

use std::path::Path;

use eframe::egui::Context;

use super::{antigravity, claude, codex};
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
        // En Antigravity el esfuerzo es parte del modelo: aparte solo se elige sin uno.
        if provider == Provider::Antigravity {
            return match chosen {
                Some(_) => Vec::new(),
                None => Effort::ALL.to_vec(),
            };
        }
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
        Provider::Codex | Provider::Antigravity => Catalog::default(),
    }
}

/// Los modelos de cada agente. Los de Codex y Antigravity se le preguntan a su programa, una sola
/// vez y cuando hacen falta; mientras no responde, o si falla, su lista está vacía.
#[derive(Debug)]
pub struct Catalogs {
    claude: Catalog,
    codex: Asked,
    antigravity: Asked,
}

/// Una lista que se le pregunta al programa.
#[derive(Debug, Default)]
struct Asked {
    catalog: Catalog,
    reading: Option<Task<Catalog>>,
}

impl Asked {
    fn load(&mut self, ctx: &Context, tools: &Tools, read: fn(&Tools) -> Catalog) {
        if self.reading.is_none() {
            let tools = tools.clone();
            self.reading = Some(Task::spawn(ctx, move || read(&tools)));
        }
    }

    fn retry(&mut self) {
        let is_done = self.reading.as_ref().is_some_and(|task| !task.is_running());
        if is_done && self.catalog.models.is_empty() {
            self.reading = None;
        }
    }

    fn poll(&mut self) {
        if let Some(read) = self.reading.as_mut().and_then(Task::poll) {
            self.catalog = read;
        }
    }
}

impl Default for Catalogs {
    fn default() -> Self {
        Self {
            claude: catalog(Provider::Claude),
            codex: Asked::default(),
            antigravity: Asked::default(),
        }
    }
}

impl Catalogs {
    pub fn of(&self, provider: Provider) -> &Catalog {
        match provider {
            Provider::Claude => &self.claude,
            Provider::Codex => &self.codex.catalog,
            Provider::Antigravity => &self.antigravity.catalog,
        }
    }

    /// Pide en segundo plano los de `provider`, si hay que preguntarlos y no se ha hecho.
    pub fn load(&mut self, ctx: &Context, tools: &Tools, provider: Provider) {
        match provider {
            Provider::Claude => {}
            Provider::Codex => self.codex.load(ctx, tools, codex::read_catalog),
            Provider::Antigravity => {
                self.antigravity.load(ctx, tools, antigravity::read_catalog);
            }
        }
    }

    /// Si una lista llegó vacía, la próxima `load` la vuelve a pedir. Se llama al abrir una
    /// ventana, nunca en cada cuadro.
    pub fn retry(&mut self) {
        self.codex.retry();
        self.antigravity.retry();
    }

    pub fn poll(&mut self) {
        self.codex.poll();
        self.antigravity.poll();
    }
}

/// Si informa con qué modelo y permisos está mientras corre.
pub fn reports_settings(provider: Provider) -> bool {
    match provider {
        Provider::Claude | Provider::Antigravity => true,
        Provider::Codex => false,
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
    use std::thread;
    use std::time::Duration;

    use super::*;
    use crate::services::tools::tests::{script, tools};

    #[test]
    fn an_empty_catalog_offers_nothing() {
        let empty = Catalog::default();
        assert_eq!(empty.find(Provider::Claude, "opus"), None);
        assert_eq!(empty.efforts(Provider::Claude, None), []);
        assert_eq!(empty.efforts(Provider::Claude, Some("opus")), []);
        assert_eq!(empty.efforts(Provider::Codex, None), []);
        assert_eq!(empty.efforts(Provider::Antigravity, None), Effort::ALL);
        assert_eq!(empty.efforts(Provider::Antigravity, Some("m-low")), []);
    }

    #[test]
    fn an_empty_list_is_asked_again_only_on_request() {
        let dir = tempfile::tempdir().unwrap();
        let tools = tools(dir.path());
        let codex = |text| script(&dir.path().join("bin/codex"), text);
        let ctx = Context::default();
        let mut catalogs = Catalogs::default();
        let read = |catalogs: &mut Catalogs| {
            catalogs.load(&ctx, &tools, Provider::Codex);
            while catalogs
                .codex
                .reading
                .as_ref()
                .is_some_and(Task::is_running)
            {
                thread::sleep(Duration::from_millis(10));
                catalogs.poll();
            }
            catalogs.of(Provider::Codex).models.len()
        };
        codex("exit 1");
        assert_eq!(read(&mut catalogs), 0);
        codex(r#"echo '{"models":[{"slug":"a","visibility":"list"}]}'"#);
        assert_eq!(read(&mut catalogs), 0);
        catalogs.retry();
        assert_eq!(read(&mut catalogs), 1);

        // La de Antigravity se pide aparte: la de Codex ya pedida no la frena.
        script(&dir.path().join("bin/agy"), r"printf 'a\tA\n'");
        catalogs.load(&ctx, &tools, Provider::Antigravity);
        while catalogs.of(Provider::Antigravity).models.is_empty() {
            thread::sleep(Duration::from_millis(10));
            catalogs.poll();
        }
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
