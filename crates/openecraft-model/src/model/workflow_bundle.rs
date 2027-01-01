//! Workflow bundles (roadmap 2.53, `docs/roadmap/plans/scheme-editor.md`): a library item that names one scheme per kind,
//! so that one choice sets up a whole workflow such as a supplier handover. A scheme is named by its library ID, so a
//! rename changes nothing; its name is kept beside it only for the message about a scheme that is gone.
//!
//! What the project uses of a kind is where that kind has it (the check scheme, the revision style, …); the kinds
//! without such a place, whose schemes a comparison or an import is given, have it in [`SchemeBundles`]: the one taken
//! where none is named.

use super::Project;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The library kind.
pub const KIND: &str = "workflow_bundle";

/// The kinds of schemes a bundle can name.
pub const SCHEMES: [&str; 6] = ["check_scheme", "comparison_scheme", "import_scheme", "labeling_scheme", "revision_style", "revision_index_scheme"];

/// A scheme a bundle names.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Named {
    /// Its library ID.
    pub id: String,
    /// The name it had, only shown.
    pub name: String,
}

/// A bundle of schemes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkflowBundle {
    /// Its key as a library item ([`KIND`]).
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// The schemes by their kind ([`SCHEMES`]); a kind it does not name keeps the scheme it has.
    pub schemes: BTreeMap<String, Named>,
}

/// The bundles of a project, and the schemes it uses of the kinds that keep none themselves.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SchemeBundles {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bundles: Vec<WorkflowBundle>,
    /// Library ID of the comparison scheme a project without a common history is compared by; empty: none.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub comparison: String,
    /// Library ID of the import scheme a file is read with; empty: none.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub import: String,
}

impl SchemeBundles {
    pub fn is_default(&self) -> bool {
        *self == SchemeBundles::default()
    }
}

impl Project {
    /// The workflow bundle `name` of the project's standards.
    pub fn library_workflow_bundle(&self, name: &str) -> Option<&WorkflowBundle> {
        self.resolve_with(KIND, name, |s| s.workflow_bundle.iter().find(|x| !x.name.is_empty() && x.name == name))
    }

    /// The name of the scheme of `kind` ([`SCHEMES`]) the project uses; none: none, or one it no longer has.
    pub fn scheme_in_use(&self, kind: &str) -> Option<String> {
        let id = match kind {
            "check_scheme" => return self.checks().scheme.map(|s| s.name.clone()).filter(|n| !n.is_empty()),
            "labeling_scheme" => return Some(self.marking.scheme.clone()).filter(|n| !n.is_empty()),
            "comparison_scheme" => &self.scheme_bundles.comparison,
            "import_scheme" => &self.scheme_bundles.import,
            "revision_style" => &self.revision_marking.style,
            "revision_index_scheme" => &self.revision_marking.index_scheme,
            _ => return None,
        };
        self.scheme_with_id(kind, id)
    }

    /// The name of the scheme of `kind` with the library ID `id`; none for one only a standard has that is not on the list.
    fn scheme_with_id(&self, kind: &str, id: &str) -> Option<String> {
        self.key_of_id(kind, id).filter(|name| self.resolve(kind, name).is_some())
    }

    /// The reference to the scheme `key` of `kind`, by its name or its ID.
    pub fn scheme_named(&self, kind: &str, key: &str) -> Option<Named> {
        let name = self.scheme_with_id(kind, key).or_else(|| self.resolve(kind, key).filter(|_| !key.is_empty()).map(|_| key.to_string()))?;
        Some(Named { id: self.id_of_key(kind, &name)?, name })
    }

    /// Uses the scheme of `kind` with the library ID `id`, which the project has.
    fn use_scheme(&mut self, kind: &str, id: &str, name: String) {
        match kind {
            "check_scheme" => self.check_settings.scheme_id = id.to_string(),
            // The labeling schemes are chosen by name: the built-in ones have no ID.
            "labeling_scheme" => self.marking.scheme = name,
            "comparison_scheme" => self.scheme_bundles.comparison = id.to_string(),
            "import_scheme" => self.scheme_bundles.import = id.to_string(),
            "revision_style" => self.revision_marking.style = id.to_string(),
            "revision_index_scheme" => self.revision_marking.index_scheme = id.to_string(),
            _ => {}
        }
    }

    /// The scheme of `kind` a bundle names, as the project has it: the one with its ID, else the one with its name, which
    /// keeps the project's ID when a library sync matches it by its key.
    pub fn bundled_scheme(&self, kind: &str, named: &Named) -> Option<Named> {
        if !SCHEMES.contains(&kind) {
            return None;
        }
        match self.scheme_with_id(kind, &named.id) {
            Some(name) => Some(Named { id: named.id.clone(), name }),
            None => self.scheme_named(kind, &named.name),
        }
    }

    /// The schemes of `bundle` the project does not have, by kind, with the names they had.
    pub fn missing_schemes(&self, bundle: &WorkflowBundle) -> Vec<(String, String)> {
        let missing = bundle.schemes.iter().filter(|(kind, s)| self.bundled_scheme(kind, s).is_none());
        missing.map(|(kind, s)| (kind.clone(), if s.name.is_empty() { s.id.clone() } else { s.name.clone() })).collect()
    }

    /// Uses every scheme `bundle` names; the kinds it does not name keep theirs. With a scheme missing
    /// ([`Project::missing_schemes`], returned) nothing changes.
    pub fn use_workflow_bundle(&mut self, bundle: &WorkflowBundle) -> Result<(), Vec<(String, String)>> {
        let missing = self.missing_schemes(bundle);
        if !missing.is_empty() {
            return Err(missing);
        }
        if bundle.schemes.contains_key("check_scheme") {
            self.check_settings.upgrade();
        }
        for (kind, s) in &bundle.schemes {
            if let Some(found) = self.bundled_scheme(kind, s) {
                self.use_scheme(kind, &found.id, found.name);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
