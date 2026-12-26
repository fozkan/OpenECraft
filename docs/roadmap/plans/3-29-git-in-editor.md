# Plan 3.29: Git and GitHub in the editor

Roadmap item [3.29](../phase-3-project-file.md#3-29) (desktop only). Needs 3.12 (branches), 3.17 (workflow template),
3.19 (revision marking), 3.25a (readable files), 3.26 (operation journal) and 3.28 (client numbers). Builds on
[plan 3.12](3-12-branches.md) (`setup_git`, the merge driver) and [plan 3.31](3-31-merge-analysis.md) (`merge_check`).
Issue #1590.

**State:** PR 1 to PR 9 are built without the last test. The test of the done-when is open.

## Goal and done-when

A person who does not know git works on a project in a git repository from the editor and sees pages, devices and
properties, never files. A project is set up, edited, committed, pushed, branched, merged with a conflict resolved per
property and sent as a pull request from the editor against a test repository, in tests.

## What exists today

- **`setup_git`** (`cli/src/tools/management.rs`) registers the merge driver `merge_project_file` and `core.longpaths`
  in the repository of a project folder; with `--workflow` it writes the GitHub workflow of 3.17.
- **`changed_pages`** (`cli/src/tools/pull_request.rs`) draws the pages that look different since a revision. Its comparison
  is in `openecraft_git::pages` since PR 9.
- **`merge_check`** (`cli/src/tools/management/merge_check.rs`) lists what both sides of a merge touched, before it.
  Its analysis is in `openecraft_git::merge_check` since PR 5.
- **`resolve_client_clash`** gives this copy a new client number before a merge when two copies took the same one.
- **`fold_journal`** writes waiting changes into the files, for the pre-commit hook the Git pane installs (PR 3).
- **`.gitattributes` and `.gitignore`** are written by every save of a project folder (`store/layout.rs`).
- **`compare::changes`** lists the changes between two projects by object and property; the Compare pane shows them.
- **The pane *Project branches*** holds the editor's own branches (3.12). They are local and no git branches.
- The functions that run git were private to the command line until PR 1.

## Decisions (made here, open to the maintainer)

- **The installed git does the work**, no git library. Sign-in, signing, proxies, large file storage and hooks of the
  user apply as they do in a terminal, and there is one behaviour to explain. Without git on the computer the pane says
  so and links to its download. `--no-optional-locks` asks for git 2.15 or newer.
- **One crate runs git: `openecraft-git`.** It depends on `openecraft-core` and `openecraft-i18n`, so the command line
  and the editor share it without a window. It is not part of core, because the servers and the browser use core and
  must not start programs, and not part of `openecraft-api`, whose commands see an open project and no folder.
- **Changes are the difference of two projects.** The project at HEAD and the one in the folder are read and compared
  with `compare::changes`, as the Compare pane does. A list made from the files alone would have to know the layout of
  each file, and would show a change of form as a change of the project.
- **No change goes unnamed.** `compare::changes` has no record for some data (the review, revisions, client numbers,
  check settings and more). `compare::changes::unlisted` names these by their field, and a new field of the project does
  not compile until it is in that list or left out of it on purpose.
- **Files are shown only where nothing else names them:** files that are not of the project, files git left unmerged,
  and all of them when the project cannot be read or no change of it is named.
- **A renamed project is found by its project ID**, so a new name of the manifest or the folder is no new project. The
  original must be gone from the work tree: a copy beside it is a project in no commit yet.
- **Reading never writes.** `git_status` takes no lock and leaves the index alone. It never fetches, so ahead and behind
  are as of the last fetch.
- **Steps that write or send are the user's.** Commit, pull, push, switch and pull request are commands of the editor.
  The command line and MCP get only `git_status`: a person in a terminal has git itself, and an agent gets no tool of
  ours that changes the history or sends work away.
- **Pull merges, never rebases.** A rebase replays commits from before a client number was given again, so a clash of
  numbers comes back (`resolve_client_clash`).
- **The journal is folded before git reads or changes the folder** in the editor. `git_status` of another program folds
  nothing, and says so when changes wait in the journal. The editor writes no file while a git command that
  changes the files of the folder runs (a commit does not). What git changed is then read as a change from outside, which is no undo step: the way
  back is git's.
- **Long commands are jobs** (`openecraft-jobs`) beside the window, with a cancel that ends the git process.
- **Pull requests go through GitHub's own command line program `gh`** when it is installed and signed in. Without it the
  editor pushes the branch and opens GitHub's page for a new pull request in the browser. Neither way needs a token in
  the editor.

## Security

- **No secrets.** The editor asks for no password or token and stores none. git's credential helper signs in (the one of
  Git for Windows opens the browser), and `gh` keeps its own sign-in. git runs with `GIT_TERMINAL_PROMPT=0`, so a missing
  sign-in fails with git's message and does not wait for input nobody sees. An address with a user name and password in
  it is not shown or logged with them.
