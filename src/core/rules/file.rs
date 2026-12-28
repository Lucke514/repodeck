//! `.repodeck/rules.json`, el archivo con que el equipo comparte sus reglas. Admite comentarios, y
//! guardarlo solo cambia las reglas que cambiaron.

use std::collections::BTreeMap;
use std::num::NonZeroU32;

use jsonc_parser::ast::{ObjectProp, Value as Node};
use jsonc_parser::common::Ranged;
use jsonc_parser::cst::{CstArray, CstObject, CstRootNode};
use jsonc_parser::errors::ParseErrorKind;
use jsonc_parser::{CollectOptions, ParseOptions, parse_to_ast};
use serde_json::{Map, Value, json};

use super::{
    Overrides, ProtectedBranches, RuleSet, Rules, Signature, Types, is_branch_name, is_type_name,
};
use crate::core::claude_settings::{find, input};

/// Dónde está, desde la raíz del workspace.
pub const PATH: &str = ".repodeck/rules.json";

/// El archivo está mal escrito: no es JSON, o tiene una clave o un valor que no se entiende.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mistake {
    /// Contando desde 1.
    pub line: usize,
}

/// Comentarios y comas al final de una lista; lo demás, como en JSON.
fn options() -> ParseOptions {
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

pub fn parse(text: &str) -> Result<Rules, Mistake> {
    let parsed =
        parse_to_ast(text, &CollectOptions::default(), &options()).map_err(|err| Mistake {
            line: err.line_display(),
        })?;
    let reader = Reader { text };
    let Some(root) = parsed.value else {
        return Err(Mistake { line: 1 });
    };
    let mut rules = Rules::default();
    let mut shared = Overrides::default();
    for prop in reader.fields(&root)? {
        if prop.name.as_str() == "repos" {
            rules.repos = reader
                .fields(&prop.value)?
                .iter()
                .map(|repo| {
                    let mut own = Overrides::default();
                    for prop in reader.fields(&repo.value)? {
                        reader.rule(prop, &mut own, true)?;
                    }
                    Ok((repo.name.as_str().to_owned(), own))
                })
                .collect::<Result<BTreeMap<_, _>, _>>()?;
        } else {
            reader.rule(prop, &mut shared, false)?;
        }
    }
    rules.shared = RuleSet {
        signature: shared.signature.flatten(),
        types: shared.types.flatten(),
        max_files: shared.max_files.flatten(),
        protected_branches: shared.protected_branches.flatten(),
    };
    Ok(rules.normalized())
}

/// El texto y las reglas de un archivo. Uno que no sea UTF-8 está mal escrito, como cualquier otro.
pub fn decode(bytes: Vec<u8>) -> (String, Result<Rules, Mistake>) {
    match String::from_utf8(bytes) {
        Ok(text) => {
            let rules = parse(&text);
            (text, rules)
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

/// Si el error de un archivo mal escrito es que falta una coma.
pub fn misses_comma(text: &str) -> bool {
    let parsed = parse_to_ast(text, &CollectOptions::default(), &options());
    parsed.is_err_and(|err| matches!(err.kind(), ParseErrorKind::ExpectedComma))
}

struct Reader<'a> {
    text: &'a str,
}

impl Reader<'_> {
    fn mistake(&self, at: &impl Ranged) -> Mistake {
        let before = &self.text[..at.start()];
        Mistake {
            line: before.matches('\n').count() + 1,
        }
    }

    fn fields<'n, 'v>(&self, node: &'n Node<'v>) -> Result<&'n [ObjectProp<'v>], Mistake> {
        match node {
            Node::Object(object) => Ok(&object.properties),
            other => Err(self.mistake(other)),
        }
    }

    /// Una regla, del workspace o de un repo. `null` la apaga.
    fn rule(&self, prop: &ObjectProp, into: &mut Overrides, repo: bool) -> Result<(), Mistake> {
        let value = &prop.value;
        let on = !matches!(value, Node::NullKeyword(_));
        match prop.name.as_str() {
            "signature" => {
                into.signature = Some(on.then(|| self.signature(value)).transpose()?);
            }
            "types" => into.types = Some(on.then(|| self.types(value)).transpose()?),
            "maxFiles" => into.max_files = Some(on.then(|| self.max_files(value)).transpose()?),
            "protectedBranches" => {
                let branches = on.then(|| self.branches(value, repo));
                into.protected_branches = Some(branches.transpose()?);
            }
            _ => return Err(self.mistake(&prop.name)),
        }
        Ok(())
    }

    fn signature(&self, node: &Node) -> Result<Signature, Mistake> {
        match node {
            Node::StringLit(text) if text.value == "remove" => Ok(Signature::Remove),
            other => Err(self.mistake(other)),
        }
    }

    fn types(&self, node: &Node) -> Result<Types, Mistake> {
        let types: Types = self.names(node, is_type_name)?;
        // Sin tipos, ningún mensaje podría pasar.
        if types.is_empty() {
            return Err(self.mistake(node));
        }
        Ok(types)
    }

    /// Una lista de nombres válidos.
    fn names<T>(&self, node: &Node, is_valid: fn(&str) -> bool) -> Result<T, Mistake>
    where
        T: FromIterator<String>,
    {
        let Node::Array(list) = node else {
            return Err(self.mistake(node));
        };
        let name = |item: &Node| match item {
            Node::StringLit(text) if is_valid(&text.value) => Ok(text.value.to_string()),
            other => Err(self.mistake(other)),
        };
        list.elements.iter().map(name).collect()
    }

    fn max_files(&self, node: &Node) -> Result<NonZeroU32, Mistake> {
        match node {
            Node::NumberLit(number) => number.value.parse().map_err(|_| self.mistake(node)),
            other => Err(self.mistake(other)),
        }
    }

    /// `workspace` habla del repo del workspace: en la excepción de un repo no significa nada.
    fn branches(&self, node: &Node, repo: bool) -> Result<ProtectedBranches, Mistake> {
        let mut branches = ProtectedBranches::default();
        for prop in self.fields(node)? {
            let on = || match &prop.value {
                Node::BooleanLit(value) => Ok(value.value),
                other => Err(self.mistake(other)),
            };
            match prop.name.as_str() {
                "main" => branches.main = on()?,
                "workspace" if !repo => branches.workspace = on()?,
                "others" => branches.others = self.names(&prop.value, is_branch_name)?,
                _ => return Err(self.mistake(&prop.name)),
            }
        }
        Ok(branches)
    }
}

/// El texto del archivo con estas reglas. `text` es el que hay, si existe: se conserva todo lo que
/// no cambia de significado.
pub fn edited(text: Option<&str>, rules: &Rules) -> Result<String, Mistake> {
    let old = text.map(parse).transpose()?.unwrap_or_default();
    let new = rules.clone().normalized();
    if old == new
        && let Some(text) = text
    {
        return Ok(text.to_owned());
    }
    let broken = || Mistake { line: 1 };
    let root = CstRootNode::parse(text.unwrap_or("{}\n"), &options()).map_err(|_| broken())?;
    let object = root.object_value().ok_or_else(broken)?;
    sync(&object, &map(&old), &map(&new));
    Ok(root.to_string())
}

fn map(rules: &Rules) -> Map<String, Value> {
    match json!(rules) {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

/// Cambia en el archivo solo las claves que difieren entre `old` y `new`.
fn sync(object: &CstObject, old: &Map<String, Value>, new: &Map<String, Value>) {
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
                sync(&inner, was, now);
            }
            (_, Value::Array(now), _, Some(list)) => sync_list(&list, now),
            _ => found.set_value(input(now)),
        }
    }
}

