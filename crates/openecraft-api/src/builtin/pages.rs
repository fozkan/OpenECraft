//! Page commands: list, show, add, change and delete pages and page sections.

use crate::builtin::common::*;
use crate::params::{optional, optional_values, param, Args, Kind};
use crate::{Ctx, Info, Plugin, Registry};
use super::{add_ctx_commands, info, CtxSpec};
use openecraft_core::engine::{PropRef, Value as Prop};
use openecraft_core::model::*;
use openecraft_core::netlist::Netlist;
use openecraft_core::structure::{self, Aspect, Dt};
use openecraft_core::numbering::{self, PageNumbering};
use openecraft_core::{frame, ops, potentials, sections};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};

pub mod adapt;

pub struct Pages;

impl Plugin for Pages {
    fn info(&self) -> Info {
        info("pages", tr_const!("Pages"), tr_const!("Lists, changes and deletes pages and page sections"))
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        add_ctx_commands(reg, CTX_COMMANDS)
    }
}

const NEW_IDENTIFIER: &str = tr_const!("New identifier of the pages at this aspect of the structure; empty: none; left out: it stays");

/// The commands that work through a [`Ctx`]: the list commands read through `ctx.project()`, what the
/// others change in the pages and in the section table is typed ops.
/// All are listed in `builtin::TYPED`.
pub static CTX_COMMANDS: &[CtxSpec] = &[
    CtxSpec {
        name: "list_pages",
        help: tr_const!("Lists the pages of the project"),
        params: &[optional("work_area", Kind::Str, tr_const!("Only the pages of this work area (list_structure)")), openecraft_core::exporters::WORKING_SECTION],
        run: |c, a| list_pages(c.project(), a),
    },
    CtxSpec {
        name: "get_page",
        help: tr_const!("Shows the content of a page: symbols with their connection point positions, wires and texts"),
        params: &[PAGE],
        run: |c, a| get_page(c.project(), a),
    },
    CtxSpec {
        name: "list_cross_references",
        help: tr_const!("Cross references"),
        params: &[
            optional("id", Kind::Int, tr_const!("Symbol ID")),
            optional("page", Kind::Str, tr_const!("Page")),
        ],
        run: |c, a| openecraft_core::frame::with_column_offsets(c.project(), || list_cross_references(c.project(), a)),
    },
    CtxSpec {
        name: "list_sections",
        help: tr_const!("Lists the page sections in tree order; the page names start with the section number"),
        params: &[],
        run: |c, a| list_sections(c.project(), a),
    },
    CtxSpec {
        name: "set_cross_references",
        help: tr_const!("Sets how cross references are shown (only the given settings) and shows the settings"),
        params: &[
            optional("prefix", Kind::Str, tr_const!("In front of the page name (default /)")),
            optional("separator", Kind::Str, tr_const!("Between page and column (default .)")),
            optional("row", Kind::Bool, tr_const!("Show the row after the column")),
            optional("row_separator", Kind::Str, tr_const!("Between column and row when row is shown (default: same as separator; empty string joins them, e.g. /3.4B)")),
            optional("structure", Kind::Str, tr_const!("Structure of the target page: different (default), always or never")),
            optional("page", Kind::Str, tr_const!("Page of the target: full (default) or local (number within the section if both pages are in the same section)")),
            optional("interruptions", Kind::Str, tr_const!("Interruption points refer to: all (default), star, pairs or chain")),
            optional("interruption_text", Kind::Str, tr_const!("Cross reference text of interruption points with placeholders: {ref} (default), {page}, {column}, {row}, {device}, {device.short}, {pin}, {label}, {medium}")),
            optional("fluid_interruption_text", Kind::Str, tr_const!("The same of interruption points on fluid lines, for example {label}-{medium}{page}-{row}/{column} after ISO 1219-2 (empty: as the other points)")),
            optional("interruption_columns", Kind::Int, tr_const!("How many cross references of an interruption point stand side by side before the next row: 0 all in one line (default), 1 one below the other")),
            optional("interruption_limit", Kind::Int, tr_const!("How many cross references of an interruption point are drawn, the others as their number: 0 all (default)")),
            optional("contact_image", Kind::Bool, tr_const!("Draw the contact image of coils and overload relays (default true)")),
            optional("contact_image_devices", Kind::Bool, tr_const!("Other main functions (motor protection switches, circuit breakers …) draw a contact image of their auxiliary contacts too (default false)")),
            optional_values("contact_image_place", tr_const!("Where contact images are drawn: symbol (below the symbol, default) or bottom (at the bottom of the page)"), &ContactImagePlace::KEYS),
            optional_values("contact_image_form", tr_const!("How contact images are drawn: mirror (the contacts with their connection points, default) or cross (the cross references below a normally open and a normally closed contact)"), &ContactImageForm::KEYS),
            optional("parentheses", Kind::Bool, tr_const!("Cross references in parentheses: (/3.4) (default false)")),
            optional("row_first", Kind::Bool, tr_const!("The row before the column where both are shown: /3.B.4 (default false)")),
            optional("omit_same_page", Kind::Bool, tr_const!("A target on the same page is named by its place alone: .4 (default false)")),
            optional("differing_aspects", Kind::Bool, tr_const!("With structure different, only the aspects of the target page that differ: +CAB2/3.4 (default false)")),
            optional("prefixes", Kind::Object, tr_const!("Prefix of references by the class of the target page: {schematic, overview, graphic, report, panel}; null or missing: the usual prefix")),
            optional("no_references", Kind::Str, tr_const!("Representation types that do not refer to each other: from>to, separated by commas (single_line>multi_line, overview>multi_line; empty: all refer)")),
            optional("first_only", Kind::Bool, tr_const!("Show only the first cross reference to each representation type: the first main function, device box (default false)")),
        ],
        run: set_cross_references,
    },
    CtxSpec {
        name: "add_section",
        help: tr_const!("Adds a page section with the next free number"),
        params: &[
            optional("parent", Kind::Str, tr_const!("Section to add a subsection to (default: top level)")),
            optional("number", Kind::Str, tr_const!("Number within the parent (default: the next free one)")),
            optional("description", Kind::Str, tr_const!("Description")),
        ],
        run: add_section,
    },
    CtxSpec {
        name: "set_section",
        help: tr_const!("Changes number, description or parent of a page section; the names of its pages follow"),
        params: &[
            SECTION,
            optional("number", Kind::Str, tr_const!("New number within the parent")),
            optional("description", Kind::Str, tr_const!("Description")),
            optional("parent", Kind::Str, tr_const!("Moves the section into this one (empty = top level)")),
            optional("move", Kind::Str, tr_const!("up or down: swaps place and number with the neighbouring section")),
            optional("before", Kind::Str, tr_const!("Moves the section before this section of its parent (or of the parent given); it keeps its number unless that number is taken there (renumber with renumber_pages sections)")),
        ],
        run: set_section,
    },
    CtxSpec {
        name: "delete_section",
        help: tr_const!("Deletes a page section; its pages and subsections go to the section above"),
        params: &[SECTION],
        run: delete_section,
    },
    CtxSpec {
        name: "set_section_separator",
        help: tr_const!("Sets what stands between the section and the page number in page names (C.1, C1, C-1); the names of the pages follow"),
        params: &[param("separator", Kind::Str, tr_const!(". (default), empty for none or another character such as -"))],
        run: set_section_separator,
    },
    CtxSpec {
        name: "set_page",
        help: tr_const!("Changes name, description or structure of a page"),
        params: &[
            PAGE,
            optional("name", Kind::Str, tr_const!("New page name")),
            optional("description", Kind::Str, tr_const!("Description")),
            optional("frame", Kind::Str, tr_const!("Plot frame (list_frames); empty = the project default")),
            optional("title_block", Kind::Str, tr_const!("Title block (list_title_blocks); empty = the project default")),
            optional("scale", Kind::Num, tr_const!("Drawing scale: real length per millimetre on the page, e.g. 50 for 1 : 50 (sizes of shapes, new dimensions)")),
            optional("grid", Kind::Num, tr_const!("Grid size of the page in mm, one of the editor's grid sizes (View › Grid size), which the editor and the commands snap to on it (schematic, overview and graphics pages only); 0: none of its own, the user's grid size applies in the editor and 4 mm in the commands")),
            optional("assignment", Kind::Str, tr_const!("Functional assignment aspect (==) of the page; the devices on the page move along")),
            optional("function", Kind::Str, tr_const!("Function aspect (=) of the page; the devices on the page move along")),
            optional("installation", Kind::Str, tr_const!("Installation site aspect (++) of the page; the devices on the page move along")),
            optional("location", Kind::Str, tr_const!("Location aspect (+) of the page; the devices on the page move along")),
            optional("other", Kind::Str, tr_const!("Other aspect (#) of the page; the devices on the page move along")),
            optional("product", Kind::Str, tr_const!("Higher-level product aspect (-) of the page; the devices on the page move along")),
            DOCUMENT,
            optional("section", Kind::Str, tr_const!("Moves the page into this section (list_sections; empty = top level); its name gets the section number")),
            optional("before", Kind::Str, tr_const!("Moves the page before this page of its section (or of the section given)")),
            optional("condition", Kind::Str, tr_const!("On a page of a project template: OPTION=value, OPTION!=value, OPTION=a|b joined by & (parameters and formulas of get_template); a project started from the template leaves the page out when it does not hold. Empty: always")),
            optional("tags", Kind::Bool, tr_const!("Installation plan: the device tags beside the symbols")),
            optional("circuit_colors", Kind::Bool, tr_const!("Installation plan: symbols and connections in the colour of their circuit, with a legend")),
            optional("connections", Kind::Bool, tr_const!("Installation plan: the connections of the circuits from device to device")),
            optional("room_names", Kind::Bool, tr_const!("Installation plan: the names of the rooms")),
            optional("room_descriptions", Kind::Bool, tr_const!("Installation plan: the descriptions of the rooms (those of their location identifiers)")),
            optional("legend", Kind::Bool, tr_const!("Installation plan: the legend of the circuits")),
            optional("legend_at", Kind::Str, tr_const!("Installation plan: where the legend stands: right, left, top or bottom")),
            optional("tag_size", Kind::Num, tr_const!("Installation plan: font size of the device tags in pt")),
            optional("room_size", Kind::Num, tr_const!("Installation plan: font size of the rooms in pt")),
            optional("legend_size", Kind::Num, tr_const!("Installation plan: font size of the legend in pt")),
            optional("symbol_scale", Kind::Num, tr_const!("Installation plan: size of the device symbols in % (100: the usual size)")),
            optional("cabinet_scale", Kind::Num, tr_const!("Installation plan: size of the cabinet symbols in % (100: their footprint)")),
            optional("rooms", Kind::Str, tr_const!("Installation plan: the rooms the page is about, comma separated (the rest of the level is cut off at the edge); empty: the whole level")),
            optional("tag_parts", Kind::Str, tr_const!("Installation plan: the aspects of the device tags shown, comma separated (assignment, function, installation, location, other, product or ==, =, ++, +, #, -); all: the full tag")),
            optional("view", Kind::Str, tr_const!("Model view: the direction its first view looks from: front, door_inside, back, left, right, top, bottom or iso (set_model_view for further views)")),
            optional("section_axis", Kind::Str, tr_const!("Model view: the axis (x, y or z) of the plane the model is cut at; none: no section")),
            optional("section_at", Kind::Num, tr_const!("Model view: where the section plane cuts its axis in mm (what lies beyond is left out)")),
            optional("section_flip", Kind::Bool, tr_const!("Model view: leave out what lies before the section plane instead")),
            optional("explode", Kind::Num, tr_const!("Model view: how far the parts move apart (0: not exploded, 1: twice as far from the middle)")),
            optional("explode_axis", Kind::Str, tr_const!("Model view: the axis (x, y or z) the parts move apart along")),
            optional("dimension", Kind::Str, tr_const!("Model view: adds a dimension between two points of the model in mm: x1,y1,z1,x2,y2,z2; none: removes all dimensions")),
            optional("lineup", Kind::Bool, tr_const!("Model view: the whole line-up the enclosure is bayed in instead of the enclosure alone")),
            optional("enclosure_info", Kind::Bool, tr_const!("Mounting layout: the line at the bottom with the name, part and size of the enclosures (default: true)")),
            optional("show_scale", Kind::Bool, tr_const!("Mounting layout: writes the scale of the views (default: true)")),
            optional("tag_legend_at", Kind::Str, tr_const!("Mounting layout: where the legend of the numbers stands, in mm from the top left corner of the drawing area: x,y; auto: at the right")),
            optional("mounting_face", Kind::Str, tr_const!("Mounting layout: the one face shown alone, larger and with the legend plates of its devices (plate, door, left, right, rear, roof or bottom); all: every face that carries items")),
        ],
        run: set_page,
    },
    CtxSpec {
        name: "set_model_view",
        help: tr_const!("Changes, adds or removes a view of a model view page: enclosure, direction, doors, line-up, section, explosion, crop, detail, dimensions, tags, titles, scale and place on the page"),
        params: &[
            PAGE,
            optional("view", Kind::Int, tr_const!("Number of the view (1 is the first one); none: a new view")),
            optional("enclosure", Kind::Str, tr_const!("Tag of the enclosure the view shows (default: that of the page); a page can show several")),
            optional("dir", Kind::Str, tr_const!("The direction the view looks from: front, door_inside, back, left, right, top, bottom or iso")),
            optional("doors", Kind::Bool, tr_const!("The doors shown closed (otherwise they are left out and the inside shows)")),
            optional("lineup", Kind::Bool, tr_const!("Model view: the whole line-up the enclosure is bayed in instead of the enclosure alone")),
            optional("section_axis", Kind::Str, tr_const!("Model view: the axis (x, y or z) of the plane the model is cut at; none: no section")),
            optional("section_at", Kind::Num, tr_const!("Model view: where the section plane cuts its axis in mm (what lies beyond is left out)")),
            optional("section_flip", Kind::Bool, tr_const!("Model view: leave out what lies before the section plane instead")),
            optional("explode", Kind::Num, tr_const!("Model view: how far the parts move apart (0: not exploded, 1: twice as far from the middle)")),
            optional("explode_axis", Kind::Str, tr_const!("Model view: the axis (x, y or z) the parts move apart along")),
            optional("at", Kind::Str, tr_const!("The middle of the view on the page in mm from the top left corner of the drawing area: x,y; auto: beside the other views")),
            optional("scale", Kind::Num, tr_const!("Scale of the view and of the others of its enclosure: real length per millimetre on the page, e.g. 10 for 1 : 10")),
            optional("independent", Kind::Bool, tr_const!("The view stands for itself: the scale and the enclosure of the others of its enclosure do not change with it")),
            optional("region", Kind::Str, tr_const!("Only this part of the view, in real mm from its top left corner: x,y,width,height; all: the whole view")),
            optional("overall_dimensions", Kind::Bool, tr_const!("The overall width and height dimensioned (the depth in a top view; not in an isometric view)")),
            OVERALL_WIDTH,
            OVERALL_HEIGHT,
            HORIZONTAL_GAP,
            VERTICAL_GAP,
            optional("dimension", Kind::Str, tr_const!("Adds a dimension between two points of the view, in real mm from its top left corner: x1,y1,x2,y2 and optionally the distance of its line in mm on the page; none removes the dimensions of the view")),
            optional("detail", Kind::Str, tr_const!("Letter of a detail: its region is framed with it in the other views of the same direction; none: no detail. A new view with a letter is independent")),
            optional("hide", Kind::Str, tr_const!("What the view leaves out, separated by commas: devices, rails (with ducts and busbars), tags, plates (the legend plates under devices); none: shows all")),
            optional("numbers", Kind::Bool, tr_const!("Devices too small for their tag show a number of the legend (default: true); false: they show the tag itself, made to fit")),
            TAG_HEIGHT,
            SMALLEST_TAG,
            TAG_ORIENTATION,
            TAG_BACKGROUND,
            NAME_HEIGHT,
            DESCRIPTION_HEIGHT,
            NAME_COLOR,
            PLATE_HEIGHT,
            optional("title", Kind::Str, tr_const!("Name above the view, in which fields in braces are filled in: default, view, enclosure, scale; default: as the page has it, auto: the view direction, empty: no title")),
            optional("title_below", Kind::Str, tr_const!("Description below the view, with the fields of the title")),
            optional("front_top_bottom", Kind::Bool, tr_const!("The front on the left, the top above the bottom beside it; views placed by hand go back to the automatic places")),
            optional("automatic", Kind::Bool, tr_const!("Places the views automatically side by side at one scale again; the places and scales set by hand are lost")),
            optional("remove", Kind::Bool, tr_const!("Removes the view; without the last placed one the page places its views automatically again")),
        ],
        run: set_model_view,
    },
    CtxSpec {
        name: "set_model_dimension",
        help: tr_const!("Changes or removes a dimension of a view of a model view page: its points, line, text and colour (set_model_view --dimension adds one)"),
        params: &[
            PAGE,
            param("view", Kind::Int, tr_const!("Number of the view (1 is the first one)")),
            param("dimension", Kind::Str, tr_const!("Number of the dimension of the view (1 is the first one), or width or height: the overall one")),
            optional("points", Kind::Str, tr_const!("The two points of the view it measures between, in real mm from its top left corner: x1,y1,x2,y2")),
            optional("direction", Kind::Str, tr_const!("horizontal, vertical or aligned with its points")),
            optional("offset", Kind::Num, tr_const!("Distance of the dimension line in mm on the page")),
            optional("text", Kind::Str, tr_const!("Shown instead of the length; empty: the length")),
            TEXT_HEIGHT,
            DECIMALS,
            UNIT,
            LINE_END,
            LINE_END_SIZE,
            COLOR,
            optional("remove", Kind::Bool, tr_const!("Removes the dimension")),
        ],
        run: set_model_dimension,
    },
    CtxSpec {
        name: "set_model_defaults",
        help: tr_const!("Sets what the views of a model view page and their dimensions take without a setting of their own (set_model_view, set_model_dimension); default: as the program has it"),
        params: &[
            PAGE,
            optional("title", Kind::Str, tr_const!("Name above the views, in which fields in braces are filled in: default, view, enclosure, scale; empty: no title")),
            HORIZONTAL_GAP,
            VERTICAL_GAP,
            TAG_HEIGHT,
            SMALLEST_TAG,
            TAG_ORIENTATION,
            TAG_BACKGROUND,
            NAME_HEIGHT,
            DESCRIPTION_HEIGHT,
            NAME_COLOR,
            PLATE_HEIGHT,
            OVERALL_WIDTH,
            OVERALL_HEIGHT,
            TEXT_HEIGHT,
            DECIMALS,
            UNIT,
            LINE_END,
            LINE_END_SIZE,
            COLOR,
        ],
        run: set_model_defaults,
    },
    CtxSpec {
        name: "set_mounting_view",
        help: tr_const!("Changes, adds or removes a view of a mounting layout page: the face, its place on the page and its own scale. The first change starts from the views the page shows; set_page --mounting_face all places them automatically again"),
        params: &[
            PAGE,
            optional("view", Kind::Int, tr_const!("Number of the view (1 is the first one); none: a new view")),
            optional("enclosure", Kind::Str, tr_const!("Tag of the enclosure the view shows (default: that of the page); a page can show several")),
            optional("face", Kind::Str, tr_const!("The face the view shows: plate, door, left, right, rear, roof, bottom or a side of a mounting plane (plane1a)")),
            optional("at", Kind::Str, tr_const!("The middle of the view on the page in mm from the top left corner of the drawing area: x,y")),
            optional("scale", Kind::Num, tr_const!("Scale of the view and of the others of its enclosure: real length per millimetre on the page, e.g. 10 for 1 : 10")),
            optional("independent", Kind::Bool, tr_const!("The view stands for itself: the scale and the enclosure of the others of its enclosure do not change with it")),
            optional("region", Kind::Str, tr_const!("Only this part of the face, in real mm from its top left corner: x,y,width,height; all: the whole face")),
            optional("overall_dimensions", Kind::Bool, tr_const!("The width and height of what the view shows dimensioned")),
            OVERALL_WIDTH,
            OVERALL_HEIGHT,
            HORIZONTAL_GAP,
            VERTICAL_GAP,
            optional("dimension", Kind::Str, tr_const!("Adds a dimension between two points of the face, in real mm from its top left corner: x1,y1,x2,y2 and optionally the distance of its line in mm on the page; none removes the dimensions of the view")),
            optional("detail", Kind::Str, tr_const!("Letter of a detail: its region is framed with it in the other views of the face; none: no detail. A new view with a letter is independent")),
            optional("hide", Kind::Str, tr_const!("What the view leaves out, separated by commas: devices, rails (with ducts and busbars), tags, plates (the legend plates a region shows); none: shows all")),
            optional("door_outline", Kind::Bool, tr_const!("The door and its devices dashed over the mounting plate")),
            optional("door_inside", Kind::Bool, tr_const!("The inside of the door, mirrored, with its cable ducts shown solid")),
            optional("numbers", Kind::Bool, tr_const!("Devices too small for their tag show a number of the legend (default: true); false: they show the tag itself, made to fit")),
            TAG_HEIGHT,
            SMALLEST_TAG,
            TAG_ORIENTATION,
            TAG_BACKGROUND,
            NAME_HEIGHT,
            DESCRIPTION_HEIGHT,
            NAME_COLOR,
            PLATE_HEIGHT,
            optional("title", Kind::Str, tr_const!("Name above the view, in which fields in braces are filled in: default, view, enclosure, scale; default: as the page has it, auto: the name of the face, empty: no title")),
            optional("title_below", Kind::Str, tr_const!("Description below the view, with the fields of the title")),
            optional("remove", Kind::Bool, tr_const!("Removes the view; without the last one the page places its views automatically again")),
        ],
        run: set_mounting_view,
    },
    CtxSpec {
        name: "set_mounting_dimension",
        help: tr_const!("Changes or removes a dimension of a view of a mounting layout page: its points, line, text and colour (set_mounting_view --dimension adds one)"),
        params: &[
            PAGE,
            param("view", Kind::Int, tr_const!("Number of the view (1 is the first one)")),
            param("dimension", Kind::Str, tr_const!("Number of the dimension of the view (1 is the first one), or width or height: the overall one")),
            optional("points", Kind::Str, tr_const!("The two points of the face it measures between, in real mm from its top left corner: x1,y1,x2,y2")),
            optional("direction", Kind::Str, tr_const!("horizontal, vertical or aligned with its points")),
            optional("offset", Kind::Num, tr_const!("Distance of the dimension line in mm on the page")),
            optional("text", Kind::Str, tr_const!("Shown instead of the length; empty: the length")),
            TEXT_HEIGHT,
            DECIMALS,
            UNIT,
            LINE_END,
            LINE_END_SIZE,
            COLOR,
            optional("remove", Kind::Bool, tr_const!("Removes the dimension")),
        ],
        run: set_mounting_dimension,
    },
    CtxSpec {
        name: "set_mounting_defaults",
        help: tr_const!("Sets what the views of a mounting layout page and their dimensions take without a setting of their own (set_mounting_view, set_mounting_dimension); default: as the program has it"),
        params: &[
            PAGE,
            optional("title", Kind::Str, tr_const!("Name above the views, in which fields in braces are filled in: default, view, enclosure, scale; empty: no title")),
            HORIZONTAL_GAP,
            VERTICAL_GAP,
            TAG_HEIGHT,
            SMALLEST_TAG,
            TAG_ORIENTATION,
            TAG_BACKGROUND,
            NAME_HEIGHT,
            DESCRIPTION_HEIGHT,
            NAME_COLOR,
            PLATE_HEIGHT,
            OVERALL_WIDTH,
            OVERALL_HEIGHT,
            TEXT_HEIGHT,
            DECIMALS,
            UNIT,
            LINE_END,
            LINE_END_SIZE,
            COLOR,
        ],
        run: set_mounting_defaults,
    },
    CtxSpec {
        name: "move_pages",
        help: tr_const!("Moves pages to another structure, e.g. another function or location, in one step"),
        params: &[
            optional("pages", Kind::Str, tr_const!("The pages to move (names separated by commas)")),
            optional("ids", Kind::Ids, tr_const!("Ids of the pages to move, instead of or beside their names")),
            optional("assignment", Kind::Str, NEW_IDENTIFIER),
            optional("function", Kind::Str, NEW_IDENTIFIER),
            optional("installation", Kind::Str, NEW_IDENTIFIER),
            optional("location", Kind::Str, NEW_IDENTIFIER),
            optional("other", Kind::Str, NEW_IDENTIFIER),
            optional("product", Kind::Str, NEW_IDENTIFIER),
            optional("devices", Kind::Bool, tr_const!("The devices on the pages get the new structure too (default true)")),
            optional("renumber", Kind::Bool, tr_const!("Pages whose number is used in the new structure get the next free one there; without it the move is refused (default false)")),
        ],
        run: move_pages,
    },
    CtxSpec {
        name: "duplicate_pages",
        help: tr_const!("Copies pages within the project: the copies get free page names and their devices, strips, plugs and cables new tags, so that their cross references stay among the copies"),
        params: &[
            param("pages", Kind::Str, tr_const!("The pages to copy (names separated by commas)")),
            optional("after", Kind::Str, tr_const!("Inserts the copies after this page (default: after the last of the pages copied)")),
            adapt::ASSIGNMENT, adapt::FUNCTION, adapt::INSTALLATION, adapt::LOCATION, adapt::OTHER, adapt::PRODUCT, adapt::DOCUMENT,
            adapt::ADAPT, adapt::TAGS, adapt::AUTOMATIC_NAMES,
        ],
        run: duplicate_pages,
    },
    CtxSpec {
        name: "delete_page",
        help: tr_const!("Deletes a page; with the first page of a report also the pages the report continues on"),
        params: &[PAGE],
        run: delete_page,
    },
    CtxSpec {
        name: "renumber_page",
        help: tr_const!("Gives one page the next free page number of its section and designation, e.g. a page whose name another page has too"),
        params: &[param("id", Kind::Int, tr_const!("Page id"))],
        run: renumber_page,
    },
    CtxSpec {
        name: "renumber_pages",
        help: tr_const!("Numbers the pages with a start value and step; released pages keep their name"),
        params: &[
            optional("start", Kind::Int, tr_const!("First page number (default 1)")),
            optional("step", Kind::Int, tr_const!("Counting step (default 1)")),
            optional("per_structure", Kind::Bool, tr_const!("Start again on every page whose designation (structure and document kind) differs from the page before")),
            optional("subpages", Kind::Bool, tr_const!("Pages with a suffix (3.a) stay sub-pages of the page before (default true)")),
            optional("sections", Kind::Bool, tr_const!("Number the sections 1, 2, 3 … on every level first")),
            optional("pages", Kind::Str, tr_const!("Only these pages (names separated by commas)")),
        ],
        run: renumber_pages,
    },
    CtxSpec {
        name: "sort_pages",
        help: tr_const!("Sorts the pages by their designation within the sections: by the levels of the page tree (all aspects without), the codes of a page aspect in the order of their definition, then by page number"),
        params: &[],
        run: sort_pages,
    },
    CtxSpec {
        name: "list_page_types",
        help: tr_const!("Lists the page types: the built-in ones and those of the project, with their flags"),
        params: &[],
        run: |c, _| Ok(list_page_types(c.project())),
    },
    CtxSpec {
        name: "define_page_type",
        help: tr_const!("Adds or changes a page type of the project based on a built-in one; a type with the key of a built-in one takes its place"),
        params: &[
            param("key", Kind::Str, tr_const!("Key of the type")),
            optional("name", Kind::Str, tr_const!("Name")),
            optional("base", Kind::Str, tr_const!("Key of the built-in type whose pages may take it (list_page_types)")).no_file(),
            optional("flags", Kind::Str, tr_const!("Flags separated by commas: analysed, autoconnect, report, graphic, planning, topology")),
            optional("remove", Kind::Bool, tr_const!("Remove the type: its pages take the built-in type of their kind")),
        ],
        run: |c, a| c.edit(|prj| define_page_type(prj, a)),
    },
    CtxSpec {
        name: "set_page_type",
        help: tr_const!("Gives a page a type based on the built-in type of its kind; a graphic type is refused for a page with functions"),
        params: &[PAGE, param("type", Kind::Str, tr_const!("Key of the type (list_page_types)"))],
        run: |c, a| set_page_type(c, a),
    },
];

