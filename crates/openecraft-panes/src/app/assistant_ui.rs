//! The AI assistant pane: a chat with the model of a service the user connects, which
//! reads the project with the tools of the plugins and changes it once the user
//! allowed it. Every change of a tool is an undo step of its own; a request can be
//! taken back from the chat (Restore). The agent program of a subscription (Claude
//! Code, Codex, Gemini CLI) runs a request itself and reaches the project through an
//! endpoint of its own, whose changes wait here too. The settings page connects
//! services and the MCP endpoint through which agents on this computer use the open
//! project.

use crate::assistant::Assistant;
use crate::session::Session;
use egui::RichText;
use openecraft_api::output::RUN_CODE;
use openecraft_api::Plugins;
use openecraft_assistant::agent::{Allow, Mode};
use openecraft_assistant::chat::{Block, Role};
use openecraft_assistant::host::{self, editor_effect};
use openecraft_assistant::provider::Kind;
use openecraft_assistant::context;
use openecraft_core::model::Project;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu;
use serde_json::{Map, Value};
use std::collections::BTreeSet;

/// Mentions and prompts offered under the input, at most.
pub const SUGGESTIONS: usize = 8;

/// The program and the model of the agent program of a subscription, what its test
/// found and how to sign in; returns whether to test it.
pub fn program_settings(ui: &mut egui::Ui, p: &mut openecraft_assistant::provider::Provider, checking: bool, version: Option<&Result<String, String>>) -> bool {
    let mut check = false;
    egui::Grid::new(("assistant_program", &p.id)).num_columns(2).show(ui, |ui| {
        ui.label(tr("Program"));
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut p.program).hint_text(tr("found on the search path")).desired_width(260.0));
            check = ui.add_enabled(!checking, egui::Button::new(tr("Test program"))).on_hover_text(tr("Starts the program to see that it is installed")).clicked();
            if checking {
                ui.spinner();
            }
        });
        ui.end_row();
        ui.label(tr("Model"));
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt(("assistant_models", &p.id)).selected_text(p.model.clone()).width(160.0).show_ui(ui, |ui| {
                ui.selectable_value(&mut p.model, String::new(), tr("(set in the program)"));
                for m in p.models.clone() {
                    ui.selectable_value(&mut p.model, m.clone(), m);
                }
            });
            ui.add(egui::TextEdit::singleline(&mut p.model).hint_text(tr("set in the program")).desired_width(160.0));
        });
        ui.end_row();
    });
    match version {
        Some(Ok(v)) => ui.label(RichText::new(v).color(crate::style::ok())),
        Some(Err(e)) => ui.label(RichText::new(e).color(crate::style::error())),
        None => ui.weak(""),
    };
    ui.weak(sign_in(p.kind));
    check
}

/// How to sign in to the agent program of a subscription.
pub fn sign_in(kind: Kind) -> &'static str {
    match kind {
        Kind::ClaudeCode => tr("Sign in once in a terminal: claude, then /login. Requests count against your Claude subscription."),
        Kind::Codex => tr("Sign in once in a terminal: codex login. Requests count against your ChatGPT subscription."),
        Kind::GeminiCli => tr("Sign in once in a terminal: gemini, then Sign in with Google. Requests count against your Google account."),
        _ => "",
    }
}

/// A change waiting for the user: what it is, its arguments and the buttons. `chat`: the button that allows it for the
/// chat (or the session); none for a change that is asked for each time.
pub fn change_card(ui: &mut egui::Ui, title: &str, args: &Map<String, Value>, chat: Option<&str>) -> Option<Allow> {
    let mut allow = None;
    egui::Frame::group(ui.style()).stroke(egui::Stroke::new(1.0, crate::style::warning())).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(title).strong());
        ui.monospace(serde_json::to_string_pretty(args).unwrap_or_default());
        allow = allow_buttons(ui, chat);
    });
    allow
}

