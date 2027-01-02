//! Panel layout commands: enclosure systems and their components, accessories on the
//! plate, the door and the walls, fastening, parametric placement (anchors, patterns,
//! aligning, rails), assemblies and 3D macros.

use openecraft_core::panel::EnclosureExt;
use openecraft_core::panel::fastening::FasteningExt;
use openecraft_core::panel::placement::{AnchorExt, End};
use openecraft_core::panel::placing::{self, Length, PlaceOptions};
use openecraft_core::panel::macros::PanelMacroExt;
use crate::builtin::common::{enclosure_index, int_in, num_in, NO_MAX};
use crate::params::{optional, optional_values, param, Args, Kind, Param};
use crate::{Ctx, Info, Plugin, Registry};
use super::{add_ctx_commands, info, CtxSpec};
use openecraft_core::geom::{p, P, R};
use openecraft_core::model::Project;
use openecraft_core::production::CutoutShape;
use openecraft_core::routing3d::manual;
use openecraft_core::panel::{self, Align, AlignTo, Anchor, Enclosure, Face, Fastening, ItemGroup, ItemKind, OwnClearances, PanelItem};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};

mod constraints;
mod dimensions;
mod similar;
mod views;

const POINT: &str = tr_const!("Point of the item: origin (its left top corner on its mounting surface, default), start, center or end of a device's rail clip or of a rail, or a point of its back or a drill hole as mount_panel_item names them");
const PLACE_HANDLE: Param = optional("handle", Kind::Str, tr_const!("Point of the (first) item that goes to x / y, a handle as mount_panel_item names them; its top left corner by default"));
const PLACE_OFFSET_X: Param = optional("offset_x", Kind::Num, tr_const!("Moves what is placed from there to the right, in mm"));
const PLACE_OFFSET_Y: Param = optional("offset_y", Kind::Num, tr_const!("Moves what is placed from there down, in mm"));
const PLACE_CENTRED: Param = optional("centred", Kind::Bool, tr_const!("In the middle of the free space there, between its neighbours, else on its rail or face: along the rail, the row or its own length, else from left to right"));
const PLACE_PATTERN: Param = optional("pattern", Kind::Str, tr_const!("Drilling pattern of the part the item is fitted with (patterns of the item); empty for the part's own"));
const PLACE_COUNT: Param = optional("count", Kind::Int, tr_const!("How many are placed (1 by default); those that find no room are left out"));
const PLACE_DIRECTION: Param = optional_values("direction", tr_const!("The way they go: right (default), left, top or bottom"), &["right", "left", "top", "bottom"]);
const PLACE_GAP: Param = optional("gap", Kind::Num, tr_const!("Free space between two of them in mm (0 by default)"));
const CLEARANCE_ABOVE: Param = optional("clearance_above", Kind::Num, tr_const!("Free space above it in mm, before that of its part"));
const CLEARANCE_BELOW: Param = optional("clearance_below", Kind::Num, tr_const!("Free space below it in mm, before that of its part"));
const CLEARANCE_LEFT: Param = optional("clearance_left", Kind::Num, tr_const!("Free space to its left in mm, before that of its part"));
const CLEARANCE_RIGHT: Param = optional("clearance_right", Kind::Num, tr_const!("Free space to its right in mm, before that of its part"));
const AXIS: &str = tr_const!("Direction in the enclosure: x (to the right), y (down) or z (towards the door)");
const DIMENSION: &str = tr_const!("Dimension id");
const DIMENSION_KIND: &str = tr_const!("horizontal, vertical or aligned (straight between the points, default)");
const DIMENSION_POINT: &str = tr_const!("Point of the item or face: top_left, top, top_right, left, middle, right, bottom_left, bottom, bottom_right, start, center, end, hole1, hole2 …");
const DIMENSION_OFFSET: &str = tr_const!("Distance of the line from the first point in mm: above a horizontal, to the right of a vertical dimension where positive");
const FIRST_END: &str = tr_const!("Place of the first end on the face in mm, without item");
const SECOND_END: &str = tr_const!("Place of the second end on the face in mm, without other");
const CONSTRAINT: &str = tr_const!("Constraint id (list_constraints)");

pub struct Panel;

impl Plugin for Panel {
    fn info(&self) -> Info {
        info("panel", tr_const!("Panel layout"), tr_const!("Enclosures, panel items, accessories and panel macros"))
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        add_ctx_commands(reg, CTX_COMMANDS)
    }
}

