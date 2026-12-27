//! Los subagentes de un workspace: un `.md` por cada uno, con un encabezado que dice qué puede
//! usar y un texto con sus instrucciones.

use std::fs;
use std::path::{Path, PathBuf};

use rust_i18n::t;
use serde_json::{Map, Value};

use crate::core::config_file::{self, ConfigFile, SaveError};
use crate::core::frontmatter;
use crate::core::git;
use crate::core::skills::words;

pub const FOLDER: &str = ".claude/agents";

/// Herramientas que solo miran. Con otras, un subagente puede cambiar cosas.
const READ_ONLY: [&str; 7] = [
    "Read",
    "Glob",
    "Grep",
    "LS",
    "NotebookRead",
    "WebFetch",
    "WebSearch",
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Agent {
    /// Dentro de `.claude/agents`.
    pub file: PathBuf,
    pub name: String,
    pub description: String,
    /// `None`: no las limita, así que tiene todas.
    pub tools: Option<Vec<String>>,
    pub model: Option<String>,
    /// Con qué color lo muestra Claude Code.
    pub color: Option<String>,
    pub body: String,
    /// Por qué Claude Code lo ignora.
    pub problem: Option<String>,
}

/// Lo que un subagente podrá hacer, más allá de leer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    pub writes: bool,
    pub commands: bool,
    pub mcp: bool,
    pub hooks: bool,
    pub permission_mode: Option<String>,
}

/// Las instrucciones por partes, para explicar qué hace.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Card {
    pub role: String,
    pub steps: String,
    pub result: String,
}

pub fn list(root: &Path) -> Vec<Agent> {
    let folder = root.join(FOLDER);
    let mut files = Vec::new();
    find(&folder, Path::new(""), &mut files);
    files.sort();
    files
        .into_iter()
        .map(|file| match config_file::read(&folder.join(&file)) {
            Ok(text) => parse(file, &text.unwrap_or_default()),
            Err(err) => Agent {
                name: stem(&file),
                file,
                problem: Some(err),
                ..Agent::default()
            },
        })
        .collect()
}

pub fn parse(file: PathBuf, text: &str) -> Agent {
    let (header, body) = frontmatter::split(text);
    let fields = header.map_or_else(|| Ok(Map::new()), frontmatter::parse);
    let mut agent = Agent {
        name: stem(&file),
        file,
        body: body.trim().to_owned(),
        ..Agent::default()
    };
    let fields = match fields {
        Ok(fields) => fields,
        Err(err) => {
            agent.problem = Some(t!("agents.bad_header", err = err).into_owned());
            return agent;
        }
    };
    let text = |key: &str| {
        let value = fields.get(key).and_then(Value::as_str);
        value.map(str::trim).filter(|value| !value.is_empty())
    };
    match text("name") {
        Some(name) if check_name(name).is_ok() => agent.name = name.to_owned(),
        Some(name) => agent.problem = check_name(name).err(),
        None => agent.problem = Some(t!("agents.no_name").into_owned()),
    }
    match text("description") {
        Some(description) => agent.description = description.to_owned(),
        None if agent.problem.is_none() => {
            agent.problem = Some(t!("agents.no_description").into_owned());
        }
        None => {}
    }
    agent.model = text("model").map(str::to_owned);
    agent.color = text("color").map(str::to_owned);
    agent.tools = fields.get("tools").map(|tools| words(Some(tools)));
    agent
}

/// Lo que podrá hacer un subagente con este archivo.
pub fn marks(text: &str) -> Marks {
    let (header, _) = frontmatter::split(text);
    let fields = header
        .and_then(|header| frontmatter::parse(header).ok())
        .unwrap_or_default();
    let tools = fields.get("tools").map(|tools| words(Some(tools)));
    let denied = words(fields.get("disallowedTools"));
    let base = |tool: &str| tool.split('(').next().unwrap_or(tool).to_owned();
    let is_denied = |tool: &str| denied.iter().any(|denied| base(denied) == tool);
    let has = |test: &dyn Fn(&str) -> bool, all: bool| {
        tools
            .as_ref()
            .map_or(all, |tools| tools.iter().any(|tool| test(&base(tool))))
    };
    let shell = |tool: &str| matches!(tool, "Bash" | "PowerShell" | "Monitor");
    let is_mcp = |tool: &str| tool.starts_with("mcp__");
    let other = |tool: &str| !READ_ONLY.contains(&tool) && !shell(tool) && !is_mcp(tool);
    Marks {
        writes: has(
            &other,
            !["Write", "Edit"].iter().all(|tool| is_denied(tool)),
        ),
        commands: has(&shell, !is_denied("Bash")),
        mcp: has(&is_mcp, true) || fields.contains_key("mcpServers"),
        hooks: fields.contains_key("hooks"),
        permission_mode: fields
            .get("permissionMode")
            .and_then(Value::as_str)
            .map(str::to_owned),
    }
}

