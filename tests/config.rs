//! Lo que recibe Claude Code al abrirlo desde la app, con un `claude` de mentira.

mod comun;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use repodeck::app::{App, Environment};
use tempfile::TempDir;

use comun::{Saved, origin, start_agent, wait};

/// Anota sus argumentos, uno por línea, en un archivo con el nombre de la carpeta donde lo abren.
const FAKE_CLAUDE: &str = "#!/bin/sh
out=\"$HOME/$(basename \"$PWD\")\"
printf '%s\\n' \"$@\" > \"$out.tmp\" && mv \"$out.tmp\" \"$out\"
";

/// Una carpeta personal propia, donde el shell encuentra el `claude` de mentira.
fn home() -> &'static Path {
    static HOME: OnceLock<TempDir> = OnceLock::new();
    HOME.get_or_init(|| {
        let home = tempfile::tempdir().unwrap();
        let claude = home.path().join("bin/claude");
        fs::create_dir(home.path().join("bin")).unwrap();
        fs::write(&claude, FAKE_CLAUDE).unwrap();
        fs::set_permissions(&claude, fs::Permissions::from_mode(0o755)).unwrap();
        let profile = "PATH=\"$HOME/bin:$PATH\"\n";
        fs::write(home.path().join(".bash_profile"), profile).unwrap();
        // SAFETY: cada prueba pasa por aquí antes de leer el entorno o abrir otro hilo.
        unsafe {
            std::env::set_var("HOME", home.path());
            std::env::set_var("SHELL", "/bin/bash");
            std::env::remove_var("CLAUDE_CONFIG_DIR");
        }
        home
    })
    .path()
}

/// Un workspace con estos repos, cada uno con los archivos que se indiquen.
fn workspace(name: &str, settings: &str, repos: &[(&str, &[(&str, &str)])]) -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join(name);
    fs::create_dir_all(root.join(".claude")).unwrap();
    let manifest: String = repos
        .iter()
        .map(|(repo, _)| format!("{repo} u\n"))
        .collect();
    fs::write(root.join("workspace.repos"), manifest).unwrap();
    fs::write(root.join(".claude/settings.json"), settings).unwrap();
    for (repo, files) in repos {
        origin(&root.join(repo));
        for (file, text) in *files {
            let path = root.join(repo).join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
    }
    (dir, root)
}

/// La app con el shell de verdad: es el que encuentra el `claude` de mentira.
fn open(root: PathBuf) -> Harness<'static, App> {
    let saved = Saved::with_language("es");
    comun::app_with(&saved, Some(root), [1200.0, 760.0], Environment::default())
}

/// Con qué argumentos abrieron Claude en esa carpeta.
fn arguments(folder: &str) -> Vec<String> {
    let path = home().join(folder);
    assert!(wait(|| path.exists()), "nadie abrió Claude en {folder}");
    let text = fs::read_to_string(path).unwrap();
    text.lines()
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Los ajustes con que lo abrieron, sin los que RepoDeck usa para saber en qué está.
fn settings(folder: &str) -> serde_json::Value {
    let arguments = arguments(folder);
    let at = arguments
        .iter()
        .position(|argument| argument == "--settings");
    let mut settings: serde_json::Value =
        serde_json::from_str(&arguments[at.unwrap() + 1]).unwrap();
    for own in ["theme", "hooks", "statusLine"] {
        assert!(settings.as_object_mut().unwrap().remove(own).is_some());
    }
    settings
}

#[test]
fn a_repo_session_gets_what_the_repo_does_not_define() {
    home();
    let shared = r#"{"model": "opus", "attribution": {"commit": "", "pr": ""}}"#;
    let own = r#"{"attribution": {"commit": "propia"}}"#;
    let (_dir, root) = workspace(
        "hereda",
        shared,
        &[
            ("hereda-nada-propio", &[]),
            ("hereda-commit-propio", &[(".claude/settings.json", own)]),
            ("hereda-archivo-roto", &[(".claude/settings.json", "{,}")]),
        ],
    );
    let mut harness = open(root);
    start_agent(&mut harness, "", None);
    for repo in [
        "hereda-nada-propio",
        "hereda-commit-propio",
        "hereda-archivo-roto",
    ] {
        start_agent(&mut harness, "", Some(repo));
    }
    assert_eq!(settings("hereda"), serde_json::json!({}));
    assert_eq!(
        settings("hereda-nada-propio"),
        serde_json::json!({"model": "opus", "attribution": {"commit": "", "pr": ""}})
    );
    assert_eq!(
        settings("hereda-commit-propio"),
        serde_json::json!({"model": "opus", "attribution": {"pr": ""}})
    );
    assert_eq!(settings("hereda-archivo-roto"), serde_json::json!({}));
}

#[test]
fn a_repo_with_only_agents_md_keeps_it() {
    home();
    let (_dir, root) = workspace(
        "agentes",
        "{}",
        &[
            ("agentes-solo", &[("AGENTS.md", "hola")]),
            (
                "agentes-ambos",
                &[("AGENTS.md", "hola"), ("CLAUDE.md", "hola")],
            ),
        ],
    );
    let mut harness = open(root);
    start_agent(&mut harness, "", Some("agentes-solo"));
    start_agent(&mut harness, "", Some("agentes-ambos"));
    let passed = settings("agentes-solo").to_string();
    assert!(passed.contains("claude-md-and-agents-md"), "{passed}");
    assert_eq!(settings("agentes-ambos"), serde_json::json!({}));
}

#[test]
fn a_broken_workspace_file_is_reported_and_claude_still_opens() {
    home();
    let (_dir, root) = workspace("roto", "{\n  \"model\": \"opus\",\n}", &[("roto-api", &[])]);
    let mut harness = open(root);
    start_agent(&mut harness, "", Some("roto-api"));
    assert_eq!(settings("roto-api"), serde_json::json!({}));
    harness.step();
    assert!(harness.query_by_label_contains("settings.json").is_some());
}
