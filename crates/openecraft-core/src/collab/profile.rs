//! The profile of an account of the project server (roadmap F20.1): who is behind a user name and how to reach them.
//! The server tells it with the users who have a project open ([`Present`]), so that whoever meets their lock can ask
//! them for it.

use serde::{Deserialize, Serialize};

/// Longest value of a profile, in characters.
const MAX_CHARS: usize = 200;

/// What an account tells the others about its user; every value may be empty.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub full_name: String,
    /// Short sign of the user in the company, e.g. initials.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub code: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub phone: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub email: String,
}

impl Profile {
    pub fn is_empty(&self) -> bool {
        self.values().iter().all(|v| v.is_empty())
    }

    fn values(&self) -> [&String; 4] {
        [&self.full_name, &self.code, &self.phone, &self.email]
    }

    /// The values without blanks around them; an error for one that does not fit on a line.
    pub fn checked(mut self) -> Result<Profile, String> {
        for v in [&mut self.full_name, &mut self.code, &mut self.phone, &mut self.email] {
            *v = v.trim().to_string();
            if v.chars().any(char::is_control) || v.chars().count() > MAX_CHARS {
                return Err(format!("a value of a profile is one line of at most {MAX_CHARS} characters"));
            }
        }
        Ok(self)
    }

    /// The values there are, e.g. `Anna Berg, AB, +49 30 1234, anna@example.com`.
    pub fn text(&self) -> String {
        self.values().into_iter().filter(|v| !v.is_empty()).map(String::as_str).collect::<Vec<_>>().join(", ")
    }
}

/// A user who has the project open.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Present {
    pub user: String,
    #[serde(skip_serializing_if = "Profile::is_empty")]
    pub profile: Profile,
}

/// The user name with the profile `people` has of it, e.g. `anna (Anna Berg, +49 30 1234)`.
pub fn named(people: &[Present], user: &str) -> String {
    match people.iter().find(|p| p.user.eq_ignore_ascii_case(user)).map(|p| p.profile.text()) {
        Some(text) if !text.is_empty() => format!("{user} ({text})"),
        _ => user.to_string(),
    }
}

#[cfg(test)]
mod tests;
