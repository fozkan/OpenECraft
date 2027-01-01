# Revisions, review and change management

Revisions with locked pages and marked changes, the approval workflow, checkpoints with compare and merge, comments and redlining, and change requests.

## Revisions

A revision stores a snapshot of all pages and can release (lock) them;
locked pages are read only. Changes since the last released revision (added / changed /
removed symbols, wires, texts, graphics, dimensions, images, connection and cable
definitions, T-junctions, regions, pages and their properties) are listed, marked on the pages with a revision
triangle and reported in the *revision overview*; changed items name the changed
properties with old and new value (`Device tag: -K1 › -K2; Position`).

The command `revision_changes` (command line, MCP, the Plugins tab) lists the changes since
any revision or checkpoint, chosen by its name, not only since the last released revision: the
changed items of each page and, for a revision that keeps the whole project (released by this
version or a later one) and a checkpoint, the changed devices, terminal strips, plugs, cables,
parts and settings, compared with that project.

The *Revisions* pane chooses how the changes are marked: *Revision style* picks one of the
project's revision styles (*Built-in style*: the revision triangle alone) and *Marks since* the
revision the changes are marked since, from the list of revisions (*Last released revision* by
default). The pages on screen, the revision overview and every export follow the choice; the
command `set_revision_marking` sets both on the command line and in MCP. An export can mark the
changes otherwise without changing the project: the PDF, SVG, HTML, DXF and DWG exports take a
*Revision style* and a *Marks since* of their own (parameters `style` and `since`; *As in the
project* by default).

*Revision markers* in the same pane set the look of the triangle with the revision index:
*Show* hides it everywhere (also where the revision style puts one), *Own colour* gives it a
colour of its own instead of the one of the style's marks, and *Size* its height (3.8 mm unless
changed, 1.5 to 20 mm); the pages, the overview and the exports follow, and
`set_revision_marking` takes the same as `marker`, `marker_color` and `marker_size`. Every row of
the list of revisions has *Edit date, author and description*, which corrects them also for a
released revision (its index and the pages it keeps stay), and *Delete revision*, which removes
a draft as well as a released revision after asking: the pages a released one kept are lost,
the project's revision goes back to the last released one left and the changes are marked since
it. The commands are `edit_revision` and `delete_revision`.

A change that would edit released pages (renaming a device or cable, an identifier of the
structure, a cell of a table, a symbol on a page, the letter codes) is not just refused: the
editor says which pages are released and offers to start the next revision. Yes keeps what the
released pages look like (a page locked without a revision gets its snapshot first), starts the
next revision as a draft, unlocks only the pages named and makes the change, all as one undo
step; release the revision again when you are done. Pages that a subproject holds are locked
for another reason and are never unlocked this way. On the command line and in MCP every command
that changes the project takes the parameter `start_revision` for that yes; without it the
refusal names the pages and the parameter.

What a release protects: the page with all it holds, the property values of the page and its symbols,
and the data of its devices and cables where the page shows it (a placed property, the core of a
wire). What a page only takes from the rest of the project goes on following it: the number of pages,
cross references, the title block, the plot frame and the stamp, libraries and standards, the panel
layout and reports. For an unchanged record keep the PDF exported at the release. Two commands put a
new project in the place of the open one, its released pages included, and can be undone:
`generate_from_specification` and `generate_meter_cabinet`.

## Programs and AI agents

Releases and safety sign-offs are left to a person. A script, a plugin or an AI agent prepares them and is refused when a
step would complete one, by whatever command:

- releasing a revision, changing or deleting a released one, approvals and approvers;
- accepting a finding of a safety check (safety functions, short circuit, busbar and assembly ratings);
- the inspector, the tester, the answers OK and Not OK, the limits and the signature of the inspection report, and any
  change of a signed report;
- taking a protection off, and unlocking released pages without starting the next revision;
- measured values an inspector or a tester answers for, and who approved a page or the project in the title block;
- taking over a branch that brings one of these.

