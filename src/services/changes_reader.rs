//! Lee y cuenta los cambios sin commit de cada repo de un workspace, sin frenar la ventana.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::Context;

use crate::core::git::Failure;
use crate::core::review::{self, Files};
use crate::services::pool::Pool;

/// Repos que se leen a la vez.
const AT_ONCE: usize = 4;
/// Lo que se espera a un repo.
const LIMIT: Duration = Duration::from_secs(20);
/// Cada cuánto se vuelve a leer un repo mientras se pide.
pub const EVERY: Duration = Duration::from_secs(2);

/// Lo que se supo de un repo. `None` si no está clonado.
pub type Read = Result<Option<Files>, Failure>;

struct Job {
    ticket: u64,
    repo: String,
    path: PathBuf,
    wanted: Vec<PathBuf>,
}

struct Answer {
    ticket: u64,
    repo: String,
    read: Read,
    /// Cuándo se empezó a leer.
    at: Instant,
}

#[derive(Default)]
struct Repo {
    /// Lo último que se supo. Mientras se vuelve a leer, queda lo anterior.
    read: Option<Read>,
    /// Por qué falló la última vez, si lo anterior se había leído bien.
    failure: Option<Failure>,
    /// De cuándo es lo leído.
    read_at: Option<Instant>,
    /// Cambia cada vez que lo leído es distinto.
    version: u64,
    /// El número del pedido que todavía no responde.
    pending: Option<u64>,
    /// Los archivos cuyo código se pidió la última vez.
    wanted: Vec<PathBuf>,
    answered_at: Option<Instant>,
}

pub struct ChangesReader {
    pool: Pool<Job, Answer>,
    tickets: u64,
    repos: HashMap<String, Repo>,
}

impl Default for ChangesReader {
    fn default() -> Self {
        Self {
            pool: Pool::new(AT_ONCE, work),
            tickets: 0,
            repos: HashMap::new(),
        }
    }
}

impl ChangesReader {
    /// Pide un repo con el código de `wanted`, si toca: nunca mientras no responda, y después cada
    /// `EVERY`, o enseguida si hay un archivo que no se había pedido.
    pub fn ask(&mut self, ctx: &Context, repo: &str, path: PathBuf, wanted: Vec<PathBuf>) {
        let state = self.repos.entry(repo.to_owned()).or_default();
        let is_fresh = state.answered_at.is_some_and(|at| at.elapsed() < EVERY);
        let is_enough = wanted.iter().all(|file| state.wanted.contains(file));
        if state.pending.is_some() || (is_fresh && is_enough) {
            return;
        }
        self.tickets += 1;
        state.pending = Some(self.tickets);
        state.wanted.clone_from(&wanted);
        self.pool.push(
            ctx,
            Job {
                ticket: self.tickets,
                repo: repo.to_owned(),
                path,
                wanted,
            },
        );
    }

    /// Recibe lo que llegó. Responde de qué repos.
    pub fn poll(&mut self) -> Vec<String> {
        let answers: Vec<_> = self.pool.answers().collect();
        answers
            .into_iter()
            .filter_map(|answer| self.keep(answer))
            .collect()
    }

    /// Guarda la respuesta del pedido que se espera. La de un repo que se soltó no entra.
    fn keep(&mut self, answer: Answer) -> Option<String> {
        let state = self.repos.get_mut(&answer.repo)?;
        if state.pending != Some(answer.ticket) {
            return None;
        }
        state.pending = None;
        state.answered_at = Some(Instant::now());
        match answer.read {
            // Un fallo de paso no borra lo que se estaba viendo.
            Err(failure) if matches!(state.read, Some(Ok(Some(_)))) => {
                state.failure = Some(failure);
            }
            read => {
                state.failure = None;
                state.read_at = Some(answer.at);
                if state.read.as_ref() != Some(&read) {
                    state.read = Some(read);
                    state.version += 1;
                }
            }
        }
        Some(answer.repo)
    }

    /// Suelta los repos que ya no son del workspace.
    pub fn retain(&mut self, is_member: impl Fn(&str) -> bool) {
        self.repos.retain(|name, _| is_member(name));
    }

    pub fn read(&self, repo: &str) -> Option<&Read> {
        self.repos.get(repo)?.read.as_ref()
    }

    /// Por qué no se pudo leer la última vez.
    pub fn failure(&self, repo: &str) -> Option<&Failure> {
        let state = self.repos.get(repo)?;
        let first = state.read.as_ref().and_then(|read| read.as_ref().err());
        state.failure.as_ref().or(first)
    }

