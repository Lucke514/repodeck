//! Qué agente recomendar para empezar: el último que se usó en el repo, después el último del
//! workspace y, sin historial, el orden fijo de `Provider::ALL`.

use std::path::Path;

use crate::core::conversations::Conversations;
use crate::core::provider::Provider;

/// Si un agente sirve para empezar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Ready,
    /// Compite como uno listo, para que lo elegido no salte al terminar de comprobarlo.
    Checking,
    /// No se pudo comprobar: se puede abrir, y solo se recomienda si no hay otro.
    Unknown,
    Unavailable,
}

/// Por qué se recomienda.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Repo,
    Workspace,
    /// El primero del orden fijo.
    Order,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Recommendation {
    pub provider: Provider,
    pub reason: Reason,
}

/// El agente para trabajar en `folder`, la carpeta de un repo de `root`, o en todo el workspace.
/// Ninguno, si ninguno sirve.
pub fn recommend(
    conversations: &Conversations,
    root: &Path,
    folder: Option<&Path>,
    state: impl Fn(Provider) -> State,
) -> Option<Recommendation> {
    let rounds: [&[State]; 2] = [&[State::Ready, State::Checking], &[State::Unknown]];
    rounds.into_iter().find_map(|accepted| {
        let repo = folder
            .into_iter()
            .flat_map(|folder| conversations.of_folder(folder))
            .map(|used| (used.provider, Reason::Repo));
        let workspace = conversations
            .of_workspace(root)
            .map(|used| (used.provider, Reason::Workspace));
        let order = Provider::ALL.map(|provider| (provider, Reason::Order));
        repo.chain(workspace)
            .chain(order)
            .find(|(provider, _)| accepted.contains(&state(*provider)))
            .map(|(provider, reason)| Recommendation { provider, reason })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::conversations::Conversation;

    use Provider::{Antigravity, Claude, Codex};
    use State::{Checking, Ready, Unavailable, Unknown};

    /// Lo usado en `/ws`, de lo más antiguo a lo más reciente.
    fn used(folders: &[(&str, Provider)]) -> Conversations {
        let mut known = Conversations::default();
        for (at, (folder, provider)) in folders.iter().enumerate() {
            known.note(Conversation {
                id: at.to_string(),
                title: String::new(),
                workspace: "/ws".into(),
                folder: folder.into(),
                branch: None,
                date: at as u64,
                provider: *provider,
            });
        }
        known
    }

    /// Lo que se recomienda con los agentes en el orden Claude, Codex y Antigravity.
    fn recommended(
        known: &Conversations,
        repo: Option<&str>,
        states: [State; 3],
    ) -> Option<(Provider, Reason)> {
        let state = |provider: Provider| states[provider as usize];
        let found = recommend(known, Path::new("/ws"), repo.map(Path::new), state)?;
        Some((found.provider, found.reason))
    }

    const ALL_READY: [State; 3] = [Ready; 3];

    #[test]
    fn the_last_one_used_in_the_repo_wins() {
        let known = used(&[("/ws/api", Codex), ("/ws/web", Antigravity)]);
        let at = |repo| recommended(&known, Some(repo), ALL_READY);
        assert_eq!(at("/ws/api"), Some((Codex, Reason::Repo)));
        assert_eq!(at("/ws/web"), Some((Antigravity, Reason::Repo)));
    }

    #[test]
    fn without_one_in_the_repo_the_last_of_the_workspace_wins() {
        let known = used(&[("/ws/api", Claude), ("/ws", Codex)]);
        for repo in [None, Some("/ws/web")] {
            let found = recommended(&known, repo, ALL_READY);
            assert_eq!(found, Some((Codex, Reason::Workspace)), "{repo:?}");
        }
    }

    #[test]
    fn without_history_the_order_is_claude_codex_and_antigravity() {
        let none = Conversations::default();
        let at = |states| recommended(&none, Some("/ws/api"), states);
        assert_eq!(at(ALL_READY), Some((Claude, Reason::Order)));
        assert_eq!(
            at([Unavailable, Ready, Ready]),
            Some((Codex, Reason::Order))
        );
        assert_eq!(
            at([Unavailable, Unavailable, Ready]),
            Some((Antigravity, Reason::Order))
        );
        assert_eq!(at([Unavailable; 3]), None);
    }

    #[test]
    fn one_that_does_not_serve_is_skipped_in_the_same_order() {
        let known = used(&[("/ws/api", Antigravity), ("/ws/api", Codex)]);
        let states = [Ready, Unavailable, Ready];
        let found = recommended(&known, Some("/ws/api"), states);
        assert_eq!(found, Some((Antigravity, Reason::Repo)));
        let states = [Ready, Unavailable, Unavailable];
        let found = recommended(&known, Some("/ws/api"), states);
        assert_eq!(found, Some((Claude, Reason::Order)));
    }

    #[test]
    fn one_being_checked_competes_as_ready() {
        let known = used(&[("/ws/api", Codex)]);
        let states = [Ready, Checking, Ready];
        let found = recommended(&known, Some("/ws/api"), states);
        assert_eq!(found, Some((Codex, Reason::Repo)));
    }

    #[test]
    fn an_unknown_one_is_recommended_only_without_another() {
        let known = used(&[("/ws/api", Codex)]);
        let at = |states| recommended(&known, Some("/ws/api"), states);
        assert_eq!(at([Ready, Unknown, Ready]), Some((Claude, Reason::Order)));
        assert_eq!(
            at([Unknown, Unknown, Unavailable]),
            Some((Codex, Reason::Repo))
        );
    }
}
