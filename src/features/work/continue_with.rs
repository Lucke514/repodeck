//! La ventana «Seguir con otro agente»: a cuál pasa el trabajo y con qué mensaje, que la persona
//! revisa y edita antes de enviarlo. Los agentes y sus ajustes son los de «Nuevo agente».

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{self, Context, Id, RichText, Ui, Vec2};
use rust_i18n::t;

use super::new_agent::{self, Agents, Form, Passing};
use super::{Desk, Session, Workbench};
use crate::core::conversations::Conversations;
use crate::core::handoff::{self, Changes, Handoff};
use crate::core::provider::Provider;
use crate::core::review;
use crate::features::action::Action;
use crate::services::agent::{Activity, Options, Session as AgentSession};
use crate::services::task::Task;
use crate::services::tools::Tools;
use crate::ui::icons::Icon;
use crate::ui::style;
use crate::ui::theme::colors;

/// Lo que se espera a Git por cada repo.
const LIMIT: Duration = Duration::from_secs(20);
/// Los renglones del mensaje a la vista y el alto desde el que se desplaza.
const MESSAGE: (usize, f32) = (12, 240.0);

/// Lo leído de cada repo: sus cambios o, si no se pudo, su nombre.
type Read = Vec<Result<Changes, String>>;

/// La ventana abierta, con todo lo que se va eligiendo y escribiendo en ella.
pub struct Continuation {
    /// El mensaje es su pedido.
    form: Form,
    /// El botón al que vuelve el teclado al cancelar.
    opener: Option<Id>,
    reading: Task<Read>,
    /// El mensaje ya se armó, una sola vez.
    written: Option<Written>,
    /// El agente que no se pudo abrir.
    failed: Option<Provider>,
    /// A cuál se enviaba en el cuadro anterior: solo se confirma lo que ya se vio.
    shown: Option<Provider>,
}

/// De dónde salió el mensaje y qué le falta.
struct Written {
    source: Source,
    missing: Vec<String>,
}

#[derive(Clone, Copy)]
enum Source {
    Conversation,
    RequestAndChanges,
    Request,
    Changes,
    Nothing,
}

/// Lo que pasó con la ventana en este cuadro.
pub enum Answer {
    Keep,
    Cancel,
    Continue,
}

impl Continuation {
    pub fn new(ctx: &Context, desk: &Desk, session: &Session, opener: Option<Id>) -> Box<Self> {
        let names: Vec<_> = match &session.repo {
            Some(repo) => vec![repo.clone()],
            None => desk
                .workspace
                .repos
                .iter()
                .map(|it| it.name.clone())
                .collect(),
        };
        let repos: Vec<(String, PathBuf)> = names
            .into_iter()
            .map(|name| {
                let path = desk.workspace.root.join(&name);
                (name, path)
            })
            .collect();
        Box::new(Self {
            form: Form::new(desk, session.repo.clone()),
            opener,
            reading: Task::spawn(ctx, move || read(repos)),
            written: None,
            failed: None,
            shown: None,
        })
    }

    pub fn provider(&self) -> Provider {
        self.form.provider
    }

    pub fn options(&self) -> Options {
        self.form.options.clone()
    }

    pub fn message(&self) -> String {
        self.form.prompt.clone()
    }

    /// El agente elegido no se abrió: la ventana vuelve con lo que tenía.
    pub fn fail(&mut self) {
        self.failed = Some(self.form.provider);
        self.form.is_ready = false;
    }

    /// La persona ya la confirmó, y el otro agente no se abrió.
    pub fn has_failed(&self) -> bool {
        self.failed.is_some()
    }

    /// Se volvió a pedir una que estaba guardada.
    pub fn reopen(&mut self, opener: Option<Id>) {
        self.opener = opener;
        self.form.is_ready = false;
    }

    /// Arma el mensaje cuando ya se leyeron los cambios.
    fn write(&mut self, agent: &AgentSession, is_one: bool) {
        let Some(read) = self.reading.poll() else {
            return;
        };
        let (mut changes, mut unread) = (Vec::new(), Vec::new());
        for repo in read {
            match repo {
                // En todo el workspace solo van los que tienen cambios.
                Ok(repo) if is_one || !repo.files.is_empty() => changes.push(repo),
                Ok(_) => {}
                Err(name) => unread.push(name),
            }
        }
        let is_read = agent.has_conversation();
        let (prompts, answer) = match is_read {
            true => handoff::said(agent.blocks()),
            false => (agent.opening().into_iter().collect(), None),
        };
        let from = agent.provider();
        self.form.prompt = handoff::message(&Handoff {
            from,
            reached_limit: agent.limit().is_some(),
            prompts: &prompts,
            answer,
            changes: &changes,
        });
        let is_quoted = !prompts.is_empty() || answer.is_some();
        let has_changes = changes.iter().any(|repo| !repo.files.is_empty());
        let source = match (is_quoted, has_changes) {
            (true, _) if is_read => Source::Conversation,
            (true, true) => Source::RequestAndChanges,
            (true, false) => Source::Request,
            (false, true) => Source::Changes,
            (false, false) => Source::Nothing,
        };
        let mut missing = Vec::new();
        let name = from.name();
        if !is_read {
            missing.push(t!("continue.unread", agent = name).into_owned());
        } else if !is_quoted {
            missing.push(t!("continue.no_conversation", agent = name).into_owned());
        }
        if !unread.is_empty() {
            let repos = unread.join(", ");
            missing.push(t!("continue.no_changes", repos = repos).into_owned());
        }
        self.written = Some(Written { source, missing });
    }
}

