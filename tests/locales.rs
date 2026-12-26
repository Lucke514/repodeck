//! Cada idioma tiene los mismos textos, y la app no usa ninguno que falte.

#[path = "comun/textos.rs"]
mod textos;

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde_json::json;
use textos::{Texts, flatten};

/// El idioma en que nacen los textos y con el que se comparan los demás.
const REFERENCE: &str = "es";

fn variables(text: &str) -> BTreeSet<&str> {
    text.split("%{")
        .skip(1)
        .filter_map(|part| part.split_once('}').map(|(name, _)| name))
        .collect()
}

/// En qué no calza un idioma con el de referencia.
fn mismatches(code: &str, texts: &Texts, reference: &Texts) -> Vec<String> {
    let mut found = Vec::new();
    for (key, expected) in reference {
        match texts.get(key) {
            None => found.push(format!("{code}: falta {key}")),
            Some(text) if text.trim().is_empty() => {
                found.push(format!("{code}: {key} está vacío"));
            }
            Some(text) if variables(text) != variables(expected) => {
                found.push(format!("{code}: {key} no tiene las mismas variables"));
            }
            Some(_) => {}
        }
    }
    let extra = texts.keys().filter(|key| !reference.contains_key(*key));
    found.extend(extra.map(|key| format!("{code}: sobra {key}")));
    found
}

/// Las claves que pide el código. `count` pide las dos formas.
fn used(source: &str) -> BTreeSet<String> {
    let after = |call: &'static str| {
        source.match_indices(call).filter_map(move |(at, _)| {
            // «format!(» también termina en «t!(».
            if source[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_') {
                return None;
            }
            let argument = source[at + call.len()..].trim_start();
            let (key, _) = argument.strip_prefix('"')?.split_once('"')?;
            Some(key.to_owned())
        })
    };
    let forms =
        after("i18n::count(").flat_map(|key| ["one", "other"].map(|f| format!("{key}.{f}")));
    after("t!(").chain(forms).collect()
}

fn missing(source: &str, texts: &Texts) -> Vec<String> {
    used(source)
        .into_iter()
        .filter(|key| !texts.contains_key(key))
        .collect()
}

fn sources(dir: &Path) -> String {
    fs::read_dir(dir)
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            if path.is_dir() {
                sources(&path)
            } else {
                fs::read_to_string(path).unwrap()
            }
        })
        .collect()
}

#[test]
fn every_language_matches_the_reference() {
    let all = textos::all();
    let reference = &all[REFERENCE];
    let found: Vec<_> = all
        .iter()
        .flat_map(|(code, texts)| mismatches(code, texts, reference))
        .collect();
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn every_text_the_app_uses_exists() {
    let source = sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"));
    assert!(used(&source).len() > 50, "no encontró los textos en src/");
    let missing = missing(&source, &textos::all()[REFERENCE]);
    assert!(
        missing.is_empty(),
        "no están en {REFERENCE}.json: {missing:#?}"
    );
}

#[test]
fn the_picker_offers_exactly_the_files_in_locales() {
    let files: BTreeSet<_> = textos::all().into_keys().collect();
    let offered: BTreeSet<_> = repodeck::core::i18n::available().into_iter().collect();
    assert_eq!(offered, files);
    for (code, texts) in textos::all() {
        assert_eq!(repodeck::core::i18n::name(&code), texts["language.name"]);
    }
}

#[test]
fn each_kind_of_mismatch_is_reported_with_its_language_and_text() {
    let reference = flatten(&json!({"a": {"b": "Hola %{name}", "c": "C", "d": "D"}}));
    let other = flatten(&json!({"a": {"b": "Hi %{nmae}", "c": " ", "e": "E"}}));
    assert_eq!(
        mismatches("en", &other, &reference),
        [
            "en: a.b no tiene las mismas variables",
            "en: a.c está vacío",
            "en: falta a.d",
            "en: sobra a.e",
        ]
    );
    assert!(mismatches("es", &reference, &reference).is_empty());

    let source = r#"t!("a.b", name = x); t!(
        "a.nada"); i18n::count("a.n", 2);"#;
    assert_eq!(
        missing(source, &reference),
        ["a.n.one", "a.n.other", "a.nada"]
    );
}
