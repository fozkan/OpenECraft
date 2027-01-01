//! HTTP routes of the project server (see `openecraft_core::collab` for the API).

mod user_import;

use crate::folders::{FolderError, Folders};
use crate::sessions::{LockError, Sessions};
use crate::project_locks::ProjectLocks;
use crate::store::writing::{Begun, Due, Prepared, Write};
use crate::store::Store;
use crate::users::{Account, Users};
use crate::views::{Viewed, Views};
use axum::extract::{DefaultBodyLimit, Path, Query, Request, State};
use axum::http::{header, HeaderMap, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use openecraft_auth::admin::{self, DirectoryEntry, DirectoryTestRequest};
use openecraft_auth::{AccessFile, ClientIp, Directory, SignInError, Throttle};
use openecraft_core::collab::{
    changes, check_section_grants, copy_of, merge, named, save_plan, SavePlan, section_scope, valid_name, with_tied, Access, CopyRequest, CopySource, Contact, CreateRequest, CurrentAccount, FolderList, FolderRename, FolderRequest, Grant, Lock, LockRequest,
    LoginRequest, LoginResponse, ProjectMove,
    InspectionSheet, InspectionUpdate, OpenRequest, Opened, Owned, Policy, Present, Profile, ProjectAccess, ProjectProperties, ProjectRight, ProjectRole, ProjectSummary, ProjectUser, PropertiesUpdate, Right, SaveRequest, SectionRights, ServerInfo, Session, SessionList, Settings, Snapshot, Status, Subject,
    Target, UserProject, UserUpdate, API_PREFIX, SERVER,
};
use openecraft_core::finite::first_not_finite;
use openecraft_core::inspection;
use openecraft_core::model::{FileFormat, Project};
use openecraft_core::structure::page_full_name;
use openecraft_parts::api::error_codes;
use openecraft_parts::api::{bearer_token, token_matches, ApiError, DirectoryTest};
use openecraft_view::ProjectView;
use openecraft_web::TextQuery;
use serde::Serialize;
use std::collections::BTreeSet;
use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;
use tower_http::cors::{Any, CorsLayer};

pub struct Server {
    pub store: Store,
    pub sessions: Sessions,
    pub users: Users,
    pub access: AccessFile<ProjectRight>,
    /// Failed sign-ins per user name.
    pub throttle: Throttle,
    /// The projects viewed on the web page.
    pub views: Views,
}

impl Server {
    /// Without token, accounts and directories everyone may do everything.
    fn open_access(&self, token: &Option<String>) -> bool {
        token.is_none() && self.users.accounts.is_empty() && self.access.config.directories.is_empty()
    }

    /// True if a change (the users `after` under `policy`) would leave no one who
    /// manages users where someone does now (without server token, nobody else could).
    fn loses_admin(&self, token: &Option<String>, policy: &Policy<ProjectRight>, after: &[ProjectUser]) -> bool {
        let admin = |policy: &Policy<ProjectRight>, u: &ProjectUser| policy.access(&u.identity(), &u.grants()).with(policy.anonymous_access()).allows(SERVER, ProjectRight::Administer);
        let now = &self.access.config.policy;
        token.is_none() && self.users.accounts.iter().any(|a| admin(now, &a.user)) && !after.iter().any(|u| admin(policy, u))
    }

    fn user_list(&self) -> Vec<ProjectUser> {
        self.users.accounts.iter().map(|a| a.user.clone()).collect()
    }

    /// What a user may do: their role, the grants to them and their groups and what
    /// anonymous requests may do.
    fn access_of(&self, user: &ProjectUser) -> Access<ProjectRight> {
        let policy = &self.access.config.policy;
        policy.access(&user.identity(), &user.grants()).with(policy.anonymous_access())
    }
}

/// Who makes a request and what they may do.
#[derive(Clone, Debug, PartialEq)]
pub struct Caller {
    /// A signed-in user; `None` for the server token, open servers and anonymous requests.
    user: Option<String>,
    access: Access<ProjectRight>,
    /// How the caller came in.
    kind: CallerKind,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum CallerKind {
    /// The server token.
    Token,
    /// A server without token, accounts and directories.
    Open,
    User,
    /// No token, with the rights of anonymous requests.
    Anonymous,
}

impl Caller {
    fn rights(&self, project: &str) -> BTreeSet<ProjectRight> {
        self.access.rights(project)
    }

    fn may(&self, project: &str, right: ProjectRight) -> bool {
        self.access.allows(project, right)
    }

    /// The edit rights limited to working sections; none without a grant on one of the project.
    fn sections(&self, project: &str) -> Option<SectionRights> {
        SectionRights::of(&self.access, project)
    }

    /// The right on the whole project or on a working section of it. What it is used for on a section is
    /// judged with [`Caller::admit`] and [`SectionRights::may_lock`].
    fn reaches(&self, project: &str, right: ProjectRight) -> bool {
        self.may(project, right) || self.sections(project).is_some_and(|s| s.reaches(right))
    }

    /// The rights as told to who opens the project: with those on its working sections, so that clients let
    /// the user edit.
    fn offered(&self, project: &str) -> BTreeSet<ProjectRight> {
        ProjectRight::ALL.iter().copied().filter(|r| self.reaches(project, *r)).collect()
    }

    /// Judges a change of the stored project `before` by the grants on working sections.
    fn admit(&self, project: &str, before: &Project, after: &mut Project) -> Result<()> {
        self.sections(project)
            .map_or(Ok(()), |s| s.admit(before, after))
            .map_err(|reason| AppError::new(StatusCode::FORBIDDEN, format!("not saved: {reason}")))
    }

    /// The user name of a request: a signed-in user's own name, otherwise the one sent;
    /// anonymous callers cannot take the name of an account.
    fn name(&self, sent: &str, users: &Users) -> Result<String> {
        match &self.user {
            Some(u) => Ok(u.clone()),
            None => {
                let name = user(sent)?;
                if self.kind == CallerKind::Anonymous && users.accounts.iter().any(|a| a.user.name.eq_ignore_ascii_case(&name)) {
                    return Err(AppError::new(StatusCode::FORBIDDEN, format!("sign in to work as '{name}'")));
                }
                Ok(name)
            }
        }
    }

    /// A signed-in user may only use their own sessions.
    fn owns(&self, session: &Session) -> Result<()> {
        match &self.user {
            Some(u) if !u.eq_ignore_ascii_case(&session.user) => Err(AppError::new(StatusCode::FORBIDDEN, "the session belongs to another user".into())),
            _ => Ok(()),
        }
    }

    /// Projects the caller may not view do not exist for them.
    fn see(&self, project: &str) -> Result<()> {
        if self.may(project, ProjectRight::View) {
            Ok(())
        } else {
            Err(not_found(project))
        }
    }

    fn need(&self, project: &str, right: ProjectRight) -> Result<()> {
        self.see(project)?;
        if self.may(project, right) { Ok(()) } else { Err(lacks(project, right)) }
    }

    /// The right on the project or a working section of it.
    fn need_reach(&self, project: &str, right: ProjectRight) -> Result<()> {
        self.see(project)?;
        if self.reaches(project, right) { Ok(()) } else { Err(lacks(project, right)) }
    }

    /// The folders are shared by all users: who may create projects anywhere sorts them.
    fn organize(&self) -> Result<()> {
        if self.may(SERVER, ProjectRight::Create) {
            Ok(())
        } else {
            Err(AppError::new(StatusCode::FORBIDDEN, format!("you lack the right '{}' on the whole server to change the folders", ProjectRight::Create.name())))
        }
    }

    /// Users and access are managed by administrators; on an open server only from the
    /// machine it runs on (`client`), so that nobody else takes it over by creating the
    /// first administrator.
    fn admin(&self, client: Option<std::net::IpAddr>) -> Result<()> {
        if self.kind == CallerKind::Open && client.is_some_and(|c| !c.is_loopback()) {
            return Err(AppError::new(StatusCode::FORBIDDEN, "a server without access token or user accounts manages its users on its own machine only (or start it with --admin-user)".into()));
        }
        if self.may(SERVER, ProjectRight::Administer) {
            Ok(())
        } else {
            Err(AppError::new(StatusCode::FORBIDDEN, "only administrators manage users and access".into()))
        }
    }
}

fn lacks(project: &str, right: ProjectRight) -> AppError {
    AppError::new(StatusCode::FORBIDDEN, format!("you lack the right '{}' on project '{project}'", right.name()))
}

/// The right a target needs.
fn right_of(target: Target) -> ProjectRight {
    if target == Target::Project { ProjectRight::EditProject } else { ProjectRight::EditPages }
}

#[derive(Clone)]
pub struct AppState {
    pub server: Arc<Mutex<Server>>,
    /// Taken before `server` by what changes a project, its sessions or its locks ([`alone`]).
    pub projects: ProjectLocks,
    /// Bearer token required for every request. `None` = open server.
    pub token: Option<String>,
    /// The web page is served (`--web`).
    pub web: bool,
    /// The legal notice of the operator, shown by the web page.
    pub legal: Arc<openecraft_parts::legal::LegalNotice>,
    /// Checks the tokens of Cloudflare Access (`cloudflare_access` of the access settings).
    pub cloudflare: Option<Arc<openecraft_auth::cloudflare::Verifier>>,
    /// Reverse proxies whose headers name the client (`--trusted-proxy`).
    pub trusted_proxies: openecraft_auth::TrustedProxies,
}

/// An error answer: status, message and the kind of the error where the status does not tell it (`code` of
/// [`ApiError`]).
pub struct AppError {
    status: StatusCode,
    message: String,
    code: Option<&'static str>,
}

impl AppError {
    fn new(status: StatusCode, message: String) -> AppError {
        AppError { status, message, code: None }
    }

    /// The error of the kind `code` (`openecraft_parts::api::error_codes`).
    fn code(mut self, code: &'static str) -> AppError {
        self.code = Some(code);
        self
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        (self.status, Json(ApiError { error: self.message, code: self.code.map(String::from) })).into_response()
    }
}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        if e.kind() == std::io::ErrorKind::InvalidInput {
            return AppError::new(StatusCode::UNPROCESSABLE_ENTITY, e.to_string());
        }
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            return AppError::new(StatusCode::CONFLICT, e.to_string()).code(error_codes::NAME_CONFLICT);
        }
        log::error!("storage error: {e}");
        AppError::new(StatusCode::INTERNAL_SERVER_ERROR, format!("storage error: {e}"))
    }
}

impl From<LockError> for AppError {
    fn from(e: LockError) -> Self {
        match e {
            LockError::Expired => AppError::new(StatusCode::GONE, "the session has expired, open the project again".into()),
            LockError::Held(held) => held_error(&held, None, &[]),
        }
    }
}

