//! La vista de un repo: en qué rama está, lo que cambió sin commit, traer cambios y sus
//! conversaciones anteriores.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{self, Context, Frame, Margin, RichText, Ui};
use rust_i18n::t;

use crate::core::conversations::Conversation;
use crate::core::git::Failure;
use crate::core::provider::Provider;
use crate::core::review::{self, Review};
use crate::features::action::{Action, AgentAction};
use crate::services::agent::{Options, Place, Start};
use crate::services::pull::{self, Outcome, Pending};
use crate::services::task::Task;
use crate::services::tools::Tools;
use crate::ui::icons::Icon;
use crate::ui::style;
use crate::ui::theme::colors;

mod branches;
pub(crate) mod changes;
mod header;
mod history;
mod notices;
mod text;

/// Cada cuánto se vuelve a leer el repo mientras está a la vista.
const EVERY: Duration = Duration::from_secs(2);
/// Lo que se espera a git para leer.
const LIMIT: Duration = Duration::from_secs(20);

/// Un agente que trabaja en este repo.
pub struct Agent {
    pub id: u64,
    pub title: String,
    pub detail: String,
    pub icon: Icon,
}

/// Lo de fuera que la vista muestra o usa.
pub struct Host<'a> {
    pub tools: &'a Tools,
    /// Dónde trabaja un agente de este repo.
    pub place: Place,
    pub url: &'a str,
    pub agents: Vec<Agent>,
    /// Hay un agente que puede estar tocando los archivos del repo.
    pub is_worked_on: bool,
    pub conversations: Vec<&'a Conversation>,
}

/// Algo que cambia el repo o consulta GitHub.
#[derive(Clone, Debug)]
enum Operation {
    Pull,
    Merge { full: String, name: String },
    Undo,
    Finish,
    MarkResolved,
    Restore,
}

impl Operation {
    fn is_pull(&self) -> bool {
        matches!(self, Self::Pull | Self::Merge { .. })
    }
}

struct Snapshot {
    review: Result<Review, Failure>,
    pending: Option<Pending>,
    needs_restore: bool,
}

#[derive(Default)]
pub struct RepoView {
    path: PathBuf,
    review: Option<Result<Review, Failure>>,
    pending: Option<Pending>,
    needs_restore: bool,
    reading: Task<Snapshot>,
    read_at: Option<Instant>,
    selected: Option<PathBuf>,
    /// Lo que está en marcha: si trae cambios, y cómo terminó.
    running: Task<(bool, Outcome)>,
    /// Lo que está en marcha trae cambios.
    pulling: bool,
    /// Lo último que se intentó y falló: el título y el motivo.
    failure: Option<(String, String)>,
    /// Lo que espera a que la persona confirme: deshacer el pull, o traer cambios con un agente
    /// trabajando.
    confirm: Option<Operation>,
    /// Al abrirse la confirmación de deshacer, el teclado parte en «Cancelar».
    focus_cancel: bool,
    branches: Option<branches::Popup>,
    history: Option<history::History>,
    /// Se pidió traer cambios desde fuera de la vista, y todavía no se hace.
    pull_asked: bool,
    /// La rama y la de GitHub se separaron: hay que ofrecer unirlas.
    offer_merge: bool,
    /// El botón de las ramas recupera el teclado.
    refocus_branches: bool,
    /// Algo pudo cambiar el estado del repo.
    changed: bool,
}

