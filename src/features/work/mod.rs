//! La pantalla de trabajo: los workspaces abiertos, sus agentes y sus repos.

pub mod agent;
pub mod closing;
mod desk;
pub mod new_agent;
pub mod overview;
pub mod profile_card;
pub mod repo;
mod session;
pub mod settings;
pub mod sidebar;
pub mod tabs;

use std::time::Duration;

pub use desk::{Desk, View};
pub use session::{Session, Work};

pub const REFRESH_EVERY: Duration = Duration::from_secs(15);
