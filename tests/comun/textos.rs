//! Los textos de `locales/`, para compararlos entre idiomas.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde_json::Value;

/// Cada texto por su clave completa, como `home.open`.
pub type Texts = BTreeMap<String, String>;

pub fn flatten(json: &Value) -> Texts {
    fn walk(prefix: &str, value: &Value, texts: &mut Texts) {
        match value {
            Value::Object(fields) => {
                for (name, value) in fields {
                    let key = match prefix {
                        "" => name.clone(),
                        _ => format!("{prefix}.{name}"),
                    };
                    walk(&key, value, texts);
                }
            }
            Value::String(text) => {
                texts.insert(prefix.to_owned(), text.clone());
            }
            _ => panic!("{prefix} no es un texto"),
        }
    }
    let mut texts = Texts::new();
    walk("", json, &mut texts);
    texts
}

/// Los textos de cada archivo de `locales/`, por código de idioma.
pub fn all() -> BTreeMap<String, Texts> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("locales");
    fs::read_dir(dir)
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            let code = path.file_stem().unwrap().to_str().unwrap().to_owned();
            let json = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
            (code, flatten(&json))
        })
        .collect()
}
