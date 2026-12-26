//! The git repository of a project folder or split project (roadmap 3.29), read through the git installed on the
//! computer: the project at a revision, what is under way in the work tree, and the state of the repository with the
//! changes not committed ([`status`]). The command line and the editor share it; no UI.

mod repo;
pub mod status;

pub use repo::*;
