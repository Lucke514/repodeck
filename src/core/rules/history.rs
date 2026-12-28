//! Los commits que se hicieron en este computador desde un momento, cuáles no cumplen y cuáles se
//! pueden deshacer. Salen del `reflog` de cada repo, con sus worktrees y submódulos. Solo lee.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rust_i18n::t;

use super::check::{Broken, Commit, Stage, check};
use super::log::{self, Logged};
use super::{RuleSet, Rules};
use crate::core::git::{self, Failure};
use crate::core::workspace::Workspace;

/// Lo que se le da a todos los comandos de un repo.
const LIMIT: Duration = Duration::from_secs(60);

/// Qué impide deshacer un commit, si algo lo impide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    Undoable,
    /// Ya está en un remoto.
    Pushed,
    /// La copia no trae su rama de ningún remoto: pudo subirse sin que quede anotado.
    Unknown,
    Merge,
    /// No tiene uno anterior al cual volver.
    First,
    /// Otra rama también lo tiene: deshacerlo en una no lo saca del historial.
    Shared,
    /// Su rama no está en ninguna carpeta: los cambios no tendrían dónde quedar.
    Closed,
    /// Tiene encima otro que se queda.
    Covered,
}

/// Un commit que no cumple.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Faulty {
    /// El repo del workspace al que pertenece. Ninguno, al del workspace.
    pub member: Option<String>,
    /// Como se nombra: el repo, o la carpeta del submódulo.
    pub place: String,
    pub hash: String,
    pub subject: String,
    pub branch: String,
    pub time: u64,
    pub broken: Vec<Broken>,
    pub fate: Fate,
}

/// Los commits que se pueden deshacer en una rama, y adónde vuelve.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cut {
    pub member: Option<String>,
    pub place: String,
    /// Donde la rama está abierta.
    pub dir: PathBuf,
    pub branch: String,
    /// El commit en que está.
    pub tip: String,
    /// El que queda.
    pub base: String,
    /// Los que salen, del último al primero.
    pub commits: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Checked {
    pub commits: Vec<Faulty>,
    pub cuts: Vec<Cut>,
    /// Lo que no se pudo revisar, y por qué.
    pub unread: Vec<(String, String)>,
}

impl Checked {
    pub fn is_clean(&self) -> bool {
        self.commits.is_empty() && self.unread.is_empty()
    }
}

/// Revisa lo hecho desde `since`, en segundos desde 1970, en el repo del workspace y en los suyos.
/// Donde no hay reglas no se revisa nada.
pub fn review(workspace: &Workspace, rules: &Rules, since: u64) -> Checked {
    let mut found = Checked::default();
    let own = (None, workspace.root.clone(), rules.shared.clone());
    let members = workspace.repos.iter().map(|repo| {
        let rules = rules.for_repo(&repo.name);
        (Some(repo.name.clone()), workspace.path_of(repo), rules)
    });
    let mut seen = HashSet::new();
    // Primero los repos: uno que es submódulo del workspace se revisa con sus reglas.
    for (member, path, rules) in members.chain(std::iter::once(own)) {
        // Sin `.git`, Git leería el repo que contiene la carpeta.
        if !path.join(".git").exists() {
            continue;
        }
        if rules == RuleSet::default() {
            // Tampoco se revisa como submódulo del workspace.
            seen.extend(common_dir(&Repo::new(&path)).ok());
            continue;
        }
        let owner = Owner {
            workspace,
            member,
            rules,
            since,
        };
        owner.review(path, &mut seen, &mut found);
    }
    found
}

/// Lo que no cumple un commit, y las ramas que lo tienen.
type Breaks = (Vec<Broken>, Vec<String>);

/// Un repo del workspace y lo que rige en él, también en sus submódulos.
struct Owner<'a> {
    workspace: &'a Workspace,
    member: Option<String>,
    rules: RuleSet,
    since: u64,
}

