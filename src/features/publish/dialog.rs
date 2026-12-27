//! La ventana para publicar el workspace en GitHub, y su estado en la barra lateral.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;

use eframe::egui::{Context, Spinner, Ui};
use rust_i18n::t;

use crate::core::workspace::Repo;
use crate::services::github::{self, Account, Connection, Failure};
use crate::services::publish::{self, Contents, Identity, Order};
use crate::services::publish_flow::{self, Problem, Progress, Publication};
use crate::services::task::Task;
use crate::services::tools::Tools;
use crate::ui::signin::{Outcome, SignIn};
use crate::ui::style::{self, buttons};
use crate::ui::theme::colors;

const WIDTH: f32 = 640.0;
const ROW: f32 = 30.0;

mod form;

pub use form::ask_identity;

/// Lo que pide la ventana.
pub enum Request {
    Close,
    /// Ya está en GitHub.
    Done,
    /// Abrir un agente en el workspace con este pedido.
    AskAgent(String),
}

/// Lo que se lee antes de mostrar el formulario.
struct Prepared {
    contents: Result<Contents, String>,
    identity: Option<Identity>,
    account: Result<(Account, Vec<String>), Failure>,
}

pub struct Publish {
    root: PathBuf,
    workspace: String,
    repos: Vec<Repo>,
    preparing: Task<Prepared>,
    prepared: Option<Prepared>,
    /// Los archivos marcados.
    chosen: BTreeSet<String>,
    /// Vacío es el perfil.
    organization: Option<String>,
    name: String,
    public: bool,
    understood: bool,
    identity: Identity,
    running: Option<Receiver<Progress>>,
    /// El repo ya se creó.
    created: bool,
    problem: Option<Problem>,
    signin: Option<SignIn>,
    focus: bool,
}

impl Publish {
    pub fn open(ctx: &Context, tools: &Tools, root: &Path, name: &str, repos: &[Repo]) -> Self {
        let mut publish = Self::new(root, name, repos);
        publish.prepare(ctx, tools);
        publish
    }

    /// Sigue con la subida de un repo que ya se creó.
    pub fn retry(ctx: &Context, tools: &Tools, root: &Path, name: &str) -> Self {
        let mut publish = Self::new(root, name, &[]);
        publish.created = true;
        publish.push(ctx, tools);
        publish
    }

    fn new(root: &Path, name: &str, repos: &[Repo]) -> Self {
        Self {
            root: root.to_owned(),
            workspace: name.to_owned(),
            repos: repos.to_vec(),
            preparing: Task::default(),
            prepared: None,
            chosen: BTreeSet::new(),
            organization: None,
            name: publish::suggested_name(name),
            public: false,
            understood: false,
            identity: Identity::default(),
            running: None,
            created: false,
            problem: None,
            signin: None,
            focus: true,
        }
    }

    fn prepare(&mut self, ctx: &Context, tools: &Tools) {
        let (tools, root, repos) = (tools.clone(), self.root.clone(), self.repos.clone());
        self.prepared = None;
        self.preparing = Task::spawn(ctx, move || Prepared {
            contents: publish::contents(&root, &repos),
            identity: publish::identity(&root),
            account: github::account(&tools)
                .and_then(|account| Ok((account, publish::organizations(&tools)?))),
        });
    }

    fn receive(&mut self, connection: &mut Connection) {
        if let Some(prepared) = self.preparing.poll() {
            self.focus = true;
            if let Ok(contents) = &prepared.contents {
                let safe = contents.files.iter().filter(|file| !file.secret);
                self.chosen = safe.map(|file| file.path.clone()).collect();
            }
            match (&prepared.identity, &prepared.account) {
                (Some(identity), _) => self.identity = identity.clone(),
                (None, Ok((account, _))) => {
                    self.identity = Identity {
                        name: account.display_name().to_owned(),
                        email: account.private_email(),
                    };
                }
                _ => {}
            }
            if let Err(Failure::SignedOut) = &prepared.account {
                connection.lost(Failure::SignedOut);
            }
            self.prepared = Some(prepared);
        }
        while let Some(progress) = self.running.as_ref().and_then(|r| r.try_recv().ok()) {
            match progress {
                Progress::Created => self.created = true,
                Progress::End(result) => {
                    self.running = None;
                    self.problem = result.err();
                }
            }
        }
    }

    fn order(&self, account: &Account) -> Order {
        Order {
            owner: self
                .organization
                .clone()
                .unwrap_or_else(|| account.login.clone()),
            organization: self.organization.is_some(),
            name: self.name.trim().to_owned(),
            public: self.public,
        }
    }

