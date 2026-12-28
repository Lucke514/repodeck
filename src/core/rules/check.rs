//! Qué reglas no cumple un commit o una subida. Recibe datos ya leídos: no llama a Git.

use super::signature::{split_scissors, strip};
use super::{RuleSet, Signature, Types};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    /// El commit se está haciendo: Git todavía limpia el mensaje y la firma se puede quitar.
    #[default]
    Commit,
    /// El commit ya está hecho y se va a subir.
    Push,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Commit<'a> {
    /// `None` cuando todavía no se escribe, como en `pre-commit`.
    pub message: Option<&'a str>,
    pub files: usize,
    /// La rama sobre la que se hace. `None` sin rama, o al revisar los commits de una subida.
    pub branch: Option<&'a str>,
    pub main_branch: Option<&'a str>,
    pub merge: bool,
    /// Es el primero del repo.
    pub first: bool,
    /// Es del repo del workspace y no de uno de sus repos.
    pub workspace: bool,
    pub stage: Stage,
    /// Git no abrió un editor: las líneas con `#` se quedan en el mensaje.
    pub no_editor: bool,
}

/// Una rama del remoto a la que se sube, o que se borra.
#[derive(Clone, Copy, Debug)]
pub struct Destination<'a> {
    pub branch: &'a str,
    pub main_branch: Option<&'a str>,
    /// El remoto ya la tiene.
    pub exists: bool,
    pub workspace: bool,
}

/// Una regla que no se cumple, con lo que hace falta para explicarlo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Broken {
    /// Sin las firmas no queda mensaje.
    EmptyMessage,
    /// Ya está hecho y lleva la firma de un agente.
    Signature,
    Format {
        subject: String,
        types: Types,
    },
    /// Un `fixup!`, `squash!` o `amend!` que todavía no se juntó.
    Unsquashed {
        subject: String,
    },
    TooManyFiles {
        files: usize,
        max: u32,
    },
    ProtectedBranch {
        branch: String,
    },
}

impl RuleSet {
    fn protects(&self, branch: &str, main_branch: Option<&str>, workspace: bool) -> bool {
        self.protected_branches.as_ref().is_some_and(|protected| {
            let is_main = main_branch == Some(branch);
            if workspace {
                protected.workspace && is_main
            } else {
                (protected.main && is_main) || protected.others.contains(branch)
            }
        })
    }
}

pub fn check(commit: &Commit, rules: &RuleSet) -> Vec<Broken> {
    let mut broken = Vec::new();
    if let Some(branch) = commit.branch
        && !commit.first
        && rules.protects(branch, commit.main_branch, commit.workspace)
    {
        let branch = branch.to_owned();
        broken.push(Broken::ProtectedBranch { branch });
    }
    if !commit.merge
        && !commit.first
        && let Some(max) = rules.max_files
        && commit.files > max.get() as usize
    {
        broken.push(Broken::TooManyFiles {
            files: commit.files,
            max: max.get(),
        });
    }
    if let Some(message) = commit.message {
        check_message(commit, message, rules, &mut broken);
    }
    broken
}

/// Una rama protegida no se cambia ni se borra. Crearla en el remoto sí se puede.
pub fn check_destination(destination: &Destination, rules: &RuleSet) -> Option<Broken> {
    let Destination {
        branch,
        main_branch,
        exists,
        workspace,
    } = *destination;
    (exists && rules.protects(branch, main_branch, workspace)).then(|| Broken::ProtectedBranch {
        branch: branch.to_owned(),
    })
}