A program can start the next revision as a draft when one is released, fill in measured values, and suggest a change
of the check settings or an acceptance with `suggest_check_change`. A person confirms or dismisses it in the *Check settings*.

*Check settings › Programs and AI agents* sets what programs may change of the check settings: everything (the default),
only suggestions for the safety checks, for a lower required performance level or a safety function removed and for the rule sets, or only
suggestions. Where a program lowers such a level, the accepted messages of that safety function count again. A program cannot change this setting. Each
change a program makes is recorded with its date, the program and the value before; the *Revisions* pane lists those since the last
release beside the button that releases, and always shows the setting in force. The setting is saved in the project; an older version
of OpenECraft that saves the project resets it to the default.

Before a release a person sees which safety checks are off or lowered now, with the number of their findings, whoever changed
them and whenever: in the *Revisions* pane, in the question that starts the next revision and in the question at a terminal. A
check that is off stays off after the release, and is named again before the next one.

The setting does not cover the data the safety checks work with: the supply, the channels of a safety function, the declared
ratings of an enclosure. A program may always enter them; each change is recorded and listed with the others. Changes of part data (breaking capacity, for example) are not recorded. When the project
later gives other verdicts or limits than those an inspection report was signed with, the report shows the signature as
*Out of date*.

Before a branch is merged, the *Project branches* pane lists the releases and sign-offs it brings, with their names and dates. It cannot
tell which program wrote them. Over MCP an agent also writes a project over no other existing one, and repairs a project folder only with files as they were last saved: an earlier copy would bring back what a person changed since. An AI agent with a shell can run git or `merge_project_file` itself; the refusal holds for MCP only. A check scheme whose file another program changes is taken over and recorded while the project is
open; one changed while it was closed is named in the *Revisions* pane. A master library the project follows is recorded the same way.

The program takes an edit in the editor as made by a person, unless a plugin or a stored script made it. The question
at a terminal protects against accidents and ordinary agents, not against somebody with a terminal of their own. Nor can the
program tell who controls the mouse or changed a project file outside it.

## Release workflow

With approvers defined (*Project data › Revisions… › Approval
workflow*: user names and the number of approvals needed) a new revision starts as a
draft, is submitted for review, approved or rejected by the approvers (recorded with
user, date and note) and released once approved. Pages changed in any way after the
submission block the release until the revision is submitted again (earlier approvals
become void).

## Checkpoints and compare / merge

A released revision keeps the whole project as it was at its release (pages, devices, parts,
cables, panel layout, settings). A checkpoint keeps it too without releasing anything: it is
listed with the revisions, but locks no pages and takes no revision index.
*Project data › Compare and checkpoints…* creates and deletes checkpoints and compares the
project with a revision, a checkpoint or another project file: added / removed / changed pages
(with the changed items), devices, parts, potentials, cables, harnesses, enclosures, terminal
strips, plugs, PLC cards and settings sections. Selected differences are taken over. A project
of an earlier version converts as it is opened: the baseline a release stored becomes the
project of its revision, a baseline saved by hand a checkpoint. On the command line and in MCP
the command `checkpoint` creates a checkpoint and, with `discard`, removes it.

The commands `compare_projects` and `verify_incoming` (command line, MCP, the Plugins tab;
the parameter `revision` names a revision or checkpoint, `baseline` is its former name) list
the changes object by object, by the id of each object: added, removed, changed and
moved, with every changed property and its old and new value; a renamed device is changed,
not removed and added. `verify_incoming` verifies an incoming project against a reference
(a revision, a checkpoint or another project) without changing either: its changes, the data check, the
check findings the reference does not have and the violated planning rules.

Two projects without a common history have no ids in common. With the parameter `scheme` set to
`standard`, both commands pair pages, devices, symbols, cables and parts by the ids another
system gave both, then by name, tag, designation and number. Objects that cannot be told apart
are listed as ambiguous, not as added or removed. The check findings are still recognized by the
ids: between such projects `verify_incoming` lists almost all of them as new.

