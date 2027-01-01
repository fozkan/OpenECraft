# Electrical sizing, calculations and verification

Conductor sizing, short circuit and protection coordination, load calculation, EMC, functional safety and rule sets – all part of the project check – and the inspection and test report of the installation.

## Electrical sizing

**Electrical sizing** (IEC 60204-1): the wires behind a protective device – from its
load side through main contacts and overload relays – must carry its rated current
(part `Current`, the upper value of a setting range; current-carrying capacity per
table 6, method B1); cables get their voltage drop to the loads behind
them (√3 for three cores, copper at operating temperature), report
*Cable sizing*; the check reports too thin wires and cables (errors) and voltage
drops above 5 %. A cable that feeds protective devices, such as the one to a
sub-distribution, is checked with the most that may flow: their rated currents, no more
than the device in front lets through, three-pole devices taken as loaded evenly on
their phases. A note of the check names that current; where the drop would be too much
at it, the cable stays *not verified* (not in NFPA projects). The capacity is corrected for ambient temperature, bunched
circuits (IEC 60364-5-52, B.52.17; a number between two of the table takes the factor
of the larger one), aluminium and XLPE insulation. From 150 to 300 mm² the values of
IEC 60364-5-52 count (tables B.52.4 and B.52.5, method B1, three loaded conductors, for
30 °C and corrected likewise); messages and the report name that source. A cable counts
with the conductor material it or its part states (part data `Conductor material:
Aluminium`), otherwise with that of the project. A bar of a busbar system of the panel
layout carries the rated current its part states (`Rated current: 800 A`), without
correction: a wire on its conductors with the cross-section of the bar (`Bar: Cu 30 x
10 mm`: 300 mm²) that belongs to no cable and has no wire type is the bar. A part
without these data is *not verified*. A fuse switch
disconnector fitted with solid links (part subgroup `Solid link`, the isolation before
and after the transformers of a metering) isolates only: it protects nothing, has no
selectivity of its own and the current passes it; the load of a cable is the rated
current of the part providing the function at its end (the motor operator on a
circuit breaker, not the breaker). The current passes the primaries of
current transformers, and meters and generic functions by the pairs of
connection points their function definition declares (*Current passes
through*, `1:2 3:4 5:6 N:N'`); a transformer-operated meter declares none.
The line side of a device is the one facing the supply: the odd
designations (1, 3, 5), the even ones (2, 4, 6) of a device fed at them, such as a
fuse switch turned over; `L1` / `T1` and `1/L1` / `2/T1` count as 1 and 2. A device whose
designations tell no side is *Not verified*. So is a device
at a phase or a plus potential drawn with a symbol of the project of which neither the symbol nor a function definition
tells what kind of device it is: assign a function definition in its properties. A conductor that ends at a smaller protective device – a tap
from a
busbar to a circuit breaker – is protected against overload by that device
(IEC 60364-4-43, 433.2.2), unless it feeds a contact or a switch too that no overload
relay follows.

**Ratings set for a device**: *Rated current* and *Rated power* in the properties of a
device come before the data of its part – in the electrical sizing, the load
calculation, the short circuit calculation, the temperature rise, the KNX bus and the
simulation. With only one of them set for a motor, a drive, a heater, a valve, a brake,
a signal device or a power supply, the other one follows in proportion to that of the
part. They are the ratings of the leading function of the device (the circuit breaker,
not its motor operator; the push button, not the lamp in it). The check reports a value
that is no number above 0; the calculations then take that of the part. Of a device
whose parts have no function templates its main part protects; the check reports a
device drawn as a protective device none of whose parts is one with a rated current.

**A protective device or overload relay counts with what its part can be set to**, whatever
is entered at the device as *Current setting* or *Rated current*: a fuse and a circuit
breaker of characteristic B, C, D, K or Z keep the current of the part, a setting range
limits the value to its ends, and the check says so. Where the part does not tell
whether it can be set (no characteristic, no range), the larger of the two currents counts. Where the part states one current
only that may be the top of a range (an electronic release, a relay) and less is entered,
the result is *Not verified*: enter the setting range at the part, for example
`100 - 250 A`. A relay whose range ends below the current of its motor is a warning.
Results that rest on the example values of an invented part (`GEN.…`) name the part.
A current of the part is read as `63 A`, `3 x 63 A` or a range such as `10 - 16 A`, `10...16 A`
or `10 to 16 A`; another text is reported.

