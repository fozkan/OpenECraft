//! State the tools work on: the open project (with its file, undo history and saved
//! state), the parts server and Autodesk Vault. The command line uses one session per
//! call, the MCP server one for the whole connection.

use crate::parts_server::{Http, Server};
use crate::project_server::ProjectServer;
use crate::vault::Vault;
use openecraft_core::archive::Conversion;
use openecraft_core::branch::{Conflict as BranchConflict, Side};
use openecraft_api::output::Files;
use openecraft_api::params::Args;
use openecraft_api::Plugins;
use openecraft_core::analysis::{Analysis, QueryDb};
use openecraft_core::collab::{ProjectRole, Rights};
use openecraft_core::engine::{self, replay::Conflict, Op};
use openecraft_core::history::History;
use openecraft_core::model::{Project, FORMAT};
use openecraft_core::seen_file::{self, SeenFile};
use openecraft_core::working_copy;
use openecraft_core::store::history::Writer;
use openecraft_core::store::{journal_history as folder_history, journal, layout, local, redo, replay, undecided, is_split_index, FolderStore, Loaded, ProjectFolderStore, ProjectStore, Saved, Tracked};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_core::store::parts_index::PartsIndex;
use openecraft_parts::api::{PartQuery, SearchResult};
use openecraft_parts::Manufacturers;
use openecraft_session::copies::{self, CopyNotice};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

mod hosting;

/// Whether a project of an older file format may be written over in the current format.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Upgrade {
    /// `open_project` with `upgrade`: the original is kept beside it, then written over.
    Agreed,
    /// `open_project` without `upgrade`: it is not written; opening it with `upgrade` agrees.
    Ask,
    /// `--project` without `--upgrade`: `convert_project` upgrades the file.
    Convert,
}

struct Older {
    path: PathBuf,
    conv: Conversion,
    upgrade: Upgrade,
}

pub struct Session {
    project: Option<Project>,
    pub path: Option<PathBuf>,
    /// Archive the project was read from: saving writes a project file, not the archive.
    pub archive: Option<PathBuf>,
    /// The files of a split project as they were when it was opened or last saved.
    tracked: Option<Tracked>,
    /// The project file as it was read or last saved.
    seen_file: Option<SeenFile>,
    /// A project file another program changed since is written over (`--overwrite_changed`), its version kept beside it.
    pub overwrite_changed: bool,
    /// The command that runs can be run again on the project folder read anew: when another program changed what it is to write,
    /// nothing is merged and [`Session::take_outdated`] says so. Ends with its first write.
    pub runs_again: bool,
    outdated: bool,
    /// The last write of the folder stopped with its journal written: the next one, or the next open, finishes it.
    recorded: bool,
    /// A working copy of a project folder or split project: what the computer's record
    /// keys it by, and whether its client number was registered when it was read and is
    /// not in the files yet ([`openecraft_core::working_copy`]).
    working: Option<(String, bool)>,
    /// Whether the project folder looks like a copy made by hand: `open_project` says so
    /// and `new_project_id` gives it an ID of its own.
    copies: CopyNotice,
    /// Project as last opened / saved; `None` if it was never saved.
    saved: Option<Project>,
    /// The files of the project folder were compared with `saved` since it was read: they are of
    /// this layout and format and name the rows it has (`ProjectStore::pages_stale`; otherwise the
    /// first write writes every file).
    rows_checked: bool,
    history: Option<History>,
    /// The number of the last step of the log of `history` kept in the history of the project
    /// folder ([`Session::keep_history`]).
    historied: u64,
    /// What the event handlers of the plugins were last told of.
    told: openecraft_api::Told,
    /// The query databases of the analysis: a tool takes what the edits since the last one did not change.
    queries: QueryDb,
    /// Why report blocks stayed out of date after the last batch: a reason is told once, not after every batch.
    blocks_refused: Vec<String>,
    /// The state the last batch left: an answer of an event handler to it goes on with the batch.
    batch_done: Option<u64>,
    /// The analyses built ([`Session::analysis`], [`Session::checked`]): the tests count them.
    #[cfg(test)]
    pub analyses: u64,
    /// The file the project was read from when opening converted it from an older format:
    /// it is written over only with consent, after a backup of it (D-R5).
    older: Option<Older>,
    /// Whether the file of the project may be raised to the newest file format when a change
    /// needs it; none for a file this session wrote first, which is no older project.
    raise: Option<Upgrade>,
    /// Files of the project folder changed since this app last wrote it, as [`Session::open`]
    /// or a save that met changes of another program found them (a git merge or pull): the
    /// project data is to be checked.
    pub changed: Vec<String>,
    /// Warnings for the answer of the tool that runs ([`Session::take_warnings`]).
    warnings: Vec<String>,
    /// The segments of the journal of the project folder replayed on opening and the highest
    /// number replayed: they go once the folder holds the replayed changes.
    replayed: Option<(Vec<String>, u64)>,
    /// The changes of the journal replayed on opening that conflict with changes of the files
    /// meanwhile: the project kept the files' values ([`Session::take_replayed`]).
    replay_conflicts: Vec<Conflict>,
    /// The conflicts the file of the folder has as far as this run knows ([`Session::keep_undecided`]).
    kept: Vec<Conflict>,
    /// The program that hosts the project folder on this computer, which this run joined
    /// (`store::local`): it folds before the run reads the files, and takes the run's steps
    /// instead of the files; an error: it does not answer, and the folder is not written.
    host: Option<Result<local::Client, String>>,
    /// This run changed the project of `host`, until it opens another: the next time it joins to
    /// edit, the host's user is asked again.
    stay: Option<openecraft_core::store::share::Stay>,
    /// The folder this run hosted last and the computers its user let in: not asked for again when it
    /// hosts the folder again (after a branch).
    approvals_before: Option<(PathBuf, Arc<openecraft_core::store::share::peer::Approvals>)>,
    /// The number of the last step of the log of `history` the host took.
    sent: u64,
    /// The step last sent to the host without an answer, by its number: sent again under the
    /// same name ([`engine::Txn::sent`]), the host knows it.
    asked: Option<(u64, engine::Txn)>,
    /// Why the host refused the last steps, for the answer of the tool ([`Session::commit`]).
    refused: Option<String>,
    /// Whether this run hosts a project folder no other program hosts ([`hosting`]): the MCP
    /// server, which stays; a one-shot command line run writes the folder alone instead.
    pub hosts: bool,
    /// The project folder this run hosts ([`hosting`]).
    hosting: Option<hosting::Hosting>,
    /// Wakes the loop of the MCP server for a request of another program ([`Session::set_wake`]).
    wake: Option<local::Wake>,
    /// When the folder this run hosts is folded: after the first without a step, after at
    /// most the second of steps that keep coming.
    fold_times: (std::time::Duration, std::time::Duration),
    pub server: Server,
    pub vault: Vault,
    /// The project server the user named, if any ([`Session::open_shared`]).
    pub project_server: Option<ProjectServer>,
    /// The rights of `--as-role`, kept for every project of the session (roadmap 4.11).
    role_rights: Rights,
    /// What the project server grants on the open project; no limit for one of a file.
    server_rights: Rights,
    /// The open project is this one of the project server and has no file yet.
    shared: Option<String>,
    /// Built-in plugins; the command line adds the external ones (see `main`).
    pub plugins: Plugins,
    /// Tools the MCP server offers: names or prefixes ending in `*`; empty = all
    /// (`OPENECRAFT_MCP_TOOLS`).
    pub mcp_tools: Vec<String>,
    /// `OPENECRAFT_MCP_TOOLS` was set: the offer is a boundary, not only a short list.
    pub mcp_tools_restricted: bool,
    /// Folder the files of the MCP tools must be in; `None` = anywhere (the command
    /// line). See `mcp::root_from_env`.
    pub mcp_root: Option<PathBuf>,
    /// Files no agent touches: the folders of external plugins and the answers of the user for them (`mcp::Limits`).
    pub mcp_kept: crate::mcp::Limits,
    /// Folder of the project templates of the user (`--templates`,
    /// `OPENECRAFT_TEMPLATES`, otherwise in the data folder of the editor); `None` in
    /// the tests.
    pub templates: Option<PathBuf>,
    /// The parts folder or JSON parts database whose manufacturers the commands use (`--parts_database`).
    pub parts_database: Option<PathBuf>,
    /// The folder plugins are installed in (`plugin_install`).
    pub plugins_dir: Option<PathBuf>,
    /// Further folders of external plugins (`OPENECRAFT_PLUGINS`).
    pub plugin_folders: Vec<PathBuf>,
    /// The file of the plugins the user trusts (`plugin_trust`).
    pub trusted_plugins: Option<PathBuf>,
    /// The file of the plugins the company chose (`openecraft_plugin_trust::company`).
    pub company_plugins: Option<PathBuf>,
    /// The plugins the editor keeps, with the answers for them: no agent writes it.
    pub editor_plugins: Option<PathBuf>,
    /// The name the client of the MCP server gave itself.
    pub agent: Option<String>,
    /// Where the changes of `edit` come from; the MCP server sets `Mcp`.
    pub origin: openecraft_core::engine::Origin,
    /// The running simulation of the open project (`simulation_step`).
    pub simulation: Option<openecraft_core::simulation::Run>,
    /// The search index of the parts of the project folder as last read, by the manifest
    /// ([`Session::search_local`]); none inside: the folder cannot hold one.
    parts_index: RefCell<Option<(PathBuf, Option<PartsIndex>)>>,
    /// The revision lines of the library items the writes of the project folder make
    /// (`store::history`): one segment per working copy, day and branch.
    pub writer: Writer,
    /// The author of the revision lines and the history lines (`--author`); none: the identity the user set, else the login name.
    pub author: Option<String>,
    /// Writes no project: a dry run of `run_script`; saving is refused, a project folder is not written.
    pub dry_run: bool,
    /// Writes a project folder only on [`Session::write_back`], not after every tool: a project of `run_script`, which
    /// a failing step leaves unwritten like a project file.
    pub hold_writes: bool,
    /// The branch the tools work on (roadmap 3.12): the project of the folder waits beside it, unwritten.
    pub branch: Option<OnBranch>,
    /// The branch an MCP session is kept on (`OPENECRAFT_MCP_BRANCH`): made when missing, never left or merged.
    pub mcp_branch: Option<String>,
}

/// A branch of the project folder the session works on, with the project it left. Meanwhile the session has no file, so
/// that nothing it writes goes into those of the project.
pub struct OnBranch {
    pub branch: openecraft_core::branch::Stored,
    /// The manifest of the project folder.
    pub manifest: PathBuf,
    main: Main,
}

/// The project a branch left: what the session keeps of it and its files.
struct Main {
    project: Project,
    history: Option<History>,
    historied: u64,
    told: openecraft_api::Told,
    saved: Option<Project>,
    tracked: Option<Tracked>,
    working: Option<(String, bool)>,
    rows_checked: bool,
    older: Option<Older>,
    raise: Option<Upgrade>,
    replayed: Option<(Vec<String>, u64)>,
    replay_conflicts: Vec<Conflict>,
    kept: Vec<Conflict>,
    /// The host of the folder: it gets the steps of the project, never those of a branch.
    host: Option<Result<local::Client, String>>,
}

impl Session {
    pub fn new(server: Server) -> Session {
        let vault = Vault::new(Box::new(Http));
        let mut plugins = Plugins::new(crate::tools::names());
        plugins.today = Some(crate::tools::today);
        Session::with(server, vault, plugins)
    }

    fn with(server: Server, vault: Vault, plugins: Plugins) -> Session {
        Session {
            project: None,
            path: None,
            archive: None,
            tracked: None,
            working: None,
            copies: CopyNotice::default(),
            saved: None,
            rows_checked: false,
            history: None,
            historied: 0,
            told: Default::default(),
            queries: QueryDb::default(),
            blocks_refused: Vec::new(),
            batch_done: None,
            #[cfg(test)]
            analyses: 0,
            seen_file: None,
            overwrite_changed: false,
            runs_again: false,
            outdated: false,
            recorded: false,
            older: None,
            raise: Some(Upgrade::Ask),
            changed: Vec::new(),
            warnings: Vec::new(),
            replayed: None,
            replay_conflicts: Vec::new(),
            kept: Vec::new(),
            host: None,
            stay: None,
            approvals_before: None,
            sent: 0,
            asked: None,
            refused: None,
            hosts: false,
            hosting: None,
            wake: None,
            fold_times: hosting::FOLD_TIMES,
            server,
            vault,
            project_server: None,
            role_rights: Rights::default(),
            server_rights: Rights::default(),
            shared: None,
            plugins,
            mcp_tools: Vec::new(),
            mcp_tools_restricted: false,
            mcp_root: None,
            mcp_kept: Default::default(),
            templates: None,
            parts_database: None,
            plugins_dir: None,
            plugin_folders: Vec::new(),
            trusted_plugins: None,
            company_plugins: None,
            editor_plugins: None,
            agent: None,
            origin: openecraft_core::engine::Origin::Cli,
            simulation: None,
            parts_index: RefCell::new(None),
            writer: Writer::cli(),
            author: None,
            dry_run: false,
            hold_writes: false,
            branch: None,
            mcp_branch: None,
        }
    }

    /// The manufacturers of the parts database in use: that of `--parts_database`, else the parts
    /// server the user named, else the built-in ones. A server that does not answer holds up no work
    /// on a project: the built-in ones with the error, for the answer of the tool.
    pub fn manufacturers(&self) -> Result<(Manufacturers, Option<String>), String> {
        Ok(match &self.parts_database {
            Some(path) => (crate::tools::parts::manufacturers_of(path)?, None),
            None if self.server.chosen => match self.server.manufacturers() {
                Ok(makers) => (makers, None),
                Err(e) => (Manufacturers::default(), Some(e)),
            },
            None => (Manufacturers::default(), None),
        })
    }