/// Las partes de las instrucciones, si las trae separadas. Los títulos pueden estar en cualquiera
/// de los idiomas de la app.
pub fn card(body: &str) -> Option<Card> {
    let mut card = Card::default();
    let mut current: Option<&mut String> = None;
    for line in body.lines() {
        if let Some(title) = line.strip_prefix("## ") {
            let is = |key: &str| {
                rust_i18n::available_locales!()
                    .iter()
                    .any(|code| t!(key, locale = code) == title.trim())
            };
            current = if is("agents.role") {
                Some(&mut card.role)
            } else if is("agents.steps") {
                Some(&mut card.steps)
            } else if is("agents.result") {
                Some(&mut card.result)
            } else {
                None
            };
        } else if let Some(part) = &mut current {
            part.push_str(line);
            part.push('\n');
        }
    }
    for part in [&mut card.role, &mut card.steps, &mut card.result] {
        *part = part.trim().to_owned();
    }
    (!card.role.is_empty() && !card.steps.is_empty()).then_some(card)
}

/// Las instrucciones escritas por partes, con los títulos en el idioma de la app.
pub fn body(card: &Card) -> String {
    let part = |key: &str, text: &str| format!("## {}\n\n{}\n", t!(key), text.trim());
    [
        part("agents.role", &card.role),
        part("agents.steps", &card.steps),
        part("agents.result", &card.result),
    ]
    .join("\n")
}

/// El archivo de un subagente. Parte de `previous` para conservar los campos que RepoDeck no conoce.
pub fn text(agent: &Agent, previous: &str) -> String {
    let (header, _) = frontmatter::split(previous);
    let mut text = header.map_or_else(String::new, |header| format!("---\n{header}---\n"));
    let tools = agent.tools.as_ref().map(|tools| tools.join(", "));
    for (field, value) in [
        ("name", Some(agent.name.as_str())),
        ("description", Some(agent.description.as_str())),
        ("tools", tools.as_deref()),
        ("model", agent.model.as_deref()),
    ] {
        let fields = frontmatter::split(&text).0.map(frontmatter::parse);
        let fields = fields.and_then(Result::ok).unwrap_or_default();
        let same = match field {
            "tools" => fields.get(field).map(|tools| words(Some(tools))) == agent.tools,
            _ => fields.get(field).and_then(Value::as_str) == value,
        };
        if !same {
            text = frontmatter::set(&text, field, value);
        }
    }
    format!("{}\n\n{}\n", text.trim_end(), agent.body.trim())
}

pub fn check_name(name: &str) -> Result<(), String> {
    if name.is_empty()
        || name.starts_with('-')
        || name.contains([':', '/', '\\', '\n'])
        || name.starts_with('.')
        || name.chars().count() > 256
    {
        return Err(t!("agents.bad_name", name = name).into_owned());
    }
    Ok(())
}

/// Guarda uno nuevo. No reemplaza a otro con el mismo nombre.
pub fn create(root: &Path, agent: &Agent) -> Result<(), String> {
    check_name(&agent.name)?;
    let path = root.join(FOLDER).join(format!("{}.md", agent.name));
    let taken = list(root).iter().any(|other| other.name == agent.name);
    if taken || path.exists() {
        return Err(t!("agents.taken", name = agent.name).into_owned());
    }
    config_file::write(&path, &text(agent, ""))
}

/// Copia uno que viene de otra parte, con su texto tal cual. Solo cambia el nombre, si se pidió
/// otro.
pub fn add(root: &Path, name: &str, text: &str) -> Result<(), String> {
    check_name(name)?;
    let path = root.join(FOLDER).join(format!("{name}.md"));
    if path.exists() || list(root).iter().any(|other| other.name == name) {
        return Err(t!("agents.taken", name = name).into_owned());
    }
    let found = parse(format!("{name}.md").into(), text);
    let is_same = found.problem.is_none() && found.name == name;
    if is_same {
        return config_file::write(&path, text);
    }
    config_file::write(&path, &frontmatter::set(text, "name", Some(name)))
}

/// Guarda los cambios de uno que ya existe, si nadie más lo cambió.
pub fn save(file: &mut ConfigFile, agent: &Agent) -> Result<(), SaveError> {
    check_name(&agent.name).map_err(SaveError::Failed)?;
    let new = text(agent, file.text());
    file.save(&new)
}

pub fn remove(root: &Path, file: &Path) -> Result<(), String> {
    let path = root.join(FOLDER).join(file);
    fs::remove_file(&path)
        .map_err(|err| t!("error.remove", path = path.display(), err = err).into_owned())
}

