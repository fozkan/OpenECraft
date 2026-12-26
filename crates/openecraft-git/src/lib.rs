//! The git repository of a project folder or split project (roadmap 3.29), through the git installed on the computer: the
//! project at a revision, what is under way in the work tree, the state of the repository with the changes not committed
//! ([`status`]), the pages that look different between two of its commits ([`pages`]), its set-up for OpenECraft
//! ([`setup`]), a commit of the project ([`commit`]) and the programs it names itself ([`foreign`]). The command line
//! and the editor share it; no UI.

pub mod commit;
pub mod foreign;
pub mod pages;
mod repo;
pub mod setup;
pub mod status;
#[cfg(test)]
mod testing;

pub use repo::*;