/// The commands of the area, run through a [`Ctx`]: those that read take `ctx.project()`, the
/// others change the project as typed ops.
pub static CTX_COMMANDS: &[CtxSpec] = &[
    CtxSpec {
        name:"get_panel_points",
        help:tr_const!("Lists physical device connection points, including separately placed terminals"),
        params:&[optional("enclosure",Kind::Str,ENCLOSURE),optional("id",Kind::Int,tr_const!("Item id"))],
        run: |c, a| get_panel_points(c.project(), a),
    },
    CtxSpec {
        name: "list_enclosures",
        help: tr_const!("Lists the enclosures with their system, components (assembly), items per face and assemblies"),
        params: &[optional("enclosure", Kind::Str, ENCLOSURE)],
        run: |c, a| list_enclosures(c.project(), a),
    },
    CtxSpec {
        name: "enclosure_weight",
        help: tr_const!("Total weight of the enclosures in kg: their own parts (body, walls, plinth), the devices, rails, ducts, busbars and accessories mounted in them, their copper bars and the cables in them; complete is false when something in them is missing in the total: parts without a weight, items without a part, cables without a weight or a route and single wires, all listed or counted"),
        params: &[optional("enclosure", Kind::Str, ENCLOSURE)],
        run: |c, a| enclosure_weight(c.project(), a),
    },
    CtxSpec {
        name: "list_compartments",
        help: tr_const!("Lists the compartments the partitions and barriers divide a cabinet into, with the busbar systems, the devices of the functional units and the terminals in each, and what its form of internal separation (IEC 61439-2) finds"),
        params: &[optional("enclosure", Kind::Str, ENCLOSURE)],
        run: |c, a| list_compartments(c.project(), a),
    },
    CtxSpec {
        name: "fitting_places",
        help: tr_const!("Lists where an accessory part fits in an enclosure: the free fields of a meter or distribution cabinet (part data Fields and Rows), the free openings of its side walls for a frame that joins enclosures (part data Opening and Side openings), the faces of the enclosure it is an accessory of, the devices whose part it fits"),
        params: &[
            param("enclosure", Kind::Str, ENCLOSURE),
            param("part", Kind::Str, tr_const!("Accessory part number, e.g. GEN.GLAND-M25")),
        ],
        run: |c, a| fitting_places(c.project(), a),
    },
    CtxSpec {
        name: "list_panel_macros",
        help: tr_const!("Lists the 3D macros: the project's own and the built-in ones"),
        params: &[],
        run: |c, a| list_panel_macros(c.project(), a),
    },
    CtxSpec {
        name: "similar_enclosures",
        help: tr_const!("Lists the ten cabinets of the project most similar to one, with a percentage from the size of the cabinet and the number, size, place and part of its items: templates for take_over_enclosure"),
        params: &[param("enclosure", Kind::Str, ENCLOSURE)],
        run: |c, a| similar::list(c.project(), a),
    },
    CtxSpec {
        name: "list_mounting_planes",
        help: tr_const!("Lists the mounting planes of the cabinets with their faces, sheets and stand-offs"),
        params: &[optional("enclosure", Kind::Str, ENCLOSURE)],
        run: |c, a| list_mounting_planes(c.project(), a),
    },
    CtxSpec {
        name:"place_panel_device",
        help:tr_const!("Places a device or an individual terminal with explicit physical dimensions"),
        params:&[
            param("enclosure",Kind::Str,ENCLOSURE),
            param("tag",Kind::Str,tr_const!("Device tag")),
            optional("terminal",Kind::Str,tr_const!("Terminal designation; empty for the whole device")),
            optional("single_part",Kind::Bool,tr_const!("This footprint represents only its own part")),
            optional("part",Kind::Str,tr_const!("Part number")),
            PLACE_PATTERN,
            param("width",Kind::Num,tr_const!("Width in mm")),
            param("height",Kind::Num,tr_const!("Height in mm")),
            optional("depth",Kind::Num,tr_const!("Depth in mm")),
            optional("face",Kind::Str,FACE),
            optional("x",Kind::Num,tr_const!("Left edge on the face in mm")),
            optional("y",Kind::Num,tr_const!("Top edge on the face in mm")),
            optional("z",Kind::Num,tr_const!("Distance from the face in mm (rails: standoff height)")),
        ],
        run:place_panel_device,
    },
    CtxSpec {
        name:"place_cabinet_device",
        help:tr_const!("Puts a device of the schematic into an enclosure (on the mounting plate, on a rail there, or on the door): its size from its part, snapped onto a rail it fits; placed elsewhere before, it moves"),
        params:&[
            param("enclosure",Kind::Str,ENCLOSURE),
            param("tag",Kind::Str,tr_const!("Device tag")),
            optional("face",Kind::Str,FACE),
            optional("x",Kind::Num,tr_const!("Left edge on the face in mm")),
            optional("y",Kind::Num,tr_const!("Top edge on the face in mm")),
            PLACE_HANDLE,
            PLACE_OFFSET_X,
            PLACE_OFFSET_Y,
            PLACE_CENTRED,
            PLACE_PATTERN,
            CLEARANCE_ABOVE,
            CLEARANCE_BELOW,
            CLEARANCE_LEFT,
            CLEARANCE_RIGHT,
        ],
        run:place_cabinet_device,
    },
    CtxSpec {
        name: "place_part_device",
        help: tr_const!("Makes a device of a part that has no symbol in the schematic and puts it into an enclosure: it has the function definition of the product group of its part, and the next free tag of its letters without a tag given"),
        params: &[
            param("enclosure", Kind::Str, ENCLOSURE),
            param("part", Kind::Str, tr_const!("Part number")),
            optional("tag", Kind::Str, tr_const!("Device tag")),
            optional("face", Kind::Str, FACE),
            optional("x", Kind::Num, tr_const!("Left edge on the face in mm")),
            optional("y", Kind::Num, tr_const!("Top edge on the face in mm")),
            PLACE_HANDLE,
            PLACE_OFFSET_X,
            PLACE_OFFSET_Y,
            PLACE_CENTRED,
            PLACE_PATTERN,
            CLEARANCE_ABOVE,
            CLEARANCE_BELOW,
            CLEARANCE_LEFT,
            CLEARANCE_RIGHT,
        ],
        run: place_part_device,
    },
    CtxSpec {
        name: "place_devices_in_row",
        help: tr_const!("Puts several devices of the schematic into an enclosure in one go, in the order of tags, each beside the one before it: along the rail the first one lies on, else on the face. What stands in the way is passed over, devices placed before move, and those that find no room stay as they are and are listed in left"),
        params: &[
            param("enclosure", Kind::Str, ENCLOSURE),
            param("tags", Kind::List, tr_const!("Device tags")),
            optional("face", Kind::Str, FACE),
            optional("x", Kind::Num, tr_const!("Left edge on the face in mm")),
            optional("y", Kind::Num, tr_const!("Top edge on the face in mm")),
            optional_values("direction", tr_const!("The way the row goes: right (default), left, top or bottom"), &["right", "left", "top", "bottom"]),
            optional("gap", Kind::Num, tr_const!("Free space between two devices in mm (0 by default)")),
            PLACE_HANDLE,
            PLACE_OFFSET_X,
            PLACE_OFFSET_Y,
            PLACE_CENTRED,
            optional("pattern", Kind::Str, tr_const!("Drilling pattern for those of the devices whose part has it; empty for the part's own")),
            CLEARANCE_ABOVE,
            CLEARANCE_BELOW,
            CLEARANCE_LEFT,
            CLEARANCE_RIGHT,
        ],
        run: place_devices_in_row,
    },
    CtxSpec {
        name: "set_auto_glands",
        help: tr_const!("Sets whether a cable that leaves an enclosure and finds no free gland gets one of its size: in the roof for a device in the room, in the bottom for the field or a cabinet hanging on the wall (on by default)"),
        params: &[param("on", Kind::Bool, tr_const!("Add cable glands for new cables"))],
        run: set_auto_glands,
    },
    CtxSpec {
        name: "add_cable_glands",
        help: tr_const!("Adds a cable gland of its size for every cable that leaves an enclosure and finds no free gland: in the roof for a device in the room, in the bottom for the field or a cabinet hanging on the wall"),
        params: &[],
        run: add_cable_glands,
    },
    CtxSpec {
        name: "add_enclosure",
        help: tr_const!("Adds an enclosure: of a system in one of its sizes (or a custom size), or from an enclosure part"),
        params: &[
            param("name", Kind::Str, ENCLOSURE),
            optional("system", Kind::Str, tr_const!("compact, baying, terminal_box, plastic, house_connection or rack19")),
            optional("part", Kind::Str, tr_const!("Enclosure part number")),
            optional("device_tag",Kind::Str,tr_const!("Device tag assigned to this enclosure body")),
            optional("owner_device",Kind::Str,tr_const!("Material owner device tag")),
            optional("bom_excluded",Kind::Bool,tr_const!("Exclude from bill of materials")),
            optional("width", Kind::Num, tr_const!("Width in mm")),
            optional("height", Kind::Num, tr_const!("Height in mm")),
            optional("depth", Kind::Num, tr_const!("Depth in mm")),
            optional("assembly", Kind::Bool, tr_const!("Open mounting assembly without enclosure walls")),
            optional("implicit_plate",Kind::Bool,tr_const!("Generate a default mounting plate when no explicit plate is placed")),
            optional("mounting_origin",Kind::Object,tr_const!("Mounting-face origin as x, y and z; empty object restores the default")),
            optional("mounting_size",Kind::Object,tr_const!("Mounting plate size as width and height; empty object restores the centred plate")),
            optional("door_hinge", Kind::Str, tr_const!("Edge the door is hinged at, seen from the front: left or right")),
            optional("door_leaves", Kind::Str, DOOR_LEAVES),
        ],
        run: add_enclosure,
    },
    CtxSpec {
        name: "set_enclosure",
        help: tr_const!("Changes the system, size and components of an enclosure (plinth, bayed sides, gland plate); anchored items follow"),
        params: &[
            param("enclosure", Kind::Str, ENCLOSURE),
            optional("assembly", Kind::Bool, tr_const!("Open mounting assembly without enclosure walls")),
            optional("implicit_plate",Kind::Bool,tr_const!("Generate a default mounting plate when no explicit plate is placed")),
            optional("mounting_origin",Kind::Object,tr_const!("Mounting-face origin as x, y and z; empty object restores the default")),
            optional("mounting_size",Kind::Object,tr_const!("Mounting plate size as width and height; empty object restores the centred plate")),
            optional("door_hinge", Kind::Str, tr_const!("Edge the door is hinged at, seen from the front: left or right")),
            optional("door_leaves", Kind::Str, DOOR_LEAVES),
            optional("system", Kind::Str, tr_const!("compact, baying, terminal_box, plastic, house_connection or rack19; empty for none")),
            optional("part", Kind::Str, tr_const!("Enclosure part number")),
            optional("device_tag",Kind::Str,tr_const!("Device tag assigned to this enclosure body")),
            optional("owner_device",Kind::Str,tr_const!("Material owner device tag")),
            optional("bom_excluded",Kind::Bool,tr_const!("Exclude from bill of materials")),
            optional("width", Kind::Num, tr_const!("Width in mm")),
            optional("height", Kind::Num, tr_const!("Height in mm")),
            optional("depth", Kind::Num, tr_const!("Depth in mm")),
            optional("plinth", Kind::Num, tr_const!("Plinth height in mm, 0 without plinth")),
            optional("left_open", Kind::Bool, tr_const!("Left side bayed (no side panel)")),
            optional("right_open", Kind::Bool, tr_const!("Right side bayed (no side panel)")),
            optional("gland_plate", Kind::Bool, tr_const!("Bottom with removable gland plate")),
            optional("separation", Kind::Str, SEPARATION),
        ],
        run: set_enclosure,
    },
    CtxSpec {
        name: "bay_enclosure",
        help: tr_const!("Bays an enclosure side by side to the right of another one (line-up); without right_of it leaves its line-up"),
        params: &[
            param("enclosure", Kind::Str, ENCLOSURE),
            optional("right_of", Kind::Str, tr_const!("Enclosure it stands right of; empty to take it out of its line-up")),
        ],
        run: bay_enclosure,
    },
    CtxSpec {
        name: "move_enclosure",
        help: tr_const!("Moves an enclosure or a room in the order of the tree of enclosures and rooms: before or after another one (a bayed enclosure within its line-up, bayed again, or with its line-up; a room among the rooms, onto the level of the other one)"),
        params: &[
            param("enclosure", Kind::Str, ENCLOSURE),
            param("to", Kind::Str, tr_const!("Enclosure or room it goes before or after")),
            optional("after", Kind::Bool, tr_const!("After it instead of before")),
        ],
        run: move_enclosure,
    },
    CtxSpec {
        name: "attach_enclosure",
        help: tr_const!("Bays an enclosure at the joining frame in a side wall of another one (such as the CZ3 of Striebel & John): to its right for a frame in the right wall, to its left for one in the left wall"),
        params: &[
            param("enclosure", Kind::Str, tr_const!("Enclosure with the frame")),
            param("id", Kind::Int, tr_const!("Item id of the frame")),
            optional("other", Kind::Str, tr_const!("Enclosure to attach; without it a new one like the enclosure with the frame")),
        ],
        run: attach_enclosure,
    },
    CtxSpec {
        name: "set_covers",
        help: tr_const!("Fits the plastic covers of all panels of the field grid of an enclosure, or of every enclosure, or takes them all off"),
        params: &[
            param("cover", Kind::Bool, tr_const!("Covers fitted; false takes them off")),
            optional("enclosure", Kind::Str, tr_const!("Enclosure; without it every enclosure")),
        ],
        run: set_covers,
    },
    CtxSpec {
        name: "add_cable_passage",
        help: tr_const!("Adds a cable passage to the right neighbour: round cutouts facing each other in both side walls; wires between the enclosures run through it"),
        params: &[
            param("enclosure", Kind::Str, ENCLOSURE),
            optional("y", Kind::Num, tr_const!("Centre from the top of the enclosure in mm")),
            optional("z", Kind::Num, tr_const!("Centre from the rear wall in mm")),
            optional("diameter", Kind::Num, tr_const!("Diameter in mm")),
        ],
        run: add_cable_passage,
    },
    CtxSpec {
        name: "place_accessory",
        help: tr_const!("Places an enclosure accessory (fan, filter, cable gland, light, handle, PE bar) on a face"),
        params: &[
            param("enclosure", Kind::Str, ENCLOSURE),
            param("part", Kind::Str, tr_const!("Accessory part number, e.g. GEN.GLAND-M25")),
            param("face", Kind::Str, FACE),
            optional("x", Kind::Num, tr_const!("Left edge on the face in mm")),
            optional("y", Kind::Num, tr_const!("Top edge on the face in mm")),
            optional("anchor_x", Kind::Str, ANCHOR),
            optional("anchor_y", Kind::Str, ANCHOR),
            optional("fastening", Kind::Str, tr_const!("auto, tapped, through, rivet_nut, rivet, stud, clip or adhesive (rails: screwed or riveted)")),
            PLACE_HANDLE,
            PLACE_OFFSET_X,
            PLACE_OFFSET_Y,
            PLACE_CENTRED,
            PLACE_COUNT,
            PLACE_DIRECTION,
            PLACE_GAP,
            PLACE_PATTERN,
            CLEARANCE_ABOVE,
            CLEARANCE_BELOW,
            CLEARANCE_LEFT,
            CLEARANCE_RIGHT,
        ],
        run: place_accessory,
    },
    CtxSpec {
        name: "place_cutout",
        help: tr_const!("Cuts an opening into a face of an enclosure: a rectangle, a round one, a slot, a hexagon or an octagon"),
        params: &[
            param("enclosure", Kind::Str, ENCLOSURE),
            param("x", Kind::Num, tr_const!("Middle of the cutout from the left edge of the face in mm")),
            param("y", Kind::Num, tr_const!("Middle of the cutout from the top edge of the face in mm")),
            optional("face", Kind::Str, FACE),
            CUTOUT_SHAPE,
            optional("width", Kind::Num, tr_const!("Width in mm")),
            optional("height", Kind::Num, tr_const!("Height in mm")),
            CUTOUT_DIAMETER,
            CUTOUT_ANGLE,
            CUTOUT_RADIUS,
            CUTOUT_OUTLINE,
            CUTOUT_DXF,
        ],
        run: place_cutout,
    },
    CtxSpec {
        name: "place_profile",
        help: tr_const!("Places a mounting rail, a cable duct or a busbar system, as its part says, with a length on a face"),
        params: &[
            param("enclosure", Kind::Str, ENCLOSURE),
            param("part", Kind::Str, tr_const!("Part number of a mounting rail, cable duct or busbar system, e.g. GEN.RAIL-TS35-1M")),
            param("x", Kind::Num, tr_const!("Left edge on the face in mm")),
            param("y", Kind::Num, tr_const!("Top edge on the face in mm")),
            param("length", Kind::Num, tr_const!("Length in mm")),
            optional("vertical", Kind::Bool, tr_const!("Runs from top to bottom instead of from left to right")),
            optional("face", Kind::Str, FACE),
            optional_values("adopt_length", tr_const!("drawn (default): the length given; free: that of the free space it is in; face: that of its face or mounting plate, from edge to edge; neighbour: that of the nearest rail, duct or busbar that runs the same way, with both ends of one beside it"), &["drawn", "free", "face", "neighbour"]),
            PLACE_OFFSET_X,
            PLACE_OFFSET_Y,
            PLACE_CENTRED,
            PLACE_COUNT,
            PLACE_DIRECTION,
            PLACE_GAP,
        ],
        run: place_profile,
    },
    CtxSpec {
        name: "delete_panel_items",
        help: tr_const!("Deletes items of the panel layout; items mounted on them stay in place, and the devices go back to those to place"),
        params: &[
            param("enclosure", Kind::Str, ENCLOSURE),
            param("ids", Kind::Ids, IDS),
            optional("with_mounted", Kind::Bool, tr_const!("Deletes the items mounted on them too")),
        ],
        run: delete_panel_items,
    },
    CtxSpec {
        name: "rename_enclosure",
        help: tr_const!("Renames an enclosure or room; its copper bars, manufacturing jobs, installation plan pages and place in the plant layout follow"),
        params: &[
            param("enclosure", Kind::Str, ENCLOSURE),
            param("new_name", Kind::Str, tr_const!("New name of the enclosure (location, e.g. +CAB2)")),
        ],
        run: |c, a| c.edit(|p| rename_enclosure(p, a)),
    },
    CtxSpec {
        name:"place_mounting_plate",
        help:tr_const!("Places an explicit mounting plate in a cabinet or open assembly"),
        params:&[
            param("enclosure",Kind::Str,ENCLOSURE),
            param("width",Kind::Num,tr_const!("Width in mm")),
            param("height",Kind::Num,tr_const!("Height in mm")),
            optional("thickness",Kind::Num,tr_const!("Plate thickness in mm")),
            optional("part",Kind::Str,tr_const!("Part number")),
            optional("x",Kind::Num,tr_const!("Left edge on the face in mm")),
            optional("y",Kind::Num,tr_const!("Top edge on the face in mm")),
            optional("z",Kind::Num,tr_const!("Distance from the face in mm (rails: standoff height)")),
        ],
        run:place_mounting_plate,
    },
    CtxSpec {
        name: "add_mounting_plane",
        help: tr_const!("Adds a mounting plane to a cabinet: a plate on stand-offs, a partition, a barrier or a swing frame that carries devices, rails and cable ducts on both sides (faces plane1a, plane1b, ...); partitions and barriers divide it into compartments"),
        params: &[
            param("enclosure", Kind::Str, ENCLOSURE),
            optional("kind", Kind::Str, PLANE_KIND),
            optional("parallel_to", Kind::Str, PLANE_BASE),
            optional("name", Kind::Str, tr_const!("Name of the mounting plane")),
            optional("x", Kind::Num, PLANE_X),
            optional("y", Kind::Num, PLANE_Y),
            optional("width", Kind::Num, tr_const!("Width in mm")),
            optional("height", Kind::Num, tr_const!("Height in mm")),
            optional("distance", Kind::Num, PLANE_DISTANCE),
            optional("thickness", Kind::Num, tr_const!("Plate thickness in mm")),
            optional("part", Kind::Str, tr_const!("Part number")),
            optional("standoff_part", Kind::Str, PLANE_STANDOFF),
            optional("hinge", Kind::Str, PLANE_HINGE),
        ],
        run: |c, a| c.edit(|p| add_mounting_plane(p, a)),
    },
    CtxSpec {
        name: "set_mounting_plane",
        help: tr_const!("Changes the name, place, size, kind or parts of a mounting plane; what is mounted on it moves with it"),
        params: &[
            param("enclosure", Kind::Str, ENCLOSURE),
            param("plane", Kind::Str, PLANE),
            optional("kind", Kind::Str, PLANE_KIND),
            optional("parallel_to", Kind::Str, PLANE_BASE),
            optional("name", Kind::Str, tr_const!("Name of the mounting plane")),
            optional("x", Kind::Num, PLANE_X),
            optional("y", Kind::Num, PLANE_Y),
            optional("width", Kind::Num, tr_const!("Width in mm")),
            optional("height", Kind::Num, tr_const!("Height in mm")),
            optional("distance", Kind::Num, PLANE_DISTANCE),
            optional("thickness", Kind::Num, tr_const!("Plate thickness in mm")),
            optional("part", Kind::Str, tr_const!("Part number")),
            optional("standoff_part", Kind::Str, PLANE_STANDOFF),
            optional("hinge", Kind::Str, PLANE_HINGE),
        ],
        run: |c, a| c.edit(|p| set_mounting_plane(p, a)),
    },
    CtxSpec {
        name: "remove_mounting_plane",
        help: tr_const!("Removes a mounting plane with everything mounted on it"),
        params: &[param("enclosure", Kind::Str, ENCLOSURE), param("plane", Kind::Str, PLANE)],
        run: |c, a| c.edit(|p| remove_mounting_plane(p, a)),
    },
    CtxSpec {
        name: "take_over_enclosure",
        help: tr_const!("Gives a cabinet the mounting planes, the area of the mounting plate and the settings of items (fastening, drilling pattern, collision class, closed and preferred ducts) that another cabinet has and it lacks; no item is added, and what is left to do by hand is listed in open"),
        params: &[
            param("enclosure", Kind::Str, ENCLOSURE),
            param("template", Kind::Str, tr_const!("The cabinet to take over from: its name, or its id from similar_enclosures")).no_file(),
        ],
        run: similar::take_over,
    },
    CtxSpec {
        name: "set_panel_item",
        help: tr_const!("Changes position, face, fastening or anchors of a panel item"),
        params: &[
            param("enclosure", Kind::Str, ENCLOSURE),
            param("id", Kind::Int, tr_const!("Item id")),
            optional("part",Kind::Str,tr_const!("Part number")),
            optional("x", Kind::Num, tr_const!("Left edge on the face in mm")),
            optional("y", Kind::Num, tr_const!("Top edge on the face in mm")),
            optional("z", Kind::Num, tr_const!("Distance from the face in mm (rails: standoff height)")),
            optional("face", Kind::Str, FACE),
            optional("width",Kind::Num,tr_const!("Width in mm")),
            optional("height",Kind::Num,tr_const!("Height in mm")),
            optional("depth",Kind::Num,tr_const!("Depth in mm")),
            optional("rotation",Kind::Int,tr_const!("Clockwise panel rotation in degrees (0, 90, 180 or 270)")),
            optional("infer_rotation",Kind::Bool,tr_const!("Infer panel rotation from part dimensions")),
            optional("anchor_x", Kind::Str, ANCHOR),
            optional("anchor_y", Kind::Str, ANCHOR),
            optional("fastening", Kind::Str, tr_const!("auto, tapped, through, rivet_nut, rivet, stud, clip or adhesive (rails: screwed or riveted)")),
            PLACE_PATTERN,
            optional("part_size", Kind::Bool, tr_const!("Gives a device or accessory the width, height and depth of its part again")),
            CLEARANCE_ABOVE,
            CLEARANCE_BELOW,
            CLEARANCE_LEFT,
            CLEARANCE_RIGHT,
            optional("part_clearances", Kind::Bool, tr_const!("Takes the clearances given by hand away: those of the part apply again")),
            optional("machining", Kind::Bool, tr_const!("The machine makes its holes and cutouts (false: they are left out of the drilling pattern and the programs)")),
            optional("machining_preset", Kind::Bool, tr_const!("Takes the item's own setting of machining off: made by machine or by hand as its surface (machining_strategy by_hand)")),
            optional("mounted_on",Kind::Int,tr_const!("Mounting parent item id; 0 detaches without moving the item")),
            optional("rail_mount_override",Kind::Bool,tr_const!("Keep the instance mounting datum instead of refreshing it from its part")),
            optional("rail_vertical",Kind::Bool,tr_const!("Mounting rail runs vertically")),
            optional("rail_offset",Kind::Num,tr_const!("Mounting datum offset across the rail in mm")),
            optional("clip_on",Kind::Num,tr_const!("Distance from rail top to device rear in mm")),
            optional("terminal",Kind::Str,tr_const!("Terminal designation; empty for the whole device")),
            optional("single_part",Kind::Bool,tr_const!("This footprint represents only its own part")),
            optional("owner_device",Kind::Str,tr_const!("Material owner device tag")),
            optional("bom_excluded",Kind::Bool,tr_const!("Exclude from bill of materials")),
            optional("cover",Kind::Bool,tr_const!("Panel of a field grid: with its plastic cover (false: taken off)")),
            optional("closed", Kind::Bool, tr_const!("Closed: nothing is routed along it")),
            optional("preferred", Kind::Bool, tr_const!("Preferred: the routing takes a longer way along it")),
            CUTOUT_SHAPE,
            CUTOUT_DIAMETER,
            CUTOUT_ANGLE,
            CUTOUT_RADIUS,
            CUTOUT_OUTLINE,
            CUTOUT_DXF,
        ],
        run: set_panel_item,
    },
    CtxSpec {
        name: "list_mounting_points",
        help: tr_const!("Lists the mounting points of an enclosure (faces, rails, mounting plates), the handles of the rail clips of its devices and the pairs items are mounted by, with places on the face; with id every handle and mounting point of that item"),
        params: &[param("enclosure", Kind::Str, ENCLOSURE), optional("id", Kind::Int, tr_const!("Item id"))],
        run: |c, a| list_mounting_points(c.project(), a),
    },
    CtxSpec {
        name: "mount_panel_item",
        help: tr_const!("Mounts an item by a pair of points: its handle comes to lie on a mounting point of a rail, of the face or of another item (list_mounting_points)"),
        params: &[
            param("enclosure", Kind::Str, ENCLOSURE),
            param("id", Kind::Int, tr_const!("Item id")),
            optional("rail", Kind::Int, tr_const!("Rail id; the nearest rail on the face of the device by default")),
            optional("support", Kind::Int, tr_const!("Id of the item it is mounted on, 0 for the face; by default the rail, or for a handle of its back what it is on already")),
            optional("handle", Kind::Str, tr_const!("Handle of the item: start (left or top edge), center (default) or end of the rail clip of a device; top_left, top, top_right, left, middle, right, bottom_left, bottom or bottom_right of its back; hole1, hole2 … for the drill holes of its part")),
            optional("receiver", Kind::Str, tr_const!("Mounting point: line (anywhere along it, default), start (left or top end), center or end of a rail; top_left to bottom_right of the face or of the front of an item; hole1, hole2 … of an item")),
            optional("offset", Kind::Num, tr_const!("Place of the handle on the line in mm from the start of the rail; the place nearest to the device by default")),
        ],
        run: mount_panel_item,
    },
    CtxSpec {
        name: "list_constraints",
        help: tr_const!("Lists the constraints between the items of an enclosure with what is measured now and whether they hold"),
        params: &[param("enclosure", Kind::Str, ENCLOSURE)],
        run: |c, a| constraints::list(c.project(), a),
    },
    CtxSpec {
        name: "add_constraint",
        help: tr_const!("Adds a constraint between points of two items of an enclosure; it is checked, no item moves"),
        params: &[
            param("enclosure", Kind::Str, ENCLOSURE),
            param("kind", Kind::Str, tr_const!("coincide, align (same place on the axis), distance, offset (along the axis), angle or fix (stays where it is; one item)")),
            param("item", Kind::Int, tr_const!("Item id")),
            optional("point", Kind::Str, POINT),
            optional("other", Kind::Int, tr_const!("Id of the second item")),
            optional("other_point", Kind::Str, POINT),
            optional("value", Kind::Num, tr_const!("mm, or degrees of an angle; what is measured now by default")),
            optional("axis", Kind::Str, AXIS),
            optional("driving", Kind::Bool, tr_const!("It is to hold (default); otherwise it only measures")),
        ],
        run: constraints::add,
    },
    CtxSpec {
        name: "edit_constraint",
        help: tr_const!("Changes the value, the axis or the use of a constraint"),
        params: &[
            param("enclosure", Kind::Str, ENCLOSURE),
            param("id", Kind::Int, CONSTRAINT),
            optional("value", Kind::Num, tr_const!("mm, or degrees of an angle")),
            optional("axis", Kind::Str, AXIS),
            optional("driving", Kind::Bool, tr_const!("It is to hold; otherwise it only measures")),
        ],
        run: constraints::edit,
    },
    CtxSpec {
        name: "delete_constraint",
        help: tr_const!("Deletes a constraint; the items stay as they are"),
        params: &[param("enclosure", Kind::Str, ENCLOSURE), param("id", Kind::Int, CONSTRAINT)],
        run: constraints::delete,
    },
    CtxSpec {
        name: "list_panel_dimensions",
        help: tr_const!("Lists the dimensions on the faces of an enclosure with what they measure"),
        params: &[param("enclosure", Kind::Str, ENCLOSURE)],
        run: |c, a| dimensions::list(c.project(), a),
    },
    CtxSpec {
        name: "add_panel_dimension",
        help: tr_const!("Adds a dimension between two points on a face of an enclosure; an end on a point of an item follows the item"),
        params: &[
            param("enclosure", Kind::Str, ENCLOSURE),
            optional("face", Kind::Str, tr_const!("Face with the points, the mounting plate by default")),
            optional("kind", Kind::Str, DIMENSION_KIND),
            optional("x1", Kind::Num, FIRST_END),
            optional("y1", Kind::Num, FIRST_END),
            optional("item", Kind::Int, tr_const!("Item the first end follows, 0 for the face")),
            optional("point", Kind::Str, DIMENSION_POINT),
            optional("x2", Kind::Num, SECOND_END),
            optional("y2", Kind::Num, SECOND_END),
            optional("other", Kind::Int, tr_const!("Item the second end follows, 0 for the face")),
            optional("other_point", Kind::Str, DIMENSION_POINT),
            optional("offset", Kind::Num, DIMENSION_OFFSET),
        ],
        run: dimensions::add,
    },
    CtxSpec {
        name: "edit_panel_dimension",
        help: tr_const!("Changes the direction, the ends or the place of the line of a dimension of the panel layout"),
        params: &[
            param("enclosure", Kind::Str, ENCLOSURE),
            param("id", Kind::Int, DIMENSION),
            optional("kind", Kind::Str, DIMENSION_KIND),
            optional("x1", Kind::Num, FIRST_END),
            optional("y1", Kind::Num, FIRST_END),
            optional("item", Kind::Int, tr_const!("Item the first end follows, 0 for the face")),
            optional("point", Kind::Str, DIMENSION_POINT),
            optional("x2", Kind::Num, SECOND_END),
            optional("y2", Kind::Num, SECOND_END),
            optional("other", Kind::Int, tr_const!("Item the second end follows, 0 for the face")),
            optional("other_point", Kind::Str, DIMENSION_POINT),
            optional("offset", Kind::Num, DIMENSION_OFFSET),
        ],
        run: dimensions::edit,
    },
    CtxSpec {
        name: "delete_panel_dimension",
        help: tr_const!("Deletes a dimension of the panel layout"),
        params: &[param("enclosure", Kind::Str, ENCLOSURE), param("id", Kind::Int, DIMENSION)],
        run: dimensions::delete,
    },
    CtxSpec {
        name: "set_layout_units",
        help: tr_const!("Sets the units the panel layout shows its sizes and dimensions in; all values stay stored and entered in mm"),
        params: &[param("units", Kind::Str, tr_const!("mm, in (decimal inches) or fraction (inches with fractions to 1/16)"))],
        run: dimensions::set_units,
    },
    CtxSpec {
        name: "arrange_panel_items",
        help: tr_const!("Aligns items, spaces them evenly, packs them side by side, fits rails and cable ducts in between ducts, lines devices up on a rail or copies items in a pattern"),
        params: &[
            param("enclosure", Kind::Str, ENCLOSURE),
            param("ids", Kind::Ids, IDS),
            param("action", Kind::Str, tr_const!("left, center_x, right, top, center_y, bottom, distribute_x, distribute_y, pack_left, pack_right, pack_top, pack_bottom (side by side towards that end), fit (rails, cable ducts and busbars to the nearest duct or the edge at both ends), fit_left, fit_right, fit_top, fit_bottom (at that end only), length (one length for them; fit and length answer with refused, the ids of those left as they are), rotate, rail or pattern")),
            optional("rail", Kind::Int, tr_const!("Rail id (action rail)")),
            optional("gap", Kind::Num, tr_const!("Gap in mm between the devices on the rail or the items packed, or before the duct or edge an item is fitted to")),
            optional("length", Kind::Num, tr_const!("Length in mm (action length)")),
            optional("columns", Kind::Int, tr_const!("Columns of the pattern")),
            optional("rows", Kind::Int, tr_const!("Rows of the pattern")),
            optional("pitch_x", Kind::Num, tr_const!("Horizontal pitch of the pattern in mm")),
            optional("pitch_y", Kind::Num, tr_const!("Vertical pitch of the pattern in mm")),
        ],
        run: arrange_panel_items,
    },
    CtxSpec {
        name: "copy_panel_items",
        help: tr_const!("Copies items with the items mounted on them to x / y on a face, also of another enclosure; devices are left out (a device is placed once)"),
        params: &[
            param("enclosure", Kind::Str, ENCLOSURE),
            param("ids", Kind::Ids, IDS),
            param("x", Kind::Num, tr_const!("Left edge on the face in mm")),
            param("y", Kind::Num, tr_const!("Top edge on the face in mm")),
            optional("face", Kind::Str, FACE),
            optional("to", Kind::Str, tr_const!("Enclosure the copies go to (location, e.g. +CAB2); the same one without")),
        ],
        run: copy_panel_items,
    },
    CtxSpec {
        name: "group_panel_items",
        help: tr_const!("Groups items into an assembly that is selected and moved together; without a name the items leave their assemblies"),
        params: &[param("enclosure", Kind::Str, ENCLOSURE), param("ids", Kind::Ids, IDS), optional("name", Kind::Str, tr_const!("Name of the assembly"))],
        run: group_panel_items,
    },
    CtxSpec {
        name: "save_panel_macro",
        help: tr_const!("Saves items of an enclosure as a 3D macro of the project"),
        params: &[
            param("enclosure", Kind::Str, ENCLOSURE),
            param("ids", Kind::Ids, IDS),
            param("name", Kind::Str, tr_const!("Macro name")),
            optional("update", Kind::Bool, tr_const!("Also update the placements of the macro of this name (the answer gives their number as placements)")),
        ],
        run: save_panel_macro,
    },
    CtxSpec {
        name: "update_panel_macro",
        help: tr_const!("Updates every placement of a 3D macro (the assemblies inserted from it) to its current items: each keeps its place and the devices placed in it; lists the enclosures"),
        params: &[param("macro", Kind::Str, tr_const!("Macro name"))],
        run: update_panel_macro,
    },
    CtxSpec {
        name: "insert_panel_macro",
        help: tr_const!("Inserts a 3D macro as an assembly: anchored items at their place, the others relative to x / y on the face"),
        params: &[
            param("enclosure", Kind::Str, ENCLOSURE),
            param("macro", Kind::Str, tr_const!("Macro name")),
            optional("face", Kind::Str, FACE),
            optional("x", Kind::Num, tr_const!("Left edge on the face in mm")),
            optional("y", Kind::Num, tr_const!("Top edge on the face in mm")),
        ],
        run: insert_panel_macro,
    },
    CtxSpec {
        name: "list_layout_views",
        help: tr_const!("Lists the saved views of the 3D view of the panel layout"),
        params: &[],
        run: |c, _| views::list(c.project()),
    },
    CtxSpec {
        name: "save_layout_view",
        help: tr_const!("Saves a view of the 3D view under a name: the direction and place it is looked from and what is shown; a view of that name is replaced"),
        params: &[
            param("view", Kind::Str, VIEW),
            param("enclosure", Kind::Str, ENCLOSURE),
            optional("yaw", Kind::Num, tr_const!("Direction looked from around the vertical axis in degrees: 0 the front, 90 the right side, 30 by default")),
            optional("pitch", Kind::Num, tr_const!("Direction looked from upwards in degrees: 0 level, 86 from above, 20 by default")),
            optional("distance", Kind::Num, tr_const!("Distance of the eye from the point looked at in mm; 0 (default) fits everything shown")),
            optional("x", Kind::Num, VIEW_TARGET),
            optional("y", Kind::Num, VIEW_TARGET),
            optional("z", Kind::Num, VIEW_TARGET),
            optional("shown", Kind::List, tr_const!("What is shown: the names of the view settings that are on, as list_layout_views gives them")),
            optional("section_axis", Kind::Str, tr_const!("The axis (x, y or z) of the plane the view is cut open at; without it there is no section")),
            optional("section_at", Kind::Num, tr_const!("Where the section plane cuts its axis in mm (what lies beyond is left out)")),
            optional("section_flip", Kind::Bool, tr_const!("Leave out what lies before the section plane instead")),
            optional("home", Kind::Bool, VIEW_HOME),
        ],
        run: views::save,
    },
    CtxSpec {
        name: "set_layout_view",
        help: tr_const!("Renames a saved view of the 3D view or makes it the one Home goes to"),
        params: &[param("view", Kind::Str, VIEW), optional("new_name", Kind::Str, tr_const!("New name")), optional("home", Kind::Bool, VIEW_HOME)],
        run: views::set,
    },
    CtxSpec {
        name: "delete_layout_view",
        help: tr_const!("Deletes a saved view of the 3D view"),
        params: &[param("view", Kind::Str, VIEW)],
        run: views::delete,
    },
];