- **No shell, and no text read as an option.** git is started with a list of arguments. A revision that starts with `-`
  is refused (`commit_of`), names of branches are checked with `git check-ref-format --branch`, paths come after `--`, and
  messages go through standard input (`commit -F -`).
- **Addresses.** A clone takes `https://`, `ssh://` and `user@host:path` only. For the remotes a repository has, see PR 5. A clone does not fetch
  submodules by itself.
- **Settings and hooks of a repository someone else made.** A clone brings neither: `.gitattributes` can name a merge
  driver or filter, but not the program behind it. A folder unpacked from an archive with its `.git` brings both. So:
  - every git command runs with `core.fsmonitor=false`, and reading the state writes no index, so that no hook runs;
  - reading the state fetches nothing (`GIT_NO_LAZY_FETCH`, and `GIT_ALLOW_PROTOCOL` for git before 2.45): in a partial
    clone git would get a missing object with the programs the settings name;
  - the Git pane asks git first for the filters the settings of the repository itself name (`status::programs`), which
    comparing a changed file would run. Where there are any it asks before it reads more. Those of the user's own
    settings are used;
  - before the first command that changes such a repository, the editor lists the hooks and the local settings that name
    programs (`foreign`: `core.hooksPath`, `core.sshCommand`, `credential.helper`, `filter.*`, `merge.*.driver`,
    `gpg.program`, included files and more) that it did not write itself, and asks once per repository. The answer is in
    the settings of the editor on this computer, as hashes of each setting with its value and of each hook with its
    content: one that is new or changed is asked about again, one that is gone is not;
  - the same question names a remote of the repository's own settings that is a folder, on this computer or shared: git
    runs the hooks of the repository there on this computer. An address that is rewritten (`url.*.insteadOf`) and the name
    of a remote without an address, which git takes for a folder, count too.
- **Our own hook and driver name this program by its full path**, never one of the repository.
- **git's check of the owner stays:** the message about `safe.directory` is shown, and the editor never sets it.
- **Text of a repository** (messages, names of branches, comments of a pull request) is shown as plain text.

## Steps (each pull request buildable and tested, texts in four languages)

**PR 1 (M). The crate and the state (built).** `openecraft-git` with the git functions of the command line, moved as they
were, and `status`: the branch, the upstream branch, ahead and behind, a merge, squash merge, rebase, cherry-pick or
revert under way, the changed files and the two projects to compare. The tool `git_status` (command line and MCP). Tests on
real repositories: a branch without a commit, a detached HEAD, a lost upstream branch, each operation under way, a file
taken out of the index, a changed document, a renamed project, changes waiting in the journal, a stopped save, a repository whose settings name programs.

**PR 2 (M). The Git pane, reading only (built).** A command and a pane with the state, the changes by page and object, a click
that goes to the object, and the changes of a property in the Compare pane. The state is read in a job after a fold and
when the window gets the focus. git starts without a console window on Windows. Test: an edit shows up as its object; a
folder without a repository offers the set-up.
As built:

- The pane reads when it is shown, after the folder was written, when a window of the editor gets the focus, and with
  *Refresh*. It reads nothing while it is hidden, and opening a project reads nothing.
- The Compare pane gets the project of the commit read again with all its documents (`status::committed`): the two
  projects behind the list have none of the content that did not change, and differences are taken over from there.
  A file the commit has only in the form of a filter (a pointer of git LFS) is read from the work tree or the store of
  git LFS, checked by its hash; no filter is run for it. Where neither has it, nothing is compared.
- A window that follows another program that hosts the folder asks that program to fold, in the job, and looks at the
  number of the last fold once a second. Changes the files lack are named by a note, also when a fold waits or failed.
- On macOS without the developer tools git is not started: Apple's stand-in for it opens a dialog.
- A project in no commit yet is named as such, without a list of all its objects.
- A repository that names filters of its own shows no state before the answer of PR 3.