**The voltage drop counts from the supply to the load**: the drops of cables in series are
added, over terminals, contacts and protective devices, and compared with the limit. One
message for each load, at its last cable, names the whole drop, the part of this cable and
the cables in front of it; the report shows the sum as *From the supply (%)*. Of several
ways to a load (star-delta, two supplies) the one with the highest drop counts. Behind a
power supply, a transformer and a converter the sum starts anew. Loads behind protective
devices count on the cables in front of these with the diversity factor of the load
calculation, at most with what the device in front of the cable lets through, and on three
phases as spread evenly; each at least with its own current. Where only the most that loads
can draw is too much, the cable is *Not verified*. A cable without a length or a
cross-section, or whose feed side is not known, is not in the sum.

**The loads behind a cable are added**, per conductor and taken as running together, over
terminals, further cables, contacts and contactors; an information names them, and no
diversity factor is applied. A motor reached twice (reversing, star-delta) counts once.
Contactors that lock each other out are not recognised: their motors are added. Of socket
outlets the largest counts, at most with what the protective device in front leaves beside
the other loads. Every device the walk reaches is judged:
it is counted, passes the current on, is known to draw nothing (a surge arrester, a PLC input, a
voltmeter) or is named as *Not verified*. A current that is only an upper limit – what contacts
carry, what a power supply gives – is added too. A device that states only what its contacts carry, or a load that does not
state what it draws, never fails a cable: the result is *Not verified*, and so it is where
the drawing does not tell from which side a cable is fed. What a PLC card or another device
feeds at its other connection points is added to its own consumption; where the card has a
second supply over another way, the cable is *Not verified*. A power supply, a transformer and a
converter count with their rating alone. The voltage of a load is
what lies between its own connection points, over protective devices and contacts: phase and neutral as the neutral
states it, two phases, plus and minus, or the secondary of a transformer. With the voltage its data state, the lower
one counts; a load at more than its rated voltage is *Not verified*, and so is a power without any voltage.
Soft starters count with the current of the motor behind them.

**An overload relay in the windings of a star-delta motor**, between the main contactor and
the motor, carries the rated current divided by 1.73 and is compared with it; one ahead of
the contactors carries the whole current.

**Projects of a US standard** are sized with the tables of NFPA 79:2024 (rule set *NFPA
79* or *UL 508A*, or a new project with the US conventions) or of NFPA 70:2026 (rule
set *NFPA 70 (NEC)*); *Sizing tables* in the installation conditions chooses others.
Every result names its table, column and factors. Software read these values from the
standards; no person has checked them against the standards.
- Sizes are AWG and kcmil; a wire in mm² counts as the next smaller size. *Size wires*
  writes AWG and kcmil.
- The capacity depends on the temperature rating of the insulation (60, 75 or 90 °C),
  that of the terminals (NFPA 70, 110.14(C)), the ambient temperature and the number of
  current-carrying conductors. Without a stated insulation the 60 °C column counts; a
  wire that only a higher one would allow is *not verified*.
- A wire must carry the rating of its protective device; a device up to the next standard
  rating above the capacity is allowed (240.4(B)), within the limits for small conductors
  (240.4(D)). In a motor circuit the device may
  be larger (NFPA 79, table 7.2.10.1.1; NFPA 70, table 430.52(C)(1)) where an overload
  relay protects the motor; the wires then carry 125 % of the largest motor and the
  other loads.
- The motor current comes from tables 430.248 and 430.250 by the horsepower (`10 hp`, or a
  power that is a row of the table) and the voltage. The overload relay is set by the
  nameplate: the *Rated current* of the device, otherwise the `Current` of its part. Where
  the nameplate is above the table, it counts for the wires; below 1200 rpm (*Rated speed*)
  the larger one counts for the wires, the smaller for the protective device. A motor with
  only a current, or with a power or voltage the tables do not have (7.5 kW, 400 V), is
  calculated by its nameplate and *not verified*; one larger than the tables counts by its
  nameplate. That NFPA 70, 430.6 holds with NFPA 79 too is our reading. A project cannot
  state its exceptions: high-torque, multispeed and torque motors, canned pumps and motors
  marked in amperes only.
- Fuses state their class in
  the tech data `Fuse class` (`J time-delay`, `J fast`); without the speed the lower limit counts.
