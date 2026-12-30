# Editing speed

The speed budgets that the benchmark gate of the merge train enforces and how the canvas meets them.

| Budget (benchmark at 500, 2,000 and 5,000 pages; 2,000 is the typical size) | Target |
| --- | --- |
| Frame while panning or dragging; own edit visible | < 16 ms |
| Visible page and open reports up to date | < 100 ms |
| Open a project / switch page | < 1 s / < 50 ms |
| Page with 100,000 entities / 3D enclosure with 2,000 parts | 60 fps |
| Hit test or snap | < 1 ms |
| Edit affecting 10,000 block properties: visible page up to date (`block values` in the speed benchmark) | < 100 ms |
| Edit on a 2,000-page project: visible page and its checks up to date (a full analysis took 6.1 to 6.3 s on 2026-12-03 in the generated benchmark of 1.1, and 0.15 s at 1,000 and 0.83 s at 5,000 pages in the upstream `scale` example, the reference by decision [0.12](../roadmap/decisions.md#d-0-12), whose projects the benchmark builds since 2026-12-25: there the full analysis took 1.2 s at 500 pages; [storage.md](storage.md#speed-of-the-storage-layer)) | < 100 ms |

Analysis is the largest cost: a full analysis grows faster than the project (4 times the pages took about 10 times
as long), so incremental analysis (2.4) and analysis on worker threads (1.3, on the jobs of 2.5) come before any
other speed work. Checks and reports that still read the whole project are converted in order of their measured
cost, the most expensive first; until then they run as a background job after an edit, not on the UI thread. The web
editor, with one thread, runs them in a Web Worker (1.6); `openecraft/jobs-test.js` (CI job `web`) measures the
built page in headless Chrome and fails when a frame waits more than 50 ms while the worker checks or Cancel takes
100 ms.

**How the budgets are held.** The 500-page benchmark runs on every push (`bench` in `ci.yml`) and in the merge
train's gates; the 2,000- and 5,000-page ones run nightly (`bench.yml`) and report their times against the budgets
above in the summary of the run. The limits (`limit_ms` in `crates/openecraft-analysis/benches/speed.rs`) start at the
time measured on CI plus half (those of the `scale` projects come from a desktop with 20 threads until CI has timed them: the first times of CI replace them, which is no raise; a case not timed at all keeps a wide margin) and are lowered as work lands (a
ratchet), never raised to make a change pass; the edit benchmark goes through the operations and their change sets and
includes the checks, as an edit in the editor does. Memory is measured beside time: on tablets and phones memory, not time, is the limit, and
pages on demand (3.3, 3.27) keep only the engineering content and the shown pages in memory.

The benchmark projects are those of the upstream `scale` example (`sample::scale_project`: the demo's
schematic pages copied, device tags of their own). Potentials and interruption points keep their names in every
copy, so a few connections run through all pages (1,485 wires on 495 pages at 500 pages). On them, first measured on
2026-12-25 at 500 pages (Windows, i7-12700, release), the full checks took 554 s (the `readability` check
alone 444 s), the own edit 1.2 s, the edit frame 1.6 s with the analysis on the worker and 717 s inline. What
made them slow read the connections of every net where only a few are needed: the readability check read
those of every net for each page (now only the nets of a cable core with a wire on the page,
`netlist::cored_on_page`), the cable glands of the own edit and the simulation's circuit all connections
(now `netlist::cored`, `cored_and`); a page's interruption points placed every reference for links
nobody records (`Draw::links`); harness order and chained order tried every pair of points of a
net. Measured again the same day: full checks 2.1 s, edit frame 56 ms on the worker and 1.9 s inline, open
245 ms. The own edit took 53 to 57 ms: its cable glands built the netlist twice after every edit of a page; now
an edit of pages that leaves every net a cable core can be on as it was, told from the pages alone
(`netlist::same_cored`), builds none, and the own edit takes 1.7 ms (2.2 ms on a page with a cable) and the edit frame 7.4 ms on the worker. The save of the project folder is near its limit
(577 to 638 ms against 600, writing the files).

The 2,000- and 5,000-page runs were first measured on 2026-12-25 (same machine, other builds running). Two costs grew
much faster than the project. The simulation solved each group of conducting nodes as a dense matrix
(`simulation::solve`), and a potential running over every page joins thousands of nodes into one group: its
elimination in the order of the nodes took the potential first and filled the whole matrix. The four simulation
reports took 14 to 16 s each at 500 pages and 93 to 136 s at 1,000; the open of the 2,000-page project spent 319 s
in its analysis and 1.5 GB. Now the matrix is sparse and the nodes with the fewest neighbours go first, the
potentials last: 1.4 s per report at 1,000 pages, the results the same to rounding (the seventh digit in the
badly conditioned groups the tests build), not to the bit. The readability check also read the connections of
the cable cores page by page, each time building the harness assignments, the T-junctions and the paths of the whole
project (`netlist::cored_on_page`); it now builds them once for all pages (`netlist::CoredPages`). The open's analysis
then took 36 s at 2,000 pages and 289 s at 5,000.

| 2026-12-25, Windows, i7-12700 (20 threads), release | 2,000 pages | 5,000 pages |
| --- | --- | --- |
| Whole run (`-- 2000`, `-- 5000`), with the cases before the projects | 16 min | 22 min |
| Peak working set | 1.0 GB | 2.4 GB |
| Open (JSON and analysis) / folder from the cache / page shown | 1.1 to 1.7 s / 172 to 175 ms / 265 to 311 ms | 3.7 to 4.2 s / 330 to 412 ms / 400 to 499 ms |
| Open folder from the files / save, cache written | 3.5 to 10.3 s / 4.9 to 11.0 s | 8.6 to 15.4 s / 18.5 to 69.3 s |
| Edit + analysis refresh / edit frame, analysis on the worker | 250 to 292 ms / 45 to 116 ms | 2.8 to 3.3 s / 118 ms |
| Page drawn / switched | 66 to 69 ms / 74 to 75 ms | 292 ms / 294 ms |
| Full checks / the analysis of the open with every check and report | 38.6 s / 36 s | 242 s / 289 s |

Over their limit at 5,000 pages: the page drawn (limit 100 ms) and switched (250 ms) and the full checks (120 s).
Both still grow faster than the project, for one cause of the benchmark projects: an interruption point names every
point of its name, and the copies keep the names, so each one's cross reference has an entry for every copy
(`interruption_xref`); the readability check draws every page with them (31 s of the checks at 2,000 pages). Since
these times the references of a point look up the frame of the pages and the names once for all of them, and the
places of their links are measured in one pass over the text instead of from its start for each (`Draw::measure_to`):
on 2026-12-28 (release, no other build running) the page of the 2,000-page project took 14.9 to 16.4 ms to draw after
an edit, 53.9 to 55.1 ms without the parts of #2342; 5,000 pages were not timed again. The first page drawn after an
edit read the cable cores of all wires out of all connections; since then they stay with the connections, which most
edits leave as they are: 13.1 to 13.4 ms before and 4.3 to 4.9 ms on 2026-12-29, timed together with other branches of
#2342 and a newer master. The
terminal diagram and terminal strip overview reports and the inspection reports grow about with the square of the
pages too (12 s, 9 s and 4 s at 2,000 pages). The nightly run skips no case: by these times both sizes should fit
a runner of CI (4 cores, 16 GB), which no run has confirmed yet.

The goal of phase 2, the page and four open reports (device list, bill of materials, terminal diagram, connection
list) up to date after an edit, was measured on 2026-12-28 (Windows, release, nothing else running; `-- goal`). This is
another state of the program than that of the times above, so compare only the two columns with each other. "After" has
all changes of issue #2342 together: the terminal diagram, the strips and the feeds read the project once, both netlists
are shared instead of copied, and the cross references of interruption points are cheaper to draw. It was joined with
other pull requests that waited for their merge. The steps are timed one after the other on one thread, so they do not
add up to the first two rows.

| 2026-12-28 | 500 pages, before | after | 2,000 pages, before | after |
| --- | --- | --- | --- | --- |
| Symbol moved: page and reports up to date | 581 ms | 169 ms | 9,360 ms | 1,262 ms |
| Device retagged: page and reports up to date | 610 ms | 202 ms | 9,572 ms | 1,474 ms |
| Steps of the move: analysis | 29 ms | 26 ms | 206 ms | 154 ms |
| Device list | 36 ms | 36 ms | 494 ms | 512 ms |
| Bill of materials | 36 ms | 36 ms | 270 ms | 213 ms |
| Terminal diagram | 361 ms | 20 ms | 8,488 ms | 126 ms |
| Connection list | 9 ms | 9 ms | 48 ms | 49 ms |
| Page drawn | 5.2 ms | 2.6 ms | 54 ms | 16 ms |

The target of 100 ms is still missed at both sizes. The device list is now the largest step at 2,000 pages; it takes 14
times as long for 4 times the pages. It looked for every device without data on the pages up to its first symbol, for
property columns the project did not have, and sorted the tags four times. Since these times it does neither, and the
natural order of texts (`natural_cmp`), by which the bill of materials sorts too, copies nothing. On 2026-12-29 they took
14 and 69 ms at 2,000 pages after a retag, in the later state of the program described below.

A move is mostly not shown by these four reports: they name the page, the column and the row of a symbol. They declare the
areas `PagesRead` and `IndexRead` instead of `Pages` and `Index` (`report_queries.rs`). A symbol moved with its wires, or one
without wires, leaves these areas as they are while it stays at its page reference, in the same boxes and regions, and
everything on the page touches what it touched before. Then none of the four is made again. A property of devices with a
format counts every move, as a format can read more. The symbol moved in the table above had no wires. On 2026-12-29 at
2,000 pages none of the four was made again for a symbol moved with its wires, and asking for them took 0.8 ms together.

A tag is only a text on the wires. The panel queries (`analysis/queries.rs`) read the designations and the places of
the wire ends 32 pages at a time, so a retagged symbol runs the pages it is on and the line-up it is wired in. Without
wires it changes neither the wiring nor the wire ends; with wires their lists are joined again from the texts of the
other pages. An enclosure is weighed again only when a page with one of its devices changes. Before, the steps `Wiring`
and `Ducts` took 66 and 54 ms for a retag at 2,000 pages, against 4 and 3 ms for a move. On 2026-12-29 they took 2.6 and
0.5 ms for a retag and at most 0.1 and 0.5 ms for a move, timed together with other branches of #2342 and a newer master.

The page does not wait for the four reports: their tables are made after the analysis is shown (`session/tables.rs`), and the
checks start after the last of them, as they read everything and took the threads and the memory from the tables. They wait for 2 seconds at most (`TABLES_FIRST`),
since a report of an external program may hang for minutes. Where no
table changes, as after most moves, the tables come with the analysis: it is not copied for them, and the checks start at once.

This was timed on 2026-12-29 at 2,000 pages (`-- goal`), together with four more branches of issue #2342 (netlists,
connections, wiring and ducts, copy of the queries) and a newer master. "Before" is a joint state of the evening before
without the five. No branch was timed alone, so the difference belongs to all of them, to master and to the state of the
computer: the four reports, whose computing none of the five changes, took 0 to 11 % less time in the second run.

| 2,000 pages | before: page and reports | after: page | after: reports too |
| --- | --- | --- | --- |
| Symbol without wires moved | 169 ms | 33 ms | 36 ms |
| Symbol moved with its wires | 131 ms | 47 ms | 47 ms |
| Device retagged | 637 ms | 42 ms | 248 ms |

The page meets the target of 100 ms, the four reports after a retag do not: making them takes 151 ms on several threads.

The kept 3D routing was refused after a retag, because the project has a new device name: the routes were searched again
beside the window, and then the analysis and the reports were made a second time. Now only the names and the data of devices
the router looks up count (`reads_alike` in `routing3d.rs`): those of the panel layout, of the fluid groups and links, and
at the ends of the routes. The terminals of a strip across busbars are solids for the router, so they are compared too
(`strips_on_bars`). The device list keeps its rows by device and makes those of the devices an edit can have changed
(`reports/device_list.rs`); a project with property columns for devices has it made in full. The bill of materials takes the
wire ends of the analysis and counts the marker material without making the markers. It is still made as a whole. Not timed yet.

How the canvas meets them, as in a CAD program:

- A retained GPU scene with instanced symbols and a glyph atlas, so a frame redraws only what changed.
- An R-tree per page for selection and object snaps: endpoint, midpoint, intersection, perpendicular, tangent and
  centre.
- Window and crossing selection, grips and dynamic input; a keyboard command line with aliases beside the ribbon.
- In 3D: picking through a bounding volume tree, culling, level of detail, instancing, section views and mates.