    /// Refuses a path a tool takes from the project (a linked file, the master library) that no agent may use
    /// ([`crate::mcp::Limits::allows`]); the parameters of a call are checked before it runs.
    pub fn may_use(&self, path: &Path) -> Result<(), String> {
        self.mcp_limits().map_or(Ok(()), |limits| limits.allows(path))
    }

    /// [`Session::may_use`] for the company library, whose folder the project names, and the links in it.
    pub fn may_use_master(&self) -> Result<(), String> {
        self.may_use_master_of(openecraft_core::model::standards::GENERAL)
    }

    /// [`Session::may_use_master`] for the master library of `standard`.
    pub fn may_use_master_of(&self, standard: &str) -> Result<(), String> {
        let master = self.project()?.standards.master(standard);
        master.map_or(Ok(()), |m| self.may_use_library(Path::new(m)))
    }

    /// [`Session::may_use`] for the library folder `path` and the links in it.
    pub fn may_use_library(&self, path: &Path) -> Result<(), String> {
        self.mcp_limits().map_or(Ok(()), |limits| crate::mcp::library_within(&limits, path))
    }

    /// Which files the calls of an agent may name; `None` for the command line.
    pub fn mcp_limits(&self) -> Option<crate::mcp::Limits> {
        let limits = crate::mcp::Limits { root: self.mcp_root.clone(), ..self.mcp_kept.clone() };
        (!limits.none()).then_some(limits)
    }

    /// A session of its own for one project of `run_script`: it has the parts server, the vault and the plugins of
    /// this one until [`Session::give_back`] returns them, and the project open here stays as it is.
    pub fn lend(&mut self) -> Session {
        let server = std::mem::replace(&mut self.server, Server::from_settings(&crate::args::Options::default(), |_| None));
        let vault = std::mem::replace(&mut self.vault, Vault::new(Box::new(Http)));
        let mut run = Session::with(server, vault, std::mem::take(&mut self.plugins));
        run.role_rights = self.role_rights.clone();
        run.follow_rights();
        run.templates = self.templates.clone();
        run.parts_database = self.parts_database.clone();
        run.mcp_tools = self.mcp_tools.clone();
        run.mcp_tools_restricted = self.mcp_tools_restricted;
        run.mcp_root = self.mcp_root.clone();
        run.mcp_kept = self.mcp_kept.clone();
        run.mcp_branch = self.mcp_branch.clone();
        run.origin = self.origin;
        run.overwrite_changed = self.overwrite_changed;
        run.agent = self.agent.clone();
        run
    }

    /// Takes back what [`Session::lend`] lent `run`.
    pub fn give_back(&mut self, mut run: Session) {
        // Swapped, not moved: `run` lets its folder go when it is dropped.
        std::mem::swap(&mut self.server, &mut run.server);
        std::mem::swap(&mut self.vault, &mut run.vault);
        std::mem::swap(&mut self.plugins, &mut run.plugins);
        self.follow_rights();
    }

    /// Limits every project of the session to the rights of `role` (`--as-role`): it only takes rights away.
    pub fn set_role(&mut self, role: ProjectRole) {
        self.role_rights = Rights::of_role(role);
        self.follow_rights();
    }

    /// The commands run under what both the role and the project server allow.
    fn follow_rights(&mut self) {
        self.plugins.set_rights(self.role_rights.and(&self.server_rights));
    }

    /// The open project comes from a file or is new: only the role limits it.
    fn own_project(&mut self) {
        self.server_rights = Rights::default();
        self.shared = None;
        self.follow_rights();
    }

    /// Opens the project `name` of the project server with the rights the server grants on it. It has no file, and its
    /// changes are not sent back.
    pub fn open_shared(&mut self, name: &str) -> Result<(), String> {
        let server = self.project_server.as_ref().ok_or_else(|| tr("No project server chosen: name it with --project-server or OPENECRAFT_PROJECT_SERVER").to_string())?;
        let (prj, rights) = server.open(name)?;
        self.replace(prj, None);
        self.saved = self.project.clone();
        self.server_rights = rights;
        self.shared = Some(name.to_string());
        self.follow_rights();
        Ok(())
    }

    pub fn project(&self) -> Result<&Project, String> {
        self.project.as_ref().ok_or_else(no_project)
    }

    /// The analysis of the open project with the reports of the plugins, built on the
    /// query databases of the session like the editor's (no checks: [`Session::checked`]).
    pub fn analysis(&mut self) -> Result<Analysis, String> {
        #[cfg(test)]
        {
            self.analyses += 1;
        }
        let prj = self.project.as_ref().ok_or_else(no_project)?;
        Ok(openecraft_session::session::analyse(prj, &mut self.queries, None, self.plugins.reports_of(prj), |_, _, _| Vec::new(), &|_| {}))
    }

    /// Like [`Session::analysis`], with the issues of the checks of the plugins.
    pub fn checked(&mut self) -> Result<Analysis, String> {
        #[cfg(test)]
        {
            self.analyses += 1;
        }
        let prj = self.project.as_ref().ok_or_else(no_project)?;
        let plugins = &self.plugins;
        Ok(openecraft_session::session::analyse(prj, &mut self.queries, None, plugins.reports_of(prj), |p, a, q| plugins.check_in(q, p, a), &|_| {}))
    }

    /// Whether the project is a project folder (its path is a manifest).
    pub(crate) fn is_folder(&self) -> bool {
        self.branch.is_some() || self.path.as_deref().is_some_and(layout::is_manifest)
    }

    /// Changes the project by `f` on a copy as one undo step named `command` ([`crate::tools::edit_copy`]).
    /// Only the tests write this way; the tools go through [`Session::edit_typed`].
    #[cfg(test)]
    pub fn edit<R>(&mut self, command: &str, f: impl FnOnce(&mut Project) -> R) -> Result<R, String> {
        crate::tools::edit_copy(self, command, |p| Ok(f(p)))
    }

    /// Makes the copy of the open project `build` returns one undo step named `command`, made of the typed ops of what it
    /// changed (`engine::diff`) with the fixups of [`Session::commit`]. No change makes no step. When `build` fails or the
    /// step is refused nothing changes and the error is given. `build` only reads the project, so no write bypasses an op.
    pub fn edit_typed<R>(&mut self, command: &str, build: impl FnOnce(&Project) -> Result<(Project, R), String>) -> Result<R, String> {
        let (origin, folder) = (self.origin, self.is_folder());
        let prj = self.project.as_mut().ok_or_else(no_project)?;
        let (mut next, r) = build(prj)?;
        // An update of a branch brings the project with what followed there: what followed again here would be a change of
        // the branch, also of what it may not change.
        if command != openecraft_core::collab::held::BRANCH_UPDATE {
            if let Some(h) = &self.history {
                // Further placements follow their function: its new device tag, or its data when it was deleted.
                openecraft_core::placements::changes(&next, h.committed()).apply(&mut next, h.committed());
            }
            fixups(&mut next, folder, self.history.as_ref());
        }
        // The tools of the command line are held to the rights of the commands (roadmap 4.11, `--as-role`).
        if let Some(reason) = self.plugins.rights().refused(prj, &next) {
            return Err(reason);
        }
        if let Some(h) = &mut self.history {
            if let Some(reason) = openecraft_core::model::protection::refused(h.committed(), &next, command).or_else(|| openecraft_core::release_guard::refused(h.committed(), &next, command, &[])).or_else(|| openecraft_core::placements::refused(h.committed(), &next)).or_else(|| openecraft_core::collab::held::refused(h.committed(), &next, command)) {
                return Err(reason);
            }
            if let Some(reason) = openecraft_api::removal::ask(self.plugins.removal_checks(), h.committed(), &next).refused {
                return Err(reason);
            }
            let mut ops: Vec<Op> = engine::diff(h.committed(), &next).into_iter().map(Op::Typed).collect();
            use openecraft_core::signoff::Way;
            let finding = |p: &Project, key: &str| self.plugins.finding(p, key);
            let ask = self.plugins.ask(&finding);
            let way = if matches!(command, "branch_merge" | "replay_conflicts") { Way::TakeOver } else { Way::Step };
            // The branch takes over what stands in the project already.
            if command != openecraft_core::collab::held::BRANCH_UPDATE {
                openecraft_core::signoff::settle_step(h, &mut next, &mut ops, origin, None, ask, way)?;
            }
            // The ops are all that differs from the committed project.
            if !ops.is_empty() {
                with_origin(h, origin, |h| {
                    h.set_known(true);
                    h.track_told(&next, ops, command)
                })?;
            }
        }
        *prj = next;
        Ok(r)
    }

    /// The changes of the journal replayed on opening the project folder that conflict with
    /// changes of its files meanwhile: the project kept the files' values.
    pub fn replay_conflicts(&self) -> &[Conflict] {
        &self.replay_conflicts
    }

    /// Takes the journal's values of the replay conflicts `picked` (indices of
    /// [`Session::replay_conflicts`], each once) as one undo step named `replay_conflicts`
    /// ([`openecraft_session::conflicts::take_ops`]); the others keep the files' values, and the
    /// list is empty afterwards. When that leaves the project as its files are, the replayed
    /// segments of the journal go now (no write follows that drops them), so that the next
    /// opening does not bring the conflicts back. An error, changing nothing, for an index that
    /// is not there, a conflict whose value cannot be taken or one that no longer fits.
    pub fn take_replayed(&mut self, picked: &[usize]) -> Result<(), String> {
        // An MCP server serves an agent: it decides the conflicts of its own changes, a person those of theirs.
        let own = |c: &Conflict| self.origin != engine::Origin::Mcp || c.program;
        if picked.iter().any(|i| self.replay_conflicts.get(*i).is_some_and(|c| !own(c))) {
            return Err(openecraft_api::coded(openecraft_api::ErrorKind::Refused, tr("This change was made by a person, who decides about it in the editor or at the command line").to_string()));
        }
        let ops = openecraft_session::conflicts::take_ops(self.project()?, &self.replay_conflicts, picked)?;
        let mut left = openecraft_session::conflicts::left_after(self.project()?, &self.replay_conflicts, picked);
        left.extend(self.replay_conflicts.iter().filter(|c| !own(c) && !left.iter().any(|l| l.is(c))).cloned().collect::<Vec<_>>());
        if !ops.is_empty() {
            self.edit_typed("replay_conflicts", |prj| {
                let mut next = prj.clone();
                for op in &ops {
                    op.apply(&mut next).map_err(|e| tr_fmt!("The values of the operation journal could not be taken: {}", e))?;
                }
                Ok((next, ()))
            })?;
        }
        self.replay_conflicts = left;
        // With a change to write the file follows the write.
        if self.project.is_some() && self.project == self.saved {
            self.settle_undecided()?;
            if let (Some((segments, seq)), Some(dir)) = (self.replayed.take(), self.path.as_deref().and_then(Path::parent)) {
                drop_replayed(dir, &segments, seq);
            }
        }
        Ok(())
    }

    /// The steps done in the log of the history (not their undo and redo), oldest first: where each came from and its name.
    #[cfg(test)]
    pub fn steps(&self) -> Vec<(engine::Origin, String)> {
        self.history.iter().flat_map(|h| h.log().entries()).filter(|e| e.kind == engine::Kind::Do).map(|e| (e.txn.origin, e.txn.command.clone())).collect()
    }

    /// Runs a tool of `openecraft_api::output` on a copy of the open project: what it changed is one undo step named
    /// after it ([`Session::edit_typed`]), a failure changes nothing. A tool that only reads makes no step; without a
    /// project the tool gets none.
    pub fn run_output(&mut self, tool: &openecraft_api::output::Tool, args: &Args, files: &mut dyn Files) -> Result<serde_json::Value, String> {
        // A tool that only reads gets the project itself, no copy.
        if openecraft_api::output::effect_of(tool, args.0) == openecraft_api::Effect::Read {
            return openecraft_api::output::run(tool, &self.plugins, self.project.as_mut(), args, files);
        }
        let Some(prj) = &self.project else { return openecraft_api::output::run(tool, &self.plugins, None, args, files) };
        let mut next = prj.clone();
        let value = openecraft_api::output::run(tool, &self.plugins, Some(&mut next), args, files)?;
        // A file the tool wrote stays written: a step that cannot be recorded is a warning then, not a failure.
        let wrote = tool.params.iter().any(|p| p.name == "path");
        match self.edit_typed(tool.name, |_| Ok((next, ()))) {
            Err(e) if wrote => self.warnings.push(e),
            done => done?,
        }
        Ok(value)
    }

    /// Replaces the project. `path` is the file it was read from (counts as saved).
    pub fn replace(&mut self, prj: Project, path: Option<PathBuf>) {
        // Not read from that folder: nothing is known of its files, so a save
        // replaces none that differs from the project.
        let tracked = path.as_deref().filter(|p| is_split_index(p)).map(Tracked::unknown);
        self.replace_tracked(prj, path, tracked);
        self.own_project();
    }

