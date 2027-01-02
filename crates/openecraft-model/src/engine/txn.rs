//! A transaction: a group of operations, the unit of undo.

use serde::{Deserialize, Serialize};

use super::object::TypedOp;
use super::op::{FieldValue, Op};

/// Who works on the project; every client has its own undo and redo stacks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ClientId(pub u64);

/// The front end a transaction came from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    /// A person's edit, which the sign-offs rely on (`openecraft_core::signoff`): never the default, a way in that says
    /// nothing is a program's.
    Editor,
    Cli,
    Mcp,
    #[default]
    Plugin,
    Import,
}

/// What made a step that is no direct edit: an event handler of a plugin that answered another step, or a stored script.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cause {
    /// The plugin whose handler answered, or the command of the script (`script_<name>`).
    pub plugin: String,
    /// The last step of the event it answered, by its number in the log; 0 for a script that was called.
    pub seq: u64,
    /// How many answers led here one after another, this one included; 0 for a script that was called.
    pub depth: u32,
}

/// The operation kind of a plugin a step is of (roadmap 2.47). The ops hold what it changed, so that undo, a merge and a
/// replay need no plugin.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Operation {
    /// `<plugin>.<name>`.
    pub kind: String,
    #[serde(skip_serializing_if = "serde_json::Map::is_empty")]
    pub params: serde_json::Map<String, serde_json::Value>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Txn {
    pub client: ClientId,
    pub origin: Origin,
    /// Name of the command that made it (empty for direct edits).
    pub command: String,
    /// Supplied by the caller: the core has no clock on wasm.
    pub time_ms: u64,
    /// Set for an edit of an event handler and of a stored script.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cause: Option<Cause>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub operation: Option<Operation>,
    /// The name a program gave the transaction to send it to the host of its project folder: the host
    /// knows one sent again by it. Empty for one that is not sent.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub sent: String,
    /// Not for the event handlers here to answer: taken over from another program, whose own handlers answer it, or
    /// following from the step before. Only of the running program.
    #[serde(skip)]
    pub told_only: bool,
    /// Who made it: set by the host of a project folder that publishes it to its guests, empty elsewhere.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub author: String,
    /// What others changed of the step since, which its ops no longer hold: a sync brought their changes
    /// ([`super::Engine::rebase_over`]). Only of an undo or redo step.
    #[serde(skip)]
    pub overwritten: Vec<super::Conflict>,
    /// The released pages (ids) the step changed and left released, or deleted, when it was made: it may change them again at its undo and redo. Only of
    /// the running program: a step read back from a file does not tell whether they were released before or after it.
    #[serde(skip)]
    pub released: Vec<u64>,
    pub ops: Vec<Op>,
}

impl Txn {
    pub fn new(client: ClientId, origin: Origin, command: &str, time_ms: u64, ops: Vec<Op>) -> Txn {
        Txn { client, origin, command: command.to_string(), time_ms, cause: None, operation: None, sent: String::new(), told_only: false, author: String::new(), overwritten: Vec::new(), released: Vec::new(), ops }
    }

    /// Takes this transaction back: the inverse ops in reverse order.
    pub fn inverse(&self) -> Txn {
        Txn { ops: self.ops.iter().rev().map(Op::inverse).collect(), ..self.clone() }
    }

    /// Whether it changed items of the library (`Project::library_keys`), as far as the fields
    /// it set tell; a project replaced as a whole is no change of them.
    pub fn changes_library(&self) -> bool {
        self.ops.iter().any(|op| match op {
            Op::Rebase(patch) => patch.changes.iter().any(|c| library_differs(&c.before, &c.after)),
            Op::ReplaceProject => false,
            Op::Typed(TypedOp::PartRow { .. }) => true,
            Op::Typed(TypedOp::SetField { before, after }) => library_differs(before, after),
            Op::Typed(_) => false,
        })
    }
}

/// Whether two values of a field differ in library items: of a field that holds other things
/// too only those are compared.
fn library_differs(before: &FieldValue, after: &FieldValue) -> bool {
    match (before, after) {
        (FieldValue::layout(a), FieldValue::layout(b)) => a.macros != b.macros,
        (FieldValue::electrical(a), FieldValue::electrical(b)) => a.rule_sets != b.rule_sets,
        (FieldValue::languages(a), FieldValue::languages(b)) => a.dictionary != b.dictionary,
        (FieldValue::marking(a), FieldValue::marking(b)) => a.schemes != b.schemes,
        (FieldValue::scheme_bundles(a), FieldValue::scheme_bundles(b)) => a.bundles != b.bundles,
        _ => matches!(after.name(), "parts" | "symbols" | "forms" | "property_db" | "page_templates" | "layers" | "plot_table" | "page_types" | "scripts" | "numbering_schemes" | "comparison_schemes" | "macro_update_schemes" | "component_classes" | "member_numberings" | "designation_schemes" | "parts_import_schemes"),
    }
}

#[cfg(test)]
mod tests;