const VIEW: &str = tr_const!("Name of the saved view");
const VIEW_TARGET: &str = tr_const!("Point looked at, in mm in the 3D view: x to the right, y up, z to the front");
const VIEW_HOME: &str = tr_const!("Home of the view cube goes to this view while its enclosure is shown");

pub(super) const ENCLOSURE: &str = tr_const!("Enclosure (location, e.g. +CAB1)");

const IDS: &str = tr_const!("Item ids");

pub(super) const FACE: &str = tr_const!("plate, door, left, right, rear, roof, bottom or a side of a mounting plane (plane1a, plane1b)");

const PLANE: &str = tr_const!("Mounting plane: its name or its number in the cabinet (1 is the first)");
const PLANE_KIND: &str = tr_const!("plate (on stand-offs), partition, barrier or swing_frame");
const SEPARATION: &str = tr_const!("Form of internal separation (IEC 61439-2): 1, 2a, 2b, 3a, 3b, 4a or 4b; empty: not declared");
const PLANE_BASE: &str = tr_const!("Face the plane is parallel to: plate, left, right, rear, roof or bottom (a swing frame: plate)");
const PLANE_X: &str = tr_const!("Left edge in the coordinates of the face it is parallel to, mm");
const PLANE_Y: &str = tr_const!("Top edge in the coordinates of the face it is parallel to, mm");
const PLANE_DISTANCE: &str = tr_const!("Distance from the face it is parallel to in mm (the length of the stand-offs)");
const PLANE_STANDOFF: &str = tr_const!("Part number of the stand-offs of a plate; empty: the stand-off of the catalog as long as the distance");
const PLANE_HINGE: &str = tr_const!("Edge a swing frame is hinged at, seen from the front: left or right");

