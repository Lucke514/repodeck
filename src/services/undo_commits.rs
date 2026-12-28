//! Revisa lo que se hizo en un workspace y deshace los commits que no cumplen sin perder sus
//! cambios. Antes de tocar una rama lo comprueba todo otra vez.

use std::path::Path;
use std::time::{Duration, Instant};

use rust_i18n::t;

use crate::core::git::{self, Failure};
use crate::core::rules::history::{self, Checked, Cut};
use crate::core::workspace::Workspace;
use crate::services::accepted_rules::{AcceptedRules, Unknown};

/// Lo que se le da a Git para mover una rama.
const LIMIT: Duration = Duration::from_secs(60);

/// Lo que está a medias cuando Git deja alguna de estas referencias, que se preguntan a Git porque
/// no siempre son archivos.
const UNFINISHED_HEADS: [&str; 3] = ["MERGE_HEAD", "CHERRY_PICK_HEAD", "REVERT_HEAD"];
/// O alguna de estas carpetas.
const UNFINISHED_DIRS: [&str; 3] = ["rebase-merge", "rebase-apply", "sequencer"];

/// Por qué no se deshizo nada en un repo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stopped {
    /// La rama ya no está como se mostró.
    Moved,
    /// Hay un merge, rebase, cherry-pick o revert sin terminar.
    Unfinished,
    /// Un agente está trabajando ahí.
    Busy,
    Git(String),
}

/// Los commits hechos desde `since` en el workspace de `root` que no cumplen las reglas aceptadas.
/// Sin reglas no se lee nada.
pub fn review(accepted: &AcceptedRules, root: &Path, since: u64) -> Checked {
    let unread = |place: String, err: String| Checked {
        unread: vec![(place, err)],
        ..Checked::default()
    };
    let name = || {
        let name = root.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    };
    let reading = match accepted.read(root) {
        Ok(reading) => reading,
        Err(err) => return unread(name(), err),
    };
    if !reading.state.has_rules() {
        return Checked::default();
    }
    let rules = match reading.state.in_force() {
        Ok(rules) => rules,
        Err(unknown) => {
            let err = match unknown {
                Unknown::Broken(mistake) => t!("commits.broken_rules", line = mistake.line),
                Unknown::Unaccepted => t!("hook.unaccepted"),
            };
            return unread(name(), err.into_owned());
        }
    };
    match Workspace::open(root) {
        Ok(workspace) => history::review(&workspace, &rules, since),
        Err(err) => unread(name(), err),
    }
}

/// Deshace lo que se mostró, repo por repo. Responde por cada uno que no se pudo.
pub fn undo(
    accepted: &AcceptedRules,
    root: &Path,
    since: u64,
    shown: &[Cut],
) -> Vec<(String, Stopped)> {
    let now = review(accepted, root, since);
    shown
        .iter()
        .filter_map(|cut| {
            let done = if now.cuts.contains(cut) {
                move_back(cut)
            } else {
                Err(Stopped::Moved)
            };
            Some((cut.place.clone(), done.err()?))
        })
        .collect()
}

/// Mueve la rama al commit anterior, como `git reset --soft`: el índice y los archivos quedan
/// como están. Git solo la mueve si sigue en el commit que se mostró.
fn move_back(cut: &Cut) -> Result<(), Stopped> {
    let deadline = Instant::now() + LIMIT;
    let run = |args: &[&str]| {
        git::run(&cut.dir, args, deadline).map_err(|failure| {
            Stopped::Git(match failure {
                Failure::Silent => t!("hook.no_answer").into_owned(),
                Failure::Git(err) => err,
            })
        })
    };
    let mut paths = vec!["rev-parse"];
    paths.extend(
        UNFINISHED_DIRS
            .iter()
            .flat_map(|name| ["--git-path", *name]),
    );
    let paths = String::from_utf8_lossy(&run(&paths)?).into_owned();
    let is_head = |name: &&str| run(&["rev-parse", "--verify", "--quiet", name]).is_ok();
    // Un conflicto de `stash pop` no deja nada de lo anterior.
    if paths.lines().any(|path| cut.dir.join(path).exists())
        || UNFINISHED_HEADS.iter().any(is_head)
        || !run(&["ls-files", "-u"])?.is_empty()
    {
        return Err(Stopped::Unfinished);
    }
    let branch = format!("refs/heads/{}", cut.branch);
    let why = format!("reset: moving to {}", cut.base);
    let args = ["update-ref", "-m", &why, &branch, &cut.base, &cut.tip];
    let Err(err) = run(&args) else {
        return Ok(());
    };
    let now = run(&["rev-parse", "--verify", &branch])?;
    if String::from_utf8_lossy(&now).trim() == cut.tip {
        Err(err)
    } else {
        Err(Stopped::Moved)
    }
}
