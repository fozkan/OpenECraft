//! 3D routing commands: routing rules, routing paths and reservations, the routed wires,
//! cables and tubes with their bundles, branches and shields, freezing routes for
//! production, and how they are laid in rooms (surface- or flush-mounted, the
//! installation zones).

use openecraft_core::panel::{self, Enclosure, EnclosureExt, Face};
use crate::builtin::common::{editable, enclosure_index, num_in, NO_MAX, PAGE};
use crate::params::{optional, param, Args, Kind, Param};
use crate::{Ctx, Info, Plugin, Registry};
use super::{add_ctx_commands, info, CtxSpec};
use openecraft_core::analysis::{Analysis, QueryDb};
use openecraft_core::{cable_ends, cable_numbering, cable_selection, cablegen};
use openecraft_core::cable_selection::Lack;
use openecraft_core::model::cable_ends::{EndBy, EndRule, EndRules};
use openecraft_core::model::cable_selection::{CableChoice, CableSelection};
use openecraft_core::core_rules;
use openecraft_core::model::connection::ConnectionKey;
use openecraft_core::model::line::{LineMedia, Shield, ShieldExtent};
use openecraft_core::model::routing3d::{ControlPoint, Joint, Surface};
use openecraft_core::model::wiring_rules::{Shape, WiringRule};
use openecraft_core::model::{Cable, CableLengthUnit, ConnectionEnd, Project};
use openecraft_core::netlist::{Connection, Netlist};
use openecraft_core::parts::Part;
use openecraft_core::{cable_voltage, shield_point, shield_symbol};
use openecraft_core::routing3d::{self, Class, DoorCrossing, InstallationZone, Laying, PathKind, ReserveMode, Reservation, RouteRule, RouteStep, RoutingPath, RuleTarget, ShieldEnds, Take, ZoneKind};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub struct Routing;

impl Plugin for Routing {
    fn info(&self) -> Info {
        info("routing", tr_const!("Routing"), tr_const!("Routing rules, paths, reservations, frozen routes and cable shields"))
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        add_ctx_commands(reg, CTX_COMMANDS)
    }
}