/// Quita y agrega elementos, sin tocar los que se quedan ni lo que los rodea.
fn sync_list(list: &CstArray, now: &[Value]) {
    let mut kept = Vec::new();
    for item in list.elements() {
        match item.to_serde_value() {
            Some(value) if now.contains(&value) => kept.push(value),
            _ => item.remove(),
        }
    }
    for value in now.iter().filter(|value| !kept.contains(value)) {
        list.append(input(value));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r#"{
  // Lo que acordó el equipo.
  "signature": "remove",
  "types": ["fix", "feat"], // en este orden
  "maxFiles": 20,
  "protectedBranches": { "main": true },
  "repos": {
    "api": { "maxFiles": 50, "types": null },
  },
}
"#;

    #[test]
    fn every_rule_and_exception_is_read() {
        let rules = parse(FILE).unwrap();
        assert_eq!(rules.shared.signature, Some(Signature::Remove));
        assert_eq!(rules.shared.max_files, NonZeroU32::new(20));
        assert!(rules.shared.protected_branches.as_ref().unwrap().main);
        let api = rules.for_repo("api");
        assert_eq!((api.types, api.max_files), (None, NonZeroU32::new(50)));
        assert_eq!(parse("{}"), Ok(Rules::default()));
    }

    #[test]
    fn spaces_comments_and_order_mean_nothing() {
        let same = r#"{"repos":{"web":{},"api":{"types":null,"maxFiles":50}},"protectedBranches":{"others":[],"workspace":false,"main":true},"maxFiles":20,"types":["feat","fix"],"signature":"remove"}"#;
        assert_eq!(parse(same), parse(FILE));
    }

    #[test]
    fn types_keep_the_order_they_were_written_in() {
        let types = parse(FILE).unwrap().shared.types.unwrap();
        assert_eq!(*types, ["fix", "feat"]);
        let repeated = parse(r#"{"types": ["feat", "fix", "feat"]}"#).unwrap();
        assert_eq!(*repeated.shared.types.unwrap(), ["feat", "fix"]);
        let written = edited(None, &parse(FILE).unwrap()).unwrap();
        assert_eq!(
            *parse(&written).unwrap().shared.types.unwrap(),
            ["fix", "feat"]
        );
    }

    #[test]
    fn a_mistake_says_its_line() {
        for (text, line) in [
            ("", 1),
            ("[]", 1),
            ("{\n  \"maxFiles\": 20\n  \"types\": []\n}", 2),
            ("{\n  \"maxfiles\": 20\n}", 2),
            ("{\n  \"maxFiles\": 0\n}", 2),
            ("{\n  \"maxFiles\": \"20\"\n}", 2),
            ("{\n\n  \"signature\": \"keep\"\n}", 3),
            ("{\n  \"types\": []\n}", 2),
            ("{\n  \"types\": [\n    \"feat\",\n    \"a b\"\n  ]\n}", 4),
            ("{\n  \"protectedBranches\": {\n    \"main\": 1\n  }\n}", 3),
            (
                "{\"repos\": {\"api\": {\n  \"protectedBranches\": {\n    \"workspace\": true}}}}",
                3,
            ),
            ("{\"repos\": {\n  \"api\": {\"repos\": {}}}}", 2),
            ("{\n  'types': null\n}", 2),
        ] {
            assert_eq!(parse(text), Err(Mistake { line }), "{text}");
        }
    }

    #[test]
    fn saving_the_same_meaning_changes_nothing() {
        let rules = parse(FILE).unwrap();
        assert_eq!(edited(Some(FILE), &rules).unwrap(), FILE);
    }

    #[test]
    fn saving_keeps_comments_and_what_did_not_change() {
        let mut rules = parse(FILE).unwrap();
        rules.shared.max_files = NonZeroU32::new(30);
        rules.repos.get_mut("api").unwrap().max_files = None;
        let text = edited(Some(FILE), &rules).unwrap();
        assert_eq!(parse(&text), Ok(rules));
        assert!(text.contains("// Lo que acordó el equipo."), "{text}");
        assert!(text.contains(r#"["fix", "feat"], // en este orden"#));
        assert!(text.contains(r#""maxFiles": 30"#) && !text.contains("50"));
    }

    #[test]
    fn a_new_file_and_a_rule_turned_off_read_back_the_same() {
        let mut rules = parse(FILE).unwrap();
        let text = edited(None, &rules).unwrap();
        assert_eq!(parse(&text), Ok(rules.clone()));

        rules.shared.types = None;
        rules.shared.protected_branches = Some(ProtectedBranches::default());
        rules.repos.clear();
        let text = edited(Some(&text), &rules).unwrap();
        assert_eq!(parse(&text), Ok(rules.normalized()));
        assert!(!text.contains("types") && !text.contains("repos"), "{text}");
    }

    #[test]
    fn changing_a_list_keeps_what_surrounds_the_other_items() {
        let text = r#"{
  "types": [
    // Lo que se corrige.
    "fix",
    "docs",
    "feat" // Lo nuevo.
  ],
  "protectedBranches": { "others": [ /* la de salida */ "release", "vieja" ] }
}
"#;
        let mut rules = parse(text).unwrap();
        rules.shared.types = Some(
            ["fix", "feat", "perf"]
                .map(str::to_owned)
                .into_iter()
                .collect(),
        );
        let branches = rules.shared.protected_branches.as_mut().unwrap();
        branches.others.remove("vieja");
        branches.others.insert("qa".into());
        let written = edited(Some(text), &rules).unwrap();
        assert_eq!(parse(&written), Ok(rules));
        for kept in [
            "\n    // Lo que se corrige.\n    \"fix\",",
            "// Lo nuevo.",
            "[ /* la de salida */ \"release\"",
        ] {
            assert!(written.contains(kept), "{written}");
        }
    }

    #[test]
    fn a_broken_file_is_not_edited() {
        assert_eq!(
            edited(Some("{,"), &Rules::default()),
            Err(Mistake { line: 1 })
        );
    }
}
