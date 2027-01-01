//! Settings of the project check: switch checks off, change the level of a kind of
//! message, accept single messages as checked. The command line's `check` shows the
//! codes and fingerprints these commands take, `list_checks` the checks. The checks and levels
//! are those of the check scheme the project uses ([`schemes`]).

use crate::params::{optional, param, Args, Kind};
use crate::{Ctx, Info, Plugin, Registry};
use super::{add_ctx_commands, info, CtxSpec};
use openecraft_core::model::checks::{Accepted, AgentPolicy, CheckType, Level, Suggestion};
use openecraft_core::model::Project;
use openecraft_i18n::{tr_const, tr_fmt};
use serde_json::{json, Value};

pub struct CheckSettings;

impl Plugin for CheckSettings {
    fn info(&self) -> Info {
        info("check_settings", tr_const!("Check settings"), tr_const!("Switch checks off, change message levels, accept messages as checked"))
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        add_ctx_commands(reg, CTX_COMMANDS)?;
        add_ctx_commands(reg, schemes::CTX_COMMANDS)
    }
}

/// The commands of the area, run through a [`Ctx`]: those that read take `ctx.project()`, the
/// others change the project as typed ops.
pub static CTX_COMMANDS: &[CtxSpec] = &[
    CtxSpec {
        name: "check_settings",
        help: tr_const!("Shows the settings of the project check: checks switched off, changed message levels and accepted messages"),
        params: &[],
        run: |c, a| show(c.project(), a),
    },
    CtxSpec {
        name: "set_check",
        help: tr_const!("Switches a check on or off, sets the level of its messages or its category in the check scheme the project uses (names as shown by list_checks)"),
        params: &[
            param("name", Kind::Str, tr_const!("Name of the check")),
            optional("enabled", Kind::Bool, tr_const!("Run the check")),
            optional("severity", Kind::Str, tr_const!("Level of all its messages: error, warning, info, off, or default for their own")),
            optional("category", Kind::Str, tr_const!("Category the message list groups its messages by (empty: none)")),
        ],
        run: set_check,
    },
    CtxSpec {
        name: "set_message_level",
        help: tr_const!("Changes the level of a kind of message (code as shown by check)"),
        params: &[
            param("code", Kind::Str, tr_const!("Message code, e.g. wires.3f9a1c")),
            param("level", Kind::Str, tr_const!("error, warning, info, off, or default to take the change back")),
        ],
        run: set_level,
    },
    CtxSpec {
        name: "set_message_type",
        help: tr_const!("Sets when a kind of message or the messages of a check are looked for in the check scheme the project uses; an edit that makes a message set to prevent is refused"),
        params: &[
            param("code", Kind::Str, tr_const!("Message code, e.g. wires.3f9a1c, or the name of a check")),
            param("type", Kind::Str, tr_const!("none, offline, online, prevent, module, or default to take the change back")),
        ],
        run: set_type,
    },
    CtxSpec {
        name: "accept_message",
        help: tr_const!("Accepts a message as checked, so that it is no longer counted until it changes"),
        params: &[
            param("fingerprint", Kind::Str, tr_const!("Fingerprint of the message as shown by check")),
            optional("accept", Kind::Bool, tr_const!("false takes the acceptance back (default true)")),
            optional("message", Kind::Str, tr_const!("The message text, kept for the list of accepted messages")),
            optional("note", Kind::Str, tr_const!("Why the message is accepted")),
            optional("user", Kind::Str, tr_const!("Who accepted it")),
            optional("date", Kind::Str, tr_const!("Date of the acceptance")),
            optional("content", Kind::Str, tr_const!("What the message says as shown by check (content): with reopen_changed_messages the message comes back when it says something else")),
        ],
        run: accept,
    },
    CtxSpec {
        name: "reopen_changed_messages",
        help: tr_const!("Sets whether an accepted message comes back as open when its text changes (a device or pin renamed, a value changed) instead of staying accepted while its check finds it about the same objects"),
        params: &[optional("enabled", Kind::Bool, tr_const!("Accepted messages come back when their text changes (default true)"))],
        run: reopen_changed,
    },
    CtxSpec {
        name: "set_agent_check_policy",
        help: tr_const!("Sets what programs, scripts and AI agents may change of the check settings; only a person sets it. Every change they make is recorded (check_settings: agent_changes)"),
        params: &[param("policy", Kind::Str, tr_const!("all: every change, recorded; suggest_safety: only suggestions for the safety checks, lower required performance levels and the rule sets; none: only suggestions"))],
        run: set_policy,
    },
    CtxSpec {
        name: "suggest_check_change",
        help: tr_const!("Suggests a change of the check settings or the acceptance of a message, which a person confirms in the check settings: for what a program may not do itself"),
        params: &[
            param("command", Kind::Str, tr_const!("accept_message, reopen_changed_messages, set_check, set_message_level, set_message_type, use_check_scheme, set_check_scheme_trades, delete_check_scheme, use_workflow_bundle, rule_sets or safety_functions")),
            param("args", Kind::Object, tr_const!("Parameters of the command")),
            optional("reason", Kind::Str, tr_const!("Why it is suggested")),
        ],
        run: suggest,
    },
    CtxSpec {
        name: "decide_check_suggestion",
        help: tr_const!("Confirms a suggested change of the check settings, which is then made, or dismisses it (check_settings: suggestions)"),
        params: &[
            param("id", Kind::Int, tr_const!("Number of the suggestion")),
            param("confirm", Kind::Bool, tr_const!("true makes the change, false dismisses it")),
            optional("user", Kind::Str, tr_const!("Who confirms it")),
            optional("date", Kind::Str, tr_const!("Date of the confirmation")),
        ],
        run: decide,
    },
];

