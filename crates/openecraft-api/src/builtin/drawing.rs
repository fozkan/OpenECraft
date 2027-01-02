//! Drawing commands: symbols, wires, texts, shapes; moving and deleting items. Positions are in
//! mm on the A3 page (420 x 297, y downwards) and snap to the grid of the page like in
//! the editor (4 mm on a page without a grid size of its own).

use crate::builtin::common::*;
use crate::params::{optional, optional_values, param, Args, Kind, Param};
use crate::{Info, Plugin, Registry};
use super::{add_ctx_commands, info, CtxSpec};

use openecraft_core::fluid::Medium;
use openecraft_core::geom::{p, P, GRID};
use openecraft_core::model::*;
use openecraft_core::ops::{self, PlaceCtx};
use openecraft_core::panel::{self, PanelItem};
use openecraft_core::properties::ObjectClass;
use openecraft_core::parts;
use openecraft_core::settings;
use openecraft_core::symbols::{self, Anchor, Func, SymbolRef};
use openecraft_core::snap_lines::{self, SnapLines};
use openecraft_core::symlib::{Order, Symbols};
use openecraft_core::arrange::{self, Align};
use openecraft_core::netlist::junctions;
use openecraft_core::store::library_sync::macro_diff;
use openecraft_core::model::macro_box::{MacroUpdateScheme, UPDATE_SCHEME};
use openecraft_core::{cabledef, conndef, flow, graphics, macro_boxes, placement_ops, placing, render, representation, routing, shield_point, symbol_inputs, translation};
use openecraft_core::macro_class::{components, MacroClassExt};
use openecraft_core::macros::{self, MacroExt, MacroKind, MacroLibrary};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// Runs the function `$f` of the command, which changes the page named by the argument `page` and nothing else, as an edit
/// of that page alone (`Ctx::on_pages`: the step costs in proportion to the page, not to the project).
macro_rules! on_its_page {
    ($c:ident, $a:ident, $f:ident) => {{
        if let Ok(i) = page_index($c.project(), $a.req("page")) {
            let id = $c.project().pages[i].id;
            $c.on_pages(&[id]);
        }
        $c.edit(|p| $f(p, $a))
    }};
}
const JUNCTION_POLICY:Param=optional("junction_policy",Kind::Str,tr_const!("Wire junction policy: inherit, explicit or implicit"));
const MACRO_OR_NAME: &str = tr_const!("Native macro JSON, or a macro library (JSON) with the macro given by name; without it the macro the project has under that name");
const UNPLACED_ID: Param = param("id", Kind::Int, tr_const!("Id of the unplaced function (list_unplaced)"));
const NAME_OF_MACRO: &str = tr_const!("Macro of the library (default: its only macro) or of the project; one the standards of the project have under this name comes first");
/// What is stated of a macro besides its description, as `given_data` reads it.
const MACRO_VERSION: Param = optional("version", Kind::Str, tr_const!("Version of the macro, e.g. 1.2"));
const MACRO_PROJECT: Param = optional("source_project", Kind::Str, tr_const!("Project the macro was made in"));
const MACRO_REFERENCE: Param = optional("reference", Kind::Str, tr_const!("Source of the macro, e.g. a drawing number"));
const MACRO_DESCRIPTION: Param = optional("description", Kind::Str, tr_const!("Description of the macro"));
/// The further pages of a macro, as `captured_macro` reads them.
const MACRO_PAGES: Param = optional("pages", Kind::Str, MACRO_PAGES_HELP);
/// Help of the parameter `pages` of the commands and tools that make a macro.
pub const MACRO_PAGES_HELP: &str = tr_const!("Further pages for a macro of several pages, in the order they are inserted after page: page names separated by commas (not with ids)");
/// The insertion handle of a macro, as `given_handle` reads it.
const HANDLE_X: Param = optional("handle_x", Kind::Num, HANDLE_X_HELP);
const HANDLE_Y: Param = optional("handle_y", Kind::Num, HANDLE_Y_HELP);
pub const HANDLE_X_HELP: &str = tr_const!("Insertion handle, the point of the page that comes to x and y when the macro is inserted: x in mm (default: the top left corner of the items)");
pub const HANDLE_Y_HELP: &str = tr_const!("Insertion handle: y in mm, downwards");
const PLACEMENT_ID: Param = param("id", Kind::Int, tr_const!("Item id of the symbol (list_placements)"));
const SHAPE_POINTS: &str = tr_const!("Points in mm, [[x, y], …], snapped to the grid: line, rectangle and ellipse their two ends or corners; circle, arc and sector the centre, then a point on the circle (the start of an arc); polyline two or more, polygon three or more");
const SHAPE_RADIUS: Param = optional("radius", Kind::Num, tr_const!("Circles, arcs and sectors: radius in mm, towards their point (to the right of the centre without one)"));
const SHAPE_SWEEP: Param = optional("sweep", Kind::Num, tr_const!("Arcs and sectors: angle in degrees, counter-clockwise from the start (negative: clockwise)"));
const SHAPE_ANGLE: Param = optional("angle", Kind::Num, tr_const!("Rectangles and ellipses: rotation about their middle in degrees, counter-clockwise"));
const SHAPE_SPLINE: Param = optional("spline", Kind::Bool, tr_const!("Polylines and polygons: the smooth curve through the points (a spline) instead of straight lines"));
const SHAPE_LINE_TYPE: Param = optional("line_type", Kind::Str, tr_const!("Line type: solid or dashed; a shape draws dash-dot on a layer of that line type"));
const SHAPE_WIDTH: Param = optional("width", Kind::Num, tr_const!("Line width in mm, 0 … 5 (0: the normal line)"));
const NEW_WIRE_COLOR: Param = optional("color", Kind::Str, tr_const!("Wire colour, e.g. BU (empty = from the potential definition)"));
const SHAPE_COLOR: Param = optional("color", Kind::Str, tr_const!("Colour #RRGGBB (empty: the normal line colour)"));
const SHAPE_FILL: Param = optional("fill", Kind::Bool, tr_const!("Closed shapes: filled"));
const SHAPE_FILL_COLOR: Param = optional("fill_color", Kind::Str, tr_const!("Colour #RRGGBB of the fill (empty: the colour of the line)"));
const SHAPE_OUTLINE: Param = optional("outline", Kind::Bool, tr_const!("Filled shapes: with their outline (default true)"));
const SHAPE_LAYER: Param = optional("layer", Kind::Str, tr_const!("Layer name, as listed (empty: the default layer); without it a new shape lands on the layer for new shapes and a changed one keeps its layer"));
/// The symbols to read from an EPLAN project export (shared with the file tool of the
/// command line).
pub const EPLAN_SYMBOLS: Param = optional("symbols", Kind::Str, tr_const!("Symbols to read from the project export, separated by commas: library/number/variant, or library/number for all its variants; without it the masters its parts' macros could not map that the project has no definition of"));
pub const EPLAN_REFRESH: Param = optional("refresh", Kind::Bool, tr_const!("Without symbols: also read the project's definitions again, replacing them"));

mod dimensions;
mod texts;
use texts::{copy_text_settings, format_text, list_text_fields, move_text, reset_text};

const TEXT_OWNER: Param = param("id", Kind::Int, tr_const!("Id of the symbol, wire or cable definition line the text belongs to"));
const TEXT_FIELD: Param = param("field", Kind::Str, tr_const!("Text field as list_text_fields names it: tag, prop:<n>, pin:<n>, only_pin, name, cross_reference, contact_image, symbol:<n>, label:<n>, core, cable or cable_definition"));

pub struct Drawing;

impl Plugin for Drawing {
    fn info(&self) -> Info {
        info("drawing", tr_const!("Drawing"), tr_const!("Symbols, wires, texts, cable and connection definitions on schematic pages"))
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        add_ctx_commands(reg, CTX_COMMANDS)
    }
}

