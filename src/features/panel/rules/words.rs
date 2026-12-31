//! Las reglas dichas en palabras: lo que cambia un repo y en qué difieren dos versiones.

use std::collections::BTreeSet;
use std::num::NonZeroU32;

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{Color32, FontId};
use rust_i18n::t;

use crate::core::i18n;
use crate::core::rules::{Overrides, ProtectedBranches, Rules, Signature, Types};
use crate::ui::theme::colors;

/// Un texto con la forma de los mensajes en letra de ancho fijo. `text` recibe dónde va.
pub fn with_form(text: impl Fn(&str) -> String, color: Color32) -> LayoutJob {
    const HERE: &str = "\u{1}";
    let text = text(HERE);
    let (before, after) = text.split_once(HERE).unwrap_or((&text, ""));
    let plain = TextFormat::simple(FontId::proportional(14.0), color);
    let mono = TextFormat::simple(FontId::monospace(13.0), colors().strong);
    let mut job = LayoutJob::default();
    job.append(before, 0.0, plain.clone());
    job.append(&t!("rules.form"), 0.0, mono);
    job.append(after, 0.0, plain);
    job
}

/// «a, b y c».
fn list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [only] => only.clone(),
        [first @ .., last] => t!("rules.and", first = first.join(", "), last = last).into_owned(),
    }
}

pub fn types(types: &Types) -> String {
    types.join(", ")
}

/// Las ramas que protege. `None` si ninguna.
pub fn branches(branches: Option<&ProtectedBranches>) -> Option<String> {
    let branches = branches?;
    let mut names = Vec::new();
    if branches.main {
        names.push(t!("rules.the_main").into_owned());
    }
    if branches.workspace {
        names.push(t!("rules.the_workspaces").into_owned());
    }
    names.extend(branches.others.iter().cloned());
    (!names.is_empty()).then(|| list(&names))
}

fn signature_of(own: Option<Signature>) -> String {
    match own {
        Some(Signature::Remove) => t!("rules.own_removes"),
        None => t!("rules.own_keeps"),
    }
    .into_owned()
}

fn types_of(own: Option<&Types>) -> String {
    match own {
        Some(own) => t!("rules.own_types", types = types(own)),
        None => t!("rules.own_any_message"),
    }
    .into_owned()
}

fn files(max: NonZeroU32) -> usize {
    usize::try_from(max.get()).unwrap_or(usize::MAX)
}

fn max_of(own: Option<NonZeroU32>) -> String {
    match own {
        Some(max) => i18n::count("rules.own_max", files(max)),
        None => t!("rules.own_no_max").into_owned(),
    }
}

fn branches_of(own: Option<&ProtectedBranches>) -> String {
    match branches(own) {
        Some(names) => t!("rules.own_protects", branches = names),
        None => t!("rules.own_protects_none"),
    }
    .into_owned()
}

/// Lo que un repo cambia, una frase corta por regla.
pub fn exceptions(own: &Overrides) -> Vec<String> {
    let said = [
        own.signature.map(signature_of),
        own.types.as_ref().map(|own| types_of(own.as_ref())),
        own.max_files.map(max_of),
        own.protected_branches
            .as_ref()
            .map(|own| branches_of(own.as_ref())),
    ];
    said.into_iter().flatten().collect()
}

/// Tras dos puntos se sigue en minúscula.
fn after_colon(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().into_iter().flat_map(char::to_lowercase);
    first.chain(letters).collect()
}