// The settings of the views and dimensions of a mounting layout page and of the defaults of the page.
const HORIZONTAL_GAP: crate::params::Param = optional("horizontal_gap", Kind::Str, tr_const!("Room between the views of an enclosure side by side in mm on the page, the same at every scale; none: they stand where they were put; default: as the level above has it"));
const VERTICAL_GAP: crate::params::Param = optional("vertical_gap", Kind::Str, tr_const!("Room between the views of an enclosure one above the other in mm on the page, the same at every scale; none: they stand where they were put; default: as the level above has it"));
const NAME_HEIGHT: crate::params::Param = optional("name_height", Kind::Str, tr_const!("Text height of the name above the view in mm on the page (0: made to fit the view); default: as the level above has it"));
const NAME_COLOR: crate::params::Param = optional("name_color", Kind::Str, tr_const!("Colour of the name above the view and of the description below it: #rrggbb; default: as the level above has it"));
const DESCRIPTION_HEIGHT: crate::params::Param = optional("description_height", Kind::Str, tr_const!("Text height of the description below the view in mm on the page; default: as the level above has it"));
const PLATE_HEIGHT: crate::params::Param = optional("plate_height", Kind::Str, tr_const!("Text height of the legend plates under the devices in mm on the page; default: as the level above has it"));
const LINE_END: crate::params::Param = optional("line_end", Kind::Str, tr_const!("What the dimension line ends with: filled, closed or open (arrows), oblique (a stroke), dot, none; default: as the level above has it"));
const LINE_END_SIZE: crate::params::Param = optional("line_end_size", Kind::Str, tr_const!("Length of the arrows or strokes at the ends of the dimension line in mm on the page; default: as the level above has it"));
const TAG_HEIGHT: crate::params::Param = optional("tag_height", Kind::Str, tr_const!("Text height of the device tags in mm on the page (0: by the size of the device); default: as the level above has it"));
const SMALLEST_TAG: crate::params::Param = optional("smallest_tag", Kind::Str, tr_const!("A tag that does not fit its device is made as small as this, in mm on the page, before a number takes its place; default: as the level above has it"));
const TAG_ORIENTATION: crate::params::Param = optional("tag_orientation", Kind::Str, tr_const!("automatic (horizontal where the tag fits its device, else vertical, else a number of the legend), horizontal, vertical; default: as the level above has it"));
const TAG_BACKGROUND: crate::params::Param = optional("tag_background", Kind::Str, tr_const!("Filled background behind device tags: true, false or default (as the level above has it)"));
const OVERALL_WIDTH: crate::params::Param = optional("overall_width", Kind::Str, tr_const!("Where the overall width stands: bottom, top or none, and optionally the distance of its line in mm on the page: top,8; default: as the level above has it"));
const OVERALL_HEIGHT: crate::params::Param = optional("overall_height", Kind::Str, tr_const!("Where the overall height stands: left, right or none, and optionally the distance of its line in mm on the page: right,8; default: as the level above has it"));
const TEXT_HEIGHT: crate::params::Param = optional("text_height", Kind::Str, tr_const!("Text height of the dimension in mm on the page (0: the usual one); default: as the level above has it"));
const DECIMALS: crate::params::Param = optional("decimals", Kind::Str, tr_const!("Decimals of the length: 0 to 3; auto: as many as the length has; default: as the level above has it"));
const UNIT: crate::params::Param = optional("unit", Kind::Str, tr_const!("Unit the length is stated in: none (mm, not written), mm, cm, m, in; default: as the level above has it"));
const COLOR: crate::params::Param = optional("color", Kind::Str, tr_const!("Colour of its lines, arrows and text (#RRGGBB); default: as the level above has it"));

