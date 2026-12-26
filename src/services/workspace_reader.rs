//! Lee lo que muestran las tarjetas sin frenar la ventana: primero la carpeta de cada workspace y
//! después cada repo, con pocos hilos.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use eframe::egui::Context;

use crate::core::git::{self, Changes, Failure, Status};
use crate::core::workspace::{Problem, Workspace};
use crate::services::pool::Pool;

/// Repos que se leen a la vez.
const AT_ONCE: usize = 4;
/// Lo que se espera a un repo.
const LIMIT: Duration = Duration::from_secs(20);

/// Lo que se supo de un repo. `None` si no está clonado.
pub type Read = Result<Option<(Status, Changes)>, Failure>;

/// Lo último que se supo de un workspace. Mientras se vuelve a leer, queda lo anterior.
#[derive(Debug, Default)]
pub struct State {
    /// Los nombres de sus repos, o por qué no se saben. `None` hasta la primera respuesta.
    pub folder: Option<Result<Vec<String>, Problem>>,
    pub repos: HashMap<String, Read>,
}

struct Job {
    round: u64,
    root: PathBuf,
    /// Sin uno, se lee la carpeta.
    repo: Option<String>,
}

enum Found {
    Folder(Result<Vec<String>, Problem>),
    Repo(String, Read),
}

struct Answer {
    round: u64,
    root: PathBuf,
    found: Found,
}

pub struct Reader {
    pool: Pool<Job, Answer>,
    /// Cambia al volver a leer: una respuesta atrasada no pisa una nueva.
    round: u64,
    /// Los pedidos en esta vuelta.
    asked: HashSet<PathBuf>,
    states: HashMap<PathBuf, State>,
}

impl Default for Reader {
    fn default() -> Self {
        Self {
            pool: Pool::new(AT_ONCE, work),
            round: 0,
            asked: HashSet::new(),
            states: HashMap::new(),
        }
    }
}

impl Reader {
    /// Todo se vuelve a pedir, a medida que se muestra.
    pub fn reread(&mut self) {
        self.pool.clear();
        self.round += 1;
        self.asked.clear();
    }

    /// Vuelve a leer uno solo.
    pub fn retry(&mut self, root: &Path) {
        self.asked.remove(root);
        self.states.remove(root);
    }

    /// Lo pide, si no se ha pedido en esta vuelta.
    pub fn ask(&mut self, ctx: &Context, root: &Path) {
        if self.asked.insert(root.to_owned()) {
            let job = Job {
                round: self.round,
                root: root.to_owned(),
                repo: None,
            };
            self.pool.push(ctx, job);
        }
    }

    pub fn poll(&mut self) {
        for answer in self.pool.answers() {
            if answer.round == self.round {
                keep(self.states.entry(answer.root).or_default(), answer.found);
            }
        }
    }

    pub fn state(&self, root: &Path) -> Option<&State> {
        self.states.get(root)
    }
}

fn keep(state: &mut State, found: Found) {
    match found {
        Found::Folder(folder) => {
            match &folder {
                Ok(names) => state.repos.retain(|name, _| names.contains(name)),
                Err(_) => state.repos.clear(),
            }
            state.folder = Some(folder);
        }
        Found::Repo(name, read) => {
            state.repos.insert(name, read);
        }
    }
}

fn work(job: Job) -> (Answer, Vec<Job>) {
    let Job { round, root, repo } = job;
    let mut more = Vec::new();
    let found = match repo {
        Some(name) => {
            let read = git::read_changes(&root.join(&name), LIMIT);
            Found::Repo(name, read)
        }
        None => {
            let folder = Workspace::probe(&root)
                .map(|repos| repos.into_iter().map(|repo| repo.name).collect::<Vec<_>>());
            for name in folder.iter().flatten() {
                more.push(Job {
                    round,
                    root: root.clone(),
                    repo: Some(name.clone()),
                });
            }
            Found::Folder(folder)
        }
    };
    (Answer { round, root, found }, more)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_reading_keeps_what_was_known_until_the_answer_arrives() {
        let mut state = State::default();
        let names = |list: &[&str]| Ok(list.iter().map(|name| (*name).to_owned()).collect());
        keep(&mut state, Found::Folder(names(&["api", "web"])));
        keep(&mut state, Found::Repo("api".into(), Ok(None)));
        keep(&mut state, Found::Repo("web".into(), Ok(None)));

        keep(&mut state, Found::Folder(names(&["api"])));
        assert_eq!(state.repos.keys().collect::<Vec<_>>(), ["api"]);
        keep(&mut state, Found::Folder(Err(Problem::Gone)));
        assert!(state.repos.is_empty());
    }

    #[test]
    fn a_late_answer_does_not_replace_a_new_one() {
        let dir = tempfile::tempdir().unwrap();
        let mut reader = Reader::default();
        let ctx = Context::default();
        reader.ask(&ctx, dir.path());
        reader.reread();
        // La respuesta de la vuelta anterior llega igual, y se descarta.
        for _ in 0..50 {
            std::thread::sleep(Duration::from_millis(10));
            reader.poll();
        }
        assert!(reader.state(dir.path()).is_none());
        reader.ask(&ctx, dir.path());
        for _ in 0..200 {
            std::thread::sleep(Duration::from_millis(10));
            reader.poll();
            if reader.state(dir.path()).is_some() {
                break;
            }
        }
        let state = reader.state(dir.path()).expect("no respondió");
        assert_eq!(state.folder, Some(Err(Problem::NotAWorkspace)));
    }
}
