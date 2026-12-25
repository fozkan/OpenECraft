# Plan 2.29: Lines: cables, cores, shields, conduits, pipes, hoses, harness units

Roadmap item [2.29](../phase-2-object-model.md#2-29). Architecture: [AG-11](../../architecture/coverage.md#ag-11-cables-shields-cores-conduits-pipe-and-hose-lines-harness-units),
[domain-model.md](../../architecture/domain-model.md), section "Bundles of connections". Needs [2.20](2-20-connections.md)
(all on master). Issue #1187.

Written by lane B from a read of master `bdc269643` (19 Dec 2026).

## Done-when

A cable with cores and a shield is stored, assigned to connections and reloaded, and its checks pass (roadmap).

## What exists today

- **A cable is a project row** `Cable` (`crates/openecraft-model/src/model.rs`) with an id, tag, type, part, length,
  `cores` (designations separated by blanks), `shielded` and `shield_ends`. It is written whole through the field
  `cables` (`TypedOp::SetField`), so undo takes any change of it back.
- **Cores have no rows.** Which core carries which connection is on the wires: `Wire.cable` and `Wire.core`, written
  by the cable definition lines (`cabledef::apply`), the cables pane, the tables and the EPJ / EPR imports. About 40
  callers read `Cable::core_list()`; `netlist::connections` fills `Connection.cable` / `core` from the wires.
- **`ConnectionKey`** (plan 2.20 PR 1) names a connection by its two connection points; plan 2.20 reserves it for
  `core.connection_id`.
- **Checks:** `wires` reports unknown cables, a wire without core, a core not of the cable and a core used for two
  connections, all from the wire fields. `cable_definitions` checks the definition lines.
- **Other media:** hoses are wires with a `medium` and a hose number (`Wire.hose`, `fluid::Hose`), pipes and conduits
  have no line object, harness units are `harness::Harness` rows of their own.

## Design decisions

1. **Rows beside the designations.** A core that carries data (its connection, its spare mark, later its own values)
   gets a row `Core { id, name, connection, spare }` in `Cable::core_rows`; a designation of `Cable::cores` without a
   row is a core without data. The string stays the order and the names its 40 readers know; rows are made by the
   commands that put data on a core, inside their step, so undo and redo give the same ids. Rows become the only
   list of cores in PR 4, when the readers move.
2. **A core holds the key, the wire does not.** `Core::connection` is the `ConnectionKey`; source and target of a
   core are those of its connection, queried, never stored. A connection is carried by at most one core: the
   command refuses a second, the check reports one that comes in by a merge or an import.
3. **Shields are rows** `Shield { id, name, extent, cores }`, `extent` `all`, `group` (over core ids) or `external`.
   `Cable::shielded` and `shield_ends` stay what the 3D routing and the EMC checks read until PR 3.
4. **Renames keep rows.** A designation renamed by `set_cable` / the tables keeps its row at its place in the list
   (`Cable::rename_core_rows`, called by `ops::remap_cable_cores`). A pasted cable gets new ids and carries no
   connection: its ends are other connection points.
5. **Media and harness units are kinds of the same record**, not new tables (domain model `lines.media`). Hose
   numbers move with the fluid lines (open question 5 of plan 2.20).
6. **Readers move behind one funnel** (as decision 8 of plan 2.20): `line::core_of(connection)` first returns the
   wire value, an equality test over the samples proves the rows equal, then it turns row-first.
7. **Out of scope:** terminal strips, plugs and jumpers (2.21); the wire class proposal of #643 except where a core
   reads its connection's class; routing lengths (2.27).

## Pull requests

| PR | Title | Size | Needs | Unblocks |
| --- | --- | --- | --- | --- |
| 1 | Core and shield rows, assignment by key, check | M | 2.20 PR 1 | 2.29 done-when, 2.27 cores of a route |
| 2 | `cabledef::apply` and the imports write core rows; load migration from `Wire.cable` / `core` | M | 1 | 3 |
| 3 | Read funnel: `Connection.cable` / `core`, the `wires` check, reports and 3D routing read the rows; shields replace `shielded` / `shield_ends` | L | 2 | F09.x cable reports |
| 4 | Media: conduit, pipe, hose, busbar lines; hose numbers on lines; harness units as lines of a harness | M | 3 | F17.x, 2.42, F27B.x |
| 5 | `generate_lines`, `select_line`, `unused_cores`, `core_count_mismatch`; core values (colour, cross-section); the cable reports off `reads_everything.txt` | M | 3 | F09.x |
| 6 | Editor: cores, spares and shields in the cables pane | S | 1 | |

### PR 1: Core and shield rows, assignment by key, check (M)

- `model::line`: `Core`, `Shield`, `ShieldExtent`; `Cable::core_rows`, `Cable::shields` (serde: left out when empty,
  so a file without them is unchanged, and an older build keeps them in `extra`).
- Commands of the plugin `routing` (`TYPED`): `list_cable_cores`, `assign_core` (refuses a connection not drawn or
  carried by another core; no `connection` frees the core), `set_core_spare`, `add_shield`, `remove_shield`.
- Check `cable_cores` (reads `Rest` and `Connections`, not on `reads_everything.txt`): a row of a designation the
  cable lacks, a core whose connection is not drawn, a connection carried by two cores, a group shield over a core
  the cable lacks.
- Renames keep rows, a pasted cable gets new ids and no connections.
- Texts in the four languages, `docs/plugins.md` and its translations, `docs/architecture.md`, changelog fragment.
- Done when: a test builds a cable with cores and a group shield, assigns two cores to the two drawn connections,
  saves and reloads the project (JSON and project folder) with the rows equal, and `cable_cores` reports nothing;
  then a reconnected end makes it report the stale key; undo of each command restores the cable. Covered by
  `crates/openecraft-model/src/model/line/tests.rs` and `crates/openecraft-api/src/builtin/routing/tests.rs`.

### PR 2: Writers (M)

- `cabledef::apply`, the cables pane assignment, the EPJ and EPR imports and macros write core rows by key beside the
  wire fields.
- Load migration: wire fields to rows, once, by `connections()`.
- Done when: every sample's rows equal its wire fields (equality test).

### PR 3: Read funnel (L)

- `Connection.cable` / `core`, the `wires` check, cable overview and diagram, BOM, 3D routing, KBL and the harness
  read the rows; the wire fields are no longer written (ratchet test).
- Shield rows replace `shielded` / `shield_ends` (migration).

Split by reader area (claimed on #1187):

- **3a** (branch `feat/lines-3`): `line::carried` is the funnel; `netlist::connections` takes the cable and core of a
  connection from the row that carries its key, the wires' where none does (and where the row's core is drawn on
  other connections only, or parallel cores share a key);
  every reader of `Connection` (the cable reports of `reports.rs`, `reports/diagrams.rs`) reads the
  rows through it. The writes of `.core` are a ratchet (`openecraft/src/conventions/core_text.txt`). Equality test:
  on every sample the connections read from the rows equal those read from the wires.
- **3b** (branch `feat/lines-3b`): the readers of the wire fields themselves move to the funnel. 3D routing, KBL, the
  harness export and the wire list read `Connection` already (tests of KBL, the harness export and the wire list prove
  a row without wire fields shows; 3D routing has none of its own); the
  `wires` check, the pin-outs and the flat cable check of `pinout.rs`, the connection table and the core count of the
  cables pane read `netlist::wire_cores` (the core of each wire as the connections that hold it read it; a wire of
  connections on different cores keeps its own), of `netlist::cored` (the connections of the nets a core can be on,
  without the cost of the whole project). An edit of the cable or core cells of the connection table frees the rows
  of the net's connections that have another value and gives wires without a cable the cable and core of the row, so the
  step syncs the rows from them.
- **3b-2**: the writers drop the wire fields and the ratchet (`core_text.txt`, writes only) counts down. Below the
  funnel the wire fields are still read and must move first: `line::sync` / `follow` (the rows are written from
  them), `connections_of` (the cable of a net and of a pair: `net_core`, `pair_cables`), `paths/core_routes.rs`
  (cores decide the traced pairs, so the keys), the stale-row filter of `by_core_rows`, the colour named by a core
  (`potentials.rs`), the core labels and wire texts of the pages (`render.rs`, `render/cable_labels.rs`), the
  property panes of a wire (`properties_panel.rs`, `properties_panel/steps.rs`) and `drawing_ui.rs`, the device index
  (`index.rs`, `index/query.rs`), cross selection (`cross_select.rs`), the 3D scene and harness topology
  (`panel_ui/scene3d.rs`, `harness/topology.rs`), sizing and installation (`sizing.rs`, `installation.rs`), `get_page`
  of the API (`builtin/pages.rs`) and the revision compare (`revision.rs`); the tag walks (`identity.rs`,
  `tag_fields.rs`, `cable_rename.rs`) rename the wire fields with the cable.
  First part (branch `feat/lines-3b2`): cross selection (`cross_select.rs`), `get_page` and the wire sizing
  (`sizing.rs`) read `netlist::wire_core` (the core of a wire from `netlist::wire_cores`, else its own fields).
  Left with `potentials.rs`: `sizing::overloads` takes the cross-section of such a wire from its connection, not from
  the cable of the row, so the check can still report a wire that `size_wires` rightly leaves alone.
  Second part (branch `feat/lines-3b3`): `Index` keeps no cable cores (it stays per page); the cables pane, the
  tree's target of a cable and the previews of a cable definition read `render::cable_wires` of the analysis'
  connections. The core labels and strokes of a page (`render/cable_labels.rs`, `render.rs`) take the cores of
  its wires (`render::shown_core`: a wire's own fields while it has them, else the core its connections read
  where a definition line of that cable crosses it, so a plain wire of a cabled connection gets no label;
  `netlist::cored_on_page` where no analysis is at hand). Below the funnel the
  cables of a net looped from device to device (`sourced_pairs`) are those its wires name and those whose rows
  carry a connection between two of its connection points. Left: the core wire of a pair (`net_core`,
  `pair_cables`, the values of a pair) and `paths/core_routes.rs` need the core of a wire, which a row (a
  connection) does not name; `potentials.rs` likewise; `revision.rs` compares pages without their cables.
  Third part (branch `feat/lines-3b4`): the pairs read the rows below the funnel. A pair a row carries is a core
  (kept beside a jumper, never a jumper) and, without a core wire, takes the colour and cross-section its core names
  (`potentials::core_props`); on traced routes a second row of a connection gets a route through a wire none of the
  others runs over (parallel cores), beside those the wire labels give. Only the rows of cores no wire names are read
  there (`Paths::rows`), and none makes a connection the drawing lacks: such a row is out of date. `connections_of` stays the wires' reading that `line::sync` writes
  the rows from. A wire that names a cable shows the core its connections read on that cable (`shown_core`). Left:
  the writers (`core_text.txt` unchanged): the connection table cannot write the rows alone while wire fields remain,
  as `line::sync` writes them back from any wire of the project at the next edit, a core cleared in the table falls
  back to the wire's and points re-apply theirs (`conndef::apply_all`); that needs a migration that clears the wire
  fields first. `revision.rs` keeps comparing the wire fields: its snapshots hold the pages without the cables.
  Fourth part (branch `feat/lines-3b5`): the core field of a wire is moved onto the rows. Opening a project
  (`line::migrate`) and the step of an edit that gives a wire a core (`line::follow`) write the rows from the fields
  and clear a field where the connections, the core each wire shows, the core labels and the wire colours read the
  same without it (`line::settle`); parallel cores of one key and a net with several cores of the cable keep theirs.
  A wire keeps its `cable`: the core labels, the cables pane and the pairs read it. `follow` moves a row with its
  wires (`line::rekey`): a row whose connection is no longer drawn by a wire of its cable takes the one connection
  those wires are on now (a wire reconnected, a symbol moved), and is freed where none of them is a wire of the
  cable any more; where they are on several now (a pin placed twice) the row is freed and the core goes back onto
  their fields. Rows of connections no wire of their cable draws (`assign_core`) stay. In the editor's step
  `follow_rows` writes the rows beside the pages and `settle_given` the fields in a step of the pages named. `line.rs` is the one writer
  of the field: `line::assign` writes the rows at once (the connection table, `conndef::apply` / `apply_all`,
  `ops::assign_cores`, the flat cable of `pinout.rs`, a typed core label, `update_wire`, the properties of a wire and
  Leave cable), `line::put_cores` writes the field for the step or the load to move (`cabledef::apply`, the EPJ core
  names, many at a time without a netlist each); the samples end with `line::migrate`, as an opened file. They read the cores the wires show (`line::cores_of`,
  `potentials::row_core`). The colour and the core label of a cabled wire without a field are those of the one row
  of its cable in its net (`potentials::row_core`). The test of the load migration gives each sample its fields back (as
  an older file has them) and loads it. Left (`core_text.txt`):
  the core of a connection definition point (`ConnDef::core`, its own value, which `apply` gives the wire), the tag
  walks (`macros.rs`, `ops.rs` renames), the draft of the properties pane and the samples; `revision.rs`;
  `render::shown_core` keeps the wire's own field first for the wires that keep it. A row moves with its wires only
  in the step of an edit (`rekey` builds the netlists before and after an edit of the wires or symbols of a page
  while a row carries a connection and a page changed holds a wire of a cable). Edit benchmark (`benches/speed.rs
  -- scaling`, own edit, release): netlists built for every edit 62.0 ms on 500 pages and 249.9 ms on 2,000 (CI limits
  3 and 10 ms); without a netlist where the pages changed hold no wire of a cable, and `settle_given` reading the named
  pages only, 0.1 ms and 0.2 ms. On a page with a wire of a cable the page before and after the edit is compared first
  (`netlist::same_connections`): where the groups of connection points its cables join are the same, wherever they are
  drawn, no netlist is built. The netlists of the whole project (about the first numbers) are left for an edit that does
  change what a cable joins, for a net that is moved while drawn routes are traced on it, and for an edit beyond the
  pages. The marks of a revision take the cores of the wires from the connections of the analysis and keep the pages of
  the revision with theirs (`revision::pending_with`). Both are not measured yet (the bench has the case: "own edit on a
  page with a cable").
  Review of #1658: wires that leave the pages take the core they show into their field (`line::give_shown`: clips,
  saved macros; `rekey`: the wires an option switches off, also with their page); `follow_rows` frees the row of a
  lost field only where it carries a connection that field named and did before the step; `assign` keeps a row while
  another wire of its connection names the cable; `remap_cable_cores` moves a row left under a gone designation; the
  revision marks and the comparison of projects read the cores the wires show (`line::with_shown_cores`).
- **3c** (branch `feat/lines-3c`): shield rows replace `shielded` / `shield_ends`. Both fields are gone from
  `Cable`; a `Shield` row carries the ends it is connected at (`ends`, left out at both) and a new extent `none`
  (no shield, whatever the type names). The first row of extent `all` or `none` decides
  (`Cable::overall_shield`): `Cable::is_shielded` reads it, else the type and bus as before (group and external
  shields decide nothing), `Cable::shield_ends` its ends, else both. Writers go through `Cable::set_shielded` /
  `set_shield_ends` (`set_cable_shield`, the routing pane), readers through the two (3D routing shields, EMC
  check, field accessories, `set_cable_shield`; `list_cable_cores` lists the ends). An older file's fields stay
  in `extra` on read and `line::migrate` moves them onto the rows (`Cable::migrate_shield`): a set `shielded`
  becomes the deciding row, other ends go on it (a cable without one gets a row that keeps what its type says;
  ends of a cable without a shield, which nothing read, keep a row of extent `none`). Test: every sample with
  the fields of an older file moved onto rows reads each cable shielded and connected the same, finds the same
  and saves byte-stable. Writes of the fields are a ratchet (`openecraft/src/conventions/shield_text.txt`, left:
  the EMC class flag). No format raise: 2026.12.22 is unreleased and part 4 did not raise either. Cables that come in
  from elsewhere (a clip or macro, a subproject, another project) have their fields moved too (`Project::migrate_shields`),
  and `add_shield` turns a deciding row of the opposite extent instead of adding one that decides nothing.

### PR 4 and 6

As in the table. Harness units own their lines ([harness.md](../../architecture/harness.md#units), D-AG26: membership
`harness_member(harness, line)`), which answers open question 1.

**PR 4, part 1** (branch `feat/lines-4`, Computer C): media lines and hose numbers.

- `model::line::LineMedia` (`cable`, `conduit`, `pipe`, `hose`, `busbar`) as `Cable::media`, left out for a cable, so
  a project of cables writes nothing new (format 2026.12.22 is unreleased, no raise). `add_cable` and `set_cable` take
  `media`; `list_cables` and `list_cable_cores` show it.
- The cores of a pipe or hose line carry hoses: `assign_core` on such a line takes the key of a hose
  (`fluid::hose_keys`, one per pair of ports `fluid::hoses` gives, `key` in `list_hoses`) and refuses an electrical
  connection; another line refuses a hose (fluid nets have no `netlist::connections`).
- Hose numbers move with the lines (decision 5): `fluid::hoses` takes the number of a hose a core carries from the line
  (`fluid::line_numbers`: its tag, `-H1:2` where it has several cores), so the hose list, the fluid reports, tubing and
  3D routing show it; a hose on no line keeps the number of its net.
- Check `cable_cores` also reads `Open` and `Pages`: a core of a pipe or hose line on an electrical connection, or of
  another line on a hose, is reported as of another medium, not as not drawn.
- Test: `routing/tests.rs` (`a_hose_line_carries_hoses_and_numbers_them`), `checks/tests.rs`
  (`cable_cores_report_a_core_on_a_connection_of_another_medium`), `model/line/tests.rs` (round trip).

**PR 4, part 2** (branch `feat/lines-4b`, Computer C, stacked on part 1): harness units own lines.
`Harness::lines` (line ids) and `Harness::wires` (keys of connections no line carries: a single wire is a line of
one core in the domain model, which has no row of its own yet, so no one-core cable is made per pair) replace
`Harness::connections`, which stays for an older file only: `line::migrate` (after the rows are synced) and a
harness taken over by the compare (`line::migrate_harnesses`) move each pair onto the line one of whose cores carries it,
else onto the wires (`netlist::keys_of`: the two points of one open net those designations name); a pair that names
no connection point stays and is reported by the check `harnesses`. `harness::assigned` maps keys to harness tags:
`harness::of`, `Connection.harness` (so the harness wires, KBL, the harness export, nailboard and
`generate_lines`, which leaves connections in a harness alone) and the chaining of nets (`keep_assigned`) read it.
A connection a core carries goes to a harness with its whole line (`harness::assign`); command `set_harness_line`
of the plugin `harnesses` adds or takes out a line, `list_harnesses` lists `lines`; the harness pane lists and
removes both kinds of members. Wires follow symbols given new ids where cores do (`Harness::remap_wires`: macro
update, working copy renumbering with its revisions, the compare's take-over) and a cut device pasted back (the
symbols they name are gone); a copy joins no harness. Keys go stale where a symbol is deleted and placed again, as
cores do (2.43). Test: `openecraft-analysis/tests/it/harness.rs` (older file, line with its cores, cut and paste,
remap), `compare/tests.rs`, `harnesses/tests.rs`. Left for F17.x or later parts: hose numbers in the labels on the
pages (`wirenum` still numbers the fluid net), a medium picker in the cable dialog and the cables pane, conduits that
carry cables (their cores are channels without a connection today) and busbar systems read from busbar lines.

**PR 6** (branch `feat/lines-6`, #1689): the Cables pane of the navigator
(`crates/openecraft-panes/src/app/cables_pane.rs`) shows at each core its spare mark and the connection its row
carries, chosen from the connections on the cable and on no cable that no other core carries (`core_choices`; a core the
wires name is only shown while its row follows them, `named_cores`), and at each cable its shield
rows with a button to remove one and a menu to add one over all cores or external. Each change is a command of
the plugin `routing` (`assign_core`, `set_core_spare`, `add_shield`, `remove_shield`), one undo step, and the
controls are off while that plugin is. Left: a group shield is added by the command only (the pane has no core
picker), and `shielded` / `shield_ends` stay in the cable dialog until PR 3c; core colour and cross-section
follow with the core values of PR 5.

### PR 5: Generating and selecting lines, core values (M)

Branch `feat/lines-5`, stacked on 3c (Computer C).

- Commands of the plugin `routing` (`TYPED`): `generate_lines` (`connections`, `dry_run`) gives the connections
  without a cable new cables, one per pair of devices (sorted tags), the next free tag (`ops::add_cable`), cores
  `1 2 …` and one core row per connection carrying its key, the cross-section of the first connection that has one.
  Without `connections` it takes those between devices of different locations (`Dt::location` of both tags set and
  different). It writes rows only, like `assign_core`: the wires keep no cable, so core labels do not show them yet.
  `select_line` (`parts`, `spares`, `dry_run`) takes the first cable part of the list whose `Cores` count covers
  the cores in use (drawn on a connection or named by a row) plus `spares`; without a list the cable parts of the
  project and catalog with at least the cross-section of the cable, the nearest one and then the fewest cores first. It applies the part (`apply_project_cable_part`), and a row whose
  designation the part lacks takes a free one (`Cable::fit_core_rows`). `unused_cores` (read) lists the cores in use
  by neither, with spare marks. `set_core_values` writes the row's `color` and `cross_section`.
- Core values: `Core::color`, `Core::cross_section` (left out when empty). `potentials::core_props` reads them
  before the designation's colour and the cable's cross-section, so connections, reports and exports take them
  where the wires set none.
- Check `core_count_mismatch` (reads `Rest`): a cable whose number of cores differs from the `Cores` of its part
  in the project.
- The cable reports were already off `reads_everything.txt` (2.4 E3, #1647: `cable_overview` and `cable_diagram`
  read `Pages`, `Rest` and `Connections`); nothing left to take off here.
- No ribbon places: like `assign_core` and `add_shield`, the commands are in the editor's Plugins tab; the
  cables pane gets buttons with F09.7 / F09.9.
- Left for F09.7 / F09.9: generation schemes and numbering rules, PE counting and voltage in the selection,
  parallel connections of one key (one core until the key has an occurrence).

## Risks

- **Stale keys.** `ConnectionKey` is `(symbol id, pin index)` until 2.43: deleting and placing a symbol again makes
  a core's key stale. The check reports it; 2.43 remaps the stored keys once.
- **Parallel cores** between the same two points have the same key (plan 2.20, open question 9): only one core can
  carry it until the key gets an occurrence.
- **Two lists of cores until PR 3.** A row for a designation removed by hand stays and is reported.

## Open questions for the maintainer

1. Are harness units lines of their harness (one record) or stay `Harness` rows that reference lines? Answered by D-AG26: a harness unit owns a set of lines ([harness.md](../../architecture/harness.md#units)).
2. Does a spare core refuse an assignment, or is the mark only reported when it carries a connection?
3. Parallel cores with the same key: does the key get an occurrence number (2.20 question 9) before PR 2?
