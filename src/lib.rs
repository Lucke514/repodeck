//! RepoDeck: entorno gráfico para trabajar con Claude Code sobre varios repos a la vez.

pub mod app;
pub mod claude_settings;
pub mod git;
pub mod i18n;
pub mod terminal;
pub mod update;
pub mod update_view;
pub mod workspace;

// Un texto que falte en un idioma sale en español.
rust_i18n::i18n!("locales", fallback = "es");