/// The commands [`suggest`] takes, with their tables.
fn suggestible(name: &str) -> Option<&'static CtxSpec> {
    let known = matches!(name, "accept_message" | "reopen_changed_messages" | "set_check" | "set_message_level" | "set_message_type" | "use_check_scheme" | "set_check_scheme_trades" | "delete_check_scheme" | "use_workflow_bundle" | "rule_sets" | "safety_functions");
    CTX_COMMANDS.iter().chain(schemes::CTX_COMMANDS).chain(super::workflow_bundles::CTX_COMMANDS).chain(super::electrical::CTX_COMMANDS).find(|c| known && c.name == name)
}

fn set_policy(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let key = a.req("policy").trim().to_ascii_lowercase();
    let policy = AgentPolicy::ALL.into_iter().find(|p| p.key() == key).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown setting: {} (all, suggest_safety or none)", key)))?;
    ctx.edit(|prj| {
        prj.check_settings.agents = policy;
        show(prj, a)
    })
}

fn suggest(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let command = a.req("command").trim().to_string();
    let spec = suggestible(&command).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("{} is no command that can be suggested", command)))?;
    let mut args = a.value("args").and_then(Value::as_object).cloned().unwrap_or_default();
    crate::params::check(spec.params, &args)?;
    if command == "accept_message" {
        as_found(ctx.project(), &mut args)?;
    }
    // Tried on a copy: what would fail when it is confirmed is told now.
    (spec.run)(&mut Ctx::new(&mut ctx.project().clone()), &Args(&args))?;
    ctx.edit(|prj| {
        let suggestions = &mut prj.check_settings.suggestions;
        if !suggestions.iter().any(|s| s.command == command && s.args == args) {
            let id = openecraft_core::signoff::fresh_id();
            // Who and when is written by the gate (`signoff::settle`), not by the program.
            suggestions.push(Suggestion { id, command, args, reason: a.str("reason").unwrap_or_default().trim().to_string(), ..Default::default() });
        }
        show(prj, a)
    })
}

/// Puts what the finding says now into the arguments of `accept_message`; refused for one the project does not have, or
/// one of the check of a plugin, which only the Messages pane shows.
fn as_found(prj: &Project, args: &mut serde_json::Map<String, Value>) -> Result<(), String> {
    let key = args.get("fingerprint").and_then(Value::as_str).unwrap_or_default().trim().to_string();
    let found = crate::host::finding_of(&openecraft_analysis::checks::builtin(), prj, &key);
    let issue = found.ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("The project has no finding {} now: check it again", key)))?;
    args.insert("message".into(), issue.message().into());
    args.insert("content".into(), issue.content_key().into());
    Ok(())
}

fn decide(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let id = a.int("id").and_then(|id| u64::try_from(id).ok()).unwrap_or_default();
    let found = ctx.project().check_settings.suggestions.iter().find(|s| s.id == id).cloned();
    let s = found.ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No suggestion {}", id)))?;
    if a.flag("confirm") {
        let spec = suggestible(&s.command).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("{} is no command that can be suggested", s.command)))?;
        let mut args = s.args.clone();
        if s.command == "accept_message" {
            // The finding as it is now, and who confirms it: not what the program wrote.
            as_found(ctx.project(), &mut args)?;
            for key in ["user", "date"] {
                args.insert(key.into(), a.str(key).unwrap_or_default().into());
            }
            if args.get("note").and_then(Value::as_str).unwrap_or_default().is_empty() {
                args.insert("note".into(), s.reason.clone().into());
            }
        }
        crate::params::check(spec.params, &args)?;
        (spec.run)(ctx, &Args(&args))?;
    }
    ctx.edit(|prj| {
        prj.check_settings.suggestions.retain(|x| x.id != id);
        show(prj, a)
    })
}

/// The answer of a command that tells the check settings, as they are once the gate of the sign-offs wrote who signed and
/// what was recorded.
pub(crate) fn settled(prj: &Project, answer: Value) -> Value {
    if ["accepted", "agent_changes"].iter().all(|k| answer.get(k).is_some()) { show(prj, &Args(&Default::default())).unwrap_or(answer) } else { answer }
}