/// The commands that change the project through a [`Ctx`]: typed ops.
pub static CTX_COMMANDS: &[CtxSpec] = &[
    CtxSpec {
        name:"merge_symbol_definitions",
        help:tr_const!("Installs symbol definitions while preserving local revisions and returns a key per input"),
        params:&[param("definitions",Kind::Object,tr_const!("Symbol definitions in an items array"))],
        run: |c, a| c.edit(|p| merge_symbol_definitions(p, a)),
    },
    CtxSpec {
        name:"set_pin_connection_directions",
        help:tr_const!("Sets allowed side contacts of a user symbol connection point"),
        params:&[
            param("symbol",Kind::Str,tr_const!("Symbol key")),
            param("pin",Kind::Int,tr_const!("Zero-based connection point index")),
            param("directions",Kind::Str,tr_const!("Comma-separated up, right, down, left, all, or none")),
        ],
        run: |c, a| c.edit(|p| set_pin_connection_directions(p, a)),
    },
    CtxSpec {
        name: "set_pin_designation_side",
        help: tr_const!("Sets the side the automatic placement tries first for the designation of a user symbol connection point"),
        params: &[
            param("symbol", Kind::Str, tr_const!("Symbol key")),
            param("pin", Kind::Int, tr_const!("Zero-based connection point index")),
            param("side", Kind::Str, tr_const!("left, right, above or below in the symbol's own orientation, or auto")),
        ],
        run: |c, a| c.edit(|p| set_pin_designation_side(p, a)),
    },
    CtxSpec {
        name: "import_ema",
        help: tr_const!("Imports 2D EPLAN window macro variants into the project symbol library"),
        params: &[param("xml", Kind::Str, tr_const!("EPLAN window macro XML"))],
        run: |c, a| c.edit(|p| import_ema(p, a)),
    },
    CtxSpec {
        name: "set_symbol_junction_paths",
        help: tr_const!("Sets physical target paths of a user junction symbol"),
        params: &[
            param("symbol",Kind::Str,tr_const!("Symbol key")),
            param("paths",Kind::Object,tr_const!("Junction paths with links (zero-based pin pairs) and optional directed flag")),
        ],
        run: |c, a| c.edit(|p| set_symbol_junction_paths(p, a)),
    },
    CtxSpec {
        name: "wire_settings",
        help: tr_const!("Shows how wires cross and connect on the pages and whether moving items routes their connections anew, and changes those given"),
        params: &[
            optional("jump", Kind::Str, tr_const!("Wires crossing without connection: none, arc, bridge or gap")),
            optional("jump_wire", Kind::Str, tr_const!("The wire that jumps: vertical or horizontal")),
            optional("tee", Kind::Str, tr_const!("T-connections: dot, large_dot or none")),
            optional("reroute", Kind::Bool, tr_const!("Route the connections of moved items anew: shortest way with the fewest bends and crossings")),
            optional("warn_moved", Kind::Bool, tr_const!("Moving a device leaves its lines and lists a warning per line instead of reconnecting them with corners")),
            optional("source_by", Kind::Str, tr_const!("Source of a connection: placement (the end placed first) or tag_order (the end whose device tag comes first)")),
        ],
        run: |c, a| c.edit(|p| wire_settings(p, a)),
    },
    CtxSpec {
        name: "insert_macro",
        help: tr_const!("Inserts a native macro with its symbol definitions: on a page as a macro box, or as a new page after it if it holds a whole page"),
        params: &[
            optional("page", Kind::Str, tr_const!("Page name as shown by list_pages (a mounting layout takes the panel layout of the macro)")),
            optional("segment", Kind::Str, tr_const!("Pre-planning segment path that takes the planned devices of the macro instead of a page, e.g. Plant/Area 1")),
            optional("macro", Kind::Str, MACRO_OR_NAME),
            optional("name", Kind::Str, NAME_OF_MACRO),
            optional("variant", Kind::Str, tr_const!("Variant of the macro (default: its first)")),
            optional("values", Kind::Object, tr_const!("Values of the macro's parameters and placeholders by name")),
            optional("preset", Kind::Str, tr_const!("Value set of the macro; values given too come first")),
            optional("x", Kind::Num, tr_const!("X position in mm (not for a whole page)")),
            optional("y", Kind::Num, tr_const!("Y position in mm, downwards (not for a whole page)")),
        ],
        run: |c, a| c.edit(|p| insert_macro(p, a)),
    },
    CtxSpec {
        name: "update_macro",
        help: tr_const!("Gives every placement (macro box) of a macro in the project the macro's new content, keeping device tags and placeholder values, and lists the pages touched"),
        params: &[
            optional("macro", Kind::Str, MACRO_OR_NAME),
            optional("name", Kind::Str, NAME_OF_MACRO),
            optional("scheme", Kind::Str, tr_const!("Only the boxes this update scheme takes")),
            optional("dry_run", Kind::Bool, tr_const!("Only list what the update would change")),
        ],
        run: |c, a| if a.flag("dry_run") { update_macro(&mut c.project().clone(), a) } else { c.edit(|p| update_macro(p, a)) },
    },
    CtxSpec {
        name: "set_macro_values",
        help: tr_const!("Changes values of a placed macro in place: its symbols keep their device tags and wires. Lists what was added, removed and written over changes made by hand. Refused when a wire outside the macro would lose its connection point"),
        params: &[
            param("macro_box", Kind::Int, tr_const!("Macro box id from insert_macro or list_macro_boxes")),
            optional("values", Kind::Object, tr_const!("Values by the name of the parameter or placeholder, variant for the drawing; null takes a value back, the others stay")),
            optional("preset", Kind::Str, tr_const!("Value set of the macro; values given too come first")),
            optional("macro", Kind::Str, tr_const!("The macro, or a macro library with it (JSON); needed for a macro without parameters, which the project does not keep")),
        ],
        run: |c, a| c.edit(|p| set_macro_values(p, a)),
    },
    CtxSpec {
        name: "set_macro_box_items",
        help: tr_const!("Takes items of the page into a macro box, out of another one they are in unless that is around the box, or releases them from it; nothing moves on the page. An update of the box replaces the items it has then"),
        params: &[
            param("macro_box", Kind::Int, tr_const!("Macro box id from insert_macro or list_macro_boxes")),
            optional("add", Kind::Ids, tr_const!("Item ids to take into the box")),
            optional("release", Kind::Ids, tr_const!("Item ids to release from the box")),
        ],
        run: |c, a| c.edit(|p| set_macro_box_items(p, a)),
    },
    CtxSpec {
        name: "set_macro_box_data",
        help: tr_const!("Changes the version, the source and the description a macro box holds; what is not given stays. A macro generated from the box or saved from it gets them; an update of the box replaces them by those of its macro and lists what it replaced"),
        params: &[
            param("macro_box", Kind::Int, tr_const!("Macro box id from insert_macro or list_macro_boxes")),
            MACRO_DESCRIPTION,
            MACRO_VERSION,
            MACRO_PROJECT,
            MACRO_REFERENCE,
        ],
        run: |c, a| c.edit(|p| set_macro_box_data(p, a)),
    },
    CtxSpec {
        name: "remove_macro_boxes",
        help: tr_const!("Removes macro boxes; their items stay on the pages and no longer follow the macro. Give one box, the name of a macro or all. Boxes of generated, released and locked pages stay"),
        params: &[
            optional("macro_box", Kind::Int, tr_const!("Macro box id from insert_macro or list_macro_boxes")),
            optional("name", Kind::Str, tr_const!("The boxes of the macro of this name")),
            optional("all", Kind::Bool, tr_const!("Every macro box of the project")),
        ],
        run: |c, a| c.edit(|p| remove_macro_boxes(p, a)),
    },
    CtxSpec {
        name: "list_macro_update_schemes",
        help: tr_const!("Lists the update schemes of macros: which macro boxes update_macro and update_macro_boxes take with a scheme, how many boxes its names fit, the names nothing in the project has, and the standard it comes from (general: the project's own)"),
        params: &[],
        run: |c, _| Ok(macro_update_schemes(c.project())),
    },
    CtxSpec {
        name: "set_macro_update_scheme",
        help: tr_const!("Adds or changes an update scheme of macros, a library item: the macros and the pages whose macro boxes an update takes; what is not given stays. In the names * stands for any characters and ? for one"),
        params: &[
            param("name", Kind::Str, tr_const!("Name of the scheme")),
            optional("macros", Kind::List, tr_const!("Names of the macros, e.g. [\"Drive*\"] (empty: every macro)")),
            optional("pages", Kind::List, tr_const!("Names of the pages, with their structure or without (empty: every page)")),
            optional("new_version", Kind::Bool, tr_const!("Only macros that state another version than the box")),
            optional("remove", Kind::Bool, tr_const!("Remove the scheme instead")),
        ],
        run: |c, a| c.beside_pages().edit(|p| set_macro_update_scheme(p, a)),
    },
    CtxSpec {
        name: "make_macro",
        help: tr_const!("Returns a native macro made of items of a page or of the whole page, with the symbol definitions, devices, cables and parts it uses"),
        params: &[
            PAGE,
            optional("ids", Kind::Ids, tr_const!("Item ids (default: the whole page)")),
            MACRO_PAGES,
            param("name", Kind::Str, tr_const!("Macro name")),
            optional("category", Kind::Str, tr_const!("Category; \" / \" separates its levels, e.g. Motors / Star-delta")),
            optional("description", Kind::Str, tr_const!("Description (for a whole page: default the page description)")),
            MACRO_VERSION,
            MACRO_PROJECT,
            MACRO_REFERENCE,
            HANDLE_X,
            HANDLE_Y,
        ],
        run: |c, a| make_macro(c.project(), a),
    },
    CtxSpec {
        name: "define_macro_box",
        help: tr_const!("Makes items of a page a macro box: the window macro (variant, representation type) that generate_macros writes from a macro project"),
        params: &[
            PAGE,
            param("ids", Kind::Ids, tr_const!("Item ids of the macro")),
            param("name", Kind::Str, tr_const!("Macro name")),
            optional("variant", Kind::Str, tr_const!("Variant of the macro (default: its first)")),
            optional("representation", Kind::Str, tr_const!("Representation type: multi_line or single_line (default: that of the page)")),
            MACRO_DESCRIPTION,
            MACRO_VERSION,
            MACRO_PROJECT,
            MACRO_REFERENCE,
        ],
        run: |c, a| on_its_page!(c, a, define_macro_box),
    },
    CtxSpec {
        name: "generate_macros",
        help: tr_const!("Generates the macros of a macro project: every macro box a window macro, every page with a macro name (page property Macro: name) a page macro, boxes of one name its variants and representation types; returns the library and its files"),
        params: &[],
        run: |c, _| generate_macros(c.project()),
    },
    CtxSpec {
        name: "define_macro",
        help: tr_const!("Returns a macro with parameters, the bindings that carry them to its symbols and texts, the combinations of values it allows with their parts, and presets; what is not given stays. A parameter with the name of a symbol input sets it. Without a change it lists them with the keys of its symbols"),
        params: &[
            param("macro", Kind::Str, tr_const!("Native macro JSON, or a macro library (JSON) with the macro given by name")),
            optional("name", Kind::Str, tr_const!("Macro of the library (default: its only macro)")),
            optional("parameters", Kind::Object, tr_const!("All parameters in an items array: name, kind (bool, number, text, part or macro), default and values, the values it takes")),
            optional("combinations", Kind::Object, tr_const!("All allowed combinations in an items array: values by parameter, and part")),
            optional("bindings", Kind::Object, tr_const!("All bindings in an items array: child (key of a symbol or text; empty: the macro), property (input.<name>, part, text, variant or a property key) and value, an expression over the parameters")),
            optional("presets", Kind::Object, tr_const!("All value sets in an items array: name and values")),
            optional("components", Kind::Object, tr_const!("All macros it contains in an items array: key, macro (a name, or {name} of a parameter of the kind macro), count, enable, values and structure (identifiers by aspect), expressions over the parameters and index, the number of the component; macro then has to be the library with these macros, unless the project keeps them")),
            optional("children", Kind::Object, tr_const!("Keys of symbols and texts of a variant: key to id; null removes the key")),
            optional("variant", Kind::Str, tr_const!("Variant of the children (default: the first)")),
            MACRO_DESCRIPTION,
            MACRO_VERSION,
            MACRO_PROJECT,
            MACRO_REFERENCE,
        ],
        run: |c, a| define_macro(c.project(), a),
    },
    CtxSpec {
        name: "set_macro_representation",
        help: tr_const!("Returns a native macro with a further representation type: multi-line or single-line items of a page, panel items of a mounting layout or the planned devices of a pre-planning segment"),
        params: &[
            param("macro", Kind::Str, tr_const!("Native macro JSON, or a macro library (JSON) with the macro given by name")),
            optional("name", Kind::Str, tr_const!("Macro of the library (default: its only macro)")),
            param("representation", Kind::Str, tr_const!("Representation type: multi_line, single_line, panel_2d or preplanning")),
            optional("page", Kind::Str, tr_const!("Page with the items (multi_line, single_line: a page; panel_2d: a mounting layout)")),
            optional("ids", Kind::Ids, tr_const!("Item ids (default for multi_line and single_line: the whole page)")),
            optional("segment", Kind::Str, tr_const!("Pre-planning segment path whose planned devices are taken (preplanning)")),
        ],
        run: |c, a| set_macro_representation(c.project(), a),
    },
    CtxSpec {
        name: "create_symbol_from_image",
        help: tr_const!("Adds a user symbol showing a picture (PNG, JPEG) or an SVG / DXF drawing, sized in mm, with named connection points over it; its insertion point is the top left corner"),
        params: &[
            param("name", Kind::Str, tr_const!("Name of the symbol")),
            param("file", Kind::Str, tr_const!("File name of the picture (.png, .jpg, .svg, .dxf)")).no_file(),
            param("data", Kind::Str, tr_const!("Content of the file in base64; an SVG drawing also as its text")).no_file(),
            param("width", Kind::Num, tr_const!("Width in mm")),
            optional("height", Kind::Num, tr_const!("Height in mm (default: the aspect ratio of the picture)")),
            optional("pins", Kind::Str, tr_const!("Connection points as name:x,y separated by semicolons, in mm from the top left corner, y downwards")),
            optional("library", Kind::Str, tr_const!("Library the symbol is listed under (default: User)")),
        ],
        run: |c, a| c.edit(|p| create_symbol_from_image(p, a)),
    },
    CtxSpec {
        name: "import_eplan_symbol_definitions",
        help: tr_const!("Reads the symbol definitions of an EPLAN project export (PXF) into the project symbol library, so that window macros get their connection points; a definition of the same key is replaced"),
        params: &[param("xml", Kind::Str, tr_const!("EPLAN project export XML (PXF)")), EPLAN_SYMBOLS, EPLAN_REFRESH],
        run: |c, a| c.edit(|p| import_eplan_symbol_definitions(p, a)),
    },
    CtxSpec {
        name: "list_symbols",
        help: tr_const!("Lists the symbols offered for placing, with their connection points relative to the insertion point; a retired one only when the query is its key or name"),
        params: &[
            optional("query", Kind::Str, tr_const!("Words in the key or name, all of them; also with AND, OR and NOT between them and texts in quotes")),
            optional("category", Kind::Str, tr_const!("Category, e.g. coils, contacts, terminals, plc")),
        ],
        run: |c, a| list_symbols(c.project(), a),
    },
    CtxSpec {
        name: "place_symbol",
        help: tr_const!("Places a symbol on a page as a function of its own; place_function draws an existing one once more. Without a tag the next free one is used; auxiliary contacts get the next free contact numbers of their device"),
        params: &[
            PAGE,
            param("symbol", Kind::Str, tr_const!("Symbol key from list_symbols")),
            param("x", Kind::Num, tr_const!("X position in mm")),
            param("y", Kind::Num, tr_const!("Y position in mm (downwards)")),
            optional("rotation", Kind::Int, tr_const!("Rotation in degrees clockwise: 0, 90, 180 or 270; without it a pump or valve on a pipe turns to its flow")),
            MIRROR,
            TAG,
            optional("untagged", Kind::Bool, tr_const!("Places the symbol without a tag, e.g. on a single-line or overview page: it makes no device")),
            LABEL,
            FUNCTION_TEXT,
            PINS,
            optional("count", Kind::Int, tr_const!("Places a row of so many symbols, each with the next tag, terminal or contact number; a tag names the strip or the device of contacts. The answer lists them as symbols. Not with label or pins; autoconnect joins them")),
            optional("pitch", Kind::Num, tr_const!("Spacing of the row in mm, in steps of 4 mm; without it the width of the symbol in steps of 8 mm")),
            optional("down", Kind::Bool, tr_const!("The row runs down the page instead of to the right")),
        ],
        run: |c, a| c.edit(|p| place_symbols(p, a)),
    },
    CtxSpec {
        name: "place_function",
        help: tr_const!("Draws a function of a device once more, e.g. in single-line or on an overview page: the new symbol shows its data. A function drawn only in single-line takes its multi-line symbol this way. A terminal drawn once more on a schematic page is a piece of it: wired there, joined to the terminal, and one terminal in the strip. The representation type follows from the page and the symbol. With enclosure instead of page and symbol it places the device of a main function in the panel layout"),
        params: &[
            param("id", Kind::Int, tr_const!("Item id of the symbol of the function or of one of its placements (list_placements)")),
            optional("page", Kind::Str, tr_const!("Page name as shown by list_pages")),
            optional("symbol", Kind::Str, tr_const!("Symbol key from list_symbols")),
            param("x", Kind::Num, tr_const!("X position in mm")),
            param("y", Kind::Num, tr_const!("Y position in mm (downwards)")),
            ROTATION,
            MIRROR,
            optional("exact", Kind::Bool, tr_const!("Keep the position as given instead of rounding it to the grid of the page")),
            optional("enclosure", Kind::Str, super::panel::ENCLOSURE),
            optional("face", Kind::Str, super::panel::FACE),
        ],
        run: |c, a| c.edit(|p| place_function(p, a)),
    },
    CtxSpec {
        name: "distribute_terminal",
        help: tr_const!("Draws a terminal in pieces in a row on a schematic page, each showing the next connection points of its part: as many as it takes until all are drawn, or count. Each piece is wired where it stands and joined to the terminal (see place_function)"),
        params: &[
            param("id", Kind::Int, tr_const!("Item id of the terminal or of one of its pieces (get_strip)")),
            param("page", Kind::Str, tr_const!("Page name as shown by list_pages")),
            param("x", Kind::Num, tr_const!("X position of the first piece in mm")),
            param("y", Kind::Num, tr_const!("Y position of the first piece in mm (downwards)")),
            optional("dx", Kind::Num, tr_const!("Distance to the next piece to the right in mm (default 20)")),
            optional("dy", Kind::Num, tr_const!("Distance to the next piece downwards in mm (default 0)")),
            optional("count", Kind::Int, tr_const!("Number of pieces (default: until all connection points of the part are drawn)")).range(1, placement_ops::MAX_PIECES as i64),
        ],
        run: |c, a| c.edit(|p| distribute_terminal(p, a)),
    },
    CtxSpec {
        name: "move_placement",
        help: tr_const!("Moves a symbol of a device, also to another page: it keeps its id, its tag and its links; wires of the page it leaves stay there. On the same page move_items moves several items"),
        params: &[
            PLACEMENT_ID,
            param("x", Kind::Num, tr_const!("X position in mm")),
            param("y", Kind::Num, tr_const!("Y position in mm (downwards)")),
            optional("page", Kind::Str, tr_const!("Page to move it to (default: its page)")),
        ],
        run: |c, a| c.edit(|p| move_placement(p, a)),
    },
    CtxSpec {
        name: "remove_placement",
        help: tr_const!("Removes a symbol of a device. Where it holds the data of its function, a further placement takes it over; the only placement of a main function is not removed (delete_device deletes the device). It also takes a device out of the panel layout"),
        params: &[param("id", Kind::Int, tr_const!("Item id of the symbol or the panel item (list_placements)"))],
        run: |c, a| c.edit(|p| remove_placement(p, a)),
    },
    CtxSpec {
        name: "unplace_function",
        help: tr_const!("Takes a function of a device off its page and keeps it unplaced with its id, tag, text, connection points and properties, to be placed again with place_unplaced_function; its wires stay with open ends. With ids several at once: what cannot be kept unplaced stays on its page and is listed under left with the reason"),
        params: &[
            optional("id", Kind::Int, tr_const!("Item id of the symbol (list_placements)")),
            optional("ids", Kind::Ids, tr_const!("Item ids of several symbols, instead of id")),
        ],
        run: |c, a| c.edit(|p| unplace_function(p, a)),
    },
    CtxSpec {
        name: "place_unplaced_function",
        help: tr_const!("Places a function the project keeps unplaced (kind stored in list_unplaced) on a page: it keeps its id and data"),
        params: &[
            UNPLACED_ID,
            crate::builtin::common::PAGE,
            param("x", Kind::Num, tr_const!("X position in mm")),
            param("y", Kind::Num, tr_const!("Y position in mm (downwards)")),
            ROTATION,
            MIRROR,
            optional("exact", Kind::Bool, tr_const!("Keep the position as given instead of rounding it to the grid of the page")),
        ],
        run: |c, a| c.edit(|p| place_unplaced_function(p, a)),
    },
    CtxSpec {
        name: "create_unplaced_function",
        help: tr_const!("Creates a function of a device without placing it, drawn by a symbol when place_unplaced_function places it; the device is made when it is missing"),
        params: &[
            param("tag", Kind::Str, tr_const!("Device tag")),
            param("symbol", Kind::Str, tr_const!("Symbol key from list_symbols")),
            optional("pins", Kind::Str, tr_const!("Connection point designations separated by commas, e.g. 13,14 (default: those of the symbol)")),
            optional("function_text", Kind::Str, tr_const!("Function text")),
        ],
        run: |c, a| c.edit(|p| create_unplaced_function(p, a)),
    },
    CtxSpec {
        name: "delete_unplaced_function",
        help: tr_const!("Deletes a function the project keeps unplaced, with its data; the device stays"),
        params: &[UNPLACED_ID],
        run: |c, a| c.edit(|p| delete_unplaced_function(p, a)),
    },
    CtxSpec {
        name: "link_placement",
        help: tr_const!("Makes a symbol a further placement of a function of its device drawn elsewhere: a single-line or overview symbol, or a drawing in multi-line without wires as its pair cross-reference. With function 0 it becomes a function of its own again"),
        params: &[PLACEMENT_ID, param("function", Kind::Int, tr_const!("Item id of the function it shows; 0: a function of its own"))],
        run: |c, a| c.edit(|p| link_placement(p, a)),
    },
    CtxSpec {
        name: "set_main_function",
        help: tr_const!("Makes a function the main function of its device: its other symbols of a main function become auxiliary"),
        params: &[PLACEMENT_ID],
        run: |c, a| c.edit(|p| set_main_function(p, a)),
    },
    CtxSpec {
        name: "replace_symbol",
        help: tr_const!("Exchanges the symbol of a placement for one with the same number of connection points; the data and the wires stay. update_symbol also takes one with another number"),
        params: &[PLACEMENT_ID, param("symbol", Kind::Str, tr_const!("Symbol key from list_symbols"))],
        run: |c, a| c.edit(|p| replace_symbol(p, a)),
    },
    CtxSpec {
        name: "list_symbol_replacements",
        help: tr_const!("Lists the symbols offered to exchange every one of the given symbols of a page for with update_symbol, with their connection points: none that is retired or has more points than one of them; same_category tells those of the same function category"),
        params: &[PAGE, param("ids", Kind::Ids, tr_const!("Item ids"))],
        run: |c, a| list_symbol_replacements(c.project(), a),
    },
    CtxSpec {
        name: "list_symbol_types",
        help: tr_const!("Lists the symbols placed in the project with the number of their placements, those on released and generated pages and on pages that working sections keep apart: what replace_symbol_for_all can replace"),
        params: &[optional("query", Kind::Str, tr_const!("Text in the key or name"))],
        run: |c, a| list_symbol_types(c.project(), a),
    },
    CtxSpec {
        name: "copy_symbol_to_project",
        help: tr_const!("Copies the symbol the given symbols of a page are drawn with into the symbols of the project, to be changed in the symbol editor, and draws them with the copy; they must share one symbol"),
        params: &[PAGE, param("ids", Kind::Ids, tr_const!("Item ids"))],
        run: |c, a| c.edit(|p| copy_symbol_to_project(p, a)),
    },
    CtxSpec {
        name: "delete_symbol_definition",
        help: tr_const!("Deletes a symbol from the symbols of the project; refused while it is placed. The answer lists the parts that name it: the built-in symbol of the kind stands in for it"),
        params: &[param("symbol", Kind::Str, tr_const!("Symbol key from list_symbols"))],
        run: |c, a| c.edit(|p| delete_symbol_definition(p, a)),
    },
    CtxSpec {
        name: "rename_symbol_definition",
        help: tr_const!("Changes the name of a symbol of the project; its key and its placements stay"),
        params: &[param("symbol", Kind::Str, tr_const!("Symbol key from list_symbols")), param("name", Kind::Str, tr_const!("New name of the symbol"))],
        run: |c, a| c.edit(|p| rename_symbol_definition(p, a)),
    },
    CtxSpec {
        name: "retire_symbol_definition",
        help: tr_const!("Retires a symbol of the project: the Insert center, the replacements and list_symbols no longer offer it, while its placements stay and a command that names it still places it"),
        params: &[param("symbol", Kind::Str, tr_const!("Symbol key from list_symbols")), optional("retired", Kind::Bool, tr_const!("false offers it again (default: true)"))],
        run: |c, a| c.edit(|p| retire_symbol_definition(p, a)),
    },
    CtxSpec {
        name: "copy_symbol_for_all",
        help: tr_const!("Copies a symbol into the symbols of the project and draws all its placements with the copy, so that a change of the copy shows on them; placements on released pages stay as they are"),
        params: &[param("symbol", Kind::Str, tr_const!("Symbol key from list_symbols")), optional("name", Kind::Str, tr_const!("Name of the copy"))],
        run: |c, a| c.edit(|p| copy_symbol_for_all(p, a)),
    },
    CtxSpec {
        name: "replace_symbol_for_all",
        help: tr_const!("Draws every placement of a symbol in the project with another symbol, each at its scale, in one step; placements on released and generated pages and on pages that working sections keep stay as they are"),
        params: &[param("symbol", Kind::Str, tr_const!("Symbol key from list_symbols")), param("replacement", Kind::Str, tr_const!("Key of the symbol to draw them with, from list_symbols"))],
        run: |c, a| c.edit(|p| replace_symbol_for_all(p, a)),
    },
    CtxSpec {
        name: "set_symbol_inputs",
        help: tr_const!("Sets values of the inputs of a placed symbol, e.g. {\"outlets\": 3, \"usb\": true}; null goes back to the default, the others stay. Refused when a connection point with a wire would disappear"),
        params: &[PLACEMENT_ID, param("values", Kind::Object, tr_const!("Values by the name of the input"))],
        run: |c, a| c.edit(|p| set_symbol_inputs(p, a)),
    },
    CtxSpec {
        name: "define_symbol_inputs",
        help: tr_const!("Changes the inputs of a user symbol and the conditions over them on which its connection points and graphics are there, e.g. usb or outlets >= 2; without a change it lists them. Refused when a connection point with a wire would disappear from a placed symbol"),
        params: &[
            param("symbol", Kind::Str, tr_const!("Symbol key")),
            optional("inputs", Kind::Object, tr_const!("All inputs in an items array: name, kind (bool, number or text), default and values, the values it takes")),
            optional("pins", Kind::Object, tr_const!("Conditions of connection points by their zero-based index in the whole symbol; empty: always there")),
            optional("graphics", Kind::Object, tr_const!("Conditions of graphics by their zero-based index in the whole symbol; empty: always there")),
        ],
        run: |c, a| c.edit(|p| define_symbol_inputs(p, a)),
    },
    CtxSpec {
        name: "place_part",
        help: tr_const!("Places a part on a page: the symbol of its main function with its connection point designations, as a new device the part is assigned to with its required accessories, or the schematic macro of the part when it has one and neither variant nor tag is given; lists the accessories still to choose (project parts and the example catalog)"),
        params: &[
            PAGE,
            param("part", Kind::Str, tr_const!("Part number, e.g. GEN.LMP-GN-24")),
            optional("variant", Kind::Str, tr_const!("Symbol to place: an imported EPLAN variant of the part or a symbol of the project with the connection points of a function of the part")),
            param("x", Kind::Num, tr_const!("X position in mm")),
            param("y", Kind::Num, tr_const!("Y position in mm (downwards)")),
            ROTATION,
            MIRROR,
            TAG,
        ],
        run: |c, a| c.edit(|p| place_part(p, a)),
    },
    CtxSpec {
        name: "update_symbol",
        help: tr_const!("Changes a placed symbol; when it moves, connected wire ends follow"),
        params: &[
            PAGE,
            param("id", Kind::Int, tr_const!("Item id")),
            optional("x", Kind::Num, tr_const!("X position in mm")),
            optional("y", Kind::Num, tr_const!("Y position in mm (downwards)")),
            ROTATION,
            MIRROR,
            TAG,
            LABEL,
            FUNCTION_TEXT,
            PINS,
            optional("scale", Kind::Num, tr_const!("Size of a symbol of the symbol library as a factor (1 = as drawn); its texts keep their size and connected wire ends follow")),
            optional("symbol", Kind::Str, tr_const!("Another symbol for it (key from list_symbols): tag, label, function text, connection point designations, properties and parts stay, connected wire ends follow its connection points in their order")),
        ],
        run: |c, a| c.edit(|p| update_symbol(p, a)),
    },
    CtxSpec {
        name: "place_pin_label",
        help: tr_const!("Places the designation of a connection point of a symbol on a side and shifts it; without side and shift it is placed automatically again"),
        params: &[
            PAGE,
            param("id", Kind::Int, tr_const!("Item id")),
            param("pin", Kind::Str, tr_const!("Connection point designation or number (1, 2, …)")),
            optional("side", Kind::Str, tr_const!("left, right, above or below on the page, or auto (default)")),
            optional("dx", Kind::Num, tr_const!("Shift to the right in mm")),
            optional("dy", Kind::Num, tr_const!("Shift downwards in mm")),
        ],
        run: |c, a| c.edit(|p| place_pin_label(p, a)),
    },
    CtxSpec {
        name: "list_points",
        help: tr_const!("Lists the connection points of a symbol's function with their stable ids and logic attributes (designation, description, type, signal and potential type, direction, termination, max_targets, jumper_kinds, potential_transfer, fluid_port_type)"),
        params: &[PAGE, param("id", Kind::Int, tr_const!("Item id"))],
        run: |c, a| list_points(c.project(), a),
    },
    CtxSpec {
        name: "set_point_property",
        help: tr_const!("Sets a logic attribute of a connection point of a symbol's function; it keeps it when the symbol is replaced"),
        params: &[PAGE, param("id", Kind::Int, tr_const!("Item id")), POINT, param("attribute", Kind::Str, tr_const!("Attribute name, see list_points")), param("value", Kind::Str, tr_const!("New value"))],
        run: |c, a| c.edit(|p| set_point_property(p, a, a.req("value"))),
    },
    CtxSpec {
        name: "reset_point_property",
        help: tr_const!("Drops a logic attribute set on a connection point, so that the default of its symbol applies again"),
        params: &[PAGE, param("id", Kind::Int, tr_const!("Item id")), POINT, param("attribute", Kind::Str, tr_const!("Attribute name, see list_points"))],
        run: |c, a| c.edit(|p| set_point_property(p, a, "")),
    },
    CtxSpec {
        name: "place_contact_image",
        help: tr_const!("Places the contact image of a coil, an overload relay or another main function below the symbol, at the bottom of the page or by hand; without place and offsets it goes back to its automatic place"),
        params: &[
            PAGE,
            param("id", Kind::Int, tr_const!("Item id")),
            optional("place", Kind::Str, tr_const!("auto (the place of the project), symbol (below the symbol) or bottom (at the bottom of the page); drops the place by hand")),
            optional("x", Kind::Num, tr_const!("Placed by hand: X offset of its first contact from the insertion point in mm")),
            optional("y", Kind::Num, tr_const!("Placed by hand: Y offset of its first contact from the insertion point in mm")),
        ],
        run: |c, a| c.edit(|p| place_contact_image(p, a)),
    },
    CtxSpec {
        name: "add_wire",
        help: tr_const!("Draws a wire through two or more points"),
        params: &[PAGE, param("points", Kind::Points, tr_const!("Points in mm: [[x, y], …]")), NEW_WIRE_COLOR, JUNCTION_POLICY],
        run: |c, a| c.edit(|p| add_wire(p, a)),
    },
    CtxSpec {
        name: "connect",
        help: tr_const!("Draws a wire between two connection points, e.g. -K1:A1 to -S1:14 (#id:pin for ambiguous ones, the name for potentials, 1, 2… for points without designation)"),
        params: &[
            PAGE,
            param("from", Kind::Str, tr_const!("Start: device tag and connection point, e.g. -K1:A1")),
            param("to", Kind::Str, tr_const!("End: device tag and connection point, e.g. -S1:14")),
            optional("via", Kind::Points, tr_const!("Points in between: [[x, y], …]")),
            NEW_WIRE_COLOR,
            JUNCTION_POLICY,
        ],
        run: |c, a| c.edit(|p| connect(p, a)),
    },
    CtxSpec {
        name: "update_wire",
        help: tr_const!("Changes the properties of a wire"),
        params: &[
            PAGE,
            param("id", Kind::Int, tr_const!("Item id")),
            optional("number", Kind::Str, tr_const!("Wire number (kept when renumbering)")),
            optional("hide_labels", Kind::Bool, tr_const!("Hide automatic wire and cable labels")),
            optional("labels", Kind::Object, tr_const!("Placed wire labels")),
            JUNCTION_POLICY,
            optional("color", Kind::Str, tr_const!("Wire colour, e.g. BU (empty = from the potential definition)")),
            optional("cross_section", Kind::Str, tr_const!("Cross section, e.g. 1.5 mm² (empty = from the potential definition)")),
            optional("wire_type", Kind::Str, tr_const!("Wire type")),
            CLASS,
            optional("cable", Kind::Str, tr_const!("Cable tag")),
            optional("core", Kind::Str, tr_const!("Cable core")),
            optional("bezier_offsets", Kind::Points, tr_const!("Two Bézier handle offsets from the wire ends in mm; empty to straighten")),
            optional("core_offset", Kind::Points, tr_const!("Offset of the core designation from its automatic place, one point [dx, dy] in mm (no point = automatic)")),
            optional("cable_offset", Kind::Points, tr_const!("Offset of the cable tag shown at the wire from its automatic place, one point [dx, dy] in mm (no point = automatic)")),
            optional("medium", Kind::Str, tr_const!("Hoses / pipes: medium (compressed_air, vacuum, hydraulic_oil, water, coolant, lubricant, gas, steam, product; empty = project default)")),
            optional("length", Kind::Num, tr_const!("Hoses / pipes: length in m")),
        ],
        run: |c, a| c.edit(|p| update_wire(p, a)),
    },
    CtxSpec {
        name: "add_text",
        help: tr_const!("Adds a text to a page"),
        params: &[
            PAGE,
            param("x", Kind::Num, tr_const!("X position in mm")),
            param("y", Kind::Num, tr_const!("Y position in mm (downwards)")),
            param("text", Kind::Str, tr_const!("Text; placeholders such as {page} or {prop:Name} are filled in when drawn")),
            optional("size", Kind::Num, tr_const!("Text height in mm (default 3.5)")),
            optional("angle", Kind::Num, tr_const!("Rotation in degrees, counter-clockwise (90 reads from bottom to top)")),
            optional("align", Kind::Str, tr_const!("Horizontal alignment: left, center or right")),
            optional("valign", Kind::Str, tr_const!("Which line the position is on: top (first), middle or bottom (last)")),
            optional("width", Kind::Num, tr_const!("Wrap width in mm (0: no wrapping)")),
            optional("width_factor", Kind::Num, tr_const!("Width of the letters to their usual width, 0.1 … 10 (0.8: narrow lettering; default 1)")),
            optional("bold", Kind::Bool, tr_const!("Bold")),
            optional("italic", Kind::Bool, tr_const!("Italic")),
            optional("underline", Kind::Bool, tr_const!("Underline")),
            optional("frame", Kind::Bool, tr_const!("Border around the text")),
            optional("background", Kind::Bool, tr_const!("Opaque background in the paper colour")),
            optional("link", Kind::Str, tr_const!("Hyperlink (URL)")),
            optional("path_function", Kind::Bool, tr_const!("Path function text: function text of the functions in its column that have none")),
            optional("languages", Kind::Str, crate::builtin::languages::TEXT_LANGUAGES),
            optional("rungs", Kind::Int, tr_const!("Ladder: how many rungs the text numbers from its position down (1 to 999), {rung} in the text is the number; cross references name the symbols to its right by the rung; 0: an ordinary text")),
            optional("rung_distance", Kind::Num, tr_const!("Distance between two rungs in mm (1 to 500, default 20)")),
            optional("first_rung", Kind::Int, tr_const!("The number of the first rung of the ladder (default 1)")),
            optional("rungs_after_page", Kind::Bool, tr_const!("The rung numbers start with the page name (page 20: 2001)")),
        ],
        run: |c, a| c.edit(|p| add_text(p, a)),
    },
    CtxSpec {
        name: "update_text",
        help: tr_const!("Changes a text (only the given properties)"),
        params: &[
            PAGE,
            param("id", Kind::Int, tr_const!("Id of the text")),
            optional("text", Kind::Str, tr_const!("Text; placeholders such as {page} or {prop:Name} are filled in when drawn")),
            optional("x", Kind::Num, tr_const!("X position in mm")),
            optional("y", Kind::Num, tr_const!("Y position in mm (downwards)")),
            optional("size", Kind::Num, tr_const!("Text height in mm (default 3.5)")),
            optional("angle", Kind::Num, tr_const!("Rotation in degrees, counter-clockwise (90 reads from bottom to top)")),
            optional("align", Kind::Str, tr_const!("Horizontal alignment: left, center or right")),
            optional("valign", Kind::Str, tr_const!("Which line the position is on: top (first), middle or bottom (last)")),
            optional("width", Kind::Num, tr_const!("Wrap width in mm (0: no wrapping)")),
            optional("width_factor", Kind::Num, tr_const!("Width of the letters to their usual width, 0.1 … 10 (0.8: narrow lettering; default 1)")),
            optional("bold", Kind::Bool, tr_const!("Bold")),
            optional("italic", Kind::Bool, tr_const!("Italic")),
            optional("underline", Kind::Bool, tr_const!("Underline")),
            optional("frame", Kind::Bool, tr_const!("Border around the text")),
            optional("background", Kind::Bool, tr_const!("Opaque background in the paper colour")),
            optional("link", Kind::Str, tr_const!("Hyperlink (URL)")),
            optional("path_function", Kind::Bool, tr_const!("Path function text: function text of the functions in its column that have none")),
            optional("languages", Kind::Str, crate::builtin::languages::TEXT_LANGUAGES),
            optional("rungs", Kind::Int, tr_const!("Ladder: how many rungs the text numbers from its position down (1 to 999), {rung} in the text is the number; cross references name the symbols to its right by the rung; 0: an ordinary text")),
            optional("rung_distance", Kind::Num, tr_const!("Distance between two rungs in mm (1 to 500, default 20)")),
            optional("first_rung", Kind::Int, tr_const!("The number of the first rung of the ladder (default 1)")),
            optional("rungs_after_page", Kind::Bool, tr_const!("The rung numbers start with the page name (page 20: 2001)")),
        ],
        run: |c, a| c.edit(|p| update_text(p, a)),
    },
    CtxSpec {
        name: "set_shape_arrows",
        help: tr_const!("Sets the arrow heads at the start and the end of a line, arc, polyline or open spline (only the given ends)"),
        params: &[
            PAGE,
            param("id", Kind::Int, tr_const!("Id of the shape")),
            optional("start", Kind::Str, tr_const!("Arrow at the start: none, open, closed or filled")),
            optional("end", Kind::Str, tr_const!("Arrow at the end: none, open, closed or filled")),
        ],
        run: |c, a| on_its_page!(c, a, set_shape_arrows),
    },
    CtxSpec {
        name: "set_shape_line_type",
        help: tr_const!("Sets the line type of a shape and the length of its pattern (only the given values)"),
        params: &[
            PAGE,
            param("id", Kind::Int, tr_const!("Id of the shape")),
            optional("line_type", Kind::Str, tr_const!("Name of the line type as list_line_types shows it; empty: the line type of the layer")),
            optional("pattern_length", Kind::Num, tr_const!("Length of one pattern in mm; 0: the length of the line type")),
        ],
        run: |c, a| on_its_page!(c, a, set_shape_line_type),
    },
    CtxSpec {
        name: "get_shape_segments",
        help: tr_const!("Lists the segment table of a shape: its points with their coordinates, the straight segments between them with length and angle, and the start and end angle of an arc or a sector"),
        params: &[PAGE, param("id", Kind::Int, tr_const!("Id of the shape"))],
        run: |c, a| {
            let i = page_index(c.project(), a.req("page"))?;
            let s = shape_of(&c.project().pages[i], a)?;
            Ok(segments_json(s))
        },
    },
    CtxSpec {
        name: "set_shape_point",
        help: tr_const!("Moves a point of the segment table of a shape: an end of a line or a point of a polyline alone; the centre moves the whole shape, a corner of a rectangle keeps the opposite corner, the arc ends of an arc set its radius and angles"),
        params: &[
            PAGE,
            param("id", Kind::Int, tr_const!("Id of the shape")),
            param("point", Kind::Int, tr_const!("Number of the point as get_shape_segments lists it, from 1")),
            param("x", Kind::Num, tr_const!("X position in mm")),
            param("y", Kind::Num, tr_const!("Y position in mm (downwards)")),
        ],
        run: |c, a| on_its_page!(c, a, set_shape_point),
    },
    CtxSpec {
        name: "set_shape_segment",
        help: tr_const!("Gives a straight segment of a line, polyline, polygon or spline a length and an angle (only the given values) by moving its end point"),
        params: &[
            PAGE,
            param("id", Kind::Int, tr_const!("Id of the shape")),
            param("segment", Kind::Int, tr_const!("Number of the segment as get_shape_segments lists it, from 1")),
            optional("length", Kind::Num, tr_const!("Length in mm on the page")),
            optional("angle", Kind::Num, tr_const!("Angle in degrees, counter-clockwise, 0 pointing right")),
        ],
        run: |c, a| on_its_page!(c, a, set_shape_segment),
    },
    CtxSpec {
        name: "set_arc_angles",
        help: tr_const!("Sets the start and the end angle of an arc or a sector (only the given ones); the centre, the radius and the direction stay"),
        params: &[
            PAGE,
            param("id", Kind::Int, tr_const!("Id of the shape")),
            optional("start", Kind::Num, tr_const!("Start angle in degrees, counter-clockwise, 0 pointing right")),
            optional("end", Kind::Num, tr_const!("End angle in degrees, counter-clockwise, 0 pointing right")),
        ],
        run: |c, a| on_its_page!(c, a, set_arc_angles),
    },
    CtxSpec {
        name: "insert_shape_point",
        help: tr_const!("Splits a segment of a polyline, polygon or spline at its middle with a new point"),
        params: &[
            PAGE,
            param("id", Kind::Int, tr_const!("Id of the shape")),
            param("segment", Kind::Int, tr_const!("Number of the segment as get_shape_segments lists it, from 1")),
        ],
        run: |c, a| on_its_page!(c, a, insert_shape_point),
    },
    CtxSpec {
        name: "remove_shape_point",
        help: tr_const!("Removes a point of a polyline, polygon or spline; two points of an open one and three of a closed one stay"),
        params: &[
            PAGE,
            param("id", Kind::Int, tr_const!("Id of the shape")),
            param("point", Kind::Int, tr_const!("Number of the point as get_shape_segments lists it, from 1")),
        ],
        run: |c, a| on_its_page!(c, a, remove_shape_point),
    },
    CtxSpec {
        name: "list_line_types",
        help: tr_const!("Lists the line types of the project: the built-in ones and those of its line-type table"),
        params: &[],
        run: |c, _| Ok(line_types_json(c.project())),
    },
    CtxSpec {
        name: "set_line_type",
        help: tr_const!("Adds a line type to the line-type table of the project, or changes the one of the name"),
        params: &[
            param("name", Kind::Str, tr_const!("Name of the line type")),
            optional("pattern", Kind::Str, tr_const!("One pattern in mm, separated by spaces: above 0 a stroke, below 0 a gap, 0 a dot, e.g. 6 -1.2 0.4 -1.2")),
            optional("length", Kind::Num, tr_const!("Length in mm one pattern is drawn at; 0: the sum of the pattern")),
            optional("color_index", Kind::Int, tr_const!("AutoCAD colour index (1 to 255) of the lines without a colour of their own; 0: none")),
            optional("projection", Kind::Str, tr_const!("How the pattern lies on an outline: segment (anew at every corner) or continuous")),
        ],
        run: |c, a| c.edit(|p| set_line_type(p, a)),
    },
    CtxSpec {
        name: "rename_line_type",
        help: tr_const!("Renames a line type of the line-type table; the shapes, layers, page templates, macros and revision styles that use it keep it"),
        params: &[param("line_type", Kind::Str, tr_const!("Name of the line type")), param("name", Kind::Str, tr_const!("New name"))],
        run: |c, a| {
            c.edit(|p| {
                graphics::rename_line_type(p, a.req("line_type"), a.req("name"))?;
                Ok(line_types_json(p))
            })
        },
    },
    CtxSpec {
        name: "remove_line_type",
        help: tr_const!("Removes a line type from the line-type table; its shapes and layers keep the look older versions draw"),
        params: &[param("name", Kind::Str, tr_const!("Name of the line type"))],
        run: |c, a| {
            c.edit(|p| {
                let users = graphics::remove_line_type(p, a.req("name"))?;
                let mut out = line_types_json(p);
                out["users"] = json!(users);
                Ok(out)
            })
        },
    },
    CtxSpec {
        name: "set_layer_line_type",
        help: tr_const!("Sets the line type of a layer"),
        params: &[
            param("layer", Kind::Str, tr_const!("Layer name")),
            param("line_type", Kind::Str, tr_const!("Name of the line type as list_line_types shows it")),
        ],
        run: |c, a| c.edit(|p| set_layer_line_type(p, a)),
    },
    CtxSpec {
        name: "add_shape",
        help: tr_const!("Draws a shape on a page: a line, rectangle, circle, ellipse, arc, sector, polyline or polygon; returns the shape with its id"),
        params: &[
            PAGE,
            param("kind", Kind::Str, tr_const!("Kind of shape: line, rectangle, circle, ellipse, arc, sector, polyline or polygon")),
            param("points", Kind::Points, SHAPE_POINTS),
            SHAPE_RADIUS,
            SHAPE_SWEEP,
            SHAPE_ANGLE,
            SHAPE_SPLINE,
            SHAPE_LINE_TYPE,
            SHAPE_WIDTH,
            SHAPE_COLOR,
            SHAPE_FILL,
            SHAPE_FILL_COLOR,
            SHAPE_OUTLINE,
            SHAPE_LAYER,
        ],
        run: |c, a| on_its_page!(c, a, add_shape),
    },
    CtxSpec {
        name: "update_shape",
        help: tr_const!("Changes the points and the pen of a shape (only the given properties); the kind stays"),
        params: &[
            PAGE,
            param("id", Kind::Int, tr_const!("Item id")),
            optional("points", Kind::Points, SHAPE_POINTS),
            SHAPE_RADIUS,
            SHAPE_SWEEP,
            SHAPE_ANGLE,
            SHAPE_SPLINE,
            SHAPE_LINE_TYPE,
            SHAPE_WIDTH,
            SHAPE_COLOR,
            SHAPE_FILL,
            SHAPE_FILL_COLOR,
            SHAPE_OUTLINE,
            SHAPE_LAYER,
        ],
        run: |c, a| on_its_page!(c, a, update_shape),
    },
    CtxSpec {
        name: "list_dimensions",
        help: tr_const!("Lists the dimensions drawn on a page with what they measure and show"),
        params: &[PAGE],
        run: |c, a| dimensions::list(c.project(), a),
    },
    CtxSpec {
        name: "add_dimension",
        help: tr_const!("Draws a dimension on a page: a distance between two points, a chain of distances between more points, a radius, a diameter or an angle; returns the dimensions with their ids"),
        params: &[
            PAGE,
            optional("kind", Kind::Str, tr_const!("What is measured: aligned (the default), horizontal, vertical, radius, diameter or angle")),
            param("points", Kind::Points, tr_const!("Points [x, y] in mm: two or more of a distance; the centre and a point on the circle; the corner of an angle and a point on each leg")),
            optional("chain", Kind::Str, tr_const!("How more than two points are measured: continued (each from the one before, in one line; the default) or baseline (each from the first, line above line)")),
            dimensions::OFFSET,
            optional("spacing", Kind::Num, tr_const!("Distance between the lines of a baseline chain in mm, by default the setting project.dimension_spacing, else 7")),
            dimensions::TEXT,
            dimensions::PREFIX,
            dimensions::SUFFIX,
            dimensions::END,
            dimensions::SCALE,
            dimensions::DECIMALS,
            dimensions::UNIT,
            dimensions::LAYER,
        ],
        run: |c, a| {
            let f = dimensions::add;
            on_its_page!(c, a, f)
        },
    },
    CtxSpec {
        name: "update_dimension",
        help: tr_const!("Changes a dimension drawn on a page (only the given properties)"),
        params: &[
            PAGE,
            param("id", Kind::Int, tr_const!("Item id")),
            optional("kind", Kind::Str, tr_const!("Another direction of a distance (aligned, horizontal, vertical), or radius or diameter of a circle")),
            optional("points", Kind::Points, tr_const!("The points of the dimension as in add_dimension, all of them")),
            dimensions::OFFSET,
            dimensions::TEXT,
            dimensions::PREFIX,
            dimensions::SUFFIX,
            dimensions::END,
            dimensions::SCALE,
            dimensions::DECIMALS,
            dimensions::UNIT,
            dimensions::LAYER,
        ],
        run: |c, a| {
            let f = dimensions::update;
            on_its_page!(c, a, f)
        },
    },
    CtxSpec {
        name: "move_layer",
        help: tr_const!("Moves a layer before another layer; the order is the one of the layer list"),
        params: &[
            param("layer", Kind::Str, tr_const!("Layer name")),
            optional("before", Kind::Str, tr_const!("Layer to put it before; without it: at the end")),
        ],
        run: |c, a| {
            c.edit(|prj| {
                graphics::move_layer(prj, a.req("layer"), a.str("before"))?;
                Ok(layers_json(prj))
            })
        },
    },
    CtxSpec {
        name: "move_symbol",
        help: tr_const!("Moves a symbol of the project library before another symbol of its library in the Insert center; only sort keys change"),
        params: &[
            param("symbol", Kind::Str, tr_const!("Key of a project symbol (list_symbols)")),
            optional("before", Kind::Str, tr_const!("Symbol to put it before; without it: at the end of its library")),
        ],
        run: |c, a| {
            c.edit(|prj| {
                prj.symbols.move_symbol(a.req("symbol"), a.str("before"))?;
                let library = prj.symbols.iter().find(|s| s.key == a.req("symbol")).map(|s| s.library.clone()).unwrap_or_default();
                let order: Vec<&str> = prj.symbols.library_order(&library).into_iter().map(|i| prj.symbols[i].key.as_str()).collect();
                Ok(json!({ "library": library, "symbols": order }))
            })
        },
    },
    CtxSpec {
        name: "rename_layer",
        help: tr_const!("Renames a layer together with the layer of its items"),
        params: &[param("layer", Kind::Str, tr_const!("Layer name")), param("name", Kind::Str, tr_const!("New name"))],
        run: |c, a| {
            c.edit(|prj| {
                let (old, new) = (a.req("layer"), a.req("name"));
                if let Some(problem) = graphics::layer_problem(prj, old) {
                    return Err(problem);
                }
                if let Some(problem) = graphics::layer_rename_problem(&graphics::layer_names(prj), old, new) {
                    return Err(tr(problem).to_string());
                }
                graphics::rename_layer(prj, old, new);
                Ok(layers_json(prj))
            })
        },
    },
    CtxSpec {
        name: "remove_layer",
        help: tr_const!("Removes a layer; its items move to the default layer"),
        params: &[param("layer", Kind::Str, tr_const!("Layer name"))],
        run: |c, a| {
            c.edit(|prj| {
                if let Some(problem) = graphics::layer_problem(prj, a.req("layer")) {
                    return Err(problem);
                }
                graphics::remove_layer(prj, a.req("layer"));
                Ok(layers_json(prj))
            })
        },
    },
    CtxSpec {
        name: "move_items",
        help: tr_const!("Moves symbols, wires and texts; connected wire ends follow"),
        params: &[
            PAGE,
            param("ids", Kind::Ids, tr_const!("Item ids")),
            param("dx", Kind::Num, tr_const!("Distance in X (mm)")),
            param("dy", Kind::Num, tr_const!("Distance in Y (mm)")),
            optional("keep_connections", Kind::Bool, tr_const!("Keep the connections (default): attached wires stretch, moved wires stay on the connection points and wires they end at; false leaves them")),
            optional("keep_tags", Kind::Bool, tr_const!("Functions with an adopted tag keep it instead of adopting that of their new neighbour")),
        ],
        run: |c, a| on_its_page!(c, a, move_items),
    },
    CtxSpec {
        name: "move_wire_end",
        help: tr_const!("Moves one end of a wire: it leaves what it is connected to and connects to what it meets; the wire stays square"),
        params: &[
            PAGE,
            param("id", Kind::Int, tr_const!("Item id")),
            param("end", Kind::Str, tr_const!("The end: from or to")),
            param("x", Kind::Num, tr_const!("X position in mm")),
            param("y", Kind::Num, tr_const!("Y position in mm (downwards)")),
        ],
        run: |c, a| on_its_page!(c, a, move_wire_end),
    },
    CtxSpec {
        name: "align_items",
        help: tr_const!("Aligns symbols, texts and graphics to a common edge or centre; connected wire ends follow"),
        params: &[
            PAGE,
            param("ids", Kind::Ids, tr_const!("Item ids")),
            param("align", Kind::Str, tr_const!("left, center, right, top, middle or bottom")),
        ],
        run: |c, a| on_its_page!(c, a, align_items),
    },
    CtxSpec {
        name: "distribute_items",
        help: tr_const!("Distributes symbols, texts and graphics evenly between the first and the last one"),
        params: &[PAGE, param("ids", Kind::Ids, tr_const!("Item ids")), optional("vertical", Kind::Bool, tr_const!("Distribute vertically (default horizontally)"))],
        run: |c, a| on_its_page!(c, a, distribute_items),
    },
    CtxSpec {
        name: "list_interruption_points",
        help: tr_const!("Lists the interruption points by name in their order, each with its page, its reference, whether it is the source of a star and the points it refers to; a name without a counterpart has one point"),
        params: &[optional("name", Kind::Str, tr_const!("Only the points of this name"))],
        run: |c, a| list_interruption_points(c.project(), a),
    },
    CtxSpec {
        name: "sort_interruption_points",
        help: tr_const!("Puts the interruption points of a name in the order given, which decides the pairs, the source of a star and the chain; points left out follow in schematic order"),
        params: &[
            param("ids", Kind::Ids, tr_const!("Ids of interruption points")),
            optional("schematic", Kind::Bool, tr_const!("Take the order by hand of their name away: schematic order again")),
        ],
        run: |c, a| c.edit(|p| sort_interruption_points(p, a)),
    },
    CtxSpec {
        name: "place_interruption_texts",
        help: tr_const!("Places the name and the cross reference of interruption points on a side of the arrow, or by hand at an offset from the insertion point"),
        params: &[
            PAGE,
            param("ids", Kind::Ids, tr_const!("Ids of interruption points")),
            optional("side", Kind::Str, tr_const!("auto, above, below, left or right; drops the texts placed by hand")),
            optional("label_x", Kind::Num, tr_const!("Name placed by hand: X offset from the insertion point in mm")),
            optional("label_y", Kind::Num, tr_const!("Name placed by hand: Y offset from the insertion point in mm")),
            optional("xref_x", Kind::Num, tr_const!("Cross reference placed by hand: X offset from the insertion point in mm")),
            optional("xref_y", Kind::Num, tr_const!("Cross reference placed by hand: Y offset from the insertion point in mm")),
            optional("label_angle", Kind::Num, tr_const!("Name: rotation in degrees counter-clockwise (90 reads from bottom to top); without offsets, 90 or 270 on a vertical point lays it along the conductor, another angle turns it about its anchor")),
            optional("xref_angle", Kind::Num, tr_const!("Cross reference: rotation in degrees counter-clockwise (90 reads from bottom to top); without offsets, 90 or 270 on a vertical point lays it along the conductor, another angle turns it about its anchor")),
            optional("along", Kind::Bool, tr_const!("true: turn both texts along the conductor of a vertical point (needs side auto, drops texts placed by hand); false: horizontal again")),
        ],
        run: |c, a| c.edit(|p| place_interruption_texts(p, a)),
    },
    CtxSpec {
        name: "set_interruption_direction",
        help: tr_const!("Makes interruption points incoming or outgoing: the arrow of the shipped symbol and the cross references in a chain follow; name, wires and connection point stay"),
        params: &[
            PAGE,
            param("ids", Kind::Ids, tr_const!("Ids of interruption points")),
            param("direction", Kind::Str, tr_const!("incoming, outgoing, or arrow: without a type, as the arrow points")),
        ],
        run: |c, a| c.edit(|p| set_interruption_direction(p, a)),
    },
    CtxSpec {
        name: "set_star_source",
        help: tr_const!("Makes interruption points the source of a star or not: all other points of the name refer to the source and it to them, whatever set_cross_references says for the project"),
        params: &[PAGE, param("ids", Kind::Ids, tr_const!("Ids of interruption points")), param("source", Kind::Bool, tr_const!("true: source of a star, false: a point as the others"))],
        run: |c, a| c.edit(|p| set_star_source(p, a)),
    },
    CtxSpec {
        name: "rename_interruption_points",
        help: tr_const!("Gives interruption points one name in one step; points with the same name are connected"),
        params: &[PAGE, param("ids", Kind::Ids, tr_const!("Ids of interruption points")), param("name", Kind::Str, tr_const!("New name"))],
        run: |c, a| c.edit(|p| rename_interruption_points(p, a)),
    },
    CtxSpec {
        name: "copy_items",
        help: tr_const!("Copies items several times at a fixed distance with the data of their devices (parts, cables, terminal strips, PLC cards); devices get the tags that tags says, terminals new numbers"),
        params: &[
            PAGE,
            param("ids", Kind::Ids, tr_const!("Item ids")),
            optional("count", Kind::Int, tr_const!("Number of copies (default 1)")),
            param("dx", Kind::Num, tr_const!("Distance in X (mm)")),
            param("dy", Kind::Num, tr_const!("Distance in Y (mm)")),
            optional("to_page", Kind::Str, tr_const!("Page the copies go to (default: the same page)")),
            optional_values("tags", tr_const!("Devices the project has already, by default as device_tags has it in paste: new (the copies are devices with tags of their own), keep (the copied functions join the device of the same tag) or later (devices of their own with a tag such as -K1? for renumber_devices with only_open)"), &ops::PasteTags::KEYS),
        ],
        run: |c, a| c.edit(|p| copy_items(p, a)),
    },
    CtxSpec {
        name: "move_circuit_section",
        help: tr_const!("Moves a section of a page to another page with its connections kept: each wire cut gets an interruption point of the same new number on both pages"),
        params: &[
            PAGE,
            param("ids", Kind::Ids, tr_const!("Item ids")),
            param("to_page", Kind::Str, tr_const!("Page the section goes to")),
            param("x", Kind::Num, tr_const!("X position in mm")),
            param("y", Kind::Num, tr_const!("Y position in mm (downwards)")),
            optional("prefix", Kind::Str, tr_const!("Put in front of the numbers of the interruption points")),
        ],
        run: |c, a| c.edit(|p| move_circuit_section(p, a)),
    },
    CtxSpec {
        name: "delete_items",
        help: tr_const!("Deletes symbols, wires, texts and shapes"),
        params: &[PAGE, param("ids", Kind::Ids, tr_const!("Item ids"))],
        run: |c, a| c.edit(|p| delete_items(p, a)),
    },
    CtxSpec {
        name: "bring_to_front",
        help: tr_const!("Brings symbols, texts, pictures and shapes to the front of the others of their kind"),
        params: &[PAGE, param("ids", Kind::Ids, tr_const!("Item ids"))],
        run: |c, a| c.edit(|p| restack(p, a, Order::Front)),
    },
    CtxSpec {
        name: "send_to_back",
        help: tr_const!("Sends symbols, texts, pictures and shapes to the back of the others of their kind"),
        params: &[PAGE, param("ids", Kind::Ids, tr_const!("Item ids"))],
        run: |c, a| c.edit(|p| restack(p, a, Order::Back)),
    },
    CtxSpec {
        name: "bring_forward",
        help: tr_const!("Moves symbols, texts, pictures and shapes over the next one of their kind that overlaps them"),
        params: &[PAGE, param("ids", Kind::Ids, tr_const!("Item ids"))],
        run: |c, a| c.edit(|p| restack(p, a, Order::Forward)),
    },
    CtxSpec {
        name: "send_backward",
        help: tr_const!("Moves symbols, texts, pictures and shapes under the next one of their kind that overlaps them"),
        params: &[PAGE, param("ids", Kind::Ids, tr_const!("Item ids"))],
        run: |c, a| c.edit(|p| restack(p, a, Order::Backward)),
    },
    CtxSpec {
        name: "route",
        help: tr_const!("Connects two connection points with wires routed around symbols and other wires"),
        params: &[
            PAGE,
            param("from", Kind::Str, tr_const!("Connection point TAG:PIN, e.g. -K1:A1")),
            param("to", Kind::Str, tr_const!("Connection point TAG:PIN, e.g. -K1:A1")),
            JUNCTION_POLICY,
        ],
        run: |c, a| c.edit(|p| route(p, a)),
    },
    CtxSpec {
        name: "autoconnect",
        help: tr_const!("Draws wires between free connection points of symbols that face each other, and to the free arms of T-junctions and corners"),
        params: &[PAGE, optional("ids", Kind::Ids, tr_const!("Ids of symbols and connection symbols (default: all symbols of the page)"))],
        run: |c, a| c.edit(|p| autoconnect(p, a)),
    },
    CtxSpec {
        name: "preview_core_labels",
        help: tr_const!("Previews page-local cable core label alignment without changing the project"),
        params: &[PAGE, param("id", Kind::Int, tr_const!("Cable definition id")), optional("before", Kind::Bool, tr_const!("Above or left of the definition line (default: true)")), optional("gap", Kind::Num, tr_const!("Clearance in mm, from 0.5 to 10 (default: 0.8)"))],
        run: |c, a| preview_core_labels(c.project(), a),
    },
    CtxSpec {
        name: "align_core_labels",
        help: tr_const!("Aligns core labels only when the preview has no placement conflicts; replaces manual core label positions"),
        params: &[PAGE, param("id", Kind::Int, tr_const!("Cable definition id")), optional("before", Kind::Bool, tr_const!("Above or left of the definition line (default: true)")), optional("gap", Kind::Num, tr_const!("Clearance in mm, from 0.5 to 10 (default: 0.8)"))],
        run: |c, a| c.edit(|p| align_core_labels(p, a)),
    },
    CtxSpec {
        name: "list_text_fields",
        help: tr_const!("Lists the texts of the symbols, wires and cable definition lines of a page as text mode shows them, empty ones too: the field name, its text, its area in mm and its settings"),
        params: &[PAGE, optional("id", Kind::Int, tr_const!("Only the texts of this symbol, wire or cable definition line"))],
        run: |c, a| list_text_fields(c.project(), a),
    },
    CtxSpec {
        name: "move_text",
        help: tr_const!("Moves a text of a symbol, wire or cable definition line by an offset in mm, as dragging it in text mode does"),
        params: &[PAGE, TEXT_OWNER, TEXT_FIELD, optional("dx", Kind::Num, tr_const!("Offset to the right in mm")), optional("dy", Kind::Num, tr_const!("Offset downwards in mm"))],
        run: |c, a| on_its_page!(c, a, move_text),
    },
    CtxSpec {
        name: "format_text",
        help: tr_const!("Sets the text height, bold, italic, alignment, angle, layer or box width of a text of a symbol or wire, as far as the text keeps them"),
        params: &[
            PAGE,
            TEXT_OWNER,
            TEXT_FIELD,
            optional("size", Kind::Num, tr_const!("Text height in mm, 0.5 to 100")),
            optional("bold", Kind::Bool, tr_const!("Bold letters")),
            optional("italic", Kind::Bool, tr_const!("Italic letters")),
            optional("align", Kind::Str, tr_const!("Alignment: left, center or right")),
            optional("angle", Kind::Num, tr_const!("Angle in degrees, counter-clockwise")),
            optional("layer", Kind::Str, tr_const!("Layer name, as listed (empty: the default layer)")),
            optional("box_width", Kind::Num, tr_const!("Width of the text box in mm, the text wraps at it (0: as wide as the text)")),
        ],
        run: |c, a| on_its_page!(c, a, format_text),
    },
    CtxSpec {
        name: "reset_text",
        help: tr_const!("Takes a text of a symbol, wire or cable definition line back to its automatic place and settings; without a field only the places of the tag, the label or name, the cross reference and the texts of the graphics of a symbol"),
        params: &[PAGE, TEXT_OWNER, optional("field", Kind::Str, tr_const!("Text field as list_text_fields names it; without it the places of the tag, label and cross reference of the symbol"))],
        run: |c, a| on_its_page!(c, a, reset_text),
    },
    CtxSpec {
        name: "copy_text_settings",
        help: tr_const!("Gives symbols of the same kind the places and settings of all texts of one symbol, as Apply to selection in text mode does"),
        params: &[PAGE, param("id", Kind::Int, tr_const!("Id of the symbol whose texts are the example")), param("ids", Kind::Ids, tr_const!("Ids of the symbols that take its settings"))],
        run: |c, a| on_its_page!(c, a, copy_text_settings),
    },
    CtxSpec {
        name: "preview_cable_definition",
        help: tr_const!("Previews crossed wires and free cable cores without changing assignments"),
        params: &[PAGE, param("points", Kind::Points, tr_const!("Start and end point of the line")), optional("cable", Kind::Str, tr_const!("Cable tag, e.g. -W1"))],
        run: |c, a| preview_cable_definition(c.project(), a),
    },
    CtxSpec {
        name: "apply_cable_definition",
        help: tr_const!("Assigns crossed wires only when enough cores are free and no existing assignment conflicts"),
        params: &[PAGE, param("id", Kind::Int, tr_const!("Object id"))],
        run: |c, a| c.edit(|p| apply_cable_definition(p, a)),
    },
    CtxSpec {
        name: "add_cable_definition",
        help: tr_const!("Draws a cable definition line; the wires it crosses become cores of the cable (a new cable when none is given or the tag is not one of a cable yet)"),
        params: &[
            PAGE,
            param("points", Kind::Points, tr_const!("Start and end point of the line")),
            optional("cable", Kind::Str, tr_const!("Cable tag, e.g. -W1")),
        ],
        run: |c, a| c.edit(|p| add_cable_definition(p, a)),
    },
    CtxSpec {
        name: "update_cable_definition",
        help: tr_const!("Changes a cable definition line: its ends (the wires it crosses then take free cores as when it is drawn, those it no longer crosses keep theirs) and the properties of the cable shown at it"),
        params: &[
            PAGE,
            param("id", Kind::Int, tr_const!("Cable definition id")),
            optional("points", Kind::Points, tr_const!("Start and end point of the line")),
            optional("shown", Kind::List, tr_const!("Keys of the properties of the cable and its part shown at the line, in order; as a rule cable.tag, cable.type and cable.size, an empty list shows none")),
            optional("shield", Kind::Bool, tr_const!("Draw the shield of the cable at the line")),
            optional("shield_dx", Kind::Num, tr_const!("How far right of the middle of the line the shield is drawn, in mm")),
            optional("shield_dy", Kind::Num, tr_const!("How far below the middle of the line the shield is drawn, in mm")),
        ],
        run: |c, a| c.edit(|p| update_cable_definition(p, a)),
    },
    CtxSpec {
        name: "add_connection_definition",
        help: tr_const!("Places a connection definition point on a wire; the connection takes its number, colour, cross-section and connection class"),
        params: &[
            PAGE,
            param("x", Kind::Num, tr_const!("X position in mm")),
            param("y", Kind::Num, tr_const!("Y position in mm (downwards)")),
            optional("number", Kind::Str, tr_const!("Wire number")),
            optional("color", Kind::Str, tr_const!("Wire colour, e.g. BU")),
            optional("cross_section", Kind::Str, tr_const!("Cross-section, e.g. 1.5 mm²")),
            CLASS,
            LINE_LAYER,
            WIRE_TYPE,
            WIRE_PART,
            WIRE_LENGTH,
            CORE_PAIR,
            WIRE_GROUP,
            NUMBER_ONLY,
            optional("description", Kind::Str, tr_const!("Description")),
        ],
        run: |c, a| c.edit(|p| add_connection_definition(p, a)),
    },
    CtxSpec {
        name: "place_definition_point",
        help: tr_const!("Places a connection definition point on a wire by its id and the share of its length from its start; the connection takes its number, colour, cross-section and connection class"),
        params: &[
            PAGE,
            param("line", Kind::Int, tr_const!("Id of the wire")),
            optional("t", Kind::Num, tr_const!("Share of the wire's length from its start, 0 to 1")),
            optional("from", Kind::Str, tr_const!("With line 0: the connection point the connection starts from, <symbol id>:<pin index>")),
            optional("to", Kind::Str, tr_const!("With line 0: the connection point the connection leads to, <symbol id>:<pin index>")),
            optional("number", Kind::Str, tr_const!("Wire number")),
            optional("color", Kind::Str, tr_const!("Wire colour, e.g. BU")),
            optional("cross_section", Kind::Str, tr_const!("Cross-section, e.g. 1.5 mm²")),
            CLASS,
            LINE_LAYER,
            WIRE_TYPE,
            WIRE_PART,
            WIRE_LENGTH,
            CORE_PAIR,
            WIRE_GROUP,
            NUMBER_ONLY,
            optional("description", Kind::Str, tr_const!("Description")),
        ],
        run: |c, a| c.edit(|p| place_definition_point(p, a)),
    },
    CtxSpec {
        name: "place_definition_points",
        help: tr_const!("Places a connection definition point on every wire a line crosses, in order from its start; their connections take the colour, cross-section and connection class given"),
        params: &[
            PAGE,
            param("points", Kind::Points, tr_const!("Start and end point of the line")),
            optional("color", Kind::Str, tr_const!("Wire colour, e.g. BU")),
            optional("cross_section", Kind::Str, tr_const!("Cross-section, e.g. 1.5 mm²")),
            CLASS,
            LINE_LAYER,
            WIRE_TYPE,
            WIRE_PART,
            WIRE_LENGTH,
            CORE_PAIR,
            WIRE_GROUP,
            NUMBER_ONLY,
            optional("description", Kind::Str, tr_const!("Description")),
        ],
        run: |c, a| c.edit(|p| place_definition_points(p, a)),
    },
    CtxSpec {
        name: "update_definition_points",
        help: tr_const!("Changes the values given of connection definition points; their connections take them"),
        params: &[
            PAGE,
            param("ids", Kind::Ids, tr_const!("Ids of the connection definition points")),
            optional("number", Kind::Str, tr_const!("Wire number")),
            optional("color", Kind::Str, tr_const!("Wire colour, e.g. BU")),
            optional("cross_section", Kind::Str, tr_const!("Cross-section, e.g. 1.5 mm²")),
            CLASS,
            LINE_LAYER,
            WIRE_TYPE,
            WIRE_PART,
            WIRE_LENGTH,
            CORE_PAIR,
            WIRE_GROUP,
            NUMBER_ONLY,
            optional("description", Kind::Str, tr_const!("Description")),
        ],
        run: |c, a| c.edit(|p| update_definition_points(p, a)),
    },
    CtxSpec {
        name: "update_connections",
        help: tr_const!("Changes the values given of connections, each named by one of its wires (an unplaced one by the id of its connection definition point), as the Connections pane does: on their connection definition points, placing one where a connection has none; an empty value is taken off again"),
        params: &[
            param("wires", Kind::Ids, tr_const!("Ids of wires, one of each connection")),
            optional("number", Kind::Str, tr_const!("Wire number, for one connection")),
            optional("color", Kind::Str, tr_const!("Wire colour, e.g. BU")),
            optional("cross_section", Kind::Str, tr_const!("Cross-section, e.g. 1.5 mm²")),
            CLASS,
            WIRE_TYPE,
            WIRE_PART,
            WIRE_LENGTH,
            WIRE_GROUP,
            LINE_LAYER,
            CORE_PAIR,
            optional("description", Kind::Str, tr_const!("Description")),
        ],
        run: |c, a| c.edit(|p| update_connections(p, a)),
    },
    CtxSpec {
        name: "add_unplaced_connection",
        help: tr_const!("Makes a connection between two connection points without drawing it: it is in the lists and reports, and the connection drawn between them later takes its values"),
        params: &[
            param("from", Kind::Str, tr_const!("Connection point, e.g. -K1:A1")),
            param("to", Kind::Str, tr_const!("Connection point, e.g. -X1:3")),
            optional("number", Kind::Str, tr_const!("Wire number")),
            optional("color", Kind::Str, tr_const!("Wire colour, e.g. BU")),
            optional("cross_section", Kind::Str, tr_const!("Cross-section, e.g. 1.5 mm²")),
            CLASS,
            WIRE_TYPE,
            WIRE_PART,
            WIRE_LENGTH,
            WIRE_GROUP,
            LINE_LAYER,
            CORE_PAIR,
            optional("description", Kind::Str, tr_const!("Description")),
        ],
        run: |c, a| c.edit(|p| add_unplaced_connection(p, a)),
    },
    CtxSpec {
        name: "delete_unplaced_connection",
        help: tr_const!("Deletes an unplaced connection by the id of its connection definition point"),
        params: &[param("id", Kind::Int, tr_const!("Id of the connection definition point"))],
        run: |c, a| c.edit(|p| delete_unplaced_connection(p, a)),
    },
    CtxSpec {
        name: "place_connection",
        help: tr_const!("Places a connection definition point with what is set on a connection on a wire, whose connection takes it, as Place in the Connections pane does: an unplaced connection is drawn then; a drawn one keeps its number and length to itself"),
        params: &[
            param("connection", Kind::Int, tr_const!("Id of a wire of the connection, or of the connection definition point of an unplaced one")),
            PAGE,
            param("line", Kind::Int, tr_const!("Id of the wire")),
            optional("t", Kind::Num, tr_const!("Share of the wire's length from its start, 0 to 1 (default: its middle)")),
        ],
        run: |c, a| c.edit(|p| place_connection(p, a)),
    },
    CtxSpec {
        name: "unplace_connection",
        help: tr_const!("Deletes the drawing of the connection of a wire: it stays as an unplaced connection between its two connection points, with its values"),
        params: &[param("wire", Kind::Int, tr_const!("Id of the wire"))],
        run: |c, a| c.edit(|p| unplace_connection(p, a)),
    },
    CtxSpec {
        name: "merge_definition_points",
        help: tr_const!("Joins the connection definition points of a connection in the one that counts first: it takes the values only the others give, so that the connection keeps its values, and the others are deleted. A point with data of its own wire (a cable core, a length on a shared net) stays, points on released pages too"),
        params: &[
            optional("wires", Kind::Ids, tr_const!("Ids of wires, one of each connection (default: every connection)")),
            optional("dry_run", Kind::Bool, tr_const!("Only list the points, change nothing")),
        ],
        run: merge_definition_points,
    },
    CtxSpec {
        name: "set_wiring_order",
        help: tr_const!("Sets how a net of three or more connection points is wired: one after the other in the order given, or all from the first; it is kept at a connection definition point on the net; targets drawn with connection symbols win, a net with them is refused"),
        params: &[
            param("wire", Kind::Int, tr_const!("Id of a wire of the net")),
            optional("points", Kind::List, tr_const!("Connection points in their order, e.g. [\"-X1:1\", \"-K1:A1\"] (or <symbol id>:<pin index> where several share a designation); those left out follow as drawn (empty: wired as drawn again)")),
            optional("star", Kind::Bool, tr_const!("Every other connection point is wired to the first one")),
        ],
        run: |c, a| c.edit(|p| set_wiring_order(p, a)),
    },
    CtxSpec {
        name: "add_t_junction",
        help: tr_const!("Places a directed T-junction where three wires meet: it names the device the two wires of the connection start from (the source) and the order of their targets, instead of the schematic order"),
        params: &[
            PAGE,
            param("x", Kind::Num, tr_const!("X position in mm")),
            param("y", Kind::Num, tr_const!("Y position in mm (downwards)")),
            optional("direction", Kind::Str, tr_const!("Direction of the stem: left, right, up or down (default: from the wires there)")),
            VARIANT,
            DOT,
            AUTOCONNECT,
            REPLACE,
        ],
        run: |c, a| c.edit(|p| add_t_junction(p, a)),
    },
    CtxSpec {
        name: "add_corner",
        help: tr_const!("Places a corner: two wires meet there at a right angle, and connection points facing its arms are wired to it"),
        params: &[
            PAGE,
            param("x", Kind::Num, tr_const!("X position in mm")),
            param("y", Kind::Num, tr_const!("Y position in mm (downwards)")),
            ARMS,
            AUTOCONNECT,
            REPLACE,
        ],
        run: |c, a| c.edit(|p| add_corner(p, a)),
    },
    CtxSpec {
        name: "add_crossing",
        help: tr_const!("Places a directed crossing where two wires cross: it connects them, and each end of its line is wired straight on first and to one arm across second"),
        params: &[
            PAGE,
            param("x", Kind::Num, tr_const!("X position in mm")),
            param("y", Kind::Num, tr_const!("Y position in mm (downwards)")),
            LINE,
            optional("variant", Kind::Int, tr_const!("1: the upper / left end of the line goes across to the right / lower arm · 2: to the left / upper arm (default 2)")),
            DOT,
            AUTOCONNECT,
            REPLACE,
        ],
        run: |c, a| c.edit(|p| add_crossing(p, a)),
    },
    CtxSpec {
        name: "add_bridge",
        help: tr_const!("Places a bridge where four wires meet: the connection comes in at one side and goes to the three others, the opposite side first, then the left / upper, then the right / lower"),
        params: &[
            PAGE,
            param("x", Kind::Num, tr_const!("X position in mm")),
            param("y", Kind::Num, tr_const!("Y position in mm (downwards)")),
            optional("direction", Kind::Str, tr_const!("Side the connection comes from: left, right, up or down (default up)")),
            DOT,
            AUTOCONNECT,
            REPLACE,
        ],
        run: |c, a| c.edit(|p| add_bridge(p, a)),
    },
    CtxSpec {
        name: "add_break_point",
        help: tr_const!("Places a break point: automatic connections do not run across it, and a connection drawn through it is removed up to the next connection point or branch on both sides"),
        params: &[
            PAGE,
            param("x", Kind::Num, tr_const!("X position in mm")),
            param("y", Kind::Num, tr_const!("Y position in mm (downwards)")),
        ],
        run: |c, a| on_its_page!(c, a, add_break_point),
    },
    CtxSpec {
        name: "update_connection_symbol",
        help: tr_const!("Changes a T-junction (direction, variant, representation), a corner (arms), a crossing (line, variant, representation) or a bridge (direction, representation)"),
        params: &[
            PAGE,
            param("id", Kind::Int, tr_const!("Item id")),
            optional("direction", Kind::Str, tr_const!("T-junction: direction of the stem; bridge: side the connection comes from (left, right, up or down)")),
            VARIANT,
            DOT,
            ARMS,
            LINE,
        ],
        run: |c, a| c.edit(|p| update_connection_symbol(p, a)),
    },
    CtxSpec {
        name: "list_connection_symbols",
        help: tr_const!("Lists the T-junctions, corners, crossings and bridges with their routing and the wires of their connection"),
        params: &[optional("page", Kind::Str, tr_const!("Page name (default: all pages)"))],
        run: |c, a| list_connection_symbols(c.project(), a),
    },
];

