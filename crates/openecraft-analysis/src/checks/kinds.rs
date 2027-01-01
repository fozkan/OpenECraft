//! What the messages of the checks with several kinds of messages mean and how to fix each kind (roadmap 6.10):
//! the explanations [`Check::explain_kinds`](openecraft_core::ext::Check::explain_kinds) takes, by check. A message
//! not listed here has the explanation of its check.

use openecraft_core::ext::Kinds;
use openecraft_i18n::tr_const;

/// The kinds of the messages of a built-in check.
pub fn of(check: &str) -> Kinds {
    match check {
        "devices" => DEVICES,
        "wires" => WIRES,
        "potentials" => POTENTIALS,
        "readability" => READABILITY,
        "terminal_strips_and_plc" => TERMINAL_STRIPS_AND_PLC,
        "cable_cores" => CABLE_CORES,
        "mounting_pages" => MOUNTING_PAGES,
        "wiring_marks" => WIRING_MARKS,
        "preplanning" => PREPLANNING,
        "structure" => STRUCTURE,
        "moved_lines" => MOVED_LINES,
        "harnesses" => HARNESSES,
        "plc_hardware" => PLC_HARDWARE,
        _ => &[],
    }
}

const DEVICES: Kinds = &[
    (
        &[
            "{}: auxiliary function(s) without main function",
        ],
        tr_const!("A contact or another auxiliary function of this device is drawn, but nothing that drives it (a coil, a circuit breaker, a switch). Fix: draw the main function, or give the contact the tag of the device it belongs to."),
    ),
    (
        &[
            "{}: main function placed {} times",
            "{}: connection points {} used by {} functions (pages {})",
        ],
        tr_const!("The same function of the device is drawn more than once, so its wires and its part would count twice. Fix: make one of the drawings a further placement of the other, delete it, or give it the tag of another device or other connection points if it is a function of its own."),
    ),
    (
        &[
            "{}: device box extends or shows a device that is not placed",
            "{}: device box shows connection point '{}' that the device does not have",
        ],
        tr_const!("A device box shows a part of a device that is drawn elsewhere, and that device or the connection point is not there. Fix: place the device, or correct the tag of the box or the designation of the connection point."),
    ),
    (
        &[
            "{}: designation '{}' used more than once",
        ],
        tr_const!("Two terminals or connection points of the device have the same designation, so a wiring list cannot tell them apart. Fix: give one of them another number."),
    ),
    (
        &[
            "{}: part {} is not in the project parts (Parts management › synchronize)",
        ],
        tr_const!("The device has a part number whose data the project does not hold, so its functions, size and technical data are missing in the reports. Fix: synchronize the project parts with the parts database, or choose another part."),
    ),
    (
        &[
            "{}: {}× {} placed, assigned parts provide {}",
        ],
        tr_const!("More functions of this kind are drawn for the device than its parts have, e.g. a fourth contact of a contactor with three. Fix: choose a part with more functions, add an accessory such as an auxiliary contact block, or give the function to another device."),
    ),
    (
        &[
            "{}: no part assigned",
        ],
        tr_const!("The device has no part, so it is missing in the bill of materials and has no size for the panel layout. Fix: choose a part in the properties of the device."),
    ),
    (
        &[
            "{}: selected part {} is no longer assigned to this device",
        ],
        tr_const!("A function names the part of the device it belongs to, and that part was removed from the device. Fix: choose one of the present parts of the device for the function, or assign the part again."),
    ),
    (
        &[
            "Interruption point '{}' has no counterpart",
        ],
        tr_const!("An interruption point goes on at another point of the same name, and there is none, or in pairs one is left over, so its connection ends here. Fix: place the point it goes on at, or correct the name of one of them."),
    ),
    (
        &[
            "Unknown symbol '{}'",
        ],
        tr_const!("The project draws a symbol whose definition is in none of its libraries, so nothing is shown and its connections are lost. Fix: import the library the symbol comes from, or replace the symbol."),
    ),
    (
        &[
            "{} without device tag on page {}",
        ],
        tr_const!("A device needs a tag with a name, such as -K1, to appear in the reports and cross references. Fix: enter the tag in the properties of the symbol."),
    ),
    (
        &[
            "{} lies outside page {}",
        ],
        tr_const!("The symbol lies outside the sheet, so it is not printed although it counts in the reports. Fix: move it onto the sheet, or delete it if it is left over."),
    ),
    (
        &[
            "Open connection point {} ({})",
        ],
        tr_const!("Nothing is connected to this connection point. That can be intended for a spare contact or terminal. Fix: connect it if a wire is missing; otherwise accept the message as checked."),
    ),
    (
        &[
            "Short circuit between potentials {}",
        ],
        tr_const!("Wires join potentials that must not touch, such as L1 and N, without a load between them. Fix: follow the connection from the potentials named and remove or move the wire that joins them."),
    ),
    (
        &[
            "The potentials {} and {} are joined: check that this is intended",
            "{} is joined with {}: the supply is grounded",
        ],
        tr_const!("Two potentials of different names are joined. This is right at some places, for example N and PE at the point where they are separated, and a mistake elsewhere. Fix: accept the message if the joint is meant; otherwise separate the wires."),
    ),
];