**PR 3 (M). Set-up (built).** The settings of `setup_git` and the workflow move into the crate; the pane and the command make a
repository, register the driver, install the pre-commit hook that calls `fold_journal` (an existing hook stays, and the
pane says what to add), and offer the workflow. The question about foreign hooks and settings comes with it; a yes also lets the pane read a repository that names filters. Tests: set-up
twice changes nothing; an existing hook is kept; a planted hook is not run before the answer.
As built:

- `setup` holds the set-up, `foreign` the question. PR 4 to PR 8 ask `foreign` before a command that changes the
  repository, and go on when the answers allow it.
- The command *Set up git* shows the set-up in the pane; only the button there writes, in a job. The pane also offers it
  while the merge driver or a hook is missing.
- The pane installs the hook `post-merge` of `setup_git` too. `setup_git` itself is as before and installs no
  `pre-commit`.
- The hook `pre-commit` looks up the project folders of each commit (`git ls-files`), as a repository can hold several, and
  linked work trees with other projects share its hooks.
- A merge driver or hook with our name that is not exactly what this program writes counts as foreign: anyone can write
  the name. After a move of the program the question can come once more.
- Without `openecraft-cli` beside the editor there is no set-up: git would have nothing to run.
- A no is not remembered. It changes nothing, and the offer stays.
- A yes is kept beside those before, a hook by its name and content: linked work trees and branches can bring different
  hooks, and changing between them asks nothing again.
- Hooks are left out of the question only when the user's own `core.hooksPath` names a folder outside the repository. A
  folder of hooks that a link leads out of the repository is asked about.

**PR 4 (M). Commit (built).** The project's files, with a tick for each other file, and a message proposed from the changes. The
files are checked first (`check_files`), and a broken one refuses the commit. Files the user staged elsewhere and did not
tick stay out. Tests: one commit of an edit; a refused hook shows its message and loses nothing.
As built:

- `commit` stages in an index of its own beside the one of the repository and checks the project as that index has it
  (`file_check::check_project`, shared with `check_files`), so what is committed is what was checked. After the commit the
  paths of it are brought up to date in the index of the repository; all else stays staged there.
- Edits made while the commit runs are folded as always and left for the next one: the hook `pre-commit` needs the fold. Half
  of a save is never staged: staging starts again while a save is under way or a file differs from what was staged.
- `.gitattributes`, `.gitignore` and the workflow are ticked from the start, other files are not. What is left of a renamed
  or moved project at its old place goes with it. Paths go to git as they are (`update-index --stdin`, literal pathspecs).
- A file taken out of git that is in the folder still (`git rm --cached`, then ignored) is removed by the commit as listed.
- The workflow lies at the top of the repository. The pane lists and commits it also when the project is in a folder below
  (`status_with_workflow`); no other file outside the folder is listed.
- Refused with the reason: a merge, squash merge, rebase, cherry-pick or revert under way, files left unmerged, and a
  detached HEAD, where a commit would belong to no branch. The first commit of a repository is one like the others.
- Without a name or email in the settings of git the pane asks for them and writes them into the settings of the repository,
  not of the user. A name git makes up from the computer does not count.
- A hook or signature has no time limit but a *Cancel*, which ends git with all it started. git writes into files and not
  into pipes, so that a program a hook leaves behind holds nothing up, and it has no input and no console window.
- An error after the commit was made (a stopped `post-commit`) is told as a note beside the commit.
- A commit goes on when another project is opened in the window. The pane names it there with its *Cancel* and tells when it
  failed; its message and the reason are back with its project. One that still waits for the host of the folder ends.
- A split project with changes since the last Save is not committed before the Save. A window that follows another program
  sends its edits first, then has that program fold, and commits nothing when it does not.
- The command *Commit to git* shows the pane with the message in focus; only the button there commits.

**PR 5 (M). Fetch, pull and push (built).** `merge_check` moves its analysis into the crate and runs before a pull that merges;
its findings are shown and a clash of client numbers offers `resolve_client_clash`. A push that is refused offers the pull.
Tests with a bare repository on disk as the remote: ahead, behind, both, no network.
As built:

- `sync` does the steps, `run` starts git so that it can be stopped (shared with the commit). A pull has two: `prepare`
  fetches and checks the two commits, `merge` merges exactly the commit that was checked. When nothing was found the
  second follows by itself; findings, or a check that failed, wait for *Merge all the same*.
- The check compares what is committed on both sides, as a pull needs the project committed. Files of the user that are not
  of the project may be changed: git keeps them, and refuses a merge that would write over one. `merge.autoStash` is off.
- A pull that merges needs the merge driver, as git would merge line by line without it. One that only moves the branch on
  does not.