/// Names everything `held` and who holds it, with what `people` tells about them.
fn held_error(held: &[Lock], project: Option<&Project>, people: &[Present]) -> AppError {
    let held: Vec<String> = held.iter().map(|l| format!("{} is locked by {}", describe(l.target, project), named(people, &l.user))).collect();
    AppError::new(StatusCode::CONFLICT, held.join("; ")).code(error_codes::LOCKED)
}

/// A lock error naming the page as the users see it and every holder with their profile.
fn lock_error(e: LockError, project: &Project, people: &[Present]) -> AppError {
    match e {
        LockError::Held(held) => held_error(&held, Some(project), people),
        e => e.into(),
    }
}

type Result<T> = std::result::Result<T, AppError>;

/// The page by its name (its id if the project is not at hand or has no such page).
fn describe(target: Target, project: Option<&Project>) -> String {
    match target {
        Target::Project => "the project data".into(),
        Target::Page(id) => match project.and_then(|p| p.pages.iter().find(|p| p.id == id)) {
            Some(page) => format!("page {}", page.name),
            None => format!("page {id}"),
        },
    }
}

/// Locks as other users may see them: the session id of a lock is the key to it, so
/// only the caller's own sessions keep theirs (the others keep just their number).
fn redact(mut locks: Vec<Lock>, own: Option<&str>) -> Vec<Lock> {
    for l in &mut locks {
        if Some(l.session.as_str()) != own {
            l.session = l.session.split('-').next().unwrap_or_default().to_string();
        }
    }
    locks
}

fn bad(msg: impl Into<String>) -> AppError {
    AppError::new(StatusCode::BAD_REQUEST, msg.into())
}

pub fn router(state: AppState) -> Router {
    let project = format!("{API_PREFIX}/projects/{{name}}");
    let mut app = Router::new()
        .route("/", if state.web { get(crate::web::index) } else { get(index) })
        .route(&format!("{API_PREFIX}/info"), get(info))
        .route(&format!("{API_PREFIX}/projects"), get(list).post(create))
        .route(&project, get(snapshot).put(save).delete(delete_project))
        .route(&format!("{project}/open"), post(open))
        .route(&format!("{project}/snapshot"), post(session_snapshot))
        .route(&format!("{project}/status"), post(status))
        .route(&format!("{project}/lock"), post(lock))
        .route(&format!("{project}/release"), post(release))
        .route(&format!("{project}/close"), post(close))
        .route(&format!("{project}/access"), get(project_access).put(save_project_access))
        .route(&format!("{project}/properties"), get(properties).put(save_properties))
        .route(&format!("{project}/copy"), post(copy))
        .route(&format!("{project}/inspection"), get(inspection).put(save_inspection))
        .route(&format!("{project}/inspection.xlsx"), get(inspection_xlsx))
        .route(&format!("{project}/folder"), put(move_project))
        .route(&format!("{API_PREFIX}/folders"), get(folders).post(create_folder))
        .route(&format!("{API_PREFIX}/folders/rename"), post(rename_folder))
        .route(&format!("{API_PREFIX}/folders/delete"), post(delete_folder))
        .route(&format!("{API_PREFIX}/login"), post(login).layer(DefaultBodyLimit::max(SMALL_BODY)))
        .route(&format!("{API_PREFIX}/logout"), post(logout))
        .route(&format!("{API_PREFIX}/session"), get(current_account))
        .route(&format!("{API_PREFIX}/session/contact"), put(save_contact))
        .route(&format!("{API_PREFIX}/users"), get(list_users).post(user_import::import_users))
        .route(&format!("{API_PREFIX}/users/{{name}}"), put(save_user).delete(delete_user))
        .route(&format!("{API_PREFIX}/users/{{name}}/projects"), get(user_projects))
        .route(&format!("{API_PREFIX}/access"), get(access).put(save_access))
        .route(&format!("{API_PREFIX}/sessions"), get(sessions))
        .route(&format!("{API_PREFIX}/directories"), get(directories))
        .route(&format!("{API_PREFIX}/directories/{{id}}"), put(put_directory).delete(delete_directory))
        .route(&format!("{API_PREFIX}/directories/{{id}}/test"), post(test_directory));
    if state.web {
        app = app
            .merge(crate::web::routes())
            .merge(openecraft_web::legal_route(state.legal.clone()))
            .route(&format!("{API_PREFIX}/texts"), get(crate::web::texts))
            .route(&format!("{project}/view"), get(view))
            .route(&format!("{project}/pages/{{id}}/svg"), get(page_svg));
    }
    app.layer(DefaultBodyLimit::max(MAX_BODY))
        .layer(axum::middleware::from_fn_with_state(MAX_BODY, openecraft_auth::announced_size))
        .layer(axum::middleware::from_fn_with_state(state.clone(), known_callers))
        .layer(axum::middleware::from_fn_with_state(state.cloudflare.clone(), openecraft_auth::cloudflare::check_token))
        // Outside the check of Access, which needs it for X-Forwarded-Host.
        .layer(axum::Extension(state.trusted_proxies.clone()))
        .layer(axum::middleware::map_response(openecraft_auth::json_errors))
        .layer(axum::middleware::map_response(openecraft_auth::security_headers))
        .layer(cors())
        .with_state(state)
}

/// Largest body of a request (a project saved or created whole).
const MAX_BODY: usize = 256 * 1024 * 1024;

/// Largest body of a sign-in.
const SMALL_BODY: usize = 64 * 1024;

/// Requests with a body need a known caller, checked before the body is read: nobody
/// else makes the server read and parse large bodies.
async fn known_callers(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let open = [Method::GET, Method::HEAD, Method::OPTIONS].contains(req.method())
        || ["/login", "/logout"].iter().any(|p| req.uri().path() == format!("{API_PREFIX}{p}"));
    if !open {
        if let Err(e) = server(&state, req.headers()) {
            return e.into_response();
        }
    }
    next.run(req).await
}

/// Any origin may call the API (e.g. the web app): authentication uses bearer
/// tokens, not cookies.
fn cors() -> CorsLayer {
    CorsLayer::new()
        .allow_origin(Any)
        .allow_methods([Method::GET, Method::PUT, Method::POST, Method::DELETE])
        .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE])
}

fn presented(headers: &HeaderMap) -> Option<&str> {
    headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(bearer_token).filter(|t| !t.is_empty())
}

fn lock_server(state: &AppState) -> MutexGuard<'_, Server> {
    state.server.lock().unwrap_or_else(|e| e.into_inner())
}

/// Does `work` while nobody else changes the project `name`. The wait goes with the request, the work does not: it runs on
/// when the client goes away, so that the files of a project and the server always agree.
async fn alone<T: Send + 'static, F: Future<Output = Result<T>> + Send + 'static>(state: &AppState, name: &str, work: impl FnOnce(AppState) -> F) -> Result<T> {
    let held = state.projects.lock(name).await;
    let work = work(state.clone());
    let done = tokio::spawn(async move {
        let _held = held;
        work.await
    });
    done.await.map_err(|e| AppError::new(StatusCode::INTERNAL_SERVER_ERROR, format!("the request was broken off: {e}")))?
}

/// The second and third step of a write (`store::writing`): the files are written while the server is free. Called in
/// [`alone`]. Returns the revision.
async fn write(state: &AppState, write: Write) -> Result<u64> {
    let name = write.name.clone();
    let permit = state.projects.write().await;
    let written = tokio::task::spawn_blocking(move || write.run()).await;
    let e = match written {
        Ok(written) => return Ok(lock_server(state).store.finish(written)?),
        Err(e) => e,
    };
    // Nobody knows how far it came: the files tell.
    log::error!("the save of {name} was broken off: {e}");
    let interrupted = lock_server(state).store.interrupted(&name);
    if let Some(interrupted) = interrupted {
        if let Ok(read) = tokio::task::spawn_blocking(move || interrupted.read()).await {
            lock_server(state).store.reread(&name, read);
        }
    }
    drop(permit);
    Err(AppError::new(StatusCode::INTERNAL_SERVER_ERROR, format!("the save of project '{name}' was broken off: load it again to see whether it has your changes")))
}

/// The end of the first step of a save of the project `name` in the session `session` (none: ""): refused when it would
/// raise the file format under other sessions.
fn begin(state: &AppState, name: &str, session: &str, prepared: Prepared) -> Result<Begun> {
    let mut server = lock_server(state);
    server.may_raise_format(name, session, prepared.format())?;
    Ok(server.store.begin(prepared)?)
}

/// [`write`] of a save, if there is something to write.
async fn stored(state: &AppState, begun: Begun) -> Result<u64> {
    match begun {
        Begun::Stored(revision) => Ok(revision),
        Begun::Write(job) => write(state, *job).await,
    }
}

/// Looks at a skipped project again beside the requests.
fn look_again(state: &AppState, due: Due) {
    let state = state.clone();
    tokio::spawn(async move {
        let _held = state.projects.lock(&due.name).await;
        let name = due.name.clone();
        let found = tokio::task::spawn_blocking(move || due.look()).await.ok();
        lock_server(&state).store.looked(&name, Instant::now(), found);
    });
}

/// Finishes a save that is recorded only beside the requests.
fn finish_save(state: &AppState, name: String) {
    let state = state.clone();
    tokio::spawn(async move {
        let _held = state.projects.lock(&name).await;
        let job = lock_server(&state).store.finishing(&name);
        if let Some(job) = job {
            // What came of it is in the log and the notes.
            let _ = write(&state, *job).await;
        }
    });
}

/// Starts what is due beside the requests: skipped projects to look at again and saves to finish.
fn start_due(state: &AppState, server: &mut Server) {
    for due in server.store.due_skipped(Instant::now()) {
        look_again(state, due);
    }
    for name in server.store.due_unfinished(Instant::now()) {
        finish_save(state, name);
    }
}

/// [`start_due`] every `every`, also while no request comes in. Runs until it is dropped.
pub async fn keep_due(state: AppState, every: std::time::Duration) {
    let mut turns = tokio::time::interval(every);
    turns.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        turns.tick().await;
        start_due(&state, &mut lock_server(&state));
    }
}

/// Checks the token (the server token or the session of a user) and returns the
/// server with expired sessions removed and who is calling.
fn server<'a>(state: &'a AppState, headers: &HeaderMap) -> Result<(MutexGuard<'a, Server>, Caller)> {
    let mut server = lock_server(state);
    server.sessions.expire(Instant::now());
    start_due(state, &mut server);
    let token = presented(headers);
    let caller = if token.is_some_and(|p| state.token.as_ref().is_some_and(|t| token_matches(p, t))) {
        Caller { user: None, access: Access::full(), kind: CallerKind::Token }
    } else if state.cloudflare.is_none() && server.open_access(&state.token) {
        Caller { user: None, access: Access::full(), kind: CallerKind::Open }
    } else if let Some(a) = token.and_then(|t| server.users.by_token(t)) {
        Caller { user: Some(a.user.name.clone()), access: server.access_of(&a.user), kind: CallerKind::User }
    } else if let Some(user) = openecraft_auth::cloudflare::access_user(headers).and_then(|u| crate::cloudflare::user(&mut server, &u)) {
        Caller { user: Some(user.name.clone()), access: server.access_of(&user), kind: CallerKind::User }
    } else if token.is_none() && !server.access.config.policy.anonymous_access().is_empty() {
        Caller { user: None, access: server.access.config.policy.anonymous_access(), kind: CallerKind::Anonymous }
    } else {
        return Err(AppError::new(StatusCode::UNAUTHORIZED, "missing or wrong access token".into()));
    };
    Ok((server, caller))
}