/// The commands of the area, run through a [`Ctx`]: those that read take `ctx.project()`, the
/// others change the project as typed ops.
pub static CTX_COMMANDS: &[CtxSpec] = &[
    CtxSpec {
        name: "wiring_rules",
        help: tr_const!("Shows the rules by which order_wiring wires the nets whose targets are not drawn, and sets those given. The first rule for a net counts; without one the net gets the shortest chain"),
        params: &[
            optional("rules", Kind::List, tr_const!("The rules in their order: objects with kind (type of potential: l, n, pe, dc_plus, dc_minus, signal or other) and potential (names separated by commas, * for any characters), which say the nets it is for, shape (chain: one after the other with the shortest wires; star: all from the first; drawn: in the order of the drawing), first (tag of the device that comes first, as in potential) and by_enclosure (in a chain the devices of an enclosure one after the other)")),
        ],
        run: wiring_rules,
    },
    CtxSpec {
        name: "order_wiring",
        help: tr_const!("Sets the wiring order of nets as the wiring_rules of the project say, without a rule to the chain with the shortest wires in the panel layout; nets with a wiring order set by hand only where wires names them, those with drawn targets, jumpers, cables or devices not placed never"),
        params: &[
            optional("wires", Kind::Ids, tr_const!("Ids of wires, one of each net (default: every net)")),
            optional("dry_run", Kind::Bool, tr_const!("Only list the new orders, change nothing")),
        ],
        run: order_wiring,
    },
    CtxSpec {
        name: "list_cable_parts",
        help: tr_const!("Lists cable parts available from the project and the built-in catalog"),
        params: &[],
        run: |c, a| list_cable_parts(c.project(), a),
    },
    CtxSpec {
        name: "list_routing",
        help: tr_const!("Lists the 3D routing: routed wires, cables and tubes with lengths and status, bundles, branches, shields, routing paths, changes and problems"),
        params: &[
            optional("kind", Kind::Str, tr_const!("Only wire, cable or tube")),
            optional("by_hand", Kind::Bool, tr_const!("Only those laid by hand or following another route")),
            optional("ways", Kind::Bool, tr_const!("With the way of each corner by corner, as show_route gives it")),
        ],
        run: |c, a| list_routing(c.project(), a),
    },
    CtxSpec {
        name: "list_cables",
        help: tr_const!("Lists the cables of the project with type, cores, cross-section, length, part and the number of wires assigned to them"),
        params: &[],
        run: |c, a| list_cables(c.project(), a),
    },
    CtxSpec {
        name: "apply_cable_part",
        help: tr_const!("Applies a catalog part to a cable, including cores, cross-section and declared outer diameter"),
        params: &[
            param("cable", Kind::Str, tr_const!("Cable tag")),
            param("part", Kind::Str, tr_const!("Part number")),
        ],
        run: apply_cable_part,
    },
    CtxSpec {
        name: "routing_rules",
        help: tr_const!("Shows the rules of the 3D routing and changes those given: grid, clearance, free air factor, segregation, bend radii, cut lengths, reserves, how lines are laid in rooms and the depth of slots and of lines in the floor"),
        params: &[
            optional("reuse_failed_searches", Kind::Bool, tr_const!("Reuse failed searches during one routing calculation")),
            optional("wires_3d", Kind::Bool, tr_const!("Route the wires in 3D as well (otherwise through the cable ducts)")),
            optional("fill_from_floor", Kind::Bool, tr_const!("Fill the cable ducts from their floor up (otherwise the wires lie as high as they come through the walls)")),
            optional("hinge_loop", Kind::Bool, tr_const!("Work out the loop of the wires round the hinge of a door (otherwise it counts as 150 mm; wires led by hand always have it)")),
            optional("jumpers_in_ducts", Kind::Bool, tr_const!("Lay the wires between two connection points of one device through the cable ducts (otherwise from point to point at the device)")),
            optional("grid", Kind::Num, tr_const!("Edge length of the routing grid in mm")),
            optional("point_grid", Kind::Num, tr_const!("Grid in mm the control points of all routes snap to in the views; 0: none")),
            optional("clearance", Kind::Num, tr_const!("Distance from devices, rails and busbars in mm")),
            optional("free_factor", Kind::Num, tr_const!("Cost of free air against ducts and routing paths")),
            optional("segregation", Kind::Num, tr_const!("Distance between power and signal or fluid in mm")),
            optional("segregation_factor", Kind::Num, tr_const!("Cost of running closer than the segregation distance")),
            optional("bend_wire", Kind::Num, tr_const!("Bend radius of wires as a multiple of the diameter")),
            optional("bend_cable", Kind::Num, tr_const!("Bend radius of cables as a multiple of the diameter")),
            optional("bend_tube", Kind::Num, tr_const!("Bend radius of tubes as a multiple of the diameter")),
            optional("cut_wire", Kind::Num, tr_const!("Cut lengths of wires rounded up to this step in mm")),
            optional("cut_cable", Kind::Num, tr_const!("Cut lengths of cables rounded up to this step in mm")),
            optional("cut_tube", Kind::Num, tr_const!("Cut lengths of tubes rounded up to this step in mm")),
            optional("cable_reserve", Kind::Num, tr_const!("Length added to each cable end in mm")),
            optional("pigtail", Kind::Num, tr_const!("Length of a shield pigtail in mm")),
            optional("laying", Kind::Str, LAYING),
            optional("slot_depth", Kind::Num, tr_const!("Depth of the slots in the walls for flush-mounted lines in mm")),
            optional("floor_depth", Kind::Num, tr_const!("Depth of the lines in the floor below its surface in mm")),
        ],
        run: routing_rules,
    },
    CtxSpec {
        name: "set_laying",
        help: tr_const!("Sets how a cable, wire or tube is laid in rooms: surface-mounted, flush-mounted in the walls along the installation zones, or in the floor; default: as the routing rules say"),
        params: &[
            param("item", Kind::Str, tr_const!("Key of the routed item: the cable tag, hose:from|to of a tube, from|to of a wire")),
            param("laying", Kind::Str, tr_const!("surface, wall, floor or default")),
        ],
        run: set_laying,
    },
    CtxSpec {
        name: "installation_zones",
        help: tr_const!("Lists the installation zones flush-mounted lines run in, changes, adds or removes one, or resets them to those of DIN 18015-3"),
        params: &[
            optional("name", Kind::Str, tr_const!("Name of the zone to change or add, e.g. ZW-m")),
            optional("kind", Kind::Str, tr_const!("above_floor, below_ceiling, beside_corners, beside_doors, beside_windows, floor or ceiling")),
            optional("from", Kind::Num, tr_const!("Start of the band in mm (above the floor, below the ceiling, beside the edge or away from the walls)")),
            optional("to", Kind::Num, tr_const!("End of the band in mm")),
            optional("on", Kind::Bool, tr_const!("Lines run in the zone")),
            optional("remove", Kind::Bool, tr_const!("Remove the zone")),
            optional("reset", Kind::Bool, tr_const!("Reset all zones to those of DIN 18015-3")),
        ],
        run: installation_zones,
    },
    CtxSpec {
        name: "add_routing_path",
        help: tr_const!("Adds a routing path (cable tray, tube guide) over the mounting plate that routes prefer"),
        params: &[
            param("enclosure", Kind::Str, ENCLOSURE),
            param("points", Kind::Points, tr_const!("Corner points on the mounting plate in mm")),
            optional("height", Kind::Num, tr_const!("Height above the mounting plate in mm (default 50)")),
            optional("width", Kind::Num, tr_const!("Width of the path in mm (default 50)")),
            optional("kind", Kind::Str, tr_const!("any, wires, cables or tubes")),
            optional("classes", Kind::Str, tr_const!("Allowed classes, comma separated: power, control, signal, fluid (default all)")),
            optional("reserve", Kind::Num, tr_const!("Share of the capacity kept free in percent")),
            optional("name", Kind::Str, tr_const!("Name")),
            optional("face", Kind::Str, super::panel::FACE),
        ],
        run: add_routing_path,
    },
    CtxSpec {
        name: "edit_routing_path",
        help: tr_const!("Changes a routing path: its corner points, height, width, kind, classes, reserve and name; closes it or gives it a set length"),
        params: &[
            param("enclosure", Kind::Str, ENCLOSURE),
            param("id", Kind::Int, tr_const!("ID of the routing path")),
            optional("points", Kind::Points, tr_const!("Corner points on the mounting plate in mm")),
            optional("height", Kind::Num, tr_const!("Height above the mounting plate")),
            optional("width", Kind::Num, tr_const!("Width in mm")),
            optional("kind", Kind::Str, tr_const!("any, wires, cables or tubes")),
            optional("classes", Kind::Str, tr_const!("Allowed classes, comma separated: power, control, signal, fluid (empty: all)")),
            optional("reserve", Kind::Num, tr_const!("Share of the capacity kept free in percent")),
            optional("name", Kind::Str, tr_const!("Name")),
            optional("closed", Kind::Bool, tr_const!("Closed: nothing is routed along it")),
            optional("length", Kind::Num, tr_const!("Length counted for what runs along it, in mm (0: as drawn)")),
            optional("preferred", Kind::Bool, tr_const!("Preferred: the routing takes a longer way along it")),
            optional("face", Kind::Str, super::panel::FACE),
        ],
        run: edit_routing_path,
    },
    CtxSpec {
        name: "add_routing_reservation",
        help: tr_const!("Reserves space over the mounting plate: kept free of routes, or for one class only"),
        params: &[
            param("enclosure", Kind::Str, ENCLOSURE),
            param("x", Kind::Num, tr_const!("Left edge on the mounting plate in mm")),
            param("y", Kind::Num, tr_const!("Top edge on the mounting plate in mm")),
            param("w", Kind::Num, tr_const!("Width in mm")),
            param("h", Kind::Num, tr_const!("Height in mm")),
            optional("mode", Kind::Str, tr_const!("keepout (default), power, control, signal or fluid")),
            optional("name", Kind::Str, tr_const!("Name")),
        ],
        run: add_routing_reservation,
    },
    CtxSpec {
        name: "remove_routing_object",
        help: tr_const!("Removes a routing path or reservation"),
        params: &[param("enclosure", Kind::Str, ENCLOSURE), param("id", Kind::Int, tr_const!("Id of the path or reservation"))],
        run: remove_routing_object,
    },
    CtxSpec {
        name: "list_route_rules",
        help: tr_const!("Lists the routing rules in the order of their priority: what each applies to, its steps through and round cable ducts and routing paths, and the problems of the rules"),
        params: &[],
        run: |c, a| list_route_rules(c.project(), a),
    },
    CtxSpec {
        name: "add_route_rule",
        help: tr_const!("Adds a routing rule for one wire (wire), or a general one for a potential, a class, all cables or all wires (exactly one of wire, potential, class and all): the cable ducts and routing paths they run through, in this order, and those they avoid. A general rule also holds for what is added later, in the line-ups its cable ducts and paths are in. The first rule has the highest priority; a step that cannot be followed is skipped and reported by the check route_rules"),
        params: &[optional("wire", Kind::Str, RULE_WIRE), RULE_POTENTIAL, RULE_CLASS, RULE_ALL, RULE_THROUGH, RULE_AVOID, optional("position", Kind::Int, tr_const!("Place in the list, from 1 (default: at the end)"))],
        run: add_route_rule,
    },
    CtxSpec {
        name: "edit_route_rule",
        help: tr_const!("Changes a routing rule: what it applies to (one of wire, potential, class and all), the cable ducts and routing paths to run through and those to avoid; what is not given stays"),
        params: &[param("id", Kind::Int, RULE_ID), optional("wire", Kind::Str, RULE_WIRE), RULE_POTENTIAL, RULE_CLASS, RULE_ALL, RULE_THROUGH, RULE_AVOID],
        run: edit_route_rule,
    },
    CtxSpec {
        name: "move_route_rule",
        help: tr_const!("Moves a routing rule in the list: where two rules disagree, the higher one wins"),
        params: &[param("id", Kind::Int, RULE_ID), param("position", Kind::Int, tr_const!("New place in the list, from 1"))],
        run: move_route_rule,
    },
    CtxSpec {
        name: "remove_route_rule",
        help: tr_const!("Removes a routing rule"),
        params: &[param("id", Kind::Int, RULE_ID)],
        run: remove_route_rule,
    },
    CtxSpec {
        name: "list_door_crossings",
        help: tr_const!("Lists the crossings of the door leaves, where wires, cables and tubes cross the hinge, and what is wrong with them"),
        params: &[optional("enclosure", Kind::Str, tr_const!("Enclosure (all if missing)"))],
        run: |c, a| list_door_crossings(c.project(), a),
    },
    CtxSpec {
        name: "add_door_crossing",
        help: tr_const!("Adds a crossing to a door leaf: where wires, cables and tubes are to cross the hinge from the door to the cabinet"),
        params: &[
            param("enclosure", Kind::Str, ENCLOSURE),
            param("y", Kind::Num, CROSSING_Y),
            optional("leaf", Kind::Int, tr_const!("Door leaf from the left, from 1 (needed for a door of several leaves)")),
            optional("width", Kind::Num, tr_const!("Width along the hinge in mm (default 50)")),
            optional("length", Kind::Num, CROSSING_LENGTH),
            optional("kind", Kind::Str, tr_const!("any, wires, cables or tubes")),
            optional("classes", Kind::Str, tr_const!("Allowed classes, comma separated: power, control, signal, fluid (default all)")),
            optional("name", Kind::Str, tr_const!("Name")),
        ],
        run: add_door_crossing,
    },
    CtxSpec {
        name: "edit_door_crossing",
        help: tr_const!("Changes a crossing of a door leaf; what is not given stays"),
        params: &[
            param("enclosure", Kind::Str, ENCLOSURE),
            param("id", Kind::Int, CROSSING_ID),
            optional("y", Kind::Num, CROSSING_Y),
            optional("leaf", Kind::Int, tr_const!("Door leaf from the left, from 1")),
            optional("width", Kind::Num, tr_const!("Width along the hinge in mm")),
            optional("length", Kind::Num, CROSSING_LENGTH),
            optional("kind", Kind::Str, tr_const!("any, wires, cables or tubes")),
            optional("classes", Kind::Str, tr_const!("Allowed classes, comma separated: power, control, signal, fluid (empty: all)")),
            optional("name", Kind::Str, tr_const!("Name")),
        ],
        run: edit_door_crossing,
    },
    CtxSpec {
        name: "remove_door_crossing",
        help: tr_const!("Removes a crossing of a door leaf"),
        params: &[param("enclosure", Kind::Str, ENCLOSURE), param("id", Kind::Int, CROSSING_ID)],
        run: remove_door_crossing,
    },
    CtxSpec {
        name: "freeze_routes",
        help: tr_const!("Freezes routes for production (kept by the recalculation while possible) or releases them"),
        params: &[
            optional("keys", Kind::Str, tr_const!("Keys of the routes, comma separated (all if missing)")),
            optional("release", Kind::Bool, tr_const!("Release instead of freeze")),
        ],
        run: freeze_routes,
    },
    CtxSpec {
        name: "show_route",
        help: tr_const!("Shows how one wire, cable or tube runs: its way corner by corner on the faces and in the cable ducts, its control points, what it follows and what follows it, its length, and what the routing found wrong; also the faces and cable ducts of its enclosures its control points can lie on. Read it before laying the route with lay_route"),
        params: &[
            param("key", Kind::Str, ROUTE_KEY),
            optional("surfaces", Kind::Bool, tr_const!("The faces and cable ducts its control points can lie on (true); false: the route alone")),
        ],
        run: |c, a| show_route(c.project(), a),
    },
    CtxSpec {
        name: "lay_route",
        help: tr_const!("Lays a wire, cable or tube by hand in one step: through the points given in their order, with two bends at most from one to the next, and others beside it that follow it. Replaces the control points it had. The answer shows the way that came out and the points and stretches that could not be laid like that"),
        params: &[
            param("key", Kind::Str, ROUTE_KEY),
            param("points", Kind::List, tr_const!("The points from the first end of the route on: [{\"face\": \"plate\", \"x\": 300, \"y\": 460}, {\"duct\": 12, \"side\": 1, \"x\": 120}, …] with enclosure, x, y, z, face, duct, side and slant as in add_control_point, and auto (true: the automatic routing lays the stretch to the point); without face, duct and z on the mounting plate, without y in the slot of a duct at the height of the nearer end of the route")),
            optional("enclosure", Kind::Str, tr_const!("Enclosure of the points that name none (if missing the first one the route runs through)")),
            optional("slant_end", Kind::Bool, tr_const!("The stretch from the last point to the end runs straight at any angle")),
            optional("auto_end", Kind::Bool, tr_const!("The automatic routing lays the stretch from the last point to the end, through the cable ducts where it takes them")),
            optional("exact", Kind::Bool, tr_const!("Leave the points where they are given instead of putting them on the control point grid")),
            optional("followers", Kind::List, tr_const!("Keys of the routes laid beside it, which go along with it from now on")),
        ],
        run: lay_route,
    },
    CtxSpec {
        name: "add_control_point",
        help: tr_const!("Adds a control point to the route of a wire, cable or tube, which is led through its control points with two bends at most from one to the next, keeping its bend radius and clear of everything. On a face of the enclosure (face) or in a slot of the wall of a cable duct (duct) it lies where it is given; free in space (neither) it is put where the route runs nearest to the point given"),
        params: &[
            param("key", Kind::Str, ROUTE_KEY),
            param("enclosure", Kind::Str, ENCLOSURE),
            param("x", Kind::Num, CONTROL_X),
            param("y", Kind::Num, CONTROL_Y),
            optional("z", Kind::Num, CONTROL_Z),
            optional("face", Kind::Str, CONTROL_FACE),
            optional("duct", Kind::Int, CONTROL_DUCT),
            optional("side", Kind::Int, CONTROL_SIDE),
            optional("before", Kind::Int, tr_const!("On a face or a duct: number of the control point it goes before, from 1 (after the last one if missing)")),
            optional("slant", Kind::Bool, CONTROL_SLANT),
        ],
        run: add_control_point,
    },
    CtxSpec {
        name: "move_control_point",
        help: tr_const!("Moves a control point of the route of a wire, cable or tube; the routing reports an error where the route cannot be led through it"),
        params: &[
            param("key", Kind::Str, ROUTE_KEY),
            param("index", Kind::Int, tr_const!("Number of the control point along the route, from 1")),
            param("enclosure", Kind::Str, ENCLOSURE),
            param("x", Kind::Num, CONTROL_X),
            param("y", Kind::Num, CONTROL_Y),
            optional("z", Kind::Num, CONTROL_Z),
            optional("face", Kind::Str, CONTROL_FACE),
            optional("duct", Kind::Int, CONTROL_DUCT),
            optional("side", Kind::Int, CONTROL_SIDE),
        ],
        run: move_control_point,
    },
    CtxSpec {
        name: "set_route_slant",
        help: tr_const!("Lets a stretch of a route laid by hand run straight at any angle, or in right angles again"),
        params: &[
            param("key", Kind::Str, ROUTE_KEY),
            param("index", Kind::Int, tr_const!("Number of the control point the stretch leads to, from 1; one more than there are for the stretch to the end of the route")),
            optional("slant", Kind::Bool, tr_const!("Slanted (true if missing) or in right angles")),
        ],
        run: set_route_slant,
    },
    CtxSpec {
        name: "follow_route",
        help: tr_const!("Lays a wire, cable or tube beside another one: it goes along when that one is laid another way, and takes over its control points when that one is deleted. With from and to it runs beside it only between these places; control points of its own before and after stay and lead it there and on, more are added with add_control_point. Without a leader, from and to it stops following and keeps its way as control points"),
        params: &[
            param("key", Kind::Str, ROUTE_KEY),
            optional("leader", Kind::Str, tr_const!("Key of the route it follows (if missing the one it follows already with from or to, otherwise it stops following)")),
            optional("from", Kind::Object, tr_const!("Where it goes over to the leader: a point as in lay_route, taken where the leader comes nearest to it; {} for the place nearest to its first end")),
            optional("to", Kind::Object, tr_const!("Where it leaves the leader: a point as in lay_route, taken where the leader comes nearest to it; {} for the place nearest to its last end")),
            optional("stretch", Kind::Int, tr_const!("Which of its stretches beside another route, from 1 (default 1). The number after the last one adds a further stretch beside the route leader, from from on, behind where it leaves the one before; the automatic routing lays the way between. Without leader, from and to a further stretch is removed")),
        ],
        run: follow_route,
    },
    CtxSpec {
        name: "stack_route",
        help: tr_const!("Puts a wire or cable under or over others in the cable ducts, which are filled from their floor up. Answers with its layer: lower ones lie under higher ones, 0 is that of all routes nothing is set for"),
        params: &[
            param("key", Kind::Str, ROUTE_KEY),
            param("place", Kind::Str, tr_const!("bottom, top, under, over (with other) or automatic")),
            optional("other", Kind::Str, tr_const!("Key of the route it is to lie under or over")),
        ],
        run: stack_route,
    },
    CtxSpec {
        name: "strip_cable",
        help: tr_const!("Strips the sheath of a cable at one end: the cable ends at the point given, from there its cores run on one by one to their connection points, through the slots of a cable duct where the cable is too thick for them. Each core is a route of its own that lay_route and follow_route take. Without a point the cores part at the device again. Answers with the cores and the length stripped (that of the longest core with its reserve, in whole steps)"),
        params: &[
            param("key", Kind::Str, tr_const!("The cable tag")),
            param("end", Kind::Int, tr_const!("The end of the cable: 1 or 2, as show_route gives from and to")),
            optional("point", Kind::Object, tr_const!("Where the sheath ends: a point as in lay_route")),
            optional("exact", Kind::Bool, tr_const!("Take the point as it is, not on the control point grid")),
        ],
        run: strip_cable,
    },
    CtxSpec {
        name: "remove_control_point",
        help: tr_const!("Removes a control point of the route of a wire, cable or tube, or all of them: the automatic routing lays it again and it follows no other route"),
        params: &[
            param("key", Kind::Str, ROUTE_KEY),
            optional("index", Kind::Int, tr_const!("Number of the control point along the route, from 1 (all if missing)")),
        ],
        run: remove_control_point,
    },
    CtxSpec {
        name: "set_cable_shield",
        help: tr_const!("Sets the shield and the outer diameter of a cable"),
        params: &[
            param("cable", Kind::Str, tr_const!("Cable tag")),
            optional("shielded", Kind::Bool, tr_const!("The cable has an overall shield")),
            optional("ends", Kind::Str, tr_const!("Shield connected at: both, first, second or none")),
            optional("diameter", Kind::Num, tr_const!("Outer diameter in mm, 0 = estimated")),
        ],
        run: set_cable_shield,
    },
    CtxSpec {
        name: "add_cable",
        help: tr_const!("Adds a cable to the project; assign wires to it with add_cable_definition"),
        params: &[
            optional("tag", Kind::Str, tr_const!("Cable tag, e.g. -W1; the next free one when not given")),
            optional("structure", Kind::Str, tr_const!("Structure of the next free tag, e.g. =A1+CAB1")),
            optional("part", Kind::Str, tr_const!("Part number of a cable part, which gives type, cores and cross-section")),
            CABLE_TYPE,
            CORES,
            CROSS_SECTION,
            VOLTAGE,
            LENGTH,
            FIXED_LENGTH,
            DESCRIPTION,
            MEDIA,
        ],
        run: add_cable,
    },
    CtxSpec {
        name: "set_cable",
        help: tr_const!("Changes type, cores, cross-section, length, description or medium of a cable; wires keep their place when the cores are renamed"),
        params: &[param("cable", Kind::Str, tr_const!("Cable tag")), CABLE_TYPE, CORES, CROSS_SECTION, VOLTAGE, LENGTH, FIXED_LENGTH, DESCRIPTION, MEDIA, MANUAL_PART, EXCHANGE_ENDS],
        run: set_cable,
    },
    CtxSpec {
        name: "delete_cable",
        help: tr_const!("Deletes a cable; its wires stay and lose cable and core"),
        params: &[
            param("cable", Kind::Str, tr_const!("Cable tag")),
            optional("id", Kind::Int, tr_const!("Id of the cable, for cables that share the tag (old files)")),
        ],
        run: delete_cable,
    },
    CtxSpec {
        name: "list_cable_cores",
        help: tr_const!("Lists the cores of a cable with their ids, the connections they carry, spare marks and shields, and compares them with its part: in_part (null: the part states no cores) and missing, the cores of the part the cable does not have"),
        params: &[param("cable", Kind::Str, tr_const!("Cable tag"))],
        run: |c, a| list_cable_cores(c.project(), a),
    },
    CtxSpec {
        name: "list_cable_voltages",
        help: tr_const!("Compares the rated voltage of the cables with the voltages of the potentials they carry: status pass, fail or not_verified, with open_connections, those whose potential states no voltage, and carries_up_to_v, what may be between two phases"),
        params: &[optional("cable", Kind::Str, tr_const!("Only this cable (tag)"))],
        run: |c, a| list_cable_voltages(c.project(), a),
    },
    CtxSpec {
        name: "assign_core",
        help: tr_const!("Assigns a core of a cable to a connection, or frees it; a connection is carried by one core only"),
        params: &[
            param("cable", Kind::Str, tr_const!("Cable tag")),
            param("core", Kind::Str, tr_const!("Core designation")),
            optional("connection", Kind::Str, tr_const!("Key of the connection as list_connections gives it; without it the core is freed")),
        ],
        run: assign_core,
    },
    CtxSpec {
        name: "standard_cable",
        help: tr_const!("Shows the standard cable of the project, or sets it: the connections crossed by a cable definition line drawn by hand get those of its cores that fit their kind, colour and cross-section. The new cable takes neither the part nor its type"),
        params: &[optional("part", Kind::Str, tr_const!("Part number of a cable, which comes into the project; empty: no standard cable, the cores are numbered"))],
        run: standard_cable,
    },
    CtxSpec {
        name: "reassign_cores",
        help: tr_const!("Puts the connections of a cable on its cores by rule: protective conductors on protective cores, shields on shields, and only cores that state the colour and cross-section a connection asks for. Names the connections no core fits, which stay where they are"),
        params: &[
            param("cable", Kind::Str, tr_const!("Cable tag")),
            optional("all", Kind::Bool, tr_const!("Reassign all in the order of the drawing; otherwise a connection on a core that fits stays there unless another one needs it")),
            optional("dry_run", Kind::Bool, tr_const!("Only list the cores, change nothing")),
        ],
        run: reassign_cores,
    },
    CtxSpec {
        name: "set_core_spare",
        help: tr_const!("Marks a core of a cable as spare (reserved, not used) or clears the mark"),
        params: &[
            param("cable", Kind::Str, tr_const!("Cable tag")),
            param("core", Kind::Str, tr_const!("Core designation")),
            param("spare", Kind::Bool, tr_const!("The core is a spare")),
        ],
        run: set_core_spare,
    },
    CtxSpec {
        name: "add_shield",
        help: tr_const!("Adds a shield to a cable: over all cores, over a group of cores or external"),
        params: &[
            param("cable", Kind::Str, tr_const!("Cable tag")),
            optional("extent", Kind::Str, tr_const!("What the shield covers: all, group, external or none (no shield)")),
            optional("cores", Kind::Str, tr_const!("Core designations a group shield covers, separated by blanks")),
            optional("name", Kind::Str, tr_const!("Name of the shield")),
        ],
        run: add_shield,
    },
    CtxSpec {
        name: "show_shield",
        help: tr_const!("Draws a shield at a cable definition line. With a name it is the shield of that name of the cable, on every page, over the cores the lines with this name cross"),
        params: &[
            PAGE,
            param("id", Kind::Num, tr_const!("Id of the cable definition line")),
            optional("name", Kind::Str, tr_const!("Name of the shield")),
            optional("shown", Kind::Bool, tr_const!("Draw the shield (default) or take it off the line; the cable keeps it")),
        ],
        run: show_shield,
    },
    CtxSpec {
        name: "remove_shield",
        help: tr_const!("Removes a shield of a cable"),
        params: &[param("cable", Kind::Str, tr_const!("Cable tag")), param("shield", Kind::Int, tr_const!("Id of the shield"))],
        run: remove_shield,
    },
    CtxSpec {
        name: "set_shield_point",
        help: tr_const!("Binds a cable shield symbol to a shield of a cable: its connections are those of the shield"),
        params: &[
            param("id", Kind::Int, tr_const!("Symbol id")),
            param("cable", Kind::Str, tr_const!("Cable tag")),
            optional("shield", Kind::Int, tr_const!("Id of the shield (without it the overall shield, else the only one)")),
        ],
        run: set_shield_point,
    },
    CtxSpec {
        name: "set_core_values",
        help: tr_const!("Sets the colour and cross-section of a core of a cable; empty takes the colour its designation names and the cross-section of the cable again"),
        params: &[
            param("cable", Kind::Str, tr_const!("Cable tag")),
            param("core", Kind::Str, tr_const!("Core designation")),
            optional("color", Kind::Str, tr_const!("Colour of the core, e.g. BU")),
            CROSS_SECTION,
        ],
        run: set_core_values,
    },
    CtxSpec {
        name: "set_core_pairs",
        help: tr_const!("Says which cores of a cable are twisted with each other: the pair index of each core, or groups of a size in the order of the cores, protective conductors left out"),
        params: &[
            param("cable", Kind::Str, tr_const!("Cable tag")),
            optional("pairs", Kind::Str, tr_const!("Pair index of each core in their order, separated by blanks, - for none, e.g. 1 1 2 2; empty: no pairs")),
            optional("size", Kind::Int, tr_const!("Cores of a group instead of pairs: 2 for pairs, 4 for star quads")),
        ],
        run: set_core_pairs,
    },
    CtxSpec {
        name: "unused_cores",
        help: tr_const!("Lists the cores of a cable that carry no connection, with their spare marks"),
        params: &[param("cable", Kind::Str, tr_const!("Cable tag"))],
        run: |c, a| unused_cores(c.project(), a),
    },
    CtxSpec {
        name: "select_line",
        help: tr_const!("Picks the part of a cable from a preselection list: the first with enough cores for its connections and spares, protective conductors on protective cores, never a thinner one or one for a lower voltage; the cores keep their connections"),
        params: &[
            param("cable", Kind::Str, tr_const!("Cable tag")),
            optional("parts", Kind::Str, tr_const!("Part numbers of the preselection list in order, separated by blanks; without it that of the project (cable_selection), or the cable parts of the project and the built-in catalog, the nearest cross-section and then the fewest cores first")),
            optional("spares", Kind::Int, tr_const!("Number of cores to leave free; without it as the project's settings say")),
            optional("dry_run", Kind::Bool, tr_const!("Only name the part, change nothing")),
        ],
        run: select_line,
    },
    CtxSpec {
        name: "generate_lines",
        help: tr_const!("Makes cables for the connections that have none, with their definition lines: one per pair of devices, one core per connection, the protective conductor on the green-yellow one. A further run replaces what the run before made; cables made by hand stay as they are"),
        params: &[
            optional("connections", Kind::Str, tr_const!("Keys of the connections as list_connections gives them, separated by blanks; without them every connection between devices of different locations")),
            optional("pages", Kind::Str, tr_const!("Only connections drawn on these pages (names, comma separated)")),
            optional("devices", Kind::Str, tr_const!("The connections of these devices to other ones, also within one location (tags, comma separated)")),
            optional("per_function", Kind::Bool, tr_const!("A cable for each symbol of a device behind the terminals, e.g. one for a motor and one for its brake")),
            optional("draw", Kind::Bool, tr_const!("Draw cable definition lines (on unless given)")),
            optional("number", Kind::Bool, tr_const!("Number the generated cables afterwards, as number_cables does")),
            optional("select", Kind::Bool, tr_const!("Then choose the parts of the generated cables, as select_cable_parts does")),
            optional("dry_run", Kind::Bool, tr_const!("Only list the cables it would make, change nothing")),
        ],
        run: generate_lines,
    },
    CtxSpec {
        name: "cable_length_unit",
        help: tr_const!("Shows the unit the lengths of cables are entered and reported in, or sets it. The lengths stay stored in metres, and the commands take and give metres"),
        params: &[optional("unit", Kind::Str, tr_const!("m (metres) or ft (feet)"))],
        run: cable_length_unit,
    },
    CtxSpec {
        name: "cable_selection",
        help: tr_const!("Shows the settings of the automatic cable selection and changes those given: the preselection list of cable parts and the cores to leave free"),
        params: &[
            optional("list", Kind::List, tr_const!("The preselection list in its order: objects with part (the part number) and max_voltage in V (0: that of the part); an empty list takes every cable part")),
            optional("spares", Kind::Int, tr_const!("Number of cores to leave free")),
            optional("spares_from", Kind::Int, tr_const!("Leave cores free only on cables with at least this many cores in use")),
        ],
        run: selection_settings,
    },
    CtxSpec {
        name: "cable_end_rules",
        help: tr_const!("Shows the rules that say which end of a cable is its source, and sets those given. The first rule that tells the ends apart decides; without one the source of the first connection of the cable is that of the cable"),
        params: &[
            optional("rules", Kind::List, tr_const!("The rules in their order: objects with by (terminal: the end at a terminal or plug; structure: the end whose structure identifiers come first; letters: the end whose device has one of the letters; tag: the end whose device tag comes first), letters (identifying letters separated by blanks) and end (source or target: what that end is)")),
            optional("default", Kind::Bool, tr_const!("Takes the rules of a new project")),
        ],
        run: cable_end_rules,
    },
    CtxSpec {
        name: "select_cable_parts",
        help: tr_const!("Chooses the parts of the generated cables from the preselection list (cable_selection). Names what could not be compared because data is missing, and the cables no part fits"),
        params: &[
            optional("cables", Kind::Str, tr_const!("Only these cables (tags, separated by blanks)")),
            optional("manual", Kind::Bool, tr_const!("Cables made by hand too")),
            optional("dry_run", Kind::Bool, tr_const!("Only name the parts, change nothing")),
        ],
        run: select_cable_parts,
    },
    CtxSpec {
        name: "delete_generated_cables",
        help: tr_const!("Deletes the cables made by generate_lines with their definition lines; cables made by hand stay"),
        params: &[GENERATED],
        run: delete_generated_cables,
    },
    CtxSpec {
        name: "keep_generated_cables",
        help: tr_const!("Makes cables of generate_lines manual ones, which its next run leaves alone"),
        params: &[GENERATED],
        run: keep_generated_cables,
    },
    CtxSpec {
        name: "number_cables",
        help: tr_const!("Gives the cables new tags in the order of the drawing, counted per structure and identifying letters; everything that names a cable follows. Cables shown on released pages keep theirs"),
        params: &[
            optional("start", Kind::Int, tr_const!("First number (1 unless given)")),
            optional("step", Kind::Int, tr_const!("Increment (1 unless given)")),
            optional("keep_existing", Kind::Bool, tr_const!("Only cables with a question mark in their tag get a number")),
            optional("keep_letters", Kind::Bool, tr_const!("Each cable keeps its identifying letters (on unless given); off, all take those of the project")),
            optional("manual_first", Kind::Bool, tr_const!("Cables made by hand are numbered before the generated ones")),
            optional("by_ends", Kind::Bool, tr_const!("Cables between the same two devices are numbered one after another")),
            GENERATED,
            optional("dry_run", Kind::Bool, tr_const!("Only list the new tags, change nothing")),
        ],
        run: number_cables,
    },
    CtxSpec {
        name: "move_cable_core",
        help: tr_const!("Moves a core of a cable before another core; wires keep their cores"),
        params: &[
            param("cable", Kind::Str, tr_const!("Cable tag")),
            param("core", Kind::Str, tr_const!("Core designation")),
            optional("before", Kind::Str, tr_const!("Core designation to put it before; without it: at the end")),
        ],
        run: |c, a| {
            c.edit(|prj| {
                let tag = a.req("cable");
                openecraft_core::ops::move_cable_core(prj, tag, a.req("core"), a.str("before"))?;
                Ok(prj.cable(tag).map(|c| cable_json(prj, c)).unwrap_or_default())
            })
        },
    },
];

