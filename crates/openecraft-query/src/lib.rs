//! Incremental query engine (roadmap 2.4, `docs/architecture.md`).
//!
//! A query is a function of a [`Db`] and an argument. Whatever it reads (inputs and
//! other queries) is recorded; after an input changed, [`Db::get`] recomputes only the
//! queries that read it, and stops the chain where a recomputed value equals the old
//! one (early cut-off). Inputs have a [`Durability`]: a result that depends on
//! durable inputs only is not even checked after an edit of a volatile one.
//! No UI, no platform code, no threads: a [`Cancel`] token ends a running evaluation.

mod db;
mod key;
mod shared;

pub use db::{Cancel, Db, Durability, Error, Query, Revision, Size, KEEP_TURNS};
pub use key::{Fnv, Key, StableKey};
