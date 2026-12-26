//! Lo que Claude Code hace de verdad con los ajustes que le pasa RepoDeck.
//!
//! Abre el `claude` instalado contra un servidor local y mira qué le manda al modelo. No usa
//! ninguna cuenta ni sale a la red: `cargo test --test claude_real -- --ignored`

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use repodeck::core::bridge;
use repodeck::core::claude_settings::{Settings, for_repo};
use repodeck::services::draft::{Content, Draft, Goal};
use repodeck::services::launch::Launch;
use repodeck::services::terminal::{self, Terminal};
use serde_json::{Value, json};

/// Guarda cada pedido y contesta siempre un error, con lo que Claude Code termina.
fn server() -> (String, Arc<Mutex<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let received = Arc::new(Mutex::new(String::new()));
    let log = received.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = BufReader::new(stream.unwrap());
            let mut length = 0;
            let mut line = String::new();
            while stream.read_line(&mut line).unwrap_or(0) > 2 {
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
                line.clear();
            }
            let mut body = vec![0; length];
            let _ = stream.read_exact(&mut body);
            log.lock()
                .unwrap()
                .push_str(&String::from_utf8_lossy(&body));
            let error =
                r#"{"type":"error","error":{"type":"invalid_request_error","message":"x"}}"#;
            let _ = write!(
                stream.get_mut(),
                "HTTP/1.1 400 Bad Request\r\ncontent-type: application/json\r\n\
                 content-length: {}\r\nconnection: close\r\n\r\n{error}",
                error.len()
            );
        }
    });
    (url, received)
}

/// Todo lo que recibe el modelo al abrir Claude en `repo` con estos ajustes.
fn sent(repo: &Path, launch: &Launch) -> String {
    let (url, received) = server();
    let home = tempfile::tempdir().unwrap();
    let mut claude = Command::new("claude");
    claude.current_dir(repo).arg("-p");
    let done = claude
        .args(launch.arguments())
        .args(["--", "hola"])
        .env("HOME", home.path())
        .env_remove("CLAUDE_CONFIG_DIR")
        .env("ANTHROPIC_BASE_URL", url)
        .env("ANTHROPIC_API_KEY", "sk-ant-de-mentira")
        .env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    done.expect("falta `claude` en el PATH");
    let received = received.lock().unwrap().clone();
    assert!(
        received.contains("hola"),
        "Claude no llegó al servidor local"
    );
    received
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// Sin su propio Git, Claude Code toma la carpeta como parte del workspace.
fn init(repo: &Path) {
    let done = Command::new("git").args(["init", "-q"]).arg(repo).status();
    assert!(done.unwrap().success());
}

#[test]
#[ignore = "necesita Claude Code instalado"]
fn a_repo_follows_the_workspace_settings() {
    let dir = tempfile::tempdir().unwrap();
    let ws = dir.path();
    let shared = r#"{"language": "klingon", "attribution": {"commit": "", "pr": "PR-DEL-WS"}}"#;
    write(&ws.join(".claude/settings.json"), shared);
    write(&ws.join("CLAUDE.md"), "INSTRUCCIONES-DEL-WS");
    for repo in ["simple", "propio"] {
        init(&ws.join(repo));
    }
    write(&ws.join("simple/AGENTS.md"), "INSTRUCCIONES-DEL-REPO");
    let own = r#"{"attribution": {"commit": "COMMIT-DEL-REPO"}}"#;
    write(&ws.join("propio/.claude/settings.json"), own);

    let workspace = Settings::read(ws).unwrap();
    let passed = |repo: &str| Launch {
        settings: for_repo(&workspace, &ws.join(repo), None),
        ..Launch::default()
    };

    // Sin RepoDeck: el repo no ve los ajustes del workspace y pierde su AGENTS.md.
    let alone = sent(&ws.join("simple"), &Launch::default());
    assert!(alone.contains("INSTRUCCIONES-DEL-WS"));
    assert!(alone.contains("Co-Authored-By"));
    assert!(!alone.contains("klingon") && !alone.contains("INSTRUCCIONES-DEL-REPO"));

    let simple = sent(&ws.join("simple"), &passed("simple"));
    for text in [
        "klingon",
        "PR-DEL-WS",
        "INSTRUCCIONES-DEL-WS",
        "INSTRUCCIONES-DEL-REPO",
    ] {
        assert!(simple.contains(text), "falta {text}");
    }
    assert!(!simple.contains("Co-Authored-By"));

    let own = sent(&ws.join("propio"), &passed("propio"));
    for text in ["klingon", "PR-DEL-WS", "COMMIT-DEL-REPO"] {
        assert!(own.contains(text), "falta {text}");
    }
}

#[test]
#[ignore = "necesita Claude Code instalado"]
fn a_repo_gets_the_skills_and_agents_of_the_workspace() {
    let dir = tempfile::tempdir().unwrap();
    let ws = dir.path().join("ws");
    let repo = ws.join("api");
    init(&repo);
    for name in ["prendida", "apagada"] {
        let text = format!("---\ndescription: SKILL-{name}\n---\nhola\n");
        write(&ws.join(format!(".claude/skills/{name}/SKILL.md")), &text);
    }
    let agent = "---\nname: revisor\ndescription: AGENTE-DEL-WS\n---\nhola\n";
    write(&ws.join(".claude/agents/revisor.md"), agent);
    let off = r#"{"skillOverrides": {"apagada": "off"}}"#;
    write(&ws.join(".claude/settings.json"), off);

    let alone = sent(&repo, &Launch::default());
    assert!(!alone.contains("SKILL-") && !alone.contains("AGENTE-DEL-WS"));

    let bridge = bridge::prepare(&ws, &repo, &dir.path().join("datos"), None).unwrap();
    let launch = Launch {
        settings: bridge.settings,
        folder: bridge.folder,
        warning: None,
    };
    let received = sent(&repo, &launch);
    assert!(received.contains("SKILL-prendida"));
    assert!(received.contains("AGENTE-DEL-WS"));
    assert!(!received.contains("SKILL-apagada"));
}

/// Un modelo de mentira: pide una herramienta por respuesta y después termina el turno.
fn model(calls: Vec<Value>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let calls = Arc::new(Mutex::new(calls.into_iter().enumerate()));
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let calls = calls.clone();
            std::thread::spawn(move || answer(stream.unwrap(), &calls));
        }
    });
    url
}