const MANUAL_PART: Param = optional("manual_part", Kind::Bool, tr_const!("The part is chosen by hand only: the automatic selection leaves the cable alone"));
const EXCHANGE_ENDS: Param = optional("exchange_ends", Kind::Bool, tr_const!("Source and target of the cable are the other way round than cable_end_rules says"));
const GENERATED: Param = optional("cables", Kind::Str, tr_const!("Only these cables (tags, separated by blanks)"));
const MEDIA: Param = optional("media", Kind::Str, tr_const!("What the line bundles: cable, conduit, pipe, hose or busbar; the cores of a pipe or hose line carry hoses"));
const CABLE_TYPE: Param = optional("cable_type", Kind::Str, tr_const!("Cable type, e.g. H07RN-F"));
const CORES: Param = optional("cores", Kind::Str, tr_const!("Core designations separated by blanks, e.g. BN BK GY GNYE, or the number of cores with their cross-section: 4x1.5, 4G1.5 (one of them the protective conductor GNYE), 2x2x0.5 (pairs)"));
const CROSS_SECTION: Param = optional("cross_section", Kind::Str, tr_const!("Cross-section, e.g. 1.5 mm²"));
const VOLTAGE: Param = optional("voltage", Kind::Str, tr_const!("Rated voltage of the cable where it is not that of its part, e.g. 300/500 V; empty: that of the part"));
const LENGTH: Param = optional("length", Kind::Num, tr_const!("Length in m"));
const FIXED_LENGTH: Param = optional("fixed_length", Kind::Bool, tr_const!("The length is known, e.g. of a ready-made cable: planning the routes does not write over it"));
const DESCRIPTION: Param = optional("description", Kind::Str, tr_const!("Description"));

const ENCLOSURE: &str = tr_const!("Enclosure (location, e.g. +CAB1)");
const ROUTE_KEY: &str = tr_const!("Key of the routed item: the cable tag, hose:from|to of a tube, from|to of a wire (either way round) or its wire number where only one wire has it");
const CROSSING_ID: &str = tr_const!("ID of the door crossing");
const CROSSING_Y: &str = tr_const!("Middle of the crossing at the hinge, in mm from the top edge of the door");
const CROSSING_LENGTH: &str = tr_const!("Length of the loop round the hinge in mm (0: as without a crossing)");
const RULE_ID: &str = tr_const!("Id of the routing rule");
const RULE_WIRE: &str = tr_const!("The two ends of the wire, from|to, e.g. -K1:2|-X1:1");
const RULE_POTENTIAL: Param = optional("potential", Kind::Str, tr_const!("Potential whose wires the rule applies to, e.g. 24V (and the cables all of whose cores carry it)"));
const RULE_CLASS: Param = optional("class", Kind::Str, tr_const!("Class whose wires and cables the rule applies to: power, control or signal"));
const RULE_ALL: Param = optional("all", Kind::Str, tr_const!("cables or wires: the rule applies to all of them"));
const RULE_THROUGH: Param = optional("through", Kind::Str, tr_const!("Ids of the cable ducts and routing paths to run through, or segments of a harness (-WH1:S1), in order, and of the door crossings to take, comma separated"));
const RULE_AVOID: Param = optional("avoid", Kind::Str, tr_const!("Ids of the cable ducts, routing paths and door crossings to avoid, or segments of a harness (-WH1:S1), comma separated"));
const CONTROL_X: &str = tr_const!("X of the point in mm from the left of the enclosure");
const CONTROL_Y: &str = tr_const!("Y of the point in mm from the top of the enclosure");
const CONTROL_Z: &str = tr_const!("Z of the point in mm from the rear wall of the enclosure; on a face: how far it is lifted off it (0 if missing)");
const CONTROL_FACE: &str = tr_const!("Face of the enclosure the point lies on (plate, left, right, roof, bottom, door, …): x and y are from the left and the top of this face; points on the door lead a wire of a device there along it, the one nearest the hinge says at which height it crosses to the cabinet");
const CONTROL_DUCT: &str = tr_const!("Id of the cable duct through whose wall the route passes: x is along the duct from its start, y the height above its base");
const CONTROL_SIDE: &str = tr_const!("Wall of the cable duct: 1 left or upper (if missing), 2 right or lower");
const CONTROL_SLANT: &str = tr_const!("The stretch to the point runs straight at any angle, not in right angles");
const LAYING: &str = tr_const!("How lines are laid in rooms: surface, wall (flush-mounted in the walls) or floor");

fn rules_json(r: &routing3d::RoutingRules) -> Value {
    serde_json::to_value(r).unwrap_or(Value::Null)
}

fn routing_rules(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let r = &mut prj.layout.routing;
        for (name, field) in [("wires_3d", &mut r.wires_3d), ("fill_from_floor", &mut r.fill_from_floor), ("hinge_loop", &mut r.hinge_loop), ("jumpers_in_ducts", &mut r.jumpers_in_ducts)] {
            if let Some(v) = a.value(name).and_then(Value::as_bool) {
                *field = v;
            }
        }
        if let Some(v)=a.value("reuse_failed_searches").and_then(Value::as_bool) {r.reuse_failed_searches=v;}
        for (name, field) in [
            ("grid", &mut r.grid),
            ("point_grid", &mut r.point_grid),
            ("clearance", &mut r.clearance),
            ("free_factor", &mut r.free_factor),
            ("segregation", &mut r.segregation),
            ("segregation_factor", &mut r.segregation_factor),
            ("bend_wire", &mut r.bend_wire),
            ("bend_cable", &mut r.bend_cable),
            ("bend_tube", &mut r.bend_tube),
            ("cut_wire", &mut r.cut_wire),
            ("cut_cable", &mut r.cut_cable),
            ("cut_tube", &mut r.cut_tube),
            ("cable_reserve", &mut r.cable_reserve),
            ("pigtail", &mut r.pigtail),
        ] {
            if let Some(v) = num_in(a, name, 0.0, NO_MAX)? {
                *field = v;
            }
        }
        for (name, field, max) in [("slot_depth", &mut r.slot_depth, 200.0), ("floor_depth", &mut r.floor_depth, 300.0)] {
            if let Some(v) = num_in(a, name, 1.0, max)? {
                *field = v;
            }
        }
        if let Some(l) = a.str("laying") {
            r.laying = Laying::from_key(l).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown laying: {}", l)))?;
        }
        r.grid = r.grid.max(5.0);
        Ok(rules_json(r))
    })
}

fn set_laying(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let key = a.req("item").trim().to_string();
        if key.is_empty() {
            return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown item: {}", key)));
        }
        match a.req("laying").trim() {
            k if k.eq_ignore_ascii_case("default") => {
                prj.layout.laying.remove(key.as_str());
            }
            k => {
                let l = Laying::from_key(k).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown laying: {}", k)))?;
                prj.layout.laying.insert(key.into(), l);
            }
        }
        Ok(json!({ "default": prj.layout.routing.laying.key(), "items": prj.layout.laying.iter().map(|(k, l)| (k.to_string(), json!(l.key()))).collect::<serde_json::Map<_, _>>() }))
    })
}

fn zones_json(zones: &[InstallationZone]) -> Value {
    json!(zones.iter().map(|z| json!({ "name": z.name, "kind": z.kind.key(), "from": z.from, "to": z.to, "on": z.on })).collect::<Vec<_>>())
}

fn installation_zones(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let zones = &mut prj.layout.routing.zones;
        if a.flag("reset") {
            *zones = routing3d::german_zones();
        }
        if let Some(name) = a.str("name").map(str::trim).filter(|n| !n.is_empty()) {
            let k = match zones.iter().position(|z| z.name.eq_ignore_ascii_case(name)) {
                Some(k) => k,
                None if a.flag("remove") => return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No installation zone {}", name))),
                None => {
                    zones.push(InstallationZone { name: name.into(), on: true, ..Default::default() });
                    zones.len() - 1
                }
            };
            if a.flag("remove") {
                zones.remove(k);
                return Ok(zones_json(zones));
            }
            let mut z = zones[k].clone();
            if let Some(kind) = a.str("kind") {
                z.kind = ZoneKind::from_key(kind).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown zone kind: {}", kind)))?;
            }
            z.from = num_in(a, "from", 0.0, NO_MAX)?.unwrap_or(z.from);
            z.to = num_in(a, "to", 0.0, NO_MAX)?.unwrap_or(z.to);
            if let Some(on) = a.value("on").and_then(Value::as_bool) {
                z.on = on;
            }
            if z.to <= z.from {
                return Err(tr_fmt!("The zone {} ends before it starts", z.name));
            }
            zones[k] = z;
        }
        Ok(zones_json(zones))
    })
}

fn classes_arg(a: &Args) -> Result<Vec<Class>, String> {
    let Some(list) = a.str("classes") else { return Ok(Vec::new()) };
    crate::builtin::common::words(list).into_iter().map(|c| Class::from_key(c).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown class: {}", c)))).collect()
}

fn kind_arg(a: &Args) -> Result<Option<PathKind>, String> {
    a.str("kind").map(|k| PathKind::from_key(k).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown path kind: {}", k)))).transpose()
}

/// The face the points of a routing path are given on: the mounting plate by default.
fn path_face(e: &Enclosure, a: &Args) -> Result<Face, String> {
    Ok(super::panel::face_arg(e, a, "face")?.unwrap_or(Face::Plate))
}

/// Where the point `x`, `y` of the face, `z` above it, lies in the enclosure.
fn from_face(e: &Enclosure, face: Face, [x, y, z]: [f32; 3]) -> [f32; 3] {
    if face == Face::Plate { e.plate_point(openecraft_core::geom::p(x, y), z) } else { panel::face_point(e, face, [x, y, z]) }
}

/// The inverse of [`from_face`].
fn onto_face(e: &Enclosure, face: Face, q: [f32; 3]) -> [f32; 3] {
    if face != Face::Plate {
        return panel::point_on_face(e, face, q);
    }
    let (at, above) = e.over_plate(q);
    [at.x, at.y, above]
}

fn add_routing_path(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        let kind = kind_arg(a)?.unwrap_or_default();
        let classes = classes_arg(a)?;
        let height = a.num("height").unwrap_or(50.0);
        let e = &prj.layout.enclosures[ei];
        let face = path_face(e, a)?;
        let points: Vec<[f32; 3]> = a.points("points").into_iter().map(|[x, y]| from_face(e, face, [x, y, height])).collect();
        if points.len() < 2 {
            return Err(tr_fmt!("A routing path needs {} points at least", 2));
        }
        let id = prj.new_id();
        let name = a.str("name").map(String::from).unwrap_or_else(|| format!("P{}", prj.layout.enclosures[ei].paths.len() + 1));
        let path = RoutingPath { id, name, kind, points, width: num_in(a, "width", 1.0, NO_MAX)?.unwrap_or(50.0), classes, reserve: num_in(a, "reserve", 0.0, 90.0)?.unwrap_or(0.0), ..Default::default() };
        let out = serde_json::to_value(&path).unwrap_or(Value::Null);
        prj.layout.enclosures[ei].paths.push(path);
        Ok(out)
    })
}

fn edit_routing_path(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        let id = a.int("id").unwrap_or(0) as u64;
        let e = &prj.layout.enclosures[ei];
        let at = e.paths.iter().position(|x| x.id == id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No routing path {}", id)))?;
        let mut path = e.paths[at].clone();
        let (corners, height) = (a.points("points"), num_in(a, "height", 0.0, NO_MAX)?);
        if a.value("points").is_some() || height.is_some() {
            if path.face.is_some() {
                return Err(tr("A pipe run keeps its corners: remove it and add it anew").into());
            }
            let face = path_face(e, a)?;
            if a.value("points").is_some() {
                if corners.len() < 2 {
                    return Err(tr_fmt!("A routing path needs {} points at least", 2));
                }
                let height = height.unwrap_or_else(|| path.points.first().map_or(50.0, |q| onto_face(e, face, *q)[2]));
                path.points = corners.into_iter().map(|[x, y]| from_face(e, face, [x, y, height])).collect();
            } else if let Some(height) = height {
                path.points.iter_mut().for_each(|q| {
                    let [x, y, _] = onto_face(e, face, *q);
                    *q = from_face(e, face, [x, y, height]);
                });
            }
        }
        path.width = num_in(a, "width", 1.0, NO_MAX)?.unwrap_or(path.width);
        path.kind = kind_arg(a)?.unwrap_or(path.kind);
        if a.value("classes").is_some() {
            path.classes = classes_arg(a)?;
        }
        path.reserve = num_in(a, "reserve", 0.0, 90.0)?.unwrap_or(path.reserve);
        if let Some(name) = a.str("name") {
            path.name = name.into();
        }
        if let Some(closed) = a.value("closed").and_then(Value::as_bool) {
            path.closed = closed;
        }
        if let Some(preferred) = a.value("preferred").and_then(Value::as_bool) {
            path.preferred = preferred;
        }
        path.length = num_in(a, "length", 0.0, NO_MAX)?.unwrap_or(path.length);
        let out = serde_json::to_value(&path).unwrap_or(Value::Null);
        prj.layout.enclosures[ei].paths[at] = path;
        Ok(out)
    })
}

fn add_routing_reservation(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        let mode = match a.str("mode").map(|m| m.trim().to_ascii_lowercase()) {
            None => ReserveMode::Keepout,
            Some(m) if m == "keepout" => ReserveMode::Keepout,
            Some(m) => ReserveMode::For(Class::from_key(&m).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown class: {}", m)))?),
        };
        let (x, y, w, h) = (a.num("x").unwrap_or(0.0), a.num("y").unwrap_or(0.0), a.num("w").unwrap_or(0.0).abs(), a.num("h").unwrap_or(0.0).abs());
        let depth = prj.layout.enclosures[ei].depth;
        let id = prj.new_id();
        let name = a.str("name").map(String::from).unwrap_or_else(|| format!("R{}", prj.layout.enclosures[ei].reservations.len() + 1));
        let e = &prj.layout.enclosures[ei];
        let (min, far) = (e.plate_point(openecraft_core::geom::p(x, y), 0.0), e.plate_point(openecraft_core::geom::p(x + w, y + h), 0.0));
        let r = Reservation { id, name, min, max: [far[0], far[1], depth], mode };
        let out = serde_json::to_value(&r).unwrap_or(Value::Null);
        prj.layout.enclosures[ei].reservations.push(r);
        Ok(out)
    })
}

