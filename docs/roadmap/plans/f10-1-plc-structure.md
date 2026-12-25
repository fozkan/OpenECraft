# Plan F10.1: PLC structure

Roadmap item [F10.1](../phase-4-parity/10-plc-bus.md#f10-1) (L, needs [2.30](../phase-2-object-model.md#2-30),
[2.19](../phase-2-object-model.md#2-19), [2.43](../phase-2-object-model.md#2-43),
[2.15](../phase-2-object-model.md#2-15)): configuration project, station, rack and CPU, head stations, card power
supply points, drive grouping, subdevices with their identification, rack table with ordering, and the property tabs
of box, structure data and subdevice. Reference rows E-10-002 to E-10-004, E-10-006 to E-10-008, E-10-034, E-10-035,
E-10-083, E-10-095, E-10-108, E-10-109, E-10-154, E-10-157 and E-10-175 of the
[EPLAN reference](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/10-plc-bus.md),
which cite the public EPLAN help only. Issue #1746. Cited code is `master` at `49c76aebe`.

Written by Computer C.

## Done-when

A project holds two configuration projects; a rack with a head station, three cards and a card with two subdevices
is edited in one table, reordered by manual order, and a card that is not a PLC device is refused.

## Where it stands

- **Stations, racks, cards** (plan [2.30](2-30-plc-structure.md), done): `Hardware::stations` with their `racks`,
  `PlcCard` by device with station and rack by hidden ID, slot as text, start bytes and address areas. Commands
  `set_station`, `set_rack`, `remove_rack`, `set_plc_card`; check `plc_hardware` (`plc_hw::problems`); the editor's
  PLC pane (`openecraft-panes` `app::plc_ui`) lists racks under their station.
- **No configuration project** (E-10-002): stations are the only grouping.
- **No CPU, no roles** (E-10-003, E-10-007, E-10-109): a station has a kind and the tag of its head device; a card
  has no CPU flag, no CPU identifier, no bus coupler, power supply or bus distribution role and no "placed on head
  station".
- **No subdevices** (E-10-034, E-10-035, E-10-157): `DeviceDescription` has no submodules, a card has no
  integrated modules.
- **No rack order** (E-10-083, E-10-095): modules are listed by rack and slot; nothing orders a rack by hand or
  numbers its slots.
- **Card supply points, drive grouping** (E-10-006, E-10-008, E-10-154): supply pins are pins of the device; no
  drive index on a function.
- **Property tabs** (E-10-108, E-10-109, E-10-175): the PLC pane edits station and card fields in its own table;
  the device properties have no tab of a PLC box, of its structure data or of its subdevices.
- **Manual order** (2.15) gives `sort_key::place`; **connection points** (2.43) give the stable point IDs a card
  supply point or a drive index is kept on.

## Design

1. **A configuration project is a row** (`Hardware::configurations`: ID, name, comment), and a station refers to it
   by hidden ID (`Station::configuration`, `configuration_id` in the file), as stations refer to their bus system
   (decision 1 of plan 2.30). A clip or another project takes it by name (`configuration`), resolved by
   `Hardware::resolve_own_names`; a copied station brings its configuration project along when the target lacks it
   (`transfer.rs`), a comparison maps it by name (`compare.rs`). Its name has no period (E-10-175).
2. **The structure data are fields of the card**, not of the station: `PlcCard::cpu`, `cpu_name`, `bus_coupler`,
   `power_supply`, `bus_distributor`, `on_head`. A head station is a card with the CPU or the bus coupler
   (`PlcCard::is_head`, E-10-109); the station keeps its head device tag for its ports. A CPU is told apart by
   configuration project, station and CPU name (E-10-003). The station ID of EPLAN is the station's name, the rack
   ID the rack's number: both exist.
3. **Subdevices are rows of their card** (`PlcCard::subdevices`, at most 12): index 1 to 12 (the number points will
   name them by), name, position, start bytes of inputs and outputs, data lengths in bits, safety source and target,
   PLC type designation and index in the device description file with its context prefix (`D/`, `R/`, `DAP/`,
   `M/`). The index is stored, not the place in the list, so a removed subdevice renumbers nothing.
4. **The rack table is the manual order of the cards of a rack** (2.15): `PlcCard::sort_key`, keyed cards first,
   the others by slot (`plc_hw::rack_cards`). `move_plc_card` changes one key (`sort_key::place`); `number_rack`
   numbers the slots in that order from a start by a step, for all or chosen cards (E-10-095).
5. **A card must be a PLC device**: `set_plc_card` refuses a tag that is neither a PLC box of the schematic nor a card
   configured already nor a device with a PLC part, placed or not (E-10-004).
6. **Card supply points and drives live on the function** (PR 2): a supply point of the card is a point with the
   group "card supply" (E-10-006, E-10-175: function definition groups), and a function holds up to 64 drive names
   with a device type (E-10-008, E-10-154), on the connection points of 2.43.

## File format

New optional fields only: `plc.configurations`, `Station.configuration_id`, `PlcCard.cpu`, `cpu_name`,
`bus_coupler`, `power_supply`, `bus_distributor`, `on_head`, `sort_key`, `subdevices`. An older file has none of
them and reads as before; no upgrade step and no converter are needed. Following
[versions.md](../../architecture/versions.md) they belong to the unreleased format 2026.12.24 (no new format, as
2.30 PR 3 did for 2026.12.21), whose row names them; 0.1.7 would drop them on a save, which it does for every
2026.12.24 file already. Configuration projects without ID (written by hand, by a script) get one on load
(`Project::upgrade_plc_ids`).

## Pull requests

### PR 1: Model, commands, checks (M)

- The rows and fields of design 1 to 4, `Hardware::configuration`, `station_configuration`, the ID upgrade,
  `transfer.rs`, `compare.rs`, `identity.rs`.
- Commands of the plugin `plc`: `set_configuration_project` (new, rename, comment, remove), `set_station
  configuration`, `set_plc_card` with `cpu`, `cpu_name`, `bus_coupler`, `power_supply`, `bus_distributor`,
  `on_head` and the refusal of design 5, `set_plc_subdevice`, `move_plc_card`, `number_rack`. `get_plc_hardware`
  shows the configuration projects, a station's configuration project, a rack's cards in table order and a module's
  structure data and subdevices.
- Checks in `plc_hardware`: a configuration project name used twice, a station on a configuration project that does
  not exist, a configuration project without a CPU on a main rack (E-10-003), a CPU without a name, a CPU name used
  twice for one configuration project and station, a card on a head station its rack lacks, a subdevice index out
  of 1 to 12 or used twice, a subdevice without name or position, two subdevices with one position.
- Done when: the item's done-when through the commands, without the table of the editor; save and reload keep it.

### PR 2: Card supply points and drives (M)

- Function definition groups of PLC points (I/O, power supply, card supply, variable) on the point; the PLC
  overview and the assignment list tell card supply apart; several card supply points may share a description.
- Drive names 1 to 64 and the device type of a function and of a part (copied to the function on part selection);
  a drive view of the PLC pane lists the functions by drive.
- A point names its subdevice by index; automatic addressing takes the subdevice's start bytes.
- Done when: a card with two card supply points and two drives lists them apart, and a point of subdevice 2 is
  addressed from its start byte, in tests.

### PR 3: Rack table and property tabs (M)

- The rack table of the PLC pane: position (editable), tag, type designation, card name, roles; move up and down
  (`move_plc_card`) and number (`number_rack`) from start and step; one undo step each.
- The tabs of a PLC box, of its structure data and of its subdevices in the device properties, editing through the
  commands of PR 1; a report table of the rack with its cards in table order (a built-in report entry).
- Done when: the item's done-when in the editor, with a test of the table's session logic.

## Order and risks

PR 1 first; PR 2 and PR 3 need only PR 1 and may go in parallel. F10.8 (AR APC exchange) reads the configuration
projects, CPUs and subdevices of PR 1.

- AutomationML (`openecraft-aml`) matches stations by name and writes none of the new fields yet; a reimport keeps
  the configuration project of a station it finds by name, a new station has none (F10.8).
- Shared projects merge `plc` and the cards as a whole (`Rule::Whole`), as before.
