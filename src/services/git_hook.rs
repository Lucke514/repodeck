//! `repodeck hook <evento>`: lo que Git llama en las terminales de un workspace. Revisa las reglas
//! aceptadas y termina con 0, sin decir nada, o con 1 y el motivo. Lo que no se pueda revisar se
//! rechaza.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rust_i18n::t;

use crate::core::git::{self, Failure};
use crate::core::i18n;
use crate::core::rules::check::{Broken, Commit, Destination, Stage, check, check_destination};
use crate::core::rules::file;
use crate::core::rules::signature::strip;
use crate::core::rules::{RuleSet, Signature};
use crate::core::workspace::Workspace;
use crate::services::accepted_rules::AcceptedRules;
use crate::services::guard::{DATA_VAR, ROOT_VAR};

/// Lo que se le da a cada comando de Git.
const GIT_TIME: Duration = Duration::from_secs(60);
/// Cuántos commits se nombran al detener una subida.
const SHOWN: usize = 10;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Event {
    PreCommit,
    PreMergeCommit,
    CommitMsg,
    PrePush,
}

/// El repo en que Git está trabajando.
enum Place {
    Workspace,
    Member(String),
}

/// Atiende un hook y entrega el código con que termina. `args` es el evento y lo que Git agrega.
pub fn run(args: &[OsString]) -> i32 {
    let data = std::env::var_os(DATA_VAR).map(AcceptedRules::new);
    let language = data.and_then(|accepted| accepted.language().ok().flatten());
    i18n::start(language.as_deref());

    let (name, rest) = match args.split_first() {
        Some((name, rest)) => (name.to_str(), rest),
        None => (None, args),
    };
    let event = match name {
        Some("pre-commit") => Some(Event::PreCommit),
        Some("pre-merge-commit") => Some(Event::PreMergeCommit),
        Some("commit-msg") => Some(Event::CommitMsg),
        Some("pre-push") => Some(Event::PrePush),
        _ => None,
    };
    let answer = match event {
        Some(event) => review(event, rest),
        None => Err(t!("hook.unknown_event").into_owned()),
    };
    let report = match answer {
        Ok(None) => return 0,
        Ok(Some(report)) => report,
        Err(err) => header(event, &t!("hook.cannot_check", err = err)),
    };
    // Si ni siquiera se puede escribir el motivo, el código ya rechaza.
    let _ = writeln!(io::stderr(), "{report}");
    1
}

/// La primera línea de un rechazo: qué no pasó, y por qué.
fn header(event: Option<Event>, why: &str) -> String {
    if event == Some(Event::PrePush) {
        t!("hook.push", why = why).into_owned()
    } else {
        t!("hook.commit", why = why).into_owned()
    }
}

/// El motivo del rechazo, nada si pasa, o por qué no se pudo revisar.
fn review(event: Event, args: &[OsString]) -> Result<Option<String>, String> {
    let var = |name: &str| std::env::var_os(name).ok_or_else(|| name.to_owned());
    let root = PathBuf::from(var(ROOT_VAR)?);
    let reading = AcceptedRules::new(var(DATA_VAR)?).read(&root);
    // Sin reglas en ningún repo, no hay más que mirar.
    if reading.as_ref().is_ok_and(|r| !r.state.has_rules()) {
        return Ok(None);
    }
    let Some(place) = locate(&root)? else {
        return Ok(None);
    };
    let rules = match reading?.state.in_force() {
        Ok(rules) => rules,
        Err(mistake) => {
            let file = root.join(file::PATH).display().to_string();
            let why = t!("hook.unreadable", file = file, line = mistake.line);
            return Ok(Some(header(Some(event), &why)));
        }
    };
    let workspace = matches!(place, Place::Workspace);
    let rules = match place {
        Place::Workspace => rules.shared,
        Place::Member(name) => rules.for_repo(&name),
    };
    if rules == RuleSet::default() {
        return Ok(None);
    }
    match event {
        Event::PreCommit | Event::PreMergeCommit => before_commit(event, &rules, workspace),
        Event::CommitMsg => {
            let path = args.first().ok_or("commit-msg")?;
            message(Path::new(path), &rules, workspace)
        }
        Event::PrePush => {
            let remote = args.first().and_then(|name| name.to_str()).unwrap_or("");
            push(remote, &rules, workspace)
        }
    }
}

fn run_git(args: &[&str]) -> Result<Vec<u8>, Failure> {
    // En la carpeta del hook y con sus variables: `commit -a` usa otro índice.
    git::run(Path::new("."), args, Instant::now() + GIT_TIME)
}

