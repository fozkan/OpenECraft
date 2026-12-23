# ADR 0010: Configuration layer in scope

| | |
| --- | --- |
| **Status** | Accepted 2026-11-30 |
| **Roadmap item** | [D-AG06](../roadmap/decisions.md#d-ag06) (gap [AG-06](../architecture/coverage.md#ag-06-rule-based-configuration-component-classes-instances-generation-adr)) |

## Context

The need: a modular system of component classes with parameters, inheritance, extension points and formula-driven
enablement that generates schematic, panel, text and PLC documents from one configuration, run as jobs by workers
(coverage rows E-28-001, E-28-003, E-28-006, E-28-017, E-28-052, E-28-059, E-20-058, E-20-065, see
[28-engineering-configuration.md](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md)). Today
`crates/openecraft-core/src/config.rs` is a project configurator: options and generation rules that insert page macros;
generating replaces the pages generated before. That is the "thin" end: there are no component classes, no inheritance and
no rule for regenerating without losing hand edits. The gap listed three options: no layer, a thin layer with provenance
only, or a full layer.

## Decision

A rule-based configuration layer is in scope and is fully integrated into OpenECraft, in Rust on the same engine, not an
external tool.

- It has component classes, parameters, rules and generation, with the classes as a library kind
  ([ADR 0006](0006-standards-as-library-items.md)).
- Rules and enablement use the format language ([ADR 0007](0007-format-language.md)); parameters are properties of the
  schema registry ([ADR 0005](0005-schema-registry.md)).
- Generation produces ordinary typed operations ([ADR 0002](0002-operations-write-path.md)) in a batch. Every generated
  object records its **provenance**: the generator, its inputs and the operation batch, so a regeneration replaces exactly
  those objects and keeps hand edits to everything else.
- Heavy generation runs as a job off the UI thread and, in an enterprise setup, on workers
  ([ADR 0004](0004-incremental-analysis.md)). The editor, command line and MCP all reach it through the plugin registry.
- The design of the class model, the storage of provenance and the editor are a new architecture file, written before the
  first implementation item; the roadmap phase that builds it is in [docs/roadmap](../roadmap/README.md).

## Consequences

- Positive: generation of whole projects from a configuration, with regeneration that is safe for hand edits; a clear
  place for the existing options and generation rules to grow.
- Negative: the largest scope decision of the roadmap; a class model, an editor and a job path to build and test; the
  provenance field must be a property of the made objects' records early, even before the layer exists (amended
  2026-12-03: a record property, not a field of the operations; [configuration.md](../architecture/configuration.md)).
- Rules out: ending at macros and options only, and a separate configuration product beside the editor.

## Alternatives considered

- **A. None.** Macros, options and formulas are the whole mechanism. Least work, but large generated projects stay
  manual.
- **B. Thin, with provenance only.** Cheap and keeps C open; rejected because the user wants the full layer integrated.
- **C as a separate application.** Can ship alone, but duplicates the engine and splits data and users.

## Links

- [coverage.md AG-06](../architecture/coverage.md#ag-06-rule-based-configuration-component-classes-instances-generation-adr), [operations.md](../architecture/operations.md#operations-and-history)
- [Decision D-AG06](../roadmap/decisions.md#d-ag06), related [D-AG05](../roadmap/decisions.md#d-ag05) (options, decided 2026-12-22)
- Related: [ADR 0002](0002-operations-write-path.md), [ADR 0007](0007-format-language.md)