/// An administrator by the built-in role.
fn not_found(name: &str) -> AppError {
    AppError::new(StatusCode::NOT_FOUND, format!("project '{name}' not found"))
}

/// Longest user name the server accepts.
const MAX_USER_LEN: usize = 64;

fn user(name: &str) -> Result<String> {
    let user = name.trim();
    if user.is_empty() {
        return Err(bad("a user name is required"));
    }
    if user.chars().any(char::is_control) || user.chars().count() > MAX_USER_LEN {
        return Err(bad(format!("'{}' cannot be used as a user name", user.escape_debug())));
    }
    Ok(user.to_string())
}

/// The stored name of a project whose name differs from `name` at most in case
/// (`name` itself if there is none).
fn canonical(server: &Server, name: String) -> String {
    server.store.taken(&name).map(String::from).unwrap_or(name)
}

/// Hash of the sign-in token of a request: project sessions opened with it end
/// when the user signs out.
fn owner(headers: &HeaderMap, caller: &Caller) -> Option<String> {
    caller.user.as_ref().and(presented(headers)).map(|t| openecraft_auth::sha256_hex(t.as_bytes()))
}

impl Server {
    /// A save that writes `project` in a newer file format than the files of `name` have on disk (a
    /// folder of an older format is read as it is, `store::Entry::format`) is taken only while no
    /// session other than `session` (empty: none) has the project open: a session of an older build
    /// would go on with it without a word.
    fn may_raise_format(&self, name: &str, session: &str, format: FileFormat) -> Result<()> {
        let stored = self.store.get(name).ok_or_else(|| not_found(name))?.format;
        let others = self.sessions.others(name, session);
        if format > stored && others > 0 {
            return Err(AppError::new(
                StatusCode::CONFLICT,
                format!("not saved: the project would change to file format {}, which older versions cannot read; the {others} other open sessions of it must close first", format),
            ));
        }
        Ok(())
    }

    fn snapshot(&self, name: &str, own: Option<&str>) -> Result<Snapshot> {
        let entry = self.store.get(name).ok_or_else(|| not_found(name))?;
        Ok(Snapshot { revision: entry.revision, project: entry.project.clone(), locks: redact(self.sessions.locks(name), own), ignored: Vec::new(), saves: entry.saves.clone() })
    }

    fn status(&self, name: &str, own: Option<&str>, caller: &Caller) -> Result<Status> {
        let entry = self.store.get(name).ok_or_else(|| not_found(name))?;
        Ok(Status { revision: entry.revision, locks: redact(self.sessions.locks(name), own), people: self.people(name, caller) })
    }

    /// Who has the project open, as `caller` may see it: anonymous callers get no profiles.
    fn people(&self, name: &str, caller: &Caller) -> Vec<Present> {
        let profile = |user: &str| {
            let account = self.users.accounts.iter().filter(|_| caller.kind != CallerKind::Anonymous).find(|a| a.user.name.eq_ignore_ascii_case(user));
            account.map(|a| a.user.profile.clone()).unwrap_or_default()
        };
        self.sessions.users(name).into_iter().map(|user| Present { profile: profile(&user), user }).collect()
    }

    fn exists(&self, name: &str) -> Result<()> {
        self.store.get(name).map(|_| ()).ok_or_else(|| not_found(name))
    }

    fn open(&mut self, name: &str, user: &str, caller: &Caller, owner: Option<String>) -> Result<Opened> {
        if self.store.get(name).is_none() {
            return Err(not_found(name));
        }
        let first_id = self.store.reserve_ids(name)?;
        let session = self.sessions.open(name, user, Instant::now());
        if let Some(owner) = owner {
            self.sessions.set_owner(&session.session, owner);
        }
        log::info!("{user} opened {name}");
        let snapshot = self.snapshot(name, Some(&session.session))?;
        Ok(Opened { session, first_id, snapshot, rights: caller.offered(name).into_iter().collect(), sections: caller.sections(name), people: self.people(name, caller) })
    }

    /// The grants on a project and the roles `caller` may give.
    fn project_access(&self, name: &str, caller: &Caller) -> ProjectAccess {
        let policy = &self.access.config.policy;
        let roles = policy.role_names().into_iter().filter(|r| policy.rights_of(r).is_some_and(|rights| rights.iter().all(|x| caller.may(name, *x)))).collect();
        ProjectAccess { grants: policy.grants_on(name), roles }
    }
}

async fn index(State(state): State<AppState>) -> String {
    let server = lock_server(&state);
    format!(
        "OpenECraft project server {}\n\n{} projects, {}\n\nAPI: {API_PREFIX}/info, {API_PREFIX}/projects, {API_PREFIX}/projects/{{name}}\nWeb page: start the server with --web\n",
        env!("CARGO_PKG_VERSION"),
        server.store.projects.len(),
        if server.open_access(&state.token) { "open access" } else { "access with token or user account" }
    )
}

/// Name and version for everybody (like the parts server); the projects the caller
/// may see, who they are and what they may do.
async fn info(State(state): State<AppState>, headers: HeaderMap) -> Json<ServerInfo> {
    let mut info = ServerInfo { name: "OpenECraft project server".into(), version: env!("CARGO_PKG_VERSION").into(), web: state.web, ..Default::default() };
    if let Ok((server, caller)) = server(&state, &headers) {
        info.projects = server.store.projects.keys().filter(|name| caller.may(name, ProjectRight::View)).count();
        info.user = match (&caller.user, caller.kind) {
            (Some(name), _) => server.users.accounts.iter().find(|a| &a.user.name == name).map(|a| a.user.clone()),
            (None, CallerKind::Token) => Some(ProjectUser { name: TOKEN_USER.into(), role: Some(ProjectRole::Admin), ..Default::default() }),
            _ => None,
        };
        if caller.may(SERVER, ProjectRight::Administer) {
            info.skipped = server.store.skipped();
            info.notes = server.store.notes().clone();
        }
        info.access = caller.access;
    }
    Json(info)
}

/// The name the server token signs in with on the web page.
const TOKEN_USER: &str = "admin";

async fn list(State(state): State<AppState>, headers: HeaderMap) -> Result<Json<Vec<ProjectSummary>>> {
    let (server, caller) = server(&state, &headers)?;
    let list = server
        .store
        .projects
        .iter()
        .filter(|(name, _)| caller.may(name, ProjectRight::View))
        .map(|(name, e)| ProjectSummary {
            name: name.clone(),
            title: e.project.info.name.clone(),
            pages: e.project.pages.len(),
            revision: e.revision,
            users: server.sessions.users(name),
            rights: caller.rights(name).into_iter().collect(),
            meta: e.meta.clone(),
            copied_from: e.copied_from.clone(),
            folder: server.store.folders().of(name).to_string(),
        })
        .collect();
    Ok(Json(list))
}

fn folder_error(e: FolderError) -> AppError {
    let status = match e {
        FolderError::Invalid(_) | FolderError::IntoItself(_) => StatusCode::BAD_REQUEST,
        FolderError::NotFound(_) => StatusCode::NOT_FOUND,
        FolderError::Exists(_) | FolderError::NotEmpty(..) => StatusCode::CONFLICT,
    };
    AppError::new(status, e.to_string())
}

impl Server {
    /// Changes the folders and answers with all of them; nothing changes if `change` refuses
    /// or their file cannot be written.
    fn change_folders(&mut self, change: impl FnOnce(&mut Folders) -> std::result::Result<(), FolderError>) -> Result<Json<FolderList>> {
        let mut folders = self.store.folders().clone();
        change(&mut folders).map_err(folder_error)?;
        self.store.set_folders(folders)?;
        Ok(Json(FolderList { folders: self.store.folders().list() }))
    }
}

/// The folders, for everybody who may call the server: the projects in them are listed only
/// to those who may view them.
async fn folders(State(state): State<AppState>, headers: HeaderMap) -> Result<Json<FolderList>> {
    let (server, _) = server(&state, &headers)?;
    Ok(Json(FolderList { folders: server.store.folders().list() }))
}

async fn create_folder(State(state): State<AppState>, headers: HeaderMap, Json(req): Json<FolderRequest>) -> Result<Json<FolderList>> {
    let (mut server, caller) = server(&state, &headers)?;
    caller.organize()?;
    let list = server.change_folders(|f| f.create(&req.path))?;
    log::info!("{} created folder {}", caller.user.as_deref().unwrap_or("token"), req.path);
    Ok(list)
}

async fn rename_folder(State(state): State<AppState>, headers: HeaderMap, Json(req): Json<FolderRename>) -> Result<Json<FolderList>> {
    let (mut server, caller) = server(&state, &headers)?;
    caller.organize()?;
    let list = server.change_folders(|f| f.rename(&req.from, &req.to))?;
    log::info!("{} renamed folder {} to {}", caller.user.as_deref().unwrap_or("token"), req.from, req.to);
    Ok(list)
}

async fn delete_folder(State(state): State<AppState>, headers: HeaderMap, Json(req): Json<FolderRequest>) -> Result<Json<FolderList>> {
    let (mut server, caller) = server(&state, &headers)?;
    caller.organize()?;
    let list = server.change_folders(|f| f.delete(&req.path))?;
    log::info!("{} deleted folder {}", caller.user.as_deref().unwrap_or("token"), req.path);
    Ok(list)
}

/// Moves a project to a folder: who may edit its project data may give it its place.
async fn move_project(State(state): State<AppState>, headers: HeaderMap, Path(name): Path<String>, Json(req): Json<ProjectMove>) -> Result<Json<FolderList>> {
    let (mut server, caller) = server(&state, &headers)?;
    let name = canonical(&server, name);
    caller.need(&name, ProjectRight::EditProject)?;
    server.exists(&name)?;
    server.change_folders(|f| f.place(&name, &req.folder))
}