const WIRES: Kinds = &[
    (
        &[
            "Cable without tag",
        ],
        tr_const!("A cable without a tag cannot be named in the cable list or on a label. Fix: give the cable a tag in the Cables pane."),
    ),
    (
        &[
            "{}: cable length is missing; material quantity is unknown",
        ],
        tr_const!("The bill of materials cannot give the metres of cable to order without its length. Fix: enter the length of the cable, or route it in the plant layout."),
    ),
    (
        &[
            "Cable {} defined {} times",
        ],
        tr_const!("Several cables have the same tag, so the lists cannot tell which one a wire belongs to. Fix: give each its own tag, or delete the one that is left over."),
    ),
    (
        &[
            "Wire assigned to unknown cable {}",
            "{}: wire without core designation",
            "{}: core {} is not a core of the cable ({})",
        ],
        tr_const!("The wire says which core of which cable it is, and that cable or core does not exist or is not named. Fix: assign the wire a core of a cable of the project, or define the cable."),
    ),
    (
        &[
            "{}: core {} used for {} connections",
        ],
        tr_const!("One core cannot be two connections at once: the cable would be wired wrong. Fix: give one of the connections a free core, or choose a cable with more cores."),
    ),
    (
        &[
            "Different wire numbers in one connection: {}",
            "Different wire numbers through the terminals of {}: {}",
        ],
        tr_const!("Wires that are electrically one connection, also through a feed-through terminal, carry different numbers. Fix: number the wires again, or give them the same number by hand."),
    ),
    (
        &[
            "Wire number {} is used for {} different potentials",
        ],
        tr_const!("The same wire number stands for different potentials, so someone who measures at one of the wires can be misled. Fix: number the wires again, or change the number typed by hand."),
    ),
    (
        &[
            "{}: device tag without device name",
        ],
        tr_const!("A device needs a tag with a name, such as -K1, to appear in the reports and cross references. Fix: enter the tag in the properties of the symbol."),
    ),
];

