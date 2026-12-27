//! Lo que Claude Code espera que la persona decida: un permiso, una pregunta o un plan. Llega por
//! el aviso `PermissionRequest`, y la respuesta vuelve por el mismo camino.

use serde_json::{Map, Value, json};

use super::hooks::{Event, Reply};
use crate::core::transcript::claude::kind_of;
use crate::core::transcript::{Kind, Question};

#[derive(Debug)]
pub struct Ask {
    /// Lo que quiere hacer.
    pub kind: Kind,
    /// Distinto en cada una.
    pub number: u64,
    input: Value,
    /// Lo que Claude Code propone para no volver a preguntar.
    rules: Vec<Value>,
    answers: Map<String, Value>,
    reply: Reply,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Response {
    Allow,
    /// Sí, y sin volver a preguntar en esta sesión.
    AllowInSession,
    /// No, y qué hacer en cambio. Sin nada, Claude se detiene.
    Deny(String),
    /// A la pregunta a la vista.
    Answer(String),
}

impl Ask {
    /// Nada, si el aviso no espera una respuesta.
    pub(super) fn new(event: Event, number: u64) -> Option<Self> {
        let Event { data, reply, .. } = event;
        let name = data["tool_name"].as_str().unwrap_or_default();
        let rules = data["permission_suggestions"].as_array();
        Some(Self {
            kind: kind_of(name, &data["tool_input"]),
            number,
            input: data["tool_input"].clone(),
            rules: rules.cloned().unwrap_or_default(),
            answers: Map::new(),
            reply: reply?,
        })
    }

    pub fn can_allow_in_session(&self) -> bool {
        !self.rules.is_empty()
    }

    /// La primera pregunta sin responder.
    pub fn question(&self) -> Option<&Question> {
        let Kind::Questions(questions) = &self.kind else {
            return None;
        };
        questions
            .iter()
            .find(|question| !self.answers.contains_key(&question.text))
    }

    /// Ya se respondió en la terminal, o la sesión terminó.
    pub(super) fn is_gone(&self) -> bool {
        self.reply.is_gone()
    }

    /// Responde. Vuelve lo que todavía queda por preguntar.
    pub(super) fn respond(mut self, response: Response) -> Option<Self> {
        let decision = match response {
            // Un plan aprobado así, sin devolverlo, seguiría esperando en la terminal.
            Response::Allow if matches!(self.kind, Kind::Plan(_)) => {
                json!({ "behavior": "allow", "updatedInput": self.input })
            }
            Response::Allow => json!({ "behavior": "allow" }),
            Response::AllowInSession => {
                // Claude Code puede proponer guardarlo en un archivo: aquí dura lo que la sesión.
                for rule in &mut self.rules {
                    rule["destination"] = "session".into();
                }
                json!({ "behavior": "allow", "updatedPermissions": self.rules })
            }
            Response::Deny(why) if why.is_empty() => {
                json!({ "behavior": "deny", "interrupt": true })
            }
            Response::Deny(why) => json!({ "behavior": "deny", "message": why }),
            Response::Answer(answer) => {
                if let Some(question) = self.question() {
                    let question = question.text.clone();
                    self.answers.insert(question, answer.into());
                }
                if self.question().is_some() {
                    return Some(self);
                }
                self.input["answers"] = self.answers.into();
                json!({ "behavior": "allow", "updatedInput": self.input })
            }
        };
        self.reply.send(json!({
            "hookSpecificOutput": {
                "hookEventName": "PermissionRequest",
                "decision": decision,
            }
        }));
        None
    }
}
