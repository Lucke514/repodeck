//! Lo conversado, en bloques. Claude Code guarda cada sesión en un archivo, una línea por paso;
//! aquí se entiende lo que hay que mostrar y se pasa por alto lo demás.

use std::collections::HashMap;

use serde_json::Value;

use crate::core::diff::{self, Change, Line};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    /// Lo que pidió la persona.
    Prompt(String),
    /// Lo que dice Claude, en Markdown.
    Text(String),
    Tool(Tool),
    /// La persona lo interrumpió.
    Interrupted,
    /// La sesión no pudo seguir, y por qué.
    Error(String),
}

/// Algo que hizo Claude.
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

impl Kind {
    pub fn of(name: &str, input: &Value) -> Self {
        let text = |key: &str| input[key].as_str().unwrap_or_default().to_owned();
        match name {
            "Read" => Self::Read(text("file_path")),
            "Edit" => Self::Edit {
                path: text("file_path"),
                lines: diff::lines(&text("old_string"), &text("new_string")),
            },
            "Write" => Self::Edit {
                path: text("file_path"),
                lines: diff::lines("", &text("content")),
            },
            "NotebookEdit" => Self::Edit {
                path: text("notebook_path"),
                lines: diff::lines("", &text("new_source")),
            },
            "Bash" => Self::Run(text("command")),
            "Grep" | "Glob" => Self::Search(text("pattern")),
            "ExitPlanMode" => Self::Plan(text("plan")),
            "AskUserQuestion" => Self::Questions(questions(input)),
            _ => Self::Other {
                name: name.to_owned(),
                about: about(input),
            },
        }
    }
}

/// Lo más útil para saber sobre qué se usó una herramienta que no se conoce.
fn about(input: &Value) -> String {
    let known = [
        "description",
        "subject",
        "skill",
        "query",
        "url",
        "file_path",
    ];
    let found = known.iter().find_map(|key| input[*key].as_str());
    let first = || input.as_object()?.values().find_map(Value::as_str);
    let text = found.or_else(first).unwrap_or_default();
    text.lines().next().unwrap_or_default().to_owned()
}

fn questions(input: &Value) -> Vec<Question> {
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    list(&input["questions"])
        .iter()
        .map(|question| Question {
            text: text(&question["question"]),
            options: list(&question["options"])
                .iter()
                .map(|option| (text(&option["label"]), text(&option["description"])))
                .collect(),
            many: question["multiSelect"].as_bool().unwrap_or(false),
            answer: None,
        })
        .collect()
}

/// Una conversación, que crece a medida que llegan líneas.
#[derive(Debug, Default)]
pub struct Transcript {
    pub blocks: Vec<Block>,
    /// Cuántos bloques había después de cada línea, para volver a ese punto si la persona retoma
    /// la conversación desde más atrás.
    marks: HashMap<String, usize>,
}

impl Transcript {
    /// Suma una línea del archivo. Una que no se entiende no detiene la lectura.
    pub fn add(&mut self, line: &str) {
        let Ok(entry) = serde_json::from_str::<Value>(line) else {
            return;
        };
        // Lo que hace un subagente queda en su propio registro.
        if entry["isSidechain"] == true {
            return;
        }
        let is_hidden = entry["isMeta"] == true || entry["isCompactSummary"] == true;
        match entry["type"].as_str() {
            Some("user") if !is_hidden => self.user(&entry),
            Some("assistant") => self.assistant(&entry),
            // Lo que se le pidió mientras trabajaba.
            Some("attachment") if entry["attachment"]["type"] == "queued_command" => {
                let queued = &entry["attachment"];
                if queued["commandMode"].as_str().unwrap_or("prompt") == "prompt" {
                    self.prompt(&content(&queued["prompt"]));
                }
            }
            _ => {}
        }
        if let Some(id) = entry["uuid"].as_str() {
            self.marks.insert(id.to_owned(), self.blocks.len());
        }
    }

    fn user(&mut self, entry: &Value) {
        let message = &entry["message"]["content"];
        let results = message.as_array().into_iter().flatten();
        let mut has_results = false;
        for result in results.filter(|part| part["type"] == "tool_result") {
            has_results = true;
            self.finish(result, &entry["toolUseResult"]);
        }
        if has_results {
            return;
        }
        // Un pedido que sigue a algo anterior deja atrás lo que vino después.
        let parent = entry["parentUuid"].as_str();
        if let Some(at) = parent.and_then(|parent| self.marks.get(parent)) {
            self.blocks.truncate(*at);
        }
        self.prompt(&content(message));
    }

    fn prompt(&mut self, text: &str) {
        let text = text.trim();
        if let Some(name) = between(text, "command-name") {
            let arguments = between(text, "command-args").unwrap_or_default();
            let command = format!("{name} {arguments}");
            self.blocks.push(Block::Prompt(command.trim().to_owned()));
        } else if let Some(output) = between(text, "local-command-stdout") {
            let output = plain(output);
            if !output.is_empty() {
                self.blocks.push(Block::Text(output));
            }
        } else if text.starts_with("[Request interrupted by user") {
            self.blocks.push(Block::Interrupted);
        } else if !text.is_empty() && !is_notice(text) {
            self.blocks.push(Block::Prompt(text.to_owned()));
        }
    }