/// Allow once, for the chat (or the session) and always when `chat` is given, or skip.
pub fn allow_buttons(ui: &mut egui::Ui, chat: Option<&str>) -> Option<Allow> {
    let mut allow = None;
    ui.horizontal_wrapped(|ui| {
        if ui.button(tr("Allow")).clicked() {
            allow = Some(Allow::Once);
        }
        if let Some(chat) = chat {
            if ui.button(chat).clicked() {
                allow = Some(Allow::Chat);
            }
            if ui.button(tr("Always allow")).clicked() {
                allow = Some(Allow::Always);
            }
        }
        if ui.button(tr("Skip")).clicked() {
            allow = Some(Allow::Skip);
        }
    });
    allow
}

/// The button that allows `tool` for longer than this call; none for a program, which the user allows each time.
pub fn remembered<'a>(tool: &str, label: &'a str) -> Option<&'a str> {
    (tool != RUN_CODE.name).then_some(label)
}

/// The chat field of the assistant: typing there is no edit of the project (`viewport_busy`).
pub fn chat_input() -> egui::Id {
    egui::Id::unique("assistant_input")
}

/// What an approval of a call covers: the tool, or the commands of a batch that change the project.
pub fn approval_names(prj: &Project, plugins: &Plugins, tool: &str, args: &Map<String, Value>) -> Vec<String> {
    host::approval_names(tool, args, |n, a| editor_effect(plugins, prj, n, a), |n| plugins.script_changes(prj, n))
}

/// The title of a change waiting for the user: the tool, with the commands of a batch that change the project.
fn change_title(prj: &Project, plugins: &Plugins, tool: &str, args: &Map<String, Value>) -> String {
    let title = openecraft_api::title(tool);
    match approval_names(prj, plugins, tool, args) {
        names if names.len() == 1 && names[0] == tool => title,
        names => format!("{title} ({})", names.iter().map(|n| openecraft_api::title(n)).collect::<Vec<_>>().join(", ")),
    }
}

/// What the assistant asks of the window, which runs it once the pane is drawn.
#[derive(Default)]
pub struct AssistantOut {
    /// The settings of the assistant.
    pub settings: bool,
    /// Goes back to before the request at this place of the chat.
    pub restore: Option<usize>,
    /// The answer to the change of the model, of the agent program of a subscription and of an agent through the
    /// endpoint that waits first.
    pub decision: Option<Allow>,
    pub program: Option<Allow>,
    pub external: Option<Allow>,
}

/// The assistant; `selected` the items selected on the page, which can go along with a request.
pub fn assistant_pane(session: &mut Session, plugins: &Plugins, a: &mut Assistant, selected: &BTreeSet<u64>, ui: &mut egui::Ui) -> AssistantOut {
    let mut out = AssistantOut::default();
    openecraft_ui::ui_kit::toolbar(ui, |ui| out.settings = assistant_header(a, ui));
    if a.settings.providers.is_empty() {
        openecraft_ui::ui_kit::card(ui, |ui| {
            ui.label(tr("Connect the AI service of your choice: Anthropic (Claude), OpenAI, Google Gemini, Mistral, OpenRouter, a model on this computer (Ollama, LM Studio) or any service with the OpenAI interface."));
            if openecraft_ui::io::has_file_system() {
                ui.label(tr("With a Claude, ChatGPT or Gemini subscription, use its agent program on this computer instead: Claude Code, Codex or Gemini CLI."));
            }
            if icons::text_button(ui, Icon::Settings, tr("Connect an AI service…")).clicked() {
                out.settings = true;
            }
        });
        return out;
    }
    if !a.settings.consent {
        openecraft_ui::ui_kit::card(ui, |ui| {
            ui.label(tr("The assistant sends your requests, what goes along with them (page, selection, messages of the check) and the results of its tools to the AI service you chose. Its terms decide what happens with them."));
            if ui.button(tr("Understood")).clicked() {
                a.settings.consent = true;
            }
        });
        return out;
    }
    egui::Panel::bottom("assistant_input_panel").frame(egui::Frame::NONE).show(ui, |ui| {
        ui.add_space(4.0);
        openecraft_ui::ui_kit::card(ui, |ui| assistant_input(session, plugins, a, selected, ui));
    });
    egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
        egui::ScrollArea::vertical().id_salt("assistant_chat").auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
            out.restore = chat_messages(a, ui);
            out.decision = approval_card(&session.prj, plugins, a, ui);
            out.program = program_card(&session.prj, plugins, a, ui);
            out.external = external_card(&session.prj, plugins, a, ui);
            if let Some(n) = &a.agent.notice {
                ui.label(RichText::new(n).color(crate::style::error()));
            }
        });
    });
    out
}