- The fetch goes to the remote of the upstream branch, else to the only one, else to the one chosen. The push sends the
  branch under its own name to the upstream remote (or `pushRemote` / `remote.pushDefault`), and sets the upstream branch
  the first time. An upstream branch with another name is refused, as git does by default. A detached HEAD can fetch only.
- Nothing is forced: the refspec has no `+`, and there is no option for it. Only `[rejected]` offers the pull; what a server
  refuses itself (a hook, a protected branch) is shown with its message.
- git may use the transports `file`, `git`, `http`, `https` and `ssh`, whatever its settings allow. `GIT_TERMINAL_PROMPT=0`
  and `SSH_ASKPASS_REQUIRE=force` leave credential helpers and dialogs of the user and ask in no terminal. There is no
  time limit but *Cancel*. The sign-in in an address is cut out of every message.
- While git merges, the session writes nothing (`Session::hold_for_merge`); edits go to the journal. Afterwards it reads the
  files again and makes the edits since on them (`replay::redo`), before anything is folded. A split project does the same
  and keeps the edits for the next Save. A window that follows another program does not pull; it fetches and pushes.
- **A pull runs no hook it brings before the user allowed it.** Where the hooks lie in the work tree, or one of them or their
  folder is a link (it can lead to a file that only the pull brings), the pull is made once without
  hooks and without a commit, the hooks of the merged files are compared with the answers, and it is taken back. Allowed as they
  are then, the pull is made again as always, and git runs all of its hooks; else the question comes, with the commit to read them
  in, and nothing was pulled. Taking a merge back runs no hook of the work tree.
- A pull or switch that would change a file the settings of the repository include (`include.path`) is refused: new settings
  would hold for the next git command, before any question.
- A file of the user that git ignores is kept: the pull is refused where the remote has a file of that name.
- A merge with conflicts, or one whose commit a hook refuses, stays under way. The session holds its writes until
  `MERGE_HEAD` is gone, also when git is used in a terminal. *Take the merge back* is `git merge --abort`, offered only while
  every file it would put back is as git left it (compared with `AUTO_MERGE`); a file the user had changed before stays. It has no *Cancel*
  and is stopped after ten minutes only: halfway it would leave files of both states.
- `fold_journal`, which the hook `pre-commit` calls, does not refuse the commit of a merge for changes that wait in the
  journal: the session writes them only after that commit. It names them, and they go with the next commit.
- For a merge started in a terminal while the project is open the session holds nothing, and the pane says so.
- A merge that is cancelled is taken back at once, also halfway through its files. A window that closes waits ten seconds for
  a merge, then cancels it.
- *Give this working copy a new number* runs `renumber_working_copy` as one step that can be undone, with the arguments
  `resolve_client_clash` gives it. The user commits it and pulls again.
- The command *Pull and push* shows the pane; only its buttons run git. The code is in `app/git_ui/sync.rs`.

**PR 6 (M). Branches.** Create, switch and delete merged ones; a switch with changes not committed is refused with the
choice to commit first. A task of an agent gets a branch in a linked work tree of its own, so that the open project stays.
Tests: a switch shows the other project; two work trees take different client numbers.
As built, the branches:

- `branches` lists, creates, switches and deletes, each after the question of `foreign`, which covers the hook
  `post-checkout`. Where the files of the hooks lie in the work tree (`core.hooksPath=.githooks`), the other branch can bring
  another one: git switches without them, and `post-checkout` runs afterwards, only when the user allowed the hooks as they are
  then. Else a note says so, and the next step asks. Files are put back without hooks. The part of the pane is in
  `app/git_ui/branches.rs`, the command is *Git branches*.
- **A switch is no merge.** It holds the writes of the session as a pull does (`Session::hold_for_switch`), but afterwards the
  folder is opened again (`take_switched`, `session/switching.rs`) and not merged into what is shown: undo steps, analysis
  and caches are of another state of the project. Undo starts with the history the new branch has in `history/`.
- What is not in the files yet is folded before the switch, and the switch needs the project committed. Edits made while git
  runs are in the journal only, and are made again on the new branch as changes not committed; where that branch changed the
  same value the files win and the edit is offered in the dialog for conflicts. From the switch until the editor shows the new
  project nothing is written, also when the window closes or the files cannot be read (tried again after a wait). A split
  project has no journal: such edits stay unsaved until the next Save.