fn check_message(commit: &Commit, message: &str, rules: &RuleSet, broken: &mut Vec<Broken>) {
    let remove = rules.signature == Some(Signature::Remove);
    let stripped = strip(message);
    let signed = remove && stripped != message;
    if signed && commit.stage == Stage::Push {
        broken.push(Broken::Signature);
    }
    let message = if remove { &*stripped } else { message };
    // Al hacer el commit, los comentarios y lo que sigue a las tijeras los quita Git después.
    let (written, comments) = match commit.stage {
        Stage::Commit => (split_scissors(message).0, true),
        Stage::Push => (message, false),
    };
    let mut lines = written
        .lines()
        .map(str::trim_end)
        .filter(|line| !line.is_empty());
    let subject = lines
        .clone()
        .find(|line| !(comments && line.starts_with('#')))
        // Sin editor y sin nada más, el mensaje es esa línea.
        .or_else(|| lines.next().filter(|_| commit.no_editor));
    if signed && subject.is_none() {
        broken.push(Broken::EmptyMessage);
        return;
    }
    let Some(types) = &rules.types else {
        return;
    };
    let subject = subject.unwrap_or_default();
    if commit.merge || is_revert(subject, written) {
        return;
    }
    let subject_owned = || subject.to_owned();
    if ["fixup!", "squash!", "amend!"]
        .iter()
        .any(|start| subject.starts_with(start))
    {
        if commit.stage == Stage::Push {
            broken.push(Broken::Unsquashed {
                subject: subject_owned(),
            });
        }
    } else if !is_formatted(subject, types) {
        broken.push(Broken::Format {
            subject: subject_owned(),
            types: types.clone(),
        });
    }
}

/// El mensaje que escribe `git revert`, también al revertir un revert.
fn is_revert(subject: &str, message: &str) -> bool {
    (subject.starts_with("Revert \"") || subject.starts_with("Reapply \""))
        && message.contains("This reverts commit ")
}

