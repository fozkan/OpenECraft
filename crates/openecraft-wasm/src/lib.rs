//! The sandbox of WASM plugins (roadmap 2.13, ADR 0018): a module gets a request as bytes and answers with bytes.
//!
//! The module is given nothing to import, so it has no way to files, the network, a clock or random numbers: one that
//! asks for any of them is refused when it is opened. Every request runs in an instance of its own, within a budget of
//! fuel (counted instructions, never the clock) and of memory. An answer therefore depends on the module and the request
//! alone and is the same on every computer and in the browser, as the queries that keep it need
//! (`docs/architecture/queries.md`).
//!
//! A module exports `memory`, `oec_alloc(len: i32) -> i32`, which gives the address the host writes a request to, and
//! `oec_request(address: i32, len: i32) -> i64`, which answers it: the address of the answer in the upper 32 bits, its
//! length in the lower ones.

mod sandbox;

pub use sandbox::{Error, Limits, Sandbox};
