//! Las pantallas, cada una con lo que hace.

pub(crate) mod action;
pub(crate) mod home;
pub(crate) mod palette;
pub mod panel;
pub mod publish;
pub mod repo;
pub(crate) mod settings;
pub mod specs;
pub(crate) mod welcome;
pub(crate) mod work;

/// Para `tests/verificaciones.rs`.
#[doc(hidden)]
pub use work::checks as verification;