const ANCHOR: &str = tr_const!("Anchor along the axis: free, start:<mm>, center:<mm>, end:<mm> or stretch:<mm>,<mm>");

/// The enclosure and the face the arguments `enclosure` and `face` name for a device (default: the mounting plate).
pub(super) fn device_place(prj: &Project, a: &Args) -> Result<(usize, Face), String> {
    let ei = enclosure_index(prj, a.req("enclosure"))?;
    let e = &prj.layout.enclosures[ei];
    if e.is_room() {
        return Err(tr_fmt!("{} is a room: use mount_on_wall", e.name));
    }
    let face = face_arg(e, a, "face")?.unwrap_or_default();
    if !e.faces().contains(&face) {
        return Err(tr("Open assemblies support only the mounting face").into());
    }
    Ok((ei, face))
}

pub(super) fn face_arg(e: &Enclosure, a: &Args, name: &str) -> Result<Option<Face>, String> {
    let face = |f: &str| Face::from_key(f).or_else(|| panel::plane_face_from_key(e, f));
    a.str(name).map(|f| face(f).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown face: {}", f)))).transpose()
}

/// Key of the face of an item: of a side of a mounting plane its key in its cabinet.
fn item_face_key(prj: &Project, it: &PanelItem) -> String {
    match it.face {
        Face::Plane(..) => prj.layout.enclosures.iter().find(|e| e.items.iter().any(|i| i.id == it.id)).map_or_else(|| it.face.key().to_string(), |e| e.face_key(it.face)),
        f => f.key().to_string(),
    }
}

fn plane_json(e: &Enclosure, pl: &panel::MountingPlane) -> Value {
    let (lo, hi) = panel::sheet_box(e, pl);
    let sides = [0, 1].map(|s| Face::Plane(pl.id, s));
    json!({
        "id": pl.id,
        "enclosure": e.name,
        "name": pl.name,
        "kind": pl.kind.key(),
        "parallel_to": pl.base.key(),
        "x": pl.x, "y": pl.y, "width": pl.w, "height": pl.h,
        "distance": pl.distance,
        "thickness": pl.thickness,
        "part": pl.part,
        "standoff_part": panel::standoff_part(pl),
        "standoffs": panel::standoff_points(pl).len(),
        "hinge": pl.hinge.key(),
        "sheet_box": [lo, hi],
        "faces": sides.iter().map(|f| json!({
            "face": e.face_key(*f),
            "title": e.face_title(*f),
            "frame": panel::face_frame(e, *f),
            "room": e.face_room(*f),
            "items": e.items.iter().filter(|i| i.face == *f).count(),
        })).collect::<Vec<_>>(),
    })
}

/// The plane of an enclosure named by the parameter `plane`.
fn plane_arg(e: &Enclosure, a: &Args) -> Result<u64, String> {
    let what = a.req("plane");
    panel::find_plane(e, what).ok_or_else(|| tr_fmt!("{} has no mounting plane {}", e.name, what))
}

/// Takes the parameters of a mounting plane that are given into `pl`.
fn plane_params(pl: &mut panel::MountingPlane, a: &Args) -> Result<(), String> {
    if let Some(k) = a.str("kind") {
        pl.kind = panel::PlaneKind::from_key(k).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown kind of mounting plane: {}", k)))?;
    }
    if let Some(b) = a.str("parallel_to") {
        pl.base = Face::from_key(b).filter(|f| panel::PLANE_BASES.contains(f)).ok_or_else(|| tr_fmt!("A mounting plane cannot be parallel to {}", b))?;
    }
    if let Some(h) = a.str("hinge") {
        pl.hinge = panel::DoorHinge::from_key(h).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown door hinge: {}", h)))?;
    }
    if let Some(v) = a.num("x") {pl.x = v;}
    if let Some(v) = a.num("y") {pl.y = v;}
    if let Some(v) = num_in(a, "width", 10.0, NO_MAX)? {pl.w = v;}
    if let Some(v) = num_in(a, "height", 10.0, NO_MAX)? {pl.h = v;}
    if let Some(v) = num_in(a, "distance", 0.0, NO_MAX)? {pl.distance = v;}
    if let Some(v) = num_in(a, "thickness", 0.1, NO_MAX)? {pl.thickness = v;}
    if let Some(v) = a.str("part") {pl.part = v.trim().into();}
    if let Some(v) = a.str("standoff_part") {pl.standoff = v.trim().into();}
    Ok(())
}

fn add_mounting_plane(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let ei = enclosure_index(prj, a.req("enclosure"))?;
    let e = &prj.layout.enclosures[ei];
    // The place and size its kind has in this cabinet, then what is given.
    let mut given = panel::MountingPlane::default();
    plane_params(&mut given, a)?;
    let mut pl = panel::default_plane(e, given.kind, given.base);
    plane_params(&mut pl, a)?;
    pl.name = a.str("name").unwrap_or("").trim().into();
    let id = panel::add_plane(prj, ei, pl)?;
    let e = &prj.layout.enclosures[ei];
    Ok(plane_json(e, panel::plane(e, id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No enclosure {}", a.req("enclosure"))))?))
}

fn set_mounting_plane(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let ei = enclosure_index(prj, a.req("enclosure"))?;
    let e = &prj.layout.enclosures[ei];
    let id = plane_arg(e, a)?;
    let mut pl = panel::plane(e, id).cloned().unwrap_or_default();
    plane_params(&mut pl, a)?;
    if let Some(name) = a.str("name").map(str::trim).filter(|n| !n.is_empty()) {
        if e.planes.iter().any(|x| x.id != id && x.name == name) {
            return Err(tr_fmt!("{} already has a mounting plane {}", e.name, name));
        }
        pl.name = name.into();
    }
    panel::normalize_plane(&mut pl);
    let e = &mut prj.layout.enclosures[ei];
    if let Some(old) = e.planes.iter_mut().find(|x| x.id == id) {
        *old = pl;
    }
    let e = &prj.layout.enclosures[ei];
    Ok(plane_json(e, panel::plane(e, id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No enclosure {}", a.req("enclosure"))))?))
}

fn remove_mounting_plane(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let ei = enclosure_index(prj, a.req("enclosure"))?;
    let e = &mut prj.layout.enclosures[ei];
    let id = plane_arg(e, a)?;
    let name = panel::plane(e, id).map(|x| x.name.clone()).unwrap_or_default();
    let before = e.items.len();
    panel::remove_plane(e, id);
    Ok(json!({ "removed": name, "items_removed": before - e.items.len() }))
}

fn list_mounting_planes(prj: &Project, a: &Args) -> Result<Value, String> {
    let only = a.str("enclosure").map(|name| enclosure_index(prj, name)).transpose()?;
    let list: Vec<Value> = prj
        .layout
        .enclosures
        .iter()
        .enumerate()
        .filter(|(i, _)| only.is_none_or(|k| k == *i))
        .flat_map(|(_, e)| e.planes.iter().map(move |pl| plane_json(e, pl)))
        .collect();
    Ok(Value::Array(list))
}

fn align_arg(a: &Args, name: &str) -> Result<Option<Align>, String> {
    a.str(name).map(|v| Align::parse(v).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown anchor: {}", v)))).transpose()
}

fn fastening_arg(a: &Args) -> Result<Option<Fastening>, String> {
    a.str("fastening").map(|v| Fastening::from_key(v).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown fastening: {}", v)))).transpose()
}

fn bool_arg(a: &Args, name: &str) -> Option<bool> {
    a.value(name).and_then(Value::as_bool)
}

pub(super) fn item_json(prj: &Project, it: &PanelItem) -> Value {
    let part = openecraft_core::parts::find_part(prj, None, &it.part);
    let part = part.as_deref();
    let enclosure = prj.layout.enclosures.iter().find(|e| e.items.iter().any(|i| i.id == it.id));
    let mut v = json!({
        "id": it.id,
        "kind": panel::types::item_type(it.kind).key,
        "tag": it.tag,
        "terminal":it.terminal,
        "single_part":it.single_part,
        "owner_device":it.owner_device,"bom_excluded":it.bom_excluded,
        "mounting_height":enclosure.and_then(|e|panel::mounting_height(e,it)),
        "part": it.part,
        "face": item_face_key(prj, it),
        "x": it.x, "y": it.y, "w": it.w, "h": it.h, "z": it.z, "d": it.d,
        "rotation":it.rotation,"effective_rotation":panel::device_rotation(prj,it).degrees(),
        "fastening": Fastening::resolve(it, part).key(),
        "pattern": it.pattern,
        "patterns": part.map(|p| p.mounting_data.patterns.iter().map(|d| d.name.as_str()).collect::<Vec<_>>()).unwrap_or_default(),
        "anchor": [it.anchor.x.text(), it.anchor.y.text()],
        "group": it.group,
        "mounted_on":it.mounted_on,"mounting_explicit":it.mounting_explicit,"rail_mount_override":it.rail_mount_override,"rail_mount":it.rail_mount,"rail_vertical":it.rail_vertical,
        "handle":it.pair.handle,"receiver":it.pair.receiver,
        "uncovered":it.uncovered,
        "closed":it.closed,"preferred":it.preferred,
        "machining":enclosure.is_none_or(|e| prj.layout.manufacturing.strategy.machines(e, it, it.face)),
        "machining_preset":it.not_machined.is_none(),
    });
    if !it.clearances.is_empty() {
        v["clearances"] = json!(it.clearances);
    }
    if it.kind == ItemKind::Cutout && it.opening.is_cutout() {
        v["shape"] = if it.round { "round" } else { it.cutout.shape.key() }.into();
        v["angle"] = it.cutout.angle.into();
        v["radius"] = it.cutout.radius.into();
        if !it.outline.is_empty() {
            // From the left and top edge of the cutout.
            v["outline"] = it.outline.iter().map(|[x, y]| json!([x * it.w, y * it.h])).collect::<Vec<_>>().into();
        }
    }
    v
}

/// Line-up of an enclosure: neighbours and the cable passages to the right one.
fn lineup_json(prj: &Project, ei: usize) -> Value {
    let (left, right) = panel::neighbours(&prj.layout, ei);
    let name = |i: Option<usize>| i.map(|i| prj.layout.enclosures[i].name.clone());
    let pos = panel::positions(&prj.layout);
    let passages: Vec<Value> = panel::passages(&prj.layout, &pos, ei)
        .into_iter()
        .map(|x| json!({ "y": x.at[1] - pos[ei][1], "z": x.at[2] - pos[ei][2], "cutouts": [x.cutouts.0, x.cutouts.1] }))
        .collect();
    json!({ "right_of": name(left), "left_of": name(right), "position": pos[ei], "passages_right": passages })
}

fn enclosure_json(prj: &Project, e: &Enclosure) -> Value {
    let components: Vec<Value> = panel::components(e).into_iter().map(|c| json!({ "role": c.role.title(), "part": c.part, "count": c.count })).collect();
    let faces: Vec<Value> = e
        .faces()
        .iter()
        .filter_map(|&f| {
            let items: Vec<Value> = e.items.iter().filter(|i| i.face == f).map(|i| item_json(prj, i)).collect();
            (!items.is_empty()).then(|| json!({ "face": e.face_key(f), "items": items }))
        })
        .collect();
    let ei = prj.layout.enclosures.iter().position(|x| std::ptr::eq(x, e)).unwrap_or(0);
    let mm = |s: [f32; 3]| format!("{:.0} x {:.0} x {:.0}", s[0], s[1], s[2]);
    let unused = panel::unused_model_size(prj, e)
        .map(|s| tr_fmt!("The 3D model of {} is {} mm, the enclosure {} mm: it is not used, the 3D view shows plain walls", e.part, mm(s), mm([e.width, e.height, e.depth])));
    json!({
        "name": e.name,
        "kind":format!("{:?}",e.kind).to_lowercase(),
        "implicit_plate":!e.no_implicit_plate,
        "mounting_origin":e.mounting_origin,
        "mounting_size":e.mounting_size,
        "door_hinge":e.door_hinge.key(),
        "door_leaves":e.door_leaves.iter().map(|l| json!({"x": l.x, "width": l.w, "hinge": l.hinge.key()})).collect::<Vec<_>>(),
        "mounting_frame":panel::face_frame(e,Face::Plate),
        "lineup": lineup_json(prj, ei),
        "system": e.build.system,
        "part": e.part,
        "device_tag":e.device_tag,
        "owner_device":e.owner_device,"bom_excluded":e.bom_excluded,
        "size": [e.width, e.height, e.depth],
        "model_not_used": unused,
        "plinth": e.build.plinth,
        "bayed": [e.build.left_open, e.build.right_open],
        "gland_plate": e.build.gland_plate,
        "components": components,
        "planes": e.planes.iter().map(|pl| plane_json(e, pl)).collect::<Vec<_>>(),
        "separation": e.separation.map(|f| f.code()),
        "faces": faces,
        "assemblies": e.groups.iter().map(|g| json!({ "id": g.id, "name": g.name, "items": panel::group_members(e, g.id) })).collect::<Vec<_>>(),
        "problems": panel::problem_items(prj, e).into_iter().collect::<Vec<_>>(),
    })
}

fn list_enclosures(prj: &Project, a: &Args) -> Result<Value, String> {
    let list = match a.str("enclosure") {
        Some(name) => vec![&prj.layout.enclosures[enclosure_index(prj, name)?]],
        None => prj.layout.enclosures.iter().collect(),
    };
    Ok(Value::Array(list.into_iter().map(|e| enclosure_json(prj, e)).collect()))
}

fn add_enclosure(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let name = a.req("name").trim().to_string();
        if let Some(e) = prj.layout.enclosures.iter().find(|e| e.name == name) {
            return Err(if e.is_room() { tr_fmt!("{} is a room already", name) } else { crate::coded(crate::ErrorKind::NameConflict, tr_fmt!("Enclosure {} exists already", name)) });
        }
        check_size(a)?;
        let mut e = panel::new_enclosure(prj, a.str("part").unwrap_or(""), &name);
        if let Some(system) = a.str("system") {
            if panel::SYSTEMS.iter().all(|x| x.id() != system) {
                return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown enclosure system: {}", system)));
            }
            let size = e.system().filter(|x| x.id() == system).map(|_| (e.width, e.height, e.depth));
            let size = size.or_else(|| panel::SYSTEMS.iter().find(|x| x.id() == system).and_then(|x| x.data.sizes.first().copied()));
            panel::apply_system(&mut e, system, size);
        }
        resize(&mut e, a);
        if let Some(leaves) = door_leaves(a)? {panel::doors::set(&mut e, &leaves);}
        if a.value("mounting_origin").is_some() {e.mounting_origin=mounting_origin(a)?;}
        if a.value("mounting_size").is_some() {e.mounting_size=mounting_size(a)?;}
        if let Some(hinge) = door_hinge(a)? {e.door_hinge = hinge;}
        if let Some(implicit)=bool_arg(a,"implicit_plate") {e.no_implicit_plate = !implicit;}
        if a.flag("assembly") {e.kind=panel::EnclosureKind::Assembly;e.part.clear();e.build=Default::default();}
        if let Some(tag)=a.str("device_tag") {e.set_device_tag(tag);}
        if let Some(tag)=a.str("owner_device") {e.set_owner_device(tag);}
        if let Some(excluded)=bool_arg(a,"bom_excluded") {e.bom_excluded=excluded;}
        prj.layout.enclosures.push(e);
        Ok(enclosure_json(prj, prj.layout.enclosures.last().unwrap()))
    })
}

/// Smallest width, height and depth of an enclosure (mm).
const MIN_ENCLOSURE: f32 = 50.0;

fn check_size(a: &Args) -> Result<(), String> {
    if ["width", "height", "depth"].iter().any(|n| a.num(n).is_some_and(|v| !(v >= MIN_ENCLOSURE && v.is_finite()))) {
        return Err(tr_fmt!("Width, height and depth of an enclosure are at least {} mm", MIN_ENCLOSURE));
    }
    Ok(())
}

fn resize(e: &mut Enclosure, a: &Args) {
    let old_width = e.width;
    for (name, field) in [("width", &mut e.width), ("height", &mut e.height), ("depth", &mut e.depth)] {
        if let Some(v) = a.num(name) {
            *field = v;
        }
    }
    panel::doors::fit_width(e, old_width);
    panel::sync_part(e);
    panel::apply_anchors(e);
}

fn set_enclosure(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        check_size(a)?;
        let origin=mounting_origin(a)?;
        let size=mounting_size(a)?;
        let hinge=door_hinge(a)?;
        let leaves=door_leaves(a)?;
        let separation = separation_arg(a)?;
        let old_part=prj.layout.enclosures[ei].part.clone();let old_tag=prj.layout.enclosures[ei].device_tag.clone();
        if a.num("plinth").is_some_and(|v| !(v >= 0.0 && v.is_finite())) {
            return Err(crate::coded(crate::ErrorKind::OutOfRange, tr("The plinth height must not be negative").to_string()));
        }
        let e = &mut prj.layout.enclosures[ei];
        if bool_arg(a,"assembly")==Some(true) && e.items.iter().any(|i|i.face!=Face::Plate) {return Err(tr("Open assemblies support only the mounting face").into());}
        if let Some(system) = a.str("system") {
            if !system.is_empty() && panel::SYSTEMS.iter().all(|x| x.id() != system) {
                return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown enclosure system: {}", system)));
            }
            panel::apply_system(e, system, None);
            if e.is_assembly() && !a.flag("assembly") {e.kind=panel::EnclosureKind::Cabinet;}
        }
        if let Some(value)=bool_arg(a,"assembly") {
            if value {e.kind=panel::EnclosureKind::Assembly;}
            else if e.is_assembly() {e.kind=panel::EnclosureKind::Cabinet;}
        }
        if let Some(implicit)=bool_arg(a,"implicit_plate") {e.no_implicit_plate = !implicit;}
        if a.value("mounting_origin").is_some() {e.mounting_origin=origin;}
        if a.value("mounting_size").is_some() {e.mounting_size=size;}
        // The hinge of one leaf: that of a double door made one leaf again before the leaves change, that of a single
        // leaf after it, so that the crossings of the door keep the hinge they had.
        let one_leaf = e.door_leaves.len() < 2;
        if let Some(hinge) = hinge.filter(|_| !one_leaf) {e.door_hinge = hinge;}
        if let Some(v) = a.num("plinth") {
            e.build.plinth = v;
        }
        for (name, field) in [("left_open", &mut e.build.left_open), ("right_open", &mut e.build.right_open), ("gland_plate", &mut e.build.gland_plate)] {
            if let Some(v) = bool_arg(a, name) {
                *field = v;
            }
        }
        resize(e, a);
        if let Some(leaves) = leaves {panel::doors::set(e, &leaves);}
        if let Some(hinge) = hinge.filter(|_| one_leaf) {e.door_hinge = hinge;}
        if let Some(part)=a.str("part") {e.part=part.into();}
        if let Some(tag)=a.str("device_tag") {e.set_device_tag(tag);}
        if let Some(tag)=a.str("owner_device") {e.set_owner_device(tag);}
        if let Some(excluded)=bool_arg(a,"bom_excluded") {e.bom_excluded=excluded;}
        if let Some(form) = separation {
            panel::separation::set_form(e, form)?;
        }
        let new_part=e.part.clone();let new_tag=e.device_tag.clone();
        openecraft_core::parts::replace_device_part(prj,if new_tag==old_tag {&old_tag} else {&new_tag},&old_part,&new_part);
        Ok(enclosure_json(prj, &prj.layout.enclosures[ei]))
    })
}

/// The parameter `separation`: none when it is not given, `Some(None)` when it is
/// empty.
fn separation_arg(a: &Args) -> Result<Option<Option<panel::separation::Separation>>, String> {
    let Some(text) = a.str("separation") else { return Ok(None) };
    if text.trim().is_empty() {
        return Ok(Some(None));
    }
    panel::separation::Separation::parse(text).map(|f| Some(Some(f))).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown form of internal separation: {}", text)))
}

/// The compartments of the cabinets (of one), what is in each and the problems of
/// their forms of separation.
fn list_compartments(prj: &Project, a: &Args) -> Result<Value, String> {
    use panel::separation::{self, Role};
    let list: Vec<usize> = match a.str("enclosure") {
        Some(name) => vec![enclosure_index(prj, name)?],
        None => (0..prj.layout.enclosures.len()).filter(|&i| !prj.layout.enclosures[i].is_room() && !prj.layout.enclosures[i].is_assembly()).collect(),
    };
    let nl = openecraft_core::netlist::Netlist::build(prj, true);
    let units = separation::units(prj, &nl);
    let out = list
        .into_iter()
        .map(|ei| {
            let e = &prj.layout.enclosures[ei];
            let cmp = separation::compartments(e);
            let roles = separation::roles(prj, e, &units, &cmp);
            let rooms: Vec<Value> = (0..cmp.count)
                .map(|c| {
                    let items: Vec<Value> = roles
                        .iter()
                        .filter(|r| r.2 == c)
                        .map(|&(id, role, _)| {
                            let (kind, unit) = match role {
                                Role::Busbar => ("busbar", None),
                                Role::Unit(u) => ("unit", Some(units.units[u].name.clone())),
                                Role::Terminal => ("terminal", None),
                            };
                            json!({ "id": id, "name": panel::item_name(e, id), "role": kind, "unit": unit })
                        })
                        .collect();
                    json!({ "number": c + 1, "bounds": cmp.bounds(c), "items": items })
                })
                .collect();
            let found: Vec<String> = separation::enclosure_problems(prj, &units, ei).iter().map(|i| i.message()).collect();
            json!({
                "enclosure": e.name,
                "separation": e.separation.map(|f| f.code()),
                "description": e.separation.map(|f| f.description()),
                "compartments": rooms,
                "problems": found,
            })
        })
        .collect();
    Ok(Value::Array(out))
}

fn mounting_origin(a:&Args)->Result<Option<[f32;3]>,String> {
    let Some(value)=a.value("mounting_origin") else {return Ok(None);};
    if value.as_object().is_some_and(|o|o.is_empty()) {return Ok(None);}
    let coordinates=["x","y","z"].map(|key|value.get(key).and_then(Value::as_f64).map(|v|v as f32));
    match coordinates {
        [Some(x),Some(y),Some(z)] if [x,y,z].iter().all(|v|v.is_finite())=>Ok(Some([x,y,z])),
        _=>Err(tr("Mounting origin must contain finite x, y and z coordinates").into()),
    }
}

/// Help of the parameter `door_leaves`.
const DOOR_LEAVES: &str = tr_const!("Leaves of a double door: their widths from the left, e.g. 275 + 525 (with left or right after a width for its hinge), or their number for leaves of equal width; empty or 1 for one leaf");

/// The parameter `door_leaves`, checked before anything changes.
fn door_leaves(a: &Args) -> Result<Option<String>, String> {
    let Some(text) = a.str("door_leaves") else { return Ok(None) };
    let t = text.trim();
    if t.is_empty() || t == "1" || panel::doors::parse(t, 1000.0).is_some() {
        Ok(Some(t.to_string()))
    } else {
        Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown door leaves: {}", text)))
    }
}

fn door_hinge(a: &Args) -> Result<Option<panel::DoorHinge>, String> {
    let Some(key) = a.str("door_hinge") else { return Ok(None) };
    panel::DoorHinge::from_key(key).map(Some).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown door hinge: {}", key)))
}

fn mounting_size(a: &Args) -> Result<Option<[f32; 2]>, String> {
    let Some(value) = a.value("mounting_size") else { return Ok(None) };
    if value.as_object().is_some_and(|o| o.is_empty()) {
        return Ok(None);
    }
    match ["width", "height"].map(|key| value.get(key).and_then(Value::as_f64).map(|v| v as f32)) {
        [Some(w), Some(h)] if [w, h].iter().all(|v| v.is_finite() && *v > 0.0) => Ok(Some([w, h])),
        _ => Err(tr("Mounting size must contain a positive width and height").into()),
    }
}

fn bay_enclosure(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        match a.str("right_of").filter(|n| !n.trim().is_empty()) {
            Some(left) => {
                let li = enclosure_index(prj, left.trim())?;
                if let Some(room) = [ei, li].into_iter().find(|&i| prj.layout.enclosures[i].is_room()) {
                    return Err(tr_fmt!("{} is a room and cannot be bayed", prj.layout.enclosures[room].name));
                }
                if !panel::bay_right_of(prj, ei, li) {
                    return Err(tr_fmt!("{} cannot be bayed to itself", prj.layout.enclosures[ei].name));
                }
            }
            None => panel::unbay(prj, ei),
        }
        let lineup: Vec<&str> = panel::lineup_of(&prj.layout, ei).into_iter().map(|i| prj.layout.enclosures[i].name.as_str()).collect();
        Ok(json!({ "lineup": lineup }))
    })
}

fn move_enclosure(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        let to = enclosure_index(prj, a.req("to"))?;
        let at = panel::order::move_in_tree(prj, ei, to, a.flag("after"))?;
        let order: Vec<&str> = prj.layout.enclosures.iter().map(|e| e.name.as_str()).collect();
        let lineup: Vec<&str> = panel::lineup_of(&prj.layout, at).into_iter().map(|i| prj.layout.enclosures[i].name.as_str()).collect();
        Ok(json!({ "index": at, "order": order, "lineup": lineup }))
    })
}

fn attach_enclosure(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        let id = a.int("id").unwrap_or(0) as u64;
        let other = match a.str("other").map(str::trim).filter(|n| !n.is_empty()) {
            Some(name) => {
                let other = enclosure_index(prj, name)?;
                panel::fit::attach_at_frame(prj, ei, id, other)?;
                other
            }
            None => panel::fit::attach_new_at_frame(prj, ei, id)?,
        };
        let lineup: Vec<&str> = panel::lineup_of(&prj.layout, ei).into_iter().map(|i| prj.layout.enclosures[i].name.as_str()).collect();
        Ok(json!({ "attached": prj.layout.enclosures[other].name, "lineup": lineup }))
    })
}