/// En qué difieren las reglas de dos versiones, una frase por cambio.
pub fn changes(before: &Rules, after: &Rules) -> Vec<String> {
    let (before, after) = (before.clone().normalized(), after.clone().normalized());
    let mut said = Vec::new();
    let (old, new) = (&before.shared, &after.shared);
    if old.signature != new.signature {
        said.push(match new.signature {
            Some(Signature::Remove) => t!("rules.signature_on").into_owned(),
            None => t!("rules.signature_off").into_owned(),
        });
    }
    if old.types != new.types {
        said.push(match (&old.types, &new.types) {
            (Some(old), Some(new)) => {
                t!("rules.types_changed", old = types(old), new = types(new)).into_owned()
            }
            (_, Some(new)) => t!("rules.types_on", types = types(new)).into_owned(),
            (_, None) => t!("rules.types_off").into_owned(),
        });
    }
    if old.max_files != new.max_files {
        said.push(match (old.max_files, new.max_files) {
            (Some(old), Some(new)) => {
                let form = if new.get() == 1 { "one" } else { "other" };
                let key = format!("rules.max_changed.{form}");
                t!(key, old = old, count = new).into_owned()
            }
            (_, Some(new)) => i18n::count("rules.max_on", files(new)),
            (_, None) => t!("rules.max_off").into_owned(),
        });
    }
    let protected = |rules: &Option<ProtectedBranches>| rules.clone().unwrap_or_default();
    let (old, new) = (
        protected(&old.protected_branches),
        protected(&new.protected_branches),
    );
    if old.main != new.main {
        let key = if new.main {
            "rules.main_on"
        } else {
            "rules.main_off"
        };
        said.push(t!(key).into_owned());
    }
    if old.workspace != new.workspace {
        let key = if new.workspace {
            "rules.workspace_on"
        } else {
            "rules.workspace_off"
        };
        said.push(t!(key).into_owned());
    }
    for branch in new.others.difference(&old.others) {
        said.push(t!("rules.branch_on", branch = branch).into_owned());
    }
    for branch in old.others.difference(&new.others) {
        said.push(t!("rules.branch_off", branch = branch).into_owned());
    }
    let repos: BTreeSet<_> = before.repos.keys().chain(after.repos.keys()).collect();
    for repo in repos {
        let old = before.repos.get(repo).cloned().unwrap_or_default();
        let new = after.repos.get(repo).cloned().unwrap_or_default();
        let changed = [
            (
                old.signature != new.signature,
                new.signature.map(signature_of),
                "rules.of_signature",
            ),
            (
                old.types != new.types,
                new.types.as_ref().map(|own| types_of(own.as_ref())),
                "rules.of_types",
            ),
            (
                old.max_files != new.max_files,
                new.max_files.map(max_of),
                "rules.of_max",
            ),
            (
                old.protected_branches != new.protected_branches,
                new.protected_branches
                    .as_ref()
                    .map(|own| branches_of(own.as_ref())),
                "rules.of_branches",
            ),
        ];
        for (_, now, rule) in changed.into_iter().filter(|(changed, ..)| *changed) {
            said.push(match now {
                Some(what) => {
                    t!("rules.in_repo", repo = repo, what = after_colon(&what)).into_owned()
                }
                None => t!("rules.in_repo_back", repo = repo, rule = t!(rule)).into_owned(),
            });
        }
    }
    said
}

/// «1 excepción», o que no tiene ninguna.
pub fn count(own: Option<&Overrides>) -> String {
    match own.map_or(0, |own| exceptions(own).len()) {
        0 => t!("rules.same_as_workspace").into_owned(),
        count => i18n::count("rules.exception_count", count),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::rules::file::parse;

    #[test]
    fn every_change_is_said() {
        let _language = i18n::testing("es");
        let before = parse(r#"{"maxFiles": 20, "protectedBranches": {"main": true}}"#).unwrap();
        let after = r#"{"maxFiles": 200, "signature": "remove",
            "protectedBranches": {"others": ["release"]}, "repos": {"api": {"types": null}}}"#;
        assert_eq!(
            changes(&before, &parse(after).unwrap()),
            [
                "Se quita la firma de los agentes.",
                "El máximo pasa de 20 a 200 archivos.",
                "La rama principal de cada repo deja de estar protegida.",
                "La rama release pasa a estar protegida.",
                "En api: sin formato de mensaje.",
            ]
        );
    }
}