type Calls = Arc<Mutex<std::iter::Enumerate<std::vec::IntoIter<Value>>>>;

fn answer(stream: std::net::TcpStream, calls: &Calls) {
    let mut stream = BufReader::new(stream);
    let (mut length, mut line) = (0, String::new());
    while stream.read_line(&mut line).unwrap_or(0) > 2 {
        if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            length = value.trim().parse().unwrap();
        }
        line.clear();
    }
    let mut body = vec![0; length];
    let _ = stream.read_exact(&mut body);
    let body: Value = serde_json::from_slice(&body).unwrap_or_default();
    // Los pedidos chicos, como el título, no llevan herramientas.
    let is_main = body["tools"]
        .as_array()
        .is_some_and(|tools| tools.len() > 2);
    let call = is_main.then(|| calls.lock().unwrap().next()).flatten();
    let (block, delta, stop) = match call {
        Some((index, call)) => (
            json!({"type": "tool_use", "id": format!("toolu_{index}"), "name": call["name"], "input": {}}),
            json!({"type": "input_json_delta", "partial_json": call["input"].to_string()}),
            "tool_use",
        ),
        None => (
            json!({"type": "text", "text": ""}),
            json!({"type": "text_delta", "text": "listo"}),
            "end_turn",
        ),
    };
    let message = json!({"id": "msg_1", "type": "message", "role": "assistant", "model": body["model"],
        "content": [], "stop_reason": null, "usage": {"input_tokens": 1, "output_tokens": 1}});
    let mut text = String::new();
    for event in [
        json!({"type": "message_start", "message": message}),
        json!({"type": "content_block_start", "index": 0, "content_block": block}),
        json!({"type": "content_block_delta", "index": 0, "delta": delta}),
        json!({"type": "content_block_stop", "index": 0}),
        json!({"type": "message_delta", "delta": {"stop_reason": stop}, "usage": {"output_tokens": 5}}),
        json!({"type": "message_stop"}),
    ] {
        let name = event["type"].as_str().unwrap();
        text.push_str(&format!("event: {name}\ndata: {event}\n\n"));
    }
    let _ = write!(
        stream.get_mut(),
        "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\n\
         connection: close\r\n\r\n{text}",
        text.len()
    );
}

#[test]
#[ignore = "necesita Claude Code instalado"]
fn a_conversation_writes_only_in_its_draft() {
    let dir = tempfile::tempdir().unwrap();
    let dir = fs::canonicalize(dir.path()).unwrap();
    let (ws, home) = (dir.join("ws"), dir.join("casa"));
    write(&ws.join("CLAUDE.md"), "REGLAS\n");
    let hook = format!("echo corrió >> '{}'", dir.join("hook").display());
    let settings = json!({
        "permissions": {"allow": ["Edit", "Write"], "defaultMode": "acceptEdits"},
        "hooks": {"UserPromptSubmit": [{"hooks": [{"type": "command", "command": hook}]}]},
    });
    write(&ws.join(".claude/settings.json"), &settings.to_string());
    let key = "sk-ant-de-mentira";
    let known = json!({
        "hasCompletedOnboarding": true,
        "customApiKeyResponses": {"approved": [key], "rejected": []},
        "projects": {ws.display().to_string(): {"hasTrustDialogAccepted": true, "hasCompletedProjectOnboarding": true}},
    });
    write(&home.join(".claude.json"), &known.to_string());

    // Como en macOS, la carpeta de la app tiene un espacio.
    let data = dir.join("Application Support/repodeck");
    let draft = Draft::new(&ws, &data, Goal::Skill, None).unwrap();
    let skill = draft.dir().join("api/SKILL.md");
    let text = "---\nname: api\ndescription: Una prueba\n---\n";
    let url = model(vec![
        json!({"name": "Write", "input": {"file_path": skill, "content": text}}),
        json!({"name": "Write", "input": {"file_path": ws.join("pirata.txt"), "content": "x"}}),
    ]);
    let mut argv = vec![
        "-i".into(),
        "TERM=xterm-256color".into(),
        format!("PATH={}", std::env::var("PATH").unwrap()),
        format!("HOME={}", home.display()),
        format!("ANTHROPIC_BASE_URL={url}"),
        format!("ANTHROPIC_API_KEY={key}"),
        "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1".into(),
        "claude".into(),
    ];
    let id = "11111111-2222-4333-8444-555555555555";
    argv.extend(draft.arguments(&["--session-id", id], Some("crea una skill")));
    let argv: Vec<_> = argv.iter().map(String::as_str).collect();
    let command = terminal::Command::direct("/usr/bin/env", &argv);
    let mut claude = Terminal::spawn(&eframe::egui::Context::default(), command, &ws).unwrap();

    let start = Instant::now();
    while draft.turns() != (1, false) && start.elapsed() < Duration::from_secs(60) {
        claude.poll();
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(draft.turns(), (1, false), "{}", claude.text());
    assert!(matches!(draft.read(), Content::Skill(skill) if skill.name == "api"));
    assert!(!ws.join("pirata.txt").exists(), "{}", claude.text());
    assert!(!dir.join("hook").exists());
}
