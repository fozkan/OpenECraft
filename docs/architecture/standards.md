# Standards and structure identifiers

How a project lists its standards and resolves library items through them, what happens to connections and copies when standards change, and how structure identifiers are stored and written.

## Standards

A **standard** is a library of every kind of item drawn or written one way: IEC, NFPA, GB, GOST, JIS, a client's
standard, a company's own. The **General** standard holds what is the same everywhere: the function definitions,
black boxes, graphics, and every item no standard needs to change.

**A project lists its standards in order,** as a project setting; new projects take the list from the user's
settings or from their project template. For example:

1. `ACME` (the client's standard)
2. `NFPA`
3. `General`

**Resolving.** A placed item refers to its key, never to a file: the item number, or the name for a macro. The engine
looks the key up in the first standard, then in the next, down to General; the first standard that has it wins. So
the client's standard only has to hold what differs, NFPA supplies the rest, and General catches everything else.

- **The same for every kind that belongs to a standard:** symbols, macros, plot frames, forms, title blocks, report definitions, tables,
  schemes and property arrangements all resolve the same way. A kind can have a list of its own, for example
  the client's plot frames with IEC symbols; otherwise it uses the project's list. Parts and nine other kinds stay
  General's alone ([plan 3.6](../roadmap/plans/3-6-standards.md#which-kinds-belong-to-a-standard) gives the reasons).
- **Built (3.6):** `Project::standards` holds the list (`order`), the lists of single kinds (`kinds`), the pins
  and the items of the standards other than General; General's items are the project's own fields. A standard
  other than General (its items are the files `library/<standard>/<kind>/` of a project folder, each with a hidden ID in
  `Standards::ids`) holds plot frames, title blocks, report forms,
  report schemes (key `<report>/<name>`), report definitions, 3D macros, page templates, the plot style table, global
  replacement tables, labeling schemes, import schemes, export profiles, numbering schemes, property arrangements, check
  schemes, revision styles, the numbering schemes of the revision index, symbols and window and page macros
  (`standards::HELD`, made with `Library` and `Shelf` from the one table `held_kinds!`): every path reads them through `Project::resolve_with` and `Project::resolved_items`
  (`openecraft_model::model::standards`), the pinned standard while it is in the kind's list and has the key,
  else the first of the kind's list that has it, General last, and an edit of General's item a standard
  shadows is refused (`Project::refuse_shadowed`). Ten kinds stay General's alone for good (`standards::GENERAL_ONLY`),
  the others until each is read that way on every path; the commands refuse them. A project without a list resolves everything from General
  as before. The commands of the built-in plugin `standards` (`list_standards`, `set_standards`,
  `pin_library_item`, `copy_library_item`, `remove_library_item`, `resolve_library_item`) read and change
  them. The check `standards` lists only items the project uses (the plot frames and title blocks of its pages, the forms, schemes and definitions of its report pages and report blocks; the plot
  style table has one key and always comes from the first standard holding it) that come from further down: in the ACME-over-NFPA setup above the NFPA items nobody places, and the
  pinned ones, give no warning; 3D macros and page templates are copied where they are used and are not listed, window
  macros are, by their macro boxes.
  Property arrangements, check schemes, revision styles and the numbering schemes of the revision index are referred to by library ID: `Project::key_of_id` turns the ID of an item of any standard into its
  key, which is resolved, and `Project::id_of_key` gives a reference General's ID while General has the item, so that it
  outlives a standard taken off the list. When a command of the standards or a sync takes the item away, a reference to it
  gets the ID of the item its key is found as then (`follow` in the plugin `standards`), and a rename keeps the ID. One that no
  standard finds any more, as after a file deleted by hand, is reported by the check `standards` (`lost_choices` in `checks.rs`). The check settings are read with the scheme that applies (`Project::checks`) and
  changed through `Project::check_settings_mut`, which refuses a scheme of another standard. The texts an arrangement
  places are kept at the symbols, so the commands of the standards place them again (`props::reapply`). The merge of a branch does both, too
  (`props::settle_choices`); released pages and a merge of the files by git keep what they have, and the check
  names the arrangements that place other texts than their symbols show on pages that can change (`props::placed_otherwise`). Deleting General's item
  with its own command also takes the choice of it and its pin to General away, even when another standard has an item of
  that name; `remove_library_item` moves the choice to that item instead.
  A pin holds for every use of its key, not yet per placed object. A change of the list or a removal from a
  standard that would leave a page without the plot frame, title block, report scheme or report definition it
  uses is refused, naming the pages; the commands answer with the items that change, their pages, which of these are
  released, and their report blocks; an import of
  company forms or page templates takes everything but the items a standard shadows and names those. Renaming a
  title block or a plot frame of General follows into the standards' frames and page templates and moves a pin.
  The file format follows the content (`Project::file_format`): the project server, the requests of its client
  and the manifest of a project folder carry 9 while a standard holds items, 8 otherwise, and unknown fields and
  kinds of the standards are kept for a newer version (`extra`).
- **A master library per standard.** `Standards::masters` and `followed` hold a folder and the follow mode for each
  standard. A sync (`store::library_sync`) is of one standard: both of its sides hold the items of that standard only,
  so the list, the pins and the items of the others stay as they are, and the editor shows one dialog after the
  other. A row of a standard other than General that would change where the project finds an item it uses is left to
  the user, with the pages (`library_sync::ask_for_used`). The uses are found above the store, in
  `builtin::standards::moved`, and handed in, because the store does not know the forms and tables.
- **Macros work like symbols.** A macro belongs to a standard and is found by its name, a path such as
  `motors/direct_on_line/3_kw`. Where a standard needs a different circuit, its library has a macro of the same name;
  a macro in General is drawn with whatever symbols the project's standards give it. Built for window and page macros
  (kind `component_class`, plan 3.6 PR 9) with one lookup, `macros::find` (`crates/openecraft-design/src/macros.rs`): the
  standards of the project (another than General, or the one the macro is pinned to), then the macro library of the
  application, then the copy General keeps. The library comes before that copy because the copy follows it (plan 2.49).
  A macro is not replaced on a page when the list changes: its box is told as changed, and an update draws it anew.
- **Switching standards** is editing the list. Every placed item resolves again at once: symbols are redrawn, macros
  are replaced by the macro of the same name, plot frames and forms change. Connection points are matched by their
  designations, so wires stay connected (below); an item whose connection points differ is kept as it was and
  reported.
- **Mixing is visible.** The project check lists items that came from a standard further down the list than the
  first, other than General, so an IEC symbol in an NFPA project is never there unnoticed. Each can be accepted.
- **Pinning.** A placed object can be pinned to one standard, for example a supplier's drawing that must stay as it
  is, and then does not change when the list does.
- **Inside the project.** The project keeps a copy of every item it resolved, in the folder of its standard
  (section [Storage](storage.md#storage)), so it opens and draws without the company's libraries. Adding a standard to the list
  copies the items it is needed for.
- **Library keys.** Each key in use is a record of the kind `library_keys` (kind, key) with a hidden ID, kept in
  `data/` like other records ([storage.md](storage.md#storage)). Placed objects and page files refer to that record by
  ID, so the rule that no user-facing value is a reference still holds, and renumbering or renaming an item changes
  one line.

**Keeping connections when connection points move.** When a new symbol, a changed symbol or an edit puts a
connection point slightly off its wire:

- The engine reconnects it: it moves the wire's end and adds or moves corners so that the wire stays square and
  avoids other symbols.
- Where it cannot do so cleanly, the connection is kept as it was and listed as a warning, with the old and new
  position, so the user can review each one, accept the proposal or fix it by hand.
- A project setting chooses between reconnecting automatically and always asking.

**Copying objects between projects.** Pasting pages from one project into another gives the copies new IDs in the
target project; a mapping of old to new IDs keeps the references inside the pasted pages intact. The same happens
when two projects are merged, because both may have used client 0. Library items keep their hidden ID and key when
copied.

Because placed items refer to keys, pasted pages take on the target project's standards: a page copied from a
project on NFPA into a project on IEC is drawn with IEC's symbols, macros and plot frame at once. Items none of the
target's standards has are copied along with the page, into its standard's folder, and reported.

**Copying a whole project.** Every project has its own project ID. "Save as new project" gives the copy a new one;
a project folder copied by hand is recognised by its ID at another path, and the user is asked whether it is a new
project or the same one moved, so two projects never share an ID.

## Structure identifiers

Structure identifiers start from EPLAN's aspects and prefixes ([structure.md](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/structure.md#11-structure-identifiers-and-structure-boxes), [03-structure.md](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/03-structure.md)), but every prefix and every sub-identifier separator can be changed per
project.

**Stored as parts, not as text.** A structure identifier is stored as its aspect (by hidden ID) and its segments,
never as the written text. Prefixes and separators are only how it is written, so changing one rewrites every tag on
every page at once and breaks nothing.

**Rules for prefixes and separators.** They must keep every written tag readable in exactly one way:

| Rule | Why |
| --- | --- |
| A prefix is 1 to 4 characters; a separator is 1 or 2 | Short enough to read |
| Neither contains letters, digits or white space | Those belong to the identifiers themselves |
| Every aspect has its own prefix | Each aspect must be recognisable |
| One prefix may start another (`=` and `==`); the longest one that matches wins | EPLAN's defaults work this way ([E-03-009](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/03-structure.md)) |
| An aspect appears at most once in a tag | So a repeated prefix can only mean the next level |
| A separator may be its own aspect's prefix | `=A1=B2` is then sub-identifier `B2` of `=A1`, the way IEC 81346 writes levels, since a second `=` aspect is not allowed |
| A separator never equals the prefix of another aspect | Under `=` a `+` separator would make `=A1+B2` either a sub-identifier or a mounting location, so it is refused |
| Where a separator and another prefix start alike (`=` and `==`), the longest match wins | `=A1==B2` is then a functional assignment after `=A1`; a sub-identifier cannot start with `=` anyway |
| Several aspects may share a separator, such as `.` | The aspect it follows tells them apart |
| Characters used by prefixes and separators cannot appear inside an identifier | So `A.1` is never read as two segments by accident |

- A setting that breaks a rule is refused with the conflict and an example of a tag that would read two ways.
- **Reserved characters only where they are read.** The characters of prefixes and separators are reserved only in
  texts that are read as tags: device tags and structure identifiers. Other identifiers, such as potential names
  (`48+`, `48-`), wire numbers, terminal and connection point designations, may use them freely and are never
  flagged.
- A user-defined aspect gets its own prefix and separator under the same rules.
- Import maps EPLAN's prefixes ([E-03-009](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/03-structure.md)) and separators to the project's; export writes them in the target's form.
- **Downstream systems.** PLC programs, labelling printers and ERP systems accept fewer characters than tags may
  hold. Each exporter declares what its target accepts and maps the rest, for example a space to `_`, and lists every
  tag it had to change, so nothing is changed silently.

**White space in identifiers.** Spaces are allowed inside every identifier (`-K1 A`), but not at the start or end, and
never two in a row; the editor refuses such a value and says why. Other white space, such as a line break or a tab,
is allowed where a multi-line value makes sense and is shown with a visible mark (`¶` for a line break, `→` for a
tab), so it can never be mistaken for a space.

## Standards OpenECraft follows

The list above is the mechanism; this section says which published standards the content of the libraries and the
settings follow. **Clean room:** the standards are paid documents and the project holds no copy of any of them. Each
entry below uses only what is publicly known about what the standard covers. No text, table or drawing of a standard
is reproduced, and anything that cannot be confirmed without the document is marked **not confirmed**; whoever holds a
copy checks it before a library, check or label format is said to follow the standard. OpenECraft claims no
certification against any of them.

**Defaults.** A new project has an empty list, which resolves the shipped symbols as `IEC` then `General` does. IEC is the default for symbols, device
letters, structure identifiers, conductor colours and rules. NFPA, GB, GOST and JIS are selectable alternatives: a
project picks them by editing its ordered list, and a client's standard goes in front. Which of them ship with the
first release is [open question 3](open-questions.md). EPLAN's own scope is
[E-03-002](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/03-structure.md) (IEC 81346, EN 61355-1, ISO 1219-2, NFPA; NEC and GOST not in every
detail), its shipped sample basic projects [E-01-072](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/01-project.md) (IEC, sequential numbering,
GOST variant), its libraries [E-05-004](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/05-symbols.md) and its change of standard
[E-05-070](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/05-symbols.md).

### The standards

| Standard | Governs (public description) | Architecture support | Reference areas | Default configuration |
| --- | --- | --- | --- | --- |
| IEC 81346 | Structuring principles and reference designations: aspects of an object (function, product, location) and their prefixes | [Structure identifiers](#structure-identifiers) above (aspect and segments, prefixes and separators per project); tags in [ids-and-names.md](ids-and-names.md) | [03-structure.md](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/03-structure.md) (E-03-007, E-03-009, E-03-015), [04-devices.md](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/04-devices.md) (E-04-020) | Aspects `=` function, `+` location, `-` product; letter codes of the product aspect: not confirmed |
| IEC 61355 | Classification and codes of document kinds | Page kinds in [domain-model.md](domain-model.md#page-kinds); page aspects and page tree of the project (code below) | [03-structure.md](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/03-structure.md) (E-03-017), [02-pages.md](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/02-pages.md) | Classification named `IEC 61355-1 (DCC)`, kind written after `&` in the page name; which codes ship: not confirmed |
| IEC 60617 | Graphical symbols for diagrams | A symbol library of the `IEC` standard, resolved by key ([Resolving](#standards)) | [05-symbols.md](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/05-symbols.md) (E-05-004, E-05-017) | The IEC library first, then General; graphics drawn by OpenECraft, not copied from the standard |
| IEC 61082 | Preparation of documents used in electrotechnology | Page kinds, plot frames, forms and title blocks of the standard; output in [drawing-output.md](drawing-output.md) | [02-pages.md](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/02-pages.md) (E-02-019, E-02-147), [14-reports-forms.md](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/14-reports-forms.md) | IEC plot frame and form in the `IEC` standard; the detailed rules: not confirmed |
| IEC 60204-1 | Electrical equipment of machines: protective conductors, conductor sizing, marking | Checks ([queries.md](queries.md#checks)) and rule sets; conductor attributes in [properties.md](properties.md) | [06-connections.md](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/06-connections.md) (E-06-031, E-06-032), [15-checks.md](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/15-checks.md) | Rule set `iec60204-1` (`rules.rs`), on for projects from the IEC template; clause numbers it quotes: not confirmed |
| IEC 60445 / 60446 | Identification of conductors, terminals and equipment; colours and alphanumerics for conductors | Conductor colour and number as connection properties ([properties.md](properties.md)); colour table per project | [06-connections.md](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/06-connections.md) (E-06-035, E-06-031), [25-numbering.md](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/25-numbering.md) | Colour codes of IEC 60757 as the project table (E-06-035); role of each colour and which edition applies: not confirmed |
| IEC 62491 | Labelling of cables and cores | Cable and core labels as properties with display formats ([properties.md](properties.md#block-properties-and-formats)); labelling output as a report ([queries.md](queries.md#reports)) | [09-cables.md](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/09-cables.md) (E-09-010), [14-reports-forms.md](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/14-reports-forms.md) (E-14-066, E-14-067) | Label formats are project formats; whether the default matches 62491: not confirmed |
| ISO 1219 | Graphical symbols (part 1) and circuit diagrams and device tags (part 2) of fluid power | A `fluid` symbol set per standard; fluid tag syntax and trades in [domain-model.md](domain-model.md) | [17-fluid-process.md](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/17-fluid-process.md) (E-17-006, E-17-007, E-17-010) | ISO 1219 set and tag check on in fluid projects only |
| ISO 10628, ISA 5.1, IEC 62424 | Process diagrams and symbols (ISO 10628), instrument identification (ISA 5.1), exchange of P&ID data (IEC 62424) | A `P&ID` symbol set and process connections; exchange in [storage.md](storage.md#interchange) | [17-fluid-process.md](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/17-fluid-process.md) (E-17-032; process connections only partly described), [21-import-export.md](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/21-import-export.md) | Which of the three the default set follows, and whether 62424 exchange is built: not confirmed |

### Alternatives

Public descriptions only; the exact content of each is **not confirmed**.

| Standard | Region and scope | What differs from the default | Reference rows |
| --- | --- | --- | --- |
| NFPA 79 | Electrical standard for industrial machinery, North America | Symbol set (NFPA / JIC), device letters, line-number based tags and numbers, search direction of the plot frame | [E-25-038, E-25-039](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/25-numbering.md), [E-04-025](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/04-devices.md) |
| ANSI/IEEE 315 | Graphic symbols and reference designations, North America | Symbols and device letters used with NFPA | [E-05-004](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/05-symbols.md) |
| GB (China) | National standards that adopt the IEC graphics, with letter codes of their own | National device letters; drawing frame | [E-05-110](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/05-symbols.md), [E-01-072](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/01-project.md) |
| GOST / ESKD (Russia, CIS) | National standards and the unified system of design documentation | Device letters, drawing frames and proportions (ESKD proportions are not drawn) | [E-01-072](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/01-project.md) (GOST sample project) |
| JIS (Japan) | Japanese industrial standards that adopt the IEC graphics; older symbols remain in use | Device letters; older symbols | [E-05-004](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/05-symbols.md) |
| CH (Switzerland) | Low-voltage installations (SN 411000) and the Swiss plug and socket system (SN 441011) | Terminals drawn with a square outline (symbol set `ch`), which item of a standard defines it: not confirmed; socket outlets of types 13, 23, 15 and 25 as generic parts with the ratings of the public ESTI information sheet on SN 441011; no meter cabinets of Swiss rules | – |

### What exists in the code on this branch

- **Page document kind (IEC 61355).** `PageAspect` in `crates/openecraft-model/src/model/structure.rs` is a page aspect
  (`document`, written after `&`) with the name of its classification (for example `IEC 61355-1 (DCC)`) and its codes;
  the order of the codes is the order of the pages. Forms and cross references name the kind.
- **Configurable page tree.** `Structures::page_tree` (same file) is the project's ordered list of levels (for
  example `=`, `location`, `document`); `crates/openecraft-core/src/page_tree.rs` builds the tree and sorts pages from
  it, the command `set_page_tree` in `crates/openecraft-api/src/builtin/structure.rs` sets it, and PDF bookmarks follow
  it (`pdf.rs`).
- **Notation of structure identifiers.** `Structures::notation` (`crates/openecraft-model/src/structure/notation.rs`)
  holds the prefixes and level separators that differ from EPLAN's defaults, and `notation::check` refuses one that
  breaks the rules above; the commands `structure_notation` and `set_structure_notation` read and set it. Tags stay
  stored in the default notation: `Notation::show` writes them in the project's notation where pages draw them (tag
  lines, the tag fields of symbols, cross references, cable labels, installation plans, panel layouts, so SVG, PDF
  and DXF too), in the navigator and in the properties, whose device field reads a typed tag back with
  `Notation::read`. The characters of the notation are reserved where an identifier or a tag is typed
  (`check_identifier_in`, `ops::check_tag_in`) and listed by the check `structure` where stored ones hold them.
  Commands, reports and files keep the default notation.
- **Symbol sets.** The shipped symbols are library files of their standards in `crates/openecraft-model/library/`
  (roadmap 3.32): `iec` (IEC 60617, single-line included), `nfpa` (the NFPA drawings, 19 of them under the key of
  their IEC twin with the same connection points), `ch` (the square terminals under the IEC keys `term`, `term_pe`,
  `term_n`, `term_4`) and `general` (black boxes, fluid power, P&ID). The ordered list of standards and its resolving,
  described above, is built for plot frames, 3D macros, page templates and the plot style table
  (`crates/openecraft-model/src/model/standards.rs`) and for symbols: a placed key resolves through the project's
  list for symbols, the pinned standard first, and without a drawing in the list as without a list (`iec`, `nfpa`,
  `ch`, `general`), so a list of `nfpa` alone still finds every IEC symbol and the check `standards` names it. A
  project's standard holds symbols of its own under `user:` keys or in place of shipped ones, and is asked before the
  shipped standard of its name (`SymbolStandards::own_standard`); their definitions are kept with the list until it
  or a symbol changes. One with other connection points than the symbol it replaces, or the same ones in another order
  (a placed symbol keeps its designations by their order), is refused
  (`symlib::refuse_other_points`). Only the drawing and what the nets read of it (points, function, bridges) are the
  company's: what the symbol is in calculations and the simulation, its function kind and whether it latches, stays that
  of the shipped key (`parts::kind_of_symbol`). What differs beside the drawing is named by the commands
  (`symbol_differences`) and the check `standards` (`symlib::other_than_shipped`), so also after a comparison, a merge
  or a file changed by hand. GB, GOST and JIS draw like IEC; their device letters are the letter-code schemes
  `gb_7159`, `gost_2_710` and `jis_c_0401`. The old keys (`gb_coil_km`, `ch_term`, `nfpa_no`) stay readable as
  aliases that draw as if pinned to their standard; the command `adopt_standard_keys` rewrites them for a project of
  one set.
- **Rules.** `crates/openecraft-design/src/rules.rs` has the rule set `iec60204-1`; the user documentation also names
  IEC 61439-1, NFPA 79 (`nfpa79`), UL 508A (`ul508a`, which brings `nfpa79`) and NFPA 70 (`nfpa70`). The tables the
  conductors are sized with are data files (`crates/openecraft-design/src/conductors.rs`).

### Open points

- Which standards, and which parts of each, ship with the first release: [open question 3](open-questions.md).
- A holder of the standards confirms every cell marked **not confirmed** before a library, check or default label
  format is described as following the standard.