impl Owner<'_> {
    fn place(&self, path: &Path) -> String {
        let main = match &self.member {
            Some(name) => self.workspace.root.join(name),
            None => self.workspace.root.clone(),
        };
        match path.strip_prefix(&self.workspace.root) {
            Ok(inside) if path != main => inside.display().to_string(),
            _ => self.member.clone().unwrap_or_else(|| self.workspace.name()),
        }
    }

    fn review(&self, path: PathBuf, seen: &mut HashSet<PathBuf>, found: &mut Checked) {
        let repo = Repo::new(&path);
        let place = self.place(&path);
        // Los worktrees de un repo comparten su carpeta de Git: se revisa una vez.
        match common_dir(&repo) {
            Ok(common) if !seen.insert(common.clone()) => return,
            Ok(_) => {}
            Err(err) => return found.unread.push((place, say(err))),
        }
        if let Err(err) = self.commits(&repo, &place, found) {
            found.unread.push((place.clone(), say(err)));
        }
        match repo.submodules() {
            Ok(submodules) => {
                for path in submodules {
                    self.review(path, seen, found);
                }
            }
            Err(err) => found.unread.push((place, say(err))),
        }
    }

    fn commits(&self, repo: &Repo, place: &str, found: &mut Checked) -> Result<(), Failure> {
        let reflog = repo.text(&[
            "log",
            "-g",
            "--all",
            "--date=unix",
            "--no-show-signature",
            "--format=%H%x09%gD%x09%gs",
        ])?;
        let created = created(&reflog, self.since);
        if created.is_empty() {
            // Sin registro no se puede saber qué se hizo: no es lo mismo que cumplir.
            let kept = repo.line(&["config", "--get", "core.logAllRefUpdates"]);
            if kept.is_ok_and(|kept| kept.eq_ignore_ascii_case("false")) {
                return Err(Failure::Git(t!("commits.no_reflog").into_owned()));
            }
            return Ok(());
        }
        let since = format!("--since=@{}", self.since);
        let mut args = log::LOG.to_vec();
        args.extend([since.as_str(), "--branches", "--"]);
        let read = repo.git(&args)?;
        let unpushed = repo.text(&[
            log::AS_STORED,
            "rev-list",
            &since,
            "--branches",
            "--not",
            "--remotes",
            "--",
        ])?;
        let unpushed: HashSet<_> = unpushed.lines().collect();
        let main = match &self.rules.protected_branches {
            Some(_) => log::main_branch(&repo.text(&log::MAIN_REFS)?, "origin"),
            None => None,
        };
        let format = "--format=%(refname)%00%(objectname)%00%(worktreepath)";
        let branches = repo.text(&["for-each-ref", format, "refs/heads"])?;
        let head = repo.line(&["symbolic-ref", "--quiet", "HEAD"]).ok();
        let has_remotes = !repo.text(&["remote"])?.is_empty();
        // Sin ninguno, Git termina con error.
        let fetches = repo.text(&["config", "--get-regexp", r"^remote\..*\.fetch$"]);
        let fetches = fetches.unwrap_or_default();
        let logged = log::parse(&read);
        let mut roots = String::new();
        if logged.iter().any(|commit| commit.parent.is_none()) {
            roots = repo.text(&log::ROOTS)?;
        }
        let first = log::sole_root(&roots);

        // Los que se pueden deshacer, con su anterior.
        let mut undoable = HashMap::new();
        let first_of_repo = found.commits.len();
        for commit in logged {
            let Some(made_on) = created.get(commit.hash) else {
                continue;
            };
            if commit.time < self.since {
                continue;
            }
            let is_first = first == Some(commit.hash);
            let found_broken = self.broken(repo, &commit, is_first, made_on, main.as_deref())?;
            let Some((broken, holders)) = found_broken else {
                continue;
            };
            let open = |name: &str| {
                let mut lines = branches.lines().map(|line| line.split('\0'));
                lines.any(|mut line| {
                    line.next() == Some(name) && line.nth(1).is_some_and(|dir| !dir.is_empty())
                })
            };
            let fate = if !unpushed.contains(commit.hash) {
                Fate::Pushed
            } else if has_remotes && !holders.iter().all(|name| is_fetched(&fetches, name)) {
                Fate::Unknown
            } else if commit.merge {
                Fate::Merge
            } else if commit.parent.is_none() {
                Fate::First
            } else if holders.len() > 1 {
                Fate::Shared
            } else if !holders.iter().all(|name| open(name)) {
                Fate::Closed
            } else {
                Fate::Covered
            };
            if fate == Fate::Covered
                && let Some(parent) = commit.parent
            {
                undoable.insert(commit.hash.to_owned(), parent.to_owned());
            }
            // Se nombra la rama en que está la carpeta, si es una de las que lo tienen.
            let shown = head.as_ref().filter(|head| holders.contains(head));
            let branch = shown.or(holders.first()).map_or("", |name| short(name));
            found.commits.push(Faulty {
                member: self.member.clone(),
                place: place.to_owned(),
                hash: commit.hash.to_owned(),
                subject: commit.message.lines().next().unwrap_or_default().to_owned(),
                branch: branch.to_owned(),
                time: commit.time,
                broken,
                fate,
            });
        }

        for line in branches.lines() {
            let mut fields = line.split('\0');
            let (Some(name), Some(tip), Some(dir)) = (fields.next(), fields.next(), fields.next())
            else {
                continue;
            };
            if dir.is_empty() {
                continue;
            }
            let (base, commits) = chain(tip, &undoable);
            if commits.is_empty() {
                continue;
            }
            for faulty in &mut found.commits[first_of_repo..] {
                if commits.contains(&faulty.hash) {
                    faulty.fate = Fate::Undoable;
                }
            }
            found.cuts.push(Cut {
                member: self.member.clone(),
                place: place.to_owned(),
                dir: PathBuf::from(dir),
                branch: short(name).to_owned(),
                tip: tip.to_owned(),
                base,
                commits,
            });
        }
        Ok(())
    }

    /// Lo que no cumple un commit, con las ramas que lo tienen. `made_on` son aquellas en que se
    /// sabe que se hizo: de las demás no se puede decir que estaba protegida.
    fn broken(
        &self,
        repo: &Repo,
        commit: &Logged,
        first: bool,
        made_on: &BTreeSet<String>,
        main: Option<&str>,
    ) -> Result<Option<Breaks>, Failure> {
        let made = Commit {
            message: Some(&commit.message),
            files: commit.files,
            main_branch: main,
            merge: commit.merge,
            first,
            workspace: self.member.is_none(),
            stage: Stage::Push,
            ..Commit::default()
        };
        let mut broken = check(&made, &self.rules);
        let protected: Vec<_> = made_on
            .iter()
            .filter_map(|name| {
                let on = Commit {
                    branch: Some(short(name)),
                    ..made
                };
                let on = check(&on, &self.rules);
                (on.len() > broken.len()).then_some((name, on))
            })
            .collect();
        if broken.is_empty() && protected.is_empty() {
            return Ok(None);
        }
        let contains = format!("--contains={}", commit.hash);
        let holders = repo.text(&[
            log::AS_STORED,
            "for-each-ref",
            &contains,
            "--format=%(refname)",
            "refs/heads",
        ])?;
        let holders: Vec<_> = holders.lines().map(str::to_owned).collect();
        // Si ya se movió a otra rama, la protegida no tiene de qué quejarse.
        if let Some((_, on)) = protected
            .into_iter()
            .find(|(name, _)| holders.contains(name))
        {
            broken = on;
        }
        Ok((!broken.is_empty()).then_some((broken, holders)))
    }
}

