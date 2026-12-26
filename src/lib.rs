//! RepoDeck: entorno gráfico para trabajar con Claude Code sobre varios repos a la vez.

pub mod app;
pub mod core;
mod home;
mod icons;
mod markdown;
pub mod panel;
mod publish_dialog;
pub mod repo_picker;
pub mod services;
mod settings;
mod signin;
pub mod specs_view;
mod style;
mod theme;
pub mod update_view;
mod welcome;
mod work;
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
use crate::core::place;
use crate::core::preferences;
pub use crate::core::profile;
use crate::core::recents;
pub use crate::core::scripts;
pub use crate::core::sdd;
pub use crate::core::skills;
pub use crate::core::workspace;
pub use crate::services::claude;
pub use crate::services::draft;
pub use crate::services::github;
pub use crate::services::launch;
pub use crate::services::publish;
pub use crate::services::terminal;
pub use crate::services::tools;
pub use crate::services::update;

// Un texto que falte en un idioma sale en español.
rust_i18n::i18n!("locales", fallback = "es");
