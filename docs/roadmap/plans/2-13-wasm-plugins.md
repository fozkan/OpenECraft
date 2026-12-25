# Plan 2.13: Analyses and plugins as incremental queries in sandboxed WASM

Roadmap item [2.13](../phase-2-object-model.md#2-13) (M, needs 2.4 and 2.12), tier 2 of
[ADR 0018](../../adr/0018-extensions-and-code-mode.md) (proposed), architecture
[automation.md](../../architecture/automation.md#extension-tiers) and [queries.md](../../architecture/queries.md).
Issue #1598, Computer D. Cited code is `master` at `fbac5b05c`.

## Done-when

A WASM plugin runs as an incremental query, cannot reach files or network, and a test shows the sandbox refusing both.

## What exists today

- **The query engine** (`openecraft-query`) records reads, stops at equal results and can be cancelled.
- **Checks, reports and report steps are queries already** when they declare what they read: `CheckQueries`
  (`openecraft-core/src/ext/queries.rs`) and `ReportDb` (`report_queries.rs`) run them again only after a change of one
  of their `Area`s, the language or the function itself. An entry without `reads` runs after every change.
- **External plugins** (`openecraft-api/src/external.rs`) are JSON requests and answers over a `Transport`, a function
  from request to answer. Every extension point is built on it. The only transport is a process per request
  (`process`). A `check`, `report` or `report_step` with `reads` (`layout`, `parts`, `pages`, `rest`) gets the project
  with only those parts and is such a query.
- **Limits:** a process has 5 minutes (an event 30 seconds, a `before_removal` check 2 seconds) and the rights of the user. Nothing passes a cancel on to it.
- **The browser** has no external plugins: they need processes and a folder. Its worker checks with the built-in plugins
  only (`openecraft-session/src/worker.rs`) and refuses a project whose editor has other checks.
- **Code mode** (`openecraft-codemode`) runs JavaScript in Boa, for programs written on the spot. It loads no module.

Missing: a sandbox that runs a WASM module, a way to load one, and the browser.

## Design decisions

| Question | Decision | Why |
| --- | --- | --- |
| Runtime | `wasmi` 2 (interpreter in pure Rust, MIT / Apache-2.0, Rust 1.86), the same on the desktop, the command line and in the browser, inside the editor's own module | See [Runtime](#runtime) |
| Interface | The JSON protocol of the external plugins, as a second `Transport` | One API for tiers 1 and 2; every extension point works at once and `docs/plugins.md` stays one document |
| Capabilities | Declared in `plugin.json`, enforced by what the host sends and accepts; the module gets no function of the host | What does not exist cannot be reached |
| Limits | Fuel (counted instructions) and memory, the same everywhere; no clock | A result kept by a query must not depend on the computer |
| Caching | The existing queries; `reads` is required of a WASM plugin | No second cache and no plugin that is asked after every change |
| State | A new instance per request | The answer depends on module and request alone |

### Runtime

| | Desktop | Browser | Budget | Against |
| --- | --- | --- | --- | --- |
| **`wasmi` 2.0.6** | Yes | Yes, compiled into the editor | Fuel, memory, stack; a call that ran out of fuel can go on, so it can be cancelled | Slower than compiled code |
| `wasmtime` 52.0.1 | Yes, fast | Not in a page | Fuel, epochs, memory | Needs Rust 1.98, CI has 1.97.0 (51.0.2 still builds with 1.97.0); a second runtime for the browser |
| WebAssembly of the browser | No | Yes, fast | None: an endless loop ends only with its worker | Synchronous compiling is limited on the page's thread; other limits than the desktop |
| `tinywasm` 0.12 beta | Yes | Yes | | A beta that needs Rust 1.100 |

#1128 named `wasmtime` on the desktop and the browser's WebAssembly on the web as an example. ADR 0018 leaves the runtime
open and rules out two engines for code mode; the same reasons hold here: one sandbox to review, and equal results.
The crate hides the runtime, so a faster one can replace it on the desktop.

Measured on 2026-12-23 with a prototype of PR 1 and a Rust module that parses the request with `serde_json` (Windows,
Rust 1.100.1, release, made-up project, shared computer):

| | |
| --- | --- |
| Opening a module of 88 KB | 3 ms |
| 8 MB of project (500 pages, 50,000 symbols) | 0.7 to 0.9 s, 4 to 8 billion fuel |
| 32 MB of project (2,000 pages, 200,000 symbols) | 2.3 to 2.7 s, 16 to 24 billion fuel, 256 to 512 MB of memory |
| An endless loop to the end of 50 billion fuel | 48 s |
| Size in the browser (profile `web`, before `wasm-opt`) | 2.2 MB, 0.35 MB compressed |

Settings that matter: modules are compiled as a whole when opened (`CompilationMode::Eager`: compiled at the first call,
a function costs that request fuel the next one keeps), NaNs are canonical (feature `deterministic`), and
`EnforcedLimits::strict` bounds what compiling may cost.

### Interface

A plugin folder has a `plugin.json` with `wasm` instead of `run`:

```json
{ "id": "my_plugin", "name": "My plugin", "version": "1.0", "api": 2,
  "wasm": "my_plugin.wasm", "capabilities": ["read_project"] }
```

The module (core WebAssembly, for example Rust for `wasm32-unknown-unknown`) exports `memory`,
`oec_alloc(len) -> address` for the request and `oec_request(address, len) -> i64`, which gives the address of the answer
in the upper and its length in the lower 32 bits. Request and answer are the JSON objects of `docs/plugins.md`. The
component model (WIT) is left out: `wasmi` does not run components, and it would be a second description of the protocol.

Not for WASM plugins: PLC gateways (programs that keep running) and `interval` of events (a thread that waits). A plugin
that describes one is refused.

### Capabilities

| Name | Without it |
| --- | --- |
| `read_project` | Requests carry no `project`; describing an entry that needs one refuses the plugin |
| `edit_project` | A `project` in the answer of a command and the `commands` of an event are an error; describing a command with an effect or an event with `edits` refuses the plugin |

- The file of an importer is the one the user picked, and an export goes where the user says: neither needs a capability.
- **Files, network, clock and random numbers have no capability.** A module that imports anything, WASI included, is
  refused when it is opened, with the names it asked for. A later capability with a function of the host would be the
  only import let through.
- An unknown capability refuses the plugin: a later version of the host has it.
- The rights of the user hold as for every plugin command. The question before the first load is item 2.52 and shows
  these names.

### Limits

| | Limit | When reached |
| --- | --- | --- |
| Module | 16 MiB | Refused when opened |
| Memory of an instance, request and answer included | 3 GiB | The request fails and says so |
| Fuel of a request | 250 billion, about 4 minutes of an endless loop on the desktop (a process has 5) | The same |
| Fuel of an `event` or `events` request | 30 billion, for the 30 s of a process | The same |
| Fuel of a `before_removal` request | 20 billion, and the 2 s of a process: the user waits for it | The same as for a process that takes too long |
| Cancel | Asked every 10 million fuel, about 10 ms | The request ends, nothing is kept |

Measured on 2026-12-24 with the sample of PR 2, which reads the request with `serde_json`, on the projects of the nightly
benchmark (`bench_project`) with 200 drawn lines on every page (Windows, release, shared computer):

| Pages | Read | Request | Fuel | Memory | Time |
| --- | --- | --- | --- | --- | --- |
| 500 | `pages` without drawings | 3 MB | 2.4 billion | 38 MB | 0.3 s |
| 500 | `pages` with drawings | 14 MB | 10.8 billion | 189 MB | 1.3 s |
| 2,000 | `pages` without drawings | 13 MB | 9.7 billion | 150 MB | 1.2 s |
| 2,000 | `pages` with drawings | 55 MB | 43 billion | 754 MB | 5.0 s |
| 5,000 | `pages` without drawings | 32 MB | 24 billion | 376 MB | 3.0 s |
| 5,000 | `pages` with drawings | 137 MB | 108 billion | 1,884 MB | 11.9 s |
| 5,000 | everything | 142 MB | 112 billion | 1,959 MB | 12.0 s |

The limits leave about double the fuel and one and a half times the memory of the largest one. 2 billion for
`before_removal` would have ended a check of 500 pages after 0.3 s: reading takes about 9 billion a second, an endless loop
one, which the 2 seconds end.

One request of a plugin runs at a time, so checks that run in parallel do not multiply its memory. A failed check shows
the message "Check … failed" as today.

### Caching and invalidation

- A result is kept in the query of its check, report or step. It is computed again when a declared area, the language or
  the plugin changed: a plugin loaded again brings new functions, which are an input of the query.
- `reads` is required of every check, report and report step of a WASM plugin; without it the plugin is refused. The host
  sends only the declared parts, so a plugin cannot read more than it declared and a kept result is never out of date.
- **Failures.** A check that ran out of fuel is kept as a failure until its input changes. `ReportDb` asks a failed report
  again with every analysis, because a process may answer next time; a module cannot, so its transport keeps the last
  request that ran out of fuel or memory and answers it at once.
- A cancelled request is never kept.

### The web editor

Until PR 3 the web editor loads no plugins, as today, and the documentation says so. From PR 3 on it runs WASM plugins
with the same module, limits and results. The user picks the plugin as a file (`plugin.json` and module in a ZIP), since a
page has no plugin folder; it is kept in the browser's storage. Process plugins stay unavailable there and say why.

## Pull requests

1. **PR 1 (S). The sandbox.** Crate `openecraft-wasm` (`wasmi` only, no UI, no platform branches): `Sandbox::open` and
   `Sandbox::ask` with limits and cancel; the runtime recorded in ADR 0018. *Done when:* tests show a module answering a
   request, one that imports the file and one that imports the socket functions of WASI refused by name, an endless loop
   and a memory hog stopped, a cancelled request, no state left between requests, and the crate builds for
   `wasm32-unknown-unknown`.
2. **PR 2 (M). WASM plugins in the editor, the command line and MCP.** `wasm` and `capabilities` in `plugin.json`, the
   transport, required `reads`, cancel passed on from the check run, messages in four languages, `docs/plugins.md` with
   its translations, a sample plugin in Rust with its source. *Done when:* a check and a report of a WASM plugin loaded
   from a folder are kept after an edit of a part they do not read and computed again after one they read; a plugin that
   wants files or network is refused with a message that names them; one without `edit_project` changes nothing. This is
   the done-when of the item on the desktop.
3. **PR 3 (M). The web editor.** Loading from a file, keeping it, the modules handed to the worker of the page so that
   checks stay off its thread, a request ended by ending the worker. *Done when:* the plugin of PR 2 gives the same issues
   and tables through the worker as directly, in a test, and the size of the page is reported.
4. **PR 4 (M). Analyses.** `connections` and `nets` as names in `reads`, for WASM and process plugins: the results of the
   analysis are sent, so that a plugin does not derive them from the pages. *Done when:* a WASM check that reads
   `connections` only is not asked after a symbol was moved without changing a connection, and is after a wire was
   deleted.
5. **PR 5 (S, after 2.11, #1574). Kept across sessions.** The results of WASM checks in the results cache, with the hash
   of the module and the declared parts in the key. *Done when:* a reopened project asks the plugin nothing, and a changed
   module makes the results out of date.

PR 2 needs PR 1; PR 3, 4 and 5 need PR 2 and nothing of each other.

## Risks

- **Speed.** Most of the time goes into reading JSON, about 0.1 s per MB. Declared `reads` and `"graphics": false` keep
  requests small. PR 2 measures the generated 2,000-page project; if that is too slow, the desktop can get a compiled
  runtime behind `Sandbox`, with fuel counted differently.
- **Fuel is part of the runtime.** A new version of `wasmi` may count differently, so a request near the limit may pass in
  one release and fail in the next.
- **Larger projects may not fit.** 5,000 pages, the largest of the nightly benchmark (D-R8), fit with all drawings. Beyond
  about 7,500 of them the memory ends; the message then names the limit and `reads` and `"graphics": false`.
- **Large plugins.** `EnforcedLimits::strict` allows 10,000 functions and 32 parameters. Languages that bring a runtime of
  their own (Go, C#) may not fit.
- **Browser memory.** The page has 4 GB for everything; PR 3 decides whether the worker needs a lower limit for all.

## Decided by the maintainer (2026-12-24)

- One interpreter, `wasmi`, everywhere, instead of `wasmtime` on the desktop as #1128 sketched: results and limits are the
  same on the desktop and in the browser.
- `reads` is required of WASM plugins, not only recommended: a kept result is never out of date.
