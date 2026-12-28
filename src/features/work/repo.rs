//! Lo que la vista de un repo toma del workspace: sus agentes y sus conversaciones.

use eframe::egui::{self, RichText, Ui};
use rust_i18n::t;

use super::{Desk, Session};
use crate::core::conversations::Conversations;
use crate::core::git::RepoState;
use crate::features::action::Action;
use crate::features::repo::detail::{self, Agent, Host};
use crate::services::agent::{Activity, Session as AgentSession};
use crate::services::tools::Tools;
use crate::ui::style;
use crate::ui::theme::colors;

pub fn show(
    ui: &mut Ui,
    desk: &mut Desk,
    name: &str,
    tools: &Tools,
    conversations: &Conversations,
    actions: &mut Vec<Action>,
) {
    let Some(repo) = desk.repo(name) else {
        return;
    };
    // Sin clonar no hay nada que ver.
    if matches!(desk.states.get(name), Some(RepoState::Missing)) {
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(20, 16))
            .show(ui, |ui| {
                ui.label(RichText::new(name).size(26.0).color(colors().strong));
                style::message(ui, t!("repo.missing"), repo.url.clone());
            });
        return;
    }
    let path = desk.workspace.path_of(repo);
    let url = repo.url.clone();
    let all_agents = || {
        desk.sessions
            .iter()
            .filter(|session| session.agent().is_some())
    };
    let here = |session: &&Session| session.repo.as_deref() == Some(name);
    let agents = all_agents()
        .filter(here)
        .map(|session| Agent {
            id: session.id,
            title: session.title(),
            detail: detail_of(session),
            icon: session.icon(),
        })
        .collect();
    // Los que trabajan en todo el workspace también tocan sus archivos.
    let is_worked_on = all_agents()
        .filter(|session| session.repo.is_none() || here(session))
        .any(|session| {
            matches!(
                session.activity(),
                Activity::Open | Activity::Working | Activity::Waiting(_)
            )
        });
    let host = Host {
        tools,
        place: desk.place(Some(name)),
        url: &url,
        agents,
        is_worked_on,
        conversations: conversations.of_folder(&path).collect(),
    };
    let Some(view) = desk.repos.get_mut(name) else {
        return;
    };
    if detail::show(ui, view, name, &host, actions) {
        desk.focus_repo = Some(name.to_owned());
    }
}

/// Qué está haciendo, y por qué espera si lo dice.
fn detail_of(session: &Session) -> String {
    match session.agent().and_then(AgentSession::reason) {
        Some(reason) => format!("{}: {reason}", session.state()),
        None => session.state(),
    }
}
