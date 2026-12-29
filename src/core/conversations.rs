//! Las conversaciones que se abrieron desde RepoDeck, para poder retomarlas. Solo de cuál se trata:
//! lo conversado lo guarda cada agente.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::core::provider::Provider;

/// Claude Code borra las suyas a los 30 días; con esto alcanza de sobra.
const MAX: usize = 500;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Conversation {
    pub id: String,
    pub title: String,
    pub workspace: PathBuf,
    pub folder: PathBuf,
    pub branch: Option<String>,
    /// La última vez que se usó, en segundos desde 1970.
    pub date: u64,
    /// Con qué agente se conversó. Falta en las que se guardaron antes de que se anotara.
    #[serde(default)]
    pub provider: Provider,
}

/// De la más reciente a la más antigua.
#[derive(Debug, Default)]
pub struct Conversations {
    pub(crate) known: Vec<Conversation>,
    /// Las que esta versión no entiende, como las de un agente que todavía no conoce. No se
    /// ofrecen, y se vuelven a guardar tal cual.
    pub(crate) unread: Vec<String>,
}

impl Conversations {
    /// Suma una conversación, o pone al día la que ya estaba.
    pub fn note(&mut self, conversation: Conversation) {
        self.known.retain(|known| known.id != conversation.id);
        self.known.insert(0, conversation);
        self.known.truncate(MAX);
    }

    pub fn forget(&mut self, id: &str) {
        self.known.retain(|known| known.id != id);
    }

    pub fn of_workspace<'a>(
        &'a self,
        root: &'a Path,
    ) -> impl Iterator<Item = &'a Conversation> + 'a {
        self.known
            .iter()
            .filter(move |known| known.workspace == root)
    }

    pub fn of_folder<'a>(
        &'a self,
        folder: &'a Path,
    ) -> impl Iterator<Item = &'a Conversation> + 'a {
        self.known
            .iter()
            .filter(move |known| known.folder == folder)
    }
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conversation(id: &str, title: &str) -> Conversation {
        Conversation {
            id: id.into(),
            title: title.into(),
            workspace: "/ws".into(),
            folder: format!("/ws/{id}").into(),
            branch: None,
            date: 7,
            provider: Provider::Claude,
        }
    }

    #[test]
    fn the_last_one_goes_first_and_none_repeats() {
        let mut known = Conversations::default();
        known.note(conversation("a", "uno"));
        known.note(conversation("b", "dos"));
        known.note(conversation("a", "uno, con otro título"));
        let titles: Vec<_> = known
            .of_workspace(Path::new("/ws"))
            .map(|known| known.title.as_str())
            .collect();
        assert_eq!(titles, ["uno, con otro título", "dos"]);
        assert_eq!(known.of_folder(Path::new("/ws/b")).count(), 1);
        assert_eq!(known.of_workspace(Path::new("/otro")).count(), 0);
        known.forget("a");
        assert_eq!(known.of_workspace(Path::new("/ws")).count(), 1);
    }
}