/// The page aspect `document` (see `structure::PAGE_ASPECTS`).
pub const DOCUMENT: crate::params::Param = optional("document", Kind::Str, tr_const!("Document kind (&) of the page, e.g. EFS (codes: list_structure); empty: none"));

fn section_json(prj: &Project, id: u64) -> Value {
    let s = sections::get(prj, id).cloned().unwrap_or_default();
    json!({
        "number": sections::full_number(prj, id),
        "description": s.description,
        "parent": sections::full_number(prj, s.parent),
        "pages": prj.pages.iter().filter(|p| p.section == id).map(|p| p.name.clone()).collect::<Vec<_>>(),
    })
}

fn sort_pages(ctx: &mut Ctx, _: &Args) -> Result<Value, String> {
    let changed = ctx.edit(|p| Ok(openecraft_core::page_tree::sort_pages(p)))?;
    let prj = ctx.project();
    Ok(json!({ "changed": changed, "pages": prj.pages.iter().map(|pg| prj.page_full_name(pg)).collect::<Vec<_>>() }))
}

fn list_sections(prj: &Project, _: &Args) -> Result<Value, String> {
    Ok(sections::tree(prj).into_iter().map(|(id, _)| section_json(prj, id)).collect())
}

fn add_section(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let parent = section_id(prj, a.str("parent").unwrap_or_default())?;
        let id = sections::add(prj, parent, a.str("description").unwrap_or_default());
        if let Some(n) = a.str("number") {
            if let Err(e) = sections::set_number(prj, id, n) {
                prj.sections.retain(|s| s.id != id);
                return Err(tr(e).into());
            }
        }
        Ok(section_json(prj, id))
    })
}

fn set_section(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let id = section_id(prj, a.req("section"))?;
        if id == 0 {
            return Err(tr("Give a section").into());
        }
        let before = match a.str("before").map(str::trim) {
            Some(b) if !b.is_empty() => Some((b, section_id(prj, b)?)),
            _ => None,
        };
        let parent_of = |prj: &Project, s: u64| sections::get(prj, s).map_or(0, |s| s.parent);
        match (a.str("parent"), before) {
            (p, Some((name, b))) => {
                let parent = match p {
                    Some(p) => section_id(prj, p)?,
                    None => parent_of(prj, b),
                };
                if parent_of(prj, b) != parent {
                    return Err(tr_fmt!("{} is not in that section", name));
                }
                sections::place_section(prj, id, parent, Some(b)).map_err(tr)?;
            }
            (Some(p), None) => {
                let parent = section_id(prj, p)?;
                sections::set_parent(prj, id, parent).map_err(tr)?;
            }
            (None, None) => {}
        }
        if let Some(n) = a.str("number") {
            sections::set_number(prj, id, n).map_err(tr)?;
        }
        if let Some(d) = a.str("description") {
            if let Some(s) = prj.sections.iter_mut().find(|s| s.id == id) {
                s.description = d.into();
            }
        }
        match a.str("move").map(|m| m.trim().to_ascii_lowercase()) {
            Some(m) if m == "up" || m == "down" => {
                sections::move_section(prj, id, m == "up");
            }
            Some(m) => return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown setting: {}", m))),
            None => {}
        }
        Ok(section_json(prj, id))
    })
}

fn delete_section(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let id = section_id(prj, a.req("section"))?;
        if id == 0 {
            return Err(tr("Give a section").into());
        }
        let number = sections::full_number(prj, id);
        sections::delete(prj, id).map_err(tr)?;
        Ok(json!({ "deleted": number }))
    })
}

fn set_section_separator(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        sections::set_page_separator(prj, a.req("separator").trim()).map_err(tr)?;
        Ok(json!({ "separator": sections::page_separator(prj), "pages": prj.pages.iter().map(|p| p.name.clone()).collect::<Vec<_>>() }))
    })
}

