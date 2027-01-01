//! Accounts from a table (`POST /api/v1/users`, roadmap F01.10): every row is a change of an account as
//! [`super::save_user`] makes it, taken over all together or not at all.

use super::{bad, blocking, server, AccountChange, AppError, AppState, Result};
use axum::extract::State;
use axum::http::HeaderMap;
use axum::Json;
use openecraft_auth::ClientIp;
use openecraft_core::collab::{user_rows, ImportRow, ImportedUser, Outcome, UserImport, UserImportResult};

pub async fn import_users(State(state): State<AppState>, ClientIp(client): ClientIp, headers: HeaderMap, Json(req): Json<UserImport>) -> Result<Json<UserImportResult>> {
    let accounts = {
        let (server, caller) = server(&state, &headers)?;
        caller.admin(client)?;
        server.user_list()
    };
    let table = user_rows(&req.csv).map_err(bad)?;
    // The hashes of the passwords take long: made while the server works for others.
    let changes: Vec<(ImportRow, Result<AccountChange>)> = blocking(move || {
        let change = |row: ImportRow| {
            let user = accounts.iter().find(|u| u.name.eq_ignore_ascii_case(&row.name));
            let change = match &row.error {
                Some(e) => Err(bad(e.clone())),
                None => AccountChange::of(&row.name, row.update(user)).map(|c| AccountChange { provider: Some(row.provider.clone()).filter(|p| !p.is_empty()), ..c }),
            };
            (row, change)
        };
        table.into_iter().map(change).collect()
    })
    .await?;
    let (mut server, caller) = server(&state, &headers)?;
    caller.admin(client)?;
    let before = server.users.accounts.clone();
    let mut users = Vec::new();
    for (row, change) in changes {
        let old = before.iter().find(|a| a.user.name.eq_ignore_ascii_case(&row.name)).map(|a| &a.user);
        let (outcome, error) = match change.and_then(|c| server.change_account(&state.token, c)) {
            Ok(_) if old.is_none() => (Outcome::New, String::new()),
            Ok(user) if old == Some(&user) => (Outcome::Unchanged, String::new()),
            Ok(_) => (Outcome::Changed, String::new()),
            Err(AppError { message, .. }) => (Outcome::Refused, message),
        };
        users.push(ImportedUser { row: row.row, name: row.name, outcome, error });
    }
    let applied = req.apply && users.iter().all(|u| u.outcome != Outcome::Refused);
    if !applied {
        server.users.accounts = before;
    } else if let Err(e) = server.users.save() {
        server.users.accounts = before;
        return Err(e.into());
    } else {
        log::info!("{} users imported", users.len());
    }
    Ok(Json(UserImportResult { users, applied }))
}
