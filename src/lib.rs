//! RepoDeck: entorno gráfico para trabajar con Claude Code sobre varios repos a la vez.

pub mod agents;
pub mod app;
pub mod bridge;
pub mod claude_settings;
pub mod config_file;
mod dates;
pub mod diff;
pub mod frontmatter;
pub mod git;
pub mod github;
mod home;
pub mod i18n;
pub mod launch;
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
mod signin;
pub mod skills;
mod style;
pub mod terminal;
mod theme;
pub mod tools;
mod welcome;
pub mod workspace;

// Un texto que falte en un idioma sale en español.
rust_i18n::i18n!("locales", fallback = "es");