    fn assistant(&mut self, entry: &Value) {
        let parts = entry["message"]["content"].as_array();
        for part in parts.into_iter().flatten() {
            match part["type"].as_str() {
                Some("text") => {
                    let text = part["text"].as_str().unwrap_or_default().trim();
                    if text.is_empty() {
                        continue;
                    }
                    let text = text.to_owned();
                    self.blocks.push(if entry["isApiErrorMessage"] == true {
                        Block::Error(text)
                    } else {
                        Block::Text(text)
                    });
                }
                Some("tool_use") => {
                    let name = part["name"].as_str().unwrap_or_default();
                    self.blocks.push(Block::Tool(Tool {
                        id: part["id"].as_str().unwrap_or_default().to_owned(),
                        kind: Kind::of(name, &part["input"]),
                        folder: entry["cwd"].as_str().unwrap_or_default().to_owned(),
                        outcome: None,
                    }));
                }
                _ => {}
            }
        }
    }

    /// El resultado de algo que hizo Claude.
    fn finish(&mut self, result: &Value, details: &Value) {
        let id = result["tool_use_id"].as_str().unwrap_or_default();
        let tool = self.blocks.iter_mut().rev().find_map(|block| match block {
            Block::Tool(tool) if tool.id == id => Some(tool),
            _ => None,
        });
        let Some(tool) = tool else { return };
        let failed = result["is_error"] == true;
        match &mut tool.kind {
            Kind::Edit { lines, .. } if !failed => {
                let patch = patch(&details["structuredPatch"]);
                if !patch.is_empty() {
                    *lines = patch;
                }
            }
            Kind::Questions(questions) => {
                for question in questions {
                    let answer = details["answers"][&question.text].as_str();
                    question.answer = answer.map(str::to_owned);
                }
            }
            _ => {}
        }
        let text = plain(&content(&result["content"]));
        let text = text
            .strip_prefix("<tool_use_error>")
            .and_then(|text| text.strip_suffix("</tool_use_error>"))
            .unwrap_or(&text);
        tool.outcome = Some(Outcome {
            text: text.to_owned(),
            failed,
        });
    }
}

/// El texto de un mensaje, que puede venir en partes.
fn content(value: &Value) -> String {
    if let Some(text) = value.as_str() {
        return text.to_owned();
    }
    let parts = value.as_array().into_iter().flatten();
    let texts: Vec<_> = parts.filter_map(|part| part["text"].as_str()).collect();
    texts.join("\n")
}

/// Lo que Claude Code se escribe a sí mismo entre etiquetas, no la persona.
fn is_notice(text: &str) -> bool {
    [
        "<system-reminder>",
        "<task-notification>",
        "<local-command-",
        "<bash-",
        "<command-",
    ]
    .iter()
    .any(|tag| text.starts_with(tag))
}

fn between<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let (_, rest) = text
        .strip_prefix('<')
        .and(text.split_once(&format!("<{tag}>")))?;
    let (inside, _) = rest.split_once(&format!("</{tag}>"))?;
    Some(inside)
}

/// Sin los códigos de color de la terminal.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('\x1b') {
        out.push_str(before);
        rest = match after.strip_prefix('[') {
            Some(code) => {
                let end = code.find(|c: char| ('@'..='~').contains(&c));
                end.map_or("", |end| &code[end + 1..])
            }
            None => after,
        };
    }
    out.push_str(rest);
    out.replace('\t', "    ").trim_end().to_owned()
}

