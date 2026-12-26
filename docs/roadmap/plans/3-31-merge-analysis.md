# Plan 3.31: Merge analysis for git

Roadmap item [3.31](../phase-3-project-file.md#3-31), decision [D-R1](../decisions.md#d-r1). Design:
[operations.md](../../architecture/operations.md#allocation) ("Git branches"),
[object-model.md](../../architecture/object-model.md) ("Devices with the same tag are one device") and
[versions.md](../../architecture/versions.md) ("Git").

**State:** PR 1 to PR 4 are built.

## Goal and done-when

Two branches that each insert a contactor as `-K5` merge into `-K5` and `-K6` after the offered fix, a typed clash is
reported and not changed, and the check before the merge lists every conflict the merge driver later finds, in tests.

## Decisions (made here, open to the maintainer)

- **One set of merge rules.** The analysis makes the merge in memory and lists what the merge itself recorded. The
  conflicts of `merge_files` are the same records, filtered, so the list cannot miss one.
- **A clash of tags is what only the merge makes.** The tags of the merged files are compared with those of each side:
  several objects under one tag that no side alone has under it. This also finds a tag that a rename of a device or of
  a structure level gives. The two sides are compared directly as well, because the merge can drop the name of one of
  the objects: a side that deleted `-K5` and used the tag again, while the other side placed a further contact of the
  old `-K5`. A side that only kept the tag brings nothing, so it is no clash.
- **Edits of different properties of one object are listed too**, as a finding that is no conflict: the merge takes
  both, and a person decides whether they fit together.
- **Automatic or typed comes from the history.** The mark of an automatic value is the operation `Allocate` in the
  lines of `history/`, not a value in the project files. The counters in the index do not tell it: a typed value below
  a counter looks the same. The analysis of the files therefore reports a clash of tags without that split, and the
  command adds it. A mark counts for the last holder of the tag: a tag that came to an object without one (typed, by an
  undo, by the rename of a level) is typed. The commands and the editor marked a given tag when it was the next free
  one; `ops::new_symbol` no longer does with `PlaceCtx::tag_given`.
- **Wire numbers carry their own mark.** A definition point says whether its number was set by hand, so wire numbers
  need no history. Page numbers have no mark at all yet; the command gives none for them.
- **A number is a clash when each side has it on an object of its own.** Wire numbers are compared per connection of
  the merged project, page numbers with the structure of the page. A number that both sides have on one object was on
  several objects before the merge, or is no clash; wire numbers that the settings share on purpose (by potential, or
  by a format without a counter) are none either. A number typed by hand is shared only when the format gives the
  same one.
- **The command never opens the project through the store**, because an open can finish a stopped save or replay the
  journal. It reads the files and git's objects only, and refuses the folder as our side while a merge is under way or
  when a save was stopped.
- **The fix runs after the merge, on the merged files.** The commits of the merge say which object is whose, so no state
  is kept between the check and the fix. An object counts only while the merged files still hold both.
- **The two joined devices are told apart by reading the files twice**: as they are, and with a stand-in tag on the
  incoming object. What names it by its id (parts, panel items, cables) follows it. The difference of the two readings
  is applied to the open project, so everything else in it stays.
- **Each device keeps its own id.** When the joined device has the id of the incoming side, `-K5` gets the id of ours
  back. What goes on showing `-K5` has no changed text then, so `engine::diff` sets its text once more in the same step
  (`op::rebinds`); otherwise it would follow the old id to `-K6`. Exchanging the two ids instead would need no such op,
  but a later merge of the incoming branch would then put its new contacts of `-K5` on the wrong device.
- **Only the incoming side gives way.** Its automatic value is given again also when our side typed the same one; a value
  the incoming side typed stays, also when ours is automatic.
- **Cables are told apart the same way.** Two cables of one tag are joined on reading as devices are, so `op::rebinds`
  covers wires, definition points, cable lines, cable symbols and switched-off content too, and the replay of the
  journal binds them as the step did.
- **What is released or protected stays**, and the other clashes are fixed all the same. A connection that goes on
  through feed-through terminals counts as a whole.
- **The open project must be what its files hold**: a server that had it open before the merge has to open it again.
- **Page numbers stay reported clashes.** They have no mark of an automatic value. A mark needs a new field of the page,
  written by every way to add a page and cleared by every rename, in the file format: that is no small addition.

## Steps

**PR 1 (M). The analysis in core (built).** `openecraft_core::storage::merge::analysis::analyse(base, ours, theirs)`,
a pure function over three sets of project files. It lists: one property edited differently on both sides, one object
edited on both, edits of what the other side deleted, two new objects under one id, one tag given to different
devices, cables or harnesses, clashes of client numbers, different file formats, and files the merge driver refuses.
A test compares it with `merge_files` over generated cases. No front end.

**PR 2 (M). The command `merge_check`** (command line and MCP; built). It reads the three sides from git (the merge base, the
open project folder or a revision, the other revision) as `resolve_client_clash` does, and gives the findings as JSON
and as texts in four languages, with the name of the object at each place. The lines of `history/` that each side
added since the base tell automatic tags from typed ones. A tag without a mark counts as typed, so it is reported and
never changed: this includes tags given by a paste, until
[#1480](https://github.com/nilres/OpenECraft/pull/1480) marks them, and projects without a history. This pull request
also adds the comparison of wire numbers and page numbers given on both sides.

**PR 3 (M). Automatic values given again (built).** The command `merge_renumber` (command line and MCP). For each clash
whose incoming device, cable or harness has an automatic tag, that object gets the next value of the counters of both
sides (`merge_check::values::tags_again`); automatic wire numbers of the incoming side get the next free number of the
settings (`wires_again`), the other numbers stay. All of them are one undo step, `dry_run` lists them first, and what
stays is listed with the reason. Tests: `-K5` on both branches becomes `-K5` and `-K6`, and one undo takes it back.

**PR 4 (S). The check after the merge.** git runs the merge driver for one file at a time and not for files that only
one side changed, so the driver alone cannot compare whole projects. `setup_git` registers a hook that runs the check
when the merge is complete, and the editor runs it when it opens a merged folder. The view in the editor's git pane
belongs to [3.29](../phase-3-project-file.md#3-29). **Built:** `check_merged` compares the parents of the last commit
(or `HEAD` with the branch of a squash merge) by `merge_check`; the hook is `post-merge`, a hook of the user is kept; the
editor shows the list as a message, by the command line installed beside it.

## Known limits

- After merges in both directions two branches have several merge bases. git merges with a base made of all of them, the
  command compares with one and says so (a finding `merge_bases`), so the merge can then differ from the list.
- Wire numbers of connections planned and not drawn yet are not compared. No numbers are compared when a side is
  in a newer format or has a file that cannot be read (`numbers_compared` is false then; the file is
  listed as `refused` with its side).
- Documents, models and the snapshots of revisions are not compared: git merges them without the driver.
- Page numbers have no mark of an automatic value, so a clash of them is reported and never changed.
- Reading a merged project joins two devices of one tag, and the first save writes them as one: `merge_renumber` has to run
  before it, and then lists such a clash as left. A typed clash is joined by that save too. PR 4 runs the check earlier.
- A protected device of either side whose joined id it has keeps the clash: taking the other device away from it counts as
  removing a function. The protection has to go on its branch before the merge.
- What names a device or cable by its text (the symbols of a cable, the source and target of a cable, the owner and the
  drive of a device, a place of the field) follows an incoming object where the incoming side alone wrote the text.
  Further designations and patterns of tags are free text and stay.
- Two objects that both sides made under one id (a project without working copies) are not told apart by `merge_renumber`.
- An object is compared within one file: a symbol that one side moved and whose property values the other side changed
  is not listed.
- Projects written before the index held the names of devices have no clash of tags listed.
- Two branches of a project without working copies can give one id to objects in different files. The analysis finds
  this for devices with one tag that are placed on both sides; the project verification finds the others.

## Order

PR 2 needs PR 1; PR 3 and PR 4 need PR 2. The branches of [plan 3.12](3-12-branches.md) merge through the same
`merge_files` and can show the same findings.
