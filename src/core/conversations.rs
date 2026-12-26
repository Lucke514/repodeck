//! Las conversaciones que se abrieron desde RepoDeck, para poder retomarlas. Solo de cuál se trata:
//! lo conversado lo guarda Claude Code.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use eframe::Storage;
use serde::{Deserialize, Serialize};

pub const KEY: &str = "conversations";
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
}

/// De la más reciente a la más antigua.
#[derive(Debug, Default)]
pub struct Conversations(Vec<Conversation>);

impl Conversations {
    pub fn load(storage: Option<&dyn Storage>) -> Self {
        Self(
            storage
                .and_then(|storage| eframe::get_value(storage, KEY))
                .unwrap_or_default(),
        )
    }

    pub fn save(&self, storage: &mut dyn Storage) {
        if self.0.is_empty() {
            storage.remove_string(KEY);
        } else {
            eframe::set_value(storage, KEY, &self.0);
        }
    }

    /// Suma una conversación, o pone al día la que ya estaba.
    pub fn note(&mut self, conversation: Conversation) {
        self.0.retain(|known| known.id != conversation.id);
        self.0.insert(0, conversation);
        self.0.truncate(MAX);
    }

    pub fn forget(&mut self, id: &str) {
        self.0.retain(|known| known.id != id);
    }

    pub fn of_workspace<'a>(
        &'a self,
        root: &'a Path,
    ) -> impl Iterator<Item = &'a Conversation> + 'a {
        self.0.iter().filter(move |known| known.workspace == root)
    }

    pub fn of_folder<'a>(
        &'a self,
        folder: &'a Path,
    ) -> impl Iterator<Item = &'a Conversation> + 'a {
        self.0.iter().filter(move |known| known.folder == folder)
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
