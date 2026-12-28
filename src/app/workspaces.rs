//! Abrir, crear y encontrar workspaces.

use std::path::{Path, PathBuf};

use eframe::egui::Context;
use rust_i18n::t;

use super::App;
use crate::core::place;
use crate::core::workspace::{self, Problem, Workspace};
use crate::features::home::Banner;
use crate::features::publish::creation::Pending;

impl App {
    /// Abre un workspace en su pestaña, o va a la que ya tiene.
    pub(super) fn open(&mut self, ctx: &Context, result: Result<Workspace, String>) {
        let workspace = match result {
            Ok(workspace) => workspace,
            Err(err) => {
                self.bench.error = Some(err);
                return;
            }
        };
        self.bench.error = None;
        self.banner = None;
        self.recents.remember(&workspace.root);
        // Desde aquí, un cambio de las reglas hay que aceptarlo.
        let accepted = self.environment.guard.accepted();
        let noted = accepted.open(&workspace.root);
        self.bench
            .show_workspace(ctx, workspace, &self.environment.guard);
        if let Err(err) = noted {
            self.bench.say(err);
        }
    }

    /// Pide una carpeta. La ventana parte en la de los workspaces, o en la que se diga.
    pub(super) fn ask_folder(
        &mut self,
        title: &str,
        create: bool,
        start: Option<&Path>,
    ) -> Option<PathBuf> {
        let folder = self.preferences.start_folder();
        let start = start.and_then(place::nearest).or(folder.as_deref());
        (self.environment.pick_folder)(title, create, start)
    }

    pub(super) fn use_folder(&mut self, ctx: &Context) {
        if let Some(path) = self.ask_folder(&t!("home.create_title"), true, None) {
            self.create(ctx, path);
        }
    }

    pub(super) fn open_folder(&mut self, ctx: &Context) {
        if let Some(path) = self.ask_folder(&t!("home.open"), false, None) {
            self.open_path(ctx, &path);
        }
    }

    /// Si es la carpeta que junta a los workspaces, y no uno de ellos.
    pub(super) fn is_container(&self, path: &Path) -> bool {
        let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_owned());
        !path.join(workspace::MANIFEST).exists() && real(path) == real(&self.preferences.folder())
    }

    /// Abre la carpeta o, si todavía no es un workspace, lo explica. Responde si se abrió.
    pub(super) fn open_path(&mut self, ctx: &Context, path: &Path) -> bool {
        if let Err(Problem::NotAWorkspace) = Workspace::probe(path) {
            self.not_yet(path.to_owned(), None);
            return false;
        }
        let result = Workspace::open(path);
        let opened = result.is_ok();
        if !opened {
            self.home.retry(path);
        }
        self.open(ctx, result);
        opened
    }

    fn not_yet(&mut self, path: PathBuf, moved_from: Option<PathBuf>) {
        self.bench.screen.set_front(None);
        self.bench.error = None;
        self.banner = Some(if self.is_container(&path) {
            Banner::Container {
                name: String::new(),
            }
        } else {
            Banner::NotWorkspace { path, moved_from }
        });
    }

    /// Decir dónde quedó un workspace que ya no está donde estaba.
    pub(super) fn find(&mut self, ctx: &Context, from: PathBuf) {
        let title = t!("home.find_title");
        let Some(to) = self.ask_folder(&title, false, Some(&from)) else {
            return;
        };
        match Workspace::probe(&to) {
            Err(Problem::NotAWorkspace) => self.not_yet(to, Some(from)),
            Err(_) => self.open(ctx, Workspace::open(&to)),
            Ok(_) => {
                self.banner = None;
                self.bench.error = None;
                // Como la guarda `open`, para que no quede dos veces.
                let to = to.canonicalize().unwrap_or(to);
                self.recents.relocate(&from, &to);
                self.home.retry(&to);
            }
        }
    }

    pub(super) fn create(&mut self, ctx: &Context, path: PathBuf) {
        if self.is_container(&path) {
            self.not_yet(path, None);
            return;
        }
        if self.creation.is_nested(&path, || Pending::Create) {
            return;
        }
        match Workspace::create_listing(&path) {
            Ok((workspace, created)) => {
                if let Some(from) = self.moving.take() {
                    self.recents.relocate(&from, &workspace.root);
                }
                self.commit_first(ctx, workspace.root.clone(), created);
                self.open(ctx, Ok(workspace));
            }
            Err(err) => self.bench.error = Some(err),
        }
    }

    pub(super) fn commit_first(&mut self, ctx: &Context, root: PathBuf, created: Vec<String>) {
        let tools = &self.environment.tools;
        self.creation.commit_first(ctx, tools, root, created);
    }
}
