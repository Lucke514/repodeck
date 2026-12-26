//! La ventana para publicar el workspace en GitHub, y su estado en la barra lateral.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use eframe::egui::{
    self, Align, Button, ComboBox, Context, Frame, Layout, Margin, RichText, ScrollArea, Spinner,
    Stroke, Ui, vec2,
};
use rust_i18n::t;

use crate::core::git::Status;
use crate::core::i18n;
use crate::core::workspace::Repo;
use crate::services::github::{self, Account, Connection, Failure, in_background};
use crate::services::publish::{
    self, Contents, Identity, Order, Overview, Place, Refusal, Trouble,
};
use crate::services::tools::Tools;
use crate::ui::signin::{Outcome, SignIn};
use crate::ui::style::{self, Row};
use crate::ui::theme::colors;

const WIDTH: f32 = 640.0;
const ROW: f32 = 30.0;

/// Lo que pide la ventana.
pub enum Request {
    Close,
    /// Ya está en GitHub.
    Done,
    /// Abrir Claude en el workspace con este pedido.
    AskClaude(String),
}

/// Lo que se lee antes de mostrar el formulario.
struct Prepared {
    contents: Result<Contents, String>,
    identity: Option<Identity>,
    account: Result<(Account, Vec<String>), Failure>,
}

enum Progress {
    Created,
    End(Result<(), Problem>),
}

/// En qué paso se cortó.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Problem {
    Commit(Trouble),
    Create(Refusal),
    /// El repo ya existe y está conectado: falta subir.
    Push(String),
}

