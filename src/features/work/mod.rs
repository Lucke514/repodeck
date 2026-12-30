//! La pantalla de trabajo: los workspaces abiertos, sus agentes y sus repos.

pub mod agent;
pub mod broken_commits;
pub mod check_results;
pub mod checks;
pub mod closing;
mod continue_with;
mod conversation;
mod desk;
pub mod dialog;
mod git_gate;
mod limits;
pub mod new_agent;
pub mod notices;
pub mod overview;
pub mod profile_card;
pub mod repo;
mod review;
pub mod screen;
mod screen_state;
mod seen;
mod session;
pub mod settings;
pub mod sidebar;
pub mod tabs;
pub mod tray;
mod workbench;

use std::time::Duration;

pub use continue_with::Continuation;
pub use desk::{Desk, View};
pub use review::Parcel;
pub use screen_state::Screen;
pub use seen::{LastSeen, Seen};
pub use session::{Hold, Session, Work};
pub use workbench::{Page, Workbench, shortcut_mods};

pub const REFRESH_EVERY: Duration = Duration::from_secs(15);