    /// Cuántos archivos tienen cambios según lo último leído bien, y de cuándo es.
    pub fn count(&self, repo: &str) -> Option<(usize, Instant)> {
        let state = self.repos.get(repo)?;
        let files = match state.read.as_ref()? {
            Ok(files) => files.as_ref().map_or(0, |files| files.review.files.len()),
            Err(_) => return None,
        };
        Some((files, state.read_at?))
    }

    pub fn version(&self, repo: &str) -> u64 {
        self.repos.get(repo).map_or(0, |state| state.version)
    }
}

fn work(job: Job) -> (Answer, Vec<Job>) {
    let Job {
        ticket,
        repo,
        path,
        wanted,
    } = job;
    let at = Instant::now();
    let read = if path.join(".git").exists() {
        review::read_files(&path, &wanted, LIMIT).map(Some)
    } else {
        Ok(None)
    };
    let answer = Answer {
        ticket,
        repo,
        read,
        at,
    };
    (answer, Vec::new())
}

/// El último número de archivos sin commit que se supo de cada repo.
#[derive(Default)]
pub struct Tally(HashMap<String, (usize, Instant)>);

impl Tally {
    /// Anota lo contado en `at`, salvo que ya haya algo más reciente. Lo que no se pudo contar no
    /// borra lo anterior.
    pub fn keep(&mut self, repo: &str, files: Option<usize>, at: Instant) {
        let is_old = self.0.get(repo).is_some_and(|(_, known)| *known > at);
        if let Some(files) = files.filter(|_| !is_old) {
            self.0.insert(repo.to_owned(), (files, at));
        }
    }

    pub fn total<'a>(&self, repos: impl Iterator<Item = &'a str>) -> usize {
        repos
            .filter_map(|repo| self.0.get(repo))
            .map(|(files, _)| files)
            .sum()
    }
}

/// Lo que se contó de un repo.
pub struct Counted {
    pub repo: String,
    /// Nada, si Git falló o no respondió.
    pub files: Option<usize>,
    pub at: Instant,
}

/// Cuenta los archivos de varios repos a la vez, sin que nada lo espere.
pub struct Counter {
    pool: Pool<(String, PathBuf), Counted>,
    pending: HashSet<String>,
}

impl Default for Counter {
    fn default() -> Self {
        Self {
            pool: Pool::new(AT_ONCE, count),
            pending: HashSet::new(),
        }
    }
}

impl Counter {
    /// Pide contar un repo, salvo que todavía no responda.
    pub fn ask(&mut self, ctx: &Context, repo: &str, path: PathBuf) {
        if self.pending.insert(repo.to_owned()) {
            self.pool.push(ctx, (repo.to_owned(), path));
        }
    }

    pub fn poll(&mut self) -> Vec<Counted> {
        let counted: Vec<_> = self.pool.answers().collect();
        for one in &counted {
            self.pending.remove(&one.repo);
        }
        counted
    }
}

