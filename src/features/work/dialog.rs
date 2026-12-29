//! Las ventanas de la pantalla de trabajo, encima de ella. Hay una a la vez.

use eframe::egui::Context;

use super::broken_commits::Undo;
use super::closing::{self, Restart};
use super::git_gate::{self, Gate};
use super::new_agent::{self, Form};
use super::profile_card::Card;
use super::{Desk, Workbench, settings};
use crate::features::action::{Action, AgentAction, Closing, ViewAction};
use crate::features::panel::Section;
use crate::services::agent::Options;
use crate::services::github::Connection;
use crate::services::tools::Tools;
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
        over: bool,
    },
    Closing {
        target: Closing,
        /// Lo que se pregunta incluye comentarios sin enviar.
        has_unsent: bool,
    },
    SignIn(SignIn),
    /// El Git que hay no hace cumplir las reglas del workspace.
    Git(Box<Gate>),
    Undo(Undo),
}

impl Dialog {
    /// La pregunta antes de ese cierre.
    pub fn closing(desks: &[Desk], target: Closing) -> Self {
        let has_unsent = !closing::unsent(desks, target).is_empty();
        Self::Closing { target, has_unsent }
    }
}

/// Dibuja la ventana que esté abierta. Devuelve lo que la persona confirmó cerrar.
pub fn show(
    ctx: &Context,
    bench: &mut Workbench,
    tools: &Tools,
    connection: &mut Connection,
    actions: &mut Vec<Action>,
) -> Option<Closing> {
    let mut dialog = bench.dialog.take()?;
    let mut confirmed = None;
    let keep = match &mut dialog {
        Dialog::New(form) => {
            let desk = bench.front().and_then(|front| bench.desks.get(front));
            desk.is_some_and(|desk| !new_agent::dialog(ctx, form, desk, actions))
        }
        Dialog::Settings { id, options } => {
            let id = *id;
            let session = bench.session(id)?;
            let provider = session.agent()?.provider();
            match settings::dialog(ctx, provider, options, session.is_busy()) {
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
        Dialog::Restart { id, over } => {
            let id = *id;
            let session = bench.session(id)?;
            match closing::restart(ctx, session, over) {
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
                false
            }
            None => true,
        },
        Dialog::Undo(undo) => bench.session(undo.id).is_some() && undo.dialog(ctx, actions),
        Dialog::Closing { target, has_unsent } => {
            let target = *target;
            let busy = closing::interrupted(&bench.desks, target);
            let unsent = closing::unsent(&bench.desks, target);
            let name = match target {
                Closing::Workspace(index) => {
                    bench.desks.get(index).map(|desk| desk.workspace.name())
                }
                _ => None,
            };
            let is_over = !closing::asks(&bench.desks, target);
            // Si lo que se preguntaba dejó de existir, sin comentarios se cierra: los agentes
            // terminaron. Con ellos se retira la pregunta y no se cierra nada.
            let had_unsent = std::mem::replace(has_unsent, !unsent.is_empty());
            let answer = if is_over && had_unsent {
                Some(closing::Answer::Keep)
            } else if is_over {
                Some(closing::Answer::Close)
            } else if target == Closing::Update && !busy.is_empty() {
                closing::update(ctx, &bench.desks, &unsent)
            } else {
                closing::dialog(ctx, &busy, &unsent, name.as_deref())
            };
            if answer == Some(closing::Answer::Close) {
                confirmed = Some(target);
            }
            answer.is_none()
        }
    };
    if keep {
        bench.dialog = Some(dialog);
    }
    confirmed
}