A project can keep comparison schemes of its own, as library items that a standard can hold too:
`set_comparison_scheme` sets for each kind of object the matching keys (formats, tried in order)
and the properties compared, or removes a scheme; `list_comparison_schemes` lists those that can
be named in `scheme`.

A *workflow bundle* names one scheme of each kind: a check scheme, a comparison scheme, an import scheme, a labeling
scheme, a revision style and a numbering scheme of the revision index. Using it sets them all in one undo step, for
example for a handover to a supplier; a kind it does not name keeps its scheme, and with a scheme missing nothing
changes. Make and use bundles under *Master data › Schemes* or with `set_workflow_bundle`, `use_workflow_bundle` and
`list_workflow_bundles`. Another project is then compared, and a list of devices imported, by the scheme of the bundle
unless you choose another one. A bundle taken from a company library brings the schemes it names.

In the Compare window *Pair objects by* chooses between the id and a comparison scheme. By a scheme the window
also says how many objects of each kind it paired and lists those whose key is not unique. Nothing can be taken over
then, since taking over goes by the ids. The scheme is read from the open project. A revision or a checkpoint is compared by the id when it is
chosen. If a comparison ends early, the window says that its list is not complete.

For a project in a project folder, `list_deletions` (command line, MCP) names who deleted the
objects a revision or checkpoint still has, and when, from the history of the folder.
The Compare window shows the same beside each deleted object once the changes are saved.
When a part of the history is damaged, the window says that the names are uncertain.

Compared with a project file, the window has *Check the project of the file*: it checks that project as `verify_incoming` does,
with the open project as the reference and without changing either.
Two projects without a common id are not compared by their check findings; all of the file's are listed then.

## Review: comments and redlining

Comments on a page position with status (open, in
progress, resolved, rejected), author, date and replies; redline (to be changed) and
greenline (changed as built) markup as line, rectangle, revision cloud or text. They are
drawn on a layer of their own (shown on screen, not in exports), listed in the *Review*
tab of the navigator and can be added to released pages and to pages another user has
locked. On the project server they are merged record by record without locks.
**PDF comments** a reviewer made in a PDF export (Acrobat or another viewer: notes,
text boxes, highlights, shapes, replies) are imported into the review layer
(*Review › Import PDF comments…*, command `import_pdf_comments`); rectangles and
lines also become redline markup, comments imported before are skipped. A comment goes to the page it was made on, also when
only some pages were exported, or pages were moved since.

The name on comments, replies, markups, approvals and new revisions, which is also the
name checked against the approvers, is a name the project server knows (the user of the
open shared project, also while the sign-in has expired, the caller a
server behind Cloudflare Access names, the signed-in user, a user name typed for the
server); without one it is the name of *Settings › General* (also the creator of a new
project), else the account name of this computer or the project's creator. Setting a
name there changes the name approvals are checked with.

## Change requests

Requests from inside or outside the project (number, title,
description, requester, origin, priority, status, affected pages and devices,
implementing revision) with linked comments (*Project data › Change requests…*). Exchange
with other systems as CSV (`Number;Title;Description;Requester;Origin;Date;Priority;
Status;Pages;Devices;Revision`) or JSON; importing updates requests with a known number.

## Project branches

*Project branches* (beside *Compare and checkpoints*) keeps changes apart from a project folder until they are reviewed: *New branch*
makes a branch of the project as it is, *Show* edits it while the project waits unchanged, *Review changes* shows
the branch and lists what it changed since it started in the Compare pane, and, back on the project, *Merge* takes its changes into the project as one undo
step, by the same rules as the git merge driver. Where the branch and the project changed the same value the merge
stops and lists the files: choose *Keep the project's* or *Take the branch's* for each, then merge again. A branch
keeps its start after a merge: merging it a second time brings back what the project changed or removed since, so it
is asked about first; for more work make a new branch. The title and the status bar name the branch shown. Branches are
kept in `branches/` of the folder, not in git; the command line and MCP have the same functions (`branch_create` and
the others), and an AI agent can be kept on a branch of its own (`OPENECRAFT_MCP_BRANCH`).