fn remove_routing_object(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        let id = a.int("id").unwrap_or(0) as u64;
        let e = &mut prj.layout.enclosures[ei];
        let before = e.paths.len() + e.reservations.len();
        e.paths.retain(|p| p.id != id);
        e.reservations.retain(|r| r.id != id);
        if e.paths.len() + e.reservations.len() == before {
            return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No routing path or reservation {}", id)));
        }
        Ok(json!({ "removed": id }))
    })
}

fn list_routing(prj: &Project, a: &Args) -> Result<Value, String> {
    let an = Analysis::build(prj);
    let r = &an.routing;
    let name = |k: usize| prj.layout.enclosures.get(k).map(|e| e.name.clone()).unwrap_or_default();
    let kind = a.str("kind").map(|k| k.trim().to_ascii_lowercase());
    let items: Vec<Value> = r
        .items
        .iter()
        .enumerate()
        .filter(|(_, i)| kind.as_deref().is_none_or(|k| i.kind.key() == k))
        .filter(|(_, i)| !a.flag("by_hand") || prj.layout.laying_rule(&i.key).is_some())
        .map(|(idx, i)| {
            let mut v = json!({
                "key": i.key,
                "kind": i.kind.key(),
                "label": i.label,
                "class": i.class.key(),
                "from": i.ends[0].tag,
                "to": i.ends[1].tag,
                "enclosures": i.enclosures.iter().map(|&k| name(k)).collect::<Vec<_>>(),
                "length_mm": (!i.partial).then(|| i.length.round()),
                "cut_mm": (!i.partial).then_some(i.cut),
                "part_length_mm": i.partial.then(|| i.length.round()),
                "free_air_mm": i.free.round(),
                "bends": i.bends,
                "diameter_mm": (i.diameter * 10.0).round() / 10.0,
                "shielded": i.shielded,
                "status": i.status_text(),
                "bundles": r.bundles_of(idx),
                "control_points": control_list(prj, &i.key),
                "through_control_points": !i.controls.is_empty(),
                "follows": prj.layout.control(&i.key).and_then(|c| c.follow).map(|f| f.to_string()),
                "layer": routing3d::manual::layer(&prj.layout, &i.key),
                "automatic_stretches": i.automatic.iter().map(|n| n + 1).collect::<Vec<_>>(),
                "missed_points": i.missed.iter().map(|n| n + 1).collect::<Vec<_>>(),
                "problem": i.control_error,
            });
            if let Some(o) = &i.obstacle {
                v["obstacle"] = json!({
                    "possible_bend_radius_mm": o.radius,
                    "item": o.item.as_ref().map(|(name, id)| json!({ "name": name, "id": id })),
                    "at": o.at.as_ref().map(|(e, q)| json!({ "enclosure": e, "x": q[0].round(), "y": q[1].round(), "z": q[2].round() })),
                });
            }
            if a.flag("ways") {
                v["way"] = json!(way_json(prj, i));
                v["on_door"] = json!(door_ways(prj, &an, i));
            }
            v
        })
        .collect();
    let bundles: Vec<Value> = r
        .bundles
        .iter()
        .map(|b| json!({ "items": b.items.iter().map(|&i| r.items[i].key.clone()).collect::<Vec<_>>(), "length_mm": b.length, "diameter_mm": (b.diameter * 10.0).round() / 10.0, "classes": b.classes.iter().map(|c| c.key()).collect::<Vec<_>>(), "cable_ties": b.ties.len() }))
        .collect();
    let branches: Vec<Value> = r.branches.iter().map(|b| json!({ "at": b.at, "bundles": b.bundles, "items": b.items })).collect();
    let shields: Vec<Value> = r
        .shields
        .iter()
        .map(|s| json!({ "cable": s.cable, "bus": s.bus, "ends": s.ends.iter().map(|e| json!({ "at": e.tag, "termination": e.termination.text() })).collect::<Vec<_>>() }))
        .collect();
    let is = |p: &openecraft_core::routing3d::PathUse, on: fn(&RoutingPath) -> bool| prj.layout.enclosures.get(p.enclosure).is_some_and(|e| e.paths.iter().any(|x| x.id == p.path && on(x)));
    let paths: Vec<Value> = r.paths.iter().map(|p| json!({ "enclosure": name(p.enclosure), "id": p.path, "closed": is(p, |x| x.closed), "preferred": is(p, |x| x.preferred), "items": p.items, "area_mm2": p.area.round(), "capacity_mm2": p.capacity.round() })).collect();
    let changes: Vec<Value> = r.changes.iter().map(|c| json!({ "key": c.key, "label": c.label, "frozen_mm": c.before.round(), "now_mm": c.after.map(f32::round) })).collect();
    let problems: Vec<&str> = r.problems.iter().map(|p| p.message.as_str()).collect();
    Ok(json!({ "items": items, "bundles": bundles, "branches": branches, "shields": shields, "paths": paths, "frozen": prj.layout.frozen.len(), "changes": changes, "problems": problems }))
}

fn rule_json(prj: &Project, n: usize, r: &RouteRule) -> Value {
    let steps: Vec<Value> = r
        .steps
        .iter()
        .map(|s| match s {
            RouteStep::Object { take, object } => {
                let found = openecraft_core::panel::route_rules::object_name(&prj.layout, *object);
                json!({
                    "take": if *take == Take::Through { "through" } else { "avoid" },
                    "object": object,
                    "enclosure": found.as_ref().map(|f| prj.layout.enclosures[f.0].name.clone()),
                    "name": found.map(|f| f.1),
                })
            }
            RouteStep::Segment { take, segment } => {
                let found = openecraft_core::harness::rules::segment(prj, *segment);
                json!({
                    "take": if *take == Take::Through { "through" } else { "avoid" },
                    "segment": segment,
                    "harness": found.map(|f| f.0.tag.clone()),
                    "name": found.map(|f| f.1.name.clone()),
                })
            }
            RouteStep::Point { point } => json!({ "point": point_json(prj, point) }),
            RouteStep::Beside { beside } => json!({ "beside": beside.route.as_str(), "from": beside.from.map(|p| point_json(prj, &p)), "to": beside.to.map(|p| point_json(prj, &p)) }),
        })
        .collect();
    let mut v = json!({ "position": n + 1, "id": r.id, "steps": steps });
    if r.slant_end {
        v["slant_end"] = json!(true);
    }
    if r.auto_end {
        v["auto_end"] = json!(true);
    }
    let (key, value) = match &r.applies_to {
        RuleTarget::Route(key) => (if r.lays() { "route" } else { "wire" }, key.as_str()),
        RuleTarget::Potential(p) => ("potential", p.as_str()),
        RuleTarget::Class(c) => ("class", c.key()),
        RuleTarget::Cables => ("all", "cables"),
        RuleTarget::Wires => ("all", "wires"),
    };
    v[key] = json!(value);
    v
}

fn list_route_rules(prj: &Project, _a: &Args) -> Result<Value, String> {
    let rules: Vec<Value> = prj.layout.route_rules.iter().enumerate().map(|(n, r)| rule_json(prj, n, r)).collect();
    let problems: Vec<String> = if rules.is_empty() {
        Vec::new()
    } else {
        let an = Analysis::build(prj);
        routing3d::manual::rule_problems(prj, &an).iter().map(|i| i.message()).collect()
    };
    Ok(json!({ "rules": rules, "problems": problems }))
}

/// The key of the wire `text` names (`from|to`, either way round).
fn rule_wire(prj: &Project, text: &str) -> Result<String, String> {
    let unknown = || crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No wire {} in the panel wiring", text));
    let (a, b) = text.split_once('|').map(|(a, b)| (a.trim(), b.trim())).ok_or_else(unknown)?;
    let an = Analysis::build(prj);
    let cable = match an.wiring.iter().find(|w| (w.from == a && w.to == b) || (w.from == b && w.to == a)) {
        Some(w) => w.cable.clone(),
        // One that is not in the panel layout can run in a harness.
        None => {
            let ends = |c: &openecraft_core::netlist::Connection| [c.a, c.b].map(|p| openecraft_core::netlist::pin_designation(prj, p));
            let c = an.connections.iter().filter(|c| !c.harness.is_empty()).find(|c| ends(c) == [a, b] || ends(c) == [b, a]).ok_or_else(unknown)?;
            c.cable.clone()
        }
    };
    if !cable.is_empty() {
        return Err(tr_fmt!("The wire {} is a core of the cable {}: a routing rule leads single wires only", text, cable));
    }
    Ok(format!("{a}|{b}"))
}

/// What the rule applies to as `wire`, `potential`, `class` or `all` give it; `None` when none of them is given.
fn rule_target(prj: &Project, a: &Args) -> Result<Option<RuleTarget>, String> {
    let given: Vec<(&str, String)> = ["wire", "potential", "class", "all"].into_iter().filter_map(|k| Some((k, a.str(k)?.trim().to_string()))).filter(|g| !g.1.is_empty()).collect();
    let (name, text) = match given.as_slice() {
        [] => return Ok(None),
        [one] => one,
        _ => return Err(tr("A routing rule applies to one of these: a wire, a potential, a class, all cables or all wires").into()),
    };
    Ok(Some(match *name {
        "wire" => RuleTarget::Route(rule_wire(prj, text)?.into()),
        "potential" => {
            let known = prj.potential(text).is_some() || Analysis::build(prj).connections.iter().any(|c| c.potential == *text);
            known.then(|| RuleTarget::Potential(text.clone())).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No potential {}", text)))?
        }
        "class" => match Class::from_key(text) {
            None => return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown class: {}", text))),
            Some(Class::Fluid) => return Err(tr("Routing rules lead wires and cables, no hoses").into()),
            Some(c) => RuleTarget::Class(c),
        },
        _ => match text.as_str() {
            "cables" => RuleTarget::Cables,
            "wires" => RuleTarget::Wires,
            _ => return Err(tr_fmt!("Not cables or wires: {}", text)),
        },
    }))
}

/// The steps of `take` given as `name`; none when it is not given.
fn rule_steps(prj: &Project, a: &Args, name: &str, take: Take) -> Result<Option<Vec<RouteStep>>, String> {
    let Some(list) = a.value(name).and_then(Value::as_str) else { return Ok(None) };
    let step = |w: &str| {
        // `-WH1:S1`: a segment of a harness.
        if let Some((tag, name)) = w.rsplit_once(':') {
            let h = prj.harnesses.iter().find(|h| h.tag == tag).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No harness {}", tag)))?;
            let segment = h.segments.iter().find(|s| s.name == name).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No segment {}", w)))?;
            return Ok(RouteStep::Segment { take, segment: segment.id });
        }
        if let Some(segment) = w.parse().ok().filter(|&id| openecraft_core::harness::rules::segment(prj, id).is_some()) {
            return Ok(RouteStep::Segment { take, segment });
        }
        let object = w.parse::<u64>().ok().filter(|&id| openecraft_core::panel::route_rules::object_name(&prj.layout, id).is_some());
        object.map(|object| RouteStep::Object { take, object }).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No cable duct, routing path or door crossing {}", w)))
    };
    crate::builtin::common::words(list).into_iter().map(step).collect::<Result<_, _>>().map(Some)
}

fn checked_steps(steps: Vec<RouteStep>) -> Result<Vec<RouteStep>, String> {
    if steps.is_empty() {
        return Err(tr("A routing rule needs a cable duct, routing path or door crossing to run through or to avoid").into());
    }
    let objects: Vec<u64> = steps.iter().filter_map(|s| match s {
        RouteStep::Object { object, .. } => Some(*object),
        RouteStep::Segment { segment, .. } => Some(*segment),
        _ => None,
    }).collect();
    match objects.iter().enumerate().find(|(n, o)| objects[..*n].contains(o)) {
        Some((_, o)) => Err(tr_fmt!("The routing rule names {} twice", o)),
        None => Ok(steps),
    }
}

fn rule_index(prj: &Project, a: &Args) -> Result<usize, String> {
    let id = a.int("id").unwrap_or(0);
    prj.layout.route_rules.iter().position(|r| i64::try_from(r.id) == Ok(id)).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No routing rule {}", id)))
}

/// The place `position` (from 1) in a list of `len` rules; past its end: the end.
fn rule_place(a: &Args, len: usize) -> Result<usize, String> {
    match a.int("position") {
        None => Ok(len),
        Some(n) if n >= 1 => Ok((n as usize - 1).min(len)),
        Some(n) => Err(tr_fmt!("No place {} in the list of routing rules", n)),
    }
}

fn add_route_rule(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let applies_to = rule_target(prj, a)?.ok_or_else(|| tr("A routing rule applies to one of these: a wire, a potential, a class, all cables or all wires").to_string())?;
        let mut steps = rule_steps(prj, a, "through", Take::Through)?.unwrap_or_default();
        steps.extend(rule_steps(prj, a, "avoid", Take::Avoid)?.unwrap_or_default());
        let steps = checked_steps(steps)?;
        let mut at = rule_place(a, prj.layout.route_rules.len())?;
        // The ducts of a wire come before the points it is laid through by hand.
        if let (None, RuleTarget::Route(key)) = (a.int("position"), &applies_to) {
            let lays = |r: &RouteRule| r.stands_alone() && r.route().is_some_and(|k| openecraft_core::model::routing3d::same_wire(k.as_str(), key.as_str()));
            at = prj.layout.route_rules.iter().position(lays).unwrap_or(at);
        }
        let rule = RouteRule { id: prj.new_id(), applies_to, steps, ..Default::default() };
        prj.layout.route_rules.insert(at, rule);
        Ok(rule_json(prj, at, &prj.layout.route_rules[at]))
    })
}

fn edit_route_rule(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let at = rule_index(prj, a)?;
        let mut rule = prj.layout.route_rules[at].clone();
        if rule.lays() {
            return Err(tr_fmt!("Routing rule {} lays a route by hand: change its control points instead", at + 1));
        }
        if let Some(applies_to) = rule_target(prj, a)? {
            rule.applies_to = applies_to;
        }
        for (name, take) in [("through", Take::Through), ("avoid", Take::Avoid)] {
            if let Some(steps) = rule_steps(prj, a, name, take)? {
                rule.steps.retain(|s| !matches!(s, RouteStep::Object { take: t, .. } | RouteStep::Segment { take: t, .. } if *t == take));
                let from = if take == Take::Through { 0 } else { rule.steps.len() };
                rule.steps.splice(from..from, steps);
            }
        }
        rule.steps = checked_steps(rule.steps)?;
        prj.layout.route_rules[at] = rule;
        Ok(rule_json(prj, at, &prj.layout.route_rules[at]))
    })
}

fn move_route_rule(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let at = rule_index(prj, a)?;
        let to = rule_place(a, prj.layout.route_rules.len() - 1)?;
        let rule = prj.layout.route_rules.remove(at);
        prj.layout.route_rules.insert(to, rule);
        Ok(rule_json(prj, to, &prj.layout.route_rules[to]))
    })
}

fn remove_route_rule(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let at = rule_index(prj, a)?;
        // (The other routes laid by hand stay where they lie.)
        if prj.layout.route_rules[at].lays() {
            let an = Analysis::build(prj);
            routing3d::manual::remember(prj, &an.routing);
        }
        let rule = prj.layout.route_rules.remove(at);
        Ok(json!({ "removed": rule.id }))
    })
}

fn crossing_json(e: &openecraft_core::panel::Enclosure, c: &DoorCrossing) -> Value {
    let classes: Vec<&str> = c.classes.iter().map(|c| c.key()).collect();
    json!({ "enclosure": e.name, "id": c.id, "name": c.name, "leaf": c.leaf + 1, "y": c.y, "width": c.width, "length": c.length, "kind": c.kind.key(), "classes": classes })
}

fn list_door_crossings(prj: &Project, a: &Args) -> Result<Value, String> {
    let only = a.str("enclosure").map(|name| enclosure_index(prj, name)).transpose()?;
    let shown = prj.layout.enclosures.iter().enumerate().filter(|(ei, _)| only.is_none_or(|o| o == *ei));
    let crossings: Vec<Value> = shown.flat_map(|(_, e)| e.door_crossings.iter().map(|c| crossing_json(e, c))).collect();
    let problems: Vec<String> = openecraft_core::panel::crossings::problems(prj)
        .iter()
        .filter(|i| only.is_none_or(|ei| prj.layout.enclosures[ei].door_crossings.iter().any(|c| i.objects.contains(&c.id))))
        .map(|i| i.message())
        .collect();
    Ok(json!({ "crossings": crossings, "problems": problems }))
}

fn crossing_index(prj: &Project, ei: usize, a: &Args) -> Result<usize, String> {
    let id = a.int("id").unwrap_or(0);
    prj.layout.enclosures[ei].door_crossings.iter().position(|c| i64::try_from(c.id) == Ok(id)).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No door crossing {}", id)))
}

/// The leaf `leaf` (from 1) of the door as an index.
fn crossing_leaf(prj: &Project, ei: usize, a: &Args) -> Result<Option<usize>, String> {
    let Some(leaf) = a.int("leaf") else { return Ok(None) };
    let e = &prj.layout.enclosures[ei];
    let index = usize::try_from(leaf).ok().and_then(|n| n.checked_sub(1)).filter(|n| *n < openecraft_core::panel::crossings::leaf_count(e));
    index.map(Some).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("{} has no door leaf {}", e.name, leaf)))
}