const POTENTIALS: Kinds = &[
    (
        &[
            "Potential {} defined {} times",
        ],
        tr_const!("Two definitions of one potential can give its wires different values. Fix: delete one of the definitions in the Potentials pane, or give it another name."),
    ),
    (
        &[
            "Potential {} has no definition (Connections › Potentials)",
        ],
        tr_const!("The project defines its potentials, but this one is only drawn, so its wires take the colour and cross-section of the project. Fix: define it in the Potentials pane, or correct its name if it is misspelt."),
    ),
    (
        &[
            "Wire refers to unknown connection class {}",
        ],
        tr_const!("The wire takes its values from a connection class the project no longer has. Fix: give the wire another class or none, or define the class again."),
    ),
    (
        &[
            "Protective conductor {} with wire colour {} (must be GNYE)",
            "Wire colour GNYE is reserved for protective conductors ({})",
        ],
        tr_const!("Green-yellow marks the protective conductor, and only it: another colour on it, or green-yellow on another wire, endangers whoever works on the panel. Fix: correct the colour of the wire, or the kind of its potential."),
    ),
    (
        &[
            "{}: wire colour {} differs from the potential definition ({})",
            "{}: cross-section {} differs from the potential definition ({})",
        ],
        tr_const!("The wire has a value of its own that is not the one its potential defines. Fix: clear the value at the wire so that it takes that of the potential, or change the definition; accept the message if the difference is meant."),
    ),
    (
        &[
            "{}: function definition {} declares no pairs that fit the connection points, the potential stops there",
        ],
        tr_const!("The potential goes on through the poles of a device by the pairs of its function definition, and none of them fits the connection points of the symbol. The wires after the device fall back to the values of the project. Fix: correct the pairs or the connection point designations."),
    ),
];

const READABILITY: Kinds = &[
    (
        &[
            "A text of {} overlaps a text of {}",
            "A text of {} is closer than {} mm to a text of {}",
        ],
        tr_const!("Two texts lie on or too close to each other, so neither can be read in print. Fix: move or turn one of them, or shorten it."),
    ),
    (
        &[
            "A text of {} lies on the symbol {}",
            "A text of {} lies on a wire at {}",
            "A text of {} lies on wire {}",
            "A text of {} lies on a line at {}",
        ],
        tr_const!("A line of the drawing runs through the text. Fix: move the text beside the symbol, wire or line."),
    ),
    (
        &[
            "A text of {} runs into the title block",
            "A text of {} leaves the drawing area",
        ],
        tr_const!("The text reaches out of the space of the drawing and is covered or cut off in print. Fix: move it inwards, shorten it or break it into lines."),
    ),
    (
        &[
            "A text of {} is {} mm high, less than {} mm",
            "A text of {} is {} mm high, less than the least height of {} mm",
        ],
        tr_const!("The text is smaller than the height set for the project, so it cannot be read on a printed sheet. Fix: make the text larger, or change the least height in the project settings."),
    ),
];

const TERMINAL_STRIPS_AND_PLC: Kinds = &[
    (
        &[
            "{}: a jumper of terminal {} ends at a terminal that is not on the strip",
            "{}: a jumper joins no terminals of the strip",
            "{}: the links of jumper {} run in a circle",
            "{}: terminal {} does not take jumpers of kind {}",
        ],
        tr_const!("A jumper of the strip does not join its terminals as it is stored: one of its ends is gone, it runs in a circle, or the terminal does not take this kind. Fix: remove the jumper in the strip window and set it again."),
    ),
    (
        &[
            "{}: no terminal uses part {}, it is missing from the bill of materials",
        ],
        tr_const!("The strip has a terminal part that none of its terminals is assigned to, so it is not ordered. Fix: assign the part to the terminals it is meant for, or remove it from the strip."),
    ),
    (
        &[
            "PLC address {} used on several cards: {}",
            "PLC address {} used {} times on card {}",
            "Symbolic address {} used by {} points: {}",
        ],
        tr_const!("Two PLC points with one address or symbolic name are the same signal for the program. Fix: give each point an address and a name of its own; the addresses of a card can be numbered again."),
    ),
];

const CABLE_CORES: Kinds = &[
    (
        &[
            "Cable shield on page {}: no cable is chosen",
            "{}: the shield of this symbol is no longer there",
        ],
        tr_const!("The symbol connects the shield of a cable, and no cable is chosen for it or the shield was removed. Fix: choose the cable and its shield in the properties of the symbol, or delete the symbol."),
    ),
    (
        &[
            "{}: a shield is drawn, but the cable is set to have none",
            "{}: shield {} is drawn at {} points, but its ends are set to: {}",
        ],
        tr_const!("The plan draws the shield at other ends than the cable says; the connection list follows the plan. Fix: place a cable shield symbol at each end where the shield is connected, or change the ends of the shield of the cable."),
    ),
    (
        &[
            "{}: core {} has data but is not a core of the cable",
            "{}: shield {} covers a core the cable does not have",
        ],
        tr_const!("The cable has data for a core it does not have, often because another part with fewer cores was chosen. Fix: choose the cable part with that core, or remove the core or shield that is left over in the core table."),
    ),
    (
        &[
            "{}: core {} carries connection {} of another medium than the line",
            "{}: core {} carries connection {}, which is not drawn",
            "Connection {} is carried by {} cores",
        ],
        tr_const!("The core table and the schematic disagree about the connection a core carries. Fix: assign the cores of the cable again; a connection that was deleted on purpose leaves its core free."),
    ),
];