*Take project changes*, on the branch shown, brings what the project changed since into the branch as one undo step of the
branch. Where both changed the same value it lists the files as the merge does; choose a side for each, then *Take with these
sides*. The branch then goes on from the project as it is: *Review changes* shows its own changes alone, and what was decided
is not asked again by the next update or the merge. The project is taken as its folder holds it,
without what another program has not saved there yet. A branch that was merged takes no project changes, since an undo of the
merge would then lose its work: make a new branch, or undo the merge first. The undo is not enough where the project itself
changed a value the branch changed too: make a new branch then.

**A branch of a working section** hands a part of the project to one person: choose the section beside the name of the new
branch (*Whole project* limits nothing). The branch may change only that section, and the project leaves the section as it is
until the branch is merged; both refuse any other edit with the reason.

- **The objects are fixed** when the branch is made: the pages, devices and cables the section holds then, without the report
  pages. Changing or deleting the section in the project changes nothing for the branch. New pages, devices and cables have to
  be selected by the filter as it was, or be on a page of the branch.
- **Across the border:** on a page of the section everything drawn may be moved and connected, also the contact of a device
  outside, but such a device is not added, deleted or renamed there. Renaming a device of the section reaches its symbols on
  the pages outside.
- **What may not be edited is shown** before an edit is refused: a page outside the section on the branch, or a page of the held
  section in the project, has 🔒 on its tab and in the page list and is read only, and the page and its *Properties* name the
  section, in the project also the branch that holds it. On such a page the texts of a device that may still change stay
  editable in *Properties*; on a page that is not marked, *Properties* names the device that is kept.
- **The lists beside the pages** mark the same with 🔒 and the reason: a device, a cable or a row of *Edit in table* of which
  something is kept, with the commands and cells off that would be refused, and on a branch or with rights on a section the parts
  of the project and the panel layout as a whole. *Fill* and *Replace* in the table and a replacement of symbols throughout the
  project leave out what is kept and say before how many and why; so do a CSV or Excel file read into a table, *Copy into project and
  edit all N placements* and an update of macro boxes.
- **Terminal strips, Plugs, PLC and Unplaced** turn off what would be refused, with the reason: the jumpers and settings of a strip, a
  terminal or pin that may not be moved, a card, its start byte and its points. The potentials, the PLC hardware and the
  symbols of the project are read only as a whole on a branch and with rights on a section.
- **Changes of the project since** reach the branch with *Take project changes*: what is outside the section is taken as it is, what
  is inside is merged. The branch keeps its objects and those it made. What the project added to the section meanwhile stays
  read only on the branch, since the project does not hold it, and new objects follow the filter as the project has it now.
- **Tags and numbers:** automatic tags go on from the project as it was when the branch was made. If the project gave the same
  tag to a device of its own meanwhile, the merge and *Take project changes* name it: rename one of the two.
- **Data of the whole project** (parts, forms, settings, panel layout, comments) is refused on the branch: add a new part to the
  project, then take the project changes. Report pages follow again after the merge.
- **Two branches** cannot hold sections that share an object. A branch of the whole project may change a held section, but
  merges such a change only after the section is given back.
- *Release section* gives the section back without a merge. The branch stays and can still be merged, with conflicts where both
  sides changed a value, as long as no other branch holds the section. Discarding the branch releases it too.
- The merge and the return of the section are one undo step.

## Git

*Git* (beside *Project branches*, desktop only) shows the state of the git repository a project folder or split project is
in: its branch, how many commits it is ahead of and behind its upstream branch (as of the last fetch), a merge or rebase
under way, and the changes since the last commit by page and object instead of files. A click on an object goes to it,
a click on its changed properties shows the old and the new values in the Compare pane, and *Compare with the last commit*
shows all of them there. The pane reads the state again after every write of the folder, when the editor gets the
focus and with *Refresh*. Reading changes nothing.

