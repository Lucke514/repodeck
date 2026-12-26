//! La versión sale de un solo lugar, y el repo sabe cuándo le toca publicarse.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Corre `scripts/version.sh` en una copia con esas versiones y esas etiquetas publicadas.
fn check(manifest: &str, locked: &str, tags: &str) -> Output {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("scripts/version.sh");
    fs::create_dir(dir.path().join("scripts")).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    fs::copy(root.join("scripts/version.sh"), &script).unwrap();
    let toml = format!(
        "[package]\nname = \"repodeck\"\nversion = \"{manifest}\"\n\n[dependencies]\nx = \"9.9.9\"\n"
    );
    fs::write(dir.path().join("Cargo.toml"), toml).unwrap();
    let lock = format!(
        "version = 4\n\n[[package]]\nname = \"otro\"\nversion = \"5.0.0\"\n\n[[package]]\nname = \"repodeck\"\nversion = \"{locked}\"\n"
    );
    fs::write(dir.path().join("Cargo.lock"), lock).unwrap();
    let mut child = Command::new("sh")
        .arg(script)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // Si el script termina antes de leer, la entrada ya está cerrada.
    let _ = child.stdin.take().unwrap().write_all(tags.as_bytes());
    child.wait_with_output().unwrap()
}

fn accepts(manifest: &str, tags: &str, publish: bool, message: &str) {
    let output = check(manifest, manifest, tags);
    let text = String::from_utf8(output.stdout).unwrap();
    let expected = format!("version={manifest}\npublish={publish}\nmessage={message}\n");
    assert_eq!(text, expected);
    assert!(output.status.success());
}

fn rejects(manifest: &str, locked: &str, tags: &str, problem: &str) {
    let output = check(manifest, locked, tags);
    assert!(!output.status.success(), "{manifest} pasó");
    assert!(output.stdout.is_empty());
    let text = String::from_utf8(output.stderr).unwrap();
    assert!(text.contains(problem), "{text}");
}

#[test]
fn a_new_version_is_published_and_a_known_one_is_not() {
    let publishes = "RepoDeck 0.10.0: se publica al fusionar";
    accepts("0.10.0", "", true, publishes);
    accepts("0.10.0", "v0.9.0\nv0.2.1\notra\n", true, publishes);
    let known = "RepoDeck 0.2.0: ya está publicada, fusionar no publica nada";
    accepts("0.2.0", "v0.2.0\nv0.1.0\n", false, known);
}

#[test]
fn a_version_that_cannot_be_published_says_why() {
    rejects(
        "0.2.0",
        "0.2.0",
        "v0.10.0\n",
        "menor que la última publicada, 0.10.0",
    );
    for wrong in ["0.2", "0.2.0-beta.1", "v0.2.0", "0.02.0", ""] {
        rejects(wrong, wrong, "", "no son tres números");
    }
    rejects("0.2.0", "0.1.0", "", "Cargo.lock dice 0.1.0");
}

#[test]
fn the_program_says_the_version_of_the_manifest() {
    let output = Command::new(env!("CARGO_BIN_EXE_repodeck"))
        .arg("--version")
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(text, format!("RepoDeck {VERSION}\n"));
}

#[test]
fn the_repo_is_ready_to_publish_its_version() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let lock = fs::read_to_string(root.join("Cargo.lock")).unwrap();
    assert!(lock.contains(&format!("name = \"repodeck\"\nversion = \"{VERSION}\"")));
}
