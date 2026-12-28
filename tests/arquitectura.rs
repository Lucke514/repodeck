//! La regla de dependencias de `docs/arquitectura.md`, comprobada sobre el código.

use std::fs;
use std::path::{Path, PathBuf};

/// Cada capa y lo que no puede usar.
const RULES: [(&str, &[&str]); 5] = [
    (
        "core",
        &[
            "egui",
            "eframe",
            "crate::ui",
            "crate::features",
            "crate::app",
        ],
    ),
    ("services", &["crate::features", "crate::app"]),
    ("ui", &["crate::features", "crate::app", "ClaudeLaunch"]),
    ("features", &["crate::app", "ClaudeLaunch"]),
    ("app", &["ClaudeLaunch"]),
];

/// Los identificadores y los `::` del código, sin los comentarios de línea.
fn words(source: &str) -> String {
    let code = source.lines().map(|line| {
        let comment = line.find("//");
        &line[..comment.unwrap_or(line.len())]
    });
    let code: Vec<_> = code.collect();
    code.join(" ")
        .split(|c: char| !(c.is_alphanumeric() || c == '_' || c == ':'))
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Lo prohibido que aparece en `source`.
fn broken<'a>(source: &str, forbidden: &[&'a str]) -> Vec<&'a str> {
    let words = words(source);
    let uses = |name: &str| {
        words.split(' ').any(|word| {
            if name.contains("::") {
                word == name || word.starts_with(&format!("{name}::"))
            } else {
                word.split("::").any(|part| part == name)
            }
        })
    };
    let mut found: Vec<_> = forbidden.iter().copied().filter(|n| uses(n)).collect();
    // En un grupo, `use crate::{ui, ...}`, la regla no se podría ver.
    if words.split(' ').any(|word| word == "crate::") {
        found.push("crate::{...}: escribe cada ruta por separado");
    }
    found
}

fn sources(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .unwrap()
        .flat_map(|entry| {
            let path = entry.unwrap().path();
            if path.is_dir() {
                sources(&path)
            } else {
                vec![path]
            }
        })
        .collect()
}

#[test]
fn each_layer_only_uses_what_it_may() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = Vec::new();
    for (layer, forbidden) in RULES {
        let files = sources(&src.join(layer));
        assert!(!files.is_empty(), "no hay código en {layer}");
        for file in files {
            let source = fs::read_to_string(&file).unwrap();
            for name in broken(&source, forbidden) {
                found.push(format!("{} usa {name}", file.display()));
            }
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn a_forbidden_use_is_found_and_a_comment_is_not() {
    let core = RULES[0].1;
    let source = "use eframe::egui::Ui;\nfn f() { crate::ui::style::title(); }";
    assert_eq!(broken(source, core), ["egui", "eframe", "crate::ui"]);
    assert!(broken("// sin egui\nlet seguir = crate::uid::x();", core).is_empty());
    assert_eq!(broken("use crate::{app, core};", core).len(), 1);
}

/// Una terminal de un workspace se abre con `Guard::spawn`, que le pone las reglas. Sin ellas solo
/// la de iniciar sesión en GitHub, que no es de ninguno.
#[test]
fn only_the_guard_and_the_sign_in_open_a_terminal_without_the_rules() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let allowed = [
        "services/guard.rs",
        "services/terminal/mod.rs",
        "ui/signin.rs",
    ];
    let found: Vec<_> = sources(&src)
        .into_iter()
        .filter(|file| !allowed.iter().any(|end| file.ends_with(end)))
        .filter(|file| words(&fs::read_to_string(file).unwrap()).contains("Terminal::spawn"))
        .collect();
    assert!(
        found.is_empty(),
        "abren una terminal sin las reglas: {found:?}"
    );
}
