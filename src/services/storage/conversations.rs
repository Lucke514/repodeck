//! Dónde quedan guardadas las conversaciones.

use eframe::Storage;

use crate::core::conversations::Conversations;

pub const KEY: &str = "conversations";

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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::provider::Provider;
    use crate::services::storage::Memory;

    #[test]
    fn one_saved_without_its_agent_is_from_claude() {
        let mut memory = Memory::default();
        // Como las dejó escritas una versión anterior.
        let saved = r#"[(id:"a",title:"uno",workspace:"/ws",folder:"/ws/a",branch:None,date:7)]"#;
        memory.set_string(KEY, saved.into());
        let known = Conversations::load(Some(&memory));
        let providers: Vec<_> = known.0.iter().map(|known| known.provider).collect();
        assert_eq!(providers, [Provider::Claude]);
    }
}
