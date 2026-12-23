use super::*;

fn args(cli: &[&str]) -> Args {
    Args::try_parse_from(std::iter::once("openecraft-project-server").chain(cli.iter().copied())).unwrap()
}

fn file(text: &str) -> File {
    server_config::parse(text).unwrap()
}

#[test]
fn without_options_the_defaults_apply() {
    let s = Settings::merge(args(&["--token", "", "--admin-user", " "]), File::default());
    assert_eq!(s.bind, SocketAddr::from(([127, 0, 0, 1], DEFAULT_PORT)));
    assert_eq!(s.data, PathBuf::from("projects"));
    assert_eq!(s.access, PathBuf::from("projects").join("access.json"));
    assert_eq!((s.token, s.admin_user), (None, None), "empty values are no values");
}

#[test]
fn the_file_sets_what_the_command_line_leaves_open() {
    let f = file("bind = \"0.0.0.0:9001\"\ndata = \"/srv/projects\"\ntoken = \"secret\"\nadmin_user = \"admin\"\n");
    let s = Settings::merge(args(&["--token", "other"]), f);
    assert_eq!(s.bind, "0.0.0.0:9001".parse().unwrap());
    assert_eq!(s.data, PathBuf::from("/srv/projects"));
    assert_eq!(s.access, PathBuf::from("/srv/projects").join("access.json"));
    assert_eq!(s.token.as_deref(), Some("other"), "the command line wins");
    assert_eq!(s.admin_user.as_deref(), Some("admin"));
}

#[test]
fn paths_in_the_file_are_relative_to_it() {
    let dir = std::env::temp_dir().join(format!("openecraft-project-settings-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let config = dir.join("project-server.toml");
    std::fs::write(&config, "data = \"projects\"\naccess = \"etc/access.json\"\n").unwrap();
    let s = Settings::new(args(&["--config", config.to_str().unwrap()])).unwrap();
    assert_eq!(s.data, dir.join("projects"));
    assert_eq!(s.access, dir.join("etc/access.json"));
    std::fs::write(&config, "port = 8091\n").unwrap();
    assert!(Settings::new(args(&["--config", config.to_str().unwrap()])).unwrap_err().contains("port"), "unknown keys are refused");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn the_example_configuration_is_valid() {
    let f = file(include_str!("../../project-server.example.toml"));
    assert!(f.bind.is_some() && f.data.is_some());
}

#[test]
fn the_admin_user_can_come_from_the_environment() {
    use clap::CommandFactory;
    let command = Args::command();
    let arg = command.get_arguments().find(|a| a.get_id() == "admin_user").unwrap();
    assert_eq!(arg.get_env(), Some(std::ffi::OsStr::new("OPENECRAFT_PROJECT_ADMIN_USER")));
    let s = Settings::merge(args(&["--admin-user", " "]), File::default());
    assert_eq!(s.admin_user, None, "an empty name is no administrator");
}

#[test]
fn the_web_page_is_switched_on_by_option_or_file() {
    assert!(!Settings::merge(args(&[]), File::default()).web, "off by default");
    assert!(Settings::merge(args(&["--web"]), File::default()).web);
    assert!(Settings::merge(args(&["--web", "yes"]), File::default()).web);
    assert!(Settings::merge(args(&[]), file("web = true
")).web);
    assert!(!Settings::merge(args(&["--web", "false"]), file("web = true
")).web, "the command line wins");
}

#[test]
fn the_file_holds_the_legal_notice_of_the_operator() {
    let f = file("[legal]\nname = \"ACME GmbH\"\naddress = \"Street 1 | 12345 City\"\nprivacy = \"Hosted by ACME\"\n");
    let s = Settings::merge(args(&[]), f);
    assert!(s.legal.shown());
    assert_eq!(s.legal.lines("address"), ["Street 1", "12345 City"]);
    assert_eq!(s.legal.field("privacy"), "Hosted by ACME");
    assert!(!Settings::merge(args(&[]), File::default()).legal.shown());
    assert!(server_config::parse::<File>("[legal]\nnmae = \"x\"\n").is_err(), "a misspelt field is refused");
}

#[test]
fn the_base_path_comes_from_the_options_or_the_file() {
    assert_eq!(Settings::checked(args(&[]), File::default()).unwrap().base_path, None);
    assert_eq!(Settings::checked(args(&[]), file("base_path = \"/projects/\"
")).unwrap().base_path.as_deref(), Some("/projects"));
    assert_eq!(Settings::checked(args(&["--base-path", "/oec"]), file("base_path = \"/projects\"
")).unwrap().base_path.as_deref(), Some("/oec"));
    assert!(Settings::checked(args(&["--base-path", "a b"]), File::default()).is_err());
}

#[test]
fn trusted_proxies_come_from_the_options_or_the_file() {
    let local = || vec![IpAddr::from([127, 0, 0, 1])];
    assert!(Settings::merge(args(&[]), File::default()).trusted_proxies.is_empty());
    assert_eq!(Settings::merge(args(&[]), file("trusted_proxies = [\"127.0.0.1\"]
")).trusted_proxies, local());
    assert_eq!(Settings::merge(args(&["--trusted-proxy", "127.0.0.1"]), file("trusted_proxies = [\"10.0.0.1\"]
")).trusted_proxies, local());
}

#[test]
fn https_comes_from_the_options_or_the_file() {
    let s = Settings::checked(args(&[]), File::default()).unwrap();
    assert_eq!(s.tls, None, "plain HTTP without a TLS option");
    let s = Settings::checked(args(&["--tls-self-signed"]), File::default()).unwrap();
    assert_eq!(s.tls, Some(tls::Source::SelfSigned(PathBuf::from("projects").join(".tls"))));
    assert!(!openecraft_core::collab::stored_name(TLS_FOLDER), "no project takes the folder");
    let f = file("tls_cert = \"/etc/oec/cert.pem\"\ntls_key = \"/etc/oec/key.pem\"\n");
    let s = Settings::checked(args(&[]), f).unwrap();
    assert_eq!(s.tls, Some(tls::Source::Files { cert: "/etc/oec/cert.pem".into(), key: "/etc/oec/key.pem".into() }));
    let f = file("tls_self_signed = true\n");
    assert_eq!(Settings::checked(args(&["--tls-self-signed", "false"]), f).unwrap().tls, None, "the command line wins");
    assert!(Settings::checked(args(&["--tls-cert", "cert.pem"]), File::default()).unwrap_err().contains("--tls-key"));
}
