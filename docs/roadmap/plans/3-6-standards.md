# Plan 3.6: Standards for the other library kinds

Roadmap item [3.6](../phase-3-project-file.md#3-6) (an ordered list of standards per project, first match wins down to
General, for every kind that belongs to a standard; macros found by name; pinning; a check that lists items from a standard further down the
list). Issue [#1679](https://github.com/nilres/OpenECraft/issues/1679). Decided in
[ADR 0006](../../adr/0006-standards-as-library-items.md); design in
[standards.md](../../architecture/standards.md#standards) and [storage.md](../../architecture/storage.md#storage).
Needs 3.4 (merged). Beside [3.5](3-5-library-watcher.md), [3.7](3-7-item-numbers.md), [3.8](3-8-master-data-sync.md)
and [3.32](3-32-symbol-sets-as-files.md). Cited code is `master` at `8f94aca5c`.

State: the mechanism, four kinds and the shipped symbols are merged; PR 1 (title blocks, the one table of kinds),
PR 2 (report forms, schemes and definitions), PR 3 (items of standards as files with IDs, folder layout 29), PR 4 (a master library per standard), PR 5 (the pane
*Standards*), PR 6 (kinds chosen by name), PR 7 (kinds chosen by ID), PR 8 (a company's own symbols) and PR 9 (window
and page macros by name) are built, so every pull request below is.

## Done-when

1. The lookup of every kind that belongs to a standard (table below) follows the ordered list.
2. A pinned item stays with its standard when the list changes.
3. The check `standards` lists the items a project uses from a standard further down the list, for each of these kinds
   whose use can be read from the project.
4. A project saved before opens with the same pages, reports and check messages.

## What exists today

### The mechanism

All of it is in `crates/openecraft-model/src/model/standards.rs`.

- **The data.** `Project::standards` (`Standards`) has the list (`order`), lists of single kinds (`kinds`), pins by
  kind and key (`pins`), the items of the standards other than General (`libraries`) and what 3.5 and 3.8 added
  (`masters`, `followed`, `revision_pins`). General's items are the project's own fields.
- **The kinds.** `KINDS` names 27. `HELD` has four: `plot_frame`, `macro`, `page_template`, `plot_style_table`.
  `SHIPPED` has one: `symbol`. `Library` and `Shelf` have a typed field for each held kind; any other kind in a
  standard is kept in `Library::extra` and not read.
- **One item.** `Project::resolve_with(kind, key, pick)`: the pinned standard if it is in the list and has the key,
  else the first of `Standards::list(kind)` that has it. General is always last. `general_only` is the fast path when
  no standard holds the kind. `resolve` gives the standard and whether it is pinned.
- **Lists.** `resolved_items` gives General's items in their order, each replaced by the one that wins its key, then
  the keys only other standards have.
- **Edits.** `refuse_shadowed` refuses an edit of General's item that a standard shadows.
- **The check.** `lower_standard_items`, called by `check_standards` (`crates/openecraft-analysis/src/checks.rs`) with
  the keys of `used_library_keys` there: plot frames of pages and shipped symbols only. Its message for every kind but
  symbols says "Plot frame".

### How the held kinds are read

| Kind | Lookup |
| --- | --- |
| `plot_frame` | `frame::find` and `frame::names` (`openecraft-model/src/frame.rs`), through `library_plot_frame`; then the built-in frames |
| `macro` (3D) | `panel::macros::all_macros` (`openecraft-design/src/panel/macros.rs`); then the built-in ones |
| `page_template` | `page_templates::all` and `find` (`openecraft-core/src/page_templates.rs`); then the built-in ones |
| `plot_style_table` | `library_plot_table`, read by `openecraft-core/src/plotstyle.rs` |
| `symbol` | `symlib::resolve` over `SymbolStandards` (`openecraft-model/src/symlib.rs`). A standard draws with the symbols the project holds for it (`SymbolStandards::own_standard`), then with the files shipped with the program. General's own have keys that start with `user:` (`Symbols::get`) |

### How the other kinds are found

None of them asks the list. "First" says who wins when a built-in item has the same key.

| Kind | Lookup today | First |
| --- | --- | --- |
| `title_block` | `forms::find` and `names` (`openecraft-core/src/forms.rs`); the name comes from the page, its page type, its frame or the project default (`title_block_name`) | Project |
| `report_scheme`, `report_form` | `forms::report_form`: the scheme of that report and name, else the form of the report | No built-in ones |
| `report_definition` | `report_def::reports` (`openecraft-analysis/src/report_def.rs`), by name | Names of built-in reports are refused (`check_item`, `openecraft-api/src/builtin/reports.rs`) |
| `view_definition` | `Plugins::views_of` and `view_of` (`openecraft-api/src/host.rs`) | Built-in |
| `table` | `block_format::tables::lookup`: the project level, then the global level, which is this kind | No built-in ones |
| `labeling_scheme` | `marking::schemes` and `scheme` (`openecraft-core/src/marking.rs`) | Project |
| `import_scheme`, `export_profile` | `interchange::scheme` and `profile`; `import_into` and `export` then ask General's master library (`builtin::integration::import_scheme`, `export_profile`) | No built-in ones |
| `property_scheme` | `props::scheme` (`openecraft-model/src/props.rs`), by library ID, then by name | Built-in |
| `check_scheme` | `Project::checks` and `find_check_scheme` (`openecraft-model/src/model/checks.rs`), by the ID the scheme holds | No built-in ones |
| `revision_style`, `revision_index_scheme` | `revision_style_by_id` and `revision_index_scheme_by_id`, by library ID; else the built-in one | Chosen one |
| `function_definition` | `functions::get` (`openecraft-model/src/functions.rs`), by key | Project |
| `property` | `properties::def` through `schema::Schema`; values refer to it by `PropId` | Built-in |
| `layer` | `graphics::layer`, by name | No built-in ones |
| `rule_set` | `rules::active` (`openecraft-design/src/rules.rs`): the built-in ones the project chose and every own one marked active | All apply |
| `page_type` | `Project::page_types_for` and direct reads, by key | Project |
| `dictionary` | `Languages::lookup`, entry by entry; the system dictionary is a level of its own (`translation::with_system`) | Project |
| `segment_definition` | `preplanning::definition` (`openecraft-core/src/preplanning.rs`), by key | Project |
| `script` | `Plugins::script_commands` (`openecraft-api/src/host.rs`); names of commands win | Built-in |
| `part` | `parts::find_part` (`openecraft-model/src/parts.rs`): project, parts database, built-in catalog | Project |

### What the audit did not say

- **Items of other standards are no files.** `storage::library::is_file` accepts `library/general/` only. The items of
  the other standards are in `project.json`, written whole on every save, and two branches that change them conflict.
- **They have no IDs.** `Project::library_ids` and `library_keys` (`openecraft-model/src/identity.rs`) cover General
  only. The kinds referred to by ID cannot be resolved through a list before that changes.
- **A company can only fill a standard item by item**, with `copy_library_item`. Master libraries work for General
  only (`set_library_master`, `library_sync::company_items`).
- **A report scheme is no unique name.** It is found by report and name, but `library_keys` names it by its name
  alone. Two reports may each have a scheme `Compact`.
- **The editor has no pane for the list.** It shows the source of plot frames and page templates
  (`openecraft/src/app/pages_ui.rs`) and offers no *Delete* for a 3D macro a standard shadows. The list is set by
  commands.
- **Window and page macros are no library kind of the project.** They are in a file of the application
  ([plan 2.49](2-49-macro-classes.md)). `macro` is the 3D macro, which is found by name already.

## Which kinds belong to a standard

The test: a standard is a library of items "drawn or written one way" (ADR 0006). A kind belongs to it when

- the same key may rightly look or be written differently for another client, and
- one item replaces another whole, so that "first match wins" has a meaning, and
- replacing it does not change what the plant is: its parts, connections and data.

| Kind | Belongs | Why |
| --- | --- | --- |
| `plot_frame`, `macro`, `page_template`, `plot_style_table` | Yes, built | |
| `symbol` | Yes, built | Shipped ones, and the company's own with PR 8 |
| `component_class` | Yes, built with PR 9 | Window and page macros: another client wants another circuit under the same name |
| `title_block` | Yes | The first thing a client prescribes. A frame of a standard already names one, but it is found only in General |
| `report_form`, `report_scheme`, `report_definition` | Yes | Columns, layout and content of the client's lists; named by ADR 0006 |
| `table` | Yes | Texts a client writes differently (colour codes, names of functions). The project's own level still comes first |
| `labeling_scheme` | Yes | Columns of the marking files, a rule of the workshop or client |
| `import_scheme`, `export_profile` | Yes | The columns a client's system expects. They already fall back to the company library, in two places only |
| `numbering_scheme` | Yes, built with 3.7 | A company numbers its own symbols its own way. Without one the shipped scheme applies |
| `comparison_scheme` | Yes, built with 2.25 | What a client compares when a project comes back. Without one the shipped scheme applies |
| `member_numbering` | Yes, built with F08.13 | How a client wants terminals and pins numbered. A numbering takes the rule of the scheme it is started with |
| `designation_scheme` | Yes, built with F25.3 | How a client wants wires numbered and devices tagged. The project numbers by a copy of the scheme it takes |
| `parts_import_scheme` | Yes, built with F13.14 | How a client wants the parts of a catalog numbered, grouped and filled in. Without one a catalog is read as before |
| `property_scheme` | Yes | Where texts stand at a symbol: goes with the symbols of the standard; named by ADR 0006 |
| `check_scheme` | Yes | What a client wants checked. `CheckScheme::origin` was made to name a standard |
| `revision_style`, `revision_index_scheme` | Yes | How changes are marked and revisions counted |
| `part` | No | A part number names a product. If it gave other data for another client, the bill of materials, the sizing and the layout would change with a list meant for drawings. Parts have an order of their own (project, database, catalog) and a server. ADR 0006 named parts and is amended (decision 1 [below](#decided)) |
| `function_definition` | No | Logic, not drawing: "the same for every standard and live in the General standard" ([ids-and-names.md](../../architecture/ids-and-names.md)) |
| `property` | No | Values hang on its ID. A second definition of a key could change type or unit under stored values |
| `rule_set` | No | All active rule sets apply together, so the first match has no meaning. A stricter set hidden behind another would be a safety risk |
| `dictionary` | No | One item with all words. The first match would hide every other word. Levels by entry exist (3.11) |
| `page_type` | No | Its flags say whether a page is analysed and connected. A change of the list could empty the netlist |
| `layer` | No | The item holds visible, locked and print, which are the state of this project |
| `view_definition` | No | How a person looks at the project, not how it is issued. [#1634](https://github.com/nilres/OpenECraft/pull/1634) also stores working sections as views, which are project data |
| `segment_definition` | No | The kinds of planning objects of this plant; placed objects refer to their key |
| `script` | No | It runs commands, some after every change. Code must not change because a list did |

That makes 17 kinds of 27: five built, twelve to add. The ten others stay General's alone. A company still shares them
through General's master library, which reads every kind (`library_sync::plan`). `list_standards` and the refusal of
`kind_of` say so with a reason instead of "not yet".

## Decisions

### Lookup

1. **One table of the kinds.** `HELD` grows; `Library` and `Shelf` get a typed field per kind. The matches over kinds
   (`Shelf::keys`, `has`, `holds`, `Library::absorb`, `builtin::standards::item_json` and `put`) become one table, so
   that a kind is added in one place. A test walks `HELD` through all of them.
2. **The existing functions change inside.** `forms::find`, `marking::scheme` and the others keep their callers and
   call `resolve_with` or `resolved_items`. A direct read of a field such as `prj.forms.title_blocks` stays only where
   General's item is edited. A conventions test lists the files allowed to do that.
3. **Built-in items keep their place.** Where the project's item wins over the built-in one today, a standard's item
   wins too. So a title block named `Standard` in a standard (`set_title_block` refuses that name, an import can bring
   it) replaces the built-in one on every page that chose none. Report definitions and arrangements with built-in
   names stay refused, in a standard too.
4. **Fallbacks come after the list.** A report without a scheme takes `report_form` of the first standard that has it.
   A scheme that names no standard's item falls back to the form, as today.
5. **A name inside an item is looked up by the project's list,** not by the standard of the item. A frame of `acme`
   that names the title block `Client` gets the first `Client` of the list. This is the rule of ADR 0006 and what
   frames do today.
6. **The key of a report scheme** in standards, pins and commands is `<report>/<name>`. General's files keep their key,
   the name: where two reports use one name, General keeps the list in `data/forms.json` as today. The files of the
   other standards (PR 3) have no such record behind them, so they take the full key.
7. **Kinds referred to by ID** (PR 7): the reference is turned into the key of the item that has the ID, in General or
   in any standard; then the key is resolved. So the reference stays as it is, and a change of the list changes the
   item.
8. **Window macros** join as the kind `component_class`, by name, since [plan 2.49](2-49-macro-classes.md) PR 2 keeps
   those with parameters in the project. Built with PR 9 (`macros::find`):
   - The order is the standards in front of General (or the one the macro is pinned to), then the macro library of the
     application, then General's copy. The table below first had General before the library. But General's copy is only
     kept for a computer without the library, and plan 2.49 lets a newer macro of the library replace it: with General
     first, a macro changed in the library would never reach a project that uses it. Who wants General's copy pins it.
   - A change of the list replaces nothing on the pages. The macro boxes are told as changed, and the update of the
     boxes draws the macro of the standard. A box whose macro no standard has any more keeps its items, so taking a
     standard off the list is not refused for it.
   - An insertion or an update of a standard's macro leaves General's copy alone, and saving such a box back into the
     library is refused: the library would not reach the project.
   - General keeps macros with parameters only. One without gets into a standard as a file, in its folder or in that of
     its master library, not by `copy_library_item`.

### Pins

9. **Two pins, as today.** `pins` keeps a key with a standard. `revision_pins` (3.8) keeps an item at its revision in
   a sync. Both can hold for one item. The commands and the editor name them differently: "Keep with standard" and
   "Keep this revision".
10. **A pin counts for a key, not for one placed object.** [standards.md](../../architecture/standards.md#standards)
    also wants the latter. It is left out here ([decided](#decided), 5).

### The check

11. **Used items only.** `used_library_keys` grows with each kind:

    | Kind | Used when |
    | --- | --- |
    | `title_block` | A page is drawn with it (`title_block_name`) |
    | `report_form`, `report_scheme`, `report_definition` | A report page or report block takes it |
    | `labeling_scheme` | It is the chosen one |
    | `property_scheme` | A symbol refers to it (`Project::scheme_usage`) |
    | `check_scheme`, `revision_style`, `revision_index_scheme` | It is the chosen one |
    | `symbol` | A page places it, own symbols of standards included |
    | `table` | A stored format names it with a text literal (`format_lang::replacement_tables`). `tables::used` reads the formats of the properties only; the other stored formats are added. A name a format computes is not found, so such a table is not listed |
    | `import_scheme`, `export_profile` | Never listed: they are chosen when a command runs |

12. **What it lists does not change:** an item from a lower standard than the first that has the kind; not General's,
    not pinned ones. Each kind gets a whole sentence of its own, since texts are never built from fragments.
13. **A lost item is refused.** `keep_frames` refuses today a change that leaves a page without its frame. The same
    holds for title blocks, report schemes and report definitions: without it a page would silently fall back to
    another form.

### Showing the source

| Where | What |
| --- | --- |
| Command line and MCP | One implementation, the plugin `standards`: `list_standards`, `resolve_library_item` and `copy_library_item` take the new kinds. Every list command of a kind (`list_title_blocks`, `list_report_schemes`, `list_import_schemes`, …) gives `standard`, as `list_page_templates` does. General's items give `general` |
| Editor, where an item is chosen | The name with its standard, as plot frames have it: "Client A3 (standard acme)". An item from a standard is shown read only, with "copy it to change it" |
| Editor, new pane *Standards* (PR 5) | The list with drag to reorder, lists of single kinds, pins, master folder of each standard, and the items with their source. The title bar shows the list (E-04-016, which the roadmap gives to 3.6) |
| Refused edits | `refuse_shadowed` names the kind, the key and the standard, one sentence per kind |

### Files

14. **PR 1 and PR 2 store new items where frames are stored today,** in `standards.libraries` of `project.json`.
15. **PR 3 moves the items of all standards into `library/<standard>/<kind>/`** with the envelope of
    `storage::library` and IDs of their own: a UUIDv7 for a new item, `Project::derived_standard_library_id` for one
    that had none. It comes before the kinds that need IDs and before symbols, which are many. The manifest's
    `standards` then names the list, as storage.md describes it.

## Existing projects

Nothing is moved, copied or renamed on opening.

| The project has | After the update |
| --- | --- |
| No list of standards | Everything comes from General, as today (`general_only`) |
| A list, and own title blocks, forms or schemes in General | The same: no standard holds an item of these kinds, so General answers |
| A copy of a company form in General, and later the same key in `acme` | The one in `acme` wins from the moment somebody puts it there. That is an edit with undo. The answer names the pages that change |
| A new kind in `libraries`, written by hand or by a newer build | Kept in `Library::extra` today and not read. It would start to count. It is allowed, but told once at opening, naming the items |
| A list or a pin for a new kind in `kinds` or `pins`, written by hand | The same; the commands refuse them today |
| Folders `library/acme/…` placed by hand | Kept and not read today. PR 3 must not start to read them on opening: in a folder of an older layout they are ignored and reported. `apply_library_files` takes them on request |

Each PR has a test that opens the demo, the example projects and a project with a list and General items of the new
kinds, and compares pages, reports and check messages with those before.

**Turning General's copies into a standard** is a choice of the user. `copy_library_item` puts the item into the
standard; General's copy stays behind it and is found again when the standard leaves the list.

**File format.**

- 0.1.7 reads formats up to 2026.12.20 and folder layout 19. `master` writes every project in 2026.12.22, layout 27.
  Neither is released, so 0.1.7 already refuses these projects.
- A build that knows the format but not the kind keeps the item in `extra` and draws General's instead, without a
  word. So: a PR merged before the next release needs no new format. A PR merged after it raises `NEWEST_FORMAT`, once
  for all kinds of that release. Since every project is written in the newest format, the older release then refuses
  every project of the new one. This is the rule of every format change today, and a reason to merge PR 1 and PR 2
  before the release.
- PR 3 raises the folder layout to the next free number. Older builds refuse the folder. The first save writes the
  files. Whether the archive version must rise too is decided there; layouts 26 and 27 did not raise it.
- The merge driver raises the format when a standard holds items (`holds_standards`,
  `openecraft-core/src/storage/merge.rs`). PR 3 moves the items out of the index, so this rule must look at the files
  too.

## Interplay

**With 3.8 (pins and updates).**

- `Standards::masters` and `followed` are keyed by standard already, but only General's are read. PR 4 reads all of
  them: one plan per standard, each against its own master, with the same cases and the same dialog.
- The standard of a row becomes part of its name when it is not General: `acme:title_block:Client`. Names of General's
  rows stay, so scripts keep working.
- A sync never changes the list, a pin or General's items when it runs for another standard.
- The follow mode `apply` takes newer items only, never new ones, as today. `sync_library` and the dialog take new items
  by default. For a standard other than General, a new item that would win a key the project uses is taken only when it
  is named or ticked, and the row names the pages.
- `import_scheme` and `export_profile` (the functions) ask the list first, then the master library of General as
  today.

**With 3.5 (watcher).**

- `library_watch` asks `library::is_file`. PR 3 lets it accept the standards the manifest names. A file changed below
  `library/acme/` is then one undo step `library_files`, like one of General.
- A file of a folder the manifest does not name is not applied. The editor tells it once.
- The watcher may add a file that shadows a used item. The message names the item and its standard.

**With 3.7.** The key stays today's name or string key. A symbol of a standard is also found by its item number
([3.7](3-7-item-numbers.md#the-number-as-key)).

**With F05.8** (change of standard as one command). It builds on this plan. Mapping, rotation and a target copy stay
there.

**Open pull requests** (24 December 2026):

| Pull request | Meets | What to do |
| --- | --- | --- |
| [#1577](https://github.com/nilres/OpenECraft/pull/1577) frozen and out-of-date report blocks | `report_blocks.rs`, `transfer.rs`, `builtin/reports.rs` | Merge it before PR 2. A form that changes through the list should make a block out of date, not change a frozen one |
| [#1634](https://github.com/nilres/OpenECraft/pull/1634), [#1671](https://github.com/nilres/OpenECraft/pull/1671), [#1672](https://github.com/nilres/OpenECraft/pull/1672) working sections | `ViewDef`, commands and ribbon | No conflict in content, since views stay General's. PR 5 adds a pane beside theirs |
| [#1576](https://github.com/nilres/OpenECraft/pull/1576), [#1578](https://github.com/nilres/OpenECraft/pull/1578), [#1579](https://github.com/nilres/OpenECraft/pull/1579), [#1631](https://github.com/nilres/OpenECraft/pull/1631), [#1632](https://github.com/nilres/OpenECraft/pull/1632), [#1633](https://github.com/nilres/OpenECraft/pull/1633), [#1670](https://github.com/nilres/OpenECraft/pull/1670) git merge and git pane | `storage/merge.rs`, `store/layout.rs`, `identity.rs` | PR 3 changes the same files; do it after them |
| [#1669](https://github.com/nilres/OpenECraft/pull/1669) folds beside the window | Both `library_sync_ui.rs` | PR 4 after it |
| [#1574](https://github.com/nilres/OpenECraft/pull/1574) results cache, [#1575](https://github.com/nilres/OpenECraft/pull/1575) repair | `store/layout.rs` | The cache key must contain the standards. Check in PR 3 |
| [#1558](https://github.com/nilres/OpenECraft/pull/1558) macros with parameters | Plan 2.49 PR 1 | PR 9 waits for PR 2 of that plan. GitHub listed no files for it, so its code was not read |

## Pull requests

The most useful group first. Each brings its texts in the four languages, `docs/plugins.md`, `docs/command-line.md`,
the feature pages with their translations, `standards.md`, `storage.md` and a changelog fragment.

| PR | Content | Size | Needs | Done when |
| --- | --- | --- | --- | --- |
| 1 | **Title blocks**, and the one table of kinds (decision 1). Reads: `forms::find`, `names`, `transfer`, `forms::merge`, `text_sizes`. Edits refused when shadowed. Check and `keep_frames` for title blocks | M | – | With `acme` in front, a page that names `Client` is drawn with `acme`'s block, also in PDF. Taking `acme` off the list brings General's back. A pin to General keeps it. A block used from the second standard is listed. Removing a used block is refused, naming the pages. Old projects draw the same |
| 2 | **Report forms, report schemes, report definitions**. Key `<report>/<name>` | M | 1, #1577 | A parts list takes `acme`'s columns without a change of the page. Two reports with a scheme `Compact` resolve apart. A definition only `acme` has is a report in the editor, the command line and MCP. Renaming a property changes the formats in a standard too |
| 3 | **Items of standards as files with IDs**: `library/<standard>/<kind>/`, orders, manifest, history, watcher, merge driver | M | 1 | A folder with items in two standards saves, opens and saves to the same bytes. Two branches that change different items of `acme` merge without a conflict. A file edited in `library/acme/` is one undo step. A folder of layout 27 with a foreign `library/acme/` opens unchanged and reports it |
| 4 | **A master library per standard**: `set_library_master` and `set_library_follow` take `standard`; one sync plan per standard | M | 3, #1669 | A newer title block in the master of `acme` is offered and taken as one step. A newer project copy stays. An item with a revision pin stays. General's sync answers as before |
| 5 | **The pane *Standards*** and the list in the title bar; the source shown wherever an item of these kinds is chosen | M | 1; better after 4 | The list is reordered in the pane as one undo step. Every item shows its standard. A pin is set and taken back there. A test compares the pane with `list_standards` |
| 6 | **Kinds chosen by name**: `table`, `labeling_scheme`, `import_scheme`, `export_profile` | M | 1 | `export` finds a profile only `acme` has, without a master library. A format reads `acme`'s table, and the project's own level still wins. Marking files take `acme`'s columns |
| 7 | **Kinds chosen by ID**: `property_scheme`, `check_scheme`, `revision_style`, `revision_index_scheme` | M | 3 | A symbol that refers to an arrangement is placed as `acme` has it, and back, without a change of the symbol. The chosen check scheme follows the list. An edit of a shadowed scheme is refused, also by the actions that change the active scheme (`active_mut`) |
| 8 | **A company's own symbols in a standard**: `Library` holds `UserSymbol` items, under `user:` keys or keys of shipped symbols | L | 3 | `coil` from `acme` is drawn on every page that places `coil`, wires stay connected, exports are the same as the screen. A symbol with other connection points than the one it replaces is refused, naming them. The frame benchmark stays within its limit |
| 9 | **Window and page macros by name** (`component_class`) | S | 3, plan 2.49 PR 2 | Inserting `motors/direct_on_line/3_kw` takes `acme`'s macro when `acme` is first, else the application's library's, else General's copy (decision 8) |

PR 6 needs only PR 1 and can run beside 3 to 5. Item 3.6 is done after PR 8, and after PR 9 for window macros.

### Notes on the harder parts

- **PR 1 and PR 2, incremental reads.** Reports and checks read declared areas
  (`openecraft-core/src/report_queries.rs`). `Area::Forms` already carries the standards. `Area::Printing`, which has
  the revision marking, does not; PR 7 adds them there. Without it a report keeps its old result after a change of the
  list. The other way round, `Area::Rest` leaves out General's title blocks and report forms but keeps the standards
  whole: `rest` has to leave out the same kinds there, else an edit of a title block of `acme` computes every report
  that reads `Area::Rest` again.
- **PR 1 and PR 2, pages copied into another project.** `copy_page_forms` (`openecraft-core/src/transfer.rs`) takes title
  blocks, report definitions and schemes from General of the source and looks for them in General of the target. Both
  sides must go through the list, as plot frames do: else a page that uses `acme`'s form arrives without it, or the
  target gets a copy in General that its own standard shadows.
- **PR 2, code that visits every item.** `schema::report_formats` rewrites formats after a rename of a property, for
  General's definitions only. It must visit all shelves. `Project::shelves` exists for that; `text_sizes` shows the
  same case for frames.
- **PR 8, types.** `symlib::resolve` returns `&'static SymbolDef`, since the drawings are shipped. Items of a project
  need a shared `Arc`, as `SymbolRef::User` has. A project's library called `nfpa` is asked before the shipped `nfpa`.
- **PR 8, connection points.** They must have the same designation and position as those replaced. Moving wires to
  shifted points is described in standards.md; I found no code for it and it is not planned here.

## Risks

- **A change of the list changes many pages at once.** That is its purpose. `set_standards`, `copy_library_item` and a
  take of a sync answer with the used items that change and their pages, and all are one undo step.
- **Released pages change as well.** `set_standards` does not look at them, so frames do so today. Whether that is
  right for title blocks as well is [decided](#decided) (4): yes, and the answer names the released pages.
- **Size of `project.json`.** Title blocks can hold pictures. Until PR 3 they are in the index and are written on
  every save. PR 3 should follow soon.
- **Another person's standard can lack an item.** The project keeps the items it has, so it opens without the
  company's folders.
- **Report pages.** Whether every generated page is made again after a change of the list, or only on request, was not
  verified. PR 2 tests it for blocks and for single report pages.

## Decided

By the maintainer on 2026-12-24; every recommendation was taken.

1. **Parts do not belong to a standard.** A part number is one product, and its data must not depend on a drawing
   standard. [ADR 0006](../../adr/0006-standards-as-library-items.md) has a note. If a client wants preferred parts,
   that is a list in the parts database, not a second item of the same number.
2. **The other nine kinds stay General's alone,** with the reasons of the table. The roadmap row, storage.md and
   standards.md say so. Layers and page types are the closest cases. They could join when a layer's look is stored
   apart from its state, and when a page type no longer decides about the analysis.
3. **A sync of a standard takes all its items,** as for General today. People choose from the list, also without the
   company's folder. Parts, the largest kind, are not among them.
4. **A change of the list may change released pages,** as frames do today, but the answer names the released pages.
   Freezing them would need the old items to be kept for each page.
5. **A pin for one placed object is not needed for 3.6.** The need comes with F05.8, for a supplier's drawing inside a
   project of another standard.
6. **New projects keep an empty list.** The shipped symbols resolve the same way as with `iec` in front of General. A
   project template can hold a list already, since it is an ordinary project.
7. **PR 1 and PR 2 come before the next release.** They then need no format of their own.
