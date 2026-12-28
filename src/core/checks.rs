//! Las verificaciones de cada repo y `.repodeck/checks.json`, el archivo con que el equipo las
//! comparte. Admite comentarios, y guardarlo solo cambia lo que cambió.

use std::collections::{BTreeMap, BTreeSet};

use jsonc_parser::ast::Value as Node;
use jsonc_parser::cst::CstArray;
use serde::Serialize;
use serde_json::Value;

use crate::core::claude_settings::input;
use crate::core::shared_file::{self, Reader};

pub use crate::core::shared_file::Mistake;

/// Dónde está, desde la raíz del workspace.
pub const PATH: &str = ".repodeck/checks.json";

/// Un comando que comprueba el trabajo hecho en un repo.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Check {
    pub name: String,
    pub command: String,
}

/// Por nombre de repo, sus verificaciones en el orden en que corren. Están también las de repos que
/// no están en el workspace.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Checks {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub repos: BTreeMap<String, Vec<Check>>,
}

pub fn parse(text: &str) -> Result<Checks, Mistake> {
    let (reader, root) = shared_file::parse(text)?;
    let mut checks = Checks::default();
    for prop in reader.fields(&root)? {
        if prop.name.as_str() != "repos" {
            return Err(reader.mistake(&prop.name));
        }
        // Como en las reglas, con la clave repetida rige la última.
        checks.repos = reader
            .fields(&prop.value)?
            .iter()
            .map(|repo| {
                let name = repo.name.as_str().to_owned();
                Ok((name, list(&reader, &repo.value)?))
            })
            .collect::<Result<_, Mistake>>()?;
    }
    // Una lista vacía es lo mismo que no nombrar el repo.
    checks.repos.retain(|_, list| !list.is_empty());
    Ok(checks)
}

/// El texto y las verificaciones de un archivo. Uno que no sea UTF-8 está mal escrito.
pub fn decode(bytes: Vec<u8>) -> (String, Result<Checks, Mistake>) {
    shared_file::decode(bytes, parse)
}

/// El texto del archivo con estas verificaciones. `text` es el que hay, si existe: se conserva todo
/// lo que no cambia de significado. Nunca entrega un archivo que después no se pueda leer.
pub fn edited(text: Option<&str>, checks: &Checks) -> Result<String, Mistake> {
    let mut new = checks.clone();
    new.repos.retain(|_, list| !list.is_empty());
    let written = shared_file::edited(text, parse, &new, sync_list)?;
    parse(&written)?;
    Ok(written)
}

fn list(reader: &Reader, node: &Node) -> Result<Vec<Check>, Mistake> {
    let Node::Array(items) = node else {
        return Err(reader.mistake(node));
    };
    let mut names = BTreeSet::new();
    let mut checks = Vec::new();
    for item in &items.elements {
        let (mut name, mut command) = (None, None);
        for prop in reader.fields(item)? {
            let into = match prop.name.as_str() {
                "name" => &mut name,
                "command" => &mut command,
                _ => return Err(reader.mistake(&prop.name)),
            };
            let Node::StringLit(text) = &prop.value else {
                return Err(reader.mistake(&prop.value));
            };
            if text.value.trim().is_empty() {
                return Err(reader.mistake(&prop.value));
            }
            *into = Some((text.value.to_string(), &prop.value));
        }
        let (Some((name, at)), Some((command, _))) = (name, command) else {
            return Err(reader.mistake(item));
        };
        if !names.insert(name.clone()) {
            return Err(reader.mistake(at));
        }
        checks.push(Check { name, command });
    }
    Ok(checks)
}

/// Deja la lista como `now`, en su orden. Una verificación se reconoce por su nombre: la que sigue
/// en su lugar conserva lo que la rodea, también si cambia de nombre.
fn sync_list(list: &CstArray, now: &[Value]) {
    let name = |value: &Value| value.get("name").cloned();
    let read = || {
        let items = list.elements().into_iter();
        items.filter_map(|item| Some((item.to_serde_value()?, item)))
    };
    let had: Vec<_> = read().filter_map(|(value, _)| name(&value)).collect();
    let wanted: Vec<_> = now.iter().filter_map(name).collect();
    let stays = |value: &Value| name(value).is_some_and(|name| wanted.contains(&name));
    // En este lugar, la que había cambia de nombre: no se quita para agregar otra.
    let renamed = |index: usize, value: &Value| {
        !stays(value) && wanted.get(index).is_some_and(|name| !had.contains(name))
    };
    for (index, (value, item)) in read().enumerate() {
        if !stays(&value) && !renamed(index, &value) {
            item.remove();
        }
    }
    for (index, check) in now.iter().enumerate() {
        let here = read().nth(index);
        if let Some((value, item)) = &here
            && (name(value) == name(check) || renamed(index, value))
            && let Some(object) = item.as_object()
        {
            let (was, now) = (shared_file::map(value), shared_file::map(check));
            shared_file::sync(&object, &was, &now, sync_list);
            continue;
        }
        // Cambió de lugar o es nueva.
        if let Some((_, item)) = read().find(|(value, _)| name(value) == name(check)) {
            item.remove();
        }
        list.insert(index, input(check));
    }
    for (_, item) in read().skip(now.len()) {
        item.remove();
    }
}