fn set_covers(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = a.str("enclosure").map(str::trim).filter(|n| !n.is_empty()).map(|n| enclosure_index(prj, n)).transpose()?;
        let changed = panel::fit::set_covers(prj, ei, a.flag("cover"));
        let (fitted, off) = panel::fit::covers(prj, ei);
        Ok(json!({ "changed": changed, "fitted": fitted, "off": off }))
    })
}

fn add_cable_passage(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        let Some(right) = panel::neighbours(&prj.layout, ei).1 else {
            return Err(tr_fmt!("{} has no enclosure bayed to its right side", prj.layout.enclosures[ei].name));
        };
        let (y, z) = panel::next_passage_place(&prj.layout, ei);
        let (y, z) = (a.num("y").unwrap_or(y), a.num("z").unwrap_or(z));
        let ids = panel::add_passage(prj, ei, y, z, num_in(a, "diameter", 1.0, NO_MAX)?.unwrap_or(panel::PASSAGE_DIAMETER));
        let (left_name, right_name) = (prj.layout.enclosures[ei].name.clone(), prj.layout.enclosures[right].name.clone());
        Ok(json!({ "cutouts": ids, "from": left_name, "to": right_name, "lineup": lineup_json(prj, ei) }))
    })
}

/// An accessory part of the project, the example catalog or a shipped catalog.
fn accessory_part(prj: &Project, number: &str) -> Result<openecraft_core::parts::Part, String> {
    // A variant resolved along its bases (roadmap 2.22).
    let find = |n: &str| prj.parts.iter().chain(openecraft_core::parts::catalog()).find(|p| p.number == n).or_else(|| shipped_part(n));
    let part = find(number).map(|p| openecraft_core::parts::variant::resolve(p, &find).into_owned());
    part.ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown part: {}", number)))
}

/// Part `number` of a catalog shipped with OpenECraft.
fn shipped_part(number: &str) -> Option<&'static openecraft_core::parts::Part> {
    static PARTS: std::sync::OnceLock<Vec<openecraft_core::parts::Part>> = std::sync::OnceLock::new();
    PARTS.get_or_init(|| openecraft_core::parts::bundled::all().unwrap_or_default().into_iter().flat_map(|b| b.parts).collect()).iter().find(|p| p.number == number)
}

