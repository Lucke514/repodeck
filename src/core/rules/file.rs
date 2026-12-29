//! `.repodeck/rules.json`, el archivo con que el equipo comparte sus reglas. Admite comentarios, y
//! guardarlo solo cambia las reglas que cambiaron.

use std::collections::BTreeMap;
use std::num::NonZeroU32;

use jsonc_parser::ast::{ObjectProp, Value as Node};
use jsonc_parser::cst::CstArray;
use jsonc_parser::errors::ParseErrorKind;
use jsonc_parser::{CollectOptions, parse_to_ast};
use serde_json::Value;

use super::{
    Overrides, ProtectedBranches, RuleSet, Rules, Signature, Types, is_branch_name, is_type_name,
};
use crate::core::claude_settings::input;
use crate::core::shared_file::{self, Reader};

pub use crate::core::shared_file::Mistake;

/// Dónde está, desde la raíz del workspace.
pub const PATH: &str = ".repodeck/rules.json";

pub fn parse(text: &str) -> Result<Rules, Mistake> {
    let (reader, root) = shared_file::parse(text)?;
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
                        rule(&reader, prop, &mut own, true)?;
                    }
                    Ok((repo.name.as_str().to_owned(), own))
                })
                .collect::<Result<BTreeMap<_, _>, _>>()?;
        } else {
            rule(&reader, prop, &mut shared, false)?;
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
    shared_file::decode(bytes, parse)
}

/// Si el error de un archivo mal escrito es que falta una coma.
pub fn misses_comma(text: &str) -> bool {
    let parsed = parse_to_ast(text, &CollectOptions::default(), &shared_file::options());
    parsed.is_err_and(|err| matches!(err.kind(), ParseErrorKind::ExpectedComma))
}

/// Una regla, del workspace o de un repo. `null` la apaga.
fn rule(
    reader: &Reader,
    prop: &ObjectProp,
    into: &mut Overrides,
    repo: bool,
) -> Result<(), Mistake> {
    let value = &prop.value;
    let on = !matches!(value, Node::NullKeyword(_));
    match prop.name.as_str() {
        "signature" => {
            into.signature = Some(on.then(|| signature(reader, value)).transpose()?);
        }
        "types" => into.types = Some(on.then(|| types(reader, value)).transpose()?),
        "maxFiles" => into.max_files = Some(on.then(|| max_files(reader, value)).transpose()?),
        "protectedBranches" => {
            let branches = on.then(|| branches(reader, value, repo));
            into.protected_branches = Some(branches.transpose()?);
        }
        _ => return Err(reader.mistake(&prop.name)),
    }
    Ok(())
}

fn signature(reader: &Reader, node: &Node) -> Result<Signature, Mistake> {
    match node {
        Node::StringLit(text) if text.value == "remove" => Ok(Signature::Remove),
        other => Err(reader.mistake(other)),
    }
}

fn types(reader: &Reader, node: &Node) -> Result<Types, Mistake> {
    let types: Types = names(reader, node, is_type_name)?;
    // Sin tipos, ningún mensaje podría pasar.
    if types.is_empty() {
        return Err(reader.mistake(node));
    }
    Ok(types)
}

/// Una lista de nombres válidos.
fn names<T>(reader: &Reader, node: &Node, is_valid: fn(&str) -> bool) -> Result<T, Mistake>
where
    T: FromIterator<String>,
{
    let Node::Array(list) = node else {
        return Err(reader.mistake(node));
    };
    let name = |item: &Node| match item {
        Node::StringLit(text) if is_valid(&text.value) => Ok(text.value.to_string()),
        other => Err(reader.mistake(other)),
    };
    list.elements.iter().map(name).collect()
}

fn max_files(reader: &Reader, node: &Node) -> Result<NonZeroU32, Mistake> {
    match node {
        Node::NumberLit(number) => number.value.parse().map_err(|_| reader.mistake(node)),
        other => Err(reader.mistake(other)),
    }
}

/// `workspace` habla del repo del workspace: en la excepción de un repo no significa nada.
fn branches(reader: &Reader, node: &Node, repo: bool) -> Result<ProtectedBranches, Mistake> {
    let mut branches = ProtectedBranches::default();
    for prop in reader.fields(node)? {
        let on = || match &prop.value {
            Node::BooleanLit(value) => Ok(value.value),
            other => Err(reader.mistake(other)),
        };
        match prop.name.as_str() {
            "main" => branches.main = on()?,
            "workspace" if !repo => branches.workspace = on()?,
            "others" => branches.others = names(reader, &prop.value, is_branch_name)?,
            _ => return Err(reader.mistake(&prop.name)),
        }
    }
    Ok(branches)
}

/// El texto del archivo con estas reglas. `text` es el que hay, si existe: se conserva todo lo que
/// no cambia de significado.
pub fn edited(text: Option<&str>, rules: &Rules) -> Result<String, Mistake> {
    shared_file::edited(text, parse, &rules.clone().normalized(), sync_list)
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