*Page pictures* in the pane compares two commits or branches: choose or type the two revisions under *Before* and *After*
and click *Compare*. The list names the pages that look different, also through a change of a device or a title block, and
the new and the removed ones. A click on one shows it before and after, side by side: the mouse wheel zooms and dragging
moves both pictures together. The two states are compared as they were committed, and changes not committed are not among
them. *Cancel* ends a long comparison.

*History* in the pane lists the changes of one page or device, the newest first, with their time and author, under the commit that
brought them: of the device selected in the editor, else of the page shown there. *Take the selection* changes to what is
selected now, and *Choose* offers every page and device, also those removed since. The changes of a device are those of its
data, its name and all its functions, on whatever page and under whatever tag they were. A click on a commit opens *Page
pictures* on it and the commit before it. A change that is not committed is listed under *In no commit yet*. The list comes from
the `history/` folder of the project, so what was drawn before the folder had one, or was dropped by a clean-up, is not in it,
and a change of a table of the project (cables, terminal strips, PLC cards, the cabinet layout) is not listed under a device. In
a clone without all commits the pane says where it cannot tell the commit; nothing is fetched. Without a git repository the
changes are listed without commits.

*Set up the repository* in the pane (or *Set up git* beside *Git*, which shows it) makes a repository in the folder of the
project where there is none, and registers in it what OpenECraft needs: the merge driver, long paths on Windows, a hook
that checks every merge (`post-merge`) and one that writes the last changes of the editor into the files before a commit
(`pre-commit`). A hook that is there already is kept, and the pane shows the line to add to it. With the tick for the
GitHub workflow it also writes `.github/workflows/openecraft.yml`, which checks the project on every pull request. Nothing
is committed, and running it again changes nothing.

*Commit* in the pane (or *Commit to git* beside *Git*) commits the changes of the project under a message proposed from them,
which you can change. Files that are not of the project have a tick in the list and go into the commit with it only;
`.gitattributes`, `.gitignore` and the workflow are ticked from the start. What was staged with git and is not ticked stays
staged. The last changes of the editor are written into the files first, and the files are checked as `check_files` does: a
broken one refuses the commit. When a hook refuses it, its message is shown and nothing is lost. You can work on meanwhile;
what you change then is left for the next commit. *Cancel* stops a hook that does not end. When git knows no name and email
yet, the pane asks for them and keeps them in the settings of this repository. During a merge or rebase, and without a
branch, the pane commits nothing and says why. Nothing is sent.

*Fetch*, *Pull* and *Push* in the pane (or *Pull and push* beside *Git*) exchange the commits of the branch with its remote.
*Fetch* changes no file: afterwards the pane tells how far the branch is behind. *Pull* merges the commits of the upstream
branch and never rebases; commit your own changes first, as a pull with changes not committed is refused. When both sides
have commits, the pane checks them first as `merge_check` does and shows what both changed: go on with *Merge all the same*
or leave everything as it is with *Cancel*. When two working copies use one client number, *Give this working copy a new
number* puts that right; commit it, then pull again. Go on working during a pull: your edits are made again on the files that
came in. *Push* never replaces commits of others: when the remote has some that you lack, the pane offers the pull. The first
push of a branch sets its upstream branch, and with several remotes you choose one. git signs in as it does elsewhere on
this computer (a credential helper, an SSH agent); nothing asks in a terminal, and *Cancel* ends a server that does not answer.
Where a repository has no remote yet, make an empty one at GitHub or another server, enter its address in the pane and click
*Add the remote*. *Change the address* corrects it until something was pushed or fetched; after that use `git remote set-url`.

