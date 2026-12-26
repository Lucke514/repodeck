//! RepoDeck: entorno gráfico para trabajar con Claude Code sobre varios repos a la vez.

pub mod app;
pub mod claude_settings;
pub mod git;
pub mod github;
pub mod i18n;
pub mod profile;
pub mod publish;
mod publish_dialog;
pub mod repo_picker;
mod signin;
mod style;
pub mod terminal;
pub mod tools;
mod welcome;
pub mod workspace;

// Un texto que falte en un idioma sale en español.
rust_i18n::i18n!("locales", fallback = "es");