const POINT: Param = param("point", Kind::Str, tr_const!("Connection point: its designation, or #id for its stable id"));

const ARMS: Param = optional("arms", Kind::Str, tr_const!("The two arms of a corner, vertical and horizontal, e.g. down left (default: from the wires there, else down right)"));

const REPLACE: Param = optional("replace", Kind::Bool, tr_const!("Take the place of the connection symbol at this point, if there is one that differs and every wire there fits (default: refused)"));
const AUTOCONNECT: Param = optional("autoconnect", Kind::Bool, tr_const!("Draw wires to the connection points facing its free arms"));

const LINE: Param = optional("line", Kind::Str, tr_const!("The straight line of a crossing: vertical or horizontal (default vertical)"));

const VARIANT: Param = optional(
    "variant",
    Kind::Int,
    tr_const!("1: from the left / upper arm straight to the other arm, then to the stem · 2: the same from the right / lower arm · 3: from the stem to the left / upper arm, then to the other · 4: from the stem to the right / lower arm first (default 3)"),
);

const DOT: Param = optional("dot", Kind::Bool, tr_const!("Draw the junction as a connection dot; its routing stays"));

const ROTATION: Param = optional("rotation", Kind::Int, tr_const!("Rotation in degrees clockwise: 0, 90, 180 or 270"));

const MIRROR: Param = optional("mirror", Kind::Bool, tr_const!("Mirror the symbol"));

const TAG: Param = optional("tag", Kind::Str, tr_const!("Device tag, e.g. -K1; missing structure identifiers come from the page or a structure box at the point (-K1 on a page at +MP is +MP-K1)"));

const CLASS: Param = optional("class", Kind::Str, tr_const!("Connection class (empty = none): colour, cross-section and wire type where none is set"));
const CORE_PAIR: Param = optional("pair", Kind::Str, tr_const!("Pair index of the cable cores the connection may be on (set_core_pairs), e.g. 2; empty: any core"));
const NUMBER_ONLY: Param = optional("number_only", Kind::Bool, tr_const!("The point gives the wire number only: it holds no other value and refuses them"));
const WIRE_TYPE: Param = optional("wire_type", Kind::Str, tr_const!("Wire type, e.g. H07V-K"));
const WIRE_PART: Param = optional("part", Kind::Str, tr_const!("Part number of the wire"));
const WIRE_LENGTH: Param = optional("length", Kind::Num, tr_const!("Length of the connection in metres (0: not set)"));
const WIRE_GROUP: Param = optional("group", Kind::Str, tr_const!("Grouping of the connection (empty = none): a group of the wire numbering can take all connections with one value"));
/// The value of the parameter `class` when given: a connection class of the project or empty.
fn class_arg(prj: &Project, a: &Args) -> Result<Option<String>, String> {
    let Some(v) = a.str("class").map(str::trim) else { return Ok(None) };
    if !v.is_empty() && prj.connection_class(v).is_none() {
        return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No connection class {}", v)));
    }
    Ok(Some(v.to_string()))
}
const LABEL: Param = optional("label", Kind::Str, tr_const!("Label: terminal number, PLC address or potential name; for a terminal 3@2 is number 3 on level 2, set on the symbol"));

const FUNCTION_TEXT: Param = optional("function_text", Kind::Str, tr_const!("Function text"));

const PINS: Param = optional("pins", Kind::Str, tr_const!("Connection point designations, comma separated, e.g. 13,14"));

fn func_name(f: Func) -> &'static str {
    match f {
        Func::Main { .. } => "main",
        Func::Aux(_) => "auxiliary",
        Func::Terminal => "terminal",
        Func::Plc => "plc",
        Func::Plug(_) => "plug",
        Func::Potential => "potential",
        Func::Interruption => "interruption",
        Func::Overview => "overview",
        Func::Auxiliary => "auxiliary",
        Func::Junction => "junction",
        Func::Graphic => "graphic",
        Func::Connection => "device_connection",
        Func::Splice => "splice",
    }
}

fn symbol_def(prj: &Project, key: &str) -> Result<SymbolRef, String> {
    prj.symbol(key).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown symbol: {}", key)))
}

fn rotation(a: &Args) -> Result<Option<u8>, String> {
    match a.int("rotation") {
        None => Ok(None),
        Some(deg) if deg % 90 == 0 => Ok(Some((deg / 90).rem_euclid(4) as u8)),
        Some(_) => Err(tr("The rotation must be 0, 90, 180 or 270").to_string()),
    }
}

/// A coordinate for messages: huge values in exponent form.
fn mm(v: f64) -> String {
    if v.is_finite() && v.abs() < 1e6 {
        format!("{}", v as f32)
    } else {
        format!("{v:e}")
    }
}

/// The position `x` / `y` as given (mm) on the paper of the page, snapped as the editor does: to
/// the grid size the page keeps and its invisible grid lines; to 4 mm where it keeps none.
fn on_page(prj: &Project, page: usize, x: f64, y: f64) -> Result<P, String> {
    let q = on_paper(prj, page, x, y)?;
    let pg = &prj.pages[page];
    Ok(pg.own_grid().map_or_else(|| q.snap(GRID), |grid| SnapLines::of_page(prj, pg, grid).snap(q, grid)))
}

/// [`on_page`] for the symbol `inst` (new, or one that moves): it snaps from its connection points.
fn symbol_on_page(prj: &Project, page: usize, inst: &SymbolInst, x: f64, y: f64) -> Result<P, String> {
    let pg = &prj.pages[page];
    let (Some(grid), Some(def)) = (pg.own_grid(), prj.symbol(&inst.sym)) else { return on_page(prj, page, x, y) };
    let own = snap_lines::points_of(prj, pg, &BTreeSet::from([inst.id]));
    Ok(SnapLines::without(prj, pg, grid, &own).snap_symbol(on_paper(prj, page, x, y)?, &def, inst, grid))
}

/// The distance `d` the items `sel` move by, snapped as in a drag of the editor.
pub(super) fn snapped_move(prj: &Project, page: usize, sel: &BTreeSet<u64>, d: P) -> P {
    let pg = &prj.pages[page];
    let Some(grid) = pg.own_grid() else { return d.snap(GRID) };
    let points = snap_lines::points_of(prj, pg, sel);
    SnapLines::without(prj, pg, grid, &points).snap_from(d, &points, grid)
}

/// `to` for an item at `old`, which may stand off the grid: a coordinate the arguments do not give
/// stays.
fn given_only(a: &Args, old: P, to: P) -> P {
    let keep = |name: &str| num(a, name).is_none();
    p(if keep("x") { old.x } else { to.x }, if keep("y") { old.y } else { to.y })
}

/// The position `x` / `y` as given (mm) on the paper of the page.
fn on_paper(prj: &Project, page: usize, x: f64, y: f64) -> Result<P, String> {
    let (w, h) = openecraft_core::frame::of_page(prj, page).size();
    let inside = |v: f64, max: f32| v.is_finite() && (0.0..=f64::from(max)).contains(&v);
    if inside(x, w) && inside(y, h) {
        Ok(p(x as f32, y as f32))
    } else {
        Err(tr_fmt!("Position {} / {} mm lies outside the page ({} x {} mm)", mm(x), mm(y), w, h))
    }
}

/// A number parameter as sent (not rounded to `f32`).
fn num(a: &Args, name: &str) -> Option<f64> {
    a.value(name).and_then(Value::as_f64)
}

/// The points of a parameter as sent.
fn raw_points(a: &Args, name: &str) -> Vec<[f64; 2]> {
    let pt = |v: &Value| Some([v.get(0)?.as_f64()?, v.get(1)?.as_f64()?]);
    a.value(name).and_then(Value::as_array).map(|list| list.iter().filter_map(pt).collect()).unwrap_or_default()
}

/// Everything on the page still lies on its paper (after moving or copying).
fn inside_page(prj: &Project, page: usize) -> bool {
    let (w, h) = openecraft_core::frame::of_page(prj, page).size();
    let ok = |q: P| q.x.is_finite() && q.y.is_finite() && (0.0..=w).contains(&q.x) && (0.0..=h).contains(&q.y);
    let pg = &prj.pages[page];
    pg.symbols.iter().all(|s| ok(s.pos)) && pg.texts.iter().all(|t| ok(t.pos)) && pg.wires.iter().all(|wi| ok(wi.a) && ok(wi.b))
}

fn pin_list(text: &str) -> Vec<String> {
    text.split(',').map(|s| s.trim().to_string()).collect()
}

/// Applies the optional symbol parameters shared by `place_symbol` and `update_symbol`, besides
/// those of [`apply_function_params`].
fn apply_symbol_params(s: &mut SymbolInst, a: &Args) -> Result<(), String> {
    if let Some(rot) = rotation(a)? {
        s.rot = rot;
    }
    if let Some(m) = a.value("mirror").and_then(Value::as_bool) {
        s.mirror = m;
    }
    if let Some(pins) = a.str("pins") {
        // Names for the first points only leave those of the others; an empty list gives back those of the symbol.
        let kept = if pins.trim().is_empty() { Vec::new() } else { std::mem::take(&mut s.pins) };
        s.pins = pin_list(pins);
        s.pins.extend(kept.into_iter().skip(s.pins.len()));
    }
    Ok(())
}

/// Applies the label and the function text, data of the function: `s` is no further placement;
/// a label that touches the level of a terminal is given by [`terminal_label`] instead.
fn apply_function_params(s: &mut SymbolInst, a: &Args, terminal: bool) {
    let own = s.own_level().is_some();
    let by_key = |l: &str| terminal && (openecraft_core::strips::parse_key(l).1.is_some() || own);
    if let Some(l) = a.str("label").filter(|l| !by_key(l)) {
        s.label = l.into();
    }
    if let Some(t) = a.str("function_text") {
        s.function_text = t.into();
    }
}

/// The label given for a terminal symbol where it touches its level goes through
/// `panel::set_terminal_key`: one with a level (`3@2`) as its key, a bare one of a terminal
/// with a level of its own as its designation (the level stays). Any other is set as it is.
fn terminal_label(prj: &mut Project, page: usize, id: u64, a: &Args) -> Result<(), String> {
    let Some(label) = a.str("label") else { return Ok(()) };
    let Some(s) = prj.pages[page].symbols.iter().find(|s| s.id == id) else { return Ok(()) };
    let key = match (openecraft_core::strips::parse_key(label).1, s.own_level()) {
        (Some(_), _) => label.to_string(),
        (None, Some(own)) => openecraft_core::strips::key_of(label, Some(own)),
        (None, None) => return Ok(()),
    };
    let tag = s.tag.clone();
    panel::set_terminal_key(prj, &tag, id, &key).map(|_| ())
}

fn wire_policy(value:&str)->Result<Option<bool>,String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "inherit"=>Ok(None),"explicit"=>Ok(Some(true)),"implicit"=>Ok(Some(false)),
        _=>Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown wire junction policy: {}",value))),
    }
}

fn push_path(prj: &mut Project, page: usize, pts: &[P],explicit_junctions:Option<bool>) -> Vec<u64> {
    let before = routing::shapes(&prj.pages[page]);
    let mut ids = Vec::new();
    for seg in pts.windows(2).filter(|s| !s[0].same(s[1])) {
        let id = prj.new_id();
        prj.pages[page].wires.push(Wire { id, a: seg[0], b: seg[1],explicit_junctions, ..Default::default() });
        ids.push(id);
    }
    ops::cleanup_wires(&mut prj.pages[page]);
    // A wire drawn in line with another joins it; the ids are those of the wires now.
    let joins = routing::join_changed(&prj.symbol_table(), &mut prj.pages[page], &before);
    let mut now: Vec<u64> = Vec::new();
    for id in ids.into_iter().map(|id| routing::joined_into(&joins, id)) {
        if !now.contains(&id) { now.push(id); }
    }
    now
}

/// A connection point found on a page: its position, the symbol and its number of
/// connection points.
#[derive(Clone, Copy)]
struct PinAt {
    pos: P,
    symbol: u64,
    pins: usize,
}