fn read_git(args: &[&str]) -> Result<Vec<u8>, String> {
    run_git(args).map_err(|failure| match failure {
        Failure::Silent => t!("hook.no_answer").into_owned(),
        Failure::Git(err) => err,
    })
}

/// Una sola línea de Git, o nada si responde que no.
fn ask_git(args: &[&str]) -> Option<String> {
    let output = run_git(args).ok()?;
    let line = String::from_utf8_lossy(&output).trim_end().to_owned();
    (!line.is_empty()).then_some(line)
}

fn path_of(output: &[u8]) -> &Path {
    let output = output.strip_suffix(b"\n").unwrap_or(output);
    Path::new(OsStr::from_bytes(output))
}

/// La carpeta de Git que comparten un repo y sus worktrees, leída sin llamar a Git.
fn common_dir(repo: &Path) -> Option<PathBuf> {
    let dot = repo.join(".git");
    let git = match fs::read_to_string(&dot) {
        Ok(link) => repo.join(link.strip_prefix("gitdir: ")?.trim_end()),
        Err(_) => dot,
    };
    let git = match fs::read_to_string(git.join("commondir")) {
        Ok(common) => git.join(common.trim_end()),
        Err(_) => git,
    };
    git.canonicalize().ok()
}

/// A qué repo del workspace pertenece la carpeta del hook. Un worktree es del repo cuya carpeta de
/// Git usa, y un submódulo, del que lo contiene.
fn locate(root: &Path) -> Result<Option<Place>, String> {
    let workspace = Workspace::open(root)?;
    let output = read_git(&["rev-parse", "--git-common-dir"])?;
    let common = path_of(&output);
    let common = common
        .canonicalize()
        .map_err(|err| t!("error.open", path = common.display(), err = err))?;
    let owner = |git: &Path| {
        let owns = |repo: &Path| common_dir(repo).is_some_and(|own| git.starts_with(own));
        if owns(&workspace.root) {
            return Some(Place::Workspace);
        }
        let member = workspace.repos.iter().find(|r| owns(&workspace.path_of(r)));
        member.map(|repo| Place::Member(repo.name.clone()))
    };
    if let Some(place) = owner(&common) {
        return Ok(Some(place));
    }
    // Un submódulo puede tener su carpeta de Git dentro de sí mismo.
    let output = read_git(&["rev-parse", "--show-superproject-working-tree"])?;
    if output.is_empty() {
        return Ok(None);
    }
    Ok(common_dir(path_of(&output)).and_then(|git| owner(&git)))
}

/// La rama principal: la que diga el remoto y, si no se sabe, `main` o `master`.
fn main_branch(remote: &str) -> Result<Option<String>, String> {
    let refs = read_git(&[
        "for-each-ref",
        "--format=%(refname) %(symref)",
        "refs/remotes/*/HEAD",
        "refs/remotes/*/main",
        "refs/remotes/*/master",
        "refs/heads/main",
        "refs/heads/master",
    ])?;
    let refs = String::from_utf8_lossy(&refs);
    let heads: Vec<_> = refs
        .lines()
        .filter_map(|line| {
            let (name, target) = line.split_once(' ')?;
            let prefix = name.strip_suffix("HEAD")?;
            Some((prefix, target.strip_prefix(prefix)?))
        })
        .collect();
    let of = |remote: &str| {
        let prefix = format!("refs/remotes/{remote}/");
        heads.iter().find(|(own, _)| *own == prefix)
    };
    if let Some((_, branch)) = of(remote)
        .or_else(|| of("origin"))
        .or_else(|| heads.first())
    {
        return Ok(Some((*branch).to_owned()));
    }
    let exists = |branch: &&str| {
        let end = format!("/{branch}");
        refs.lines().any(|line| line.trim_end().ends_with(&end))
    };
    Ok(["main", "master"]
        .into_iter()
        .find(exists)
        .map(str::to_owned))
}