- A voltage drop above 3 % in a cable, or above 5 % from the supply to a load, is a warning: the NEC recommends it, it does not require it.
- Not covered yet, and *not verified*: conductors of drives (430.122), the protection of
  transformers (450.5), and where they decide taps, DC motors and wye-delta conductors.
- Every wire is judged by what lies beyond it: a trunk by all loads, a branch by its own.
  Thinner branches to protective devices or motors are *not verified*, as the rules for taps
  are not checked. Below 14 AWG a device with a higher rating is *not verified* unless it is
  an electronic circuit breaker whose part states so (`Trip type: electronic`) and a
  `Current limit`.
- An overload relay or motor protection switch may be set to 115 % of the motor's nameplate
  current (430.32), for some motors 125 %: its `Current` (setting range) or *Current setting*
  is compared. Its `Trip class` counts for motors on 16 and 18 AWG, and there the protective
  device states the sizes it is `Marked for`.
- What the schematic leaves open is *not verified*, never taken as no load: rings, parallel
  wires, a second way or another feed. Neutral and other return conductors are not checked,
  nor are the wires on the output of a power supply without a protective device.
- A coil counts as no load; the current of its part is that of the contacts.
- The cores of a cable count as current-carrying conductors, also where a smaller number is
  stated; a cable is never in free air.
- A size needs its unit: `14`, `250` or `14 THHN` are *not verified*; `2/0` is AWG, `2.5` mm².
- A motor counts with the voltage of its circuit, else the one its part states. Without a
  current on its nameplate its overload relay is *not verified*, without a relay the motor is.
  Of several currents (`28/14 A` for `230/460 V`) the one at the place of the voltage of its
  circuit counts; where that is not clear, a voltage cannot be read or one current stands for
  several voltages, it is *not verified*.
- Behind contacts, sensors, instruments and devices of an unknown function the loads are not
  followed: a wire there that does not carry the nearest protective device in front is *not
  verified*. *Size wires* never makes a wire thinner.
- Motors may be interlocked, which the schematic does not tell. The property *The motors
  behind it run together* of the protective device states it, and that they do, also the one of
  the project for all devices. Without it, a feeder device within the limit only if all run
  together is *not verified*. Motors that no contactor separates count together, a motor
  behind two contactors counts once.
- The starting duty AC-3 is assumed. A circuit breaker states how it trips in the tech data
  `Trip type` (`inverse time` or `instantaneous`); one that trips instantaneously is only
  allowed in a listed combination controller and is *not verified*.

## Electrical calculations and verification

The checks of short circuit, of the sizing of wires and cables, of the overload protection
of motors and of functional safety have one of three results: *OK*, *Not OK* or *Not
verified*. *Not verified* names the device and what is missing (`-Q3: not verified, breaking
capacity missing`). It is an error for functional safety and for short circuit (breaking
capacity, let-through energy, busbar withstand data, length and cross-section of the cables)
and a warning for the sizing. The load calculation, the budget of the power supplies and the
assembly ratings do not have it yet: they leave out what lacks data, such as a motor without
a power and a current.

Defaults a result rests on are listed as assumptions (a message of the level information):
characteristic C, a rated residual current of 30 mA, a making capacity derived from the
breaking capacity, the preset 10 kA and R/X at the supply point, a lowest fault current
derived from the highest, protective conductors as thick as the phase conductors, 40 °C and
one circuit alone.

Each wire counts with its own cross-section, a core of a cable with the one its row in the
cable states, else with that of the cable; one between two of the tables counts with the
current of the smaller, and one above 300 mm² with that of 300 mm², not verified where that
is too little. Conductors in parallel
between the same two connection points count together when they are alike, otherwise they
are not verified. Cables in series behind a protective device add up, and each has to
withstand the energy let through at its start; where the drawing does not tell the order (in
parallel, in a ring) they are not verified. Behind an overload relay its setting counts; the
wires in front of it may be sized for the setting too, but have to withstand the energy the
device in front of them lets through. A relay or motor protection switch that can only be
set to more than 1.2 times the current of its motors is an error (a limit of OpenECraft, not
of a standard), from 1.05 times on a warning. The current of a motor is that of its part or
the *Rated current* entered at the device. The command `size_wires` replaces a
cross-section that is too small, one typed by hand too, and does not say which wires it
cannot size.