fn add_door_crossing(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        let e = &prj.layout.enclosures[ei];
        let leaf = match (crossing_leaf(prj, ei, a)?, openecraft_core::panel::crossings::leaf_count(e)) {
            (Some(leaf), _) => leaf,
            (None, 0) => return Err(tr_fmt!("{} has no door", e.name)),
            (None, 1) => 0,
            (None, n) => return Err(tr_fmt!("The door of {} has {} leaves: name one with leaf", e.name, n)),
        };
        // The first name no crossing of the enclosure has: after a removal the number of them may be taken.
        let free = || (1..).map(|n| format!("C{n}")).find(|name| e.door_crossings.iter().all(|c| &c.name != name)).unwrap_or_default();
        let name = a.str("name").map(String::from).unwrap_or_else(free);
        let crossing = DoorCrossing {
            id: prj.new_id(),
            name,
            leaf,
            y: num_in(a, "y", 0.0, NO_MAX)?.unwrap_or(0.0),
            width: num_in(a, "width", 1.0, NO_MAX)?.unwrap_or(50.0),
            length: num_in(a, "length", 0.0, NO_MAX)?.unwrap_or(0.0),
            kind: kind_arg(a)?.unwrap_or_default(),
            classes: classes_arg(a)?,
        };
        let e = &mut prj.layout.enclosures[ei];
        let out = crossing_json(e, &crossing);
        e.door_crossings.push(crossing);
        Ok(out)
    })
}

fn edit_door_crossing(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        let at = crossing_index(prj, ei, a)?;
        let mut c = prj.layout.enclosures[ei].door_crossings[at].clone();
        c.leaf = crossing_leaf(prj, ei, a)?.unwrap_or(c.leaf);
        c.y = num_in(a, "y", 0.0, NO_MAX)?.unwrap_or(c.y);
        c.width = num_in(a, "width", 1.0, NO_MAX)?.unwrap_or(c.width);
        c.length = num_in(a, "length", 0.0, NO_MAX)?.unwrap_or(c.length);
        c.kind = kind_arg(a)?.unwrap_or(c.kind);
        if a.value("classes").is_some() {
            c.classes = classes_arg(a)?;
        }
        if let Some(name) = a.str("name") {
            c.name = name.into();
        }
        let e = &mut prj.layout.enclosures[ei];
        let out = crossing_json(e, &c);
        e.door_crossings[at] = c;
        Ok(out)
    })
}

fn remove_door_crossing(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        let at = crossing_index(prj, ei, a)?;
        let crossing = prj.layout.enclosures[ei].door_crossings.remove(at);
        Ok(json!({ "removed": crossing.id }))
    })
}

fn freeze_routes(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let keys: Vec<String> = a.str("keys").map(|k| k.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()).unwrap_or_default();
        if a.flag("release") {
            let n = routing3d::release(prj, &keys);
            return Ok(json!({ "released": n, "frozen": prj.layout.frozen.len() }));
        }
        let an = Analysis::build(prj);
        if let Some(k) = keys.iter().find(|k| an.routing.item(k).is_none_or(|i| !i.routed())) {
            return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No routed item {}", k)));
        }
        let n = routing3d::freeze(prj, &an.routing, &keys);
        Ok(json!({ "frozen": n, "total": prj.layout.frozen.len() }))
    })
}

/// The control points of route `key`: the enclosure each is relative to and where.
fn control_list(prj: &Project, key: &str) -> Vec<Value> {
    let Some(c) = prj.layout.control(key) else { return Vec::new() };
    c.points.iter().map(|p| point_json(prj, p)).collect()
}

fn rounded(v: f32) -> f32 {
    (v * 10.0).round() / 10.0
}

fn point_json(prj: &Project, p: &ControlPoint) -> Value {
    let e = prj.layout.enclosures.iter().find(|e| e.id == p.enclosure);
    let mut v = json!({ "enclosure": e.map(|e| e.name.clone()).unwrap_or_default(), "at": p.at.map(rounded) });
    match p.on {
        Some(Surface::Face(f)) => v["face"] = json!(e.map_or_else(|| f.key().to_string(), |e| e.face_key(f))),
        Some(Surface::Duct(id, side)) => (v["duct"], v["side"]) = (json!(id), json!(side + 1)),
        None => {}
    }
    if p.slant {
        v["slant"] = json!(true);
    }
    if p.auto {
        v["auto"] = json!(true);
    }
    if let Some(j) = p.joint {
        v["follows"] = json!(match j {
            Joint::From => "from",
            Joint::To => "to",
        });
    }
    v
}

/// The corners of the route: where each lies on a surface and in its enclosure.
fn way_json(prj: &Project, it: &routing3d::RoutedItem) -> Vec<Value> {
    let corner = |(p, q): (ControlPoint, [f32; 3])| {
        let mut v = point_json(prj, &p);
        v["in_enclosure"] = json!(q.map(rounded));
        v
    };
    routing3d::manual::way(prj, it).into_iter().map(corner).collect()
}

/// The control points of the route on a face where something stands: it passes in front.
fn in_front(prj: &Project, it: &routing3d::RoutedItem) -> Vec<Value> {
    let points = prj.layout.control(&it.key).map_or(Vec::new(), |c| c.points);
    let (half, clearance) = (it.diameter / 2.0, prj.layout.routing.clearance.max(0.0));
    let shown = |(n, p): (usize, &ControlPoint)| {
        let e = prj.layout.enclosures.iter().find(|e| e.id == p.enclosure)?;
        let item = routing3d::manual::stands_at(e, p, half, clearance)?;
        let Some(Surface::Face(face)) = p.on else { return None };
        Some(json!({ "point": n + 1, "device": item.tag, "from_face_mm": rounded(routing3d::manual::rest_depth(e, face, p.at[0], p.at[1], half, clearance)) }))
    };
    points.iter().enumerate().filter_map(shown).collect()
}

/// The enclosure the points of a route lie in that name none: the first one it runs through.
fn home_of(prj: &Project, it: &routing3d::RoutedItem) -> String {
    let k = it.enclosures.first().copied().or_else(|| it.ends.iter().find_map(|e| e.enclosure));
    k.and_then(|k| prj.layout.enclosures.get(k)).map(|e| e.name.clone()).unwrap_or_default()
}

/// The key of the route `given` names: its key, that of a wire with its ends the other way
/// round, or the number of a wire that is the only one of this number.
fn key_of(an: &Analysis, given: &str) -> Result<String, String> {
    let there = |k: &str| an.routing.item(k).map(|i| i.key.to_string());
    if let Some(k) = there(given).or_else(|| given.split_once('|').and_then(|(a, b)| there(&format!("{b}|{a}")))) {
        return Ok(k);
    }
    let mut wires: Vec<String> = an.wiring.iter().filter(|w| !given.is_empty() && w.number == given).filter_map(|w| there(&routing3d::wire_key(w))).collect();
    wires.sort();
    wires.dedup();
    match wires.len() {
        0 => Err(no_route(given)),
        1 => Ok(wires.remove(0)),
        _ => Err(tr_fmt!("Several wires have the number {}: {}", given, wires.join(", "))),
    }
}

/// How the route `key` runs in the analysis: what a command that lays it answers with.
fn route_json(prj: &Project, an: &Analysis, key: &str) -> Value {
    let Some(it) = an.routing.item(key) else { return Value::Null };
    let numbers = |list: &[usize]| list.iter().map(|n| n + 1).collect::<Vec<_>>();
    // Why it has no way, as the routing reports it.
    let no_way = || an.routing.problems.iter().find(|p| !it.routed() && p.level == routing3d::Level::Error && p.message.contains(&format!(" {} ", it.label))).map(|p| p.message.clone());
    json!({
        "key": it.key,
        "kind": it.kind.key(),
        "from": it.ends[0].tag,
        "to": it.ends[1].tag,
        "status": it.status_text(),
        "length_mm": (!it.partial).then(|| it.length.round()),
        "part_length_mm": it.partial.then(|| it.length.round()),
        "bends": it.bends,
        "diameter_mm": rounded(it.diameter),
        "bend_radius_mm": rounded(it.bend_radius),
        "laid_radius_mm": rounded(it.radii.iter().copied().filter(|r| *r > 0.0).fold(it.bend_radius, f32::min)),
        "control_points": control_list(prj, key),
        "follows": it.follows,
        "layer": routing3d::manual::layer(&prj.layout, key),
        "followers": an.routing.items.iter().filter(|i| i.follows.as_deref() == Some(key)).map(|i| i.key.clone()).collect::<Vec<_>>(),
        "missed_points": numbers(&it.missed),
        "automatic_stretches": numbers(&it.automatic),
        "in_front": in_front(prj, it),
        "stripped_mm": it.stripped,
        "cores": an.routing.items.iter().filter_map(|i| i.core.as_ref().filter(|c| c.cable == key).map(|c| json!({ "key": i.key, "core": c.core, "end": c.end + 1, "status": i.status_text(), "length_mm": i.length.round() }))).collect::<Vec<_>>(),
        "core_of": it.core.as_ref().map(|c| c.cable.clone()),
        "problem": it.control_error.clone().or_else(no_way),
        "way": way_json(prj, it),
        "on_door": door_ways(prj, an, it),
    })
}

/// The ways of the route along the doors, from its device there to the hinge.
fn door_ways(prj: &Project, an: &Analysis, it: &routing3d::RoutedItem) -> Vec<Value> {
    let ends: Vec<(usize, &panel::Route)> = match it.wire.and_then(|wi| an.wiring.get(wi)) {
        Some(w) => [(w.enclosure, &w.door_routes.0), (w.last_enclosure(), &w.door_routes.1)].into_iter().filter_map(|(k, r)| r.as_ref().map(|r| (k, r))).collect(),
        None => it.ends.iter().filter_map(|e| Some((e.enclosure?, &e.door.as_ref()?.route))).filter(|(_, r)| !r.points.is_empty()).collect(),
    };
    ends.into_iter().map(|(k, r)| json!({ "enclosure": prj.layout.enclosures[k].name, "way": r.points.iter().map(|q| [rounded(q.x), rounded(q.y)]).collect::<Vec<_>>() })).collect()
}

/// Changes how the route `key` is laid with `f` and answers with what it returns and the way
/// that comes out: only the routes this changes are searched again for it.
fn relay(ctx: &mut Ctx, a: &Args, f: impl Fn(&mut Project, &Analysis, &str) -> Result<Value, String>) -> Result<Value, String> {
    ctx.edit(|prj| {
        let mut db = QueryDb::default();
        let before = db.analyse(prj);
        let given = a.req("key");
        let key = &match key_of(&before, given) {
            Ok(key) => key,
            // Of a route that is gone: what is set for it can still be changed and removed.
            Err(_) if routing3d::manual::control(&prj.layout, given).is_some() => given.to_string(),
            Err(e) => return Err(e),
        };
        let mut out = f(prj, &before, key)?;
        let after = db.analyse_kept(prj, &before.routing);
        let laid = !after.routes_pending || after.routing.rerouted.iter().any(|k| k == key);
        let after = if laid { after } else { db.analyse(prj) };
        out["key"] = json!(key);
        out["control_points"] = json!(control_list(prj, key));
        out["route"] = route_json(prj, &after, key);
        Ok(out)
    })
}

fn no_route(key: &str) -> String {
    crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No routed wire, cable or tube {}", key))
}

fn show_route(prj: &Project, a: &Args) -> Result<Value, String> {
    let an = Analysis::build(prj);
    let key = key_of(&an, a.req("key"))?;
    let it = an.routing.item(&key).ok_or_else(|| no_route(&key))?;
    let mut out = route_json(prj, &an, &it.key);
    if a.value("surfaces").and_then(Value::as_bool) == Some(false) {
        return Ok(out);
    }
    let mut within = it.enclosures.clone();
    if within.is_empty() {
        within.extend(it.ends.iter().filter_map(|e| e.enclosure));
        within.dedup();
    }
    let surfaces = within.iter().filter_map(|&k| prj.layout.enclosures.get(k)).map(|e| {
        let faces = routing3d::manual::faces(e);
        let ducts = e.items.iter().filter(|i| i.kind == panel::ItemKind::Duct && faces.contains(&i.face));
        json!({
            "enclosure": e.name,
            "faces": faces.iter().map(|f| {
                let (w, h) = e.face_size(*f);
                json!({ "face": e.face_key(*f), "width": rounded(w), "height": rounded(h) })
            }).collect::<Vec<_>>(),
            "ducts": ducts.map(|d| json!({ "duct": d.id, "face": e.face_key(d.face), "x": d.x, "y": d.y, "width": d.w, "height": d.h, "depth": d.d })).collect::<Vec<_>>(),
        })
    });
    out["surfaces"] = json!(surfaces.collect::<Vec<_>>());
    out["point_grid_mm"] = json!(prj.layout.routing.point_grid);
    Ok(out)
}

/// The fields of a point of `lay_route`.
const POINT_FIELDS: [&str; 12] = ["enclosure", "x", "y", "z", "at", "face", "duct", "side", "slant", "auto", "in_enclosure", "follows"];

/// The types of those a caller gives.
const POINT_TYPES: [Param; 10] = [
    optional("enclosure", Kind::Str, ""),
    optional("x", Kind::Num, ""),
    optional("y", Kind::Num, ""),
    optional("z", Kind::Num, ""),
    optional("at", Kind::List, ""),
    optional("face", Kind::Str, ""),
    optional("duct", Kind::Int, ""),
    optional("side", Kind::Int, ""),
    optional("slant", Kind::Bool, ""),
    optional("auto", Kind::Bool, ""),
];

/// The coordinate `name` of a point, 0 where it is left out.
fn coordinate(a: &Args, name: &str) -> Result<f32, String> {
    Ok(num_in(a, name, -NO_MAX, NO_MAX)?.unwrap_or(0.0))
}

