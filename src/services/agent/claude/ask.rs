//! Lo que Claude Code espera que la persona decida. Llega por el aviso `PermissionRequest`, y la
//! respuesta vuelve por el mismo camino.

use serde_json::{Map, Value, json};

use super::hooks::{Event, Reply};
use crate::core::transcript::Kind;
use crate::core::transcript::claude::kind_of;
use crate::services::agent::{Ask, Response};

/// Un aviso que espera respuesta.
#[derive(Debug)]
pub struct Permission {
    pub ask: Ask,
    input: Value,
    /// Lo que Claude Code propone para no volver a preguntar.
    rules: Vec<Value>,
    reply: Reply,
}

impl Permission {
    /// Nada, si el aviso no espera una respuesta.
    pub fn new(event: Event, number: u64) -> Option<Self> {
        let Event { data, reply, .. } = event;
        let name = data["tool_name"].as_str().unwrap_or_default();
        let rules = data["permission_suggestions"].as_array();
        let rules = rules.cloned().unwrap_or_default();
        let kind = kind_of(name, &data["tool_input"]);
        Some(Self {
            ask: Ask::new(kind, number, !rules.is_empty()),
            input: data["tool_input"].clone(),
            rules,
            reply: reply?,
        })
    }

    /// Ya se respondió en la terminal, o la sesión terminó.
    pub fn is_gone(&self) -> bool {
        self.reply.is_gone()
    }

    /// Responde. Vuelve lo que todavía queda por preguntar.
    pub fn respond(mut self, response: Response) -> Option<Self> {
        let decision = match response {
            // Un plan aprobado así, sin devolverlo, seguiría esperando en la terminal.
            Response::Allow if matches!(self.ask.kind, Kind::Plan(_)) => {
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
                self.ask.answer(answer);
                if self.ask.question().is_some() {
                    return Some(self);
                }
                let answers = self.ask.answers().iter();
                let answers: Map<_, _> = answers
                    .map(|(question, answer)| (question.clone(), answer.clone().into()))
                    .collect();
                self.input["answers"] = answers.into();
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
