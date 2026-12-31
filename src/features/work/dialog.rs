//! Las ventanas de la pantalla de trabajo, encima de ella. Hay una a la vez.

use eframe::egui::{Context, Id, OpenUrl};
use rust_i18n::t;

use super::broken_commits::Undo;
use super::closing::{self, How, Restart};
use super::continue_with::{self, Continuation};
use super::git_gate::{self, Gate};
use super::new_agent::{self, Agents, Form};
use super::profile_card::Card;
use super::{Desk, Workbench, settings};
use crate::core::conversations::Conversations;
use crate::core::provider::Provider;
use crate::features::action::{Action, AgentAction, Closing, ViewAction};
use crate::features::panel::Section;
use crate::services::agent::Options;
use crate::services::agent::readiness::Readiness;
use crate::services::github::Connection;
use crate::services::tools::{Tool, Tools};
use crate::ui::signin::{Outcome, SignIn};
use crate::ui::style;

pub enum Dialog {
    New(Form),
    Settings {
        id: u64,
        options: Options,
    },
    Restart {
        id: u64,
        how: How,
        /// El botón que la pidió.
        opener: Option<Id>,
    },
    Continue {
        id: u64,
        form: Box<Continuation>,
    },
    Closing {
        target: Closing,
        /// Lo que se pregunta incluye comentarios sin enviar.
        has_unsent: bool,
        /// Lo que se pregunta incluye una actualización en curso.
        has_update: bool,
    },
    SignIn(SignIn),
    /// El Git que hay no hace cumplir las reglas del workspace.
    Git(Box<Gate>),
    Undo(Undo),
    /// Se pidió algo que solo funciona con Claude Code, y no está instalado.
    NeedsClaude {
        /// Fue el asistente de Configurar.
        assistant: bool,
    },
}

impl Dialog {
    /// La pregunta antes de ese cierre.
    pub fn closing(desks: &[Desk], target: Closing, has_update: bool) -> Self {
        let has_unsent = !closing::unsent(desks, target).is_empty();
        Self::Closing {
            target,
            has_unsent,
            has_update,
        }
    }
}

