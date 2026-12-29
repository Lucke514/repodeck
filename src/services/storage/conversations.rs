//! Dónde quedan guardadas las conversaciones.

use std::cmp::Reverse;

use eframe::Storage;
use serde_json::Value;

use crate::core::conversations::{Conversation, Conversations};
use crate::core::provider::Provider;

/// Las de Claude Code. Una versión que solo conoce ese agente lee la lista completa o la pierde, así
/// que aquí no va ninguna otra.
const CLAUDE_KEY: &str = "conversations";
/// Las de los demás agentes, cada una por separado: la que no se entiende no arrastra al resto.
const OTHERS_KEY: &str = "agent_conversations";

pub const KEYS: [&str; 2] = [CLAUDE_KEY, OTHERS_KEY];

impl Conversations {
    pub fn load(storage: Option<&dyn Storage>) -> Self {
        let Some(storage) = storage else {
            return Self::default();
        };
        let mut known: Vec<Conversation> =
            eframe::get_value(storage, CLAUDE_KEY).unwrap_or_default();
        let others: Vec<String> = eframe::get_value(storage, OTHERS_KEY).unwrap_or_default();
        let mut unread = Vec::new();
        for entry in others {
            match read(&entry) {
                Some(conversation) => known.push(conversation),
                None => unread.push(entry),
            }
        }
        known.sort_by_key(|conversation| Reverse(conversation.date));
        Self { known, unread }
    }

    pub fn save(&self, storage: &mut dyn Storage) {
        let (claude, others): (Vec<_>, Vec<_>) = self
            .known
            .iter()
            .partition(|conversation| conversation.provider == Provider::Claude);
        let others: Vec<_> = others
            .into_iter()
            .filter_map(write)
            .chain(self.unread.iter().cloned())
            .collect();
        put(storage, CLAUDE_KEY, &claude);
        put(storage, OTHERS_KEY, &others);
    }
}

fn put<T: serde::Serialize>(storage: &mut dyn Storage, key: &str, list: &[T]) {
    if list.is_empty() {
        storage.remove_string(key);
    } else {
        eframe::set_value(storage, key, &list);
    }
}

/// Nada, si le falta algo o es de un agente que esta versión no conoce.
fn read(entry: &str) -> Option<Conversation> {
    let mut value: Value = serde_json::from_str(entry).ok()?;
    let provider = Provider::from_code(value.get("provider")?.as_str()?)?;
    value["provider"] = serde_json::to_value(provider).ok()?;
    serde_json::from_value(value).ok()
}

fn write(conversation: &Conversation) -> Option<String> {
    let mut value = serde_json::to_value(conversation).ok()?;
    value["provider"] = conversation.provider.code().into();
    Some(value.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::storage::Memory;

    /// Como las deja escritas una versión que solo conoce Claude Code.
    const BEFORE: &str = r#"[(id:"b",title:"dos",workspace:"/ws",folder:"/ws/b",branch:None,date:9),(id:"a",title:"uno",workspace:"/ws",folder:"/ws/a",branch:None,date:7)]"#;
    /// Una de un agente que esta versión no conoce, y una a la que le falta casi todo.
    const UNKNOWN: [&str; 2] = [
        r#"{"id":"z","title":"tres","workspace":"/ws","folder":"/ws/z","branch":null,"date":8,"provider":"futuro","extra":1}"#,
        r#"{"provider":"claude"}"#,
    ];

    fn ids(known: &Conversations) -> Vec<&str> {
        known.known.iter().map(|known| known.id.as_str()).collect()
    }

    #[test]
    fn one_saved_without_its_agent_is_from_claude() {
        let mut memory = Memory::default();
        memory.set_string(CLAUDE_KEY, BEFORE.into());
        let known = Conversations::load(Some(&memory));
        assert_eq!(ids(&known), ["b", "a"]);
        assert!(
            known
                .known
                .iter()
                .all(|known| known.provider == Provider::Claude)
        );
    }

    #[test]
    fn what_is_not_understood_is_kept_and_not_offered() {
        let mut memory = Memory::default();
        memory.set_string(CLAUDE_KEY, BEFORE.into());
        eframe::set_value(&mut memory, OTHERS_KEY, &UNKNOWN.to_vec());
        for _ in 0..2 {
            let known = Conversations::load(Some(&memory));
            assert_eq!(ids(&known), ["b", "a"]);
            known.save(&mut memory);
        }
        let kept: Vec<String> = eframe::get_value(&memory, OTHERS_KEY).unwrap();
        assert_eq!(kept, UNKNOWN);
    }

    #[test]
    fn an_earlier_version_reads_its_own_and_loses_none() {
        let mut memory = Memory::default();
        memory.set_string(CLAUDE_KEY, BEFORE.into());
        eframe::set_value(&mut memory, OTHERS_KEY, &UNKNOWN.to_vec());
        Conversations::load(Some(&memory)).save(&mut memory);

        // Lo que hace la versión anterior: lee la lista de una vez, y la vuelve a escribir.
        let earlier: Vec<Conversation> = eframe::get_value(&memory, CLAUDE_KEY).unwrap();
        assert_eq!(earlier.len(), 2);
        eframe::set_value(&mut memory, CLAUDE_KEY, &earlier);

        let known = Conversations::load(Some(&memory));
        assert_eq!(ids(&known), ["b", "a"]);
        assert_eq!(known.unread, UNKNOWN);
    }

    #[test]
    fn one_of_another_agent_is_written_apart_and_read_back() {
        let of = |id: &str, date, provider| Conversation {
            id: id.into(),
            title: "cuatro".into(),
            workspace: "/ws".into(),
            folder: "/ws/c".into(),
            branch: Some("main".into()),
            date,
            provider,
        };
        let known = Conversations {
            known: vec![of("c", 11, Provider::Codex), of("d", 10, Provider::Claude)],
            unread: Vec::new(),
        };
        let mut memory = Memory::default();
        known.save(&mut memory);

        let claude: Vec<Conversation> = eframe::get_value(&memory, CLAUDE_KEY).unwrap();
        assert_eq!(claude, [of("d", 10, Provider::Claude)]);
        let others: Vec<String> = eframe::get_value(&memory, OTHERS_KEY).unwrap();
        assert_eq!(others.len(), 1);
        assert!(others[0].contains(r#""provider":"codex""#), "{}", others[0]);
        assert_eq!(Conversations::load(Some(&memory)).known, known.known);
    }

    #[test]
    fn forgetting_everything_leaves_nothing_written() {
        let mut memory = Memory::default();
        memory.set_string(CLAUDE_KEY, BEFORE.into());
        eframe::set_value(&mut memory, OTHERS_KEY, &UNKNOWN.to_vec());
        Conversations::default().save(&mut memory);
        for key in KEYS {
            assert_eq!(memory.get_string(key), None, "{key}");
        }
    }
}