/// Position of a connection point `TAG:PIN` / `#ID:PIN` / `POTENTIAL:PIN` on a page, of a
/// terminal also `TAG:TERMINAL:PIN` as the reports name it.
fn pin_position(prj: &Project, symbols: &Symbols, pg: &Page, spec: &str) -> Result<PinAt, String> {
    let (dev, pin) = spec.rsplit_once(':').ok_or_else(|| tr_fmt!("{} is not a connection point (TAG:PIN)", spec))?;
    let id = dev.strip_prefix('#').and_then(|n| n.parse::<u64>().ok());
    let mut found: Vec<PinAt> = Vec::new();
    for s in &pg.symbols {
        let named = |f: Func| matches!(f, Func::Potential | Func::Interruption) && s.label == dev;
        let hit = match id {
            Some(id) => s.id == id,
            None => {
                let terminal = |f: Func| f == Func::Terminal && dev.split_once(':').is_some_and(|(tag, key)| tag == s.tag && key == prj.terminal_key(s));
                s.tag == dev || symbols.get(&s.sym).is_some_and(|d| named(s.func(&d)) || terminal(s.func(&d)))
            }
        };
        if hit {
            let pins = pins_of(symbols, s);
            for (label, q) in &pins {
                if *label == pin && !found.iter().any(|f| f.pos.same(*q)) {
                    found.push(PinAt { pos: *q, symbol: s.id, pins: pins.len() });
                }
            }
        }
    }
    match found.as_slice() {
        [q] => Ok(*q),
        [] => Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No connection point {} on this page", spec))),
        _ => Err(tr_fmt!("{} is ambiguous: use #id:pin", spec)),
    }
}

/// The two ends of a wire between connection points: not the same point and not both
/// ends of a function with two connection points (a coil, contact or lamp would be
/// short-circuited; bridges between poles of a multi-pole symbol stay possible).
fn wire_ends(prj: &Project, symbols: &Symbols, pg: &Page, from: &str, to: &str) -> Result<(P, P), String> {
    let (a, b) = (pin_position(prj, symbols, pg, from)?, pin_position(prj, symbols, pg, to)?);
    if a.pos.same(b.pos) {
        return Err(tr("Start and end are the same connection point").to_string());
    }
    if a.symbol == b.symbol && a.pins == 2 {
        return Err(tr_fmt!("{} and {} are both ends of one function: the wire would short-circuit it", from, to));
    }
    Ok((a.pos, b.pos))
}

/// Orthogonal path through the points: vertical first, then horizontal.
fn orthogonal(pts: &[P]) -> Vec<P> {
    let mut out = vec![pts[0]];
    for &q in &pts[1..] {
        let last = *out.last().unwrap();
        if last.x != q.x && last.y != q.y {
            out.push(p(last.x, q.y));
        }
        out.push(q);
    }
    out
}

/// The ids of `a` that exist on the page.
fn selection(pg: &Page, a: &Args) -> Result<BTreeSet<u64>, String> {
    let all: BTreeSet<u64> = ops::all_ids(pg).into_iter().collect();
    let sel: BTreeSet<u64> = a.ids("ids").into_iter().collect();
    match sel.difference(&all).next() {
        Some(id) => Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No item with id {}", id))),
        None => Ok(sel),
    }
}

fn list_symbols(prj: &Project, a: &Args) -> Result<Value, String> {
    let asked = a.str("query").unwrap_or_default().to_lowercase();
    let query = openecraft_core::parts::search::Query::parse(a.str("query").unwrap_or_default());
    let category = a.str("category").map(|c| c.trim().to_ascii_lowercase());
    let own = prj.own_symbols();
    let function_texts: std::collections::HashMap<&str, &str> = own.iter().map(|u| (u.key.as_str(), u.default_function_text.as_str())).collect();
    let defaults: std::collections::HashMap<_, _> = own.iter().map(|u| (u.key.as_str(), &u.default_values)).collect();
    let inputs: std::collections::HashMap<&str, &Vec<openecraft_core::symlib::SymbolInput>> = symbols::library().iter().filter(|d| symbols::has_inputs(d.key)).filter_map(|d| openecraft_core::symlib::library_symbol(prj, d.key).map(|u| (d.key, &u.inputs))).chain(own.iter().filter(|u| !u.inputs.is_empty()).map(|u| (u.key.as_str(), &u.inputs))).collect();
    let retired = openecraft_core::symlib::retired_keys(prj);
    // One in place of a shipped symbol is listed at that one's key.
    let user: Vec<SymbolRef> = own.iter().filter(|u| u.key.starts_with(openecraft_core::symlib::PREFIX)).filter_map(|u| prj.symbol(&u.key)).collect();
    // Each shipped key as the project's standards draw it.
    let list = symbols::library()
        .iter()
        .filter_map(|d| prj.symbol(d.key))
        .chain(user)
        .filter(|d| query.matches(|t| [d.key, d.name].iter().any(|s| s.to_lowercase().contains(&t.text.to_lowercase()))))
        .filter(|d| category.as_ref().is_none_or(|c| snake(d.category) == *c))
        .filter(|d| !retired.contains(d.key) || asked == d.key.to_lowercase() || asked == d.name.to_lowercase())
        .map(|d| {
            let pins: Vec<Value> = d.pins.iter().map(|pd| json!({ "pin": pd.label, "x": pd.pos.x, "y": pd.pos.y })).collect();
            let mut v = json!({
                "key": d.key,
                "name": d.name,
                "category": snake(d.category),
                "function": func_name(d.func),
                "letter": d.letter,
                "letter_class": openecraft_core::letter_codes::symbol_class(prj, &d),
                "default_label": d.default_label,
                "default_function_text": function_texts.get(d.key).copied().unwrap_or_default(),
                "default_values": defaults.get(d.key),
                "plc_point": d.plc_point,
                "plc_channels": d.plc_channels,
                "property_blocks": d.prims.iter().filter_map(|p| if let symbols::Prim::PropertyBlock(block) = p { Some(block) } else { None }).collect::<Vec<_>>(),
                "part_pictures": d.prims.iter().filter_map(|p| match p {
                    symbols::Prim::PartPicture { source, corners, name, data } => Some(json!({ "source": source, "corners": corners, "fallback": (!data.is_empty()).then_some(name) })),
                    _ => None,
                }).collect::<Vec<_>>(),
                "pins": pins,
                "fluid_ports": d.fluid_ports,
                "pin_directions": d.pin_directions,
                "pin_label_sides": d.pin_label_sides,
                "directed_junction": d.directed_junction,
                "bridges": d.bridges,
            });
            if let Some(inputs) = inputs.get(d.key) {
                v["inputs"] = json!(inputs);
            }
            if retired.contains(d.key) {
                v["retired"] = true.into();
            }
            v
        });
    Ok(Value::Array(list.collect()))
}

/// The tag given to a function at `pos`, completed with the structure in effect there
/// like a tag typed in the editor (`-F2` on a page at `+MP` is `+MP-F2`); `None` when
/// it is missing or empty.
fn entered_tag(prj: &Project, page: usize, pos: P, a: &Args) -> Result<Option<String>, String> {
    let Some(tag) = a.str("tag").filter(|t| !t.trim().is_empty()) else { return Ok(None) };
    ops::check_tag_in(&prj.structures.notation, tag)?;
    Ok(Some(openecraft_core::structure::complete_at(&prj.pages[page], pos, tag.trim())))
}

/// `place_symbol` with its row: one symbol, or `count` of them, all or none.
fn place_symbols(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let Some(count) = a.int("count") else {
        if a.value("pitch").is_some() || a.flag("down") {
            return Err(tr("pitch and down are for a row: give count too").to_string());
        }
        return place_symbol(prj, a);
    };
    if count < 1 || a.str("label").is_some() || a.str("pins").is_some() {
        return Err(tr("A row needs a count of at least 1 and takes no label or pins: they are of one symbol").to_string());
    }
    let page = editable(prj, a.req("page"))?;
    let def = symbol_def(prj, a.req("symbol"))?;
    let first = placed_as(prj, page, &def, a, new_symbol_pos(prj, page, &def, a)?)?;
    let down = a.flag("down");
    let pitch = match num(a, "pitch") {
        Some(v) if v >= f64::from(GRID) && (v / f64::from(GRID)).fract() == 0.0 => v,
        Some(_) => return Err(tr("The pitch of a row is a multiple of 4 mm").to_string()),
        None => f64::from(placing::pitch(&def, &first, down)),
    };
    let mut row = Vec::new();
    // The page ends a row that is too long: `on_paper` refuses the first point outside it. Only the
    // first symbol is snapped: the pitch need not be a multiple of the grid size of the page.
    for i in 0..count {
        let (x, y) = (f64::from(first.pos.x), f64::from(first.pos.y));
        let d = i as f64 * pitch;
        let at = on_paper(prj, page, if down { x } else { x + d }, if down { y + d } else { y })?;
        row.push(placed_as(prj, page, &def, a, at)?);
    }
    if let Some(why) = placing::overlap(prj, page, &row) {
        return Err(why);
    }
    let (mut key, mut symbols) = (def.key, Vec::<Value>::new());
    for inst in &row {
        let mut args = a.0.clone();
        args.insert("symbol".into(), json!(key));
        if let Some(first) = symbols.first().filter(|_| !a.flag("untagged")) {
            let given = a.str("tag").is_some_and(|t| !t.trim().is_empty());
            let tag = placing::next_tag(prj, page, &def, inst.pos, first["tag"].as_str().unwrap_or_default(), given);
            args.insert("tag".into(), json!(tag));
        }
        symbols.push(place_symbol_at(prj, &Args(&args), inst.pos)?);
        if def.plc_channel.is_some() {
            key = prj.next_picker_symbol(key).unwrap_or(key);
        }
    }
    Ok(json!({ "symbols": symbols }))
}

/// Where `place_symbol` puts the symbol `def`: near a pipe it snaps as it will lie in it.
fn new_symbol_pos(prj: &Project, page: usize, def: &symbols::SymbolDef, a: &Args) -> Result<P, String> {
    let (x, y) = (num(a, "x").unwrap_or_default(), num(a, "y").unwrap_or_default());
    let mut s = placed_as(prj, page, def, a, on_paper(prj, page, x, y)?)?;
    if let (Some(grid), None) = (prj.pages[page].own_grid(), rotation(a)?) {
        s.rot = flow::rotation(&prj.symbol_table(), &prj.pages[page], def, &s, grid).unwrap_or(0);
    }
    symbol_on_page(prj, page, &s, x, y)
}

/// The symbol `def` as `place_symbol` lays it at `pos`: a pump or valve without a rotation
/// given follows the pipe there.
fn placed_as(prj: &Project, page: usize, def: &symbols::SymbolDef, a: &Args, pos: P) -> Result<SymbolInst, String> {
    let mut s = SymbolInst { pos, mirror: a.flag("mirror"), ..ops::symbol_preview(prj, def) };
    s.rot = match rotation(a)? {
        Some(rot) => rot,
        None => flow::rotation(&prj.symbol_table(), &prj.pages[page], def, &s, 0.01).unwrap_or(0),
    };
    Ok(s)
}

pub(super) fn place_symbol(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = editable(prj, a.req("page"))?;
    let def = symbol_def(prj, a.req("symbol"))?;
    let pos = new_symbol_pos(prj, i, &def, a)?;
    place_symbol_at(prj, a, pos)
}

/// `place_symbol` at `pos`, which is snapped already.
fn place_symbol_at(prj: &mut Project, a: &Args, pos: P) -> Result<Value, String> {
    let symbols = prj.symbol_table();
    let i = editable(prj, a.req("page"))?;
    let def = symbol_def(prj, a.req("symbol"))?;
    let new = placed_as(prj, i, &def, a, pos)?;
    // An empty tag means the next free one, as without the parameter.
    let tag = entered_tag(prj, i, pos, a)?;
    let untagged = a.flag("untagged");
    if untagged && tag.is_some() {
        return Err(tr("Give a tag or untagged, not both").to_string());
    }
    if let Some(why) = placing::overlap(prj, i, std::slice::from_ref(&new)) {
        return Err(why);
    }
    let tag = tag.as_deref();
    let ctx = tag.map(|tag| PlaceCtx::of_tag(&def, tag)).unwrap_or_default();
    let mut sym = ops::new_symbol(prj, i, &ctx, &def, pos, new.rot, new.mirror);
    // A shield point takes its cable once it is placed.
    let cable = tag.filter(|_| sym.is_shield_point());
    if let Some(tag) = tag.filter(|_| def.func.has_tag() && cable.is_none()) {
        if def.func == Func::Connection && sym.tag != tag {
            sym.pins = vec![openecraft_core::device_boxes::next_designation(prj, tag)];
        }
        sym.set_tag(tag);
    }
    if untagged {
        sym.set_tag("");
    }
    let terminal = def.func == Func::Terminal;
    apply_symbol_params(&mut sym, a)?;
    apply_function_params(&mut sym, a, terminal);
    let plc_tag = def.plc_channel.as_ref().map(|_| sym.tag.clone());
    let (id, tag) = (sym.id, sym.tag.clone());
    prj.pages[i].symbols.push(sym);
    if let Some(Err(e)) = cable.map(|cable| shield_point::choose(prj, id, cable, None)) {
        prj.pages[i].symbols.pop();
        return Err(e);
    }
    // A new terminal with a level (7@2) takes nothing over from the number it was placed with.
    if let Some(key) = a.str("label").filter(|l| terminal && openecraft_core::strips::parse_key(l).1.is_some()) {
        if let Err(e) = panel::refitting(prj, &tag, |prj| openecraft_core::strips::set_key_of_new(prj, &tag, id, key)) {
            prj.pages[i].symbols.pop();
            return Err(e);
        }
    }
    let mut out = symbol_json(prj, &symbols, prj.pages[i].symbols.last().expect("placed"));
    let cut = routing::insert_into_wires(prj, i, &BTreeSet::from([id]));
    if cut > 0 {
        out["wires_cut"] = json!(cut);
    }
    if let Some(tag) = plc_tag {
        parts::link_unassigned_plc_parts(prj, &parts::PartsDb::new(Vec::new()), Some(&tag));
    }
    Ok(out)
}

/// The symbol the argument `id` names and its page, which may be edited.
fn placed(prj: &Project, a: &Args) -> Result<(usize, u64), String> {
    let id = placed_id(prj, a)?;
    let (page, ..) = placement_ops::drawn(prj, id)?;
    if !prj.drawn_by_hand(&prj.pages[page]) {
        return Err(generated(prj, page));
    }
    Ok((page, id))
}

/// The symbol the argument `id` names, on whatever page.
fn placed_id(prj: &Project, a: &Args) -> Result<u64, String> {
    let id = a.int("id").unwrap_or_default() as u64;
    if openecraft_core::properties::find_symbol(prj, id).is_none() {
        if prj.layout.enclosures.iter().flat_map(|e| &e.items).any(|item| item.id == id) {
            return Err(tr_fmt!("Item {} is in the panel layout: change it with set_panel_item or place_panel_device", id));
        }
        return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No symbol with id {}", id)));
    }
    Ok(id)
}

/// The placement `id` as the answer of a command, with its page and its representation type.
fn placement_json(prj: &Project, id: u64) -> Result<Value, String> {
    let (page, s, _) = placement_ops::drawn(prj, id)?;
    let mut out = symbol_json(prj, &prj.symbol_table(), s);
    out["page"] = prj.pages[page].name.as_str().into();
    out["type"] = representation::placed_type(prj, page, s).key.into();
    Ok(out)
}

fn place_function(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let given = |name: &str| a.value(name).is_some_and(|v| !v.is_null());
    let item = a.int("id").and_then(|id| prj.layout.enclosures.iter().find_map(|e| e.item(id as u64)));
    let id = match item.and_then(|it| openecraft_core::placements::item_function(prj, it)) {
        Some(function) => function,
        None => placed_id(prj, a)?,
    };
    if a.str("enclosure").is_some() {
        if let Some(name) = ["page", "symbol", "rotation", "mirror", "exact"].into_iter().find(|name| given(name)) {
            return Err(tr_fmt!("Parameter {} does not go with {}", name, "enclosure"));
        }
        let (enclosure, face) = super::panel::device_place(prj, a)?;
        let at = p(a.num("x").unwrap_or_default(), a.num("y").unwrap_or_default());
        let item = placement_ops::place_in_panel(prj, id, enclosure, face, at)?;
        let e = &prj.layout.enclosures[enclosure];
        let it = e.item(item).ok_or_else(|| tr_fmt!("No enclosure {}", e.name))?;
        let mut out = super::panel::item_json(prj, it);
        out["enclosure"] = e.name.as_str().into();
        out["type"] = "panel_2d".into();
        out["function"] = openecraft_core::placements::item_function(prj, it).into();
        return Ok(out);
    }
    if given("face") {
        return Err(tr_fmt!("Parameter {} does not go with {}", "face", "page"));
    }
    if let Some(name) = ["page", "symbol"].into_iter().find(|name| a.str(name).is_none()) {
        return Err(tr_fmt!("Missing parameter: {}", name));
    }
    let page = editable(prj, a.req("page"))?;
    let def = symbol_def(prj, a.req("symbol"))?;
    let (x, y) = (num(a, "x").unwrap_or_default(), num(a, "y").unwrap_or_default());
    let new = SymbolInst { rot: rotation(a)?.unwrap_or(0), mirror: a.flag("mirror"), ..ops::symbol_preview(prj, &def) };
    let pos = if a.flag("exact") { on_paper(prj, page, x, y)? } else { symbol_on_page(prj, page, &new, x, y)? };
    let placed = placement_ops::place(prj, id, page, def.key, pos, new.rot, new.mirror)?;
    let mut out = placement_json(prj, placed.id)?;
    if placed.wires_cut > 0 {
        out["wires_cut"] = placed.wires_cut.into();
    }
    if let Some(from) = placed.moved_from {
        out["function_moved"] = json!({ "from": from, "to": placed.id });
    }
    Ok(out)
}

fn distribute_terminal(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let id = placed_id(prj, a)?;
    let page = editable(prj, a.req("page"))?;
    let (x, y) = (num(a, "x").unwrap_or_default(), num(a, "y").unwrap_or_default());
    let (dx, dy) = (num(a, "dx").unwrap_or(20.0), num(a, "dy").unwrap_or_default());
    if dx == 0.0 && dy == 0.0 {
        return Err(tr("The pieces would lie on one another: give dx or dy").into());
    }
    let count = int_in(a, "count", 1, placement_ops::MAX_PIECES as i64)?.map(|n| n as usize);
    let paper = prj.clone();
    let made = placement_ops::distribute(prj, id, page, count, |i| on_page(&paper, page, x + dx * i as f64, y + dy * i as f64))?;
    let cut: usize = made.iter().map(|m| m.wires_cut).sum();
    let pieces = made.iter().map(|m| placement_json(prj, m.id)).collect::<Result<Vec<_>, _>>()?;
    Ok(json!({ "terminal": prj.function_id(id)?, "pieces": pieces, "wires_cut": cut }))
}

fn move_placement(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let (from, id) = placed(prj, a)?;
    let page = match a.str("page") {
        Some(name) => editable(prj, name)?,
        None => from,
    };
    let (_, s, _) = placement_ops::drawn(prj, id)?;
    let pos = symbol_on_page(prj, page, s, num(a, "x").unwrap_or_default(), num(a, "y").unwrap_or_default())?;
    let cut = placement_ops::move_to(prj, id, page, pos)?;
    let mut out = placement_json(prj, id)?;
    if cut > 0 {
        out["wires_cut"] = cut.into();
    }
    Ok(out)
}

fn remove_placement(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let id = a.int("id").unwrap_or_default() as u64;
    let device = |it: &PanelItem| it.kind == panel::ItemKind::Device && !it.tag.is_empty();
    if openecraft_core::properties::find_symbol(prj, id).is_none() && prj.layout.enclosures.iter().filter_map(|e| e.item(id)).any(device) {
        let (tag, function) = placement_ops::remove_item(prj, id)?;
        return Ok(json!({ "removed": id, "tag": tag, "function": function }));
    }
    let (page, id) = placed(prj, a)?;
    let tag = prj.pages[page].symbols.iter().find(|s| s.id == id).map(|s| s.tag.clone());
    let function = placement_ops::remove(prj, id)?;
    Ok(json!({ "removed": id, "tag": tag, "function": function }))
}

fn unplace_function(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let ids: BTreeSet<u64> = a.ids("ids").into_iter().collect();
    if !ids.is_empty() {
        let done = placement_ops::unplace_all(prj, &ids)?;
        let tag = |id: u64| prj.unplaced_functions().find(|s| s.id == id).or_else(|| openecraft_core::properties::find_symbol(prj, id).map(|f| f.1)).map(|s| s.tag.clone());
        let functions: Vec<Value> = done.functions.iter().map(|&id| json!({ "id": id, "tag": tag(id) })).collect();
        let left: Vec<Value> = done.left.iter().map(|(id, why)| json!({ "id": id, "tag": tag(*id), "reason": why })).collect();
        return Ok(json!({ "functions": functions, "left": left }));
    }
    if a.int("id").is_none() {
        return Err(tr("Give the symbol (id) or several (ids)").to_string());
    }
    let (_, id) = placed(prj, a)?;
    placement_ops::unplace(prj, id)?;
    let tag = prj.unplaced_functions().find(|s| s.id == id).map(|s| s.tag.clone());
    Ok(json!({ "id": id, "tag": tag }))
}

pub(super) fn place_unplaced_function(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let id = a.int("id").unwrap_or_default() as u64;
    let i = editable(prj, a.req("page"))?;
    let (x, y) = (num(a, "x").unwrap_or_default(), num(a, "y").unwrap_or_default());
    let (rot, mirror) = (rotation(a)?.unwrap_or(0), a.flag("mirror"));
    let kept = prj.unplaced_functions().find(|s| s.id == id).map(|s| SymbolInst { rot, mirror, ..s.clone() });
    let pos = match &kept {
        Some(s) if !a.flag("exact") => symbol_on_page(prj, i, s, x, y)?,
        _ => on_paper(prj, i, x, y)?,
    };
    let cut = placement_ops::place_unplaced(prj, id, i, pos, rot, mirror)?;
    let symbols = prj.symbol_table();
    let mut out = symbol_json(prj, &symbols, prj.pages[i].symbols.last().expect("placed"));
    if cut > 0 {
        out["wires_cut"] = json!(cut);
    }
    Ok(out)
}

fn create_unplaced_function(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let pins: Vec<String> = a.str("pins").unwrap_or_default().split(',').map(str::trim).filter(|p| !p.is_empty()).map(String::from).collect();
    let tag = a.req("tag").trim();
    let id = placement_ops::create_unplaced(prj, tag, a.req("symbol").trim(), &pins, a.str("function_text").unwrap_or_default().trim())?;
    Ok(json!({ "id": id, "tag": tag }))
}

fn delete_unplaced_function(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let id = a.int("id").unwrap_or_default() as u64;
    let Some(tag) = prj.unplaced_functions().find(|s| s.id == id).map(|s| s.tag.clone()) else {
        return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No unplaced function with id {}", id)));
    };
    // A strip placed whole in the panel layout takes the length without the terminal.
    panel::refitting(prj, &tag, |prj| placement_ops::delete_unplaced(prj, id))?;
    Ok(json!({ "deleted": id, "tag": tag }))
}

fn link_placement(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let id = placed_id(prj, a)?;
    let function = a.int("function").unwrap_or_default() as u64;
    openecraft_core::placements::link(prj, id, function)?;
    let (page, s, _) = placement_ops::drawn(prj, id)?;
    Ok(json!({ "id": id, "function": s.function, "type": representation::placed_type(prj, page, s).key }))
}

fn set_main_function(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let id = placed_id(prj, a)?;
    let (main, auxiliary) = placement_ops::set_main(prj, id)?;
    let (_, s, _) = placement_ops::drawn(prj, main)?;
    Ok(json!({ "tag": s.tag, "main": main, "auxiliary": auxiliary }))
}

fn replace_symbol(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let (_, id) = placed(prj, a)?;
    let def = symbol_def(prj, a.req("symbol"))?;
    placement_ops::replace_symbol(prj, id, def.key)?;
    placement_json(prj, id)
}

fn list_symbol_replacements(prj: &Project, a: &Args) -> Result<Value, String> {
    let i = page_index(prj, a.req("page"))?;
    let list: Vec<Value> = ops::replacements(prj, i, &a.ids("ids"))
        .into_iter()
        .filter_map(|r| prj.symbol(&r.key).map(|d| json!({ "key": r.key, "name": d.name, "category": snake(d.category), "pins": r.pins, "same_category": r.same_category })))
        .collect();
    Ok(Value::Array(list))
}

fn list_symbol_types(prj: &Project, a: &Args) -> Result<Value, String> {
    let query = a.str("query").unwrap_or_default().to_lowercase();
    let kept = openecraft_core::collab::held::read_only(prj).shut_pages(prj);
    let list: Vec<Value> = ops::symbol_types(prj, &kept)
        .into_iter()
        .filter_map(|(key, found)| prj.symbol(&key).map(|d| (key, d, found)))
        .filter(|(key, d, _)| query.is_empty() || key.to_lowercase().contains(&query) || d.name.to_lowercase().contains(&query))
        .map(|(key, d, found)| {
            json!({
                "key": key,
                "name": d.name,
                "category": snake(d.category),
                "pins": d.pins.len(),
                "placements": found.total(),
                "editable": found.placed.len(),
                "on_released_pages": found.released,
                "on_generated_pages": found.generated,
                "kept_by_working_sections": found.held,
            })
        })
        .collect();
    Ok(Value::Array(list))
}

fn copy_symbol_to_project(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = editable(prj, a.req("page"))?;
    let ids = a.ids("ids");
    let key = ops::copy_symbol_to_project(prj, i, &ids)?;
    Ok(json!({ "symbol": key, "ids": ids }))
}

/// The place of the symbol `key` among the symbols of the project.
fn own_symbol(prj: &Project, key: &str) -> Result<usize, String> {
    prj.symbols.iter().position(|u| u.key == key).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("{} is no symbol of the project", key)))
}

fn delete_symbol_definition(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = own_symbol(prj, a.req("symbol"))?;
    if openecraft_core::symlib::usage(prj, &prj.symbols[i].key) > 0 {
        return Err(tr("The symbol is placed in the project").to_string());
    }
    let gone = prj.symbols.remove(i);
    Ok(json!({ "deleted": gone.key, "name": gone.name, "parts": parts::symbol_users(prj, &gone.key) }))
}

fn rename_symbol_definition(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = own_symbol(prj, a.req("symbol"))?;
    let name = a.req("name").trim();
    if name.is_empty() {
        return Err(tr("A symbol needs a name").to_string());
    }
    prj.symbols[i].name = name.into();
    Ok(json!({ "symbol": prj.symbols[i].key, "name": name }))
}

fn retire_symbol_definition(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = own_symbol(prj, a.req("symbol"))?;
    prj.symbols[i].retired = a.value("retired").and_then(Value::as_bool).unwrap_or(true);
    Ok(json!({ "symbol": prj.symbols[i].key, "retired": prj.symbols[i].retired, "placements": openecraft_core::symlib::usage(prj, &prj.symbols[i].key), "parts": parts::symbol_users(prj, &prj.symbols[i].key) }))
}

fn copy_symbol_for_all(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let key = a.req("symbol");
    symbol_def(prj, key)?;
    let limits = openecraft_core::collab::held::read_only(prj);
    let left = openecraft_core::collab::kept_symbols(prj, key, &[&limits]);
    let done = ops::copy_symbol_for_all(prj, key, a.str("name").unwrap_or_default(), &limits.shut_pages(prj))?;
    let mut told = json!({ "symbol": done.key, "drawn": done.drawn, "left_on_released_pages": done.locked, "kept_by_working_sections": done.held });
    if let Some((_, why)) = left {
        told["kept_because"] = why.into();
    }
    Ok(told)
}

fn replace_symbol_for_all(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let key = a.req("symbol");
    symbol_def(prj, key)?;
    let new = symbol_def(prj, a.req("replacement"))?.key;
    let limits = openecraft_core::collab::held::read_only(prj);
    let left = openecraft_core::collab::kept_symbols(prj, key, &[&limits]);
    let kept = limits.shut_pages(prj);
    if let Some((_, why)) = &left {
        let found = ops::of_symbol_type(prj, key, &kept);
        if found.placed.is_empty() && found.released == 0 {
            return Err(why.clone());
        }
    }
    let done = routing::replace_symbol_for_all(prj, key, new, &kept)?;
    let mut told = json!({ "replaced": done.replaced, "left_on_released_pages": done.released, "left_on_generated_pages": done.generated, "kept_by_working_sections": done.held });
    if let Some((_, why)) = left {
        told["kept_because"] = why.into();
    }
    Ok(told)
}

/// The text a symbol keeps for a value given as JSON; `None` for null.
pub(super) fn input_text(value: &Value) -> Result<Option<String>, String> {
    match value {
        Value::Null => Ok(None),
        Value::String(text) => Ok(Some(text.clone())),
        Value::Bool(_) | Value::Number(_) => Ok(Some(value.to_string())),
        _ => Err(tr_fmt!("Not a value of an input: {}", value)),
    }
}

/// The object `param`: numbers and booleans as text, null as none.
pub(super) fn given_values(a: &Args, param: &str) -> Result<std::collections::BTreeMap<String, Option<String>>, String> {
    a.value(param).and_then(Value::as_object).into_iter().flatten().map(|(name, value)| Ok((name.clone(), input_text(value)?))).collect()
}