/// Lee la rama y los nombres de los archivos sin commit, sin leer lo que dicen.
fn read(repos: Vec<(String, PathBuf)>) -> Read {
    let repos = repos.into_iter();
    // Uno sin clonar no tiene nada que leer.
    let cloned = repos.filter(|(_, path)| path.is_dir());
    let read = cloned.map(|(name, path)| match review::read_files(&path, &[], LIMIT) {
        Ok(found) => Ok(Changes {
            branch: found.review.branch,
            files: found.review.files.into_iter().map(|it| it.path).collect(),
            repo: name,
        }),
        Err(_) => Err(name),
    });
    read.collect()
}

/// Dibuja la ventana de la sesión `id`. Nada, si esa sesión ya no existe.
pub fn show(
    ctx: &Context,
    bench: &mut Workbench,
    tools: &Tools,
    conversations: &Conversations,
    (id, continuation): (u64, &mut Continuation),
    actions: &mut Vec<Action>,
) -> Option<Answer> {
    // Los que se ven cortados por eso, más los que ya no tienen su sesión abierta.
    let sessions = bench.desks.iter().flat_map(|desk| &desk.sessions);
    let agents = sessions.filter_map(Session::agent);
    let at_limit = agents.filter(|agent| agent.limit().is_some());
    let mut limited = bench.limits.current(Instant::now());
    limited.extend(at_limit.map(AgentSession::provider));
    let desk = bench.desks.iter().find(|desk| desk.session(id).is_some())?;
    let session = desk.session(id)?;
    let agent = session.agent()?;
    let from = agent.provider();
    let state = left(session, agent.limit().is_some());
    continuation.form.passing = Some(Passing {
        from,
        state,
        limited,
    });
    let was_written = continuation.written.is_some();
    continuation.write(agent, session.repo.is_some());
    let agents = Agents {
        readiness: &bench.readiness,
        catalogs: &mut bench.catalogs,
        conversations,
        tools,
    };
    Some(dialog(
        ctx,
        (continuation, was_written),
        (desk, session, agent),
        agents,
        actions,
    ))
}

/// Cómo está el que se deja.
fn left(session: &Session, is_limited: bool) -> String {
    let has_ended = matches!(session.activity(), Activity::Cut | Activity::Closed);
    let state = match () {
        () if is_limited => t!("work.state.limit"),
        () if session.is_working() => t!("work.state.working"),
        () if has_ended => return session.state(),
        () => t!("continue.in_use"),
    };
    state.into_owned()
}

fn dialog(
    ctx: &Context,
    (continuation, was_written): (&mut Continuation, bool),
    (desk, session, agent): (&Desk, &Session, &AgentSession),
    mut agents: Agents<'_>,
    actions: &mut Vec<Action>,
) -> Answer {
    let modal = style::modal(ctx, "seguir", 640.0, |ui| {
        ui.spacing_mut().item_spacing.y = 14.0;
        // Como en «Nuevo agente», se desplaza lo de arriba y los botones quedan a la vista.
        let room = ui.ctx().content_rect().height() - 144.0;
        let area = egui::ScrollArea::vertical()
            .max_height(room)
            .min_scrolled_height(room)
            .auto_shrink([false, true]);
        let chosen = style::scroll_in_modal(ui, area, |ui| {
            body(ui, continuation, (desk, session, agent), &mut agents)
        });
        ui.add_space(8.0);
        let is_written = continuation.written.is_some();
        let is_blank = continuation.form.prompt.trim().is_empty();
        let can_go = chosen.is_some() && is_written && !is_blank;
        // Si en este cuadro cambió el agente o recién se armó el mensaje, nadie lo ha visto.
        let is_seen = was_written && continuation.shown == chosen;
        continuation.shown = chosen;
        let mut go = new_agent::submitted(ui) && can_go;
        let mut cancel = false;
        style::trailing(ui, |ui| {
            match chosen {
                None => {
                    let open = t!("new_agent.open_settings");
                    if style::primary(ui, true, open).clicked() {
                        actions.push(Action::OpenSettings(None));
                        // Al volver de Ajustes, el teclado parte otra vez en el mensaje.
                        continuation.form.is_ready = false;
                    }
                }
                Some(chosen) => {
                    let text = match continuation.failed == Some(chosen) {
                        true => t!("continue.retry"),
                        false => t!("continue.go", agent = chosen.name()),
                    };
                    go |= style::primary(ui, can_go, text).clicked();
                }
            }
            cancel = style::secondary(ui, t!("confirm.cancel")).clicked();
        });
        (go && is_seen, cancel)
    });
    let (go, cancel) = modal.inner;
    if go {
        continuation.failed = None;
        Answer::Continue
    } else if cancel || modal.should_close() {
        actions.extend(continuation.opener.map(Action::FocusBack));
        Answer::Cancel
    } else {
        Answer::Keep
    }
}