A merge with conflicts stays under way: the pane lists the files, which keep the side of your branch for now, and your edits
are kept but not written to the files. For each value both sides changed it shows the object, the property, the value before
and those of both branches: take a side for each, then *Finish the merge* writes the files, checks the project and commits. What
only one side changed is merged without a question. For a page or an object that one side deleted and the other changed you
choose whether it stays: its property values, the data of its device and its structure come back with it. When both sides gave one tag or number to different objects, the pane shows first what each becomes
or why it stays. A file that is not of the project is left to git (`git add`) and has to be resolved first; the sides you took stay. A hook that refuses
the commit changes nothing, and your choices stay. *Take the merge back* puts the files and the branch back as they were, also
after choices; or finish the merge with git, and your edits go with the next commit. A project you open during a merge keeps your
edits back too, but one with git's conflict marks in its files does not open: take that merge back with `git merge --abort`. A merge
started outside the window while the project is open holds nothing back. A rebase or cherry-pick is left to git. A split project is pulled the same way; when another program has the project folder open, pull there.
A pull that changes files of another project open in the editor is refused: close that project first.

*Branches of the repository* in the pane (or *Git branches* next to *Git*) lists the git branches. *Create branch* makes one from
the commit checked out and takes your changes along. *Switch to it* shows the project as the other branch has it, with the undo
steps of that branch. Commit your changes first: with changes that are not committed the switch is refused and offers
*Commit first*. A branch only the remote has is made on this computer; one checked out in another work tree stays there. What you
edit while git works is made again on the new branch. The switch is refused, too, when the other branch does not have the project
at the same place, when it changes files of another project open in the editor, or while another program works on the project. *Delete* removes only a branch whose commits are merged, and
leaves the one at the remote.

*Work trees for agents* in the pane gives an AI agent a branch in a folder of its own, while your project stays open as it is.
*Create work tree* makes the branch from the commit checked out in a new folder beside the repository; changes not committed stay
with you. *Copy folder* copies the folder of the project there: give it to the agent's MCP server as `OPENECRAFT_MCP_ROOT`
([command line](../command-line.md)). Each work tree creates its objects under a client number of its own, so nothing is
numbered twice when the branch is merged. *Remove* deletes the folder and keeps the branch, and is refused while the folder has
changes not committed, edits not written to its files, files git ignores, or a program that has the project open. A split project has no
lock: whether another program has one open there cannot be told, so close it there first.

*Clone git repository…* under *File › Open project* (desktop only) gets the project of a repository onto this computer: give its
address, the folder it goes into and, if you like, another name for the new folder. The address starts with `https://` or
`ssh://`, or reads `user@server:path`; one with a password is refused, as git signs in as it does elsewhere. A folder that is
there already is never written into, and a clone that fails or that you end with *Cancel* leaves nothing behind. The project in
the clone is opened, also one in a subfolder; with several you choose, and without one the folder stays as it is. Nothing the
repository brings is run, and submodules are not fetched. The Git pane then offers *Set up the repository*, as the merge driver
and the hooks belong to each computer.

*Pull request at GitHub* in the pane (or *Pull request* beside *Git*) shows the open pull request of the branch with its checks
and the list of the changed pages, which the GitHub workflow of the project writes, with links to GitHub. Without one you give a
title, a text and the branch to merge into, and *Make the pull request* makes it. A branch that is not at GitHub yet, or lacks
commits there, needs *Push the branch* first: nothing is pushed by itself. Commits that only GitHub has need a pull first. On the default branch the pane asks for a branch of its
own, and from a fork the pull request goes to the repository the fork was made of. This uses `gh`, GitHub's command line program,
with its own sign-in (`gh auth login`). Without it the pane pushes the branch and opens the page of GitHub for the pull request.
With another server than github.com all but the pull request works.

The pane uses the git installed on the computer and says so when there is none. The settings and hooks of a repository can
name programs, and a folder from someone else can bring them along. The pane runs none of them before you allow it: it
lists them before the set-up and a commit, and instead of the state where git would need one to read the changes (a filter).
A remote in a folder, also a shared one, is listed too: git runs its hooks on your computer.
*Allow these programs* is remembered on this computer for this repository, and you are asked again when they change.
When the hooks lie among the files of the repository and a pull brings others, the pane asks before one of them runs, and pulls
nothing until you allow them.
The same state for scripts and AI agents: `git_status`
([command line](../command-line.md)).
