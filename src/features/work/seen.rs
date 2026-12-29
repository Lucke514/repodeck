//! Los agentes y los repos que la persona vio desde que abrió RepoDeck.

use std::path::PathBuf;

use super::Desk;

#[derive(Clone, PartialEq, Eq)]
pub enum Seen {
    Agent(u64),
    /// El repo con ese nombre del workspace de esa carpeta.
    Repo(PathBuf, String),
}

/// El último visto primero, sin repetir. Solo en memoria.
#[derive(Default)]
pub struct LastSeen(Vec<Seen>);

impl LastSeen {
    /// Anota lo que está a la vista, y olvida lo que ya no existe.
    pub fn note(&mut self, desks: &[Desk], on_view: Vec<Seen>) {
        for seen in on_view.into_iter().rev() {
            self.0.retain(|it| *it != seen);
            self.0.insert(0, seen);
        }
        self.0.retain(|seen| match seen {
            Seen::Agent(id) => desks
                .iter()
                .any(|desk| desk.session(*id).is_some_and(|it| it.agent().is_some())),
            Seen::Repo(root, name) => desks
                .iter()
                .any(|desk| desk.workspace.root == *root && desk.repo(name).is_some()),
        });
    }

    pub fn list(&self) -> &[Seen] {
        &self.0
    }
}
