//! La ventana para agregar repos: los de la cuenta de GitHub, marcados de una lista, o uno por url.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};

use eframe::egui::Context;

use crate::core::workspace::{NewRepo, Repo, check_folders};
use crate::services::github::{self, Connection, Failure, Listed};
use crate::services::repo_list::{self, Feed};
use crate::services::task::Task;
use crate::services::tools::Tools;
use crate::ui::signin::SignIn;

const WIDTH: f32 = 680.0;
const ROW: f32 = 38.0;
/// Lo que ocupan la ventana y sus controles alrededor de la lista.
const AROUND_LIST: f32 = 350.0;
/// El buscador, sobre la lista.
const SEARCH: f32 = 42.0;

mod view;

/// Lo que se escribe en «Por url». Vive fuera de la ventana para no perderse al cerrarla.
#[derive(Debug, Default)]
pub struct UrlForm {
    pub url: String,
    pub folder: String,
}

/// Lo que pide la ventana.
pub enum Request {
    Close,
    AddUrl,
    /// Agregar los marcados. Sin `clone`, quedan en el manifiesto para clonarlos después.
    Add {
        repos: Vec<NewRepo>,
        clone: bool,
    },
}

enum List {
    Loading(Receiver<Feed>),
    Ready,
    Failed(Failure),
}

/// Lo que pasa entre marcar y agregar.
enum Step {
    Choosing,
    /// Se comprueba si git puede clonar los privados.
    Checking(Task<bool>),
    Asking,
    Lending(Task<Result<(), Failure>>),
    /// Listo para agregar. El valor dice si después se clona.
    Settled(bool),
}

pub struct Picker {
    /// El workspace abierto, o ninguno si se va a crear uno.
    pub workspace: Option<PathBuf>,
    /// La carpeta que ya se eligió para el workspace nuevo.
    pub place: Option<PathBuf>,
    pub error: Option<String>,
    by_url: bool,
    list: List,
    repos: Vec<Listed>,
    query: String,
    marked: BTreeSet<String>,
    /// Los que necesitan otra carpeta: el motivo y la que se escribió.
    clashes: BTreeMap<String, (String, String)>,
    step: Step,
    signin: Option<SignIn>,
    help: bool,
    /// Falta poner el foco en el primer campo.
    focus: bool,
}

impl Picker {
    pub fn open(ctx: &Context, tools: &Tools, workspace: Option<PathBuf>) -> Self {
        Self {
            workspace,
            place: None,
            error: None,
            by_url: false,
            list: List::Loading(repo_list::load(ctx, tools)),
            repos: Vec::new(),
            query: String::new(),
            marked: BTreeSet::new(),
            clashes: BTreeMap::new(),
            step: Step::Choosing,
            signin: None,
            help: false,
            focus: true,
        }
    }

    fn reload(&mut self, ctx: &Context, tools: &Tools) {
        self.repos.clear();
        self.list = List::Loading(repo_list::load(ctx, tools));
        self.focus = true;
    }

    fn receive(&mut self, connection: &mut Connection) {
        while let List::Loading(receiver) = &self.list {
            match receiver.try_recv() {
                Ok(Feed::Repos(repos)) => self.repos.extend(repos),
                Ok(Feed::End(Ok(()))) => self.list = List::Ready,
                Ok(Feed::End(Err(failure))) => {
                    if failure == Failure::SignedOut {
                        connection.lost(failure.clone());
                    }
                    self.list = List::Failed(failure);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => self.list = List::Failed(Failure::Silent),
            }
        }
    }

    /// Los marcados, con la carpeta que se les puso.
    fn chosen(&self) -> Vec<(&Listed, NewRepo)> {
        self.repos
            .iter()
            .filter(|repo| self.marked.contains(&repo.full_name))
            .map(|repo| {
                let folder = self.clashes.get(&repo.full_name);
                let new = NewRepo {
                    url: repo.clone_url.clone(),
                    name: folder.map(|(_, name)| name.clone()).unwrap_or_default(),
                };
                (repo, new)
            })
            .collect()
    }

    /// Anota las carpetas que no sirven, en el orden de los repos pedidos. Responde si alguna.
    pub fn set_clashes(&mut self, reasons: &[Option<String>]) -> bool {
        let names: Vec<_> = self
            .chosen()
            .iter()
            .map(|(repo, new)| (repo.full_name.clone(), new.folder().to_owned()))
            .collect();
        let mut found = false;
        for ((full_name, folder), reason) in names.into_iter().zip(reasons) {
            match reason {
                Some(reason) => {
                    found = true;
                    let suggested = suggest(&full_name, &folder);
                    let entry = self.clashes.entry(full_name);
                    let (why, _) = entry.or_insert_with(|| (String::new(), suggested));
                    why.clone_from(reason);
                }
                None => {
                    if let Some((why, _)) = self.clashes.get_mut(&full_name) {
                        why.clear();
                    }
                }
            }
        }
        if found {
            self.step = Step::Choosing;
        }
        found
    }

    /// La persona pidió agregar: primero las carpetas, después si git puede clonar.
    fn submit(&mut self, ctx: &Context, tools: &Tools, present: &[Repo]) {
        self.error = None;
        let chosen = self.chosen();
        let new: Vec<_> = chosen.iter().map(|(_, new)| new.clone()).collect();
        let private = chosen
            .iter()
            .find(|(repo, _)| repo.private)
            .map(|(repo, _)| repo.clone_url.clone());
        let root = self.workspace.as_deref();
        if self.set_clashes(&check_folders(root, present, &new)) {
            return;
        }
        self.step = match private {
            Some(url) => {
                let tools = tools.clone();
                Step::Checking(Task::spawn(ctx, move || github::git_can_read(&tools, &url)))
            }
            None => Step::Settled(true),
        };
    }

    /// Sin la carpeta del workspace nuevo no se agrega nada, y los repos siguen marcados.
    pub fn back_to_choosing(&mut self) {
        self.step = Step::Choosing;
    }

    fn advance(&mut self) -> Option<Request> {
        match &mut self.step {
            Step::Checking(task) => {
                if let Some(can_read) = task.poll() {
                    self.step = if can_read {
                        Step::Settled(true)
                    } else {
                        Step::Asking
                    };
                }
            }
            Step::Lending(task) => {
                if let Some(result) = task.poll() {
                    self.step = match result {
                        Ok(()) => Step::Settled(true),
                        Err(failure) => {
                            self.error = Some(failure.message());
                            Step::Asking
                        }
                    };
                }
            }
            _ => {}
        }
        if let Step::Settled(clone) = self.step {
            let repos = self.chosen().into_iter().map(|(_, new)| new).collect();
            return Some(Request::Add { repos, clone });
        }
        None
    }
}

/// Una carpeta para `orga/api` cuando `api` no sirve: `api-orga`.
fn suggest(full_name: &str, folder: &str) -> String {
    let owner = full_name.split('/').next().unwrap_or_default();
    format!("{}-{owner}", folder.trim_start_matches(['.', '-']))
}