/// Git en una carpeta, con un límite para todo lo que se le pida.
struct Repo<'a> {
    path: &'a Path,
    deadline: Instant,
}

impl<'a> Repo<'a> {
    fn new(path: &'a Path) -> Self {
        Self {
            path,
            deadline: Instant::now() + LIMIT,
        }
    }

    fn git(&self, args: &[&str]) -> Result<Vec<u8>, Failure> {
        git::run(self.path, args, self.deadline)
    }

    fn text(&self, args: &[&str]) -> Result<String, Failure> {
        Ok(String::from_utf8_lossy(&self.git(args)?).into_owned())
    }

    fn line(&self, args: &[&str]) -> Result<String, Failure> {
        Ok(self.text(args)?.trim_end().to_owned())
    }

    /// Las carpetas de los submódulos clonados, aquí y en cada worktree.
    fn submodules(&self) -> Result<Vec<PathBuf>, Failure> {
        let list = self.text(&["worktree", "list", "--porcelain", "-z"])?;
        // La primera es la carpeta principal, que en un submódulo Git nombra mal.
        let linked = list
            .split('\0')
            .filter_map(|field| field.strip_prefix("worktree "))
            .skip(1)
            .map(PathBuf::from);
        let mut found = Vec::new();
        for tree in std::iter::once(self.path.to_owned()).chain(linked) {
            if !tree.is_dir() {
                continue;
            }
            let index = git::run(&tree, &["ls-files", "-z", "--stage"], self.deadline)?;
            let links = String::from_utf8_lossy(&index);
            let paths = links.split('\0').filter_map(|entry| {
                let (mode, path) = entry.split_once('\t')?;
                mode.starts_with("160000 ").then(|| tree.join(path))
            });
            found.extend(paths.filter(|path| path.join(".git").exists()));
        }
        Ok(found)
    }
}

