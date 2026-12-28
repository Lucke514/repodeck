//! Las reglas de los commits de un workspace, con las excepciones de cada repo.

pub mod check;
pub mod file;
pub mod history;
pub mod log;
pub mod signature;

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;
use std::ops::Deref;

use serde::Serialize;

/// Las del workspace y lo que cambia en cada repo.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Rules {
    #[serde(flatten)]
    pub shared: RuleSet,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub repos: BTreeMap<String, Overrides>,
}

/// Las reglas que rigen en un lugar. Sin valor, la regla está apagada.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleSet {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signature: Option<Signature>,
    /// Los tipos que acepta un mensaje `tipo: descripción`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub types: Option<Types>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_files: Option<NonZeroU32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub protected_branches: Option<ProtectedBranches>,
}

/// Lo que un repo cambia. Sin valor, vale lo del workspace; con `Some(None)`, la regla se apaga.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overrides {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signature: Option<Option<Signature>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub types: Option<Option<Types>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_files: Option<Option<NonZeroU32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub protected_branches: Option<Option<ProtectedBranches>>,
}

/// Los tipos de un mensaje, sin repetidos y en el orden en que se escribieron, que es en el que se
/// muestran. El orden no cambia lo que significan.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Types(Vec<String>);

impl Deref for Types {
    type Target = [String];

    fn deref(&self) -> &[String] {
        &self.0
    }
}

impl FromIterator<String> for Types {
    fn from_iter<T: IntoIterator<Item = String>>(items: T) -> Self {
        let mut types = Vec::new();
        for item in items {
            if !types.contains(&item) {
                types.push(item);
            }
        }
        Self(types)
    }
}

impl PartialEq for Types {
    fn eq(&self, other: &Self) -> bool {
        self.len() == other.len() && self.iter().all(|kind| other.contains(kind))
    }
}

impl Eq for Types {}

/// Qué se hace con la firma de los agentes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Signature {
    Remove,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ProtectedBranches {
    /// La rama principal de cada repo.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub main: bool,
    /// La rama principal del repo del workspace.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub workspace: bool,
    /// Otras ramas de los repos, por su nombre exacto.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub others: BTreeSet<String>,
}

/// Los tipos de la propuesta con que se empieza.
const PROPOSED_TYPES: [&str; 6] = ["feat", "fix", "docs", "refactor", "test", "chore"];
const PROPOSED_MAX_FILES: u32 = 20;

/// Si puede ser un tipo de mensaje: sin espacios ni los signos que lo separan de lo demás.
pub fn is_type_name(name: &str) -> bool {
    is_branch_name(name) && !name.contains(['(', ')', '!', ':'])
}

/// Si puede ser el nombre de una rama protegida.
pub fn is_branch_name(name: &str) -> bool {
    !name.is_empty() && !name.contains(char::is_whitespace)
}

impl RuleSet {
    /// Lo que se ofrece activar a un workspace sin reglas.
    pub fn proposed() -> Self {
        Self {
            signature: Some(Signature::Remove),
            types: Some(PROPOSED_TYPES.map(str::to_owned).into_iter().collect()),
            max_files: NonZeroU32::new(PROPOSED_MAX_FILES),
            protected_branches: Some(ProtectedBranches {
                main: true,
                ..ProtectedBranches::default()
            }),
        }
    }
}

impl Rules {
    /// Las que rigen en ese repo. Las del repo del workspace son las compartidas.
    pub fn for_repo(&self, name: &str) -> RuleSet {
        let Some(own) = self.repos.get(name).cloned() else {
            return self.shared.clone();
        };
        let shared = self.shared.clone();
        RuleSet {
            signature: own.signature.unwrap_or(shared.signature),
            types: own.types.unwrap_or(shared.types),
            max_files: own.max_files.unwrap_or(shared.max_files),
            protected_branches: own.protected_branches.unwrap_or(shared.protected_branches),
        }
    }

    /// Deja una sola forma de decir cada cosa, para comparar por lo que significan.
    pub fn normalized(mut self) -> Self {
        let empty = |branches: &ProtectedBranches| *branches == ProtectedBranches::default();
        if self.shared.protected_branches.as_ref().is_some_and(empty) {
            self.shared.protected_branches = None;
        }
        for own in self.repos.values_mut() {
            if let Some(branches) = &mut own.protected_branches
                && branches.as_ref().is_some_and(empty)
            {
                *branches = None;
            }
        }
        self.repos.retain(|_, own| *own != Overrides::default());
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repo_changes_only_what_it_names_and_can_turn_a_rule_off() {
        let rules = Rules {
            shared: RuleSet {
                signature: Some(Signature::Remove),
                max_files: NonZeroU32::new(20),
                ..RuleSet::default()
            },
            repos: BTreeMap::from([(
                "api".into(),
                Overrides {
                    signature: Some(None),
                    max_files: Some(NonZeroU32::new(50)),
                    ..Overrides::default()
                },
            )]),
        };
        let api = rules.for_repo("api");
        assert_eq!(api.signature, None);
        assert_eq!(api.max_files, NonZeroU32::new(50));
        assert_eq!(rules.for_repo("web"), rules.shared);
    }
}
