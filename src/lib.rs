//! RepoDeck: entorno gráfico para trabajar con Claude Code sobre varios repos a la vez.

pub mod app;
pub mod claude;
pub mod core;
pub mod draft;
pub mod github;
mod home;
mod icons;
pub mod launch;
mod markdown;
pub mod panel;
mod place;
mod preferences;
pub mod profile;
pub mod publish;
mod publish_dialog;
mod recents;
pub mod repo_picker;
pub mod scripts;
pub mod sdd;
mod settings;
mod signin;
pub mod skills;
pub mod specs_view;
mod style;
pub mod terminal;
mod theme;
pub mod tools;
pub mod update;
pub mod update_view;
mod welcome;
mod work;
pub mod workspace;
pub use crate::core::agents;
pub use crate::core::bridge;
pub use crate::core::claude_settings;
pub use crate::core::config_file;
pub use crate::core::conversations;
use crate::core::dates;
pub use crate::core::diff;
pub use crate::core::frontmatter;
pub use crate::core::git;
pub use crate::core::i18n;

// Un texto que falte en un idioma sale en español.
rust_i18n::i18n!("locales", fallback = "es");
