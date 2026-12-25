//! Which external plugins may start (roadmap 2.52, `docs/roadmap/plans/2-52-plugin-trust.md`): the digest of the files
//! of a plugin ([`files`]), the signature over it ([`signature`]) and the gate `Plugins::load_dir` asks ([`gate`]).

pub mod answers;
pub mod files;
pub mod gate;
pub mod signature;
#[cfg(test)]
mod testing;

pub use gate::{Entry, Trust, Unanswered};