    /// Like [`Session::replace`], with the files of a split project as they were read.
    fn replace_tracked(&mut self, mut prj: Project, path: Option<PathBuf>, tracked: Option<Tracked>) {
        // The folder this run hosts takes what it lacks before the project goes.
        self.leave_hosting();
        prj.normalize();
        // Files before the core rows of the cables (plan 2.29, PR 2) get them from their wires, as in the editor's session.
        openecraft_core::line::migrate(&mut prj);
        self.forget_parts_index();
        self.rows_checked = false;
        self.older = None;
        self.replayed = None;
        self.kept.clear();
        self.replay_conflicts.clear();
        self.blocks_refused.clear();
        self.batch_done = None;
        self.host = None;
        self.asked = None;
        self.refused = None;
        self.branch = None;
        self.raise = Some(Upgrade::Ask);
        self.working = path.as_deref().and_then(layout::working_key).map(|key| {
            let registered = prj.work_here(&key);
            (key, registered)
        });
        self.copies.check(path.as_deref());
        self.tracked = tracked;
        self.seen_file = None;
        match &mut self.history {
            Some(h) => {
                h.origin = self.origin;
                h.replace(&prj, "replace_project");
            }
            None => self.history = Some(History::new(&prj)),
        }
        self.name_program();
        // Opening is no step of the history.
        self.historied = self.last_step();
        if let Some(h) = &mut self.history {
            h.limit_by(openecraft_core::settings::undo_steps);
        }
        // Another project is no change of it: its plugins are told of what changes from here.
        self.told = self.history.as_ref().map(openecraft_api::Told::at).unwrap_or_default();
        // Another project: a writer of its own (the lines of the one before are written as it goes).
        if path != self.path {
            self.writer.replace(self.new_writer());
        } else {
            self.writer.log_restarted();
        }
        self.saved = path.is_some().then(|| prj.clone());
        self.path = path;
        self.archive = None;
        self.project = Some(prj);
        self.simulation = None;
    }

    /// Opens a project file or archive for `--project`: one of an older file format is
    /// read, but not written ([`Upgrade::Convert`]).
    pub fn open(&mut self, path: &str) -> Result<Conversion, String> {
        log::debug!("open {path}");
        self.open_as(path, Upgrade::Convert)
    }

    /// Opens a project file or archive, converted to the current file format in memory:
    /// nothing is written but the open cache of a project folder, in its `.cache/`, which
    /// ignores itself in git. Whether a file of an older format may be written over is `upgrade`.
    /// A project folder replays the lines of its journal that programs ended before their
    /// fold left ([`replay_journal`]): the next write puts them into the files. The lines of
    /// a program that has the folder open now are its own to fold and stay as they are.
    pub fn open_as(&mut self, path: &str, upgrade: Upgrade) -> Result<Conversion, String> {
        // The folder this run hosts is let go first when it is opened again: the run must not
        // ask itself to fold. Another project is read before it goes ([`Session::replace_tracked`]).
        if self.hosts_path(Path::new(path)) {
            self.leave_hosting();
        }
        let opened = self.open_read(path, upgrade);
        // Not opened: the run keeps its project and hosts its folder again, or joins the program
        // that took it meanwhile, so that it never writes the files beside a host.
        if opened.is_err() {
            self.host_folder(self.last_step());
        } else {
            self.stay = None;
        }
        opened
    }

    fn open_read(&mut self, path: &str, upgrade: Upgrade) -> Result<Conversion, String> {
        self.changed.clear();
        let file = PathBuf::from(path);
        let (conv, is_archive) = if is_split_index(&file) {
            let store = FolderStore::open(&file)?;
            let Loaded { project, conversion: conv, .. } = store.load()?;
            let seen = store.into_seen();
            let notes = seen.as_ref().map(|seen| seen.notes().to_vec()).unwrap_or_default();
            self.replace_tracked(project, Some(file.clone()), seen);
            self.warnings.extend(notes);
            self.own_project();
            (conv, false)
        } else if layout::is_manifest(&file) {
            // A program that has the folder open folds first: the files then hold its changes.
            let host = join_host(&file, let_in_wait(self.origin))?;
            let Loaded { mut project, conversion: conv, changed } = ProjectFolderStore::open(&file)?.load()?;
            let replayed = if host.is_some() { None } else { replay_journal(&file, &mut project) };
            self.replace(project, Some(file.clone()));
            self.changed = changed;
            if let Some(host) = host {
                if let Err(why) = &host {
                    self.warnings.push(why.clone());
                }
                self.host = Some(host);
                self.sent = self.last_step();
            }
            if let Some((base, replayed)) = replayed {
                // The folder lacks the replayed changes: the next write puts them there.
                if base.is_some() {
                    self.saved = base;
                }
                self.warnings.extend(replayed.notes());
                self.replay_conflicts = replayed.report.conflicts;
                self.replayed = Some((replayed.segments, replayed.seq));
            }
            self.read_undecided();
            (conv, false)
        } else {
            let bytes = std::fs::read(&file).map_err(|e| tr_fmt!("Cannot read {}: {}", file.display(), openecraft_i18n::io_error(&e)))?;
            let (prj, conv, is_archive) = openecraft_core::projects::read_file(&file, &bytes)?;
            self.warnings.extend(openecraft_core::archive::copies_note(&file));
            // Saving writes a project file, not the archive.
            self.replace(prj, (!is_archive).then(|| file.clone()));
            self.seen_file = (!is_archive).then(|| SeenFile::of(&file, &bytes));
            if is_archive {
                // Counts as saved: only changes made after opening are refused.
                self.saved = self.project.clone();
                self.archive = Some(file.clone());
            }
            (conv, is_archive)
        };
        self.raise = Some(upgrade);
        // An archive is never written over.
        if conv.converted() && !is_archive {
            self.older = Some(Older { path: file, conv: conv.clone(), upgrade });
        }
        // An MCP server hosts a folder no other program has open.
        self.host_folder(self.last_step());
        Ok(conv)
    }

    /// Before `target` is written: when it is the file of an older format the project was
    /// read from, or one the project now raises to the newest format, refuses without consent,
    /// otherwise keeps the original beside it first.
    fn keep_original(&mut self, target: &Path) -> Result<(), String> {
        self.keep_older(target)?;
        let Some(from) = self.raised_from(target) else { return Ok(()) };
        match self.raise {
            None => Ok(()),
            Some(Upgrade::Agreed) => openecraft_core::store::keep_original(target, from).map(|_| ()).map_err(|e| not_kept(target, &e)),
            Some(_) => Err(not_raised(target, from, self.raised_to())),
        }
    }

    /// The format of the file of the project at `target` when writing it raises that to the newest one.
    fn raised_from(&self, target: &Path) -> Option<openecraft_core::model::FileFormat> {
        self.path.as_deref().filter(|p| same_file(p, target))?;
        openecraft_core::store::raised_from(&openecraft_core::fsys::Native, target, self.project.as_ref()?)
    }

    /// The format a save raises the file of the project to.
    fn raised_to(&self) -> openecraft_core::model::FileFormat {
        self.project.as_ref().map_or(openecraft_core::model::NEWEST_FORMAT, |p| p.file_format())
    }

    /// [`Session::keep_original`] for a file opening converted from an older format.
    fn keep_older(&mut self, target: &Path) -> Result<(), String> {
        let Some(o) = self.older.as_ref().filter(|o| same_file(&o.path, target)) else { return Ok(()) };
        if o.upgrade != Upgrade::Agreed {
            return Err(self.not_written().unwrap_or_default());
        }
        backup_original(&o.path, &o.conv)?;
        self.older = None;
        Ok(())
    }

    /// Why the file of an older format the project was read from is not written, and what
    /// agrees to it; none when it may be written.
    pub fn not_written(&self) -> Option<String> {
        let Some(o) = self.older.as_ref() else {
            let path = self.path.as_deref().filter(|_| !matches!(self.raise, None | Some(Upgrade::Agreed)))?;
            return self.raised_from(path).map(|from| not_raised(path, from, self.raised_to()));
        };
        let name = o.path.display();
        let why = match o.upgrade {
            Upgrade::Ask => tr_fmt!("{} is in the older file format {} and is not written: open it or save it with upgrade to write it in format {} (the original is kept beside it)", name, o.conv.from, FORMAT),
            Upgrade::Convert => tr_fmt!("{} is in the older file format {} and is not written: convert it with convert_project to format {} first (the original is kept beside it)", name, o.conv.from, FORMAT),
            Upgrade::Agreed => return None,
        };
        Some(format!("{why}. {}", older_versions()))
    }

    /// The changes of a project folder that [`Session::commit`] could not write for want of
    /// consent: the answer of the tool says so, they are not dropped in silence.
    pub fn unwritten(&self) -> Option<String> {
        let folder = self.path.as_deref().is_some_and(layout::is_manifest);
        if folder && self.unsaved() { self.not_written() } else { None }
    }

    /// Agrees that the file of an older format the project was read from is written over
    /// (`save_project` with `upgrade`): the changes made since opening it stay.
    pub fn agree_upgrade(&mut self) {
        if self.raise.is_some() {
            self.raise = Some(Upgrade::Agreed);
        }
        if let Some(o) = &mut self.older {
            o.upgrade = Upgrade::Agreed;
        }
    }

    /// `path` was converted on disk (`convert_project`): the project read from it no longer
    /// writes over a file of an older format.
    /// `known`: it is the file of the open project and was as this run knows it before that ([`Session::knows_file`]); otherwise
    /// what is in it now is not what is open, and a save asks as before.
    pub fn converted_on_disk(&mut self, path: &Path, known: bool) {
        if self.older.as_ref().is_some_and(|o| same_file(&o.path, path)) {
            self.older = None;
        }
        // Written by this program: no change of another one.
        if known {
            self.seen_file = std::fs::read(path).ok().map(|bytes| SeenFile::of(path, &bytes));
        }
    }

    /// Whether `path` is the file of the open project and still as it was read or last saved.
    pub fn knows_file(&self, path: &Path) -> bool {
        self.seen_file.as_ref().is_some_and(|seen| seen.holds(path))
    }

    /// The project of the folder: the open one, or the one a branch left.
    pub fn main(&self) -> Result<&Project, String> {
        self.branch.as_ref().map_or_else(|| self.project(), |on| Ok(&on.main.project))
    }

    /// The manifest of the project folder, also while the session works on a branch of it.
    pub fn branch_manifest(&self) -> Option<PathBuf> {
        self.branch.as_ref().map(|on| on.manifest.clone()).or_else(|| self.path.clone().filter(|p| layout::is_manifest(p) && p.is_file()))
    }

    /// The branches start from the project as its folder has it: what is not written yet would be lost with a merge.
    /// The folder this run hosts is folded first: its steps are safe in the journal, but its files lag behind.
    fn folder_written(&mut self) -> Result<(), String> {
        if self.hosting.is_some() {
            self.fold_now()?;
        }
        if self.branch.is_none() && self.unsaved() {
            return Err(self.not_written().unwrap_or_else(|| tr("Save the project first: its folder does not have the last changes").into()));
        }
        Ok(())
    }

    /// Makes the branch `name` of the open project, which gives its ids after those of the branch from then on.
    /// With `limit` it is a subproject: limited to that section, which the project holds for it in a step of its own.
    pub fn make_branch(&mut self, branches: &openecraft_core::branch::Branches, name: &str, limit: Option<openecraft_core::collab::held::HeldSection>) -> Result<(), String> {
        self.folder_written()?;
        branches.create(name, self.project.as_mut().ok_or_else(no_project)?, limit.clone())?;
        // Without the record of the counter the next run would give the ids of the branch again.
        let made = self.keep_counter().and_then(|()| match limit {
            Some(limit) => crate::tools::edit_copy(self, "branch_create", |prj| {
                openecraft_core::collab::held::hold(&mut prj.subprojects, limit);
                Ok(())
            }),
            None => Ok(()),
        });
        made.inspect_err(|_| _ = branches.discard(name))
    }

    /// Works on `branch` from now on: its project replaces the open one, which waits with its files. A failure changes
    /// nothing. A folder this run hosts is folded and let go: the journal takes no step of a branch, and the other
    /// programs get no answer from its project; one of them may host the folder meanwhile.
    pub fn enter_branch(&mut self, branch: openecraft_core::branch::Stored) -> Result<(), String> {
        self.folder_written()?;
        let manifest = self.branch_manifest().ok_or_else(|| tr("Branches need a project folder").to_string())?;
        let head = branch.branch.head(self.main()?)?;
        self.back_to_project()?;
        self.leave_hosting();
        let project = self.project.replace(head).ok_or_else(no_project)?;
        let mut history = History::new(self.project.as_ref().unwrap());
        history.limit_by(openecraft_core::settings::undo_steps);
        let main = Main {
            project,
            told: std::mem::replace(&mut self.told, openecraft_api::Told::at(&history)),
            history: self.history.replace(history),
            historied: self.historied,
            saved: std::mem::replace(&mut self.saved, self.project.clone()),
            tracked: self.tracked.take(),
            working: self.working.take(),
            rows_checked: self.rows_checked,
            older: self.older.take(),
            raise: self.raise.take(),
            replayed: self.replayed.take(),
            replay_conflicts: std::mem::take(&mut self.replay_conflicts),
            kept: std::mem::take(&mut self.kept),
            host: self.host.take(),
        };
        self.path = None;
        self.simulation = None;
        self.forget_parts_index();
        self.branch = Some(OnBranch { branch, manifest, main });
        Ok(())
    }

    /// Back on the project the branch left, with its history. Stays on a branch that cannot be written: its last changes
    /// would be lost. Returns the branch's name. An MCP server hosts the folder again, read anew when another program
    /// changed it meanwhile, or joins the program that has it open now.
    pub fn leave_branch(&mut self) -> Result<Option<String>, String> {
        let left = self.back_to_project()?;
        if left.is_some() {
            self.host_again();
        }
        Ok(left)
    }

    /// [`Session::leave_branch`] without a look at the folder.
    fn back_to_project(&mut self) -> Result<Option<String>, String> {
        self.write_branch()?;
        let Some(OnBranch { branch, manifest, main }) = self.branch.take() else { return Ok(None) };
        self.project = Some(main.project);
        self.history = main.history;
        self.historied = main.historied;
        self.told = main.told;
        self.saved = main.saved;
        self.tracked = main.tracked;
        self.working = main.working;
        self.rows_checked = main.rows_checked;
        self.older = main.older;
        self.raise = main.raise;
        self.replayed = main.replayed;
        self.replay_conflicts = main.replay_conflicts;
        self.kept = main.kept;
        self.host = main.host;
        self.path = Some(manifest);
        self.simulation = None;
        self.forget_parts_index();
        Ok(Some(branch.branch.name))
    }