fn fitting_places(prj: &Project, a: &Args) -> Result<Value, String> {
    let ei = enclosure_index(prj, a.req("enclosure"))?;
    let part = accessory_part(prj, a.req("part"))?;
    let e = &prj.layout.enclosures[ei];
    let places = panel::fit::places(prj, ei, &part);
    Ok(Value::Array(
        places
            .iter()
            .map(|pl| match pl {
                panel::fit::Place::Slot(r) => json!({ "kind": "slot", "face": "plate", "x": r.min.x, "y": r.min.y, "width": r.width(), "height": r.height() }),
                panel::fit::Place::Face(f) => json!({ "kind": "face", "face": e.face_key(*f) }),
                panel::fit::Place::Opening(f, r) => json!({ "kind": "opening", "face": e.face_key(*f), "x": r.min.x, "y": r.min.y, "width": r.width(), "height": r.height() }),
                panel::fit::Place::Device(id, tag) => json!({ "kind": "device", "tag": tag, "id": id }),
            })
            .collect(),
    ))
}

fn place_accessory(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        let face = face_arg(&prj.layout.enclosures[ei], a, "face")?.unwrap_or_default();
        let part = a.req("part").to_string();
        let pd = accessory_part(prj, &part)?;
        // One of a shipped catalog comes into the project, a variant as it is stored with its bases.
        if !openecraft_core::parts::catalog().iter().any(|p| p.number == part) {
            openecraft_core::parts::copy_with_bases(prj, &part, &|n| shipped_part(n).cloned());
        }
        if !panel::allowed_faces(&pd).contains(&face) {
            return Err(tr_fmt!("{} cannot be mounted on the {}", part, face.title()));
        }
        let mut it = panel::accessory(prj, &part, face, P::default());
        pattern_arg(prj, a, &mut it)?;
        let at = handle_corner(prj, a, &it)?;
        (it.x, it.y) = (panel::snap(at.x), panel::snap(at.y));
        it.fastening = fastening_arg(a)?.unwrap_or_default();
        it.anchor = Anchor { x: align_arg(a, "anchor_x")?.unwrap_or_default(), y: align_arg(a, "anchor_y")?.unwrap_or_default() };
        panel::apply_one_anchor(&prj.layout.enclosures[ei], &mut it);
        let options = place_options(a)?;
        let items = placing::placed(prj, &prj.layout.enclosures[ei], it, options);
        let (ids, around) = openecraft_core::part_macros::place_items(prj, ei, items);
        if options != PlaceOptions::default() {
            panel::capture_anchors(&mut prj.layout.enclosures[ei], &ids);
        }
        Ok(with_macro_items(items_json(prj, ei, &ids), &around))
    })
}

const CUTOUT_SHAPE: Param = optional("shape", Kind::Str, tr_const!("Shape of a cutout: rect, round, slot, hexagon or octagon (a free one by outline or dxf)"));
const CUTOUT_DIAMETER: Param = optional("diameter", Kind::Num, tr_const!("Diameter of a round cutout, size across the flats of a hexagon or octagon, in mm"));
const CUTOUT_ANGLE: Param = optional("angle", Kind::Num, tr_const!("Turn of a cutout about its middle in degrees, counter-clockwise"));
const CUTOUT_RADIUS: Param = optional("radius", Kind::Num, tr_const!("Corner radius of a rectangular cutout in mm"));
const CUTOUT_OUTLINE: Param = optional("outline", Kind::Str, tr_const!("Corners of a free cutout in mm from any point, x to the right and y down, e.g. 0,0; 60,0; 60,40; 20,40"));
const CUTOUT_DXF: Param = optional("dxf", Kind::Str, tr_const!("Text of a DXF drawing whose largest closed outline is the cutout (lines, arcs, polylines and circles, in the unit of the drawing)"));

/// The corners `0,0; 60,0; 60,40` of an outline.
fn corners(text: &str) -> Result<Vec<P>, String> {
    let corner = |t: &str| {
        let (x, y) = t.split_once(',')?;
        let (x, y): (f32, f32) = (x.trim().parse().ok()?, y.trim().parse().ok()?);
        (x.is_finite() && y.is_finite()).then_some(p(x, y))
    };
    text.split(';').map(str::trim).filter(|t| !t.is_empty()).map(|t| corner(t).ok_or_else(|| tr_fmt!("\"{}\" is no corner: two numbers with a comma, e.g. 60,40", t))).collect()
}

/// The free outline given by its corners or a drawing.
fn outline_arg(a: &Args) -> Result<Option<Vec<P>>, String> {
    match (a.str("outline"), a.str("dxf")) {
        (Some(_), Some(_)) => Err(tr("Give the corners of the outline or a drawing, not both").into()),
        (Some(text), None) => corners(text).map(Some),
        // A drawing has y up.
        (None, Some(text)) => Ok(Some(openecraft_core::dxf_geometry::largest_outline(text)?.into_iter().map(|q| p(q.x, -q.y)).collect())),
        (None, None) => Ok(None),
    }
}

/// Takes the shape, turn, corner radius and diameter of a cutout from the arguments.
fn cutout_args(it: &mut PanelItem, a: &Args) -> Result<(), String> {
    let given = ["shape", "diameter", "angle", "radius", "outline", "dxf"].iter().any(|n| a.value(n).is_some());
    if it.kind != ItemKind::Cutout || !it.opening.is_cutout() {
        return if given { Err(tr("Only a cutout has a shape, a diameter, a turn and a corner radius").into()) } else { Ok(()) };
    }
    if let Some(key) = a.str("shape") {
        let shape = if key == "round" { None } else { Some(CutoutShape::from_key(key).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown shape {}: rect, round, slot, hexagon or octagon", key)))?) };
        it.set_cutout_shape(shape);
    }
    if let Some(corners) = outline_arg(a)? {
        if a.value("shape").is_some() || a.value("width").is_some() || a.value("height").is_some() {
            return Err(tr("An outline is the shape and the size of the cutout").into());
        }
        it.set_cutout_outline(&corners);
    }
    if let Some(d) = num_in(a, "diameter", 0.1, NO_MAX)? {
        if !it.round && !it.cutout.shape.is_regular() {
            return Err(tr("Only a round cutout, a hexagon and an octagon have a diameter").into());
        }
        it.set_across_flats(d);
    } else if it.round || it.cutout.shape.is_regular() {
        // Of one size: a width and a height have to fit each other.
        match (a.num("width"), a.num("height")) {
            (Some(w), Some(h)) if (w - h).abs() > 0.05 && (w - it.cutout.shape.size(h).0).abs() > 0.05 => {
                return Err(tr("A round cutout, a hexagon and an octagon have one size: give a diameter").into());
            }
            (_, Some(h)) => it.set_across_flats(h),
            // A hexagon is wider than across its flats.
            (Some(w), None) => it.set_across_flats(w / it.cutout.shape.size(1.0).0),
            _ => {}
        }
    }
    if let Some(v) = a.num("angle") {
        it.cutout.angle = v % 360.0;
    }
    if let Some(v) = a.num("radius") {
        it.cutout.radius = v;
    }
    if given || a.value("width").is_some() || a.value("height").is_some() {
        openecraft_core::production::check_cutout(it)?;
    }
    Ok(())
}

fn place_cutout(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        if prj.layout.enclosures[ei].is_room() {
            return Err(tr("The walls of a room have doors and windows, no cutouts").into());
        }
        let face = face_arg(&prj.layout.enclosures[ei], a, "face")?.unwrap_or_default();
        // A free outline brings its size.
        let single = num_in(a, "diameter", 0.1, NO_MAX)?.or((a.value("outline").is_some() || a.value("dxf").is_some()).then_some(1.0));
        let side = |name| num_in(a, name, 0.1, NO_MAX).map(|v| v.or(single));
        let (Some(w), Some(h)) = (side("width")?, side("height")?) else { return Err(tr("A cutout needs a width and a height").into()) };
        let c = p(a.num("x").unwrap_or(0.0), a.num("y").unwrap_or(0.0));
        let half = p(w / 2.0, h / 2.0);
        let mut it = panel::new_cutout(prj, ei, face, R::from_points(c - half, c + half));
        cutout_args(&mut it, a)?;
        let answer = item_json(prj, &it);
        prj.layout.enclosures[ei].items.push(it);
        Ok(answer)
    })
}

fn place_profile(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        let face = face_arg(&prj.layout.enclosures[ei], a, "face")?.unwrap_or_default();
        let number = a.req("part").to_string();
        let part = accessory_part(prj, &number)?;
        let kinds = [ItemKind::Rail, ItemKind::Duct, ItemKind::Busbar];
        let kind = kinds.into_iter().find(|k| panel::profile_subgroup(*k) == Some(part.subgroup.as_str()));
        let kind = kind.ok_or_else(|| tr_fmt!("Part {} is not a mounting rail, cable duct or busbar system", number))?;
        if !openecraft_core::parts::catalog().iter().any(|p| p.number == number) {
            openecraft_core::parts::copy_with_bases(prj, &number, &|n| shipped_part(n).cloned());
        }
        let length = num_in(a, "length", 1.0, NO_MAX)?.unwrap_or(1.0);
        let (x, y) = (a.num("x").unwrap_or(0.0), a.num("y").unwrap_or(0.0));
        let (wide, deep) = panel::profile(prj, kind, &number);
        let (w, h) = if bool_arg(a, "vertical") == Some(true) { (wide, length) } else { (length, wide) };
        let item = PanelItem { kind, part: number, face, x, y, w, h, d: deep, ..Default::default() };
        let items = placing::placed(prj, &prj.layout.enclosures[ei], item, place_options(a)?);
        let (ids, _) = openecraft_core::part_macros::place_items(prj, ei, items);
        Ok(items_json(prj, ei, &ids))
    })
}

fn delete_panel_items(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        let mut ids = a.ids("ids");
        let e = &mut prj.layout.enclosures[ei];
        if let Some(id) = ids.iter().find(|id| e.item(**id).is_none()) {
            return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No item {}", id)));
        }
        if bool_arg(a, "with_mounted") == Some(true) {
            ids = panel::mounted_items(e, &ids);
        }
        panel::dimensions::release(e, &prj.parts, &ids);
        Ok(json!({ "deleted": panel::remove_items(e, &ids) }))
    })
}

fn rename_enclosure(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let ei = enclosure_index(prj, a.req("enclosure"))?;
    openecraft_core::ops::rename_enclosure(prj, ei, a.req("new_name"))?;
    let e = &prj.layout.enclosures[ei];
    Ok(json!({ "id": e.id, "enclosure": e.name }))
}

fn place_mounting_plate(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei=enclosure_index(prj,a.req("enclosure"))?;
        let w=num_in(a,"width",1.,NO_MAX)?.unwrap_or(100.);
        let h=num_in(a,"height",1.,NO_MAX)?.unwrap_or(100.);
        let d=num_in(a,"thickness",0.,NO_MAX)?.unwrap_or(2.);
        let item=PanelItem {id:prj.new_id(),kind:panel::ItemKind::MountingPlate,part:a.str("part").unwrap_or("").into(),
            x:a.num("x").unwrap_or(0.),y:a.num("y").unwrap_or(0.),z:a.num("z").unwrap_or(0.),w,h,d,..Default::default()};
        prj.layout.enclosures[ei].items.push(item);
        Ok(item_json(prj,prj.layout.enclosures[ei].items.last().unwrap()))
    })
}

fn place_panel_device(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei=enclosure_index(prj,a.req("enclosure"))?;
        let face=face_arg(&prj.layout.enclosures[ei],a,"face")?.unwrap_or_default();
        if !prj.layout.enclosures[ei].faces().contains(&face) {return Err(tr("Open assemblies support only the mounting face").into());}
        let (tag,terminal)=(a.req("tag"),a.str("terminal").unwrap_or(""));
        if let Some(e)=openecraft_core::strips::placed_in(prj,tag,terminal).filter(|_|!terminal.is_empty()||!a.flag("single_part")) {
            let what=if terminal.is_empty() {tag.to_string()} else {format!("{tag}:{terminal}")};
            return Err(tr_fmt!("{} is already placed in enclosure {}: change its position with set_panel_item",what,e));
        }
        let mut item=PanelItem {id:prj.new_id(),tag:a.req("tag").into(),terminal:a.str("terminal").unwrap_or("").into(),part:a.str("part").unwrap_or("").into(),
            kind:panel::ItemKind::Device,face,x:a.num("x").unwrap_or(0.),y:a.num("y").unwrap_or(0.),z:a.num("z").unwrap_or(0.),
            w:num_in(a,"width",1e-3,NO_MAX)?.unwrap_or(1.),h:num_in(a,"height",1e-3,NO_MAX)?.unwrap_or(1.),d:num_in(a,"depth",0.,NO_MAX)?.unwrap_or(0.),
            mounting_explicit:true,single_part:a.flag("single_part"),..Default::default()};
        pattern_arg(prj,a,&mut item)?;
        prj.layout.enclosures[ei].items.push(item);
        Ok(item_json(prj,prj.layout.enclosures[ei].items.last().unwrap()))
    })
}

/// The enclosures a command names: the one of `enclosure`, else every one that is no room.
fn named_or_all(prj: &Project, a: &Args) -> Result<Vec<usize>, String> {
    match a.str("enclosure") {
        Some(name) => Ok(vec![enclosure_index(prj, name)?]),
        None => Ok((0..prj.layout.enclosures.len()).filter(|&ei| !prj.layout.enclosures[ei].is_room()).collect()),
    }
}

fn enclosure_weight(prj: &Project, a: &Args) -> Result<Value, String> {
    let kg = |v: f32| (v as f64 * 1000.0).round() / 1000.0;
    let named = named_or_all(prj, a)?;
    let weights = openecraft_core::analysis::given::weights(prj);
    let out: Vec<Value> = named
        .into_iter()
        .map(|ei| {
            let (layout, w) = (&prj.layout, &weights[ei]);
            let e = &layout.enclosures[ei];
            // A room weighs what is mounted and laid in it: its cabinets have a figure of their own.
            let cabinets = if e.is_room() { panel::cabinets_in(layout, ei) } else { Vec::new() };
            json!({
                "enclosure": e.name,
                "unit": "kg",
                "total": kg(w.total()),
                "complete": w.complete() && cabinets.is_empty(),
                "own": kg(w.own),
                "mounted": kg(w.mounted),
                "copper_bars": kg(w.bars),
                "cables": kg(w.cables),
                "parts_without_weight": w.without_weight,
                "without_part": w.without_part,
                "cables_not_counted": w.cables_missing,
                "wires_not_counted": { "count": w.wires.0, "routed_metres": kg(w.wires.1) },
                "cabinets_not_counted": cabinets.iter().map(|&k| &layout.enclosures[k].name).collect::<Vec<_>>(),
            })
        })
        .collect();
    Ok(Value::Array(out))
}

