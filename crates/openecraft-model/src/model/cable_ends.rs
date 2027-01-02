//! The rules that say which end of a cable is its source (roadmap F09.6). Part of the wire
//! settings, so that they go along with them to other projects and into settings schemes.

use super::ConnectionEnd;
use serde::{Deserialize, Serialize};

/// A rule: of the two ends of a cable the one it finds is `end`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndRule {
    pub by: EndBy,
    /// Identifying letters separated by blanks ([`EndBy::Letters`]).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub letters: String,
    pub end: ConnectionEnd,
}

/// Which end a rule finds. Where it finds none or cannot tell the two apart, the next rule decides.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndBy {
    /// The end at a terminal or plug, when the other is at none.
    Terminal,
    /// The end whose structure identifiers come first in the structure management.
    Structure,
    /// The end whose device has the letters of the rule, when the other has not.
    Letters,
    /// The end whose device tag comes first, numbers by their value.
    Tag,
}

impl EndBy {
    pub const ALL: [EndBy; 4] = [EndBy::Terminal, EndBy::Structure, EndBy::Letters, EndBy::Tag];

    pub fn key(self) -> &'static str {
        match self {
            EndBy::Terminal => "terminal",
            EndBy::Structure => "structure",
            EndBy::Letters => "letters",
            EndBy::Tag => "tag",
        }
    }

    pub fn from_key(key: &str) -> Option<EndBy> {
        EndBy::ALL.into_iter().find(|b| b.key() == key.trim().to_ascii_lowercase())
    }
}

impl EndRule {
    pub fn new(by: EndBy, letters: &str, end: ConnectionEnd) -> EndRule {
        EndRule { by, letters: letters.into(), end }
    }
}

/// The rules of a project in their order: the first that tells the ends of a cable apart decides.
/// None, as in a project of before there were rules: the order of the drawing.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EndRules(pub Vec<EndRule>);

impl EndRules {
    /// The rules of a new project.
    pub fn standard() -> EndRules {
        use ConnectionEnd::{Source, Target};
        EndRules(vec![EndRule::new(EndBy::Terminal, "", Source), EndRule::new(EndBy::Structure, "", Source), EndRule::new(EndBy::Letters, "X", Target), EndRule::new(EndBy::Tag, "", Source)])
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}