A redundant safety subsystem (category 3 or 4) names the devices of its second channel or
states with *Identical* that its devices are installed twice; a new subsystem starts without
a category, a DCavg and the measures against common cause failure. The test equipment of
category 2 is not checked.

**Electrical calculations and verification** (*Tools › Electrical calculations…*):
- *Supply*: voltage, earthing system (TN-S, TN-C, TN-C-S, TT, IT), highest and lowest
  short-circuit current at the supply point, rated current;
- *Short circuit and protection coordination* (IEC 60909-0 for radial networks,
  IEC 60364-4-41, -4-43): the source from the short-circuit currents at the supply
  point (with its R/X) or from a transformer (rated power, uk, load losses, correction
  factor KT) and the network upstream (S''kQ); the cables from the supply to each
  protective device and on to the end of its circuit (through fuse switch
  disconnectors, the primaries of current transformers, and direct energy
  meters); asynchronous motors on the
  mains add ILR / IrM = 5 (or `Locked rotor current`) when they exceed 1 % of the
  supply's current. The protective devices of the mains with their time-current bands
  (IEC 60898-1 B / C / D / K / Z, motor protection class 10, gG / aM fuses, electronic
  LSI trip units with `Long-time delay`, `Short-time pickup`, `Short-time delay`; part
  tech data `Characteristic`, `Breaking capacity`, `Making capacity`, `Instantaneous
  trip`, `Let-through energy`, `Pre-arcing energy`), replaced by the manufacturer's
  curves where given (`Trip curve min` / `Trip curve max`: `1.5: 600; 3: 20; 10: 0.01`
  in multiples of In, `Let-through energy: 1 kA: 8000; 6 kA: 25000`). The bands of the
  fuses end at 4 ms, a manufacturer's curve at its last time: a fault current beyond
  them disconnects faster (`< 0.004` s), the let-through energy is taken at that time.
  Checked: breaking capacity against the short-circuit current and making capacity
  against its peak (κ from R/X), disconnection at the lowest fault current at the end of
  each circuit within the times of table 41.1 by U0 (TN 0.8 / 0.4 / 0.2 / 0.1 s, TT 0.3
  / 0.2 / 0.07 / 0.04 s, distribution circuits 5 s / 1 s; TT: residual current device
  needed; IT: the second fault, at U or with a distributed neutral at U0), k²S²
  withstand of the cables, selectivity with the device upstream (total / partial up to a
  current) from the manufacturer's coordination table, gG fuses at a ratio of 1.6, the
  pre-arcing energy of a fuse upstream or the time-current bands; back-up protection
  from the coordination table covers a too low breaking capacity. The coordination
  tables (selectivity and back-up limits in kA by part number) are edited in the window
  and with `coordination_table`. Reports *Short circuit and disconnection*,
  *Selectivity* (with its basis);
- *Busbar ratings* (IEC 61439-1): each busbar system of the panel layout against the
  short-circuit currents at its bars (those at the devices fed from them, otherwise
  those at the device upstream or of the supply) with its `Rated short-time withstand
  current: 25 kA 1 s` (`Icw`; above it the energy the device upstream lets through
  counts) and `Rated peak withstand current: 52.5 kA` (`Ipk`), and the rated currents
  of the devices it feeds with the diversity factor against its `Rated current`;
- *Assembly ratings* (IEC 61439-1, -2): each assembly of the panel layout (a line-up
  or a single enclosure) with the ratings declared in its properties (rated current
  InA, rated diversity factor, Icw with its time, Ipk, Icc with the largest protective
  device it holds for, degree of protection, form of separation): InA against the
  rated currents of its incoming protective devices and against the current that can
  flow in (through them, otherwise through the protective devices upstream or from the
  supply), the outgoing circuits with the rated diversity factor (otherwise that of
  table 101 by their number) against InA; Icw (above it the energy the protective
  device at or upstream of the incoming terminals lets through counts), Ipk and Icc
  against the short-circuit currents at the incoming terminals and on its busbars, Icc
  only with a protective device at or upstream of the incoming terminals that is not
  larger than the one it holds for. Report *Assembly ratings (IEC 61439)*, command
  `assembly_ratings`;
