//! Traer cambios a un repo: consultar GitHub, unir una rama, deshacer y terminar. Usa los
//! programas de la persona, así corren sus hooks y sus credenciales, y nunca sube nada.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use rust_i18n::t;
use serde::{Deserialize, Serialize};

use crate::core::review::{self, Review};
use crate::services::tools::{Failure, Output, Tools};

/// Lo que se espera a una consulta local.
const LIMIT: Duration = Duration::from_secs(30);
/// Donde queda lo que falta por hacer de un pull, dentro de la carpeta de git del repo.
const MEMORY: &str = "repodeck-pull";

/// Lo que quedó de un pull sin terminar.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pending {
    /// La rama que se traía.
    pub from: String,
    /// El commit que se estaba uniendo. Así se sabe si el merge a medias es este.
    head: Option<String>,
    /// Donde quedaron los cambios sin commit.
    stash: Option<String>,
    /// El proyecto rechazó el commit, con este mensaje.
    pub rejected: Option<String>,
    /// Los cambios sin commit no se pudieron reponer y siguen guardados.
    pub kept: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    /// La rama y la de GitHub tienen commits distintos.
    Diverged,
    /// Quedaron archivos por resolver.
    Conflicts,
    /// El proyecto rechazó el commit.
    Rejected,
    /// Los cambios sin commit chocaron con lo que llegó y siguen guardados.
    Kept,
    Failed(String),
}

/// El merge a medias que partió RepoDeck, o los cambios que quedaron guardados.
pub fn pending(repo: &Path) -> Option<Pending> {
    let text = fs::read_to_string(memory(repo)?).ok()?;
    let pending: Pending = serde_json::from_str(&text).ok()?;
    match merge_head(repo) {
        // Un merge a medias que no es el que se anotó es de otro.
        Some(head) if pending.head.as_deref() != Some(&*head) => None,
        _ => Some(pending),
    }
}

/// Si terminó un merge fuera de la app, lo guardado todavía está por reponer.
pub fn needs_restore(repo: &Path, review: &Review) -> bool {
    pending(repo).is_some_and(|pending| !pending.kept && !review.is_stuck() && !is_busy(repo))
}

/// La persona ya leyó dónde quedaron sus cambios. Siguen en `git stash`.
pub fn dismiss(repo: &Path) {
    if let Some(path) = memory(repo) {
        let _ = fs::remove_file(path);
    }
}

/// Consulta GitHub, sin cambiar nada de lo que la persona tiene.
pub fn fetch(tools: &Tools, repo: &Path, remote: &str) -> Result<(), String> {
    // Un remoto «.» es el mismo repo.
    if remote == "." {
        return Ok(());
    }
    // Dos consultas a la vez al mismo repo chocan al guardar lo que traen.
    let turn = turn(repo);
    let _turn = turn.lock().unwrap_or_else(PoisonError::into_inner);
    git(tools, repo, &["fetch", "--quiet", "--prune", "--", remote])
        .map(drop)
        .map_err(|output| output.message())
}

/// Trae los cambios de la rama actual.
pub fn pull(tools: &Tools, repo: &Path) -> Outcome {
    let found = match review::read(repo, None, LIMIT) {
        Ok(found) => found,
        Err(err) => return Outcome::Failed(said(err)),
    };
    let (Some(remote), Some(upstream)) = (found.remote, found.upstream) else {
        return Outcome::Failed(t!("repo.no_upstream").into_owned());
    };
    if let Err(err) = fetch(tools, repo, &remote) {
        return Outcome::Failed(err);
    }
    let preview = match review::preview(repo, "@{upstream}", LIMIT) {
        Ok(preview) => preview,
        Err(err) => return Outcome::Failed(said(err)),
    };
    if preview.commits == 0 {
        return Outcome::Done;
    }
    if preview.diverged {
        return Outcome::Diverged;
    }
    merge(tools, repo, "@{upstream}", &upstream)
}

/// Une `full` a la rama actual. Lo que está sin commit sigue sin commit.
pub fn merge(tools: &Tools, repo: &Path, full: &str, name: &str) -> Outcome {
    let Some(_busy) = Busy::take(repo) else {
        return Outcome::Failed(t!("repo.busy").into_owned());
    };
    let found = match review::read(repo, None, LIMIT) {
        Ok(found) => found,
        Err(err) => return Outcome::Failed(said(err)),
    };
    // Con algo a medias no se parte otro, ni se pisa lo que quedó guardado.
    if found.is_stuck() || pending(repo).is_some_and(|pending| !pending.kept) {
        return Outcome::Failed(t!("repo.stuck_already").into_owned());
    }
    let preview = match review::preview(repo, full, LIMIT) {
        Ok(preview) => preview,
        Err(err) => return Outcome::Failed(said(err)),
    };
    let mut pending = Pending {
        from: name.to_owned(),
        ..Pending::default()
    };
    // Git no une si hay algo preparado, salvo que solo tenga que avanzar.
    if !preview.touched.is_empty() || (preview.staged && preview.diverged) {
        match stash(tools, repo, name) {
            Ok(stash) => pending.stash = stash,
            Err(err) => return Outcome::Failed(err),
        }
    }
    remember(repo, &pending);
    match git(
        tools,
        repo,
        &["merge", "--ff", "--no-edit", "--no-autostash", full],
    ) {
        Ok(_) => restore_changes(tools, repo, pending),
        Err(output) => stopped(tools, repo, pending, &output),
    }
}