fn set_symbol_inputs(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let id = placed_id(prj, a)?;
    let page = prj.pages.iter().position(|pg| pg.symbols.iter().any(|s| s.id == id)).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No symbol with id {}", id)))?;
    if !prj.drawn_by_hand(&prj.pages[page]) {
        return Err(generated(prj, page));
    }
    placement_ops::released(prj, [page])?;
    let values: std::collections::BTreeMap<String, Option<String>> = given_values(a, "values")?;
    if let Some((name, of)) = values.keys().find_map(|name| Some((name, macro_boxes::feeding(prj, page, id, name)?))) {
        return Err(tr_fmt!("Input {} is given by the macro {}. Change the values of the macro", name, of));
    }
    symbol_inputs::set_symbol_inputs(prj, page, id, &values)?;
    let s = prj.pages[page].symbols.iter().find(|s| s.id == id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No symbol with id {}", id)))?;
    Ok(symbol_json(prj, &prj.symbol_table(), s))
}

fn define_symbol_inputs(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let key = a.req("symbol");
    let conditions = |name: &str| -> Result<std::collections::BTreeMap<usize, String>, String> {
        let list = a.value(name).and_then(Value::as_object).into_iter().flatten();
        list.map(|(i, when)| Ok((i.parse().map_err(|_| tr_fmt!("Not an index: {}", i))?, input_text(when)?.unwrap_or_default()))).collect()
    };
    let inputs = match a.value("inputs") {
        None => None,
        Some(v) => {
            let mut items = v.get("items").filter(|v| v.is_array()).ok_or_else(|| tr("The inputs need an items array").to_string())?.clone();
            // A default or a value may be given as a number or a boolean.
            for item in items.as_array_mut().into_iter().flatten().filter_map(Value::as_object_mut) {
                if let Some(default) = item.get_mut("default") {
                    *default = json!(input_text(default)?);
                }
                for value in item.get_mut("values").and_then(Value::as_array_mut).into_iter().flatten() {
                    *value = json!(input_text(value)?.unwrap_or_default());
                }
            }
            Some(serde_json::from_value(items).map_err(|e| e.to_string())?)
        }
    };
    let change = symbol_inputs::Definition { inputs, rename: None, pins: conditions("pins")?, graphics: conditions("graphics")? };
    symbol_inputs::define_symbol_inputs(prj, key, &change)?;
    let u = prj.symbols.iter().find(|u| u.key == key).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown user symbol: {}", key)))?;
    let pins: Vec<Value> = u.pins.iter().enumerate().map(|(i, x)| json!({ "index": i, "pin": x.label, "when": x.when })).collect();
    let graphics: Vec<Value> = u
        .prims
        .iter()
        .enumerate()
        .map(|(i, prim)| {
            let b = symbols::prim_bounds(prim);
            let text = if let symbols::Prim::Text { text, .. } = prim.plain() { Some(text) } else { None };
            json!({ "index": i, "text": text, "bounds": b.is_valid().then_some([b.min.x, b.min.y, b.max.x, b.max.y]), "when": symbol_inputs::condition(prim) })
        })
        .collect();
    Ok(json!({ "symbol": key, "inputs": u.inputs, "pins": pins, "graphics": graphics }))
}

fn merge_symbol_definitions(prj:&mut Project,a:&Args)->Result<Value,String> {
    let items=a.value("definitions").and_then(|v|v.get("items")).filter(|v|v.is_array())
        .ok_or_else(||tr("Symbol definitions need an items array").to_string())?;
    let definitions:Vec<openecraft_core::symlib::UserSymbol>=serde_json::from_value(items.clone()).map_err(|e|e.to_string())?;
    if definitions.iter().any(|d|d.key.trim().is_empty()) {return Err(tr("A symbol definition needs a key").into());}
    let before=prj.symbols.len();let keys=ops::merge_symbol_definitions(prj,&definitions);
    let mut out=json!({"keys":keys,"added":prj.symbols.len()-before});
    // Added symbols whose name the list of symbols shows already.
    let same:Vec<Value>=prj.symbols.iter().enumerate().skip(before).filter_map(|(i,u)| {
        let others:Vec<&str>=prj.symbols[..i].iter().filter(|o|!u.name.is_empty() && o.name==u.name).map(|o|o.key.as_str()).collect();
        (!others.is_empty()).then(||json!({"key":u.key,"name":u.name,"others":others}))
    }).collect();
    if !same.is_empty() {out["same_name"]=json!(same);}
    Ok(out)
}

fn create_symbol_from_image(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let (file, data) = (a.req("file"), a.req("data"));
    // An SVG drawing as its text (perhaps after a byte order mark), else base64.
    let bytes = if data.trim_start_matches(|c: char| c == '\u{feff}' || c.is_whitespace()).starts_with('<') {
        data.as_bytes().to_vec()
    } else {
        openecraft_core::document::Document { name: file.into(), data: data.trim().to_string().into() }.bytes()?
    };
    let pins = openecraft_core::symbol_image::parse_pins(a.str("pins").unwrap_or_default())?;
    let (width, height) = (a.num("width").unwrap_or_default(), a.num("height"));
    let mut u = if file.to_ascii_lowercase().ends_with(".dxf") {
        openecraft_core::dxf_geometry::drawing_symbol(&prj.symbols, a.req("name"), &String::from_utf8_lossy(&bytes), width, height, pins)?
    } else {
        openecraft_core::symbol_image::symbol(&prj.symbols, a.req("name"), file, &bytes, width, height, pins)?
    };
    if let Some(library) = a.str("library").map(str::trim).filter(|l| !l.is_empty()) {
        u.library = library.into();
    }
    let out = json!({ "key": u.key, "pins": u.pins.iter().map(|pin| &pin.label).collect::<Vec<_>>(), "graphics": u.prims.len(), "problems": openecraft_core::symlib::problems(&u) });
    prj.symbols.push(u);
    Ok(out)
}

fn import_ema(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let variants = openecraft_core::symlib::ema::decode_with_library(a.req("xml"), &prj.symbols)?;
    let added = openecraft_core::symlib::ema::import_project(prj, &variants);
    let windows = openecraft_core::macros::eplan_macros(&variants);
    Ok(json!({"added":added,"variants":variants,"macros":windows}))
}

/// The definitions `user:eplan-lib:<library>:<number>:<variant>` of an EPLAN project export.
pub fn import_eplan_symbol_definitions(prj: &mut Project, a: &Args) -> Result<Value, String> {
    use openecraft_core::symlib::{self, ema::definitions};
    let wanted = match a.str("symbols").filter(|s| !s.trim().is_empty()) {
        Some(list) => definitions::wanted(list).map_err(|symbol| tr_fmt!("Not a symbol: {}", symbol))?,
        None => definitions::needed(prj, a.flag("refresh")),
    };
    if wanted.is_empty() {
        return Err(tr("The project has no unresolved EPLAN symbols: give the symbols to read, or refresh to read its definitions again").into());
    }
    let (read, not_found) = definitions::read(a.req("xml"), &wanted)?;
    let keys: Vec<String> = read.iter().map(|d| d.key.clone()).collect();
    let replaced: Vec<&String> = keys.iter().filter(|k| prj.symbols.iter().any(|s| &s.key == *k)).collect();
    let (added, _) = symlib::merge(&mut prj.symbols, symlib::SymbolLibrary { symbols: read });
    Ok(json!({ "added": added, "replaced": replaced, "keys": keys, "not_found": not_found }))
}

/// The macro the parameters `macro` (a macro or a library, may be left out) and `name` give, with all its variants, as
/// the project finds it by its name ([`macros::find`]), and the library.
fn macro_asked(prj: &Project, a: &Args) -> Result<(macros::Macro, MacroLibrary), String> {
    let name = a.str("name").map(str::trim).filter(|n| !n.is_empty());
    let lib = match a.str("macro").filter(|m| !m.trim().is_empty()) {
        Some(text) => MacroLibrary::from_json(text)?,
        None if name.is_none() => return Err(tr("Give a macro or the name of one the project has").into()),
        None => MacroLibrary::default(),
    };
    let found = match name.and_then(|n| macros::find(prj, &lib, n)) {
        Some(m) => m.clone(),
        None => {
            let name = lib.pick(name, "")?.name;
            macros::find(prj, &lib, &name).cloned().unwrap_or_default()
        }
    };
    Ok((found, lib))
}

pub fn insert_macro(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let (whole, lib) = macro_asked(prj, a)?;
    // The standard the macro comes from; null: it is the macro given.
    let given = macros::of_standards(prj, &whole.name).is_none() && lib.get(&whole.name).is_some();
    let standard = prj.resolve(macros::LIBRARY_KIND, &whole.name).filter(|_| !given).map(|r| r.standard.to_string());
    let mut told = insert_found_macro(prj, a, whole)?;
    told["standard"] = json!(standard);
    Ok(told)
}

fn insert_found_macro(prj: &mut Project, a: &Args, whole: macros::Macro) -> Result<Value, String> {
    let mut values = match a.str("preset").map(str::trim).filter(|p| !p.is_empty()) {
        Some(name) => whole.value_sets.iter().find(|v| v.name == name).ok_or_else(|| tr_fmt!("Macro {} has no value set {}", whole.name, name))?.values.clone(),
        None => Default::default(),
    };
    let parameters = whole.parameter_list();
    for (name, value) in a.value("values").and_then(Value::as_object).into_iter().flatten() {
        // A parameter takes numbers and booleans as they are, a placeholder texts alone.
        let text = if whole.parameters.iter().any(|p| p.name == *name) { input_text(value)?.unwrap_or_default() } else { serde_json::from_value(value.clone()).map_err(|e| e.to_string())? };
        values.insert(name.clone(), text);
    }
    let mut variant = a.str("variant").unwrap_or_default().trim().to_string();
    if whole.is_class() {
        if let Some(name) = values.keys().find(|name| !whole.takes(name)) {
            return Err(tr_fmt!("{} is no parameter of the macro", name));
        }
    } else if !parameters.is_empty() {
        // The choice of the variant, the only parameter of a macro that has none of its own.
        if let Some(chosen) = values.remove("variant").filter(|_| variant.is_empty()) {
            variant = chosen;
        }
    }
    let m = MacroLibrary { macros: vec![whole], ..Default::default() }.pick(None, &variant)?;
    let at = p(a.num("x").unwrap_or_default(), a.num("y").unwrap_or_default());
    let page = match (a.str("page").filter(|s| !s.trim().is_empty()), a.str("segment").filter(|s| !s.trim().is_empty())) {
        (Some(_), Some(_)) | (None, None) => return Err(tr("Give either a page or a segment").into()),
        (None, Some(segment)) => return plan_macro(prj, &m, &m.texts(&values)?, segment),
        (Some(page), None) => page,
    };
    if !m.is_page() {
        if let PageKind::Mounting(enclosure) = prj.pages[page_index(prj, page)?].kind {
            return place_panel_macro(prj, &m, &m.texts(&values)?, enclosure, at);
        }
    }
    openecraft_core::macros::import_properties(prj, &m, false);
    if m.is_page() {
        let definitions = m.clip.symbol_defs.len();
        let after = page_index(prj, page)?;
        // That of several pages has no parameter that could choose another.
        let variant = if m.kind == MacroKind::Pages { m.main_variant().to_string() } else { m.placed(prj, &values)?.variant };
        let inserted = macros::insert_pages(prj, after, &m, &values)?;
        let at = inserted.start;
        let pages: Vec<&str> = inserted.map(|i| prj.pages[i].name.as_str()).collect();
        let macro_box = prj.pages[at].macro_boxes.first().map(|b| b.id);
        return Ok(json!({ "page": prj.pages[at].name, "pages": pages, "macro_box": macro_box, "variant": variant, "symbol_definitions": definitions }));
    }
    let page = editable(prj, page)?;
    place_window(prj, page, &m, &values, at, |_| ())
}

/// A window macro put on the page at `at` as a macro box, its drawing changed by `edit`.
fn place_window(prj: &mut Project, page: usize, m: &macros::Macro, values: &std::collections::BTreeMap<String, String>, at: P, edit: impl FnOnce(&mut ops::Clip)) -> Result<Value, String> {
    let m = m.for_page(&prj.pages[page]);
    let mut placed = m.placed(prj, values)?;
    edit(&mut placed.clip);
    let definitions = placed.clip.symbol_defs.len();
    let ids = ops::paste(prj, page, &placed.clip, at);
    let macro_box = macro_boxes::record(prj, page, &m, values, &ids);
    let wires = macro_boxes::connect(prj, page, macro_box, &m, &ids, false);
    Ok(json!({ "ids": ids, "macro_box": macro_box, "variant": placed.variant, "representation": m.representation_key(), "symbol_definitions": definitions, "wires": wires }))
}

/// The panel layout of a macro placed into the enclosure (id) a mounting layout shows.
fn place_panel_macro(prj: &mut Project, m: &macros::Macro, values: &std::collections::BTreeMap<String, String>, enclosure: u64, at: P) -> Result<Value, String> {
    let pm = m.panel(values).ok_or_else(|| tr_fmt!("Macro {} has no panel layout representation", m.name))?;
    let ei = prj.layout.enclosures.iter().position(|e| e.id == enclosure).ok_or_else(|| tr("The mounting layout shows no enclosure").to_string())?;
    let face = pm.face;
    let ids = panel::insert_macro(prj, ei, &pm, face, at);
    Ok(json!({ "enclosure": prj.layout.enclosures[ei].name, "items": ids, "representation": macros::PANEL_2D }))
}

/// The planned devices of a macro added to a pre-planning segment; a tag the segment has is left out.
fn plan_macro(prj: &mut Project, m: &macros::Macro, values: &std::collections::BTreeMap<String, String>, segment: &str) -> Result<Value, String> {
    let planned = m.planned(values).ok_or_else(|| tr_fmt!("Macro {} has no pre-planning representation", m.name))?;
    let id = super::preplanning::find(prj, segment)?;
    let s = openecraft_core::preplanning::segment_mut(prj, id).ok_or_else(|| tr("Unknown segment").to_string())?;
    let mut added = Vec::new();
    for d in planned {
        if !s.devices.iter().any(|x| x.tag == d.tag) {
            added.push(d.tag.clone());
            s.devices.push(openecraft_core::preplanning::unlinked(d));
        }
    }
    Ok(json!({ "segment": segment, "planned": added, "representation": macros::PREPLANNING }))
}

fn set_macro_representation(prj: &Project, a: &Args) -> Result<Value, String> {
    let lib = MacroLibrary::from_json(a.req("macro"))?;
    // With its variants, which `pick` leaves out.
    let picked = lib.pick(a.str("name"), "")?;
    let mut m = lib.get(&picked.name).cloned().unwrap_or(picked);
    let kind = a.req("representation").trim().to_string();
    let ids: BTreeSet<u64> = a.ids("ids").into_iter().collect();
    let page = || a.str("page").filter(|s| !s.trim().is_empty()).ok_or_else(|| tr_fmt!("The representation {} needs a page", kind)).and_then(|page| page_index(prj, page));
    let mut r = macros::MacroRepresentation { kind: kind.clone(), ..Default::default() };
    match kind.as_str() {
        macros::MULTI_LINE | macros::SINGLE_LINE => {
            let i = page()?;
            if !prj.drawn_by_hand(&prj.pages[i]) {
                return Err(tr_fmt!("Page {} is no drawing", prj.pages[i].name));
            }
            let captured = macros::capture(prj, i, (!ids.is_empty()).then_some(&ids), &m.name)?;
            for d in captured.properties {
                if !m.properties.iter().any(|e| e.key == d.key) {
                    m.properties.push(d);
                }
            }
            r.clip = captured.clip;
        }
        macros::PANEL_2D => {
            let i = page()?;
            let PageKind::Mounting(enclosure) = prj.pages[i].kind else {
                return Err(tr_fmt!("Page {} is no mounting layout", prj.pages[i].name));
            };
            let e = prj.layout.enclosures.iter().find(|e| e.id == enclosure).ok_or_else(|| tr("The mounting layout shows no enclosure").to_string())?;
            let ids: Vec<u64> = ids.into_iter().collect();
            let mut pm = panel::macro_from_items(e, &ids, &m.name).ok_or_else(|| tr_fmt!("No items to save in {}", m.name))?;
            // Their tags stay, so that a placeholder in them names the device of the other types.
            for (item, src) in pm.items.iter_mut().zip(e.items.iter().filter(|x| ids.contains(&x.id))) {
                item.set_tag(src.tag.clone());
            }
            r.panel = Some(pm);
        }
        macros::PREPLANNING => {
            let segment = a.str("segment").filter(|s| !s.trim().is_empty()).ok_or_else(|| tr("The representation preplanning needs a segment").to_string())?;
            let id = super::preplanning::find(prj, segment)?;
            r.planned = openecraft_core::preplanning::segment(prj, id).map(|s| s.devices.iter().cloned().map(openecraft_core::preplanning::unlinked).collect()).unwrap_or_default();
        }
        _ => return Err(tr_fmt!("Unknown representation type: {}", kind)),
    }
    let replaced = m.set_representation(r)?;
    Ok(json!({ "macro": m, "representations": m.representation_keys(), "replaced": replaced }))
}

fn set_macro_values(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let id = a.int("macro_box").and_then(|id| u64::try_from(id).ok()).unwrap_or_default();
    let found = prj.pages.iter().position(|pg| pg.macro_boxes.iter().any(|b| b.id == id));
    let page = found.ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr("Unknown macro box").to_string()))?;
    if !prj.drawn_by_hand(&prj.pages[page]) {
        return Err(generated(prj, page));
    }
    placement_ops::released(prj, [page])?;
    let lib = match a.str("macro").filter(|m| !m.trim().is_empty()) {
        Some(text) => MacroLibrary::from_json(text)?,
        None => MacroLibrary::default(),
    };
    let mut set = given_values(a, "values")?;
    match a.str("preset").map(str::trim).filter(|p| !p.is_empty()) {
        Some(name) => {
            let b = prj.pages[page].macro_boxes.iter().find(|b| b.id == id).cloned().unwrap_or_default();
            let found = macro_boxes::to_change(prj, &lib, &b).map(|m| (m, m.value_sets.iter().find(|v| v.name == name)));
            // Without a macro the change says so.
            if let Some((m, preset)) = found {
                let preset = preset.ok_or_else(|| tr_fmt!("Macro {} has no value set {}", m.name, name))?;
                let now = openecraft_core::macro_class::choice::with_set(m, &b.values, preset);
                let gone = b.values.keys().filter(|n| !now.contains_key(*n));
                for (name, value) in now.iter().map(|(n, v)| (n, Some(v.clone()))).chain(gone.map(|n| (n, None))) {
                    set.entry(name.clone()).or_insert(value);
                }
            }
        }
        None if a.value("values").is_none() => return Err(tr("Give values or a value set").into()),
        None => {}
    }
    let done = macro_boxes::set_values_from(prj, &lib, page, id, &set)?;
    let b = prj.pages[page].macro_boxes.iter().find(|b| b.id == id).cloned().unwrap_or_default();
    let overwritten: Vec<Value> = done.overwritten.iter().map(|o| json!({ "id": (o.item != 0).then_some(o.item), "device": o.device, "property": o.property, "value": o.value })).collect();
    Ok(json!({
        "macro_box": id, "macro": b.name, "variant": done.variant, "values": b.values, "ids": b.items,
        "added": done.added, "removed": done.removed, "removed_devices": done.removed_devices, "overwritten": overwritten, "left": done.left,
    }))
}

fn set_macro_box_items(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let id = a.int("macro_box").and_then(|id| u64::try_from(id).ok()).unwrap_or_default();
    let page = prj.pages.iter().position(|pg| pg.macro_boxes.iter().any(|b| b.id == id)).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr("Unknown macro box").to_string()))?;
    if !prj.drawn_by_hand(&prj.pages[page]) {
        return Err(generated(prj, page));
    }
    placement_ops::released(prj, [page])?;
    let [add, release] = ["add", "release"].map(|name| a.ids(name).into_iter().collect::<BTreeSet<u64>>());
    if add.is_empty() && release.is_empty() {
        return Err(tr("Give items to add or to release").into());
    }
    let changed = macro_boxes::set_items(prj, page, id, &add, &release)?;
    let items = prj.pages[page].macro_boxes.iter().find(|b| b.id == id).map(|b| macro_boxes::live_items(&prj.pages[page], b)).unwrap_or_default();
    Ok(json!({ "macro_box": id, "page": prj.pages[page].name, "changed": changed, "ids": items }))
}

/// Puts the version and source given in `a` into `data`; what is not given stays.
fn given_data(a: &Args, data: &mut macros::MacroData) {
    for (name, field) in data.fields_mut() {
        if let Some(given) = a.str(name) {
            *field = given.trim().to_string();
        }
    }
}

fn set_macro_box_data(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let id = a.int("macro_box").and_then(|id| u64::try_from(id).ok()).unwrap_or_default();
    let found = prj.pages.iter().enumerate().find_map(|(page, pg)| Some((page, pg.macro_boxes.iter().find(|b| b.id == id)?)));
    let (page, b) = found.ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr("Unknown macro box").to_string()))?;
    let (mut data, mut description) = (b.data.clone(), b.description.clone());
    if !prj.drawn_by_hand(&prj.pages[page]) {
        return Err(generated(prj, page));
    }
    placement_ops::released(prj, [page])?;
    given_data(a, &mut data);
    if let Some(given) = a.str("description") {
        description = given.trim().to_string();
    }
    let out = json!({ "macro_box": id, "page": prj.pages[page].name, "version": data.version, "source_project": data.source_project, "reference": data.reference, "description": description });
    macro_boxes::set_data(prj, page, id, data, description)?;
    Ok(out)
}

fn remove_macro_boxes(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let name = a.str("name").map(str::trim).filter(|n| !n.is_empty());
    let one = a.int("macro_box").map(|id| u64::try_from(id).unwrap_or_default());
    if one.is_none() && name.is_none() && !a.flag("all") {
        return Err(tr("Give a macro box, the name of a macro or all").into());
    }
    let asked = |b: &openecraft_core::macro_boxes::MacroBox| one.map_or_else(|| name.is_none_or(|n| b.name == n), |id| b.id == id);
    let found: Vec<(usize, u64)> = macro_boxes::all(prj).into_iter().filter(|(_, b)| asked(b)).map(|(page, b)| (page, b.id)).collect();
    if one.is_some() {
        let (page, _) = found.first().ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr("Unknown macro box").to_string()))?;
        placement_ops::released(prj, [*page])?;
    }
    let kept = openecraft_core::collab::held::read_only(prj).shut_pages(prj);
    let (mut removed, mut locked) = (Vec::new(), 0);
    for (page, id) in found {
        if (one.is_none() && kept.contains(&prj.pages[page].id)) || placement_ops::released(prj, [page]).is_err() {
            locked += 1;
        } else if macro_boxes::remove(prj, page, id) {
            removed.push(id);
        }
    }
    Ok(json!({ "removed": removed, "locked": locked }))
}

fn macro_update_schemes(prj: &Project) -> Value {
    let schemes = macro_boxes::schemes::schemes(prj).into_iter().map(|s| {
        // Whether the versions differ is known only with the library of the update.
        let boxes = macro_boxes::all(prj).into_iter().filter(|(page, b)| macro_boxes::schemes::names_fit(s, prj, &prj.pages[*page], b)).count();
        let standard = prj.resolve(UPDATE_SCHEME, &s.name).map(|r| r.standard);
        json!({ "name": s.name, "macros": s.macros, "pages": s.pages, "new_version": s.new_version, "boxes": boxes, "unmatched": macro_boxes::schemes::unmatched(prj, s), "standard": standard })
    });
    json!({ "schemes": schemes.collect::<Vec<_>>() })
}

fn set_macro_update_scheme(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let name = a.req("name").trim();
    if a.flag("remove") {
        macro_boxes::schemes::remove_scheme(prj, name)?;
        return Ok(macro_update_schemes(prj));
    }
    let mut scheme = prj.library_macro_update_scheme(name).cloned().unwrap_or_else(|| MacroUpdateScheme { name: name.into(), ..Default::default() });
    for (key, list) in [("macros", &mut scheme.macros), ("pages", &mut scheme.pages)] {
        if let Some(given) = a.value(key).filter(|v| !v.is_null()) {
            *list = serde_json::from_value(given.clone()).map_err(|_| tr_fmt!("{} needs a list of names", key))?;
        }
    }
    if a.value("new_version").is_some_and(|v| !v.is_null()) {
        scheme.new_version = a.flag("new_version");
    }
    macro_boxes::schemes::set_scheme(prj, scheme)?;
    Ok(macro_update_schemes(prj))
}

fn update_macro(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let (m, lib) = macro_asked(prj, a)?;
    let whole = macros::as_kept(&m);
    // The standard that decides on the macro, whatever was given; null: none.
    let standard = macros::of_standards(prj, &m.name).and_then(|_| prj.resolve(macros::LIBRARY_KIND, &m.name)).map(|r| r.standard.to_string());
    // With one, the project's copy is not what the boxes were placed from.
    let had = match standard {
        Some(_) => macro_boxes::all(prj).into_iter().filter(|(_, b)| b.name == m.name).filter_map(|(_, b)| macro_boxes::origin(prj, b)).map(macros::as_kept).find(|had| *had != whole),
        None => macros::kept(prj, &m.name).cloned(),
    };
    let differences = had.map(|had| macro_diff(&had, &whole)).unwrap_or_default();
    let name = m.name;
    let scheme = match a.str("scheme").map(str::trim).filter(|s| !s.is_empty()) {
        Some(scheme) => Some(macro_boxes::schemes::scheme(prj, scheme)?.clone()),
        None => None,
    };
    let choice = macro_boxes::Choice { name: Some(&name), scheme: scheme.as_ref() };
    let limits = openecraft_core::collab::held::read_only(prj);
    let (kept, left) = openecraft_core::collab::kept_boxes(prj, &lib, choice, &[&limits]);
    let done = macro_boxes::update_except(prj, &lib, choice, &kept);
    let mut told = json!({ "macro": name, "standard": standard, "differences": differences, "updated": done.updated, "locked": done.locked, "refused": done.refused, "pages": done.pages, "kept_by_working_sections": done.held, "data_replaced": done.data_replaced });
    if let Some((_, why)) = left {
        told["kept_because"] = why.into();
    }
    Ok(told)
}

/// The list in the `items` array of the parameter `name`; its defaults and values may be numbers and booleans.
fn macro_items<T: serde::de::DeserializeOwned>(a: &Args, name: &str) -> Result<Option<Vec<T>>, String> {
    let Some(given) = a.value(name) else { return Ok(None) };
    let mut items = given.get("items").filter(|v| v.is_array()).ok_or_else(|| tr_fmt!("{} needs an items array", name))?.clone();
    for item in items.as_array_mut().into_iter().flatten().filter_map(Value::as_object_mut) {
        for key in ["default", "value", "count", "enable"] {
            if let Some(value) = item.get_mut(key) {
                *value = json!(input_text(value)?);
            }
        }
        for key in ["values", "structure"] {
            match item.get_mut(key) {
                Some(Value::Array(list)) => {
                    for value in list {
                        *value = json!(input_text(value)?.unwrap_or_default());
                    }
                }
                Some(Value::Object(by_name)) => {
                    for value in by_name.values_mut() {
                        *value = json!(input_text(value)?.unwrap_or_default());
                    }
                }
                _ => {}
            }
        }
    }
    serde_json::from_value(items).map(Some).map_err(|e| e.to_string())
}

fn define_macro(prj: &Project, a: &Args) -> Result<Value, String> {
    use openecraft_core::model::macro_class::{Child, ChildKind};
    let mut lib = MacroLibrary::from_json(a.req("macro"))?;
    let mut m = lib.get(&lib.pick(a.str("name"), "")?.name).cloned().unwrap_or_default();
    if let Some(list) = macro_items(a, "parameters")? {
        m.parameters = list;
    }
    if let Some(list) = macro_items(a, "combinations")? {
        m.combinations = list;
    }
    if let Some(list) = macro_items(a, "bindings")? {
        m.bindings = list;
    }
    if let Some(list) = macro_items(a, "presets")? {
        m.value_sets = list;
    }
    if let Some(list) = macro_items(a, "components")? {
        m.components = list;
    }
    given_data(a, &mut m.data);
    if let Some(d) = a.str("description") {
        m.description = d.trim().to_string();
    }
    let wanted = a.str("variant").map(str::trim).filter(|v| !v.is_empty() && *v != m.main_variant()).map(str::to_string);
    let (clip, children) = match wanted {
        None => (&m.clip, &mut m.children),
        Some(name) => m.variants.iter_mut().find(|v| v.name == name).map(|v| (&v.clip, &mut v.children)).ok_or_else(|| tr_fmt!("There is no variant {}", name))?,
    };
    for (key, id) in a.value("children").and_then(Value::as_object).into_iter().flatten() {
        // The item has one key: a new one takes the place of the one it was given.
        let Some(item) = id.as_u64() else {
            children.remove(key);
            continue;
        };
        let kind = if clip.symbols.iter().any(|s| s.id == item) {
            ChildKind::Symbol
        } else if clip.texts.iter().any(|t| t.id == item) {
            ChildKind::Text
        } else {
            return Err(tr_fmt!("The macro has no symbol or text with id {}", item));
        };
        let child = Child { kind, item };
        children.retain(|_, c| *c != child);
        children.insert(key.clone(), child);
    }
    m.name_children();
    let mut problems = m.problems(prj);
    // The others may contain the macro as it is now, also when a standard has one of its name.
    lib.upsert(m.clone());
    problems.extend(components::problems(&|name| if name == m.name { lib.get(name) } else { macros::find(prj, &lib, name) }, &m));
    if !problems.is_empty() {
        return Err(problems.join("\n"));
    }
    let children: Vec<Value> = std::iter::once((m.main_variant(), &m.clip, &m.children))
        .chain(m.variants.iter().map(|v| (v.name.as_str(), &v.clip, &v.children)))
        .flat_map(|(variant, clip, children)| {
            children.iter().map(move |(key, c)| {
                let symbol = clip.symbols.iter().find(|s| c.kind == ChildKind::Symbol && s.id == c.item);
                let text = clip.texts.iter().find(|t| c.kind == ChildKind::Text && t.id == c.item);
                json!({ "variant": variant, "key": key, "id": c.item, "symbol": symbol.map(|s| &s.sym), "tag": symbol.map(|s| &s.tag), "text": text.map(|t| &t.text) })
            })
        })
        .collect();
    let presets: Vec<&str> = m.value_sets.iter().map(|v| v.name.as_str()).collect();
    Ok(json!({ "parameters": m.parameter_list(), "combinations": m.combinations, "bindings": m.bindings, "components": m.components, "presets": presets, "children": children, "placeholders": m.placeholders(), "macro": m }))
}

fn define_macro_box(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = editable(prj, a.req("page"))?;
    let name = a.req("name").trim();
    if name.is_empty() {
        return Err(tr("The macro needs a name").into());
    }
    let representation = match a.str("representation").map(str::trim).unwrap_or_default() {
        "" => String::new(),
        k @ (macros::MULTI_LINE | macros::SINGLE_LINE) => k.to_string(),
        k => return Err(tr_fmt!("Unknown representation type: {}", k)),
    };
    let ids: BTreeSet<u64> = a.ids("ids").into_iter().collect();
    let mut m = macros::capture(prj, i, Some(&ids), name)?;
    m.variant = a.str("variant").map(str::trim).filter(|v| *v != macros::FIRST_VARIANT).unwrap_or_default().to_string();
    m.representation = representation;
    let id = macro_boxes::record(prj, i, &m, &Default::default(), &ids);
    let mut data = macros::MacroData::default();
    given_data(a, &mut data);
    macro_boxes::set_data(prj, i, id, data, a.str("description").unwrap_or_default().trim().to_string())?;
    Ok(json!({ "macro_box": id, "page": prj.pages[i].name, "macro": m.name, "variant": m.main_variant() }))
}

fn generate_macros(prj: &Project) -> Result<Value, String> {
    let lib = macro_boxes::generate(prj)?;
    let names: Vec<&str> = lib.macros.iter().map(|m| m.name.as_str()).collect();
    let files: Vec<String> = macro_boxes::macro_files(&lib).into_iter().map(|(f, _)| f).collect();
    Ok(json!({ "macros": names, "files": files, "library": lib }))
}

/// Gives the window macro `m` the insertion handle `a` states, if any.
pub fn given_handle(a: &Args, m: &mut macros::Macro) -> Result<(), String> {
    match (a.num("handle_x"), a.num("handle_y")) {
        (None, None) => Ok(()),
        (Some(x), Some(y)) if m.kind == MacroKind::Window && x.is_finite() && y.is_finite() => {
            m.clip.anchor = Some(p(x, y));
            Ok(())
        }
        _ => Err(tr("An insertion handle has both handle_x and handle_y and is for a macro of items of a page").into()),
    }
}

/// The macro `name` of what the parameters `page`, `pages` and `ids` of `make_macro` and `save_macro` give.
pub fn captured_macro(prj: &Project, a: &Args, name: &str) -> Result<macros::Macro, String> {
    let mut pages = vec![page_index(prj, a.req("page"))?];
    for i in super::devices::page_list(prj, a.str("pages"))? {
        if !pages.contains(&i) {
            pages.push(i);
        }
    }
    let ids: BTreeSet<u64> = a.ids("ids").into_iter().collect();
    match (ids.is_empty(), pages.len()) {
        (true, _) => macros::capture_pages(prj, &pages, name),
        (false, 1) => macros::capture(prj, pages[0], Some(&ids), name),
        (false, _) => Err(tr("Give either ids or pages: a macro of several pages holds them whole").into()),
    }
}

fn make_macro(prj: &Project, a: &Args) -> Result<Value, String> {
    let name = a.req("name").trim();
    if name.is_empty() {
        return Err(tr("The macro needs a name").into());
    }
    let mut m = captured_macro(prj, a, name)?;
    m.category = a.str("category").unwrap_or_default().trim().to_string();
    if let Some(d) = a.str("description") {
        m.description = d.to_string();
    }
    given_data(a, &mut m.data);
    given_handle(a, &mut m)?;
    Ok(json!({ "macro": m, "kind": m.kind_key(), "placeholders": m.placeholders() }))
}

fn place_part(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let number = a.req("part").trim().to_string();
    let db = parts::PartsDb::default();
    let part = parts::find_part(prj, None, &number).map(std::borrow::Cow::into_owned);
    let part = part.ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown part: {}", number)))?;
    let i = editable(prj, a.req("page"))?;
    let pos = on_page(prj, i, num(a, "x").unwrap_or_default(), num(a, "y").unwrap_or_default())?;
    let key = a.str("variant");
    let rot = rotation(a)?.unwrap_or(0);
    let tag = entered_tag(prj, i, pos, a)?;
    let tag = tag.as_deref();
    // The maker's macro has its own tags: with a tag the function of that device is placed.
    if let Some(m) = (key.is_none() && tag.is_none()).then(|| openecraft_core::part_macros::schematic(prj, &db, &number)).flatten() {
        openecraft_core::macros::import_properties(prj, &m, false);
        let note = macro_boxes::other_in_standard(prj, &m);
        let mut out = place_window(prj, i, &m, &Default::default(), pos, |clip| clip.transform(rot, a.flag("mirror")))?;
        if let Some(note) = note {
            out["note"] = json!(note);
        }
        out["part"] = json!(number);
        out["macro"] = json!(m.name);
        let device = prj.pages[i].symbols.iter().filter(|s| out["ids"].as_array().is_some_and(|ids| ids.contains(&json!(s.id)))).find(|s| parts::main_row(prj, &s.tag, &number).is_some()).map(|s| s.tag.clone());
        if let Some(device) = device {
            out["accessories"] = json!(super::devices::accessories_added(prj, &device, &[]));
            out["offered_accessories"] = json!(super::devices::offered(prj, &db, &device));
            out["tag"] = json!(device);
        }
        return Ok(out);
    }
    let selected = match key {
        Some(key) => part.eplan_variant(key),
        None if part.chosen_function().is_some() => None,
        None => part.chosen_eplan_variant().or_else(|| part.eplan_variants.iter().map(|v| v.as_ref()).find(|v| v["function_type"].as_u64() == Some(1))),
    };
    if let Some((variant, mut m)) = selected.and_then(openecraft_core::macros::eplan_window_of) {
        if tag.is_some() {
            return Err(tr("A multi-device window carries its own device tags").into());
        }
        m.clip.transform(rot, a.flag("mirror"));
        openecraft_core::symlib::ema::install(&mut prj.symbols, &[variant]);
        let values = Default::default();
        let ids = ops::paste(prj, i, &m.resolve(&values), pos);
        let macro_box = macro_boxes::record(prj, i, &m, &values, &ids);
        let wires = macro_boxes::connect(prj, i, macro_box, &m, &ids, false);
        return Ok(json!({"part":number,"ids":ids,"macro":m.name,"wires":wires}));
    }
    let poles = openecraft_core::unplaced::lacks_poles(&part);
    let built_in = poles.as_ref().filter(|p| key == Some(p.symbol)).map(|p| (p.symbol, p.pins.clone()));
    let choice = built_in.or(openecraft_core::symlib::ema::part_symbol_for_card(prj, &part, key, tag));
    let (symbol, pins) = match (choice, key) {
        (Some(found), _) => found,
        (None, None) => openecraft_core::unplaced::part_symbol(&part).ok_or_else(|| tr_fmt!("Part {} has no function with a symbol", number))?,
        (None, Some(key)) => variant_symbol(prj, &part, key)?,
    };
    let def = symbol_def(prj, symbol)?;
    if let (Some(tag), Some(c)) = (tag, &def.plc_channel) {
        if prj.channel_placed(tag, &c.family, c.input, c.index) {
            return Err(tr_fmt!("{} is already placed on PLC card {}", c.designation, tag));
        }
    }
    let ctx = PlaceCtx { plc_article: Some(number.clone()), ..tag.map(|tag| PlaceCtx::of_tag(&def, tag)).unwrap_or_default() };
    let mut sym = ops::new_symbol(prj, i, &ctx, &def, pos, rot, a.flag("mirror"));
    if let Some(tag) = tag {
        sym.set_tag(tag);
    }
    if pins.len() == sym.pins.len() {
        sym.pins = pins;
    }
    let id = sym.id;
    let mut out = symbol_json(prj, &prj.symbol_table(), &sym);
    out["part"] = json!(number);
    if let Some(p) = poles.filter(|p| key.is_none() && p.symbol != symbol) {
        out["note"] = json!(tr_fmt!("The imported symbol of {} lacks connection points of its poles: {}. The variant {} places the built-in symbol with all poles.", number, p.missing.join(" "), p.symbol));
        out["missing_poles"] = json!(p.missing);
        out["built_in_symbol"] = json!(p.symbol);
    }
    prj.pages[i].symbols.push(sym);
    let device = prj.pages[i].symbols.last().map(|s| s.tag.clone()).unwrap_or_default();
    let had = super::devices::row_ids(prj, &device);
    parts::assign_placed_function_part(prj, &db, i, id, &number);
    out["accessories"] = json!(super::devices::accessories_added(prj, &device, &had));
    out["offered_accessories"] = json!(super::devices::offered(prj, &db, &device));
    let cut = routing::insert_into_wires(prj, i, &BTreeSet::from([id]));
    if cut > 0 {
        out["wires_cut"] = json!(cut);
    }
    Ok(out)
}

