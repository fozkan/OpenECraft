# Fluid power, process and plant engineering

Hoses and pipes in their own nets, electro-fluid links, PCT loops, the pre-planning of the plant and single-line / multi-line engineering.

## Fluid power

Wires between the ports of fluid power and P&ID symbols are hoses / pipes in their own
nets (not mixed with electrical potentials; a fluid port on an electrical net is an
error), numbered apart from the wires (`H1`, `H2` …), with medium, nominal size, colour
and length, listed in the *hose list*.

- *Fittings*: the symbols *T fitting*, *Cross fitting*, *Straight fitting* and *Elbow fitting* join lines as
  devices with a tag and a part: each arm ends a hose, and the part is in the bill of materials. A plain branch of the drawn lines stays a tee without a part.

- *Fluid netlist*: every port gets its function from its ISO 1219 / ISO 5599
  designation (supply, pressure P/1, working A/B/2/4, exhaust R/S/3/5, return T,
  pilot X/Y/Z/12/14, leakage L, in-line) and every hose line its kind (pressure,
  working, return / exhaust, pilot … line) with its branches (tees).
- *Hose configuration*: per hose, tube or pipe the line type, part (by the metre),
  end fittings, maximum pressure and bend radius; the cut length adds the project's
  cutting allowance per end. Tubes between placed devices are routed in 3D, in
  a cabinet as in a room, and the length of that route counts when none is set;
  without a 3D route, their way through the ducts of the mounting plate counts. The *tubing / piping list* sums pieces, cut lengths, bends and fittings
  per type, size and part.
- *Connection sizes*: a function of a part states the threads or outside diameters of its
  ports (`G1/4`, `8 mm`), one for all or one for each; a fitting states the size it is
  screwed in with, then the one that takes the hose.
- *Fluid device groups*: valve terminals, service units, manifolds and power units
  with their devices in slot order and the number of places.
- *Electro-fluid*: fluid devices are linked with the electrical devices that actuate
  or monitor them (solenoid coils, position and pressure switches); both schematics
  show cross references to each other, and *Synchronize* links solenoid valves with
  the coil of the same number (`-QM3` → `-MB3`) and copies function texts.
- Checks: pressure lines on a return / exhaust, different media or sizes on one hose
  or one device, hoses rated below the operating pressure or shorter than their
  route, fittings that do not fit their port or hose, solenoid valves without coil, coils without valve, wrong or missing links,
  full or duplicated groups; open exhausts of pneumatic devices vent to the
  atmosphere instead of being open connection points.
- Reports: *fluid netlist*, *hose configuration*, *tubing / piping list*, *fluid
  device groups*, *electro-fluid cross reference*.

![Pneumatic circuit of the pneumatic_press example with cylinders, 5/2 valves, flow control valves and cross references to the solenoid coils](../images/pneumatics.png)

## Process (P&ID)

P&ID symbols (ISO 10628: vessel, pumps, valves, heat exchanger, instruments) support
pre-planning: instruments carry function letters and loop number (`TIC 101`), the
PCT loops of the pre-planning (*Tools › Fluid and process…*) list their devices,
and the *PCT loop overview* shows whether each loop is planned, in engineering or
engineered in the schematic.

## Pre-planning

**Pre-planning** (*Devices › Pre-planning…*): the plant as a tree of segments
(plant, area, unit, …) with function and location inherited down the tree and the
devices planned in them (tag, kind, description, power, voltage, part, macro);
the planned power per segment, segment templates (the devices of a segment, and the description,
function, location and level of detail a new segment made from the template starts with:
*New sub-segment from template*, `add_segment` with `template`, `set_segment_template`), the state of every planned device
against the schematic (planned, engineered, part differs; also a check and the
report *Pre-planning*), schematic pages generated from the macros of the
devices not engineered yet, and the exchange as CSV / Excel (commands
`preplanning`, `add_segment`, `plan_device`, …; tools `import_preplanning`,
`generate_preplanning_pages`). A generated device, or one named with the command
`refine_planned_device`, is the refinement of its planned device: the planned device
keeps its ID, is linked to the device by ID (also after a rename of the device) and
gives it its description and part where the device has none.
Planning objects are segments and, in a segment, functions, loops, containers and
connection plans (`create_planning_object`; an object goes into a segment or into a
container of it, never into a function). Each has a level of detail (`set_planning_level`,
0 for the roughest); the check `preplanning` reports a level above the setting
`project.max_planning_level` (3 without a value).
A planning object can be made from a segment definition (`create_planning_object` with
`definition`), a library item with the kind of object, default values and nested children;
the built-in definitions, one per kind, are keyed by the kind (`segment`, `function`, …).
After a refinement, `refinement_diff` lists the planning values (description, part) changed
since the transfer; a value changed by hand in the device is a conflict.
`apply_refinement_update` sets the others in one step and keeps the conflicts. A device that
is gone is reported by the check `preplanning` and not generated again.

## Single-line / multi-line engineering

**Single-line / multi-line engineering** (*Devices › Single-line / multi-line…*):
devices are planned with single-line symbols (breaker, switch-disconnector, motor
protection switch, fuse, overload relay, contactor, motor, transformer) on overview
pages and engineered in the multi-line schematic; both share the device tag. The
window lists each device as planned, engineered, not in the single-line diagram or
not matching, and generates the schematic of a single-line page (3-pole power
symbols, conductors, contactor coils) or a single-line diagram of the schematic's
power devices (arranged from the supply to the loads). The check reports planned
devices, mismatching symbols, connections of the single-line diagram missing in the
schematic and differing function texts; *Synchronize function texts* fills empty
ones from the other representation.
