//! Accounts of the project server from a table (roadmap F01.10): CSV with a header, one account per line, read here and
//! taken by the server as a whole or not at all (`POST /api/v1/users`).

use super::{Profile, ProjectRole, UserUpdate};
use serde::{Deserialize, Serialize};

/// The columns, in the order of the template; only `name` is needed.
pub const COLUMNS: [&str; 10] = ["name", "role", "projects", "groups", "full_name", "code", "phone", "email", "password", "provider"];

/// Most accounts of one table.
pub const MAX_USERS: usize = 2000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UserImport {
    pub csv: String,
    /// Take it over; otherwise only tell what it would do.
    pub apply: bool,
}

/// What the import does with an account.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    New,
    Changed,
    #[default]
    Unchanged,
    /// See [`ImportedUser::error`]; nothing of the table is taken over then.
    Refused,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ImportedUser {
    /// Row of the table, the header is 1 (empty rows are not counted).
    pub row: usize,
    pub name: String,
    pub outcome: Outcome,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub error: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UserImportResult {
    pub users: Vec<ImportedUser>,
    /// The accounts are stored.
    pub applied: bool,
}

/// An account of the table. What its row leaves empty is not in it: the account keeps it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub row: usize,
    pub name: String,
    pub role: Option<ProjectRole>,
    pub projects: Option<Vec<String>>,
    pub groups: Option<Vec<String>>,
    pub profile: Profile,
    pub password: Option<String>,
    /// Directory the user signs in with.
    pub provider: String,
    /// Why the row cannot be read.
    pub error: Option<String>,
}

impl Row {
    /// The row as a change of the account `user`, none for a new one.
    pub fn update(&self, user: Option<&super::ProjectUser>) -> UserUpdate {
        let old = user.cloned().unwrap_or_default();
        let or = |new: &String, old: String| if new.is_empty() { old } else { new.clone() };
        UserUpdate {
            // An account that is there keeps its password.
            password: self.password.clone().filter(|_| user.is_none()),
            role: self.role.or(old.role),
            projects: self.projects.clone().unwrap_or(old.projects),
            groups: self.groups.clone(),
            profile: Some(Profile {
                full_name: or(&self.profile.full_name, old.profile.full_name),
                code: or(&self.profile.code, old.profile.code),
                phone: or(&self.profile.phone, old.profile.phone),
                email: or(&self.profile.email, old.profile.email),
            }),
        }
    }
}

/// The accounts of a CSV table (separator `;` or `,`). Several projects or groups of a cell are separated by `|`.
pub fn rows(csv: &str) -> Result<Vec<Row>, String> {
    let mut table = openecraft_parts::parse_csv(csv.trim_start_matches('\u{feff}')).into_iter();
    let header: Vec<String> = table.next().unwrap_or_default().iter().map(|h| h.trim().to_lowercase().replace([' ', '-'], "_")).collect();
    if let Some(h) = header.iter().find(|h| !h.is_empty() && !COLUMNS.contains(&h.as_str())) {
        return Err(format!("unknown column '{h}'; the columns are {}", COLUMNS.join(", ")));
    }
    if let Some(h) = header.iter().enumerate().find(|(i, h)| !h.is_empty() && header[..*i].contains(h)).map(|(_, h)| h) {
        return Err(format!("the column '{h}' is there twice"));
    }
    if !header.iter().any(|h| h == "name") {
        return Err("the table needs a header with the column 'name'".into());
    }
    let mut out: Vec<Row> = Vec::new();
    for (i, cells) in table.enumerate() {
        if out.len() == MAX_USERS {
            return Err(format!("the table has more than {MAX_USERS} users"));
        }
        let cell = |column: &str| header.iter().position(|h| h == column).and_then(|c| cells.get(c)).map(|v| v.trim()).unwrap_or_default();
        let list = |column: &str| {
            let values: Vec<String> = cell(column).split('|').map(|v| v.trim().to_string()).filter(|v| !v.is_empty()).collect();
            (!values.is_empty()).then_some(values)
        };
        let role = cell("role").to_lowercase();
        let found = ProjectRole::ALL.into_iter().find(|r| r.name() == role);
        let name = cell("name").to_string();
        let error = if found.is_none() && !role.is_empty() {
            Some(format!("unknown role '{role}' (viewer, reviewer, editor, manager or admin)"))
        } else if out.iter().any(|r| r.name.eq_ignore_ascii_case(&name)) {
            Some(format!("the user '{name}' is there twice"))
        } else {
            None
        };
        out.push(Row {
            row: i + 2,
            role: found,
            projects: list("projects"),
            groups: list("groups"),
            profile: Profile { full_name: cell("full_name").into(), code: cell("code").into(), phone: cell("phone").into(), email: cell("email").into() },
            password: Some(cell("password").to_string()).filter(|p| !p.is_empty()),
            provider: cell("provider").into(),
            name,
            error,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
