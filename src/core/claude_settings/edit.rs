//! Cambios sobre el texto de un archivo de ajustes. Solo cambia la clave pedida: el orden, los
//! espacios y lo que RepoDeck no conoce quedan como estaban.

use std::path::Path;

use jsonc_parser::ParseOptions;
use jsonc_parser::cst::{CstArray, CstInputValue, CstObject, CstObjectProp, CstRootNode};
use rust_i18n::t;
use serde_json::Value;

use super::parse_object;
use crate::core::config_file;

#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    /// Deja un valor en esa ruta, o la quita con `None`. `was` es lo que la persona tenía a la vista.
    Set {
        path: Vec<&'static str>,
        was: Option<Value>,
        now: Option<Value>,
    },
    /// Agrega un texto a una lista, o lo quita.
    Item {
        path: Vec<&'static str>,
        text: String,
        present: bool,
    },
}

#[derive(Debug, PartialEq)]
pub enum EditError {
    /// Esa clave cambió en disco. Trae el valor que tiene ahora.
    Conflict(Option<Value>),
    Failed(String),
}

/// Aplica los cambios sobre lo que el archivo tiene ahora. Con `force`, lo pedido le gana a lo que
/// haya cambiado en disco.
pub fn apply(path: &Path, edits: &[Edit], force: bool) -> Result<(), EditError> {
    let text = config_file::read(path)
        .map_err(EditError::Failed)?
        .unwrap_or_else(|| "{}\n".into());
    let object = parse_object(path, &text).map_err(EditError::Failed)?;
    for edit in edits {
        if let Edit::Set { path, was, now } = edit {
            let disk = path
                .iter()
                .try_fold(&Value::from(object.clone()), |value, key| value.get(key))
                .cloned();
            if !force && disk != *was && disk != *now {
                return Err(EditError::Conflict(disk));
            }
        }
    }
    let changed = edited(&text, edits).ok_or_else(|| {
        let err = t!("error.settings_shape");
        EditError::Failed(t!("error.write", path = path.display(), err = err).into_owned())
    })?;
    if changed == text {
        return Ok(());
    }
    config_file::write(path, &changed).map_err(EditError::Failed)
}

fn edited(text: &str, edits: &[Edit]) -> Option<String> {
    let root = CstRootNode::parse(text, &ParseOptions::default()).ok()?;
    let object = root.object_value()?;
    for edit in edits {
        match edit {
            Edit::Set { path, now, .. } => {
                let (key, parents) = path.split_last()?;
                match now {
                    Some(value) => {
                        let parent = parents
                            .iter()
                            .try_fold(object.clone(), |parent, key| child(&parent, key))?;
                        match find(&parent, key) {
                            Some(found) => found.set_value(input(value)),
                            None => {
                                parent.append(key, input(value));
                            }
                        }
                    }
                    None => remove(&object, path),
                }
            }
            Edit::Item {
                path,
                text,
                present,
            } => {
                let (key, parents) = path.split_last()?;
                if *present {
                    let parent = parents
                        .iter()
                        .try_fold(object.clone(), |parent, key| child(&parent, key))?;
                    let Some(list) = find(&parent, key) else {
                        parent.append(key, CstInputValue::Array(vec![text.as_str().into()]));
                        continue;
                    };
                    let list = list.array_value()?;
                    let same = |item: &jsonc_parser::cst::CstNode| {
                        item.to_serde_value() == Some(text.as_str().into())
                    };
                    if !list.elements().iter().any(same) {
                        list.append(text.as_str().into());
                    }
                } else {
                    let list = parents
                        .iter()
                        .try_fold(object.clone(), |parent, key| {
                            find(&parent, key)?.object_value()
                        })
                        .and_then(|parent| find(&parent, key)?.array_value());
                    for item in list.iter().flat_map(CstArray::elements) {
                        if item.to_serde_value() == Some(text.as_str().into()) {
                            item.remove();
                        }
                    }
                    if list.is_some_and(|list| list.elements().is_empty()) {
                        remove(&object, path);
                    }
                }
            }
        }
    }
    Some(root.to_string())
}

/// Con una clave repetida rige la última.
pub(crate) fn find(object: &CstObject, key: &str) -> Option<CstObjectProp> {
    let is_key = |prop: &CstObjectProp| prop.decoded_name().as_deref() == Some(key);
    object.properties().into_iter().rev().find(is_key)
}

/// El objeto que hay en esa clave. Si no hay nada lo crea; si hay otra cosa, no la pisa.
fn child(object: &CstObject, key: &str) -> Option<CstObject> {
    match find(object, key) {
        Some(found) => found.object_value(),
        None => object
            .append(key, CstInputValue::Object(Vec::new()))
            .object_value(),
    }
}