    /// The project of the branch the session works on with what the project changed since the start of the branch, for the
    /// step [`openecraft_core::collab::held::BRANCH_UPDATE`] (`Branch::update`); `None` when there is nothing new. The project is
    /// read from its folder: another program may have changed it since the branch left it. `preview`: the project will not be
    /// used, and no ids are left free for it.
    pub fn updated_branch(&mut self, above: u64, take: &BTreeMap<String, Side>, preview: bool) -> Result<Option<Project>, Vec<BranchConflict>> {
        let fail = |place: String| vec![BranchConflict { file: String::new(), place }];
        let (Some(on), Some(prj)) = (&mut self.branch, &self.project) else { return Err(fail(no_project())) };
        let mut main = ProjectFolderStore::open(&on.manifest).and_then(|store| store.peek()).map_err(fail)?.project;
        main.normalize();
        openecraft_core::line::migrate(&mut main);
        main.go_on_as(&on.main.project.working_copy());
        let head = on.branch.update(prj, &mut main, take, above)?;
        if preview {
            return Ok(head);
        }
        // The project gives its ids after those of the branch, also in the next run.
        on.main.project.go_on_as(&main.working_copy());
        if let Some((key, _)) = on.main.working.as_ref().filter(|_| head.is_some() && !self.dry_run) {
            working_copy::keep_here(&on.main.project, key).map_err(fail)?;
        }
        Ok(head)
    }

    /// Writes what the branch changed, if the session works on one.
    fn write_branch(&mut self) -> Result<(), String> {
        let (Some(on), Some(prj)) = (&mut self.branch, &self.project) else { return Ok(()) };
        if self.dry_run || self.saved.as_ref() == Some(prj) {
            return Ok(());
        }
        on.branch.write(prj)?;
        self.saved = self.project.clone();
        Ok(())
    }

    /// Whether a project may be written to `path`. An AI agent writes over no file but that of the project it has open from
    /// there, as it is there: another one, or an older state, would bring back what a person changed since (a signature taken
    /// away, a policy), which no step shows. Kept on a branch it writes to new files only.
    pub fn may_replace(&self, path: &Path) -> Result<(), String> {
        if !path.exists() {
            return Ok(());
        }
        if let Some(branch) = &self.mcp_branch {
            return Err(crate::mcp::only_branch(branch));
        }
        if self.origin != engine::Origin::Mcp {
            return Ok(());
        }
        let refused = |text: String| Err(openecraft_api::coded(openecraft_api::ErrorKind::Refused, text));
        if !self.path.as_deref().is_some_and(|own| same_file(own, path)) {
            return refused(tr_fmt!("{} exists already, and an AI agent writes over no other project: open that project again, choose a new file or use copy_project for a backup", path.display()));
        }
        // Whether the file is as it was read is looked at by the save itself (`seen_file::write`).
        Ok(())
    }

    /// Whether an AI agent may write `prj` over what another program has written to its file `path`: not when that would complete
    /// or bring back what stays with a person, or change check settings, which no step of the agent shows.
    fn may_overwrite(&self, path: &Path, theirs: &[u8], prj: &Project) -> Result<(), String> {
        let (before, _) = openecraft_core::archive::read_project(theirs)?;
        let mut after = prj.clone();
        let judged = openecraft_core::signoff::settle_file(&before, &mut after, &self.program_name(), "");
        // What a person accepted, or was to decide, would be gone without a step that says so.
        let (theirs, ours) = (&before.check_settings, &prj.check_settings);
        let kept = theirs.accepted.iter().all(|a| ours.accepted.contains(a)) && theirs.suggestions.iter().all(|s| ours.suggestions.contains(s));
        if judged.is_ok() && kept && after == *prj {
            return Ok(());
        }
        let text = tr_fmt!("{} was changed by another program, also in sign-offs or check settings, and an AI agent does not write over these: save the project as another file or open it again", path.display());
        Err(openecraft_api::coded(openecraft_api::ErrorKind::Refused, judged.err().map_or(text.clone(), |why| format!("{text}. {why}"))))
    }

    /// [`Session::may_replace`] for a project that is not the open one: an agent writes it to a new file only.
    pub fn may_replace_other(&self, path: &Path) -> Result<(), String> {
        if self.origin == engine::Origin::Mcp && path.exists() {
            return Err(openecraft_api::coded(openecraft_api::ErrorKind::Refused, tr_fmt!("{} exists already, and an AI agent writes over no other project: open that project again, choose a new file or use copy_project for a backup", path.display())));
        }
        Ok(())
    }

    /// Saves to `path`, or to the file of the project. Returns the file.
    pub fn save(&mut self, path: Option<&str>) -> Result<PathBuf, String> {
        if self.dry_run {
            return Err(tr("A dry run writes no project").into());
        }
        if let Some(on) = &self.branch {
            return Err(tr_fmt!("The branch {} is saved by itself; switch back to the project to save it", on.branch.branch.name));
        }
        // Files written beside the program that has the other folder open would be another program's to it.
        if let Some(other) = path.filter(|p| self.hosted_by_another(Path::new(p))) {
            return Err(tr_fmt!("{} is open in another program: close it there or choose another place", other));
        }
        if let Some(path) = path.map(Path::new).or(self.path.as_deref()) {
            self.may_replace(path)?;
        }
        let saved = self.save_as(path);
        // Not saved elsewhere: the folder this run let go for it is hosted again (or joined).
        if saved.is_err() {
            self.host_folder(self.last_step());
        }
        saved
    }

    fn save_as(&mut self, path: Option<&str>) -> Result<PathBuf, String> {
        self.forget_parts_index();
        if self.host.is_some() {
            let own = self.path.clone().ok_or_else(no_project)?;
            // The folder the host writes: the host takes the steps.
            if path.is_none_or(|p| same_file(Path::new(p), &own)) {
                self.forward()?;
                // Unless the host went: the run writes the folder alone then.
                if self.host.is_some() {
                    return Ok(own);
                }
            } else {
                // Saved elsewhere: the run works on that project alone from now on.
                self.host = None;
            }
        }
        if self.hosting.is_some() {
            let own = self.path.clone().ok_or_else(no_project)?;
            // The folder this run hosts: its journal is folded into the files.
            if path.is_none_or(|p| same_file(Path::new(p), &own)) {
                self.fold_now()?;
                return Ok(own);
            }
            // Saved elsewhere: this folder gets what it lacks first.
            self.leave_hosting();
        }
        // Devices placed in any way get their hidden id in the file: on a copy, which becomes the project once it is
        // written. A project whose devices all have their ids is written as it is.
        let synced = match self.project()?.complete() {
            std::borrow::Cow::Owned(prj) => Some(prj),
            std::borrow::Cow::Borrowed(_) => None,
        };
        let no_file = || match &self.archive {
            Some(a) => tr_fmt!("{} is an archive: pass a path to save the project as a project file", a.display()),
            None => tr("The project has no file yet: pass a path").to_string(),
        };
        let path = path.map(PathBuf::from).or_else(|| self.path.clone()).ok_or_else(no_file)?;
        self.keep_original(&path)?;
        // Another file than the one it was read from: the project is this session's there.
        let new = !self.path.as_deref().is_some_and(|p| same_file(p, &path));
        // Saved as another file: a project of its own, with an ID of its own (that of a
        // project folder saved over), as a copy of a shared project; a project without an ID gets one with its first file.
        let before = self.project()?.info.id.clone();
        let renew = if self.path.is_some() { new } else { before.is_empty() || self.shared.is_some() };
        if renew {
            self.take_project_id(layout::id_at(&path));
        }
        let id = self.project()?.info.id.clone();
        let synced = synced.map(|mut prj| {
            prj.info.id = id;
            prj
        });
        let saved = self.write_to(path, synced).inspect_err(|_| self.take_project_id(before.clone()))?;
        if new {
            self.raise = None;
        }
        Ok(saved)
    }

    /// Writes the project to `path` ([`Session::save`]): as `synced`, if its devices got their ids.
    fn write_to(&mut self, path: PathBuf, synced: Option<Project>) -> Result<PathBuf, String> {
        // Before the lines they came from count as written.
        self.keep_undecided()?;
        let prj = synced.as_ref().or(self.project.as_ref()).ok_or_else(no_project)?;
        // The record of the counter before the files that hold the new ids: without it they are not written.
        self.keep_counter_of(prj)?;
        if layout::is_manifest(&path) {
            let own = self.saved.is_some() && self.path.as_deref() == Some(path.as_path());
            // A new folder in its place would hold no project another program could find.
            if own && !path.is_file() {
                return Err(layout::gone_folder(&path));
            }
            // A new manifest makes a folder of its own: `create` refuses one with other files in it.
            let (path, saved) = if path.is_file() {
                self.writer.set_origin(self.origin);
                self.writer.command = "save_project".into();
                let store = ProjectFolderStore::open(&path)?;
                let mut store = if own { store.whole() } else { store };
                if own && self.runs_again {
                    store = store.as_read();
                }
                // The journal lines another project left there are not replayed over this one.
                let same = own || self.path.as_deref().is_some_and(|p| same_file(p, &path));
                let written = if same { store.save_with(prj, Some(&mut self.writer)) } else { store.save_over(prj, Some(&mut self.writer)) };
                if own && !written.as_ref().err().is_some_and(|e| says_nothing_is_written(e)) {
                    self.runs_again = false;
                }
                match written {
                    Err(e) if own && self.runs_again && is_changed_elsewhere(&e) => {
                        self.outdated = true;
                        return Err(e);
                    }
                    // The files of others are read, and the changes made here are made on them.
                    Err(e) if own && is_changed_elsewhere(&e) => return self.save_over_others(path, e),
                    saved => (path, saved?),
                }
            } else {
                let path = layout::place(&path);
                ProjectFolderStore::create(&path, prj)?;
                (path, Saved::default())
            };
            let same = self.path.as_deref() == Some(path.as_path());
            if saved.foreign > 0 {
                // Another program changed files of the folder meanwhile: they were
                // kept, the project is read again with them and they are listed.
                let Loaded { project, changed, .. } = ProjectFolderStore::open(&path)?.load()?;
                // The run's changes are in the files all the same: into the history before the log starts anew.
                if let Some(dir) = path.parent().filter(|_| same) {
                    if let Some((segments, seq)) = self.replayed.take() {
                        drop_replayed(dir, &segments, seq);
                    }
                    self.keep_history(dir);
                }
                self.replace_tracked(project, Some(path.clone()), None);
                self.changed = changed;
            } else {
                // The folder the journal was replayed from holds the replayed changes now.
                if let Some((segments, seq)) = self.replayed.take().filter(|_| same) {
                    if let Some(dir) = path.parent() {
                        drop_replayed(dir, &segments, seq);
                    }
                }
                self.written(synced);
                // The steps since the last write are in the folder now; another folder starts without them.
                match path.parent().filter(|_| same) {
                    Some(dir) => self.keep_history(dir),
                    None => self.historied = self.last_step(),
                }
                self.take_drawings(Some(&path));
                self.changed.clear();
                self.path = Some(path.clone());
                self.work_on_copy();
            }
            // An MCP server hosts the folder it saved to.
            self.host_folder(self.last_step());
            return Ok(path);
        }
        if !is_split_index(&path) {
            let agent = self.origin == engine::Origin::Mcp;
            let judge = |theirs: &[u8]| if agent { self.may_overwrite(&path, theirs, prj) } else { Ok(()) };
            let overwrite: Option<seen_file::Judge> = if self.overwrite_changed { Some(&judge) } else { None };
            let written = seen_file::write_judged(&path, prj.checked_json()?.as_bytes(), self.seen_file.as_ref(), overwrite, || Ok(())).map_err(|e| self.not_saved(e))?;
            self.warnings.extend(written.note());
            self.seen_file = Some(written.seen);
            self.written(synced);
            self.historied = self.last_step();
            self.take_drawings(None);
            self.path = Some(path.clone());
            // A project file: no folder that could be a copy.
            self.copies.check(Some(&path));
            return Ok(path);
        }
        let saved = FolderStore::save_to(&path, prj, &mut self.tracked)?;
        self.warnings.extend(self.tracked.iter().flat_map(|seen| seen.notes().to_vec()));
        // Another program changed files of the folder meanwhile (git): they were
        // kept and are taken over into the project and its undo steps, which
        // must not take back the changes of others. Read before the ids are a step: a failure records none.
        let foreign = if saved.foreign > 0 {
            let names = self.tracked.as_ref().map(|t| t.foreign().clone()).unwrap_or_default();
            let store = FolderStore::open(&path)?;
            let disk = store.load()?.project;
            Some((names, disk, store.into_seen()))
        } else {
            None
        };
        self.written(synced);
        self.take_drawings(None);
        if let Some((names, disk, tracked)) = foreign {
            if let (Some(history), Some(prj)) = (&mut self.history, &mut self.project) {
                let after = |p: &Project| openecraft_core::storage::take_over(p, &disk, &names);
                // The files do not tell who changed them.
                history.rebase_over(prj, &after, &after, Some(&|_| Some((engine::UNKNOWN, Default::default()))));
            }
            self.tracked = tracked;
            self.saved = self.project.clone();
        }
        self.path = Some(path.clone());
        self.work_on_copy();
        Ok(path)
    }