- The open cache knows the files by their stamps and is not used for the other branch.
- Refused with the reason before anything changes: a merge or rebase under way, a stopped save, a folder being reorganised,
  conflicts still waiting for an answer, a folder another program hosts, another program that follows this window, a branch
  that does not have the project, has it at another place or in a form that cannot be opened, and a commit on no branch,
  which would get lost. A detached HEAD whose commit a branch or tag has can be left.
- Creating takes changes not committed along, also from a detached HEAD, as no file changes. A name that differs from another
  only in case is refused, also for a branch that only a remote has.
- A branch only a remote has is made here with it as the upstream branch. One checked out in another work tree is shown with its
  place and can be neither switched to nor deleted.
- Deleting never forces: the commits have to be in the upstream branch, else in the branch checked out. The pane names the last
  commit, with which git can bring the branch back. The branch at the remote stays.
- git writes over no file of the user, also none it ignores. A switch that fails or is cancelled halfway is put back; one that
  is done and whose hook failed or was cancelled stays, with a note.

As built, the work tree of an agent:

- **A client number per linked work tree.** The computer's record (`model::working_copy::trees`) gives each linked work tree, known
  by its git folder, a slot of the project. The project with the slot is its key in the record (`layout::working_key`), so it has a
  counter, numbers given up and an ID in the client table of its own, and `renumber_working_copy`, `resolve_client_clash` and the
  check before a merge see it as another working copy. git is not run to find it, as programs without git open projects too.
- The number is chosen apart from those of the other work trees and is noted in the record at once, before an object is made.
- The main work tree and clones keep the number of the computer. A linked work tree from before takes one of its own when it is
  opened next; the objects it made keep their ids. The record stays readable by older versions, which drop the slots: a work tree
  then takes another number, and none is given twice.
- The slot of a work tree whose git folder is gone goes to the next new one, with its number and counter.
- `worktrees` creates, lists and removes, each after the question of `foreign`. A new one lies beside the repository, named by the
  repository and the branch, and starts at the commit checked out. A `post-checkout` that differs in that commit is not run.
- Removing is never forced. It is refused for changes not committed, edits in the journal only, a program that has the project
  open, something under way, a commit on no branch, a lock, and files git ignores but for the caches of OpenECraft: git would
  delete those without a word. The branch stays.
- The part of the pane is *Work trees for agents* in `app/git_ui/trees.rs`; the folder for `OPENECRAFT_MCP_ROOT` is shown and copied.

**PR 7 (L). Conflicts per object and property.** The three sides come from git's index and MERGE_HEAD, the records from
`merge::analysis`, and the user takes a side per property. This needs choices per value in `merge_files`, which 3.12
has per file only. Finishing writes the files, checks them and commits the merge; aborting is one click. Test: one page with
a conflict in one property and an edit on each side keeps all three results.
As built:

- `storage::merge::resolve` merges the unmerged files again from their three sides, with a side per file and place
  (`merge/choices.rs`); without choices it does what the merge driver does. So the marks git wrote into a file and a missing
  driver do not matter. A page and its drawing are one conflict when one side deleted the page. A file of records that one side
  emptied, and git so deleted, is merged record by record.
- An object or page that stays although one side deleted it gets back what that deletion took from files git merges without a
  conflict (`merge::bring_back`): its property values, the data and the name of its device, its rows of the structure and its
  place among the pages. What the deleting side still has and changed on purpose stays as that side has it.
- `openecraft_git::conflicts` reads the sides from the index and the two commits. Every conflict needs a choice of the user:
  nothing has a side beforehand, and nothing is offered for all at once. The choices stay for the conflicts of the same merge
  that did not change, as after a `git add` of another file. The values of a deleted page include its drawing, and values that
  begin alike are shown from the first line that differs.
- `finish` builds the merge in an index of its own, checks that tree as a commit of the pane is checked (PR 4), writes the
  files last and commits with `git commit`. After an error, a hook that refuses or *Cancel* the files are put back, so the choices
  stay and the merge can still be taken back; one file that cannot be put back keeps no other from it. A file that is not as git left it is never written over.
- The question of `foreign` comes first, as elsewhere. The commit runs the hooks the user allowed.
- Tags and wire numbers both sides gave to different objects are given again on the incoming side as `merge_renumber` does
  it (`merge_check::give_again`, now shared). The pane shows the new values and those that stay, with the reason, before anything
  is written. The history has no line for them: a later merge takes them for typed.
- A file that is not of the project, its history, its snapshots and embedded files are left to git and block finishing, as does
  a file the driver refuses (a newer format, a client number taken twice, JSON that does not parse on a side).
