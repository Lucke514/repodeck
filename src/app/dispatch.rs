//! Reparte las acciones: cada función atiende las suyas.

use eframe::egui::{self, Context};

use super::{App, Overlay};
use crate::features::action::{Action, Closing, NavAction};
use crate::features::publish::request;
use crate::features::publish::state::StateRequest;
use crate::features::repo::picker::Picker;
use crate::features::work::closing;
use crate::features::work::dialog::Dialog;
use crate::ui::update_view::Press;

impl App {
    pub(super) fn apply(&mut self, ctx: &Context, action: Action) {
        let Some(action) = self.bench.may_leave(action) else {
            // La persona tiene que responder antes: ya no se la lleva a otra parte.
            self.bench.awaited = None;
            return;
        };
        // Cualquier cambio de pantalla, también con un atajo, deja atrás la bandeja.
        self.bench.tray = None;
        match action {
            Action::Nav(NavAction::Close(target)) => match self.question(target) {
                Some(question) => self.bench.dialog = Some(question),
                None => self.close(ctx, target),
            },
            Action::Nav(action) => self.bench.navigate(action),
            Action::Agent(action) => {
                let conversations = &mut self.conversations;
                self.bench
                    .agent(ctx, &self.environment, conversations, action);
            }
            Action::View(action) => self.bench.view(ctx, &mut self.environment, action),
            Action::Commits(action) => self.bench.attend_commits(ctx, action),
            Action::SendFailures(id) => {
                let conversations = &mut self.conversations;
                self.bench
                    .send_failures(ctx, &self.environment, conversations, id);
            }
            Action::Checks(action) => self.bench.attend_checks(action),
            Action::SendComments(to) => {
                let conversations = &mut self.conversations;
                self.bench
                    .send_comments(ctx, &self.environment, conversations, to);
            }
            Action::CommentsLeaving(parcel) => self.bench.follow_comments(parcel),
            Action::PickRepos => self.pick_repos(ctx),
            Action::OpenSettings(opener) => self.open_settings(ctx, opener),
            Action::FocusBack(button) => self.focus_back(ctx, button),
            Action::UpdateAgent(provider, opener) => {
                self.open_settings(ctx, Some(opener));
                if let Some(Overlay::Settings(settings)) = &mut self.overlay {
                    settings.update_agent(ctx, provider);
                }
            }
            Action::Publish(request) => self.publish(ctx, request),
            Action::Update(Press::Search) => self.updater.search(),
            Action::Update(Press::Install) => self.updater.install(),
            Action::Update(Press::Restart) => {
                self.apply(ctx, Action::Nav(NavAction::Close(Closing::Update)));
            }
        }
    }

    /// Lo que hay que preguntar antes de ese cierre, si hay algo.
    pub(super) fn question(&mut self, target: Closing) -> Option<Dialog> {
        // Una actualización solo se corta al cerrar la app.
        let updating = target == Closing::App && self.updating().is_some();
        let asks = updating || closing::asks(&self.bench.desks, target);
        asks.then(|| Dialog::closing(&self.bench.desks, target, updating))
    }

    pub(super) fn close(&mut self, ctx: &Context, target: Closing) {
        match target {
            Closing::Session(id) => self.bench.close_session(id),
            Closing::Workspace(index) => {
                let closed = self.bench.close_workspace(index);
                // Lo que se estaba haciendo en él se descarta.
                if closed && !matches!(self.overlay, Some(Overlay::Settings(_))) {
                    self.overlay = None;
                }
            }
            Closing::Erase => self.erase(ctx),
            Closing::App | Closing::Update => {
                if target == Closing::Update {
                    let root = self.bench.desk().map(|desk| desk.workspace.root.clone());
                    self.reopen.request(root);
                }
                self.quitting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn pick_repos(&mut self, ctx: &Context) {
        let root = self.bench.desk().map(|desk| desk.workspace.root.clone());
        if self.connection.account().is_none() {
            self.connection.check(ctx, &self.environment.tools);
        }
        let picker = Picker::open(ctx, &self.environment.tools, root);
        self.overlay = Some(Overlay::Picker(Box::new(picker)));
    }

    fn publish(&mut self, ctx: &Context, request: StateRequest) {
        let Some(desk) = self.bench.desk() else {
            return;
        };
        if let Some(publish) = request::attend(ctx, &self.environment.tools, desk, request) {
            self.overlay = Some(Overlay::Publish(Box::new(publish)));
        }
    }
}