pub fn is_unrecoverable(root: &Path, file: &Path) -> bool {
    !git::is_committed(root, &Path::new(FOLDER).join(file))
}

/// Si la persona o alguno de los repos tiene uno con el mismo nombre.
pub fn also_in(name: &str, folder: &Path) -> bool {
    let mut files = Vec::new();
    find(&folder.join("agents"), Path::new(""), &mut files);
    files.into_iter().any(|file| {
        let text = config_file::read(&folder.join("agents").join(&file));
        text.is_ok_and(|text| {
            let agent = parse(file, &text.unwrap_or_default());
            agent.problem.is_none() && agent.name == name
        })
    })
}

fn find(folder: &Path, inside: &Path, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder.join(inside))
        .into_iter()
        .flatten()
        .flatten()
    {
        let path = inside.join(entry.file_name());
        if entry.path().is_dir() {
            find(folder, &path, files);
        } else if path.extension().is_some_and(|ext| ext == "md") {
            files.push(path);
        }
    }
}

fn stem(file: &Path) -> String {
    file.file_stem()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const REVIEWER: &str = "---\nname: revisor\ndescription: Revisa antes de un PR.\ntools:\n  - Read\n  - Grep\nmaxTurns: 9\n---\n\nRevisa el diff completo.\n";

    fn agent(text: &str) -> Agent {
        parse("archivo.md".into(), text)
    }

    #[test]
    fn says_why_claude_code_would_ignore_a_file() {
        assert_eq!(agent(REVIEWER).problem, None);
        assert_eq!(agent(REVIEWER).name, "revisor");
        assert_eq!(agent("Hola").name, "archivo");
        for text in [
            "Hola",
            "---\nname: a\n---\n",
            "---\ndescription: b\n---\n",
            "---\nname: a:b\ndescription: c\n---\n",
            "---\nname: [\n---\n",
        ] {
            assert!(agent(text).problem.is_some(), "{text}");
        }
    }

    #[test]
    fn marks_what_goes_beyond_reading() {
        let with = |fields: &str| marks(&format!("---\nname: a\n{fields}---\n"));
        assert_eq!(marks(REVIEWER), Marks::default());
        let all = with("");
        assert!(all.writes && all.commands && all.mcp && !all.hooks);
        assert_eq!(
            with("tools: Read, Bash(npm test *)\n"),
            Marks {
                commands: true,
                ..Marks::default()
            }
        );
        let denied = with("disallowedTools: Write, Edit, Bash\n");
        assert!(!denied.writes && !denied.commands);
        let special =
            with("tools: Read\nhooks: {}\npermissionMode: acceptEdits\nmcpServers: [x]\n");
        assert!(special.hooks && special.mcp);
        assert_eq!(special.permission_mode.as_deref(), Some("acceptEdits"));
    }

    #[test]
    fn the_card_is_read_from_the_same_instructions_claude_gets() {
        let card = Card {
            role: "Revisor de seguridad".into(),
            steps: "- Lee todo\n- Busca datos sensibles".into(),
            result: "Una lista corta".into(),
        };
        let written = body(&card);
        assert_eq!(super::card(&written), Some(card));
        assert_eq!(super::card("Revisa el diff completo."), None);
    }

    #[test]
    fn editing_keeps_unknown_fields() {
        let mut edited = agent(REVIEWER);
        assert_eq!(text(&edited, REVIEWER), REVIEWER);
        edited.model = Some("haiku".into());
        edited.body = "Otra cosa.".into();
        assert_eq!(
            text(&edited, REVIEWER),
            REVIEWER
                .replace("maxTurns: 9\n", "maxTurns: 9\nmodel: haiku\n")
                .replace("Revisa el diff completo.", "Otra cosa.")
        );
    }

    #[test]
    fn creates_lists_and_removes() {
        let ws = tempfile::tempdir().unwrap();
        let mut new = agent(REVIEWER);
        create(ws.path(), &new).unwrap();
        assert!(create(ws.path(), &new).is_err());
        let found = list(ws.path());
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].file, Path::new("revisor.md"));
        assert_eq!(found[0].tools, new.tools);
        assert!(is_unrecoverable(ws.path(), &found[0].file));
        assert!(also_in("revisor", &ws.path().join(".claude")));

        let path = ws.path().join(FOLDER).join("revisor.md");
        let mut file = ConfigFile::read(path).unwrap();
        new.description = "Otra".into();
        save(&mut file, &new).unwrap();
        assert_eq!(list(ws.path())[0].description, "Otra");

        remove(ws.path(), Path::new("revisor.md")).unwrap();
        assert!(list(ws.path()).is_empty());
    }
}