    /// A project folder takes every change at once: the changes of `project` since
    /// the last write go into the folder. A failed write leaves the project unsaved,
    /// so that `write_back` tries again with a full save and reports the error.
    fn write_folder(&mut self) {
        if self.dry_run || self.hold_writes {
            return;
        }
        if let Err(e) = self.write_branch() {
            self.warnings.push(e);
        }
        // Not on a branch: the host waits with the project it left.
        if self.host.is_some() {
            if let Err(e) = self.forward() {
                self.refused = Some(e);
            }
            // Unless the host went: the run writes the folder alone then.
            if self.host.is_some() {
                return;
            }
        }
        // The folder this run hosts: a line of its journal now, the files in a fold.
        if self.hosting.is_some() {
            self.journal_steps();
            if self.fold_due_in() == Some(std::time::Duration::ZERO) {
                if let Err(e) = self.fold() {
                    self.warnings.push(e);
                }
            }
            return;
        }
        // Another program changed the same values: nothing is written before that is told.
        if self.refused.is_some() {
            return;
        }
        let (Some(path), Some(prj), Some(saved)) = (self.path.as_ref().filter(|p| layout::is_manifest(p) && p.is_file()), &self.project, &self.saved) else { return };
        if prj == saved {
            return;
        }
        // Without consent the folder of an older format stays as it is: `write_back` names what to do.
        let path = path.clone();
        if let Err(why) = self.keep_original(&path) {
            // With consent the original could not be kept.
            if self.not_written().is_none() {
                self.warnings.push(why);
            }
            return;
        }
        for _ in 0..FOREIGN_TRIES {
            match self.commit_folder(&path) {
                // Another program changed files the run changes too: nothing was written.
                Err(e) if is_changed_elsewhere(&e) => {
                    if self.runs_again {
                        self.outdated = true;
                        self.refused = Some(e);
                        return;
                    }
                    if let Err(e) = self.redo_over_files(&path) {
                        self.refused = Some(e);
                        return;
                    }
                }
                // After an error the project stays unsaved: `write_back` tries a full save, which reports it.
                _ => return,
            }
        }
    }

    /// A command runs again only while nothing of it can be on the disk, the journal of a save included: a save that was made,
    /// or stopped in any other way than by finding the files changed or in use, may be, and run again its change would be
    /// made twice. What follows is merged then.
    fn may_run_again<T>(&mut self, result: &Result<T, String>) {
        if !result.as_ref().err().is_some_and(|e| says_nothing_is_written(e)) {
            self.runs_again = false;
        }
    }

    /// Writes what the project has and the files of its folder `path` lack, all of it or nothing
    /// ([`ProjectFolderStore::whole`]).
    fn commit_folder(&mut self, path: &Path) -> Result<(), String> {
        let (Some(prj), Some(saved)) = (&self.project, &self.saved) else { return Ok(()) };
        // The files as read may name other rows than the project has (an older format, rows that loading joined): the first write puts them right.
        let checked = self.rows_checked;
        // The record of the counter before the files that hold the new ids.
        if let Some((key, _)) = &self.working {
            working_copy::keep_here(prj, key)?;
        }
        // The client number registered on reading is not in the folder yet.
        let mut base = saved.clone();
        if let Some((_, true)) = self.working {
            base.clients.0.retain(|c| c.number != prj.client);
        }
        // The line names the last step that changed library items.
        if let Some(history) = &self.history {
            self.writer.follow(history.log(), self.origin);
        }
        self.writer.client = prj.client;
        let store = ProjectFolderStore::open(path)?.whole();
        let mut store = if self.runs_again { store.as_read() } else { store };
        let stale = !checked && store.pages_stale(&base)?;
        let changes = store.changes(Some(&base), prj, stale)?;
        self.keep_undecided()?;
        let written = store.commit_folded(&changes, None, &openecraft_core::store::fold::Retry::default(), Some(&mut self.writer));
        self.recorded = written.as_ref().is_err_and(|stopped| stopped.journaled);
        let written = written.map_err(|stopped| stopped.error);
        self.may_run_again(&written);
        written?;
        self.saved = self.project.clone();
        self.rows_checked = true;
        if let Err(e) = self.settle_undecided() {
            self.warnings.push(e);
        }
        if let (Some((segments, seq)), Some(dir)) = (self.replayed.take(), path.parent()) {
            drop_replayed(dir, &segments, seq);
        }
        // After the replayed lines: the run's lines are numbered after them.
        if let Some(dir) = path.parent() {
            self.keep_history(dir);
        }
        if let Some((_, registered)) = &mut self.working {
            *registered = false;
        }
        // An MCP server that took the folder over from a host that went hosts it from now on.
        self.host_folder(self.last_step());
        Ok(())
    }

    /// The error `e` of a save of the project file; when another program changed the file, with the steps that are not saved
    /// and what can be done.
    fn not_saved(&self, e: String) -> String {
        if !is_changed_elsewhere(&e) {
            return e;
        }
        let entries = self.history.as_ref().map(|h| h.log().entries()).unwrap_or_default();
        let mut steps: Vec<String> = Vec::new();
        for step in entries.iter().filter(|e| e.seq > self.historied).map(|e| step_txn(e).command) {
            if !steps.contains(&step) {
                steps.push(step);
            }
        }
        let steps = steps.join(", ");
        if self.hosts {
            return tr_fmt!("{}. Not saved: {}. The project stays open with these changes: save it as another file (save_project with path), or write over the file with overwrite_changed, which keeps the other version beside it", e, steps);
        }
        tr_fmt!("{}. Not saved: {}. Run the command again, which reads the file as it is now, or with --overwrite_changed, which writes over it and keeps the other version beside it", e, steps)
    }

    /// Saves the project to its folder `path`, where another program changed files ([`Session::redo_over_files`]); `e` when
    /// it does not stop changing them.
    fn save_over_others(&mut self, path: PathBuf, mut e: String) -> Result<PathBuf, String> {
        for _ in 0..FOREIGN_TRIES {
            self.redo_over_files(&path)?;
            match self.commit_folder(&path) {
                Ok(()) => return Ok(path),
                Err(again) if is_changed_elsewhere(&again) => e = again,
                Err(other) => return Err(other),
            }
        }
        Err(e)
    }

    /// Whether the last command was not written because another program changed the files it was made on, once.
    pub fn take_outdated(&mut self) -> bool {
        assert!(!self.outdated || self.runs_again, "something of the command may be written");
        std::mem::take(&mut self.outdated)
    }

    /// Reads the folder `path` again, whose files another program changed, and makes what was changed here since the last
    /// write again on it, as one step. Where both changed one value nothing is written: an error of the kind
    /// `changed_elsewhere` names the values. A run of the command line then has the project of the files; an MCP server,
    /// which stays, keeps its other changes, and the conflicts wait for `take_replayed`.
    fn redo_over_files(&mut self, path: &Path) -> Result<(), String> {
        let (Some(before), Some(now)) = (self.saved.clone(), self.project.clone()) else { return Err(no_project()) };
        // Named as the last step, but for one that is judged more leniently than the others it is joined with.
        let steps: Vec<String> = self.history.iter().flat_map(|h| h.log().entries()).filter(|e| e.seq > self.historied).map(|e| step_txn(e).command).collect();
        let lenient = |c: &&String| matches!(c.as_str(), "branch_merge" | "replay_conflicts") || c.as_str() == openecraft_core::collab::held::BRANCH_UPDATE;
        let command = steps.iter().rev().find(|c| !lenient(c)).or(steps.last()).cloned().unwrap_or_default();
        let own = self.history.as_ref().is_some_and(|h| redo::of_programs(h.log().entries(), &before, &now));
        let loaded = ProjectFolderStore::open(path)?.load()?;
        let waiting = std::mem::take(&mut self.replay_conflicts);
        let (replayed, raise, kept) = (self.replayed.take(), self.raise, std::mem::take(&mut self.kept));
        self.replace_tracked(loaded.project, Some(path.to_path_buf()), None);
        self.changed = loaded.changed;
        (self.replayed, self.raise, self.kept) = (replayed, raise, kept);
        let prj = self.project()?;
        let (next, mut report) = replay::redo(prj, &before, &now, 0);
        report.conflicts.iter_mut().for_each(|c| c.program = own);
        let (changed, left_out) = (report.changed(), conflict_texts(&next, &report.conflicts));
        self.replay_conflicts = openecraft_session::conflicts::join(waiting, report.conflicts, &now, &next);
        self.warnings.push(replay::redone_note(self.changed.len().max(1)));
        let made = changed && (left_out.is_empty() || self.hosts);
        let released = if made { released_meanwhile(&before, self.project()?, &next) } else { Vec::new() };
        if !released.is_empty() {
            return Err(openecraft_api::coded(openecraft_api::ErrorKind::Locked, tr_fmt!("Not saved: pages were released in {} meanwhile, and a released page is not changed: {}", path.display(), released.join(", "))));
        }
        if made {
            // Judged again by what the project says now: a person may have protected something or changed what a program may do.
            self.edit_typed(&command, |_| Ok((next, ()))).map_err(|why| {
                let text = tr_fmt!("{}. Another program changed files of the project meanwhile, and the change made here was not saved", why);
                openecraft_api::coded(openecraft_api::kind_of(&why), text)
            })?;
        }
        if !left_out.is_empty() {
            return Err(openecraft_api::coded(openecraft_api::ErrorKind::ChangedElsewhere, tr_fmt!("Not saved: another program changed the same values in {} meanwhile, which has its values. The changes not saved: {}", path.display(), left_out.join("; "))));
        }
        Ok(())
    }

    /// Whether another program hosts the project folder: it writes its files.
    pub fn follows_host(&self) -> bool {
        self.host.is_some()
    }

    /// Sends the steps the host of the project folder does not have yet (undo and redo as
    /// such) to it, which applies and journals them: the run writes no file of the folder.
    /// When the host refuses one (a value it changed meanwhile), the project is read again
    /// from the folder after its fold, so the next tool works on what the host has; when
    /// it does not answer, the steps stay unsaved.
    fn forward(&mut self) -> Result<(), String> {
        if let Some(Ok(client)) = &mut self.host {
            client.author.clone_from(&self.writer.author);
        }
        let client = match &mut self.host {
            None => return Ok(()),
            Some(Err(why)) => return Err(why.clone()),
            Some(Ok(client)) => client,
        };
        let Some(h) = &self.history else { return Ok(()) };
        let entries = h.log().entries();
        // The log starts anew with a replacement.
        let after = if entries.last().map_or(0, |e| e.seq) < self.sent { 0 } else { self.sent };
        let steps: Vec<(u64, engine::Txn)> = match (entries.first(), entries.last(), &self.saved) {
            // The log keeps the last steps only and lost some the host lacks (a long script writes
            // once, after its last step): what they changed together goes as one.
            (Some(first), Some(last), Some(saved)) if first.seq > after + 1 => {
                let ops: Vec<Op> = engine::diff(saved, h.committed()).into_iter().map(Op::Typed).collect();
                let txn = engine::Txn { command: "run_script".into(), sent: String::new(), ops, ..last.txn.clone() };
                if txn.ops.is_empty() { Vec::new() } else { vec![(last.seq, txn)] }
            }
            _ => entries.iter().filter(|e| e.seq > after).map(|e| (e.seq, step_txn(e))).collect(),
        };
        // A run that changes the project shows its admission; one that only reads leaves none in the folder.
        if !steps.is_empty() {
            client.admit(&openecraft_core::fsys::Native);
            if let Some(dir) = self.path.as_deref().and_then(Path::parent) {
                self.stay.take_if(|stay| !stay.is_in(dir));
                self.stay.get_or_insert_with(|| openecraft_core::store::share::Stay::new(dir));
            }
        }
        let mut sent = after;
        let mut refused = None;
        let wait = let_in_wait(self.origin);
        for (seq, txn) in &steps {
            let again = self.asked.take().filter(|(step, asked)| step == seq && engine::Txn { sent: txn.sent.clone(), ..asked.clone() } == *txn);
            let txn = again.map_or_else(|| engine::Txn { sent: format!("{:016x}", openecraft_core::uuid::random()), ..txn.clone() }, |(_, asked)| asked);
            self.asked = Some((*seq, txn.clone()));
            match until_let_in(client, wait, || client.apply(&txn)) {
                Ok(_) => {
                    sent = *seq;
                    self.asked = None;
                }
                Err(e) => {
                    refused = Some(e);
                    break;
                }
            }
        }
        self.sent = sent;
        let Some(e) = refused else {
            self.saved = self.project.clone();
            return Ok(());
        };
        // Not answered: nothing taken, tried again with the next write. Refused: the host has the steps before it, and its own changes.
        let (e, path) = match (e, self.path.clone()) {
            (local::Failed::Unanswered(why) | local::Failed::OtherKey(why), _) if sent == after => return self.rejoin(why),
            // Not let in yet: the steps wait for the next write.
            (local::Failed::Waiting(_, why), _) => return Err(why),
            (e, None) => return Err(e.to_string()),
            (e, Some(path)) => (e.to_string(), path),
        };
        // Read again in the same stay.
        let stay = self.stay.take();
        let opened = self.open(&path.to_string_lossy());
        self.stay = stay;
        match opened {
            Ok(_) => Err(tr_fmt!("{}: the project was read again from the program that has it open", e)),
            Err(again) => Err(format!("{e}\n{again}")),
        }
    }

    /// The host took none of the steps (`why`): a host that went (the editor closed) leaves the
    /// folder to the run, which writes it alone from now on (the host has the steps it took in
    /// its history); a program that hosts it anew (the editor opened it again) is joined and
    /// takes the steps. A host still there that does not answer keeps them unsaved.
    fn rejoin(&mut self, why: String) -> Result<(), String> {
        let Some(Ok(before)) = &self.host else { return Err(why) };
        let Some(dir) = self.path.as_deref().and_then(Path::parent) else { return Err(why) };
        match local::Client::join_waiting(&openecraft_core::fsys::Native, dir) {
            Ok(local::Join::Alone) => {
                self.host = None;
                self.historied = self.sent;
                // The run writes the folder alone first: a step the host journaled before it went
                // without an answer is in its journal and in the project, and a journal of this
                // run must not hold it a second time. An MCP server hosts the folder after that write.
                self.take_over_folder();
                Ok(())
            }
            Ok(local::Join::Joined(client)) if client.host != before.host => {
                self.host = Some(Ok(client));
                self.forward()
            }
            _ => Err(why),
        }
    }