pub struct Publish {
    root: PathBuf,
    workspace: String,
    repos: Vec<Repo>,
    preparing: Option<Receiver<Prepared>>,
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
            preparing: None,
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
        self.preparing = Some(in_background(ctx, move || Prepared {
            contents: publish::contents(&root, &repos),
            identity: publish::identity(&root),
            account: github::account(&tools)
                .and_then(|account| Ok((account, publish::organizations(&tools)?))),
        }));
    }

    fn receive(&mut self, connection: &mut Connection) {
        if let Some(prepared) = self.preparing.as_ref().and_then(|r| r.try_recv().ok()) {
            self.preparing = None;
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

    /// Commit, repo y subida, en ese orden. Cada paso que ya se hizo no se repite.
    fn start(&mut self, ctx: &Context, tools: &Tools) {
        let Some(Prepared {
            contents: Ok(contents),
            identity,
            account: Ok((account, _)),
        }) = &self.prepared
        else {
            return;
        };
        let order = self.order(account);
        let new_identity = identity.is_none().then(|| self.identity.clone());
        let (contents, chosen) = (contents.clone(), self.chosen.clone());
        let (root, repos) = (self.root.clone(), self.repos.clone());
        self.run(ctx, tools, move |tools, sender| {
            let commit = || {
                if let Some(identity) = new_identity {
                    publish::set_identity(&root, &identity)?;
                }
                publish::commit(tools, &root, &repos, &contents, &chosen)
            };
            commit().map_err(Problem::Commit)?;
            let url = publish::create(tools, &order).map_err(Problem::Create)?;
            publish::connect(&root, &url).map_err(Problem::Push)?;
            let _ = sender.send(Progress::Created);
            publish::push(tools, &root).map_err(Problem::Push)
        });
    }

    fn push(&mut self, ctx: &Context, tools: &Tools) {
        let root = self.root.clone();
        self.run(ctx, tools, move |tools, _| {
            publish::push(tools, &root).map_err(Problem::Push)
        });
    }

    fn run(
        &mut self,
        ctx: &Context,
        tools: &Tools,
        work: impl FnOnce(&Tools, &Sender<Progress>) -> Result<(), Problem> + Send + 'static,
    ) {
        let (sender, receiver) = channel();
        let (ctx, tools) = (ctx.clone(), tools.clone());
        self.problem = None;
        self.running = Some(receiver);
        thread::spawn(move || {
            let result = work(&tools, &sender);
            let _ = sender.send(Progress::End(result));
            ctx.request_repaint();
        });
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

    fn form(&mut self, ui: &mut Ui, tools: &Tools) -> Option<Request> {
        // El formulario se desplaza entero si la ventana es baja; el pie queda siempre a la vista.
        let room = (ui.ctx().content_rect().height() - 190.0).max(120.0);
        ScrollArea::vertical().max_height(room).show(ui, |ui| {
            ui.set_width(ui.available_width() - 6.0);
            self.destination(ui);
            self.visibility(ui);
            self.signature(ui);
            self.files(ui);
        });
        let in_history = self.excluded_from_history();
        if !in_history.is_empty() {
            let names = in_history.join(", ");
            ui.colored_label(colors().warn, t!("publish.in_history", names = names));
        }
        self.show_problem(ui);

        let signed = self.has_identity() || self.identity.is_complete();
        let ready = publish::is_valid_name(self.name.trim())
            && (!self.public || self.understood)
            && signed
            && in_history.is_empty();
        let mut request = None;
        let mut start = false;
        ui.separator();
        buttons(ui, |ui| {
            let text = if self.public {
                t!("publish.submit_public")
            } else {
                t!("publish.submit_private")
            };
            start = style::primary(ui, ready, text).clicked();
            if style::secondary(ui, t!("confirm.cancel")).clicked() {
                request = Some(Request::Close);
            }
            if !in_history.is_empty() && style::secondary(ui, t!("publish.ask_claude")).clicked() {
                let names = in_history.join(", ");
                let prompt = t!("publish.claude_prompt", names = names).into_owned();
                request = Some(Request::AskClaude(prompt));
            }
        });
        if start {
            self.start(ui.ctx(), tools);
        }
        request
    }

    fn has_identity(&self) -> bool {
        self.prepared
            .as_ref()
            .is_some_and(|prepared| prepared.identity.is_some())
    }

    /// Los desmarcados que igual se publicarían, porque están en un commit.
    fn excluded_from_history(&self) -> Vec<String> {
        self.contents()
            .files
            .iter()
            .filter(|file| file.in_history && !self.chosen.contains(&file.path))
            .map(|file| file.path.clone())
            .collect()
    }

    fn contents(&self) -> &Contents {
        static NOTHING: Contents = Contents {
            files: Vec::new(),
            commits: 0,
        };
        self.prepared
            .as_ref()
            .and_then(|prepared| prepared.contents.as_ref().ok())
            .unwrap_or(&NOTHING)
    }

    fn destination(&mut self, ui: &mut Ui) {
        let Some(Prepared {
            account: Ok((account, organizations)),
            ..
        }) = &self.prepared
        else {
            return;
        };
        ui.columns(2, |columns| {
            let [left, right] = columns else { return };
            let label = left.label(style::strong(t!("publish.owner")));
            let mine = format!("{} ({})", account.login, t!("publish.profile"));
            let of = |name: &str| format!("{name} ({})", t!("publish.organization"));
            let current = self.organization.as_deref().map_or(mine.clone(), of);
            let width = left.available_width();
            let picker = ComboBox::from_id_salt("dueño")
                .width(width)
                .selected_text(style::strong(current))
                .show_ui(left, |ui| {
                    ui.selectable_value(&mut self.organization, None, mine);
                    for name in organizations {
                        ui.selectable_value(&mut self.organization, Some(name.clone()), of(name));
                    }
                });
            picker.response.labelled_by(label.id);
            let label = t!("publish.name");
            let name = style::labeled_field(right, "nombre del repo", label, &mut self.name, "");
            if std::mem::take(&mut self.focus) {
                name.request_focus();
            }
        });
        if !publish::is_valid_name(self.name.trim()) {
            ui.colored_label(colors().warn, t!("publish.name_invalid"));
        }
    }

    fn visibility(&mut self, ui: &mut Ui) {
        let mut chosen = None;
        ui.columns(2, |columns| {
            let [left, right] = columns else { return };
            for (ui, public, text, detail) in [
                (
                    left,
                    false,
                    t!("publish.private"),
                    t!("publish.private_detail"),
                ),
                (
                    right,
                    true,
                    t!("publish.public"),
                    t!("publish.public_detail"),
                ),
            ] {
                if style::option(ui, self.public == public, &text, &detail).clicked() {
                    chosen = Some(public);
                }
            }
        });
        if let Some(public) = chosen {
            self.choose_visibility(public);
        }
        if !self.public {
            return;
        }
        Frame::new()
            .stroke(Stroke::new(1.0, colors().warn))
            .corner_radius(6)
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let warning = match self.repos.len() {
                    0 => t!("publish.warning.none").into_owned(),
                    count => i18n::count("publish.warning", count),
                };
                ui.label(style::strong(warning));
                let text = style::strong(t!("publish.understood"));
                ui.checkbox(&mut self.understood, text);
            });
    }

    /// Cambiar la visibilidad siempre vuelve a pedir la confirmación.
    fn choose_visibility(&mut self, public: bool) {
        self.public = public;
        self.understood = false;
    }

    fn signature(&mut self, ui: &mut Ui) {
        if self.has_identity() {
            return;
        }
        ask_identity(ui, &mut self.identity);
    }

    fn files(&mut self, ui: &mut Ui) {
        let contents = self.contents().clone();
        ui.horizontal(|ui| {
            ui.label(style::strong(t!("publish.files")));
            let (some, all) = (self.chosen.len(), contents.files.len());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(t!("publish.files_count", some = some, all = all));
            });
        });
        let height = (ROW * contents.files.len() as f32).clamp(ROW, ROW * 6.0);
        Frame::new()
            .stroke(Stroke::new(1.0, colors().line))
            .corner_radius(6)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ScrollArea::vertical()
                    .id_salt("archivos")
                    .auto_shrink([false, false])
                    .max_height(height)
                    .show_rows(ui, ROW, contents.files.len(), |ui, range| {
                        for file in &contents.files[range] {
                            let on = self.chosen.contains(&file.path);
                            let note = if file.secret {
                                t!("publish.may_be_secret")
                            } else {
                                "".into()
                            };
                            let row = Row {
                                height: ROW,
                                on,
                                enabled: true,
                                highlight: false,
                                prefix: "",
                                text: &file.path,
                                note: &note,
                                note_color: colors().warn,
                                monospace: true,
                            };
                            let row = ui.push_id(&file.path, |ui| row.show(ui).clicked());
                            if row.inner && !self.chosen.remove(&file.path) {
                                self.chosen.insert(file.path.clone());
                            }
                        }
                    });
            });
        ui.label(t!("publish.files_detail"));
        if contents.commits > 0 {
            let text = i18n::count("publish.history", contents.commits as usize);
            ui.colored_label(colors().warn, text);
        }
    }

    fn show_problem(&mut self, ui: &mut Ui) {
        let owner = match &self.prepared {
            Some(Prepared {
                account: Ok((account, _)),
                ..
            }) => self.order(account).owner,
            _ => String::new(),
        };
        let message = match &self.problem {
            None | Some(Problem::Push(_)) => return,
            Some(Problem::Commit(Trouble::NoIdentity)) => t!("publish.no_identity").into_owned(),
            Some(Problem::Commit(Trouble::Git(err))) => {
                t!("publish.commit_failed", err = err).into_owned()
            }
            Some(Problem::Create(Refusal::NameTaken)) => {
                t!("publish.name_taken", owner = owner).into_owned()
            }
            Some(Problem::Create(Refusal::WrongVisibility)) => {
                t!("publish.wrong_visibility").into_owned()
            }
            Some(Problem::Create(Refusal::Failed(failure))) => failure.message(),
            Some(Problem::Create(Refusal::NotAllowed(err))) => {
                let what = if self.public {
                    t!("publish.not_allowed_public", owner = owner)
                } else {
                    t!("publish.not_allowed_private", owner = owner)
                };
                format!("{what}\n{err}")
            }
        };
        ui.colored_label(colors().error, message);
        let refused = matches!(&self.problem, Some(Problem::Create(Refusal::NotAllowed(_))));
        if refused && self.public && style::secondary(ui, t!("publish.make_private")).clicked() {
            self.choose_visibility(false);
            self.problem = None;
        }
    }
}