- A project folder or split project opened during a merge holds its writes until `MERGE_HEAD` is gone, and says so; a single
  project file is saved as ever. `MERGE_HEAD` is looked up without
  running git (`store::merge_under_way`).
- The merge is no undo step: the session reads it as changes of another program. Edits made while it waited are made again on it
  and can be undone. The commit itself is undone with git.
- A rebase, cherry-pick or revert and a merge of more than two commits are not offered.
- The part of the pane is in `app/git_ui/sync/conflicts.rs`.

**PR 8 (M). Clone and pull requests (built).** Clone from an address into a new folder and open its project; a pull request with
title, text and base branch, its checks and the page pictures of the workflow. Tests with a stand-in for `gh` that
records its arguments, and with none installed.
As built, the clone:

- `clone` takes an address, a folder and the name of the new folder in it. The dialog is `app/git_ui/clone.rs`, shown by *Clone git
  repository…* in File › Open project, which needs no open project. git runs in a job with a *Cancel*.
- An address is `https://`, `ssh://` or `user@host:path`. A name before the `@` is refused for `https://`, not only a password: a
  token can stand there. The dialog takes it out of its field, and no message has it. git may use the transports `https` and `ssh`
  only, also where a setting of the user rewrites the address.
- The new folder is made before git starts, and refused when it is there, also when it is empty. So all in it is of the clone and is
  removed when that fails or is cancelled.
- git runs no hook while it clones: a setting of the user (`core.hooksPath=.githooks`) can lead to the files of the repository. Filters
  of the user's own settings run, as elsewhere. Submodules are not fetched, and a note says so.
- The projects are the manifests and indexes git lists, no links and none in a folder that git would take for a repository of its own.
  One is opened, in a subfolder too, after the question about unsaved changes; several are listed; without one the folder stays.
- The Git pane is shown with the project and offers the set-up (PR 3), which registers the merge driver.
- The project of a clone takes its client number when it is opened: the one of this computer, a new one where the project does not
  know the computer. A second clone goes on after the ids the first one gave.

As built, the pull request:

- `pull_requests` calls the interface of GitHub with `gh api`, not `gh pr create`: all texts are JSON on standard input, the answers
  are JSON, and `gh` runs beside the repository, whose settings it so never reads. The part of the pane is
  `app/git_ui/pull_request.rs`, the command is *Pull request*.
- GitHub is asked when the part is opened, when the branch, its commit or its upstream branch changed, after a fetch or push of the
  pane, and by *Ask GitHub again*. A push to `pushRemote` or `remote.pushDefault` sets no upstream branch, so that alone tells nothing.
- The repository is the one the branch is pushed to. Of a fork the pull request goes to the repository it was made of, which the pane
  names before.
- A new one needs the branch at GitHub at the commit checked out; else the pane offers the push, which is the one of PR 5 with its
  questions. Where GitHub has commits that this copy lacks, the pane offers the pull, as the push would be refused; when git pulls the
  branch from another place than it pushes it to, that is left to git. On the branch to merge into it offers the branches instead.
- An open pull request of the branch is shown, and looked for again right before one is made and after an answer that was no success:
  it can have been made all the same.
- The checks are those of programs and the states others set. The page pictures are the comment of the workflow, by its first line and
  its author `github-actions[bot]`, as plain text with the link to the pictures.
- Only pages below `https://github.com/` become links.
- Without `gh` or its sign-in the pane says what to do, pushes the branch and links to GitHub's page for a new pull request. The link is
  always there, as git does not note every push. A remote elsewhere has all but the pull request.
- The tests use `stand_in` (feature `test-support`), a script in the place of `gh`, and a script in the place of ssh for the push.

**PR 9 (M). Pictures and history.** `changed_pages` moves its comparison into the crate, and the pane shows the pages of
two commits or branches side by side; the history of a page or device joins the lines of `history/` with the commits
that brought them. Last, the test of the done-when: the whole way against a repository on disk and the stand-in for `gh`.
As built, the pictures:

- `pages::compare` compares two projects page by page as drawn and gives pairs of page numbers. The pictures stay in the
  programs (`openecraft_formats::page_image`): the crate depends on core only.
- *Page pictures* in the pane takes the place of the changes. A revision is typed or chosen from the branches, those of the
  remotes included, and the last 50 commits of HEAD. The pane suggests the last commit but one and the branch checked out.
  Where a tag has the name of that branch it is suggested as `heads/<name>`: git takes the name alone for the tag.