fn list_pages(prj: &Project, a: &Args) -> Result<Value, String> {
    let area = match a.str("work_area") {
        Some(name) => Some(prj.structures.work_area(name).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No work area named {}", name)))?),
        None => None,
    };
    let section = match a.str("working_section").map(str::trim).filter(|s| !s.is_empty()) {
        Some(name) => {
            let def = openecraft_core::working_sections::find(prj, name).map_err(|e| crate::coded(crate::ErrorKind::NotFound, e))?;
            Some(openecraft_core::working_sections::members(prj, def)?.pages(prj))
        }
        None => None,
    };
    let shown = |i: usize, pg: &Page| area.is_none_or(|w| w.shows_page(pg)) && section.as_ref().is_none_or(|s| s.binary_search(&i).is_ok());
    let pages = prj.pages.iter().enumerate().filter(|(i, pg)| shown(*i, pg)).map(|(i, pg)| {
        let mut v = page_json(prj, pg);
        v["section"] = sections::full_number(prj, sections::of_page(prj, i)).into();
        v["symbols"] = pg.symbols.len().into();
        v["wires"] = pg.wires.len().into();
        v["texts"] = pg.texts.len().into();
        v
    });
    Ok(Value::Array(pages.collect()))
}

fn get_page(prj: &Project, a: &Args) -> Result<Value, String> {
    let pi = page_index(prj, a.req("page"))?;
    let pg = &prj.pages[pi];
    let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    let numbers = openecraft_core::wirenum::wire_numbers(prj, &open, Some(pi));
    let mut v = page_json(prj, pg);
    let symbols = prj.symbol_table();
    v["symbols"] = pg
        .symbols
        .iter()
        .map(|s| {
            let mut v = symbol_json(prj, &symbols, s);
            v["placed_properties"] = s.props.iter().map(|pp| json!({ "key": pp.key, "dx": pp.offset.x, "dy": pp.offset.y, "size": pp.size, "hidden": pp.text.hidden, "dock_to": pp.position.dock.as_ref().map(|d| d.to.as_str()), "user_defined": pp.local })).collect();
            if let Some(sc) = openecraft_core::props::scheme(prj, &s.scheme) {
                v["scheme"] = sc.name.clone().into();
                v["user_defined"] = s.props.iter().any(|pp| pp.local).into();
            }
            v
        })
        .collect();
    let connections = openecraft_core::netlist::cored(prj, &nl, &open);
    let cores = openecraft_core::netlist::wire_cores(&connections);
    v["wires"] = pg
        .wires
        .iter()
        .map(|w| {
            let auto = potentials::props_of_wire(prj, &nl, &open, w.id);
            let (cable, core) = openecraft_core::netlist::wire_core(&cores, pi, w);
            json!({
                "id": w.id,
                "from": xy(w.a),
                "to": xy(w.b),
                "number": numbers.get(&w.id).cloned().unwrap_or_default(),
                "color": w.color,
                "cross_section": w.cross_section,
                "class": w.class,
                "cable": cable,
                "core": core,
                "bezier_offsets": w.bend.map(|b| b.map(xy)),
                "core_offset": w.core_offset.map(xy),
                "cable_offset": w.cable_offset.map(xy),
                "potential": auto.potential,
                "resulting_color": auto.color,
                "resulting_cross_section": auto.cross_section,
            })
        })
        .collect();
    v["texts"] = pg.texts.iter().map(|t| json!({ "id": t.id, "x": t.pos.x, "y": t.pos.y, "text": t.text, "size": t.size })).collect();
    v["shapes"] = serde_json::to_value(pg.graphics().shapes()).unwrap_or_default();
    if !pg.structure_boxes.is_empty() {
        v["structure_boxes"] = serde_json::to_value(&pg.structure_boxes).unwrap_or_default();
    }
    if !pg.regions.is_empty() {
        v["regions"] = serde_json::to_value(&pg.regions).unwrap_or_default();
    }
    Ok(v)
}

/// The keys of [`set_page`] for the options of an installation plan page.
const PLAN_KEYS: [&str; 14] = ["tags", "circuit_colors", "connections", "room_names", "room_descriptions", "legend", "legend_at", "tag_size", "room_size", "legend_size", "symbol_scale", "cabinet_scale", "tag_parts", "rooms"];

/// The options of an installation plan page with the values given, checked: `None` when
/// none is given.
fn plan_of(prj: &Project, i: usize, a: &Args) -> Result<Option<PlanView>, String> {
    if !PLAN_KEYS.iter().any(|k| a.value(k).is_some()) {
        return Ok(None);
    }
    let PageKind::InstallationPlan(level) = prj.pages[i].kind else {
        return Err(tr_fmt!("Page {} is no installation plan", prj.pages[i].name));
    };
    let mut plan = prj.pages[i].plan.clone();
    for (key, v) in [("tags", &mut plan.tags), ("circuit_colors", &mut plan.circuit_colors), ("connections", &mut plan.connections), ("room_names", &mut plan.room_names), ("room_descriptions", &mut plan.room_descriptions), ("legend", &mut plan.legend)] {
        if let Some(b) = a.value(key).and_then(Value::as_bool) {
            *v = b;
        }
    }
    if let Some(at) = a.str("legend_at") {
        plan.legend_at = openecraft_core::model::LegendAt::ALL.into_iter().find(|l| l.key().eq_ignore_ascii_case(at.trim())).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown legend position: {} (right, left, top or bottom)", at)))?;
    }
    for (key, v, lo, hi) in [("tag_size", &mut plan.tag_size, 2.0, 72.0), ("room_size", &mut plan.room_size, 2.0, 72.0), ("legend_size", &mut plan.legend_size, 2.0, 72.0), ("symbol_scale", &mut plan.symbol_scale, 10.0, 1000.0), ("cabinet_scale", &mut plan.cabinet_scale, 10.0, 1000.0)] {
        if let Some(x) = num_in(a, key, lo, hi)? {
            *v = x;
        }
    }
    if let Some(t) = a.str("tag_parts") {
        let t = t.trim();
        let mut parts = openecraft_core::model::TagParts::NONE;
        if t.is_empty() || t.eq_ignore_ascii_case("all") {
            parts = openecraft_core::model::TagParts::default();
        } else {
            for k in t.split(',').map(str::trim).filter(|k| !k.is_empty()) {
                *parts.get_mut(Aspect::from_key(k).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown aspect: {}", k)))?) = true;
            }
        }
        plan.tag_parts = parts;
    }
    if let Some(t) = a.str("rooms") {
        let names: Vec<String> = t.split(',').map(str::trim).filter(|n| !n.is_empty()).map(String::from).collect();
        let on_level = openecraft_core::panel::buildings::rooms_on(&prj.layout, level);
        if let Some(n) = names.iter().find(|n| !on_level.iter().any(|&ri| prj.layout.enclosures[ri].name == **n)) {
            return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No room named {} on the level of the page", n)));
        }
        plan.rooms = names;
    }
    Ok(Some(plan))
}

/// The keys of [`set_page`] for the options of a model view page.
const MODEL_KEYS: [&str; 8] = ["view", "section_axis", "section_at", "section_flip", "explode", "explode_axis", "dimension", "lineup"];

fn axis(t: &str) -> Result<Axis3, String> {
    Axis3::ALL.into_iter().find(|x| x.key().eq_ignore_ascii_case(t.trim())).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown axis: {} (x, y or z)", t)))
}

/// The options of a model view page with the values given, checked: `None` when none is given.
fn model_of(prj: &Project, i: usize, a: &Args) -> Result<Option<ModelView>, String> {
    if !MODEL_KEYS.iter().any(|k| a.value(k).is_some()) {
        return Ok(None);
    }
    if !matches!(prj.pages[i].kind, PageKind::Model(_)) {
        return Err(tr_fmt!("Page {} is no model view", prj.pages[i].name));
    }
    let mut m = prj.pages[i].model.clone();
    if let Some(v) = a.str("view") {
        m.dir = view_dir(v)?;
    }
    if let Some(t) = a.str("section_axis") {
        m.section = match t.trim().to_ascii_lowercase().as_str() {
            "" | "none" => None,
            _ => {
                let ax = axis(t)?;
                let enc = prj.layout.enclosures.iter().find(|e| matches!(prj.pages[i].kind, PageKind::Model(id) if id == e.id));
                Some(match (m.section, enc) {
                    (Some(s), _) => SectionPlane { axis: ax, ..s },
                    (None, Some(e)) => SectionPlane::through_middle(ax, e),
                    (None, None) => SectionPlane { axis: ax, ..Default::default() },
                })
            }
        };
    }
    if let Some(at) = num_in(a, "section_at", -100_000.0, 100_000.0)? {
        m.section.as_mut().ok_or_else(|| tr("Set section_axis first").to_string())?.at = at;
    }
    if let Some(flip) = a.value("section_flip").and_then(Value::as_bool) {
        m.section.as_mut().ok_or_else(|| tr("Set section_axis first").to_string())?.flip = flip;
    }
    if let Some(x) = num_in(a, "explode", 0.0, 10.0)? {
        m.explode = x;
    }
    if let Some(t) = a.str("explode_axis") {
        m.explode_axis = axis(t)?;
    }
    if let Some(on) = a.value("lineup").and_then(Value::as_bool) {
        m.lineup = on;
    }
    if let Some(t) = a.str("dimension") {
        if t.trim().eq_ignore_ascii_case("none") {
            m.dimensions.clear();
        } else {
            let v: Vec<f32> = t.split(',').map(|n| n.trim().parse::<f32>()).collect::<Result<_, _>>().map_err(|_| tr_fmt!("Not six numbers x1,y1,z1,x2,y2,z2: {}", t))?;
            if v.len() != 6 || v.iter().any(|n| !n.is_finite()) {
                return Err(tr_fmt!("Not six numbers x1,y1,z1,x2,y2,z2: {}", t));
            }
            m.dimensions.push(HandDim { a: [v[0], v[1], v[2]], b: [v[3], v[4], v[5]] });
        }
    }
    Ok(Some(m))
}

fn view_dir(t: &str) -> Result<ViewDir, String> {
    ViewDir::of_key(t).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown view: {} (front, door_inside, back, left, right, top, bottom or iso)", t)))
}

/// Parameters of `set_model_view` that work on placed views (`ModelView::placed`).
const MODEL_PLACED_KEYS: &[&str] = &[
    "enclosure", "scale", "independent", "region", "overall_width", "overall_height", "horizontal_gap", "vertical_gap",
    "dimension", "detail", "hide", "lineup", "section_axis", "section_at", "section_flip", "explode", "explode_axis",
    "numbers", "tag_height", "smallest_tag", "tag_orientation", "tag_background", "name_height", "description_height", "name_color", "plate_height",
    "title", "title_below",
];

/// Where view `n` of a model view page stands beside its other views; where it is when it is the only one.
fn beside_the_others(prj: &Project, kind: PageKind, views: &[ViewPlace], n: usize, e: &openecraft_core::panel::Enclosure) -> [f32; 2] {
    use openecraft_core::render::model_views::{next_model_view, view_extent};
    let mut others = views.to_vec();
    let view = others.remove(n);
    if others.is_empty() {
        return view.at_value();
    }
    let next = next_model_view(prj, kind, &others, e, view.dir);
    let (at, own, new) = (next.at_value(), view_extent(prj, kind, &view), view_extent(prj, kind, &next));
    [at[0] + (own.x - new.x) / 2.0, at[1]]
}

fn set_model_view(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    use openecraft_core::render::model_views;
    let i = unlocked(ctx.project(), a.req("page"))?;
    let prj = ctx.project();
    let pg = &prj.pages[i];
    if !matches!(pg.kind, PageKind::Model(_)) {
        return Err(tr_fmt!("Page {} is no model view", pg.name));
    }
    let (id, kind, mut m) = (pg.id, pg.kind, pg.model.clone());
    if a.value("automatic").and_then(Value::as_bool) == Some(true) {
        m.placed.clear();
        let views = model_views_json(&m);
        ctx.set(id, PropRef::PageModel, Prop::Model(Box::new(m)))?;
        return Ok(json!({ "page": ctx.project().pages[i].name, "views": views }));
    }
    if a.value("front_top_bottom").and_then(Value::as_bool) == Some(true) {
        m.front_top_bottom();
        let views = model_views_json(&m);
        ctx.set(id, PropRef::PageModel, Prop::Model(Box::new(m)))?;
        return Ok(json!({ "page": ctx.project().pages[i].name, "views": views }));
    }
    let use_placed = !m.placed.is_empty() || MODEL_PLACED_KEYS.iter().any(|k| a.value(k).is_some());
    if !use_placed {
        let count = m.views.len() + 1;
        let n = int_in(a, "view", 1, count as i64)?.map_or(count + 1, |n| n as usize);
        if a.value("remove").and_then(Value::as_bool) == Some(true) {
            match n {
                1 => return Err(tr("The first view of a model view page cannot be removed").to_string()),
                n if n > count => return Err(tr("Name the view to remove (view)").to_string()),
                n => {
                    m.views.remove(n - 2);
                }
            }
        } else {
            let mut v = match m.places().get(n - 1) {
                Some(v) => v.clone(),
                None => ViewPlace { dir: view_dir(a.str("dir").ok_or_else(|| tr("A new view needs its direction (dir)").to_string())?)?, ..ViewPlace::default() },
            };
            if let Some(t) = a.str("dir") {
                v.dir = view_dir(t)?;
            }
            if let Some(on) = a.value("doors").and_then(Value::as_bool) {
                v.doors = on;
            }
            if let Some(on) = a.value("overall_dimensions").and_then(Value::as_bool) {
                v.overall = on;
            }
            if let Some(t) = a.str("at") {
                v.at = match t.trim().to_ascii_lowercase().as_str() {
                    "" | "auto" => None,
                    _ => Some(two_numbers(t)?),
                };
            }
            if n > count {
                m.views.push(v);
            } else {
                m.set_place(n - 1, v);
            }
        }
        let views = model_views_json(&m);
        ctx.set(id, PropRef::PageModel, Prop::Model(Box::new(m)))?;
        return Ok(json!({ "page": ctx.project().pages[i].name, "views": views }));
    }
    let mut views = model_views::model_views(prj, i);
    let n = int_in(a, "view", 1, views.len() as i64)?.map(|n| n as usize - 1);
    if a.value("remove").and_then(Value::as_bool) == Some(true) {
        views.remove(n.ok_or_else(|| tr("Name the view to remove (view)").to_string())?);
    } else {
        let named = a.str("enclosure").map(|t| enclosure_index(prj, t)).transpose()?.map(|idx| prj.layout.enclosures[idx].id);
        let shown = named.or(n.and_then(|n| views[n].enclosure)).or(kind.enclosure());
        let e = prj.layout.enclosures.iter().find(|e| Some(e.id) == shown).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr("Enclosure not found").to_string()))?;
        let dir = match (a.str("dir"), n) {
            (Some(t), _) => view_dir(t)?,
            (None, Some(n)) => views[n].dir,
            (None, None) => return Err(tr("A new view needs its direction (dir)").to_string()),
        };
        let n = n.unwrap_or_else(|| {
            let mut next = model_views::next_model_view(prj, kind, &views, e, dir);
            next.independent = a.str("detail").is_some_and(|t| t.trim() != "none");
            model_views::add(prj, kind, &m.defaults, &mut views, next);
            views.len() - 1
        });
        if let Some(on) = a.value("independent").and_then(Value::as_bool) {
            model_views::set_independent(prj, kind, &m.defaults, &mut views, n, on);
        }
        let enclosure = Some(e.id).filter(|id| Some(*id) != kind.enclosure());
        if enclosure != views[n].enclosure {
            ViewPlace::show_enclosure(&mut views, n, enclosure);
        }
        views[n].show(enclosure, dir);
        if let Some(on) = a.value("doors").and_then(Value::as_bool) {
            views[n].doors = on;
        }
        if let Some(on) = a.value("lineup").and_then(Value::as_bool) {
            views[n].lineup = on;
        }
        if let Some(t) = a.str("section_axis") {
            views[n].section = match t.trim().to_ascii_lowercase().as_str() {
                "" | "none" => None,
                _ => {
                    let ax = axis(t)?;
                    Some(match views[n].section {
                        Some(s) => SectionPlane { axis: ax, ..s },
                        None => SectionPlane::through_middle(ax, e),
                    })
                }
            };
        }
        if let Some(at) = num_in(a, "section_at", -100_000.0, 100_000.0)? {
            views[n].section.as_mut().ok_or_else(|| tr("Set section_axis first").to_string())?.at = at;
        }
        if let Some(flip) = a.value("section_flip").and_then(Value::as_bool) {
            views[n].section.as_mut().ok_or_else(|| tr("Set section_axis first").to_string())?.flip = flip;
        }
        if let Some(x) = num_in(a, "explode", 0.0, 10.0)? {
            views[n].explode = x;
        }
        if let Some(t) = a.str("explode_axis") {
            views[n].explode_axis = axis(t)?;
        }
        if let Some(t) = a.str("region") {
            views[n].region = if t.trim() == "all" { None } else { Some(region(t)?) };
            if views[n].region.is_none() {
                views[n].detail.clear();
            }
        }
        if let Some(t) = a.str("detail") {
            let letter = if t.trim() == "none" { "" } else { t.trim() };
            if !letter.is_empty() && views[n].region.is_none() {
                return Err(tr("A detail needs its region (region)").to_string());
            }
            views[n].detail = letter.to_string();
        }
        if let Some(t) = a.str("hide") {
            let named: Vec<&str> = t.split(',').map(str::trim).filter(|k| !k.is_empty() && *k != "none").collect();
            if let Some(k) = named.iter().find(|k| !["devices", "rails", "tags", "plates"].contains(k)) {
                return Err(tr_fmt!("Nothing a view can hide: {} (devices, rails, tags, plates)", k));
            }
            let v = &mut views[n];
            (v.hide_devices, v.hide_profiles, v.hide_tags, v.hide_plates) = (named.contains(&"devices"), named.contains(&"rails"), named.contains(&"tags"), named.contains(&"plates"));
        }
        if let Some(on) = a.value("numbers").and_then(Value::as_bool) {
            views[n].own_tags = !on;
        }
        let v = &mut views[n];
        tag_settings(a, &mut v.tag_height, &mut v.tag_min, &mut v.tag_orientation, &mut v.tag_background)?;
        setting(a, "name_color", &mut v.title_color, hex_color)?;
        text_heights(a, &mut v.title_height, &mut v.below_height, &mut v.plate_height)?;
        if let Some(t) = a.str("title") {
            v.title = match t.trim() {
                "default" => None,
                "auto" => Some("{default}".to_string()),
                t => Some(t.to_string()),
            };
        }
        if let Some(t) = a.str("title_below") {
            views[n].title_below = t.trim().to_string();
        }
        if let Some(on) = a.value("overall_dimensions").and_then(Value::as_bool) {
            views[n].overall = on;
        }
        let v = &mut views[n];
        overall_sides(a, &mut v.overall_width, &mut v.overall_height)?;
        if let Some(t) = a.str("dimension") {
            if t.trim() == "none" {
                views[n].dims.clear();
            } else {
                views[n].dims.push(face_dimension(t)?);
            }
        }
        if let Some(x) = num_in(a, "scale", 0.1, 1000.0)? {
            model_views::scale_to(prj, kind, &m.defaults, &mut views, n, x);
        }
        let mut gaps = views[n].gaps;
        gap_settings(a, &mut gaps)?;
        if gaps != views[n].gaps {
            model_views::set_gaps(prj, kind, &m.defaults, &mut views, n, gaps);
        }
        if let Some(t) = a.str("at") {
            let at = match t.trim().to_ascii_lowercase().as_str() {
                "" | "auto" => beside_the_others(prj, kind, &views, n, e),
                _ => two_numbers(t)?,
            };
            ViewPlace::move_alone(&m.defaults, &mut views, n, at);
        }
    }
    let shown = model_placed_views_json(prj, kind, &views);
    m.placed = views;
    ctx.set(id, PropRef::PageModel, Prop::Model(Box::new(m)))?;
    Ok(json!({ "page": ctx.project().pages[i].name, "views": shown }))
}

