//! Agregar repos, al workspace abierto o a uno que se crea con ellos.

use eframe::egui::Context;
use rust_i18n::t;

use super::{App, Overlay};
use crate::core::workspace::{NewRepo, Workspace, check_folders};
use crate::features::action::{Action, AgentAction};
use crate::features::publish::creation::Pending;
use crate::features::repo::add_url::add_url;
use crate::features::repo::picker::Picker;

impl App {
    pub(super) fn picker(&mut self) -> Option<&mut Picker> {
        match &mut self.overlay {
            Some(Overlay::Picker(picker)) => Some(picker),
            _ => None,
        }
    }

    pub(super) fn add_url(&mut self, ctx: &Context) {
        let (Some(index), Some(Overlay::Picker(picker))) = (self.bench.front(), &mut self.overlay)
        else {
            return;
        };
        let desk = &mut self.bench.desks[index];
        if add_url(ctx, desk, &mut self.url_form, picker) {
            self.overlay = None;
        }
    }

    /// Agrega los repos marcados al workspace abierto o, si no hay uno, a uno que crea.
    pub(super) fn add_repos(&mut self, ctx: &Context, repos: &[NewRepo], clone: bool) {
        let front = self.bench.front();
        let Some(Overlay::Picker(picker)) = &mut self.overlay else {
            return;
        };
        // Pase lo que pase, si la ventana sigue abierta es para corregir algo.
        picker.back_to_choosing();
        let mut target = match (&picker.workspace, front) {
            (Some(_), Some(index)) => Some(self.bench.desks[index].workspace.clone()),
            _ => None,
        };
        let created = target.is_none();
        let mut written = Vec::new();
        if target.is_none() {
            if picker.place.is_none() {
                let start = self.preferences.start_folder();
                let title = t!("home.create_title");
                picker.place = (self.environment.pick_folder)(&title, true, start.as_deref());
            }
            let Some(place) = picker.place.clone() else {
                return;
            };
            if self.is_container(&place) {
                if let Some(picker) = self.picker() {
                    picker.error = Some(t!("home.container_title").into_owned());
                    picker.place = None;
                }
                return;
            }
            let Some(Overlay::Picker(picker)) = &mut self.overlay else {
                return;
            };
            // Antes de escribir nada: la carpeta puede tener ya otras cosas.
            let present = match Workspace::repos_in(&place) {
                Ok(present) => present,
                Err(err) => {
                    picker.error = Some(err);
                    picker.place = None;
                    return;
                }
            };
            let reasons = check_folders(Some(&place), &present, repos);
            if picker.set_clashes(&reasons) {
                return;
            }
            let pending = || Pending::AddRepos {
                repos: repos.to_vec(),
                clone,
            };
            if self.creation.is_nested(&place, pending) {
                return;
            }
            let Some(picker) = self.picker() else {
                return;
            };
            match Workspace::create_listing(&place) {
                Ok((workspace, files)) => {
                    target = Some(workspace);
                    written = files;
                }
                Err(err) => {
                    picker.error = Some(err);
                    picker.place = None;
                    return;
                }
            }
        }
        let Some(picker) = self.picker() else {
            return;
        };
        let Some(mut workspace) = target else { return };
        let result = workspace.add_repos(repos);
        let root = workspace.root.clone();
        if let Err(unfinished) = result {
            let left = unfinished.left.join(", ");
            picker.error =
                Some(t!("picker.unfinished", err = unfinished.err, left = left).into_owned());
            // El workspace queda abierto con lo que se alcanzó a agregar.
            picker.workspace = Some(root.clone());
            self.show_added(ctx, workspace, created);
            if created {
                self.commit_first(ctx, root, written);
            }
            return;
        }
        self.overlay = None;
        self.show_added(ctx, workspace, created);
        if created {
            // Después de agregar los repos, para que el primer commit ya los tenga.
            self.commit_first(ctx, root, written);
        }
        if clone {
            self.apply(ctx, Action::Agent(AgentAction::Script("clone")));
        }
    }

    fn show_added(&mut self, ctx: &Context, workspace: Workspace, created: bool) {
        if created {
            self.open(ctx, Ok(workspace));
        } else if let Some(desk) = self.bench.desk() {
            desk.workspace = workspace;
            desk.error = None;
            desk.reread(ctx);
        }
    }
}