- The two states themselves are compared, as `changed_pages` does, not the later one with the common base of two branches.
- `status::at_revision` reads a project, also from its old place when it was renamed since. No filter is run and nothing
  is fetched. The list of commits is read with `--no-show-signature`: `log.showSignature` of a repository would start the
  program its settings name for signatures.
- The pane offers the pictures only where it shows the state, so a repository that names filters is asked about first.
- The comparison is one job with its progress and *Cancel*. Only the page chosen is drawn as a picture, twice, in a job that
  the next choice cancels. The two projects are kept while the pictures are shown, and given back when they are hidden.
- The code is in `app/git_ui/pictures.rs` of `openecraft-panes`.

As built, the history:

- `object_history::about` in core gives the lines about a page or device. `query` finds a device by its row and id only; a
  symbol names its device by the tag, so `about` reads the lines from the newest to the oldest with the tags as they were at
  each line, starting from the open project. A renamed device keeps the changes under its old tag, on every page, and another
  device that has the old tag now does not get them. Changed property values are found by comparing their rows.
- A line that sets a field of the project whole (`pages`, `devices`) does not say what it changed: it is listed for every
  page or device, as project data.
- Pages and devices the history saw deleted are offered to choose from, by their last names.
- `openecraft_git::history` finds the commit of each line: the first one that has the line in its segment, compared by the
  text of the line and not by its number. So a line that came through a merge has the commit of the other branch, one that only
  the merge brought has the merge, and a line rewritten since has the commit that rewrote it. A line that was removed and came
  back has its first commit. Lines a clean-up dropped are not looked for; the pane names the day.
- One `git log --raw` lists the commits that changed a segment, one `git cat-file --batch` reads the versions, from the oldest
  to the newest and only as far as lines are looked for. `git blame` would follow no moved folder and names the last change.
- A folder that was moved or renamed is followed by the commit that removes a segment in one folder and adds it in another. A
  copy beside the original is a project of its own, whose lines came with the commit of the copy. A move that is in no commit
  yet is found by the project ID, as for the list of changes (`status::old_folder`).
- The rename of a structure level names the level only. `about` keeps the structure of the pages and of the structure boxes
  and areas on them as it was at each line, and lists the rename for the pages at that level or below it.
- During a merge the commits of `MERGE_HEAD` count too. *In no commit yet* is told only when every version could be read.
- In a shallow clone a line of the commit it ends at is shown with "or an earlier commit", and that commit has no pictures, as
  the one before it is missing. In a partial clone the same holds where a version is not on the computer. A segment that is
  only a pointer of git LFS counts as not there. Nothing is fetched.
- A first commit has none before it: its pictures show every page as new. Of a merge the parent it was made on is compared.
- The settings of a repository change nothing: no textconv, external diff, signature program or filter runs, and `log.follow`,
  `log.showRoot` and `diff.relative` are set for the call. The pane offers the history only where it shows the state, so a
  repository that names filters is asked about first.
- The lines come at once and the commits a segment at a time, the newest first, in one job with its progress and *Cancel*. It
  runs again when the files were written or the commit checked out changed. The commits of 6,000 lines in a
  history of 3,000 commits took 2.7 to 4.2 s on a busy computer (test build), the first part of them 2.0 to 3.3 s.
- Without git or a repository the lines are listed without commits. A split project has no history, and the pane says so.
- The code is in `app/git_ui/history.rs` of `openecraft-panes`. The pane takes the page shown and the object selected from the
  editor when *History* is opened, and follows them only with *Take the selection*. Over the page pictures the button
  *History* closes these: a history opened before is there as it was.

Left of PR 9:

- **The test of the done-when**, which has all it needs since PR 8.

## Known limits

- `git_status` lists the changes of the project folder, not those of the rest of the repository.
- git runs the filters its settings name (`filter.*.clean`, for example of large file storage) when it compares a
  changed file, also for `git_status`. They cannot be switched off without wrong results; the Git pane asks before it
  reads a repository that names some itself.
- The question covers what git starts. A script of the work tree that an allowed setting or hook calls can change with a
  pull and is not asked about again. The hooks of a remote in a folder can change too: its address is what was allowed.
- With hooks in the work tree, or a link among the hooks, a pull changes the files, puts them back and changes them again, and one that only moves the branch
  on is refused, too, while other files are staged.
- A merge started with git in a terminal runs its hooks as git does.
- With hooks in the work tree, or a link among the hooks, a switch runs `post-checkout` only, not `post-index-change` or `reference-transaction`, and needs
  git 2.36 for it; an older one says so in a note.