/// La carpeta de Git que comparten un repo y sus worktrees.
fn common_dir(repo: &Repo) -> Result<PathBuf, Failure> {
    let dir = repo
        .path
        .join(repo.line(&["rev-parse", "--git-common-dir"])?);
    Ok(dir.canonicalize().unwrap_or(dir))
}

/// Si al traer de algún remoto llega esa rama. Recibe líneas `remote.<nombre>.fetch <refspec>`.
fn is_fetched(fetches: &str, branch: &str) -> bool {
    let matches = |pattern: &str| match pattern.split_once('*') {
        Some((start, end)) => branch
            .strip_prefix(start)
            .is_some_and(|rest| rest.ends_with(end)),
        None => branch == pattern || short(branch) == pattern,
    };
    let specs: Vec<_> = fetches
        .lines()
        .filter_map(|line| line.split_once(' '))
        .collect();
    specs.iter().any(|(remote, spec)| {
        let source = spec.split_once(':').map(|(source, _)| source);
        let excluded = |(own, other): &(&str, &str)| {
            own == remote && other.strip_prefix('^').is_some_and(matches)
        };
        source.is_some_and(|source| matches(source.trim_start_matches('+')))
            && !specs.iter().any(excluded)
    })
}

fn say(failure: Failure) -> String {
    match failure {
        Failure::Silent => t!("hook.no_answer").into_owned(),
        Failure::Git(err) => err,
    }
}

fn short(branch: &str) -> &str {
    branch.strip_prefix("refs/heads/").unwrap_or(branch)
}

/// Si esa línea del `reflog` es de un commit creado aquí. Lo que solo mueve a uno que ya existía,
/// como un pull, un reset o un avance rápido, no lo es.
fn creates(message: &str) -> bool {
    let Some((action, said)) = message.split_once(": ") else {
        return false;
    };
    let brings = action.starts_with("merge") || action.starts_with("pull");
    if brings && said.starts_with("Merge made by") {
        return true;
    }
    if action.starts_with("rebase") || action.starts_with("pull") {
        let step = action.rsplit_once('(').map_or("", |(_, step)| step);
        return match step.trim_end_matches(')') {
            "pick" | "reword" | "edit" | "squash" | "fixup" | "merge" | "continue" => true,
            // Git 2.43 anota el merge que rehace junto al paso anterior.
            "reset" => said.contains("': "),
            _ => false,
        };
    }
    match action {
        "cherry-pick" => said != "fast-forward",
        "revert" | "am" => true,
        _ => action == "commit" || action.starts_with("commit ("),
    }
}