/// The model, the mode, the chats and the settings; whether the settings were asked for.
fn assistant_header(a: &mut Assistant, ui: &mut egui::Ui) -> bool {
    let mut settings = false;
    // The pane is narrow beside the page: the row wraps.
    ui.horizontal_wrapped(|ui| {
        let s = &mut a.settings;
        let shown = s.provider().map(|p| if p.model.is_empty() { p.name.clone() } else { p.model.clone() }).unwrap_or_default();
        let tip = s.provider().map(|p| p.name.clone()).unwrap_or_default();
        egui::ComboBox::from_id_salt("assistant_model").selected_text(shown).width(140.0).show_ui(ui, |ui| {
            for p in s.providers.clone() {
                let mut models = if p.models.is_empty() { vec![p.model.clone()] } else { p.models.clone() };
                // A program without a model uses the one it is set to.
                let program = p.kind.program().is_some();
                if program {
                    models.retain(|m| !m.is_empty());
                    models.insert(0, String::new());
                }
                for m in models.into_iter().filter(|m| program || !m.is_empty()) {
                    let on = s.current == p.id && m == p.model;
                    let label = if m.is_empty() { p.name.clone() } else { format!("{} · {m}", p.name) };
                    if ui.selectable_label(on, label).clicked() {
                        s.current = p.id.clone();
                        if let Some(q) = s.providers.iter_mut().find(|q| q.id == p.id) {
                            q.model = m;
                        }
                    }
                }
            }
        })
        .response
        .on_hover_text(tip);
        let busy = a.agent.busy();
        ui.add_enabled_ui(!busy, |ui| {
            let mode = &mut a.settings.mode;
            ui.selectable_value(mode, Mode::Ask, tr("Ask")).on_hover_text(tr("The assistant reads the project and answers; it changes nothing"));
            ui.selectable_value(mode, Mode::Agent, tr("Agent")).on_hover_text(tr("The assistant may change the project; you allow each change"));
        });
        if icons::button(ui, Icon::Plus, tr("New chat")).clicked() {
            a.stop();
            a.new_chat();
        }
        let mut open = None;
        let mut delete = None;
        ui.menu_button(tr("Chats"), |ui| {
            if a.chats.is_empty() {
                ui.weak(tr("(no entries)"));
            }
            for c in &a.chats {
                ui.horizontal(|ui| {
                    if ui.selectable_label(a.chat == Some(c.id), &c.title).on_hover_text(&c.when).clicked() {
                        open = Some(c.id);
                        ui.close();
                    }
                    if icons::button(ui, Icon::Delete, tr("Delete")).clicked() {
                        delete = Some(c.id);
                    }
                });
            }
        });
        if let Some(id) = open {
            a.stop();
            a.open_chat(id);
        }
        if let Some(id) = delete {
            a.delete_chat(id);
        }
        if icons::button(ui, Icon::Settings, tr("Settings")).clicked() {
            settings = true;
        }
    });
    settings
}

