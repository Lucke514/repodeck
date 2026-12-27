//! El inicio: lo que muestra y lo que se hace con lo que pide.

use std::path::Path;

use eframe::egui::{self, Context, Ui};

use super::App;
use crate::core::place;
use crate::core::provider::Provider;
use crate::features::action::{Action, AgentAction, update_notice};
use crate::features::home::{self, Banner};
use crate::services::agent::{Options, Start};
use crate::ui::theme::colors;

impl App {
    pub(super) fn show_home(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let open: Vec<&Path> = self
            .bench
            .desks
            .iter()
            .map(|desk| desk.workspace.root.as_path())
            .collect();
        let folder = self.preferences.folder();
        let contents = home::Contents {
            recents: &self.recents,
            name: &self.profile.name,
            photo: self.photo.as_ref(),
            open: &open,
            banner: self.banner.as_mut(),
            folder: &folder,
            error: self.bench.error.as_deref(),
        };
        let frame = egui::Frame::new().fill(colors().panel);
        let request = egui::CentralPanel::default()
            .frame(frame)
            .show(ui, |ui| {
                self.home.show(
                    ui,
                    contents,
                    |ui| self.preferences.language_list(ui),
                    |ui| update_notice(ui, &self.updater, actions),
                )
            })
            .inner;
        if let Some(request) = request {
            let ctx = ui.ctx().clone();
            self.answer_home(&ctx, request, actions);
            ctx.request_repaint();
        }
    }

    fn answer_home(&mut self, ctx: &Context, request: home::Request, actions: &mut Vec<Action>) {
        match request {
            home::Request::Open(path) => {
                self.open_path(ctx, &path);
            }
            home::Request::Claude(path) => {
                if self.open_path(ctx, &path)
                    && let Some(desk) = self.bench.desk()
                {
                    actions.push(Action::Agent(AgentAction::StartAgent {
                        provider: Provider::default(),
                        place: desk.place(None),
                        options: Options::default(),
                        start: Start::New(String::new()),
                    }));
                }
            }
            home::Request::Forget(path) => {
                let at = self.recents.paths().iter().position(|other| *other == path);
                self.recents.forget(&path);
                if let Some(at) = at {
                    self.home.removed(at);
                }
            }
            home::Request::Find(from) => self.find(ctx, from),
            home::Request::Convert(path) => {
                self.moving = match self.banner.take() {
                    Some(Banner::NotWorkspace { moved_from, .. }) => moved_from,
                    _ => None,
                };
                self.create(ctx, path);
            }
            home::Request::Retry(path) => self.home.retry(&path),
            home::Request::PickRepos => actions.push(Action::PickRepos),
            home::Request::UseFolder => self.use_folder(ctx),
            home::Request::OpenFolder => self.open_folder(ctx),
            home::Request::Settings(opener) => self.open_settings(ctx, Some(opener)),
            home::Request::ChooseOther => match self.banner.take() {
                Some(Banner::Container { .. }) => self.use_folder(ctx),
                Some(Banner::NotWorkspace {
                    moved_from: Some(from),
                    ..
                }) => self.find(ctx, from),
                _ => self.open_folder(ctx),
            },
            home::Request::CreateInside => {
                let Some(Banner::Container { name }) = &self.banner else {
                    return;
                };
                let path = self.preferences.folder().join(name.trim());
                if let Err(err) = place::prepare(&path.to_string_lossy()) {
                    self.bench.error = Some(err);
                    return;
                }
                self.banner = None;
                self.create(ctx, path);
            }
        }
    }
}