/// Nombre y correo para firmar, cuando Git no los tiene.
pub fn ask_identity(ui: &mut Ui, identity: &mut Identity) {
    ui.label(style::strong(t!("publish.sign_as")));
    ui.columns(2, |columns| {
        let [left, right] = columns else { return };
        let label = t!("publish.sign_name");
        style::labeled_field(left, "firma", label, &mut identity.name, "");
        let label = t!("publish.sign_email");
        style::labeled_field(right, "correo", label, &mut identity.email, "");
    });
    ui.label(t!("publish.sign_detail"));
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

pub fn buttons(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    let size = vec2(ui.available_width(), ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), content);
}

/// Dónde está el workspace abierto, leído en otro hilo.
#[derive(Default)]
pub struct WorkspaceState {
    overview: Option<Overview>,
    reading: Option<Receiver<Overview>>,
    /// Si es privado, y de qué repo se preguntó.
    private: Option<(String, Option<bool>)>,
    asking: Option<Receiver<Option<bool>>>,
}

/// Lo que se puede pedir desde la barra lateral.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateRequest {
    StartGit,
    Publish,
    Retry,
}

impl WorkspaceState {
    pub fn refresh(&mut self, ctx: &Context, root: &Path) {
        let root = root.to_owned();
        self.reading = Some(in_background(ctx, move || publish::overview(&root)));
    }