    /// The host went and the run writes the project folder alone: the files are the base of
    /// its next write, and what they lack of the host's journal (a host killed before its
    /// fold) is replayed over the project first, as a change no undo takes back; the next
    /// write puts it into the files with the run's steps and drops the replayed segments.
    fn take_over_folder(&mut self) {
        let Some(path) = self.path.clone() else { return };
        let Ok(Loaded { project: mut disk, .. }) = ProjectFolderStore::open(&path).and_then(|store| store.load()) else { return };
        disk.normalize();
        let pending = path.parent().and_then(|dir| replay::pending(&openecraft_core::fsys::Native, dir).ok()).filter(|p| !p.is_empty() || !p.segments().is_empty());
        let mut left = redo::Left::default();
        if let (Some(mut pending), Some(h), Some(prj)) = (pending, &mut self.history, &mut self.project) {
            if changed_elsewhere(&path) {
                pending.judge(prj, &|before, after, line| gate(self.plugins.rights(), before, after, line));
            }
            left = pending.take_left();
            let report = pending.replay_over(&mut prj.clone());
            if report.changed() {
                h.rebase(prj, |p| {
                    let mut p = p.clone();
                    pending.replay_over(&mut p);
                    p
                });
                self.warnings.push(tr_fmt!("{} changes of the operation journal were not in the files yet: they were replayed", report.applied + report.merged));
            }
            self.replayed = Some((pending.segments().to_vec(), pending.max_seq()));
        }
        self.saved = Some(disk);
        self.rows_checked = false;
        self.read_undecided();
        self.warnings.extend(redo::notes(&left.conflicts, &left.refused));
        self.wait_for_user(left.conflicts);
    }

    /// The project folder whose conflicts this run keeps ([`undecided`]); the program that hosts a folder keeps its own.
    fn undecided_in(&self) -> Option<PathBuf> {
        self.path.as_deref().filter(|p| layout::is_manifest(p) && self.host.is_none()).and_then(Path::parent).map(Path::to_path_buf)
    }

    /// Writes the conflicts found beside the journal of the folder: before the write that counts their lines as done.
    pub(super) fn keep_undecided(&mut self) -> Result<(), String> {
        let new: Vec<Conflict> = self.replay_conflicts.iter().filter(|c| !self.kept.iter().any(|k| k.is(c))).cloned().collect();
        let Some(dir) = self.undecided_in().filter(|_| !new.is_empty()) else { return Ok(()) };
        undecided::add(&openecraft_core::fsys::Native, &dir, &new)?;
        self.kept.extend(new);
        Ok(())
    }

    /// Takes those that were decided out of the file: once the files hold what was taken.
    pub(super) fn settle_undecided(&mut self) -> Result<(), String> {
        self.keep_undecided()?;
        let decided = self.kept.iter().any(|k| !self.replay_conflicts.iter().any(|c| k.is(c)));
        let Some(dir) = self.undecided_in().filter(|_| decided) else { return Ok(()) };
        undecided::settle(&openecraft_core::fsys::Native, &dir, &self.kept, &self.replay_conflicts)?;
        self.kept.clone_from(&self.replay_conflicts);
        Ok(())
    }

    /// The conflicts that wait in the folder wait here, with those its journal gave on opening.
    fn read_undecided(&mut self) {
        let Some(dir) = self.undecided_in() else { return };
        let kept = match undecided::read(&openecraft_core::fsys::Native, &dir) {
            Ok(kept) if kept.is_empty() => return,
            Ok(kept) => kept,
            Err(e) => return self.warnings.push(e),
        };
        let Some(prj) = &self.project else { return };
        self.kept.clone_from(&kept);
        self.replay_conflicts = openecraft_session::conflicts::with_kept(kept, std::mem::take(&mut self.replay_conflicts), prj);
    }

    /// Adds the conflicts `found` over the project as it is now to those that wait.
    fn wait_for_user(&mut self, found: Vec<Conflict>) {
        let Some(prj) = self.project.as_ref().filter(|_| !found.is_empty()) else { return };
        let mut report = engine::replay::Report { conflicts: found, ..Default::default() };
        report.settle(prj);
        self.replay_conflicts = openecraft_session::conflicts::join(std::mem::take(&mut self.replay_conflicts), report.conflicts, prj, prj);
    }

    /// The number of the last step of the log of the undo history; 0 without one.
    fn last_step(&self) -> u64 {
        self.history.as_ref().and_then(|h| h.log().entries().last().map(|e| e.seq)).unwrap_or(0)
    }

    /// Keeps the steps written to the project folder of `dir` since the last write (undo and
    /// redo as such) in its history, in the segment of the runs of the command line of today
    /// and the branch of git ([`folder_history::record_run`]), naming the author of the
    /// revision lines. An error is a warning: the
    /// changes are in the files, and the steps are tried again with the next write.
    fn keep_history(&mut self, dir: &Path) {
        let (Some(h), Some(prj)) = (&self.history, &self.project) else { return };
        let entries = h.log().entries();
        let last = entries.last().map_or(0, |e| e.seq);
        // The log starts anew with a replacement.
        if last < self.historied {
            self.historied = 0;
        }
        let txns: Vec<engine::Txn> = entries
            .iter()
            .filter(|e| e.seq > self.historied)
            .map(step_txn)
            .collect();
        let fs = openecraft_core::fsys::Native;
        let session = folder_history::run_session(folder_history::git_branch(&fs, dir).as_deref());
        // The history and the folded number are written by one program at a time too; without the turn it is tried all the same.
        let _turn = openecraft_core::store::fold::turn(&fs, dir);
        match folder_history::record_run(&fs, dir, prj.client, &session, &self.writer.author, &txns, openecraft_core::uuid::now_ms()) {
            Ok(_) => self.historied = last,
            Err(e) => self.warnings.push(tr_fmt!("The history of the project folder cannot be written: {}", openecraft_i18n::io_error(&e))),
        }
    }

    /// The project was saved to a project folder or split project: from now on it is a
    /// working copy of it and creates its objects as this computer's client number. Its
    /// registration is written with the next change.
    fn work_on_copy(&mut self) {
        self.working = None;
        self.copies.check(self.path.as_deref());
        let Some(key) = self.path.as_deref().and_then(layout::working_key) else { return };
        let Some(prj) = self.project.as_mut() else { return };
        let registered = prj.work_here(&key);
        // The registration is no step: the committed project and the undo steps take it too, as the editor does.
        if let Some(h) = &mut self.history {
            let committed = h.committed();
            if (committed.client, &committed.clients) != (prj.client, &prj.clients) {
                let copy = prj.working_copy();
                h.rebase(prj, |p| {
                    let mut p = p.clone();
                    p.go_on_as(&copy);
                    p
                });
            }
        }
        if let (true, Some(saved)) = (registered, self.saved.as_mut()) {
            // Nor is it a change of its own: the next write takes it along.
            saved.clients = prj.clients.clone();
            saved.client = prj.client;
            saved.next_id = prj.next_id;
            saved.id_floor = prj.id_floor.clone();
        }
        self.working = Some((key, registered));
    }

    /// Gives the open project folder a new project ID; it then creates its objects under
    /// a client number registered with the new ID. The counter of the old ID is kept
    /// first: the folder it was copied from goes on with it. Returns the new ID.
    pub fn new_project_id(&mut self) -> Result<String, String> {
        if let Some(path) = self.path.clone() {
            self.keep_older(&path)?;
        }
        let id = copies::renew(self.path.as_deref(), || self.keep_counter())?;
        self.take_project_id(id.clone());
        self.work_on_copy();
        Ok(id)
    }

    /// The project takes the project ID `id`, the base of the GUIDs of its objects in
    /// exchange files: no step of its own, nor a change to save.
    fn take_project_id(&mut self, id: String) {
        let Some(prj) = self.project.as_mut() else { return };
        if prj.info.id == id {
            return;
        }
        prj.info.id.clone_from(&id);
        if let Some(h) = &mut self.history {
            h.rebase(prj, |p| {
                let mut p = p.clone();
                p.info.id.clone_from(&id);
                p
            });
        }
        if let Some(saved) = self.saved.as_mut() {
            saved.info.id = id;
        }
    }

    /// The copy keeps the project ID of its original: it is no longer told as a copy.
    /// Returns whether the folder was told as a copy and is kept.
    pub fn keep_project_id(&mut self) -> Result<bool, String> {
        copies::project_folder(self.path.as_deref())?;
        Ok(self.copies.keep())
    }

    /// The manifest of the folder this project folder looks like a copy of (canonical).
    pub fn copy_of(&self) -> Option<&str> {
        self.copies.of()
    }

    /// Keeps the counter of a working copy in the computer's record.
    fn keep_counter(&self) -> Result<(), String> {
        self.project.as_ref().map_or(Ok(()), |prj| self.keep_counter_of(prj))
    }

    /// Keeps the counter of `prj`, the open project as it is to be written, in the computer's record.
    fn keep_counter_of(&self, prj: &Project) -> Result<(), String> {
        match &self.working {
            Some((key, _)) => working_copy::keep_here(prj, key),
            None => Ok(()),
        }
    }

    /// The project was written: as `synced`, the open project with the ids its devices got for the file, or as it is
    /// (`None`). The ids are a step of their own, which undo takes back alone; a step that cannot be recorded leaves
    /// the save standing, with a warning. Keeps what was written as saved.
    fn written(&mut self, synced: Option<Project>) {
        if let Err(e) = self.settle_undecided() {
            self.warnings.push(e);
        }
        let Some(prj) = synced else {
            self.saved = self.project.clone();
            return;
        };
        self.saved = Some(prj.clone());
        if let Err(e) = self.edit_typed("sync_device_ids", |_| Ok((prj, ()))) {
            self.warnings.push(e);
        }
    }

    /// The drawings of the pages after the project was saved to `folder` (plan 3.27, PR 9):
    /// those on disk of another folder are read from its files from now on; saved to a file
    /// that holds them all (none), they are loaded, so that the folder they came from may go.
    /// The folder it was saved to before (`self.path`) counts too: its drawings may be held by
    /// undo steps alone.
    fn take_drawings(&mut self, folder: Option<&Path>) {
        let Some(prj) = &self.project else { return };
        let from = self.path.as_deref().filter(|p| layout::is_manifest(p) && Some(*p) != folder).and_then(|p| ProjectFolderStore::open(p).ok()).map(|store| store.graphics());
        let failed = match folder.and_then(|f| ProjectFolderStore::open(f).ok()) {
            Some(store) => store.graphics().adopt(prj, from.as_ref()).failed,
            None => layout::hold_drawings(prj, from.as_ref()).failed,
        };
        // Drawings of undo steps the folder saved to before could not give: it is still needed.
        if failed > 0 {
            self.warnings.push(tr_fmt!("{} drawings kept for undo could not be read from the folder the project was saved to before: keep that folder", failed));
        }
    }

    /// A writer of the revision lines naming the author of `--author`, if given.
    pub fn new_writer(&self) -> Writer {
        let mut writer = Writer::cli();
        writer.author = self.author_name();
        writer
    }

    /// The author the revision lines name: `--author`, else the identity the user set
    /// (`settings::IDENTITY`), else the login name.
    fn author_name(&self) -> String {
        self.author.as_deref().map(str::trim).filter(|a| !a.is_empty()).map_or_else(openecraft_session::session::default_author, str::to_string)
    }

    /// Sets the author of the revision lines (`--author`), for the open project's writer too.
    pub fn set_author(&mut self, author: Option<String>) {
        self.author = author;
        self.follow_author();
    }

    /// The next revision lines name the author the settings of this computer give now, unless
    /// `--author` names one: after a write of a settings file.
    pub fn follow_author(&mut self) {
        self.writer.author = self.author_name();
        self.follow_journal_author();
    }

    /// The history of the library items of the open project folder, read now; none for a
    /// project that is not in a folder.
    pub fn library_history(&self) -> Option<openecraft_core::store::history::LibraryHistory> {
        let mut history = openecraft_core::store::history::library(&openecraft_core::fsys::Native, &self.folder()?);
        history.unsaved = self.unsaved() || self.writer.pending() > 0;
        Some(history)
    }

    /// The project folder of the open project; none for a project that is not in one.
    pub fn folder(&self) -> Option<PathBuf> {
        let manifest = self.path.as_deref().filter(|p| layout::is_manifest(p) && p.is_file())?;
        manifest.parent().map(Path::to_path_buf)
    }

    /// What the check of the history of the open project folder finds: the library items
    /// (`LibraryHistory::check`) and the segments of its history that fail their hash chain (`journal_history::check`).
    pub fn history_check(&self) -> Vec<String> {
        let (Some(history), Some(prj), Some(dir)) = (self.library_history(), self.project.as_ref(), self.folder()) else { return Vec::new() };
        let mut notes = openecraft_core::storage::library::items(prj).map(|items| history.check(&items.items)).unwrap_or_default();
        // The library folders of standards the manifest does not name are not read: told, as the editor's watch does.
        if let Some(manifest) = self.path.as_deref().filter(|p| layout::is_manifest(p)) {
            notes.extend(layout::unnamed_folders(&openecraft_core::fsys::Native, manifest).iter().map(|folder| layout::unnamed_text(folder)));
        }
        let broken = openecraft_core::store::journal_history::check(&openecraft_core::fsys::Native, &dir);
        notes.extend(broken.iter().map(|b| tr_fmt!("The history segment {} fails its hash chain or cannot be read; project_history lists the details", b.segment())));
        notes
    }

    /// Adds a warning to the answer of the tool that runs.
    pub fn warn(&mut self, warning: String) {
        self.warnings.push(warning);
    }

