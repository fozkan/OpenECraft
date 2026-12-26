//! The git repository of a project folder or split project (roadmap 3.29), through the git installed on the computer: the
//! project at a revision, what is under way in the work tree, the state of the repository with the changes not committed
//! ([`status`]), the pages that look different between two of its commits ([`pages`]), its set-up for OpenECraft
//! ([`setup`]), a commit of the project ([`commit`]), its branches ([`branches`]) and linked work trees ([`worktrees`]), fetch, pull and push ([`sync`]) with the
//! check before a merge ([`merge_check`]), the conflicts of one ([`conflicts`]) and the programs it names itself ([`foreign`]). The command line and the editor
//! share it; no UI.

pub mod branches;
pub mod commit;
pub mod conflicts;
pub mod foreign;
pub mod merge_check;
pub mod pages;
mod repo;
mod run;
pub mod setup;
pub mod status;
pub mod sync;
#[cfg(test)]
mod testing;
pub mod worktrees;

pub use repo::*;