    pub fn poll(&mut self, ctx: &Context, tools: &Tools) {
        if let Some(private) = self.asking.as_ref().and_then(|r| r.try_recv().ok()) {
            self.asking = None;
            if let Some((_, answer)) = &mut self.private {
                *answer = private;
            }
        }
        let Some(overview) = self.reading.as_ref().and_then(|r| r.try_recv().ok()) else {
            return;
        };
        self.reading = None;
        // La visibilidad se pregunta una vez por repo: cambia muy poco y usa la red.
        if let Place::Remote {
            name,
            on_github: true,
            ..
        } = &overview.place
            && self.private.as_ref().is_none_or(|(asked, _)| asked != name)
        {
            self.private = Some((name.clone(), None));
            let (tools, name) = (tools.clone(), name.clone());
            self.asking = Some(in_background(ctx, move || {
                publish::is_private(&tools, &name)
            }));
        }
        self.overview = Some(overview);
    }

    pub fn show(&self, ui: &mut Ui) -> Option<StateRequest> {
        let Some(overview) = &self.overview else {
            // El lugar queda reservado, para que lo de abajo no se mueva al llegar la respuesta.
            let height = ui.spacing().interact_size.y;
            ui.allocate_space(vec2(ui.available_width(), height));
            return None;
        };
        let mut request = None;
        let (text, action) = match &overview.place {
            Place::NoGit => (
                t!("place.no_git").into_owned(),
                Some((t!("place.start_git"), StateRequest::StartGit)),
            ),
            Place::Local => (
                t!("place.local").into_owned(),
                Some((t!("place.publish"), StateRequest::Publish)),
            ),
            Place::Remote {
                name,
                on_github,
                pending,
            } => {
                let owner = name.split('/').next().unwrap_or_default();
                let private = self.private.as_ref().and_then(|(_, private)| *private);
                let text = match private {
                    _ if !on_github => t!("place.elsewhere"),
                    Some(true) => t!("place.private", owner = owner),
                    Some(false) => t!("place.public", owner = owner),
                    None => t!("place.on_github", owner = owner),
                };
                let retry = pending.then(|| (t!("github.retry"), StateRequest::Retry));
                (text.into_owned(), retry)
            }
        };
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some((label, what)) = action
                    && ui.add(Button::new(label).small()).clicked()
                {
                    request = Some(what);
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let label = egui::Label::new(RichText::new(text).weak()).truncate();
                    let hover = match &overview.place {
                        Place::Remote { name, .. } => name.as_str(),
                        _ => "",
                    };
                    let label = ui.add(label);
                    if !hover.is_empty() {
                        label.on_hover_text(hover);
                    }
                });
            });
        });
        if let Place::Remote { pending, .. } = overview.place {
            if pending {
                ui.colored_label(colors().warn, t!("place.pending"));
            } else if let Some(status) = &overview.status {
                changes(ui, status);
            }
        }
        request
    }
}

/// Los cambios y los commits por subir o traer, como en cada repo.
pub fn changes(ui: &mut Ui, status: &Status) {
    ui.horizontal(|ui| {
        if status.changes == 0 {
            ui.colored_label(colors().ok, t!("repo.clean"));
        } else {
            let text = i18n::count("repo.changes", status.changes);
            ui.colored_label(colors().warn, text);
        }
        if status.ahead > 0 {
            ui.label(format!("↑{}", status.ahead))
                .on_hover_text(t!("repo.ahead_hint"));
        }
        if status.behind > 0 {
            ui.label(format!("↓{}", status.behind))
                .on_hover_text(t!("repo.behind_hint"));
        }
    });
}