fn set_model_defaults(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let i = unlocked(ctx.project(), a.req("page"))?;
    let pg = &ctx.project().pages[i];
    if !matches!(pg.kind, PageKind::Model(_)) {
        return Err(tr_fmt!("Page {} is no model view", pg.name));
    }
    let (id, name, mut m) = (pg.id, pg.name.clone(), pg.model.clone());
    let old_gaps = m.defaults.gaps;
    setting(a, "title", &mut m.defaults.title, |t| Ok(t.to_string()))?;
    tag_settings(a, &mut m.defaults.tag_height, &mut m.defaults.tag_min, &mut m.defaults.tag_orientation, &mut m.defaults.tag_background)?;
    overall_sides(a, &mut m.defaults.overall_width, &mut m.defaults.overall_height)?;
    look_settings(a, &mut m.defaults.look)?;
    gap_settings(a, &mut m.defaults.gaps)?;
    setting(a, "name_color", &mut m.defaults.title_color, hex_color)?;
    text_heights(a, &mut m.defaults.title_height, &mut m.defaults.below_height, &mut m.defaults.plate_height)?;
    if m.defaults.gaps != old_gaps && !m.placed.is_empty() {
        let mut views = m.placed.clone();
        openecraft_core::render::model_views::arrange_all(ctx.project(), pg.kind, &m.defaults, &mut views);
        m.placed = views;
    }
    let shown = mounting_defaults_json(&m.defaults);
    ctx.set(id, PropRef::PageModel, Prop::Model(Box::new(m)))?;
    Ok(json!({ "page": name, "model_defaults": shown }))
}

fn set_model_dimension(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    use openecraft_core::render::{face_dims, model_views};
    let i = unlocked(ctx.project(), a.req("page"))?;
    let prj = ctx.project();
    let pg = &prj.pages[i];
    if !matches!(pg.kind, PageKind::Model(_)) {
        return Err(tr_fmt!("Page {} is no model view", pg.name));
    }
    let (id, kind, mut m) = (pg.id, pg.kind, pg.model.clone());
    let mut views = model_views::model_views(prj, i);
    if views.is_empty() {
        return Err(crate::coded(crate::ErrorKind::NotFound, tr("Enclosure not found").to_string()));
    }
    let n = int_in(a, "view", 1, views.len() as i64)?.unwrap_or(1) as usize - 1;
    let v = &mut views[n];
    let named = a.req("dimension").trim();
    let which = match named {
        "width" => DimRef::Width,
        "height" => DimRef::Height,
        t => {
            let n = t.parse::<usize>().ok().filter(|n| (1..=v.dims.len()).contains(n));
            DimRef::Own(n.ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("The view has no dimension {}", t)))? - 1)
        }
    };
    if a.value("remove").and_then(Value::as_bool) == Some(true) {
        v.remove_dim(which);
    } else {
        let offset = num_in(a, "offset", -1000.0, 1000.0)?;
        match which {
            DimRef::Width | DimRef::Height => {
                if a.str("points").is_some() || a.str("direction").is_some() {
                    return Err(tr("An overall dimension measures the whole view: it has no points and no direction").to_string());
                }
                let of = if which == DimRef::Width { &mut v.overall_width } else { &mut v.overall_height };
                of.offset = offset.or(of.offset);
            }
            DimRef::Own(n) => {
                let dim = &mut v.dims[n];
                if let Some(t) = a.str("points") {
                    let read = face_dimension(t)?;
                    (dim.kind, dim.a, dim.b) = (read.kind, read.a, read.b);
                }
                if let Some(t) = a.str("direction") {
                    dim.kind = match t.trim() {
                        "horizontal" => DimKind::Horizontal,
                        "vertical" => DimKind::Vertical,
                        "aligned" => DimKind::Aligned,
                        _ => return Err(tr_fmt!("Not a direction of a dimension: {} (horizontal, vertical, aligned)", t)),
                    };
                }
                if face_dims::length(dim) <= 0.0 {
                    return Err(tr("The dimension has no length in this direction").to_string());
                }
                dim.offset = offset.unwrap_or(dim.offset);
            }
        }
        if let Some(look) = v.dim_look_mut(which) {
            if let Some(t) = a.str("text") {
                look.text = t.trim().to_string();
            }
            look_settings(a, look)?;
        }
    }
    let shown = model_placed_views_json(prj, kind, &views);
    m.placed = views;
    ctx.set(id, PropRef::PageModel, Prop::Model(Box::new(m)))?;
    Ok(json!({ "page": ctx.project().pages[i].name, "views": shown }))
}

fn set_mounting_view(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    use openecraft_core::panel::EnclosureExt;
    use openecraft_core::render::face_views;
    let i = unlocked(ctx.project(), a.req("page"))?;
    let prj = ctx.project();
    let pg = &prj.pages[i];
    if !matches!(pg.kind, PageKind::Mounting(_)) {
        return Err(tr_fmt!("Page {} is no mounting layout", pg.name));
    }
    let (id, kind) = (pg.id, pg.kind);
    let mut views = openecraft_core::render::mounting_views(prj, i);
    let n = int_in(a, "view", 1, views.len() as i64)?.map(|n| n as usize - 1);
    if a.value("remove").and_then(Value::as_bool) == Some(true) {
        views.remove(n.ok_or_else(|| tr("Name the view to remove (view)").to_string())?);
    } else {
        let named = a.str("enclosure").map(|t| enclosure_index(prj, t)).transpose()?.map(|i| prj.layout.enclosures[i].id);
        let shown = named.or(n.and_then(|n| views[n].enclosure)).or(kind.enclosure());
        let e = prj.layout.enclosures.iter().find(|e| Some(e.id) == shown).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr("Enclosure not found").to_string()))?;
        let unknown = |t: &str| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown face: {}", t));
        let face = match (a.str("face"), n) {
            (Some(t), _) => e.face_from_key(t.trim()).filter(|f| e.faces().contains(f)).ok_or_else(|| unknown(t))?,
            (None, Some(n)) if e.faces().contains(&views[n].face) => views[n].face,
            (None, Some(n)) => return Err(unknown(views[n].face.key())),
            (None, None) => return Err(tr("A new view needs its face (face)").to_string()),
        };
        let n = n.unwrap_or_else(|| {
            let mut next = openecraft_core::render::next_face_view(prj, kind, &views, e, face);
            next.independent = a.str("detail").is_some_and(|t| t.trim() != "none");
            face_views::add(prj, kind, &prj.pages[i].mounting_defaults, &mut views, next);
            views.len() - 1
        });
        if let Some(on) = a.value("independent").and_then(Value::as_bool) {
            face_views::set_independent(prj, kind, &prj.pages[i].mounting_defaults, &mut views, n, on);
        }
        let enclosure = Some(e.id).filter(|id| Some(*id) != kind.enclosure());
        if enclosure != views[n].enclosure {
            FaceView::show_enclosure(&mut views, n, enclosure, &e.faces());
        }
        views[n].show(enclosure, face);
        if let Some(t) = a.str("region") {
            views[n].region = if t.trim() == "all" { None } else { Some(region(t)?) };
            if views[n].region.is_none() {
                views[n].detail.clear();
            }
        }
        if let Some(t) = a.str("detail") {
            let letter = if t.trim() == "none" { "" } else { t.trim() };
            if !letter.is_empty() && views[n].region.is_none() {
                return Err(tr("A detail needs its region (region)").to_string());
            }
            views[n].detail = letter.to_string();
        }
        if let Some(t) = a.str("hide") {
            let named: Vec<&str> = t.split(',').map(str::trim).filter(|k| !k.is_empty() && *k != "none").collect();
            if let Some(k) = named.iter().find(|k| !["devices", "rails", "tags", "plates"].contains(k)) {
                return Err(tr_fmt!("Nothing a view can hide: {} (devices, rails, tags, plates)", k));
            }
            let v = &mut views[n];
            (v.hide_devices, v.hide_profiles, v.hide_tags) = (named.contains(&"devices"), named.contains(&"rails"), named.contains(&"tags"));
            v.hide_plates = named.contains(&"plates");
        }
        if let Some(on) = a.value("door_outline").and_then(Value::as_bool) {
            views[n].door_outline = on;
        }
        if let Some(on) = a.value("door_inside").and_then(Value::as_bool) {
            views[n].door_inside = on && views[n].face == openecraft_core::panel::Face::Door;
        }
        if let Some(on) = a.value("numbers").and_then(Value::as_bool) {
            views[n].own_tags = !on;
        }
        let v = &mut views[n];
        tag_settings(a, &mut v.tag_height, &mut v.tag_min, &mut v.tag_orientation, &mut v.tag_background)?;
        setting(a, "name_color", &mut v.title_color, hex_color)?;
        text_heights(a, &mut v.title_height, &mut v.below_height, &mut v.plate_height)?;
        if let Some(t) = a.str("title") {
            v.title = match t.trim() {
                "default" => None,
                "auto" => Some("{default}".to_string()),
                t => Some(t.to_string()),
            };
        }
        if let Some(t) = a.str("title_below") {
            views[n].title_below = t.trim().to_string();
        }
        if let Some(on) = a.value("overall_dimensions").and_then(Value::as_bool) {
            views[n].overall = on;
        }
        let v = &mut views[n];
        overall_sides(a, &mut v.overall_width, &mut v.overall_height)?;
        if let Some(t) = a.str("dimension") {
            if t.trim() == "none" {
                views[n].dims.clear();
            } else {
                views[n].dims.push(face_dimension(t)?);
            }
        }
        if let Some(x) = num_in(a, "scale", 0.1, 1000.0)? {
            face_views::scale_to(prj, kind, &prj.pages[i].mounting_defaults, &mut views, n, x);
        }
        let mut gaps = views[n].gaps;
        gap_settings(a, &mut gaps)?;
        if gaps != views[n].gaps {
            face_views::set_gaps(prj, kind, &prj.pages[i].mounting_defaults, &mut views, n, gaps);
        }
        if let Some(t) = a.str("at") {
            let at = two_numbers(t)?;
            FaceView::move_alone(&prj.pages[i].mounting_defaults, &mut views, n, at);
        }
    }
    let shown = face_views_json(prj, kind, &views);
    ctx.set(id, PropRef::PageMountingViews, Prop::FaceViews(views))?;
    Ok(json!({ "page": ctx.project().pages[i].name, "views": shown }))
}

