//! Lo que habla con el mundo de afuera: GitHub, Claude Code, procesos y actualizaciones.

pub mod agent;
pub mod draft;
pub(crate) mod draft_session;
pub mod environment;
pub mod github;
mod pool;
pub mod publish;
pub(crate) mod publish_flow;
pub mod pull;
pub(crate) mod repo_list;
pub mod storage;
pub mod task;
pub mod terminal;
pub mod tools;
pub mod update;
pub(crate) mod workspace_reader;
pub use agent as claude;