const MOUNTING_PAGES: Kinds = &[
    (
        &[
            "Page {}: its enclosure no longer exists",
        ],
        tr_const!("The page shows an enclosure that was deleted or renamed, so it is empty. Fix: choose another enclosure for the page, or delete the page."),
    ),
    (
        &[
            "{}: not placed in the panel layout",
        ],
        tr_const!("The device is drawn in the schematic and has no place in an enclosure yet, so its wires get no length. Fix: place it in the panel layout; a device in the field needs no place there."),
    ),
];

const WIRING_MARKS: Kinds = &[
    (
        &[
            "Wire {} – {} changed after it was wired",
            "Wire {} – {} changed after one end of it was connected",
        ],
        tr_const!("The wire was marked as wired, and its ends, colour, cross-section or length changed since, so the enclosure may differ from the project. Fix: check the wire in the enclosure, change it if needed, and mark it again."),
    ),
    (
        &[
            "Wiring problem {} – {}: {}",
        ],
        tr_const!("The workshop reported a problem with this wire, and nobody has marked it as solved. Fix: solve the problem, then set the wire to wired."),
    ),
    (
        &[
            "{} wiring marks belong to wires that no longer exist",
        ],
        tr_const!("These wires were marked in the workshop and deleted from the project since. Fix: remove the wires in the enclosure if they are still there, then remove the old marks."),
    ),
];

const PREPLANNING: Kinds = &[
    (
        &[
            "{}: the device it was refined into is gone; it is not made again",
            "{} planned devices are not in the schematic yet",
        ],
        tr_const!("The device is planned and not drawn in the schematic. Fix: place it from the planning onto a page, or delete it from the planning if it is no longer needed."),
    ),
    (
        &[
            "{}: planned with part {}, the schematic uses another part",
            "{} is planned twice ({} and {})",
        ],
        tr_const!("The planning and the schematic, or two places of the planning, say different things about one device. Fix: decide which is right and change the other."),
    ),
];

const STRUCTURE: Kinds = &[
    (
        &[
            "Structure boxes on page {} overlap without one lying inside the other: devices in both take the structure of the smaller one",
            "Regions {} and {} on page {} overlap without one lying inside the other",
            "Region {} and structure box {} on page {} overlap without one lying inside the other",
            "{} lies on the common edge of the regions {} and {}, which give it different values",
        ],
        tr_const!("A device takes its structure from the box or region around it, and here two of them claim the same place. Fix: move or resize one so that it lies inside the other or beside it."),
    ),
    (
        &[
            "{} is inside the structure box {} but has another structure",
            "{} is inside the region {} but has another structure",
        ],
        tr_const!("The tag of the device names another structure than the box or region it is drawn in. Fix: give the device the structure of the box, or move it out of the box."),
    ),
    (
        &[
            "Region {} on page {} has fewer than 3 corners",
            "Region {} on page {} has more than {} corners",
            "Region {} on page {} has a corner that is no finite number",
            "Region {} on page {} has a corner more than {} mm from the origin",
            "Region {} on page {} encloses no area",
            "The outline of region {} on page {} crosses itself",
        ],
        tr_const!("The outline of the region is no closed area, so it cannot be told which devices lie in it. Fix: correct its corners, or delete the region and draw it again."),
    ),
];

