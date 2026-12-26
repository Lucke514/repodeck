//! RepoDeck: entorno gráfico para trabajar con Claude Code sobre varios repos a la vez.

pub mod agents;
pub mod app;
pub mod bridge;
pub mod claude;
pub mod claude_settings;
pub mod config_file;
pub mod conversations;
mod dates;
pub mod diff;
pub mod draft;
pub mod frontmatter;
pub mod git;
pub mod github;
mod home;
pub mod i18n;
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

// Un texto que falte en un idioma sale en español.
rust_i18n::i18n!("locales", fallback = "es");