    fn start(&mut self, ctx: &Context, tools: &Tools) {
        let Some(Prepared {
            contents: Ok(contents),
            identity,
            account: Ok((account, _)),
        }) = &self.prepared
        else {
            return;
        };
        let publication = Publication {
            root: self.root.clone(),
            repos: self.repos.clone(),
            contents: contents.clone(),
            chosen: self.chosen.clone(),
            identity: identity.is_none().then(|| self.identity.clone()),
            order: self.order(account),
        };
        self.problem = None;
        self.running = Some(publish_flow::publish(ctx, tools, publication));
    }

    fn push(&mut self, ctx: &Context, tools: &Tools) {
        self.problem = None;
        self.running = Some(publish_flow::push(ctx, tools, self.root.clone()));
    }

    pub fn show(
        &mut self,
        ctx: &Context,
        tools: &Tools,
        connection: &mut Connection,
    ) -> Option<Request> {
        let was_running = self.running.is_some();
        self.receive(connection);
        if was_running && self.running.is_none() && self.problem.is_none() {
            return Some(Request::Done);
        }
        let mut request = None;
        let modal = style::modal(ctx, "publicar", WIDTH, |ui| {
            if let Some(signin) = &mut self.signin {
                let outcome = signin.show(ui, tools);
                if outcome != Outcome::Pending {
                    self.signin = None;
                }
                if outcome == Outcome::Done {
                    connection.check(ui.ctx(), tools);
                    if self.created {
                        self.push(ui.ctx(), tools);
                    } else {
                        self.prepare(ui.ctx(), tools);
                    }
                }
                return;
            }
            style::title(ui, t!("publish.title", name = self.workspace));
            request = self.body(ui, tools);
        });
        // Con algo en curso, cerrar escondería cómo termina.
        let busy = self.running.is_some() || self.signin.is_some();
        if request.is_none() && !busy && modal.should_close() {
            request = Some(Request::Close);
        }
        request
    }

    fn body(&mut self, ui: &mut Ui, tools: &Tools) -> Option<Request> {
        if self.running.is_some() {
            let step = if self.created {
                t!("publish.pushing")
            } else {
                t!("publish.creating")
            };
            waiting(ui, &step);
            return None;
        }
        if let Some(Problem::Push(err)) = self.problem.clone() {
            return self.pushing_failed(ui, tools, &err);
        }
        let Some(prepared) = &self.prepared else {
            waiting(ui, &t!("publish.preparing"));
            return cancel_only(ui);
        };
        let failure = match (&prepared.contents, &prepared.account) {
            (Err(err), _) => Failure::Other(err.clone()),
            (_, Err(failure)) => failure.clone(),
            _ => return self.form(ui, tools),
        };
        if failure == Failure::SignedOut {
            self.ask_to_sign_in(ui, tools)
        } else {
            style::message(ui, t!("publish.not_ready"), failure.message());
            let mut request = None;
            buttons(ui, |ui| {
                if style::primary(ui, true, t!("github.retry")).clicked() {
                    self.prepare(ui.ctx(), tools);
                }
                if style::secondary(ui, t!("confirm.cancel")).clicked() {
                    request = Some(Request::Close);
                }
            });
            request
        }
    }

    fn ask_to_sign_in(&mut self, ui: &mut Ui, tools: &Tools) -> Option<Request> {
        let mut request = None;
        style::message(
            ui,
            t!("publish.signed_out"),
            t!("publish.signed_out_detail"),
        );
        buttons(ui, |ui| {
            if style::primary(ui, true, t!("github.connect")).clicked() {
                self.signin = Some(SignIn::start(ui.ctx(), tools));
            }
            if style::secondary(ui, t!("confirm.cancel")).clicked() {
                request = Some(Request::Close);
            }
        });
        request
    }

    fn pushing_failed(&mut self, ui: &mut Ui, tools: &Tools, err: &str) -> Option<Request> {
        let mut request = None;
        style::message(
            ui,
            t!("publish.push_failed"),
            t!("publish.push_failed_detail"),
        );
        ui.colored_label(colors().error, err);
        buttons(ui, |ui| {
            if style::primary(ui, true, t!("github.retry")).clicked() {
                self.push(ui.ctx(), tools);
            }
            if style::secondary(ui, t!("publish.later")).clicked() {
                request = Some(Request::Close);
            }
        });
        request
    }
}

fn waiting(ui: &mut Ui, text: &str) {
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.add(Spinner::new().size(16.0).color(colors().accent));
        ui.label(style::strong(text));
    });
    ui.add_space(12.0);
}

fn cancel_only(ui: &mut Ui) -> Option<Request> {
    let mut request = None;
    buttons(ui, |ui| {
        if style::secondary(ui, t!("confirm.cancel")).clicked() {
            request = Some(Request::Close);
        }
    });
    request
}