/// The point `v` of `lay_route`, in the enclosure `home` where it names none; one in the slot
/// of a duct without `y` as high as the nearer one of the `ends` of the route.
fn point_of(prj: &Project, v: &Value, home: &str, ends: &[[f32; 3]], exact: bool) -> Result<ControlPoint, String> {
    let mut m = v.as_object().cloned().ok_or_else(|| tr("each point is an object with x and y").to_string())?;
    if let Some(k) = m.keys().find(|k| !POINT_FIELDS.contains(&k.as_str())) {
        return Err(tr_fmt!("a point has no field {}", k));
    }
    // As for the parameters of a command, null is left out.
    m.retain(|_, v| !v.is_null());
    let typed = m.iter().filter(|(k, _)| POINT_TYPES.iter().any(|p| p.name == k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
    crate::params::check(&POINT_TYPES, &typed)?;
    // As the commands show it.
    if let Some(at) = m.remove("at") {
        for (name, v) in ["x", "y", "z"].into_iter().zip(at.as_array().into_iter().flatten()) {
            m.entry(name).or_insert_with(|| v.clone());
        }
    }
    m.entry("enclosure").or_insert_with(|| json!(home));
    let mut least = None;
    let e = &prj.layout.enclosures[enclosure_index(prj, m["enclosure"].as_str().unwrap_or_default())?];
    let duct = m.get("duct").and_then(Value::as_u64).and_then(|id| e.item(id));
    if let Some(v) = m.get("duct").filter(|_| duct.is_none_or(|d| d.kind != panel::ItemKind::Duct)) {
        return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No cable duct {}", v)));
    }
    if !m.contains_key("y") {
        if let Some(d) = duct {
            let (rim, top, _) = panel::duct_walls(d);
            let along = m.get("x").and_then(Value::as_f64).unwrap_or(0.0) as f32;
            let at = if d.w >= d.h { [d.x + along, d.y + d.h / 2.0] } else { [d.x + d.w / 2.0, d.y + along] };
            let off = |q: &[f32; 3]| (q[0] - at[0]).hypot(q[1] - at[1]);
            let o = panel::positions(&prj.layout)[prj.layout.enclosures.iter().position(|x| x.id == e.id).unwrap_or(0)];
            let near = ends.iter().map(|q| panel::point_on_face(e, d.face, [q[0] - o[0], q[1] - o[1], q[2] - o[2]])).min_by(|a, b| off(a).total_cmp(&off(b)));
            let height = near.map_or((rim + top) / 2.0, |q| (q[2] - d.z).clamp(rim, top));
            least = Some((height, top));
            m.insert("y".into(), json!(height));
        }
    }
    if ["x", "y"].iter().any(|k| m.get(*k).and_then(Value::as_f64).is_none()) {
        return Err(tr("each point is an object with x and y").to_string());
    }
    if !["face", "duct", "z"].iter().any(|k| m.contains_key(*k)) {
        if e.is_room() {
            return Err(tr_fmt!("{} is a room: name the face its points lie on", e.name));
        }
        m.insert("face".into(), json!(e.face_key(routing3d::manual::faces(e)[0])));
    }
    let args = Args(&m);
    let point = match control_on(prj, &args)? {
        Some(point) => point,
        None => {
            let at = [coordinate(&args, "x")?, coordinate(&args, "y")?, coordinate(&args, "z")?];
            ControlPoint { enclosure: e.id, at, on: None, slant: args.flag("slant"), ..Default::default() }
        }
    };
    let point = ControlPoint { auto: args.flag("auto") && !point.slant, ..point };
    if exact {
        return Ok(point);
    }
    let mut point = routing3d::manual::on_grid(prj, point, [true; 2]);
    // No lower than the bend out of the connection point ends.
    if let Some((height, top)) = least {
        let up = prj.layout.routing.point_grid;
        if point.at[1] < height - 0.01 && point.at[1] + up <= top {
            point.at[1] += up;
        }
    }
    Ok(point)
}

/// Where a route bends first out of its ends; a core of a cable out of its connection point
/// only, its other end lies in the cable duct already.
fn ways_out(prj: &Project, an: &Analysis, it: &routing3d::RoutedItem) -> Vec<[f32; 3]> {
    let pos = panel::positions(&prj.layout);
    let out = |e: &routing3d::End| e.place(&pos).map(|q| std::array::from_fn(|k| q[k] + e.leave.map_or(0.0, |d| d[k]) * it.bend_radius));
    match routing3d::wire_ends(prj, &an.connections, &it.key).filter(|_| it.core.is_none()) {
        Some(ends) => ends.iter().filter_map(out).collect(),
        None => it.ends.iter().skip(usize::from(it.core.is_some())).filter_map(out).collect(),
    }
}

fn lay_route(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let list = |name: &str| a.value(name).and_then(Value::as_array).cloned().unwrap_or_default();
    let (points, followers) = (list("points"), list("followers"));
    if points.is_empty() {
        return Err(tr("Give at least one point; remove_control_point leads the route back to the automatic routing").to_string());
    }
    let mut out = relay(ctx, a, |prj, an, key| {
        let it = an.routing.item(key).ok_or_else(|| no_route(key))?;
        let first = home_of(prj, it);
        let home = a.str("enclosure").unwrap_or(&first);
        let ends = ways_out(prj, an, it);
        let laid = points.iter().enumerate().map(|(n, v)| point_of(prj, v, home, &ends, a.flag("exact")).map_err(|e| tr_fmt!("Point {}: {}", n + 1, e))).collect::<Result<Vec<_>, _>>()?;
        routing3d::manual::lay(prj, &an.routing, key, laid, a.flag("slant_end"))?;
        if a.flag("auto_end") && !a.flag("slant_end") {
            prj.edit_control(key, |c| c.auto_end = true);
        }
        let beside = followers.iter().map(|f| key_of(an, f.as_str().unwrap_or_default())).collect::<Result<Vec<_>, _>>()?;
        for f in &beside {
            routing3d::manual::follow(prj, &an.routing, &an.wiring, f, key)?;
        }
        Ok(json!({ "not_beside": beside }))
    })?;
    // Those that found no place beside it.
    if !followers.is_empty() {
        let with: Vec<Value> = out["route"]["followers"].as_array().cloned().unwrap_or_default();
        out["not_beside"].as_array_mut().into_iter().for_each(|l| l.retain(|f| !with.contains(f)));
    } else if let Some(o) = out.as_object_mut() {
        o.remove("not_beside");
    }
    Ok(out)
}

/// The point of `enclosure`, `x`, `y`, `z` in layout coordinates, free in space: `z` has to be
/// given, 0 would be the rear wall behind the mounting plate.
fn control_at(prj: &Project, a: &Args) -> Result<[f32; 3], String> {
    if a.num("z").is_none() {
        return Err(tr_fmt!("Missing parameter: {}", "z / face / duct"));
    }
    let ei = enclosure_index(prj, a.req("enclosure"))?;
    let o = panel::positions(&prj.layout)[ei];
    Ok([o[0] + coordinate(a, "x")?, o[1] + coordinate(a, "y")?, o[2] + coordinate(a, "z")?])
}

/// The control point of `enclosure`, `x`, `y`, `z` on the `face` or the `duct` given;
/// `None`: free in space.
fn control_on(prj: &Project, a: &Args) -> Result<Option<ControlPoint>, String> {
    let e = &prj.layout.enclosures[enclosure_index(prj, a.req("enclosure"))?];
    let (x, y, z) = (coordinate(a, "x")?, coordinate(a, "y")?, coordinate(a, "z")?);
    let on = match (a.str("face"), a.int("duct")) {
        (Some(_), Some(_)) => return Err(tr("Give a face or a cable duct, not both").to_string()),
        (Some(f), None) => {
            let known = panel::Face::from_key(f).or_else(|| panel::plane_face_from_key(e, f)).or_else(|| panel::room_face_from_key(e, f));
            let face = known.filter(|f| routing3d::manual::faces(e).contains(f)).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown face: {}", f)))?;
            Surface::Face(face)
        }
        (None, Some(id)) => {
            let duct = e.items.iter().find(|i| i.kind == panel::ItemKind::Duct && i.id as i64 == id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No cable duct {}", id)))?;
            let side = match a.int("side").unwrap_or(1) {
                n @ (1 | 2) => n as u8 - 1,
                n => return Err(tr_fmt!("A cable duct has the walls 1 and 2, not {}", n)),
            };
            let length = duct.w.max(duct.h);
            if !(-0.5..=length + 0.5).contains(&x) {
                return Err(tr_fmt!("Cable duct {} is {} mm long: x {} lies beyond its end", id, format!("{length:.0}"), x));
            }
            // A wire is led along the door by points on it: in the wall of a duct there.
            if duct.face == panel::Face::Door && !e.is_room() {
                return Ok(Some(ControlPoint { slant: a.flag("slant"), ..routing3d::manual::in_door_duct(e, duct, side, x) }));
            }
            let along = routing3d::manual::slot_near(length, x);
            return Ok(Some(ControlPoint { enclosure: e.id, at: [along, y, 0.0], on: Some(Surface::Duct(duct.id, side)), slant: a.flag("slant"), ..Default::default() }));
        }
        (None, None) => return Ok(None),
    };
    Ok(Some(ControlPoint { enclosure: e.id, at: [x, y, z], on: Some(on), slant: a.flag("slant"), ..Default::default() }))
}

/// The number (from 1) of `index`.
fn control_index(a: &Args) -> Result<Option<usize>, String> {
    match a.int("index") {
        None => Ok(None),
        Some(i) if i >= 1 => Ok(Some(i as usize - 1)),
        Some(i) => Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No control point {}", i))),
    }
}

fn add_control_point(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    relay(ctx, a, |prj, an, key| {
        let n = match control_on(prj, a)? {
            Some(point) => {
                let before = a.int("before").map_or(usize::MAX, |n| (n.max(1) - 1) as usize);
                routing3d::manual::insert(prj, &an.routing, key, before, point)?
            }
            None => {
                let at = control_at(prj, a)?;
                let n = routing3d::add_control(prj, &an.routing, key, at)?;
                if a.flag("slant") {
                    routing3d::manual::set_slant(prj, &an.routing, key, n, true)?;
                }
                n
            }
        };
        Ok(json!({ "index": n + 1 }))
    })
}

fn move_control_point(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    relay(ctx, a, |prj, an, key| {
        let index = control_index(a)?.unwrap_or(0);
        match control_on(prj, a)? {
            Some(point) => routing3d::manual::put(prj, &an.routing, key, index, point)?,
            None => {
                let at = control_at(prj, a)?;
                routing3d::manual::remember(prj, &an.routing);
                routing3d::move_control(prj, key, index, at)?;
            }
        }
        Ok(json!({ "index": index + 1 }))
    })
}

fn set_route_slant(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    relay(ctx, a, |prj, an, key| {
        let index = control_index(a)?.unwrap_or(0);
        let slant = a.value("slant").and_then(Value::as_bool).unwrap_or(true);
        routing3d::manual::set_slant(prj, &an.routing, key, index, slant)?;
        Ok(json!({ "index": index + 1, "slant": slant }))
    })
}

fn follow_route(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    relay(ctx, a, |prj, an, key| {
        match a.int("stretch") {
            None | Some(1) => {}
            Some(n) if n > 1 => return follow_further(prj, an, a, key, n as usize - 1),
            Some(n) => return Err(tr_fmt!("Route {} has no stretch {} beside another route", key, n)),
        }
        let now = routing3d::manual::control(&prj.layout, key).and_then(|c| c.follow).map(|f| f.to_string());
        let joints = [(Joint::From, "from"), (Joint::To, "to")].map(|(j, name)| (j, name, a.value(name).filter(|v| !v.is_null())));
        let some = joints.iter().any(|j| j.2.is_some());
        let leader = a.str("leader").map(|l| key_of(an, l)).transpose()?;
        // One that runs beside further routes keeps those stretches.
        let further = (some || a.int("stretch").is_some()) && routing3d::manual::control(&prj.layout, key).is_some_and(|c| !c.then.is_empty());
        // Its own points stay before and after the stretch beside the other route.
        let own = routing3d::manual::control(&prj.layout, key).filter(|c| some && !further && leader.is_some() && leader != now && (now.is_none() || c.joined()));
        match leader.as_deref() {
            Some(leader) if some && now.as_deref() == Some(leader) => {}
            Some(leader) if further => routing3d::manual::lead_stretch(prj, &an.routing, &an.wiring, key, 0, Some(leader))?,
            Some(leader) => routing3d::manual::follow(prj, &an.routing, &an.wiring, key, leader)?,
            None if some => {}
            None => {
                routing3d::manual::settle(prj, &an.routing, key);
            }
        }
        let home = an.routing.item(key).map(|it| home_of(prj, it)).unwrap_or_default();
        for (joint, name, v) in joints {
            let Some(v) = v else { continue };
            let point = if v.as_object().is_some_and(|m| m.is_empty()) { None } else { Some(point_of(prj, v, &home, &[], true).map_err(|e| format!("{name}: {e}"))?) };
            routing3d::manual::join(prj, &an.routing, key, joint, point, 0)?;
        }
        if let Some(own) = own {
            routing3d::manual::keep_own(prj, &an.routing, key, &own);
        }
        Ok(follows_json(prj, key))
    })
}

/// What `follow_route` answers: the route it follows, and those it follows further on where it does.
fn follows_json(prj: &Project, key: &str) -> Value {
    let c = routing3d::manual::control(&prj.layout, key);
    let mut v = json!({ "follows": c.as_ref().and_then(|c| c.follow.as_ref()).map(|f| f.to_string()) });
    if let Some(c) = c.filter(|c| !c.then.is_empty()) {
        v["further"] = json!(c.then.iter().map(|t| t.to_string()).collect::<Vec<_>>());
    }
    v
}

/// `follow_route` for the further stretch `stretch` (from 1) beside another route: adds, changes or removes it.
fn follow_further(prj: &mut Project, an: &Analysis, a: &Args, key: &str, stretch: usize) -> Result<Value, String> {
    let count = routing3d::manual::control(&prj.layout, key).map_or(0, |c| c.then.len());
    let leader = a.str("leader").map(|l| key_of(an, l)).transpose()?;
    let home = an.routing.item(key).map(|it| home_of(prj, it)).unwrap_or_default();
    // Not given, `{}` (`Some(None)`) or a place.
    let place = |name: &str| -> Result<Option<Option<ControlPoint>>, String> {
        match a.value(name).filter(|v| !v.is_null()) {
            None => Ok(None),
            Some(v) if v.as_object().is_some_and(|m| m.is_empty()) => Ok(Some(None)),
            Some(v) => point_of(prj, v, &home, &[], true).map(|p| Some(Some(p))).map_err(|e| format!("{name}: {e}")),
        }
    };
    let (from, to) = (place("from")?, place("to")?);
    if stretch == count + 1 {
        let leader = leader.ok_or_else(|| tr("Name the route it is to run beside further on (leader)").to_string())?;
        let from = from.flatten().ok_or_else(|| tr("A further stretch beside another route needs the place where it goes over to it (from)").to_string())?;
        routing3d::manual::follow_further(prj, &an.routing, &an.wiring, key, &leader, from, to.flatten())?;
    } else {
        if leader.is_some() || (from.is_none() && to.is_none()) {
            routing3d::manual::lead_stretch(prj, &an.routing, &an.wiring, key, stretch, leader.as_deref())?;
        }
        for (joint, point) in [(Joint::From, from), (Joint::To, to)] {
            if let Some(point) = point {
                routing3d::manual::join(prj, &an.routing, key, joint, point, stretch)?;
            }
        }
    }
    Ok(follows_json(prj, key))
}

fn stack_route(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    use routing3d::manual::Place;
    relay(ctx, a, |prj, an, key| {
        let other = || a.str("other").ok_or_else(|| tr("Name the other route it is to lie under or over").to_string()).and_then(|o| key_of(an, o));
        let place = match a.req("place") {
            "bottom" => Place::Bottom,
            "top" => Place::Top,
            "under" => Place::Under(other()?),
            "over" => Place::Over(other()?),
            "automatic" => Place::Automatic,
            p => return Err(tr_fmt!("Unknown place in the cable duct: {}", p)),
        };
        Ok(json!({ "layer": routing3d::manual::stack(prj, &an.routing, key, &place)? }))
    })
}

fn strip_cable(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let end = match a.int("end") {
        Some(n @ (1 | 2)) => n as usize - 1,
        n => return Err(tr_fmt!("A cable has the ends 1 and 2, not {}", n.unwrap_or(0))),
    };
    relay(ctx, a, |prj, an, key| {
        let it = an.routing.item(key).ok_or_else(|| no_route(key))?;
        let home = it.ends[end].enclosure.and_then(|k| prj.layout.enclosures.get(k)).map_or_else(|| home_of(prj, it), |e| e.name.clone());
        let point = a.value("point").filter(|v| !v.is_null()).map(|v| point_of(prj, v, &home, &[], a.flag("exact"))).transpose()?;
        routing3d::manual::strip(prj, &an.routing, key, end, point)?;
        Ok(json!({ "end": end + 1 }))
    })
}

fn remove_control_point(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    relay(ctx, a, |prj, an, key| {
        routing3d::manual::remember(prj, &an.routing);
        let n = routing3d::remove_control(prj, key, control_index(a)?)?;
        Ok(json!({ "removed": n }))
    })
}

fn set_cable_shield(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let tag = a.req("cable");
        let ends = a.str("ends").map(|e| ShieldEnds::from_key(e).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown shield ends: {}", e)))).transpose()?;
        // A row made takes the next id; without one the id is not used up.
        let (id, next) = prj.peek_id();
        let c = prj.cables.iter_mut().find(|c| c.tag == tag).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No cable {}", tag)))?;
        let rows = c.shields.len();
        if let Some(v) = a.value("shielded").and_then(Value::as_bool) {
            c.set_shielded(v, || id);
        }
        if let Some(e) = ends {
            c.set_shield_ends(e, || id);
        }
        if let Some(d) = num_in(a, "diameter", 0.0, NO_MAX)? {
            c.diameter = d;
        }
        let answer = json!({
            "cable": c.tag,
            "shielded": routing3d::is_shielded(c),
            "ends": c.shield_ends().key(),
            "diameter_mm": (routing3d::cable_diameter(c) * 10.0).round() / 10.0,
        });
        if c.shields.len() > rows {
            prj.next_id = next;
        }
        Ok(answer)
    })
}

/// The cable part `number` of the project or the built-in catalog.
fn cable_part_named(prj: &Project, number: &str) -> Result<Part, String> {
    let part=openecraft_core::parts::find_part(prj,None,number).map(std::borrow::Cow::into_owned).ok_or_else(||crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No part {}",number)))?;
    if part.group!="Cables" {return Err(tr_fmt!("Part {} is not a cable",number));}
    Ok(part)
}

/// The cable part `number`, taken into the project.
fn cable_part(prj: &mut Project, number: &str) -> Result<Part, String> {
    let part=cable_part_named(prj,number)?;
    if !prj.parts.iter().any(|p|p.number==number) {prj.parts.push(part.clone());}
    Ok(part)
}

fn cable_json(prj: &Project, c: &Cable) -> Value {
    let wires = prj.pages.iter().flat_map(|page| &page.wires).filter(|w| w.cable == c.tag).count();
    json!({ "cable": c.tag, "cable_type": c.cable_type, "cores": c.cores, "cross_section": c.cross_section, "rated_voltage": cable_voltage::rating(prj, c).0, "length_m": c.length, "fixed_length": c.length_known(prj),
            "part": c.part, "description": c.description, "media": c.media.key(), "wires": wires, "generated": c.generated, "manual_part": c.manual_part, "exchange_ends": c.exchange_ends })
}

fn list_cables(prj: &Project, _a: &Args) -> Result<Value, String> {
    let conns = drawn(prj);
    let mut of: std::collections::HashMap<&str, Vec<&Connection>> = Default::default();
    for c in &conns {
        of.entry(&c.cable).or_default().push(c);
    }
    Ok(prj.cables.iter().map(|c| {
        let mut out = cable_json(prj, c);
        let list = cable_ends::connections_of(prj, of.get(c.tag.as_str()).into_iter().flatten().copied(), &c.tag);
        let [source, target] = cable_ends::devices(prj, &list);
        (out["source"], out["target"]) = (json!(source), json!(target));
        out
    }).collect())
}

/// Takes the cable data of `a` into cable `index`; renamed cores keep their wires.
fn edit_cable(prj: &mut Project, index: usize, a: &Args) -> Result<(), String> {
    if let Some(on) = a.value("manual_part").and_then(Value::as_bool) {
        prj.cables[index].manual_part = on;
    }
    if let Some(on) = a.value("exchange_ends").and_then(Value::as_bool) {
        prj.cables[index].exchange_ends = on;
    }
    if let Some(on) = a.value("fixed_length").and_then(Value::as_bool) {
        let tag = prj.cables[index].tag.clone();
        prj.put_cable_value(&tag, Cable::FIXED_LENGTH, if on { "true" } else { "" });
    }
    let length = num_in(a, "length", 0.0, NO_MAX)?;
    let media = a.str("media").map(|m| LineMedia::from_key(m).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown line medium: {}", m)))).transpose()?;
    let old = prj.cables[index].core_list();
    let c = &mut prj.cables[index];
    if let Some(m) = media {
        c.media = m;
    }
    if let Some(v) = a.str("cable_type") {
        c.cable_type = v.trim().into();
    }
    if let Some(v) = a.str("cores") {
        openecraft_core::cabledef::enter_cores(c, v)?;
    }
    if let Some(v) = a.str("cross_section") {
        c.cross_section = v.trim().into();
    }
    if let Some(v) = a.value("voltage").and_then(Value::as_str).map(str::trim) {
        if v.is_empty() {
            c.values.remove(cable_voltage::PROPERTY);
        } else if openecraft_core::units::cable_rating(v).is_some() {
            c.values.insert(cable_voltage::PROPERTY.into(), v.into());
        } else {
            return Err(tr_fmt!("Not a voltage in V: {}", v));
        }
    }
    if let Some(v) = length {
        c.length = v;
    }
    if let Some(v) = a.str("description") {
        c.description = v.into();
    }
    let tag = c.tag.clone();
    openecraft_core::ops::remap_cable_cores(prj, &tag, &old);
    Ok(())
}

fn add_cable(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let tag = a.str("tag").map(str::trim).unwrap_or_default();
        if let Some(problem) = (!tag.is_empty()).then(|| openecraft_core::ops::new_cable_problem(prj, tag)).flatten() {
            return Err(problem);
        }
        let auto = openecraft_core::ops::add_cable(prj, a.str("structure").map(str::trim).unwrap_or_default());
        let index = prj.cables.iter().position(|c| c.tag == auto).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No cable {}", auto)))?;
        if !tag.is_empty() {
            prj.cables[index].tag = tag.into();
        }
        // What nobody gave stays unknown.
        prj.cables[index].cores.clear();
        prj.cables[index].cross_section.clear();
        if let Some(number) = a.str("part") {
            let part = cable_part(prj, number)?;
            openecraft_core::ops::apply_project_cable_part(prj, index, &part);
        }
        edit_cable(prj, index, a)?;
        Ok(cable_json(prj, &prj.cables[index]))
    })
}

fn set_cable(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let tag = a.req("cable");
        let index = prj.cables.iter().position(|c| c.tag == tag).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No cable {}", tag)))?;
        edit_cable(prj, index, a)?;
        let mut answer = cable_json(prj, &prj.cables[index]);
        if a.str("cores").is_some() {
            let left = prj.cables[index].drop_removed_core_rows();
            if !left.is_empty() {
                answer["removed_cores_in_use"] = json!(left);
            }
        }
        Ok(answer)
    })
}

