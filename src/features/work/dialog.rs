//! Las ventanas de la pantalla de trabajo, encima de ella. Hay una a la vez.

use eframe::egui::Context;

use super::broken_commits::Undo;
use super::closing::{self, Restart};
use super::git_gate::{self, Gate};
use super::new_agent::{self, Agents, Form};
use super::profile_card::Card;
use super::{Workbench, settings};
use crate::core::conversations::Conversations;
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
    Closing(Closing),
    SignIn(SignIn),
    /// El Git que hay no hace cumplir las reglas del workspace.
    Git(Box<Gate>),
    Undo(Undo),
}

/// Dibuja la ventana que esté abierta. Devuelve lo que la persona confirmó cerrar.
pub fn show(
    ctx: &Context,
    bench: &mut Workbench,
    tools: &Tools,
    connection: &mut Connection,
    conversations: &Conversations,
    actions: &mut Vec<Action>,
) -> Option<Closing> {
    let mut dialog = bench.dialog.take()?;
    let mut confirmed = None;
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
            let provider = session.agent()?.provider();
            let (busy, blank) = (session.is_busy(), session.reopens_blank());
            let catalog = bench.catalogs.of(provider);
            match settings::dialog(ctx, provider, catalog, options, busy, blank) {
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
        Dialog::Closing(target) => {
            let target = *target;
            let busy = closing::interrupted(&bench.desks, target);
            let name = match target {
                Closing::Workspace(index) => {
                    bench.desks.get(index).map(|desk| desk.workspace.name())
                }
                _ => None,
            };
            // Si mientras tanto terminaron, ya no hay nada que preguntar.
            let answer = if busy.is_empty() {
                Some(closing::Answer::Close)
            } else if target == Closing::Update {
                closing::update(ctx, &bench.desks)
            } else {
                closing::dialog(ctx, &busy, name.as_deref())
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