fn count((repo, path): (String, PathBuf)) -> (Counted, Vec<(String, PathBuf)>) {
    let at = Instant::now();
    let files = review::count(&path, LIMIT).ok();
    (Counted { repo, files, at }, Vec::new())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::process::Command;

    use super::*;
    use crate::core::review::Content;

    fn repo(dir: &Path) {
        fs::create_dir(dir).unwrap();
        let git = |args: &[&str]| {
            let ran = Command::new("git").arg("-C").arg(dir).args(args).status();
            assert!(ran.unwrap().success());
        };
        git(&["init", "-q"]);
        fs::write(dir.join("a.txt"), "uno\n").unwrap();
        fs::write(dir.join("b.txt"), "dos\n").unwrap();
    }

    fn wait(reader: &mut ChangesReader, mut count: usize) {
        let start = Instant::now();
        while count > 0 {
            assert!(start.elapsed() < Duration::from_secs(20), "no respondió");
            std::thread::sleep(Duration::from_millis(10));
            count = count.saturating_sub(reader.poll().len());
        }
    }

    fn files<'a>(reader: &'a ChangesReader, repo: &str) -> &'a Files {
        match reader.read(repo) {
            Some(Ok(Some(files))) => files,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn each_repo_answers_for_itself_and_only_the_wanted_code_is_read() {
        let dir = tempfile::tempdir().unwrap();
        repo(&dir.path().join("api"));
        repo(&dir.path().join("roto"));
        fs::write(dir.path().join("roto/.git/index"), "basura").unwrap();
        let mut reader = ChangesReader::default();
        let ctx = Context::default();
        let ask = |reader: &mut ChangesReader, name: &str, wanted: &[&str]| {
            let wanted = wanted.iter().map(PathBuf::from).collect();
            reader.ask(&ctx, name, dir.path().join(name), wanted);
        };
        for name in ["api", "roto", "sin-clonar"] {
            ask(&mut reader, name, &[]);
        }
        wait(&mut reader, 3);
        assert!(matches!(reader.read("roto"), Some(Err(Failure::Git(_)))));
        assert_eq!(reader.read("sin-clonar"), Some(&Ok(None)));
        let api = files(&reader, "api");
        assert_eq!(api.review.files.len(), 2);
        assert!(api.contents.is_empty());

        // Recién leído, no se vuelve a pedir; por un archivo que falta, sí, y queda lo anterior.
        ask(&mut reader, "api", &[]);
        assert_eq!(reader.repos["api"].pending, None);
        ask(&mut reader, "api", &["b.txt"]);
        assert!(reader.repos["api"].pending.is_some());
        assert_eq!(files(&reader, "api").review.files.len(), 2);
        wait(&mut reader, 1);
        let contents = &files(&reader, "api").contents;
        assert_eq!(contents.len(), 1);
        assert!(matches!(contents[Path::new("b.txt")], Content::Rows(_)));
    }

    #[test]
    fn a_passing_failure_keeps_what_was_read_and_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let api = dir.path().join("api");
        repo(&api);
        let mut reader = ChangesReader::default();
        let ctx = Context::default();
        reader.ask(&ctx, "api", api.clone(), vec!["a.txt".into()]);
        wait(&mut reader, 1);
        let (before, version) = (files(&reader, "api").clone(), reader.version("api"));
        assert_eq!(reader.count("api").map(|it| it.0), Some(2));

        fs::write(api.join(".git/index"), "basura").unwrap();
        reader.ask(&ctx, "api", api.clone(), vec!["b.txt".into()]);
        wait(&mut reader, 1);
        assert_eq!(files(&reader, "api"), &before);
        assert_eq!(reader.version("api"), version);
        assert!(matches!(reader.failure("api"), Some(Failure::Git(_))));

        fs::remove_file(api.join(".git/index")).unwrap();
        reader.ask(&ctx, "api", api, vec!["a.txt".into(), "b.txt".into()]);
        wait(&mut reader, 1);
        assert_eq!(reader.failure("api"), None);
        assert_eq!(files(&reader, "api").contents.len(), 2);
    }

    #[test]
    fn the_total_keeps_the_latest_known_count_of_each_repo() {
        let mut tally = Tally::default();
        let early = Instant::now();
        let late = early + Duration::from_secs(1);
        let total = |tally: &Tally| tally.total(["api", "web"].into_iter());
        tally.keep("api", Some(2), late);
        tally.keep("web", Some(3), early);
        // Lo que no se pudo contar y lo que llega atrasado no cambian nada.
        tally.keep("web", None, late);
        tally.keep("api", Some(9), early);
        assert_eq!(total(&tally), 5);
        tally.keep("web", Some(0), late);
        assert_eq!(total(&tally), 2);
    }

    #[test]
    fn a_repo_that_cannot_be_counted_answers_without_a_number() {
        let dir = tempfile::tempdir().unwrap();
        let api = dir.path().join("api");
        repo(&api);
        fs::write(api.join(".git/index"), "basura").unwrap();
        let mut counter = Counter::default();
        counter.ask(&Context::default(), "api", api.clone());
        counter.ask(&Context::default(), "api", api);
        let start = Instant::now();
        let mut counted = Vec::new();
        while counted.is_empty() {
            assert!(start.elapsed() < Duration::from_secs(20), "no respondió");
            std::thread::sleep(Duration::from_millis(10));
            counted = counter.poll();
        }
        assert_eq!(counted.len(), 1);
        assert_eq!(counted[0].files, None);
    }

    #[test]
    fn a_repo_that_has_not_answered_is_not_asked_again_and_a_late_answer_is_dropped() {
        let mut reader = ChangesReader::default();
        let ctx = Context::default();
        let ask = |reader: &mut ChangesReader, wanted: &str| {
            reader.ask(&ctx, "api", "/no/existe".into(), vec![wanted.into()]);
        };
        ask(&mut reader, "a");
        ask(&mut reader, "b");
        assert_eq!(reader.tickets, 1);
        let late = |read| Answer {
            ticket: 1,
            repo: "api".to_owned(),
            read,
            at: Instant::now(),
        };
        // Se suelta y se vuelve a pedir: lo que responda el primer pedido ya no entra.
        reader.retain(|_| false);
        ask(&mut reader, "a");
        assert_eq!(reader.keep(late(Err(Failure::Silent))), None);
        assert_eq!(reader.read("api"), None);
        wait(&mut reader, 1);
        assert_eq!(reader.read("api"), Some(&Ok(None)));
    }
}