fn delete_cable(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let tag = a.req("cable");
        let index = match a.int("id") {
            Some(id) => prj.cables.iter().position(|c| i64::try_from(c.id) == Ok(id) && c.tag == tag),
            None => prj.cables.iter().position(|c| c.tag == tag),
        }
        .ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No cable {}", tag)))?;
        let before = prj.pages.clone();
        let wires = before.iter().flat_map(|page| &page.wires).filter(|w| w.cable == tag).count();
        let cable = openecraft_core::ops::remove_cable(prj, index);
        let changed: Vec<usize> = (0..before.len()).filter(|i| prj.pages[*i] != before[*i]).collect();
        openecraft_core::placement_ops::released(prj, changed)?;
        Ok(json!({ "deleted": cable.tag, "id": cable.id, "wires_released": wires }))
    })
}

fn apply_cable_part(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let tag=a.req("cable");
        let index=prj.cables.iter().position(|c|c.tag==tag).ok_or_else(||crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No cable {}",tag)))?;
        let part=cable_part(prj,a.req("part"))?;
        openecraft_core::ops::apply_project_cable_part(prj,index,&part);
        let cable=&prj.cables[index];
        Ok(json!({"cable":cable.tag,"part":cable.part,"cable_type":cable.cable_type,"cores":cable.cores,
                  "cross_section":cable.cross_section,"diameter_mm":cable.diameter}))
    })
}

fn list_cable_parts(prj: &Project, _a: &Args) -> Result<Value, String> {
    let choices:Vec<Value>=openecraft_core::parts::group_choices(&prj.parts,None,"Cables").into_iter().map(|part|json!({
        "number":part.number,"type_number":part.type_number,"description":part.description,"manufacturer":part.manufacturer,
        "cores":part.tech_value("Cores"),"cross_section":part.tech_value("Cross-section"),
        "diameter_mm":part.dimension_mm("Outer diameter").filter(|d|*d>0.0),
    })).collect();
    Ok(json!(choices))
}

fn cable_index(prj: &Project, tag: &str) -> Result<usize, String> {
    prj.cables.iter().position(|c| c.tag == tag).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No cable {}", tag)))
}

fn no_core(core: &str, tag: &str) -> String {
    crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No core {} on cable {}", core.trim(), tag))
}

fn list_cable_cores(prj: &Project, a: &Args) -> Result<Value, String> {
    let c = &prj.cables[cable_index(prj, a.req("cable"))?];
    let against = openecraft_core::line::against_part(prj, c);
    let cores: Vec<Value> = c.core_list().iter().enumerate().map(|(i, name)| {
        let row = c.core_row(name);
        json!({ "core": name, "pair": c.pair_of(name), "id": row.map(|r| r.id), "connection": row.and_then(|r| r.connection).map(|k| k.to_string()), "spare": row.is_some_and(|r| r.spare), "in_part": against.as_ref().map(|a| a.in_part[i]),
                "color": row.map_or("", |r| r.color.as_str()), "cross_section": row.map_or("", |r| r.cross_section.as_str()) })
    }).collect();
    let shields: Vec<Value> = c.shields.iter().map(|s| {
        let cores: Vec<&str> = s.cores.iter().filter_map(|id| c.core_rows.iter().find(|r| r.id == *id)).map(|r| r.name.as_str()).collect();
        json!({ "id": s.id, "name": s.name, "extent": s.extent.key(), "cores": cores, "ends": s.ends.key() })
    }).collect();
    let lines: Vec<Value> = prj.pages.iter().flat_map(|p| p.cable_defs.iter().filter(|d| d.cable == c.tag).map(|d| json!({ "id": d.id, "page": p.name, "shield": d.shield, "shield_name": d.shield_name }))).collect();
    Ok(json!({ "cable": c.tag, "media": c.media.key(), "part": c.part, "cores": cores, "missing": against.map(|a| a.missing), "shields": shields, "lines": lines }))
}

fn list_cable_voltages(prj: &Project, a: &Args) -> Result<Value, String> {
    if let Some(tag) = a.str("cable") {
        cable_index(prj, tag)?;
    }
    let all = cable_voltage::cables(prj, &drawn(prj));
    Ok(all.iter().filter(|c| a.str("cable").is_none_or(|t| t == c.tag)).map(|c| {
        json!({ "cable": c.tag, "rated": c.text, "rated_v": c.rated, "of_part": c.of_part, "carries_v": c.carried.stated, "carries_up_to_v": c.carried.between,
                "connections": c.carried.connections, "open_connections": c.carried.open, "status": c.status().key() })
    }).collect())
}

fn assign_core(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let prj = ctx.project();
    let fluid = prj.cables[cable_index(prj, a.req("cable"))?].media.is_fluid();
    let key = match a.str("connection").map(str::trim).filter(|k| !k.is_empty()) {
        None => None,
        // The cores of a hose or pipe line carry hoses, those of the other lines electrical connections.
        Some(text) if fluid => Some(text.parse().ok().filter(|key| openecraft_core::fluid::hose_keys(prj, &Netlist::build(prj, false)).contains(key)).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No hose {}", text)))?),
        Some(text) => Some(drawn_key(&drawn(prj), text)?),
    };
    ctx.edit(|prj| {
        let (tag, core) = (a.req("cable"), a.req("core"));
        let index = cable_index(prj, tag)?;
        if let Some(key) = key {
            let other = prj.cables.iter().find_map(|c| c.core_of(key).map(|r| (c, r))).filter(|(c, r)| !(c.tag == tag && r.name == core.trim()));
            if let Some((c, r)) = other {
                return Err(tr_fmt!("Connection {} is already carried by core {} of cable {}", key, r.name, c.tag));
            }
        }
        let id = prj.new_id();
        let row = prj.cables[index].core_row_mut(core, || id).ok_or_else(|| no_core(core, tag))?;
        row.connection = key;
        let id = row.id;
        Ok(json!({ "cable": tag, "core": core.trim(), "id": id, "connection": key.map(|k| k.to_string()) }))
    })
}

fn reassign_cores(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let prj = ctx.project();
    let tag = a.req("cable").to_string();
    let cable = &prj.cables[cable_index(prj, &tag)?];
    if cable.media.is_fluid() {
        return Err(tr_fmt!("Line {} carries hoses, not connections", tag));
    }
    let plan = core_rules::plan(prj, &drawn(prj), &tag, !a.flag("all"));
    let moves = plan.iter().any(core_rules::Place::moves);
    if moves && !a.flag("dry_run") {
        let released = openecraft_core::ops::cable_released(prj, cable.id);
        if !released.is_empty() {
            return Err(released.refuse());
        }
    }
    let why = |m| match m {
        core_rules::Misfit::Kind => "kind",
        core_rules::Misfit::Pair => "pair",
        core_rules::Misfit::Color => "color",
        core_rules::Misfit::CrossSection => "cross_section",
        core_rules::Misfit::NoneFree => "none_free",
    };
    let answer = json!({
        "cable": tag,
        "moved": plan.iter().filter(|p| p.moves()).map(|p| json!({ "connection": p.key.to_string(), "from": p.was, "core": p.core })).collect::<Vec<_>>(),
        "kept": plan.iter().filter(|p| !p.moves() && p.misfit.is_none()).count(),
        "not_fitting": plan.iter().filter_map(|p| Some(json!({ "connection": p.key.to_string(), "core": p.core, "reason": why(p.misfit?) }))).collect::<Vec<_>>(),
    });
    if !moves || a.flag("dry_run") {
        return Ok(answer);
    }
    ctx.edit(|prj| {
        core_rules::apply(prj, &tag, &plan);
        Ok(answer)
    })
}

fn set_core_spare(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let (tag, core) = (a.req("cable"), a.req("core"));
        let index = cable_index(prj, tag)?;
        let id = prj.new_id();
        let row = prj.cables[index].core_row_mut(core, || id).ok_or_else(|| no_core(core, tag))?;
        row.spare = a.value("spare").and_then(Value::as_bool).unwrap_or_default();
        Ok(json!({ "cable": tag, "core": core.trim(), "id": row.id, "spare": row.spare }))
    })
}

fn add_shield(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let tag = a.req("cable");
        let index = cable_index(prj, tag)?;
        let extent = match a.str("extent") {
            None => ShieldExtent::All,
            Some(e) => ShieldExtent::from_key(e).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown shield extent: {}", e)))?,
        };
        let mut cores = Vec::new();
        // Only a group shield names its cores.
        let names = if extent == ShieldExtent::Group { a.str("cores").unwrap_or_default() } else { "" };
        for name in names.split_whitespace() {
            let id = prj.new_id();
            cores.push(prj.cables[index].core_row_mut(name, || id).ok_or_else(|| no_core(name, tag))?.id);
        }
        let name = a.str("name").map(str::trim).unwrap_or_default().to_string();
        // The first row over all cores or of extent `none` decides: one that says the opposite takes the new extent,
        // since a row beside it would change nothing.
        let decides = matches!(extent, ShieldExtent::All | ShieldExtent::None);
        let opposite = prj.cables[index].overall_shield().filter(|s| decides && s.extent != extent).map(|s| s.id);
        if let Some(id) = opposite {
            let old = shield_point::designation(&prj.cables[index], id);
            if let Some(s) = prj.cables[index].shields.iter_mut().find(|s| s.id == id) {
                s.extent = extent;
                if !name.is_empty() {
                    s.name = name;
                }
            }
            shield_point::redesignate(prj, index, id, &old);
            return Ok(json!({ "cable": tag, "shield": id, "extent": extent.key() }));
        }
        let id = prj.new_id();
        prj.cables[index].shields.push(Shield { id, name, extent, cores, ..Default::default() });
        Ok(json!({ "cable": tag, "shield": id, "extent": extent.key() }))
    })
}

fn show_shield(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let page = editable(prj, a.req("page"))?;
        let id = a.value("id").and_then(Value::as_u64).unwrap_or_default();
        if !prj.pages[page].cable_defs.iter().any(|d| d.id == id) {
            return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No cable definition {}", id)));
        }
        if a.value("shown").and_then(Value::as_bool) == Some(false) {
            shield_symbol::hide(prj, page, id);
            return Ok(json!({ "id": id, "shown": false }));
        }
        let shield = shield_symbol::show(prj, &drawn(prj), page, id, a.str("name").unwrap_or_default())?;
        let def = prj.pages[page].cable_defs.iter().find(|d| d.id == id).cloned().unwrap_or_default();
        let row = shield.and_then(|s| prj.cable(&def.cable).and_then(|c| c.shields.iter().find(|r| r.id == s).map(|r| (c, r))));
        let cores: Vec<&str> = row.iter().flat_map(|(c, r)| r.cores.iter().filter_map(|k| c.core_rows.iter().find(|x| x.id == *k))).map(|x| x.name.as_str()).collect();
        Ok(json!({ "id": id, "shown": true, "cable": def.cable, "name": def.shield_name, "shield": shield, "extent": row.map(|(_, r)| r.extent.key()), "cores": cores }))
    })
}

fn set_shield_point(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let (tag, symbol) = (a.req("cable"), a.int("id").unwrap_or_default() as u64);
        if !tag.is_empty() {
            cable_index(prj, tag)?;
        }
        let shield = shield_point::choose(prj, symbol, tag, a.int("shield").map(|id| id as u64))?;
        Ok(json!({ "id": symbol, "cable": tag, "shield": shield }))
    })
}

fn remove_shield(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let tag = a.req("cable");
        let index = cable_index(prj, tag)?;
        let id = a.int("shield").unwrap_or_default() as u64;
        let shields = &mut prj.cables[index].shields;
        let at = shields.iter().position(|s| s.id == id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No shield {} on cable {}", id, tag)))?;
        let name = shields.remove(at).name;
        shield_symbol::forget(prj, tag, &name);
        Ok(json!({ "cable": tag, "removed": id }))
    })
}

/// The drawn connections of the project, cable and core read from the core rows.
fn drawn(prj: &Project) -> Vec<openecraft_core::netlist::Connection> {
    let (potentials, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    openecraft_core::netlist::connections(prj, &potentials, &open)
}

/// A connection key of `text`, refused where none is drawn.
fn drawn_key(conns: &[openecraft_core::netlist::Connection], text: &str) -> Result<ConnectionKey, String> {
    text.parse().ok().filter(|key| conns.iter().any(|c| c.key == *key)).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No connection {}", text)))
}

/// The cores of cable `c` that carry a connection: drawn on one, or named by a row.
fn used_cores(c: &Cable, conns: &[openecraft_core::netlist::Connection]) -> BTreeSet<String> {
    let rows = c.core_rows.iter().filter(|r| r.connection.is_some()).map(|r| r.name.clone());
    conns.iter().filter(|k| k.cable == c.tag && !k.core.is_empty()).map(|k| k.core.clone()).chain(rows).collect()
}

fn set_core_values(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let (tag, core) = (a.req("cable"), a.req("core"));
        let index = cable_index(prj, tag)?;
        let id = prj.new_id();
        let row = prj.cables[index].core_row_mut(core, || id).ok_or_else(|| no_core(core, tag))?;
        if let Some(v) = a.str("color") {
            row.color = v.trim().into();
        }
        if let Some(v) = a.str("cross_section") {
            row.cross_section = v.trim().into();
        }
        Ok(json!({ "cable": tag, "core": core.trim(), "id": row.id, "color": row.color, "cross_section": row.cross_section }))
    })
}

fn set_core_pairs(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let cable = &ctx.project().cables[cable_index(ctx.project(), a.req("cable"))?];
    let cores = cable.core_list();
    let pairs: Vec<String> = match (a.str("pairs"), a.int("size")) {
        (Some(text), None) => text.split_whitespace().map(String::from).collect(),
        (None, Some(size)) => {
            let size = usize::try_from(size).ok().filter(|n| *n >= 2).ok_or_else(|| tr("A group has at least two cores").to_string())?;
            openecraft_core::cabledef::core_groups(&cores, size)
        }
        _ => return Err(tr("Give either the pair indexes or the size of the groups").into()),
    };
    if pairs.len() > cores.len() {
        return Err(tr_fmt!("{} pair indexes for {} cores", pairs.len(), cores.len()));
    }
    ctx.edit(|prj| {
        let index = cable_index(prj, a.req("cable"))?;
        let cable = &mut prj.cables[index];
        cable.set_pairs(pairs.iter().map(String::as_str));
        Ok(json!({ "cable": cable.tag, "cores": cable.cores, "pairs": cable.core_pairs }))
    })
}

fn unused_cores(prj: &Project, a: &Args) -> Result<Value, String> {
    let c = &prj.cables[cable_index(prj, a.req("cable"))?];
    let used = used_cores(c, &drawn(prj));
    let unused: Vec<Value> = c.core_list().into_iter().filter(|n| !used.contains(n)).map(|n| json!({ "core": n, "spare": c.core_row(&n).is_some_and(|r| r.spare) })).collect();
    Ok(json!({ "cable": c.tag, "cores": c.core_list().len(), "unused": unused }))
}