/// `pre-commit` y `pre-merge-commit`: la rama y los archivos. El mensaje todavía no está.
fn before_commit(event: Event, rules: &RuleSet, workspace: bool) -> Result<Option<String>, String> {
    let branch = ask_git(&["symbolic-ref", "--quiet", "HEAD"]);
    let branch = branch
        .as_deref()
        .and_then(|name| name.strip_prefix("refs/heads/"));
    let files = read_git(&[
        "diff",
        "--cached",
        "--name-only",
        "-z",
        "-M",
        "--no-ext-diff",
        "--no-relative",
        "--ignore-submodules=none",
    ])?;
    let main = match &rules.protected_branches {
        Some(_) => main_branch("origin")?,
        None => None,
    };
    let commit = Commit {
        files: files.iter().filter(|&&byte| byte == 0).count(),
        branch,
        main_branch: main.as_deref(),
        merge: event == Event::PreMergeCommit || is_merging(),
        first: ask_git(&["rev-parse", "--quiet", "--verify", "HEAD"]).is_none(),
        workspace,
        ..Commit::default()
    };
    Ok(rejection(&check(&commit, rules)))
}

fn is_merging() -> bool {
    ask_git(&["rev-parse", "--quiet", "--verify", "MERGE_HEAD"]).is_some()
}

/// Al corregir un merge ya no hay `MERGE_HEAD`. Se reconoce por el título que Git le puso; si fuera
/// un commit corriente encima de un merge, lo detiene la subida.
fn amends_a_merge(message: &str) -> bool {
    let subject = message
        .lines()
        .find(|line| !line.starts_with('#') && !line.trim().is_empty());
    subject.is_some_and(|line| line.starts_with("Merge "))
        && ask_git(&["rev-parse", "--quiet", "--verify", "HEAD^2"]).is_some()
}

/// `commit-msg`: revisa el mensaje y le quita la firma.
fn message(path: &Path, rules: &RuleSet, workspace: bool) -> Result<Option<String>, String> {
    let bytes = fs::read(path).map_err(|err| t!("error.read", path = path.display(), err = err))?;
    let text = String::from_utf8_lossy(&bytes);
    let commit = Commit {
        message: Some(&text),
        merge: is_merging() || amends_a_merge(&text),
        workspace,
        ..Commit::default()
    };
    let rejected = rejection(&check(&commit, rules));
    let stripped = strip(&text);
    // Uno que no sea UTF-8 no se reescribe, para no dañarlo: la subida ve la firma.
    if rejected.is_none()
        && rules.signature == Some(Signature::Remove)
        && stripped != text
        && str::from_utf8(&bytes).is_ok()
    {
        fs::write(path, stripped.as_bytes())
            .map_err(|err| t!("error.write", path = path.display(), err = err))?;
    }
    Ok(rejected)
}

/// Lo que dice Git al no crear un commit.
fn rejection(broken: &[Broken]) -> Option<String> {
    let why = |broken: &Broken| match broken {
        Broken::EmptyMessage => t!("hook.empty"),
        Broken::Format { subject, types } => {
            let feat = types.iter().find(|kind| *kind == "feat");
            let example = feat.or_else(|| types.first());
            t!(
                "hook.format",
                subject = subject,
                types = list(types.iter()),
                kind = example.map_or("feat", String::as_str)
            )
        }
        Broken::TooManyFiles { files, max } => t!("hook.too_many", files = files, max = max),
        Broken::ProtectedBranch { branch } => t!("hook.protected", branch = branch),
        // Al hacer el commit la firma se quita y un `fixup!` se acepta.
        Broken::Signature | Broken::Unsquashed { .. } => "".into(),
    };
    let report: Vec<_> = broken
        .iter()
        .map(|broken| header(None, &why(broken)))
        .collect();
    (!report.is_empty()).then(|| report.join("\n\n"))
}

fn list<'a>(types: impl Iterator<Item = &'a String>) -> String {
    types.map(String::as_str).collect::<Vec<_>>().join(", ")
}

/// Un commit que se va a subir.
struct Outgoing<'a> {
    hash: &'a str,
    merge: bool,
    first: bool,
    message: String,
    files: usize,
}

/// Lee lo que escribe `git log -z --format=%x00%H%x00%P%x00%B --name-only`.
fn outgoing(log: &[u8]) -> Vec<Outgoing<'_>> {
    let mut fields = log.split(|&byte| byte == 0).skip(1);
    let mut commits = Vec::new();
    while let Some(hash) = fields.next() {
        let (Ok(hash), Some(parents), Some(message)) =
            (str::from_utf8(hash), fields.next(), fields.next())
        else {
            break;
        };
        // Los archivos, hasta el campo vacío con que empieza el siguiente.
        let files = fields.by_ref().take_while(|name| !name.is_empty()).count();
        commits.push(Outgoing {
            hash,
            merge: parents.contains(&b' '),
            first: parents.is_empty(),
            message: String::from_utf8_lossy(message).into_owned(),
            files,
        });
    }
    commits
}

