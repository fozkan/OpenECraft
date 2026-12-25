# ADR 0018: Three extension tiers and code mode on the command registry

| | |
| --- | --- |
| **Status** | Accepted (2026-12-24) |
| **Roadmap item** | [2.50](../roadmap/phase-2-object-model.md#2-50) (#1068, #1128); [D-C3](../roadmap/decisions.md#d-c3) with [2.51](../roadmap/phase-2-object-model.md#2-51) and [2.52](../roadmap/phase-2-object-model.md#2-52) |

## Context

OpenECraft extensions are growing along three paths: external process plugins (`openecraft-api::external`), planned
WASM plugins (2.13) and code mode programs for agents (2.50). Today, agents can run many commands through MCP `batch`
(a static JSON list of steps) or CLI `run_script` (a multi-project headless runner over files on disk). Neither lets
a program inspect intermediate query results and branch in memory without round-tripping project data through an LLM.

Code mode must run identically in the editor, the command line, MCP and the browser (`wasm32-unknown-unknown`), where
the CI `web` job compiles with a pure Rust toolchain (`rust-toolchain` + `trunk`, no `clang` or `wasi-sdk`).

## Decision

Every extension tier calls the same command registry (`openecraft-api`): typed parameters, typed operations, undo and
per-command rights checks.

- **Three tiers on one API.**
  1. **Process plugins** (native desktop/CLI): company integrations needing files, network or OS tools; run with the
     user's OS rights.
  2. **WASM plugins** (desktop and browser, 2.13): distributable mods and report code steps; sandboxed with declared
     capabilities.
  3. **Code mode** (desktop, CLI, MCP and browser, 2.50): short JavaScript programs (`run_code`) that call registered
     commands as one dynamic batch with optional `dry_run`.
- **One WASM runtime for tier 2.** `crates/openecraft-wasm` runs a plugin module in `wasmi`, an interpreter in pure Rust, on the
  desktop and inside the editor's own module in the browser, so limits and results are the same everywhere. The module gets
  no function of the host: one that imports anything (files, network, clock) is refused. Fuel and memory are limited and a
  request can be cancelled. `wasmtime` does not run in a page and the browser's own WebAssembly has no limit of time
  ([plan 2.13](../roadmap/plans/2-13-wasm-plugins.md#runtime)).
- **Format language stays declarative** ([ADR 0007](0007-format-language.md)): formats and report definitions never
  embed inline JavaScript; a report needing code invokes a registered step of tier 1 or 2.
- **JavaScript engine behind `JsEngine` trait.** `crates/openecraft-codemode` abstracts the runtime behind a minimal
  ephemeral `JsEngine` trait (new runtime per call, dropped on exit). The initial implementation uses `boa_engine`
  (pure Rust, `default-features = false`, no `intl`):
  - Empirical Sprint 0 measurement (`rustc 1.98.0`, `wasm32-unknown-unknown`, `[profile.web]`): `rquickjs 0.9` fails to
    compile without `clang`; `boa_engine 0.21` compiles with pure Rust in 3.5 MB `.wasm` and enforces loop iteration,
    recursion and stack limits.
  - Because the runtime is hidden behind `JsEngine`, swapping to QuickJS-NG later requires no caller changes if CI adds
    a C/WASM cross-toolchain.
- **Synchronous, zero-capability JS surface.** Commands are exposed on a frozen `oec` object using their exact
  `snake_case` registry names (`oec.set_terminal({...})`), generated from `ToolInfo` / `openecraft_api::params` along
  with TypeScript signatures for `describe_tool`. No `fs`, network, timers, `eval`, or `async`/`Promise`.
- **Per-command rights and one dynamic batch.** Every call from JS passes through a single `CheckedBridge` enforcing
  `Offer::reaches` (`OPENECRAFT_MCP_TOOLS`), `OPENECRAFT_MCP_ROOT` (`confine_call`), editor `names_file` and
  `Mode::Ask`, plus anti-reentrancy (`run_code`, `batch`, `run_script`, `undo`, `redo` and meta-tools are forbidden
  inside code). Mutating calls run inside one `DynamicBatch` (1 undo step, 1 recompute, full rollback on error or
  refusal). `dry_run: true` computes a structured diff via `compare::changes::changes` and rolls back cleanly.
- **Role of `run_code`, single-tool MCP, `batch` and `run_script`.**
  - `run_code` is the primary path for AI agents working side-by-side on a project (multi-step edits, loops, bulk
    changes and read-then-branch workflows without passing project data through the model).
  - Single-tool MCP (`tools/call`) stays for external connectors, integrations and simple one-off actions.
  - `run_script` stays as the headless multi-project runner on disk (orthogonal to single-project `run_code`).
  - `batch` stays for external connectors or non-code MCP clients sending static step lists; it is not expanded further.

### What plugins get

Tiers 1 and 2 also get what a team needs to use them; a code mode program is shared as a stored script instead
([automation.md](../architecture/automation.md#distribution-rollout-trust-and-compatibility)):

- **Distribution** (2.51): install from a folder, a URL or a Git repository, with versions, an update check and
  uninstall.
- **Company rollout** (2.52): a plugin set at the company settings level that every workstation loads.
- **Trust** (2.52): before a plugin first loads, the editor shows its author and what it may do; the company set and
  plugins signed by a key the company trusts load without the question.
- **Compatibility** (2.51): `plugin.json` names the range of `API_VERSION` it supports; outside it the plugin is refused
  at load.

## Consequences

- Positive: one command registry and one security boundary across editor, CLI, MCP and browser; zero C toolchain
  burden in CI; 1,000-command loops run in memory as one undo step without flooding LLM context.
- Negative: `boa_engine` adds ~3.5 MB to the browser `.wasm` bundle, lacks a hard heap-byte allocator cap and counts
  loop iterations per call frame, with no limit inside native callbacks (`Array.prototype.forEach`, `sort`, regular
  expressions). The loop iteration, recursion, stack, host-call, log and output byte budgets bound ordinary programs,
  but a hostile one can still run for hours or exhaust memory.
- In the editor every `run_code` call waits for the user's approval, `dry_run` too, unless the user lets every change run
  without asking; an approval holds for that program alone. The commands in it then run without further questions, also
  one the user would be asked for as a single call (decided 2026-12-24). Commands of external plugins that change
  something are refused inside a program unless the user always allows them, since undo does not take back what they do
  outside the project. In Ask mode programs stay refused.
- In the desktop editor an approved program runs on a copy of the project on another thread, the status bar shows it with **Pause program** and **Stop program**, and what it changed becomes one undo step when it ends.
  Stop answers the agent at once and drops the copy; the thread ends at its next check (every 10,000 engine steps and
  every command call, but not inside a native callback without commands). The user goes on working meanwhile: edits
  made while the program ran are merged with its result as a branch is
  ([3.12](../roadmap/phase-3-project-file.md#3-12)). Where both changed the same value nothing of the program is
  applied, and the agent is told what clashed.
- Later ([5.19](../roadmap/phase-5-co-authoring.md#5-19)) a program works live on the open project as a co-author, which
  replaces the merge at the end.
- The web editor has no threads: an approved program runs in its window. The command line and its MCP server run it to
  its end or its limits; nothing cancels it there yet.
- Rules out: generic REST/OpenAPI wrappers inside JS, `async` event loops in the sandbox, and separate desktop vs
  browser JS engines.

## Alternatives considered

- **`rquickjs` (QuickJS-NG).** Smaller `.wasm` (~0.8 MB) and native `set_memory_limit`, but requires `clang` and C
  shims for `wasm32-unknown-unknown`, failing in pure-Rust CI. Kept as a drop-in future `JsEngine` backend.
- **Browser Web Worker native JS + native Rust engine.** Zero extra `.wasm` bytes, but splits semantics and security
  guarantees across two engines.
- **Rhai.** Pure Rust and small, but models generate JavaScript far more reliably than Rhai.

## Links

- [automation.md#code-mode](../architecture/automation.md#code-mode)
- [automation.md#extension-tiers](../architecture/automation.md#extension-tiers)
- [Roadmap 2.50](../roadmap/phase-2-object-model.md#2-50)
- Related: [ADR 0002](0002-operations-write-path.md), [ADR 0007](0007-format-language.md), issues #1068, #1128