fn set_auto_glands(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        prj.layout.auto_glands = a.value("on").and_then(Value::as_bool).unwrap_or(true);
        Ok(json!({ "auto_glands": prj.layout.auto_glands }))
    })
}

fn add_cable_glands(ctx: &mut Ctx, _: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let out = openecraft_core::routing3d::glands::add_missing(prj);
        let glands: Vec<Value> = out
            .added
            .iter()
            .filter_map(|id| prj.layout.enclosures.iter().find_map(|e| e.item(*id).map(|it| json!({ "id": id, "enclosure": e.name, "face": e.face_key(it.face), "part": it.part, "x": it.x, "y": it.y }))))
            .collect();
        Ok(json!({ "added": glands, "missing": unplaced_json(&out.unplaced) }))
    })
}

/// The cables that found no place for a cable gland: cable, enclosure and why.
pub fn unplaced_json(list: &[openecraft_core::routing3d::glands::Unplaced]) -> Value {
    let reason = openecraft_core::routing3d::glands::Unplaced::reason();
    Value::from(list.iter().map(|u| json!({ "cable": u.cable, "enclosure": u.enclosure, "reason": reason })).collect::<Vec<_>>())
}

/// The answer for a placed item with the ids of the items the 3D macro of its part brought.
fn with_macro_items(mut item: Value, ids: &[u64]) -> Value {
    if !ids.is_empty() {
        item["macro_items"] = json!(ids);
    }
    item
}

/// The answer for an item placed once or several times: the first one, the others in `further`.
fn items_json(prj: &Project, ei: usize, ids: &[u64]) -> Value {
    let mut items = ids.iter().filter_map(|id| prj.layout.enclosures[ei].item(*id)).map(|it| item_json(prj, it));
    let mut first = items.next().unwrap_or_default();
    let further: Vec<Value> = items.collect();
    if !further.is_empty() {
        first["further"] = further.into();
    }
    first
}

/// The options something is placed by, as the editor has them.
fn place_options(a: &Args) -> Result<PlaceOptions, String> {
    Ok(PlaceOptions {
        to: End::ALL.into_iter().find(|end| a.str("direction") == Some(end.key())).unwrap_or(End::Right),
        gap: num_in(a, "gap", 0.0, 1000.0)?.unwrap_or(0.0),
        offset: p(num_in(a, "offset_x", -10000.0, 10000.0)?.unwrap_or(0.0), num_in(a, "offset_y", -10000.0, 10000.0)?.unwrap_or(0.0)),
        centred: a.flag("centred"),
        count: int_in(a, "count", 1, placing::MAX_COUNT as i64)?.unwrap_or(1) as usize,
        length: Length::ALL.into_iter().find(|l| a.str("adopt_length") == Some(l.key())).unwrap_or_default(),
        clearances: clearance_args(a)?,
    })
}

/// The clearances given by hand.
fn clearance_args(a: &Args) -> Result<OwnClearances, String> {
    let side = |name: &str| num_in(a, name, 0.0, 10000.0);
    Ok(OwnClearances { above: side("clearance_above")?, below: side("clearance_below")?, left: side("clearance_left")?, right: side("clearance_right")? })
}

/// Where the top left corner of the item goes whose `handle` goes to x / y.
fn handle_corner(prj: &Project, a: &Args, item: &PanelItem) -> Result<P, String> {
    let at = p(a.num("x").unwrap_or(0.0), a.num("y").unwrap_or(0.0));
    match a.str("handle") {
        Some(handle) => placing::corner_at(item, &prj.parts, handle, at).ok_or_else(|| tr_fmt!("Unknown handle: {}", handle)),
        None => Ok(at),
    }
}

/// Fits an item that is placed with the drilling pattern given, one of its part.
fn pattern_arg(prj: &Project, a: &Args, it: &mut PanelItem) -> Result<(), String> {
    match a.str("pattern") {
        Some(name) if !placing::fit_pattern(prj, it, name) => Err(tr_fmt!("Part {} has no drilling pattern {}", it.part, name.trim())),
        _ => Ok(()),
    }
}

/// Refuses a tag no device of the project has.
fn known_device(prj: &Project, tag: &str) -> Result<(), String> {
    let known = !tag.is_empty() && (prj.devices.contains_key(tag) || prj.pages.iter().any(|pg| pg.symbols.iter().any(|s| s.tag == tag)));
    if known { Ok(()) } else { Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown device or part: {}", tag))) }
}

fn place_devices_in_row(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        let e = &prj.layout.enclosures[ei];
        if e.is_room() {
            return Err(tr_fmt!("{} is a room: use mount_on_wall", e.name));
        }
        let face = face_arg(e, a, "face")?.unwrap_or_default();
        if !e.faces().contains(&face) {
            return Err(tr("Open assemblies support only the mounting face").into());
        }
        let mut tags: Vec<String> = Vec::new();
        for tag in a.value("tags").and_then(Value::as_array).into_iter().flatten() {
            let tag = tag.as_str().unwrap_or_default().trim();
            known_device(prj, tag)?;
            if !tags.iter().any(|t| t == tag) {
                tags.push(tag.to_string());
            }
        }
        let mut first = panel::device_preview(prj, &prj.layout.enclosures[ei], tags.first().map_or("", String::as_str), P::default(), face);
        if let Some(name) = a.str("pattern") {
            placing::fit_pattern(prj, &mut first, name);
        }
        let mut placed = panel::row::row(prj, ei, &tags, handle_corner(prj, a, &first)?, face, place_options(a)?);
        // Those whose part lacks it stay as they are, as long as one has it.
        let fitted: Vec<Result<(), String>> = placed.items.iter_mut().map(|it| pattern_arg(prj, a, it)).collect();
        if !fitted.iter().any(Result::is_ok) {
            fitted.into_iter().collect::<Result<(), String>>()?;
        }
        let (ids, around) = openecraft_core::part_macros::place_devices(prj, ei, placed.items);
        let e = &prj.layout.enclosures[ei];
        let items: Vec<Value> = ids.iter().filter_map(|id| e.item(*id)).map(|it| item_json(prj, it)).collect();
        Ok(with_macro_items(json!({ "items": items, "left": placed.left }), &around))
    })
}

fn place_cabinet_device(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei=enclosure_index(prj,a.req("enclosure"))?;
        if prj.layout.enclosures[ei].is_room() {return Err(tr_fmt!("{} is a room: use mount_on_wall",prj.layout.enclosures[ei].name));}
        let tag=a.req("tag").trim().to_string();
        known_device(prj,&tag)?;
        put_device(prj, a, ei, &tag)
    })
}

/// Puts the device `tag` into the enclosure `ei` where the command says.
fn put_device(prj: &mut Project, a: &Args, ei: usize, tag: &str) -> Result<Value, String> {
    let face=face_arg(&prj.layout.enclosures[ei],a,"face")?.unwrap_or_default();
    if !prj.layout.enclosures[ei].faces().contains(&face) {return Err(tr("Open assemblies support only the mounting face").into());}
    let e = &prj.layout.enclosures[ei];
    let device = |at: P| {
        let mut it = panel::device_preview(prj, e, tag, at, face);
        pattern_arg(prj, a, &mut it).map(|()| it)
    };
    let at = handle_corner(prj, a, &device(P::default())?)?;
    let items = placing::placed(prj, e, device(at)?, place_options(a)?);
    let (ids, around) = openecraft_core::part_macros::place_devices(prj, ei, items);
    Ok(with_macro_items(items_json(prj, ei, &ids), &around))
}

fn place_part_device(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        if prj.layout.enclosures[ei].is_room() {
            return Err(tr_fmt!("{} is a room: use mount_on_wall", prj.layout.enclosures[ei].name));
        }
        let number = a.req("part").trim().to_string();
        accessory_part(prj, &number)?;
        // One of a shipped catalog comes into the project as it is stored, with its bases.
        openecraft_core::parts::copy_with_bases(prj, &number, &|n| shipped_part(n).cloned());
        let tag = openecraft_core::part_devices::create(prj, &super::devices::accessory_db(), ei, &number, a.str("tag"))?;
        let mut item = put_device(prj, a, ei, &tag)?;
        item["function_definition"] = json!(openecraft_core::properties::function_def(prj, &openecraft_core::properties::Object::Device(tag)).map(|d| &d.key));
        Ok(item)
    })
}

/// A value of a clamp as the commands give it: nothing where it is not known, without the noise of a number kept in 32 bits.
pub(super) fn known(v: f32) -> Option<f64> {
    (v > 0.0).then(|| (f64::from(v) * 1000.0).round() / 1000.0)
}

fn get_panel_points(prj:&Project,a:&Args)->Result<Value,String> {
    let selected=a.str("enclosure").map(|name|enclosure_index(prj,name)).transpose()?;
    let id=a.int("id").map(|id|id as u64);
    let mut out=Vec::new();
    for (_,e) in prj.layout.enclosures.iter().enumerate().filter(|(ei,_)|selected.is_none_or(|i|i==*ei)) {
        for it in e.items.iter().filter(|it|id.is_none_or(|id|it.id==id)) {
            out.push(json!({"enclosure":e.name,"id":it.id,"tag":it.tag,"terminal":it.terminal,"single_part":it.single_part,
                "points":panel::device_points(prj,it).into_iter().map(|p|json!({"pin":p.pin,"terminal":p.terminal,"pos":p.pos,"exit":p.exit,"direction":p.dir,"depth":known(p.clamp.depth),"strip":known(p.clamp.strip),"min_torque":known(p.clamp.torque[0]),"max_torque":known(p.clamp.torque[1]),"exact":p.exact})).collect::<Vec<_>>()}));
        }
    }
    Ok(json!(out))
}

/// Changes the items of the enclosure `ei` with `f`: the routes laid by hand go along with the
/// devices ([`manual::go_along`]).
fn moving<T>(prj: &mut Project, ei: usize, f: impl FnOnce(&mut Project) -> Result<T, String>) -> Result<T, String> {
    let before = manual::Before::of(prj, ei).map(|b| (b, openecraft_core::analysis::Analysis::build(prj)));
    let out = f(prj)?;
    if let Some((before, an)) = before.filter(|(b, _)| b.moved(prj)) {
        manual::go_along(prj, &an.routing, &before);
    }
    Ok(out)
}

fn set_panel_item(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        moving(prj, ei, |prj| changed_item(prj, a, ei))
    })
}

/// Whether the `rotation` given turns the item `id` by a quarter turn against how it lies, so that
/// the area it covers turns with it. A size given in the same call counts as it is, and an
/// area that already fits the turned part stays.
fn quarter_turned(prj: &Project, ei: usize, id: u64, a: &Args) -> bool {
    let to = a.int("rotation").and_then(|d| i32::try_from(d).ok()).and_then(panel::PanelRotation::from_degrees);
    let (Some(to), Some(it)) = (to, prj.layout.enclosures[ei].item(id)) else { return false };
    if a.num("width").is_some() || a.num("height").is_some() {
        return false;
    }
    let fits = |part: &openecraft_core::parts::Part| {
        part.size().is_some_and(|[w, h, _]| {
            let (w, h) = if to.is_quarter() { (h, w) } else { (w, h) };
            (it.w - w).abs() < 0.5 && (it.h - h).abs() < 0.5
        })
    };
    panel::device_rotation(prj, it).is_quarter() != to.is_quarter() && !accessory_part(prj, &it.part).is_ok_and(|part| fits(&part))
}