/// `pre-push`: las ramas de destino y los commits que el remoto no tiene.
fn push(remote: &str, rules: &RuleSet, workspace: bool) -> Result<Option<String>, String> {
    let mut input = String::new();
    io::stdin()
        .read_to_string(&mut input)
        .map_err(|err| err.to_string())?;
    let zero = |hash: &str| hash.bytes().all(|byte| byte == b'0');
    let main = match &rules.protected_branches {
        Some(_) => main_branch(remote)?,
        None => None,
    };
    let mut report = Vec::new();
    let (mut tips, mut known) = (Vec::new(), Vec::new());
    for line in input.lines() {
        let fields: Vec<_> = line.split(' ').collect();
        // El nombre local puede tener espacios, como `HEAD@{1 day ago}`.
        let [.., local, target, old] = fields[..] else {
            return Err(line.to_owned());
        };
        if let Some(branch) = target.strip_prefix("refs/heads/") {
            let destination = Destination {
                branch,
                main_branch: main.as_deref(),
                exists: !zero(old),
                workspace,
            };
            if check_destination(&destination, rules).is_some() {
                report.push(if zero(local) {
                    t!("hook.protected_deletion", branch = branch).into_owned()
                } else {
                    t!("hook.protected_destination", branch = branch).into_owned()
                });
            }
        }
        if !zero(local) {
            tips.push(local);
        }
        if !zero(old) {
            known.push(old);
        }
    }
    report.extend(broken_commits(&tips, &known, rules, workspace)?);
    Ok((!report.is_empty()).then(|| {
        let title = header(Some(Event::PrePush), &t!("hook.not_followed"));
        format!("{title}\n\n{}", report.join("\n"))
    }))
}

/// Los commits de `tips` que no tienen ni los remotos conocidos ni `known`, y que no cumplen.
fn broken_commits(
    tips: &[&str],
    known: &[&str],
    rules: &RuleSet,
    workspace: bool,
) -> Result<Vec<String>, String> {
    if tips.is_empty() {
        return Ok(Vec::new());
    }
    let mut args = vec![
        "-c",
        "log.showRoot=true",
        "log",
        // El valor que tiene el remoto puede no estar en este computador.
        "--ignore-missing",
        "-z",
        "-M",
        "--name-only",
        "--diff-merges=off",
        "--no-ext-diff",
        "--no-show-signature",
        "--encoding=UTF-8",
        "--format=%x00%H%x00%P%x00%B",
    ];
    args.extend(tips);
    args.extend(["--not", "--remotes"]);
    args.extend(known);
    args.push("--");
    let log = read_git(&args)?;
    let mut lines = Vec::new();
    let mut types = None;
    let mut commits = 0;
    for commit in outgoing(&log) {
        let pushed = Commit {
            message: Some(&commit.message),
            files: commit.files,
            merge: commit.merge,
            first: commit.first,
            workspace,
            stage: Stage::Push,
            ..Commit::default()
        };
        let broken = check(&pushed, rules);
        if broken.is_empty() {
            continue;
        }
        commits += 1;
        if commits > SHOWN {
            continue;
        }
        let subject = commit.message.lines().next().unwrap_or_default();
        for broken in broken {
            let why = match broken {
                Broken::Format { types: allowed, .. } => {
                    types = Some(allowed);
                    t!("hook.line_format")
                }
                Broken::TooManyFiles { files, max } => {
                    t!("hook.line_too_many", files = files, max = max)
                }
                Broken::Signature => t!("hook.line_signature"),
                Broken::Unsquashed { .. } => t!("hook.line_unsquashed"),
                Broken::EmptyMessage => t!("hook.line_empty"),
                // Las ramas se revisan por su destino.
                Broken::ProtectedBranch { .. } => continue,
            };
            let hash = commit.hash.get(..7).unwrap_or(commit.hash);
            lines.push(
                t!(
                    "hook.commit_line",
                    hash = hash,
                    subject = subject,
                    why = why
                )
                .into_owned(),
            );
        }
    }
    if commits > SHOWN {
        lines.push(i18n::count("hook.more", commits - SHOWN));
    }
    if let Some(types) = types {
        lines.push(t!("hook.line_types", types = list(types.iter())).into_owned());
    }
    if commits > 0 {
        lines.push(t!("hook.fix").into_owned());
    }
    Ok(lines)
}