/// Lo que va sobre los botones. Responde a qué agente se enviaría, si hay uno.
fn body(
    ui: &mut Ui,
    continuation: &mut Continuation,
    (desk, session, agent): (&Desk, &Session, &AgentSession),
    agents: &mut Agents<'_>,
) -> Option<Provider> {
    ui.spacing_mut().item_spacing.y = 14.0;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        style::title(ui, t!("continue.title"));
        ui.label(subtitle(desk, session));
    });
    let form = &mut continuation.form;
    let pick = form.follow(ui.ctx(), desk, agents);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        form.agent_cards(ui, agents.readiness, pick);
    });
    let pick = form.follow(ui.ctx(), desk, agents);
    form.explain(ui, agents.readiness, pick, false);
    let from = agent.provider().name();
    let can_resume = agent.can_resume();
    if let Some(to) = pick.agent {
        let name = to.name();
        message(ui, continuation, name);
        if let Some(written) = &continuation.written {
            for missing in &written.missing {
                note(ui, Icon::Error, colors().warn, missing);
            }
            ui.label(sent(written.source, session, (from, name)));
        }
        continuation.form.settings_row(ui, agents.catalogs);
        new_agent::claude_md(ui, desk, pick);
    }
    if let Some(failed) = continuation.failed {
        let failed = failed.name();
        let text = match can_resume {
            true => t!("continue.failed", agent = failed, from = from),
            false => t!("continue.failed_unsaved", agent = failed, from = from),
        };
        note(ui, Icon::Error, colors().error, &text);
    } else if pick.agent.is_some() {
        let is_working = session.is_working();
        if is_working {
            let text = t!("continue.working", agent = from);
            note(ui, Icon::Error, colors().warn, &text);
        }
        // Lo que no se puede retomar no se promete como guardado.
        if !can_resume {
            ui.label(t!("continue.closes_unsaved", agent = from));
        } else if !is_working {
            ui.label(t!("continue.closes", agent = from));
        }
    }
    pick.agent
}

/// El trabajo que se pasa y dónde está.
fn subtitle(desk: &Desk, session: &Session) -> String {
    let title = session.title();
    let place = session.place();
    let branch = session.repo.as_deref().and_then(|repo| desk.branch(repo));
    let text = match branch {
        Some(branch) => t!(
            "continue.subtitle_branch",
            title = title,
            place = place,
            branch = branch
        ),
        None => t!("continue.subtitle", title = title, place = place),
    };
    text.into_owned()
}

/// El mensaje, editable apenas está armado.
fn message(ui: &mut Ui, continuation: &mut Continuation, to: &str) {
    let is_written = continuation.written.is_some();
    let form = &mut continuation.form;
    let hint = match is_written {
        true => String::new(),
        false => t!("continue.reading").into_owned(),
    };
    let field = ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        let label = ui.label(style::strong(t!("continue.receives", agent = to)));
        ui.add_enabled_ui(is_written, |ui| {
            form.prompt(ui, "mensaje", &hint, MESSAGE)
                .labelled_by(label.id)
        })
        .inner
    });
    let field = field.inner;
    // El foco parte en el mensaje, una sola vez.
    if field.has_focus() {
        form.is_ready = true;
    } else if !form.is_ready && is_written {
        field.request_focus();
    }
}

/// De dónde sale el mensaje y a quién se envía.
fn sent(source: Source, session: &Session, (from, agent): (&str, &str)) -> String {
    let place = match &session.repo {
        Some(repo) => repo.clone(),
        None => t!("continue.the_workspace").into_owned(),
    };
    let text = match source {
        Source::Conversation => t!("continue.sent.conversation", from = from, agent = agent),
        Source::RequestAndChanges => {
            t!(
                "continue.sent.request_changes",
                place = place,
                agent = agent
            )
        }
        Source::Request => t!("continue.sent.request", agent = agent),
        Source::Changes => t!("continue.sent.changes", place = place, agent = agent),
        Source::Nothing => t!("continue.sent.nothing", agent = agent),
    };
    text.into_owned()
}

/// Un renglón de advertencia o de error, con su signo.
fn note(ui: &mut Ui, icon: Icon, color: egui::Color32, text: &str) {
    ui.horizontal_top(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
        icon.paint(ui.painter(), rect, color);
        ui.add(egui::Label::new(RichText::new(text).color(color)).wrap());
    });
}
