//! La versión sale de un solo lugar, y el repo sabe cuándo le toca publicarse.

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use tempfile::TempDir;

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Copia un script a una carpeta vacía, para que lea los archivos que la prueba ponga ahí.
fn copy_script(name: &str) -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("scripts").join(name);
    fs::create_dir(dir.path().join("scripts")).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    fs::copy(root.join("scripts").join(name), &script).unwrap();
    (dir, script)
}

/// Corre `scripts/version.sh` en una copia con esas versiones y esas etiquetas publicadas.
fn check(manifest: &str, locked: &str, tags: &str) -> Output {
    let (dir, script) = copy_script("version.sh");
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

/// Corre `scripts/notes.sh` en una copia con ese CHANGELOG.md.
fn notes(changelog: &str, version: &str) -> Output {
    let (dir, script) = copy_script("notes.sh");
    fs::write(dir.path().join("CHANGELOG.md"), changelog).unwrap();
    Command::new("sh")
        .arg(script)
        .arg(version)
        .output()
        .unwrap()
}

const CHANGELOG: &str = "# Cambios

## Sin publicar

## 0.1.01

Otra.

## 0x1x0

Tampoco.

## 0.1.0


### Nuevo

- Una cosa.


## 0.0.1

- Lo primero.
";

#[test]
fn the_notes_of_a_version_are_its_section_of_the_changelog() {
    for (version, expected) in [
        ("0.1.0", "### Nuevo\n\n- Una cosa.\n"),
        ("0.0.1", "- Lo primero.\n"),
    ] {
        let output = notes(CHANGELOG, version);
        assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
        assert!(output.status.success());
    }
}

#[test]
fn a_version_without_notes_says_so() {
    for version in ["Sin publicar", "0.2.0", "0.1", "0.1.."] {
        let output = notes(CHANGELOG, version);
        assert!(!output.status.success(), "{version} pasó");
        assert!(output.stdout.is_empty());
        let text = String::from_utf8(output.stderr).unwrap();
        let problem = format!("no tiene la sección «## {version}»");
        assert!(text.contains(&problem), "{text}");
    }
}

#[test]
fn the_changelog_tells_what_the_current_version_brings() {
    let output = Command::new("sh")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/notes.sh"))
        .arg(VERSION)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{text}");
}

const FAKE_GH: &str = r#"#!/bin/sh
case "$2" in
*/pulls) echo "$HEAD" ;;
*/git/commits/principal) echo archivos ;;
*/git/commits/*) echo "$FILES" ;;
*/actions/runs*) [ "$RUNS" != error ] && echo "$RUNS" ;;
esac
"#;

/// Lo que dice `scripts/tested.sh` de un commit de main, con un GitHub de mentira.
fn is_tested(head: &str, files: &str, runs: &str) -> bool {
    let dir = tempfile::tempdir().unwrap();
    let gh = dir.path().join("gh");
    fs::write(&gh, FAKE_GH).unwrap();
    fs::set_permissions(&gh, fs::Permissions::from_mode(0o755)).unwrap();
    let path = std::env::var("PATH").unwrap();
    let output = Command::new("sh")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/tested.sh"))
        .arg("principal")
        .env("PATH", format!("{}:{path}", dir.path().display()))
        .env("GITHUB_REPOSITORY", "acme/repodeck")
        .envs([("HEAD", head), ("FILES", files), ("RUNS", runs)])
        .output()
        .unwrap();
    assert!(output.status.success());
    match &output.stdout[..] {
        b"tested=true\n" => true,
        b"tested=false\n" => false,
        other => panic!("{}", String::from_utf8_lossy(other)),
    }
}

#[test]
fn only_what_the_pull_request_tested_skips_the_tests() {
    assert!(is_tested("rama", "archivos", "1"));
    // Subido directo, main avanzó, la revisión no pasó y GitHub no respondió.
    assert!(!is_tested("", "archivos", "1"));
    assert!(!is_tested("rama", "otros", "1"));
    assert!(!is_tested("rama", "archivos", "0"));
    assert!(!is_tested("rama", "archivos", "error"));
}
