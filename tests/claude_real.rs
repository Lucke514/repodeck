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

use repodeck::bridge;
use repodeck::claude_settings::{Settings, for_repo};
use repodeck::launch::Launch;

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
