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
- **3c**: shield rows replace `shielded` / `shield_ends` (migration).

### PR 4 to 6

As in the table. PR 4 asks the maintainer whether harness units are lines of their harness or stay `Harness` rows
(AG-26).

**PR 6** (branch `feat/lines-6`, #1689): the Cables pane of the navigator
(`crates/openecraft-panes/src/app/cables_pane.rs`) shows at each core its spare mark and the connection its row
carries, chosen from the connections on the cable and on no cable that no other core carries (`core_choices`; a core the
wires name is only shown while its row follows them, `named_cores`), and at each cable its shield
rows with a button to remove one and a menu to add one over all cores or external. Each change is a command of
the plugin `routing` (`assign_core`, `set_core_spare`, `add_shield`, `remove_shield`), one undo step, and the
controls are off while that plugin is. Left: a group shield is added by the command only (the pane has no core
picker), and `shielded` / `shield_ends` stay in the cable dialog until PR 3c; core colour and cross-section
follow with the core values of PR 5.

## Risks

- **Stale keys.** `ConnectionKey` is `(symbol id, pin index)` until 2.43: deleting and placing a symbol again makes
  a core's key stale. The check reports it; 2.43 remaps the stored keys once.
- **Parallel cores** between the same two points have the same key (plan 2.20, open question 9): only one core can
  carry it until the key gets an occurrence.
- **Two lists of cores until PR 3.** A row for a designation removed by hand stays and is reported.

## Open questions for the maintainer

1. Are harness units lines of their harness (one record) or stay `Harness` rows that reference lines?
2. Does a spare core refuse an assignment, or is the mark only reported when it carries a connection?
3. Parallel cores with the same key: does the key get an occurrence number (2.20 question 9) before PR 2?