/// The setting `name`, if it is given: none for `default`, else what `read` makes of it.
fn setting<T>(a: &Args, name: &str, own: &mut Option<T>, read: impl Fn(&str) -> Result<T, String>) -> Result<(), String> {
    let given = a.value(name).map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_string)).filter(|_| !a.value(name).is_some_and(Value::is_null));
    if let Some(t) = given {
        *own = if t.trim() == "default" { None } else { Some(read(t.trim())?) };
    }
    Ok(())
}

fn number_between(name: &str, t: &str, least: f32, most: f32) -> Result<f32, String> {
    t.parse().ok().filter(|v| (least..=most).contains(v)).ok_or_else(|| tr_fmt!("{} must be between {} and {}", name, least, most))
}

fn gap_settings(a: &Args, gaps: &mut [Option<Gap>; 2]) -> Result<(), String> {
    for (name, gap) in ["horizontal_gap", "vertical_gap"].into_iter().zip(gaps) {
        setting(a, name, gap, |t| if t == "none" { Ok(Gap::Placed) } else { number_between(name, t, 0.0, 1000.0).map(Gap::Mm) })?;
    }
    Ok(())
}

fn tag_settings(a: &Args, height: &mut Option<f32>, least: &mut Option<f32>, orientation: &mut Option<TagOrientation>, background: &mut Option<bool>) -> Result<(), String> {
    setting(a, "tag_height", height, |t| number_between("tag_height", t, 0.0, 20.0))?;
    setting(a, "smallest_tag", least, |t| number_between("smallest_tag", t, 0.5, 20.0))?;
    setting(a, "tag_orientation", orientation, |t| {
        TagOrientation::ALL.into_iter().find(|o| o.key() == t).ok_or_else(|| tr_fmt!("Not an orientation of tags: {} (automatic, horizontal, vertical)", t))
    })?;
    setting(a, "tag_background", background, |t| match t {
        "true" | "filled" => Ok(true),
        "false" | "transparent" => Ok(false),
        _ => Err(tr_fmt!("Not a tag background: {} (true, false, default)", t)),
    })
}

fn text_heights(a: &Args, title: &mut Option<f32>, below: &mut Option<f32>, plate: &mut Option<f32>) -> Result<(), String> {
    setting(a, "name_height", title, |t| number_between("name_height", t, 0.0, 20.0))?;
    setting(a, "description_height", below, |t| number_between("description_height", t, 0.5, 20.0))?;
    setting(a, "plate_height", plate, |t| number_between("plate_height", t, 0.5, 20.0))
}

fn look_settings(a: &Args, look: &mut DimLook) -> Result<(), String> {
    setting(a, "text_height", &mut look.height, |t| number_between("text_height", t, 0.0, 20.0))?;
    setting(a, "decimals", &mut look.decimals, |t| match t {
        "auto" => Ok(Decimals::Auto),
        t => t.parse().ok().filter(|n| *n <= 3).map(Decimals::Places).ok_or_else(|| tr_fmt!("{} must be between {} and {}", "decimals", 0, 3)),
    })?;
    setting(a, "unit", &mut look.unit, |t| match t {
        "none" => Ok(DimUnit::None),
        t => DimUnit::ALL.into_iter().find(|u| *u != DimUnit::None && u.symbol() == t).ok_or_else(|| tr_fmt!("Not a unit of a dimension: {} (none, mm, cm, m, in)", t)),
    })?;
    setting(a, "line_end", &mut look.end, |t| {
        DimEnd::ALL.into_iter().find(|e| e.key() == t).ok_or_else(|| tr_fmt!("Not an end of a dimension line: {} (filled, closed, open, oblique, dot, none)", t))
    })?;
    setting(a, "line_end_size", &mut look.end_size, |t| number_between("line_end_size", t, 0.5, 20.0))?;
    setting(a, "color", &mut look.color, hex_color)
}

fn overall_sides(a: &Args, width: &mut OverallDim, height: &mut OverallDim) -> Result<(), String> {
    for (name, names, of) in [("overall_width", ["bottom", "top"], width), ("overall_height", ["left", "right"], height)] {
        if let Some(t) = a.str(name) {
            overall_side(t, names, of)?;
        }
    }
    Ok(())
}

/// Reads a side of the view, `names` below or left and above or right, and the distance of the line there.
fn overall_side(t: &str, names: [&str; 2], of: &mut OverallDim) -> Result<(), String> {
    let (side, offset) = t.split_once(',').map_or((t, None), |(side, offset)| (side, Some(offset)));
    let wrong = || tr_fmt!("No side of a dimension: {} ({}, {}, none)", t, names[0], names[1]);
    of.side = match side.trim() {
        "default" => {
            of.offset = None;
            None
        }
        s if s == names[0] => Some(DimSide::Near),
        s if s == names[1] => Some(DimSide::Far),
        "none" => Some(DimSide::None),
        _ => return Err(wrong()),
    };
    if let Some(offset) = offset {
        of.offset = Some(offset.trim().parse().ok().filter(|v: &f32| v.abs() <= 1000.0).ok_or_else(wrong)?);
    }
    Ok(())
}

fn set_mounting_defaults(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let i = unlocked(ctx.project(), a.req("page"))?;
    let pg = &ctx.project().pages[i];
    if !matches!(pg.kind, PageKind::Mounting(_)) {
        return Err(tr_fmt!("Page {} is no mounting layout", pg.name));
    }
    let (id, name, mut d) = (pg.id, pg.name.clone(), pg.mounting_defaults.clone());
    setting(a, "title", &mut d.title, |t| Ok(t.to_string()))?;
    tag_settings(a, &mut d.tag_height, &mut d.tag_min, &mut d.tag_orientation, &mut d.tag_background)?;
    overall_sides(a, &mut d.overall_width, &mut d.overall_height)?;
    look_settings(a, &mut d.look)?;
    gap_settings(a, &mut d.gaps)?;
    setting(a, "name_color", &mut d.title_color, hex_color)?;
    text_heights(a, &mut d.title_height, &mut d.below_height, &mut d.plate_height)?;
    let pg = &ctx.project().pages[i];
    let mut views = pg.mounting_views.clone();
    if d.gaps != pg.mounting_defaults.gaps {
        openecraft_core::render::face_views::arrange_all(ctx.project(), pg.kind, &d, &mut views);
    }
    let moved = views != pg.mounting_views;
    let shown = mounting_defaults_json(&d);
    ctx.set(id, PropRef::PageMountingDefaults, Prop::MountingDefaults(Box::new(d)))?;
    if moved {
        ctx.set(id, PropRef::PageMountingViews, Prop::FaceViews(views))?;
    }
    Ok(json!({ "page": name, "mounting_defaults": shown }))
}

fn set_mounting_dimension(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    use openecraft_core::render::face_dims;
    let i = unlocked(ctx.project(), a.req("page"))?;
    let prj = ctx.project();
    let pg = &prj.pages[i];
    if !matches!(pg.kind, PageKind::Mounting(_)) {
        return Err(tr_fmt!("Page {} is no mounting layout", pg.name));
    }
    let (id, kind) = (pg.id, pg.kind);
    let mut views = openecraft_core::render::mounting_views(prj, i);
    let n = int_in(a, "view", 1, views.len() as i64)?.unwrap_or(1) as usize - 1;
    let v = &mut views[n];
    let named = a.req("dimension").trim();
    let which = match named {
        "width" => DimRef::Width,
        "height" => DimRef::Height,
        t => {
            let n = t.parse::<usize>().ok().filter(|n| (1..=v.dims.len()).contains(n));
            DimRef::Own(n.ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("The view has no dimension {}", t)))? - 1)
        }
    };
    if a.value("remove").and_then(Value::as_bool) == Some(true) {
        v.remove_dim(which);
    } else {
        let offset = num_in(a, "offset", -1000.0, 1000.0)?;
        match which {
            DimRef::Width | DimRef::Height => {
                if a.str("points").is_some() || a.str("direction").is_some() {
                    return Err(tr("An overall dimension measures the whole view: it has no points and no direction").to_string());
                }
                let of = if which == DimRef::Width { &mut v.overall_width } else { &mut v.overall_height };
                of.offset = offset.or(of.offset);
            }
            DimRef::Own(n) => {
                let dim = &mut v.dims[n];
                if let Some(t) = a.str("points") {
                    let read = face_dimension(t)?;
                    (dim.kind, dim.a, dim.b) = (read.kind, read.a, read.b);
                }
                if let Some(t) = a.str("direction") {
                    dim.kind = match t.trim() {
                        "horizontal" => DimKind::Horizontal,
                        "vertical" => DimKind::Vertical,
                        "aligned" => DimKind::Aligned,
                        _ => return Err(tr_fmt!("Not a direction of a dimension: {} (horizontal, vertical, aligned)", t)),
                    };
                }
                if face_dims::length(dim) <= 0.0 {
                    return Err(tr("The dimension has no length in this direction").to_string());
                }
                dim.offset = offset.unwrap_or(dim.offset);
            }
        }
        if let Some(look) = v.dim_look_mut(which) {
            if let Some(t) = a.str("text") {
                look.text = t.trim().to_string();
            }
            look_settings(a, look)?;
        }
    }
    let shown = face_views_json(prj, kind, &views);
    ctx.set(id, PropRef::PageMountingViews, Prop::FaceViews(views))?;
    Ok(json!({ "page": ctx.project().pages[i].name, "views": shown }))
}

fn face_dimension(t: &str) -> Result<FaceDim, String> {
    use openecraft_core::render::face_dims::{between, OFFSET};
    let v: Vec<f32> = t.split(',').filter_map(|n| n.trim().parse().ok()).filter(|n: &f32| n.is_finite()).collect();
    match (&v[..], t.split(',').count()) {
        (&[x1, y1, x2, y2], 4) if (x1, y1) != (x2, y2) => Ok(between([x1, y1], [x2, y2], OFFSET)),
        (&[x1, y1, x2, y2, offset], 5) if (x1, y1) != (x2, y2) => Ok(between([x1, y1], [x2, y2], offset)),
        _ => Err(tr_fmt!("No dimension x1,y1,x2,y2 in mm: {}", t)),
    }
}

fn region(t: &str) -> Result<[f32; 4], String> {
    let v: Vec<f32> = t.split(',').filter_map(|n| n.trim().parse().ok()).collect();
    match v[..] {
        [x, y, w, h] if t.split(',').count() == 4 && v.iter().all(|n| n.is_finite()) && x >= 0.0 && y >= 0.0 && w >= 1.0 && h >= 1.0 => Ok([x, y, w, h]),
        _ => Err(tr_fmt!("No region x,y,width,height in mm: {}", t)),
    }
}