/// A symbol of the project that is no EPLAN variant of the part, placed for it.
fn variant_symbol(prj: &Project, part: &parts::Part, key: &str) -> Result<(&'static str, Vec<String>), String> {
    use openecraft_core::unplaced::part_symbol_as;
    part_symbol_as(prj, part, key).map_err(|mismatch| symbol_refused(part, key, mismatch))
}

/// Why the symbol `key` cannot stand for the part or one of its functions.
pub(super) fn symbol_refused(part: &parts::Part, key: &str, mismatch: openecraft_core::unplaced::Mismatch) -> String {
    use openecraft_core::unplaced::Mismatch;
    match mismatch {
        Mismatch::Unknown => tr_fmt!("{} is no EPLAN variant of part {} and no symbol of the project", key, part.number),
        Mismatch::Pins(pins) => {
            let functions: Vec<String> = part.functions.iter().map(|f| f.pin_list().join(" ")).filter(|p| !p.is_empty()).collect();
            tr_fmt!("The connection points of symbol {} ({}) are not those of a function of part {} ({})", key, pins.join(" "), part.number, functions.join(" / "))
        }
    }
}

fn update_symbol(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let symbols = prj.symbol_table();
    let i = editable(prj, a.req("page"))?;
    let id = a.int("id").unwrap_or_default() as u64;
    let placed = prj.pages[i].symbols.iter().find(|x| x.id == id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No symbol with id {}", id)))?;
    let old = placed.pos;
    let to = match (num(a, "x"), num(a, "y")) {
        (None, None) => old,
        (x, y) => given_only(a, old, symbol_on_page(prj, i, placed, x.unwrap_or(old.x.into()), y.unwrap_or(old.y.into()))?),
    };
    // A tag typed like in the editor: the structure in effect where the symbol ends up completes it.
    let tag = match a.str("tag") {
        Some(t) => {
            ops::check_tag_in(&prj.structures.notation, t)?;
            Some(openecraft_core::structure::complete_at(&prj.pages[i], to, t.trim()))
        }
        None => None,
    };
    let rot = rotation(a)?;
    // The label and the text of a further placement are those of its function.
    let placement = prj.pages[i].symbols.iter().any(|x| x.id == id && x.is_placement());
    let function = match placement && (a.str("label").is_some() || a.str("function_text").is_some()) {
        true => Some(prj.editable_function(id)?),
        false => None,
    };
    let dropped = match a.str("symbol") {
        Some(key) => routing::replace_symbol(prj, i, id, key)?,
        None => Vec::new(),
    };
    // A terminal whose key is refused is left as it was; one with a level of its own moves
    // to another strip only where its level is free there.
    let at = prj.pages[i].symbols.iter().position(|x| x.id == id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No symbol with id {}", id)))?;
    let terminal = !placement && symbols.get(&prj.pages[i].symbols[at].sym).is_some_and(|d| d.func == Func::Terminal);
    if let (true, Some(tag)) = (terminal, &tag) {
        openecraft_core::strips::check_strip_change(prj, i, at, tag)?;
    }
    let own = prj.pages[i].symbols[at].own_level();
    let keyed = a.str("label").is_some_and(|l| openecraft_core::strips::parse_key(l).1.is_some() || own.is_some());
    let backup = (terminal && keyed).then(|| prj.clone());
    // Scaled before it moves: a symbol that cannot be scaled is left as it is.
    if let Some(factor) = num_in(a, "scale", openecraft_core::symlib::SCALE_RANGE.0, openecraft_core::symlib::SCALE_RANGE.1)? {
        ops::set_symbol_scale(prj, i, id, factor)?;
    }
    if !to.same(old) {
        routing::move_selection(prj, i, &BTreeSet::from([id]), to - old);
        if tag.is_none() {
            openecraft_core::adoption::after_move(prj, i, &BTreeSet::from([id]));
        }
    }
    // Turned and mirrored with its wires.
    let s = prj.pages[i].symbols.iter().find(|x| x.id == id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No symbol with id {}", id)))?;
    let mirror = a.value("mirror").and_then(Value::as_bool).unwrap_or(s.mirror);
    routing::orient(prj, i, id, rot.unwrap_or(s.rot), mirror);
    let symbols = if a.value("scale").is_some() { prj.symbol_table() } else { symbols };
    // The function moves to the device of the tag with what is set on it (issue #1132).
    let retagged = match tag {
        Some(tag) => {
            let retagged = placement_ops::retag(prj, id, &tag)?;
            // Also one that is the adopted one: typed, it stays.
            if let Some(s) = prj.pages[i].symbols.iter_mut().find(|s| s.id == id) {
                s.adopted = false;
            }
            retagged
        }
        None => false,
    };
    let sym = prj.pages[i].symbols.iter_mut().find(|x| x.id == id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No symbol with id {}", id)))?;
    apply_symbol_params(sym, a)?;
    if !placement {
        let label = sym.label.clone();
        apply_function_params(sym, a, terminal);
        let renamed = sym.label != label;
        if !retagged {
            openecraft_core::model::plugs::relabelled(prj, id, &label);
        }
        if renamed {
            openecraft_core::references::join_order(prj, &[id].into());
        }
    } else if let Some(function) = function {
        let (page, at) = prj.pages.iter().enumerate().find_map(|(page, p)| p.symbols.iter().position(|x| x.id == function).map(|at| (page, at))).expect("the function is on a page");
        let terminal = symbols.get(&prj.pages[page].symbols[at].sym).is_some_and(|d| d.func == Func::Terminal);
        let label = prj.pages[page].symbols[at].label.clone();
        apply_function_params(&mut prj.pages[page].symbols[at], a, terminal);
        if prj.pages[page].symbols[at].label != label {
            openecraft_core::references::join_order(prj, &[function].into());
        }
        if terminal {
            terminal_label(prj, page, function, a)?;
        }
    }
    if terminal {
        if let Err(e) = terminal_label(prj, i, id, a) {
            if let Some(b) = backup {
                *prj = b;
            }
            return Err(e);
        }
    }
    let sym = prj.pages[i].symbols.iter().find(|x| x.id == id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No symbol with id {}", id)))?;
    let mut answer = symbol_json(prj, &symbols, sym);
    if let (false, Some(fields)) = (dropped.is_empty(), answer.as_object_mut()) {
        fields.insert("dropped_points".into(), json!(dropped.iter().map(|(id, designation)| json!({ "id": id, "designation": designation })).collect::<Vec<_>>()));
    }
    Ok(answer)
}

fn place_pin_label(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let symbols = prj.symbol_table();
    let i = editable(prj, a.req("page"))?;
    let id = a.int("id").unwrap_or_default() as u64;
    let si = prj.pages[i].symbols.iter().position(|x| x.id == id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No symbol with id {}", id)))?;
    let s = &prj.pages[i].symbols[si];
    let def = symbols.get(&s.sym).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown symbol: {}", s.sym)))?;
    let pin = a.req("pin");
    let pi = pins_of(&symbols, s).iter().position(|(label, _)| label == pin).ok_or_else(|| tr_fmt!("Symbol {} has no connection point {}", id, pin))?;
    let side = match a.str("side").unwrap_or("auto") {
        "auto" => None,
        name => Some(LabelSide::from_name(name).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown side: {}", name)))?),
    };
    let shift = p(num_in(a, "dx", -50.0, 50.0)?.unwrap_or(0.0), num_in(a, "dy", -50.0, 50.0)?.unwrap_or(0.0));
    // The poles of a single-line symbol on one point share the place of the first.
    let pi = openecraft_core::render::stack_head(&def, &prj.pages[i].symbols[si], pi);
    let s = &mut prj.pages[i].symbols[si];
    let label = PinPlacement { side: side.map(|x| x.in_symbol(s.rot, s.mirror)), offset: shift.untransform(s.rot, s.mirror) };
    s.set_pin_placement(pi, label);
    if pi == 0 {
        s.pin_label = None;
    }
    let s = &prj.pages[i].symbols[si];
    let place = openecraft_core::render::pin_label_places(prj, &openecraft_core::index::Index::build(prj), i, &def, s).into_iter().find(|l| l.pin == pi);
    Ok(json!({
        "id": id,
        "pin": pin,
        "auto": label.is_auto(),
        "side": place.as_ref().map(|l| l.side.on_page(s.rot, s.mirror).name()),
        "x": place.as_ref().map(|l| l.pos.x),
        "y": place.as_ref().map(|l| l.pos.y),
    }))
}

/// The function (page and index) whose connection points symbol `id` of page `page` shows.
fn point_owner(prj: &Project, page: usize, id: u64) -> Result<(usize, usize), String> {
    let s = prj.pages[page].symbols.iter().find(|x| x.id == id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No symbol with id {}", id)))?;
    let function = prj.function_of(s).id;
    prj.pages.iter().enumerate().find_map(|(page, p)| p.symbols.iter().position(|x| x.id == function).map(|i| (page, i))).ok_or_else(|| tr_fmt!("No symbol with id {}", function))
}

/// The pin of connection point `point` (a designation or `#id`) of symbol `s`.
fn point_pin(def: &symbols::SymbolDef, s: &SymbolInst, point: &str) -> Result<usize, String> {
    let by_id = point.strip_prefix('#').and_then(|n| n.parse::<u32>().ok()).and_then(|n| s.pin_of_point(n));
    (0..def.pins.len())
        .find(|&pin| s.point_value(def, pin, "designation").as_deref() == Some(point))
        .or(by_id.filter(|&pin| pin < def.pins.len()))
        .ok_or_else(|| tr_fmt!("Symbol {} has no connection point {}", s.id, point))
}

fn list_points(prj: &Project, a: &Args) -> Result<Value, String> {
    let page = page_index(prj, a.req("page"))?;
    let (fp, fi) = point_owner(prj, page, a.int("id").unwrap_or_default() as u64)?;
    let s = &prj.pages[fp].symbols[fi];
    let def = prj.symbol(&s.sym).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown symbol: {}", s.sym)))?;
    let points: Vec<Value> = (0..def.pins.len())
        .map(|pin| {
            let mut point = serde_json::Map::new();
            point.insert("id".into(), json!(s.point_id(pin)));
            point.insert("pin".into(), json!(pin + 1));
            for (name, _) in openecraft_core::points::ATTRIBUTES {
                point.insert((*name).into(), json!(s.point_value(&def, pin, name).unwrap_or_default()));
            }
            let set: Vec<&String> = s.point_values.get(&s.point_id(pin)).into_iter().flat_map(|v| v.keys()).collect();
            point.insert("set".into(), json!(set));
            Value::Object(point)
        })
        .collect();
    Ok(json!({ "function": s.id, "points": points }))
}

/// Sets attribute `attribute` of a connection point to `value`; empty drops the value set there.
fn set_point_property(prj: &mut Project, a: &Args, value: &str) -> Result<Value, String> {
    let page = editable(prj, a.req("page"))?;
    let id = a.int("id").unwrap_or_default() as u64;
    prj.editable_function(id)?;
    let (fp, fi) = point_owner(prj, page, id)?;
    let def = prj.symbol(&prj.pages[fp].symbols[fi].sym).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown symbol: {}", prj.pages[fp].symbols[fi].sym)))?;
    let s = &mut prj.pages[fp].symbols[fi];
    let pin = point_pin(&def, s, a.req("point"))?;
    let attribute = a.req("attribute");
    s.set_point_value(pin, attribute, value)?;
    Ok(json!({ "function": s.id, "id": s.point_id(pin), "attribute": attribute, "value": s.point_value(&def, pin, attribute) }))
}

fn place_contact_image(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let symbols = prj.symbol_table();
    let i = editable(prj, a.req("page"))?;
    let id = a.int("id").unwrap_or_default() as u64;
    let si = prj.pages[i].symbols.iter().position(|x| x.id == id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No symbol with id {}", id)))?;
    let def = symbols.get(&prj.pages[i].symbols[si].sym).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown symbol: {}", prj.pages[i].symbols[si].sym)))?;
    let image = |prj: &Project| render::contact_image(prj, &openecraft_core::index::Index::build(prj), i, &def, &prj.pages[i].symbols[si]);
    let now = image(prj).ok_or_else(|| tr_fmt!("Symbol {} draws no contact image", id))?;
    let place = match a.str("place").map(str::trim) {
        None => None,
        Some("auto") => Some(None),
        Some(code) => Some(Some(ContactImagePlace::from_code(code).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown setting: {}", code)))?)),
    };
    let (x, y) = (num_in(a, "x", -500.0, 500.0)?, num_in(a, "y", -500.0, 500.0)?);
    let s = &mut prj.pages[i].symbols[si];
    if let Some(place) = place {
        s.contact_image_place = place;
    }
    let at = now.origin - s.pos;
    s.contact_image_offset = (x.is_some() || y.is_some()).then(|| p(x.unwrap_or(at.x), y.unwrap_or(at.y)));
    let s = &prj.pages[i].symbols[si];
    let (place, by_hand) = (s.contact_image_place.map_or("auto", ContactImagePlace::code), s.contact_image_offset.is_some());
    let image = image(prj).ok_or_else(|| tr_fmt!("Symbol {} draws no contact image", id))?;
    Ok(json!({ "id": id, "place": place, "by_hand": by_hand, "x": image.origin.x, "y": image.origin.y, "rows": image.rows.len() }))
}

fn set_pin_connection_directions(prj:&mut Project,a:&Args)->Result<Value,String> {
    let key=a.req("symbol");
    let pin=int_in(a,"pin",0,u32::MAX.into())?.unwrap_or(0) as usize;
    let mut mask=0;
    for direction in a.req("directions").split(',').map(str::trim) {
        mask|=match direction {"up"=>1,"right"=>2,"down"=>4,"left"=>8,"all"=>15,"none"=>0,_=>return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown connection direction: {}",direction)))};
    }
    prj.refuse_shadowed("symbol", key)?;
    let symbol=prj.symbols.iter_mut().find(|s|s.key==key).ok_or_else(||crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown user symbol: {}",key)))?;
    if pin>=symbol.pins.len() {return Err(tr_fmt!("Connection point index {} is out of range",pin));}
    if mask==15 {symbol.pin_directions.remove(&pin);} else {symbol.pin_directions.insert(pin,mask);}
    Ok(json!({"symbol":key,"pin":pin,"directions":mask}))
}

fn set_pin_designation_side(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let key = a.req("symbol");
    let pin = int_in(a, "pin", 0, u32::MAX.into())?.unwrap_or(0) as usize;
    let side = match a.req("side").trim() {
        "auto" => None,
        name => Some(LabelSide::from_name(name).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown side: {}", name)))?),
    };
    prj.refuse_shadowed("symbol", key)?;
    let symbol = prj.symbols.iter_mut().find(|s| s.key == key).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown user symbol: {}", key)))?;
    if pin >= symbol.pins.len() {
        return Err(tr_fmt!("Connection point index {} is out of range", pin));
    }
    match side {
        Some(side) => symbol.pin_label_sides.insert(pin, side),
        None => symbol.pin_label_sides.remove(&pin),
    };
    Ok(json!({ "symbol": key, "pin": pin, "side": side.map_or("auto", LabelSide::name) }))
}

fn set_symbol_junction_paths(prj:&mut Project,a:&Args)->Result<Value,String> {
    let key=a.req("symbol");
    let value=a.value("paths").expect("required object");
    for name in value.as_object().expect("checked object").keys() {
        if !["links","directed"].contains(&name.as_str()) {return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown parameter: {}",name)));}
    }
    let invalid=||tr("Junction paths need distinct valid connection point indexes").to_string();
    let links:Vec<(usize,usize)>=serde_json::from_value(value["links"].clone()).map_err(|_|invalid())?;
    let directed=match value.get("directed") {Some(v)=>v.as_bool().ok_or_else(invalid)?,None=>true};
    prj.refuse_shadowed("symbol", key)?;
    let symbol=prj.symbols.iter_mut().find(|s|s.key==key).ok_or_else(||crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown user symbol: {}",key)))?;
    if symbol.func!=Func::Junction {return Err(tr_fmt!("Symbol {} is not a junction",key));}
    if links.iter().any(|&(a,b)| a==b || a>=symbol.pins.len() || b>=symbol.pins.len()) {return Err(invalid());}
    symbol.bridges=links;
    symbol.directed_junction=directed;
    Ok(json!({"symbol":key,"directed":directed,"links":symbol.bridges}))
}

fn add_wire(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = editable(prj, a.req("page"))?;
    let pts = raw_points(a, "points").into_iter().map(|[x, y]| on_page(prj, i, x, y)).collect::<Result<Vec<P>, String>>()?;
    if pts.len() < 2 {
        return Err(tr("A wire needs at least two points").to_string());
    }
    let ids = push_path(prj, i, &pts,wire_policy(a.str("junction_policy").unwrap_or("inherit"))?);
    if ids.is_empty() {
        return Err(tr("The wire has no length").to_string());
    }
    color_new_wires(prj, i, &ids, a)?;
    Ok(json!({ "ids": ids }))
}

fn connect(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let symbols = prj.symbol_table();
    let i = editable(prj, a.req("page"))?;
    let (from, to) = wire_ends(prj, &symbols, &prj.pages[i], a.req("from"), a.req("to"))?;
    let mut pts = vec![from];
    for [x, y] in raw_points(a, "via") {
        pts.push(on_page(prj, i, x, y)?);
    }
    pts.push(to);
    let path = orthogonal(&pts);
    let ids = push_path(prj, i, &path,wire_policy(a.str("junction_policy").unwrap_or("inherit"))?);
    color_new_wires(prj, i, &ids, a)?;
    Ok(json!({ "ids": ids, "points": path.into_iter().map(xy).collect::<Vec<_>>() }))
}

/// Gives the wires `ids` just drawn on page `page` the colour of the parameters.
fn color_new_wires(prj: &mut Project, page: usize, ids: &[u64], a: &Args) -> Result<(), String> {
    let Some(color) = a.str("color").map(|v| wire_color(prj, v)).transpose()? else { return Ok(()) };
    for w in prj.pages[page].wires.iter_mut().filter(|w| ids.contains(&w.id)) {
        w.color = color.clone();
    }
    Ok(())
}

/// The number of the connection of the wire `id` on the page `page`: that of the points on the
/// wire itself when they agree, else of the connection (the netlist is built only then).
fn wire_number(prj: &Project, page: usize, id: u64) -> String {
    let points = conndef::definition_points_of(&conndef::Index::new(prj, [page]), &[(page, id)]);
    let own = conndef::values_of(&points).number.text;
    let agree = points.iter().all(|c| c.number.is_empty() || c.number == own);
    if (!own.is_empty() && agree) || !prj.pages.iter().flat_map(|pg| &pg.conn_defs).any(|c| !c.number.is_empty()) {
        return own;
    }
    let open = openecraft_core::netlist::Netlist::build(prj, false);
    openecraft_core::wirenum::unit_of_wire(prj, &open, id).map(|unit| openecraft_core::wirenum::number_of(prj, &unit)).unwrap_or_default()
}

fn update_wire(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = editable(prj, a.req("page"))?;
    let policy=a.str("junction_policy").map(wire_policy).transpose()?;
    let id = a.int("id").unwrap_or_default() as u64;
    let class = class_arg(prj, a)?;
    let bend = if let Some(value) = a.value("bezier_offsets").filter(|v| !v.is_null()) {
        let offsets: Vec<[f32; 2]> = serde_json::from_value(value.clone()).map_err(|_| tr("Invalid Bézier offsets").to_string())?;
        Some(match offsets.as_slice() {
            [] => None,
            [a,b] if a.iter().chain(b).all(|v| v.is_finite()) => Some([p(a[0], a[1]), p(b[0], b[1])]),
            _ => return Err(tr("Invalid Bézier offsets").into()),
        })
    } else { None };
    let color = a.str("color").map(|v| wire_color(prj, v)).transpose()?;
    let cross = a.str("cross_section").map(cross_section).transpose()?;
    // The number of the connection is on its definition points (a point is placed for it
    // where there is none); those on a released page stay as they are, and none is placed there.
    let number = match a.str("number") {
        Some(n) => {
            let open = openecraft_core::netlist::Netlist::build(prj, false);
            if let Some(unit) = openecraft_core::wirenum::unit_of_wire(prj, &open, id) {
                let placed = conndef::placing_page(prj, &unit.wires, n).map(|pi| prj.pages[pi].id);
                let mut locked: Vec<u64> = unit.wires.iter().map(|&(pi, line)| (&prj.pages[pi], line)).filter(|(pg, line)| pg.locked && pg.conn_defs.iter().any(|c| c.line == *line && !c.number.is_empty())).map(|(pg, _)| pg.id).collect();
                locked.extend(placed.filter(|&pid| prj.pages.iter().any(|pg| pg.id == pid && pg.locked)));
                if !locked.is_empty() {
                    return Err(openecraft_core::model::released::Refusal::of(prj, locked).refuse());
                }
                conndef::set_number(prj, &unit.wires, n, !n.is_empty());
            }
            n.to_string()
        }
        None => wire_number(prj, i, id),
    };
    let w = prj.pages[i].wires.iter_mut().find(|w| w.id == id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No wire with id {}", id)))?;
    if let Some(bend) = bend { w.bend = bend; }
    if let Some(policy)=policy {w.explicit_junctions=policy;}
    if let Some(hide) = a.value("hide_labels").and_then(Value::as_bool) {
        w.hide_labels = hide;
    }
    if let Some(layout) = a.value("labels") {
        let labels: Vec<openecraft_core::model::wiring::WireLabel> = layout.get("items").cloned()
            .and_then(|items| serde_json::from_value(items).ok()).ok_or_else(|| tr("Invalid wire label layout").to_string())?;
        // A kind this version does not know loads from a file as `Unknown`; a command refuses it.
        if labels.iter().any(|label| !label.is_valid() || label.kind == openecraft_core::model::wiring::WireLabelKind::Unknown) {return Err(tr("Invalid wire label layout").into());}
        w.labels = labels;
    }
    if let Some(v) = a.str("cable") {
        w.set_cable(v);
    }
    if let Some(v) = a.str("wire_type") {
        w.wire_type = v.into();
    }
    for (name, field) in [("core_offset", &mut w.core_offset), ("cable_offset", &mut w.cable_offset)] {
        if a.value(name).is_some_and(|v| !v.is_null()) {
            *field = raw_points(a, name).first().map(|&[x, y]| p(x as f32, y as f32));
        }
    }
    if let Some(c) = color {
        w.color = c;
    }
    if let Some(c) = cross {
        w.cross_section = c;
    }
    if let Some(c) = class {
        w.class = c;
    }
    if let Some(m) = a.str("medium") {
        w.medium = if m.trim().is_empty() { None } else { Some(Medium::from_code(m).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown medium: {}", m)))?) };
    }
    if let Some(l) = a.num("length") {
        if !(l >= 0.0 && l.is_finite()) {
            return Err(crate::coded(crate::ErrorKind::OutOfRange, tr("The length must not be negative").to_string()));
        }
        w.length = l;
    }
    // The core goes onto the row of the wire's connection (plan 2.29 PR 3b-2).
    if let Some(v) = a.str("core") {
        openecraft_core::line::assign(prj, &[(i, id, v.into())]);
    }
    let w = prj.pages[i].wires.iter().find(|w| w.id == id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No wire with id {}", id)))?;
    let core = match w.core.is_empty() && !w.cable.is_empty() {
        true => openecraft_core::netlist::Netlist::build(prj, false).net_of_wire(id).map(|n| openecraft_core::potentials::row_core(prj, n, w)).unwrap_or_default(),
        false => w.core.clone(),
    };
    let medium = w.medium.map(|m| m.code()).unwrap_or_default();
    Ok(json!({ "id": w.id, "number": number, "hide_labels": w.hide_labels,"labels":w.labels,"junction_policy":w.junction_policy(), "color": w.color, "cross_section": w.cross_section, "wire_type": w.wire_type, "class": w.class, "cable": w.cable, "core": core, "bezier_offsets": w.bend.map(|b| b.map(xy)), "core_offset": w.core_offset.map(xy), "cable_offset": w.cable_offset.map(xy), "medium": medium, "length": w.length }))
}

/// Takes the style parameters of `add_text` / `update_text` that are given.
fn text_style_args(t: &mut TextItem, a: &Args) -> Result<(), String> {
    if let Some(s) = a.num("size") {
        if !(s >= 0.5 && s.is_finite()) {
            return Err(crate::coded(crate::ErrorKind::OutOfRange, tr("The text height must be at least 0.5 mm").to_string()));
        }
        t.size = s;
    }
    if let Some(v) = a.num("angle") {
        t.angle = v.rem_euclid(360.0);
    }
    if let Some(v) = a.str("align") {
        t.align = match v.trim().to_ascii_lowercase().as_str() {
            "left" => Anchor::Left,
            "center" | "centre" => Anchor::Center,
            "right" => Anchor::Right,
            _ => return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown alignment: {}", v))),
        };
    }
    if let Some(v) = a.str("valign") {
        t.valign = match v.trim().to_ascii_lowercase().as_str() {
            "top" => VAnchor::Top,
            "middle" => VAnchor::Middle,
            "bottom" => VAnchor::Bottom,
            _ => return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown vertical anchor: {}", v))),
        };
    }
    if let Some(w) = a.num("width") {
        if !(w >= 0.0 && w.is_finite()) {
            return Err(crate::coded(crate::ErrorKind::OutOfRange, tr("The wrap width must not be negative").to_string()));
        }
        t.width = w;
    }
    if let Some(f) = a.num("width_factor") {
        if !openecraft_core::model::WIDTH_FACTOR.contains(&f) {
            return Err(tr("The width factor must be from 0.1 to 10").to_string());
        }
        t.width_factor = f;
    }
    for (name, field) in [
        ("bold", &mut t.bold),
        ("italic", &mut t.italic),
        ("underline", &mut t.underline),
        ("frame", &mut t.frame),
        ("background", &mut t.background),
        ("path_function", &mut t.path_function),
    ] {
        if let Some(v) = a.value(name).and_then(Value::as_bool) {
            *field = v;
        }
    }
    if let Some(l) = a.str("link") {
        t.link = l.trim().to_string();
    }
    if let Some(l) = a.str("languages") {
        t.languages = match crate::builtin::languages::text_languages(l) {
            PropLanguages::One(l) if l != translation::DIALOG && !translation::DISPLAY.contains(&l.as_str()) => {
                PropLanguages::One(translation::normalize_code(&l).ok_or_else(|| tr_fmt!("Not a language code: {}", l))?)
            }
            l => l,
        };
    }
    rung_args(t, a)
}

/// Takes the parameters of a ladder of `add_text` / `update_text` that are given.
fn rung_args(t: &mut TextItem, a: &Args) -> Result<(), String> {
    match int_in(a, "rungs", 0, frame::Rungs::MOST.into())? {
        Some(0) => t.rungs = None,
        Some(count) => t.rungs = Some(frame::Rungs { count: count as u32, ..t.rungs.unwrap_or_default() }),
        None => {}
    }
    let (distance, first) = (num_in(a, "rung_distance", 1.0, 500.0)?, int_in(a, "first_rung", 0, 99_999)?);
    let after = a.value("rungs_after_page").and_then(Value::as_bool);
    if distance.is_none() && first.is_none() && after.is_none() {
        return Ok(());
    }
    let r = t.rungs.as_mut().ok_or_else(|| tr("The text has no ladder rungs: give rungs").to_string())?;
    r.distance = distance.unwrap_or(r.distance);
    r.first = first.map_or(r.first, |n| n as u32);
    r.page_prefix = after.unwrap_or(r.page_prefix);
    Ok(())
}

fn anchor_code(a: Anchor) -> &'static str {
    match a {
        Anchor::Left => "left",
        Anchor::Center => "center",
        Anchor::Right => "right",
    }
}

fn text_json(t: &TextItem) -> Value {
    let align = anchor_code(t.align);
    let valign = match t.valign {
        VAnchor::Top => "top",
        VAnchor::Middle => "middle",
        VAnchor::Bottom => "bottom",
    };
    json!({
        "id": t.id, "x": t.pos.x, "y": t.pos.y, "text": t.text, "size": t.size, "angle": t.angle, "align": align, "valign": valign,
        "width": t.width, "width_factor": t.factor(), "bold": t.bold, "italic": t.italic, "underline": t.underline, "frame": t.frame, "background": t.background,
        "link": t.link, "path_function": t.path_function, "languages": crate::builtin::languages::text_languages_name(&t.languages),
        "rungs": t.rungs.map(|r| json!({ "count": r.count(), "distance": r.distance, "first_rung": r.first, "rungs_after_page": r.page_prefix }))
    })
}

fn add_text(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = drawable(prj, a.req("page"))?;
    let pos = on_page(prj, i, num(a, "x").unwrap_or_default(), num(a, "y").unwrap_or_default())?;
    let id = prj.new_id();
    let layer = openecraft_core::graphics::new_item_layer(prj, "", openecraft_core::graphics::GraphicKind::Text);
    let mut t = TextItem { id, pos, text: a.req("text").into(), size: 3.5, layer, ..Default::default() };
    text_style_args(&mut t, a)?;
    let out = text_json(&t);
    prj.pages[i].texts.push(t);
    Ok(out)
}

/// The names of the layers in their order, those only items use after the defined ones.
fn layers_json(prj: &Project) -> Value {
    json!({ "layers": graphics::layer_names(prj) })
}

fn update_text(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = drawable(prj, a.req("page"))?;
    let id = a.int("id").unwrap_or_default() as u64;
    let old = prj.pages[i].texts.iter().find(|t| t.id == id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No text with id {}", id)))?.pos;
    let pos = match (num(a, "x"), num(a, "y")) {
        (None, None) => old,
        (x, y) => given_only(a, old, on_page(prj, i, x.unwrap_or(old.x.into()), y.unwrap_or(old.y.into()))?),
    };
    let t = prj.pages[i].texts.iter_mut().find(|t| t.id == id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No text with id {}", id)))?;
    if let Some(s) = a.str("text") {
        t.text = s.into();
    }
    t.pos = pos;
    text_style_args(t, a)?;
    Ok(text_json(t))
}

fn set_shape_arrows(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = drawable(prj, a.req("page"))?;
    let id = a.int("id").unwrap_or_default() as u64;
    let end = |key: &str| -> Result<Option<LineEnd>, String> {
        let Some(v) = a.str(key) else { return Ok(None) };
        let v = v.trim().to_ascii_lowercase();
        LineEnd::KNOWN.into_iter().find(|e| e.name() == v).map(Some).ok_or_else(|| tr_fmt!("Unknown arrow: {} (none, open, closed or filled)", v))
    };
    let (start, end) = (end("start")?, end("end")?);
    let s = prj.pages[i].graphics_mut().shapes_mut().iter_mut().find(|s| s.id == id).ok_or_else(|| tr_fmt!("No shape with id {}", id))?;
    if !graphics::takes_arrows(s) {
        return Err(tr("Only lines, arcs, polylines and open splines take arrows").to_string());
    }
    if let Some(e) = start {
        s.start_arrow = e;
    }
    if let Some(e) = end {
        s.end_arrow = e;
    }
    Ok(json!({ "id": s.id, "start": s.start_arrow.name(), "end": s.end_arrow.name() }))
}

fn line_type_json(t: &graphics::LineTypeDef, builtin: bool) -> Value {
    json!({
        "name": t.name,
        "builtin": builtin,
        "pattern": graphics::pattern_text(&t.pattern),
        "length": t.drawn_length(0.0),
        "color_index": t.color_index,
        "projection": t.projection.name(),
        "solid": t.is_solid(),
    })
}

fn line_types_json(prj: &Project) -> Value {
    let builtin = graphics::builtin_line_types().iter().map(|t| line_type_json(t, true));
    let own = prj.line_types.iter().filter(|t| !graphics::is_builtin_line_type(&t.name)).map(|t| line_type_json(t, false));
    json!({ "line_types": builtin.chain(own).collect::<Vec<_>>() })
}

fn known_line_type(prj: &Project, name: &str) -> Result<(), String> {
    match graphics::find_line_type(&prj.line_types, name) {
        Some(_) => Ok(()),
        None => Err(tr_fmt!("No line type {}", name)),
    }
}

fn set_line_type(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let name = a.req("name").trim();
    let mut def = prj.line_types.iter().find(|t| t.name == name).cloned().unwrap_or_else(|| graphics::LineTypeDef { name: name.into(), ..Default::default() });
    if let Some(p) = a.str("pattern") {
        def.pattern = graphics::parse_pattern(p).ok_or_else(|| tr_fmt!("Not a pattern: {}", p))?;
    }
    if let Some(l) = a.num("length") {
        def.length = l;
    }
    if let Some(c) = a.int("color_index") {
        def.color_index = u8::try_from(c).map_err(|_| tr_fmt!("Colour index {} is not from 0 to 255", c))?;
    }
    if let Some(p) = a.str("projection") {
        let p = p.trim().to_ascii_lowercase();
        def.projection = graphics::Projection::ALL.into_iter().find(|x| x.name() == p).ok_or_else(|| tr_fmt!("Unknown projection: {} (segment or continuous)", p))?;
    }
    graphics::define_line_type(prj, def)?;
    let t = prj.line_types.iter().find(|t| t.name == name).ok_or_else(|| tr_fmt!("No line type {}", name))?;
    Ok(line_type_json(t, false))
}

fn set_layer_line_type(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let (layer, name) = (a.req("layer"), a.req("line_type").trim());
    known_line_type(prj, name)?;
    if !prj.layers.iter().any(|l| l.name == layer) {
        if !graphics::layer_names(prj).iter().any(|l| l == layer) {
            return Err(tr_fmt!("No layer {}", layer));
        }
        prj.layers.push(graphics::Layer::new(layer));
    }
    let table = prj.line_types.clone();
    let l = prj.layers.iter_mut().find(|l| l.name == layer).ok_or_else(|| tr_fmt!("No layer {}", layer))?;
    l.set_line_type(name, &table);
    Ok(json!({ "layer": l.name, "line_type": l.line_type_key() }))
}

fn set_shape_line_type(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = drawable(prj, a.req("page"))?;
    let id = a.int("id").unwrap_or_default() as u64;
    let name = a.str("line_type").map(str::trim);
    if let Some(n) = name.filter(|n| !n.is_empty()) {
        known_line_type(prj, n)?;
    }
    let length = match a.num("pattern_length") {
        Some(l) if !(0.0..=graphics::MAX_PATTERN).contains(&l) => return Err(tr("The pattern length must be from 0 to 1000 mm").to_string()),
        l => l,
    };
    let table = prj.line_types.clone();
    let s = prj.pages[i].graphics_mut().shapes_mut().iter_mut().find(|s| s.id == id).ok_or_else(|| tr_fmt!("No shape with id {}", id))?;
    if let Some(n) = name {
        graphics::set_shape_line_type(s, n, &table);
    }
    if let Some(l) = length {
        s.pattern_length = l;
    }
    Ok(json!({ "id": s.id, "line_type": graphics::shape_line_type_key(s), "pattern_length": s.pattern_length }))
}
fn shape_of<'a>(page: &'a Page, a: &Args) -> Result<&'a Shape, String> {
    let id = a.int("id").unwrap_or_default() as u64;
    page.graphics().shapes().iter().find(|s| s.id == id).ok_or_else(|| tr_fmt!("No shape with id {}", id))
}

fn shape_mut<'a>(prj: &'a mut Project, a: &Args) -> Result<&'a mut Shape, String> {
    let i = drawable(prj, a.req("page"))?;
    let id = a.int("id").unwrap_or_default() as u64;
    prj.pages[i].graphics_mut().shapes_mut().iter_mut().find(|s| s.id == id).ok_or_else(|| tr_fmt!("No shape with id {}", id))
}

/// The number (from 1) of the argument `name` as an index below `n`.
fn table_index(a: &Args, name: &str, n: usize) -> Result<usize, String> {
    match a.int(name) {
        Some(v) if v >= 1 && (v as usize) <= n => Ok(v as usize - 1),
        v if name == "point" => Err(tr_fmt!("No point {} (1 to {})", v.unwrap_or_default(), n)),
        v => Err(tr_fmt!("No segment {} (1 to {})", v.unwrap_or_default(), n)),
    }
}

fn role_name(r: graphics::segments::Role) -> &'static str {
    use graphics::segments::Role;
    match r {
        Role::Start => "start",
        Role::End => "end",
        Role::Corner(_) => "corner",
        Role::Centre => "center",
        Role::ArcStart => "arc_start",
        Role::ArcEnd => "arc_end",
    }
}

/// The segment table of a shape (numbers from 1, values rounded to 0.001).
fn segments_json(s: &Shape) -> Value {
    use graphics::segments;
    let r = |v: f32| (v as f64 * 1000.0).round() / 1000.0;
    let points: Vec<Value> = segments::points(s).into_iter().enumerate().map(|(i, (role, q))| json!({ "point": i + 1, "role": role_name(role), "x": r(q.x), "y": r(q.y) })).collect();
    let segs: Vec<Value> = segments::segments(s)
        .into_iter()
        .enumerate()
        .map(|(i, g)| json!({ "segment": i + 1, "from": g.from + 1, "to": g.to + 1, "length": r(g.length), "angle": r(g.angle), "editable": g.editable }))
        .collect();
    let mut out = json!({ "id": s.id, "kind": s.kind.name(), "points": points, "segments": segs });
    if let Some((start, end)) = segments::arc_angles(s) {
        out["start_angle"] = json!(r(start));
        out["end_angle"] = json!(r(end));
        out["sweep"] = json!(r(s.sweep));
    }
    out
}

fn set_shape_point(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let (x, y) = (num_in(a, "x", -NO_MAX, NO_MAX)?, num_in(a, "y", -NO_MAX, NO_MAX)?);
    let s = shape_mut(prj, a)?;
    let i = table_index(a, "point", graphics::segments::points(s).len())?;
    if !graphics::segments::set_point(s, i, p(x.unwrap_or_default(), y.unwrap_or_default())) {
        return Err(tr("The point cannot be moved there").to_string());
    }
    Ok(segments_json(s))
}

fn set_shape_segment(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let length = num_in(a, "length", 0.0, NO_MAX)?;
    let angle = num_in(a, "angle", -NO_MAX, NO_MAX)?;
    let s = shape_mut(prj, a)?;
    let segs = graphics::segments::segments(s);
    let i = table_index(a, "segment", segs.len())?;
    if !segs[i].editable {
        return Err(tr("This segment follows its points: move them instead").to_string());
    }
    graphics::segments::set_segment(s, i, length, angle);
    Ok(segments_json(s))
}

fn set_arc_angles(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let (start, end) = (num_in(a, "start", -NO_MAX, NO_MAX)?, num_in(a, "end", -NO_MAX, NO_MAX)?);
    let s = shape_mut(prj, a)?;
    if !graphics::segments::set_arc_angles(s, start, end) {
        return Err(tr("Only arcs and sectors have a start and an end angle").to_string());
    }
    Ok(segments_json(s))
}

fn insert_shape_point(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let s = shape_mut(prj, a)?;
    if !matches!(s.kind, ShapeKind::Polyline | ShapeKind::Polygon) {
        return Err(tr("Only polylines, polygons and splines take more points").to_string());
    }
    let i = table_index(a, "segment", graphics::segments::segments(s).len())?;
    graphics::segments::insert_point(s, i);
    Ok(segments_json(s))
}

fn remove_shape_point(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let s = shape_mut(prj, a)?;
    let i = table_index(a, "point", graphics::segments::points(s).len())?;
    if !graphics::segments::remove_point(s, i) {
        return Err(tr("Only a point of a polyline, polygon or spline can be removed, and two points of an open one and three of a closed one stay").to_string());
    }
    Ok(segments_json(s))
}


/// The kinds of shapes by their names in the commands.
const SHAPE_KINDS: [(&str, ShapeKind); 9] = [
    ("line", ShapeKind::Line),
    ("rectangle", ShapeKind::Rect),
    // The name `get_page` lists.
    ("rect", ShapeKind::Rect),
    ("circle", ShapeKind::Circle),
    ("ellipse", ShapeKind::Ellipse),
    ("arc", ShapeKind::Arc),
    ("sector", ShapeKind::Arc),
    ("polyline", ShapeKind::Polyline),
    ("polygon", ShapeKind::Polygon),
];

fn add_shape(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = drawable(prj, a.req("page"))?;
    let name = a.req("kind").trim().to_ascii_lowercase();
    let kind = SHAPE_KINDS.iter().find(|(k, _)| *k == name).map(|(_, kind)| *kind).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown shape kind: {} (line, rectangle, circle, ellipse, arc, sector, polyline or polygon)", a.req("kind"))))?;
    let layer = graphics::new_item_layer(prj, "", graphics::GraphicKind::Shape);
    let mut s = Shape { kind, pie: name == "sector", layer, ..Default::default() };
    shape_args(prj, i, &mut s, a, true)?;
    s.id = prj.new_id();
    let out = serde_json::to_value(&s).unwrap_or_default();
    prj.pages[i].graphics_mut().shapes_mut().push(s);
    Ok(out)
}

fn update_shape(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = drawable(prj, a.req("page"))?;
    let id = a.int("id").unwrap_or_default() as u64;
    let no_shape = || crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No shape with id {}", id));
    let mut s = prj.pages[i].graphics().shapes().iter().find(|s| s.id == id).cloned().ok_or_else(no_shape)?;
    shape_args(prj, i, &mut s, a, false)?;
    let out = serde_json::to_value(&s).unwrap_or_default();
    *prj.pages[i].graphics_mut().shapes_mut().iter_mut().find(|x| x.id == id).ok_or_else(no_shape)? = s;
    Ok(out)
}

/// Sets the points and the pen of the shape `s` on page `i` from the arguments (a new
/// shape: `new`, which needs its points); refuses what the kind cannot take.
fn shape_args(prj: &Project, i: usize, s: &mut Shape, a: &Args, new: bool) -> Result<(), String> {
    let pts = match a.value("points") {
        Some(_) => Some(raw_points(a, "points").into_iter().map(|[x, y]| on_page(prj, i, x, y)).collect::<Result<Vec<P>, String>>()?),
        None => None,
    };
    let radius = num_in(a, "radius", 0.0, NO_MAX)?;
    let sweep = num_in(a, "sweep", -360.0, 360.0)?;
    let angle = num_in(a, "angle", -360.0, 360.0)?;
    let spline = a.value("spline").and_then(Value::as_bool);
    // Only a change of the outline is checked: an imported shape keeps taking a new pen.
    let reshaped = new || pts.is_some() || radius.is_some() || sweep.is_some() || spline.is_some();
    let not_for = |name: &str| tr_fmt!("{} does not apply to this kind of shape", name);
    let round = matches!(s.kind, ShapeKind::Circle | ShapeKind::Arc);
    if radius.is_some() && !round {
        return Err(not_for("radius"));
    }
    if sweep.is_some() && s.kind != ShapeKind::Arc {
        return Err(not_for("sweep"));
    }
    if angle.is_some() && !matches!(s.kind, ShapeKind::Rect | ShapeKind::Ellipse) {
        return Err(not_for("angle"));
    }
    if matches!(s.kind, ShapeKind::Polyline | ShapeKind::Polygon) {
        s.spline = spline.unwrap_or(s.spline);
    } else if spline == Some(true) {
        return Err(not_for("spline"));
    }
    match s.kind {
        ShapeKind::Line | ShapeKind::Rect | ShapeKind::Ellipse => {
            if let Some(v) = &pts {
                let [from, to] = v[..] else { return Err(tr("Two points needed: the ends or the corners").to_string()) };
                (s.a, s.b) = (from, to);
            }
        }
        ShapeKind::Circle | ShapeKind::Arc => {
            let offset = s.b - s.a;
            match pts.as_deref() {
                Some([centre]) => (s.a, s.b) = (*centre, *centre + offset),
                Some([centre, on]) => (s.a, s.b) = (*centre, *on),
                Some(_) => return Err(tr("A circle, arc or sector needs its centre and a point on it, or its centre and a radius").to_string()),
                None => {}
            }
            if let Some(r) = radius {
                let towards = s.b - s.a;
                let dir = if towards.len() > 0.0 { towards * (1.0 / towards.len()) } else { p(1.0, 0.0) };
                s.b = s.a + dir * r;
            } else if new && matches!(pts.as_deref(), Some([_])) {
                return Err(tr("A circle, arc or sector needs its centre and a point on it, or its centre and a radius").to_string());
            }
        }
        ShapeKind::Polyline | ShapeKind::Polygon => {
            if let Some(mut v) = pts {
                v.dedup_by(|x, y| x.same(*y));
                if s.kind == ShapeKind::Polygon && v.len() > 1 && v[0].same(v[v.len() - 1]) {
                    v.pop();
                }
                match s.kind {
                    ShapeKind::Polygon if v.len() < 3 => return Err(tr("A polygon needs at least three points").to_string()),
                    _ if v.len() < 2 => return Err(tr("A polyline needs at least two points").to_string()),
                    _ => s.pts = v,
                }
            }
        }
        // A kind of a later version keeps its points, as it has no grips.
        ShapeKind::Other(_) if pts.is_some() => return Err(not_for("points")),
        ShapeKind::Other(_) => {}
    }
    if let Some(v) = sweep {
        s.sweep = v;
    }
    if reshaped {
        let flat = matches!(s.kind, ShapeKind::Rect | ShapeKind::Ellipse) && ((s.a.x - s.b.x).abs() < 1e-3 || (s.a.y - s.b.y).abs() < 1e-3);
        if flat || (matches!(s.kind, ShapeKind::Line | ShapeKind::Circle | ShapeKind::Arc) && s.a.same(s.b)) {
            return Err(tr("The shape has no size").to_string());
        }
        if s.kind == ShapeKind::Arc && s.sweep == 0.0 {
            return Err(tr("Arcs and sectors need a sweep other than 0").to_string());
        }
    }
    if let Some(v) = angle {
        s.angle = v;
    }
    if reshaped || angle.is_some() {
        let (w, h) = openecraft_core::frame::of_page(prj, i).size();
        let r = graphics::shape_bounds(s);
        let ok = |v: f32, max: f32| v.is_finite() && (-1e-3..=max + 1e-3).contains(&v);
        if !(ok(r.min.x, w) && ok(r.max.x, w) && ok(r.min.y, h) && ok(r.max.y, h)) {
            return Err(tr("The shape would leave the page").to_string());
        }
    }
    if let Some(t) = a.str("line_type") {
        s.dashed = match t.trim().to_ascii_lowercase().as_str() {
            "solid" => false,
            "dashed" => true,
            "dash_dot" | "dash-dot" | "dashdot" => return Err(tr("A shape draws dash-dot through its layer: put it on a layer with the line type dash-dot").to_string()),
            _ => return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown line style: {}", t))),
        };
    }
    if let Some(v) = num_in(a, "width", 0.0, 5.0)? {
        s.width = v;
    }
    if let Some(c) = a.str("color") {
        s.color = if c.trim().is_empty() { None } else { Some(hex_color(c)?) };
    }
    if let Some(f) = a.value("fill").and_then(Value::as_bool) {
        if f && !graphics::shape_closed(s) {
            return Err(tr("Only closed shapes can be filled").to_string());
        }
        s.fill = f;
    }
    if let Some(c) = a.str("fill_color") {
        s.fill_color = if c.trim().is_empty() { None } else { Some(hex_color(c)?) };
    }
    if let Some(on) = a.value("outline").and_then(Value::as_bool) {
        s.no_stroke = !on;
    }
    if let Some(l) = a.str("layer") {
        if l.trim().is_empty() {
            s.layer.clear();
        } else {
            if let Some(problem) = graphics::layer_problem(prj, l) {
                return Err(problem);
            }
            s.layer = l.to_string();
        }
    }
    Ok(())
}

fn move_items(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = drawable(prj, a.req("page"))?;
    let before = prj.pages[i].clone();
    let sel = openecraft_core::device_boxes::with_points(prj, i, &selection(&prj.pages[i], a)?);
    let d = snapped_move(prj, i, &sel, p(a.num("dx").unwrap_or_default(), a.num("dy").unwrap_or_default()));
    let keep = a.value("keep_connections").and_then(Value::as_bool).unwrap_or(true);
    routing::move_selection_keeping(prj, i, &sel, d, keep);
    if !inside_page(prj, i) {
        prj.pages[i] = before;
        return Err(tr("The items would leave the page").to_string());
    }
    let adopted = match a.flag("keep_tags") {
        true => {
            openecraft_core::adoption::keep_tags(prj, i, &sel);
            Vec::new()
        }
        false => openecraft_core::adoption::after_move(prj, i, &sel),
    };
    let mut out = json!({ "moved": sel.len(), "dx": d.x, "dy": d.y });
    if !adopted.is_empty() {
        out["adopted"] = prj.pages[i].symbols.iter().filter(|s| adopted.contains(&s.id)).map(|s| json!({ "id": s.id, "tag": s.tag })).collect();
    }
    Ok(out)
}

fn move_wire_end(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = editable(prj, a.req("page"))?;
    let id = a.int("id").unwrap_or_default() as u64;
    let is_a = match a.req("end").trim().to_ascii_lowercase().as_str() {
        "from" => true,
        "to" => false,
        other => return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown wire end: {} (from or to)", other))),
    };
    let (x, y) = (a.num("x").unwrap_or_default(), a.num("y").unwrap_or_default());
    on_paper(prj, i, x.into(), y.into())?;
    if !routing::move_wire_end(prj, i, id, is_a, p(x, y)) {
        return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No wire with id {}", id)));
    }
    let wires: Vec<Value> = prj.pages[i].wires.iter().filter(|w| w.a.same(p(x, y)) || w.b.same(p(x, y))).map(|w| json!({ "id": w.id, "from": [w.a.x, w.a.y], "to": [w.b.x, w.b.y] })).collect();
    Ok(json!({ "wires": wires }))
}

fn wire_settings(prj: &mut Project, a: &Args) -> Result<Value, String> {
    if let Some(v) = a.value("warn_moved").and_then(Value::as_bool) {
        settings::set(prj, settings::WARN_MOVED, if v { "true" } else { "false" })?;
    }
    let warn_moved = settings::get_bool(prj, settings::WARN_MOVED);
    let s = &mut prj.wire_settings;
    if let Some(k) = a.str("jump") {
        s.jump = JumpStyle::from_key(k).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown jump style: {}", k)))?;
    }
    if let Some(k) = a.str("jump_wire") {
        s.jump_wire = JumpWire::from_key(k).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown jumping wire: {}", k)))?;
    }
    if let Some(k) = a.str("tee") {
        s.tee = TeeStyle::from_key(k).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown T-connection style: {}", k)))?;
    }
    if let Some(v) = a.value("reroute").and_then(Value::as_bool) {
        s.reroute = v;
    }
    if let Some(k) = a.str("source_by") {
        s.source_by = SourceBy::from_key(k).ok_or_else(|| tr_fmt!("Unknown source rule: {}", k))?;
        openecraft_core::netlist::ends::align_routes(prj);
    }
    let s = &prj.wire_settings;
    Ok(json!({ "jump": s.jump.key(), "jump_wire": s.jump_wire.key(), "tee": s.tee.key(), "reroute": s.reroute, "warn_moved": warn_moved, "source_by": s.source_by.key() }))
}

fn move_circuit_section(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = editable(prj, a.req("page"))?;
    let to = editable(prj, a.req("to_page"))?;
    if i == to {
        return Err(tr("The section goes to another page").to_string());
    }
    let sel = selection(&prj.pages[i], a)?;
    if sel.is_empty() {
        return Err(tr("Nothing is selected").to_string());
    }
    // A device box takes its connection points along.
    let sel = openecraft_core::device_boxes::with_points(prj, i, &sel);
    let at = on_page(prj, to, num(a, "x").unwrap_or_default(), num(a, "y").unwrap_or_default())?;
    let (clip, names) = openecraft_core::section_cut::cut(prj, i, &sel, a.str("prefix").unwrap_or_default().trim());
    let ids = openecraft_core::ops::paste_moved(prj, to, &clip, at);
    if !inside_page(prj, to) {
        return Err(tr("The section does not fit on the page there").to_string());
    }
    Ok(json!({ "ids": ids, "interruption_points": names }))
}

fn align_items(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = drawable(prj, a.req("page"))?;
    let how = Align::from_code(a.req("align")).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown alignment: {}", a.req("align"))))?;
    let sel = selection(&prj.pages[i], a)?;
    let n = arrange::align(prj, i, &sel, how);
    Ok(json!({ "moved": n }))
}

fn distribute_items(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = drawable(prj, a.req("page"))?;
    let sel = selection(&prj.pages[i], a)?;
    let n = arrange::distribute(prj, i, &sel, !a.flag("vertical"));
    Ok(json!({ "moved": n }))
}

/// The interruption points among the `ids` of the page `i`.
fn interruption_points(prj: &Project, i: usize, a: &Args) -> Result<Vec<u64>, String> {
    let symbols = prj.symbol_table();
    let sel = selection(&prj.pages[i], a)?;
    let is_point = |s: &&SymbolInst| sel.contains(&s.id) && symbols.get(&s.sym).is_some_and(|d| s.func(&d) == Func::Interruption);
    let ids: Vec<u64> = prj.pages[i].symbols.iter().filter(is_point).map(|s| s.id).collect();
    if ids.is_empty() {
        return Err(tr("No interruption points among the ids").to_string());
    }
    Ok(ids)
}

fn rename_interruption_points(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = editable(prj, a.req("page"))?;
    let ids = interruption_points(prj, i, a)?;
    let mut renamed = BTreeSet::new();
    for &id in &ids {
        // The name of a further placement is that of its function.
        let placement = prj.pages[i].symbols.iter().any(|s| s.id == id && s.is_placement());
        let function = if placement { prj.editable_function(id)? } else { id };
        if let Some(s) = prj.pages.iter_mut().flat_map(|p| p.symbols.iter_mut()).find(|s| s.id == function) {
            let name = a.req("name").trim();
            if s.label != name {
                s.label = name.to_string();
                renamed.insert(function);
            }
        }
    }
    openecraft_core::references::join_order(prj, &renamed);
    Ok(json!({ "points": ids }))
}

fn set_interruption_direction(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = editable(prj, a.req("page"))?;
    let direction = match a.req("direction").trim().to_ascii_lowercase().as_str() {
        "incoming" => Some(false),
        "outgoing" => Some(true),
        "arrow" => None,
        other => return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown direction: {}", other))),
    };
    let ids = interruption_points(prj, i, a)?;
    for &id in &ids {
        openecraft_core::interruption::set_direction(prj, i, id, direction);
    }
    Ok(json!({ "points": ids }))
}

fn set_star_source(prj: &mut Project, a: &Args) -> Result<Value, String> {
    use openecraft_core::references::{star_source, STAR_PROPERTY};
    let i = editable(prj, a.req("page"))?;
    let source = a.value("source").and_then(Value::as_bool).unwrap_or(true);
    let ids = interruption_points(prj, i, a)?;
    for &id in &ids {
        if prj.pages[i].symbols.iter().any(|s| s.id == id && star_source(s) != source) {
            openecraft_core::properties::put(prj, &openecraft_core::properties::Object::Function(id), STAR_PROPERTY, if source { "true" } else { "" });
        }
    }
    Ok(json!({ "points": ids }))
}

fn list_interruption_points(prj: &Project, a: &Args) -> Result<Value, String> {
    let idx = openecraft_core::index::Index::build(prj);
    let mut list = Vec::new();
    for key in idx.interruptions.keys() {
        let all = idx.interruption_points(prj, key);
        let symbol = |l: &openecraft_core::index::Loc| prj.pages[l.page].symbols.iter().find(|s| s.id == l.sym_id);
        let Some(name) = all.first().and_then(symbol).map(|s| s.label.as_str()) else { continue };
        if a.str("name").is_some_and(|n| n.trim() != name) {
            continue;
        }
        let points: Vec<Value> = all.iter().map(|l| {
            let targets: Vec<u64> = idx.interruption_targets(prj, key, l.sym_id).iter().map(|t| t.sym_id).collect();
            let source = symbol(l).is_some_and(openecraft_core::references::star_source);
            json!({ "id": l.sym_id, "page": prj.page_full_name(&prj.pages[l.page]), "reference": l.reference(prj), "star_source": source, "targets": targets })
        }).collect();
        list.push(json!({ "name": name, "sorted": all.iter().filter_map(symbol).any(|s| !s.sort_key.is_empty()), "points": points }));
    }
    Ok(Value::Array(list))
}

fn sort_interruption_points(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let ids: Vec<u64> = a.ids("ids").into_iter().collect();
    let first = prj.pages.iter().flat_map(|p| &p.symbols).find(|s| Some(&s.id) == ids.first()).map(|s| (s.interruption_key(), s.label.clone()));
    let Some((key, name)) = first else { return Err(tr("Give the interruption points to sort").to_string()) };
    let points = |prj: &Project| openecraft_core::index::Index::build(prj).interruption_points(prj, &key);
    // The order is that of all points of the name: one on a released page would refer to others.
    let mut locked: Vec<u64> = points(prj).iter().map(|l| &prj.pages[l.page]).filter(|p| p.locked).map(|p| p.id).collect();
    locked.sort_unstable();
    locked.dedup();
    if !locked.is_empty() {
        return Err(openecraft_core::model::released::Refusal::of(prj, locked).refuse());
    }
    if a.flag("schematic") {
        openecraft_core::references::clear_order(prj, &key);
    } else {
        openecraft_core::references::set_order(prj, &ids)?;
    }
    Ok(json!({ "name": name, "order": points(prj).iter().map(|l| l.sym_id).collect::<Vec<_>>() }))
}

fn place_interruption_texts(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let symbols = prj.symbol_table();
    let i = editable(prj, a.req("page"))?;
    let side = match a.str("side") {
        Some(code) => Some(TextSide::from_code(code.trim()).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown side: {}", code)))?),
        None => None,
    };
    let sel = selection(&prj.pages[i], a)?;
    let (label_angle, xref_angle) = (num_in(a, "label_angle", -360.0, 360.0)?, num_in(a, "xref_angle", -360.0, 360.0)?);
    let along = a.value("along").and_then(Value::as_bool);
    if along == Some(true) && side.is_some_and(|s| !s.is_auto()) {
        return Err(tr("along needs the side auto").to_string());
    }
    if along == Some(true) {
        for s in prj.pages[i].symbols.iter().filter(|s| sel.contains(&s.id)) {
            if symbols.get(&s.sym).is_some_and(|d| s.func(&d) == Func::Interruption && !render::is_vertical_point(&d, s)) {
                return Err(tr_fmt!("Interruption point {} is not vertical: its texts already run along the conductor", s.id));
            }
        }
    }
    // `turned`: the place along the conductor for an angle given without offsets.
    let by_hand = |name: &str, angle: Option<f32>, now: TextPlace, turned: Option<TextPlace>| {
        let (x, y) = (a.num(&format!("{name}_x")), a.num(&format!("{name}_y")));
        if x.is_none() && y.is_none() && turned.is_some() {
            return turned;
        }
        (x.is_some() || y.is_some() || angle.is_some()).then(|| TextPlace {
            offset: p(x.unwrap_or(now.offset.x), y.unwrap_or(now.offset.y)),
            angle: angle.map_or(now.angle, |v| v.rem_euclid(360.0)),
            ..now
        })
    };
    let place_json = |t: TextPlace| json!({ "x": t.offset.x, "y": t.offset.y, "align": anchor_code(t.anchor), "angle": t.angle });
    let mut points = Vec::new();
    // The definitions of the points with a type.
    let typed = |s: &SymbolInst| Some((s.id, openecraft_core::interruption::point_def(openecraft_core::references::chain_direction(prj, s)?)?));
    let drawn: std::collections::HashMap<u64, _> = prj.pages[i].symbols.iter().filter(|s| s.sym == openecraft_core::interruption::POINT && sel.contains(&s.id)).filter_map(typed).collect();
    for s in prj.pages[i].symbols.iter_mut().filter(|s| sel.contains(&s.id)) {
        let Some(def) = symbols.get(&s.sym).filter(|d| s.func(d) == Func::Interruption) else { continue };
        let def = drawn.get(&s.id).copied().unwrap_or(&def);
        if let Some(side) = side {
            s.set_text_side(side);
        }
        if let Some(along) = along {
            s.set_text_along(along);
        }
        let (label, xref) = render::interruption_places(def, s);
        let turned = |angle: Option<f32>| angle.and_then(|v| render::turned_places(def, s, v.rem_euclid(360.0)));
        let (label_turned, xref_turned) = (turned(label_angle).map(|t| t.0), turned(xref_angle).map(|t| t.1));
        if let Some(t) = by_hand("label", label_angle, label, label_turned) {
            s.label_place = Some(t);
        }
        if let Some(t) = by_hand("xref", xref_angle, xref, xref_turned) {
            s.xref_place = Some(t);
        }
        let (label, xref) = render::interruption_places(def, s);
        points.push(json!({ "id": s.id, "name": s.label, "side": s.text_side.code(), "along": s.text_along, "label": place_json(label), "xref": place_json(xref) }));
    }
    if points.is_empty() {
        return Err(tr("None of the items is an interruption point").to_string());
    }
    Ok(json!({ "points": points }))
}

fn copy_items(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = drawable(prj, a.req("page"))?;
    let sel = openecraft_core::device_boxes::with_points(prj, i, &selection(&prj.pages[i], a)?);
    let count = a.int("count").unwrap_or(1);
    if !(1..=100).contains(&count) {
        return Err(crate::coded(crate::ErrorKind::OutOfRange, tr("The number of copies must be between 1 and 100").to_string()));
    }
    let d = p(a.num("dx").unwrap_or_default(), a.num("dy").unwrap_or_default());
    let to = a.str("to_page").map(str::trim).filter(|t| !t.is_empty()).map(|t| editable(prj, t)).transpose()?.unwrap_or(i);
    let tags = a.str("tags").and_then(ops::PasteTags::from_key).map_or_else(|| prj.device_tags.paste_rule(), Into::into);
    let before = prj.clone();
    let ids = arrange::copy_to(prj, i, &sel, to, count as usize, d, tags);
    if !inside_page(prj, to) {
        *prj = before;
        return Err(tr("The copies would leave the page").to_string());
    }
    Ok(json!({ "ids": ids }))
}

fn delete_items(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = drawable(prj, a.req("page"))?;
    let sel = openecraft_core::device_boxes::with_points(prj, i, &selection(&prj.pages[i], a)?);
    ops::delete(&mut prj.pages[i], &sel);
    Ok(json!({ "deleted": sel.len() }))
}

fn restack(prj: &mut Project, a: &Args, to: Order) -> Result<Value, String> {
    let symbols = prj.symbol_table();
    let i = drawable(prj, a.req("page"))?;
    let sel = selection(&prj.pages[i], a)?;
    Ok(json!({ "moved": ops::restack(&symbols, &mut prj.pages[i], &sel, to) }))
}

fn route(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let symbols = prj.symbol_table();
    let i = editable(prj, a.req("page"))?;
    let (from, to) = wire_ends(prj, &symbols, &prj.pages[i], a.req("from"), a.req("to"))?;
    let area = openecraft_core::frame::of_page(prj, i).area();
    let path = routing::route(&prj.symbol_table(), &prj.pages[i], area, from, to);
    let ids = push_path(prj, i, &path,wire_policy(a.str("junction_policy").unwrap_or("inherit"))?);
    Ok(json!({ "ids": ids, "points": path.into_iter().map(xy).collect::<Vec<_>>() }))
}

fn autoconnect(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = editable(prj, a.req("page"))?;
    let ids: BTreeSet<u64> = match a.ids("ids") {
        v if v.is_empty() => prj.pages[i].symbols.iter().map(|s| s.id).collect(),
        v => v.into_iter().collect(),
    };
    let before = prj.pages[i].wires.len();
    routing::apply_autoconnect(prj, i, &ids);
    let added: Vec<u64> = prj.pages[i].wires[before..].iter().map(|w| w.id).collect();
    Ok(json!({ "ids": added }))
}

fn core_label_input(prj: &Project, a: &Args) -> Result<(usize, u64, bool, f32), String> {
    let pi = page_index(prj, a.req("page"))?;
    let id = a.int("id").unwrap_or_default() as u64;
    if !prj.pages[pi].cable_defs.iter().any(|d| d.id == id) { return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No cable definition {}", id))); }
    let gap = a.num("gap").unwrap_or(0.8);
    if !gap.is_finite() || !(0.5..=10.).contains(&gap) { return Err(crate::coded(crate::ErrorKind::OutOfRange, tr("Clearance must be between 0.5 and 10 mm").to_string())); }
    Ok((pi, id, !a.0.contains_key("before") || a.flag("before"), gap))
}

fn core_label_json(labels: &[render::CoreLabel]) -> Value {
    json!({"labels": labels.iter().map(|l| json!({"wire":l.wire,"text":l.text,"x":l.pos.x,"y":l.pos.y,"conflict":l.conflict})).collect::<Vec<_>>(), "conflicts": labels.iter().filter(|l| l.conflict).count(), "can_apply": !labels.is_empty() && labels.iter().all(|l| !l.conflict)})
}

fn preview_core_labels(prj: &Project, a: &Args) -> Result<Value, String> {
    let (pi,id,before,gap) = core_label_input(prj,a)?;
    Ok(core_label_json(&render::preview_core_labels(prj,pi,&openecraft_core::netlist::wire_cores(&render::page_cores(prj,pi)),id,before,gap)))
}

fn align_core_labels(prj: &mut Project, a: &Args) -> Result<Value, String> {
    editable(prj,a.req("page"))?;
    let (pi,id,before,gap) = core_label_input(prj,a)?;
    let preview = render::preview_core_labels(prj,pi,&openecraft_core::netlist::wire_cores(&render::page_cores(prj,pi)),id,before,gap);
    let applied = render::align_core_labels(prj,pi,id,before,gap);
    Ok(json!({"applied":applied, "preview":core_label_json(&preview)}))
}

/// The ends of a cable definition line on page `i`, which must cross a wire.
fn cable_line(prj: &Project, i: usize, a: &Args) -> Result<(P, P), String> {
    let pts = raw_points(a, "points");
    let [[x0, y0], [x1, y1]] = pts.as_slice() else {
        return Err(tr("A cable definition needs a start and an end point").to_string());
    };
    let (from, to) = (on_page(prj, i, *x0, *y0)?, on_page(prj, i, *x1, *y1)?);
    if from.same(to) {
        return Err(tr("The cable definition line has no length").to_string());
    }
    if cabledef::crossed_wires(&prj.pages[i], from, to).is_empty() {
        return Err(tr("The cable definition line crosses no wire").to_string());
    }
    Ok((from, to))
}

fn cable_definition_input(prj: &Project, a: &Args) -> Result<(usize, P, P), String> {
    let i = page_index(prj, a.req("page"))?;
    let (from, to) = cable_line(prj, i, a)?;
    let cable = a.str("cable").unwrap_or_default();
    if !cable.is_empty() && prj.cable(cable).is_none() {
        if let Some(problem) = openecraft_core::ops::new_cable_problem(prj, cable) {
            return Err(problem);
        }
    }
    Ok((i, from, to))
}

fn assignment_json(plan: &cabledef::AssignmentPlan) -> Value {
    json!({ "crossed": plan.crossed.len(), "assigned": plan.kept.len(), "unassigned": plan.unassigned(), "free_cores": plan.free_cores.len(), "additional_cores": plan.missing.len(), "conflicts": plan.conflicts.len(), "can_apply": plan.can_apply(), "order": plan })
}

fn preview_cable_definition(prj: &Project, a: &Args) -> Result<Value, String> {
    let (i, from, to) = cable_definition_input(prj, a)?;
    let cable = a.str("cable").unwrap_or_default();
    if prj.cable(cable).is_none() && openecraft_core::core_rules::standard_cable(prj).is_some() {
        // The cores of the standard cable go by its rules: what the line would give on a copy.
        let mut copy = prj.clone();
        let id = openecraft_core::core_rules::draw(&mut copy, i, [from, to], cable);
        let tag = copy.pages[i].cable_defs.iter().find(|c| c.id == id).map(|c| c.cable.clone()).unwrap_or_default();
        return Ok(assignment_json(&cabledef::plan(&copy, i, from, to, &tag)));
    }
    Ok(assignment_json(&cabledef::plan(prj, i, from, to, cable)))
}

fn apply_cable_definition(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = editable(prj, a.req("page"))?;
    let id = a.int("id").unwrap_or_default() as u64;
    let def = prj.pages[i].cable_defs.iter().find(|c| c.id == id).cloned().ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No cable definition {}", id)))?;
    if prj.cable(&def.cable).is_none() { return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No cable {}", def.cable))); }
    let preview = cabledef::plan(prj, i, def.a, def.b, &def.cable);
    let changed = preview.can_apply() && !preview.assignments.is_empty();
    cabledef::apply(prj, i, id);
    Ok(json!({ "changed": changed, "assignment": assignment_json(&cabledef::plan(prj, i, def.a, def.b, &def.cable)) }))
}

fn add_cable_definition(prj: &mut Project, a: &Args) -> Result<Value, String> {
    editable(prj, a.req("page"))?;
    let (i, from, to) = cable_definition_input(prj, a)?;
    let cable = a.str("cable").unwrap_or_default();
    let id = openecraft_core::core_rules::draw(prj, i, [from, to], cable);
    let def = prj.pages[i].cable_defs.iter().find(|c| c.id == id).cloned().unwrap_or_default();
    // The core each wire shows: its row's (plan 2.29 PR 3b-2), else its own field.
    let shown = if def.cable.is_empty() { Vec::new() } else { openecraft_core::line::cores_of(prj, &def.cable) };
    let cores: Vec<Value> = shown.iter().filter(|w| w.0 == i).map(|w| json!({ "wire": w.1, "core": w.2 })).collect();
    let assignment = cabledef::plan(prj, i, def.a, def.b, &def.cable);
    Ok(json!({ "id": id, "cable": def.cable, "cores": cores, "assignment": assignment_json(&assignment) }))
}

fn update_cable_definition(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = editable(prj, a.req("page"))?;
    let id = a.int("id").unwrap_or_default() as u64;
    let at = prj.pages[i].cable_defs.iter().position(|c| c.id == id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No cable definition {}", id)))?;
    let mut def = prj.pages[i].cable_defs[at].clone();
    if a.0.contains_key("points") {
        (def.a, def.b) = cable_line(prj, i, a)?;
    }
    if let Some(shown) = a.value("shown").and_then(Value::as_array) {
        let mut keys = Vec::new();
        for key in shown {
            let key = key.as_str().unwrap_or_default();
            let known = openecraft_core::properties::valid_key(prj, key).is_some_and(|d| matches!(d.class, ObjectClass::Cable | ObjectClass::Part) || d.kinds.contains(&ObjectClass::Cable));
            if !known {
                return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown property: {}", key)));
            }
            keys.push(key.to_string());
        }
        def.show(keys);
    }
    def.shield = a.value("shield").and_then(Value::as_bool).unwrap_or(def.shield);
    def.shield_offset = p(num(a, "shield_dx").map_or(def.shield_offset.x, |x| x as f32), num(a, "shield_dy").map_or(def.shield_offset.y, |y| y as f32));
    let longer = (def.a, def.b) != (prj.pages[i].cable_defs[at].a, prj.pages[i].cable_defs[at].b);
    prj.pages[i].cable_defs[at] = def.clone();
    if longer {
        cabledef::apply(prj, i, id);
    }
    let text: Vec<String> = cabledef::label(prj, &prj.pages[i], &def).into_iter().map(|l| l.text).collect();
    Ok(json!({ "id": id, "cable": def.cable, "points": [xy(def.a), xy(def.b)], "shield": def.shield, "shield_offset": xy(def.shield_offset), "shown": def.shown_keys(), "text": text, "assignment": assignment_json(&cabledef::plan(prj, i, def.a, def.b, &def.cable)) }))
}

fn add_connection_definition(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = editable(prj, a.req("page"))?;
    let (x, y) = (num(a, "x").unwrap_or_default(), num(a, "y").unwrap_or_default());
    let pos = p(x as f32, y as f32);
    let line = conndef::wire_at(&prj.pages[i], pos).map(|w| w.id);
    let line = line.ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No wire at {} / {} mm", mm(x), mm(y))))?;
    define_point(prj, i, line, pos, a)
}

fn place_definition_point(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = editable(prj, a.req("page"))?;
    let line = a.int("line").unwrap_or_default() as u64;
    if line == 0 {
        return plan_connection(prj, i, a);
    }
    let t = num(a, "t").unwrap_or(-1.0);
    if !(0.0..=1.0).contains(&t) {
        return Err(crate::coded(crate::ErrorKind::OutOfRange, tr("The share of the wire's length must be from 0 to 1").to_string()));
    }
    let w = prj.pages[i].wires.iter().find(|w| w.id == line).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No wire with id {}", line)))?;
    let pos = w.at_share(t as f32);
    define_point(prj, i, line, pos, a)
}

/// The values of `a` for several definition points, checked.
fn point_change(prj: &Project, a: &Args) -> Result<conndef::Change, String> {
    Ok(conndef::Change {
        number: a.str("number").map(|v| v.trim().to_string()),
        color: a.str("color").map(|v| wire_color(prj, v)).transpose()?,
        cross_section: a.str("cross_section").map(cross_section).transpose()?,
        class: class_arg(prj, a)?,
        layer: line_layer_arg(prj, a)?,
        description: a.str("description").map(str::to_string),
        ..wire_change(a)?
    })
}

/// Refuses values beside the number in `a` for a point that gives the number only.
fn refuse_values(number_only: bool, a: &Args) -> Result<(), String> {
    let given = ["color", "cross_section", "class", "wire_type", "part", "line_layer", "pair", "description", "group"].iter().any(|n| a.str(n).is_some_and(|v| !v.trim().is_empty())) || num(a, "length").is_some_and(|l| l > 0.0);
    if number_only && given { Err(tr("A connection definition point for the wire number only takes no other values").to_string()) } else { Ok(()) }
}

/// The wire type, the part, the length and the grouping `a` gives, checked.
fn wire_change(a: &Args) -> Result<conndef::Change, String> {
    let length = num(a, "length").map(|l| l as f32);
    if length.is_some_and(|l| !(0.0..=conndef::MAX_LENGTH).contains(&l)) {
        return Err(crate::coded(crate::ErrorKind::OutOfRange, tr_fmt!("The length of a connection is from 0 to {} m", conndef::MAX_LENGTH)));
    }
    let number_only = a.value("number_only").and_then(Value::as_bool);
    refuse_values(number_only == Some(true), a)?;
    let text = |name: &str| a.str(name).map(|v| v.trim().to_string());
    if text("pair").is_some_and(|p| p == openecraft_core::model::line::NO_PAIR || p.contains(char::is_whitespace)) {
        return Err(tr("A pair index is one word, e.g. 2").to_string());
    }
    Ok(conndef::Change { pair: text("pair"), number_only, wire_type: text("wire_type"), part: text("part"), length, group: text("group"), ..Default::default() })
}

fn refuse_locked(prj: &Project, pages: impl Iterator<Item = usize>) -> Result<(), String> {
    let mut locked: Vec<u64> = pages.map(|pi| &prj.pages[pi]).filter(|p| p.locked).map(|p| p.id).collect();
    locked.sort_unstable();
    locked.dedup();
    if locked.is_empty() { Ok(()) } else { Err(openecraft_core::model::released::Refusal::of(prj, locked).refuse()) }
}

fn add_unplaced_connection(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let change = point_change(prj, a)?;
    let (from, to) = (a.req("from").trim().to_string(), a.req("to").trim().to_string());
    // The points in the order given: the key names them in that of their ids.
    let find = |name: &str| {
        prj.pages.iter().enumerate().find_map(|(page, pg)| {
            pg.symbols.iter().enumerate().find_map(|(sym, s)| {
                let pins = prj.symbol(&s.sym)?.pins.len();
                (0..pins).find(|&pin| openecraft_core::netlist::pin_designation(prj, openecraft_core::netlist::PinRef { page, sym, pin }) == name).map(|pin| (page, conndef::PinKey(s.id, pin)))
            })
        }).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No connection point {}", name)))
    };
    let ((page, a_end), (_, b_end)) = (find(&from)?, find(&to)?);
    if a_end == b_end {
        return Err(tr("A connection needs two different connection points").to_string());
    }
    let key = connection::ConnectionKey::new(a_end.into(), b_end.into());
    let (nl, open) = (openecraft_core::netlist::Netlist::build(prj, true), openecraft_core::netlist::Netlist::build(prj, false));
    if openecraft_core::netlist::connections(prj, &nl, &open).iter().any(|c| c.key == key) {
        return Err(tr_fmt!("There is a connection from {} to {} already", from, to));
    }
    refuse_locked(prj, std::iter::once(page))?;
    let id = prj.new_id();
    let mut cd = ConnDef { id, from: Some(a_end), to: Some(b_end), ..Default::default() };
    change.put(&mut cd);
    cd.fixed = !cd.number.is_empty();
    prj.pages[page].conn_defs.push(cd);
    Ok(json!({ "id": id, "key": key.to_string() }))
}

/// The page of the planned point `id`.
fn planned_page(prj: &Project, id: u64) -> Option<usize> {
    prj.pages.iter().position(|p| p.conn_defs.iter().any(|c| c.id == id && c.planned().is_some()))
}

fn delete_unplaced_connection(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let id = a.int("id").unwrap_or_default() as u64;
    let page = planned_page(prj, id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No unplaced connection {}", id)))?;
    refuse_locked(prj, std::iter::once(page))?;
    prj.pages[page].conn_defs.retain(|c| c.id != id);
    Ok(json!({ "deleted": id }))
}

fn place_connection(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = editable(prj, a.req("page"))?;
    let (connection, line) = (a.int("connection").unwrap_or_default() as u64, a.int("line").unwrap_or_default() as u64);
    let t = num(a, "t").unwrap_or(0.5);
    if !(0.0..=1.0).contains(&t) {
        return Err(crate::coded(crate::ErrorKind::OutOfRange, tr("The share of the wire's length must be from 0 to 1").to_string()));
    }
    let pos = prj.pages[i].wires.iter().find(|w| w.id == line).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No wire with id {}", line)))?.at_share(t as f32);
    let open = openecraft_core::netlist::Netlist::build(prj, false);
    let id = conndef::place(prj, &open, connection, i, line, pos)?;
    Ok(json!({ "id": id }))
}

fn unplace_connection(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let wire = a.int("wire").unwrap_or_default() as u64;
    let open = openecraft_core::netlist::Netlist::build(prj, false);
    refuse_locked(prj, open.net_of_wire(wire).into_iter().flat_map(|n| &n.wires).map(|w| w.0))?;
    let id = conndef::unplace(prj, wire)?;
    Ok(json!({ "id": id }))
}

fn update_connections(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let change = point_change(prj, a)?;
    let open = openecraft_core::netlist::Netlist::build(prj, false);
    // One wire of each numbering unit.
    let (mut units, mut seen): (Vec<openecraft_core::netlist::Net>, BTreeSet<u64>) = Default::default();
    let mut plans: Vec<(usize, u64)> = Vec::new();
    for id in a.ids("wires") {
        if let Some(page) = planned_page(prj, id) {
            plans.push((page, id));
            continue;
        }
        if seen.contains(&id) {
            continue;
        }
        let unit = openecraft_core::wirenum::unit_of_wire(prj, &open, id);
        let unit = unit.filter(|u| !u.wires.is_empty()).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No wire with id {}", id)))?;
        seen.extend(unit.wires.iter().map(|w| w.1));
        units.push(unit);
    }
    if units.len() + plans.len() > 1 && change.number.is_some() {
        return Err(tr("A wire number is given to one connection").to_string());
    }
    // A connection is changed on all its pages or not at all.
    let pages = units.iter().flat_map(|u| &u.wires).filter_map(|w| open.net_of_wire(w.1)).flat_map(|n| &n.wires).map(|w| w.0);
    refuse_locked(prj, pages.chain(plans.iter().map(|p| p.0)))?;
    let mut changed = 0;
    for &(page, id) in &plans {
        if let Some(cd) = prj.pages[page].conn_defs.iter_mut().find(|c| c.id == id) {
            refuse_values(cd.number_only, a)?;
            let was = cd.clone();
            change.put(cd);
            cd.fixed = !cd.number.is_empty();
            changed += usize::from(*cd != was);
        }
    }
    changed += units.iter().filter(|u| conndef::set_values(prj, &open, u.wires[0].1, &change)).count();
    Ok(json!({ "connections": units.len() + plans.len(), "changed": changed }))
}

fn merge_definition_points(ctx: &mut crate::Ctx, a: &Args) -> Result<Value, String> {
    let prj = ctx.project();
    let open = openecraft_core::netlist::Netlist::build(prj, false);
    let wires = a.value("wires").map(|_| a.ids("wires"));
    if let Some(lost) = wires.iter().flatten().find(|w| open.net_of_wire(**w).is_none()) {
        return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No wire with id {}", lost)));
    }
    let mut found = conndef::merged(prj, &open, wires.as_deref());
    let pages = |m: &conndef::Merge| m.gone.iter().map(|g| g.0).chain([m.page]).collect::<Vec<_>>();
    if wires.is_some() {
        refuse_locked(prj, found.iter().flat_map(pages))?;
    }
    found.retain(|m| !pages(m).iter().any(|pi| prj.pages[*pi].locked));
    let list: Vec<Value> = found.iter().map(|m| json!({ "id": m.point.id, "page": prj.pages[m.page].name, "merged": m.gone.iter().map(|g| g.1).collect::<Vec<_>>() })).collect();
    if !a.flag("dry_run") && !found.is_empty() {
        ctx.edit(|prj| {
            conndef::merge(prj, &found);
            Ok(())
        })?;
    }
    Ok(json!({ "points": list }))
}

fn set_wiring_order(prj: &mut Project, a: &Args) -> Result<Value, String> {
    use openecraft_core::netlist::{connections, order, pin_designation, Netlist};
    let wire = a.int("wire").unwrap_or_default() as u64;
    let open = Netlist::build(prj, false);
    let net = open.net_of_wire(wire).cloned().ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No wire with id {}", wire)))?;
    let mut points = Vec::new();
    for v in a.value("points").and_then(Value::as_array).into_iter().flatten() {
        let name = v.as_str().unwrap_or_default().trim();
        let key = order::named(prj, &net, name).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("The net has no connection point {}", name)))?;
        if points.contains(&key) {
            return Err(tr_fmt!("Connection point {} is given twice", name));
        }
        points.push(key);
    }
    refuse_locked(prj, net.wires.iter().map(|w| w.0))?;
    let page = net.wires.iter().find(|w| w.1 == wire).map_or(0, |w| w.0);
    let id = conndef::set_order(prj, &open, page, wire, points, a.flag("star"), false)?;
    let nl = Netlist::build(prj, true);
    let conns = connections(prj, &nl, &open);
    let wires: Vec<Value> = conns.iter().filter(|c| c.wires.iter().any(|w| net.wires.contains(w))).map(|c| json!({ "from": pin_designation(prj, c.a), "to": pin_designation(prj, c.b) })).collect();
    Ok(json!({ "id": id, "wires": wires }))
}

fn place_definition_points(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = editable(prj, a.req("page"))?;
    let pts = raw_points(a, "points");
    let [[x0, y0], [x1, y1]] = pts.as_slice() else {
        return Err(tr("The line needs a start and an end point").to_string());
    };
    // As given, not on the grid: a line between two wires has to stay there.
    let (from, to) = (on_paper(prj, i, *x0, *y0)?, on_paper(prj, i, *x1, *y1)?);
    let change = point_change(prj, a)?;
    let open = openecraft_core::netlist::Netlist::build(prj, false);
    let before = prj.clone();
    let (ids, changed) = conndef::place_across(prj, &open, i, from, to, &change);
    if ids.is_empty() {
        return Err(tr("The line crosses no wire").to_string());
    }
    refuse_values(prj.pages[i].conn_defs.iter().any(|c| c.number_only && ids.contains(&c.id)), a)?;
    refuse_released(&before, prj)?;
    let points: Vec<Value> = prj.pages[i].conn_defs.iter().filter(|c| ids.contains(&c.id)).map(|c| json!({ "id": c.id, "line": c.line, "x": c.pos.x, "y": c.pos.y })).collect();
    Ok(json!({ "ids": ids, "points": points, "wires_changed": changed }))
}

/// Refuses a change that reached a released page of `before`: a connection goes on on other pages than the one named.
fn refuse_released(before: &Project, after: &Project) -> Result<(), String> {
    let reached: Vec<u64> = before.pages.iter().zip(after.pages.iter()).filter(|(was, now)| was.locked && was != now).map(|(was, _)| was.id).collect();
    if reached.is_empty() {
        return Ok(());
    }
    Err(openecraft_core::model::released::Refusal::of(before, reached).refuse())
}

fn update_definition_points(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = editable(prj, a.req("page"))?;
    let ids: Vec<u64> = a.ids("ids").into_iter().collect();
    if let Some(id) = ids.iter().find(|id| !prj.pages[i].conn_defs.iter().any(|c| c.id == **id && !c.hidden)) {
        return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No connection definition point {}", id)));
    }
    let change = point_change(prj, a)?;
    let open = openecraft_core::netlist::Netlist::build(prj, false);
    let before = prj.clone();
    let changed = conndef::change_points(prj, &open, i, &ids, &change);
    refuse_values(prj.pages[i].conn_defs.iter().any(|c| c.number_only && ids.contains(&c.id)), a)?;
    refuse_released(&before, prj)?;
    Ok(json!({ "ids": ids, "wires_changed": changed }))
}

/// A point on no line for the connection from `from` to `to` (pre-planned, F06.8): it
/// gives that connection its values while it is not drawn. A connection planned already
/// keeps its point, which takes the values given.
fn plan_connection(prj: &mut Project, i: usize, a: &Args) -> Result<Value, String> {
    let end = |name: &str| -> Result<conndef::PinKey, String> {
        let text = a.str(name).unwrap_or_default();
        text.parse().ok().filter(|&e| conndef::locate(prj, e).is_some()).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No connection point {}", text)))
    };
    let (from, to) = (end("from")?, end("to")?);
    if from == to {
        return Err(tr("A connection needs two different connection points").to_string());
    }
    a.str("color").map(|v| wire_color(prj, v)).transpose()?;
    a.str("cross_section").map(cross_section).transpose()?;
    let class = class_arg(prj, a)?.unwrap_or_default();
    let layer = line_layer_arg(prj, a)?;
    let wire = wire_change(a)?;
    let text = |name: &str| a.str(name).unwrap_or_default().to_string();
    let fixed = a.str("number").is_some_and(|n| !n.is_empty());
    let key = connection::ConnectionKey::new(from.into(), to.into());
    let same = |c: &ConnDef| c.planned().is_some_and(|(f, t)| connection::ConnectionKey::new(f.into(), t.into()) == key);
    if let Some(pi) = prj.pages.iter().position(|pg| pg.conn_defs.iter().any(same)) {
        if prj.pages[pi].locked {
            return Err(openecraft_core::model::released::Refusal::of(prj, [prj.pages[pi].id]).refuse());
        }
        let cd = prj.pages[pi].conn_defs.iter_mut().find(|c| same(c)).expect("found above");
        refuse_values(wire.number_only.unwrap_or(cd.number_only), a)?;
        for (name, field) in [("number", &mut cd.number), ("color", &mut cd.color), ("cross_section", &mut cd.cross_section), ("description", &mut cd.description)] {
            if a.str(name).is_some() {
                *field = text(name);
            }
        }
        if a.str("number").is_some() {
            cd.fixed = fixed;
        }
        if a.str("class").is_some() {
            cd.class = class;
        }
        if let Some(l) = layer {
            cd.layer = l;
        }
        wire.put(cd);
        return Ok(json!({ "id": cd.id, "wires_changed": 0 }));
    }
    let id = prj.new_id();
    let mut cd = ConnDef { id, from: Some(from), to: Some(to), fixed, number: text("number"), color: text("color"), cross_section: text("cross_section"), description: text("description"), class, layer: layer.unwrap_or_default(), ..Default::default() };
    wire.put(&mut cd);
    prj.pages[i].conn_defs.push(cd);
    Ok(json!({ "id": id, "wires_changed": 0 }))
}

/// A new definition point at `pos` on the wire `line` (also where another one runs through the
/// same place) with the values of `a`, applied to its connection but for the number, which is
/// read from the point.
fn define_point(prj: &mut Project, i: usize, line: u64, pos: P, a: &Args) -> Result<Value, String> {
    a.str("color").map(|v| wire_color(prj, v)).transpose()?;
    a.str("cross_section").map(cross_section).transpose()?;
    let (class, layer) = (class_arg(prj, a)?, line_layer_arg(prj, a)?);
    let wire = wire_change(a)?;
    let open = openecraft_core::netlist::Netlist::build(prj, false);
    let mut cd = conndef::adopt_on(prj, &open, i, line, pos);
    wire.put(&mut cd);
    if let Some(c) = class {
        cd.class = c;
    }
    if let Some(l) = layer {
        cd.layer = l;
    }
    for (field, name) in [(&mut cd.number, "number"), (&mut cd.color, "color"), (&mut cd.cross_section, "cross_section"), (&mut cd.description, "description")] {
        if let Some(v) = a.str(name) {
            *field = v.to_string();
        }
    }
    if cd.number_only {
        cd.keep_number_only();
    }
    cd.id = prj.new_id();
    let id = cd.id;
    prj.pages[i].conn_defs.push(cd);
    let changed = conndef::apply(prj, &open, i, id);
    Ok(json!({ "id": id, "wires_changed": changed }))
}

/// A connection symbol with its routing and the wires of its connection.
fn tee_json(prj: &Project, page: usize, j: &Junction) -> Value {
    let nl = openecraft_core::netlist::Netlist::build(prj, true);
    let open = openecraft_core::netlist::Netlist::build(prj, false);
    let conns = openecraft_core::netlist::connections(prj, &nl, &open);
    let pin = |p| openecraft_core::netlist::pin_designation(prj, p);
    let wires: Vec<Value> = junctions::connections_of(prj, &open, &conns, page, j).into_iter().map(|i| json!({ "from": pin(conns[i].a), "to": pin(conns[i].b) })).collect();
    let kind = match j.kind {
        JunctionKind::Tee => "t_junction",
        JunctionKind::Corner => "corner",
        JunctionKind::Crossing => "crossing",
        JunctionKind::Bridge => "bridge",
        JunctionKind::Break => "break_point",
    };
    let mut v = json!({
        "id": j.id,
        "page": prj.pages[page].name,
        "x": j.pos.x,
        "y": j.pos.y,
        "kind": kind,
        "fits": junctions::fits(prj, &prj.pages[page], j),
        "routing": junctions::describe(j),
        "links": j.links().iter().map(|(a, b)| json!([a.name(), b.name()])).collect::<Vec<_>>(),
        "wires": wires,
    });
    match j.kind {
        JunctionKind::Corner => v["arms"] = json!(j.arms().iter().map(|d| d.name()).collect::<Vec<_>>()),
        JunctionKind::Crossing => {
            v["line"] = json!(if j.line() == TeeDir::Up { "vertical" } else { "horizontal" });
            v["variant"] = json!(j.variant);
            v["dot"] = json!(j.dot);
        }
        JunctionKind::Bridge => {
            v["direction"] = json!(j.dir.name());
            v["dot"] = json!(j.dot);
        }
        JunctionKind::Break => {}
        JunctionKind::Tee => {
            v["direction"] = json!(j.dir.name());
            v["variant"] = json!(j.variant);
            v["dot"] = json!(j.dot);
        }
    }
    v
}

/// The line of a crossing as given.
fn crossing_line(a: &Args) -> Result<Option<TeeDir>, String> {
    match a.str("line").map(|s| s.trim().to_ascii_lowercase()) {
        None => Ok(None),
        Some(s) if s == "vertical" => Ok(Some(TeeDir::Up)),
        Some(s) if s == "horizontal" => Ok(Some(TeeDir::Left)),
        Some(s) => Err(tr_fmt!("The line of a crossing is vertical or horizontal, not {}", s)),
    }
}

fn add_crossing(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = editable(prj, a.req("page"))?;
    let (x, y) = (num(a, "x").unwrap_or_default(), num(a, "y").unwrap_or_default());
    let pos = on_page(prj, i, x, y)?;
    let variant = match a.int("variant") {
        None => 2,
        Some(v @ 1..=2) => v as u8,
        Some(v) => return Err(tr_fmt!("Variant {} is not one of 1 to 2", v)),
    };
    let j = Junction { dir: crossing_line(a)?.unwrap_or(TeeDir::Up), variant, dot: a.flag("dot"), ..Junction::new(JunctionKind::Crossing, pos) };
    add_symbol(prj, a, i, j)
}

fn add_bridge(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = editable(prj, a.req("page"))?;
    let (x, y) = (num(a, "x").unwrap_or_default(), num(a, "y").unwrap_or_default());
    let pos = on_page(prj, i, x, y)?;
    let j = Junction { dir: tee_direction(a)?.unwrap_or(TeeDir::Up), dot: a.flag("dot"), ..Junction::new(JunctionKind::Bridge, pos) };
    add_symbol(prj, a, i, j)
}

fn add_break_point(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = editable(prj, a.req("page"))?;
    let (x, y) = (num(a, "x").unwrap_or_default(), num(a, "y").unwrap_or_default());
    let pos = on_page(prj, i, x, y)?;
    if prj.pages[i].junctions.iter().any(|o| o.pos.same(pos)) {
        return Err(tr("There is a connection symbol at this point already").to_string());
    }
    let removed = routing::break_wires(prj, i, pos);
    let j = Junction { id: prj.new_id(), ..Junction::new(JunctionKind::Break, pos) };
    prj.pages[i].junctions.push(j.clone());
    let mut v = tee_json(prj, i, &j);
    v["wires_changed"] = json!(removed);
    Ok(v)
}

/// The arms of a corner as given: a vertical and a horizontal direction.
fn corner_arms(a: &Args) -> Result<Option<(TeeDir, TeeDir)>, String> {
    let Some(text) = a.str("arms") else { return Ok(None) };
    let dirs: Vec<TeeDir> = text.split(|c: char| c == ',' || c.is_whitespace()).filter(|s| !s.is_empty()).map(|s| TeeDir::parse(s).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown direction {}: left, right, up or down", s)))).collect::<Result<_, _>>()?;
    junctions::corner_of(&dirs).map(Some).ok_or_else(|| tr_fmt!("The arms of a corner are one vertical and one horizontal direction, e.g. down left, not {}", text))
}

/// Adds a connection symbol and, when asked, the automatic connections to its arms.
fn add_symbol(prj: &mut Project, a: &Args, page: usize, mut j: Junction) -> Result<Value, String> {
    let replaced = if a.flag("replace") { routing::replace_junction(prj, page, &j).transpose()? } else { None };
    if replaced.is_none() && prj.pages[page].junctions.iter().any(|o| o.pos.same(j.pos)) {
        return Err(tr("There is a connection symbol at this point already").to_string());
    }
    j.id = replaced.unwrap_or_else(|| prj.new_id());
    let id = j.id;
    if replaced.is_none() {
        prj.pages[page].junctions.push(j.clone());
    }
    let drawn = if a.flag("autoconnect") { routing::apply_autoconnect(prj, page, &BTreeSet::from([id])) } else { 0 };
    let mut v = tee_json(prj, page, &j);
    v["wires_drawn"] = json!(drawn);
    Ok(v)
}

fn add_corner(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = editable(prj, a.req("page"))?;
    let (x, y) = (num(a, "x").unwrap_or_default(), num(a, "y").unwrap_or_default());
    let pos = on_page(prj, i, x, y)?;
    let (v, h) = match corner_arms(a)? {
        Some(arms) => arms,
        None => junctions::arms(&prj.pages[i], pos).as_deref().and_then(junctions::corner_of).unwrap_or((TeeDir::Down, TeeDir::Right)),
    };
    add_symbol(prj, a, i, Junction::corner(pos, v, h))
}

fn tee_direction(a: &Args) -> Result<Option<TeeDir>, String> {
    match a.str("direction") {
        None => Ok(None),
        Some(d) => TeeDir::parse(d).map(Some).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown direction {}: left, right, up or down", d))),
    }
}

fn tee_variant(a: &Args) -> Result<Option<u8>, String> {
    match a.int("variant") {
        None => Ok(None),
        Some(v @ 1..=4) => Ok(Some(v as u8)),
        Some(v) => Err(tr_fmt!("Variant {} is not one of 1 to 4", v)),
    }
}

fn add_t_junction(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = editable(prj, a.req("page"))?;
    let (x, y) = (num(a, "x").unwrap_or_default(), num(a, "y").unwrap_or_default());
    let pos = on_page(prj, i, x, y)?;
    let dir = match tee_direction(a)? {
        Some(d) => d,
        // On a corner the third wire is still to come.
        None if a.flag("replace") && prj.pages[i].junctions.iter().any(|o| o.pos.same(pos)) => {
            let tee = Junction { variant: tee_variant(a)?.unwrap_or(3), ..Junction::new(JunctionKind::Tee, pos) };
            routing::orient_junction(&prj.symbol_table(), &prj.pages[i], tee, a.flag("autoconnect")).dir
        }
        None => junctions::arms(&prj.pages[i], pos)
            .as_deref()
            .and_then(junctions::stem_of)
            .ok_or_else(|| tr_fmt!("No three wires meet at {} / {} mm: give the direction of the stem", mm(x), mm(y)))?,
    };
    let j = Junction { pos, dir, variant: tee_variant(a)?.unwrap_or(3), dot: a.flag("dot"), ..Default::default() };
    add_symbol(prj, a, i, j)
}

fn update_connection_symbol(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let i = editable(prj, a.req("page"))?;
    let id = a.int("id").unwrap_or_default() as u64;
    let (dir, arms, line) = (tee_direction(a)?, corner_arms(a)?, crossing_line(a)?);
    let dot = a.value("dot").and_then(Value::as_bool);
    let Some(j) = prj.pages[i].junctions.iter_mut().find(|j| j.id == id) else { return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No connection symbol with id {}", id))) };
    // The parameters a kind has: the others are refused.
    let allowed: &[&str] = match j.kind {
        JunctionKind::Tee => &["direction", "variant", "dot"],
        JunctionKind::Corner => &["arms"],
        JunctionKind::Crossing => &["line", "variant", "dot"],
        JunctionKind::Bridge => &["direction", "dot"],
        JunctionKind::Break => return Err(tr("A break point has nothing to change").to_string()),
    };
    for name in ["direction", "variant", "dot", "arms", "line"] {
        if a.value(name).is_some() && !allowed.contains(&name) {
            return Err(tr_fmt!("A {} has no {}; it takes {}", junctions::kind_name(j.kind), name, allowed.join(", ")));
        }
    }
    let variant = match (j.kind, a.int("variant")) {
        (_, None) => None,
        (JunctionKind::Crossing, Some(v @ 1..=2)) => Some(v as u8),
        (JunctionKind::Crossing, Some(v)) => return Err(tr_fmt!("Variant {} is not one of 1 to 2", v)),
        _ => tee_variant(a)?,
    };
    if let Some((v, h)) = arms {
        *j = Junction::corner(j.pos, v, h);
        j.id = id;
    }
    if let Some(d) = dir.or(line) {
        j.dir = d;
    }
    if let Some(v) = variant {
        j.variant = v;
    }
    if let Some(d) = dot {
        j.dot = d;
    }
    let j = j.clone();
    Ok(tee_json(prj, i, &j))
}

fn list_connection_symbols(prj: &Project, a: &Args) -> Result<Value, String> {
    let page = a.str("page").map(|name| page_index(prj, name)).transpose()?;
    let list: Vec<Value> = prj
        .pages
        .iter()
        .enumerate()
        .filter(|(i, _)| page.is_none_or(|p| p == *i))
        .flat_map(|(i, pg)| pg.junctions.iter().map(move |j| (i, j)))
        .map(|(i, j)| tee_json(prj, i, j))
        .collect();
    Ok(Value::Array(list))
}

#[cfg(test)]
mod tests;