impl RepoView {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            ..Self::default()
        }
    }

    /// Al entrar desde la barra lateral se ven los cambios.
    pub fn enter(&mut self) {
        self.history = None;
        self.branches = None;
        self.confirm = None;
        self.read_at = None;
        self.pull_asked = false;
    }

    /// Cuando lea de nuevo el repo, hace lo mismo que su botón «Pull», si el botón se puede usar.
    pub fn ask_to_pull(&mut self) {
        // Lo leído antes puede no ser cierto ya. Con algo en marcha el botón no se puede usar.
        if !self.running.is_running() {
            self.review = None;
            self.reading = Task::default();
        }
        self.pull_asked = true;
    }

    /// Recibe lo que terminó en otros hilos. Responde si el estado del repo pudo cambiar.
    pub fn poll(&mut self) -> bool {
        if let Some((pulling, outcome)) = self.running.poll() {
            self.finished(pulling, outcome);
        }
        if let Some(snapshot) = self.reading.poll() {
            self.review = Some(snapshot.review);
            self.pending = snapshot.pending;
            self.needs_restore = snapshot.needs_restore;
        }
        if let Some(popup) = &mut self.branches {
            popup.poll();
        }
        std::mem::take(&mut self.changed)
    }

    fn finished(&mut self, pulling: bool, outcome: Outcome) {
        match outcome {
            Outcome::Diverged => self.offer_merge = true,
            Outcome::Failed(why) => {
                let title = if pulling {
                    t!("repo.failed")
                } else {
                    t!("repo.action_failed")
                };
                let title = title.into_owned();
                self.failure = Some((title, why));
            }
            Outcome::Done | Outcome::Conflicts | Outcome::Rejected | Outcome::Kept => {}
        }
        // Lo que se leía puede ser de antes del cambio.
        self.reading = Task::default();
        self.read_at = None;
        self.needs_restore = false;
        self.changed = true;
    }

    fn read(&mut self, ctx: &Context) {
        self.read_at = Some(Instant::now());
        let (path, selected) = (self.path.clone(), self.selected.clone());
        self.reading = Task::spawn(ctx, move || {
            let review = review::read(&path, selected.as_deref(), LIMIT);
            let needs_restore = review
                .as_ref()
                .is_ok_and(|review| pull::needs_restore(&path, review));
            Snapshot {
                review,
                pending: pull::pending(&path),
                needs_restore,
            }
        });
    }

    fn keep_fresh(&mut self, ctx: &Context) {
        let is_old = self.read_at.is_none_or(|at| at.elapsed() >= EVERY);
        if is_old && !self.reading.is_running() && !self.running.is_running() {
            self.read(ctx);
        }
        ctx.request_repaint_after(EVERY);
    }

    fn select(&mut self, ctx: &Context, path: PathBuf) {
        self.selected = Some(path);
        self.read(ctx);
    }

    fn run(&mut self, ctx: &Context, tools: &Tools, operation: Operation) {
        if self.running.is_running() {
            return;
        }
        self.failure = None;
        let (tools, path) = (tools.clone(), self.path.clone());
        let pulling = operation.is_pull();
        self.pulling = pulling;
        self.running = Task::spawn(ctx, move || {
            let outcome = match operation {
                Operation::Pull => pull::pull(&tools, &path),
                Operation::Merge { full, name } => pull::merge(&tools, &path, &full, &name),
                Operation::Undo => pull::undo(&tools, &path),
                Operation::Finish => pull::finish(&tools, &path),
                Operation::MarkResolved => pull::mark_resolved(&tools, &path),
                Operation::Restore => pull::restore(&tools, &path),
            };
            (pulling, outcome)
        });
    }

    /// Lo que trae cambios se confirma si hay un agente trabajando.
    fn ask(&mut self, ctx: &Context, host: &Host<'_>, operation: Operation) {
        if host.is_worked_on {
            self.confirm = Some(operation);
        } else {
            self.run(ctx, host.tools, operation);
        }
    }

    /// Deshacer descarta lo resuelto: siempre se confirma.
    fn ask_to_undo(&mut self) {
        self.confirm = Some(Operation::Undo);
        self.focus_cancel = true;
    }

    fn found(&self) -> Option<&Review> {
        self.review.as_ref()?.as_ref().ok()
    }
}

/// Un agente en el repo, con este pedido escrito y sin enviar.
fn ask_agent(host: &Host<'_>, prompt: String) -> Action {
    Action::Agent(AgentAction::StartAgent {
        provider: Provider::default(),
        place: host.place.clone(),
        options: Options::default(),
        start: Start::Draft(prompt),
    })
}