/// The messages of the chat; returns the request to restore.
fn chat_messages(a: &Assistant, ui: &mut egui::Ui) -> Option<usize> {
    let mut restore = None;
    let busy = a.agent.busy();
    for (i, m) in a.agent.messages.iter().enumerate() {
        let menu = row_menu::begin(ui, ("message", i, m.is_request().then(|| m.text())));
        match m.role {
            Role::User if m.is_request() => {
                ui.add_space(6.0);
                openecraft_ui::ui_kit::card(ui, |ui| {
                    ui.label(RichText::new(m.text()).strong());
                    if let Some(Block::Context { text }) = m.blocks.iter().find(|b| matches!(b, Block::Context { .. })) {
                        egui::CollapsingHeader::new(RichText::new(tr("Context")).weak()).id_salt(("assistant_context", i)).show(ui, |ui| {
                            ui.weak(text);
                        });
                    }
                    if !busy && a.checkpoints.iter().any(|(at, _)| *at == i) {
                        let r = icons::text_button(ui, Icon::Undo, tr("Restore")).on_hover_text(tr("Go back to before this request: the project and the chat"));
                        if r.clicked() {
                            restore = Some(i);
                        }
                    }
                });
            }
            Role::User => {}
            Role::Assistant => {
                for b in &m.blocks {
                    match b {
                        Block::Text { text } => {
                            let lines: Vec<&str> = text.lines().collect();
                            super::help_pane::markdown(ui, &lines);
                        }
                        Block::ToolUse { id, name, input } | Block::Ran { id, name, input, .. } => tool_row(a, ui, id, name, input),
                        _ => {}
                    }
                }
            }
        }
        menu.end(ui);
    }
    if let Some((text, calling)) = a.agent.partial() {
        let lines: Vec<&str> = text.lines().collect();
        super::help_pane::markdown(ui, &lines);
        ui.horizontal(|ui| {
            ui.spinner();
            match calling.last() {
                Some(tool) => ui.weak(tr_fmt!("Calling {}…", openecraft_api::title(tool))),
                None => ui.weak(tr("Writing…")),
            };
        });
    } else if busy && a.agent.waiting().is_none() {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.weak(tr("Waiting for the model…"));
        });
    }
    restore
}

/// A tool call with its arguments and result.
fn tool_row(a: &Assistant, ui: &mut egui::Ui, id: &str, name: &str, input: &Value) {
    let (shown, args) = match openecraft_assistant::host::target(name, input.as_object().unwrap_or(&Map::new())) {
        Ok((tool, args)) => (tool, Value::Object(args)),
        Err(_) => (name.to_string(), input.clone()),
    };
    let result = a.agent.result(id);
    let (icon, color) = match result {
        Some((_, true)) => (Icon::Error, crate::style::error()),
        Some(_) => (Icon::Check, crate::style::ok()),
        None => (Icon::Clock, ui.visuals().weak_text_color()),
    };
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
        icons::paint(ui.painter(), rect, icon, color);
        egui::CollapsingHeader::new(openecraft_api::title(&shown)).id_salt(("assistant_tool", id)).show(ui, |ui| {
            ui.monospace(serde_json::to_string_pretty(&args).unwrap_or_default());
            if let Some((text, _)) = result {
                ui.separator();
                let short: String = text.chars().take(2000).collect();
                ui.monospace(short);
            }
        });
    });
}

/// The change waiting for the user's approval.
fn approval_card(prj: &Project, plugins: &Plugins, a: &Assistant, ui: &mut egui::Ui) -> Option<Allow> {
    let call = a.agent.waiting()?;
    change_card(ui, &tr_fmt!("The assistant wants to change the project: {}", change_title(prj, plugins, &call.tool, &call.args)), &call.args, remembered(&call.tool, tr("Allow in this chat")))
}

/// The first change of the agent program of a subscription waiting for the user.
fn program_card(prj: &Project, plugins: &Plugins, a: &Assistant, ui: &mut egui::Ui) -> Option<Allow> {
    let e = a.program_waiting.front()?;
    change_card(ui, &tr_fmt!("The assistant wants to change the project: {}", change_title(prj, plugins, &e.tool, &e.args)), &e.args, remembered(&e.tool, tr("Allow in this chat")))
}