const MOVED_LINES: Kinds = &[
    (
        &[
            "Connection point {} ({}) lost its line in a move",
            "Line left open at {} after its device moved",
        ],
        tr_const!("The device was moved and its line could not follow, so the connection is broken here. Fix: draw the line to the connection point again, or delete the piece that is left."),
    ),
];

const HARNESSES: Kinds = &[
    (
        &[
            "Harness {}: connection {} – {} does not exist in the schematic",
            "Harness {} has no wires",
        ],
        tr_const!("The harness has a wire the schematic no longer has, or none at all. Fix: assign its wires again from the schematic, or delete the harness if it is not needed."),
    ),
    (
        &[
            "Harness {}: segment {} ends at node {}, which does not exist",
            "Harness {}: {} lies on segment {}, which does not exist",
            "Harness {}: the location of {} is outside the segment (0 … 1)",
            "Harness {}: connector {} is at no node of the topology",
            "Harness {}: wire {} ({} – {}) has no way through the segments",
        ],
        tr_const!("The topology of the harness has a gap, so lengths and bundle diameters cannot be worked out there. Fix: join the segments at their nodes, and put the connector or fixing onto an existing node or segment."),
    ),
    (
        &[
            "Harness {}: the enclosure it is laid out in is gone",
            "Harness {}: the device node {} is mounted on is gone from the panel layout",
            "Harness {}: connector {} stands in an enclosure the harness cannot reach from its own",
        ],
        tr_const!("The harness is laid out in an enclosure, and the enclosure or a device of the harness is missing there, so the bundle does not end where the device stands. Fix: place the harness in the enclosure of its devices again, or place the device in it, in its line-up or, for a room, in a cabinet that stands in the room."),
    ),
    (
        &[
            "Harness {}: bend radius {} mm at node {} is below the smallest bend radius {} mm of the bundle",
        ],
        tr_const!("The bundle would be bent more tightly than its wires bear. Fix: give the node a larger bend radius, or lead the bundle another way."),
    ),
];

const PLC_HARDWARE: Kinds = &[
    (
        &[
            "Bus port {}: the device does not exist",
            "Bus port {}: bus system {} does not exist",
            "Bus port {}: its bus system was deleted",
            "Station {}: bus system {} does not exist",
            "Station {}: its bus system was deleted",
            "PLC card {}: station {} does not exist",
            "PLC card {}: its station was deleted",
            "PLC card {}: rack {} of station {} does not exist",
            "PLC card {}: its rack was deleted",
            "Bus connection {} - {}: cable {} does not exist",
            "Bus connection {} - {}: a bus port was deleted",
            "Bus connection to {}: the station does not exist",
            "Station {}: configuration project {} does not exist",
            "Station {}: its configuration project was deleted",
        ],
        tr_const!("An object of the PLC hardware refers to another one that was deleted or renamed. Fix: choose an existing one in the PLC hardware, or create the missing one again."),
    ),
    (
        &[
            "Bus port {} exists more than once",
            "Address {} is used by {} and {}",
            "Station name {} is used {} times",
            "{}: slot {} of rack {} is used by {} and {}",
            "Address ranges of {} and {} overlap",
            "Configuration project name {} is used {} times",
            "CPU name {} is used by {} and {}",
        ],
        tr_const!("Two objects of the PLC hardware have the same name, address or slot, which the controller cannot tell apart. Fix: give one of them a free one."),
    ),
    (
        &[
            "PLC card {}: slot {} is beyond the {} slots of rack {} of {}",
            "{}: {} inputs used, the module has {}",
            "{}: {} outputs used, the module has {}",
            "{}: {} modules, the head has {} slots",
        ],
        tr_const!("More is used than the rack, the head station or the module has. Fix: move a card or a signal to another one, or choose a part with more slots or points."),
    ),
    (
        &[
            "Station {} is not connected to bus {}",
            "Device {} is not connected to bus {}",
            "Remote I/O {} has no controller",
            "PLC card {} is not assigned to a station",
        ],
        tr_const!("The PLC hardware is not complete: the controller cannot reach this device yet. Fix: draw the bus connection, or assign the card or station in the PLC hardware."),
    ),
];