fn show(prj: &Project, _: &Args) -> Result<Value, String> {
    use openecraft_core::settings::{min_text_height, min_text_height_floor, text_clearance};
    let (s, checks) = (&prj.check_settings, prj.checks());
    let mm = |v: f32| (f64::from(v) * 1000.0).round() / 1000.0;
    Ok(json!({
        "scheme": checks.scheme.map(|x| x.name.as_str()).unwrap_or_default(),
        "scheme_id": s.scheme_id,
        "disabled": checks.disabled_checks(),
        "types": checks.scheme.map(|x| x.types.iter().map(|(code, t)| (code.clone(), json!(t.key()))).collect::<serde_json::Map<_, _>>()).unwrap_or_default(),
        "levels": checks.message_levels().iter().map(|(code, l)| (code.clone(), json!(l.key()))).collect::<serde_json::Map<_, _>>(),
        "accepted": s.accepted.iter().map(|a| json!({ "fingerprint": a.id, "message": a.message, "note": a.note, "user": a.user, "date": a.date, "content": a.content })).collect::<Vec<_>>(),
        "reopen_changed": s.reopen_changed,
        "agents": s.agents.key(),
        "agent_changes": s.agent_changes,
        "suggestions": s.suggestions,
        "limits": {
            "min_text_height": mm(min_text_height(prj)),
            "min_text_height_floor": mm(min_text_height_floor(prj)),
            "text_clearance": mm(text_clearance(prj)),
        },
    }))
}

fn set_check(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let name = a.req("name").trim().to_string();
        if !crate::is_snake_case(&name) {
            return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown check: {}", name)));
        }
        let builtin = super::check_names().contains(&name);
        let severity = a.str("severity").map(level).transpose()?;
        let s = prj.check_settings_mut()?;
        if let Some(on) = a.value("enabled").and_then(Value::as_bool) {
            s.set_enabled(&name, on);
        }
        if severity.is_some() || a.str("category").is_some() {
            s.upgrade();
            s.active_mut().change(&name, |e| {
                if let Some(l) = severity {
                    e.severity = l;
                }
                if let Some(c) = a.str("category") {
                    e.category = c.trim().to_string();
                }
            });
        }
        let mut out = show(prj, a)?;
        // Checks of external plugins are not known here: a name that is no built-in
        // check is kept for them, but said.
        if !builtin {
            out["note"] = json!(tr_fmt!("No built-in check is named {}: it applies to a check of a plugin of that name (list_checks)", name));
        }
        Ok(out)
    })
}

/// `devices.3f9a1c` or `routing_3d`: the code of a message as `check` shows it.
fn is_code(code: &str) -> bool {
    let (name, hash) = code.split_once('.').unwrap_or((code, "0"));
    crate::is_snake_case(name) && !hash.is_empty() && hash.chars().all(|c| c.is_ascii_hexdigit())
}

fn set_level(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let code = a.req("code").trim().to_string();
        if !is_code(&code) {
            return Err(tr_fmt!("{} is not a message code as shown by check (e.g. wires.3f9a1c)", code));
        }
        let level = level(a.req("level"))?;
        prj.check_settings_mut()?.set_level(&code, level);
        show(prj, a)
    })
}

fn set_type(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let code = a.req("code").trim().to_string();
        if !is_code(&code) {
            return Err(tr_fmt!("{} is not a message code as shown by check (e.g. wires.3f9a1c)", code));
        }
        let t = match a.req("type").trim().to_ascii_lowercase().as_str() {
            "default" | "" => None,
            other => Some(CheckType::ALL.into_iter().find(|t| t.key() == other).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown type of check: {}", other)))?),
        };
        prj.check_settings_mut()?.set_check_type(&code, t);
        show(prj, a)
    })
}

/// A level as the commands take it; `default` (or nothing): none.
fn level(text: &str) -> Result<Option<Level>, String> {
    Ok(match text.trim().to_ascii_lowercase().as_str() {
        "error" => Some(Level::Error),
        "warning" => Some(Level::Warning),
        "info" => Some(Level::Info),
        "off" => Some(Level::Off),
        "default" | "" => None,
        other => return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown level: {}", other))),
    })
}

fn accept(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let id = a.req("fingerprint").trim().to_string();
        // The finding key, code:hash:items, as `check` shows it.
        let valid = openecraft_core::issue::parse_key(&id).is_some_and(|(code, _, _)| is_code(code));
        if !valid {
            return Err(tr_fmt!("{} is not a message fingerprint as shown by check (code:hash:item)", id));
        }
        let accepted = &mut prj.check_settings.accepted;
        accepted.retain(|x| x.id != id);
        if a.value("accept").and_then(Value::as_bool).unwrap_or(true) {
            let s = |n: &str| a.str(n).unwrap_or_default().to_string();
            // Whether the key is one of format 11 (`Accepted::keyed`) shows once the checks ran (`checks::follow_former_keys`).
            accepted.push(Accepted { id, message: s("message"), note: s("note"), user: s("user"), date: s("date"), keyed: false, content: s("content").trim().to_string() });
        }
        show(prj, a)
    })
}

fn reopen_changed(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        prj.check_settings.reopen_changed = a.value("enabled").and_then(Value::as_bool).unwrap_or(true);
        show(prj, a)
    })
}

mod schemes;

#[cfg(test)]
mod tests;