/// Refuses a project with a number that is not finite (one too large for its field is read as infinity): stored it would
/// be a project that cannot be opened again. The answer names the page, the symbol and the field.
fn refuse_not_finite(project: &Project) -> Result<()> {
    let Some(path) = first_not_finite(project) else { return Ok(()) };
    let index = |list: &str| path.split_once(&format!("{list}["))?.1.split_once(']')?.0.parse::<usize>().ok();
    let page = index("pages").filter(|_| path.starts_with("pages[")).and_then(|i| project.pages.get(i));
    let symbol = page.zip(index("].symbols")).and_then(|(page, i)| page.symbols.get(i)).filter(|s| !s.tag.is_empty());
    let on = page.map(|page| format!(" on page {}", page_full_name(page))).unwrap_or_default();
    let of = symbol.map(|s| format!(" of {}", s.tag)).unwrap_or_default();
    Err(not_finite(&format!("{of}{on}"), &path))
}

fn not_finite(at: &str, path: &str) -> AppError {
    AppError::new(StatusCode::UNPROCESSABLE_ENTITY, format!("not saved: a number{at} is not finite or too large ({path})"))
}

async fn create(State(state): State<AppState>, headers: HeaderMap, Json(body): Json<serde_json::Value>) -> Result<(StatusCode, Json<Opened>)> {
    if body.get("project").is_none_or(serde_json::Value::is_null) {
        return Err(bad("the request needs the project"));
    }
    let req: CreateRequest = serde_json::from_value(body).map_err(|e| AppError::new(StatusCode::UNPROCESSABLE_ENTITY, format!("invalid request: {e}")))?;
    // Before anything is held: a refused project keeps nobody waiting.
    let req = blocking(move || refuse_not_finite(&req.project).map(|()| req)).await??;
    let project = req.name.clone();
    alone(&state, &project, |state| async move {
        let (caller, user) = {
            let (server, caller) = server(&state, &headers)?;
            let user = caller.name(&req.user, &server.users)?;
            may_create(&server, &caller, &req.name)?;
            (caller, user)
        };
        let (of, by) = (req.name.clone(), user.clone());
        let prepared = blocking(move || Prepared::create(&of, req.project, &by, openecraft_auth::unix_now(), None)).await??;
        let begun = lock_server(&state).store.begin(prepared)?;
        stored(&state, begun).await?;
        let opened = lock_server(&state).created(caller, &headers, &req.name, &user)?;
        Ok((StatusCode::CREATED, Json(opened)))
    })
    .await
}

/// Whether `caller` may create the project `name`, and the name is free.
fn may_create(server: &Server, caller: &Caller, name: &str) -> Result<()> {
    if !caller.may(name, ProjectRight::Create) {
        return Err(AppError::new(StatusCode::FORBIDDEN, format!("you may not create project '{name}'")));
    }
    if !valid_name(name) {
        return Err(bad(format!("'{name}' is not a valid project name")));
    }
    if let Some(existing) = server.store.taken(name) {
        return Err(AppError::new(StatusCode::CONFLICT, format!("project '{existing}' already exists")).code(error_codes::NAME_CONFLICT));
    }
    Ok(())
}

impl Server {
    /// Opens the project `name` just created for `user`. If a step fails, the project is not left on the server.
    fn created(&mut self, mut caller: Caller, headers: &HeaderMap, name: &str, user: &str) -> Result<Opened> {
        // A signed-in user manages the projects they create.
        if let Some(owner) = caller.user.clone().filter(|_| !caller.may(name, ProjectRight::ManageAccess)) {
            let mut policy = self.access.config.policy.clone();
            let owner_grant = Grant::new(Subject::User(owner), ProjectRole::Manager.name(), name);
            policy.grants.push(owner_grant.clone());
            if let Err(e) = self.access.set_policy(policy) {
                self.store.delete(name)?;
                return Err(AppError::new(StatusCode::INTERNAL_SERVER_ERROR, e));
            }
            caller.access = std::mem::take(&mut caller.access).with(Policy::default().access(&Default::default(), &[owner_grant]));
        }
        log::info!("{user} created {name}");
        let owner = owner(headers, &caller);
        self.open(name, user, &caller, owner)
    }

    /// The project info of `name` as saved, for `caller`.
    fn properties(&self, name: &str, caller: &Caller) -> Result<ProjectProperties> {
        let entry = self.store.get(name).ok_or_else(|| not_found(name))?;
        Ok(ProjectProperties {
            name: name.to_string(),
            revision: entry.revision,
            info: entry.project.info.clone(),
            locked_by: self.sessions.locks(name).into_iter().find(|l| l.target == Target::Project).map(|l| l.user),
            rights: caller.rights(name).into_iter().collect(),
            meta: entry.meta.clone(),
            copied_from: entry.copied_from.clone(),
        })
    }
}

fn changed(name: &str, revision: u64) -> AppError {
    AppError::new(StatusCode::PRECONDITION_FAILED, format!("project '{name}' was changed meanwhile (revision {revision})"))
}

async fn properties(State(state): State<AppState>, headers: HeaderMap, Path(name): Path<String>) -> Result<Json<ProjectProperties>> {
    let (server, caller) = server(&state, &headers)?;
    let name = canonical(&server, name);
    caller.see(&name)?;
    Ok(Json(server.properties(&name, &caller)?))
}

/// Changes the project info of a project the caller has not opened, and nothing else of
/// it. Refused while a session has locked the project data, or if the info was changed
/// since the revision it was loaded at.
async fn save_properties(State(state): State<AppState>, headers: HeaderMap, Path(name): Path<String>, Json(req): Json<PropertiesUpdate>) -> Result<Json<ProjectProperties>> {
    if let Some(path) = first_not_finite(&req.info) {
        return Err(not_finite("", &format!("info.{path}")));
    }
    let project = name.clone();
    alone(&state, &project, |state| async move {
        let (name, caller, user, entry) = {
            let (server, caller) = server(&state, &headers)?;
            let name = canonical(&server, name);
            caller.need(&name, ProjectRight::EditProject)?;
            let user = caller.name(&req.user, &server.users)?;
            let entry = server.store.get(&name).ok_or_else(|| not_found(&name))?;
            if let Some(l) = server.sessions.locks(&name).into_iter().find(|l| l.target == Target::Project) {
                return Err(held_error(&[l], None, &server.people(&name, &caller)));
            }
            if server.store.at(&name, req.revision).is_none_or(|base| base.info != entry.project.info) {
                return Err(changed(&name, entry.revision));
            }
            let entry = entry.clone();
            (name, caller, user, entry)
        };
        let (of, by, rights) = (name.clone(), user.clone(), caller.clone());
        let prepared = blocking(move || -> Result<Prepared> {
            let mut project = entry.project.clone();
            project.info = req.info;
            rights.admit(&of, &entry.project, &mut project)?;
            Ok(Prepared::save(&of, &entry, project, &by, openecraft_auth::unix_now())?)
        });
        let begun = begin(&state, &name, "", prepared.await??)?;
        let revision = stored(&state, begun).await?;
        log::info!("{user} changed the properties of {name} (revision {revision})");
        let answer = lock_server(&state).properties(&name, &caller)?;
        Ok(Json(answer))
    })
    .await
}

/// Creates a project from the saved state of another one (`openecraft_core::collab::copy_of`)
/// and opens it. Sessions, locks and grants of the source are not copied; the source
/// stays as it is.
async fn copy(State(state): State<AppState>, headers: HeaderMap, Path(name): Path<String>, Json(req): Json<CopyRequest>) -> Result<(StatusCode, Json<Opened>)> {
    let project = req.name.clone();
    // The lock is that of the copy: the source is taken as it is at one moment.
    alone(&state, &project, |state| async move {
        let (name, caller, user, from, source) = {
            let (server, caller) = server(&state, &headers)?;
            let name = canonical(&server, name);
            caller.see(&name)?;
            let user = caller.name(&req.user, &server.users)?;
            may_create(&server, &caller, &req.name)?;
            let entry = server.store.get(&name).ok_or_else(|| not_found(&name))?;
            if req.revision > 0 && req.revision != entry.revision {
                return Err(changed(&name, entry.revision));
            }
            let from = CopySource { name: name.clone(), revision: entry.revision };
            let source = entry.project.clone();
            (name, caller, user, from, source)
        };
        let (of, by) = (req.name.clone(), user.clone());
        let prepared = blocking(move || Prepared::create(&of, copy_of(&source, req.info, req.records), &by, openecraft_auth::unix_now(), Some(from))).await??;
        let begun = lock_server(&state).store.begin(prepared)?;
        stored(&state, begun).await?;
        let mut server = lock_server(&state);
        let opened = server.created(caller, &headers, &req.name, &user)?;
        // The copy lies beside its original.
        let folder = server.store.folders().of(&name).to_string();
        if !folder.is_empty() {
            if let Err(e) = server.change_folders(|f| f.place(&req.name, &folder)) {
                log::warn!("the copy {} stays at the top level: {}", req.name, e.message);
            }
        }
        log::info!("{user} copied {name} to {}", req.name);
        Ok((StatusCode::CREATED, Json(opened)))
    })
    .await
}

