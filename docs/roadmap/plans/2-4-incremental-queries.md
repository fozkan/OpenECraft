# Plan 2.4: Incremental queries

Roadmap item [2.4](../phase-2-object-model.md#2-4) (XL, depends on 0.4 and 2.3). Decision:
[ADR 0004](../../adr/0004-incremental-analysis.md). Design: [queries.md](../../architecture/queries.md),
[speed.md](../../architecture/speed.md), [domain-model.md](../../architecture/domain-model.md). This plan does not repeat
them; it says how to get there from the code as it is.

Assumed base: item 2.1 (hidden `ObjectId`s, file format 3, branch `feat/object-ids-format-3`) has landed. Code cited
below is from the `objectids` checkout (`fe9b5020`), read-only.

**State on `arch/next` `0f05c9ad` (2026-12-03).** A1 to C3 are merged:
`openecraft-query` exists, `Session` owns a `QueryDb` (`session.rs`), change sets come from operations
(`ChangeSet::of_ops`, `history.rs`), and `Scans`, `page_fingerprint` and `build_with` are gone, so the *Current state*
below describes the code before the work. Still open: `routing3d::Cache` and the `kept`, `rerouted` and
`routes_pending` fields are not queries yet (B4); the ratchet `reads_everything.txt` had 43 checks and 53 reports then (see PR E3 for what is left);
`Session::refresh` still runs `Index::build` every frame while editing and `refresh_analysis` runs the analysis with
all checks on the UI thread; D1 to D3 wait. Measured at 2,000 pages and 80,000 devices, a full analysis takes 6.1 to
6.3 s ([storage.md](../../architecture/storage.md#speed-of-the-storage-layer)). Phase E below (added 2026-12-03) is the
work that brings an edit at that size under the 100 ms of [speed.md](../../architecture/speed.md).

## Goal and done-when

Derived values (nets, cross references, checks, reports, routing, computed block properties) are queries that record what
they read. After an edit only queries that read the changed inputs recompute, and early cut-off stops the chain when a
result is equal.

Done when (roadmap): after an edit only the affected queries recompute, and results equal a full recompute in a property
test. Plan additions that make this checkable:

- Every query has an "edit invalidates it" test (ADR 0004 consequence) and an "unrelated edit does not recompute it" test
  using a recompute counter.
- Phase 2 exit: visible page and open reports up to date in 100 ms after an edit (benchmarks of item 1.1).
- Output of every migrated analysis equals today's `Analysis::build` on all sample projects (`sample::EXAMPLES`) at every
  step.

## Current state

| Area | Where | What it does today |
| --- | --- | --- |
| Whole-project analysis | `crates/openecraft-core/src/analysis.rs`: `Analysis::build_inner` | One function builds `Index`, two `Netlist`s (bridged / apart, via `join`), `connections`, `panel::virtual_wiring`, 3D routing, `field::plan`, `revision::pending`, `Ends`, duct fill. Nothing is recorded about inputs. |
| Page-level reuse | `netlist.rs`: `Scans`, `page_fingerprint` | A page scan is reused when the hash of the page (and the symbol list) is unchanged. Only netlist scans; `Index::build`, `connections`, `virtual_wiring`, `field::plan`, `Ends`, `duct_fill` rebuild every time. |
| Routing reuse | `routing3d::Cache`, `routing3d::kept`, `rerouted`, `Analysis::build_kept`, `routes_pending` | Whole-routing reuse "while nothing it depends on changed"; control-point-only changes reroute partly. Text form (`routing_searched`, `adopt_routing`) for a Worker. |
| Reports | `Analysis::report` (`tables: Mutex<HashMap<ReportId, Arc<Table>>>`), `set_reports`, `clear_reports`; `ext::Report { name, run }` | Lazy, cached per analysis; the whole map is dropped with the analysis. `layout_findings` same for panel layout checks. |
| Checks | `openecraft-api/src/host.rs`: `run_checks`, `ext::Check { name, run: fn(&Project, &Analysis) }`; `Session::analyse` sets `an.issues` | All enabled checks run in `par_map` on every analysis; each reads the whole project and analysis. No declared inputs. |
| Change detection | `crates/openecraft-model/src/history.rs`: `History::track`, `rev`, `state` | `*prj == committed` compare of the whole project every frame, `prj.clone()` per step (200 max). Roadmap 1.2 replaces this with tracked changes. |
| Write path | `ops.rs` (page edit helpers), 150-odd commands in `openecraft-api/src/builtin/<area>.rs` mutating `&mut Project` | No operation log yet (2.3). Editor tools mutate in place. |
| Session | `crates/openecraft-session/src/session.rs`: `Session::refresh_analysis`, `analyse`, `open_in_background`, `take_opened`, `route_in_background`, `Snapshot::analyse` | Rebuilds the analysis when `analysis_rev != history.rev` or the language changed; project open is a background thread (or deferred closure without threads); after edits routing is the only background part. `analysis_lang`: results depend on the language (tr texts in reports and issues). |
| Front ends | `cli/src/tools/{output,project,reports}.rs`, canvas tests, website `Studio::call`, `Plugins::check` | All call `Analysis::build*` / `session::analyse` and read the `Analysis` fields. |

Consequences for the design:

1. `Analysis` is a struct of eagerly built fields that front ends read directly. A strangler must keep this shape while
   fields turn into lazy query results.
2. Page-level reuse already exists for netlists (good first model: `Scans`), but it is keyed by a hash of the page, not by
   recorded reads.
3. There is no property-level change set until 2.3 (operations) or 1.2 (tracked changes). Until then changes come from a
   snapshot diff.
4. Output depends on language (`tr`) and plugin set. Both must be query inputs, or results differ between runs.
5. Hash iteration order (`HashMap`, `DefaultHasher`) is used in places; ADR 0004 demands identical results native, WASM
   and server, so every migrated query needs deterministic order.

## Target design (summary)

- New crate `openecraft-query` (no UI, no platform branches; depends on `openecraft-core` only for the project types, or
  is generic and sits below it; see open question 1). Holds the engine: input keys, `Query` trait or functions,
  dependency recorder, revision counter, memo table with early cut-off, durability levels (library vs page), cancellation
  token.
- Inputs: a read of project data goes through `Reader` (a handle that records the key `(ObjectId, PropertyId)` or a set
  key such as "all functions of device") into the running query. Per-page and per-object keys come first; property keys
  follow when 2.6 gives properties IDs.
- Queries are built-in entries of `openecraft-api` built-in plugins (AGENTS.md extensibility rule): a check or report is a
  query registration, not a special case in a front end.
- `Analysis` becomes a thin facade over a `QueryDb` snapshot: same fields as methods or lazy getters; old callers keep
  working.
- Edits reach the engine as a `ChangeSet` (set of input keys). Source A until 2.3: snapshot diff computed by `History`.
  Source B after 2.3: the operations themselves. The engine does not care which.
- Visible-first and jobs: the engine exposes "evaluate these roots now, queue the rest". The job runner is item 2.5;
  threads in the browser are 1.6. 2.4 only needs a `Cancel` token and a synchronous fallback.
- Results cache on disk is item 2.11 and consumes the stable hash of a query's inputs that 2.4 defines.

## Migration: sequence of pull requests

Strangler rule: the old `Analysis::build` path stays, with the same outputs, until the last step deletes it. Every step
runs the full test suite and a "query result equals legacy result" comparison on `sample::EXAMPLES` and the demo project.

### Phase A: foundations (no behaviour change)

**PR A1. Engine crate, no users.** `openecraft-query`: input keys, recorder, memo with early cut-off, durability,
revision, cancellation token, deterministic hashing (a fixed hasher such as FxHash or our own; never `DefaultHasher` in
a key that crosses machines). Decide salsa vs own engine first (open question 2); the plan assumes a small own engine
because salsa's WASM story and `&Project` snapshot model are untested here. Add to `[workspace] members`, extend
`CORE_RULES` in `openecraft/src/conventions/tests.rs`, `docs/architecture.md` table.
Tests: dependency recording, early cut-off (equal value does not recompute dependents), diamond dependencies, cycle
detection error, cancellation, determinism of hashes (golden values), a property test on random query graphs comparing
incremental against full recompute.

**PR A2. Change sets from the snapshot diff.** In `history.rs` add `History::changes_since(rev) -> ChangeSet`: pages by
id (uses the `ObjectId`s of 2.1; page `id: u64` exists today and works as fallback), library/settings areas as coarse
keys. Reuses `page_fingerprint` idea. No analysis change yet. Coordinate with 1.2 (tracked changes): one diff
implementation, not two; if 1.2 lands first, A2 reads its output.
Tests: edit one symbol, one page title, one library entry, one setting; assert the exact key set; undo and redo give the
reverse set.

**PR A3. Benchmark harness skeleton and recompute counters.** Counters per query (`recomputed: AtomicUsize` in test
builds), used by all later tests. If 1.1 exists, add the 1,000 / 5,000 page generator to it; otherwise a `testkit` generator
in `openecraft-core/src/testkit.rs` (exists) that 1.1 reuses. Tests: generator makes deterministic projects of N pages.

A1, A2, A3 are independent; they can be three parallel PRs (A3 needs only the counter type from A1, so merge A1 first or
define the counter in A3 and import it in A1).

### Phase B: queries behind the existing facade

Each PR moves one derived value into a query, keeps the `Analysis` field filled from it, and adds an equality test against
the old function. Order follows the dependency graph and risk.

**PR B1. `Index` (device / cross-reference index) as queries per page.** `index.rs` `Index::build` becomes
`page_index(page)` merged by a `project_index` query. First because everything reads it and it is a pure function of the
pages. Tests: per page invalidation, merged result equals `Index::build`, rename of a device tag invalidates only its page
and the pages holding cross references to it.

**PR B2. Netlists and connections.** `Scans` becomes `page_scan(page, bridge)` queries; `Netlist::build_with` becomes a
`netlist(bridge)` query over scan results; `connections(prj, &netlist, &open)` a query over both. Remove `page_fingerprint`
once the recorded reads replace it. Early cut-off here is the first measurable win (moving a symbol without changing its
connections keeps `netlist` equal). Tests: unconnected move recomputes the page scan but not `connections`; the `Scans`
counter test of `analysis/tests.rs` ports to the query counter; equality on all samples.

**PR B3. Panel wiring, duct fill, field plan, ends, revision changes.** `panel::virtual_wiring`, `panel::duct_fill`,
`field::plan`, `production::Ends`, `revision::pending` each a query over `connections` and the layout. Per enclosure for
wiring where the code allows (`layout_findings` already caches per enclosure). Tests as B2, plus layout move invalidates
only that enclosure's wiring and ducts.

**PR B4. Routing.** `routing3d::Cache`, `kept`, `rerouted` and `routes_pending` become `route(connection)` and
`routing_component(component)` queries as in queries.md "Routing". Keep `Cache::routing_searched` / `adopt_routing` as the
text form until 2.11 replaces it; the Worker path in `search_routing` keeps working. Highest risk (shortest-path ties must
break by ID for determinism). Depends on B2/B3 and on 2.1 for stable segment IDs; the stored routing network of 2.27 is
later, so B4 first works on today's `routing3d` model. Tests: moving a cabinet part recomputes only its component;
equal lengths stop propagation; equality on the 3D samples; same result on repeated and reordered builds.

**PR B5. Reports as queries.** `Analysis::report` memo map becomes `report(ReportId)` queries; `Report::run` gets a
`Reader` argument in a backwards compatible way (old `fn(&Project, &Analysis)` is wrapped, depends on "everything": coarse
but correct). Built-in reports (`openecraft_core::reports::builtin`) migrated one table at a time in follow-up PRs, each
declaring its reads. Language is an input key (replaces `clear_reports` on language change). Tests per migrated report:
invalidation by edit, unrelated edit keeps the table `Arc` pointer-equal.

**PR B6. Checks as queries; findings with stable keys prep.** `Check::run` same wrapper treatment; `run_checks` runs
check queries, `issues` is the sorted union. Local / global flag added to the registry entry (queries.md "Scoped runs"),
default global. Migrate built-in checks of `openecraft_core::checks::builtin` in batches by area. The finding key and
acceptance state are item 2.34; B6 only keeps the current `Issue` and does not block it. Tests per migrated check:
"edit that introduces the problem adds the issue, fixing it removes it, unrelated edit does not recompute".

B2 and B1 are independent of each other and can be parallel (shared engine, different modules); B3 needs B2; B4 needs
B2 and B3; B5 and B6 need only B1 and B2 and can run in parallel with B3 and B4. Migrating individual reports and checks
(B5 and B6 follow-ups) is many small independent PRs; they can be parallel and are the best place for several agents.

### Phase C: switch the session and remove the legacy path

**PR C1. `Session` owns a `QueryDb` and applies change sets.** `Session::refresh_analysis` stops comparing
`analysis_rev != history.rev` and rebuilding; it feeds `ChangeSet` to the db and marks queries out of date. `Analysis`
getters evaluate lazily (visible page first). `Session::snapshot` hands an immutable db snapshot to workers
(`Snapshot::analyse` today clones the project and the cache). Keep `open_in_background` as the "evaluate everything" job
until 2.5. Tests: session test that an idle frame does no recompute; edit then refresh recomputes only the affected
queries; language switch invalidates exactly language-dependent queries.

**PR C2. Switch CLI, MCP and website to the facade.** Mostly mechanical (`cli/src/tools/*`, `website` `Studio::call`):
they call the same API; verify nothing reads a field that is now lazy without the db. Tests: existing CLI/MCP tests unchanged
and green; website demo tests green.

**PR C3. Delete legacy.** Remove `Cache`, `Scans`, `Analysis::build_with`, `build_kept` and the eager fields not read any
more; update docs (`docs/architecture.md`, `docs/plugins.md` for the query-flavoured registry). Add the property test over
random edit sequences comparing the incremental result of all queries with a fresh full recompute (the roadmap
done-when).

### Phase D: change source and budgets (waits on other items)

**PR D1. Operations as the change source** (after 2.3). Replace snapshot diff in `History::changes_since` by the
operations' touched keys. Keep the diff as a debug assertion in tests: operations must name every changed key, which is
also the test that enforces 2.3's "no write bypasses an operation".

**PR D2. Property-level keys** (after 2.6, 2.7). Block properties evaluated as queries per format as in queries.md
"Evaluating block properties": compile once per format, reverse index, large changes as a job. Blocked on the format
language (2.7).

**PR D3. Budgets in the merge train** (with 1.1). Benchmarks at 500, 2,000 (80,000 devices) and 5,000 pages, run by the
benchmark gate of the merge train: 10,000 affected block properties visible page < 100 ms, open with cached results
computes nothing (needs 2.11). The edit benchmark goes through `History` and `set_changes` and includes the checks
(`run_checks_in`), reports the time per step from `Progress`, and its limit (30 s today against the 100 ms target) is
lowered as each step of Phase E lands (a ratchet).

### Phase E: an edit at 2,000 pages (added 2026-12-03)

Each step has the "edit invalidates it" and "unrelated edit does not recompute it" tests and a benchmark result in the
PR.

**PR E1 (S). No per-frame index.** `Session::refresh` stops calling `Index::build(&self.prj)` while editing and reads
the index query of the `QueryDb`. Test: an idle frame and an edit frame compute the index once per change set.

**PR E2 (M). Analysis off the UI thread.** `refresh_analysis` runs on a worker (the jobs API of 2.5, 1.3) with
cancellation by revision; the browser keeps the synchronous path until 1.6. The UI shows the last complete results
until the new ones arrive. Test: a slow check does not delay a frame; a newer revision cancels the older run.

**PR E3 (S per check, L in all). Burn down `reads_everything.txt` by measured cost.** Profile every check and report on
`bench_project(2000)` and declare the reads of the most expensive first. Until a global check is declared it runs as a
cancellable background job after the edit, so the edit and the local checks (only for changed pages, through `Scope`)
are not held up. The ratchet file lists each entry with its measured time and the burn-down follows that order.
Status (2026-12-26): done. Every built-in check and report declares its reads, `hose_list` and `harness_data` last (#1810); the list is
deleted, and the conventions test `no_built_in_check_or_report_reads_everything` refuses a new one that does not.

**PR E4 (M to L). Split the "rest" input.** The net and panel queries take the project minus its pages as one input
(`netlist/queries.rs`, `analysis/queries.rs`), and `ChangeSet::of_typed` maps any device edit to `Area("devices")`, so
one device edit rebuilds all connections and every panel query. Split it into keyed inputs by record group, the same
groups as the `data/` files ([plan 3.25](3-25-readable-files.md)), devices by ObjectId, and areas (strips, cables,
properties) of their own; `of_typed` emits the record key. Connections become a query per page merged with early
cut-off; "conns" is no longer reset on every build; `Durability::High` only for libraries and symbols. Test: a device
edit recomputes the connections of the pages that show that device only.
Status (2026-12-24): built. The rows of the device table are inputs by record, and the connections read
the parts of the devices placed part by part only (they place their symbols). The panel queries take the parts of the
devices and the strips as inputs of their own, and an enclosure is wired and weighed from the rows of its own devices.
What neither reads (project data, names, presentation, lengths of cables) is no part of "rest" (`netlist::queries::rest`).
Edits at 2,000 pages with 127 enclosures of 200 devices, before and after: description of a device 51.8 s and 1.4 s, its
parts 53.7 s and 1.4 s, length of a cable 62.0 s and 1.3 s, project data 56.3 s and 1.5 s; about 1 s of what is left is
the 3D routing.
An edit that changes the nets of a page computes again the connections of the pages owning these nets and the wiring of
the line-ups they reach only (`page_nets`, `wire_conns`: the nets by their place on the page and without the names the
netlist makes up, both of which shift for every later net). The connections of a page read the cables and jumpers on its
nets only. The place of a symbol in the panel layout is looked up by its device instead of in every item. One run each
at 2,000 pages with 170 enclosures in line-ups of five, before and after: a symbol moved off its wires 26.9 s and 2.3 s,
the cross section of a cable 35.6 s and 1.8 s, an option of a strip 6.9 s and 1.6 s, the first analysis 35.1 s and 8.4 s; about 1.1 s
of each edit is the 3D routing.
Since #2342 the nets of a page read the pages they run over instead of all pages, so an edit that leaves the netlists
equal (another tag) cuts the nets of the pages owning a net on the edited page only; and the 3D routing is kept without
listing its routes while the connections and the devices of the symbols are the same. Not timed yet.
A netlist reads the scans of the pages and no page (`page_scans`, `pin_views`), so a symbol moved with its wires, or without
any, scans its page again and joins neither netlist; another device tag joins them only in a project with pin views. The
terminals of the jumpers and PE rails are looked for on all pages only when a symbol of such a strip, the list of the
pages or something beside the pages changed. Not timed yet.
A copy of a database, made for every edit and once more for the checks, shares the inputs and results with the original
in parts and blocks; a write copies the part it falls in (`openecraft-query`, `shared`). When a result was last found up to
date changes with nearly every edit, so it stands in a list of its own, which a copy copies. A result that comes out equal
with the same reads is not written. Not timed yet.
The connections read a device tag in few cases only (`read_tags`: strips with jumpers or a PE rail, the ends an exchange
names, all tags where the source goes by their order), so the pages their nets read leave the others out: another tag of a
device costs what a move costs. The places in the panel layout are looked up page by page (`page_places`), and the cables
of the nets of a page are kept with its drawn routes, so there are as many results per page as before. Not timed yet.
The terminal diagram and the connection list keep the parts of their last table (`Reader::keep`, `reports::kept`): while the
nets and the connections are the same and only tags or the data kept by tag changed, the diagram makes the strips that show
such a tag again and the list its rows. Any other edit makes both in full. Not timed yet.
Left: an edit that changes a netlist cuts the nets of all pages again; the drawn
routes are looked up for all pages when a page changes; a potential over every page is read whole for an edit of any of
them; a net with a terminal on another block, a page with a cable per connection or an ID used twice still reads the
whole project; an inserted, moved or removed page shifts the page index in the connection points of all later pages, so these are computed again; the
harness assignments, and the first or last jumper of a project, reach every page.

**PR E5 (M to L). Shared pages and groups.** Pages and record groups are held as `Arc` and copied on write
(`Arc::make_mut`), so query inputs, `History`, `Snapshot` and the writer share them; `set_input` compares pointers
first. Today each query database keeps its own copy of every page (net, index, panels), `History`'s engine another and
the session one more, and `Session::snapshot` deep-clones all of them. Test: a snapshot of 2,000 pages allocates no
page; an edit copies one page.
Status (2026-12-26): the pages, the tables by device (devices, strips, plugs, PLC cards), the names and the enclosures of the panel layout are built. `Project::pages` is a `PageList`
(`model/shared_list.rs`; `Layout::enclosures` is the same list), and the query inputs, `History`, `Session::snapshot`, the release snapshots and `Reader::view` hold
its pages. On 2,000 pages (`--bench reads`) the pages for a declared check take 0.1 ms instead of a copy of 36 ms, and
comparing them after an unrelated edit under 0.01 ms instead of 21 ms. `ByDevice` and `NameTable` share
their rows the same way: on 2,000 pages with 25,365 devices (`--bench copies`) a copy of a project without a panel layout takes
0.1 ms instead of 12.7 ms. The first edit of a device after a copy takes 0.6 to 1 ms, since it copies the list of the rows. With all
of these devices in a panel layout a copy takes 0.1 ms instead of 7 to 9 ms since the enclosures are shared (#1876), and the first
edit of an enclosure after a copy 0.014 ms instead of at most 0.003 ms, since it copies the list and that enclosure. The cables take under 0.1 ms and stay a list.

**PR E6 (M). Results cache keyed by file hashes** (with 2.11 and 3.27, one cache layer). The results of each page (its
scan, index entries, local findings) are stored in `.cache/results/` keyed by the hashes of every input the query read (its engineering file from the
open cache and the records, parts, library items and standards it looked up; corrected 2026-12-03, a page's file alone
misses a changed part), the engine version and the language; a reopen recomputes only changed pages and rebuilds global results
from the cached page results. Tests: reopening an unchanged 2,000-page project computes no page; changing a part's rated voltage and reopening recomputes the pages that use the part.

**State of E6 (#1494).** Built: `store::results` (the file, with the header, keyed hash and writer of the open cache),
`Db::seed`, the page scans by page and the findings of the built-in checks by the whole project, taken by the open
of a session and written by it and, after edits, by the close ([storage.md](../../architecture/storage.md#the-results-cache-roadmap-211)). Different from the plan:
the findings are not kept per page, since even the local checks read across pages (the readability check places the
wire numbers of nets that span pages), and a changed part therefore runs every check again; the index entries
are not kept, since hashing a page costs what building its entries does. Since 2026-12-26 the readability and cable
sizing checks, which were most of the time of an open after a change, read each potential and device once instead of
once per page, and the findings of the simulation are kept with the built-in device models. Open, with the numbers in
storage.md: the findings after a change (naming them by the areas a check declares would spare 1 to 2 s of 14 to 49 s, so
it is not worth a stable hash of each area until more checks read less than all pages), the connections, wiring and
routing, and the command line, which does not use the cache.

**PR E7 (S to M). Memory and eviction.** Size accounting per query name; results of pages not shown are dropped after
a number of revisions (they are recomputable) and inputs of removed pages are evicted (done in #763:
`Db::remove_inputs` drops an input and every result read from it; the netlist, index and routing databases call it
for the keys that disappeared, since 2026-12-24 the panel database too; the report database has no input of a page).
The rest (#1797, 2026-12-25): `Db::sizes` counts the inputs, results and recorded reads of each name, and `Db::turn`
drops the results nobody asked for during the last 200 to 400 edits (`KEEP_TURNS`), except those a result in use read. It
is on where results outlive their use: the values of block properties (they had no input that could be removed, so every
object ever shown stayed), the 3D routes and the panel. Not in the index, which keeps the results of its pages and asks
only for the changed ones, nor in the netlist and the reports, which hold nothing beyond the pages and reports there are.
The sizes are entries, not bytes: a value has no size of its own to ask for. Decided 2026-12-03, replacing "decide in C1" of the risks. Test: removing
500 pages frees their inputs; memory after an hour of edits stays within a bound.

## Parallelism and dependencies

```
A1 -+-> B1 -+-> B2 -> B3 -> B4 --+
A2 -+        |                    +-> C1 -> C2 -> C3
A3 -+        +-> B5, B6 (+ follow-ups, many parallel) --+
2.3 -> D1 ; 2.6/2.7 -> D2 ; 1.1 -> D3 ; 2.5/1.3/1.6 -> visible-first job scheduling (C1 keeps a synchronous fallback)
E1 now ; 2.5 -> E2 ; E3 any time, check by check ; 3.25 -> E4 ; E5 any time ; 2.11/3.27 -> E6 ; E7 after E5
```

Item links: 2.3 is "assume lands later"; 2.4 starts on snapshot diffs and does not wait for it. 2.5 (jobs) and 1.3
(worker threads) are consumers of the cancellation token and snapshots defined in A1 and C1; agree the token type with
whoever builds them before A1 merges. 2.11 (results cache) needs the stable input hash from A1/B*. 2.20, 2.25, 2.27, 2.33,
2.34 and 2.41 all wait on 2.4: B2 (connections) is what 2.20 builds on, so keep its query signature stable.

## Risks

- **Performance regression.** Recording reads has a cost; a query per object may be slower than one scan per page. Mitigate:
  page-granular queries first, per-object only where a benchmark shows a gain; A3 benchmarks before B2; keep the legacy path
  until C3 so each PR can compare timings.
- **Missed dependency = stale data** (ADR consequence). Mitigate: the reader is the only way to read in a query (no
  `&Project` in query signatures after B*); the wrapped legacy `fn(&Project, &Analysis)` is declared "reads everything";
  the final randomised test compares to a full recompute.
- **Non-determinism.** `HashMap` iteration, `DefaultHasher`, floating-point sums in parallel (`par_map`) differ between
  runs or platforms. Mitigate: ordered collections or sorted output at the boundary of each query, fixed hasher, a CI job
  that runs the sample projects natively and in WASM and compares results hash.
- **Language and plugin set** are hidden inputs (`tr`, `with_lang`, `Plugins`): model them as inputs from B5 on, or
  caches serve the wrong language.
- **File compatibility.** 2.4 writes nothing to the project file (cache is 2.11), so format 3 is untouched. It depends on
  ObjectIds of 2.1 being stable across save and load; if a query key used a transient index, results would differ after
  reopen. Never use `usize` indices (as `layout: HashMap<usize,...>` does today) in keys.
- **Merge conflicts.** B2 to B6 touch `netlist.rs`, `analysis.rs`, `routing3d`, `checks`, `reports`, which many phase-1 and
  parity items also change (new checks, new reports, new symbols). Mitigate: small PRs, wrapper for old signatures so
  concurrent additions still compile, announce the freeze of `analysis.rs` structure, migrate new checks/reports straight
  to the query form after B5/B6. Conflicts with 1.2 (History) and 1.3 (worker analysis) in `history.rs` and `session.rs`:
  agree owners; 1.3 should build on A1's token rather than invent its own.
- **WASM.** No threads in the browser until 1.6; queries must run single threaded and without `std::thread`; keep
  `cfg(target_arch)` out of the crate (AGENTS.md rule).
- **Memory.** Memo tables for 5,000 pages and (until E5) several copies of each page; Arc sharing (E5, pages, device tables, connections, netlists and wire ends done) and the eviction rule (E7).

## Tests per step (summary)

Every step: `cargo test --workspace`, both clippy lines of AGENTS.md; new texts in the four languages.
A1 engine unit and property tests; A2 exact change set per edit kind, undo/redo symmetry; A3 generator determinism;
B1-B4 equality with legacy on all samples, recompute counters for related and unrelated edits, early cut-off case;
B5-B6 per migrated report/check: invalidation and no-recompute tests, pointer equality of an untouched `Arc<Table>`;
C1 idle frame computes nothing, language switch; C2 CLI/MCP/website green; C3 randomised edit sequences: incremental equals
full; D1 operations name all changed keys (diff assertion); D3 budgets.
Convention: tests in `src/<module>/tests.rs`, never inline.

## Open questions for the maintainer

1. Where does the engine sit? Answered by [P-4](../decisions.md#p-4): a generic crate `openecraft-query`.
2. `salsa` or an own engine? Answered by [P-4](../decisions.md#p-4): an own small engine.
3. A coarse "reads everything" wrapper for a long time? Answered by [P-5](../decisions.md#p-5): allowed, with a ratchet;
   the burn-down follows measured cost (E3).
4. Granularity before 2.6: page-level keys plus coarse area keys (library, settings, layout per enclosure) are enough for
   B1-B4. Agree that property-level keys wait for D2.
5. Who owns `history.rs` and `session.rs` between 1.2, 1.3 and 2.4 (one PR author at a time, to avoid conflicts)?
6. Should the results hash across native / WASM (determinism check) become a required CI job from B2, or only at C3?