fn two_numbers(t: &str) -> Result<[f32; 2], String> {
    let xy: Vec<f32> = t.split(',').map(|n| n.trim().parse::<f32>()).collect::<Result<_, _>>().map_err(|_| tr_fmt!("Not two numbers x,y: {}", t))?;
    match xy[..] {
        [x, y] if x.is_finite() && y.is_finite() => Ok([x, y]),
        _ => Err(tr_fmt!("Not two numbers x,y: {}", t)),
    }
}

fn set_page(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let i = unlocked(ctx.project(), a.req("page"))?;
    let id = ctx.project().pages[i].id;
    if let Some(name) = a.str("name") {
        let prj = ctx.project();
        let name = structure::page_name::check(prj, Some(i), name, &prj.page_designation(&prj.pages[i]))?;
        ctx.set(id, PropRef::PageName, Prop::Text(name))?;
    }
    if let Some(d) = a.str("description") {
        ctx.set(id, PropRef::PageDescription, Prop::Text(d.into()))?;
    }
    if let Some(c) = a.str("condition") {
        ctx.set(id, PropRef::PageCondition, Prop::Text(c.trim().into()))?;
        let prj = ctx.project();
        if let Some(p) = openecraft_core::project_templates::problems(prj).into_iter().find(|p| p.starts_with(&tr_fmt!("Page {}: {}", prj.pages[i].name, ""))) {
            return Err(p);
        }
    }
    if let Some(f) = a.str("frame") {
        if !f.is_empty() && !frame::names(ctx.project()).iter().any(|n| n == f) {
            return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No plot frame named {}", f)));
        }
        ctx.set(id, PropRef::PageFrame, Prop::Text(f.into()))?;
    }
    if let Some(t) = a.str("title_block") {
        if !t.is_empty() && !openecraft_core::forms::names(ctx.project()).iter().any(|n| n == t) {
            return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No title block named {}", t)));
        }
        ctx.set(id, PropRef::PageTitleBlock, Prop::Text(t.into()))?;
    }
    if let Some(s) = num_in(a, "scale", 0.001, 100_000.0)? {
        ctx.set(id, PropRef::PageScale, Prop::Num(s))?;
    }
    // Only the sizes the editor offers (`Page::GRIDS`), on the pages it snaps on; 0 clears it anywhere.
    if let Some(g) = a.num("grid") {
        if g != 0.0 && !Page::GRIDS.contains(&g) {
            let sizes = Page::GRIDS.map(|s| s.to_string()).join(", ");
            return Err(tr_fmt!("{} must be 0 or one of {}", "grid", sizes));
        }
        let (prj, page) = (ctx.project(), &ctx.project().pages[i]);
        if g != 0.0 && !prj.drawn_by_hand(page) {
            return Err(prj.built_in_cover_hint(page).unwrap_or_else(|| tr("Only schematic, overview and graphics pages keep a grid size").to_string()));
        }
        ctx.set(id, PropRef::PageGrid, Prop::Num(g))?;
    }
    for (name, prop) in [("enclosure_info", PropRef::PageHideEnclosureInfo), ("show_scale", PropRef::PageHideScale)] {
        if let Some(on) = a.value(name).and_then(Value::as_bool) {
            if !matches!(ctx.project().pages[i].kind, PageKind::Mounting(_) | PageKind::Model(_)) {
                return Err(tr_fmt!("Page {} is no mounting layout", ctx.project().pages[i].name));
            }
            ctx.set(id, prop, Prop::Flag(!on))?;
        }
    }
    if let Some(t) = a.str("tag_legend_at") {
        if !matches!(ctx.project().pages[i].kind, PageKind::Mounting(_) | PageKind::Model(_)) {
            return Err(tr_fmt!("Page {} is no mounting layout", ctx.project().pages[i].name));
        }
        let at = if t.trim() == "auto" { None } else { Some(two_numbers(t)?) };
        ctx.set(id, PropRef::PageTagLegendAt, Prop::Place(at))?;
    }
    if let Some(t) = a.str("mounting_face") {
        if !matches!(ctx.project().pages[i].kind, PageKind::Mounting(_)) {
            return Err(tr_fmt!("Page {} is no mounting layout", ctx.project().pages[i].name));
        }
        let key = match t.trim().to_ascii_lowercase().as_str() {
            "" | "all" => String::new(),
            k => match openecraft_core::panel::Face::from_key(k).filter(|f| openecraft_core::panel::Face::ALL.contains(f)) {
                Some(f) => f.key().to_string(),
                None => return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown face: {}", t))),
            },
        };
        ctx.set(id, PropRef::PageMountingFace, Prop::Text(key))?;
        ctx.set(id, PropRef::PageMountingViews, Prop::FaceViews(Vec::new()))?;
    }
    if let Some(plan) = plan_of(ctx.project(), i, a)? {
        ctx.set(id, PropRef::PagePlan, Prop::Plan(Box::new(plan)))?;
    }
    if let Some(model) = model_of(ctx.project(), i, a)? {
        ctx.set(id, PropRef::PageModel, Prop::Model(Box::new(model)))?;
    }
    if Aspect::ALL.iter().any(|asp| a.str(asp.key()).is_some()) {
        let mut dt = Dt::of_page(&ctx.project().pages[i]);
        for asp in Aspect::ALL {
            if let Some(v) = a.str(asp.key()) {
                *dt.get_mut(asp) = openecraft_core::structure::check_identifier_in(&ctx.project().structures.notation, asp, v)?;
            }
        }
        // The devices on the page move along: renaming them reaches the whole project.
        ctx.edit(|p| {
            ops::set_page_structure(p, i, &dt, true);
            Ok(())
        })?;
    }
    for kind in structure::PAGE_ASPECTS {
        if let Some(v) = a.str(kind.key) {
            let code = structure::check_code(kind, v)?;
            ctx.edit(|p| {
                structure::set_page_aspect(p, i, kind, &code);
                Ok(())
            })?;
        }
    }
    let mut i = i;
    let before = match a.str("before").map(str::trim) {
        Some(b) if !b.is_empty() => Some((b, page_index(ctx.project(), b)?)),
        _ => None,
    };
    match (a.str("section"), before) {
        (s, Some((name, b))) => {
            let section = match s {
                Some(s) => section_id(ctx.project(), s)?,
                None => sections::of_page(ctx.project(), b),
            };
            if sections::of_page(ctx.project(), b) != section {
                return Err(tr_fmt!("{} is not in that section", name));
            }
            i = ctx.edit(|p| sections::move_page_to(p, i, section, Some(b)).map_err(|e| tr(e).to_string()))?;
        }
        (Some(s), None) => {
            let section = section_id(ctx.project(), s)?;
            i = ctx.edit(|p| sections::move_page(p, i, section).map_err(|e| tr(e).to_string()))?;
        }
        (None, None) => {}
    }
    let prj = ctx.project();
    let mut v = page_json(prj, &prj.pages[i]);
    v["section"] = sections::full_number(prj, sections::of_page(prj, i)).into();
    Ok(v)
}

fn set_cross_references(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let x = &mut prj.xref;
        if let Some(v) = a.str("prefix") {
            x.prefix = v.to_string();
        }
        if let Some(v) = a.str("separator") {
            x.separator = v.to_string();
        }
        if let Some(v) = a.value("row").and_then(Value::as_bool) {
            x.row = v;
        }
        if let Some(v) = a.str("row_separator") {
            x.row_separator = if v == x.separator { None } else { Some(v.to_string()) };
        }
        if let Some(v) = a.value("contact_image").and_then(Value::as_bool) {
            x.hide_contact_image = !v;
        }
        if let Some(v) = a.value("contact_image_devices").and_then(Value::as_bool) {
            x.contact_image_devices = v;
        }
        if let Some(v) = a.value("first_only").and_then(Value::as_bool) {
            x.first_only = v;
        }
        for (name, field) in ReferenceFormat::FLAGS {
            if let Some(v) = a.value(name).and_then(Value::as_bool) {
                *field(&mut x.format) = v;
            }
        }
        if let Some(prefixes) = a.value("prefixes").and_then(Value::as_object) {
            x.format.prefixes.clear();
            for (class, prefix) in prefixes.iter().filter(|(_, prefix)| !prefix.is_null()) {
                let prefix = prefix.as_str().filter(|_| ReferenceFormat::CLASSES.contains(&class.as_str()));
                let prefix = prefix.ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown setting: {}", class)))?;
                x.format.prefixes.insert(class.clone(), prefix.to_string());
            }
        }
        if let Some(v) = a.str("no_references") {
            x.unreferred = unreferred(v)?;
        }
        if let Some(v) = a.str("contact_image_place") {
            x.contact_image_place = ContactImagePlace::from_code(v.trim()).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown setting: {}", v)))?;
        }
        if let Some(v) = a.str("contact_image_form") {
            x.contact_image_form = ContactImageForm::from_code(v.trim()).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown setting: {}", v)))?;
        }
        if let Some(v) = a.str("structure") {
            x.structure = match v.trim().to_ascii_lowercase().as_str() {
                "different" => XrefStructure::Different,
                "always" => XrefStructure::Always,
                "never" => XrefStructure::Never,
                other => return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown setting: {}", other))),
            };
        }
        if let Some(v) = a.str("page") {
            x.page = match v.trim().to_ascii_lowercase().as_str() {
                "full" => XrefPage::Full,
                "local" => XrefPage::LocalInSection,
                other => return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown setting: {}", other))),
            };
        }
        if let Some(v) = a.str("interruptions") {
            x.interruptions = InterruptionMode::from_code(v).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown setting: {}", v)))?;
        }
        if let Some(v) = a.str("interruption_text") {
            x.interruption_text = if v.trim().is_empty() { DEFAULT_INTERRUPTION_TEXT.to_string() } else { v.to_string() };
        }
        if let Some(v) = a.str("fluid_interruption_text") {
            x.fluid_interruption_text = v.trim().to_string();
        }
        for (name, value) in [("interruption_columns", &mut x.interruption_columns), ("interruption_limit", &mut x.interruption_limit)] {
            if let Some(v) = a.int(name) {
                *value = u32::try_from(v).ok().filter(|v| *v <= 1000).ok_or_else(|| tr_fmt!("{} must be between {} and {}", name, 0, 1000))?;
            }
        }
        let structure = match x.structure {
            XrefStructure::Different => "different",
            XrefStructure::Always => "always",
            XrefStructure::Never => "never",
        };
        let page = match x.page {
            XrefPage::Full => "full",
            XrefPage::LocalInSection => "local",
        };
        Ok(json!({ "prefix": x.prefix, "separator": x.separator, "row": x.row, "row_separator": x.effective_row_separator(), "structure": structure, "page": page, "interruptions": x.interruptions.code(), "interruption_text": x.interruption_text, "fluid_interruption_text": x.fluid_interruption_text, "interruption_columns": x.interruption_columns, "interruption_limit": x.interruption_limit, "contact_image": !x.hide_contact_image, "contact_image_devices": x.contact_image_devices, "contact_image_place": x.contact_image_place.code(), "contact_image_form": x.contact_image_form.code(), "first_only": x.first_only, "parentheses": x.format.parentheses, "row_first": x.format.row_first, "omit_same_page": x.format.omit_same_page, "differing_aspects": x.format.differing_aspects, "prefixes": x.format.prefixes, "no_references": x.unreferred.iter().map(|(from, to)| format!("{from}>{to}")).collect::<Vec<_>>().join(",") }))
    })
}

/// The pairs `from>to` of representation types in a list separated by commas.
fn unreferred(list: &str) -> Result<Vec<(String, String)>, String> {
    let known = |key: &str| {
        let key = key.trim();
        let ty = openecraft_core::representation::referring_types().find(|t| t.key == key);
        ty.map(|t| t.key.to_string()).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown representation type: {}", key)))
    };
    let mut pairs = Vec::new();
    for pair in list.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (from, to) = pair.split_once('>').ok_or_else(|| tr_fmt!("{} is no pair from>to of representation types", pair))?;
        let pair = (known(from)?, known(to)?);
        if !pairs.contains(&pair) {
            pairs.push(pair);
        }
    }
    Ok(pairs)
}

fn list_cross_references(prj: &Project, a: &Args) -> Result<Value, String> {
    let selected_page = a.str("page").map(|name| page_index(prj, name)).transpose()?;
    let selected_id = a.int("id").map(|id| u64::try_from(id).map_err(|_| tr_fmt!("Not a symbol id: {}", id))).transpose()?;
    let idx = openecraft_core::index::Index::build(prj);
    let row = |id: u64, page: &str, tag: &str, refs: &[openecraft_core::references::Reference]| json!({"id":id,"page":page,"tag":tag,
        "text":openecraft_core::references::text(refs),
        "references":refs.iter().map(|r|json!({"text":r.text,"page":r.page.map(|p|prj.pages[p].name.as_str()),"id":(r.sym_id != 0).then_some(r.sym_id)})).collect::<Vec<_>>() });
    let mut rows = Vec::new();
    for (pi, page) in prj.pages.iter().enumerate().filter(|(pi, _)| selected_page.is_none_or(|p| p == *pi)) {
        for symbol in page.symbols.iter().filter(|s| selected_id.is_none_or(|id| id == s.id)) {
            let Some(def) = prj.symbol(&symbol.sym) else { continue };
            let refs = openecraft_core::references::shown(prj, &idx, pi, &def, symbol);
            rows.push(row(symbol.id, &page.name, &symbol.tag, &refs));
        }
        for line in page.cable_defs.iter().filter(|c| selected_id.is_none_or(|id| id == c.id)) {
            rows.push(row(line.id, &page.name, &line.cable, &openecraft_core::references::cable_lines(prj, &idx, pi, line)));
        }
    }
    Ok(rows.into())
}