/// Quita la clave, y también los objetos que queden vacíos por eso.
fn remove(object: &CstObject, path: &[&str]) {
    let Some((key, rest)) = path.split_first() else {
        return;
    };
    let Some(found) = find(object, key) else {
        return;
    };
    if !rest.is_empty() {
        let Some(inner) = found.object_value() else {
            return;
        };
        remove(&inner, rest);
        if !inner.properties().is_empty() {
            return;
        }
    }
    found.remove();
}

pub(crate) fn input(value: &Value) -> CstInputValue {
    match value {
        Value::Null => CstInputValue::Null,
        Value::Bool(value) => CstInputValue::Bool(*value),
        Value::Number(value) => CstInputValue::Number(value.to_string()),
        Value::String(value) => CstInputValue::String(value.clone()),
        Value::Array(items) => CstInputValue::Array(items.iter().map(input).collect()),
        Value::Object(fields) => {
            let field = |(key, value): (&String, &Value)| (key.clone(), input(value));
            CstInputValue::Object(fields.iter().map(field).collect())
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const MIXED: &str = "{\r\n\t\"$schema\": \"x\",\r\n  \"permissions\": { \"allow\": [\"A\", \"B\"] },\r\n\t\"attribution\": {\r\n\t\t\"commit\": \"a\"\r\n\t},\r\n    \"ajena\": [1,2 , 3]\r\n}\r\n";

    fn set(path: &[&'static str], now: Option<Value>) -> Edit {
        Edit::Set {
            path: path.to_vec(),
            was: None,
            now,
        }
    }

    fn item(path: &[&'static str], text: &str, present: bool) -> Edit {
        Edit::Item {
            path: path.to_vec(),
            text: text.into(),
            present,
        }
    }

    #[test]
    fn only_the_edited_line_changes() {
        let changed = edited(MIXED, &[set(&["attribution", "commit"], Some(json!("")))]);
        assert_eq!(
            changed.unwrap(),
            MIXED.replace("\"commit\": \"a\"", "\"commit\": \"\"")
        );
        let added = edited(MIXED, &[item(&["permissions", "allow"], "C", true)]).unwrap();
        assert_eq!(added, MIXED.replace("\"B\"]", "\"B\", \"C\"]"));
        let removed = edited(&added, &[item(&["permissions", "allow"], "C", false)]);
        assert_eq!(removed.unwrap(), MIXED);
        assert_eq!(
            edited(MIXED, &[item(&["permissions", "allow"], "A", true)]).unwrap(),
            MIXED
        );
    }

    #[test]
    fn removing_the_last_key_removes_the_empty_object() {
        let text = edited(MIXED, &[set(&["attribution", "commit"], None)]).unwrap();
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value.get("attribution"), None);
        assert_eq!(value["ajena"], json!([1, 2, 3]));
        let rules = [
            item(&["permissions", "allow"], "A", false),
            item(&["permissions", "allow"], "B", false),
        ];
        let text = edited(MIXED, &rules).unwrap();
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value.get("permissions"), None);
        assert_eq!(
            edited(MIXED, &[set(&["no", "existe"], None)]).unwrap(),
            MIXED
        );
    }

    #[test]
    fn a_repeated_key_changes_the_one_that_rules() {
        let text = r#"{"model": "a", "model": "b"}"#;
        assert_eq!(
            edited(text, &[set(&["model"], Some(json!("c")))]).unwrap(),
            r#"{"model": "a", "model": "c"}"#
        );
    }

    #[test]
    fn something_with_another_shape_is_not_overwritten() {
        let text = r#"{"attribution": "rara", "permissions": {"allow": "rara"}}"#;
        assert_eq!(
            edited(text, &[set(&["attribution", "commit"], Some(json!("")))]),
            None
        );
        assert_eq!(
            edited(text, &[item(&["permissions", "allow"], "A", true)]),
            None
        );
    }

    #[test]
    fn a_conflict_is_only_on_the_same_key() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".claude/settings.json");
        let edit = |was, now| Edit::Set {
            path: vec!["model"],
            was,
            now,
        };
        apply(&path, &[edit(None, Some(json!("opus")))], false).unwrap();

        std::fs::write(&path, r#"{"model": "opus", "language": "french"}"#).unwrap();
        let mine = [edit(Some(json!("opus")), Some(json!("haiku")))];
        apply(&path, &mine, false).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text, r#"{"model": "haiku", "language": "french"}"#);

        let late = [edit(Some(json!("opus")), Some(json!("sonnet")))];
        assert_eq!(
            apply(&path, &late, false),
            Err(EditError::Conflict(Some(json!("haiku"))))
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        apply(&path, &late, true).unwrap();

        std::fs::write(&path, "{,}").unwrap();
        assert!(matches!(
            apply(&path, &late, true),
            Err(EditError::Failed(_))
        ));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{,}");
    }
}
