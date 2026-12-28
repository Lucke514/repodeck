//! Lo común de los archivos de `.repodeck/` con que un equipo comparte sus ajustes: admiten
//! comentarios, dicen la línea de un error y guardarlos solo cambia lo que cambió.

use jsonc_parser::ast::{ObjectProp, Value as Node};
use jsonc_parser::common::Ranged;
use jsonc_parser::cst::{CstArray, CstObject, CstRootNode};
use jsonc_parser::{CollectOptions, ParseOptions, parse_to_ast};
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::core::claude_settings::{find, input};

/// El archivo está mal escrito: no es JSON, o tiene una clave o un valor que no se entiende.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mistake {
    /// Contando desde 1.
    pub line: usize,
}

/// Comentarios y comas al final de una lista; lo demás, como en JSON.
pub(crate) fn options() -> ParseOptions {
    ParseOptions {
        allow_comments: true,
        allow_trailing_commas: true,
        allow_loose_object_property_names: false,
        allow_missing_commas: false,
        allow_single_quoted_strings: false,
        allow_hexadecimal_numbers: false,
        allow_unary_plus_numbers: false,
        allow_bare_decimal_point_numbers: false,
        allow_non_finite_numbers: false,
        allow_extended_string_escapes: false,
    }
}

/// El valor que contiene el archivo, y con qué señalar sus errores.
pub(crate) fn parse(text: &str) -> Result<(Reader<'_>, Node<'_>), Mistake> {
    let parsed =
        parse_to_ast(text, &CollectOptions::default(), &options()).map_err(|err| Mistake {
            line: err.line_display(),
        })?;
    let root = parsed.value.ok_or(Mistake { line: 1 })?;
    Ok((Reader { text }, root))
}

/// El texto de un archivo y lo que dice. Uno que no sea UTF-8 está mal escrito, como cualquier otro.
pub(crate) fn decode<T>(
    bytes: Vec<u8>,
    parse: fn(&str) -> Result<T, Mistake>,
) -> (String, Result<T, Mistake>) {
    match String::from_utf8(bytes) {
        Ok(text) => {
            let read = parse(&text);
            (text, read)
        }
        Err(err) => {
            let valid = err.utf8_error().valid_up_to();
            let bytes = err.into_bytes();
            let line = bytes[..valid].iter().filter(|&&byte| byte == b'\n').count() + 1;
            let text = String::from_utf8_lossy(&bytes).into_owned();
            (text, Err(Mistake { line }))
        }
    }
}

pub(crate) struct Reader<'a> {
    text: &'a str,
}

impl Reader<'_> {
    pub(crate) fn mistake(&self, at: &impl Ranged) -> Mistake {
        let before = &self.text[..at.start()];
        Mistake {
            line: before.matches('\n').count() + 1,
        }
    }

    pub(crate) fn fields<'n, 'v>(
        &self,
        node: &'n Node<'v>,
    ) -> Result<&'n [ObjectProp<'v>], Mistake> {
        match node {
            Node::Object(object) => Ok(&object.properties),
            other => Err(self.mistake(other)),
        }
    }
}

/// El texto del archivo para que diga `new`. `text` es el que hay, si existe: se conserva todo lo
/// que no cambia de significado. `list` cambia una lista que difiere.
pub(crate) fn edited<T>(
    text: Option<&str>,
    parse: fn(&str) -> Result<T, Mistake>,
    new: &T,
    list: fn(&CstArray, &[Value]),
) -> Result<String, Mistake>
where
    T: Default + PartialEq + Serialize,
{
    let old = text.map(parse).transpose()?.unwrap_or_default();
    if old == *new
        && let Some(text) = text
    {
        return Ok(text.to_owned());
    }
    let broken = || Mistake { line: 1 };
    let root = CstRootNode::parse(text.unwrap_or("{}\n"), &options()).map_err(|_| broken())?;
    let object = root.object_value().ok_or_else(broken)?;
    sync(&object, &map(&old), &map(new), list);
    Ok(root.to_string())
}

pub(crate) fn map(value: &impl Serialize) -> Map<String, Value> {
    match json!(value) {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

/// Cambia en el archivo solo las claves que difieren entre `old` y `new`.
pub(crate) fn sync(
    object: &CstObject,
    old: &Map<String, Value>,
    new: &Map<String, Value>,
    list: fn(&CstArray, &[Value]),
) {
    let added = new.keys().filter(|key| !old.contains_key(*key));
    for key in old.keys().chain(added) {
        let (was, now) = (old.get(key), new.get(key));
        if was == now {
            continue;
        }
        let Some(now) = now else {
            // Si está repetida, quitar solo la que rige haría regir la anterior.
            while let Some(found) = find(object, key) {
                found.remove();
            }
            continue;
        };
        let Some(found) = find(object, key) else {
            object.append(key, input(now));
            continue;
        };
        match (was, now, found.object_value(), found.array_value()) {
            (Some(Value::Object(was)), Value::Object(now), Some(inner), _) => {
                sync(&inner, was, now, list);
            }
            (_, Value::Array(now), _, Some(found)) => list(&found, now),
            _ => found.set_value(input(now)),
        }
    }
}