/// Los commits creados desde `since`, con las ramas en que consta que se hicieron. Recibe líneas
/// `hash\treferencia@{segundos}\tmensaje`.
fn created(reflog: &str, since: u64) -> BTreeMap<&str, BTreeSet<String>> {
    let mut created = BTreeMap::<_, BTreeSet<String>>::new();
    for line in reflog.lines() {
        let mut fields = line.splitn(3, '\t');
        let (Some(hash), Some(selector), Some(message)) =
            (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let Some((name, at)) = selector.rsplit_once("@{") else {
            continue;
        };
        let at: u64 = at.trim_end_matches('}').parse().unwrap_or(0);
        if at < since || !creates(message) {
            continue;
        }
        let branches = created.entry(hash).or_default();
        if name.starts_with("refs/heads/") {
            branches.insert(name.to_owned());
        }
    }
    created
}

/// Los que se pueden deshacer seguidos desde `tip`, y el commit que queda.
fn chain(tip: &str, undoable: &HashMap<String, String>) -> (String, Vec<String>) {
    let mut base = tip.to_owned();
    let mut commits = Vec::new();
    while let Some(parent) = undoable.get(&base) {
        commits.push(std::mem::replace(&mut base, parent.clone()));
    }
    (base, commits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_was_made_here_counts() {
        for message in [
            "commit: x",
            "commit (initial): x",
            "commit (amend): x",
            "commit (merge): Merge branch 'a'",
            "commit (cherry-pick): x",
            "cherry-pick: x",
            "revert: Revert \"x\"",
            "am: x",
            "merge a: Merge made by the 'ort' strategy.",
            "pull: Merge made by the 'ort' strategy.",
            "pull --no-rebase: Merge made by the 'ort' strategy.",
            "rebase (pick): x",
            "rebase (reword): x",
            "rebase (squash): x",
            "rebase (fixup): x",
            "rebase (merge): x",
            "rebase (continue): x",
            "rebase -i (pick): x",
            "rebase (reset): 'otra': x",
            "pull --rebase (pick): x",
        ] {
            assert!(creates(message), "{message}");
        }
        for message in [
            "clone: from /x",
            "checkout: moving from a to b",
            "reset: moving to HEAD~1",
            "pull: Fast-forward",
            "pull --rebase: Fast-forward",
            "pull --rebase (start): checkout abc",
            "pull --rebase (finish): returning to refs/heads/a",
            "merge a: Fast-forward",
            "cherry-pick: fast-forward",
            "rebase: fast-forward",
            "rebase (start): checkout main",
            "rebase (finish): returning to refs/heads/a",
            "rebase (reset): 'otra'",
            "fetch: storing head",
            "update by push",
            "branch: Created from HEAD",
        ] {
            assert!(!creates(message), "{message}");
        }
    }

    #[test]
    fn a_branch_is_known_only_where_the_commit_was_recorded() {
        let reflog = "aaa\tHEAD@{20}\trebase (pick): x\n\
                      aaa\trefs/heads/f@{21}\trebase (finish): refs/heads/f onto b\n\
                      bbb\trefs/heads/main@{20}\tcommit: y\n\
                      bbb\tHEAD@{20}\tcommit: y\n\
                      ccc\tHEAD@{9}\tcommit: de antes\n";
        let created = created(reflog, 10);
        assert_eq!(created.len(), 2);
        assert!(created["aaa"].is_empty());
        assert_eq!(created["bbb"], BTreeSet::from(["refs/heads/main".into()]));
    }

    #[test]
    fn without_rules_no_repo_is_read() {
        let dir = tempfile::tempdir().unwrap();
        // Git no puede leer esta carpeta: si se le preguntara, quedaría anotado.
        std::fs::write(dir.path().join(".git"), "roto\n").unwrap();
        let workspace = Workspace {
            root: dir.path().to_owned(),
            repos: Vec::new(),
            warning: None,
        };
        let found = review(&workspace, &Rules::default(), 0);
        assert_eq!(found, Checked::default());
        let rules = Rules {
            shared: RuleSet::proposed(),
            ..Rules::default()
        };
        assert_eq!(review(&workspace, &rules, 0).unread.len(), 1);
    }

    #[test]
    fn a_branch_is_fetched_when_some_remote_brings_it() {
        let all = "remote.origin.fetch +refs/heads/*:refs/remotes/origin/*\n";
        let one = "remote.origin.fetch +refs/heads/main:refs/remotes/origin/main\n";
        let but = format!("{all}remote.origin.fetch ^refs/heads/tmp/*\n");
        let branch = "refs/heads/tmp/x";
        assert!(is_fetched(all, branch));
        assert!(!is_fetched(one, branch) && is_fetched(one, "refs/heads/main"));
        assert!(!is_fetched(&but, branch) && is_fetched(&but, "refs/heads/x"));
        let other = format!("{but}remote.fork.fetch +refs/heads/*:refs/remotes/fork/*\n");
        assert!(is_fetched(&other, branch));
        assert!(!is_fetched("", branch));
    }

    #[test]
    fn the_chain_stops_at_what_stays() {
        let parents = |pairs: &[(&str, &str)]| {
            pairs
                .iter()
                .map(|(hash, parent)| ((*hash).to_owned(), (*parent).to_owned()))
                .collect::<HashMap<_, _>>()
        };
        let undoable = parents(&[("c", "b"), ("b", "a"), ("y", "x")]);
        let found = chain("c", &undoable);
        assert_eq!(found, ("a".into(), vec!["c".into(), "b".into()]));
        assert_eq!(chain("d", &undoable), ("d".into(), Vec::new()));
    }
}