async fn delete_project(State(state): State<AppState>, headers: HeaderMap, Path(name): Path<String>) -> Result<StatusCode> {
    let project = name.clone();
    alone(&state, &project, |state| async move {
        let (mut server, caller) = server(&state, &headers)?;
        let name = canonical(&server, name);
        caller.need(&name, ProjectRight::Delete)?;
        server.exists(&name)?;
        let users = server.sessions.users(&name);
        if !users.is_empty() {
            return Err(AppError::new(StatusCode::CONFLICT, format!("project '{name}' is open ({})", users.join(", "))));
        }
        server.store.delete(&name)?;
        server.views.remove(&name);
        let mut policy = server.access.config.policy.clone();
        policy.set_grants_on(&name, Vec::new());
        // The grants on its working sections too: a later project of the name has others.
        policy.grants.retain(|g| section_scope(g.scope()).is_none_or(|(project, _)| !project.eq_ignore_ascii_case(&name)));
        if policy != server.access.config.policy {
            server.access.set_policy(policy).map_err(|e| AppError::new(StatusCode::INTERNAL_SERVER_ERROR, e))?;
        }
        log::info!("{} deleted {name}", caller.user.as_deref().unwrap_or("token"));
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

async fn snapshot(State(state): State<AppState>, headers: HeaderMap, Path(name): Path<String>) -> Result<Json<Snapshot>> {
    let (server, caller) = server(&state, &headers)?;
    let name = canonical(&server, name);
    caller.see(&name)?;
    Ok(Json(server.snapshot(&name, None)?))
}

async fn open(State(state): State<AppState>, headers: HeaderMap, Path(name): Path<String>, Json(req): Json<OpenRequest>) -> Result<Json<Opened>> {
    let project = name.clone();
    alone(&state, &project, |state| async move {
        let (mut server, caller) = server(&state, &headers)?;
        let name = canonical(&server, name);
        caller.see(&name)?;
        let user = caller.name(&req.user, &server.users)?;
        let owner = owner(&headers, &caller);
        Ok(Json(server.open(&name, &user, &caller, owner)?))
    })
    .await
}

/// What a save of `req` in the project `name` does with its changes, by the rights of `caller`, what changed in `stored`
/// since `base` and the page locks `locks`; a strict one that would leave something out is refused. With whether it has a
/// change to store: a save of that must store something.
fn planned(req: &SaveRequest, name: &str, caller: &Caller, stored: &Project, base: Option<&Project>, locks: &[Lock]) -> Result<(SavePlan, bool)> {
    let Some(base) = base else {
        if req.strict && req.base_revision > 0 {
            return Err(AppError::new(StatusCode::CONFLICT, format!("revision {} is no longer kept: load the project again", req.base_revision)));
        }
        return Ok((SavePlan::default(), false));
    };
    let (mut mine, mut theirs) = (changes(base, &req.project), changes(base, stored));
    let ids = |prj: &Project| -> BTreeSet<u64> { prj.pages.iter().map(|p| p.id).collect() };
    let (of_base, of_stored) = (ids(base), ids(stored));
    // A change of a page somebody deleted has no place any more.
    theirs.extend(of_base.difference(&of_stored).map(|id| Target::Page(*id)));
    let mut new_page = false;
    if mine.iter().any(|t| theirs.contains(t)) {
        // What is stored already is no conflict: the client sends a save again whose answer it did not get.
        let open = changes(stored, &req.project);
        // A page stored since the base and changed after that: against the base it is a change of the project, and what
        // another user did to it meanwhile cannot be told.
        new_page = open.iter().any(|t| matches!(t, Target::Page(id) if !of_base.contains(id)));
        mine.retain(|t| match t {
            Target::Project => new_page || open.contains(t),
            Target::Page(id) => open.contains(t) || !of_stored.contains(id),
        });
    }
    let may = |t: Target| caller.reaches(name, right_of(t));
    let mut plan = save_plan(&mine, &theirs, locks, &req.session.session, may);
    if new_page && !plan.ignored.contains(&Target::Project) {
        plan.ignored.push(Target::Project);
    }
    // Only who has the project data can bring a deleted page back.
    let project_held = locks.iter().any(|l| l.target == Target::Project && l.session == req.session.session) && !plan.ignored.contains(&Target::Project);
    if !project_held {
        let gone = |t: &Target| matches!(t, Target::Page(id) if !of_stored.contains(id));
        let lost: Vec<Target> = mine.iter().copied().filter(|t| gone(t) && !plan.ignored.contains(t)).collect();
        plan.ignored.extend(lost);
    }
    // What cannot be separated from a change left out is left out too.
    plan.ignored = with_tied(base, &req.project, &plan.ignored).into_iter().filter(|t| mine.contains(t)).collect();
    plan.lock.retain(|t| !plan.ignored.contains(t));
    if req.strict && !plan.ignored.is_empty() {
        let what: Vec<String> = plan.ignored.iter().map(|t| describe(*t, Some(stored))).collect();
        return Err(AppError::new(StatusCode::CONFLICT, format!("not saved: {} cannot be taken over (locked or changed by another user)", what.join(", "))).code(error_codes::LOCKED));
    }
    Ok((plan, !mine.is_empty()))
}

/// `mine` merged into `stored` with what the session `own` has locked but for `ignored`. The inner error: the grants on
/// working sections do not allow it.
fn merged(mine: &Project, name: &str, caller: &Caller, stored: &Project, (locks, people): (&[Lock], &[Present]), own: &str, ignored: &[Target]) -> Result<Result<Project>> {
    let mut owned = Owned::of(locks, own);
    for t in ignored {
        owned.remove(*t);
    }
    if owned.project {
        caller.need_reach(name, ProjectRight::EditProject)?;
        let removed = locks.iter().find(|l| match l.target {
            Target::Page(id) => l.session != own && !mine.pages.iter().any(|p| p.id == id),
            Target::Project => false,
        });
        if let Some(l) = removed {
            return Err(AppError::new(StatusCode::CONFLICT, format!("{} cannot be deleted, it is locked by {}", describe(l.target, Some(stored)), named(people, &l.user))).code(error_codes::LOCKED));
        }
    }
    if !owned.pages.is_empty() {
        caller.need_reach(name, ProjectRight::EditPages)?;
    }
    let mut merged = merge(stored, mine, &owned);
    Ok(caller.admit(name, stored, &mut merged).map(|()| merged))
}

/// Between the comparison and the merge of a save, in the tests.
#[cfg(test)]
async fn compared(state: &AppState) {
    let gate = lock_server(state).store.gate.clone();
    let _ = blocking(move || gate.iter().for_each(|gate| gate(crate::store::writing::Point::Compared))).await;
}

/// Merges what the session has locked (and the review records) into the stored project.
/// With the base revision of the request, free targets it changed are locked for it
/// first; the changes left out are listed in the answer (`ignored`).
async fn save(State(state): State<AppState>, headers: HeaderMap, Path(name): Path<String>, Json(req): Json<SaveRequest>) -> Result<Json<Snapshot>> {
    // Before anything is held: a refused project keeps nobody waiting.
    let mut req = blocking(move || refuse_not_finite(&req.project).map(|()| req)).await??;
    let project = name.clone();
    alone(&state, &project, |state| async move {
        // Rights, revision and page locks are taken while nobody else changes the project, so they hold until it is stored:
        // projects are compared and merged without the server, which takes long for large ones.
        let (caller, name, entry, base, locks, user) = {
            let (mut server, caller) = server(&state, &headers)?;
            let name = canonical(&server, name);
            caller.see(&name)?;
            caller.owns(&req.session)?;
            if ![ProjectRight::Review, ProjectRight::EditPages, ProjectRight::EditProject].iter().any(|r| caller.reaches(&name, *r)) {
                return Err(AppError::new(StatusCode::FORBIDDEN, format!("you may only view project '{name}'")));
            }
            if let Some(refusal) = crate::store::newer_refusal(req.project.format) {
                return Err(AppError::new(StatusCode::UNPROCESSABLE_ENTITY, refusal));
            }
            server.sessions.touch(&name, &req.session, Instant::now())?;
            let entry = server.store.get(&name).ok_or_else(|| not_found(&name))?.clone();
            let base = server.store.at(&name, req.base_revision).filter(|_| req.base_revision > 0).cloned();
            // The signed-in user, otherwise the user the session was opened as (not the one sent).
            let user = caller.user.clone().or_else(|| server.sessions.user(&req.session.session).map(String::from)).unwrap_or_default();
            (caller, name.clone(), entry, base, server.sessions.locks(&name), user)
        };
        let (session, release) = (req.session.clone(), std::mem::take(&mut req.release));
        let (of, rights) = (name.clone(), caller.clone());
        let planned = blocking(move || -> Result<_> {
            // An older program sends definition points without their lines: bound as the stored ones are,
            // so that only what its user changed counts as a change.
            req.project.pages.iter_mut().for_each(|pg| pg.bind_points());
            if let Some(user) = &rights.user {
                openecraft_core::review::sign(&entry.project.review, &mut req.project.review, user);
            }
            let (plan, changed) = planned(&req, &of, &rights, &entry.project, base.as_ref(), &locks)?;
            Ok((req, entry, plan, changed))
        });
        let (req, entry, SavePlan { ignored, lock: locked, .. }, changed) = planned.await??;
        #[cfg(test)]
        compared(&state).await;
        let (locks, people) = {
            let mut server = lock_server(&state);
            // The session may have ended while the projects were compared, and its locks with it.
            server.sessions.touch(&name, &session, Instant::now())?;
            if !locked.is_empty() {
                server.sessions.lock(&name, &session, &locked, Instant::now()).map_err(|e| lock_error(e, &entry.project, &server.people(&name, &caller)))?;
            }
            (server.sessions.locks(&name), server.people(&name, &caller))
        };
        let (of, own, without) = (name.clone(), session.session.clone(), ignored.clone());
        let merged = blocking(move || -> Result<_> {
            let (mine, old) = (&req.project, &entry.project);
            // One the rights on working sections do not allow frees what was locked for this save alone.
            let merged = merged(mine, &of, &caller, old, (&locks, &people), &own, &without)?;
            let prepared = match merged.and_then(|project| Ok(Prepared::save(&of, &entry, project, &user, openecraft_auth::unix_now())?)) {
                Ok(prepared) => prepared,
                refused => return Ok(refused),
            };
            // Never an answer that says a change is saved which is not. What the rights on working sections set back on
            // purpose ([`SectionRights::admit`]) is none.
            if changed && without.is_empty() && prepared.is_as_stored() && changes(old, &merge(old, mine, &Owned::of(&locks, &own))).is_empty() {
                log::error!("a save of {of} had changes and stored none of them");
                return Ok(Err(AppError::new(StatusCode::CONFLICT, format!("not saved: the changes have no place in project '{of}' as it is now: load it again"))));
            }
            Ok(Ok(prepared))
        });
        let prepared = match merged.await?? {
            Ok(prepared) => prepared,
            Err(e) => {
                lock_server(&state).sessions.release(&name, &session, &locked, Instant::now())?;
                return Err(e);
            }
        };
        let begun = begin(&state, &name, &session.session, prepared)?;
        let revision = stored(&state, begun).await?;
        let mut server = lock_server(&state);
        server.sessions.saved(&session.session);
        log::info!("{} saved {name} (revision {revision})", session.user);
        // The save is made: a session that ended meanwhile, with its locks, does not fail it.
        let _ = server.sessions.release(&name, &session, &release, Instant::now());
        if !ignored.is_empty() {
            log::info!("{} saved {name} without {} changed targets", session.user, ignored.len());
        }
        let mut snapshot = server.snapshot(&name, Some(&session.session))?;
        snapshot.ignored = ignored;
        Ok(Json(snapshot))
    })
    .await
}

async fn status(State(state): State<AppState>, headers: HeaderMap, Path(name): Path<String>, Json(session): Json<Session>) -> Result<Json<Status>> {
    let (mut server, caller) = server(&state, &headers)?;
    let name = canonical(&server, name);
    caller.see(&name)?;
    caller.owns(&session)?;
    server.exists(&name)?;
    server.sessions.touch(&name, &session, Instant::now())?;
    Ok(Json(server.status(&name, Some(&session.session), &caller)?))
}

async fn session_snapshot(State(state): State<AppState>, headers: HeaderMap, Path(name): Path<String>, Json(session): Json<Session>) -> Result<Json<Snapshot>> {
    let (mut server, caller) = server(&state, &headers)?;
    let name = canonical(&server, name);
    caller.see(&name)?;
    caller.owns(&session)?;
    server.exists(&name)?;
    server.sessions.touch(&name, &session, Instant::now())?;
    Ok(Json(server.snapshot(&name, Some(&session.session))?))
}

async fn lock(State(state): State<AppState>, headers: HeaderMap, Path(name): Path<String>, Json(req): Json<LockRequest>) -> Result<Json<Status>> {
    let project = name.clone();
    alone(&state, &project, |state| async move {
        let (mut server, caller) = server(&state, &headers)?;
        let name = canonical(&server, name);
        caller.see(&name)?;
        caller.owns(&req.session)?;
        for t in &req.targets {
            caller.need_reach(&name, right_of(*t))?;
        }
        let entry = server.store.get(&name).ok_or_else(|| not_found(&name))?;
        if let Some(missing) = req.targets.iter().find(|t| match t {
            Target::Page(id) => !entry.project.pages.iter().any(|p| p.id == *id),
            Target::Project => false,
        }) {
            return Err(AppError::new(StatusCode::NOT_FOUND, format!("{} does not exist on the server", describe(*missing, None))));
        }
        let project = entry.project.clone();
        if let Some(sections) = caller.sections(&name) {
            req.targets.iter().try_for_each(|t| sections.may_lock(&project, *t)).map_err(|reason| AppError::new(StatusCode::FORBIDDEN, reason))?;
        }
        server.sessions.lock(&name, &req.session, &req.targets, Instant::now()).map_err(|e| lock_error(e, &project, &server.people(&name, &caller)))?;
        Ok(Json(server.status(&name, Some(&req.session.session), &caller)?))
    })
    .await
}

async fn release(State(state): State<AppState>, headers: HeaderMap, Path(name): Path<String>, Json(req): Json<LockRequest>) -> Result<Json<Status>> {
    let project = name.clone();
    alone(&state, &project, |state| async move {
        let (mut server, caller) = server(&state, &headers)?;
        let name = canonical(&server, name);
        caller.see(&name)?;
        caller.owns(&req.session)?;
        server.exists(&name)?;
        server.sessions.release(&name, &req.session, &req.targets, Instant::now())?;
        Ok(Json(server.status(&name, Some(&req.session.session), &caller)?))
    })
    .await
}

async fn close(State(state): State<AppState>, headers: HeaderMap, Path(name): Path<String>, Json(session): Json<Session>) -> Result<Json<Status>> {
    let project = name.clone();
    alone(&state, &project, |state| async move {
        let (mut server, caller) = server(&state, &headers)?;
        let name = canonical(&server, name);
        caller.see(&name)?;
        caller.owns(&session)?;
        server.exists(&name)?;
        server.sessions.close(&name, &session)?;
        log::info!("{} closed {name}", session.user);
        Ok(Json(server.status(&name, None, &caller)?))
    })
    .await
}

/// A project as the web page shows it: the view with the locks and the users working on
/// it, and what the caller may do.
#[derive(Debug, Serialize)]
struct ViewAnswer {
    name: String,
    /// Revision on the server.
    server_revision: u64,
    locks: Vec<Lock>,
    users: Vec<String>,
    rights: Vec<ProjectRight>,
    #[serde(flatten)]
    view: ProjectView,
}

/// The view of the project `name` (kept per revision) with what the answer of the web page
/// shows besides the view.
async fn viewed(state: &AppState, headers: &HeaderMap, name: String) -> Result<(Arc<Viewed>, ViewAnswer)> {
    let (project, answer) = {
        let (mut server, caller) = server(state, headers)?;
        let name = canonical(&server, name);
        caller.see(&name)?;
        let revision = server.store.get(&name).ok_or_else(|| not_found(&name))?.revision;
        let answer = ViewAnswer {
            server_revision: revision,
            locks: redact(server.sessions.locks(&name), None),
            users: server.sessions.users(&name),
            rights: caller.rights(&name).into_iter().collect(),
            name,
            view: ProjectView::default(),
        };
        if let Some(v) = server.views.get(&answer.name, revision) {
            return Ok((v, answer));
        }
        (server.store.get(&answer.name).ok_or_else(|| not_found(&answer.name))?.project.clone(), answer)
    };
    let revision = answer.server_revision;
    let viewed = tokio::task::spawn_blocking(move || Arc::new(Viewed::new(project, revision))).await.map_err(|e| AppError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    lock_server(state).views.put(&answer.name, viewed.clone());
    Ok((viewed, answer))
}

/// `GET /api/v1/projects/{name}/view?lang=de`: pages, sections, structures and devices
/// for the web page (read only).
async fn view(State(state): State<AppState>, headers: HeaderMap, Path(name): Path<String>, Query(q): Query<TextQuery>) -> Result<Json<ViewAnswer>> {
    let (viewed, mut answer) = viewed(&state, &headers, name).await?;
    answer.view = viewed.view(q.lang());
    Ok(Json(answer))
}

/// Work on a viewed project (its analysis) on another thread.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(f).await.map_err(|e| AppError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

/// The caller may enter results of the inspection: reviewers and editors.
fn records(rights: &[ProjectRight]) -> bool {
    [ProjectRight::Review, ProjectRight::EditPages, ProjectRight::EditProject].iter().any(|r| rights.contains(r))
}

/// The report of a viewed project in a language (the titles of the characteristics).
fn inspection_sheet(viewed: &Viewed, answer: ViewAnswer, lang: openecraft_i18n::Lang) -> InspectionSheet {
    InspectionSheet { name: answer.name, revision: answer.server_revision, rights: answer.rights, report: openecraft_i18n::with_lang(lang, || viewed.inspection()) }
}

/// `GET /api/v1/projects/{name}/inspection?lang=de`: the inspection and test report as saved.
async fn inspection(State(state): State<AppState>, headers: HeaderMap, Path(name): Path<String>, Query(q): Query<TextQuery>) -> Result<Json<InspectionSheet>> {
    let (viewed, answer) = viewed(&state, &headers, name).await?;
    let lang = q.lang();
    Ok(Json(blocking(move || inspection_sheet(&viewed, answer, lang)).await?))
}

/// `GET /api/v1/projects/{name}/inspection.xlsx?lang=de`: the report as an Excel workbook
/// (the summary and the circuits).
async fn inspection_xlsx(State(state): State<AppState>, headers: HeaderMap, Path(name): Path<String>, Query(q): Query<TextQuery>) -> Result<Response> {
    let (viewed, answer) = viewed(&state, &headers, name).await?;
    let lang = q.lang();
    let bytes = blocking(move || {
        openecraft_i18n::with_lang(lang, || inspection::workbook(&viewed.inspection()))
    })
    .await?;
    let file: String = answer.name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    let disposition = header::HeaderValue::from_str(&format!("attachment; filename=\"{file}-inspection.xlsx\"")).map_err(|e| bad(e.to_string()))?;
    let kind = header::HeaderValue::from_static("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet");
    Ok(([(header::CONTENT_TYPE, kind), (header::CONTENT_DISPOSITION, disposition)], bytes).into_response())
}

/// Sets the results of one circuit or source of the inspection (or, without either, the
/// data of the report and the visual inspection) in the saved project, without opening
/// it and without a lock (sessions merge them record by record). Refused if they were
/// changed since they were loaded.
async fn save_inspection(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Query(q): Query<TextQuery>,
    Json(req): Json<InspectionUpdate>,
) -> Result<Json<InspectionSheet>> {
    let (before, answer) = viewed(&state, &headers, name).await?;
    let name = answer.name.clone();
    if !records(&answer.rights) {
        return Err(AppError::new(StatusCode::FORBIDDEN, format!("you may not enter inspection results in project '{name}'")));
    }
    // What the update is about: a circuit, a source or the header.
    enum Record {
        Circuit(Vec<(inspection::Field, String)>),
        Source(Vec<(inspection::SourceField, String)>),
        Header,
    }
    let unknown = |k: &String| bad(format!("unknown field '{k}'"));
    let record = if !req.circuit.trim().is_empty() {
        Record::Circuit(req.values.iter().map(|(k, v)| inspection::Field::from_key(k).map(|f| (f, v.clone())).ok_or_else(|| unknown(k))).collect::<Result<_>>()?)
    } else if !req.source.trim().is_empty() {
        Record::Source(req.values.iter().map(|(k, v)| inspection::SourceField::from_key(k).map(|f| (f, v.clone())).ok_or_else(|| unknown(k))).collect::<Result<_>>()?)
    } else {
        Record::Header
    };
    let (circuit, source, is_circuit) = (req.circuit.clone(), req.source.clone(), matches!(record, Record::Circuit(_)));
    let exists = blocking(move || {
        let report = before.inspection();
        if is_circuit { report.circuits.iter().any(|c| c.circuit == circuit) } else { report.sources.iter().any(|s| s.device == source) }
    });
    let what = match &record {
        Record::Circuit(_) => format!("the results of {}", req.circuit),
        Record::Source(_) => format!("the results of {}", req.source),
        Record::Header => "the data of the report".to_string(),
    };
    if !matches!(record, Record::Header) && !exists.await? {
        let tag = if req.circuit.trim().is_empty() { &req.source } else { &req.circuit };
        return Err(AppError::new(StatusCode::NOT_FOUND, format!("circuit or source '{tag}' not found")));
    }
    let (project, asked) = (answer.name.clone(), headers.clone());
    alone(&state, &project, |state| async move {
        let (caller, user, entry) = {
            let (server, caller) = server(&state, &asked)?;
            // Judged again: this is the moment nobody else changes the project.
            caller.see(&name)?;
            if !records(&caller.rights(&name).into_iter().collect::<Vec<_>>()) {
                return Err(AppError::new(StatusCode::FORBIDDEN, format!("you may not enter inspection results in project '{name}'")));
            }
            let user = caller.name(&req.user, &server.users)?;
            let entry = server.store.get(&name).ok_or_else(|| not_found(&name))?;
            let stored = &entry.project.inspection;
            let rev = match &record {
                Record::Circuit(_) => stored.result(&req.circuit).map_or(0, |r| r.rev),
                Record::Source(_) => stored.source(&req.source).map_or(0, |r| r.rev),
                Record::Header => stored.header.rev,
            };
            if rev != req.rev {
                return Err(AppError::new(StatusCode::CONFLICT, format!("{what} were changed meanwhile: load them again")));
            }
            let entry = entry.clone();
            (caller, user, entry)
        };
        let (of, by) = (name.clone(), user.clone());
        let prepared = blocking(move || -> Result<Option<Prepared>> {
            let mut project = entry.project.clone();
            match &record {
                Record::Circuit(fields) => {
                    for (field, value) in fields {
                        inspection::set(&mut project, &req.circuit, *field, value).map_err(bad)?;
                    }
                    if project.inspection.result(&req.circuit).is_some_and(|r| r.tester.is_empty() && r.rev > 0) {
                        inspection::set(&mut project, &req.circuit, inspection::Field::Tester, &by).map_err(bad)?;
                    }
                }
                Record::Source(fields) => {
                    for (field, value) in fields {
                        inspection::set_source(&mut project, &req.source, *field, value).map_err(bad)?;
                    }
                }
                Record::Header => {
                    inspection::set_header_all(&mut project, req.values.iter().map(|(k, v)| (k.as_str(), v.as_str()))).map_err(bad)?;
                }
            }
            if project.inspection == entry.project.inspection {
                return Ok(None);
            }
            caller.admit(&of, &entry.project, &mut project)?;
            refuse_not_finite(&project)?;
            Ok(Some(Prepared::save(&of, &entry, project, &by, openecraft_auth::unix_now())?))
        });
        if let Some(prepared) = prepared.await?? {
            let revision = stored(&state, begin(&state, &name, "", prepared)?).await?;
            log::info!("{user} entered {what} of the inspection in {name} (revision {revision})");
        }
        Ok(())
    })
    .await?;
    let (viewed, answer) = viewed(&state, &headers, answer.name).await?;
    let lang = q.lang();
    Ok(Json(blocking(move || inspection_sheet(&viewed, answer, lang)).await?))
}

/// `GET /api/v1/projects/{name}/pages/{id}/svg`: a page drawn as on paper.
async fn page_svg(State(state): State<AppState>, headers: HeaderMap, Path((name, id)): Path<(String, u64)>) -> Result<Response> {
    let (viewed, _) = viewed(&state, &headers, name).await?;
    let svg = tokio::task::spawn_blocking(move || viewed.page_svg(id)).await.map_err(|e| AppError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let svg = svg.ok_or_else(|| AppError::new(StatusCode::NOT_FOUND, format!("page {id} not found")))?;
    Ok(([(header::CONTENT_TYPE, "image/svg+xml"), (header::CACHE_CONTROL, "private, no-cache")], svg.to_string()).into_response())
}

async fn project_access(State(state): State<AppState>, headers: HeaderMap, Path(name): Path<String>) -> Result<Json<ProjectAccess>> {
    let (server, caller) = server(&state, &headers)?;
    let name = canonical(&server, name);
    caller.need(&name, ProjectRight::ManageAccess)?;
    server.exists(&name)?;
    Ok(Json(server.project_access(&name, &caller)))
}

/// Replaces the grants on the project. Nobody gives rights they do not have.
async fn save_project_access(State(state): State<AppState>, headers: HeaderMap, Path(name): Path<String>, Json(grants): Json<Vec<Grant>>) -> Result<Json<ProjectAccess>> {
    let (mut server, caller) = server(&state, &headers)?;
    let name = canonical(&server, name);
    caller.need(&name, ProjectRight::ManageAccess)?;
    server.exists(&name)?;
    let allowed = server.project_access(&name, &caller).roles;
    let old = server.access.config.policy.grants_on(&name);
    for g in grants.iter().chain(&old) {
        if !allowed.iter().any(|r| r.eq_ignore_ascii_case(g.role.trim())) {
            return Err(AppError::new(StatusCode::FORBIDDEN, format!("you may not give or take the role '{}'", g.role.trim())));
        }
    }
    // Managers of the project may deny more, but only administrators lift denials.
    if !caller.may(SERVER, ProjectRight::Administer) && !denials(&old, &name).is_subset(&denials(&grants, &name)) {
        return Err(AppError::new(StatusCode::FORBIDDEN, "only administrators lift denials".into()));
    }
    let mut policy = server.access.config.policy.clone();
    policy.set_grants_on(&name, grants);
    server.access.set_policy(policy).map_err(bad)?;
    log::info!("access to {name} changed by {}", caller.user.as_deref().unwrap_or("token"));
    Ok(Json(server.project_access(&name, &caller)))
}

/// The denials among grants on the project `name`, comparable.
fn denials(grants: &[Grant], name: &str) -> BTreeSet<(Subject, String)> {
    grants.iter().filter(|g| g.deny).map(|g| (g.subject.clone(), format!("{}\n{}", g.role.trim().to_lowercase(), Grant { scope: name.into(), ..g.clone() }.scope()))).collect()
}

/// Checks a password (Argon2) without holding the server or blocking other requests.
async fn password_matches(password: &str, hash: Option<&str>) -> bool {
    let (password, hash) = (password.to_string(), hash.map(String::from));
    tokio::task::spawn_blocking(move || openecraft_auth::verify_account_password(&password, hash.as_deref())).await.unwrap_or(false)
}

/// Signs in with a local account or, if the server has none of that name, with its
/// directories; a directory user gets an account (role, groups, sessions) on the
/// first sign-in.
async fn login(State(state): State<AppState>, ClientIp(client): ClientIp, Json(req): Json<LoginRequest>) -> Result<Json<LoginResponse>> {
    if let Some(wait) = lock_server(&state).throttle.wait(&req.user, client, Instant::now()) {
        return Err(AppError::new(StatusCode::TOO_MANY_REQUESTS, format!("too many failed sign-ins, try again in {wait} s")));
    }
    let refused = || {
        lock_server(&state).throttle.failed(&req.user, client, Instant::now());
        log::warn!("failed sign-in of '{}'", openecraft_auth::log_text(&req.user));
        AppError::new(StatusCode::UNAUTHORIZED, "wrong user name or password".into())
    };
    let (local, directories) = {
        let mut server = lock_server(&state);
        let local = server.users.find_mut(&req.user).filter(|a| req.provider.trim().is_empty() && a.user.provider.is_empty()).map(|a| a.password.clone());
        (local, server.access.config.directories.clone())
    };
    if local.is_some() || directories.is_empty() {
        // Without an account a password is checked all the same, so the answer does not
        // tell which names exist.
        if !password_matches(&req.password, local.as_deref()).await {
            return Err(refused());
        }
        let mut server = lock_server(&state);
        // The password may have changed meanwhile.
        let account = server.users.find_mut(&req.user).filter(|a| Some(&a.password) == local.as_ref()).ok_or_else(refused)?;
        let token = openecraft_auth::start_session(&mut account.sessions, openecraft_auth::unix_now());
        let user = account.user.clone();
        server.users.save()?;
        server.throttle.succeeded(&req.user, client);
        log::info!("{} signed in", user.name);
        let access = server.access_of(&user);
        return Ok(Json(LoginResponse { token, user, access }));
    }
    let identity = match openecraft_auth::sign_in(&directories, &req.provider, &req.user, &req.password).await {
        Ok(identity) => identity,
        Err(SignInError::Unavailable(e)) => return Err(AppError::new(StatusCode::SERVICE_UNAVAILABLE, e)),
        Err(_) => return Err(refused()),
    };
    let mut server = lock_server(&state);
    let account = match server.users.find_mut(&identity.name) {
        Some(a) if a.user.provider.eq_ignore_ascii_case(&identity.provider) => a,
        Some(_) => return Err(AppError::new(StatusCode::CONFLICT, format!("the name '{}' belongs to another account", identity.name)).code(error_codes::NAME_CONFLICT)),
        None => {
            let user = ProjectUser { name: identity.name.clone(), provider: identity.provider.clone(), ..Default::default() };
            server.users.accounts.push(Account { user, password: String::new(), sessions: Vec::new() });
            server.users.accounts.last_mut().expect("just added")
        }
    };
    account.user.groups = identity.groups;
    let token = openecraft_auth::start_session(&mut account.sessions, openecraft_auth::unix_now());
    let user = account.user.clone();
    server.users.save()?;
    server.throttle.succeeded(&req.user, client);
    log::info!("{} signed in with {}", user.name, user.provider);
    let access = server.access_of(&user);
    Ok(Json(LoginResponse { token, user, access }))
}

/// Restores only a user's sign-in, never the server token or anonymous access.
/// Reading it neither creates a token nor extends its absolute lifetime.
async fn current_account(State(state): State<AppState>, headers: HeaderMap) -> Result<Response> {
    let server = lock_server(&state);
    let token = presented(&headers).filter(|t| !state.token.as_ref().is_some_and(|root| token_matches(t, root)));
    let user = token.and_then(|t| server.users.by_token(t)).map(|a| a.user.clone())
        .ok_or_else(|| AppError::new(StatusCode::UNAUTHORIZED, "a signed-in user session is required".into()))?;
    let access = server.access_of(&user);
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(CurrentAccount { user, access })).into_response())
}

/// A signed-in user changes their phone number and e-mail address; name and code stay as an administrator entered them.
async fn save_contact(State(state): State<AppState>, headers: HeaderMap, Json(req): Json<Contact>) -> Result<Json<ProjectUser>> {
    let (mut server, caller) = server(&state, &headers)?;
    let account = caller.user.as_ref().and_then(|name| server.users.find_mut(name)).ok_or_else(|| AppError::new(StatusCode::UNAUTHORIZED, "a signed-in user session is required".into()))?;
    account.user.profile = Profile { phone: req.phone, email: req.email, ..account.user.profile.clone() }.checked().map_err(bad)?;
    let user = account.user.clone();
    server.users.save()?;
    Ok(Json(user))
}

async fn logout(State(state): State<AppState>, headers: HeaderMap) -> Result<StatusCode> {
    let Some(token) = presented(&headers).map(str::to_string) else { return Ok(StatusCode::NO_CONTENT) };
    let mut server = lock_server(&state);
    let ended = server.users.accounts.iter_mut().any(|a| openecraft_auth::end_session(&mut a.sessions, &token));
    if ended {
        server.users.save()?;
        // The projects opened with this sign-in are closed and their locks released.
        let closed = server.sessions.close_owned(&openecraft_auth::sha256_hex(token.as_bytes()));
        if closed > 0 {
            log::info!("{closed} project sessions closed on signing out");
        }
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn list_users(State(state): State<AppState>, ClientIp(client): ClientIp, headers: HeaderMap) -> Result<Json<Vec<ProjectUser>>> {
    let (server, caller) = server(&state, &headers)?;
    caller.admin(client)?;
    Ok(Json(server.users.accounts.iter().map(|a| a.user.clone()).collect()))
}

/// A checked change of an account, with the password as its hash.
struct AccountChange {
    name: String,
    hash: Option<String>,
    role: Option<ProjectRole>,
    projects: Vec<String>,
    groups: Option<Vec<String>>,
    profile: Option<Profile>,
    /// The directory the user signs in with; `None`: as the account has it, a new one is local.
    provider: Option<String>,
}

impl AccountChange {
    fn of(name: &str, req: UserUpdate) -> Result<AccountChange> {
        let name = user(name)?;
        if name.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(bad(format!("'{name}' cannot be used as a user name")));
        }
        let profile = req.profile.map(Profile::checked).transpose().map_err(bad)?;
        let hash = match req.password.as_deref().filter(|p| !p.is_empty()) {
            Some(p) => {
                openecraft_auth::check_password(p).map_err(bad)?;
                Some(openecraft_auth::hash_password(p).map_err(|e| AppError::new(StatusCode::INTERNAL_SERVER_ERROR, e))?)
            }
            None => None,
        };
        let groups = req.groups.map(|g| g.into_iter().map(|g| g.trim().to_string()).filter(|g| !g.is_empty()).collect());
        Ok(AccountChange { name, hash, role: req.role, projects: req.projects, groups, profile, provider: None })
    }
}

impl Server {
    /// Changes an account or adds it, without storing the accounts; `token`: the server token.
    fn change_account(&mut self, token: &Option<String>, change: AccountChange) -> Result<ProjectUser> {
        let AccountChange { name, hash, role, projects, groups, profile, provider } = change;
        // The account as it will be: administrators by role, grant or group count.
        let mut after = self.user_list();
        for u in after.iter_mut().filter(|u| u.name.eq_ignore_ascii_case(&name)) {
            u.role = role;
            if let Some(g) = groups.clone().filter(|_| u.provider.is_empty()) {
                u.groups = g;
            }
        }
        if self.loses_admin(token, &self.access.config.policy, &after) {
            return Err(AppError::new(StatusCode::CONFLICT, "the last administrator cannot be demoted".into()));
        }
        let granted = self.access.config.policy.grants.iter().any(|g| matches!(&g.subject, Subject::User(u) if u.eq_ignore_ascii_case(&name)));
        let directory = provider.as_ref().map(|p| self.access.config.directories.iter().find(|d| d.id.eq_ignore_ascii_case(p)).map(|d| d.id.clone()).ok_or_else(|| bad(format!("there is no directory '{p}'")))).transpose()?;
        match self.users.find_mut(&name) {
            Some(a) => {
                if directory.as_ref().is_some_and(|d| !d.eq_ignore_ascii_case(&a.user.provider)) {
                    return Err(AppError::new(StatusCode::CONFLICT, format!("the name '{name}' belongs to another account")).code(error_codes::NAME_CONFLICT));
                }
                if !a.user.provider.is_empty() && hash.is_some() {
                    return Err(bad(format!("'{name}' signs in with directory {}, which keeps the password", a.user.provider)));
                }
                a.user.role = role;
                a.user.projects = projects;
                if let Some(g) = groups.filter(|_| a.user.provider.is_empty()) {
                    a.user.groups = g;
                }
                if let Some(p) = profile {
                    a.user.profile = p;
                }
                if let Some(h) = hash {
                    a.password = h;
                    a.sessions.clear();
                }
                Ok(a.user.clone())
            }
            None => {
                let mut user = ProjectUser { name: name.clone(), role, projects, profile: profile.unwrap_or_default(), ..Default::default() };
                let password = match directory {
                    // The directory has the password and names the groups at the first sign-in.
                    Some(_) if hash.is_some() => return Err(bad(format!("'{name}' signs in with a directory, which keeps the password"))),
                    Some(d) => {
                        user.provider = d;
                        String::new()
                    }
                    None => {
                        user.groups = groups.unwrap_or_default();
                        let password = hash.ok_or_else(|| bad("a new user needs a password"))?;
                        // Without role, groups or grants of their own the account could do nothing.
                        if role.is_none() && user.groups.is_empty() && !granted {
                            return Err(bad("a new user needs a role (viewer, reviewer, editor, manager or admin), groups or grants in the access settings"));
                        }
                        password
                    }
                };
                self.users.accounts.push(Account { user: user.clone(), password, sessions: Vec::new() });
                Ok(user)
            }
        }
    }
}

async fn save_user(State(state): State<AppState>, ClientIp(client): ClientIp, headers: HeaderMap, Path(name): Path<String>, Json(req): Json<UserUpdate>) -> Result<Json<ProjectUser>> {
    let (mut server, caller) = server(&state, &headers)?;
    caller.admin(client)?;
    let user = server.change_account(&state.token, AccountChange::of(&name, req)?)?;
    server.users.save()?;
    log::info!("user {} saved", user.name);
    Ok(Json(user))
}

async fn delete_user(State(state): State<AppState>, ClientIp(client): ClientIp, headers: HeaderMap, Path(name): Path<String>) -> Result<StatusCode> {
    let (mut server, caller) = server(&state, &headers)?;
    caller.admin(client)?;
    let after: Vec<ProjectUser> = server.user_list().into_iter().filter(|u| !u.name.eq_ignore_ascii_case(name.trim())).collect();
    if server.loses_admin(&state.token, &server.access.config.policy, &after) {
        return Err(AppError::new(StatusCode::CONFLICT, "the last administrator cannot be deleted".into()));
    }
    let before = server.users.accounts.len();
    server.users.accounts.retain(|a| !a.user.name.eq_ignore_ascii_case(name.trim()));
    if server.users.accounts.len() == before {
        return Err(AppError::new(StatusCode::NOT_FOUND, format!("user '{name}' not found")));
    }
    server.users.save()?;
    // A deleted user keeps no project open and no page locked.
    let closed = server.sessions.close_user(&name);
    log::info!("user {} deleted ({closed} project sessions closed)", name.trim());
    Ok(StatusCode::NO_CONTENT)
}

/// The projects a user may see, with their rights on each, as their next request finds them.
async fn user_projects(State(state): State<AppState>, ClientIp(client): ClientIp, headers: HeaderMap, Path(name): Path<String>) -> Result<Json<Vec<UserProject>>> {
    let (mut server, caller) = server(&state, &headers)?;
    caller.admin(client)?;
    let user = server.users.find_mut(name.trim()).map(|a| a.user.clone()).ok_or_else(|| AppError::new(StatusCode::NOT_FOUND, format!("user '{name}' not found")))?;
    let access = server.access_of(&user);
    let of = |name: &String| UserProject { name: name.clone(), rights: access.rights(name).into_iter().collect() };
    Ok(Json(server.store.projects.keys().map(of).filter(|p| p.rights.contains(&ProjectRight::View)).collect()))
}

async fn access(State(state): State<AppState>, ClientIp(client): ClientIp, headers: HeaderMap) -> Result<Json<Settings<ProjectRight>>> {
    let (server, caller) = server(&state, &headers)?;
    caller.admin(client)?;
    Ok(Json(server.access.settings()))
}

/// The access settings of the file `path`. A grant on a working section that would not do what it says is a warning: such
/// a scope had no meaning before there were sections, and the file worked.
pub fn open_access(path: &std::path::Path) -> std::io::Result<AccessFile<ProjectRight>> {
    let access = AccessFile::open(path, Default::default())?;
    if let Err(e) = check_section_grants(&access.config.policy) {
        log::warn!("access settings: {e}");
    }
    Ok(access)
}

async fn save_access(State(state): State<AppState>, ClientIp(client): ClientIp, headers: HeaderMap, Json(policy): Json<Policy<ProjectRight>>) -> Result<Json<Settings<ProjectRight>>> {
    let (mut server, caller) = server(&state, &headers)?;
    caller.admin(client)?;
    if server.loses_admin(&state.token, &policy, &server.user_list()) {
        return Err(AppError::new(StatusCode::CONFLICT, "the access settings would leave nobody who manages users".into()));
    }
    check_section_grants(&policy).map_err(bad)?;
    server.access.set_policy(policy).map_err(bad)?;
    log::info!("access settings changed by {}", caller.user.as_deref().unwrap_or("token"));
    Ok(Json(server.access.settings()))
}

/// `?limit=`: ended sessions to answer with (default [`SESSIONS_SHOWN`]).
#[derive(serde::Deserialize)]
struct SessionsQuery {
    limit: Option<usize>,
}

/// Ended sessions answered without `limit`.
const SESSIONS_SHOWN: usize = 500;

/// The open sessions with the names of their locked pages and the last ended ones
/// (administrators).
async fn sessions(State(state): State<AppState>, ClientIp(client): ClientIp, headers: HeaderMap, Query(q): Query<SessionsQuery>) -> Result<Json<SessionList>> {
    let (server, caller) = server(&state, &headers)?;
    caller.admin(client)?;
    let mut active = server.sessions.active(Instant::now());
    for r in &mut active {
        r.profile = server.users.accounts.iter().find(|a| a.user.name.eq_ignore_ascii_case(&r.user)).map(|a| a.user.profile.clone()).unwrap_or_default();
        let Some(entry) = server.store.get(&r.project) else { continue };
        r.pages = r
            .locks
            .iter()
            .filter_map(|t| match t {
                Target::Page(id) => entry.project.pages.iter().find(|p| p.id == *id).map(openecraft_core::structure::page_full_name),
                Target::Project => None,
            })
            .collect();
    }
    let history = server.sessions.history.recent(q.limit.unwrap_or(SESSIONS_SHOWN));
    Ok(Json(SessionList { active, history, kept: crate::history::KEPT }))
}

async fn directories(State(state): State<AppState>, ClientIp(client): ClientIp, headers: HeaderMap) -> Result<Json<Vec<DirectoryEntry>>> {
    let (server, caller) = server(&state, &headers)?;
    caller.admin(client)?;
    Ok(Json(server.access.config.directories.iter().map(DirectoryEntry::of).collect()))
}

/// Creates or changes a directory users sign in with.
async fn put_directory(State(state): State<AppState>, ClientIp(client): ClientIp, headers: HeaderMap, Path(id): Path<String>, Json(d): Json<Directory>) -> Result<Json<DirectoryEntry>> {
    let (mut server, caller) = server(&state, &headers)?;
    caller.admin(client)?;
    let d = admin::directory_of(&server.access.config.directories, &id, d).map_err(bad)?;
    let list = admin::with_directory(&server.access.config.directories, d.clone());
    server.access.set_directories(list).map_err(bad)?;
    log::info!("saved directory {} ({})", d.id, caller.user.as_deref().unwrap_or("token"));
    Ok(Json(DirectoryEntry::of(&d)))
}

/// Removes a directory; its users keep their accounts but cannot sign in.
async fn delete_directory(State(state): State<AppState>, ClientIp(client): ClientIp, headers: HeaderMap, Path(id): Path<String>) -> Result<StatusCode> {
    let (mut server, caller) = server(&state, &headers)?;
    caller.admin(client)?;
    let list = admin::without_directory(&server.access.config.directories, &id).ok_or_else(|| AppError::new(StatusCode::NOT_FOUND, format!("directory '{id}' not found")))?;
    server.access.set_directories(list).map_err(bad)?;
    log::info!("deleted directory {id} ({})", caller.user.as_deref().unwrap_or("token"));
    Ok(StatusCode::NO_CONTENT)
}

/// Tests the settings of a directory (saved or not).
async fn test_directory(State(state): State<AppState>, ClientIp(client): ClientIp, headers: HeaderMap, Path(id): Path<String>, Json(req): Json<DirectoryTestRequest>) -> Result<Json<DirectoryTest>> {
    let d = {
        let (server, caller) = server(&state, &headers)?;
        caller.admin(client)?;
        admin::directory_of(&server.access.config.directories, &id, req.directory).map_err(bad)?
    };
    Ok(Json(admin::test_directory(&d, &req.name, &req.password).await))
}

#[cfg(test)]
mod tests;
