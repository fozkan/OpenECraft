use super::*;
use axum::body::Body;
use axum::http::Request;
use http_body_util::BodyExt;
use openecraft_core::collab::{Outcome, ProjectMeta, UserImport, UserImportResult};
use openecraft_core::model::{Page, PageKind, Project};
use serde::de::DeserializeOwned;
use serde::Serialize;
use tower::ServiceExt;

const TOKEN: &str = "secret-token";

#[tokio::test]
async fn session_snapshot_keeps_own_locks_and_never_exposes_another_sessions_id() {
    let app = app(Some(TOKEN));
    let mut tokens = Vec::new();
    for user in ["anna", "ben"] {
        let update = UserUpdate { password: Some(format!("{user}-password")), role: Some(ProjectRole::Editor), ..Default::default() };
        assert!(with(&app, "PUT", &format!("/api/v1/users/{user}"), TOKEN, &update).await.0.is_success());
        let (_, body) = with(&app, "POST", "/api/v1/login", TOKEN, &LoginRequest { user: user.into(), password: format!("{user}-password"), ..Default::default() }).await;
        tokens.push(serde_json::from_str::<LoginResponse>(&body).unwrap().token);
    }
    let (_, body) = with(&app, "POST", "/api/v1/projects", &tokens[0], &CreateRequest { name: "Snapshot test".into(), user: "anna".into(), project: two_pages() }).await;
    let anna: Opened = serde_json::from_str(&body).unwrap();
    let path = "/api/v1/projects/Snapshot%20test";
    let (_, body) = with(&app, "POST", &format!("{path}/open"), &tokens[1], &OpenRequest { user: "ben".into() }).await;
    let ben: Opened = serde_json::from_str(&body).unwrap();
    for (opened, token, target) in [(&anna, &tokens[0], Target::Project), (&ben, &tokens[1], Target::Page(anna.snapshot.project.pages[1].id))] {
        assert!(with(&app, "POST", &format!("{path}/lock"), token, &LockRequest { session: opened.session.clone(), targets: vec![target] }).await.0.is_success());
    }
    let (code, body) = with(&app, "POST", &format!("{path}/snapshot"), &tokens[0], &anna.session).await;
    assert!(code.is_success());
    let snap: Snapshot = serde_json::from_str(&body).unwrap();
    assert!(snap.locks.iter().any(|l| l.target == Target::Project && l.session == anna.session.session));
    assert!(snap.locks.iter().filter(|l| l.user == "ben").all(|l| l.session != ben.session.session));
    assert!(!body.contains(&ben.session.session));
    let (_, body) = with(&app, "GET", path, &tokens[0], &()).await;
    assert!(!body.contains(&anna.session.session));
    assert!(!body.contains(&ben.session.session));
    assert_eq!(with(&app, "POST", &format!("{path}/snapshot"), &tokens[0], &ben.session).await.0, StatusCode::FORBIDDEN);
    let invalid = Session { session: "not-a-session".into(), ..anna.session };
    assert!(!with(&app, "POST", &format!("{path}/snapshot"), &tokens[0], &invalid).await.0.is_success());
}

/// The legal notice of the test servers.
fn legal() -> openecraft_parts::legal::LegalNotice {
    openecraft_parts::legal::LegalNotice { name: "ACME GmbH".into(), privacy: "Hosted by ACME".into(), ..Default::default() }
}

fn app(token: Option<&str>) -> Router {
    app_with(token, false)
}

fn app_with(token: Option<&str>, web: bool) -> Router {
    app_of(Store::in_memory(), token, web)
}

fn app_of(store: Store, token: Option<&str>, web: bool) -> Router {
    router(state_of(store, token, web))
}

fn state(token: Option<&str>, web: bool) -> AppState {
    state_of(Store::in_memory(), token, web)
}

fn state_of(store: Store, token: Option<&str>, web: bool) -> AppState {
    let server = Server { store, sessions: Sessions::default(), users: Users::default(), access: AccessFile::in_memory(Default::default()), throttle: Throttle::default(), views: Views::default() };
    AppState { server: Arc::new(Mutex::new(server)), projects: Default::default(), token: token.map(String::from), web, legal: Arc::new(legal()), cloudflare: None, trusted_proxies: Default::default() }
}

async fn call(app: &Router, method: &str, uri: &str, token: Option<&str>, body: String) -> (StatusCode, String) {
    let mut req = Request::builder().method(method).uri(uri).header(header::CONTENT_TYPE, "application/json");
    if let Some(t) = token {
        req = req.header(header::AUTHORIZATION, format!("Bearer {t}"));
    }
    let resp = app.clone().oneshot(req.body(Body::from(body)).unwrap()).await.unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    (status, String::from_utf8_lossy(&bytes).to_string())
}

/// Request that must succeed, decoded.
async fn ok<T: DeserializeOwned>(app: &Router, method: &str, uri: &str, body: &impl Serialize) -> T {
    let (status, text) = call(app, method, uri, None, serde_json::to_string(body).unwrap()).await;
    assert!(status.is_success(), "{method} {uri}: {status} {text}");
    serde_json::from_str(&text).unwrap()
}

async fn error(app: &Router, method: &str, uri: &str, body: &impl Serialize) -> (StatusCode, String) {
    let (status, text) = call(app, method, uri, None, serde_json::to_string(body).unwrap()).await;
    (status, serde_json::from_str::<ApiError>(&text).map(|e| e.error).unwrap_or(text))
}

fn two_pages() -> Project {
    let mut prj = Project::default();
    let id = prj.new_id();
    prj.pages.push(Page::new(id, "2", "Motors", PageKind::Schematic));
    prj
}

async fn create(app: &Router, user: &str) -> Opened {
    let req = CreateRequest { name: "Plant 1".into(), user: user.into(), project: two_pages() };
    ok(app, "POST", "/api/v1/projects", &req).await
}

async fn open(app: &Router, user: &str) -> Opened {
    ok(app, "POST", "/api/v1/projects/Plant%201/open", &OpenRequest { user: user.into() }).await
}

