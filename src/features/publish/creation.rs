//! Llevar a Git un workspace nuevo: el primer commit, la firma que falte y la carpeta que ya está
//! dentro de otro repo.

use std::path::{Path, PathBuf};

use eframe::egui::Context;
use rust_i18n::t;

use super::dialog::ask_identity;
use crate::core::workspace::NewRepo;
use crate::services::publish::{self, Identity, Trouble};
use crate::services::task::Task;
use crate::services::tools::Tools;
use crate::ui::style;

/// La carpeta, lo que se le creó y cómo terminó el commit.
pub type FirstCommit = (PathBuf, Vec<String>, Result<(), Trouble>);

/// Lo que se iba a hacer en una carpeta.
pub enum Pending {
    Create,
    AddRepos { repos: Vec<NewRepo>, clone: bool },
}

/// Falta el nombre para firmar el primer commit de un workspace nuevo.
struct Unsigned {
    root: PathBuf,
    created: Vec<String>,
    identity: Identity,
}

/// Una carpeta que está dentro de otro repo, y lo que se iba a hacer en ella.
struct Nested {
    place: PathBuf,
    outer: PathBuf,
    pending: Pending,
}

/// Lo que la persona contestó sobre una carpeta dentro de otro repo.
pub enum Answer {
    Go(PathBuf, Pending),
    Cancel,
}

#[derive(Default)]
pub struct Creation {
    committing: Task<FirstCommit>,
    unsigned: Option<Unsigned>,
    nested: Option<Nested>,
    /// La carpeta que se aceptó aunque esté dentro de otro repo.
    accepted: Option<PathBuf>,
}

impl Creation {
    /// Hay una ventana suya a la vista.
    pub fn is_asking(&self) -> bool {
        self.nested.is_some() || self.unsigned.is_some()
    }

    /// Lleva a Git un workspace nuevo, en otro hilo.
    pub fn commit_first(
        &mut self,
        ctx: &Context,
        tools: &Tools,
        root: PathBuf,
        created: Vec<String>,
    ) {
        let tools = tools.clone();
        self.committing = Task::spawn(ctx, move || {
            let result = publish::first_commit(&tools, &root, &created);
            (root, created, result)
        });
    }

    /// El primer commit, cuando termina.
    pub fn poll(&mut self) -> Option<FirstCommit> {
        self.committing.poll()
    }

    /// Git no tenía con qué firmar: se pide, con lo que se sabe de la persona.
    pub fn ask_signature(&mut self, root: PathBuf, created: Vec<String>, identity: Identity) {
        self.unsigned = Some(Unsigned {
            root,
            created,
            identity,
        });
    }

    /// Si la carpeta está dentro de otro repo, lo avisa y deja la acción esperando.
    pub fn is_nested(&mut self, place: &Path, pending: impl FnOnce() -> Pending) -> bool {
        if self.accepted.take().as_deref() == Some(place) || place.join(".git").exists() {
            return false;
        }
        let Some(outer) = publish::outer_repo(place) else {
            return false;
        };
        self.nested = Some(Nested {
            place: place.to_owned(),
            outer,
            pending: pending(),
        });
        true
    }

    /// El aviso de la carpeta dentro de otro repo.
    pub fn show_nested(&mut self, ctx: &Context) -> Option<Answer> {
        let nested = self.nested.as_ref()?;
        let mut answer = None;
        let modal = style::modal(ctx, "dentro de otro repo", 460.0, |ui| {
            style::title(ui, t!("nested.title"));
            ui.label(t!("nested.detail", path = nested.outer.display()));
            style::buttons(ui, |ui| {
                if style::primary(ui, true, t!("nested.create")).clicked() {
                    answer = Some(true);
                }
                if style::secondary(ui, t!("confirm.cancel")).clicked() {
                    answer = Some(false);
                }
            });
        });
        let go_on = answer.or(modal.should_close().then_some(false))?;
        let nested = self.nested.take()?;
        if !go_on {
            return Some(Answer::Cancel);
        }
        self.accepted = Some(nested.place.clone());
        Some(Answer::Go(nested.place, nested.pending))
    }

    /// La firma que falta. Devuelve el error si no se pudo guardar.
    pub fn show_signature(&mut self, ctx: &Context, tools: &Tools) -> Option<String> {
        let unsigned = self.unsigned.as_mut()?;
        let mut answer = None;
        let modal = style::modal(ctx, "firma del commit", 560.0, |ui| {
            ask_identity(ui, &mut unsigned.identity);
            style::buttons(ui, |ui| {
                let ready = unsigned.identity.is_complete();
                if style::primary(ui, ready, t!("publish.sign_save")).clicked() {
                    answer = Some(true);
                }
                if style::secondary(ui, t!("publish.later")).clicked() {
                    answer = Some(false);
                }
            });
        });
        let sign = answer.or(modal.should_close().then_some(false))?;
        let unsigned = self.unsigned.take()?;
        if !sign {
            return None;
        }
        match publish::set_identity(&unsigned.root, &unsigned.identity) {
            Ok(()) => {
                self.commit_first(ctx, tools, unsigned.root, unsigned.created);
                None
            }
            Err(err) => Some(err),
        }
    }
}