fn renumber_page(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let prj = ctx.project();
    let id = a.int("id").unwrap_or_default() as u64;
    let i = prj.pages.iter().position(|pg| pg.id == id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No page with id {}", id)))?;
    if prj.pages[i].locked {
        return Err(openecraft_core::model::released::Refusal::of(prj, [id]).refuse());
    }
    let name = openecraft_core::sections::next_name_like(prj, i);
    let name = structure::page_name::check(prj, Some(i), &name, &prj.page_designation(&prj.pages[i]))?;
    let before = prj.pages[i].name.clone();
    ctx.set(id, PropRef::PageName, Prop::Text(name.clone()))?;
    Ok(json!({ "id": id, "before": before, "page": name }))
}

fn renumber_pages(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let defaults = PageNumbering::default();
    let start = a.int("start").unwrap_or(defaults.start.into());
    let step = a.int("step").unwrap_or(defaults.step.into());
    if start < 0 {
        return Err(crate::coded(crate::ErrorKind::OutOfRange, tr("The first page number must not be negative").to_string()));
    }
    if step < 1 {
        return Err(crate::coded(crate::ErrorKind::OutOfRange, tr("The counting step must be at least 1").to_string()));
    }
    for name in ["start", "step"] {
        int_in(a, name, 0, u32::MAX.into())?;
    }
    let opts = PageNumbering {
        start: start as u32,
        step: step as u32,
        per_structure: a.flag("per_structure"),
        subpages: a.value("subpages").and_then(Value::as_bool).unwrap_or(defaults.subpages),
        sections: a.flag("sections"),
        pages: crate::builtin::devices::page_list(ctx.project(), a.str("pages"))?,
    };
    let n = ctx.edit(|p| Ok(numbering::renumber_pages(p, &opts)))?;
    let prj = ctx.project();
    let mut out = json!({ "renamed": n, "pages": prj.pages.iter().map(|pg| pg.name.clone()).collect::<Vec<_>>() });
    // Released pages keep their names: the numbers of the others count their places.
    let kept: Vec<String> = prj.pages.iter().enumerate().filter(|(i, pg)| pg.locked && (opts.pages.is_empty() || opts.pages.contains(i))).map(|(_, pg)| pg.name.clone()).collect();
    if !kept.is_empty() {
        out["kept"] = json!(kept);
        out["note"] = json!(tr_fmt!("Released pages keep their names: {}", kept.join(", ")));
    }
    Ok(out)
}

fn move_pages(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let prj = ctx.project();
    let mut pages = crate::builtin::devices::page_list(prj, a.str("pages"))?;
    for id in a.ids("ids") {
        pages.push(prj.pages.iter().position(|pg| pg.id == id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No page with id {}", id)))?);
    }
    if pages.is_empty() {
        return Err(tr("No such page").to_string());
    }
    let mut to = Vec::new();
    for aspect in Aspect::ALL {
        if let Some(v) = a.str(aspect.key()) {
            to.push((aspect, structure::check_identifier_in(&prj.structures.notation, aspect, v)?));
        }
    }
    let m = ops::PageMove { pages, to, devices: a.value("devices").and_then(Value::as_bool).unwrap_or(true), renumber: a.flag("renumber") };
    let moved = ctx.edit(|p| ops::move_pages(p, &m))?;
    let prj = ctx.project();
    let names: Vec<String> = m.pages.iter().map(|&i| prj.page_full_name(&prj.pages[i])).collect();
    let renumbered: Vec<Value> = moved.renumbered.iter().map(|(from, to)| json!({ "from": from, "to": to })).collect();
    Ok(json!({ "pages": names, "renumbered": renumbered, "devices_kept": moved.kept }))
}

fn duplicate_pages(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let prj = ctx.project();
    let mut pages = crate::builtin::devices::page_list(prj, a.str("pages"))?;
    // A page named twice is copied once.
    let mut seen = std::collections::BTreeSet::new();
    pages.retain(|i| seen.insert(*i));
    let at = a.str("after").map(str::trim).filter(|s| !s.is_empty()).map(|after| page_index(prj, after).map(|i| i + 1)).transpose()?;
    let adapt = adapt::adapt_of(prj, &pages, a, Default::default())?;
    let r = ctx.edit(|p| openecraft_core::transfer::duplicate_pages_adapted(p, &pages, at, &adapt))?;
    let prj = ctx.project();
    let names: Vec<String> = r.pages.iter().filter_map(|id| prj.pages.iter().find(|pg| pg.id == *id)).map(|pg| prj.page_full_name(pg)).collect();
    let renamed: Vec<Value> = r.renamed.iter().map(|(from, to)| json!({ "from": from, "to": to })).collect();
    Ok(json!({ "pages": names, "renamed": renamed }))
}

fn delete_page(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let prj = ctx.project();
    let i = page_index(prj, a.req("page"))?;
    if out_in_subproject(prj, i).is_some() {
        return Err(openecraft_core::model::released::Refusal::of(prj, [prj.pages[i].id]).refuse());
    }
    let more = continuation(prj, i);
    if let Some(id) = more.iter().find(|id| prj.pages.iter().position(|p| p.id == **id).is_some_and(|k| out_in_subproject(prj, k).is_some())) {
        return Err(openecraft_core::model::released::Refusal::of(prj, [*id]).refuse());
    }
    let (page, continued) = ctx.edit(|p| {
        let delete = |p: &mut Project, k: usize| ops::delete_page(p, k).map_err(|e| tr(e).to_string());
        let mut names = Vec::new();
        for id in &more {
            if let Some(k) = p.pages.iter().position(|page| page.id == *id) {
                names.push(delete(p, k)?.name);
            }
        }
        let i = page_index(p, a.req("page"))?;
        let page = delete(p, i)?;
        // A block that follows the project would make its pages again.
        let block = page.report.as_ref().and_then(|r| p.report_blocks.iter().position(|b| b.auto && r.is_of(b)));
        if let Some(k) = block {
            if !p.pages.iter().any(|page| page.report.as_ref().is_some_and(|r| r.is_of(&p.report_blocks[k]))) {
                p.report_blocks.remove(k);
            }
        }
        Ok::<_, String>((page, names))
    })?;
    let mut out = json!({ "deleted": page.name });
    if !continued.is_empty() {
        out["continuation_pages"] = json!(continued);
    }
    Ok(out)
}

/// The ids of the pages the report of page `i` continues on, when it is the first of them. Pages output from
/// another project belong to no block here.
fn continuation(prj: &Project, i: usize) -> Vec<u64> {
    let own = |r: &openecraft_core::report_blocks::ReportPart| !r.block.is_empty() && (r.held || r.frozen.is_none());
    let Some(first) = prj.pages[i].report.as_ref().filter(|r| own(r) && r.first == 0) else { return Vec::new() };
    let follows = |r: &openecraft_core::report_blocks::ReportPart| own(r) && r.block_id == first.block_id && r.block == first.block && r.group == first.group && r.first > 0;
    prj.pages.iter().filter(|page| page.report.as_ref().is_some_and(follows)).map(|page| page.id).collect()
}

fn page_type_json(t: &page_types::PageType) -> Value {
    let flags: Vec<&str> = [("analysed", t.analysed), ("autoconnect", t.autoconnect), ("report", t.report), ("graphic", t.graphic), ("planning", t.planning), ("topology", t.topology)].into_iter().filter(|(_, on)| *on).map(|(f, _)| f).collect();
    json!({ "key": t.key, "name": t.title(), "base": t.base_key(), "flags": flags, "origin": t.origin, "document_kind": t.document_kind })
}

fn list_page_types(prj: &Project) -> Value {
    let builtin = page_types::BUILTIN.iter().filter_map(|(k, ..)| page_types::builtin(k)).filter(|b| !prj.page_types.iter().any(|t| t.key == b.key));
    Value::Array(builtin.chain(prj.page_types.iter().cloned()).map(|t| page_type_json(&t)).collect())
}

fn define_page_type(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let key = a.req("key").trim();
    if a.flag("remove") {
        let n = prj.page_types.len();
        prj.page_types.retain(|t| t.key != key);
        if prj.page_types.len() == n {
            return Err(tr_fmt!("No page type {}", key));
        }
        // Pages of a removed type take the built-in type of their kind.
        prj.whole_pages_mut_if(|p| p.type_key == key).for_each(|p| p.type_key.clear());
        return Ok(json!({ "removed": key }));
    }
    if key.is_empty() || !key.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
        return Err(tr_fmt!("A page type key is lower case letters, digits and _: {}", key));
    }
    let builtin = page_types::builtin(key);
    let base = match (a.str("base").map(str::trim).filter(|b| !b.is_empty()), &builtin) {
        (_, Some(_)) => String::new(),
        (Some(b), None) if page_types::builtin(b).is_some() => b.to_string(),
        (Some(b), None) => return Err(tr_fmt!("No built-in page type {}", b)),
        (None, None) => match prj.page_types.iter().find(|t| t.key == key) {
            Some(t) => t.base.clone(),
            None => return Err(tr_fmt!("A new page type needs the built-in type it is based on: {}", key)),
        },
    };
    let mut t = prj.page_types.iter().find(|t| t.key == key).cloned().or_else(|| builtin.clone()).unwrap_or_else(|| page_types::PageType { name: key.to_string(), ..page_types::builtin(&base).expect("built-in base") });
    t.key = key.to_string();
    t.base = base;
    if let Some(name) = a.str("name") {
        t.name = name.trim().to_string();
    }
    if let Some(flags) = a.str("flags") {
        let (mut an, mut au, mut re, mut gr, mut pl, mut to) = (false, false, false, false, false, false);
        for f in flags.split(',').map(str::trim).filter(|f| !f.is_empty()) {
            match f {
                "analysed" => an = true,
                "autoconnect" => au = true,
                "report" => re = true,
                "graphic" => gr = true,
                "planning" => pl = true,
                "topology" => to = true,
                _ => return Err(tr_fmt!("Unknown page type flag {} (use analysed, autoconnect, report, graphic, planning, topology)", f)),
            }
        }
        if au && !an {
            return Err(tr("A page type that connects automatically must be analysed").to_string());
        }
        (t.analysed, t.autoconnect, t.report, t.graphic, t.planning, t.topology) = (an, au, re, gr, pl, to);
    }
    // What `set_page_type` refuses, a change of the type does not bring to the pages that have it.
    let turns_graphic = t.graphic && !prj.page_types.iter().find(|x| x.key == key).cloned().or(builtin).is_some_and(|x| x.graphic);
    for page in prj.pages.iter().filter(|p| prj.page_type(p).key == key) {
        if page_types::key_of(page.kind) != t.base_key() {
            return Err(not_based(page, key));
        }
        if turns_graphic {
            refuse_functions(page)?;
        }
    }
    let shown = page_type_json(&t);
    match prj.page_types.iter_mut().find(|x| x.key == key) {
        Some(x) => *x = t,
        None => prj.page_types.push(t),
    }
    Ok(shown)
}

fn not_based(page: &Page, key: &str) -> String {
    tr_fmt!("Page {} cannot take the page type {}: it is not based on the type of its kind ({})", page.name, key, page_types::key_of(page.kind))
}

/// Refuses a page that holds functions, for a graphic type.
fn refuse_functions(page: &Page) -> Result<(), String> {
    let functions: Vec<String> = page.symbols.iter().filter(|s| s.device.id().is_some() || !s.tag.is_empty()).map(|s| s.id.to_string()).collect();
    if functions.is_empty() {
        return Ok(());
    }
    Err(tr_fmt!("Page {} holds functions, which a graphic page type does not take: {}", page.name, functions.join(", ")))
}

fn set_page_type(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let prj = ctx.project();
    let i = page_index(prj, a.req("page"))?;
    let key = a.req("type").trim();
    let page = &prj.pages[i];
    let Some(t) = prj.page_types_for(page.kind).into_iter().find(|t| t.key == key) else {
        return Err(not_based(page, key));
    };
    if t.graphic {
        refuse_functions(page)?;
    }
    let stored = if key == page_types::key_of(page.kind) { String::new() } else { key.to_string() };
    let name = page.name.clone();
    ctx.edit(|p| {
        p.pages[i].type_key = stored;
        Ok(())
    })?;
    Ok(json!({ "page": name, "type": key }))
}

#[cfg(test)]
mod tests;