- The hook `pre-commit` writes waiting changes into the files but not into the commit under way: a commit from a terminal
  has what was staged before, and the rest shows as not committed. The editor writes them before it stages (PR 4).
- When the editor ends in the moment between a commit and the update of the index, git lists the files of that commit as
  staged with their old content. The next commit of the pane puts it right, as does `git reset`.
- A file a hook adds to the commit by itself is staged with its old content afterwards, as after `git commit --only`.
- Files in the store of git LFS are found in the git folder only, not at a place `lfs.storage` names, and not when an
  extension of git LFS changed them.
- The check before a pull covers the project of the pane. Other projects in the same repository are merged without one, and an
  open one takes their files as changed by another program.
- What a deletion took from other files comes back only for sides of today's file layout; an older one holds the property values
  in its index. A cable or an item of a layout space deleted by itself is an object of its own and stays deleted.
- git before 2.33 does not note what a merge left (`AUTO_MERGE`): *Take the merge back* is not offered there.
- Branches without a common commit are not merged: git's message is shown.
- A switch looks after the project of the pane. Other open projects of the same repository take their files as changed by another
  program, and a switch made in a terminal is taken that way too.
- The project branches of 3.12 (`branches/`) are not in git and stay beside the files on every git branch.
- In a partial clone a branch whose files were never fetched is not switched to: nothing is fetched to look at it first.
- A project whose files hold conflict marks of git does not open, so its merge cannot be finished in the pane: without the merge
  driver only, in a merge started in a terminal.
- A conflict names the property by its place in the files, in English. A list without ids and a record deleted on one side
  are chosen as a whole.
- Choices are kept as long as the project is open in the window, not when it is closed.
- The pane starts no agent: the folder is given to its MCP server by hand. An agent has no command for work trees.
- The new work tree of a submodule lies beside the submodule, so the repository around it shows it as a file not committed.
- Where the git folder was put elsewhere (`git init --separate-git-dir`), git does not tell a linked work tree where the main one
  is: it is not listed there, and a new one lies beside the linked one.
- A work tree whose folder was deleted by hand keeps its number until `git worktree prune`.
- Two clones on one computer still share a client number.
- The page pictures compare committed states only, not the changes in the folder: `changed_pages` does that.
- A picture on a page that a commit has only as a pointer of git LFS, and whose content is not on this computer, is missing
  in its page picture.
- The history of a device lacks the changes of tables that are set whole (cables, terminal strips, PLC cards, the cabinet
  layout) and names no object for a change of a whole field. Where branches changed one tag, the tags before the merge are those
  of the order of the lines.
- Switching an option on or off is not listed for the pages it changes: the line names the option only.
- The history of a page or device starts with the first line of `history/`; the commits before it are not searched.
- The names of the changed fields of a device are those of the files, in English.
- Reading a project and building its analysis do not stop within a step: a comparison that was cancelled ends after it.
- In a partial clone where an object of HEAD was never fetched, the changes are listed as files only.
- The Git pane needs git 2.26 or newer, which tells whose a setting is; `git_status` needs 2.15.
- Data that has no change record is named in the pane by its name in the files, in English.
- A change of the settings is named by its section, not by its property, as in the Compare pane.
- Files of the history and of the snapshots of revisions are counted and not named beside other changes: they follow from
  them. The same holds for a new order of the parts or cables, and for a mere change of form.
- A project renamed since HEAD is compared with its old place when its manifest has a project ID; a split project has
  none and is found in its own folder only.
- `git am` under way is named as a rebase: git keeps both in one folder.
- Other hosts than GitHub get everything but the pull request. A GitHub server of a company and a name for github.com in the settings
  of ssh count as other hosts.
- A pull request of a fork goes to the repository it was made of, not into the fork itself.
- The first 100 checks, states and comments of a pull request are read. The workflow writes no comment for a fork, so its pictures are
  found at GitHub only.
- The user's own hook `post-checkout` is not run for a clone. git LFS as a filter is.
- A clone shows no progress, and one that runs when the editor closes can go on or leave its folder.
- The browser, phones and tablets start no programs: there a git project is worked on through the project server.

## Order

PR 1, PR 2 and PR 3 in this order; PR 4 needs PR 3, PR 5 needs PR 4. PR 6 and PR 8 need PR 5, PR 7 needs PR 5 and
can be built beside them. The comparison of PR 9 needs PR 2 only; its last test needs all the others.