    /// Reads another project only to read it ([`openecraft_core::projects::peek`]); what became of the changes only the
    /// journal of a project folder holds is a warning.
    pub fn read_project(&mut self, path: &Path) -> Result<Project, String> {
        let read = openecraft_core::projects::peek(path)?;
        self.warn_of(path, read.notes);
        Ok(read.project)
    }

    /// Warnings about the project at `path`.
    pub fn warn_of(&mut self, path: &Path, notes: Vec<String>) {
        self.warnings.extend(notes.iter().map(|note| format!("{}: {note}", path.display())));
    }

    /// The warnings of the last tool for its answer: a change of the project that could not be recorded after a file was
    /// written, pages of report blocks that could not follow a command, or what the writer of the revision lines has to
    /// tell (a lock taken over, lines given up).
    pub fn take_warnings(&mut self) -> Vec<String> {
        let mut warnings = std::mem::take(&mut self.warnings);
        warnings.extend(self.writer.take_notes().iter().map(|n| n.message()));
        warnings
    }

    /// [`PartQuery::search`] of the parts of the open project and the built-in catalog, with
    /// the same result: through the search index of a project folder (roadmap 3.10), read once
    /// after an open or save; only the parts in memory that are as their files were indexed are
    /// narrowed by it (a part edited since, or whose file another program changed, is searched).
    pub fn search_local(&self, query: &PartQuery) -> SearchResult {
        let prj = self.project.as_ref();
        let local = openecraft_core::parts::local_parts(prj);
        // A query without words keeps every part: nothing to narrow.
        let words = query.q.as_deref().is_some_and(|q| !q.trim().is_empty());
        let folder = self.path.as_deref().filter(|path| words && layout::is_manifest(path));
        let mut cached = self.parts_index.borrow_mut();
        if let (Some(_), Some(path)) = (prj, folder) {
            if cached.as_ref().is_none_or(|(at, _)| at != path) {
                *cached = Some((path.to_path_buf(), ProjectFolderStore::open(path).ok().and_then(|store| store.parts_index()).map(|(index, _)| index)));
            }
        }
        match (prj, cached.as_ref().and_then(|(_, index)| index.as_ref()).filter(|_| folder.is_some())) {
            (Some(prj), Some(index)) => index.narrowing(&prj.parts).search(query, &prj.parts, &local[prj.parts.len()..], 0),
            _ => query.search(&local.into_iter().cloned().collect::<Vec<_>>(), 0),
        }
    }

    /// The files of the project changed: the search index is read again.
    fn forget_parts_index(&self) {
        self.parts_index.borrow_mut().take();
    }

    /// The project has changes that are not in its file.
    pub fn unsaved(&self) -> bool {
        // The folder this run hosts has every step in its journal: the files follow in a fold.
        let journaled = self.hosting_unsafe() == Some(false);
        self.project.is_some() && self.saved != self.project && !journaled
    }

    /// The command line has no session: changes are written back to the project file
    /// at once. An archive is not rewritten, the changes are refused instead.
    pub fn write_back(&mut self) -> Result<(), String> {
        if let Some(e) = self.refused.take() {
            return Err(e);
        }
        if !self.unsaved() || self.dry_run {
            return Ok(());
        }
        if self.branch.is_some() {
            return self.write_branch();
        }
        match (&self.path, &self.archive) {
            (Some(_), _) => {
                let recorded = std::mem::take(&mut self.recorded);
                self.save(None).map(|_| ()).map_err(|e| if recorded { recorded_all_the_same(&e) } else { e })
            }
            (None, Some(a)) => Err(tr_fmt!("{} is an archive and stays unchanged: save the project as a project file (save_project --path <file>.oec) or convert the archive (convert_project)", a.display())),
            (None, None) => match &self.shared {
                Some(name) => Err(openecraft_api::coded(openecraft_api::ErrorKind::Refused, tr_fmt!("{} is a shared project: the command line does not send changes to the project server, nothing was changed. Change it in the editor", name))),
                None => Ok(()),
            },
        }
    }

    /// Runs a command of a plugin on the open project as one transaction of the history
    /// (see [`Plugins::run_txn`]): the change is one undo step, a failure changes nothing.
    /// A command that needs no project runs on an empty one while none is open. Report blocks that follow the project get
    /// pages for the rows the command added or removed, in its undo step.
    pub fn run_command(&mut self, command: &openecraft_api::Command, args: &serde_json::Map<String, serde_json::Value>) -> Result<serde_json::Value, String> {
        let sync_ids = self.is_folder();
        let (Some(prj), Some(h)) = (&mut self.project, &mut self.history) else {
            if command.needs_project {
                return Err(no_project());
            }
            return (command.run)(&mut Project::default(), &openecraft_api::params::Args(args));
        };
        let before = h.state();
        let (value, _) = self.plugins.run_txn(command, h, prj, self.origin, sync_ids, args)?;
        // A stored script is a batch of its commands.
        self.follow_run(before, command.script.is_some());
        Ok(value)
    }

    /// What follows a run that began at the history state `before`, in its undo step: the pages of the report blocks that
    /// follow the project, and after a batch those of the blocks that are out of date where the setting asks for it
    /// ([`Plugins::regenerates_after_batch`]).
    fn follow_run(&mut self, before: u64, batch: bool) {
        // Pages that follow after a command that changed nothing stay a step of their own.
        let made = self.state() != Some(before);
        self.follow_step(made, Session::follow_report_blocks);
        if batch && made {
            self.regenerate_after(before);
            self.batch_done = self.state();
        }
    }

    /// At the end of a batch that began at the history state `before`: the report blocks that are out of date are
    /// generated again in its last undo step, where the setting asks for it. A batch that changed nothing generates nothing.
    pub fn regenerate_after(&mut self, before: u64) {
        let made = self.state().filter(|s| *s != before);
        if made.is_none() || !self.project.as_ref().is_some_and(|p| self.plugins.regenerates_after_batch(p)) {
            return;
        }
        self.follow_step(true, Session::regenerate_report_blocks);
        // New pages can move the rows of a block that follows the project (a table of contents).
        if self.state() != made {
            self.follow_step(true, Session::follow_report_blocks);
        }
    }

    /// Runs `follow`, whose step joins the one before (`join`). One that cannot be a step leaves that as it is; the answer warns.
    fn follow_step(&mut self, join: bool, follow: fn(&mut Session) -> Result<(), String>) {
        let after = self.state();
        if let Err(e) = follow(self) {
            self.warnings.push(e);
        }
        if let Some(h) = self.history.as_mut().filter(|h| join && Some(h.state()) != after) {
            h.join_last();
        }
    }

    /// Runs the commands of `batch` as one transaction of the history (see [`Plugins::run_batch`]): one undo step, a
    /// failure of any of them changes nothing and names it. Report blocks that follow the project, and by a setting those that
    /// are out of date, get their pages once, after the last command, in the same undo step.
    pub fn run_batch(&mut self, batch: &openecraft_api::Batch) -> Result<Vec<serde_json::Value>, String> {
        let sync_ids = self.is_folder();
        let (Some(prj), Some(h)) = (&mut self.project, &mut self.history) else { return Err(no_project()) };
        let before = h.state();
        let (values, _) = self.plugins.run_batch(batch, h, prj, self.origin, sync_ids, false)?;
        self.follow_run(before, true);
        Ok(values)
    }

    /// Runs a sandboxed JavaScript program (`run_code`) inside one [`openecraft_api::DynamicBatch`]
    /// with per-command allowlist (`OPENECRAFT_MCP_TOOLS`) and path confinement (`OPENECRAFT_MCP_ROOT`).
    pub fn run_code(&mut self, code: &str, dry_run: bool) -> Result<serde_json::Value, String> {
        let dry_run = dry_run || self.dry_run;
        let sync_ids = self.is_folder();
        let offer = crate::mcp::offer_of(self);
        let limits = self.mcp_limits();
        let tools = openecraft_assistant::host::project_tools(&self.plugins);
        let (Some(prj), Some(h)) = (&mut self.project, &mut self.history) else { return Err(no_project()) };
        let before = h.state();
        let mut batch = openecraft_api::DynamicBatch::begin(h, prj, self.origin, sync_ids, false);
        let mut confine = |prj: &openecraft_core::model::Project, name: &str, args: &mut serde_json::Map<String, serde_json::Value>| -> Result<(), String> {
            if let Some(limits) = &limits {
                crate::mcp::confine_call(limits, Some(prj), name, &crate::tools::params_of(&self.plugins, name), args)?;
            }
            Ok(())
        };
        let ran = openecraft_assistant::codemode::run_in_batch(
            code,
            dry_run,
            &self.plugins,
            &tools,
            &offer,
            &mut batch,
            false,
            &mut confine,
            &|| false,
        );
        let value = match ran {
            Ok((value, true)) => {
                batch.commit(openecraft_api::output::RUN_CODE.name);
                value
            }
            Ok((value, false)) => {
                batch.rollback();
                return Ok(value);
            }
            Err(e) => {
                batch.rollback();
                return Err(e);
            }
        };
        self.follow_run(before, true);
        Ok(value)
    }

    /// Report blocks that follow the project get pages for the rows added or removed: a step of their own, which
    /// [`Session::run_command`] joins to the command's.
    fn follow_report_blocks(&mut self) -> Result<(), String> {
        if !self.project()?.report_blocks.iter().any(|b| b.auto) {
            return Ok(());
        }
        let an = self.analysis()?;
        // Read first: the project is copied and compared only when a block gets pages, not after every command.
        if !openecraft_core::report_blocks::outdated(self.project()?, &an) {
            return Ok(());
        }
        self.edit_typed("follow_report_blocks", |prj| {
            engine::stats::cloned_project();
            let mut next = prj.clone();
            openecraft_core::report_blocks::follow(&mut next, &an);
            Ok((next, ()))
        })
    }

    /// Generates the report blocks that are out of date again, as a step of its own; the answer names those that could not be
    /// (a locked page, a missing right, a page a branch holds), unless the batch before did for the same reason.
    fn regenerate_report_blocks(&mut self) -> Result<(), String> {
        engine::stats::cloned_project();
        let mut next = self.project()?.clone();
        let (queries, plugins) = (&mut self.queries, &self.plugins);
        let done = openecraft_core::report_blocks::regenerate_outdated(&mut next, |p| openecraft_session::session::analyse(p, queries, None, plugins.reports_of(p), |_, _, _| Vec::new(), &|_| {}));
        let mut refused = done.refused;
        if !done.blocks.is_empty() {
            if let Err(why) = self.edit_typed("generate_report_blocks", |_| Ok((next, ()))) {
                refused.extend(done.blocks.iter().map(|b| openecraft_core::report_blocks::stays_out_of_date(b, &why)));
            }
        }
        let told = std::mem::replace(&mut self.blocks_refused, refused);
        self.warnings.extend(self.blocks_refused.iter().filter(|r| !told.contains(r)).cloned());
        Ok(())
    }

    /// The state of the history (none without a project): [`Session::take_back`] returns to it.
    pub fn state(&self) -> Option<u64> {
        self.history.as_ref().map(History::state)
    }

    /// Puts back the project as it was before a failed tool, at the state `state` with the project `before`: the steps
    /// it made are undone. A tool that replaced the whole project (opened one) left no step to undo back to that state:
    /// the one before is put back the same way, as a replacement. A tool that made no step touches nothing (the
    /// projects are not compared: one holding a value that is no number never equals itself).
    pub fn take_back(&mut self, state: Option<u64>, before: Project) {
        while self.state() != state && self.can_undo() && self.undo().is_ok_and(|done| done) {}
        if self.project.is_some() && self.state() != state && !self.can_undo() {
            if let Some(h) = &mut self.history {
                h.replace(&before, "take_back");
                self.asked = None;
                // The project is as the plugins know it.
                self.told = openecraft_api::Told::at(h);
            }
            self.project = Some(before);
        }
    }

    /// After a tool: a project folder takes its changes at once. Every change of the tool is a step of its own
    /// ([`Session::edit_typed`], [`Session::run_command`]), so there is nothing left to record.
    pub fn commit(&mut self) {
        self.write_folder();
        // The command is run again: nothing it did here counts, so no handler hears of it.
        if self.outdated {
            return;
        }
        // An edit of a handler is a change the handlers are told of too: at most `MAX_CHAIN` rounds.
        while let (Some(h), Some(prj)) = (&self.history, &self.project) {
            let heard = self.plugins.project_changed(prj, h, self.told);
            self.told = openecraft_api::Told::at(h);
            self.warnings.extend(heard.errors);
            if heard.answers.is_empty() {
                return;
            }
            for answer in heard.answers {
                if let Err(e) = self.run_answer(&answer) {
                    self.warnings.push(e);
                }
            }
            // An answer the host refuses is no failure of the tool that was answered.
            let before = self.refused.take();
            self.write_folder();
            match before {
                Some(e) => self.refused = Some(e),
                None => self.warnings.extend(self.refused.take()),
            }
        }
    }

    /// Runs the edit an event handler asked for as one undo step of its own. After one that answers a batch the report blocks
    /// it made out of date are generated again in its step, as after the batch.
    fn run_answer(&mut self, answer: &openecraft_api::Answer) -> Result<(), String> {
        let answered = self.state().filter(|s| self.batch_done == Some(*s));
        let (Some(h), Some(prj)) = (&mut self.history, &self.project) else { return Ok(()) };
        let Some(batch) = self.plugins.answered(answer, h, prj)? else { return Ok(()) };
        h.cause = Some(answer.cause.clone());
        let own = std::mem::replace(&mut self.origin, openecraft_core::engine::Origin::Plugin);
        let ran = match batch.as_slice() {
            [(command, args)] => self.run_command(command, args).map(|_| ()),
            _ => self.run_batch(&batch).map(|_| ()),
        };
        // An answer that was a batch itself has done so.
        if let Some(before) = answered.filter(|_| self.batch_done != self.state()) {
            self.regenerate_after(before);
            self.batch_done = self.state();
        }
        self.origin = own;
        if let Some(h) = &mut self.history {
            h.cause = None;
        }
        ran.map_err(|e| openecraft_api::handler_error(&answer.cause.plugin, e))
    }

