# Configuration

Rule-based configuration: component classes, configuration instances and generation, on the same engine as the editor.

Resolves [AG-06](coverage.md#ag-06-rule-based-configuration-component-classes-instances-generation-adr). Decision
[D-AG06](../roadmap/decisions.md#d-ag06): a rule-based configuration layer like EPLAN Engineering Configuration is fully
in scope, integrated in OpenECraft, in Rust on the same engine. This is option C of the gap, with the provenance rule of
option B as its base.

**In short:** an engineer builds a *modular system* once, as library items: component classes with parameters, rules and
outputs. A project holds *configuration instances* (a class plus parameter values). Generating a configuration is one
operation batch that makes schematic pages, macros, 3D layouts, text and PLC data. Everything it makes records where it
came from, so a regeneration replaces exactly those objects and leaves hand edits elsewhere alone.

## What EPLAN does, in the rows this design follows

| Need | Rows |
| --- | --- |
| Configure machines from reusable functional units; all order documents derive from one configuration | [E-28-001](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md), [E-28-052](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md) |
| Classes, instances, inheritance; parameters and methods as the rules of a component | [E-28-006](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md), [E-28-007](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md) |
| Interfaces and extension points | [E-28-008](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md) |
| A Boolean enabler (disabler) decides whether a component is used; unused components are switched off, not deleted | [E-28-009](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md), [E-28-059](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md) |
| A built-in formula language | [E-28-010](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md) |
| Four ways to configure: drag and drop, Form-UI, diagram, partial automation | [E-28-004](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md) |
| Four libraries: architecture, mechatronic, discipline (ECAD, ECAD3D, TEXT) | [E-28-003](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md) |
| Schematic, 3D layout, text and PLC outputs | [E-28-029](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md), [E-28-030](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md), [E-28-031](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md), [E-28-034](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md), [E-28-037](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md), [E-28-038](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md), [E-28-011](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md) |
| Plug and socket matching | [E-28-012](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md) |
| Data sources and project creation from imported data | [E-28-020](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md), [E-28-041](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md), [E-28-043](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md) |
| Long runs by a job server and workers | [E-28-017](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md), [E-28-018](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md) |
| Scripts as methods; form-based input | [E-28-040](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md), [E-28-375](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md) |
| Models merged between teams | [E-28-013](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md) |

Where OpenECraft differs: EPLAN's model lives in a separate Eclipse workbench with its own file formats and its own
languages (a formula language, BeanShell scripts, a text generator language, Form-UI XML). OpenECraft keeps the model as
library items beside the other library items, reuses the format language of [properties.md](properties.md), and shows
the editor as a pane of the one editor.

## What exists today

`crates/openecraft-core/src/config.rs` holds a project configurator: named options (for example `STARTER` = DOL or
star-delta) and rules that insert page macros, in a variant and with placeholder values, when a condition holds.
Generating replaces the pages generated before. The new design generalises it: options become parameters of an
instance, rules become the rule language below, and "pages generated before" becomes the provenance rule. The current
`Configuration`, `ConfigOption` and `Rule` types migrate by an upgrade step ([versions.md](versions.md)) into a single
class with one instance in the project.

## Model

Two kinds of records, one in the library and one in the project.

### Component classes (library kind `component_class`)

A class is one JSON library item ([storage.md](storage.md#storage)), like a macro or a symbol. Its parts:

| Part | Holds |
| --- | --- |
| `class` | ID, name, `extends` (zero or one superclass ID), `abstract` flag, description (multilingual) |
| `parameters` | ID, name, type, default, allowed values or range, unit, `visible` and `editable` rules, `interface` memberships. Types: text, number with unit, Boolean, choice list, list of values, reference to a part, reference to a class |
| `interfaces` | Name and the parameters a class must provide; a class may implement several; filtering by interface selects every class that provides them ([E-28-008](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md)) |
| `enable` | One Boolean expression: is this component used in the configuration ([E-28-059](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md)) |
| `children` | Components of the class: a class reference, a count expression, parameter bindings (child parameter = expression over parent parameters), an `enable` expression, a sort key |
| `slots` | Extension points: named places where other classes implementing an interface may be added by a configuration |
| `outputs` | What generation makes (next section) |
| `checks` | Findings the configuration reports, in the [finding form](queries.md#checks) |

Inheritance is single and resolved by a query (`resolved_class(id)`), so a subclass changes only what it overrides and
a change of the superclass reaches every subclass. The model is acyclic: a class may not contain itself directly or
through children (rejected on save).

Library rules of [storage.md](storage.md#storage) apply: the project keeps a copy of each item it uses, and a newer
library copy is offered with a diff (compared by hash and history).

### Configuration instances (project records)

| Record kind | Fields |
| --- | --- |
| `config_instance` | ID, class ID and version, name, structure identifiers (where it lands in the project), `state` (`current`, `outdated`, `generated`) |
| `config_value` | Instance ID, parameter ID, value, `source` (`user`, `default`, `rule`, `data_source`) |
| `config_pin` | Instance ID, child slot path, enabled flag; one record per component a person switched on or off by hand |
| `config_generation` | ID, instance ID, batch ID (the operation batch), inputs hash, summary; author and time come from the history entry of the batch |

The tree of components the rules resolve is a derived query over the class, the values and the pins, never stored; a
switched-off component is in it with `enabled = false` and is skipped by generation and by formulas
([E-28-009](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md)). Only the pins a person sets are stored (`config_pin`).
A regeneration tells what changed from the provenance of the objects the last generation made, not from a stored
tree.

Values with `source = user` survive a re-resolution; values with `source = rule` are recomputed. This is the same split
the properties use between a typed value and a format ([properties.md](properties.md#block-properties-and-formats)).

## The rule language

The rule language is the format language of [properties.md](properties.md#block-properties-and-formats): one expression
language for block properties, checks, reports and configuration. A rule is an expression and nothing more.

- **Reused as is:** `if`, `match`, `let`, text and number functions, `sum`, `join`, `coalesce`, unit arithmetic, path
  reads such as `self.part.rated_current`, plugin functions, and the address functions of
  [properties.md](properties.md#address-functions) (which cover the PLC address methods of
  [E-28-362](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md)).
- **Added for configuration (a new scope, not a new language):**
  - `param(name)` and `parent.param(name)`: a parameter of this instance or of the instance above it.
  - `children(class_or_interface)`, `siblings()`, `root()`: navigation of the component tree (the role of the two
    navigation method families of EPLAN, [E-28-010](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md) points to them).
  - `count(children(...))`, `index()`: loops by expression, so a rule can number repeated components.
  - `data(source, key)`: a read from a data source (below).
  - `project.option(name)`: a project option, so a configuration can follow an option and the other way round.
- **Pure.** A rule reads and returns a value; it changes nothing. Generation, not a rule, makes objects. Rules are
  incremental queries ([queries.md](queries.md#evaluating-block-properties)): changing one parameter re-evaluates only
  the rules that read it.
- **Errors** are values with a message and a position, shown in the editor, and a component whose rule fails is
  reported by a check and not generated.
- **Scripts.** A rule that needs more than expressions is a plugin function ([queries.md](queries.md#computation-and-extensibility))
  written in Rust or in a script language a plugin provides. There is no second built-in language.

Open point: how much of the EPLAN formula reference (collection, list and map methods, E-28-306 to E-28-341 in the
reference) the format language already has is not checked here; the gap list belongs in
[properties.md](properties.md#formula-additions) and is a task of the first phase of this item.

## Outputs and generation

An output is a recipe on a class: it names an operation or a template and the expressions that fill it. Output kinds:

| Output | Result in the project | EPLAN rows |
| --- | --- | --- |
| `schematic` | A page or fragment from a page macro, or a window macro placed with a value set, under the instance's structure identifiers; connections by plug and socket matching | [E-28-031](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md), [E-28-033](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md), [E-28-034](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md), [E-28-012](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md) |
| `layout` | Parts placed in a 3D layout space by mounting surface, handle and mate or by coordinate ([layout-3d.md](layout-3d.md)) | [E-28-037](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md), [E-28-038](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md) |
| `devices` | Devices, parts and function templates, with names from the numbering schemes | [E-28-011](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md) |
| `plc` | PLC structure and addresses ([domain-model.md](domain-model.md#plc-structure)); the address functions calculate them | [E-28-011](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md) |
| `text` | A text, HTML or XML file from a template with control structures, formulas and replace parameters | [E-28-029](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md), [E-28-030](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md) |
| `report` | A [report block](queries.md#report-blocks) or a table | [E-28-052](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md) |
| `harness` | Harness units and their wires from the line kinds ([harness.md](harness.md)) | |

Every output is an ordinary operation of the project, not a private writer. The configuration layer adds no way to
change the project that the command line and MCP do not have. A text template is the exception in kind only: its target
is a file, so it is a job that writes a file and records its hash.

### Generation is one batch with provenance

Resolves the provenance rule of AG-06 option B.

1. **Resolve.** The engine evaluates the rules and builds the component tree (a derived query).
2. **Plan.** Generation compares the tree and the outputs with the objects the previous generation made and builds the
   list of operations: create, update, delete. With `dry_run` it stops here and shows the list
   ([automation.md](automation.md#agents-and-automation)).
3. **Apply.** The operations run as one [batch](operations.md#operations-and-history), one undo step. Recomputing and
   redrawing wait until the batch ends.
4. **Record.** A `config_generation` record stores the batch ID, the author and the inputs hash.

**Provenance.** Every object a generation makes carries a *provenance* field: generator (the instance ID and the output
ID), input hash (parameter values and class versions it read) and batch ID. The field is a property of the made
object's record, written by the operation that creates it like any property, so it travels with copy, move and merge
and operations need no field of their own. The query `made_by(instance, output)` is a lookup in an in-memory index
kept in the open cache ([storage.md](storage.md#storage)). It is the same field the generated report pages and
generated pages of [domain-model.md](domain-model.md#page-kinds) use; those two files name AG-06 for it.

**Regeneration rules.**

- Generated objects are replaced only if their provenance names this output. Objects without provenance are never
  touched, so a hand-drawn page beside generated ones stays.
- The plan matches by a *stable key* the output states (for example class path plus index), not by position, so a
  moved parameter does not recreate everything. The matching object keeps its ID, so references, numbers and data
  entered on it stay.
- A generated object a person edited is detected by comparing it with the object the last generation made (the stored
  inputs hash and the object's last change, taken from the history index). The plan lists such an object as a
  *conflict*, and the user decides: `keep` (the edit wins and the object leaves the generated set) or `replace`. A job
  never decides alone: it keeps the edit and lists the conflict for a person (decided 2026-12-03).
- A component that is switched off has its generated objects deleted by the plan, and they come back with the same
  keys when it is switched on. This is the opposite of the project options question
  ([D-AG05](../roadmap/decisions.md#d-ag05), open): a switched-off *option* keeps or moves the content of a macro, while
  a switched-off *component* is removed from the project and rebuilt on demand from the configuration, which is the
  source of truth. The two must not be mixed up; see the next section.

## Relation to macros and options

- **Macros are classes** (accepted in [ADR 0017](../adr/0017-macros-as-component-classes.md)). One kind covers the
  range: a macro with one symbol and no parameters is a plain symbol macro; a few parameters and a table of allowed
  combinations make a socket outlet macro (single to quadruple, USB, IP44); rules, children and generated
  pages make a motor starter, a loop or a bay. There are no window, symbol or page macros: what a macro holds (part of a
  page, one device, whole pages, a layout space) decides how it inserts. Users see the word *macro* only. Variants are values of a choice
  parameter, so their number has no limit; value sets become the combinations table; placeholders become parameter
  bindings. A placed macro is a configuration instance, so its values change after placing and its part, drawings and
  connection points follow in one batch. Children and connection points are keyed by slot path and designation, so a
  change keeps tags, wires and hand edits; removing a point that has a wire is refused.
- **Symbols draw by parameters** (same ADR). A symbol stays a drawing, not a class: it declares the parameter names it
  reads (its inputs), and any line, text or connection point may carry a condition over them (`usb`,
  `poles >= 3`). The macro that places it supplies the inputs; a check reports a missing one. One symbol serves every
  macro that supplies its inputs, and a change of standard swaps symbols under unchanged macros.
- **Project options** stay a project-wide set of switches for the variants of one project. A configuration may read an
  option (`project.option`) and a class may offer a parameter that sets one.
- **D-AG05 is open.** It decides where the content of a switched-off *option* stays. Configuration does not depend on
  its answer: a configuration deletes and regenerates by provenance whichever way options keep their content. If the
  user chooses A (content stays in place with its option, hidden), a configuration-made object may also carry an option
  and then follows that rule for the option only. The text is written so that either answer fits.
- **The current configurator** (`config.rs`) is the simplest case of this model: one class, options as parameters,
  rules that place macros. It keeps working through the upgrade above.

## Data sources and input

- **Data sources** are library items: a CSV file, an Excel file through a schema, a project exchange file, or a
  connection a plugin provides. A rule reads them with `data(source, key)`. Source and mapping are data, not code
  ([E-28-020](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md),
  [E-28-043](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md)). Reads are cached by the source's hash.
- **Create a project from data** is a command that reads a table, creates one instance per row of a class and
  generates them in one batch ([E-28-041](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md)). The foreign-ID mapping
  of [AG-22](coverage.md#ag-22-exchange-foreign-ids-import-mapping-external-editing-export-profiles) applies.
- **Form input.** A class may carry a form: a layout of its parameters in groups, with `visible` rules, validation and
  help text, drawn by the editor from the class (no second XML language to learn,
  [E-28-375](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md)). The same form is available to a web client and to an
  agent as a JSON schema of the parameters.

## Where it runs

- **Foreground.** A small configuration resolves and generates in the editor as a batch, with a progress bar and
  cancel. The UI thread only draws ([queries.md](queries.md#computation-and-extensibility)).
- **Jobs.** A large one runs as a job on a worker thread, or on a server worker in enterprise mode
  ([E-28-017](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md)). A job definition is a stored command with arguments,
  run by the command line, the MCP server or a schedule; the project server keeps the results, with a retention
  setting ([E-28-018](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md)).
- **Several people.** Two people generating the same instance is a conflict of the batch rules of
  [collaboration.md](collaboration.md); a generation takes the object locks of the instance and of every object it
  will change at once, as a bulk operation, or is refused ([ADR 0016](../adr/0016-object-locks.md)).

## The editing pane

A pane `Configuration` ([windows.md](windows.md)), a command of the shell like any other:

| Area | Content |
| --- | --- |
| Instance tree | The resolved components with enabled state and error marks; filter by class, interface or state |
| Parameter form | The class's form for the selected component; the source of each value is shown (user, default, rule, data) |
| Plan | The result of a dry run: objects to create, update, delete, and conflicts, each linking to the object |
| Generated objects | What an instance made, by output; open, select, or detach (remove its provenance, so it becomes ordinary) |

A second editor, the **class editor**, opens a class from the library: parameters, interfaces, children, rules with the
same expression editor and live evaluation as the format dialog, and a **test configuration** that resolves the class
with chosen values and shows the plan without a project. This covers the role of the EPLAN workbench views and test
configuring ([E-28-015](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md),
[E-28-016](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md)) without a separate application.

## Operations and commands

| Operation | Effect |
| --- | --- |
| `create_instance(class, name, structure)`, `delete_instance` | Edits instances; deleting asks what to do with the generated objects (keep detached, delete) |
| `set_config_value(instance, parameter, value)` | A user value; the instance becomes `outdated` |
| `pin_component(instance, child, enabled)` | A person's override of an enabler |
| `generate(instance, outputs?, dry_run?)` | The batch above |
| `detach(objects)` | Removes provenance |
| `update_class(instance)` | Takes a newer class version and shows the change |
| `import_instances(class, source, mapping)` | One instance per row |

Each is a command of a built-in plugin `configuration`, so the command line, MCP and the editor get it at once
([automation.md](automation.md#agents-and-automation)). The class kinds and output kinds are an extension point:
a plugin adds an output kind (for a PLC vendor, say) the way it adds a report.

## What is not carried over from EPLAN, and why

| EPLAN | Here |
| --- | --- |
| Eclipse workbench, perspectives, an own file format for models, EOX exchange | A pane and library items; the model is exchanged as JSON library items and merged by the library's rules |
| BeanShell and Java plug-ins, text generator language, Form-UI XML | The one expression language, plugin functions, a form drawn from the class |
| Macros as a separate, static kind with variants A to Z beside the classes | Macros are the classes; any number of variants, values changeable after placing ([ADR 0017](../adr/0017-macros-as-component-classes.md)) |
| Graph1D diagram input | Not planned; the form and a tree cover the input. A diagram input may come later as a plugin |
| A separate licence by module (BASIC, TEXT, Job Server) | One engine; which features a deployment enables is a settings question, not an architecture one |

## Open points

1. Provenance: decided 2026-12-03, a property of the made object's record (above), no field of the operations.
2. Conflict on a regenerated, hand-edited object: decided 2026-12-03, the user decides (above).
3. How much of the EPLAN formula reference the format language needs added; check against
   [properties.md](properties.md#formula-additions).
4. [D-AG05](../roadmap/decisions.md#d-ag05) is open for project options; this file does not depend on its answer. Its
   macro half is decided in [ADR 0017](../adr/0017-macros-as-component-classes.md).
5. Merging of two copies of one class edited by two teams ([E-28-013](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/28-engineering-configuration.md)
   gives no merge rules): treat as a normal library item merge until a case shows otherwise.
