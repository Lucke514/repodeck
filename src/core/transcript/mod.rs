//! Lo conversado, en bloques: el modelo común, que no depende de cómo lo guarda cada agente.

use crate::core::diff::Line;

pub mod claude;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    /// Lo que pidió la persona.
    Prompt(String),
    /// Lo que dice el agente, en Markdown.
    Text(String),
    /// Un comando que resolvió el programa, sin pedirle nada al agente. Se ve como un pedido.
    LocalCommand(String),
    /// Lo que respondió el programa a uno. Se ve como lo que dice el agente.
    LocalOutput(String),
    Tool(Tool),
    /// La persona lo interrumpió.
    Interrupted,
    /// La sesión no pudo seguir, y por qué.
    Error(String),
}

/// Algo que hizo el agente.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tool {
    id: String,
    pub kind: Kind,
    /// La carpeta donde lo hizo.
    pub folder: String,
    /// Nada mientras no termina.
    pub outcome: Option<Outcome>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Read(String),
    Edit {
        path: String,
        lines: Vec<Line>,
    },
    Run(String),
    Search(String),
    Plan(String),
    Questions(Vec<Question>),
    /// Otra herramienta: su nombre y sobre qué.
    Other {
        name: String,
        about: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub text: String,
    pub failed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    pub text: String,
    /// Lo que se puede elegir y qué significa.
    pub options: Vec<(String, String)>,
    /// Se puede elegir más de una.
    pub many: bool,
    /// Lo que ya se respondió.
    pub answer: Option<String>,
}