/// [`set_panel_item`] in the enclosure `ei`.
fn changed_item(prj: &mut Project, a: &Args, ei: usize) -> Result<Value, String> {
    let id = a.int("id").unwrap_or(0) as u64;
    let (face, fastening, ax, ay) = (face_arg(&prj.layout.enclosures[ei], a, "face")?, fastening_arg(a)?, align_arg(a, "anchor_x")?, align_arg(a, "anchor_y")?);
    let turned = quarter_turned(prj, ei, id, a);
    let old = prj.layout.enclosures[ei].item(id);
    let (old_part, profile) = old.map(|i| (i.part.clone(), i.kind.is_profile())).unwrap_or_default();
    // A rail, duct or busbar gets the cross-section of another part, as in the panel layout.
    let resized = a.str("part").filter(|p| profile && *p != old_part).is_some_and(|part| {
        openecraft_core::parts::ensure_in_project(prj, &openecraft_core::parts::PartsDb::default(), part);
        panel::project_part(prj, part).is_some() && panel::change_profile(prj, ei, id, part)
    });
    let e = &mut prj.layout.enclosures[ei];
    let idx = e.items.iter().position(|i| i.id == id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No item {}", id)))?;
    let mut it = e.items[idx].clone();
    if turned {
        it.turn_area();
    }
    if a.flag("infer_rotation") && a.int("rotation").is_some() {
        return Err(tr("Choose explicit rotation or dimension inference").into());
    }
    if let Some(degrees)=a.int("rotation") {
        it.rotation=Some(i32::try_from(degrees).ok().and_then(panel::PanelRotation::from_degrees)
            .ok_or_else(||tr("Panel rotation must be a multiple of 90 degrees").to_string())?);
    } else if a.flag("infer_rotation") {it.rotation=None;}
    let tag=it.tag.clone();
    if let Some(part)=a.str("part") {it.part=part.into();}
    let before=e.items.clone();
    if let Some(terminal)=a.str("terminal") {it.terminal=terminal.into();}
    if let Some(single)=bool_arg(a,"single_part") {it.single_part=single;}
    if let Some(tag)=a.str("owner_device") {it.set_owner_device(tag);}
    if let Some(excluded)=bool_arg(a,"bom_excluded") {it.bom_excluded=excluded;}
    if let Some(cover)=bool_arg(a,"cover") {it.uncovered = !cover;}
    let (closed, preferred) = (bool_arg(a, "closed"), bool_arg(a, "preferred"));
    if (closed.is_some() || preferred.is_some()) && it.kind != panel::ItemKind::Duct {
        return Err(tr("Only a cable duct can be closed or preferred").into());
    }
    it.closed = closed.unwrap_or(it.closed);
    it.preferred = preferred.unwrap_or(it.preferred);
    if let Some(machining) = bool_arg(a, "machining") {
        it.not_machined = Some(!machining);
    }
    if a.flag("machining_preset") {
        it.not_machined = None;
    }
    if a.flag("part_clearances") {
        it.clearances = OwnClearances::default();
    }
    let clearances = clearance_args(a)?;
    if !clearances.is_empty() && !matches!(it.kind, ItemKind::Device | ItemKind::Accessory) {
        return Err(tr("Only a device or accessory has clearances").into());
    }
    it.clearances = clearances.or(it.clearances);
    if let Some(parent)=a.int("mounted_on") {
        if parent<0 || !panel::can_mount(e,id,parent as u64) {return Err(tr("Invalid mounting parent").into());}
        it.mounted_on=parent as u64;
        it.mounting_explicit=true;
        panel::pairs::drop_broken(e,&mut it,&prj.parts);
    }
    if let Some(value)=bool_arg(a,"rail_mount_override") {it.rail_mount_override=value;}
    if let Some(value)=bool_arg(a,"rail_vertical") {it.rail_vertical=value;}
    if let Some(value)=a.num("rail_offset") {it.rail_mount.center_offset=value;it.rail_mount_override=true;}
    if let Some(value)=a.num("clip_on") {it.rail_mount.clip_on=value;it.rail_mount_override=true;}
    let moved = a.num("x").is_some() || a.num("y").is_some();
    for (name, field) in [("x", &mut it.x), ("y", &mut it.y), ("z", &mut it.z)] {
        if let Some(v) = a.num(name) {
            *field = v;
        }
    }
    for (name,field) in [("width",&mut it.w),("height",&mut it.h),("depth",&mut it.d)] {
        if let Some(value)=num_in(a,name,0.,NO_MAX)? {*field=value;}
    }
    cutout_args(&mut it, a)?;
    // Another shape keeps its middle, a place given is that of its edges.
    it.x = a.num("x").unwrap_or(it.x);
    it.y = a.num("y").unwrap_or(it.y);
    if let Some(f) = face {
        it.face = f;
    }
    if let Some(f) = fastening {
        if !panel::Fastening::choices(it.kind).contains(&f) {
            return Err(tr("A mounting rail is screwed or riveted: auto, tapped, through, rivet_nut, rivet or stud").into());
        }
        it.fastening = f;
    }
    // The drilling pattern: one of the item's part; a new part without it drops it.
    // A variant has the patterns of its base too (roadmap 2.22).
    let find = |n: &str| prj.parts.iter().chain(openecraft_core::parts::catalog()).find(|p| p.number == n);
    let part = find(&it.part).map(|p| openecraft_core::parts::variant::resolve(p, &find));
    let part = part.as_deref();
    if let Some(name) = a.str("pattern").map(str::trim) {
        if !name.is_empty() && part.and_then(|p| p.drilling_pattern(name)).is_none() {
            return Err(tr_fmt!("Part {} has no drilling pattern {}", it.part, name));
        }
        it.pattern = name.into();
    } else if part.and_then(|p| p.drilling_pattern(&it.pattern)).is_none() && it.part != old_part {
        it.pattern.clear();
    }
    if (moved || resized) && ax.is_none() && ay.is_none() {
        it.anchor = it.anchor.capture(&it, e.face_size(it.face));
    }
    it.anchor = Anchor { x: ax.unwrap_or(it.anchor.x), y: ay.unwrap_or(it.anchor.y) };
    panel::apply_one_anchor(e, &mut it);
    if a.int("mounted_on").is_none() && (moved || a.num("z").is_some() || face.is_some() || ax.is_some() || ay.is_some()) {panel::snap_to_rail(e, &mut it);}
    e.items[idx] = it;
    if a.flag("part_size") {
        let e = &prj.layout.enclosures[ei];
        let mut it = e.items[idx].clone();
        if !panel::take_part_size(prj, e, &mut it) {
            return Err(tr_fmt!("The part of item {} has no size", id));
        }
        // As in the properties: it stays where it is, its anchor takes the new distances.
        if ax.is_none() && ay.is_none() {
            it.anchor = it.anchor.capture(&it, e.face_size(it.face));
        } else {
            panel::apply_one_anchor(e, &mut it);
        }
        prj.layout.enclosures[ei].items[idx] = it;
    }
    let e = &mut prj.layout.enclosures[ei];
    panel::carry_mounts(e,&before,&[id]);
    panel::pairs::release_moved(e,&[id],&prj.parts);
    let part=e.items[idx].part.clone();
    openecraft_core::parts::replace_device_part(prj,&tag,&old_part,&part);
    Ok(item_json(prj, &prj.layout.enclosures[ei].items[idx]))
}

fn list_mounting_points(prj: &Project, a: &Args) -> Result<Value, String> {
    use panel::pairs::{self, MountPoint};
    use panel::types::PointKind;
    let e = &prj.layout.enclosures[enclosure_index(prj, a.req("enclosure"))?];
    let id = a.int("id").map(|id| id as u64);
    if let Some(id) = id.filter(|id| e.item(*id).is_none()) {
        return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No item {}", id)));
    }
    let points = |list: Vec<MountPoint>, brief: bool| -> Vec<Value> {
        list.into_iter()
            .filter(|m| !brief || pairs::kind_of(&m.key) == Some(PointKind::Rail))
            .map(|m| match m.to {
                Some(to) => json!({ "key": m.key, "kind": "line", "at": m.at, "to": to }),
                None => json!({ "key": m.key, "kind": "point", "at": m.at }),
            })
            .collect()
    };
    let faces = e.faces().into_iter().filter(|_| id.is_none()).filter_map(|f| {
        let receivers = points(pairs::face_points(e, f), false);
        (!receivers.is_empty()).then(|| json!({ "id": 0, "face": e.face_key(f), "handles": [], "receivers": receivers }))
    });
    let items = e
        .items
        .iter()
        .filter(|i| id.is_none_or(|id| i.id == id))
        .filter_map(|i| {
            // A loose device is held as on a horizontal rail or on the rail nearest to it.
            let rail = e.item(i.mounted_on).filter(|r| r.kind == panel::ItemKind::Rail).or_else(|| e.item(pairs::nearest_rail(e, i)?));
            // Of all items only what is specific to them: the points of every back are many.
            let brief = id.is_none();
            let handles = points(pairs::handles(i, rail.is_some_and(|r| !r.horizontal()), &prj.parts), brief);
            let receivers = points(pairs::receivers(i, &prj.parts), brief && i.kind != panel::ItemKind::MountingPlate);
            let holds = pairs::holds(e, i, &prj.parts);
            if handles.is_empty() && receivers.is_empty() && holds.is_none() {
                return None;
            }
            let mut item = json!({ "id": i.id, "tag": i.tag, "part": i.part, "face": item_face_key(prj, i), "handles": handles, "receivers": receivers });
            if let Some(holds) = holds {
                item["pair"] = json!({ "support": i.mounted_on, "handle": i.pair.handle, "receiver": i.pair.receiver, "holds": holds });
                if pairs::kind_of(&i.pair.receiver) == Some(PointKind::Rail) {
                    item["pair"]["rail"] = json!(i.mounted_on);
                }
            }
            Some(item)
        });
    Ok(items.chain(faces).collect())
}

fn mount_panel_item(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        let id = a.int("id").unwrap_or(0) as u64;
        let e = &prj.layout.enclosures[ei];
        let support = a.int("support").or(a.int("rail")).map(|s| s as u64);
        if let Some(missing) = std::iter::once(id).chain(support.filter(|s| *s != 0)).find(|id| e.item(*id).is_none()) {
            return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No item {}", missing)));
        }
        let offset = num_in(a, "offset", 0.0, NO_MAX)?;
        let (handle, receiver) = (a.str("handle").unwrap_or(panel::pairs::CENTER), a.str("receiver").unwrap_or(panel::pairs::LINE));
        moving(prj, ei, |prj| panel::pairs::mount(&mut prj.layout.enclosures[ei], &prj.parts, id, support, handle, receiver, offset))?;
        let e = &prj.layout.enclosures[ei];
        e.item(id).map(|it| item_json(prj, it)).ok_or_else(|| tr_fmt!("No item {}", id))
    })
}

fn arrange_panel_items(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        moving(prj, ei, |prj| arranged(prj, a, ei))
    })
}

/// [`arrange_panel_items`] in the enclosure `ei`.
fn arranged(prj: &mut Project, a: &Args, ei: usize) -> Result<Value, String> {
    let ids = a.ids("ids");
    let action = a.req("action").to_string();
    let mut created = Vec::new();
    let mut refused = None;
    let gap = || Ok::<_, String>(num_in(a, "gap", 0.0, 1000.0)?.unwrap_or(0.0));
    let e = &mut prj.layout.enclosures[ei];
    match action.as_str() {
        "rotate" => panel::rotate_items(e,&ids),
        "distribute_x" => panel::distribute(e, &ids, true),
        "distribute_y" => panel::distribute(e, &ids, false),
        "pack_left" | "pack_right" | "pack_top" | "pack_bottom" => {
            let gap = gap()?;
            if !End::ALL.into_iter().filter(|end| action.ends_with(end.key())).all(|end| panel::placement::pack(e, &ids, end, gap)) {
                return Err(tr("There is no room for the items side by side").into());
            }
        }
        "fit" | "fit_left" | "fit_right" | "fit_top" | "fit_bottom" => {
            let ends: Vec<End> = End::ALL.into_iter().filter(|end| action == "fit" || action.ends_with(end.key())).collect();
            refused = Some(panel::placement::fit(e, &ids, &ends, gap()?));
        }
        "length" => {
            let length = num_in(a, "length", 1.0, 100_000.0)?.ok_or_else(|| tr("Give the length").to_string())?;
            refused = Some(panel::placement::set_lengths(e, &ids, length));
        }
        "rail" => {
            let rail = a.int("rail").unwrap_or(0) as u64;
            if e.item(rail).is_none() {
                return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No item {}", rail)));
            }
            if !panel::arrange_on_rail(e, rail, &ids, a.num("gap").unwrap_or(0.0)) {
                return Err(tr_fmt!("The devices do not fit onto rail {}", rail));
            }
        }
        "pattern" => {
            let (nx, ny) = (int_in(a, "columns", 1, 100)?.unwrap_or(1) as usize, int_in(a, "rows", 1, 100)?.unwrap_or(1) as usize);
            created = panel::pattern_copy(prj, ei, &ids, nx, ny, a.num("pitch_x").unwrap_or(0.0), a.num("pitch_y").unwrap_or(0.0));
        }
        other => {
            let to = AlignTo::ALL.into_iter().find(|t| t.key() == other).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown action: {}", other)))?;
            panel::align(e, &ids, to);
        }
    }
    let e = &prj.layout.enclosures[ei];
    let items: Vec<Value> = e.items.iter().filter(|i| ids.contains(&i.id) || created.contains(&i.id)).map(|i| item_json(prj, i)).collect();
    let mut out = json!({ "items": items, "created": created });
    if let Some(refused) = refused {
        out["refused"] = json!(refused);
    }
    Ok(out)
}

fn copy_panel_items(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        let to = a.str("to").map(|t| enclosure_index(prj, t)).transpose()?.unwrap_or(ei);
        let clip = panel::copy_items(&prj.layout.enclosures[ei], &a.ids("ids"));
        if clip.is_empty() {
            return Err(tr("Nothing to copy: devices are placed once").into());
        }
        let face = face_arg(&prj.layout.enclosures[to], a, "face")?.unwrap_or(clip.items[0].face);
        let ids = panel::paste_items(prj, to, &clip, face, p(a.num("x").unwrap_or(0.0), a.num("y").unwrap_or(0.0)));
        let e = &prj.layout.enclosures[to];
        Ok(json!({ "items": ids.iter().filter_map(|id| e.item(*id)).map(|i| item_json(prj, i)).collect::<Vec<_>>(), "devices_left_out": clip.devices }))
    })
}

fn group_panel_items(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        let ids = a.ids("ids");
        let group = match a.str("name").filter(|n| !n.trim().is_empty()) {
            Some(name) => {
                let id = prj.new_id();
                prj.layout.enclosures[ei].groups.push(ItemGroup { id, name: name.trim().into(), source: String::new() });
                id
            }
            None => 0,
        };
        let e = &mut prj.layout.enclosures[ei];
        for it in e.items.iter_mut().filter(|i| ids.contains(&i.id)) {
            it.group = group;
        }
        let used: Vec<u64> = e.items.iter().map(|i| i.group).collect();
        e.groups.retain(|g| used.contains(&g.id));
        Ok(json!({ "group": group, "items": panel::group_members(e, group) }))
    })
}

fn list_panel_macros(prj: &Project, _: &Args) -> Result<Value, String> {
    Ok(Value::Array(
        panel::all_macros(prj)
            .into_iter()
            .map(|m| {
                let faces: Vec<&str> = Face::ALL.into_iter().filter(|f| m.items.iter().any(|i| i.face == *f)).map(|f| f.key()).collect();
                json!({ "name": m.name, "title": m.title(), "built_in": m.is_builtin(), "description": m.description, "face": m.face.key(), "faces": faces, "items": m.items.len() })
            })
            .collect(),
    ))
}

fn save_panel_macro(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        let name = a.req("name").trim().to_string();
        let m = panel::macro_from_items(&prj.layout.enclosures[ei], &a.ids("ids"), &name).ok_or_else(|| tr_fmt!("No items to save in {}", name))?;
        let n = m.items.len();
        panel::save_macro(prj, m.clone())?;
        let placements = panel::placements(prj, &name);
        let updated = if a.flag("update") { panel::update_placements(prj, &m) } else { Default::default() };
        Ok(json!({ "name": name, "items": n, "placements": placements, "updated": updated.groups, "enclosures": updated.enclosures }))
    })
}

fn update_panel_macro(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let name = a.req("macro");
        let m = panel::all_macros(prj).into_iter().find(|m| m.name == name || m.title() == name).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No macro named {}", name)))?;
        let done = panel::update_placements(prj, &m);
        Ok(json!({ "macro": m.name, "updated": done.groups, "enclosures": done.enclosures }))
    })
}

fn insert_panel_macro(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let ei = enclosure_index(prj, a.req("enclosure"))?;
        let name = a.req("macro");
        let m = panel::all_macros(prj).into_iter().find(|m| m.name == name || m.title() == name).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No macro named {}", name)))?;
        let face = face_arg(&prj.layout.enclosures[ei], a, "face")?.unwrap_or(m.face);
        let ids = panel::insert_macro(prj, ei, &m, face, p(a.num("x").unwrap_or(0.0), a.num("y").unwrap_or(0.0)));
        let e = &prj.layout.enclosures[ei];
        Ok(json!({ "items": ids.iter().filter_map(|id| e.item(*id)).map(|i| item_json(prj, i)).collect::<Vec<_>>() }))
    })
}

#[cfg(test)]
mod tests;
