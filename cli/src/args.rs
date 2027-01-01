//! Command line arguments: `openecraft-cli [options] <command> [--<parameter> <value>]…`.
//! The options may stand anywhere; everything else is a parameter of the command. After
//! the command, a parameter of the command wins over an option of the same name
//! (`parts_connect --token`, `vault_download --version`), see [`parse_for`].

use openecraft_core::params::{cli_words, CliWord};
use openecraft_i18n::tr_fmt;

#[derive(Debug, Default, PartialEq)]
pub struct Options {
    pub project: Option<String>,
    pub server: Option<String>,
    pub token: Option<String>,
    pub lang: Option<String>,
    /// Folder of external plugins.
    pub plugins: Option<String>,
    /// Folder of the project templates of the user.
    pub templates: Option<String>,
    /// `--parts_database`: the parts folder or JSON parts database whose manufacturers the commands use.
    pub parts_database: Option<String>,
    /// The author of the revision lines of library items and of the history lines (`--author`).
    pub author: Option<String>,
    /// All parameters as one JSON object (`--json '{…}'`).
    pub json: Option<String>,
    /// `--as-role viewer|reviewer|editor|manager|admin`: the commands run with the rights of that role (roadmap 4.11).
    pub role: Option<String>,
    /// `--project-server <url>`: `--project` names a shared project of this project server.
    pub project_server: Option<String>,
    /// `--project-token <token>`: the token of the project server.
    pub project_token: Option<String>,
    /// `--trust <code>`: the certificate with this code is trusted (pinned) for the servers named beside it.
    pub trust: Option<String>,
    /// `--upgrade`: a project of an older file format may be written over.
    pub upgrade: bool,
    /// `--overwrite_changed`: a project file another program changed is written over.
    pub overwrite_changed: bool,
    pub help: bool,
    /// `--version` / `-V`.
    pub version: bool,
}

#[derive(Debug, Default, PartialEq)]
pub struct Invocation {
    pub command: Option<String>,
    /// Further words after the command (`help <command>`).
    pub words: Vec<String>,
    pub options: Options,
    /// `--name value` pairs in their order; `None` for a flag without value.
    pub params: Vec<(String, Option<String>)>,
}

pub fn parse(argv: &[String]) -> Result<Invocation, String> {
    parse_for(argv, &[])
}

/// The options a command may have a parameter of the same name for: `parts_connect
/// --token`, `vault_download --version`, `import_pdf_comments --author`, `save_project --upgrade`,
/// `save_project --overwrite_changed`. No other option gives way to a command, so a
/// plugin command cannot take `--project` or `--lang` away from the command line.
const SHARED_NAMES: [&str; 5] = ["token", "version", "author", "upgrade", "overwrite_changed"];

/// Like [`parse`], for a command whose parameters are `command_params`: after the
/// command word, `--token` and `--version` are parameters of the command when it has
/// one of that name (`parts_connect --token <t>` connects with `t`; before the command,
/// `--token <t>` stays the token of the parts server). The flag `--version` takes the
/// next word as its value there (`--version <id>`), unless that word is an option
/// itself (`--version -h` asks for help).
pub fn parse_for(argv: &[String], command_params: &[&str]) -> Result<Invocation, String> {
    let mut inv = Invocation::default();
    let mut words = cli_words(argv, &["help", "version", "upgrade", "overwrite_changed", "overwrite-changed"], &["p"]).into_iter().peekable();
    while let Some(word) = words.next() {
        if inv.command.is_some() {
            if let CliWord::Pair(name, value) = &word {
                let param = name.replace('-', "_");
                if SHARED_NAMES.contains(&param.as_str()) && command_params.contains(&param.as_str()) {
                    let value = match value {
                        None if matches!(words.peek(), Some(CliWord::Plain(next)) if !next.starts_with('-')) => match words.next() {
                            Some(CliWord::Plain(next)) => Some(next),
                            _ => None,
                        },
                        v => v.clone(),
                    };
                    inv.params.push((param, value));
                    continue;
                }
            }
        }
        let (name, value) = match word {
            CliWord::Plain(arg) if arg == "-h" => ("help".to_string(), None),
            CliWord::Plain(arg) if arg == "-V" => ("version".to_string(), None),
            CliWord::Plain(arg) => {
                if inv.command.is_none() {
                    inv.command = Some(arg);
                } else {
                    inv.words.push(arg);
                }
                continue;
            }
            CliWord::Pair(name, value) => (name, value),
        };
        let option = match name.as_str() {
            "help" => {
                inv.options.help = true;
                continue;
            }
            "version" => {
                inv.options.version = true;
                continue;
            }
            "upgrade" => {
                inv.options.upgrade = value.as_deref() != Some("false");
                continue;
            }
            "overwrite_changed" | "overwrite-changed" => {
                inv.options.overwrite_changed = value.as_deref() != Some("false");
                continue;
            }
            "p" | "project" => &mut inv.options.project,
            "server" => &mut inv.options.server,
            "token" => &mut inv.options.token,
            "lang" => &mut inv.options.lang,
            "plugins" => &mut inv.options.plugins,
            "templates" => &mut inv.options.templates,
            "parts_database" | "parts-database" => &mut inv.options.parts_database,
            "author" => &mut inv.options.author,
            "json" => &mut inv.options.json,
            "project-server" => &mut inv.options.project_server,
            "project-token" => &mut inv.options.project_token,
            "trust" => &mut inv.options.trust,
            "as-role" | "as_role" => &mut inv.options.role,
            _ => {
                inv.params.push((name.replace('-', "_"), value));
                continue;
            }
        };
        // `-p` is short for `--project`.
        let long = if name == "p" { "project" } else { name.as_str() };
        *option = Some(value.ok_or_else(|| tr_fmt!("Missing value for --{}", long))?);
    }
    Ok(inv)
}

/// Takes the device keys of the hosts the user confirmed although the keys met warn of them
/// (`--confirm-host <key>`, the variable `OPENECRAFT_CONFIRM_HOST`) out of the arguments.
pub fn confirm_hosts(mut argv: Vec<String>) -> Vec<String> {
    let confirm = |key: &str| {
        if !openecraft_core::store::share::peer::confirm_host_key(key) {
            eprintln!("{}", tr_fmt!("{} is not the key of a host: 64 hexadecimal digits, as the host's program shows it", key));
        }
    };
    if let Ok(key) = std::env::var("OPENECRAFT_CONFIRM_HOST") {
        confirm(&key);
    }
    while let Some(i) = argv.iter().position(|a| a == "--confirm-host") {
        argv.remove(i);
        // Without a key the user is told, too.
        let key = if i < argv.len() { argv.remove(i) } else { String::new() };
        confirm(&key);
    }
    argv
}

#[cfg(test)]
mod tests;