/// Dibuja la ventana que esté abierta. Devuelve lo que la persona confirmó cerrar.
pub fn show(
    ctx: &Context,
    bench: &mut Workbench,
    tools: &Tools,
    connection: &mut Connection,
    (conversations, updating): (&Conversations, Option<Provider>),
    actions: &mut Vec<Action>,
) -> Option<Closing> {
    let mut dialog = bench.dialog.take()?;
    let mut confirmed = None;
    let (mut goes_on, mut goes_to_terminal) = (false, false);
    let keep = match &mut dialog {
        Dialog::New(form) => {
            let desk = bench.front().and_then(|front| bench.desks.get(front));
            desk.is_some_and(|desk| {
                let agents = Agents {
                    readiness: &bench.readiness,
                    catalogs: &mut bench.catalogs,
                    conversations,
                    tools,
                };
                !new_agent::dialog(ctx, form, desk, agents, actions)
            })
        }
        Dialog::Settings { id, options } => {
            let id = *id;
            let session = bench.session(id)?;
            let agent = session.agent()?;
            let (provider, activity) = (agent.provider(), agent.activity());
            let blank = session.reopens_blank();
            let catalog = bench.catalogs.of(provider);
            match settings::dialog(ctx, provider, catalog, options, activity, blank) {
                Some(settings::Answer::Apply) => {
                    actions.push(Action::Agent(AgentAction::Change(id, options.clone())));
                    false
                }
                Some(settings::Answer::Cancel) => false,
                Some(settings::Answer::Workspace) => {
                    bench.screen.set_front(bench.desk_of(id));
                    actions.push(Action::View(ViewAction::Configure(Section::Permissions)));
                    false
                }
                None => true,
            }
        }
        Dialog::Restart { id, how, opener } => {
            let id = *id;
            let session = bench.session(id)?;
            match closing::restart(ctx, session, how) {
                Some(Restart::Other) => {
                    let ask = AgentAction::AskContinue(id, *opener);
                    actions.push(Action::Agent(ask));
                }
                Some(Restart::Resume) => actions.push(Action::Agent(AgentAction::Resume(id))),
                Some(Restart::StartOver) => actions.push(Action::Agent(AgentAction::StartOver(id))),
                Some(Restart::Cancel) => {}
                None => {
                    bench.dialog = Some(dialog);
                    return None;
                }
            }
            false
        }
        Dialog::Continue { id, form } => {
            match continue_with::show(ctx, bench, tools, conversations, (*id, form), actions)? {
                continue_with::Answer::Keep => true,
                continue_with::Answer::Cancel => false,
                continue_with::Answer::Continue => {
                    goes_on = true;
                    false
                }
            }
        }
        Dialog::SignIn(signin) => {
            let modal = style::modal(ctx, "conectar", 520.0, |ui| signin.show(ui, tools));
            if modal.inner == Outcome::Done {
                connection.check(ctx, tools);
                bench.card = Some(Card::open(ctx, tools));
            }
            modal.inner == Outcome::Pending
        }
        Dialog::Git(gate) => match gate.dialog(ctx) {
            Some(git_gate::Answer::Close) => false,
            Some(git_gate::Answer::Again) => {
                gate.read(ctx, tools);
                true
            }
            Some(git_gate::Answer::Terminal) => {
                bench.show_root(&gate.root);
                let cwd = gate.cwd.clone();
                actions.push(Action::Agent(AgentAction::UpdateShell(cwd)));
                goes_to_terminal = true;
                false
            }
            None => true,
        },
        Dialog::Undo(undo) => bench.session(undo.id).is_some() && undo.dialog(ctx, actions),
        // Si al volver a comprobar ya está, no queda nada que decir.
        Dialog::NeedsClaude { assistant } => {
            bench.readiness.of(Provider::Claude) == Some(Readiness::Missing)
                && needs_claude(ctx, *assistant)
        }
        Dialog::Closing {
            target,
            has_unsent,
            has_update,
        } => {
            let target = *target;
            let busy = closing::interrupted(&bench.desks, target);
            let unsent = closing::unsent(&bench.desks, target);
            let name = match target {
                Closing::Workspace(index) => {
                    bench.desks.get(index).map(|desk| desk.workspace.name())
                }
                _ => None,
            };
            let updating = updating.filter(|_| *has_update);
            // La actualización terminó: se retira la pregunta, para que se vea cómo quedó.
            let update_ended = *has_update && updating.is_none();
            let is_over = !closing::asks(&bench.desks, target) && updating.is_none();
            // Si lo que se preguntaba dejó de existir, sin comentarios se cierra: los agentes
            // terminaron. Con ellos se retira la pregunta y no se cierra nada.
            let had_unsent = std::mem::replace(has_unsent, !unsent.is_empty());
            let answer = if update_ended || is_over && had_unsent {
                Some(closing::Answer::Keep)
            } else if is_over {
                Some(closing::Answer::Close)
            } else if target == Closing::Update && !busy.is_empty() {
                closing::update(ctx, &bench.desks, &unsent)
            } else {
                closing::dialog(ctx, (&busy, updating), &unsent, name.as_deref())
            };
            if answer == Some(closing::Answer::Close) {
                confirmed = Some(target);
            }
            answer.is_none()
        }
    };
    match dialog {
        dialog if keep => bench.dialog = Some(dialog),
        Dialog::Continue { id, form } if goes_on => {
            actions.push(Action::Agent(AgentAction::ContinueWith { id, form }));
        }
        // El mensaje no se pierde por cancelar el segundo intento.
        Dialog::Continue { id, form } if form.has_failed() => bench.keep(id, form, false),
        // Sin el Git que hace falta, la ventana vuelve con su mensaje. Con la terminal a la vista,
        // espera a que la pidan.
        Dialog::Git(gate) => {
            if let AgentAction::ContinueWith { id, form } = gate.wanted {
                bench.keep(id, form, !goes_to_terminal);
            }
        }
        _ => {}
    }
    confirmed
}

/// Lo que se dice en lugar de abrir una sesión que fallaría. Responde si sigue abierta.
fn needs_claude(ctx: &Context, assistant: bool) -> bool {
    let mut back = false;
    let modal = style::modal(ctx, "falta Claude Code", 440.0, |ui| {
        style::title(ui, t!("needs_claude.title"));
        ui.label(match assistant {
            true => t!("needs_claude.assistant"),
            false => t!("needs_claude.other"),
        });
        ui.add_space(8.0);
        style::buttons(ui, |ui| {
            if style::secondary(ui, t!("welcome.how_to_install")).clicked() {
                let url = Tool::Agent(Provider::Claude).install_url();
                ui.ctx().open_url(OpenUrl::new_tab(url));
            }
            back = style::secondary(ui, t!("needs_claude.back")).clicked();
        });
    });
    !back && !modal.should_close()
}