/// El merge no terminó: quedó a medias, o ni siquiera partió.
fn stopped(tools: &Tools, repo: &Path, mut pending: Pending, output: &Output) -> Outcome {
    let Some(head) = merge_head(repo) else {
        let message = output.message();
        return match restore_changes(tools, repo, pending) {
            Outcome::Done => Outcome::Failed(message),
            other => other,
        };
    };
    pending.head = Some(head);
    let conflicts = review::unmerged_names(repo, LIMIT).is_ok_and(|names| !names.is_empty());
    if !conflicts {
        pending.rejected = Some(output.message());
    }
    remember(repo, &pending);
    if conflicts {
        Outcome::Conflicts
    } else {
        Outcome::Rejected
    }
}

/// Deja la rama y los cambios sin commit como antes del pull.
pub fn undo(tools: &Tools, repo: &Path) -> Outcome {
    let Some(_busy) = Busy::take(repo) else {
        return Outcome::Failed(t!("repo.busy").into_owned());
    };
    let Some(pending) = pending(repo) else {
        return Outcome::Failed(t!("repo.not_ours").into_owned());
    };
    if let Err(output) = git(tools, repo, &["merge", "--abort"]) {
        return Outcome::Failed(output.message());
    }
    restore_changes(tools, repo, pending)
}

/// Guarda el commit de un merge que ya no tiene nada por resolver.
pub fn finish(tools: &Tools, repo: &Path) -> Outcome {
    let Some(_busy) = Busy::take(repo) else {
        return Outcome::Failed(t!("repo.busy").into_owned());
    };
    let found = match review::read(repo, None, LIMIT) {
        Ok(found) => found,
        Err(err) => return Outcome::Failed(said(err)),
    };
    if found.unmerged.iter().any(|file| !file.resolved) {
        return Outcome::Conflicts;
    }
    if let Err(err) = add(tools, repo, &found) {
        return Outcome::Failed(err);
    }
    let pending = pending(repo);
    match git(tools, repo, &["commit", "--no-edit"]) {
        Ok(_) => match pending {
            Some(pending) => restore_changes(tools, repo, pending),
            None => Outcome::Done,
        },
        Err(output) => {
            let mut pending = pending.unwrap_or_default();
            pending.head = merge_head(repo);
            pending.rejected = Some(output.message());
            remember(repo, &pending);
            Outcome::Rejected
        }
    }
}

/// Da por resueltos los archivos que chocaron al reponer cambios, que siguen sin commit.
pub fn mark_resolved(tools: &Tools, repo: &Path) -> Outcome {
    let names = match review::unmerged_names(repo, LIMIT) {
        Ok(names) => names,
        Err(err) => return Outcome::Failed(said(err)),
    };
    // Sin archivos, `reset` soltaría todo lo preparado.
    if names.is_empty() {
        return Outcome::Done;
    }
    let mut args = vec!["--literal-pathspecs", "reset", "--quiet", "--"];
    let names: Vec<_> = names.iter().map(|name| name.to_string_lossy()).collect();
    args.extend(names.iter().map(|name| &**name));
    match git(tools, repo, &args) {
        Ok(_) => Outcome::Done,
        Err(output) => Outcome::Failed(output.message()),
    }
}

/// Repone lo que quedó guardado de un merge que ya terminó.
pub fn restore(tools: &Tools, repo: &Path) -> Outcome {
    let Some(_busy) = Busy::take(repo) else {
        return Outcome::Done;
    };
    let settled = review::read(repo, None, LIMIT).is_ok_and(|found| !found.is_stuck());
    match pending(repo) {
        Some(pending) if settled && !pending.kept => restore_changes(tools, repo, pending),
        _ => Outcome::Done,
    }
}

fn add(tools: &Tools, repo: &Path, found: &Review) -> Result<(), String> {
    if found.unmerged.is_empty() {
        return Ok(());
    }
    let names: Vec<_> = found
        .unmerged
        .iter()
        .map(|file| file.path.to_string_lossy())
        .collect();
    let mut args = vec!["--literal-pathspecs", "add", "--"];
    args.extend(names.iter().map(|name| &**name));
    git(tools, repo, &args)
        .map(drop)
        .map_err(|output| output.message())
}

/// Aparta los cambios sin commit y responde dónde quedaron.
fn stash(tools: &Tools, repo: &Path, name: &str) -> Result<Option<String>, String> {
    let top = || {
        let args = ["rev-parse", "--quiet", "--verify", "refs/stash"];
        let output = git(tools, repo, &args).ok()?;
        Some(output.text().trim().to_owned())
    };
    let before = top();
    let label = t!("repo.stash_name", branch = name);
    git(
        tools,
        repo,
        &["stash", "push", "--include-untracked", "--message", &label],
    )
    .map_err(|output| output.message())?;
    Ok(top().filter(|after| before.as_ref() != Some(after)))
}