- *Temperature-rise verification* (IEC 61439-1, 10.10.4), per enclosure of the panel
  layout and apart from its cooling estimate: every circuit is loaded to 80 % of the
  rated current of its devices, so a device whose part has a `Rated current` counts
  0.8² = 64 % of its `Power loss` (losses grow with I²), other devices and a
  *Power loss* set for the single device their whole loss,
  the additional loss of the enclosure in full. A single compartment up to 630 A whose
  enclosure part gives its permissible power loss (`Permissible power loss: 250 W` or
  `Power loss at 20 K: 87.2 W`) is verified when the loss stays within it and the
  devices stand the air at the rise the maker gives (10.10.4.2).
  Otherwise, up to 1600 A, the method of IEC/TR 60890 (10.10.4.3): the effective
  cooling surface Ae from the faces of the enclosure and their surface factors (roof
  1.4, covered roof 0.7, free sides 0.9, sides against a wall or a neighbour 0.5, no
  floor), the air temperature rise at mid-height Δt0.5 = d · k · P^x and at the top
  Δt1.0 = c · Δt0.5 (x = 0.804 without and 0.715 with ventilation openings, d from the
  horizontal partitions, k and c from the curves of the report by Ae, the air inlet
  and the shape of the enclosure; up to Ae = 1.25 m² Δt0.75 up to the roof; wider than
  1.5 m or above 11.5 m² in fictitious sections), and the air temperature (35 °C
  ambient, or the enclosure's highest ambient temperature when higher) at the top edge
  of every device against the highest ambient temperature of its part (`Max
  temperature`, `Operating temperature`) or, without one, the highest air temperature
  of the layout checks for devices without data. Above 1600 A, with more than three
  partitions or an air outlet smaller than 1.1 times the inlet the rise must be
  verified by test. Approximations: the rated current of an enclosure is the largest
  rated current of its devices, the circuits are not limited to it together, below
  mid-height the straight line is continued, ventilation openings of enclosures up to
  1.25 m² do not count (all on the safe side), and k and c are points read off the
  curves of IEC/TR 60890 (as tabulated in ABB's Electrical installation handbook),
  interpolated linearly. Report
  *Temperature-rise verification (IEC 61439-1)*; the check warns when the loss or a
  device's air is too high, the command `temperature_rise` gives the factors;
- *Load calculation*: motors, drives, heaters, power supplies and transformers of the
  mains with active / apparent power and current (`Power`, `Current`, `Power factor`,
  `Efficiency`; a power supply rated in VA as apparent power), the load of
  each protective device (its most loaded phase, each phase with the
  diversity factor of its own loads; a load between two phases counts on
  both, at the line-to-line voltage, also in the phase currents and the
  unbalance), demand with the rated diversity
  factor of IEC 61439-1 (table 101) or a set factor, phase currents and unbalance, and
  the load budget of each 24 V power supply (`Coil power`, `Current consumption`);
  reports *Load calculation*, *Power supply load budget*;
- *EMC*: motor cables of frequency converters shielded at both ends, analogue signals
  in shielded cables, no power and signal conductors in one cable, surge protection;
- *Functional safety* (ISO 13849-1): safety functions of subsystems with their devices,
  category, DCavg, operations per year and CCF; PL by the simplified procedure
  (figure 5) from `MTTFd` / `B10d` of the parts or certified `PL` / `PFHd`, combined by
  table 11 or, where every subsystem has a PFHd, by their sum, with the matching SIL;
  a second channel of other devices is symmetrised (D.2), the DCavg comes from the
  `DC` of the devices when the subsystem gives none (annex E), devices whose T10d
  falls within the mission time of 20 years are named for replacement; report
  *Safety functions*;
- *Rule sets*: built-in libraries (IEC 60204-1, IEC 61439-1, NFPA 79, UL 508A, NFPA 70,
  ISO 13849-1, EMC) and customer rule sets (JSON import / export) that tighten the
  limits (voltage drop, disconnection times, minimum cross-sections, load reserve,
  phase unbalance, total selectivity, shielding, surge protection) and add checks
  "every item of a scope (project, pages, devices, parts, cables, connections,
  potentials, enclosures) that meets these conditions must meet this one"; report *Rule set
  verification*; all results are part of the project check. An enclosure offers its
  size, its part with the technical data, the field grid of its panels (meter places,
  meter mountings, reserve and control places, module spaces, connection point zone,
  room for additional devices, network systems) and the grid operator of the project,
  so that the rules a grid operator adds for meter cabinets are a rule set file too
  (example: `examples/rule-sets/grid-operator-meter-cabinets.json`).

## Inspection and test report

The **inspection and test report** (initial verification, IEC 60364-6 / DIN VDE
0100-600) has four parts: the data of the report with the visual inspection, the
sources of SELV, PELV and separated circuits, the circuits with their results, and the
verdict with the signature. It is shown in the reports *Inspection and test report*
(the circuits), *Inspection and test report: SELV, PELV and separation* and
*Inspection and test report: summary*, edited in the pane *Tools › Inspection and test report* of the editor (the same
sections as the web page: report data and visual inspection, limits, signature, a
section per source and per circuit, *Export Excel*), in *Project data › Edit in table*
(*Inspection and test report*, one row per circuit, and *Inspection and test report:
data*, one row per value of the report and of the sources), with the command
`inspection_report` and on the web page of the project server.

**The circuits** are the protective devices fed from the mains, in schematic order,
filled in from the schematic:

- circuit (device tag), description (of the device, otherwise its function text),
  phases, the cables behind the device with their types, the cross-section (of the
  cables, otherwise of the wires);
- protective device: tripping characteristic and rated current (part data, as for the
  short-circuit calculation);
- residual current device protecting the circuit (its own or one upstream) with its
  type (`Residual current type` of the device or of its part; an `S`, as in `A S`,
  marks a selective one) and rated residual current;
- the highest loop impedance that passes: two thirds of U0 / Ia (Ia: the current that
  disconnects within the time of table 41.1; IEC 60364-6, annex C; also in TT systems,
  411.5.4; IT: the second fault, U / 2 Ia or with a distributed neutral U0 / 2 Ia,
  411.6.4), or where a residual current device protects the circuit U0 / IΔn (TN, IT)
  and 50 V / IΔn (TT: RA × IΔn ≤ UL, 411.5.3; Zs includes RA).

What the project does not give is shown as *missing*, never assumed: no characteristic
C, no 30 mA and no limit resting on them, unlike the calculations, which assume them.

The results of a circuit, kept as entered (`0,35`, `> 500`) and checked against their
limits:

| Result | Limit |
| --- | --- |
| Continuity of the protective conductor (Ω) | no limit in the standard; next to it the resistance calculated from the cables of the circuit (length, cross-section, conductor material at 20 °C), a hint above 1.5 times of it |
| Insulation test voltage (V) | at least 500 V up to 500 V nominal, 1000 V above (table 6.1) |
| Insulation L–PE (MΩ; the line conductors, or all live conductors connected together, against PE) | at least 1 MΩ |
| Insulation N–PE and L–N (MΩ, where measured apart) | at least 1 MΩ |
| Loop impedance Zs (Ω) | the highest loop impedance above |
| Voltage drop (%) | the limit of the rule sets (5 % without one) |
| RCD tripping current (mA) | ½ IΔn … IΔn |
| RCD tripping time at IΔn (ms) | at most 300 ms; type S 130 … 500 ms |
| RCD tripping time at 5 × IΔn (ms) | at most 40 ms; type S 50 … 150 ms |
| Contact voltage UB at IΔn (V) | at most 50 V |
| Polarity | OK / Not OK |
| Phase sequence (three-phase circuits) | OK / Not OK |
| Function test (switchgear, interlocks, controls) | OK / Not OK |
| Tested by, date, test instrument, remark | recorded |

A circuit is *Not passed* when a value is out of its limit or a test failed, *Passed*
when the continuity, the insulation (with its test voltage), the loop impedance, the
polarity, the function test, (three-phase) the phase sequence and (with an RCD) the
tripping time at IΔn are there, *Incomplete* in between and *Not tested* without
values.

**SELV, PELV and electrical separation** (6.4.3.4): every power supply and transformer
of the schematic is a source, with its output voltage (the part's `Voltage` after the
`/`, as in `230 V / 24 V DC`, or `Output voltage`; DC for power supplies, AC for
transformers). The inspector chooses its protective measure – SELV, PELV, electrical
separation or none of its own – and enters the insulation of its circuits against
other circuits and earth with the test voltage: SELV and PELV at least 250 V and
0.5 MΩ (table 6.1), electrical separation as the mains. A SELV or PELV source above
50 V AC or 120 V DC does not pass.

**The fault current measured at the origin** is checked against the breaking
capacities of the protective devices (part data, `Breaking capacity`; 434.5.1): a
device fed directly from the origin whose breaking capacity is lower does not pass,
one further down (where the fault current is lower) is marked to check; back-up
protection by the device upstream (coordination tables) covers it.

**The data of the report**: client, installation site, installer, reason for the test
(new installation, extension, change, repair), inspector, test instruments
(IEC 61557), the values measured at the origin (external loop impedance Ze,
prospective fault current, earth electrode resistance RA, main equipotential
bonding, the resistance of insulating floors and walls of non-conducting locations:
at least 50 kΩ up to 500 V, 100 kΩ above, IEC 60364-4-41, C.1) and the date of the
next inspection. In a TT system RA must not exceed 50 V / the largest rated residual
current of the installation. In an IT system the report adds the function test of
the insulation monitoring device and the current of a first fault Id, which must
not exceed 50 V / RA (411.6.2). **The visual inspection** (6.4.2)
answers 16 items with OK, Not OK or Not applicable: protection against electric shock,
fire barriers, conductors, protective devices, isolating and switching devices,
external influences, identification of N and PE, single-pole switching devices in the
line conductors, diagrams and warning notices, labelling, connections, protective and
bonding conductors, accessibility, additional protection by RCDs of at most 30 mA,
surge protection, measures against electromagnetic disturbances. Own items are added
for the installation (the items of the edition the installation is verified against,
a customer's checklist); they take part in the verdict like the others.

**The limits** are settings of the report: each has a default and its source, and a
project sets other values where the edition of the standard it is verified against
differs (*Limits* on the report card of the web page, the rows `limit.<name>` of
*Inspection and test report: data*, `limit.<name>` in the `header` of
`inspection_report`). The defaults were compared with public secondary sources
(manufacturers' and training documents) in November 2026, not with the text of the
standards:

| Limit | Default | Source |
| --- | --- | --- |
| Lowest insulation resistance of the mains | 1 MΩ | IEC 60364-6, table 6.1 (6A in the 2006 edition) |
| Lowest insulation resistance and test voltage of SELV and PELV | 0.5 MΩ at 250 V | IEC 60364-6, table 6.1 |
| Share of U0 / Ia the measured loop impedance may reach | ⅔ | IEC 60364-6, informative annex (C.61.3.6.2 of the 2006 edition); BS 7671 uses 0.8 |
| Conventional touch voltage limit UL | 50 V | IEC 60364-4-41, 411.5.3 (TT), 411.6.2 (IT) |
| RCD trip time at IΔn / 5 × IΔn | 300 ms / 40 ms | IEC 61008-1, IEC 61009-1 |
| Selective RCDs at IΔn / 5 × IΔn | 130 – 500 ms / 50 – 150 ms | IEC 61008-1, IEC 61009-1 |
| Highest voltage of SELV and PELV | 50 V AC, 120 V DC | IEC 60364-4-41, 414.1.1 |
| Insulating floors and walls | 50 kΩ up to 500 V, 100 kΩ above | IEC 60364-4-41, C.1 (UK guidance uses 0.5 MΩ) |
| Protective conductor: hint above the calculated resistance | 1.5 times | OpenECraft; the standard sets no limit |

**The verdict** of the report is *Not passed* when a circuit, a source, an item of
the visual inspection or a value of the report fails, *Passed* when every circuit and
source passed, every item is answered, the inspector named, (TT) RA measured and (IT)
the insulation monitoring device tested. **Signing** records who signed and when;
any later change of the data or of a result takes the signature away. The report
exports as an Excel workbook (on the web page with a summary sheet, the circuits and
the sources).

**On site, with a tablet or a phone:** the web page of the project server
([project server](../project-server.md)) shows the report of every project under
*Inspection and test report*: a card with the data of the report, the visual
inspection, the verdict and *Sign the report*, a card per source of SELV, PELV or
separated circuits, then a card per circuit with the data
of the schematic and the fields of the results (number keyboard, the limit next to
each field, values out of the limits marked at once; the insulation test voltage, who
tests, today and the last instrument are filled in for a new circuit). Who may save
reviews or edit the project enters them there and saves each card on its own,
without opening the project and without a lock; values not yet saved stay in the
browser (also across a lost connection). The editors that have the project open take
them over with the next revision; their own saves keep them (the data and the results
are merged card by card, as the review records). *Excel* downloads the report.