#[tokio::test]
async fn create_list_and_open() {
    let app = app(None);
    let anna = create(&app, "anna").await;
    assert_eq!(anna.snapshot.revision, 1);
    assert_eq!(anna.snapshot.project.pages.len(), 2);
    let ben = open(&app, "ben").await;
    assert_ne!(anna.session.session, ben.session.session);
    // Every session gets its own ids.
    assert!(ben.first_id >= anna.first_id + openecraft_core::collab::ID_BLOCK);

    let list: Vec<ProjectSummary> = ok(&app, "GET", "/api/v1/projects", &()).await;
    assert_eq!(list.len(), 1);
    assert_eq!((list[0].name.as_str(), list[0].pages), ("Plant 1", 2));
    assert_eq!(list[0].users, vec!["anna".to_string(), "ben".to_string()]);

    let info: ServerInfo = ok(&app, "GET", "/api/v1/info", &()).await;
    assert_eq!(info.projects, 1);

    let req = CreateRequest { name: "Plant 1".into(), user: "ben".into(), project: Project::default() };
    assert_eq!(error(&app, "POST", "/api/v1/projects", &req).await.0, StatusCode::CONFLICT);
    // Windows and macOS would store it in the same file.
    let req = CreateRequest { name: "plant 1".into(), user: "ben".into(), project: Project::default() };
    let (status, text) = error(&app, "POST", "/api/v1/projects", &req).await;
    assert_eq!((status, text.as_str()), (StatusCode::CONFLICT, "project 'Plant 1' already exists"));
    // The answer names the kind: a taken name, where the status 409 is also that of a lock.
    let answer: ApiError = serde_json::from_str(&call(&app, "POST", "/api/v1/projects", None, serde_json::to_string(&req).unwrap()).await.1).unwrap();
    assert_eq!(answer.code.as_deref(), Some(openecraft_parts::api::error_codes::NAME_CONFLICT));
    let req = CreateRequest { name: "../x".into(), user: "ben".into(), project: Project::default() };
    assert_eq!(error(&app, "POST", "/api/v1/projects", &req).await.0, StatusCode::BAD_REQUEST);
    let req = CreateRequest { name: "x".into(), user: " ".into(), project: Project::default() };
    assert_eq!(error(&app, "POST", "/api/v1/projects", &req).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(error(&app, "POST", "/api/v1/projects/nope/open", &OpenRequest { user: "ben".into() }).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn two_users_edit_different_pages() {
    let app = app(None);
    let anna = create(&app, "anna").await;
    let ben = open(&app, "ben").await;
    let (p1, p2) = (anna.snapshot.project.pages[0].id, anna.snapshot.project.pages[1].id);
    let path = "/api/v1/projects/Plant%201";

    let lock = |s: &Opened, t: Target| LockRequest { session: s.session.clone(), targets: vec![t] };
    let _: Status = ok(&app, "POST", &format!("{path}/lock"), &lock(&anna, Target::Page(p1))).await;
    let status: Status = ok(&app, "POST", &format!("{path}/lock"), &lock(&ben, Target::Page(p2))).await;
    assert_eq!(status.locks.len(), 2);
    let (code, msg) = error(&app, "POST", &format!("{path}/lock"), &lock(&ben, Target::Page(p1))).await;
    assert_eq!(code, StatusCode::CONFLICT);
    assert!(msg.contains("anna"), "{msg}");
    assert_eq!(error(&app, "POST", &format!("{path}/lock"), &lock(&ben, Target::Page(999_999))).await.0, StatusCode::NOT_FOUND);

    // Both change both pages and the project name; each keeps only what they locked.
    let mut a = anna.snapshot.project.clone();
    a.pages[0].description = "anna 1".into();
    a.pages[1].description = "anna 2".into();
    a.info.name = "anna".into();
    let mut b = ben.snapshot.project.clone();
    b.pages[0].description = "ben 1".into();
    b.pages[1].description = "ben 2".into();
    let saved: Snapshot = ok(&app, "PUT", path, &SaveRequest { session: anna.session.clone(), project: a, release: Vec::new(), ..Default::default() }).await;
    assert_eq!(saved.revision, 2);
    let saved: Snapshot = ok(&app, "PUT", path, &SaveRequest { session: ben.session.clone(), project: b, release: vec![Target::Page(p2)], ..Default::default() }).await;
    assert_eq!(saved.revision, 3);
    assert_eq!(saved.project.pages[0].description, "anna 1");
    assert_eq!(saved.project.pages[1].description, "ben 2");
    assert_eq!(saved.project.info.name, anna.snapshot.project.info.name);
    assert_eq!(saved.locks.len(), 1);

    let snap: Snapshot = ok(&app, "GET", path, &()).await;
    assert_eq!(snap, saved);
    let status: Status = ok(&app, "POST", &format!("{path}/status"), &ben.session).await;
    assert_eq!(status.revision, 3);
}

#[tokio::test]
async fn pages_locked_by_others_cannot_be_deleted() {
    let app = app(None);
    let anna = create(&app, "anna").await;
    let ben = open(&app, "ben").await;
    let p2 = anna.snapshot.project.pages[1].id;
    let path = "/api/v1/projects/Plant%201";
    let _: Status = ok(&app, "POST", &format!("{path}/lock"), &LockRequest { session: anna.session.clone(), targets: vec![Target::Project] }).await;
    let _: Status = ok(&app, "POST", &format!("{path}/lock"), &LockRequest { session: ben.session.clone(), targets: vec![Target::Page(p2)] }).await;
    let mut a = anna.snapshot.project.clone();
    a.pages.pop();
    let req = SaveRequest { session: anna.session.clone(), project: a, release: Vec::new(), ..Default::default() };
    let (code, msg) = error(&app, "PUT", path, &req).await;
    assert_eq!(code, StatusCode::CONFLICT);
    assert!(msg.contains("ben"), "{msg}");

    // Released: now it can go.
    let _: Status = ok(&app, "POST", &format!("{path}/close"), &ben.session).await;
    let saved: Snapshot = ok(&app, "PUT", path, &req).await;
    assert_eq!(saved.project.pages.len(), 1);
    // The closed session is gone.
    assert_eq!(error(&app, "POST", &format!("{path}/status"), &ben.session).await.0, StatusCode::GONE);
}

#[tokio::test]
async fn token_is_required_for_everything() {
    let app = app(Some(TOKEN));
    assert_eq!(call(&app, "GET", "/api/v1/projects", None, String::new()).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(call(&app, "GET", "/api/v1/projects", Some("wrong"), String::new()).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(call(&app, "GET", "/api/v1/projects", Some(TOKEN), String::new()).await.0, StatusCode::OK);
    let req = serde_json::to_string(&CreateRequest { name: "p".into(), user: "anna".into(), project: Project::default() }).unwrap();
    assert_eq!(call(&app, "POST", "/api/v1/projects", None, req.clone()).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(call(&app, "POST", "/api/v1/projects", Some(TOKEN), req).await.0, StatusCode::CREATED);
}

/// Request with a bearer token; returns status and body.
async fn with(app: &Router, method: &str, uri: &str, token: &str, body: &impl Serialize) -> (StatusCode, String) {
    call(app, method, uri, Some(token), serde_json::to_string(body).unwrap()).await
}

#[tokio::test]
async fn users_roles_and_projects() {
    let app = app(Some(TOKEN));
    // The server token creates the users.
    for (name, role, projects) in [("anna", ProjectRole::Editor, vec![]), ("vic", ProjectRole::Viewer, vec![]), ("eve", ProjectRole::Editor, vec!["Office".to_string()])] {
        let req = UserUpdate { password: Some(format!("{name}-password")), role: Some(role), projects, groups: None, profile: None };
        let (s, text) = with(&app, "PUT", &format!("/api/v1/users/{name}"), TOKEN, &req).await;
        assert!(s.is_success(), "{s} {text}");
    }
    let (s, _) = with(&app, "PUT", "/api/v1/users/nopw", TOKEN, &UserUpdate::default()).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "a new user needs a password");
    // Without a token nothing works any more.
    let (s, _) = call(&app, "GET", "/api/v1/projects", None, String::new()).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let login = |name: &str| LoginRequest { user: name.into(), password: format!("{name}-password"), ..Default::default() };
    let (s, _) = call(&app, "POST", "/api/v1/login", None, serde_json::to_string(&LoginRequest { user: "anna".into(), password: "wrong".into(), ..Default::default() }).unwrap()).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let session = |text: String| serde_json::from_str::<LoginResponse>(&text).unwrap().token;
    let anna = session(call(&app, "POST", "/api/v1/login", None, serde_json::to_string(&login("anna")).unwrap()).await.1);
    let vic = session(call(&app, "POST", "/api/v1/login", None, serde_json::to_string(&login("vic")).unwrap()).await.1);
    let eve = session(call(&app, "POST", "/api/v1/login", None, serde_json::to_string(&login("eve")).unwrap()).await.1);

    // Anna creates the project; the user name is hers whatever the request says.
    let req = CreateRequest { name: "Plant 1".into(), user: "someone".into(), project: two_pages() };
    let (s, text) = with(&app, "POST", "/api/v1/projects", &anna, &req).await;
    assert_eq!(s, StatusCode::CREATED, "{text}");
    let opened: Opened = serde_json::from_str(&text).unwrap();
    assert_eq!(opened.session.user, "anna");

    // Vic may look, but not lock.
    let (s, text) = with(&app, "POST", "/api/v1/projects/Plant%201/open", &vic, &OpenRequest { user: "x".into() }).await;
    assert!(s.is_success(), "{text}");
    let vic_session: Opened = serde_json::from_str(&text).unwrap();
    let lock = LockRequest { session: vic_session.session.clone(), targets: vec![Target::Project] };
    let (s, _) = with(&app, "POST", "/api/v1/projects/Plant%201/lock", &vic, &lock).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    // Nobody uses the session of another user.
    let (s, _) = with(&app, "POST", "/api/v1/projects/Plant%201/status", &vic, &opened.session).await;
    assert_eq!(s, StatusCode::FORBIDDEN);

    // Eve only sees the office project.
    let (_, text) = with(&app, "GET", "/api/v1/projects", &eve, &()).await;
    assert_eq!(serde_json::from_str::<Vec<ProjectSummary>>(&text).unwrap().len(), 0);
    let (s, _) = with(&app, "GET", "/api/v1/projects/Plant%201", &eve, &()).await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    // Only administrators manage users.
    let (s, _) = with(&app, "GET", "/api/v1/users", &anna, &()).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, text) = with(&app, "GET", "/api/v1/users", TOKEN, &()).await;
    assert!(s.is_success());
    assert_eq!(serde_json::from_str::<Vec<ProjectUser>>(&text).unwrap().len(), 3);

    // Signing out ends the session; deleting a user removes the account.
    let (s, _) = with(&app, "POST", "/api/v1/logout", &vic, &()).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (s, _) = with(&app, "GET", "/api/v1/projects", &vic, &()).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let (s, _) = with(&app, "DELETE", "/api/v1/users/eve", TOKEN, &()).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (s, _) = with(&app, "DELETE", "/api/v1/users/eve", TOKEN, &()).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

/// Creates local users (`<name>-pw`) with the server token and signs them in.
async fn sign_in(app: &Router, users: &[(&str, Option<ProjectRole>, &[&str])]) -> Vec<String> {
    let mut tokens = Vec::new();
    for (name, role, groups) in users {
        let req = UserUpdate { password: Some(format!("{name}-password")), role: *role, projects: vec![], groups: Some(groups.iter().map(|g| g.to_string()).collect()), profile: None };
        let (s, text) = with(app, "PUT", &format!("/api/v1/users/{name}"), TOKEN, &req).await;
        assert!(s.is_success(), "{s} {text}");
        let login = LoginRequest { user: name.to_string(), password: format!("{name}-password"), ..Default::default() };
        let (s, text) = call(app, "POST", "/api/v1/login", None, serde_json::to_string(&login).unwrap()).await;
        assert!(s.is_success(), "{s} {text}");
        tokens.push(serde_json::from_str::<LoginResponse>(&text).unwrap().token);
    }
    tokens
}

#[tokio::test]
async fn rights_per_project() {
    let app = app(Some(TOKEN));
    let t = sign_in(&app, &[("olga", Some(ProjectRole::Editor), &[]), ("rita", None, &["qa"]), ("max", None, &["qa", "externals"])]).await;
    let (olga, rita, max) = (&t[0], &t[1], &t[2]);

    // Olga creates the project and manages it from then on.
    let req = CreateRequest { name: "Plant 1".into(), user: String::new(), project: two_pages() };
    let (s, text) = with(&app, "POST", "/api/v1/projects", olga, &req).await;
    assert_eq!(s, StatusCode::CREATED, "{text}");
    let opened: Opened = serde_json::from_str(&text).unwrap();
    assert!(opened.rights.contains(&ProjectRight::ManageAccess) && opened.rights.contains(&ProjectRight::Delete));

    // Users without role or grant see nothing.
    let (_, text) = with(&app, "GET", "/api/v1/projects", rita, &()).await;
    assert!(serde_json::from_str::<Vec<ProjectSummary>>(&text).unwrap().is_empty());

    // Olga lets the QA group review, but not the externals among them.
    let (s, text) = with(&app, "GET", "/api/v1/projects/Plant%201/access", olga, &()).await;
    assert!(s.is_success(), "{text}");
    let access: ProjectAccess = serde_json::from_str(&text).unwrap();
    assert!(access.roles.contains(&"reviewer".to_string()) && !access.roles.contains(&"admin".to_string()));
    assert_eq!(access.grants, [Grant::new(Subject::User("olga".into()), "manager", "Plant 1")]);
    let mut grants = access.grants.clone();
    grants.push(Grant::new(Subject::Group("qa".into()), "reviewer", "ignored"));
    grants.push(Grant { deny: true, ..Grant::new(Subject::Group("externals".into()), "viewer", "") });
    let (s, text) = with(&app, "PUT", "/api/v1/projects/Plant%201/access", olga, &grants).await;
    assert!(s.is_success(), "{text}");
    let stored = serde_json::from_str::<ProjectAccess>(&text).unwrap().grants;
    assert_eq!(stored.len(), 3);
    assert!(stored.iter().all(|g| g.scope == "Plant 1"));
    let (s, _) = with(&app, "PUT", "/api/v1/projects/Plant%201/access", olga, &vec![Grant::new(Subject::User("rita".into()), "admin", "")]).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "nobody gives rights they do not have");
    let (s, _) = with(&app, "PUT", "/api/v1/projects/Plant%201/access", rita, &grants).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "reviewers do not manage access");

    // Rita reviews: she saves comments, but locks nothing.
    let (_, text) = with(&app, "GET", "/api/v1/projects", rita, &()).await;
    let list: Vec<ProjectSummary> = serde_json::from_str(&text).unwrap();
    assert_eq!(list[0].rights, [ProjectRight::View, ProjectRight::Review]);
    let (_, text) = with(&app, "POST", "/api/v1/projects/Plant%201/open", rita, &OpenRequest::default()).await;
    let rita_session: Opened = serde_json::from_str(&text).unwrap();
    let lock = LockRequest { session: rita_session.session.clone(), targets: vec![Target::Page(opened.snapshot.project.pages[0].id)] };
    let (s, _) = with(&app, "POST", "/api/v1/projects/Plant%201/lock", rita, &lock).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let mut changed = rita_session.snapshot.project.clone();
    changed.info.name = "renamed".into();
    let save = SaveRequest { session: rita_session.session.clone(), project: changed, release: vec![], ..Default::default() };
    let (s, text) = with(&app, "PUT", "/api/v1/projects/Plant%201", rita, &save).await;
    assert!(s.is_success(), "{text}");
    assert_eq!(serde_json::from_str::<Snapshot>(&text).unwrap().project.info.name, opened.snapshot.project.info.name, "only reviews are taken");

    // Max is in QA, but an external: denied.
    let (s, _) = with(&app, "GET", "/api/v1/projects/Plant%201", max, &()).await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    // Open projects are not deleted; deleting removes their grants.
    let (s, _) = with(&app, "DELETE", "/api/v1/projects/Plant%201", rita, &()).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = with(&app, "DELETE", "/api/v1/projects/Plant%201", olga, &()).await;
    assert_eq!(s, StatusCode::CONFLICT);
    for (who, session) in [(olga, &opened.session), (rita, &rita_session.session)] {
        with(&app, "POST", "/api/v1/projects/Plant%201/close", who, session).await;
    }
    let (s, text) = with(&app, "DELETE", "/api/v1/projects/Plant%201", olga, &()).await;
    assert_eq!(s, StatusCode::NO_CONTENT, "{text}");
    let (_, text) = with(&app, "GET", "/api/v1/access", TOKEN, &()).await;
    assert!(serde_json::from_str::<Settings<ProjectRight>>(&text).unwrap().policy.grants.is_empty());
}

#[tokio::test]
async fn access_settings_and_anonymous_requests() {
    let app = app(Some(TOKEN));
    let t = sign_in(&app, &[("ann", Some(ProjectRole::Editor), &[]), ("root", Some(ProjectRole::Admin), &[])]).await;
    create_with(&app, TOKEN).await;
    let (s, _) = with(&app, "GET", "/api/v1/access", &t[0], &()).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let policy = Policy::<ProjectRight> {
        anonymous: "viewer".into(),
        roles: vec![openecraft_parts::access::Role { name: "Checker".into(), description: String::new(), rights: [ProjectRight::View, ProjectRight::Review].into() }],
        grants: vec![Grant::new(Subject::User("ann".into()), "checker", "Office*")],
    };
    let (s, text) = with(&app, "PUT", "/api/v1/access", &t[1], &policy).await;
    assert!(s.is_success(), "{text}");
    assert_eq!(serde_json::from_str::<Settings<ProjectRight>>(&text).unwrap().policy, policy);
    let invalid = Policy::<ProjectRight> { grants: vec![Grant::new(Subject::User("x".into()), "nobody", "")], ..Default::default() };
    let (s, _) = with(&app, "PUT", "/api/v1/access", &t[1], &invalid).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // Everyone may look now, without signing in; wrong tokens are still refused.
    let (s, text) = call(&app, "GET", "/api/v1/projects", None, String::new()).await;
    assert!(s.is_success(), "{text}");
    assert_eq!(serde_json::from_str::<Vec<ProjectSummary>>(&text).unwrap()[0].rights, [ProjectRight::View]);
    let (s, _) = call(&app, "GET", "/api/v1/projects", Some("wrong"), String::new()).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let lock = LockRequest { session: Session { user: "x".into(), session: "1".into() }, targets: vec![Target::Project] };
    let (s, _) = call(&app, "POST", "/api/v1/projects/Plant%201/lock", None, serde_json::to_string(&lock).unwrap()).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
}

async fn create_with(app: &Router, token: &str) {
    let req = CreateRequest { name: "Plant 1".into(), user: "admin".into(), project: two_pages() };
    let (s, text) = with(app, "POST", "/api/v1/projects", token, &req).await;
    assert_eq!(s, StatusCode::CREATED, "{text}");
}

#[tokio::test]
async fn directory_sign_in() {
    let mut server = Server { store: Store::in_memory(), sessions: Sessions::default(), users: Users::default(), access: AccessFile::in_memory(Default::default()), throttle: Throttle::default(), views: Views::default() };
    let corp = openecraft_auth::Directory {
        id: "corp".into(),
        url: "ldap://127.0.0.1:1".into(),
        bind_dn: "CN=svc".into(),
        base_dn: "DC=corp".into(),
        timeout_secs: 1,
        ..Default::default()
    };
    server.access.config.directories.push(corp);
    server.users.set_admin("root", "root-password").unwrap();
    let app = router(AppState { server: Arc::new(Mutex::new(server)), projects: Default::default(), token: None, web: false, legal: Arc::default(), cloudflare: None, trusted_proxies: Default::default() });
    // A directory alone makes the server private.
    let (s, _) = call(&app, "GET", "/api/v1/projects", None, String::new()).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    // Local accounts come first; unknown names go to the directory.
    let login = |user: &str, password: &str| serde_json::to_string(&LoginRequest { user: user.into(), password: password.into(), ..Default::default() }).unwrap();
    let (s, _) = call(&app, "POST", "/api/v1/login", None, login("root", "wrong")).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let (s, text) = call(&app, "POST", "/api/v1/login", None, login("root", "root-password")).await;
    assert!(s.is_success(), "{text}");
    assert!(serde_json::from_str::<LoginResponse>(&text).unwrap().access.allows(SERVER, ProjectRight::Administer));
    let (s, text) = call(&app, "POST", "/api/v1/login", None, login("anna", "pw")).await;
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE, "{text}");
    let (_, text) = call(&app, "POST", "/api/v1/login", None, login("anna", "")).await;
    assert!(text.contains("wrong user name or password"), "{text}");
}

#[tokio::test]
async fn lock_errors_name_the_page_and_hide_other_sessions() {
    let app = app(None);
    let anna = create(&app, "anna").await;
    let ben = open(&app, "ben").await;
    let page = &anna.snapshot.project.pages[1];
    let path = "/api/v1/projects/Plant%201";
    let lock = |s: &Session| LockRequest { session: s.clone(), targets: vec![Target::Page(page.id)] };
    let _: Status = ok(&app, "POST", &format!("{path}/lock"), &lock(&anna.session)).await;
    let (status, text) = error(&app, "POST", &format!("{path}/lock"), &lock(&ben.session)).await;
    assert_eq!((status, text), (StatusCode::CONFLICT, format!("page {} is locked by anna", page.name)));
    let answer: ApiError = serde_json::from_str(&call(&app, "POST", &format!("{path}/lock"), None, serde_json::to_string(&lock(&ben.session)).unwrap()).await.1).unwrap();
    assert_eq!(answer.code.as_deref(), Some(openecraft_parts::api::error_codes::LOCKED));
    // The session of a lock is the key to it: only its owner sees it.
    let seen: Status = ok(&app, "POST", &format!("{path}/status"), &ben.session).await;
    assert_eq!(seen.locks.len(), 1);
    assert_ne!(seen.locks[0].session, anna.session.session);
    let own: Status = ok(&app, "POST", &format!("{path}/status"), &anna.session).await;
    assert_eq!(own.locks[0].session, anna.session.session);
    let snapshot: Snapshot = ok(&app, "GET", path, &()).await;
    assert_ne!(snapshot.locks[0].session, anna.session.session);
}

#[tokio::test]
async fn a_refused_lock_names_every_holder_with_the_profile_of_the_account() {
    let app = app(Some(TOKEN));
    let tokens = sign_in(&app, &[("anna", Some(ProjectRole::Editor), &[]), ("ben", Some(ProjectRole::Editor), &[]), ("carl", Some(ProjectRole::Editor), &[])]).await;
    let profile = |full_name: &str, phone: &str| Some(Profile { full_name: full_name.into(), phone: phone.into(), ..Default::default() });
    for (name, profile) in [("anna", profile("Anna Berg", " +49 30 1234 ")), ("ben", profile("Ben Roth", ""))] {
        let (s, text) = with(&app, "PUT", &format!("/api/v1/users/{name}"), TOKEN, &UserUpdate { role: Some(ProjectRole::Editor), profile, ..Default::default() }).await;
        assert!(s.is_success(), "{text}");
    }
    // An update without a profile (an older program) keeps it; one over two lines is refused.
    let (_, text) = with(&app, "PUT", "/api/v1/users/anna", TOKEN, &UserUpdate { role: Some(ProjectRole::Editor), ..Default::default() }).await;
    assert_eq!(serde_json::from_str::<ProjectUser>(&text).unwrap().profile.phone, "+49 30 1234");
    let bad = UserUpdate { role: Some(ProjectRole::Editor), profile: profile("Anna\nBerg", ""), ..Default::default() };
    assert_eq!(with(&app, "PUT", "/api/v1/users/anna", TOKEN, &bad).await.0, StatusCode::BAD_REQUEST);

    let (_, text) = with(&app, "POST", "/api/v1/projects", &tokens[0], &CreateRequest { name: "Plant 1".into(), user: String::new(), project: two_pages() }).await;
    let anna: Opened = serde_json::from_str(&text).unwrap();
    let path = "/api/v1/projects/Plant%201";
    let mut opened = Vec::new();
    for token in &tokens[1..] {
        opened.push(serde_json::from_str::<Opened>(&with(&app, "POST", &format!("{path}/open"), token, &OpenRequest::default()).await.1).unwrap());
    }
    let page = &anna.snapshot.project.pages[1];
    for (session, token, target) in [(&anna.session, &tokens[0], Target::Project), (&opened[0].session, &tokens[1], Target::Page(page.id))] {
        let (s, text) = with(&app, "POST", &format!("{path}/lock"), token, &LockRequest { session: session.clone(), targets: vec![target] }).await;
        assert!(s.is_success(), "{text}");
    }
    let both = LockRequest { session: opened[1].session.clone(), targets: vec![Target::Page(page.id), Target::Project] };
    let (s, text) = with(&app, "POST", &format!("{path}/lock"), &tokens[2], &both).await;
    let answer: ApiError = serde_json::from_str(&text).unwrap();
    assert_eq!((s, answer.code.as_deref()), (StatusCode::CONFLICT, Some(error_codes::LOCKED)));
    assert_eq!(answer.error, format!("the project data is locked by anna (Anna Berg, +49 30 1234); page {} is locked by ben (Ben Roth)", page.name));

    // Everyone who has the project open is told of everyone else.
    let (_, text) = with(&app, "POST", &format!("{path}/status"), &tokens[2], &opened[1].session).await;
    let people = serde_json::from_str::<Status>(&text).unwrap().people;
    assert_eq!(people.iter().map(|p| (p.user.as_str(), p.profile.full_name.as_str())).collect::<Vec<_>>(), [("anna", "Anna Berg"), ("ben", "Ben Roth"), ("carl", "")]);
    assert_eq!(opened[1].people, people);

    // A save is told with its user: that is what a client names when it refuses an undo (`OthersSaves::who`).
    let mut project = opened[0].snapshot.project.clone();
    project.pages[1].description = "Changed by Ben".into();
    let save = SaveRequest { session: opened[0].session.clone(), project, base_revision: opened[0].snapshot.revision, ..Default::default() };
    let (s, text) = with(&app, "PUT", path, &tokens[1], &save).await;
    assert!(s.is_success(), "{text}");
    let (_, text) = with(&app, "POST", &format!("{path}/snapshot"), &tokens[2], &opened[1].session).await;
    let last = serde_json::from_str::<Snapshot>(&text).unwrap().saves.pop().unwrap();
    assert_eq!((last.user.as_str(), last.targets), ("ben", vec![Target::Page(page.id)]));
}

#[tokio::test]
async fn anonymous_callers_see_who_works_on_a_project_but_no_profile() {
    let app = app(Some(TOKEN));
    let anonymous = Policy::<ProjectRight> { anonymous: "viewer".into(), ..Default::default() };
    assert!(with(&app, "PUT", "/api/v1/access", TOKEN, &anonymous).await.0.is_success());
    let token = sign_in(&app, &[("anna", Some(ProjectRole::Editor), &[])]).await.remove(0);
    let profile = Some(Profile { email: "anna@example.com".into(), ..Default::default() });
    assert!(with(&app, "PUT", "/api/v1/users/anna", TOKEN, &UserUpdate { role: Some(ProjectRole::Editor), profile, ..Default::default() }).await.0.is_success());
    let (s, text) = with(&app, "POST", "/api/v1/projects", &token, &CreateRequest { name: "Plant 1".into(), user: String::new(), project: two_pages() }).await;
    assert_eq!(s, StatusCode::CREATED, "{text}");
    let (s, text) = call(&app, "POST", "/api/v1/projects/Plant%201/open", None, serde_json::to_string(&OpenRequest { user: "guest".into() }).unwrap()).await;
    assert!(s.is_success(), "{text}");
    assert!(!text.contains("anna@example.com"), "{text}");
    let people = serde_json::from_str::<Opened>(&text).unwrap().people;
    assert_eq!(people.iter().map(|p| p.user.as_str()).collect::<Vec<_>>(), ["anna", "guest"]);
}

#[tokio::test]
async fn user_names_passwords_and_the_last_administrator() {
    let app = app(None);
    let admin = UserUpdate { password: Some("root-password".into()), role: Some(ProjectRole::Admin), projects: vec![], groups: None, profile: None };
    let _: ProjectUser = ok(&app, "PUT", "/api/v1/users/root", &admin).await;
    let login = LoginRequest { user: "root".into(), password: "root-password".into(), ..Default::default() };
    let (_, text) = call(&app, "POST", "/api/v1/login", None, serde_json::to_string(&login).unwrap()).await;
    let root = serde_json::from_str::<LoginResponse>(&text).unwrap().token;
    let user = |password: &str| UserUpdate { password: Some(password.into()), role: Some(ProjectRole::Editor), projects: vec![], groups: None, profile: None };
    assert_eq!(with(&app, "PUT", "/api/v1/users/a%20b", &root, &user("long-password")).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(with(&app, "PUT", "/api/v1/users/weak", &root, &user("1")).await.0, StatusCode::BAD_REQUEST);
    // Without server token someone must stay able to manage the users.
    assert_eq!(with(&app, "DELETE", "/api/v1/users/root", &root, &()).await.0, StatusCode::CONFLICT);
    assert_eq!(with(&app, "PUT", "/api/v1/users/root", &root, &user("")).await.0, StatusCode::CONFLICT);
    // Signing out without a session is no error.
    assert_eq!(call(&app, "POST", "/api/v1/logout", None, String::new()).await.0, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn failed_sign_ins_are_throttled() {
    let app = app(None);
    let admin = UserUpdate { password: Some("root-password".into()), role: Some(ProjectRole::Admin), projects: vec![], groups: None, profile: None };
    let _: ProjectUser = ok(&app, "PUT", "/api/v1/users/root", &admin).await;
    let login = |password: &str| serde_json::to_string(&LoginRequest { user: "root".into(), password: password.into(), ..Default::default() }).unwrap();
    for _ in 0..openecraft_auth::throttle::FREE_ATTEMPTS {
        assert_eq!(call(&app, "POST", "/api/v1/login", None, login("guess")).await.0, StatusCode::UNAUTHORIZED);
    }
    assert_eq!(call(&app, "POST", "/api/v1/login", None, login("root-password")).await.0, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn a_spoofed_client_address_does_not_avoid_the_throttle() {
    let app = router(AppState { trusted_proxies: openecraft_auth::TrustedProxies { addresses: vec![std::net::IpAddr::from([127, 0, 0, 1])], ..Default::default() }, ..state(None, false) });
    let admin = UserUpdate { password: Some("root-password".into()), role: Some(ProjectRole::Admin), projects: vec![], groups: None, profile: None };
    let _: ProjectUser = ok(&app, "PUT", "/api/v1/users/root", &admin).await;
    let app = &app;
    let login = |spoofed: String, client: &'static str| async move {
        let req = Request::builder()
            .method("POST")
            .uri("/api/v1/login")
            .header(header::CONTENT_TYPE, "application/json")
            .header("CF-Connecting-IP", spoofed)
            .header("X-Forwarded-For", client)
            .extension(axum::extract::ConnectInfo(std::net::SocketAddr::from(([127, 0, 0, 1], 50000))))
            .body(Body::from(r#"{"user": "root", "password": "guess"}"#))
            .unwrap();
        app.clone().oneshot(req).await.unwrap().status()
    };
    for i in 0..openecraft_auth::throttle::FREE_ATTEMPTS {
        assert_eq!(login(format!("198.51.100.{i}"), "203.0.113.1").await, StatusCode::UNAUTHORIZED);
    }
    assert_eq!(login("198.51.100.99".into(), "203.0.113.1").await, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(login("198.51.100.99".into(), "203.0.113.2").await, StatusCode::UNAUTHORIZED, "another client is not slowed down");
}

#[tokio::test]
async fn saves_with_a_base_revision_lock_free_changes_and_report_the_rest() {
    let app = app(None);
    let anna = create(&app, "anna").await;
    let ben = open(&app, "ben").await;
    let (p1, p2) = (anna.snapshot.project.pages[0].id, anna.snapshot.project.pages[1].id);
    let path = "/api/v1/projects/Plant%201";
    // Ben holds page 2; anna changes both pages without any lock.
    let _: Status = ok(&app, "POST", &format!("{path}/lock"), &LockRequest { session: ben.session.clone(), targets: vec![Target::Page(p2)] }).await;
    let mut a = anna.snapshot.project.clone();
    a.pages[0].description = "anna 1".into();
    a.pages[1].description = "anna 2".into();
    let base = anna.snapshot.revision;
    let req = SaveRequest { session: anna.session.clone(), project: a.clone(), base_revision: base, ..Default::default() };
    let saved: Snapshot = ok(&app, "PUT", path, &req).await;
    assert_eq!(saved.project.pages[0].description, "anna 1", "the free page was locked and saved");
    assert_eq!(saved.project.pages[1].description, anna.snapshot.project.pages[1].description);
    assert_eq!(saved.ignored, vec![Target::Page(p2)]);
    assert!(saved.locks.iter().any(|l| l.target == Target::Page(p1) && l.session == anna.session.session));

    // Strict: nothing is saved when a change would be left out.
    a.pages[0].description = "anna 1b".into();
    let strict = SaveRequest { session: anna.session.clone(), project: a, base_revision: saved.revision, strict: true, ..Default::default() };
    let (code, msg) = error(&app, "PUT", path, &strict).await;
    assert_eq!(code, StatusCode::CONFLICT);
    assert!(msg.contains(&format!("page {}", saved.project.pages[1].name)), "{msg}");
    let snap: Snapshot = ok(&app, "GET", path, &()).await;
    assert_eq!(snap.project.pages[0].description, "anna 1");
}

/// An older program drops the binding of the definition points: only the page its user changed
/// counts as changed, and the points are stored bound.
#[tokio::test]
async fn a_save_without_the_lines_of_definition_points_changes_no_other_page() {
    use openecraft_core::geom::p;
    use openecraft_core::model::{ConnDef, Wire};
    let app = app(None);
    let mut project = two_pages();
    for pg in &mut project.pages {
        pg.wires.push(Wire { id: 1000 + pg.id, a: p(20.0, 20.0), b: p(60.0, 20.0), ..Default::default() });
        pg.conn_defs.push(ConnDef { id: 2000 + pg.id, pos: p(30.0, 20.0), ..Default::default() });
    }
    let req = CreateRequest { name: "Plant 1".into(), user: "anna".into(), project };
    let anna: Opened = ok(&app, "POST", "/api/v1/projects", &req).await;
    let mut a = anna.snapshot.project.clone();
    for c in a.pages.iter_mut().flat_map(|pg| &mut pg.conn_defs) {
        assert_ne!(c.line, 0, "bound by the server");
        (c.line, c.t) = (0, 0.0);
    }
    a.pages[0].description = "changed".into();
    let first = a.pages[0].id;
    let req = SaveRequest { session: anna.session.clone(), project: a, base_revision: anna.snapshot.revision, ..Default::default() };
    let saved: Snapshot = ok(&app, "PUT", "/api/v1/projects/Plant%201", &req).await;
    assert_eq!(saved.locks.iter().map(|l| l.target).collect::<Vec<_>>(), [Target::Page(first)]);
    assert!(saved.project.pages.iter().flat_map(|pg| &pg.conn_defs).all(|c| c.line != 0 && c.t == 0.25));
}

#[tokio::test]
async fn changes_made_by_others_since_the_base_are_not_overwritten() {
    let app = app(None);
    let anna = create(&app, "anna").await;
    let ben = open(&app, "ben").await;
    let path = "/api/v1/projects/Plant%201";
    // Ben changes page 1 (locking it on the way) and releases it again.
    let mut b = ben.snapshot.project.clone();
    b.pages[0].description = "ben".into();
    let req = SaveRequest { session: ben.session.clone(), project: b, release: vec![Target::Page(ben.snapshot.project.pages[0].id)], base_revision: 1, ..Default::default() };
    let saved: Snapshot = ok(&app, "PUT", path, &req).await;
    assert_eq!(saved.project.pages[0].description, "ben");
    // Anna still edits revision 1: her change of the same page would overwrite ben's.
    let mut a = anna.snapshot.project.clone();
    a.pages[0].description = "anna".into();
    let req = SaveRequest { session: anna.session.clone(), project: a, base_revision: 1, ..Default::default() };
    let saved: Snapshot = ok(&app, "PUT", path, &req).await;
    assert_eq!(saved.project.pages[0].description, "ben");
    assert_eq!(saved.ignored, vec![Target::Page(anna.snapshot.project.pages[0].id)]);
}

#[tokio::test]
async fn requests_are_checked_and_names_found_in_any_case() {
    let app = app(None);
    // User names with control characters are refused.
    let req = CreateRequest { name: "Plant 1".into(), user: "a\nb".into(), project: two_pages() };
    assert_eq!(error(&app, "POST", "/api/v1/projects", &req).await.0, StatusCode::BAD_REQUEST);
    // A project needs its content.
    let (status, text) = error(&app, "POST", "/api/v1/projects", &serde_json::json!({ "name": "Empty", "user": "anna" })).await;
    assert_eq!((status, text.as_str()), (StatusCode::BAD_REQUEST, "the request needs the project"));
    create(&app, "anna").await;
    // The project is found whatever the case of its name.
    let snapshot: Snapshot = ok(&app, "GET", "/api/v1/projects/plant%201", &()).await;
    assert_eq!(snapshot.project.pages.len(), 2);
    let ben: Opened = ok(&app, "POST", "/api/v1/projects/PLANT%201/open", &OpenRequest { user: "ben".into() }).await;
    let list: Vec<ProjectSummary> = ok(&app, "GET", "/api/v1/projects", &()).await;
    assert_eq!(list[0].users, vec!["anna".to_string(), "ben".to_string()]);
    let _: Status = ok(&app, "POST", "/api/v1/projects/plant%201/close", &ben.session).await;
}

#[tokio::test]
async fn signing_out_or_deleting_a_user_closes_their_projects() {
    let app = app(Some(TOKEN));
    let t = sign_in(&app, &[("olga", Some(ProjectRole::Editor), &[]), ("vic", Some(ProjectRole::Editor), &[])]).await;
    // A new user without role, groups or grants could do nothing.
    let nobody = UserUpdate { password: Some("nobody-password".into()), ..Default::default() };
    let (s, _) = with(&app, "PUT", "/api/v1/users/nobody", TOKEN, &nobody).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    // The server's name and version need no token.
    let (s, text) = call(&app, "GET", "/api/v1/info", None, String::new()).await;
    assert_eq!(s, StatusCode::OK, "{text}");
    // Both servers read the user name as `user` and as `name`.
    let (s, text) = call(&app, "POST", "/api/v1/login", None, r#"{"name": "olga", "password": "olga-password"}"#.into()).await;
    assert_eq!(s, StatusCode::OK, "{text}");

    let req = CreateRequest { name: "Plant 1".into(), user: String::new(), project: two_pages() };
    let (s, text) = with(&app, "POST", "/api/v1/projects", &t[0], &req).await;
    assert_eq!(s, StatusCode::CREATED, "{text}");
    let olga: Opened = serde_json::from_str(&text).unwrap();
    let lock = LockRequest { session: olga.session.clone(), targets: vec![Target::Project] };
    assert_eq!(with(&app, "POST", "/api/v1/projects/Plant%201/lock", &t[0], &lock).await.0, StatusCode::OK);
    // Signing out releases the locks of the projects opened with that sign-in.
    assert_eq!(with(&app, "POST", "/api/v1/logout", &t[0], &()).await.0, StatusCode::NO_CONTENT);
    let snapshot: Snapshot = serde_json::from_str(&with(&app, "GET", "/api/v1/projects/Plant%201", TOKEN, &()).await.1).unwrap();
    assert!(snapshot.locks.is_empty());

    let (_, text) = with(&app, "POST", "/api/v1/projects/Plant%201/open", &t[1], &OpenRequest::default()).await;
    let vic: Opened = serde_json::from_str(&text).unwrap();
    let lock = LockRequest { session: vic.session.clone(), targets: vec![Target::Project] };
    assert_eq!(with(&app, "POST", "/api/v1/projects/Plant%201/lock", &t[1], &lock).await.0, StatusCode::OK);
    // A deleted user keeps nothing locked.
    assert_eq!(with(&app, "DELETE", "/api/v1/users/vic", TOKEN, &()).await.0, StatusCode::NO_CONTENT);
    let list: Vec<ProjectSummary> = serde_json::from_str(&with(&app, "GET", "/api/v1/projects", TOKEN, &()).await.1).unwrap();
    assert!(list[0].users.is_empty());
}

/// A request from the client at `ip`.
async fn from(app: &Router, ip: [u8; 4], method: &str, uri: &str, body: &impl Serialize) -> StatusCode {
    let req = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .extension(axum::extract::ConnectInfo(std::net::SocketAddr::from((ip, 50000))))
        .body(Body::from(serde_json::to_string(body).unwrap()))
        .unwrap();
    app.clone().oneshot(req).await.unwrap().status()
}

#[tokio::test]
async fn open_servers_are_not_taken_over_from_outside() {
    let app = app(None);
    let admin = UserUpdate { password: Some("intruder-password".into()), role: Some(ProjectRole::Admin), projects: vec![], groups: None, profile: None };
    assert_eq!(from(&app, [203, 0, 113, 9], "PUT", "/api/v1/users/intruder", &admin).await, StatusCode::FORBIDDEN);
    assert_eq!(from(&app, [203, 0, 113, 9], "PUT", "/api/v1/access", &Policy::<ProjectRight>::default()).await, StatusCode::FORBIDDEN);
    // The machine of the server sets up the first administrator.
    assert_eq!(from(&app, [127, 0, 0, 1], "PUT", "/api/v1/users/root", &admin).await, StatusCode::OK);
}

#[tokio::test]
async fn clients_of_a_proxy_do_not_pass_as_the_machine_of_the_server() {
    let app = router(AppState { trusted_proxies: openecraft_auth::TrustedProxies { addresses: vec![std::net::IpAddr::from([127, 0, 0, 1])], ..Default::default() }, ..state(None, false) });
    let admin = UserUpdate { password: Some("intruder-password".into()), role: Some(ProjectRole::Admin), projects: vec![], groups: None, profile: None };
    let req = Request::builder()
        .method("PUT")
        .uri("/api/v1/users/intruder")
        .header(header::CONTENT_TYPE, "application/json")
        .header("CF-Connecting-IP", "127.0.0.1")
        .header("X-Forwarded-For", "203.0.113.9")
        .extension(axum::extract::ConnectInfo(std::net::SocketAddr::from(([127, 0, 0, 1], 50000))))
        .body(Body::from(serde_json::to_string(&admin).unwrap()))
        .unwrap();
    assert_eq!(app.oneshot(req).await.unwrap().status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn approvals_are_given_in_the_own_name() {
    let app = app(Some(TOKEN));
    let t = sign_in(&app, &[("rev", Some(ProjectRole::Reviewer), &[])]).await;
    let req = CreateRequest { name: "Plant 1".into(), user: "admin".into(), project: two_pages() };
    let (s, _) = with(&app, "POST", "/api/v1/projects", TOKEN, &req).await;
    assert_eq!(s, StatusCode::CREATED);
    let (_, text) = with(&app, "POST", "/api/v1/projects/Plant%201/open", &t[0], &OpenRequest { user: "rev".into() }).await;
    let opened: Opened = serde_json::from_str(&text).unwrap();
    let mut project = opened.snapshot.project.clone();
    project.review.approvals.push(openecraft_core::review::Approval { id: 999, rev: 1, revision: "A".into(), user: "Chief Engineer".into(), approved: true, ..Default::default() });
    let save = SaveRequest { session: opened.session.clone(), project, release: vec![], base_revision: opened.snapshot.revision, strict: false };
    let (s, text) = with(&app, "PUT", "/api/v1/projects/Plant%201", &t[0], &save).await;
    assert!(s.is_success(), "{text}");
    let snapshot: Snapshot = serde_json::from_str(&text).unwrap();
    assert_eq!(snapshot.project.review.approvals[0].user, "rev");
}

#[tokio::test]
async fn managers_cannot_lift_denials() {
    let app = app(Some(TOKEN));
    let t = sign_in(&app, &[("olga", Some(ProjectRole::Editor), &[])]).await;
    let req = CreateRequest { name: "Plant 1".into(), user: String::new(), project: two_pages() };
    assert_eq!(with(&app, "POST", "/api/v1/projects", &t[0], &req).await.0, StatusCode::CREATED);
    let owner = Grant::new(Subject::User("olga".into()), "manager", "Plant 1");
    let denial = Grant { deny: true, ..Grant::new(Subject::Group("externals".into()), "viewer", "Plant 1") };
    let (s, _) = with(&app, "PUT", "/api/v1/projects/Plant%201/access", TOKEN, &vec![owner.clone(), denial.clone()]).await;
    assert!(s.is_success());
    let (s, text) = with(&app, "PUT", "/api/v1/projects/Plant%201/access", &t[0], &vec![owner.clone()]).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{text}");
    // Denying more stays possible.
    let more = Grant { deny: true, ..Grant::new(Subject::Group("guests".into()), "viewer", "Plant 1") };
    let (s, text) = with(&app, "PUT", "/api/v1/projects/Plant%201/access", &t[0], &vec![owner, denial, more]).await;
    assert!(s.is_success(), "{text}");
}

#[tokio::test]
async fn bodies_of_unknown_callers_are_not_read() {
    let app = app(Some(TOKEN));
    // Refused for the missing token before the body is parsed (else 422 or 400).
    assert_eq!(call(&app, "POST", "/api/v1/projects", None, "{not json".into()).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(call(&app, "PUT", "/api/v1/projects/x", Some("wrong"), "{not json".into()).await.0, StatusCode::UNAUTHORIZED);
    let big = format!(r#"{{"user": "x", "password": "{}"}}"#, "x".repeat(SMALL_BODY));
    assert_eq!(call(&app, "POST", "/api/v1/login", None, big).await.0, StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn anonymous_callers_cannot_take_names_of_accounts() {
    let app = app(Some(TOKEN));
    sign_in(&app, &[("olga", Some(ProjectRole::Editor), &[])]).await;
    let policy = Policy::<ProjectRight> { anonymous: "viewer".into(), ..Default::default() };
    assert!(with(&app, "PUT", "/api/v1/access", TOKEN, &policy).await.0.is_success());
    let req = CreateRequest { name: "Plant 1".into(), user: "admin".into(), project: two_pages() };
    assert_eq!(with(&app, "POST", "/api/v1/projects", TOKEN, &req).await.0, StatusCode::CREATED);
    assert_eq!(error(&app, "POST", "/api/v1/projects/Plant%201/open", &OpenRequest { user: "Olga".into() }).await.0, StatusCode::FORBIDDEN);
    let opened: Opened = ok(&app, "POST", "/api/v1/projects/Plant%201/open", &OpenRequest { user: "visitor".into() }).await;
    // The key to a session cannot be guessed.
    assert!(opened.session.session.len() > 64, "{}", opened.session.session);
}

#[tokio::test]
async fn the_last_administrator_stays_also_by_grant_and_access_settings() {
    let app = app(None);
    let login = |name: &str| serde_json::to_string(&LoginRequest { user: name.into(), password: format!("{name}-password"), ..Default::default() }).unwrap();
    let account = |role, password: &str| UserUpdate { password: Some(password.into()), role: Some(role), projects: vec![], groups: None, profile: None };
    let _: ProjectUser = ok(&app, "PUT", "/api/v1/users/root", &account(ProjectRole::Admin, "root-password")).await;
    let root = serde_json::from_str::<LoginResponse>(&call(&app, "POST", "/api/v1/login", None, login("root")).await.1).unwrap().token;
    // Access settings that take the administration from everybody are refused.
    let deny = Policy::<ProjectRight> { grants: vec![Grant { deny: true, ..Grant::new(Subject::User("root".into()), "admin", "") }], ..Default::default() };
    assert_eq!(with(&app, "PUT", "/api/v1/access", &root, &deny).await.0, StatusCode::CONFLICT);
    // Anna administers by a grant; root steps down.
    assert!(with(&app, "PUT", "/api/v1/users/anna", &root, &account(ProjectRole::Editor, "anna-password")).await.0.is_success());
    let anna = serde_json::from_str::<LoginResponse>(&call(&app, "POST", "/api/v1/login", None, login("anna")).await.1).unwrap().token;
    let grant = Policy::<ProjectRight> { grants: vec![Grant::new(Subject::User("anna".into()), "admin", "")], ..Default::default() };
    assert!(with(&app, "PUT", "/api/v1/access", &root, &grant).await.0.is_success());
    let editor = UserUpdate { password: None, ..account(ProjectRole::Editor, "") };
    assert!(with(&app, "PUT", "/api/v1/users/root", &root, &editor).await.0.is_success());
    // The last administrator by grant can neither go nor lose the grant.
    assert_eq!(with(&app, "DELETE", "/api/v1/users/anna", &anna, &()).await.0, StatusCode::CONFLICT);
    assert_eq!(with(&app, "PUT", "/api/v1/access", &anna, &Policy::<ProjectRight>::default()).await.0, StatusCode::CONFLICT);
    assert!(with(&app, "GET", "/api/v1/users", &anna, &()).await.0.is_success());
}

#[tokio::test]
async fn current_account_has_fresh_identity_and_rights_without_credentials() {
    let app = app(Some(TOKEN));
    let tokens = sign_in(&app, &[("Anna", Some(ProjectRole::Editor), &["qa"])]).await;
    let token = &tokens[0];
    let (code, body) = with(&app, "GET", "/api/v1/session", token, &()).await;
    assert_eq!(code, StatusCode::OK, "{body}");
    let current: CurrentAccount = serde_json::from_str(&body).unwrap();
    assert_eq!(current.user.name, "Anna");
    assert_eq!(current.user.role, Some(ProjectRole::Editor));
    assert_eq!(current.user.groups, ["qa"]);
    assert!(current.access.allows("Plant 1", ProjectRight::EditPages));
    let json: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert!(json.get("token").is_none());
    assert!(!body.contains(token));
    assert!(!body.contains("password"));

    let update = UserUpdate { role: Some(ProjectRole::Viewer), projects: vec!["Plant 1".into()], ..Default::default() };
    assert_eq!(with(&app, "PUT", "/api/v1/users/anna", TOKEN, &update).await.0, StatusCode::OK);
    let (code, body) = with(&app, "GET", "/api/v1/session", token, &()).await;
    assert_eq!(code, StatusCode::OK, "{body}");
    let current: CurrentAccount = serde_json::from_str(&body).unwrap();
    assert_eq!(current.user.name, "Anna");
    assert_eq!(current.user.role, Some(ProjectRole::Viewer));
    assert_eq!(current.user.projects, ["Plant 1"]);
    assert!(current.access.allows("Plant 1", ProjectRight::View));
    assert!(!current.access.allows("Plant 1", ProjectRight::EditPages));
    assert!(!current.access.allows("Other", ProjectRight::View));

    assert_eq!(with(&app, "POST", "/api/v1/logout", token, &()).await.0, StatusCode::NO_CONTENT);
    assert_eq!(with(&app, "GET", "/api/v1/session", token, &()).await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn current_account_refuses_root_open_anonymous_and_invalid_tokens() {
    let open = app(None);
    assert_eq!(call(&open, "GET", "/api/v1/projects", None, String::new()).await.0, StatusCode::OK);
    assert_eq!(call(&open, "GET", "/api/v1/session", None, String::new()).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(with(&open, "GET", "/api/v1/session", "wrong", &()).await.0, StatusCode::UNAUTHORIZED);

    let app = app(Some(TOKEN));
    for token in [None, Some(TOKEN), Some("wrong")] {
        assert_eq!(call(&app, "GET", "/api/v1/session", token, String::new()).await.0, StatusCode::UNAUTHORIZED);
    }
    let policy = Policy::<ProjectRight> { anonymous: "viewer".into(), ..Default::default() };
    assert_eq!(with(&app, "PUT", "/api/v1/access", TOKEN, &policy).await.0, StatusCode::OK);
    assert_eq!(call(&app, "GET", "/api/v1/projects", None, String::new()).await.0, StatusCode::OK);
    for token in [None, Some(TOKEN), Some("wrong")] {
        assert_eq!(call(&app, "GET", "/api/v1/session", token, String::new()).await.0, StatusCode::UNAUTHORIZED);
    }
}

#[tokio::test]
async fn current_account_does_not_renew_tokens_and_rejects_expired_sessions() {
    let now = openecraft_auth::unix_now();
    let mut sessions = Vec::new();
    let token = openecraft_auth::start_session(&mut sessions, now - 60);
    let valid = Account {
        user: ProjectUser { name: "DirectoryUser".into(), provider: "corp".into(), groups: vec!["corp:qa".into()], ..Default::default() },
        password: String::new(), sessions,
    };
    let mut sessions = Vec::new();
    let expired_token = openecraft_auth::start_session(&mut sessions, now - openecraft_auth::SESSION_LIFETIME_SECS);
    let expired = Account { user: ProjectUser { name: "expired".into(), ..Default::default() }, password: String::new(), sessions };
    let accounts = vec![valid, expired];
    let mut users = Users::default();
    users.accounts = accounts.clone();
    let server = Server { store: Store::in_memory(), sessions: Sessions::default(), users, access: AccessFile::in_memory(Default::default()), throttle: Throttle::default(), views: Views::default() };
    let state = AppState { server: Arc::new(Mutex::new(server)), projects: Default::default(), token: Some(TOKEN.into()), web: false, legal: Arc::default(), cloudflare: None, trusted_proxies: Default::default() };
    let app = router(state.clone());
    for _ in 0..2 {
        let request = Request::builder().uri("/api/v1/session").header(header::AUTHORIZATION, format!("Bearer {token}")).body(Body::empty()).unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers().get(header::CACHE_CONTROL).unwrap(), "no-store");
        let body = response.into_body().collect().await.unwrap().to_bytes();
        let current: CurrentAccount = serde_json::from_slice(&body).unwrap();
        assert_eq!(current.user, accounts[0].user);
    }
    assert_eq!(with(&app, "GET", "/api/v1/session", &expired_token, &()).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(lock_server(&state).users.accounts, accounts);
}

async fn get(app: &Router, uri: &str, token: Option<&str>) -> (StatusCode, HeaderMap, String) {
    let mut req = Request::builder().uri(uri);
    if let Some(t) = token {
        req = req.header(header::AUTHORIZATION, format!("Bearer {t}"));
    }
    let resp = app.clone().oneshot(req.body(Body::empty()).unwrap()).await.unwrap();
    let (status, headers) = (resp.status(), resp.headers().clone());
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    (status, headers, String::from_utf8_lossy(&bytes).to_string())
}

#[tokio::test]
async fn the_web_page_is_served_only_with_the_option() {
    let off = app(Some(TOKEN));
    let (status, _, text) = get(&off, "/", None).await;
    assert!(status.is_success() && text.contains("--web"), "{text}");
    for uri in ["/project.js", "/common.js", "/api/v1/texts", "/api/v1/legal", "/api/v1/projects/Plant/view"] {
        assert_eq!(get(&off, uri, Some(TOKEN)).await.0, StatusCode::NOT_FOUND, "{uri}");
    }
    let on = app_with(Some(TOKEN), true);
    let (status, headers, page) = get(&on, "/", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_SECURITY_POLICY], openecraft_web::PAGE_CSP);
    assert!(page.contains("<script src=\"project.js?v="));
    for (uri, kind) in [("/project.js", "text/javascript"), ("/admin.js", "text/javascript"), ("/common.js", "text/javascript"), ("/access.js", "text/javascript"), ("/web.css", "text/css"), ("/logo.svg", "image/svg+xml")] {
        let (status, headers, _) = get(&on, uri, None).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
        assert!(headers[header::CONTENT_TYPE].to_str().unwrap().starts_with(kind), "{uri}");
    }
    let (_, _, texts) = get(&on, "/api/v1/texts?lang=de", None).await;
    let texts: openecraft_web::WebTexts = serde_json::from_str(&texts).unwrap();
    assert_eq!(texts.lang, "de");
    // The legal notice of the operator is shown without sign-in.
    let (status, _, notice) = get(&on, "/api/v1/legal", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(serde_json::from_str::<openecraft_parts::legal::LegalNotice>(&notice).unwrap(), legal());
    assert!(page.contains("<div id=\"legal\"></div>"));
    let info: ServerInfo = serde_json::from_str(&get(&on, "/api/v1/info", None).await.2).unwrap();
    assert!(info.web);
    assert!(!serde_json::from_str::<ServerInfo>(&get(&off, "/api/v1/info", None).await.2).unwrap().web);
}

#[tokio::test]
async fn info_tells_who_calls_and_what_they_may_do() {
    let app = app_with(Some(TOKEN), true);
    let tokens = sign_in(&app, &[("vic", Some(ProjectRole::Viewer), &[])]).await;
    let info: ServerInfo = serde_json::from_str(&get(&app, "/api/v1/info", Some(TOKEN)).await.2).unwrap();
    let admin = info.user.expect("the token signs in as administrator");
    assert_eq!(admin.role, Some(ProjectRole::Admin));
    assert!(info.access.allows(SERVER, ProjectRight::Administer));
    let info: ServerInfo = serde_json::from_str(&get(&app, "/api/v1/info", Some(&tokens[0])).await.2).unwrap();
    assert_eq!(info.user.map(|u| u.name).as_deref(), Some("vic"));
    assert!(info.access.allows("Any", ProjectRight::View) && !info.access.allows("Any", ProjectRight::EditPages));
    let info: ServerInfo = serde_json::from_str(&get(&app, "/api/v1/info", Some("wrong")).await.2).unwrap();
    assert!(info.user.is_none() && info.access.is_empty());
}

#[tokio::test]
async fn only_administrators_are_told_the_projects_that_could_not_be_opened() {
    let dir = std::env::temp_dir().join(format!("openecraft-skipped-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Broken.oec"), "{").unwrap();
    let state = state(Some(TOKEN), true);
    state.server.lock().unwrap().store = Store::open(&dir).unwrap();
    let app = router(state);
    let tokens = sign_in(&app, &[("vic", Some(ProjectRole::Viewer), &[])]).await;
    let skipped = |text: String| serde_json::from_str::<ServerInfo>(&text).unwrap().skipped.into_keys().collect::<Vec<_>>();
    assert_eq!(skipped(get(&app, "/api/v1/info", Some(TOKEN)).await.2), ["Broken"]);
    for token in [Some(tokens[0].as_str()), None] {
        assert!(skipped(get(&app, "/api/v1/info", token).await.2).is_empty());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn the_view_shows_projects_read_only_to_who_may_see_them() {
    let app = app_with(Some(TOKEN), true);
    let tokens = sign_in(&app, &[("vic", Some(ProjectRole::Viewer), &[]), ("nobody", None, &["Somewhere"])]).await;
    let demo = openecraft_core::sample::demo_project();
    let req = CreateRequest { name: "Demo".into(), user: "admin".into(), project: demo.clone() };
    let (s, text) = with(&app, "POST", "/api/v1/projects", TOKEN, &req).await;
    assert!(s.is_success(), "{text}");
    let opened: Opened = serde_json::from_str(&text).unwrap();
    let page = opened.snapshot.project.pages[1].id;
    let lock = LockRequest { session: opened.session.clone(), targets: vec![Target::Page(page)] };
    assert!(with(&app, "POST", "/api/v1/projects/Demo/lock", TOKEN, &lock).await.0.is_success());

    let (status, _, text) = get(&app, "/api/v1/projects/demo/view?lang=de", Some(&tokens[0])).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let view: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(view["name"], "Demo", "found in any case");
    assert_eq!(view["title"], demo.info.name.as_str());
    assert_eq!(view["pages"].as_array().unwrap().len(), demo.pages.len());
    assert_eq!(view["rights"], serde_json::json!(["view"]));
    assert_eq!(view["users"], serde_json::json!(["admin"]));
    assert_eq!(view["locks"][0]["target"]["page"], page);
    assert!(!text.contains(&opened.session.session), "the key of the session stays hidden");

    let (status, headers, svg) = get(&app, &format!("/api/v1/projects/Demo/pages/{page}/svg"), Some(&tokens[0])).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "image/svg+xml");
    assert!(svg.starts_with("<svg"));
    assert_eq!(get(&app, "/api/v1/projects/Demo/pages/999999/svg", Some(&tokens[0])).await.0, StatusCode::NOT_FOUND);
    // Projects the caller may not see do not exist for them; without sign-in nothing.
    assert_eq!(get(&app, "/api/v1/projects/Demo/view", Some(&tokens[1])).await.0, StatusCode::NOT_FOUND);
    assert_eq!(get(&app, &format!("/api/v1/projects/Demo/pages/{page}/svg"), Some(&tokens[1])).await.0, StatusCode::NOT_FOUND);
    assert_eq!(get(&app, "/api/v1/projects/Demo/view", None).await.0, StatusCode::UNAUTHORIZED);

    // A save is a new revision: the view follows it.
    let mut changed = opened.snapshot.project.clone();
    changed.pages[1].description = "Changed on the server".into();
    let save = SaveRequest { session: opened.session.clone(), project: changed, ..Default::default() };
    assert!(with(&app, "PUT", "/api/v1/projects/Demo", TOKEN, &save).await.0.is_success());
    let view: serde_json::Value = serde_json::from_str(&get(&app, "/api/v1/projects/Demo/view", Some(&tokens[0])).await.2).unwrap();
    assert_eq!(view["server_revision"], opened.snapshot.revision + 1);
    assert_eq!(view["pages"][1]["description"], "Changed on the server");
}

#[tokio::test]
async fn directories_are_managed_by_administrators() {
    let app = app(Some(TOKEN));
    let tokens = sign_in(&app, &[("vic", Some(ProjectRole::Viewer), &[])]).await;
    let corp = Directory { id: "corp".into(), url: "ldaps://dc1.corp.example".into(), base_dn: "DC=corp".into(), bind_dn: "CN=svc".into(), bind_password: "secret".into(), ..Default::default() };
    assert_eq!(with(&app, "PUT", "/api/v1/directories/corp", &tokens[0], &corp).await.0, StatusCode::FORBIDDEN);
    let (s, text) = with(&app, "PUT", "/api/v1/directories/corp", TOKEN, &corp).await;
    assert!(s.is_success(), "{text}");
    let (_, _, list) = get(&app, "/api/v1/directories", Some(TOKEN)).await;
    let list: Vec<serde_json::Value> = serde_json::from_str(&list).unwrap();
    assert_eq!((list[0]["id"].as_str(), list[0]["password_set"].as_bool()), (Some("corp"), Some(true)));
    assert!(list[0]["bind_password"].as_str().unwrap_or_default().is_empty(), "the password stays on the server");
    // An empty password keeps the stored one.
    let renamed = Directory { title: "Corporate".into(), bind_password: String::new(), ..corp.clone() };
    assert!(with(&app, "PUT", "/api/v1/directories/CORP", TOKEN, &renamed).await.0.is_success());
    let (_, _, settings) = get(&app, "/api/v1/access", Some(TOKEN)).await;
    assert!(settings.contains("Corporate"));
    assert_eq!(get(&app, "/api/v1/directories", Some(&tokens[0])).await.0, StatusCode::FORBIDDEN);
    assert_eq!(with(&app, "DELETE", "/api/v1/directories/corp", TOKEN, &()).await.0, StatusCode::NO_CONTENT);
    assert_eq!(with(&app, "DELETE", "/api/v1/directories/corp", TOKEN, &()).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn administrators_see_the_open_sessions_and_the_ended_ones() {
    let app = app(Some(TOKEN));
    let tokens = sign_in(&app, &[("anna", Some(ProjectRole::Editor), &[]), ("vic", Some(ProjectRole::Viewer), &[])]).await;
    let (_, text) = with(&app, "POST", "/api/v1/projects", &tokens[0], &CreateRequest { name: "Plant 1".into(), user: "anna".into(), project: two_pages() }).await;
    let anna: Opened = serde_json::from_str(&text).unwrap();
    let page = anna.snapshot.project.pages[0].id;
    let lock = LockRequest { session: anna.session.clone(), targets: vec![Target::Page(page), Target::Project] };
    assert!(with(&app, "POST", "/api/v1/projects/Plant%201/lock", &tokens[0], &lock).await.0.is_success());
    let mut changed = anna.snapshot.project.clone();
    changed.pages[0].description = "Changed".into();
    let save = SaveRequest { session: anna.session.clone(), project: changed, ..Default::default() };
    assert!(with(&app, "PUT", "/api/v1/projects/Plant%201", &tokens[0], &save).await.0.is_success());

    assert_eq!(get(&app, "/api/v1/sessions", Some(&tokens[1])).await.0, StatusCode::FORBIDDEN, "administrators only");
    let (status, _, text) = get(&app, "/api/v1/sessions", Some(TOKEN)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(!text.contains(&anna.session.session), "the key of the session stays hidden");
    let list: SessionList = serde_json::from_str(&text).unwrap();
    let open = &list.active[0];
    assert_eq!((open.user.as_str(), open.project.as_str(), open.saves), ("anna", "Plant 1", 1));
    assert_eq!(open.pages, [anna.snapshot.project.pages[0].name.clone()]);
    assert!(open.locks.contains(&Target::Project));
    assert!(list.history.is_empty());

    assert!(with(&app, "POST", "/api/v1/projects/Plant%201/close", &tokens[0], &anna.session).await.0.is_success());
    let list: SessionList = serde_json::from_str(&get(&app, "/api/v1/sessions?limit=5", Some(TOKEN)).await.2).unwrap();
    assert!(list.active.is_empty());
    assert_eq!(list.history.len(), 1);
    let ended = &list.history[0];
    assert_eq!((ended.user.as_str(), ended.end, ended.saves), ("anna", Some(openecraft_core::collab::SessionEnd::Closed), 1));
    assert!(ended.locks.is_empty() && ended.ended.is_some());
    assert_eq!(list.kept, crate::history::KEPT);
}

async fn properties(app: &Router, name: &str) -> ProjectProperties {
    ok(app, "GET", &format!("/api/v1/projects/{name}/properties"), &()).await
}

#[tokio::test]
async fn a_copy_is_a_project_of_its_own_from_the_saved_state() {
    let app = app(None);
    let anna = create(&app, "anna").await;
    // Anna holds a lock and has a review record and a released revision saved.
    let page = anna.snapshot.project.pages[0].id;
    let _: Status = ok(&app, "POST", "/api/v1/projects/Plant%201/lock", &LockRequest { session: anna.session.clone(), targets: vec![Target::Page(page), Target::Project] }).await;
    let mut prj = anna.snapshot.project.clone();
    prj.pages[0].description = "Saved".into();
    prj.info.company = "ACME".into();
    prj.revisions.push(openecraft_core::model::revision::Revision { name: "A".into(), ..Default::default() });
    prj.review.comments.push(openecraft_core::model::review::Comment { id: 7, text: "check".into(), ..Default::default() });
    let saved: Snapshot = ok(&app, "PUT", "/api/v1/projects/Plant%201", &SaveRequest { session: anna.session.clone(), project: prj, ..Default::default() }).await;

    let before = properties(&app, "Plant%201").await;
    assert_eq!((before.revision, before.info.company.as_str(), before.locked_by.as_deref()), (saved.revision, "ACME", Some("anna")));
    let mut info = before.info.clone();
    info.name = "Plant 2".into();
    info.properties.insert("Customer".into(), "Bolt Ltd".into());
    let req = CopyRequest { name: "Plant 2".into(), user: "ben".into(), revision: before.revision, info: Some(info.clone()), records: false };
    let (status, text) = call(&app, "POST", "/api/v1/projects/Plant%201/copy", None, serde_json::to_string(&req).unwrap()).await;
    assert_eq!(status, StatusCode::CREATED, "{text}");
    let copy: Opened = serde_json::from_str(&text).unwrap();
    // The saved pages with the properties of the draft, opened for Ben without locks.
    assert_eq!(copy.snapshot.project.pages[0].description, "Saved");
    assert_eq!(copy.snapshot.project.info, info);
    assert_eq!((copy.snapshot.revision, copy.session.user.as_str()), (1, "ben"));
    assert!(copy.snapshot.locks.is_empty());
    // No review or release records of the source.
    assert!(copy.snapshot.project.review.is_empty() && copy.snapshot.project.revisions.is_empty());

    // The source is unchanged, its sessions and locks too.
    let after = properties(&app, "Plant%201").await;
    assert_eq!(after, before);
    let list: Vec<ProjectSummary> = ok(&app, "GET", "/api/v1/projects", &()).await;
    let (source, new) = (&list[0], &list[1]);
    assert_eq!((source.name.as_str(), source.users.clone()), ("Plant 1", vec!["anna".to_string()]));
    assert_eq!((new.name.as_str(), new.title.as_str(), new.users.clone()), ("Plant 2", "Plant 2", vec!["ben".to_string()]));
    // Creation records: who and from what, apart from the drawing author.
    assert_eq!((source.meta.created_by.as_str(), source.meta.changed_by.as_str(), &source.copied_from), ("anna", "anna", &None));
    assert_eq!((new.meta.created_by.as_str(), new.meta.changed_by.as_str()), ("ben", "ben"));
    assert!(new.meta.created_at > 0);
    assert_eq!(new.copied_from, Some(CopySource { name: "Plant 1".into(), revision: before.revision }));
    assert_eq!(properties(&app, "Plant%202").await.copied_from, new.copied_from);

    // With the records on request.
    let req = CopyRequest { name: "Plant 3".into(), user: "ben".into(), records: true, ..Default::default() };
    let full: Opened = ok(&app, "POST", "/api/v1/projects/Plant%201/copy", &req).await;
    assert_eq!((full.snapshot.project.review.comments.len(), full.snapshot.project.revisions.len()), (1, 1));
    assert_eq!(full.snapshot.project.info.company, "ACME");
}

#[tokio::test]
async fn a_refused_copy_leaves_no_project() {
    let app = app(None);
    let anna = create(&app, "anna").await;
    let copy = |name: &str, revision: u64| CopyRequest { name: name.into(), user: "ben".into(), revision, ..Default::default() };
    let uri = "/api/v1/projects/Plant%201/copy";
    // The name is taken (also in another case), invalid or missing.
    let (status, text) = error(&app, "POST", uri, &copy("plant 1", 0)).await;
    assert_eq!((status, text.as_str()), (StatusCode::CONFLICT, "project 'Plant 1' already exists"));
    assert_eq!(error(&app, "POST", uri, &copy("../x", 0)).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(error(&app, "POST", uri, &copy("", 0)).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(error(&app, "POST", "/api/v1/projects/nope/copy", &copy("x", 0)).await.0, StatusCode::NOT_FOUND);

    // The source changed since the copy was prepared.
    let page = anna.snapshot.project.pages[0].id;
    let _: Status = ok(&app, "POST", "/api/v1/projects/Plant%201/lock", &LockRequest { session: anna.session.clone(), targets: vec![Target::Page(page)] }).await;
    let mut prj = anna.snapshot.project.clone();
    prj.pages[0].description = "Changed".into();
    let _: Snapshot = ok(&app, "PUT", "/api/v1/projects/Plant%201", &SaveRequest { session: anna.session.clone(), project: prj, ..Default::default() }).await;
    let (status, text) = error(&app, "POST", uri, &copy("Plant 2", 1)).await;
    assert_eq!((status, text.as_str()), (StatusCode::PRECONDITION_FAILED, "project 'Plant 1' was changed meanwhile (revision 2)"));

    let list: Vec<ProjectSummary> = ok(&app, "GET", "/api/v1/projects", &()).await;
    assert_eq!(list.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Plant 1"]);
    // Confirmed for the current state, the copy has it.
    let done: Opened = ok(&app, "POST", uri, &copy("Plant 2", 2)).await;
    assert_eq!(done.snapshot.project.pages[0].description, "Changed");
}

#[tokio::test]
async fn properties_change_only_the_info_and_respect_locks_and_newer_changes() {
    let app = app(None);
    let anna = create(&app, "anna").await;
    let uri = "/api/v1/projects/Plant%201/properties";
    let loaded = properties(&app, "Plant%201").await;
    assert_eq!((loaded.name.as_str(), loaded.revision, loaded.locked_by.clone()), ("Plant 1", 1, None));
    assert!(loaded.rights.contains(&ProjectRight::EditProject));

    // Anna saves a page meanwhile: the info is the same, the change still applies and
    // keeps her page.
    let page = anna.snapshot.project.pages[0].id;
    let _: Status = ok(&app, "POST", "/api/v1/projects/Plant%201/lock", &LockRequest { session: anna.session.clone(), targets: vec![Target::Page(page)] }).await;
    let mut prj = anna.snapshot.project.clone();
    prj.pages[0].description = "Anna".into();
    let _: Snapshot = ok(&app, "PUT", "/api/v1/projects/Plant%201", &SaveRequest { session: anna.session.clone(), project: prj.clone(), release: vec![Target::Page(page)], ..Default::default() }).await;
    let mut info = loaded.info.clone();
    info.description = "Line 4".into();
    let saved: ProjectProperties = ok(&app, "PUT", uri, &PropertiesUpdate { user: "ben".into(), revision: loaded.revision, info: info.clone() }).await;
    assert_eq!((saved.revision, saved.info.description.as_str()), (3, "Line 4"));
    // The change of the properties counts as the last change, by who made it.
    assert_eq!((saved.meta.created_by.as_str(), saved.meta.changed_by.as_str()), ("anna", "ben"));
    let stored: Snapshot = ok(&app, "GET", "/api/v1/projects/Plant%201", &()).await;
    assert_eq!((stored.project.pages[0].description.as_str(), stored.project.info.description.as_str()), ("Anna", "Line 4"));
    // The same info again is no new revision.
    let again: ProjectProperties = ok(&app, "PUT", uri, &PropertiesUpdate { user: "ben".into(), revision: saved.revision, info: info.clone() }).await;
    assert_eq!(again.revision, 3);

    // Entries made from the info before that change would overwrite it: refused.
    info.company = "Stale".into();
    let (status, _) = error(&app, "PUT", uri, &PropertiesUpdate { user: "ben".into(), revision: loaded.revision, info: info.clone() }).await;
    assert_eq!(status, StatusCode::PRECONDITION_FAILED);
    assert_eq!(error(&app, "PUT", uri, &PropertiesUpdate { user: "ben".into(), revision: 0, info: info.clone() }).await.0, StatusCode::PRECONDITION_FAILED);

    // While someone has locked the project data, nobody else changes the info.
    let _: Status = ok(&app, "POST", "/api/v1/projects/Plant%201/lock", &LockRequest { session: anna.session.clone(), targets: vec![Target::Project] }).await;
    assert_eq!(properties(&app, "Plant%201").await.locked_by.as_deref(), Some("anna"));
    let (status, text) = error(&app, "PUT", uri, &PropertiesUpdate { user: "ben".into(), revision: 3, info }).await;
    assert_eq!((status, text.as_str()), (StatusCode::CONFLICT, "the project data is locked by anna"));
    assert_eq!(properties(&app, "Plant%201").await.info.company, "");
}

#[tokio::test]
async fn viewers_read_properties_and_copy_only_where_they_may_create() {
    let app = app(Some(TOKEN));
    let t = sign_in(&app, &[("olga", Some(ProjectRole::Editor), &[]), ("vera", Some(ProjectRole::Viewer), &[]), ("rita", None, &["qa"])]).await;
    let (olga, vera, rita) = (&t[0], &t[1], &t[2]);
    let req = CreateRequest { name: "Plant 1".into(), user: String::new(), project: two_pages() };
    assert_eq!(with(&app, "POST", "/api/v1/projects", olga, &req).await.0, StatusCode::CREATED);
    let uri = "/api/v1/projects/Plant%201/properties";

    let (s, text) = with(&app, "GET", uri, vera, &()).await;
    assert!(s.is_success(), "{text}");
    let seen: ProjectProperties = serde_json::from_str(&text).unwrap();
    assert_eq!(seen.rights, vec![ProjectRight::View]);
    assert_eq!(seen.meta.created_by, "olga");
    assert_eq!(with(&app, "PUT", uri, vera, &PropertiesUpdate { user: String::new(), revision: 1, info: seen.info.clone() }).await.0, StatusCode::FORBIDDEN);
    let copy = CopyRequest { name: "Plant 2".into(), ..Default::default() };
    assert_eq!(with(&app, "POST", "/api/v1/projects/Plant%201/copy", vera, &copy).await.0, StatusCode::FORBIDDEN);
    // Projects one may not see do not exist.
    assert_eq!(with(&app, "GET", uri, rita, &()).await.0, StatusCode::NOT_FOUND);
    assert_eq!(with(&app, "POST", "/api/v1/projects/Plant%201/copy", rita, &copy).await.0, StatusCode::NOT_FOUND);

    // Olga's copy is hers: she manages it; the grants on the source are not copied.
    let (s, text) = with(&app, "POST", "/api/v1/projects/Plant%201/copy", olga, &copy).await;
    assert_eq!(s, StatusCode::CREATED, "{text}");
    let opened: Opened = serde_json::from_str(&text).unwrap();
    assert!(opened.rights.contains(&ProjectRight::ManageAccess));
    assert_eq!(opened.session.user, "olga");
    let (_, text) = with(&app, "GET", "/api/v1/projects/Plant%202/access", olga, &()).await;
    let access: ProjectAccess = serde_json::from_str(&text).unwrap();
    assert_eq!(access.grants, vec![Grant::new(Subject::User("olga".into()), "manager", "Plant 2")]);
}

async fn meta_of(app: &Router, token: &str) -> ProjectMeta {
    serde_json::from_str::<Vec<ProjectSummary>>(&with(app, "GET", "/api/v1/projects", token, &()).await.1).unwrap()[0].meta.clone()
}

#[tokio::test]
async fn list_names_who_created_and_last_changed() {
    let app = app(Some(TOKEN));
    let mut tokens = Vec::new();
    for (user, role) in [("anna", ProjectRole::Editor), ("ben", ProjectRole::Editor), ("vera", ProjectRole::Viewer)] {
        let update = UserUpdate { password: Some(format!("{user}-password")), role: Some(role), ..Default::default() };
        assert!(with(&app, "PUT", &format!("/api/v1/users/{user}"), TOKEN, &update).await.0.is_success());
        let (_, body) = with(&app, "POST", "/api/v1/login", TOKEN, &LoginRequest { user: user.into(), password: format!("{user}-password"), ..Default::default() }).await;
        tokens.push(serde_json::from_str::<LoginResponse>(&body).unwrap().token);
    }
    // The signed-in user counts, not the name sent or the creator of the project info.
    let mut project = two_pages();
    project.info.creator = "Drawn by someone".into();
    let (_, body) = with(&app, "POST", "/api/v1/projects", &tokens[0], &CreateRequest { name: "Plant 1".into(), user: "someone".into(), project }).await;
    let anna: Opened = serde_json::from_str(&body).unwrap();
    let created = meta_of(&app, &tokens[0]).await;
    assert_eq!((created.created_by.as_str(), created.changed_by.as_str()), ("anna", "anna"));
    assert!(created.created_at > 0 && created.changed_at == created.created_at);
    let path = "/api/v1/projects/Plant%201";
    assert!(with(&app, "POST", &format!("{path}/close"), &tokens[0], &anna.session).await.0.is_success());

    // Opening, the status, a lock and saving the same content change nothing.
    let (_, body) = with(&app, "POST", &format!("{path}/open"), &tokens[1], &OpenRequest { user: "ben".into() }).await;
    let ben: Opened = serde_json::from_str(&body).unwrap();
    assert!(with(&app, "POST", &format!("{path}/status"), &tokens[1], &ben.session).await.0.is_success());
    assert!(with(&app, "POST", &format!("{path}/lock"), &tokens[1], &LockRequest { session: ben.session.clone(), targets: vec![Target::Project] }).await.0.is_success());
    let same = SaveRequest { session: ben.session.clone(), project: ben.snapshot.project.clone(), ..Default::default() };
    assert!(with(&app, "PUT", path, &tokens[1], &same).await.0.is_success());
    let (_, body) = with(&app, "POST", &format!("{path}/open"), &tokens[2], &OpenRequest { user: "vera".into() }).await;
    assert!(serde_json::from_str::<Opened>(&body).is_ok());
    // A viewer sees the same.
    assert_eq!(meta_of(&app, &tokens[2]).await, created);

    let mut project = ben.snapshot.project.clone();
    project.info.name = "Changed".into();
    let (code, body) = with(&app, "PUT", path, &tokens[1], &SaveRequest { session: ben.session.clone(), project, ..Default::default() }).await;
    assert!(code.is_success(), "{body}");
    let changed = meta_of(&app, &tokens[2]).await;
    assert_eq!((changed.created_by.as_str(), changed.created_at, changed.changed_by.as_str()), ("anna", created.created_at, "ben"));
    assert!(changed.changed_at >= created.changed_at);
}

#[tokio::test]
async fn open_servers_name_the_user_of_the_session() {
    let app = app(None);
    create(&app, "anna").await;
    let ben = open(&app, "ben").await;
    let _: Status = ok(&app, "POST", "/api/v1/projects/Plant%201/lock", &LockRequest { session: ben.session.clone(), targets: vec![Target::Project] }).await;
    let mut project = ben.snapshot.project.clone();
    project.info.name = "Changed".into();
    let _: Snapshot = ok(&app, "PUT", "/api/v1/projects/Plant%201", &SaveRequest { session: ben.session.clone(), project, ..Default::default() }).await;
    let list: Vec<ProjectSummary> = ok(&app, "GET", "/api/v1/projects", &()).await;
    assert_eq!((list[0].meta.created_by.as_str(), list[0].meta.changed_by.as_str()), ("anna", "ben"));
}

#[test]
fn summaries_of_older_servers_have_no_metadata() {
    let old: ProjectSummary = serde_json::from_str(r#"{"name":"p","title":"","pages":1,"revision":2,"users":[],"rights":[]}"#).unwrap();
    assert_eq!(old.meta, ProjectMeta::default());
    let json = serde_json::to_value(ProjectSummary { name: "p".into(), meta: ProjectMeta::created("anna", 5), ..Default::default() }).unwrap();
    assert_eq!((json["created_by"].as_str(), json["changed_at"].as_u64()), (Some("anna"), Some(5)));
    assert!(serde_json::to_value(ProjectSummary::default()).unwrap().get("created_by").is_none());
}

/// Results of the inspection entered on site (the web page on a tablet): reviewers
/// enter them without opening the project, viewers only read them, and an editor
/// saving meanwhile keeps them.
#[tokio::test]
async fn inspection_results_are_entered_without_opening_the_project() {
    let app = app(Some(TOKEN));
    let t = sign_in(&app, &[("kim", Some(ProjectRole::Reviewer), &[]), ("vic", Some(ProjectRole::Viewer), &[])]).await;
    let (kim, vic) = (&t[0], &t[1]);
    let req = CreateRequest { name: "Demo".into(), user: "admin".into(), project: openecraft_core::sample::demo_project() };
    let (s, text) = with(&app, "POST", "/api/v1/projects", TOKEN, &req).await;
    assert!(s.is_success(), "{text}");
    let opened: Opened = serde_json::from_str(&text).unwrap();
    let path = "/api/v1/projects/Demo/inspection";

    let (s, _, text) = get(&app, path, Some(vic)).await;
    assert_eq!(s, StatusCode::OK, "{text}");
    let sheet: InspectionSheet = serde_json::from_str(&text).unwrap();
    let f1 = sheet.report.circuits.iter().find(|c| c.circuit == "-F1").unwrap();
    assert_eq!((f1.characteristic.as_deref(), f1.rated, f1.result.rev), (Some("C"), Some(6.0), 0));
    assert_eq!(sheet.rights, [ProjectRight::View]);
    let values = |pairs: &[(&str, &str)]| pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let update = InspectionUpdate { circuit: "-F1".into(), values: values(&[("insulation", "> 500"), ("function", "ok")]), ..Default::default() };
    assert_eq!(with(&app, "PUT", path, vic, &update).await.0, StatusCode::FORBIDDEN);

    let (s, text) = with(&app, "PUT", path, kim, &update).await;
    assert!(s.is_success(), "{text}");
    let sheet: InspectionSheet = serde_json::from_str(&text).unwrap();
    let f1 = sheet.report.circuits.iter().find(|c| c.circuit == "-F1").unwrap();
    assert_eq!((f1.result.insulation.as_str(), f1.result.tester.as_str(), f1.result.rev), ("> 500", "kim", 3));
    assert_eq!(f1.verdict, inspection::Verdict::Incomplete);
    assert_eq!(sheet.revision, opened.snapshot.revision + 1);
    // Loaded before: refused. Unknown circuits, fields and bad values: refused.
    assert_eq!(with(&app, "PUT", path, kim, &update).await.0, StatusCode::CONFLICT);
    let wrong = |circuit: &str, pairs: &[(&str, &str)]| InspectionUpdate { circuit: circuit.into(), rev: 3, values: values(pairs), ..Default::default() };
    assert_eq!(with(&app, "PUT", path, kim, &wrong("-K1", &[("remark", "x")])).await.0, StatusCode::NOT_FOUND);
    assert_eq!(with(&app, "PUT", path, kim, &wrong("-F1", &[("colour", "red")])).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(with(&app, "PUT", path, kim, &wrong("-F1", &[("rcd_time", "fast")])).await.0, StatusCode::BAD_REQUEST);

    // The editor, who opened the project before, saves a change of their own.
    let mut changed = opened.snapshot.project.clone();
    changed.pages[1].description = "Changed in the editor".into();
    let save = SaveRequest { session: opened.session.clone(), project: changed, base_revision: opened.snapshot.revision, ..Default::default() };
    let (s, text) = with(&app, "PUT", "/api/v1/projects/Demo", TOKEN, &save).await;
    assert!(s.is_success(), "{text}");
    let saved: Snapshot = serde_json::from_str(&text).unwrap();
    assert_eq!(saved.project.inspection.result("-F1").unwrap().insulation, "> 500");
    assert_eq!(saved.project.pages[1].description, "Changed in the editor");

    // The data of the report and the visual inspection: no circuit, the header's rev.
    let data = InspectionUpdate { values: values(&[("inspector", "Kim"), ("check.fire", "ok")]), ..Default::default() };
    let (s, text) = with(&app, "PUT", path, kim, &data).await;
    assert!(s.is_success(), "{text}");
    let sheet: InspectionSheet = serde_json::from_str(&text).unwrap();
    assert_eq!((sheet.report.header.inspector.as_str(), sheet.report.header.rev), ("Kim", 2));
    assert_eq!(sheet.report.checks.iter().find(|c| c.key == "check.fire").unwrap().answer, "ok");
    assert_eq!(with(&app, "PUT", path, kim, &data).await.0, StatusCode::CONFLICT);
    let bad_answer = InspectionUpdate { rev: 2, values: values(&[("check.fire", "maybe")]), ..Default::default() };
    assert_eq!(with(&app, "PUT", path, kim, &bad_answer).await.0, StatusCode::BAD_REQUEST);
    // A source of SELV or PELV circuits.
    let source = sheet.report.sources[0].device.clone();
    let pelv = InspectionUpdate { source: source.clone(), values: values(&[("measure", "pelv"), ("insulation", "2")]), ..Default::default() };
    let (s, text) = with(&app, "PUT", path, kim, &pelv).await;
    assert!(s.is_success(), "{text}");
    let sheet: InspectionSheet = serde_json::from_str(&text).unwrap();
    assert_eq!(sheet.report.sources[0].result.measure, "pelv");
    let unknown = InspectionUpdate { source: "-X9".into(), values: values(&[("measure", "pelv")]), ..Default::default() };
    assert_eq!(with(&app, "PUT", path, kim, &unknown).await.0, StatusCode::NOT_FOUND);

    let (s, headers, _) = get(&app, &format!("{path}.xlsx?lang=de"), Some(vic)).await;
    assert_eq!(s, StatusCode::OK);
    assert!(headers[header::CONTENT_DISPOSITION].to_str().unwrap().contains("Demo-inspection.xlsx"));
}

#[tokio::test]
async fn a_save_of_a_newer_format_is_refused() {
    let app = app(None);
    let anna = create(&app, "anna").await;
    let mut newer = anna.snapshot.project.clone();
    newer.format = openecraft_core::model::NEWEST_FORMAT + 1;
    newer.pages[0].description = "Newer".into();
    let req = SaveRequest { session: anna.session.clone(), project: newer, ..Default::default() };
    let (status, text) = call(&app, "PUT", "/api/v1/projects/Plant%201", None, serde_json::to_string(&req).unwrap()).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{text}");
    // The server names itself: it is the one to update.
    assert!(text.contains("The project server (") && text.contains("Update the server"), "{text}");
    assert_eq!(properties(&app, "Plant%201").await.revision, anna.snapshot.revision);
}

#[tokio::test]
async fn the_page_and_the_api_answer_under_a_base_path() {
    let app = openecraft_web::base_path::under(Some("/projects"), app_with(None, true));
    let (status, _, page) = get(&app, "/projects/", None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("<script src=\"project.js?v="));
    for uri in ["/projects/project.js", "/projects/api/v1/texts", "/api/v1/texts"] {
        assert_eq!(get(&app, uri, None).await.0, StatusCode::OK, "{uri}");
    }
}

/// The answer of the server at `addr` to the head of an upload whose body is not sent:
/// its status line and headers, and the body of an answer other than `100 Continue`.
fn answer_to_head(addr: std::net::SocketAddr, head: &str) -> String {
    use std::io::{Read, Write};
    let mut stream = std::net::TcpStream::connect(addr).unwrap();
    stream.set_read_timeout(Some(std::time::Duration::from_secs(10))).unwrap();
    stream.write_all(head.as_bytes()).unwrap();
    let (mut answer, mut buf) = (String::new(), [0u8; 4096]);
    let done = |a: &str| a.contains("\r\n\r\n") && (a.starts_with("HTTP/1.1 100") || a.ends_with('}'));
    while !done(&answer) {
        match stream.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => answer.push_str(&String::from_utf8_lossy(&buf[..n])),
        }
    }
    answer
}

#[tokio::test]
async fn a_save_is_refused_before_its_body_is_sent() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = app(Some(TOKEN)).into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let ask = |token: &str, length: usize| {
        let head = format!("PUT /api/v1/projects/Plant HTTP/1.1\r\nhost: {addr}\r\nauthorization: Bearer {token}\r\ncontent-type: application/json\r\ncontent-length: {length}\r\nexpect: 100-continue\r\n\r\n");
        tokio::task::spawn_blocking(move || answer_to_head(addr, &head))
    };
    // A wrong token and a body announced larger than the server takes: the answer comes
    // at once, without asking for the body.
    let wrong = ask("wrong", 16 << 20).await.unwrap();
    assert!(wrong.starts_with("HTTP/1.1 401") && wrong.contains("missing or wrong access token"), "{wrong}");
    let large = ask(TOKEN, MAX_BODY + 1).await.unwrap();
    assert!(large.starts_with("HTTP/1.1 413") && large.contains("the most the server takes"), "{large}");
    // A save the server takes is asked for.
    assert!(ask(TOKEN, 10).await.unwrap().starts_with("HTTP/1.1 100 Continue"));
}

#[tokio::test]
async fn a_save_that_raises_the_file_format_waits_until_no_other_session_is_open() {
    use openecraft_core::model::{FileFormat, ProjectInfo, FORMAT};
    // The files on disk are of the format before the ID form, read as they are.
    let older = FileFormat::dated(2026, 12, 21);
    let mut store = Store::in_memory();
    store.create("Plant 1", two_pages(), "admin", 1, None).unwrap();
    store.projects.get_mut("Plant 1").unwrap().format = older;
    let app = app_of(store, None, false);
    let anna = open(&app, "anna").await;
    let ben = open(&app, "ben").await;
    let path = "/api/v1/projects/Plant%201";
    // Not by the properties of the project either.
    let loaded = properties(&app, "Plant%201").await;
    let update = PropertiesUpdate { user: "carl".into(), revision: loaded.revision, info: ProjectInfo { description: "Raised".into(), ..loaded.info.clone() } };
    let (code, msg) = error(&app, "PUT", &format!("{path}/properties"), &update).await;
    assert_eq!(code, StatusCode::CONFLICT);
    assert!(msg.contains("2 other open sessions"), "{msg}");
    let _: Status = ok(&app, "POST", &format!("{path}/lock"), &LockRequest { session: anna.session.clone(), targets: vec![Target::Project] }).await;
    let mut a = anna.snapshot.project.clone();
    a.info.description = "Raised".into();
    let req = SaveRequest { session: anna.session.clone(), project: a, base_revision: anna.snapshot.revision, ..Default::default() };
    let (code, msg) = error(&app, "PUT", path, &req).await;
    assert_eq!(code, StatusCode::CONFLICT);
    assert!(msg.contains("file format") && msg.contains("1 other open sessions"), "{msg}");
    let snap: Snapshot = ok(&app, "GET", path, &()).await;
    assert!(snap.project.info.description.is_empty());
    // Ben closes: the save goes through and writes the newer format.
    let (code, _) = call(&app, "POST", &format!("{path}/close"), None, serde_json::to_string(&ben.session).unwrap()).await;
    assert!(code.is_success());
    let saved: Snapshot = ok(&app, "PUT", path, &req).await;
    assert_eq!((saved.project.info.description.as_str(), saved.project.format), ("Raised", FORMAT));
    // Written in it, the project is saved while others have it open again.
    let ben = open(&app, "ben").await;
    let mut a = saved.project.clone();
    a.info.description = "Again".into();
    let req = SaveRequest { session: anna.session.clone(), project: a, base_revision: saved.revision, ..Default::default() };
    let again: Snapshot = ok(&app, "PUT", path, &req).await;
    assert_eq!(again.project.info.description, "Again");
    drop(ben);
}

/// Every request that can write a project in a newer format: without a copy of it as it was
/// the project is not written, and the copy is no project for anyone.
#[tokio::test]
async fn every_save_that_raises_the_file_format_keeps_a_copy_first() {
    let path = "/api/v1/projects/Demo";
    for way in ["save", "properties", "inspection"] {
        let dir = std::env::temp_dir().join(format!("openecraft-project-server-raise-{way}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut store = Store::open(&dir).unwrap();
        store.create("Demo", openecraft_core::sample::demo_project(), "admin", 1, None).unwrap();
        let index = dir.join("Demo").join("Demo.oecp");
        // The index names the format before.
        let (format, older) = [openecraft_core::model::FORMAT, openecraft_core::model::FileFormat::dated(2026, 12, 21)].map(|f| format!("\"format\": {}", f.number())).into();
        let text = std::fs::read_to_string(&index).unwrap();
        assert!(text.contains(&format));
        std::fs::write(&index, text.replacen(&format, &older, 1)).unwrap();
        let app = app_of(Store::open(&dir).unwrap(), None, true);
        let before = std::fs::read(&index).unwrap();
        let (uri, body) = match way {
            "save" => {
                let opened: Opened = ok(&app, "POST", &format!("{path}/open"), &OpenRequest { user: "anna".into() }).await;
                let _: Status = ok(&app, "POST", &format!("{path}/lock"), &LockRequest { session: opened.session.clone(), targets: vec![Target::Project] }).await;
                let mut project = opened.snapshot.project.clone();
                project.info.description = "Raised".into();
                (path.to_string(), serde_json::to_string(&SaveRequest { session: opened.session.clone(), project, base_revision: opened.snapshot.revision, ..Default::default() }).unwrap())
            }
            "properties" => {
                let loaded = properties(&app, "Demo").await;
                let info = openecraft_core::model::ProjectInfo { description: "Raised".into(), ..loaded.info.clone() };
                (format!("{path}/properties"), serde_json::to_string(&PropertiesUpdate { user: "anna".into(), revision: loaded.revision, info }).unwrap())
            }
            _ => {
                let values = [("function".to_string(), "ok".to_string())].into_iter().collect();
                (format!("{path}/inspection"), serde_json::to_string(&InspectionUpdate { user: "anna".into(), circuit: "-F1".into(), values, ..Default::default() }).unwrap())
            }
        };
        let backups = dir.join(crate::backup::DIR);
        assert!(!backups.exists(), "{way}: nothing was written yet");
        std::fs::write(&backups, "").unwrap();
        let (code, text) = call(&app, "PUT", &uri, None, body.clone()).await;
        assert_eq!(code, StatusCode::INTERNAL_SERVER_ERROR, "{way}: {text}");
        assert!(text.contains("could not keep a copy"), "{way}: {text}");
        assert_eq!(std::fs::read(&index).unwrap(), before, "{way}");
        std::fs::remove_file(&backups).unwrap();
        let (code, text) = call(&app, "PUT", &uri, None, body).await;
        assert!(code.is_success(), "{way}: {code} {text}");
        assert_ne!(std::fs::read(&index).unwrap(), before, "{way}");
        let kept: Vec<_> = std::fs::read_dir(backups.join("Demo")).unwrap().map(|e| e.unwrap().path()).collect();
        assert_eq!(kept.len(), 1, "{way}: {kept:?}");
        assert_eq!(std::fs::read(kept[0].join("Demo").join("Demo.oecp")).unwrap(), before, "{way}");
        // Also after a start: neither listed nor opened.
        for app in [app, app_of(Store::open(&dir).unwrap(), None, true)] {
            let list: Vec<ProjectSummary> = ok(&app, "GET", "/api/v1/projects", &()).await;
            assert_eq!(list.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Demo"], "{way}");
            for name in [".backups", ".backups%2FDemo", "..%2F.backups"] {
                assert_eq!(call(&app, "GET", &format!("/api/v1/projects/{name}"), None, String::new()).await.0, StatusCode::NOT_FOUND, "{way}: {name}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[tokio::test]
async fn a_function_is_not_deleted_where_its_placement_is_locked() {
    use openecraft_core::model::SymbolInst;
    let app = app(None);
    let anna = create(&app, "anna").await;
    let path = "/api/v1/projects/Plant%201";
    let (p1, p2) = (anna.snapshot.project.pages[0].id, anna.snapshot.project.pages[1].id);
    let save = |project: &Project, base_revision: u64| SaveRequest { session: anna.session.clone(), project: project.clone(), base_revision, ..Default::default() };
    let mut a = anna.snapshot.project.clone();
    let symbol = |id: u64, function: u64, text: &str| SymbolInst { id, sym: "coil".into(), tag: "-K901".into(), function, function_text: text.into(), ..Default::default() };
    let (f, s) = (a.new_id(), a.new_id());
    a.pages[0].symbols.push(symbol(f, 0, "Pump"));
    a.pages[1].symbols.push(symbol(s, f, ""));
    let saved: Snapshot = ok(&app, "PUT", path, &SaveRequest { release: vec![Target::Page(p2)], ..save(&a, anna.snapshot.revision) }).await;
    let ben = open(&app, "ben").await;
    let _: Status = ok(&app, "POST", &format!("{path}/lock"), &LockRequest { session: ben.session.clone(), targets: vec![Target::Page(p2)] }).await;
    let mut a = saved.project.clone();
    a.pages[0].symbols.retain(|s| s.id != f);
    openecraft_core::placements::changes(&a, &saved.project).apply(&mut a, &saved.project);
    let after: Snapshot = ok(&app, "PUT", path, &save(&a, saved.revision)).await;
    assert_eq!(after.project.pages, saved.project.pages, "neither half is taken over");
    let mut ignored = after.ignored.clone();
    ignored.sort();
    let mut both = vec![Target::Page(p1), Target::Page(p2)];
    both.sort();
    assert_eq!(ignored, both);
}

#[tokio::test]
async fn projects_are_sorted_in_folders_shared_by_all_users() {
    let app = app(Some(TOKEN));
    let t = sign_in(&app, &[("olga", Some(ProjectRole::Editor), &[]), ("vera", Some(ProjectRole::Viewer), &[])]).await;
    let (olga, vera) = (&t[0], &t[1]);
    let req = CreateRequest { name: "Plant 1".into(), user: String::new(), project: two_pages() };
    assert!(with(&app, "POST", "/api/v1/projects", olga, &req).await.0.is_success());

    let folder = |path: &str| FolderRequest { path: path.into() };
    let (s, text) = with(&app, "POST", "/api/v1/folders", olga, &folder("Customers/Customer A")).await;
    assert!(s.is_success(), "{s} {text}");
    assert_eq!(serde_json::from_str::<FolderList>(&text).unwrap().folders, ["Customers", "Customers/Customer A"], "with the folder above it");
    assert_eq!(with(&app, "POST", "/api/v1/folders", olga, &folder("Customers")).await.0, StatusCode::CONFLICT);
    assert_eq!(with(&app, "POST", "/api/v1/folders", olga, &folder("a//b")).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(with(&app, "POST", "/api/v1/folders", vera, &folder("Archive")).await.0, StatusCode::FORBIDDEN, "a viewer sorts nothing");

    let to = |folder: &str| ProjectMove { folder: folder.into() };
    assert_eq!(with(&app, "PUT", "/api/v1/projects/Plant%201/folder", olga, &to("Missing")).await.0, StatusCode::NOT_FOUND);
    assert_eq!(with(&app, "PUT", "/api/v1/projects/Plant%201/folder", vera, &to("Customers")).await.0, StatusCode::FORBIDDEN);
    assert!(with(&app, "PUT", "/api/v1/projects/plant%201/folder", olga, &to("Customers/Customer A")).await.0.is_success(), "the name in any case");
    let (_, text) = with(&app, "GET", "/api/v1/projects", vera, &()).await;
    let seen: Vec<ProjectSummary> = serde_json::from_str(&text).unwrap();
    assert_eq!(seen[0].folder, "Customers/Customer A", "every user sees the same place");

    // A renamed folder takes its project along; the rights stay on the project's name.
    let rename = FolderRename { from: "Customers".into(), to: "Archive/Customers".into() };
    assert!(with(&app, "POST", "/api/v1/folders/rename", olga, &rename).await.0.is_success());
    let (_, text) = with(&app, "GET", "/api/v1/projects", olga, &()).await;
    let moved: Vec<ProjectSummary> = serde_json::from_str(&text).unwrap();
    assert_eq!(moved[0].folder, "Archive/Customers/Customer A");
    assert!(moved[0].rights.contains(&ProjectRight::ManageAccess), "the creator still manages it");
    let (_, text) = with(&app, "GET", "/api/v1/folders", vera, &()).await;
    assert_eq!(serde_json::from_str::<FolderList>(&text).unwrap().folders, ["Archive", "Archive/Customers", "Archive/Customers/Customer A"]);

    // A folder holding a project stays; once empty it goes.
    assert_eq!(with(&app, "POST", "/api/v1/folders/delete", olga, &folder("Archive")).await.0, StatusCode::CONFLICT);
    assert!(with(&app, "PUT", "/api/v1/projects/Plant%201/folder", olga, &to("")).await.0.is_success());
    let (s, text) = with(&app, "POST", "/api/v1/folders/delete", olga, &folder("Archive")).await;
    assert!(s.is_success(), "{s} {text}");
    assert!(serde_json::from_str::<FolderList>(&text).unwrap().folders.is_empty());
    let (_, text) = with(&app, "GET", "/api/v1/projects", olga, &()).await;
    assert!(!text.contains("\"folder\""), "a project at the top level has no folder");
}

#[tokio::test]
async fn a_copy_lies_beside_its_original() {
    let app = app(None);
    create(&app, "anna").await;
    let _: FolderList = ok(&app, "POST", "/api/v1/folders", &FolderRequest { path: "Templates".into() }).await;
    let _: FolderList = ok(&app, "PUT", "/api/v1/projects/Plant%201/folder", &ProjectMove { folder: "Templates".into() }).await;
    let req = CopyRequest { name: "Plant 2".into(), user: "anna".into(), ..Default::default() };
    let _: Opened = ok(&app, "POST", "/api/v1/projects/Plant%201/copy", &req).await;
    let list: Vec<ProjectSummary> = ok(&app, "GET", "/api/v1/projects", &()).await;
    assert_eq!(list.len(), 2);
    assert!(list.iter().all(|p| p.folder == "Templates"), "{list:?}");
}

/// Roadmap 4.11: the checks of the front ends only inform. A client that skips them is refused here: a viewer saves and
/// locks nothing, and a change of a page without the right to edit pages is left out.
#[tokio::test]
async fn a_client_that_skips_the_checks_is_still_refused() {
    let app = app(Some(TOKEN));
    let t = sign_in(&app, &[("vic", Some(ProjectRole::Viewer), &[]), ("dora", None, &["data"])]).await;
    let (vic, dora) = (&t[0], &t[1]);
    let req = CreateRequest { name: "Plant 1".into(), user: "admin".into(), project: two_pages() };
    assert_eq!(with(&app, "POST", "/api/v1/projects", TOKEN, &req).await.0, StatusCode::CREATED);
    let mut policy: Settings<ProjectRight> = serde_json::from_str(&with(&app, "GET", "/api/v1/access", TOKEN, &()).await.1).unwrap();
    policy.policy.roles.push(openecraft_parts::access::Role { name: "data".into(), description: String::new(), rights: [ProjectRight::View, ProjectRight::EditProject].into() });
    policy.policy.grants.push(Grant::new(Subject::Group("data".into()), "data", "Plant 1"));
    let (s, text) = with(&app, "PUT", "/api/v1/access", TOKEN, &policy.policy).await;
    assert!(s.is_success(), "{text}");

    for (who, viewer) in [(vic, true), (dora, false)] {
        let (_, text) = with(&app, "POST", "/api/v1/projects/Plant%201/open", who, &OpenRequest::default()).await;
        let opened: Opened = serde_json::from_str(&text).unwrap();
        let page = Target::Page(opened.snapshot.project.pages[0].id);
        let lock = LockRequest { session: opened.session.clone(), targets: vec![page] };
        assert_eq!(with(&app, "POST", "/api/v1/projects/Plant%201/lock", who, &lock).await.0, StatusCode::FORBIDDEN);
        let mut project = opened.snapshot.project.clone();
        project.pages[0].description = "changed".into();
        project.info.description = "changed".into();
        let save = SaveRequest { session: opened.session.clone(), project, base_revision: opened.snapshot.revision, ..Default::default() };
        let (s, text) = with(&app, "PUT", "/api/v1/projects/Plant%201", who, &save).await;
        if viewer {
            assert_eq!(s, StatusCode::FORBIDDEN, "{text}");
            continue;
        }
        let saved: Snapshot = serde_json::from_str(&text).unwrap();
        assert_eq!(saved.ignored, [page]);
        let kept = opened.snapshot.project.pages[0].description.as_str();
        assert_eq!((saved.project.pages[0].description.as_str(), saved.project.info.description.as_str()), (kept, "changed"));
    }
}

/// Roadmap 2.39: a grant on a working section edits the pages of the section, by lock and save, and nothing else.
#[tokio::test]
async fn a_grant_on_a_working_section_edits_only_its_objects() {
    let app = app(Some(TOKEN));
    let t = sign_in(&app, &[("sue", None, &["crew"]), ("ed", None, &["crew"])]).await;
    let (sue, ed) = (&t[0], &t[1]);
    let mut project = two_pages();
    project.pages[0].location = "A1".into();
    project.pages[1].location = "B1".into();
    let filter = "page.location = \"A1\"".to_string();
    project.forms.view_defs.push(openecraft_core::forms::ViewDef { name: "Cabinet A".into(), filter, working_section: true, ..Default::default() });
    let (a, b) = (Target::Page(project.pages[0].id), Target::Page(project.pages[1].id));
    let req = CreateRequest { name: "Plant 1".into(), user: "admin".into(), project };
    let created: Opened = serde_json::from_str(&with(&app, "POST", "/api/v1/projects", TOKEN, &req).await.1).unwrap();
    let grant = |user: &str, role: &str, scope: &str| Grant::new(Subject::User(user.into()), role, scope);
    let mut policy = Policy::<ProjectRight> { grants: vec![grant("sue", "viewer", "Plant 1"), grant("sue", "editor", "Plant 1/Cabinet A"), grant("ed", "editor", "Plant 1")], ..Default::default() };
    let (s, text) = with(&app, "PUT", "/api/v1/access", TOKEN, &policy).await;
    assert!(s.is_success(), "{text}");
    // A grant that would not do what it says is refused.
    policy.grants.push(Grant { deny: true, ..grant("ed", "editor", "Plant 1/Cabinet A") });
    assert_eq!(with(&app, "PUT", "/api/v1/access", TOKEN, &policy).await.0, StatusCode::BAD_REQUEST);

    let path = "/api/v1/projects/Plant%201";
    let (_, text) = with(&app, "POST", &format!("{path}/open"), sue, &OpenRequest::default()).await;
    let opened: Opened = serde_json::from_str(&text).unwrap();
    assert!(opened.rights.contains(&ProjectRight::EditPages) && !opened.rights.contains(&ProjectRight::Review), "{:?}", opened.rights);
    // The editor is told what the server will refuse.
    let outside = opened.sections.as_ref().expect("the limits to sections").read_only(&opened.snapshot.project);
    let page = |target| if let Target::Page(id) = target { outside.page(id).is_some() } else { true };
    assert!(!page(a) && page(b) && created.sections.is_none());
    let lock = |target| LockRequest { session: opened.session.clone(), targets: vec![target] };
    let (s, text) = with(&app, "POST", &format!("{path}/lock"), sue, &lock(b)).await;
    assert!(s == StatusCode::FORBIDDEN && text.contains("Cabinet A"), "{text}");
    let save = |edit: &dyn Fn(&mut Project)| {
        let mut project = opened.snapshot.project.clone();
        edit(&mut project);
        SaveRequest { session: opened.session.clone(), project, base_revision: opened.snapshot.revision, ..Default::default() }
    };
    // With the check of the lock skipped the save is refused, and locks nothing for others.
    type Attempt<'a> = (&'a str, &'a dyn Fn(&mut Project));
    let attempts: [Attempt; 5] = [
        ("+B1/2", &|p| p.pages[1].description = "mine".into()),
        ("+B1/2", &|p| p.pages[1].location = "A1".into()),
        ("+A1/1", &|p| p.pages[0].location = "B1".into()),
        ("Working sections", &|p| p.forms.view_defs[0].filter.clear()),
        ("info", &|p| p.info.description = "mine".into()),
    ];
    for (what, edit) in attempts {
        let (s, text) = with(&app, "PUT", path, sue, &save(edit)).await;
        assert!(s == StatusCode::FORBIDDEN && text.contains("not saved") && text.contains(what), "{what}: {text}");
    }
    let (_, text) = with(&app, "POST", &format!("{path}/open"), ed, &OpenRequest::default()).await;
    let other: Opened = serde_json::from_str(&text).unwrap();
    assert!(other.snapshot.locks.is_empty() && other.snapshot.revision == opened.snapshot.revision, "{:?}", other.snapshot.locks);
    // Beside the save: the properties of the project.
    let (_, text) = with(&app, "GET", &format!("{path}/properties"), sue, &()).await;
    let properties: ProjectProperties = serde_json::from_str(&text).unwrap();
    let mut info = properties.info.clone();
    info.description = "mine".into();
    let update = PropertiesUpdate { info, revision: properties.revision, ..Default::default() };
    assert_eq!(with(&app, "PUT", &format!("{path}/properties"), sue, &update).await.0, StatusCode::FORBIDDEN);
    // What is in the section is saved, with its lock and without.
    assert_eq!(with(&app, "POST", &format!("{path}/lock"), sue, &lock(a)).await.0, StatusCode::OK);
    let (s, text) = with(&app, "PUT", path, sue, &save(&|p| p.pages[0].description = "mine".into())).await;
    assert_eq!(s, StatusCode::OK, "{text}");
    let saved: Snapshot = serde_json::from_str(&text).unwrap();
    assert_eq!((saved.project.pages[0].description.as_str(), saved.ignored.len()), ("mine", 0));

    for (who, session) in [(TOKEN, &created.session), (sue, &opened.session), (ed, &other.session)] {
        assert_eq!(with(&app, "POST", &format!("{path}/close"), who, session).await.0, StatusCode::OK);
    }
    // Managers change the grants on the project, those on its sections stay; both go with the project.
    let (s, text) = with(&app, "PUT", &format!("{path}/access"), TOKEN, &vec![grant("sue", "viewer", "")]).await;
    assert!(s.is_success(), "{text}");
    let settings = |text: &str| serde_json::from_str::<Settings<ProjectRight>>(text).unwrap().policy.grants;
    let scopes = |grants: Vec<Grant>| grants.iter().map(|g| g.scope.clone()).collect::<Vec<_>>();
    assert_eq!(scopes(settings(&with(&app, "GET", "/api/v1/access", TOKEN, &()).await.1)), ["Plant 1/Cabinet A", "Plant 1"]);
    let (s, text) = with(&app, "DELETE", path, TOKEN, &()).await;
    assert!(s.is_success(), "{text}");
    assert!(settings(&with(&app, "GET", "/api/v1/access", TOKEN, &()).await.1).is_empty());
}

/// Settings from before there were grants on sections: a scope with a `/` meant nothing.
#[test]
fn access_settings_with_a_useless_section_grant_are_read_with_a_warning() {
    let path = std::env::temp_dir().join(format!("oec-section-grants-{}.json", std::process::id()));
    let lines = logged("Customer/Plant 1");
    for grant in [r#"{"subject":{"user":"sue"},"role":"viewer","scope":"Customer/Plant 1"}"#, r#"{"subject":{"user":"sue"},"role":"editor","scope":"Customer/Plant 1","deny":true}"#] {
        std::fs::write(&path, format!(r#"{{"grants":[{grant}]}}"#)).unwrap();
        let access = open_access(&path).unwrap_or_else(|e| panic!("{grant}: {e}"));
        assert_eq!(access.config.policy.grants.len(), 1);
    }
    std::fs::remove_file(&path).unwrap();
    assert_eq!(lines().len(), 2, "{:?}", lines());
}

/// The messages logged by all tests of the program.
struct LoggedLines(Mutex<Vec<String>>);

impl log::Log for LoggedLines {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }

    fn log(&self, record: &log::Record) {
        self.0.lock().unwrap().push(record.args().to_string());
    }

    fn flush(&self) {}
}

/// The messages logged from now on that contain `part`, read when called.
fn logged(part: &str) -> impl Fn() -> Vec<String> + '_ {
    static LINES: LoggedLines = LoggedLines(Mutex::new(Vec::new()));
    // Set by another test already.
    let _ = log::set_logger(&LINES);
    log::set_max_level(log::LevelFilter::Info);
    move || LINES.0.lock().unwrap().iter().filter(|l| l.contains(part)).cloned().collect()
}

#[tokio::test]
async fn names_of_failed_sign_ins_cannot_forge_log_lines() {
    let app = app(Some(TOKEN));
    let lines = logged("forged-login");
    let req = LoginRequest { user: "x\n[INFO] forged-login".into(), password: "guess".into(), ..Default::default() };
    assert_eq!(error(&app, "POST", "/api/v1/login", &req).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(lines(), [r"failed sign-in of 'x\n[INFO] forged-login'"]);
}

/// A number too large for its field, which no file can hold: read as infinity by `create`, and by a save where the field is
/// one of a tagged value (a part drawing); elsewhere a save is refused as it is read.
#[tokio::test]
async fn a_project_with_a_number_that_is_not_finite_is_refused_and_named() {
    let dir = std::env::temp_dir().join(format!("oec-not-finite-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let app = app_of(Store::open(&dir).unwrap(), None, false);
    let anna = create(&app, "anna").await;
    let mut project = anna.snapshot.project.clone();
    project.pages[1].symbols.push(openecraft_core::model::SymbolInst { id: 900, sym: "coil".into(), tag: "-K7".into(), ..Default::default() });
    let mut json = serde_json::to_value(&project).unwrap();
    json["pages"][1]["symbols"][0]["pos"]["x"] = serde_json::json!(1e39);
    let page = openecraft_core::structure::page_full_name(&project.pages[1]);
    let named = |text: &str| text.contains("-K7") && text.contains(&page) && text.contains("pages[1].symbols[0].pos.x");

    let save = |project: &serde_json::Value| serde_json::json!({ "session": anna.session, "project": project, "base_revision": 1 }).to_string();
    let (status, text) = call(&app, "PUT", "/api/v1/projects/Plant%201", None, save(&json)).await;
    assert!(status.is_client_error() && text.contains("pages[1].symbols[0].pos.x"), "{status} {text}");
    let mut drawn = anna.snapshot.project.clone();
    let line = openecraft_parts::Prim2d::Line { a: [0.0; 2], b: [1.0; 2] };
    drawn.parts.push(openecraft_parts::Part { number: "P-1".into(), model_2d: Some(openecraft_parts::Shared::new(openecraft_parts::Model2d { prims: vec![line], ..Default::default() })), ..Default::default() });
    let mut drawn = serde_json::to_value(&drawn).unwrap();
    let part = drawn["parts"].as_array().unwrap().len() - 1;
    drawn["parts"][part]["model_2d"]["prims"][0]["b"][1] = serde_json::json!(1e39);
    let (status, text) = call(&app, "PUT", "/api/v1/projects/Plant%201", None, save(&drawn)).await;
    assert!(status == StatusCode::UNPROCESSABLE_ENTITY && text.contains(&format!("(parts[{part}].model_2d.prims[0].b[1])")), "{status} {text}");
    let body = serde_json::json!({ "name": "Plant 2", "user": "anna", "project": json });
    let (status, text) = call(&app, "POST", "/api/v1/projects", None, body.to_string()).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{text}");
    assert!(named(&text), "{text}");
    let mut supply = serde_json::to_value(&anna.snapshot.project).unwrap();
    supply["electrical"]["supply"]["ik_max"] = serde_json::json!(1e39);
    let body = serde_json::json!({ "name": "Plant 2", "user": "anna", "project": supply });
    let (status, text) = call(&app, "POST", "/api/v1/projects", None, body.to_string()).await;
    assert!(status == StatusCode::UNPROCESSABLE_ENTITY && text.contains("(electrical.supply.ik_max)"), "{status} {text}");

    let again = Store::open(&dir).unwrap();
    assert_eq!(again.projects.keys().collect::<Vec<_>>(), ["Plant 1"]);
    assert_eq!(again.get("Plant 1").unwrap().revision, 1, "what is stored is as it was and opens");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Holds a write of a project where the tests want it.
struct Held {
    reached: tokio::sync::mpsc::UnboundedReceiver<()>,
    open: std::sync::mpsc::Sender<()>,
}

/// The next write (or look at a skipped project) stops at `point` until [`Held::go`].
fn hold(state: &AppState, point: crate::store::writing::Point) -> Held {
    let (reach, reached) = tokio::sync::mpsc::unbounded_channel();
    let (open, wait) = std::sync::mpsc::channel::<()>();
    let wait = Mutex::new(Some(wait));
    state.server.lock().unwrap().store.gate = Some(Arc::new(move |at| {
        if at == point {
            // Only the first one stops; the others pass meanwhile.
            let first = wait.lock().unwrap().take();
            if let Some(wait) = first {
                let _ = reach.send(());
                let _ = wait.recv_timeout(std::time::Duration::from_secs(30));
            }
        }
    }));
    Held { reached, open }
}

impl Held {
    async fn there(&mut self) {
        tokio::time::timeout(std::time::Duration::from_secs(20), self.reached.recv()).await.expect("the write does not begin").unwrap();
    }
    fn go(&self) {
        self.open.send(()).unwrap();
    }
}

/// Whether `request` is still waiting after a moment.
async fn waits<T>(request: &mut tokio::task::JoinHandle<T>) -> bool {
    tokio::time::timeout(std::time::Duration::from_millis(100), request).await.is_err()
}

/// A server on the disk with the projects X and Y, and a session on each.
async fn two_projects(name: &str) -> (std::path::PathBuf, AppState, Router, Opened, Opened) {
    let dir = std::env::temp_dir().join(format!("openecraft-locks-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let state = state_of(Store::open(&dir).unwrap(), None, false);
    let app = router(state.clone());
    let mut opened = Vec::new();
    for project in ["X", "Y"] {
        opened.push(ok::<Opened>(&app, "POST", "/api/v1/projects", &CreateRequest { name: project.into(), user: "anna".into(), project: two_pages() }).await);
    }
    let y = opened.pop().unwrap();
    (dir, state, app, opened.pop().unwrap(), y)
}

/// The save of the project of `opened` with its page `page` named `text`.
fn page_save(opened: &Opened, page: usize, text: &str) -> SaveRequest {
    let mut project = opened.snapshot.project.clone();
    project.pages[page].description = text.into();
    SaveRequest { session: opened.session.clone(), project, base_revision: opened.snapshot.revision, strict: true, ..Default::default() }
}

fn put_save(app: &Router, project: &str, save: SaveRequest) -> tokio::task::JoinHandle<(StatusCode, String)> {
    let (app, uri) = (app.clone(), format!("/api/v1/projects/{project}"));
    tokio::spawn(async move { call(&app, "PUT", &uri, None, serde_json::to_string(&save).unwrap()).await })
}

/// The revision of the project and the descriptions of its pages, in memory and on the disk.
fn both_states(state: &AppState, dir: &std::path::Path, project: &str) -> [(u64, Vec<String>); 2] {
    let of = |store: &Store| store.get(project).map(|e| (e.revision, e.project.pages.iter().map(|p| p.description.clone()).collect())).unwrap();
    [of(&state.server.lock().unwrap().store), of(&Store::open(dir).unwrap())]
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_slow_save_of_one_project_does_not_hold_up_the_others() {
    let (dir, state, app, x, y) = two_projects("others").await;
    let mut held = hold(&state, crate::store::writing::Point::Before);
    let mut slow = put_save(&app, "X", page_save(&x, 0, "Slow"));
    held.there().await;
    // The list, the project Y in every way, and what X was before.
    let list: Vec<ProjectSummary> = ok(&app, "GET", "/api/v1/projects", &()).await;
    assert_eq!(list.len(), 2);
    let ben: Opened = ok(&app, "POST", "/api/v1/projects/Y/open", &OpenRequest { user: "ben".into() }).await;
    let lock = LockRequest { session: ben.session.clone(), targets: vec![Target::Page(y.snapshot.project.pages[1].id)] };
    let _: Status = ok(&app, "POST", "/api/v1/projects/Y/lock", &lock).await;
    let saved: Snapshot = ok(&app, "PUT", "/api/v1/projects/Y", &page_save(&y, 0, "Quick")).await;
    assert_eq!(saved.revision, 2);
    let status: Status = ok(&app, "POST", "/api/v1/projects/X/status", &x.session).await;
    assert_eq!(status.revision, 1);
    assert!(waits(&mut slow).await);
    held.go();
    assert_eq!(slow.await.unwrap().0, StatusCode::OK);
    let [memory, disk] = both_states(&state, &dir, "X");
    assert!(memory == disk && memory.0 == 2 && memory.1[0] == "Slow");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_second_save_and_a_page_lock_wait_for_the_save_of_their_project() {
    let (dir, state, app, x, _) = two_projects("second").await;
    let ben: Opened = ok(&app, "POST", "/api/v1/projects/X/open", &OpenRequest { user: "ben".into() }).await;
    let mut held = hold(&state, crate::store::writing::Point::Before);
    let first = put_save(&app, "X", page_save(&x, 0, "Anna"));
    held.there().await;
    // In another letter case it is the same project.
    let mut second = put_save(&app, "x", page_save(&ben, 1, "Ben"));
    assert!(waits(&mut second).await);
    let (uri, page) = ("/api/v1/projects/X/lock", x.snapshot.project.pages[0].id);
    let (router, body) = (app.clone(), serde_json::to_string(&LockRequest { session: ben.session.clone(), targets: vec![Target::Page(page)] }).unwrap());
    let mut lock = tokio::spawn(async move { call(&router, "POST", uri, None, body).await });
    assert!(waits(&mut lock).await);
    held.go();
    assert_eq!((first.await.unwrap().0, second.await.unwrap().0), (StatusCode::OK, StatusCode::OK));
    // The first save locked its page for its session, before the other asked.
    assert_eq!(lock.await.unwrap().0, StatusCode::CONFLICT);
    let [memory, disk] = both_states(&state, &dir, "X");
    assert_eq!(memory, (3, vec!["Anna".to_string(), "Ben".to_string()]));
    assert_eq!(memory, disk);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_save_whose_client_goes_away_is_finished() {
    let (dir, state, app, x, _) = two_projects("gone").await;
    for (point, revision) in [(crate::store::writing::Point::Before, 2), (crate::store::writing::Point::Made, 3)] {
        let mut held = hold(&state, point);
        let mut save = page_save(&x, 0, &format!("{point:?}"));
        save.base_revision = revision - 1;
        let request = put_save(&app, "X", save);
        held.there().await;
        request.abort();
        assert!(request.await.unwrap_err().is_cancelled());
        held.go();
        assert!(state.projects.finish(std::time::Duration::from_secs(20)).await.is_empty());
        let [memory, disk] = both_states(&state, &dir, "X");
        assert_eq!(memory, disk);
        assert_eq!((memory.0, memory.1[0].as_str()), (revision, format!("{point:?}").as_str()));
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_save_that_is_broken_off_leaves_the_project_as_its_files_are() {
    use crate::store::writing::Point;
    let (dir, state, app, x, _) = two_projects("broken").await;
    let before = x.snapshot.project.pages[0].description.clone();
    for (point, revision, text) in [(Point::Before, 1, before.as_str()), (Point::Made, 2, "Made")] {
        state.server.lock().unwrap().store.gate = Some(Arc::new(move |at| assert!(at != point, "broken off")));
        let (code, body) = put_save(&app, "X", page_save(&x, 0, "Made")).await.unwrap();
        state.server.lock().unwrap().store.gate = None;
        assert!(code == StatusCode::INTERNAL_SERVER_ERROR && body.contains("load it again"), "{body}");
        let [memory, disk] = both_states(&state, &dir, "X");
        assert_eq!(memory, disk, "{point:?}");
        assert_eq!((memory.0, memory.1[0].as_str()), (revision, text), "{point:?}");
    }
    let mut next = page_save(&x, 1, "Next");
    next.project.pages[0].description = "Made".into();
    next.base_revision = 2;
    assert_eq!(put_save(&app, "X", next).await.unwrap().0, StatusCode::OK);
    assert_eq!(both_states(&state, &dir, "X")[1], (3, vec!["Made".to_string(), "Next".to_string()]));
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_name_is_created_once_and_a_project_is_not_deleted_while_it_is_saved() {
    let (dir, state, app, x, _) = two_projects("names").await;
    let mut held = hold(&state, crate::store::writing::Point::Before);
    let create = |name: &str| {
        let (app, body) = (app.clone(), serde_json::to_string(&CreateRequest { name: name.into(), user: "anna".into(), project: two_pages() }).unwrap());
        tokio::spawn(async move { call(&app, "POST", "/api/v1/projects", None, body).await })
    };
    let first = create("Plant");
    held.there().await;
    let mut second = create("PLANT");
    assert!(waits(&mut second).await);
    held.go();
    assert_eq!((first.await.unwrap().0, second.await.unwrap().0), (StatusCode::CREATED, StatusCode::CONFLICT));
    // Properties are saved without a session.
    let _: Status = ok(&app, "POST", "/api/v1/projects/X/close", &x.session).await;
    let mut held = hold(&state, crate::store::writing::Point::Made);
    let update = PropertiesUpdate { user: "anna".into(), revision: 1, info: openecraft_core::model::ProjectInfo { name: "Changed".into(), ..Default::default() } };
    let (router, body) = (app.clone(), serde_json::to_string(&update).unwrap());
    let save = tokio::spawn(async move { call(&router, "PUT", "/api/v1/projects/X/properties", None, body).await });
    held.there().await;
    let router = app.clone();
    let mut delete = tokio::spawn(async move { call(&router, "DELETE", "/api/v1/projects/X", None, String::new()).await });
    assert!(waits(&mut delete).await);
    held.go();
    let (saved, deleted) = (save.await.unwrap(), delete.await.unwrap());
    assert_eq!((saved.0, deleted.0), (StatusCode::OK, StatusCode::NO_CONTENT), "{} {}", saved.1, deleted.1);
    assert!(!dir.join("X").exists() && Store::open(&dir).unwrap().get("X").is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_skipped_project_that_loads_slowly_holds_nobody_up() {
    let dir = std::env::temp_dir().join(format!("openecraft-locks-skipped-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Broken.oec"), "{").unwrap();
    let state = state_of(Store::open(&dir).unwrap(), None, false);
    let app = router(state.clone());
    let mut held = hold(&state, crate::store::writing::Point::Look);
    let due = state.server.lock().unwrap().store.due_skipped(Instant::now() + std::time::Duration::from_secs(60));
    due.into_iter().for_each(|due| look_again(&state, due));
    held.there().await;
    let _: Opened = ok(&app, "POST", "/api/v1/projects", &CreateRequest { name: "Y".into(), user: "anna".into(), project: two_pages() }).await;
    held.go();
    assert!(state.projects.finish(std::time::Duration::from_secs(20)).await.is_empty());
    assert!(state.server.lock().unwrap().store.skipped().contains_key("Broken"));
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rights_are_judged_when_a_save_has_its_turn_and_an_ended_session_does_not_fail_one_that_is_made() {
    let state = state(Some(TOKEN), false);
    let app = router(state.clone());
    let tokens = sign_in(&app, &[("anna", Some(ProjectRole::Editor), &[]), ("ben", Some(ProjectRole::Editor), &[])]).await;
    let (_, body) = with(&app, "POST", "/api/v1/projects", TOKEN, &CreateRequest { name: "X".into(), user: "admin".into(), project: two_pages() }).await;
    assert!(serde_json::from_str::<Opened>(&body).is_ok(), "{body}");
    let mut opened = Vec::new();
    for (user, token) in ["anna", "ben"].into_iter().zip(&tokens) {
        let (_, body) = with(&app, "POST", "/api/v1/projects/X/open", token, &OpenRequest { user: user.into() }).await;
        opened.push(serde_json::from_str::<Opened>(&body).unwrap());
    }
    let mut held = hold(&state, crate::store::writing::Point::Before);
    let put = |i: usize| {
        let (app, token, save) = (app.clone(), tokens[i].clone(), page_save(&opened[i], i, "Saved"));
        tokio::spawn(async move { with(&app, "PUT", "/api/v1/projects/X", &token, &save).await })
    };
    let first = put(0);
    held.there().await;
    let mut second = put(1);
    assert!(waits(&mut second).await);
    // Ben's save waits for its turn: he may only view by then. Anna's is being written: her session ends.
    let (code, body) = with(&app, "PUT", "/api/v1/users/ben", TOKEN, &UserUpdate { role: Some(ProjectRole::Viewer), ..Default::default() }).await;
    assert!(code.is_success(), "{body}");
    state.server.lock().unwrap().sessions.close_user("anna");
    held.go();
    let (first, second) = (first.await.unwrap(), second.await.unwrap());
    assert_eq!(first.0, StatusCode::OK, "{}", first.1);
    assert!(second.0.is_client_error(), "{} {}", second.0, second.1);
    let server = state.server.lock().unwrap();
    let entry = server.store.get("X").unwrap();
    assert_eq!((entry.revision, entry.project.pages[0].description.as_str(), entry.project.pages[1].description.as_str()), (2, "Saved", opened[1].snapshot.project.pages[1].description.as_str()));
}

/// A browser or a proxy gives up on a save that takes long: the editor sends it again, with the revision it knows.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_save_sent_again_after_its_answer_was_lost_is_no_conflict() {
    let (dir, state, app, x, _) = two_projects("again").await;
    let page = Target::Page(x.snapshot.project.pages[0].id);
    let mut save = page_save(&x, 0, "Mine");
    // The page is free again after the save, so nothing but its content tells whose change it is.
    save.release = vec![page];
    for strict in [false, true] {
        save.strict = strict;
        let mut held = hold(&state, crate::store::writing::Point::Before);
        if !strict {
            let first = put_save(&app, "X", save.clone());
            held.there().await;
            first.abort();
        }
        let again = put_save(&app, "X", save.clone());
        held.go();
        let (code, body) = again.await.unwrap();
        assert_eq!(code, StatusCode::OK, "{body}");
        let snapshot: Snapshot = serde_json::from_str(&body).unwrap();
        assert!(snapshot.ignored.is_empty() && snapshot.revision == 2, "{strict}: {:?}", snapshot.ignored);
    }
    // Another change of the page since is a conflict as before.
    let ben: Opened = ok(&app, "POST", "/api/v1/projects/X/open", &OpenRequest { user: "ben".into() }).await;
    let mut theirs = page_save(&ben, 0, "Theirs");
    theirs.release = vec![page];
    assert_eq!(put_save(&app, "X", theirs).await.unwrap().0, StatusCode::OK);
    assert_eq!(put_save(&app, "X", save).await.unwrap().0, StatusCode::CONFLICT);
    assert_eq!(both_states(&state, &dir, "X")[1].1[0], "Theirs");
    let _ = std::fs::remove_dir_all(dir);
}

/// The page a lost save added is changed before the save is sent again: the change is stored or left out with a word.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_change_of_a_new_page_after_a_lost_answer_is_not_lost() {
    for (strict, released) in [(false, true), (false, false), (true, true), (true, false)] {
        let (dir, state, app, x, _) = two_projects(&format!("new-page-{strict}-{released}")).await;
        let mut save = page_save(&x, 0, "Mine");
        save.project = x.snapshot.project.clone();
        let id = save.project.new_id();
        save.project.pages.push(Page::new(id, "9", "New", PageKind::Schematic));
        save.strict = strict;
        save.release = if released { vec![Target::Project] } else { Vec::new() };
        assert_eq!(put_save(&app, "X", save.clone()).await.unwrap().0, StatusCode::OK);
        // The same again is no conflict.
        let (code, body) = put_save(&app, "X", save.clone()).await.unwrap();
        assert_eq!(code, StatusCode::OK, "{body}");
        assert!(serde_json::from_str::<Snapshot>(&body).unwrap().ignored.is_empty());
        save.project.pages.last_mut().unwrap().description = "Edited".into();
        let (code, body) = put_save(&app, "X", save.clone()).await.unwrap();
        let stored = state.server.lock().unwrap().store.get("X").unwrap().project.pages.last().unwrap().description.clone();
        let told = if strict { code == StatusCode::CONFLICT } else { serde_json::from_str::<Snapshot>(&body).unwrap().ignored == [Target::Project] };
        assert!(told && stored == "New", "strict {strict}, released {released}: {code} {stored}");
        // Based on what is stored now it goes.
        save.base_revision = 2;
        assert_eq!(put_save(&app, "X", save).await.unwrap().0, StatusCode::OK);
        assert_eq!(both_states(&state, &dir, "X")[1].1.last().unwrap(), "Edited");
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_change_of_a_page_another_user_deleted_is_left_out_with_a_word() {
    let (dir, state, app, x, _) = two_projects("deleted-page").await;
    let ben: Opened = ok(&app, "POST", "/api/v1/projects/X/open", &OpenRequest { user: "ben".into() }).await;
    let last = ben.snapshot.project.pages.len() - 1;
    let mut without = page_save(&x, 0, "Anna");
    without.project.pages.pop();
    without.release = vec![Target::Project];
    assert_eq!(put_save(&app, "X", without).await.unwrap().0, StatusCode::OK);
    let mut save = page_save(&ben, last, "Ben");
    assert_eq!(put_save(&app, "X", save.clone()).await.unwrap().0, StatusCode::CONFLICT);
    save.strict = false;
    let saved: Snapshot = ok(&app, "PUT", "/api/v1/projects/X", &save).await;
    assert_eq!(saved.ignored, [Target::Page(ben.snapshot.project.pages[last].id)]);
    assert_eq!(both_states(&state, &dir, "X")[1].1.len(), last);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_save_whose_session_ends_while_it_is_compared_is_refused() {
    let (dir, state, app, x, _) = two_projects("ended").await;
    // Every target is locked before: the save itself asks for no lock.
    let lock = LockRequest { session: x.session.clone(), targets: vec![Target::Page(x.snapshot.project.pages[0].id)] };
    let _: Status = ok(&app, "POST", "/api/v1/projects/X/lock", &lock).await;
    let mut held = hold(&state, crate::store::writing::Point::Compared);
    let save = put_save(&app, "X", page_save(&x, 0, "Lost"));
    held.there().await;
    state.server.lock().unwrap().sessions.close("X", &x.session).unwrap();
    held.go();
    let (code, body) = save.await.unwrap();
    assert_eq!(code, StatusCode::GONE, "{body}");
    assert_eq!(both_states(&state, &dir, "X")[1].0, 1);
    let _ = std::fs::remove_dir_all(dir);
}

/// A save that deleted a page lost its answer; its user takes the deletion back and changes the page.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_change_of_a_page_a_lost_save_deleted_is_told() {
    for strict in [false, true] {
        let (dir, state, app, x, _) = two_projects(&format!("deleted-again-{strict}")).await;
        let last = x.snapshot.project.pages.len() - 1;
        let page = Target::Page(x.snapshot.project.pages[last].id);
        let lock = LockRequest { session: x.session.clone(), targets: vec![page, Target::Project] };
        let _: Status = ok(&app, "POST", "/api/v1/projects/X/lock", &lock).await;
        let mut without = page_save(&x, 0, "First");
        without.project.pages.pop();
        without.release = vec![Target::Project];
        assert_eq!(put_save(&app, "X", without).await.unwrap().0, StatusCode::OK);
        // The page is locked still, and another change of the same save has a place.
        let mut save = page_save(&x, last, "Back");
        save.project.pages[0].description = "Second".into();
        save.strict = strict;
        let _: Status = ok(&app, "POST", "/api/v1/projects/X/lock", &LockRequest { session: x.session.clone(), targets: vec![Target::Page(x.snapshot.project.pages[0].id)] }).await;
        let (code, body) = put_save(&app, "X", save).await.unwrap();
        if strict {
            assert_eq!(code, StatusCode::CONFLICT, "{body}");
        } else {
            assert_eq!(serde_json::from_str::<Snapshot>(&body).unwrap().ignored, [page], "{code}");
        }
        assert_eq!(both_states(&state, &dir, "X")[1].1[0], if strict { "First" } else { "Second" });
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// What a user limited to a working section may not change beside the content is set back: no conflict, or the automatic save
/// would send it for ever.
#[tokio::test]
async fn a_save_of_what_the_rights_on_a_section_set_back_is_made() {
    let app = app(Some(TOKEN));
    let sue = &sign_in(&app, &[("sue", None, &["crew"])]).await[0];
    let mut project = two_pages();
    project.pages[0].location = "A1".into();
    project.forms.view_defs.push(openecraft_core::forms::ViewDef { name: "Cabinet A".into(), filter: "page.location = \"A1\"".into(), working_section: true, ..Default::default() });
    let (s, text) = with(&app, "POST", "/api/v1/projects", TOKEN, &CreateRequest { name: "Plant 1".into(), user: "admin".into(), project }).await;
    assert!(s.is_success(), "{text}");
    let grant = |role: &str, scope: &str| Grant::new(Subject::User("sue".into()), role, scope);
    let policy = Policy::<ProjectRight> { grants: vec![grant("viewer", "Plant 1"), grant("editor", "Plant 1/Cabinet A")], ..Default::default() };
    assert!(with(&app, "PUT", "/api/v1/access", TOKEN, &policy).await.0.is_success());
    let path = "/api/v1/projects/Plant%201";
    let opened: Opened = serde_json::from_str(&with(&app, "POST", &format!("{path}/open"), sue, &OpenRequest::default()).await.1).unwrap();
    let mut project = opened.snapshot.project.clone();
    project.standards.ids.entry("IEC".into()).or_default().entry("part".into()).or_default().insert("P1".into(), "an-id-of-this-client".into());
    assert_eq!(changes(&opened.snapshot.project, &project), [Target::Project].into());
    let save = SaveRequest { session: opened.session.clone(), project, base_revision: opened.snapshot.revision, ..Default::default() };
    for _ in 0..2 {
        let (s, text) = with(&app, "PUT", path, sue, &save).await;
        assert_eq!(s, StatusCode::OK, "{text}");
        assert_eq!(serde_json::from_str::<Snapshot>(&text).unwrap().revision, opened.snapshot.revision);
    }
}

/// Something in the data directory that is no project of the server takes the name: said as a taken name, not as a fault.
#[tokio::test]
async fn a_name_the_data_directory_has_already_is_a_conflict() {
    let dir = std::env::temp_dir().join(format!("openecraft-project-server-occupied-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let app = app_of(Store::open(&dir).unwrap(), None, true);
    std::fs::write(dir.join("Plant"), "a file").unwrap();
    let req = CreateRequest { name: "Plant".into(), user: "ben".into(), project: Project::default() };
    let (status, text) = call(&app, "POST", "/api/v1/projects", None, serde_json::to_string(&req).unwrap()).await;
    let answer: ApiError = serde_json::from_str(&text).unwrap();
    assert_eq!((status, answer.code.as_deref()), (StatusCode::CONFLICT, Some(openecraft_parts::api::error_codes::NAME_CONFLICT)), "{text}");
    assert!(answer.error.contains("something named 'Plant'"), "{text}");
    assert_eq!(std::fs::read_to_string(dir.join("Plant")).unwrap(), "a file");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn users_are_imported_from_a_table_together_or_not_at_all() {
    let app = app(Some(TOKEN));
    let anna = sign_in(&app, &[("anna", Some(ProjectRole::Editor), &["Site"])]).await.remove(0);
    let import = |csv: &str, apply| UserImport { csv: csv.into(), apply };
    let users = || async { serde_json::from_str::<Vec<ProjectUser>>(&with(&app, "GET", "/api/v1/users", TOKEN, &()).await.1).unwrap() };
    let csv = "name;role;groups;full_name;phone;password\nanna;;;Anna Berg;123;other-password\nben;viewer;Planning|Site;Ben Roth;;ben-password\n";
    // Only administrators, and a look changes nothing.
    assert_eq!(with(&app, "POST", "/api/v1/users", &anna, &import(csv, true)).await.0, StatusCode::FORBIDDEN);
    let look: UserImportResult = serde_json::from_str(&with(&app, "POST", "/api/v1/users", TOKEN, &import(csv, false)).await.1).unwrap();
    assert_eq!(look.users.iter().map(|u| (u.row, u.outcome)).collect::<Vec<_>>(), [(2, Outcome::Changed), (3, Outcome::New)]);
    assert!(!look.applied && users().await.len() == 1);
    // A refused row (no password for a new local user, an unknown directory) keeps the whole table out.
    let bad = format!("{csv}carl;viewer;;;;\n");
    let refused: UserImportResult = serde_json::from_str(&with(&app, "POST", "/api/v1/users", TOKEN, &import(&bad, true)).await.1).unwrap();
    assert!(!refused.applied && refused.users[2].outcome == Outcome::Refused && refused.users[2].error.contains("password"), "{refused:?}");
    assert!(users().await.len() == 1 && users().await[0].profile.is_empty());
    let unknown: UserImportResult = serde_json::from_str(&with(&app, "POST", "/api/v1/users", TOKEN, &import("name;provider\ndora;corp\n", true)).await.1).unwrap();
    assert!(unknown.users[0].error.contains("corp"), "{unknown:?}");

    let (s, text) = with(&app, "POST", "/api/v1/users", TOKEN, &import(csv, true)).await;
    assert!(s.is_success() && serde_json::from_str::<UserImportResult>(&text).unwrap().applied, "{text}");
    let all = users().await;
    let ben = all.iter().find(|u| u.name == "ben").unwrap();
    assert_eq!((ben.role, ben.groups.join(" ")), (Some(ProjectRole::Viewer), "Planning Site".to_string()));
    let kept = all.iter().find(|u| u.name == "anna").unwrap();
    assert_eq!((kept.role, kept.groups.join(" "), kept.profile.phone.as_str()), (Some(ProjectRole::Editor), "Site".to_string(), "123"));
    // Anna is still signed in with her own password; her session comes with her profile.
    let (s, text) = with(&app, "POST", "/api/v1/projects", &anna, &CreateRequest { name: "Plant 1".into(), user: String::new(), project: two_pages() }).await;
    assert_eq!(s, StatusCode::CREATED, "{text}");
    let (_, text) = with(&app, "GET", "/api/v1/sessions", TOKEN, &()).await;
    assert_eq!(serde_json::from_str::<SessionList>(&text).unwrap().active[0].profile.full_name, "Anna Berg");
}

#[test]
fn a_user_of_a_directory_is_imported_without_a_password() {
    let mut server = Server { store: Store::in_memory(), sessions: Sessions::default(), users: Users::default(), access: AccessFile::in_memory(Default::default()), throttle: Throttle::default(), views: Views::default() };
    server.users.set_admin("root", "root-password").unwrap();
    server.access.config.directories.push(openecraft_auth::Directory { id: "corp".into(), ..Default::default() });
    let change = |name: &str, password: Option<&str>, provider: &str| {
        let c = AccountChange::of(name, UserUpdate { password: password.map(String::from), role: Some(ProjectRole::Viewer), ..Default::default() }).ok().unwrap();
        AccountChange { provider: Some(provider.into()), ..c }
    };
    let user = server.change_account(&None, change("dora", None, "CORP")).ok().unwrap();
    assert_eq!((user.provider.as_str(), user.role), ("corp", Some(ProjectRole::Viewer)));
    assert!(server.change_account(&None, change("emil", Some("long-password"), "corp")).is_err(), "the directory keeps the password");
    assert!(server.change_account(&None, change("root", None, "corp")).is_err(), "a local account is none of the directory");
}

#[tokio::test]
async fn users_change_how_to_reach_them_and_administrators_see_their_projects() {
    let app = app(Some(TOKEN));
    let anna = sign_in(&app, &[("anna", Some(ProjectRole::Editor), &[])]).await.remove(0);
    let named = UserUpdate { role: Some(ProjectRole::Editor), projects: vec!["Plant*".into()], profile: Some(Profile { full_name: "Anna Berg".into(), phone: "1".into(), ..Default::default() }), ..Default::default() };
    assert!(with(&app, "PUT", "/api/v1/users/anna", TOKEN, &named).await.0.is_success());
    for name in ["Plant 1", "Secret"] {
        let (s, text) = with(&app, "POST", "/api/v1/projects", TOKEN, &CreateRequest { name: name.into(), user: "office".into(), project: two_pages() }).await;
        assert_eq!(s, StatusCode::CREATED, "{text}");
    }

    let contact = Contact { phone: " 22 ".into(), email: "anna@example.com".into() };
    let (s, text) = with(&app, "PUT", "/api/v1/session/contact", &anna, &contact).await;
    assert!(s.is_success(), "{text}");
    let user: ProjectUser = serde_json::from_str(&text).unwrap();
    assert_eq!(user.profile, Profile { full_name: "Anna Berg".into(), code: String::new(), phone: "22".into(), email: "anna@example.com".into() });
    assert_eq!((user.role, user.projects), (named.role, named.projects), "nothing else of the account");
    assert_eq!(with(&app, "PUT", "/api/v1/session/contact", &anna, &Contact { phone: "1\n2".into(), ..Default::default() }).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(with(&app, "PUT", "/api/v1/session/contact", TOKEN, &contact).await.0, StatusCode::UNAUTHORIZED, "the server token is no user");

    let (_, text) = with(&app, "GET", "/api/v1/users/Anna/projects", TOKEN, &()).await;
    let list: Vec<UserProject> = serde_json::from_str(&text).unwrap();
    assert_eq!(list.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Plant 1"]);
    assert!(list[0].rights.contains(&ProjectRight::EditPages) && !list[0].rights.contains(&ProjectRight::Administer));
    assert_eq!(with(&app, "GET", "/api/v1/users/anna/projects", &anna, &()).await.0, StatusCode::FORBIDDEN);
    assert_eq!(with(&app, "GET", "/api/v1/users/nobody/projects", TOKEN, &()).await.0, StatusCode::NOT_FOUND);
}