/// Las líneas de un cambio, con su lugar en el archivo.
fn patch(hunks: &Value) -> Vec<Line> {
    let mut lines = Vec::new();
    for hunk in hunks.as_array().into_iter().flatten() {
        let start = |key: &str| hunk[key].as_u64().unwrap_or(1) as usize;
        let (mut old, mut new) = (start("oldStart"), start("newStart"));
        for line in hunk["lines"].as_array().into_iter().flatten() {
            let line = line.as_str().unwrap_or_default();
            let mut chars = line.chars();
            let (change, number) = match chars.next() {
                Some('+') => (Change::Added, new),
                Some('-') => (Change::Removed, old),
                // «\ No newline at end of file» no es una línea.
                Some('\\') => continue,
                _ => (Change::Same, new),
            };
            old += usize::from(change != Change::Added);
            new += usize::from(change != Change::Removed);
            lines.push(Line {
                change,
                number,
                text: chars.as_str().to_owned(),
            });
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn read(lines: &[Value]) -> Vec<Block> {
        let mut transcript = Transcript::default();
        for line in lines {
            transcript.add(&line.to_string());
        }
        transcript.blocks
    }

    fn says(part: Value) -> Value {
        json!({"type": "assistant", "cwd": "/ws", "message": {"content": [part]}})
    }

    fn uses(id: &str, name: &str, input: Value) -> Value {
        says(json!({"type": "tool_use", "id": id, "name": name, "input": input}))
    }

    fn result(id: &str, content: Value, details: Value) -> Value {
        let part = json!({"type": "tool_result", "tool_use_id": id, "content": content});
        json!({"type": "user", "message": {"content": [part]}, "toolUseResult": details})
    }

    #[test]
    fn a_turn_becomes_blocks_and_the_rest_is_ignored() {
        let blocks = read(&[
            json!({"type": "mode"}),
            json!({"type": "user", "message": {"content": "agrega moneda"}}),
            json!({"type": "user", "isMeta": true, "message": {"content": "interno"}}),
            json!({"type": "user", "message": {"content": "<task-notification>x"}}),
            says(json!({"type": "thinking", "thinking": "mmm"})),
            says(json!({"type": "text", "text": "Reviso."})),
            json!({"type": "assistant", "isSidechain": true, "message": {"content": [{"type": "text", "text": "de otro"}]}}),
            uses("1", "Read", json!({"file_path": "/ws/a.ts"})),
        ]);
        let [Block::Prompt(prompt), Block::Text(text), Block::Tool(tool)] = &blocks[..] else {
            panic!("{blocks:?}");
        };
        assert_eq!((&**prompt, &**text), ("agrega moneda", "Reviso."));
        assert_eq!(tool.kind, Kind::Read("/ws/a.ts".into()));
        assert_eq!(tool.outcome, None);
    }

    #[test]
    fn an_edit_shows_its_place_in_the_file() {
        let patch = json!([{"oldStart": 18, "newStart": 18, "lines": [" total", "-a", "+b", "+c", "\\ No newline at end of file"]}]);
        let blocks = read(&[
            uses(
                "1",
                "Edit",
                json!({"file_path": "p.ts", "old_string": "a", "new_string": "b"}),
            ),
            result("1", json!("listo"), json!({"structuredPatch": patch})),
        ]);
        let [Block::Tool(tool)] = &blocks[..] else {
            panic!("{blocks:?}");
        };
        let Kind::Edit { lines, .. } = &tool.kind else {
            panic!("{tool:?}");
        };
        let lines: Vec<_> = lines
            .iter()
            .map(|line| (line.change, line.number, &*line.text))
            .collect();
        assert_eq!(
            lines,
            [
                (Change::Same, 18, "total"),
                (Change::Removed, 19, "a"),
                (Change::Added, 19, "b"),
                (Change::Added, 20, "c"),
            ]
        );
    }

    #[test]
    fn a_command_keeps_its_output_without_colors() {
        let output = json!([{"type": "text", "text": "\u{1b}[31mrojo\u{1b}[0m\tfin\n"}]);
        let mut failed = result("1", output, Value::Null);
        failed["message"]["content"][0]["is_error"] = true.into();
        let blocks = read(&[uses("1", "Bash", json!({"command": "npm test"})), failed]);
        let [Block::Tool(tool)] = &blocks[..] else {
            panic!("{blocks:?}");
        };
        let outcome = tool.outcome.as_ref().unwrap();
        assert_eq!((&*outcome.text, outcome.failed), ("rojo    fin", true));
    }

    #[test]
    fn a_question_keeps_its_answer() {
        let input = json!({"questions": [{"question": "¿Dónde?", "multiSelect": false,
            "options": [{"label": "Aquí", "description": "cerca"}]}]});
        let blocks = read(&[
            uses("1", "AskUserQuestion", input),
            result("1", json!("ok"), json!({"answers": {"¿Dónde?": "Aquí"}})),
        ]);
        let [
            Block::Tool(Tool {
                kind: Kind::Questions(all),
                ..
            }),
        ] = &blocks[..]
        else {
            panic!("{blocks:?}");
        };
        assert_eq!(all[0].options, [("Aquí".into(), "cerca".into())]);
        assert_eq!(all[0].answer.as_deref(), Some("Aquí"));
    }

    #[test]
    fn going_back_in_the_conversation_leaves_out_what_came_after() {
        let user = |id: &str, parent: &str, text: &str| json!({"type": "user", "uuid": id, "parentUuid": parent, "message": {"content": text}});
        let blocks = read(&[
            user("1", "", "uno"),
            user("2", "1", "dos"),
            user("3", "2", "tres"),
            user("4", "1", "otro dos"),
        ]);
        let expected = ["uno", "otro dos"].map(|text| Block::Prompt(text.into()));
        assert_eq!(blocks, expected);
    }

    #[test]
    fn commands_queued_requests_and_errors_are_shown() {
        let blocks = read(&[
            json!({"type": "user", "message": {"content": "<command-name>/clear</command-name>\n<command-args></command-args>"}}),
            json!({"type": "attachment", "attachment": {"type": "queued_command", "prompt": "y los tests", "commandMode": "prompt"}}),
            json!({"type": "assistant", "isApiErrorMessage": true, "message": {"content": [{"type": "text", "text": "Sin conexión"}]}}),
        ]);
        let expected = [
            Block::Prompt("/clear".into()),
            Block::Prompt("y los tests".into()),
            Block::Error("Sin conexión".into()),
        ];
        assert_eq!(blocks, expected);
    }
}