/// `tipo: descripción`, con ámbito opcional y `!`: `fix(api)!: descripción`.
fn is_formatted(subject: &str, types: &Types) -> bool {
    let Some((head, description)) = subject.split_once(": ") else {
        return false;
    };
    let head = head.strip_suffix('!').unwrap_or(head);
    let kind = match head.split_once('(') {
        Some((kind, scope)) => match scope.strip_suffix(')') {
            Some(scope) if !scope.trim().is_empty() && !scope.contains(['(', ')']) => kind,
            _ => return false,
        },
        None => head,
    };
    types.iter().any(|allowed| allowed == kind) && !description.trim().is_empty()
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU32;

    use super::super::ProtectedBranches;
    use super::*;

    fn rules() -> RuleSet {
        RuleSet {
            signature: Some(Signature::Remove),
            types: Some(["feat", "fix"].map(String::from).into_iter().collect()),
            max_files: NonZeroU32::new(20),
            protected_branches: Some(ProtectedBranches {
                main: true,
                workspace: false,
                others: ["release".to_owned()].into(),
            }),
        }
    }

    fn commit(message: &str) -> Commit<'_> {
        Commit {
            message: Some(message),
            files: 1,
            branch: Some("trabajo"),
            main_branch: Some("main"),
            ..Commit::default()
        }
    }

    fn push(message: &str) -> Commit<'_> {
        Commit {
            branch: None,
            stage: Stage::Push,
            ..commit(message)
        }
    }

    fn format(subject: &str) -> Broken {
        Broken::Format {
            subject: subject.into(),
            types: rules().types.unwrap(),
        }
    }

    fn protected(branch: &str) -> Broken {
        Broken::ProtectedBranch {
            branch: branch.into(),
        }
    }

    #[test]
    fn messages_follow_the_format() {
        for message in [
            "fix: corrige el total",
            "fix(api): corrige el total",
            "feat!: cambia la respuesta",
            "feat(api)!: cambia la respuesta\n\ncuerpo libre",
        ] {
            assert_eq!(check(&commit(message), &rules()), [], "{message}");
        }
        for message in [
            "cambios varios",
            "docs: x",
            "Fix: x",
            "fix:x",
            "fix: ",
            "fix(): x",
            "fix(api: x",
            "fix (api): x",
            "Revert \"a mano\"",
        ] {
            let subject = message.trim_end();
            assert_eq!(check(&commit(message), &rules()), [format(subject)]);
        }
        assert_eq!(check(&commit(""), &RuleSet::default()), []);
    }

    #[test]
    fn git_comments_are_not_the_message_until_it_is_made() {
        let message = "\n# Escribe el mensaje\nfix: x\n# ------------------------ >8 ------------------------\ndiff\n";
        assert_eq!(check(&commit(message), &rules()), []);
        // Con `-m` Git conserva el `#`: la subida lo ve.
        let kept = "# titulo\n\nfix: x";
        assert_eq!(check(&commit(kept), &rules()), []);
        assert_eq!(check(&push(kept), &rules()), [format("# titulo")]);
    }

    #[test]
    fn too_many_files_are_rejected_at_both_stages() {
        let many = Broken::TooManyFiles { files: 21, max: 20 };
        for commit in [commit("fix: x"), push("fix: x")] {
            let at = |files| check(&Commit { files, ..commit }, &rules());
            assert_eq!(at(20), []);
            assert_eq!(at(21), std::slice::from_ref(&many));
        }
    }

    #[test]
    fn protected_branches_reject_commits() {
        let on = |branch, workspace, rules: &RuleSet| {
            let commit = Commit {
                branch: Some(branch),
                workspace,
                ..commit("fix: x")
            };
            check(&commit, rules)
        };
        assert_eq!(on("main", false, &rules()), [protected("main")]);
        assert_eq!(on("release", false, &rules()), [protected("release")]);
        assert_eq!(on("trabajo", false, &rules()), []);
        // En el repo del workspace solo su rama principal, y solo si se activa.
        assert_eq!(on("main", true, &rules()), []);
        assert_eq!(on("release", true, &rules()), []);
        let mut active = rules();
        active.protected_branches.as_mut().unwrap().workspace = true;
        assert_eq!(on("main", true, &active), [protected("main")]);
    }

    #[test]
    fn a_protected_branch_can_be_created_but_not_changed_on_the_remote() {
        let destination = |exists| Destination {
            branch: "main",
            main_branch: Some("main"),
            exists,
            workspace: false,
        };
        assert_eq!(check_destination(&destination(false), &rules()), None);
        assert_eq!(
            check_destination(&destination(true), &rules()),
            Some(protected("main"))
        );
    }

    #[test]
    fn a_merge_only_answers_for_the_branch_and_the_signature() {
        let merge = Commit {
            files: 100,
            merge: true,
            branch: Some("main"),
            ..commit("Merge branch 'otra'")
        };
        assert_eq!(check(&merge, &rules()), [protected("main")]);
        let signed = Commit {
            merge: true,
            ..push("Merge\n\nCo-Authored-By: Claude <noreply@anthropic.com>\n")
        };
        assert_eq!(check(&signed, &rules()), [Broken::Signature]);
    }

    #[test]
    fn the_first_commit_goes_anywhere_with_any_amount_of_files() {
        let first = Commit {
            files: 100,
            first: true,
            branch: Some("main"),
            ..commit("inicial")
        };
        assert_eq!(check(&first, &rules()), [format("inicial")]);
    }

    #[test]
    fn what_git_writes_for_a_revert_is_valid() {
        for message in [
            "Revert \"cambios\"\n\nThis reverts commit 1a2b.\n",
            "Reapply \"cambios\"\n\nThis reverts commit 1a2b.\n",
        ] {
            assert_eq!(check(&commit(message), &rules()), []);
            assert_eq!(check(&push(message), &rules()), []);
        }
    }

    #[test]
    fn fixups_can_be_made_but_not_pushed() {
        for subject in ["fixup! fix: x", "squash! cambios", "amend! fix: x"] {
            assert_eq!(check(&commit(subject), &rules()), []);
            let unsquashed = Broken::Unsquashed {
                subject: subject.into(),
            };
            assert_eq!(check(&push(subject), &rules()), [unsquashed]);
        }
    }

    #[test]
    fn a_signature_is_removed_at_commit_and_reported_at_push() {
        let signed = "fix: x\n\nCo-Authored-By: Claude <noreply@anthropic.com>\n";
        assert_eq!(check(&commit(signed), &rules()), []);
        assert_eq!(check(&push(signed), &rules()), [Broken::Signature]);
        assert_eq!(check(&push(signed), &RuleSet::default()), []);
    }

    #[test]
    fn a_message_with_only_signatures_asks_for_one() {
        let only = "Co-Authored-By: Claude <noreply@anthropic.com>\n# comentario\n";
        assert_eq!(check(&commit(only), &rules()), [Broken::EmptyMessage]);
    }

    #[test]
    fn without_a_message_only_the_rest_is_checked() {
        let before = Commit {
            message: None,
            branch: Some("main"),
            files: 21,
            ..commit("")
        };
        let many = Broken::TooManyFiles { files: 21, max: 20 };
        assert_eq!(check(&before, &rules()), [protected("main"), many]);
    }
}