/// Dibuja la vista. Responde si la persona volvió de las conversaciones, para dejar el teclado en
/// el repo de la barra lateral.
pub fn show(
    ui: &mut Ui,
    view: &mut RepoView,
    name: &str,
    host: &Host<'_>,
    actions: &mut Vec<Action>,
) -> bool {
    let ctx = ui.ctx().clone();
    view.keep_fresh(&ctx);
    if view.needs_restore {
        view.needs_restore = false;
        view.run(&ctx, host.tools, Operation::Restore);
    }
    if view.history.is_some() {
        return history::show(ui, view, name, host, actions);
    }
    let frame = Frame::new().inner_margin(Margin::symmetric(20, 16));
    let height = ui.available_height();
    egui::ScrollArea::vertical()
        .id_salt(("repo", name))
        .auto_shrink([false, false])
        // El canal va en el margen de la página.
        .content_margin(0.0)
        .show(ui, |ui| {
            frame.show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 16.0;
                let top = ui.cursor().top();
                header::show(ui, view, name, host, actions);
                if view.running.is_running() && view.pulling {
                    style::waiting(ui, t!("repo.pulling"));
                }
                notices::show(ui, view, host, actions);
                agents(ui, host, actions);
                // Los cambios ocupan lo que queda.
                let left = height - 32.0 - (ui.cursor().top() - top);
                changes::show(ui, view, left, actions);
            });
        });
    confirm(&ctx, view, name, host);
    false
}

fn agents(ui: &mut Ui, host: &Host<'_>, actions: &mut Vec<Action>) {
    if host.agents.is_empty() {
        return;
    }
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        style::heading(ui, t!("repo.agents"));
        for agent in &host.agents {
            text::boxed(ui, colors().card, colors().line, |ui| {
                style::trailing(ui, |ui| {
                    let go = style::secondary(ui, t!("overview.go"));
                    let label = format!("{}, {}", t!("overview.go"), agent.title);
                    style::name(&go, egui::accesskit::Role::Button, &label);
                    if go.clicked() {
                        actions.push(Action::Nav(crate::features::action::NavAction::Select(
                            agent.id,
                        )));
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        agent.icon.show(ui);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            let title = style::strong(&agent.title);
                            ui.add(egui::Label::new(title).truncate());
                            ui.add(egui::Label::new(RichText::new(&agent.detail)).truncate());
                        });
                    });
                });
            });
        }
    });
}

fn confirm(ctx: &Context, view: &mut RepoView, name: &str, host: &Host<'_>) {
    match view.confirm {
        None => return,
        Some(Operation::Undo) => return confirm_undo(ctx, view, host),
        Some(_) => {}
    }
    let modal = style::modal(ctx, "pull-con-agente", 420.0, |ui| {
        let title = t!("repo.agent_working", name = name);
        ui.label(RichText::new(title).size(18.0).color(colors().strong));
        ui.label(t!("repo.agent_working_detail"));
        let (mut go, mut cancel) = (false, false);
        style::trailing(ui, |ui| {
            go = style::primary(ui, true, t!("repo.pull_anyway")).clicked();
            cancel = style::secondary(ui, t!("confirm.cancel")).clicked();
        });
        (go, cancel)
    });
    let (go, cancel) = modal.inner;
    if go {
        if let Some(operation) = view.confirm.take() {
            view.run(ctx, host.tools, operation);
        }
    } else if cancel || modal.should_close() {
        view.confirm = None;
    }
}

fn confirm_undo(ctx: &Context, view: &mut RepoView, host: &Host<'_>) {
    let focus = std::mem::take(&mut view.focus_cancel);
    let modal = style::modal(ctx, "deshacer-el-pull", 420.0, |ui| {
        let title = t!("repo.undo_title");
        ui.label(RichText::new(title).size(18.0).color(colors().strong));
        ui.label(t!("repo.undo_detail"));
        style::trailing(ui, |ui| {
            // Cancelar es la acción principal y la que recibe el teclado.
            let cancel = style::primary(ui, true, t!("confirm.cancel"));
            if focus {
                cancel.request_focus();
            }
            let undo = style::danger(ui, t!("repo.undo"));
            (undo.clicked(), cancel.clicked())
        })
    });
    let (undo, cancel) = modal.inner;
    if undo {
        view.confirm = None;
        view.run(ctx, host.tools, Operation::Undo);
    } else if cancel || modal.should_close() {
        view.confirm = None;
    }
}

/// La ruta de un archivo del repo, como se muestra.
pub(crate) fn shown_path(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}