    /// The name of this program in the record of what programs change.
    pub fn program_name(&self) -> String {
        match (&self.agent, self.origin) {
            (Some(agent), openecraft_core::engine::Origin::Mcp) => format!("MCP ({agent})"),
            (None, openecraft_core::engine::Origin::Mcp) => "MCP".into(),
            _ => format!("command line ({})", self.author_name()),
        }
    }

    /// Names who makes the steps from now on in the record of changed check settings: the agent of the MCP server, else the
    /// command line with its author.
    pub fn name_program(&mut self) {
        let name = self.program_name();
        // Read for a person at a terminal alone, who may release.
        let outside = match (self.plugins.ask_sign_off, self.folder(), &self.project) {
            (Some(_), Some(dir), Some(prj)) => openecraft_core::store::history::schemes_changed_outside(&openecraft_core::fsys::Native, &dir, prj, false),
            _ => Vec::new(),
        };
        if let Some(h) = &mut self.history {
            h.program = openecraft_core::history::Program { name, person: openecraft_session::session::default_author(), today: self.plugins.today, outside };
        }
    }

    /// Keeps as many undo steps as the setting asks for now (`settings::UNDO_STEPS`):
    /// after a write of a settings file. A new step reads it by itself
    /// (`History::limit_by`); undo and redo never drop a step.
    pub fn follow_undo_steps(&mut self) {
        if let Some(h) = &mut self.history {
            h.follow_limit();
        }
    }

    /// Why the host of the project folder refused the steps of the last write, once ([`Session::forward`]).
    pub(crate) fn host_refused(&mut self) -> Result<(), String> {
        self.refused.take().map_or(Ok(()), Err)
    }

    pub fn can_undo(&self) -> bool {
        self.history.as_ref().is_some_and(|h| h.can_undo())
    }

    pub fn can_redo(&self) -> bool {
        self.history.as_ref().is_some_and(|h| h.can_redo())
    }

    /// Undoes the last change; false if there is none.
    pub fn undo(&mut self) -> Result<bool, String> {
        self.undo_step(false)
    }

    /// [`Session::undo`] of what of the last step no other program or user changed since.
    pub fn undo_rest(&mut self) -> Result<bool, String> {
        self.undo_step(true)
    }

    fn undo_step(&mut self, rest: bool) -> Result<bool, String> {
        let (Some(h), Some(prj)) = (&mut self.history, &mut self.project) else { return Err(no_project()) };
        let can = h.can_undo();
        may_move(self.origin, h.next_undo().map(openecraft_core::engine::Txn::inverse).as_ref(), prj)?;
        let refused = if rest { h.undo_rest(prj) } else { h.undo(prj) };
        self.write_folder();
        refused.map_or(Ok(can), Err).and_then(|can| self.host_refused().map(|()| can))
    }

    pub fn redo(&mut self) -> Result<bool, String> {
        let (Some(h), Some(prj)) = (&mut self.history, &mut self.project) else { return Err(no_project()) };
        let can = h.can_redo();
        may_move(self.origin, h.next_redo(), prj)?;
        let refused = h.redo(prj);
        self.write_folder();
        refused.map_or(Ok(can), Err).and_then(|can| self.host_refused().map(|()| can))
    }
}

/// Whether a program may undo or do again the step `txn`: not one that brings back or removes a sign-off.
fn may_move(origin: openecraft_core::engine::Origin, txn: Option<&openecraft_core::engine::Txn>, prj: &Project) -> Result<(), String> {
    use openecraft_core::engine::Origin;
    let Some(txn) = txn.filter(|_| origin == Origin::Mcp) else { return Ok(()) };
    let own = matches!(txn.origin, Origin::Mcp | Origin::Plugin);
    openecraft_core::signoff::moved(prj, &txn.ops, own).map_or(Ok(()), Err)
}

impl Drop for Session {
    /// The folder this run hosts gets what it lacks, and a guest takes it over.
    fn drop(&mut self) {
        self.leave_hosting();
    }
}

/// The fixups after every change of a tool: devices placed in any way get their hidden id now (project folders), so it
/// stays the same in every write; library items added, removed or renamed get and keep their ids, as in the editor.
fn fixups(prj: &mut Project, folder: bool, history: Option<&History>) {
    if folder {
        prj.sync_device_ids();
    }
    if let Some(h) = history {
        prj.follow_library_ids(h.committed());
        openecraft_core::conndef::follow(prj, h.committed(), None);
        openecraft_core::line::follow(prj, h.committed(), None);
        openecraft_core::checks::follow(prj, h.committed(), None);
        openecraft_core::model::jumper_links::follow(prj, h.committed(), None);
    }
}

/// Runs `f` with the steps it makes coming from `origin`.
fn with_origin<T>(h: &mut History, origin: engine::Origin, f: impl FnOnce(&mut History) -> T) -> T {
    let own = std::mem::replace(&mut h.origin, origin);
    let r = f(h);
    h.origin = own;
    r
}

/// Why the project at `path`, of the format `from`, is not written in the format `to`.
fn not_raised(path: &Path, from: openecraft_core::model::FileFormat, to: openecraft_core::model::FileFormat) -> String {
    tr_fmt!("{} is in file format {} and is not written: the project now needs file format {}, which earlier versions of OpenECraft cannot open; pass upgrade to write it (the original is kept beside it)", path.display(), from, to)
}

/// What an upgrade means for others: told wherever consent to it is asked for.
pub fn older_versions() -> &'static str {
    tr("Older versions of OpenECraft, also those of colleagues, cannot open the upgraded project.")
}

fn no_project() -> String {
    tr("No project is open: use open_project or new_project first").to_string()
}

/// Keeps the original of a project of an older format before it is written over
/// ([`openecraft_core::store::backup_original`]).
pub fn backup_original(path: &Path, conv: &Conversion) -> Result<(), String> {
    openecraft_core::store::backup_original(path, conv, None).map(|_| ()).map_err(|e| not_kept(path, &e))
}

/// The original of the project at `path` cannot be kept (`why`): it is not written, and what to do instead.
pub fn not_kept(path: &Path, why: &str) -> String {
    tr_fmt!("{} is not written, as its original cannot be kept beside it: {}. Write the project to another folder: give save_project a path or convert_project an output there", path.display(), why)
}

/// Replays the lines of the journal of the project folder of `manifest` that its files lack
/// over `prj`, the project of the files (`openecraft_core::store::replay`): the project of
/// the files (normalised) when the replay changed `prj`, and what it did; none when there is
/// nothing to replay. A run of the command line keeps no journal: the next write of the
/// project puts the replayed changes into the files ([`drop_replayed`]).
fn replay_journal(manifest: &Path, prj: &mut Project) -> Option<(Option<Project>, replay::Replayed)> {
    let dir = manifest.parent()?;
    let pending = replay::pending(&openecraft_core::fsys::Native, dir).ok().filter(|p| !p.is_empty() || p.has_live())?;
    let (base, replayed) = openecraft_core::projects::replay_over(manifest, pending, prj);
    if !replayed.report.other.is_empty() {
        log::warn!("the operation journal of {} creates objects under ids the files have for others or elsewhere: {:?}", dir.display(), replayed.report.other);
    }
    Some((base, replayed))
}

/// Why the step of `line`, made again on files another program changed, may not go in for a user with `rights`.
fn gate(rights: &Rights, before: &Project, after: &mut Project, line: &engine::journal::Line) -> Option<String> {
    openecraft_core::signoff::gate(before, after, line, &|before, after, _| rights.refused(before, after))
}

/// Whether another program changed files of the folder of `manifest` since the last fold, or that is not known.
fn changed_elsewhere(manifest: &Path) -> bool {
    ProjectFolderStore::open(manifest).ok().and_then(|store| store.changed_since_fold()).is_none_or(|changed| !changed.is_empty())
}

/// The transaction of a step of the log: an undo or redo with the command `undo` or `redo`.
fn step_txn(e: &engine::log::Entry) -> engine::Txn {
    match e.kind {
        engine::Kind::Do => e.txn.clone(),
        engine::Kind::Undo => engine::Txn { command: "undo".into(), sent: String::new(), ..e.txn.clone() },
        engine::Kind::Redo => engine::Txn { command: "redo".into(), sent: String::new(), ..e.txn.clone() },
    }
}

/// The names of the pages free in `before`, the project a command worked on, and released in `files` that `next` would change.
/// On one released before, the command decided itself what it may change.
fn released_meanwhile(before: &Project, files: &Project, next: &Project) -> Vec<String> {
    let by_id = |prj: &Project| -> std::collections::HashMap<u64, usize> { prj.pages.iter().enumerate().map(|(i, pg)| (pg.id, i)).collect() };
    let (was, is) = (by_id(before), by_id(next));
    let free = |id: u64| was.get(&id).is_some_and(|i| !before.pages[*i].locked);
    let changed = |pg: &openecraft_core::model::Page| is.get(&pg.id).is_none_or(|i| next.pages[*i] != *pg);
    files.pages.iter().filter(|pg| pg.locked && free(pg.id) && changed(pg)).map(|pg| pg.name.clone()).collect()
}

/// How many characters of a value the message about a conflict shows.
const SHOWN: usize = 60;

/// How often a write starts anew for files another program keeps changing.
const FOREIGN_TRIES: usize = 30;

/// Whether the error `e` tells that another program changed what was to be written.
fn is_changed_elsewhere(e: &str) -> bool {
    openecraft_api::kind_of(e) == openecraft_api::ErrorKind::ChangedElsewhere
}

/// The error `e` of a command whose changes are recorded in the journal of the folder.
fn recorded_all_the_same(e: &str) -> String {
    tr_fmt!("{}. The changes are recorded all the same and are finished when the project is next opened or saved: do not make them again", e)
}

/// Whether the error of a save says that it wrote nothing, not even its journal: both kinds end it before.
fn says_nothing_is_written(e: &str) -> bool {
    matches!(openecraft_api::kind_of(e), openecraft_api::ErrorKind::ChangedElsewhere | openecraft_api::ErrorKind::Locked)
}

/// The changes `conflicts` left out over the project `prj`, for the user: what, the value of the run and that of the files.
fn conflict_texts(prj: &Project, conflicts: &[Conflict]) -> Vec<String> {
    // The value of a whole page or record is its JSON: its beginning tells enough.
    let short = |v: String| if v.chars().count() > SHOWN { v.chars().take(SHOWN).chain(['\u{2026}']).collect() } else { v };
    let value = |v: Option<String>| v.map_or_else(|| tr("deleted").to_string(), short);
    openecraft_session::conflicts::rows(prj, conflicts).into_iter().map(|c| tr_fmt!("{} {}: {} (now in the file: {})", c.subject, c.property, value(c.journal), value(c.files))).collect()
}

/// The program that hosts the project folder of `manifest` on this computer, which has
/// folded its journal into the files (`store::local`); none when no program hosts it. One
/// that does not answer gives why: the run reads the files and writes nothing. An error
/// when its session file cannot be read. It waits up to `wait` for the host's user to let this computer in.
fn join_host(manifest: &Path, wait: Duration) -> Result<Option<Result<local::Client, String>>, String> {
    let Some(dir) = manifest.parent() else { return Ok(None) };
    match local::Client::join_waiting(&openecraft_core::fsys::Native, dir)? {
        local::Join::Alone => Ok(None),
        local::Join::Joined(client) => Ok(Some(match until_let_in(&client, wait, || client.fold()) {
            Ok(_) => Ok(client),
            Err(e) => Err(tr_fmt!("{}: the project is read as its files are, and its changes are not written", e)),
        })),
    }
}

/// How long a run waits for the host's user to let its computer in: a command, whose next run
/// would have to ask again, longer than a tool call of an agent.
fn let_in_wait(origin: openecraft_core::engine::Origin) -> Duration {
    Duration::from_secs(if origin == openecraft_core::engine::Origin::Cli { 120 } else { 45 })
}

/// Asks the host by `ask` until its user let this computer in, at most `wait`; the code to compare
/// is told on the error output at once. A host this program's user has to confirm first is not
/// waited for: that takes another run or another tool.
fn until_let_in<T>(client: &local::Client, wait: Duration, ask: impl Fn() -> Result<T, local::Failed>) -> Result<T, local::Failed> {
    let start = std::time::Instant::now();
    let mut told = None;
    loop {
        match ask() {
            Err(local::Failed::Waiting(code, why)) if start.elapsed() < wait && client.host_to_confirm().is_none() => {
                if told.replace(code.clone()) != Some(code) {
                    eprintln!("{why}");
                }
                std::thread::sleep(Duration::from_millis(500));
            }
            done => return done,
        }
    }
}

/// The folder `dir` holds the replayed changes up to `seq`: the number is recorded as folded
/// and the replayed segments go. Best effort: the lines left are applied already at the next replay.
pub(crate) fn drop_replayed(dir: &Path, segments: &[String], seq: u64) {
    let fs = openecraft_core::fsys::Native;
    let _turn = openecraft_core::store::fold::turn(&fs, dir);
    let Ok(folded) = journal::folded_seq(&fs, dir) else { return };
    // An editor that opened the folder since: its lines are not in the files.
    let seq = journal::live_floor(&fs, dir, None).map_or(seq, |first| seq.min(first - 1));
    if journal::write_seq(&fs, dir, folded.max(seq)).is_ok() {
        replay::drop_replayed(&fs, dir, segments, folded.max(seq));
    }
}

pub fn same_file(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(x), Ok(y)) if x == y)
}

#[cfg(test)]
mod tests;