/// The number of cores part `p` names.
fn part_cores(p: &Part) -> usize {
    p.tech_value("Cores").map_or(0, |t| t.split_whitespace().count())
}

fn select_line(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let prj = ctx.project();
    let tag = a.req("cable").to_string();
    let c = &prj.cables[cable_index(prj, &tag)?];
    let set = &prj.wire_settings.cables;
    let conns = drawn(prj);
    let carried = cable_selection::Carried::of(prj, &conns);
    let need = match a.value("spares").and_then(Value::as_u64) {
        Some(n) => cable_selection::need(prj, &carried, c, n as u32, 0),
        None => cable_selection::need(prj, &carried, c, set.spares, set.spares_from),
    };
    let list: Vec<CableChoice> = match a.str("parts").filter(|t| !t.trim().is_empty()) {
        Some(numbers) => numbers.split_whitespace().map(|n| cable_part_named(prj, n).map(|p| CableChoice { part: p.number, ..Default::default() })).collect::<Result<_, _>>()?,
        None => set.list.clone(),
    };
    let choices = cable_selection::Choices::of(prj, &list);
    let found = choices.find(&need).ok_or_else(|| {
        let cores = need.used() + need.spares;
        match choices.lack(&need) {
            Lack::Cores => tr_fmt!("No cable part of the list has {} cores", cores),
            Lack::CrossSection => tr_fmt!("No cable part of the list with {} cores has at least {} mm²", cores, need.cross_section.unwrap_or_default()),
            Lack::Voltage => tr_fmt!("No cable part of the list with {} cores and enough cross-section is for {} V", cores, need.voltage.unwrap_or_default()),
        }
    })?;
    let out = choice_json(&tag, &need, Some(&found));
    if a.flag("dry_run") {
        return Ok(out);
    }
    ctx.edit(|prj| {
        cable_selection::apply(prj, &conns, &tag, &found.part);
        Ok(out)
    })
}

/// The settings of [`cablegen::generate`] the arguments give.
fn generation(prj: &Project, conns: &[openecraft_core::netlist::Connection], a: &Args) -> Result<cablegen::Options, String> {
    let given = |name: &str| a.str(name).filter(|t| !t.trim().is_empty());
    let list = |text: &str| text.split(',').map(str::trim).filter(|t| !t.is_empty()).map(String::from).collect::<Vec<_>>();
    let scope = match (given("connections"), given("pages"), given("devices")) {
        (None, None, None) => cablegen::Scope::Project,
        (Some(keys), None, None) => cablegen::Scope::Connections(keys.split_whitespace().map(|k| drawn_key(conns, k)).collect::<Result<_, _>>()?),
        (None, Some(pages), None) => cablegen::Scope::Pages(list(pages).iter().map(|n| Ok(prj.pages[crate::builtin::common::page_index(prj, n)?].id)).collect::<Result<_, String>>()?),
        (None, None, Some(devices)) => {
            let tags: BTreeSet<String> = list(devices).into_iter().collect();
            let known = |t: &String| prj.pages.iter().flat_map(|p| &p.symbols).any(|s| &s.tag == t);
            if let Some(tag) = tags.iter().find(|t| !known(t)) {
                return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No device {}", tag)));
            }
            cablegen::Scope::Devices(tags)
        }
        _ => return Err(tr("Give connections, pages or devices, not several of them").to_string()),
    };
    Ok(cablegen::Options { scope, per_function: a.flag("per_function"), draw: a.value("draw").and_then(Value::as_bool).unwrap_or(true) })
}

fn cable_length_unit(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let now = ctx.project().wire_settings.cable_length_unit;
    let unit = match a.str("unit") {
        Some(k) => CableLengthUnit::from_key(k).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown unit of cable lengths: {} (m or ft)", k)))?,
        None => now,
    };
    if unit != now {
        ctx.edit(|prj| {
            prj.wire_settings.cable_length_unit = unit;
            Ok(())
        })?;
    }
    Ok(json!({ "unit": unit.key() }))
}

fn generate_lines(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let prj = ctx.project();
    let conns = drawn(prj);
    let options = generation(prj, &conns, a)?;
    let answer = |out: cablegen::Outcome| {
        let (changed, same): (Vec<_>, Vec<_>) = out.cables.into_iter().partition(|c| c.changed);
        let cables: Vec<Value> = changed.iter().map(|c| json!({
            "cable": c.tag, "from": c.from, "to": c.to, "new": c.new, "cross_section": c.cross_section, "definition_lines": c.lines,
            "cores": c.cores.iter().map(|(core, _)| core).collect::<Vec<_>>(),
            "connections": c.cores.iter().map(|(_, k)| k.to_string()).collect::<Vec<_>>(),
        })).collect();
        json!({ "cables": cables, "unchanged": same.into_iter().map(|c| c.tag).collect::<Vec<_>>(), "removed": out.removed, "released": out.released, "connections_on_released_pages": out.held })
    };
    let (number, select) = (a.flag("number"), a.flag("select"));
    let work = |prj: &mut Project| -> Result<Value, String> {
        let mut out = answer(cablegen::generate(prj, &conns, &options));
        if number {
            let generated: BTreeSet<String> = prj.cables.iter().filter(|c| c.generated).map(|c| c.tag.clone()).collect();
            let plan = if generated.is_empty() { Default::default() } else { cable_numbering::plan(prj, &drawn(prj), &cable_numbering::Options { only: generated, ..Default::default() }) };
            cable_numbering::apply(prj, &plan);
            out["renamed"] = renamed_json(&plan);
        }
        if select {
            out["parts"] = choose_parts(prj, &Default::default());
        }
        Ok(out)
    };
    if a.flag("dry_run") {
        return work(&mut prj.clone());
    }
    ctx.edit(work)
}

/// The generated cables the argument `cables` names, `None` for all.
fn generated(prj: &Project, a: &Args) -> Result<Option<BTreeSet<String>>, String> {
    let Some(text) = a.str("cables").filter(|t| !t.trim().is_empty()) else { return Ok(None) };
    let tags: BTreeSet<String> = text.split_whitespace().map(String::from).collect();
    for tag in &tags {
        if !prj.cables[cable_index(prj, tag)?].generated {
            return Err(tr_fmt!("Cable {} was not generated", tag));
        }
    }
    Ok(Some(tags))
}

fn renamed_json(plan: &cable_numbering::Plan) -> Value {
    plan.renamed.iter().map(|(_, old, new)| json!({ "cable": old, "tag": new })).collect()
}

fn selection_settings(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let mut set: CableSelection = ctx.project().wire_settings.cables.clone();
    if let Some(list) = a.value("list").and_then(Value::as_array) {
        set.list = list.iter().map(|v| {
            // A limit written wrong is refused: without it the part would be taken for any voltage.
            if let Some(key) = v.as_object().and_then(|o| o.keys().find(|k| !["part", "max_voltage"].contains(&k.as_str()))) {
                return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown parameter: {}", key)));
            }
            let part = v.as_str().or_else(|| v["part"].as_str()).unwrap_or_default().trim().to_string();
            cable_part_named(ctx.project(), &part)?;
            let max_voltage = v.get("max_voltage").map_or(0.0, |v| v.as_f64().map_or(f32::NAN, |v| v as f32));
            if !(0.0..=1_000_000.0).contains(&max_voltage) {
                return Err(crate::coded(crate::ErrorKind::OutOfRange, tr("The voltage must be from 0 to 1,000,000 V").to_string()));
            }
            Ok(CableChoice { part, max_voltage })
        }).collect::<Result<_, String>>()?;
    }
    for (name, field) in [("spares", &mut set.spares), ("spares_from", &mut set.spares_from)] {
        if let Some(n) = num_in(a, name, 0.0, 1000.0)? {
            *field = n as u32;
        }
    }
    let answer = serde_json::json!({
        "list": set.list.iter().map(|c| json!({ "part": c.part, "max_voltage": c.max_voltage })).collect::<Vec<_>>(),
        "spares": set.spares, "spares_from": set.spares_from,
    });
    if set == ctx.project().wire_settings.cables {
        return Ok(answer);
    }
    ctx.edit(|prj| {
        prj.wire_settings.cables = set;
        Ok(answer)
    })
}

fn cable_end_rules(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let now = &ctx.project().wire_settings.cable_ends;
    let mut rules = if a.flag("default") { EndRules::standard() } else { now.clone() };
    if let Some(list) = a.value("rules").and_then(Value::as_array) {
        rules.0 = list.iter().map(|v| {
            let text = |k: &str| v[k].as_str().unwrap_or_default().trim().to_string();
            let unknown = |e: String| crate::coded(crate::ErrorKind::NotFound, e);
            let by = EndBy::from_key(&text("by")).ok_or_else(|| unknown(tr_fmt!("Unknown rule for the ends of a cable: {}", text("by"))))?;
            let end = ConnectionEnd::from_key(&text("end")).ok_or_else(|| unknown(tr_fmt!("Unknown end of a cable: {} (source or target)", text("end"))))?;
            let letters = if by == EndBy::Letters { text("letters") } else { String::new() };
            if by == EndBy::Letters && letters.is_empty() {
                return Err(tr("A rule by letters needs letters").to_string());
            }
            Ok(EndRule { by, letters, end })
        }).collect::<Result<_, String>>()?;
    }
    let list = rules.0.iter().map(|r| {
        let mut out = json!({ "by": r.by.key(), "end": r.end.key() });
        if r.by == EndBy::Letters {
            out["letters"] = r.letters.as_str().into();
        }
        out
    });
    let answer = json!({ "rules": list.collect::<Vec<_>>() });
    if rules == *now {
        return Ok(answer);
    }
    ctx.edit(|prj| {
        prj.wire_settings.cable_ends = rules;
        Ok(answer)
    })
}

/// The needs of a cable and the part found for it, or why there is none.
fn choice_json(tag: &str, need: &cable_selection::Need, found: Option<&cable_selection::Found>) -> Value {
    let mut out = json!({ "cable": tag, "cores_needed": need.used() + need.spares, "protective": need.protective, "voltage": need.voltage });
    match found {
        Some(f) => {
            out["part"] = f.part.number.clone().into();
            out["cores"] = part_cores(&f.part).into();
            out["not_verified"] = f.open.iter().map(|o| match o {
                cable_selection::Open::CrossSection => "cross_section",
                cable_selection::Open::Voltage => "voltage",
            }).collect::<Vec<_>>().into();
        }
        None => out["part"] = Value::Null,
    }
    out
}

fn choose_parts(prj: &mut Project, range: &cable_selection::Range) -> Value {
    let conns = drawn(prj);
    let plan = cable_selection::plan(prj, &conns, &prj.wire_settings.cables, range);
    for c in &plan {
        if let Some(f) = &c.found {
            cable_selection::apply(prj, &conns, &c.tag, &f.part);
        }
    }
    plan.iter().map(|c| choice_json(&c.tag, &c.need, c.found.as_ref())).collect()
}

fn select_cable_parts(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let only: BTreeSet<String> = a.str("cables").unwrap_or_default().split_whitespace().map(String::from).collect();
    for tag in &only {
        cable_index(ctx.project(), tag)?;
    }
    let range = cable_selection::Range { only, manual: a.flag("manual") };
    if a.flag("dry_run") {
        return Ok(json!({ "cables": choose_parts(&mut ctx.project().clone(), &range), "released": cable_selection::released(ctx.project(), &range) }));
    }
    ctx.edit(|prj| Ok(json!({ "cables": choose_parts(prj, &range), "released": cable_selection::released(prj, &range) })))
}

fn number_cables(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let prj = ctx.project();
    let count = |name: &str, least: u32| -> Result<u32, String> {
        Ok(num_in(a, name, least as f32, 1_000_000.0)?.map_or(1, |n| n as u32))
    };
    let only: BTreeSet<String> = a.str("cables").unwrap_or_default().split_whitespace().map(String::from).collect();
    for tag in &only {
        cable_index(prj, tag)?;
    }
    let options = cable_numbering::Options {
        start: count("start", 0)?,
        step: count("step", 1)?,
        keep_existing: a.flag("keep_existing"),
        keep_letters: a.value("keep_letters").and_then(Value::as_bool).unwrap_or(true),
        manual_first: a.flag("manual_first"),
        by_ends: a.flag("by_ends"),
        only,
    };
    let plan = cable_numbering::plan(prj, &drawn(prj), &options);
    let answer = json!({ "renamed": renamed_json(&plan), "released": plan.released });
    if a.flag("dry_run") || plan.renamed.is_empty() {
        return Ok(answer);
    }
    ctx.edit(|prj| {
        cable_numbering::apply(prj, &plan);
        Ok(answer)
    })
}

fn delete_generated_cables(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let tags = generated(ctx.project(), a)?;
    ctx.edit(|prj| {
        let (deleted, released) = cablegen::delete(prj, tags.as_ref());
        Ok(json!({ "deleted": deleted, "released": released }))
    })
}

fn keep_generated_cables(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let tags = generated(ctx.project(), a)?;
    ctx.edit(|prj| {
        let (kept, released) = cablegen::keep(prj, tags.as_ref());
        Ok(json!({ "kept": kept, "released": released }))
    })
}

fn standard_cable(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let now = ctx.project().wire_settings.standard_cable.clone();
    let number = a.value("part").and_then(Value::as_str).map_or(now.as_str(), str::trim).to_string();
    if number != now {
        ctx.edit(|prj| {
            if !number.is_empty() && part_cores(&cable_part(prj, &number)?) == 0 {
                return Err(tr_fmt!("Part {} states no cores", number));
            }
            prj.wire_settings.standard_cable = number.clone();
            Ok(())
        })?;
    }
    let found = core_rules::standard_cable(ctx.project());
    let tech = |k: &str| found.as_ref().and_then(|p| p.tech_value(k)).unwrap_or_default();
    Ok(json!({ "part": number, "found": found.is_some(), "cores": tech("Cores"), "cross_section": tech("Cross-section") }))
}

fn wiring_rules(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    use super::potentials::{kind_of, KINDS};
    let now = &ctx.project().wire_settings.wiring_rules;
    let mut rules = now.clone();
    if let Some(list) = a.value("rules").and_then(Value::as_array) {
        rules.0 = list.iter().map(|v| {
            let text = |k: &str| v[k].as_str().unwrap_or_default().trim().to_string();
            let kind = Some(text("kind")).filter(|k| !k.is_empty()).map(|k| kind_of(&k)).transpose()?;
            let shape = match text("shape") {
                k if k.is_empty() => Shape::default(),
                k => Shape::from_key(&k).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown way to wire a net: {} (chain, star or drawn)", k)))?,
            };
            Ok(WiringRule { kind, potential: text("potential"), shape, first: text("first"), by_enclosure: v["by_enclosure"].as_bool().unwrap_or_default() })
        }).collect::<Result<_, String>>()?;
    }
    let list = rules.0.iter().map(|r| json!({
        "kind": r.kind.and_then(|k| KINDS.iter().find(|x| x.1 == k)).map(|x| x.0), "potential": r.potential, "shape": r.shape.key(), "first": r.first, "by_enclosure": r.by_enclosure,
    }));
    let answer = json!({ "rules": list.collect::<Vec<_>>() });
    if rules == *now {
        return Ok(answer);
    }
    ctx.edit(|prj| {
        prj.wire_settings.wiring_rules = rules;
        Ok(answer)
    })
}

fn order_wiring(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    use openecraft_core::netlist::{connections, pin_designation, Netlist};
    let prj = ctx.project();
    let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    let wires = a.value("wires").map(|_| a.ids("wires"));
    if let Some(lost) = wires.iter().flatten().find(|w| open.net_of_wire(**w).is_none()) {
        return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No wire with id {}", lost)));
    }
    let mut found = panel::shorten::shorter(prj, &open, &connections(prj, &nl, &open), wires.as_deref());
    let locked = |s: &panel::shorten::Shorter| open.net_of_wire(s.wire.1).is_some_and(|n| n.wires.iter().any(|w| prj.pages[w.0].locked));
    let (shut, free): (Vec<_>, Vec<_>) = found.shorter.into_iter().partition(locked);
    found.shorter = free;
    found.left.extend(shut.into_iter().map(|s| (s.net, tr_const!("on a released page"))));
    let nets: Vec<Value> = found.shorter.iter().map(|s| json!({
        "net": s.net, "wire": s.wire.1, "points": s.points.iter().map(|p| pin_designation(prj, *p)).collect::<Vec<_>>(),
        "star": s.star, "rule": s.rule.map(|i| i + 1), "before_mm": s.lengths.map(|l| l[0].round()), "after_mm": s.lengths.map(|l| l[1].round()),
    })).collect();
    let saved: f32 = found.shorter.iter().filter_map(|s| s.lengths).map(|[before, after]| before - after).sum();
    let left: Vec<Value> = found.left.iter().map(|(net, why)| json!({ "net": net, "reason": tr(why) })).collect();
    let answer = json!({ "nets": nets, "saved_mm": saved.round(), "left": left });
    if !a.flag("dry_run") && !found.shorter.is_empty() {
        ctx.edit(|prj| {
            for s in &found.shorter {
                let order = s.points.iter().map(|p| openecraft_core::model::connection::PinKey(prj.pages[p.page].symbols[p.sym].id, p.pin)).collect();
                openecraft_core::conndef::set_order(prj, &open, s.wire.0, s.wire.1, order, s.star, true)?;
            }
            Ok(())
        })?;
    }
    Ok(answer)
}

#[cfg(test)]
mod hand_laid;

#[cfg(test)]
mod tests;
