//! Data of `crate::config` that the project file holds (see `docs/architecture.md`).


use crate::model::macro_box::MadeBy;
use crate::model::{BTreeMap, Project};
use serde::{Deserialize, Serialize};
use openecraft_i18n::tr_fmt;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Configuration {
    pub options: Vec<ConfigOption>,
    pub rules: Vec<Rule>,
    /// The configurations of the project (roadmap 2.24).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub instances: Vec<ConfigInstance>,
}

/// A configuration: a macro with the values somebody gave it. What it contains with them is computed
/// (`macro_class::instances` of `openecraft-design`), never stored.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ConfigInstance {
    pub id: u64,
    pub name: String,
    /// The macro, one the project keeps ([`Project::component_classes`]) with every macro it can contain.
    #[serde(rename = "macro")]
    pub macro_name: String,
    /// The values given, not those that follow from them.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String, String>,
    /// The structure identifiers of the whole configuration by aspect (`function`, `location`).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub structure: BTreeMap<String, String>,
    /// The section its pages come into; 0, or one that is gone: none.
    #[serde(skip_serializing_if = "crate::model::is_zero")]
    pub section: u64,
    /// What somebody decided for single components, by their path (`pump[2]/starter`; empty: the macro itself).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub pins: BTreeMap<String, Pin>,
}

/// The decision for one component; it wins over the rule `enable`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pin {
    On,
    /// Switched off, with everything below it.
    Off,
    /// There, but its page belongs to the user and is not generated; what is below it is.
    Detached,
}

/// Inserts a page macro when the condition holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Rule {
    /// Names the rule in what it generates; stays when rules are added or removed. Empty until the
    /// first run in projects of older versions.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub key: String,
    #[serde(rename = "macro")]
    pub macro_name: String,
    /// Variant of the macro; empty: its first variant.
    pub variant: String,
    /// Placeholder values `KEY=value; KEY2=value` (may use `{OPTION}`).
    pub values: String,
    /// `OPTION=value`, `OPTION!=value`, `OPTION=a|b`, joined by `&`; empty: always.
    pub condition: String,
}

/// An option with its choices and the chosen value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ConfigOption {
    pub name: String,
    /// Allowed values; empty: any value.
    pub choices: Vec<String>,
    pub value: String,
}

/// A part of a condition: the option has one of the values, or with `negated` none of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clause<'a> {
    pub option: &'a str,
    pub values: Vec<&'a str>,
    pub negated: bool,
}

/// The parts of a condition ([`Rule::condition`]), all of which have to hold.
pub fn clauses(condition: &str) -> impl Iterator<Item = Result<Clause<'_>, String>> {
    condition.split('&').map(str::trim).filter(|c| !c.is_empty()).map(|clause| {
        let (name, values, negated) = match clause.split_once("!=") {
            Some((n, v)) => (n, v, true),
            None => match clause.split_once('=') {
                Some((n, v)) => (n, v, false),
                None => return Err(tr_fmt!("Condition '{}' needs OPTION=value", clause)),
            },
        };
        // `A == b` is a typo of `A=b`, not a comparison with "= b".
        if name.trim().is_empty() || values.trim_start().starts_with('=') {
            return Err(tr_fmt!("Condition '{}' needs OPTION=value", clause));
        }
        Ok(Clause { option: name.trim(), values: values.split('|').map(str::trim).collect(), negated })
    })
}

impl Configuration {
    pub fn is_empty(&self) -> bool {
        self.options.is_empty() && self.rules.is_empty() && self.instances.is_empty()
    }

    pub fn option(&self, name: &str) -> Option<&ConfigOption> {
        self.options.iter().find(|o| o.name == name)
    }

    /// The rule that generated something, with its number from 1; none once it is deleted.
    pub fn rule(&self, by: &MadeBy) -> Option<(usize, &Rule)> {
        self.rules.iter().enumerate().find(|(_, r)| by.instance == 0 && r.key == by.path).map(|(i, r)| (i + 1, r))
    }

    pub fn instance(&self, id: u64) -> Option<&ConfigInstance> {
        self.instances.iter().find(|i| i.id == id)
    }

    /// Option values by name.
    pub fn values(&self) -> BTreeMap<String, String> {
        self.options.iter().map(|o| (o.name.clone(), o.value.clone())).collect()
    }

    /// Whether a condition holds for the chosen option values.
    pub fn holds(&self, condition: &str) -> Result<bool, String> {
        for clause in clauses(condition) {
            let Clause { option, values, negated } = clause?;
            let Some(o) = self.option(option) else { return Err(tr_fmt!("Unknown option {}", option)) };
            if values.contains(&o.value.trim()) == negated {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

impl Project {
    /// A key for a new rule: none a rule has, nor one of a deleted rule whose page is still there.
    pub fn new_rule_key(&self) -> String {
        let used = |key: &str| self.configuration.rules.iter().any(|r| r.key == key) || self.whole_pages().filter_map(|p| p.made_by.as_ref()).any(|by| by.instance == 0 && by.path == key);
        (1..).map(|n| format!("rule{n}")).find(|key| !used(key)).unwrap_or_default()
    }

    /// Gives the rules without a key one, and the later of two rules that have the same (merged projects).
    pub fn name_rules(&mut self) {
        for i in 0..self.configuration.rules.len() {
            let key = &self.configuration.rules[i].key;
            if key.is_empty() || self.configuration.rules[..i].iter().any(|r| r.key == *key) {
                self.configuration.rules[i].key = self.new_rule_key();
            }
        }
    }
}
