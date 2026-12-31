# IDs and names

The hidden IDs of objects inside a project, the identifiers and structured item numbers of library items, and the numbering schemes.

The records these IDs name (functions, placements, connection points, lines, PLC cards and so on) are in [domain-model.md](domain-model.md).

## IDs

Objects inside a project and items that travel between projects get different kinds of ID.

**Objects inside a project** (devices, functions, pages, connections and so on) have a 64-bit integer ID:

```text
ID = client × 2⁴⁷ + counter      (16-bit client number in the high bits, 47-bit counter)
```

- **Written form:** in the project's files an ID is the string `"client.counter"`, always with both parts: `"0.17"`
  is object 17 of client 0, `"3.17"` object 17 of client 3. In memory it is the 64-bit number. The string is readable,
  safe in JavaScript (which loses precision above 2⁵³) and as fast to read as a number (measured,
  [plan 3.25](../roadmap/plans/3-25-readable-files.md#4-references-and-names)).
- **The counter starts at 0 for every client** and counts up, so IDs stay short: client 12 makes `"12.0"`,
  `"12.1"`, `"12.2"` … A kind whose records are grouped in files takes aligned blocks of 16 (its group size) from the
  same counter (kind blocks, [plan 3.25](../roadmap/plans/3-25-readable-files.md#grouping-key-open)). The counter and
  the open block of each kind are kept per computer, project and client in the user's settings folder, so a new
  editing session or a run of the command line continues them instead of starting new blocks.
- **A new project** made on a computer (also from a template) is client 0 until it is saved as a project folder or
  split project; then it takes that computer's client number like any working copy (below). A project from before
  3.28 keeps the client-0 IDs it holds, registered in `data/clients/0.json`, but a working copy of it creates its new
  objects under a number of its own; a single project file stays client 0.
- **Save as and copies made by hand** ([3.18](../roadmap/phase-3-project-file.md#3-18)): a project folder written by
  Save as (also `save_project --path` of the command line) gets a new project ID and is written as client 0, so it
  takes a number of its own under that ID and nothing of the counter it came from. `computer.json` also keeps where
  each project ID was opened (`Computer::folders`, canonical manifest paths): a folder whose ID another of those places
  still holds is a copy made by hand and is offered a new ID (`layout::recognise`, the editor's question,
  `new_project_id`). A place counts as gone only when its manifest is not there while its drive or share is (on
  Windows the root of the path exists, elsewhere the nearest folder above it that exists is not empty and is no folder
  removable media are mounted in), so also when the folders around it moved or were deleted, or when it names another
  project; then the folder opened now is where the project moved, also beside a copy that was kept. A place that cannot
  be read (a share offline, a drive not mounted, a mount point without its file system, a locked or damaged file) is
  kept, and the folder opened meanwhile is not recorded. Before a folder is called a copy, a file with a random name
  written beside it is looked for beside the other place: one folder reached by two names (a share by its short and
  its full name) is recorded under both and is no copy of itself. The record on disk counts: a program adds the
  places it recorded and takes out those it forgot, a counter it keeps changes none. A folder in a git work tree is
  never told: a copy made by hand there cannot be told from a clone, and taking it for one is the safer error (a new ID
  for a clone would split the project). Known limit: the folder of an ID that this computer opened first counts as the
  original, also when it was a copy made before this version (its places start empty), so the real original can be
  the one called a copy.
- **Why the client number comes first:** the IDs of each client form one continuous range, so new objects always
  come at the end of their range, records of one client are grouped in their own files and the order of the files
  stays stable.
- **Working copies without a server** (git clones, copies on a share): each computer picks a random unused client
  number, one of the 65,536 the 16-bit client number allows, and records it in `data/clients/<n>.json`, mapped to a
  random computer ID in the user's settings folder, so a reclone on the same computer reuses it
  ([ADR 0001](../adr/0001-object-ids.md), item [3.28](../roadmap/phase-3-project-file.md#3-28)). Built in
  `openecraft_core::working_copy`, with these limits for now: the number is one of 1 to 63, so that every ID stays
  below 2⁵³ while the files and protocols write IDs as JSON numbers (the full range waits for the `"client.counter"`
  strings of plan 3.25), and two copies that pick at the same time meet about once in 63; the client file names an
  ID made from the computer ID and the project (`Computer::id_in`), so projects of one computer cannot be linked by
  it, and the name `working copy`. The record is `computer.json` in the computer's local data folder (on Windows
  `%LOCALAPPDATA%`, which roaming profiles do not copy to other computers), which the editor and the command line
  share under a lock (the browser's local storage for the web editor); it is read again when a project is opened and
  written before the files that hold new IDs, which are not written when it cannot be. A run whose record cannot be
  kept at all takes an unused number for itself and registers none. A working copy never takes client 0, so two
  computers that open a project from before 3.28 do not clash; a single project file and a subproject stay client 0,
  and the split files of a client-0 project (also in an archive) keep its counter in `data/next_id.json`. The open block of each kind is added with kind blocks (plan 3.25 PR 5: `Project::new_id`
  takes every id from one counter until then, so there is no open block to keep).
  Copies on one computer share its number and counter: two copies edited at the same time (two worktrees open in
  two editors) each go on from the counter the record held when they were opened, so their new objects can get the
  same IDs; this waits for a number per open session, left to a later pull request of 3.28.
- **A clash** (two working copies picked the same number before either pushed) is found when a pull or merge brings
  in a `data/clients/<n>.json` that registers a number of this computer to another computer ID, or objects of such
  a number this copy does not have (every number registered to the computer is checked, so a resolve that was undone
  is found again). Ids are taken only from where the model keeps them (its object list and `id` fields); texts and
  property values are never read or rewritten as ids. Before merging, `openecraft-cli resolve_client_clash` (project
  folders and split projects) reads the other side and the merge base from git, refuses while a merge, rebase or
  cherry-pick is under way or in a shallow clone, and runs the built-in command `renumber_working_copy` (also over
  MCP and in the Plugins tab, `working_copy::resolve_here`): the local copy takes a new client number (the one the
  other side registers to this computer, one it registered here, or an unused one) and its objects and custom
  property ids (those of the client, `"client.counter"` from counter 65,536 on) the base does not have are renumbered, with every reference to
  them, as one change (`Project::resolve_clash`). The ids the project keeps as text are renumbered at their known
  places: the page ids of the export baseline (`|page_id`) and the item of accepted check messages. It refuses when
  no number is left and when a subproject taken out holds ids to renumber (its file keeps the old ids). The client
  file moves to the new number; the computer's record is read again for the counters and marks the old number as
  given up, so an editor or MCP session still open as it stops writing on every save (`Installed::keep`) and a
  reopened copy and a later resolve do not take it again. The clash of two other computers is an error naming
  both. Limits: split projects share the key `*` in the record, so their numbers are not marked and their open
  sessions are not stopped; a program built before 3.28 writes the record without the numbers given up; pushed
  means what the merge base with the revision given has, so objects pushed only to another branch are renumbered;
  a resolve under another computer record (WSL, another account) does not see the number the copy used and names
  the two computers instead; other clones on the computer take a number of their own when opened, not the one the
  resolve took. The merge then succeeds; it must be a merge, since a rebase replays the commits
  from before the renumbering. The merge driver cannot renumber a whole project from one file: it fails on the
  client file and names the command (`merge::client_clash`), and a client file git merged as text names it on
  opening (`merge::client_conflict`). The editor's Git pane offers the step before a pull that merges.
- **Linked work trees of git** lie on one computer and are edited at the same time, so each has a client number of its own: the
  computer's record keys it by the project and a slot (`working_copy::trees`, `layout::working_key`), with its own counter and
  numbers given up. A new work tree takes over the slot of a removed one. The main work tree and clones keep the number of the
  computer.
- **Server:** each user, device, agent or branch that joins a project gets the lowest unused client number of the
  project's client table and keeps it. It can then create objects offline without ever colliding with another
  client. This replaces today's project server, which reserves a block of 1,000,000 counters per session.
- **The client table** records who each client is, so every ID shows who created the object. The rename and audit
  logs use this.

**Items that travel between projects** (symbols, macros, plot frames, forms, parts, property definitions and so on)
have two identifiers:

| Identifier | Example | Rules |
| --- | --- | --- |
| Hidden ID | UUIDv7 | Identifies this exact item and its history, unique worldwide without coordination. Used for hashes, revisions and updates |
| Item number | `1.10.20.10.2.0.1.A` | Structured (below), set by the user and kept the same across libraries: the normally open contact has the same number in the IEC library, in the NFPA library and in every customer's standard. Unique within its kind and library |

**Structured item numbers.** An item number is not a running count. It is a text of segments joined by dots, which
place the item in a tree, so related items sit together and a new item's number follows from where it belongs.

**Function definitions are library items too,** numbered down to the definition level; a symbol's number is the
number of its default definition followed by the symbol and its variant. Definitions describe logic, not drawings,
so they are the same for every standard and live in the General standard ([Standards](standards.md#standards)); a company can add
definitions of its own.

**The default scheme for symbols** follows the levels of EPLAN's function definitions (trade, area, category, group
and definition, [structure.md](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/structure.md#1-function-definition-levels)), with one more level for the number of connection points. The reference lists EPLAN's trades and categories and maps each
category to an area here. The names and numbers of OpenECraft's tree are its own. Below the definition come the
symbol and its variant:

| Segment | Example | Meaning |
| --- | --- | --- |
| Trade | `1` | Electrical engineering |
| Area | `10` | Coils and contacts |
| Category | `20` | Normally open contacts |
| Group | `10` | Normally open contacts: the basic function |
| Points | `2` | The number of connection points; `n` for definitions that take any number |
| Definition | `0` | The general definition; exact ones follow, such as `10` for a power contact and `20` for an auxiliary contact |
| Symbol | `1` | The drawing of this definition; further drawings of the same function get further numbers |
| Variant | `A` | A drawn orientation (A to H, [E-05-017](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/05-symbols.md)); symbols can also be rotated and mirrored freely |

The general normally open contact with two connection points is then `1.10.20.10.2.0.1.A`, and the power contact
`1.10.20.10.2.10.1.A`.

| Trade | Areas, for example |
| --- | --- |
| `1` Electrical engineering | Coils and contacts; switches and push buttons; protective devices; motors and drives; signal devices; measuring devices; power supply and converters; passive components; semiconductors; sensors; terminals; plugs; PLC; cables and connections; potentials and interruption points; black boxes and device boxes; single-line; building installation |
| `2` Fluid power | Hydraulics; pneumatics; cooling and lubrication |
| `3` Process engineering | P&ID equipment, valves, instruments and lines |
| `4` Mechanics and panel layout | Enclosures, rails, ducts, busbars, mounting parts |
| `9` General | Graphics, frames, symbols without a function |

What each level does:

- **Trade, area and category** sort the tree and decide the behaviour of the function: a contact is evaluated as a
  contact, a terminal as a terminal.
- **The points level fixes the connection points.** A symbol always has a fixed number of connection points; only a
  function definition can be variable.
  - Under a number such as `2`, every definition and symbol has two connection points, so switching standards is
    safe: items with the same number connect the same way.
  - Under `n` (for black boxes, device boxes, PLC cards, plugs and multi-pole devices; [connection points](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/structure.md#6-connection-points)), one definition
    serves symbols with 2, 3 or more connection points, optionally within a minimum and maximum.
  - On a switch of standard, connection points are matched by their designations. A point the new symbol does not
    have is kept with the old symbol and reported.
- **General and exact definitions.** The general definition (`0`) stands for any function of its group, for a project
  whose parts are not chosen yet; on device selection it matches every exact definition of the same group. Parts use
  exact definitions only.
- **The definition carries the function data:** identifying letter, default properties, connection point
  designations and the property arrangement.

**Default schemes of other kinds**

| Kind | Default scheme |
| --- | --- |
| Function definitions | Trade, area, category, group, points and definition: `1.10.20.10.2.10` |
| Parts | The product groups of `openecraft-parts`, which follow EPLAN's product group numbering ([E-13-017](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/13-parts.md)), then the part number |
| Plot frames | Paper size, orientation, frame number: `A3.landscape.1` |
| Forms | Report kind, form number: `terminal_diagram.2` |
| Property definitions | Their dotted names: `core.device.rated_voltage` |
| Report definitions, replacement tables, schemes, rule sets, dictionaries, layers, workspaces | Kind, then a name or number: `scheme.numbering.2` |

Every kind of library item in OpenECraft's library (section [Storage](storage.md#storage); EPLAN's master data: [structure.md](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/structure.md#9-master-data)) has an
item number in this form, so the scheme is general enough for all of them; only the default segments differ. Macros
are the one exception: they are named, not numbered (below).

- **No limits:** a number can have any number of segments, and a segment any number of digits or letters. There is
  always room for another item, group or level.
- **Sorted by segment:** segments compare as numbers where they are numbers, so `1.20.9` comes before `1.20.10`.
  Numbers are given in steps of 10, so a new item fits between two existing ones; where there is no gap, a further
  segment does (`1.10.20.10.15.1`).
- **No cost in speed:** item numbers are never record keys. Placed objects refer to the hidden ID of the project's
  library key record, and numbers are compared only when an item is resolved, for example on opening or when the
  standard is switched.
- **Schemes describe, they do not limit:** a numbering scheme per kind (symbols, macros, plot frames, forms, parts
  …) is a library item that names the segments, translates those names and suggests the steps. A company can add a
  segment, such as a sub-group, without a change to the software. OpenECraft ships a default scheme for every kind.
- **Sort order apart from the number.** Every item and every node of the tree has a sort key (section
  [Manual order](object-model.md#manual-order)). Dragging an item or a whole group to another place in the Insert center or a library
  changes only its sort key, never its number, so a tree that was not planned ahead can still be put in the right
  order. Without a sort key, items sort by number.

**The shipped numbers (roadmap 3.7, first slice).** The numbers of the shipped items are derived and never stored, so
project files do not change; the schemes are data of `openecraft_model::item_schemes`, the numbers come from
`openecraft_core::item_numbers`, and the Insert center builds its symbol and macro trees from them: the symbols per
symbol set (the standard symbols open; the single-line symbols, NFPA and the national sets closed beside them; a search
that finds one set shows its trades at the top), each set by trade › area › category (the deeper segments only sort
the entries), the macros by their category paths.

- **Function definitions** have their number as a column of their table (`model::functions::ROWS`).
- **Symbols** have frozen numbers in `item_schemes/symbols.tsv`: the number of the definition the symbol was filed
  under (its default definition, or the one the table `FILED` of the example `number_items` names for a symbol whose
  default does not fit it, so that installation, fluid and NFPA symbols lie in their trade), then the symbol in
  steps of 1 and the variant `A`. The example appends the numbers of new symbols and never changes a line: the frozen
  number is the symbol's own, so a later change of the table of definitions (a symbol listed under another
  definition) does not renumber it, and the tests only ask that its first six segments are the number of a definition.
- **One number per function, one symbol per set.** The national copies (GB, GOST, JIS) and the NFPA twin of a symbol
  take the number of its IEC symbol; numbers are unique within a symbol set, which tells them apart until the
  standards of 3.6 resolve a number to the symbol of the project's standard. The single-line symbols of overview
  pages are a set of their own with numbers of their own.
- **Macros are numbered by their name path:** the levels of the category, separated by ` / ` with blanks (a slash
  without blanks, `I/O modules`, stays part of the level), then the name as one segment, dots and all, such as
  `Motors.Star-delta.Fan` for the macro `Fan` of the category `Motors / Star-delta`; the last segment of a macro number
  is always the whole name, so the number of `Fan 1.5 kW` shows a dot that is no level. The name, blanks and all, is the macro's key
  in its library, so no two macros have the same number; printed, a name with dots can read like a deeper path
  (`A` › `B.C` and `A` › `B` › `C` both print `A.B.C`), so the Insert center shows the number in its node and
  `list_macros` gives the name beside it. No macro of the macro library is shipped; the 3D macros of the panel layout
  are the kind `panel_macro`, numbered by their name.
- **Counted kinds:** a plot frame by paper, orientation and its count among the frames of the same paper and
  orientation (`A3.landscape.1`), title blocks, page templates, property arrangements, letter schemes and numbering
  schemes `<kind>.<n>`. These counts are frozen in `item_numbers/frozen.tsv`, so an item inserted before others in
  the shipped lists takes the next free count of its group and the others keep theirs.
- **The other kinds** follow from what an item is: a report form `<report kind>.1`, a part by the EPLAN product groups
  of its classification and its part number (the last segment holds the part number, dots and all), a property by its
  dotted name.
- **User symbols** have no number in this slice; slice 2 stores numbers of the user's own items.
- **Command line and MCP:** `list_numbering_schemes` and `library_items` of the plugin `numbering`, which need no open
  project; the prefix of `library_items` is compared as text at a dot, so a printed part number or the start of one
  finds the part, and a symbol record names its set. `list_macros` gives the numbers of a macro library file.
- **Schemes of the project (library kind `numbering_scheme`):** the project or a standard of it can have a scheme of
  its own for the numbers its symbols or function definitions keep (`Project::numbering_schemes`,
  `model::numbering_schemes::ItemScheme`: the kind, which is its key, and the segments with key, name and step).
  `item_numbers::schemes` gives the scheme that applies to each kind: the one found through the standards, else the
  shipped one. `set_item_number`, the check `item_numbers` and the Insert center read the numbers by it; the segment
  `points` is compared with the connection points. The numbers of the shipped items stay those of the shipped schemes,
  as do the kinds whose numbers are derived.
- **Search:** the Insert center finds an entry by its texts, the titles of the nodes it lies in (and a symbol by the title
  of its symbol category) and, word by word, by its number: a word with a dot is the start of the number in whole
  segments (`1.10`, any case) or a pattern with `*` / `?`, so `1.10.20 nc` finds the NC contacts; a digit alone would
  find a whole trade.
