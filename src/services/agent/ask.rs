//! Lo que las pantallas ven de una sesión: lo que informa el agente y lo que espera que la persona
//! decida.

use super::Effort;
use crate::core::transcript::{Kind, Question};

/// Lo que informa el agente de la sesión.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    /// Cambia si la persona parte otra conversación en la misma sesión.
    pub session: Option<String>,
    /// El nombre que la persona le puso.
    pub name: Option<String>,
    pub model: Option<Model>,
    pub effort: Option<Effort>,
    /// Porcentaje.
    pub context: Option<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    pub id: String,
    /// Como lo escribe el agente: «Opus 5.6».
    pub name: String,
}

/// Lo que pide en la terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Demand {
    /// Confiar en la carpeta.
    Trust,
    Other,
}

/// Un permiso, una pregunta o un plan.
#[derive(Debug)]
pub struct Ask {
    /// Lo que quiere hacer.
    pub kind: Kind,
    /// Distinto en cada una.
    pub number: u64,
    can_allow_in_session: bool,
    /// Cada pregunta respondida, con su respuesta.
    answers: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Response {
    Allow,
    /// Sí, y sin volver a preguntar en esta sesión.
    AllowInSession,
    /// No, y qué hacer en cambio. Sin nada, el agente se detiene.
    Deny(String),
    /// A la pregunta a la vista.
    Answer(String),
}

impl Ask {
    pub(super) fn new(kind: Kind, number: u64, can_allow_in_session: bool) -> Self {
        Self {
            kind,
            number,
            can_allow_in_session,
            answers: Vec::new(),
        }
    }

    pub fn can_allow_in_session(&self) -> bool {
        self.can_allow_in_session
    }

    /// La primera pregunta sin responder.
    pub fn question(&self) -> Option<&Question> {
        let Kind::Questions(questions) = &self.kind else {
            return None;
        };
        let is_answered =
            |question: &Question| self.answers.iter().any(|(text, _)| *text == question.text);
        questions.iter().find(|question| !is_answered(question))
    }

    /// Responde la pregunta a la vista.
    pub(super) fn answer(&mut self, answer: String) {
        if let Some(question) = self.question() {
            let question = question.text.clone();
            self.answers.push((question, answer));
        }
    }

    pub(super) fn answers(&self) -> &[(String, String)] {
        &self.answers
    }
}