/// The first change of an agent through the endpoint waiting for the user.
fn external_card(prj: &Project, plugins: &Plugins, a: &Assistant, ui: &mut egui::Ui) -> Option<Allow> {
    let e = a.external.front()?;
    change_card(ui, &tr_fmt!("An AI agent connected over MCP wants to change the project: {}", change_title(prj, plugins, &e.tool, &e.args)), &e.args, remembered(&e.tool, tr("Allow until the editor closes")))
}

fn assistant_input(session: &mut Session, plugins: &Plugins, a: &mut Assistant, selected: &BTreeSet<u64>, ui: &mut egui::Ui) {
    context_chips(session, a, selected.len(), ui);
    let busy = a.agent.busy();
    let id = chat_input();
    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift);
    let r = ui.add(
        egui::TextEdit::multiline(&mut a.input)
            .id(id)
            .desired_rows(3)
            .desired_width(f32::INFINITY)
            .hint_text(tr("Ask or tell the assistant… # names a page or device, / a prompt")),
    );
    let mut send = r.has_focus() && enter && !busy;
    if send {
        // The Enter that sends is no new line.
        let t = a.input.trim_end_matches(['\n', '\r']).to_string();
        a.input = t;
    }
    suggestions(session, plugins, a, ui, id);
    ui.horizontal(|ui| {
        if busy {
            if icons::text_button(ui, Icon::Close, tr("Stop request")).clicked() {
                a.stop();
            }
        } else {
            send |= ui.add_enabled_ui(!a.input.trim().is_empty(), |ui| icons::text_button(ui, Icon::Next, tr("Send"))).inner.clicked();
        }
        let undo = session.history.undo_steps();
        ui.weak(tr_fmt!("{} undo steps", undo)).on_hover_text(tr("Every change of the assistant is an undo step of its own"));
    });
    if send {
        let text = std::mem::take(&mut a.input);
        send_to_assistant(session, plugins, a, selected, text);
    }
}

/// What goes along with the next request.
fn context_chips(session: &Session, a: &mut Assistant, selected: usize, ui: &mut egui::Ui) {
    let page = session.prj.pages.get(session.page).map(openecraft_core::structure::page_full_name).unwrap_or_default();
    let errors = session.analysis.issues.iter().filter(|i| !i.accepted && i.severity == openecraft_core::issue::Severity::Error).count();
    let current = !session.issues_outdated();
    let along = &mut a.settings.along;
    ui.horizontal_wrapped(|ui| {
        ui.weak(tr("Along:"));
        ui.toggle_value(&mut along.page, tr_fmt!("Page {}", page)).on_hover_text(tr("The page shown goes along with the request"));
        ui.toggle_value(&mut along.selection, tr_fmt!("Selection ({})", selected)).on_hover_text(tr("The items selected on the page go along with the request"));
        // Of an earlier state after a cancel: the label is marked like the status bar's count.
        let check = if current { tr_fmt!("Check ({} errors)", errors) } else { format!("{} ?", tr_fmt!("Check ({} errors)", errors)) };
        ui.toggle_value(&mut along.issues, check).on_hover_text(tr("The messages of the project check go along with the request"));
    });
}

