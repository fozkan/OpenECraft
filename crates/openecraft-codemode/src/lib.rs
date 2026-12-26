//! Sandboxed JavaScript execution against OpenECraft's command registry (roadmap 2.50, ADR 0018).
//!
//! Each run creates an ephemeral JS runtime with no filesystem, network, timers or dynamic `eval`,
//! exposes only the registered commands visible to the caller on a frozen `oec` global object,
//! and drops the runtime on exit.

pub mod boa;
pub mod dts;

pub use boa::BoaEngine;
pub use dts::{render_api_dts, render_command_ts};

use openecraft_base::error_kind::{coded, ErrorKind};
use openecraft_base::params::Param;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::fmt;

/// Tools that must never be invoked from inside a `run_code` program (anti-reentrancy and session boundaries).
pub const FORBIDDEN_COMMANDS: &[&str] = &[
    "run_code",
    "batch",
    "run_script",
    "undo",
    "redo",
    "find_tools",
    "describe_tool",
    "call_tool",
    "open_project",
    "new_project",
    "save_project",
    "import_project",
    "convert_project",
    // Decisions of a person: who enters a shared folder, and what of a branch reaches the project.
    "share_approve",
    "share_deny",
    "share_confirm_host",
    "branch_merge",
    // Its conflicts are such a decision too.
    "branch_update",
];

/// Returns `true` when `name` is barred from being called inside a `run_code` program.
pub fn is_forbidden(name: &str) -> bool {
    FORBIDDEN_COMMANDS.contains(&name)
}

/// Resource budgets enforced on every `run_code` execution.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limits {
    pub max_loop_iterations: u64,
    pub max_recursion: usize,
    pub max_stack_size: usize,
    pub max_calls: usize,
    pub max_log_bytes: usize,
    pub max_result_bytes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_loop_iterations: 200_000,
            max_recursion: 64,
            max_stack_size: 1024,
            max_calls: 10_000,
            max_log_bytes: 64 * 1024,
            max_result_bytes: 256 * 1024,
        }
    }
}

/// Whether `run_code` previews changes or commits them as one undo step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunMode {
    DryRun,
    #[default]
    Apply,
}

/// Which resource limit stopped a program.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BudgetKind {
    LoopIterations,
    Recursion,
    Stack,
    HostCalls,
    ResultSize,
}

impl fmt::Display for BudgetKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BudgetKind::LoopIterations => write!(f, "loop iteration limit"),
            BudgetKind::Recursion => write!(f, "recursion limit"),
            BudgetKind::Stack => write!(f, "stack size limit"),
            BudgetKind::HostCalls => write!(f, "command call limit"),
            BudgetKind::ResultSize => write!(f, "result size limit"),
        }
    }
}

/// Structured failure from running a JavaScript program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExecError {
    Syntax(String),
    Runtime(String),
    BudgetExceeded(BudgetKind),
    Cancelled,
    Refused(String),
    CommandFailed {
        call_index: usize,
        command: String,
        kind: ErrorKind,
        message: String,
    },
}

impl ExecError {
    /// Converts into OpenECraft's coded error string so MCP and CLI preserve `ErrorKind`.
    pub fn into_coded(self) -> String {
        match self {
            ExecError::Refused(msg) => coded(ErrorKind::Refused, msg),
            ExecError::Cancelled => coded(ErrorKind::Cancelled, "code mode execution cancelled".to_string()),
            ExecError::BudgetExceeded(kind) => coded(ErrorKind::Refused, format!("code mode budget exceeded: {kind}")),
            ExecError::Syntax(msg) => format!("JavaScript syntax error: {msg}"),
            ExecError::Runtime(msg) => format!("JavaScript runtime error: {msg}"),
            ExecError::CommandFailed { call_index, command, kind, message } => {
                coded(kind, format!("Command call #{call_index} ({command}) failed: {message}"))
            }
        }
    }
}

impl fmt::Display for ExecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.clone().into_coded())
    }
}

/// Minimal description of a command exposed to the JS sandbox and TypeScript generator.
#[derive(Clone, Debug, PartialEq)]
pub struct CommandSpec {
    pub name: String,
    pub help: String,
    pub params: Vec<Param>,
}

/// Raw output of a single JS evaluation before host diffing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProgramOutput {
    pub result: Value,
    pub logs: Vec<String>,
    pub calls: usize,
}

/// One structured object change returned by a `dry_run`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeSummary {
    pub kind: String,
    pub object: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<u64>,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<u64>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub property: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub old: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub new: String,
}

/// Complete response returned by `run_code`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProgramResult {
    pub result: Value,
    pub logs: Vec<String>,
    pub calls: usize,
    pub applied: bool,
    pub dry_run: bool,
    pub changes_count: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<ChangeSummary>,
}

/// Host callback invoked synchronously for each `oec.<command>(args)` call inside JS.
pub trait CommandBridge {
    fn call(&mut self, name: &str, args: Map<String, Value>) -> Result<Value, String>;
}

/// Swappable JavaScript engine backend (ADR 0018).
pub trait JsEngine: Send + Sync {
    fn eval(
        &self,
        code: &str,
        commands: &[CommandSpec],
        bridge: &mut dyn CommandBridge,
        limits: &Limits,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<ProgramOutput, ExecError>;
}
