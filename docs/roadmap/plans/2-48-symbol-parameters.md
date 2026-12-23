# Plan 2.48: Symbols draw by parameters

Roadmap item [2.48](../phase-2-object-model.md#2-48) (size M, needs 2.7 and 3.4, both built). Issue #1442. Decision:
[ADR 0017](../../adr/0017-macros-as-component-classes.md), points 5, 6, 8 and 9, accepted 2026-12-22. It is the first step of
[2.49](../phase-2-object-model.md#2-49), macros with parameters. Cited code is `master` at `971c3a2d4`.

Written by lane A.

## Done-when

1. One socket outlet symbol draws single to quadruple, each with and without USB and with and without IP44, from its inputs.
2. A connection point shown by a condition appears and disappears with its value. The points that stay keep their numbers,
   designations and wires; a point with a wire is not removed, and the message names the wire.
3. The symbol editor edits inputs and conditions and previews any combination.
4. A check reports a placed symbol that does not supply an input.
5. Every change is a command, the same in the editor, the command line and MCP.
6. A project without such symbols opens, analyses, draws and saves as fast as before, and its files stay byte for byte.

## What exists today

- **Symbols.** `UserSymbol` (`crates/openecraft-model/src/model/symlib.rs`) is what a file holds, for the project's symbols
  and for the shipped ones (3.32): `prims`, `pins`, and data by pin index (`fluid_ports`, `pin_directions`,
  `pin_label_sides`, `bridges`, `plc_channels`). `symlib::to_def` turns it into the `SymbolDef` that drawing, netlist,
  checks, reports and exports read.
- **Resolution.** A placed `SymbolInst` holds the key of its symbol in `sym`. About a hundred files ask
  `Project::symbol(&s.sym)` or `Symbols::get`. The table is kept in `SymbolCache` until the list of symbols changes.
- **Precedent.** A symbol drawn larger or smaller carries its factor in the key (`user:ema:x@0.5`, `symlib::scaled_key`).
  The table makes the scaled definition when it is first asked for and keeps it. No caller had to change.
- **Connection points** have stable numbers (2.43, `points.rs`): `point_ids`, values by number, and `fit_points_to` for a
  library symbol that gained or lost pins. `ops::replace_symbol` and `ops::set_symbol_scale` move the wire ends with the
  points (`follow_points`).
- **Format language** (2.7): `format_lang::{parse, compile, evaluate}` in `openecraft-base`, with the trait `Resolve` for
  names and a step budget.

## Decisions

Lane A's, open to change.

1. **Inputs are a list on the symbol.** `UserSymbol::inputs`, left out of the file when empty:

   ```json
   "inputs": [
     {"name": "outlets", "kind": "number", "default": "1", "values": ["1", "2", "3", "4"]},
     {"name": "usb", "kind": "bool", "default": "false"}
   ]
   ```

   A name is a word of the format language that is no keyword (`outlets`, `ip44`). The kinds are `bool`, `number` (also
   with a unit, `16 A`) and `text`; `values` makes a choice list. These are the parameter types of
   [configuration.md](../../architecture/configuration.md) a drawing can use; a reference to a part or a macro is none.
   `default` may be missing: then whoever places the symbol has to supply the value (decision 8).
2. **A condition stands at its element.** A connection point gets the field `when`; a line, text or other graphic is wrapped:

   ```json
   {"When": {"when": "outlets >= 2", "draw": {"Line": {"a": {"x": -2, "y": 0}, "b": {"x": 2, "y": 0}, "dashed": false}}}}
   ```

   The wrapper is a variant `Prim::When`, so a condition moves, copies and is deleted with its graphic, and a diff shows it
   where it applies. A map from index to condition would go wrong with every graphic inserted before it.
3. **Files without inputs do not change.** All fields are left out when empty. A project whose symbols have inputs or
   conditions is written in format 2026.12.21 (`Project::holds_newest`), which is not released yet: 0.1.7 cannot read the
   wrapper and refuses the file with its message to update. No new format is needed.
4. **A placed symbol carries its values in its key,** as it does its scale: `user:socket?outlets=3&usb=true@0.5`. The key is
   canonical: names sorted, only the values given, and `% & = ? @` and spaces
   written as `%xx`. Reasons:
   - every caller that resolves `s.sym` gets the right drawing and the right connection points without a change; a field
     beside the key would give every caller that forgets it the wrong points;
   - copy, paste, macros, merge, undo, the journal and the clipboard carry it already.

   `symlib::library_key` gives the key of the symbol without values and scale, `symlib::input_values` the values. **2.49 takes
   the values over** with these two functions: placing a macro makes `config_value` records from them, and the key becomes
   what the instance resolves to.
5. **Resolved once per combination.** `symlib::resolve_inputs(symbol, values)` evaluates the conditions and gives a plain
   symbol: only the elements that show, with every pin index moved to its new place (`bridges`, `fluid_ports`,
   `pin_directions`, `pin_label_sides`, `plc_channels`, pin fields of texts and attribute blocks). `to_def` follows. A key
   without values draws with the defaults and is in the table like every other symbol. A key with values is made when it is
   first asked for and kept until the symbols of the project change. Nothing is evaluated while drawing.
6. **A symbol without inputs costs nothing:** the lookup of its key is the same map access as today. The benchmark of the
   speed budgets ([speed.md](../../architecture/speed.md)) shows it.
7. **A condition that cannot be decided shows its element.** An unknown name, a missing value or an error never hides a
   connection point, so a typing mistake takes no wire away. The check reports it.
8. **The check `symbol_inputs`** reports, for a placed symbol, an input with neither a value nor a default, a value the input
   does not take, and a value for an input the symbol does not have; for a symbol of the project, a condition that does not
   parse, fails or reads a name that is no input.
9. **Changing values is one operation,** `ops::set_symbol_inputs`. Old and new connection points are matched by their place in
   the symbol before the conditions are applied, then by designation among those left: a contact pair drawn at two places
   by two conditions is one point that moves. Points that stay keep number, designation, placement, preset end and values;
   wires follow points that move.
10. **A wired connection point is not removed** (ADR point 9). Wired means that a wire ends at it, that it touches the connection
    point of another symbol, or that the netlist has a connection at it. The whole change is refused before anything is
    written: `Connection point 3 of -X1 has a wire: -X1:3 – -W2:1 (wire 17)`. Nothing is disconnected; undo is not needed.
    A change of the symbol itself in the symbol editor follows the rule for library symbols that lose pins today: the wire
    stays and its end is reported as open.
11. **Replacing a symbol** keeps the values of the inputs the new symbol has too, so that IEC and NFPA drawings of one device
    can be exchanged.
12. **Netlist, reports and exports** (SVG, PDF, DXF, DWG, Visio) read the resolved symbol and change nothing. Formats that
    export symbol definitions (KiCad, EPLAN) write one definition for each combination placed, since they know no
    conditions. Lists of the symbols used count by symbol, not by combination; the Insert center shows the symbol once.
    A legend that draws symbols draws one row for each combination, since each looks different.

## Pull requests

| PR | Content | Tests |
| --- | --- | --- |
| 1 | **Model.** `SymbolInput`, `UserPin::when`, `Prim::When`, `resolve_inputs`, the key with values, the table, the file format, paste, scale and copies that keep the values | All 16 socket outlets, graphics and points; every pin index moved; keys round trip with special characters; paste, rescale and copy keep the values; a file without inputs is unchanged; an undecided condition shows its element; the format is raised |
| 2 | **Commands and check.** `set_symbol_inputs` (values of a placed symbol, refused for a wired point), `define_symbol_inputs` (inputs and conditions of a library symbol), values in `replace_symbol`, the check `symbol_inputs` | A point appears and disappears; exchanged points keep their own numbers and wires; the refusal names the wire and changes nothing; the check reports each case; the commands run through `Plugins`; rights on locked pages |
| 3 | **Editor.** Symbol editor: a list of inputs, a condition for the selected elements, a preview of any combination with the hidden elements faint; Properties: the values as fields | The panes with the test kit; hidden elements stay selectable; copy and paste keep conditions |
| 4 | **Shipped socket outlet and exports.** `inst_socket_outlet` in `library/iec/` with `outlets`, `usb` and `ip44`; values on shipped symbols; one definition for each combination in KiCad and EPLAN exports; the documentation in four languages | The shipped symbol draws every combination; an export with two combinations has both |

PR 2 stands on PR 1; 3 and 4 stand on PR 2.

## Assumptions

Each is a choice the owner can overturn.

- **Values in the key** (decision 4) until 2.49 makes instances. Example: a triple outlet with USB is saved as
  `"sym": "user:socket?outlets=3&usb=true"`. The alternative is a field of its own on the placed symbol, with every caller changed.
- **A missing input shows everything that depends on it** (decision 7). Example: `usb` without a value draws the USB mark, and
  the check says so. The alternative hides it.
- **An input with a default is supplied.** Example: `outlets` with the default 1 gives a single outlet and no message.
- **The four existing socket outlet symbols stay** (`inst_socket`, `_2`, `_3`, `_ip44`); the new one stands beside them. Replacing
  them would change projects saved before.
- **Text by parameter** (a text that shows the value of an input) is not part of this item; a text can have a condition.

## Left out

- Macros that bind parameters to inputs, combinations and presets (2.49).
- A command that disconnects the wires of a removed point and goes on (ADR point 9: later).
- Conditions on imported EPLAN symbols: EPLAN symbols have none.