/// Pages and devices for a `#` being typed, prompts for a `/` at the start.
fn suggestions(session: &Session, plugins: &Plugins, a: &mut Assistant, ui: &mut egui::Ui, input: egui::Id) {
    let text = a.input.clone();
    let word = text.rsplit(char::is_whitespace).next().unwrap_or_default();
    let mut pick = None;
    if let Some(typed) = word.strip_prefix('#') {
        let rev = session.history.rev;
        if a.tags.0 != rev {
            let idx = openecraft_core::index::Index::build(&session.prj);
            a.tags = (rev, idx.sorted_tags().into_iter().cloned().collect());
        }
        let typed = typed.to_lowercase();
        let pages = session.prj.pages.iter().map(openecraft_core::structure::page_full_name);
        let found: Vec<String> = pages.chain(a.tags.1.iter().cloned()).filter(|n| n.to_lowercase().contains(&typed)).take(SUGGESTIONS).collect();
        ui.horizontal_wrapped(|ui| {
            for n in found {
                if ui.small_button(format!("#{n}")).clicked() {
                    pick = Some(format!("{}#{n} ", &text[..text.len() - word.len()]));
                }
            }
        });
    } else if let Some(typed) = text.strip_prefix('/').filter(|t| !t.contains(char::is_whitespace)) {
        ui.horizontal_wrapped(|ui| {
            for p in plugins.prompts().filter(|p| p.name.starts_with(typed)).take(SUGGESTIONS) {
                let r = ui.small_button(format!("/{}", p.name));
                let tip = format!("{}
{}", openecraft_api::params::text(&p.title), openecraft_api::params::text(&p.help));
                if r.on_hover_text(tip).clicked() {
                    pick = Some(format!("/{} ", p.name));
                }
            }
        });
    }
    if let Some(t) = pick {
        a.input = t;
        ui.memory_mut(|m| m.request_focus(input));
    }
}

/// Sends the request typed (or `text`); `/name` runs a prompt of the plugins.
pub fn send_to_assistant(session: &mut Session, plugins: &Plugins, a: &mut Assistant, selected: &BTreeSet<u64>, text: String) {
    let text = text.trim().to_string();
    if text.is_empty() || a.agent.busy() {
        return;
    }
    let text = match expand_prompt(&session.prj, plugins, &text) {
        Ok(t) => t,
        Err(e) => {
            a.agent.notice = Some(e);
            return;
        }
    };
    let along = a.settings.along;
    let selection: Vec<u64> = if along.selection { selected.iter().copied().collect() } else { Vec::new() };
    let issues = along.issues.then_some((session.analysis.issues.as_slice(), !session.issues_outdated()));
    let mut ctx_text = context::context(&session.prj, along.page.then_some(session.page), &selection, issues);
    let mentioned = mentions(&session.prj, a, &text);
    if !mentioned.is_empty() {
        ctx_text = format!("{ctx_text}\nMentioned: {}.", mentioned.join(", ")).trim().to_string();
    }
    // Edits before the request are an undo step of their own; each change of a tool is one too.
    session.commit(true);
    a.running = true;
    let at = a.agent.messages.len();
    a.checkpoints.push((at, session.prj.clone()));
    a.agent.mode = a.settings.mode;
    a.agent.ask(Some(ctx_text), text);
    a.input.clear();
}

/// `/name words`: the text of the prompt `name`, the words its first parameter.
fn expand_prompt(prj: &Project, plugins: &Plugins, text: &str) -> Result<String, String> {
    let Some(rest) = text.strip_prefix('/') else { return Ok(text.to_string()) };
    let (name, words) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    let Some(prompt) = plugins.prompt(name) else { return Ok(text.to_string()) };
    let mut args = Map::new();
    if let (Some(p), false) = (prompt.params.first(), words.trim().is_empty()) {
        args.insert(p.name.to_string(), Value::String(words.trim().to_string()));
    }
    openecraft_api::output::prompt_text(plugins, prj, name, &args)
}

/// The pages and devices named with `#` in `text`.
fn mentions(prj: &Project, a: &Assistant, text: &str) -> Vec<String> {
    text.split_whitespace()
        .filter_map(|w| w.strip_prefix('#'))
        .map(|w| w.trim_end_matches([',', '.', ';', ':', '?', '!']))
        .filter(|w| !w.is_empty())
        .filter_map(|w| {
            if let Ok(Some(p)) = openecraft_core::structure::find_page(prj, w) {
                Some(format!("page {} (index {p})", openecraft_core::structure::page_full_name(&prj.pages[p])))
            } else {
                a.tags.1.iter().any(|t| t == w).then(|| format!("device {w}"))
            }
        })
        .collect()
}

#[cfg(test)]
mod tests;