/// Vuelve a poner los cambios sin commit. Si chocan, quedan guardados.
fn restore_changes(tools: &Tools, repo: &Path, mut pending: Pending) -> Outcome {
    let Some(stash) = pending.stash.clone() else {
        dismiss(repo);
        return Outcome::Done;
    };
    let apply = |index: bool| {
        let mut args = vec!["stash", "apply", "--quiet"];
        args.extend(index.then_some("--index"));
        args.push(&stash);
        git(tools, repo, &args)
    };
    // Con `--index` lo preparado vuelve preparado. Si no puede, no toca nada.
    let applied = apply(true).or_else(|output| {
        let clean = review::unmerged_names(repo, LIMIT).is_ok_and(|names| names.is_empty());
        if clean { apply(false) } else { Err(output) }
    });
    if applied.is_ok() {
        drop_stash(tools, repo, &stash);
        dismiss(repo);
        return Outcome::Done;
    }
    pending.kept = true;
    pending.head = None;
    pending.rejected = None;
    remember(repo, &pending);
    Outcome::Kept
}

/// Borra de la lista el guardado `hash`, que ya está repuesto.
fn drop_stash(tools: &Tools, repo: &Path, hash: &str) {
    let Ok(output) = git(tools, repo, &["stash", "list", "--format=%H"]) else {
        return;
    };
    if let Some(index) = output.text().lines().position(|line| line == hash) {
        let entry = format!("stash@{{{index}}}");
        let _ = git(tools, repo, &["stash", "drop", "--quiet", &entry]);
    }
}

/// Corre git en el repo. El error trae lo que escribió.
fn git(tools: &Tools, repo: &Path, args: &[&str]) -> Result<Output, Output> {
    let repo = repo.to_string_lossy();
    let mut argv = vec!["git", "-C", &repo];
    argv.extend_from_slice(args);
    let failed = |stderr: String| Output {
        stderr,
        ..Output::default()
    };
    match tools.patient().run(&argv) {
        Ok(output) if output.ok() => Ok(output),
        Ok(output) => Err(output),
        Err(Failure::Silent) => Err(failed(t!("repo.silent").into_owned())),
        Err(Failure::Shell(err)) => Err(failed(err)),
        Err(Failure::Dropped) => Err(failed(String::new())),
    }
}

impl Output {
    /// Lo que se le muestra a la persona.
    fn message(&self) -> String {
        let text = if self.stderr.is_empty() {
            self.text()
        } else {
            self.stderr.clone()
        };
        let own = |line: &&str| !line.starts_with("Not committing merge");
        let lines: Vec<_> = text.lines().filter(own).collect();
        lines.join("\n").trim().to_owned()
    }
}

fn said(failure: crate::core::git::Failure) -> String {
    match failure {
        crate::core::git::Failure::Silent => t!("repo.silent").into_owned(),
        crate::core::git::Failure::Git(err) => err,
    }
}

/// La carpeta de git del repo, que no siempre es `.git`.
fn git_dir(repo: &Path) -> Option<PathBuf> {
    let dot = repo.join(".git");
    if dot.is_dir() {
        return Some(dot);
    }
    let text = fs::read_to_string(dot).ok()?;
    let dir = text.strip_prefix("gitdir:")?.trim();
    Some(repo.join(dir))
}

fn memory(repo: &Path) -> Option<PathBuf> {
    Some(git_dir(repo)?.join(MEMORY))
}

fn merge_head(repo: &Path) -> Option<String> {
    let head = fs::read_to_string(git_dir(repo)?.join("MERGE_HEAD")).ok()?;
    Some(head.trim().to_owned())
}

fn remember(repo: &Path, pending: &Pending) {
    if let (Some(path), Ok(text)) = (memory(repo), serde_json::to_string(pending)) {
        let _ = fs::write(path, text);
    }
}

static BUSY: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);

fn busy() -> std::sync::MutexGuard<'static, Option<HashSet<PathBuf>>> {
    BUSY.lock().unwrap_or_else(PoisonError::into_inner)
}

/// El turno de cada repo para consultar su remoto.
fn turn(repo: &Path) -> Arc<Mutex<()>> {
    static TURNS: Mutex<Option<HashMap<PathBuf, Arc<Mutex<()>>>>> = Mutex::new(None);
    let mut turns = TURNS.lock().unwrap_or_else(PoisonError::into_inner);
    let turns = turns.get_or_insert_default();
    turns.entry(repo.to_owned()).or_default().clone()
}

fn is_busy(repo: &Path) -> bool {
    busy().as_ref().is_some_and(|repos| repos.contains(repo))
}

/// Mientras exista, nadie más une nada en ese repo.
struct Busy(PathBuf);

impl Busy {
    fn take(repo: &Path) -> Option<Self> {
        let is_new = busy().get_or_insert_default().insert(repo.to_owned());
        is_new.then(|| Self(repo.to_owned()))
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        if let Some(repos) = busy().as_mut() {
            repos.remove(&self.0);
        }
    }
}
