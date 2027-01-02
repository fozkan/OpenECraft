//! Device commands: list, rename, delete, assign parts, accessories of their parts.

use crate::builtin::common::{int_in, num_in, page_index};
use crate::params::{optional, optional_values, param, Args, Kind, Param};
use crate::{Ctx, Export, Info, Plugin, Registry};
use super::{add_ctx_commands, info, CtxSpec};
use openecraft_analysis::bill::{exchange, numbers};
use openecraft_analysis::monitored;
use openecraft_core::allocation::{upgrade, DeviceGroup, DeviceTags, Insertion, PasteTags, Reuse, TagFormat};
use openecraft_core::exporters::missing_words;
use openecraft_core::geom::p;
use openecraft_core::index::Index;
use openecraft_core::interchange::Action;
use openecraft_core::letter_codes;
use openecraft_core::model::Project;
use openecraft_core::numbering::{self, DeviceNumbering};
use openecraft_core::ops;
use openecraft_core::panel;
use openecraft_core::parts::{self, PartsDb};
use openecraft_core::structure::Dt;
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub struct Devices;

impl Plugin for Devices {
    fn info(&self) -> Info {
        info("devices", tr_const!("Devices"), tr_const!("Lists and renames devices, adds accessories to their parts"))
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        let sheet = |prj: &Project, an: &openecraft_core::analysis::Analysis| monitored::sheet(prj, &monitored::compare(prj, &an.index, an, &an.ends));
        reg.exporter_with("monitored_parts_csv", tr_const!("Monitored parts (CSV)"), "csv", false, vec![], move |prj, an, _| Ok(Export::Text(openecraft_core::tables::csv(&sheet(prj, an)))))
            .exporter_with("monitored_parts_xlsx", tr_const!("Monitored parts (Excel)"), "xlsx", true, vec![], move |prj, an, _| {
                Ok(Export::Binary(openecraft_core::xlsx::write(&[("Monitored parts".into(), sheet(prj, an))])))
            })
            .exporter_with("bill_quantities_csv", tr_const!("Bill of materials to edit (CSV)"), "csv", false, vec![], |prj, an, _| Ok(Export::Text(missing_words::csv(&exchange::rows(prj, an)))))
            .exporter_with("bill_quantities_xlsx", tr_const!("Bill of materials to edit (Excel)"), "xlsx", true, vec![], |prj, an, _| {
                Ok(Export::Binary(openecraft_core::xlsx::write_exact(&[("Bill of materials".into(), exchange::rows(prj, an))])))
            })
            .own_merger("bill_quantities", tr_const!("Quantities of the bill of materials (.csv, .xlsx)"), &["csv", "xlsx"], vec![], |prj, an, bytes, _| exchange::propose(prj, an, bytes), |prj, _, proposal, _| {
                exchange::apply(prj, proposal);
                Ok(())
            });
        add_ctx_commands(reg, CTX_COMMANDS)
    }
}

const DATABASE: Param = optional("database", Kind::List, tr_const!("The parts of the database as parts_export (JSON) or parts_get gives them; default: the parts shipped with the program"));

/// The commands of the area, run through a [`Ctx`]: those that read take `ctx.project()`, the
/// others change the project as typed ops.
pub static CTX_COMMANDS: &[CtxSpec] = &[
    CtxSpec {
        name: "list_devices",
        help: tr_const!("Lists the devices with cross references and assigned parts"),
        params: &[],
        run: |c, a| list_devices(c.project(), a),
    },
    CtxSpec {
        name: "list_project_part_differences",
        help: tr_const!("Compares the parts of the project with a parts database: the fields that differ with the value of the project and of the database, the parts the project lacks and those only it has"),
        params: &[DATABASE],
        run: |c, a| list_project_part_differences(c.project(), a),
    },
    CtxSpec {
        name: "sync_project_parts",
        help: tr_const!("Takes what differs in a parts database over into the parts of the project, the fields named or all but those kept"),
        params: &[
            DATABASE,
            optional("parts", Kind::Str, tr_const!("Only these part numbers, comma-separated (default: all)")),
            optional("fields", Kind::Str, tr_const!("Only these fields, comma-separated, as list_project_part_differences names them")),
            optional("keep", Kind::Str, tr_const!("Fields that stay as they are in the project, comma-separated, e.g. description")),
        ],
        run: sync_project_parts,
    },
    CtxSpec {
        name: "list_bill_of_materials",
        help: tr_const!("Lists the bill of materials in groups: every part with its quantity, the part references of the devices behind it (tag with the index for set_device_part_quantity and the id for replace_device_part) and what else needs it; places: the enclosures, their items and the cables that hold the part, each with the command that gives it another part"),
        params: &[
            optional("group_by", Kind::Str, tr_const!("none (default), manufacturer, product_group, structure or location of the devices, or the key of a property of the part or the device (part.supplier); several levels separated by commas, the outermost first (location,manufacturer)")),
            optional("part", Kind::Str, tr_const!("Only the parts with this text in number, type, description or manufacturer")),
        ],
        run: |c, a| list_bill_of_materials(c.project(), a),
    },
    CtxSpec {
        name: "list_parts_without_device",
        help: tr_const!("Lists the parts of the project that no device, cable, harness or planned device and nothing in the panel layout uses; place_part places one on a page as a new device"),
        params: &[optional("part", Kind::Str, tr_const!("Only the parts with this text in number, type, description or manufacturer"))],
        run: |c, a| Ok(list_parts_without_device(c.project(), a)),
    },
    CtxSpec {
        name: "import_bill_quantities",
        help: tr_const!("Reads the edited table of the export bill_quantities_csv back: lists the quantities and position numbers it changes and the rows it cannot take with the reason; with dry_run false it makes the changes as one undo step. import_into reads the file itself, also as an Excel workbook"),
        params: &[
            param("text", Kind::Str, tr_const!("The content of the CSV file with the columns id, part_number, quantity and, to change them too, position")).no_file(),
            optional("dry_run", Kind::Bool, tr_const!("Only list what the import would change (default: true)")),
        ],
        run: import_bill_quantities,
    },
    CtxSpec {
        name: "number_bill_of_materials",
        help: tr_const!("Gives the parts of the bill of materials position numbers that stay when parts are added or removed; the report shows them as position. Without only_missing every part is numbered anew"),
        params: &[
            optional("start", Kind::Int, tr_const!("First number (default 1)")),
            optional("step", Kind::Int, tr_const!("Distance of two numbers (default 1)")),
            optional_values("sort_by", tr_const!("What the parts are sorted by before: part_number (default), type_number, manufacturer or description"), &numbers::SortBy::KEYS),
            optional_values("restart", tr_const!("Where the numbers begin again: never (default), manufacturer or product_group; with only_missing as they were given"), &numbers::RESTART_KEYS),
            optional("only_missing", Kind::Bool, tr_const!("Keep the numbers given and number only the parts without one")),
        ],
        run: number_bill_of_materials,
    },
    CtxSpec {
        name: "set_bill_position",
        help: tr_const!("Sets or removes the position number of a part in the bill of materials and names the parts that have the same. As soon as one part has a number, the report shows no position for the parts without one"),
        params: &[param("part", Kind::Str, tr_const!("Part number")), optional("number", Kind::Int, tr_const!("The position number; left out it is removed"))],
        run: set_bill_position,
    },
    CtxSpec {
        name: "remove_bill_positions",
        help: tr_const!("Removes all position numbers of the bill of materials; the report counts its lines again"),
        params: &[],
        run: |c, _| {
            let removed = c.project().bill_numbers.numbers.len();
            c.edit(|prj| {
                prj.bill_numbers = Default::default();
                Ok(json!({ "removed": removed }))
            })
        },
    },
    CtxSpec {
        name: "list_placements",
        help: tr_const!("Lists where a device appears: its symbols on pages and its items in the panel layout, each with its representation type (multi_line, single_line, overview, panel_2d, layout_3d …)"),
        params: &[param("tag", Kind::Str, tr_const!("Device tag"))],
        run: |c, a| list_placements(c.project(), a),
    },
    CtxSpec {
        name: "list_accessories",
        help: tr_const!("Lists the accessories that fit a part or the parts of a device, and the parts an accessory fits (project parts, built-in and bundled catalogs)"),
        params: &[
            optional("tag", Kind::Str, tr_const!("Device tag: the accessories that can still be added to its parts")),
            optional("part", Kind::Str, tr_const!("Part number")),
        ],
        run: |c, a| list_accessories(c.project(), a),
    },
    CtxSpec {
        name: "list_unplaced",
        help: tr_const!("Lists PLC channels and functions of the assigned parts that are not placed yet, with the symbol, tag, label and pins for place_symbol"),
        params: &[],
        run: |c, a| list_unplaced(c.project(), a),
    },
    CtxSpec {
        name: "list_unplaced_devices",
        help: tr_const!("Lists the devices that have data but no symbol and no place in the panel layout, with their description and parts; delete_device removes one"),
        params: &[],
        run: |c, a| list_unplaced_devices(c.project(), a),
    },
    CtxSpec {
        name: "create_devices",
        help: tr_const!("Creates devices without a symbol, to be placed later: one or several counted on from a tag, each with a description and a main part (its required accessories come with it); nothing is created when a tag exists already"),
        params: &[
            optional("tag", Kind::Str, tr_const!("Tag of the first device; its last number is counted on (default: the next free tag by the letters of the part)")),
            optional("count", Kind::Int, tr_const!("Number of devices (default 1)")),
            optional("structure", Kind::Str, tr_const!("Structure of a tag given automatically, e.g. =A1+CAB1")),
            optional("part", Kind::Str, tr_const!("Part number")),
            optional("description", Kind::Str, tr_const!("Description of each device")),
        ],
        run: create_devices,
    },
    CtxSpec {
        name:"add_device_part",
        help:tr_const!("Assigns a part with a per-terminal or total quantity to a device; unused_parts names the terminal parts of a strip no terminal uses, which the bill of materials leaves out"),
        params:&[param("tag",Kind::Str,tr_const!("Device tag")),param("part",Kind::Str,tr_const!("Part number")),
            optional("count",Kind::Int,tr_const!("Quantity (default 1)")),optional("total",Kind::Bool,tr_const!("Count once for the whole device or terminal strip"))],
        run:add_device_part,
    },
    CtxSpec {
        name: "list_monitored_parts",
        help: tr_const!("Lists the monitored parts of the project with the number allowed, used and left, the parts used that are not on the list, and under groups the entries by product group"),
        params: &[],
        run: |c, _| list_monitored_parts(c.project()),
    },
    CtxSpec {
        name: "set_monitored_part",
        help: tr_const!("Adds a part to the list of monitored parts, or changes the entry index; a part can have several entries, whose numbers are added up. What is left out stays as it is"),
        params: &[
            optional("index", Kind::Int, tr_const!("Entry of the list, from 1; left out a new one is added")),
            optional("part", Kind::Str, tr_const!("Part number")),
            optional("allowed", Kind::Int, tr_const!("How many the project may use (a new entry: 1)")),
            optional("section", Kind::Str, tr_const!("Part of the plant it is meant for")),
            optional("description", Kind::Str, tr_const!("What it does there")),
        ],
        run: set_monitored_part,
    },
    CtxSpec {
        name: "remove_monitored_part",
        help: tr_const!("Removes an entry from the list of monitored parts; the devices with the part stay"),
        params: &[param("index", Kind::Int, tr_const!("Entry of the list, from 1"))],
        run: remove_monitored_part,
    },
    CtxSpec {
        name:"set_device_part_quantity",
        help:tr_const!("Changes the quantity and counting mode of an assigned part"),
        params:&[param("tag",Kind::Str,tr_const!("Device tag")),param("index",Kind::Int,tr_const!("Assigned part index (1-based)")),
            optional("count",Kind::Int,tr_const!("Quantity (default 1)")),optional("total",Kind::Bool,tr_const!("Count once for the whole device or terminal strip"))],
        run:set_device_part_quantity,
    },
    CtxSpec {
        name: "remove_device_part",
        help: tr_const!("Removes a part reference of a device by its id, with the accessories that accompany it"),
        params: &[param("tag", Kind::Str, tr_const!("Device tag")), param("id", Kind::Int, tr_const!("Id of the part reference (list_devices)"))],
        run: remove_device_part,
    },
    CtxSpec {
        name: "replace_device_part",
        help: tr_const!("Gives a part reference of a device another part; the reference keeps its id, quantity and accessories"),
        params: &[
            param("tag", Kind::Str, tr_const!("Device tag")),
            param("id", Kind::Int, tr_const!("Id of the part reference (list_devices)")),
            param("part", Kind::Str, tr_const!("Part number")),
        ],
        run: replace_device_part,
    },
    CtxSpec {
        name: "rename_device",
        help: tr_const!("Renames a device with all its functions"),
        params: &[
            param("tag", Kind::Str, tr_const!("Current device tag")),
            param("new_tag", Kind::Str, tr_const!("New device tag")),
            optional("merge", Kind::Bool, tr_const!("Join the device of the new tag when it exists: functions, parts and data go to it (default off)")),
            optional("take", Kind::List, tr_const!("With merge: the keys of the properties (list_merge_conflicts) whose values are taken from the device that joins, in place of those of the existing one")),
        ],
        run: rename_device,
    },
    CtxSpec {
        name: "list_merge_conflicts",
        help: tr_const!("Lists what does not go together when a device joins another one (rename_device with merge): different values of a property, two main parts or main functions, connection point designations both have. Changes nothing"),
        params: &[param("tag", Kind::Str, tr_const!("Tag of the device that joins")), param("into", Kind::Str, tr_const!("Tag of the device it joins"))],
        run: |c, a| list_merge_conflicts(c.project(), a),
    },
    CtxSpec {
        name: "list_function_texts",
        help: tr_const!("Lists the functions of a device on the pages with their function texts: definition, representation type, designation, connection points and position; inherited is the path function text shown without one, released tells that a released page keeps the text"),
        params: &[param("tag", Kind::Str, tr_const!("Device tag"))],
        run: |c, a| list_function_texts(c.project(), a),
    },
    CtxSpec {
        name: "set_function_texts",
        help: tr_const!("Brings the function texts of a device into line: gives all its functions on the pages one text, or single functions one each. The translations follow the text"),
        params: &[
            param("tag", Kind::Str, tr_const!("Device tag")),
            optional("text", Kind::Str, tr_const!("The function text of all functions of the device; those on released pages keep theirs")),
            optional("texts", Kind::List, tr_const!("The function texts of single functions: objects with id (list_function_texts) and text")),
        ],
        run: set_function_texts,
    },
    CtxSpec {
        name: "exchange_device_tags",
        help: tr_const!("Exchanges the tags of two devices as one step: each keeps its functions, parts, data, places and connections"),
        params: &[param("tag", Kind::Str, tr_const!("Device tag")), param("other", Kind::Str, tr_const!("Tag of the other device"))],
        run: exchange_device_tags,
    },
    CtxSpec {
        name: "delete_device",
        help: tr_const!("Deletes a device from the whole project: its functions on all pages, its places in the panel layout and its device data"),
        params: &[param("tag", Kind::Str, tr_const!("Device tag"))],
        run: delete_device,
    },
    CtxSpec {
        name: "rename_symbol_device",
        help: tr_const!("Renames the device or cable referenced by a placed function"),
        params: &[
            param("id", Kind::Int, tr_const!("Symbol id")),
            param("new_tag", Kind::Str, tr_const!("New device tag")),
        ],
        run: rename_symbol_device,
    },
    CtxSpec {
        name: "adopt_device_tag",
        help: tr_const!("Lets a placed terminal, contact, plug pin or other function without a device of its own adopt the tag of its neighbour in the search direction, in place of its own tag. It adopts again when it is moved, until a tag is typed"),
        params: &[param("id", Kind::Int, tr_const!("Symbol id"))],
        run: adopt_device_tag,
    },
    CtxSpec {
        name: "add_accessory",
        help: tr_const!("Adds an accessory to a device, or all accessories of an accessory list; it must fit one of the device's parts"),
        params: &[
            param("tag", Kind::Str, tr_const!("Device tag")),
            param("part", Kind::Str, tr_const!("Part number of the accessory or key of an accessory list")),
            optional("count", Kind::Int, tr_const!("Quantity (default 1)")),
        ],
        run: add_accessory,
    },
    CtxSpec {
        name: "select_part",
        help: tr_const!("Device selection: makes a part the main part of a device and fills its placed functions from the part's function templates; lists the templates paired with functions, the open ones, the functions no template provides and the functions whose designations it replaced"),
        params: &[
            param("tag", Kind::Str, tr_const!("Device tag")),
            param("part", Kind::Str, tr_const!("Part number")),
        ],
        run: select_part,
    },
    CtxSpec {
        name: "select_variants",
        help: tr_const!("Gives the parts of the devices the variants whose rules hold now, the base part where none does; a variant without a rule was chosen by hand and stays"),
        params: &[optional("tag", Kind::Str, tr_const!("Device tag (default: every device)"))],
        run: select_variants,
    },
    CtxSpec {
        name: "set_part_data",
        help: tr_const!("Sets the texts of a part of the project per language, its price per currency and the rule that selects it as a variant (only the given values) and shows them; prices are never converted"),
        params: &[
            param("part", Kind::Str, tr_const!("Part number")),
            optional("language", Kind::Str, tr_const!("Language code of description and note (default: the text of every language without its own)")),
            optional("description", Kind::Str, tr_const!("Description; empty removes that of the language")),
            optional("note", Kind::Str, tr_const!("Note; empty removes that of the language")),
            optional("currency", Kind::Str, tr_const!("Currency of the price (default: that of the part)")),
            optional("price", Kind::Num, tr_const!("Price; 0 removes that of the currency")),
            optional("price_unit", Kind::Int, tr_const!("The price refers to this many units")),
            optional("variant_rule", Kind::Str, tr_const!("When the variant is the one to take: an expression of the format language read at the device (e.g. device.location = \"A1\"); empty: only when it is chosen itself")),
        ],
        run: set_part_data,
    },
    CtxSpec {
        name: "paste_part_data",
        help: tr_const!("Puts areas of the data of a part on other parts of the project, each area as a whole: what the source leaves empty is empty then; the numbers and the manufacturer of the parts stay. The answer names the areas that changed per part"),
        params: &[
            param("from", Kind::Str, tr_const!("Part number of the source, a part of the project or of the built-in catalog")),
            param("parts", Kind::List, tr_const!("Part numbers of the project parts to change")),
            param("areas", Kind::List, tr_const!("The areas: texts, classification, purchasing (supplier, prices, packing), technical (electrical values, technical data, certificates), documents (data sheet, links), mounting (size, weight, mounting data), functions (function templates, connection points and their symbols), macros, accessories, components, graphics (picture, models, light distribution), lifecycle (status, successor)")),
        ],
        run: paste_part_data,
    },
    CtxSpec {
        name: "compare_parts",
        help: tr_const!("Compares 2 to 10 parts of the project or the built-in catalog value by value: field, area, key (the name of a technical value) and the values in the order of the parts, null where a part has none; of pictures, models, symbols and macros only whether a part has them"),
        params: &[
            param("parts", Kind::List, tr_const!("Part numbers")),
            optional("differences", Kind::Bool, tr_const!("Only the values that differ")),
        ],
        run: |c, a| compare_parts(c.project(), a),
    },
    CtxSpec {
        name: "set_part_mounting",
        help: tr_const!("Gives a part of the project the mounting points and placement areas of its maker, which its items are mounted by (mount_panel_item), and shows them with their keys"),
        params: &[
            param("part", Kind::Str, tr_const!("Part number")),
            optional("points", Kind::Str, tr_const!("All of them, separated by semicolons: handle or receiver, a name and the place x/y/z in mm from the left top edge of the back of the part (y down, z to the front), a placement area with its size, e.g. handle foot 10/95/0; receiver front 0/0/60 45 x 90; empty: none")),
        ],
        run: set_part_mounting,
    },
    CtxSpec {
        name: "set_part_macro",
        help: tr_const!("Gives a part of the project the macros of its maker: place_part draws its schematic macro, and the items of its 3D macro come with it into an enclosure; without either it takes them away"),
        params: &[
            param("part", Kind::Str, tr_const!("Part number")),
            optional("macro", Kind::Str, tr_const!("Window macro (native macro JSON, make_macro), with its panel layout as the 3D macro when it has one")),
            optional("panel_macro", Kind::Str, tr_const!("3D macro of the project (list_panel_macros) with an item of the part")),
        ],
        run: set_part_macro,
    },
    CtxSpec {
        name: "list_part_functions",
        help: tr_const!("Lists the functions of a part of the project in their order: number, kind, connection points, description, the symbol each names and which one is marked as the default; and the copies of project symbols the part carries, with their origin"),
        params: &[param("part", Kind::Str, tr_const!("Part number"))],
        run: |c, a| list_part_functions(c.project(), a),
    },
    CtxSpec {
        name: "set_part_function",
        help: tr_const!("Sets the symbol a function of a part of the project is placed with and marks the function the part is placed with (only the given values), and shows the functions"),
        params: &[
            param("part", Kind::Str, tr_const!("Part number")),
            param("function", Kind::Int, tr_const!("Number of the function (list_part_functions)")),
            optional("symbol", Kind::Str, tr_const!("Key of a built-in symbol, of a symbol of the project or of a symbol variant of the part, with as many connection points as the function; empty: the built-in symbol of its kind")),
            optional("default", Kind::Bool, tr_const!("The part is placed with this function; false takes the mark away")),
            optional("sizes", Kind::Str, tr_const!("Threads or outside diameters of the ports of a fluid part, e.g. G1/4 or 8 mm: one for all connection points, or one for each in their order, separated by semicolons")),
        ],
        run: set_part_function,
    },
    CtxSpec {
        name: "copy_part_symbols",
        help: tr_const!("Puts copies of the project symbols a part of the project names into the part, so that a project without them places the part with them, and shows the functions. Editing the symbol of the project does not change the copy"),
        params: &[param("part", Kind::Str, tr_const!("Part number")), optional("date", Kind::Str, tr_const!("Date (YYYY-MM-DD)"))],
        run: copy_part_symbols,
    },
    CtxSpec {
        name: "use_part_symbols",
        help: tr_const!("Says which symbols a part of the project is placed with where the project has another drawing under the key of a copy in the part, and shows the functions"),
        params: &[param("part", Kind::Str, tr_const!("Part number")), param("clash", Kind::Str, CLASH)],
        run: use_part_symbols,
    },
    CtxSpec {
        name: "list_part_variants",
        help: tr_const!("Lists the symbol variants an EPLAN import put on a part of the project: key, name, function type, PLC channel, whether it is the default, whether it can be placed, warnings and unresolved placements"),
        params: &[param("part", Kind::Str, tr_const!("Part number"))],
        run: |c, a| list_part_variants(c.project(), a),
    },
    CtxSpec {
        name: "set_part_variant_default",
        help: tr_const!("Makes a symbol variant of a part of the project the main function: place_part without a variant places it. Another import of the part keeps it the default"),
        params: &[param("part", Kind::Str, tr_const!("Part number")), param("variant", Kind::Str, tr_const!("Key of the symbol variant (list_part_variants)"))],
        run: |c, a| change_part_variants(c, a, openecraft_core::parts::Part::set_default_eplan_variant),
    },
    CtxSpec {
        name: "remove_part_variant",
        help: tr_const!("Takes a symbol variant away from a part of the project; symbols already placed keep it, and another import of the part does not bring it back"),
        params: &[param("part", Kind::Str, tr_const!("Part number")), param("variant", Kind::Str, tr_const!("Key of the symbol variant (list_part_variants)"))],
        run: |c, a| change_part_variants(c, a, openecraft_core::parts::Part::remove_eplan_variant),
    },
    CtxSpec {
        name: "add_accessories",
        help: tr_const!("Adds the required accessories the parts of a device lack, each as an accessory of the part that requires it"),
        params: &[param("tag", Kind::Str, tr_const!("Device tag"))],
        run: add_accessories,
    },
    CtxSpec {
        name: "list_accessory_lists",
        help: tr_const!("Lists the shared accessory lists of the project: key, name, whether a list is inserted complete, its accessories with their quantities and the parts that use it"),
        params: &[],
        run: |c, a| list_accessory_lists(c.project(), a),
    },
    CtxSpec {
        name: "set_accessory_list",
        help: tr_const!("Makes a shared accessory list of the project or changes one: every part that uses the list gets the change; only the given settings change"),
        params: &[
            optional("list", Kind::Str, tr_const!("Key of the list (list_accessory_lists); empty: a new list")),
            optional("name", Kind::Str, tr_const!("Name of the list, which no other list has; a new list needs one")),
            optional("parts", Kind::List, tr_const!("The accessories of the list: part numbers or objects with part and count")),
            optional("complete", Kind::Bool, tr_const!("Insert the list complete: a part that requires the list brings all its accessories, else one of them has to be chosen (default off)")),
        ],
        run: set_accessory_list,
    },
    CtxSpec {
        name: "set_part_accessory",
        help: tr_const!("Gives a project part an accessory or a shared accessory list, or changes whether the part requires it; a part that is an accessory itself cannot have any"),
        params: &[
            param("part", Kind::Str, tr_const!("Part number")),
            param("accessory", Kind::Str, tr_const!("Part number of the accessory or key of an accessory list")),
            optional("required", Kind::Bool, tr_const!("The part does not work without it: it is added when the part is placed or selected (default: as it is, off for a new one)")),
        ],
        run: set_part_accessory,
    },
    CtxSpec {
        name: "remove_part_accessory",
        help: tr_const!("Takes an accessory or an accessory list from a project part; devices keep the accessories they have"),
        params: &[
            param("part", Kind::Str, tr_const!("Part number")),
            param("accessory", Kind::Str, tr_const!("Part number of the accessory or key of an accessory list")),
        ],
        run: remove_part_accessory,
    },
    CtxSpec {
        name: "open_templates",
        help: tr_const!("Lists the function templates of a device's parts that no placed function fills, each with its number among the templates of the parts"),
        params: &[param("tag", Kind::Str, tr_const!("Device tag"))],
        run: |c, a| open_templates(c.project(), a),
    },
    CtxSpec {
        name: "unpaired_functions",
        help: tr_const!("Lists the placed functions of a device that no function template of its parts provides"),
        params: &[param("tag", Kind::Str, tr_const!("Device tag"))],
        run: |c, a| unpaired_functions(c.project(), a),
    },
    CtxSpec {
        name: "place_open_template",
        help: tr_const!("Places a function of a device from a function template no placed function fills yet, with the template's connection point designations; the function keeps the template"),
        params: &[
            param("tag", Kind::Str, tr_const!("Device tag")),
            optional("template", Kind::Int, tr_const!("Number of the template as open_templates lists it (default: the first open one)")),
            crate::builtin::common::PAGE,
            param("x", Kind::Num, tr_const!("X position in mm")),
            param("y", Kind::Num, tr_const!("Y position in mm (downwards)")),
        ],
        run: |c, a| c.edit(|p| place_open_template(p, a)),
    },
    CtxSpec {
        name: "save_project_part",
        help: tr_const!("Creates or replaces a part in the project itself (same JSON as parts_get; missing fields are empty); parts_save writes to the parts server"),
        params: &[param("part", Kind::Object, tr_const!("Part data")), optional("clash", Kind::Str, CLASH)],
        run: |c, a| c.edit(|p| save_project_part(p, a)),
    },
    CtxSpec {
        name: "copy_project_part",
        help: tr_const!("Copies a part of the project as a new part with the chosen of its variants, which belong to the copy; revision, portal ID, ERP and PDM number stay with the source"),
        params: &[
            param("part", Kind::Str, tr_const!("Part number of the source, a part of the project")),
            optional("to", Kind::Str, tr_const!("Number of the copy, which no part of the project has (default: the one of the source with _COPY)")),
            optional("variants", Kind::List, tr_const!("Part numbers of the variants to copy along (default none)")),
            optional("all_variants", Kind::Bool, tr_const!("Copy all variants of the part along")),
        ],
        run: |c, a| c.edit(|p| copy_project_part(p, a)),
    },
    CtxSpec {
        name: "delete_project_part",
        help: tr_const!("Deletes a part from the project itself; refused while something in the project or one of its revisions names it"),
        params: &[param("part", Kind::Str, tr_const!("Part number, in the same upper and lower case"))],
        run: |c, a| c.edit(|p| delete_project_part(p, a)),
    },
    CtxSpec {
        name: "place_open_functions",
        help: tr_const!("Places all functions of a device its parts still have open in one step, one beside the other, each with its connection point designations; terminals, plug pins and PLC points stay with their strip, plug or card"),
        params: &[
            param("tag", Kind::Str, tr_const!("Device tag")),
            crate::builtin::common::PAGE,
            param("x", Kind::Num, tr_const!("X position in mm")),
            param("y", Kind::Num, tr_const!("Y position in mm (downwards)")),
            optional("dx", Kind::Num, tr_const!("Step to the right from one function to the next in mm (default 24)")),
            optional("dy", Kind::Num, tr_const!("Step downwards from one function to the next in mm (default 0)")),
        ],
        run: |c, a| c.edit(|p| place_open_functions(p, a)),
    },
    CtxSpec {
        name: "replace_part",
        help: tr_const!("Replaces a part assigned to a device by another part: it keeps the place, the quantity and the functions bound to the part it replaces; the connection point designations stay"),
        params: &[
            param("tag", Kind::Str, tr_const!("Device tag")),
            param("old", Kind::Str, tr_const!("Part number assigned now")),
            param("part", Kind::Str, tr_const!("New part number")),
        ],
        run: replace_part,
    },
    CtxSpec {
        name: "renumber_devices",
        help: tr_const!("Renumbers the device tags per structure and identifying letter in schematic order"),
        params: &[
            optional("format", Kind::Str, tr_const!("Format of the device name, an expression of the format language: letter, n (counter, alone or as pad(n, width)), page, column and row joined with &; default the project's tag format (device_tags), else letter & n")),
            optional("start", Kind::Int, tr_const!("First counter value (default 1)")),
            optional("step", Kind::Int, tr_const!("Counting step (default 1)")),
            optional("pages", Kind::Str, tr_const!("Only devices on these pages (names separated by commas)")),
            optional("letters", Kind::Str, tr_const!("Only these identifying letters (separated by commas, e.g. K,Q)")),
            optional("terminals", Kind::Bool, tr_const!("Also renumber terminal strips, plugs and PLC cards")),
            optional("rows", Kind::Bool, tr_const!("Row by row (left to right, then down) instead of column by column (top to bottom, then right)")),
            optional("devices", Kind::Str, tr_const!("Only these devices (tags separated by commas)")),
            optional("structure", Kind::Str, tr_const!("Only the devices of this structure and of what lies below it, e.g. =A1, +L1 or =A1+L1")),
            optional("only_open", Kind::Bool, tr_const!("Only the devices pasted to be numbered later (-K1?); all others keep their tags")),
            optional("untagged", Kind::Bool, tr_const!("Also give the devices without a tag one (their main functions on schematic pages), with only_open too")),
            optional("group", Kind::Bool, tr_const!("One counter for the devices of different identifying letters (-K1, -KT2, -KA3) instead of one per letter")),
            optional("tags", Kind::Object, tr_const!("Other tags for single devices than the numbering gives: {\"-K1\": \"-K7\"}; the other devices are counted as without it")),
            optional("dry_run", Kind::Bool, tr_const!("Only list the new tags, change nothing")),
            optional("letter_codes", Kind::Bool, tr_const!("First give the devices whose letters do not fit the project's letter codes the code of their class (-K3 to -QA3, with all their functions)")),
        ],
        run: renumber_devices,
    },
    CtxSpec {
        name: "device_tags",
        help: tr_const!("Sets how new devices get their tags (only the given settings) and shows it: by the format, which may name the page, column and row where the device is placed, or by identifying letters and a counter"),
        params: &[
            optional("by_format", Kind::Bool, tr_const!("Tag new devices by the format (default off: letter & n)")),
            optional("format", Kind::Str, tr_const!("Format of the device name, an expression of the format language: letter, n (counter, alone or as pad(n, width)), page, column and row joined with &; e.g. letter & pad_digits(page, 2) & \".\" & column & row gives -Q09.2B")),
            optional("letter", Kind::Str, tr_const!("Identifying letters whose own format letter_format sets (e.g. Q)")),
            optional("letter_format", Kind::Str, tr_const!("Format of the identifying letters of letter; empty: the general format")),
            optional("start", Kind::Int, tr_const!("First counter value (default 1)")),
            optional("step", Kind::Int, tr_const!("Counting step (default 1)")),
            optional("reuse", Kind::Str, tr_const!("never (a freed number is not given again) or fill_gaps (the lowest free number)")),
            optional_values("insertion", tr_const!("The tag of a symbol placed without one given: number (the next one, default), later (-K1?, to be numbered later) or empty (none; terminals, plugs, PLC cards, device boxes and placed parts are numbered all the same)"), &["number", "later", "empty"]),
            optional_values("paste", tr_const!("Devices the project has already when they are pasted or copied: new (tags of their own, default), keep (the functions join the device of the same tag) or later (devices of their own with -K1?, to be numbered later)"), &PasteTags::KEYS),
            optional("paste_prefix", Kind::Bool, tr_const!("Number in front of the letters of a copy counted when its tag has one (-2K5 gives -3K5 instead of -K1; default off)")),
            optional("not_numbered", Kind::Str, tr_const!("Groups of devices that get no number when placed or pasted, separated by commas: general, fluid, boxes, terminals, plugs, plc; empty: all are numbered. Placed devices of these groups get a tag to be numbered later (-K1?), pasted ones keep theirs")),
        ],
        run: device_tags,
    },
    CtxSpec {
        name: "next_device_tag",
        help: tr_const!("Shows the tag a new device of the identifying letters would get, placed at a point of a page (nothing changes)"),
        params: &[
            param("letter", Kind::Str, tr_const!("Identifying letters (e.g. Q)")),
            optional("page", Kind::Str, tr_const!("Page name; without one the tag has no place")),
            optional("x", Kind::Num, tr_const!("X in mm")),
            optional("y", Kind::Num, tr_const!("Y in mm")),
        ],
        run: |c, a| next_device_tag(c.project(), a),
    },
];

fn reuse_code(r: Reuse) -> &'static str {
    match r {
        Reuse::Never => "never",
        Reuse::FillGaps => "fill_gaps",
    }
}

fn device_tags_json(s: &DeviceTags) -> Value {
    json!({ "by_format": s.by_format, "format": s.format, "letters": s.letters, "start": s.start, "step": s.step, "reuse": reuse_code(s.reuse), "insertion": s.insertion.key(), "paste": s.paste.key(), "paste_prefix": s.paste_prefix, "not_numbered": s.not_numbered.iter().map(|g| g.key()).collect::<Vec<_>>() })
}

fn device_tags(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let mut s = ctx.project().device_tags.clone();
    if let Some(v) = a.value("by_format") {
        s.by_format = v.as_bool().unwrap_or_default();
    }
    // A format in the syntax of older versions is stored as the expression it stands for.
    let expr = |f: &str| upgrade(f).unwrap_or_else(|| f.to_string());
    if let Some(v) = a.str("format") {
        s.format = expr(v.trim());
    }
    match (a.str("letter").map(str::trim), a.str("letter_format").map(str::trim)) {
        (Some(letter), Some("")) => _ = s.letters.remove(letter),
        (Some(letter), Some(f)) => _ = s.letters.insert(letter.to_string(), expr(f)),
        (None, None) => {}
        _ => return Err(tr("Give letter and letter_format together").into()),
    }
    if let Some(v) = int_in(a, "start", 0, u32::MAX.into())? {
        s.start = v as u32;
    }
    if let Some(v) = int_in(a, "step", 1, u32::MAX.into())? {
        s.step = v as u32;
    }
    if let Some(v) = a.str("reuse") {
        let v = v.trim().to_ascii_lowercase();
        s.reuse = [Reuse::Never, Reuse::FillGaps].into_iter().find(|r| reuse_code(*r) == v).ok_or_else(|| tr_fmt!("Unknown value for reuse: {} (never or fill_gaps)", v))?;
    }
    if let Some(v) = a.str("insertion") {
        let v = v.trim().to_ascii_lowercase();
        s.insertion = Insertion::ALL.into_iter().find(|m| m.key() == v).ok_or_else(|| tr_fmt!("Unknown value for insertion: {} (number, later or empty)", v))?;
    }
    if let Some(v) = a.str("paste") {
        s.paste = PasteTags::from_key(v.trim()).ok_or_else(|| tr_fmt!("Unknown value for paste: {} (new, keep or later)", v))?;
    }
    if let Some(v) = a.value("paste_prefix") {
        s.paste_prefix = v.as_bool().unwrap_or_default();
    }
    if let Some(v) = a.str("not_numbered") {
        let group = |k: &str| DeviceGroup::from_key(k).ok_or_else(|| tr_fmt!("Unknown group of devices: {} (general, fluid, boxes, terminals, plugs or plc)", k));
        s.not_numbered = v.split(',').map(str::trim).filter(|k| !k.is_empty()).map(group).collect::<Result<_, _>>()?;
    }
    s.check()?;
    let shown = device_tags_json(&s);
    ctx.edit(|prj| {
        prj.device_tags = s;
        Ok(())
    })?;
    Ok(shown)
}

fn next_device_tag(prj: &Project, a: &Args) -> Result<Value, String> {
    let letter = a.req("letter").trim();
    if letter.is_empty() || !letter.chars().all(char::is_alphabetic) {
        return Err(tr_fmt!("'{}' is not an identifying letter", letter));
    }
    let at = match a.str("page") {
        Some(name) => {
            let page = page_index(prj, name)?;
            let (x, y) = (num_in(a, "x", -1e6, 1e6)?.unwrap_or_default(), num_in(a, "y", -1e6, 1e6)?.unwrap_or_default());
            Some((page, p(x, y)))
        }
        None => None,
    };
    let structure = at.map(|(page, pos)| openecraft_core::structure::scope(&prj.pages[page], pos).structure()).unwrap_or_default();
    Ok(json!({ "tag": prj.preview_device_tag(at, &structure, letter, &Default::default()) }))
}

/// The parts accessories are looked up in: the generic catalog and the manufacturer
/// catalogs shipped with OpenECraft.
pub(super) fn accessory_db() -> PartsDb {
    PartsDb::new(parts::bundled::default_parts())
}

fn list_monitored_parts(prj: &Project) -> Result<Value, String> {
    let an = openecraft_core::analysis::Analysis::build(prj);
    let found = monitored::compare(prj, &an.index, &an, &an.ends);
    let entry = |(i, e): (usize, &openecraft_core::model::monitored::MonitoredPart)| {
        let sum = found.of(&e.part);
        json!({ "index": i + 1, "part": e.part, "allowed": e.allowed, "section": e.section, "description": e.description, "total_allowed": sum.map(|b| b.allowed), "used": sum.map(|b| b.used), "spare": sum.map(|b| b.spare()) })
    };
    let unlisted: Vec<Value> = found.unlisted.iter().map(|(part, used)| json!({ "part": part, "used": used })).collect();
    let numbers: Vec<&str> = prj.monitored_parts.iter().map(|e| e.part.as_str()).collect();
    let group = |g: monitored::PartGroup| {
        let (top, name) = g.group.unzip();
        json!({ "top_group": top.map(|t| t.title()), "product_group": name, "entries": g.places.iter().map(|i| i + 1).collect::<Vec<_>>() })
    };
    let groups: Vec<Value> = monitored::part_groups(prj, None, &numbers).into_iter().map(group).collect();
    Ok(json!({ "entries": prj.monitored_parts.iter().enumerate().map(entry).collect::<Vec<_>>(), "unlisted": unlisted, "groups": groups }))
}

/// The place in the list the parameter `index` names, from 1.
fn monitored_index(prj: &Project, a: &Args) -> Result<Option<usize>, String> {
    let Some(i) = a.int("index") else { return Ok(None) };
    usize::try_from(i).ok().and_then(|i| i.checked_sub(1)).filter(|i| *i < prj.monitored_parts.len()).map(Some).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("The list of monitored parts has no entry {}", i)))
}

fn set_monitored_part(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let at = monitored_index(ctx.project(), a)?;
    let allowed = int_in(a, "allowed", 0, monitored::MAX_ALLOWED.into())?.map(|n| n as u32);
    let part = a.str("part").map(str::trim);
    if part.map_or(at.is_none(), str::is_empty) {
        return Err(tr("A monitored part needs a part number").to_string());
    }
    ctx.edit(|prj| {
        let i = at.unwrap_or_else(|| {
            prj.monitored_parts.push(openecraft_core::model::monitored::MonitoredPart { allowed: 1, ..Default::default() });
            prj.monitored_parts.len() - 1
        });
        let e = &mut prj.monitored_parts[i];
        for (field, value) in [(&mut e.part, part), (&mut e.section, a.str("section").map(str::trim)), (&mut e.description, a.str("description").map(str::trim))] {
            if let Some(v) = value {
                *field = v.to_string();
            }
        }
        e.allowed = allowed.unwrap_or(e.allowed);
        Ok(json!({ "index": i + 1, "part": e.part, "allowed": e.allowed, "section": e.section, "description": e.description }))
    })
}

fn remove_monitored_part(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let i = monitored_index(ctx.project(), a)?.unwrap_or_default();
    ctx.edit(|prj| {
        let e = prj.monitored_parts.remove(i);
        Ok(json!({ "removed": i + 1, "part": e.part }))
    })
}

fn add_device_part(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
    let tag=a.req("tag").trim();let number=a.req("part").trim();
    if tag.is_empty() {return Err(tr("Device tag must not be empty").into());}
    let part=prj.parts.iter().chain(parts::catalog()).find(|p|p.number==number).cloned().ok_or_else(||crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown part: {}",number)))?;
    parts::refuse_list(&part)?;
    let count=int_in(a,"count",0,u32::MAX.into())?.unwrap_or(1) as u32;let total=a.flag("total");
    if count==0 && !total {return Err(tr("Zero quantity requires total counting mode").into());}
    if !prj.parts.iter().any(|p|p.number==number) {prj.parts.push(part);}
    let data=prj.devices.entry(tag.into()).or_default();
    let index=if let Some(index)=data.parts.iter().position(|p|p.number==number && p.total==total && p.of_device()) {
        data.parts[index].count=data.parts[index].count.checked_add(count).ok_or_else(||tr("Part quantity exceeds the supported range").to_string())?;index
    } else {data.add_part(parts::PartRef {number:number.into(),count,total, ..Default::default()})};
    // The new row gets its id and role now, so that the answer names them.
    prj.settle_part_refs();
    let mut answer=json!({"tag":tag,"index":index+1,"part":prj.devices[tag].parts[index]});
    let unused:Vec<String>=openecraft_core::strips::unused_terminal_parts(prj,tag).into_iter().map(|(_,part)|part).collect();
    if !unused.is_empty() {answer["unused_parts"]=json!(unused);}
    Ok(answer)
    })
}

/// The database of the parameter `database`.
fn database(a: &Args) -> Result<PartsDb, String> {
    match a.value("database") {
        None | Some(Value::Null) => Ok(accessory_db()),
        Some(v) => serde_json::from_value(v.clone()).map(PartsDb::new).map_err(|e| tr_fmt!("Not a list of parts: {}", e)),
    }
}

fn list_project_part_differences(prj: &Project, a: &Args) -> Result<Value, String> {
    let found = parts::compare_with_db(prj, &database(a)?);
    let fields = |c: &parts::PartChange| c.fields.iter().map(|f| json!({ "field": f.field, "project": f.old, "database": f.new })).collect::<Vec<_>>();
    let (missing, changed): (Vec<_>, Vec<_>) = found.changes.iter().partition(|c| c.missing);
    Ok(json!({
        "different": changed.iter().map(|c| json!({ "part": c.number, "fields": fields(c) })).collect::<Vec<_>>(),
        "missing_in_project": missing.iter().map(|c| &c.number).collect::<Vec<_>>(),
        "only_in_project": found.only_in_project,
    }))
}

fn sync_project_parts(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let db = database(a)?;
    let list = |name| -> Option<Vec<&str>> { a.str(name).map(|t| t.split(',').map(str::trim).filter(|t| !t.is_empty()).collect::<Vec<_>>()).filter(|v| !v.is_empty()) };
    let (numbers, fields, keep) = (list("parts"), list("fields"), list("keep").unwrap_or_default());
    if let Some(number) = numbers.iter().flatten().find(|n| db.get(n).is_none()) {
        return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No part {}", number)));
    }
    ctx.edit(|prj| {
        // A part the project lacks comes whole, unless only some fields are asked for.
        let wanted = |field: &str| if field.is_empty() { fields.is_none() } else { fields.as_ref().is_none_or(|f| f.contains(&field)) && !keep.contains(&field) };
        let changed = parts::sync_with_db(prj, &db, |number, field| numbers.as_ref().is_none_or(|n| n.contains(&number)) && wanted(field));
        Ok(json!({ "changed": changed }))
    })
}

fn list_bill_of_materials(prj: &Project, a: &Args) -> Result<Value, String> {
    use openecraft_analysis::bill;
    let by = bill::levels(prj, a.str("group_by").unwrap_or_default()).map_err(|e| crate::coded(crate::ErrorKind::NotFound, e))?;
    let text = a.str("part").unwrap_or_default();
    let used = |u: &bill::Use| json!({ "tag": u.tag, "id": Some(u.id).filter(|id| *id > 0), "index": Some(u.index).filter(|i| *i > 0), "quantity": u.quantity, "count": u.count });
    let place = |p: &bill::places::Place| {
        use openecraft_analysis::bill::places::At;
        let mut v = json!({ "name": p.title(), "quantity": p.quantity_text(), "follows_from": p.why_counted(), "command": p.command() });
        match p.at {
            At::Enclosure(_) => v["enclosure"] = json!(p.owner),
            At::Plane(..) => (v["enclosure"], v["plane"]) = (json!(p.owner), json!(p.name)),
            At::Item(_, id) => (v["enclosure"], v["id"]) = (json!(p.owner), json!(id)),
            At::Cable(_) => v["cable"] = json!(p.owner),
        }
        v
    };
    let line = |l: &bill::Line| {
        json!({
            "part": l.part, "position": l.position, "same_position": l.same_position, "quantity": l.quantity, "unknown_length": l.unknown_length, "unit": l.unit, "type_number": l.type_number, "manufacturer": l.manufacturer,
            "product_group": l.product_group, "description": l.description, "part_data": l.known, "also_written": l.alike, "others": l.others,
            "devices": l.uses.iter().map(used).collect::<Vec<_>>(),
            "places": l.places.iter().map(place).collect::<Vec<_>>(),
            "components": l.components.iter().map(|(part, n)| json!({ "part": part, "quantity": n })).collect::<Vec<_>>(),
        })
    };
    let groups = bill::nested(prj, &openecraft_core::analysis::Analysis::build(prj), &by);
    let listed = groups
        .iter()
        .map(|g| (g, g.lines.iter().filter(|l| l.matches(text)).map(line).collect::<Vec<_>>()))
        .filter(|(_, lines)| !lines.is_empty())
        .map(|(g, lines)| {
            let mut group = json!({ "group": g.title(), "parts": lines });
            // The groups around it too.
            if g.path.len() > 1 {
                group["path"] = json!(g.path);
            }
            group
        })
        .collect();
    Ok(listed)
}

fn list_parts_without_device(prj: &Project, a: &Args) -> Value {
    use openecraft_analysis::bill;
    let text = a.str("part").unwrap_or_default();
    let lines = bill::groups(prj, &openecraft_core::analysis::Analysis::build(prj), bill::GroupBy::None);
    bill::without_device(prj, &lines)
        .iter()
        .filter(|l| l.matches(text))
        .map(|l| json!({ "part": l.part, "type_number": l.type_number, "manufacturer": l.manufacturer, "product_group": l.product_group, "description": l.description }))
        .collect()
}

fn import_bill_quantities(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let prj = ctx.project();
    let proposal = exchange::propose(prj, &openecraft_core::analysis::Analysis::build(prj), a.req("text").as_bytes())?;
    let applied = a.value("dry_run").and_then(Value::as_bool) == Some(false) && proposal.changes_anything();
    if applied {
        ctx.edit(|prj| {
            exchange::apply(prj, &proposal);
            Ok(())
        })?;
    }
    // Named as `import_into` answers.
    Ok(json!({
        "applied": applied, "changed": proposal.count(Action::Change), "unchanged": proposal.count(Action::Unchanged), "ambiguous": proposal.count(Action::Ambiguous),
        "rows": proposal.rows, "ignored_fields": proposal.ignored,
    }))
}

fn number_bill_of_materials(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    use openecraft_analysis::bill::{groups, GroupBy};
    let prj = ctx.project();
    let restart = a.str("restart").and_then(|key| numbers::RESTARTS.into_iter().find(|r| numbers::restart_key(*r) == key));
    let only_missing = a.flag("only_missing");
    if only_missing && !prj.bill_numbers.is_empty() && restart.is_some_and(|r| r != prj.bill_numbers.restart) {
        return Err(tr("The numbers given begin again elsewhere: leave restart out, or number all parts anew").into());
    }
    let how = numbers::Numbering {
        start: int_in(a, "start", 1, numbers::MAX_NUMBER.into())?.unwrap_or(1) as u32,
        step: int_in(a, "step", 1, numbers::MAX_STEP.into())?.unwrap_or(1) as u32,
        sort: a.str("sort_by").and_then(numbers::SortBy::from_key).unwrap_or_default(),
        restart: restart.unwrap_or_default(),
        only_missing,
    };
    let lines = groups(prj, &openecraft_core::analysis::Analysis::build(prj), GroupBy::None).into_iter().flat_map(|g| g.lines).collect();
    let next = numbers::number(prj, lines, how)?;
    let before = &prj.bill_numbers.numbers;
    let changed = next.numbers.iter().filter(|(part, n)| before.get(*part) != Some(n)).count();
    ctx.edit(|prj| {
        prj.bill_numbers = next;
        Ok(json!({ "changed": changed, "numbers": prj.bill_numbers.numbers }))
    })
}

fn set_bill_position(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let part = a.req("part").trim();
    let number = int_in(a, "number", 1, numbers::MAX_NUMBER.into())?.map(|n| n as u32);
    let prj = ctx.project();
    let known = prj.bill_numbers.numbers.contains_key(part) || prj.parts.iter().any(|p| p.number == part);
    // Wiring material and parts without data are known by the bill only.
    if number.is_some() && !known && !openecraft_analysis::bill::parts(prj, &openecraft_core::analysis::Analysis::build(prj)).iter().any(|p| p == part) {
        return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No part {}", part)));
    }
    ctx.edit(|prj| {
        match number {
            Some(n) => _ = prj.bill_numbers.numbers.insert(part.into(), n),
            None => _ = prj.bill_numbers.numbers.remove(part),
        }
        Ok(json!({ "part": part, "number": number, "same_position": numbers::same_number(prj, part) }))
    })
}

fn set_device_part_quantity(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
    let tag=a.req("tag");let index=int_in(a,"index",1,u32::MAX.into())?.unwrap_or(1) as usize-1;
    let count=int_in(a,"count",0,u32::MAX.into())?.map(|v|v as u32);
    let total=a.value("total").and_then(Value::as_bool);
    let data=prj.devices.get_mut(tag).ok_or_else(||crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No device {}",tag)))?;
    let part=data.parts.get_mut(index).ok_or_else(||crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No part assignment {} on device {}",index+1,tag)))?;
    if count.unwrap_or(part.count)==0 && !total.unwrap_or(part.total) {return Err(tr("Zero quantity requires total counting mode").into());}
    if let Some(count)=count {part.count=count;}
    if let Some(total)=total {part.total=total;}
    Ok(json!({"tag":tag,"index":index+1,"part":part}))
    })
}

/// The row `id` of the parts of device `tag`, by its position.
fn part_row(prj: &Project, tag: &str, id: u64) -> Result<usize, String> {
    let data = prj.devices.get(tag).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No device {}", tag)))?;
    data.parts.iter().position(|r| r.id == id).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No part reference {} on device {}", id, tag)))
}

fn remove_device_part(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let tag = a.req("tag");
        let id = int_in(a, "id", 1, i64::MAX)?.unwrap_or_default() as u64;
        part_row(prj, tag, id)?;
        let removed = openecraft_core::model::part_refs::remove(&mut prj.devices.get_mut(tag).expect("checked").parts, id);
        Ok(json!({ "tag": tag, "removed": removed }))
    })
}

fn replace_device_part(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let (tag, number) = (a.req("tag"), a.req("part").trim());
        let id = int_in(a, "id", 1, i64::MAX)?.unwrap_or_default() as u64;
        let at = part_row(prj, tag, id)?;
        let db = accessory_db();
        let accessory = parts::find_part(prj, Some(&db), number).map(|p| p.accessory).ok_or_else(|| unknown_part(Some(prj), number, None))?;
        let row = &prj.devices[tag].parts[at];
        if accessory != (row.role == parts::PartRole::Accessory) {
            return Err(tr_fmt!("{} cannot take the place of {}: one is an accessory, the other is not", number, row.number));
        }
        let total = row.total;
        // The same replacement as `replace_part`: bound functions follow, a row of the part there already takes the quantity.
        let required = parts::adds_required_accessories(prj);
        parts::replace_row(prj, &db, tag, id, number, required)?;
        let rows = &prj.devices[tag].parts;
        let row = rows.iter().find(|r| r.id == id).or_else(|| rows.iter().find(|r| r.number == number && r.total == total));
        Ok(json!({ "tag": tag, "part": row }))
    })
}

fn brief(p: &parts::Part) -> Value {
    let mut v = json!({ "number": p.number, "description": p.description, "mount": p.accessory_mount.key() });
    if p.is_accessory_list() {
        v["list"] = p.accessory_list.key().into();
        v["parts"] = positions(p);
    }
    v
}

/// The accessories of a list with their quantities.
fn positions(list: &parts::Part) -> Value {
    parts::accessory::list_positions(list).map(|(n, count)| json!({ "part": n, "count": count })).collect()
}

/// The accessories still to choose for device `tag`: the optional ones and those of a required list to choose from.
pub(super) fn offered(prj: &Project, db: &PartsDb, tag: &str) -> Vec<Value> {
    let required = |main: &str, n: &String| parts::find_part(prj, Some(db), main).is_some_and(|m| m.required_accessories.contains(n));
    parts::accessory_choices(prj, Some(db), tag).into_iter().map(|(p, main)| json!({ "required": required(&main, &p.number), "fits": main, "accessory": brief(&p) })).collect()
}

/// The numbers of the accessories device `tag` has besides the rows `had`.
pub(super) fn accessories_added(prj: &Project, tag: &str, had: &[u64]) -> Vec<String> {
    let rows = prj.devices.get(tag).map(|d| d.parts.as_slice()).unwrap_or_default();
    rows.iter().filter(|r| r.role == parts::PartRole::Accessory && !had.contains(&r.id)).map(|r| r.number.clone()).collect()
}

pub(super) fn row_ids(prj: &Project, tag: &str) -> Vec<u64> {
    prj.devices.get(tag).map(|d| d.parts.iter().map(|r| r.id).collect()).unwrap_or_default()
}

fn list_accessory_lists(prj: &Project, _: &Args) -> Result<Value, String> {
    let users = |key: &String| prj.parts.iter().filter(|p| p.accessories.contains(key)).map(|p| p.number.as_str()).collect::<Vec<_>>();
    Ok(prj.parts.iter().filter(|p| p.is_accessory_list()).map(|l| json!({ "list": l.number, "name": l.description, "complete": l.accessory_list == parts::AccessoryList::Complete, "parts": positions(l), "used_by": users(&l.number) })).collect())
}

fn set_accessory_list(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let malformed = || tr("The parts of an accessory list are part numbers or objects with part and count").to_string();
    let position = |v: &Value| -> Result<parts::Component, String> {
        let number = v.as_str().or_else(|| v["part"].as_str()).map(str::trim).filter(|n| !n.is_empty()).ok_or_else(malformed)?;
        let count = match v.get("count") {
            None => 1,
            Some(c) => c.as_u64().filter(|c| (1..=9999).contains(c)).ok_or_else(malformed)?,
        };
        Ok(parts::Component { number: number.to_string(), quantity: count as f32 })
    };
    let given = a.value("parts").map(|v| v.as_array().ok_or_else(malformed)?.iter().map(position).collect::<Result<Vec<_>, String>>()).transpose()?;
    let edit = parts::ListEdit { name: a.str("name").map(String::from), parts: given, complete: a.value("complete").and_then(Value::as_bool) };
    ctx.edit(|prj| {
        let key = parts::set_accessory_list(prj, &accessory_db(), a.str("list").map(str::trim).filter(|k| !k.is_empty()), edit)?;
        let list = prj.parts.iter().find(|p| p.number == key).ok_or_else(|| tr_fmt!("No accessory list {}", key))?;
        Ok(json!({ "list": key, "name": list.description, "complete": list.accessory_list == parts::AccessoryList::Complete, "parts": positions(list) }))
    })
}

fn set_part_accessory(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let (part, accessory) = (a.req("part").trim(), a.req("accessory").trim());
    ctx.edit(|prj| {
        parts::set_part_accessory(prj, &accessory_db(), part, accessory, a.value("required").and_then(Value::as_bool))?;
        Ok(part_accessories(prj, part))
    })
}

fn remove_part_accessory(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let (part, accessory) = (a.req("part").trim(), a.req("accessory").trim());
    ctx.edit(|prj| {
        parts::remove_part_accessory(prj, part, accessory)?;
        Ok(part_accessories(prj, part))
    })
}

fn part_accessories(prj: &Project, number: &str) -> Value {
    let part = prj.parts.iter().find(|p| p.number == number);
    json!({ "part": number, "accessories": part.map(|p| &p.accessories), "required": part.map(|p| &p.required_accessories) })
}

fn list_accessories(prj: &Project, a: &Args) -> Result<Value, String> {
    let db = accessory_db();
    if let Some(tag) = a.str("tag").filter(|t| !t.trim().is_empty()) {
        if !prj.devices.contains_key(tag) {
            return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No device {}", tag)));
        }
        return Ok(json!({ "tag": tag, "accessories": offered(prj, &db, tag) }));
    }
    let number = a.str("part").filter(|n| !n.trim().is_empty()).ok_or_else(|| tr("Give a device tag or a part number").to_string())?;
    let pool: Vec<parts::Part> = prj.parts.iter().cloned().chain(db.into_parts().into_iter().filter(|p| !prj.parts.iter().any(|q| q.number == p.number))).collect();
    let part = pool.iter().find(|p| p.number == number).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown part: {}", number)))?;
    let accessories: Vec<Value> = parts::accessory::accessories_of(&pool, part).into_iter().map(brief).collect();
    let fits: Vec<Value> = parts::accessory::mains_of(&pool, part).into_iter().map(|p| json!({ "number": p.number, "description": p.description })).collect();
    Ok(json!({ "part": number, "accessory": part.accessory, "mount": part.accessory_mount.key(), "accessories": accessories, "fits": fits }))
}

fn add_accessory(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
    let (tag, number) = (a.req("tag").trim(), a.req("part").trim());
    let count = int_in(a, "count", 1, 999)?.unwrap_or(1) as u32;
    let main = parts::add_accessory(prj, &accessory_db(), tag, number, count)?;
    let assigned: Vec<Value> = prj.devices[tag].parts.iter().map(|r| json!({ "number": r.number, "count": r.count })).collect();
    Ok(json!({ "tag": tag, "accessory": number, "fits": main, "parts": assigned }))
    })
}

fn add_accessories(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
    let tag = a.req("tag").trim();
    // A device that is only in the device list has parts too, and the check `required_accessories` names it.
    if !prj.devices.contains_key(tag) {
        check_tag(prj, tag)?;
    }
    let added = parts::add_required_accessories(prj, &accessory_db(), tag, None);
    Ok(json!({ "tag": tag, "added": added }))
    })
}

fn select_variants(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let tags = match a.str("tag").map(str::trim) {
            Some(tag) => {
                check_device(prj, tag)?;
                vec![tag.to_string()]
            }
            None => prj.devices.keys().cloned().collect(),
        };
        let required = !openecraft_core::settings::get_bool(prj, openecraft_core::settings::SKIP_REQUIRED_ACCESSORIES);
        let done = openecraft_core::variant_rules::select_variants(prj, &accessory_db(), &tags, required);
        let changed: Vec<Value> = done.changed.iter().map(|(tag, old, new)| json!({ "tag": tag, "old": old, "part": new })).collect();
        Ok(json!({ "changed": changed, "problems": done.problems }))
    })
}

fn set_part_data(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let number = a.req("part").trim();
    let language = a.str("language").map(|l| openecraft_core::translation::normalize_code(l).ok_or_else(|| tr_fmt!("Not a language code: {}", l))).transpose()?;
    let price = num_in(a, "price", 0.0, 1e7)?;
    let unit = int_in(a, "price_unit", 1, 100_000)?;
    ctx.edit(|prj| {
        if !prj.parts.iter().any(|p| p.number == number) {
            return Err(unknown_part(Some(prj), number, None));
        }
        let p = parts::part_to_edit(prj, number).expect("checked above");
        for (text, own, by_language) in [(a.str("description"), &mut p.description, &mut p.descriptions), (a.str("note"), &mut p.note, &mut p.notes)] {
            match (text.map(str::trim), &language) {
                (Some(""), Some(l)) => _ = by_language.remove(l),
                (Some(t), Some(l)) => _ = by_language.insert(l.clone(), t.to_string()),
                (Some(t), None) => *own = t.to_string(),
                (None, _) => {}
            }
        }
        let currency = a.str("currency").map(|c| c.trim().to_uppercase()).filter(|c| !c.is_empty()).unwrap_or_else(|| p.currency.clone());
        if let Some(price) = price {
            p.set_price_in(&currency, price);
        }
        if let Some(unit) = unit {
            if !p.set_price_unit_in(&currency, unit as u32) {
                return Err(tr_fmt!("{} has no price in {}", number, currency));
            }
        }
        if let Some(rule) = a.str("variant_rule").map(str::trim) {
            if p.variant_of.is_empty() {
                return Err(tr_fmt!("{} is no variant of another part", number));
            }
            openecraft_core::block_format::check_syntax(rule).or_else(|e| if rule.is_empty() { Ok(()) } else { Err(e) })?;
            p.variant_rule = rule.to_string();
        }
        Ok(json!({
            "part": number, "description": p.description, "descriptions": p.descriptions, "note": p.note, "notes": p.notes,
            "currency": p.currency, "price": p.price, "price_unit": p.price_unit, "prices": p.prices, "variant_rule": p.variant_rule,
        }))
    })
}

/// The texts of the list `name`, trimmed, each once.
fn texts_of(a: &Args, name: &str) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for v in a.value(name).and_then(Value::as_array).into_iter().flatten() {
        let text = v.as_str().map(str::trim).filter(|t| !t.is_empty()).ok_or_else(|| tr_fmt!("{}: a list of texts is needed", name))?;
        if !out.iter().any(|t| t == text) {
            out.push(text.to_string());
        }
    }
    Ok(out)
}

/// Part `number` of the project, else of the built-in catalog, with the fields of its bases.
fn whole_part(prj: &Project, number: &str) -> Result<parts::Part, String> {
    let part = parts::find_part(prj, Some(&accessory_db()), number).map(std::borrow::Cow::into_owned).ok_or_else(|| unknown_part(Some(prj), number, None))?;
    parts::refuse_list(&part)?;
    Ok(part)
}

fn paste_part_data(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    use openecraft_core::parts::areas::Area;
    let from = whole_part(ctx.project(), a.req("from").trim())?;
    let areas = texts_of(a, "areas")?.iter().map(|code| {
        Area::from_code(code).ok_or_else(|| tr_fmt!("Unknown area: {}; there are {}", code, Area::ALL.iter().map(|a| a.code()).collect::<Vec<_>>().join(", ")))
    }).collect::<Result<Vec<Area>, String>>()?;
    let targets = texts_of(a, "parts")?;
    if areas.is_empty() || targets.is_empty() {
        return Err(tr("Give at least one part and one area").into());
    }
    if targets.contains(&from.number) {
        return Err(tr_fmt!("{} is the source itself", from.number));
    }
    ctx.edit(|prj| {
        let mut changed = Vec::new();
        for number in &targets {
            let part = prj.parts.iter().find(|p| p.number == *number).ok_or_else(|| unknown_part(Some(prj), number, None))?;
            parts::refuse_list(part)?;
            let done = parts::paste_areas(prj, &from, number, &areas);
            if !done.is_empty() {
                changed.push(json!({ "part": number, "areas": done.iter().map(|a| a.code()).collect::<Vec<_>>() }));
            }
        }
        Ok(json!({ "from": from.number, "changed": changed }))
    })
}

fn compare_parts(prj: &Project, a: &Args) -> Result<Value, String> {
    let numbers = texts_of(a, "parts")?;
    if !(2..=10).contains(&numbers.len()) {
        return Err(tr("Give 2 to 10 different parts").into());
    }
    let found = numbers.iter().map(|n| whole_part(prj, n)).collect::<Result<Vec<_>, _>>()?;
    let rows: Vec<Value> = parts::areas::compare(&found.iter().collect::<Vec<_>>()).into_iter().filter(|r| r.differs || !a.flag("differences")).map(|r| {
        let mut row = json!({ "field": r.field, "area": r.area.map(|a| a.code()), "values": r.values, "differs": r.differs });
        if !r.key.is_empty() {
            row["key"] = r.key.into();
        }
        row
    }).collect();
    Ok(json!({ "parts": numbers, "rows": rows }))
}

fn set_part_mounting(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    use openecraft_core::panel::{part_points, PanelItem};
    let number = a.req("part").trim();
    ctx.edit(|prj| {
        let resolved = |prj: &Project| parts::project_part(prj, number).map(|p| p.into_owned()).ok_or_else(|| unknown_part(Some(prj), number, None));
        if let Some(points) = a.str("points") {
            // A variant takes its mounting data as a whole from its base: with other points it has its own.
            let mut data = resolved(prj)?.mounting_data;
            if !data.set("Mounting points", points) {
                return Err(tr_fmt!("Mounting points that cannot be read or have the same name: {}", points));
            }
            prj.parts.iter_mut().find(|p| p.number == number).expect("found above").mounting_data = data;
        }
        let p = resolved(prj)?;
        // The keys as an item of the part has them.
        let item = PanelItem { part: number.into(), w: p.width, h: p.height, d: p.depth, ..Default::default() };
        let keys = |role| part_points::of(&item, std::slice::from_ref(&p), role).into_iter().map(|m| json!({ "key": m.key, "at": m.at })).collect::<Vec<_>>();
        Ok(json!({
            "part": number, "points": p.mounting_data.get("Mounting points").unwrap_or_default(),
            "handles": keys(part_points::PointRole::Handle), "receivers": keys(part_points::PointRole::Receiver),
        }))
    })
}

fn set_part_macro(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    use openecraft_core::macros::{Macro, MacroExt, MacroLibrary, MacroRepresentation, PANEL_2D};
    let number = a.req("part").trim();
    let given = |name: &str| a.str(name).map(str::trim).filter(|t| !t.is_empty());
    ctx.edit(|prj| {
        let mut m = match given("macro") {
            Some(text) => {
                let lib = MacroLibrary::from_json(text)?;
                let name = lib.pick(None, "")?.name;
                // With its variants, which `pick` leaves out.
                lib.get(&name).cloned()
            }
            None => None,
        };
        if let Some(name) = given("panel_macro") {
            let panel = prj.resolved_items("macro", |s| s.macros).into_iter().find(|m| m.name == name).cloned();
            let panel = panel.ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No macro named {}", name)))?;
            m.get_or_insert_with(Macro::default).set_representation(MacroRepresentation { kind: PANEL_2D.into(), panel: Some(panel), ..Default::default() })?;
        }
        if let Some(m) = &mut m {
            // The parts of the 3D macro come with it into other projects.
            let items: BTreeSet<String> = m.panel(&Default::default()).into_iter().flat_map(|p| p.items).map(|i| i.part).collect();
            let missing = prj.parts.iter().filter(|p| items.contains(&p.number) && !m.clip.parts.iter().any(|q| q.number == p.number)).cloned().collect::<Vec<_>>();
            m.clip.parts.extend(missing);
        }
        let p = prj.parts.iter_mut().find(|p| p.number == number);
        let Some(p) = p else { return Err(unknown_part(Some(prj), number, None)) };
        openecraft_core::part_macros::set(p, m)?;
        // Without one of its own a variant has that of its base.
        let m = parts::project_part(prj, number).and_then(|p| openecraft_core::part_macros::of_part(&p));
        let items = m.as_ref().and_then(|m| m.panel(&Default::default())).map_or(0, |p| p.items.len());
        Ok(json!({ "part": number, "macro": m.as_ref().map(|m| &m.name), "symbols": m.as_ref().map_or(0, |m| m.clip.symbols.len()), "panel_items": items }))
    })
}

fn list_part_functions(prj: &Project, a: &Args) -> Result<Value, String> {
    let number = a.req("part").trim();
    let part = parts::project_part(prj, number).ok_or_else(|| unknown_part(Some(prj), number, None))?;
    let functions: Vec<Value> = part.functions.iter().zip(1..).map(|(f, n)| json!({ "function": n, "kind": f.kind, "pins": f.pins, "description": f.description, "symbol": f.symbol, "default": f.default, "sizes": f.sizes })).collect();
    Ok(json!({ "part": number, "functions": functions, "symbols": parts::symbol_copies::list(&part) }))
}

const CLASH: &str = tr_const!("Where the project has another drawing under the key of a copy in the part: rename (the copy comes under a new key), keep (the project's symbol is placed) or replace (the project's symbol becomes the copy everywhere)");

fn clash(a: &Args) -> Result<Option<parts::symbol_copies::Clash>, String> {
    let read = |text: &str| serde_json::from_value(json!(text)).map_err(|_| tr_fmt!("{} takes one of {}, not {}", "clash", "rename, keep, replace", text));
    a.str("clash").map(str::trim).filter(|t| !t.is_empty()).map(read).transpose()
}

fn copy_part_symbols(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let number = a.req("part").trim();
    ctx.edit(|prj| {
        let at = prj.parts.iter().position(|p| p.number == number).ok_or_else(|| unknown_part(Some(prj), number, None))?;
        let mut part = prj.parts[at].clone();
        parts::copy_symbols(prj, &mut part, a.str("date").unwrap_or_default().trim());
        if prj.parts[at] != part {
            prj.parts[at] = part;
        }
        list_part_functions(prj, a)
    })
}

fn use_part_symbols(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let number = a.req("part").trim();
    let answer = clash(a)?.unwrap_or(parts::symbol_copies::Clash::Rename);
    ctx.edit(|prj| {
        if !prj.parts.iter().any(|p| p.number == number) {
            return Err(unknown_part(Some(prj), number, None));
        }
        parts::use_symbols(prj, number, answer)?;
        list_part_functions(prj, a)
    })
}

fn set_part_function(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let number = a.req("part").trim();
    ctx.edit(|prj| {
        // With what it inherits; its own record takes the functions as a whole.
        let mut part = parts::project_part(prj, number).ok_or_else(|| unknown_part(Some(prj), number, None))?.into_owned();
        let n = a.int("function").unwrap_or_default();
        let at = usize::try_from(n).ok().and_then(|n| n.checked_sub(1)).filter(|at| *at < part.functions.len());
        let at = at.ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Part {} has no function {}", number, n)))?;
        if let Some(symbol) = a.str("symbol").map(str::trim) {
            part.functions[at].symbol = symbol.into();
            if !symbol.is_empty() {
                parts::check_function_symbol(prj, &part, &part.functions[at]).map_err(|e| super::drawing::symbol_refused(&part, symbol, e))?;
            }
        }
        if let Some(sizes) = a.str("sizes") {
            part.functions[at].sizes = sizes.trim().into();
        }
        match a.value("default").and_then(Value::as_bool) {
            Some(true) => part.set_default_function(Some(at)),
            Some(false) => part.functions[at].default = false,
            None => {}
        }
        let own = prj.parts.iter_mut().find(|p| p.number == number).expect("found above");
        if own.functions != part.functions {
            own.functions = part.functions;
        }
        list_part_functions(prj, a)
    })
}

fn list_part_variants(prj: &Project, a: &Args) -> Result<Value, String> {
    let number = a.req("part").trim();
    let part = parts::project_part(prj, number).ok_or_else(|| unknown_part(Some(prj), number, None))?;
    Ok(json!({ "part": number, "variants": openecraft_core::parts::eplan_variants::list(&part) }))
}

/// Changes the symbol variants of a part of the project with `change`, a rule of `openecraft_parts::eplan_variants`
/// the part editor uses too.
fn change_part_variants(ctx: &mut Ctx, a: &Args, change: fn(&mut parts::Part, &str) -> bool) -> Result<Value, String> {
    let (number, variant) = (a.req("part").trim(), a.req("variant").trim());
    ctx.edit(|prj| {
        // With what it inherits; its own record takes the choices only (the default takes the mark of a function away).
        let mut part = parts::project_part(prj, number).ok_or_else(|| unknown_part(Some(prj), number, None))?.into_owned();
        let functions = part.functions.clone();
        if !change(&mut part, variant) {
            return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Part {} has no symbol variant {} that can be used", number, variant)));
        }
        let own = prj.parts.iter_mut().find(|p| p.number == number).expect("found above");
        own.eplan_choices = part.eplan_choices;
        if part.functions != functions {
            own.functions = part.functions;
        }
        own.drop_removed_eplan_variants();
        list_part_variants(prj, a)
    })
}

fn select_part(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
    let (tag, number) = (a.req("tag").trim(), a.req("part").trim());
    check_tag(prj, tag)?;
    let db = accessory_db();
    if parts::find_part(prj, Some(&db), number).is_none() {
        return Err(unknown_part(Some(prj), number, None));
    }
    let required = parts::adds_required_accessories(prj);
    let had = row_ids(prj, tag);
    // The variant whose rule holds in place of the part asked for.
    let number = &openecraft_core::variant_rules::by_rule(prj, Some(&db), tag, number)?;
    let parts::Selection { pairing, replaced } = parts::select_part(prj, &db, tag, number, required)?;
    // The required accessories the selection added (roadmap 2.22).
    let accessories = accessories_added(prj, tag, &had);
    // The channels of a PLC card share the card's id: they carry their channel index.
    let function = |f: &parts::PlacedFn| {
        let mut v = json!({ "id": f.id });
        if let Some(c) = f.channel {
            v["channel"] = json!(c);
        }
        v
    };
    let pairs: Vec<Value> = pairing.pairs.iter().map(|(f, t)| {
        let mut v = function(f);
        v["template"] = json!(t);
        v
    }).collect();
    let unpaired: Vec<Value> = pairing.unpaired.iter().map(function).collect();
    // Designations the function had of its own and the template replaced.
    let replaced: Vec<Value> = replaced.iter().map(|(id, was)| json!({ "id": id, "was": was })).collect();
    Ok(json!({ "tag": tag, "part": number, "paired": pairs, "open": pairing.open, "unpaired": unpaired, "replaced": replaced, "accessories": accessories, "offered_accessories": offered(prj, &db, tag) }))
    })
}

/// A device with functions or with parts (roadmap 2.22: templates can be open before a function is placed).
fn check_device(prj: &Project, tag: &str) -> Result<(), String> {
    if prj.devices.contains_key(tag) { Ok(()) } else { check_tag(prj, tag) }
}

fn open_json(open: &[(u32, parts::FunctionTemplate)]) -> Value {
    let template = |n: &u32, t: &parts::FunctionTemplate| {
        let mut v = json!({ "template": n, "kind": t.kind, "pins": t.pins });
        // The channel the template stands for ("Channel A"): the function text of a function placed from it.
        if !t.description.trim().is_empty() {
            v["description"] = json!(t.description.trim());
        }
        if !t.symbol.is_empty() {
            v["symbol"] = json!(t.symbol);
        }
        v
    };
    Value::Array(open.iter().map(|(n, t)| template(n, t)).collect())
}

fn open_templates(prj: &Project, a: &Args) -> Result<Value, String> {
    let tag = a.req("tag").trim();
    check_device(prj, tag)?;
    Ok(open_json(&parts::open_templates(prj, Some(&accessory_db()), tag)))
}

fn unpaired_functions(prj: &Project, a: &Args) -> Result<Value, String> {
    let tag = a.req("tag").trim();
    check_device(prj, tag)?;
    let function = |f: &parts::PlacedFn| match f.channel {
        Some(c) => json!({ "id": f.id, "channel": c }),
        None => json!({ "id": f.id }),
    };
    Ok(Value::Array(parts::unpaired_functions(prj, Some(&accessory_db()), tag).iter().map(function).collect()))
}

fn place_open_template(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let tag = a.req("tag").trim();
    check_device(prj, tag)?;
    let db = accessory_db();
    let open = parts::open_templates(prj, Some(&db), tag);
    let (n, t) = match a.int("template") {
        Some(n) => open.iter().find(|(i, _)| i64::from(*i) == n).ok_or_else(|| tr_fmt!("Template {} of {} is not open", n, tag))?,
        None => open.first().ok_or_else(|| tr_fmt!("{} has no open function template", tag))?,
    };
    let (n, channel) = (*n, t.description.trim().to_string());
    // Terminals, plug pins and PLC points have their own numbering (strips, plugs, PLC cards).
    if matches!(t.kind, parts::FnKind::Terminal | parts::FnKind::PlugPin | parts::FnKind::PlcInput | parts::FnKind::PlcOutput | parts::FnKind::PlcAnalogInput | parts::FnKind::PlcAnalogOutput) {
        return Err(tr_fmt!("{} functions are placed with their strip, plug or card", tr(t.kind.title())));
    }
    let (symbol, pins) = openecraft_core::unplaced::template_symbol(prj, t).ok_or_else(|| tr_fmt!("No symbol draws a {} function with {} connection points", tr(t.kind.title()), t.pin_list().len()))?;
    let mut args = serde_json::Map::new();
    for (k, v) in [("page", json!(a.req("page"))), ("symbol", json!(symbol)), ("x", json!(a.num("x").unwrap_or_default())), ("y", json!(a.num("y").unwrap_or_default())), ("tag", json!(tag)), ("pins", json!(pins.join(","))), ("function_text", json!(channel))] {
        args.insert(k.into(), v);
    }
    let mut out = super::drawing::place_symbol(prj, &Args(&args))?;
    // A short tag takes the structure of the page: there it may name another device.
    if let Some(placed) = out["tag"].as_str().filter(|t| *t != tag) {
        return Err(tr_fmt!("{} would be {} on page {}: place the function on a page of its structure", tag, placed, a.req("page")));
    }
    let id = out["id"].as_u64().ok_or("placed symbol without id")?;
    if let Some(s) = prj.pages.iter_mut().filter(|pg| pg.symbols.iter().any(|s| s.id == id)).flat_map(|pg| pg.symbols.iter_mut()).find(|s| s.id == id) {
        s.template = n;
    }
    out["template"] = json!(n);
    out["open"] = open_json(&parts::open_templates(prj, Some(&db), tag));
    Ok(out)
}

fn save_project_part(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let mut part: parts::Part = serde_json::from_value(a.value("part").cloned().unwrap_or_default()).map_err(|e| tr_fmt!("Not a valid part: {}", e))?;
    part.number = part.number.trim().to_string();
    if part.number.is_empty() {
        return Err(tr("The part number must not be empty").to_string());
    }
    let number = part.number.clone();
    parts::take_symbols(prj, &mut part, clash(a)?)?;
    let replaced = match prj.parts.iter_mut().find(|p| p.number == number) {
        Some(own) => {
            *own = part;
            true
        }
        None => {
            prj.parts.push(part);
            openecraft_core::model::unreadable::unknown::carry_to_copy(prj, &number);
            false
        }
    };
    Ok(json!({ "saved": number, "replaced": replaced }))
}

fn copy_project_part(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let number = a.req("part").trim();
    let source = prj.parts.iter().find(|p| p.number == number).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Part {} is not in the project", number)))?;
    parts::refuse_list(source)?;
    let to = match a.str("to").map(str::trim).filter(|t| !t.is_empty()) {
        Some(to) if prj.parts.iter().any(|p| p.number == to) => return Err(tr_fmt!("The project has a part {} already", to)),
        Some(to) => to.to_string(),
        None => parts::unique_number(&prj.parts, &format!("{number}_COPY")),
    };
    let of_part: Vec<String> = prj.parts.iter().filter(|p| p.variant_of == number).map(|p| p.number.clone()).collect();
    let variants = if a.flag("all_variants") { of_part.clone() } else { texts_of(a, "variants")? };
    if let Some(other) = variants.iter().find(|v| !of_part.contains(v)) {
        return Err(tr_fmt!("{} is no variant of {}", other, number));
    }
    let made = parts::copy_part(prj, number, &to, &variants).ok_or_else(|| unknown_part(Some(prj), number, None))?;
    Ok(json!({ "copied": number, "to": to, "variants": made[1..] }))
}

fn delete_project_part(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let number = a.req("part").trim();
    if !prj.parts.iter().any(|p| p.number == number) {
        return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Part {} is not in the project", number)));
    }
    if !parts::unused_and_shown(prj).0.iter().any(|n| n == number) {
        return Err(tr_fmt!("Part {} is still used in the project or shown by one of its revisions", number));
    }
    prj.parts.retain(|p| p.number != number);
    Ok(json!({ "deleted": number }))
}

fn place_open_functions(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let tag = a.req("tag").trim();
    check_device(prj, tag)?;
    let start = [num_in(a, "x", -1e6, 1e6)?.unwrap_or_default(), num_in(a, "y", -1e6, 1e6)?.unwrap_or_default()];
    let step = [num_in(a, "dx", -1e4, 1e4)?.unwrap_or(24.0), num_in(a, "dy", -1e4, 1e4)?.unwrap_or_default()];
    if step == [0.0, 0.0] {
        return Err(tr("dx and dy are both 0: the functions would lie on each other").into());
    }
    let db = accessory_db();
    // The functions kept with their data, then those of the parts; the numbers of the templates stay while they are
    // filled one after the other.
    let kept: Vec<u64> = prj.unplaced_functions().filter(|s| s.tag == tag).map(|s| s.id).collect();
    let templates: Vec<u32> = openecraft_core::unplaced::open_function_templates(prj, Some(&db), tag).into_iter().map(|(n, _)| n).collect();
    if kept.is_empty() && templates.is_empty() {
        return Err(tr_fmt!("{} has no open function template", tag));
    }
    let mut placed = Vec::new();
    for (i, (kept, template)) in kept.into_iter().map(|id| (Some(id), None)).chain(templates.into_iter().map(|n| (None, Some(n)))).enumerate() {
        let at = |axis: usize| start[axis] + step[axis] * i as f32;
        let mut args = json!({ "tag": tag, "page": a.req("page"), "x": at(0), "y": at(1) });
        args[if kept.is_some() { "id" } else { "template" }] = json!(kept.or(template.map(u64::from)));
        let place = if kept.is_some() { super::drawing::place_unplaced_function } else { place_open_template };
        let mut out = place(prj, &Args(args.as_object().expect("an object")))?;
        out.as_object_mut().expect("an object").remove("open");
        placed.push(out);
    }
    Ok(json!({ "tag": tag, "placed": placed, "open": open_json(&parts::open_templates(prj, Some(&db), tag)) }))
}

fn replace_part(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
    let (tag, old, number) = (a.req("tag").trim(), a.req("old").trim(), a.req("part").trim());
    check_tag(prj, tag)?;
    let db = accessory_db();
    if parts::find_part(prj, Some(&db), number).is_none() {
        return Err(unknown_part(Some(prj), number, None));
    }
    let required = parts::adds_required_accessories(prj);
    parts::replace_part(prj, &db, tag, old, number, required)?;
    let assigned: Vec<Value> = prj.devices[tag].parts.iter().map(|r| json!({ "number": r.number, "count": r.count })).collect();
    Ok(json!({ "tag": tag, "old": old, "part": number, "parts": assigned }))
    })
}

fn list_unplaced(prj: &Project, _: &Args) -> Result<Value, String> {
    let item = |kind: &str, u: openecraft_core::unplaced::Unplaced| json!({ "kind": kind, "tag": u.tag, "symbol": u.symbol, "label": u.label, "pins": u.pins, "title": u.title });
    let mut v: Vec<Value> = openecraft_core::unplaced::plc_channels(prj).into_iter().map(|u| item("plc_channel", u)).collect();
    v.extend(openecraft_core::unplaced::stored(prj).into_iter().map(|u| {
        let id = u.id;
        let mut v = item("stored", u);
        v["id"] = json!(id);
        v
    }));
    v.extend(openecraft_core::unplaced::device_functions(prj, None).into_iter().map(|u| item("function", u)));
    v.extend(openecraft_core::unplaced::plug_pins(prj).into_iter().map(|u| item("function", u)));
    v.extend(openecraft_core::unplaced::potentials(prj).into_iter().map(|u| item("potential", u)));
    Ok(Value::Array(v))
}

fn create_devices(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    use openecraft_core::unplaced;
    let text = |key: &str| a.str(key).unwrap_or_default().trim().to_string();
    let (tag, part, structure) = (text("tag"), text("part"), text("structure"));
    if !tag.is_empty() && !structure.is_empty() {
        return Err(tr("Give tag or structure, not both: a tag names its structure itself").into());
    }
    let count = int_in(a, "count", 1, unplaced::MAX_NEW.into())?.unwrap_or(1) as u32;
    let db = accessory_db();
    ctx.edit(|prj| {
        if !part.is_empty() && parts::find_part(prj, Some(&db), &part).is_none() {
            return Err(unknown_part(Some(prj), &part, None));
        }
        let tag = if tag.is_empty() { unplaced::next_tag(prj, Some(&db), &structure, &part) } else { tag };
        let required = !openecraft_core::settings::get_bool(prj, openecraft_core::settings::SKIP_REQUIRED_ACCESSORIES);
        let new = unplaced::NewDevices { first: tag, count, description: text("description"), part };
        Ok(json!({ "created": unplaced::create_devices(prj, &db, &new, required)? }))
    })
}

/// The devices only their record is left of, planned or forgotten: no symbol (also of an inactive
/// option), item, enclosure, strip, plug, PLC card or station, cable, harness, place of the plant layout
/// or fluid group has the tag, and it is no material of the project.
fn list_unplaced_devices(prj: &Project, _: &Args) -> Result<Value, String> {
    let mut used: BTreeSet<&str> = prj.pages.iter().flat_map(|page| &page.symbols).map(|s| s.tag.as_str()).collect();
    used.extend(prj.switched_off().flat_map(|item| item.symbols()).map(|s| s.tag.as_str()));
    used.extend(prj.layout.enclosures.iter().flat_map(|e| e.items.iter().map(|i| i.tag.as_str()).chain([e.device_tag.as_str()])));
    used.extend(prj.strips.keys().chain(prj.plugs.keys()).chain(prj.plc_cards.keys()).map(String::as_str));
    used.extend(prj.plc.stations.iter().map(|s| &*s.tag).chain(prj.fluid.groups.iter().map(|g| &*g.tag)));
    used.extend(prj.field.places.iter().map(|p| p.tag.as_str()));
    used.extend(prj.cables.iter().map(|c| c.tag.as_str()).chain(prj.harnesses.iter().map(|h| h.tag.as_str())));
    let mut left: Vec<_> = prj.devices.iter().filter(|(tag, d)| !used.contains(tag.as_str()) && !parts::is_material_device(prj, tag, d)).collect();
    left.sort_by(|a, b| openecraft_core::model::natural_cmp(a.0, b.0));
    let row = |(tag, d): (&String, &openecraft_core::model::DeviceData)| {
        json!({ "tag": tag, "description": d.description, "parts": d.parts.iter().map(|r| json!({ "id": r.id, "number": r.number, "count": r.count })).collect::<Vec<_>>() })
    };
    Ok(left.into_iter().map(row).collect())
}

/// Page indices of a comma separated list of page names.
pub(crate) fn page_list(prj: &Project, list: Option<&str>) -> Result<Vec<usize>, String> {
    list.unwrap_or_default().split(',').map(str::trim).filter(|s| !s.is_empty()).map(|name| page_index(prj, name)).collect()
}

/// Takes the devices and the tags given for single devices into `opts`, with the tags the letter codes `retagged` gave them.
fn single_devices(prj: &Project, a: &Args, retagged: &[(String, String)], opts: &mut DeviceNumbering) -> Result<(), String> {
    let device = |tag: &str| {
        let now = retagged.iter().find(|(old, _)| old == tag).map_or(tag, |(_, new)| new.as_str());
        check_tag(prj, now).map(|()| now.to_string())
    };
    opts.devices = a.str("devices").unwrap_or_default().split(',').map(str::trim).filter(|t| !t.is_empty()).map(device).collect::<Result<_, _>>()?;
    for (tag, new) in a.value("tags").and_then(Value::as_object).into_iter().flatten() {
        opts.tags.insert(device(tag.trim())?, new.as_str().unwrap_or_default().into());
    }
    let plan = if opts.tags.is_empty() { Vec::new() } else { numbering::device_plan(prj, opts) };
    match opts.tags.keys().find(|t| !plan.iter().any(|d| d.old == **t)) {
        Some(tag) => Err(tr_fmt!("Device {} is not numbered: it is on a released page or not among the devices to number", tag)),
        None => Ok(()),
    }
}

fn renumber_devices(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
    let defaults = DeviceNumbering::default();
    let own = &prj.device_tags;
    let format = a.str("format").map(str::trim).filter(|f| !f.is_empty()).map(str::to_string)
        .unwrap_or_else(|| if own.by_format { own.format.clone() } else { defaults.format.clone() });
    TagFormat::parse(&format)?;
    let structure = a.str("structure").unwrap_or_default().trim().to_string();
    Dt::filter(&structure)?;
    let mut opts = DeviceNumbering {
        format,
        start: int_in(a, "start", 0, u32::MAX.into())?.map_or(defaults.start, |v| v as u32),
        step: int_in(a, "step", 1, u32::MAX.into())?.map_or(defaults.step, |v| v as u32),
        pages: page_list(prj, a.str("pages"))?,
        letters: crate::builtin::common::words(a.str("letters").unwrap_or_default()).into_iter().map(String::from).collect(),
        skip_terminals: !a.flag("terminals"),
        by_rows: a.flag("rows"),
        only_open: a.flag("only_open"),
        untagged: a.flag("untagged"),
        structure,
        group: a.flag("group"),
        ..defaults
    };
    let (dry, retag) = (a.flag("dry_run"), a.flag("letter_codes"));
    let mut copy = None;
    let prj = if dry && retag { copy.insert(prj.clone()) } else { prj };
    let retagged = match retag.then(|| letter_codes::scheme(prj)) {
        Some(Some(s)) => letter_codes::convert(prj, &s)?,
        Some(None) => return Err(tr("The project has no letter codes: choose a scheme or set the codes of the classes").into()),
        None => Vec::new(),
    };
    single_devices(prj, a, &retagged, &mut opts)?;
    let clashes: Vec<_> = if opts.tags.is_empty() { Vec::new() } else { numbering::device_plan(prj, &opts).into_iter().filter(|d| d.problem.is_some()).collect() };
    if !dry && !clashes.is_empty() {
        return Err(clashes.iter().map(|d| format!("{} › {}: {}", d.old, d.new, d.problem.as_deref().unwrap_or_default())).collect::<Vec<_>>().join("\n"));
    }
    let renamed = if dry { numbering::plan_devices(prj, &opts) } else { numbering::renumber_devices(prj, &opts) };
    let pairs = |v: &[(String, String)]| v.iter().map(|(old, new)| json!({ "old": old, "new": new })).collect::<Vec<_>>();
    let mut v = json!({ "renamed": pairs(&renamed) });
    if !clashes.is_empty() {
        v["clashes"] = clashes.iter().map(|d| json!({ "old": d.old, "new": d.new, "reason": d.problem })).collect::<Vec<_>>().into();
    }
    if retag {
        v["letter_codes"] = pairs(&retagged).into();
    }
    Ok(v)
    })
}

fn list_placements(prj: &Project, a: &Args) -> Result<Value, String> {
    use openecraft_core::cross_select::placements::{placements, Container};
    let tag = a.req("tag").trim();
    let found = placements(prj, tag);
    // A device of the project that is placed nowhere has an empty list.
    if found.is_empty() && !prj.unplaced_tags().any(|t| t == tag) {
        return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No device {}", tag)));
    }
    let mains = openecraft_core::placements::main_candidates(prj, tag);
    let sites = if found.iter().any(|p| p.ty.key == "layout_3d") { panel::site_poses(prj) } else { Vec::new() };
    Ok(Value::Array(
        found
            .iter()
            .map(|p| {
                let (page, enclosure) = match p.container {
                    Container::Page(i) => (Some(prj.pages[i].name.as_str()), None),
                    Container::Enclosure(e) => (None, Some(prj.layout.enclosures[e].name.as_str())),
                };
                let mut v = json!({ "type": p.ty.key, "page": page, "enclosure": enclosure, "id": p.id, "x": p.x, "y": p.y, "main_allowed": p.ty.main_allowed, "analysed": p.analysed });
                let function = match p.container {
                    Container::Page(_) => Some(prj.function_id(p.id).unwrap_or(p.id)),
                    Container::Enclosure(e) => prj.layout.enclosures[e].item(p.id).and_then(|it| openecraft_core::placements::item_function(prj, it)),
                };
                v["function"] = function.into();
                v["main"] = function.is_some_and(|f| mains.contains(&f)).into();
                if let (Container::Enclosure(e), "layout_3d") = (p.container, p.ty.key) {
                    add_poses(prj, &sites, e, p.id, &mut v);
                }
                v
            })
            .collect(),
    ))
}

/// The pose of the panel item `id` of the enclosure `ei` as `pose` (with its `size`), `support` and `room`.
fn add_poses(prj: &Project, sites: &[panel::SitePose], ei: usize, id: u64, v: &mut Value) {
    use openecraft_core::panel::poses::{pose, pose_in_room, pose_on_support, Pose};
    // Without the noise of the last digits.
    let rounded = |list: &[f32]| list.iter().map(|x| (f64::from(*x) * 1e4).round() / 1e4 + 0.0).collect::<Vec<_>>();
    let pose_json = |p: &Pose| json!({ "at": rounded(&p.at), "rotation": rounded(&p.rotation) });
    let e = &prj.layout.enclosures[ei];
    let Some(it) = e.item(id) else { return };
    let (own, size) = pose(prj, e, it);
    v["pose"] = pose_json(&own);
    v["size"] = json!(rounded(&size));
    v["support"] = pose_on_support(prj, e, it).map(|(on, p)| {
        let mut s = pose_json(&p);
        s["id"] = on.into();
        s
    }).into();
    v["room"] = pose_in_room(prj, sites, ei).map(|(room, p)| {
        let mut r = pose_json(&p.then(&own));
        r["name"] = prj.layout.enclosures[room].name.as_str().into();
        r
    }).into();
}

fn list_devices(prj: &Project, _: &Args) -> Result<Value, String> {
    let idx = Index::build(prj);
    let refs = |locs: &[openecraft_core::index::Loc]| locs.iter().map(|l| l.reference(prj)).collect::<Vec<_>>();
    let mut tags=idx.sorted_tags();tags.extend(prj.devices.iter().filter(|(tag,d)|!idx.devices.contains_key(*tag) && parts::is_material_device(prj, tag, d)).map(|(tag,_)|tag));
    tags.extend(openecraft_core::panel::material_tags(prj));tags.sort();tags.dedup();
    tags.sort_by(|a,b|openecraft_core::model::natural_cmp(a,b));
    let empty=openecraft_core::index::DeviceEntry::default();
    let list = tags.into_iter().map(|tag| {
        let e = idx.devices.get(tag).unwrap_or(&empty);
        let data = prj.devices.get(tag);
        let parts: Vec<Value> = data
            .map(|d| {
                d.parts
                    .iter()
                    .map(|r| {
                        let mut v = json!({ "id": r.id, "number": r.number, "count": r.count, "total": r.total, "role": r.role.name() });
                        if !r.of_device() {
                            v["pins"] = json!(r.pins);
                            if let Some(side) = r.side {
                                v["side"] = json!(side.name());
                            }
                        }
                        if let Some(main) = d.parts.iter().find(|m| r.role == parts::PartRole::Accessory && m.id == r.accessory_of) {
                            v["accessory_of"] = main.number.clone().into();
                        }
                        v
                    })
                    .collect()
            })
            .unwrap_or_default();
        json!({
            "tag": tag,
            "description": data.map(|d| d.description.as_str()).unwrap_or_default(),
            "owner_device":prj.device_own(tag,"device.material_owner").map(|v|v.into_owned()).unwrap_or_default(),
            "bom_excluded":parts::excluded_from_bom(prj,tag),
            "parts": parts,
            "main": refs(&e.mains),
            "auxiliary": refs(&e.auxs),
            "other": refs(&e.others),
            "overview": refs(&e.overviews),
        })
    });
    Ok(Value::Array(list.collect()))
}

fn list_merge_conflicts(prj: &Project, a: &Args) -> Result<Value, String> {
    use openecraft_core::device_merge::{conflicts, Conflict};
    let (tag, into) = (a.req("tag").trim(), a.req("into").trim());
    if let Some(missing) = [tag, into].into_iter().find(|&t| !prj.all_tags().iter().any(|x| x == t) && !prj.unplaced_tags().any(|x| x == t)) {
        return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No device {}", missing)));
    }
    if tag == into {
        return Err(tr("A device cannot join itself").to_string());
    }
    let row = |c: Conflict| match c {
        Conflict::Value { key, title, kept, dropped } => json!({ "kind": "value", "key": key, "title": title, "kept": kept, "dropped": dropped }),
        Conflict::MainPart { kept, added } => json!({ "kind": "main_part", "kept": kept, "added": added }),
        Conflict::MainFunctions { count } => json!({ "kind": "main_functions", "count": count }),
        Conflict::ConnectionPoints { designations } => json!({ "kind": "connection_points", "designations": designations }),
    };
    // What stops the merge altogether comes first.
    let problem = openecraft_core::placement_ops::merge_problem(prj, tag, into);
    Ok(json!({ "problem": problem, "conflicts": conflicts(prj, tag, into).into_iter().map(row).collect::<Vec<_>>() }))
}

fn rename_device(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let malformed = || tr("take is a list of property keys").to_string();
    let take: Vec<String> = a.value("take").map(|v| v.as_array().and_then(|l| l.iter().map(|k| k.as_str().map(String::from)).collect::<Option<_>>()).ok_or_else(malformed)).transpose()?.unwrap_or_default();
    if !take.is_empty() && !a.flag("merge") {
        return Err(tr("take needs merge").to_string());
    }
    ctx.edit(|prj| {
    let (old, new) = (a.req("tag").trim(), a.req("new_tag").trim());
    if !prj.all_tags().iter().any(|t| t == old) && !prj.unplaced_tags().any(|t|t==old) {
        return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No device {}", old)));
    }
    let exists = openecraft_core::placement_ops::meets_device(prj, old, new);
    let shared = prj.cable(new).is_some() || prj.harnesses.iter().any(|h| h.tag == *new);
    if new != old && a.flag("merge") && (exists || shared) {
        if let Some(problem) = openecraft_core::placement_ops::merge_problem(prj, old, new) {
            return Err(problem);
        }
        let released = ops::rename_released(prj, old);
        if !released.is_empty() {
            return Err(released.refuse());
        }
        openecraft_core::device_merge::merge(prj, old, new, &take)?;
        openecraft_core::netlist::ends::align_routes(prj);
        return Ok(json!({ "old": old, "new": new, "merged": true }));
    }
    if exists && openecraft_core::placement_ops::merge_problem(prj, old, new).is_none() {
        return Err(tr_fmt!("Device {} already exists; with merge, {} joins it", new, old));
    }
    if let Some(problem) = ops::rename_problem_typed(prj, old, new) {
        return Err(problem);
    }
    ops::rename_device(prj, old, new);
    // By tag order a renamed end may come first now: its route turns round with it.
    openecraft_core::netlist::ends::align_routes(prj);
    Ok(json!({ "old": old, "new": new }))
    })
}

fn function_text_rows(prj: &Project, tag: &str) -> Result<Vec<openecraft_core::function_texts::FunctionText>, String> {
    let rows = openecraft_core::function_texts::of_device(prj, tag);
    if rows.is_empty() && !prj.all_tags().iter().any(|t| t == tag) && !prj.unplaced_tags().any(|t| t == tag) {
        return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No device {}", tag)));
    }
    Ok(rows)
}

fn list_function_texts(prj: &Project, a: &Args) -> Result<Value, String> {
    let rows = function_text_rows(prj, a.req("tag").trim())?;
    let row = |r: &openecraft_core::function_texts::FunctionText| {
        json!({ "id": r.id, "definition": r.definition, "representation": r.representation, "label": r.label, "pins": r.pins, "position": r.position, "text": r.text, "inherited": r.inherited, "released": r.released })
    };
    Ok(rows.iter().map(row).collect())
}

fn set_function_texts(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    use openecraft_core::function_texts::{set, set_all};
    let malformed = || tr("The function texts are objects with id and text").to_string();
    let one = |v: &Value| Some((v["id"].as_u64()?, v["text"].as_str()?.to_string()));
    let texts = a.value("texts").map(|v| v.as_array().and_then(|l| l.iter().map(one).collect::<Option<Vec<_>>>()).ok_or_else(malformed)).transpose()?;
    ctx.edit(|prj| {
        let tag = a.req("tag").trim();
        function_text_rows(prj, tag)?;
        let (changed, kept) = match (a.str("text"), &texts) {
            (Some(text), None) => set_all(prj, tag, text.trim_end())?,
            (None, Some(texts)) => (set(prj, tag, texts)?, Vec::new()),
            _ => return Err(tr("Give either text or texts").to_string()),
        };
        Ok(json!({ "tag": tag, "changed": changed, "released": kept }))
    })
}

fn exchange_device_tags(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    use openecraft_core::placement_ops::{exchange_problem, exchange_released, exchange_tags};
    ctx.edit(|prj| {
        let (tag, other) = (a.req("tag").trim(), a.req("other").trim());
        if let Some(problem) = exchange_problem(prj, tag, other) {
            return Err(problem);
        }
        let released = exchange_released(prj, tag, other);
        if !released.is_empty() {
            return Err(released.refuse());
        }
        exchange_tags(prj, tag, other);
        openecraft_core::netlist::ends::align_routes(prj);
        Ok(json!({ "exchanged": [tag, other] }))
    })
}

fn delete_device(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
    let tag = a.req("tag").trim();
    if tag.is_empty() || (!prj.all_tags().iter().any(|t| t == tag) && !prj.unplaced_tags().any(|t| t == tag) && !prj.devices.contains_key(tag)) {
        return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No device {}", tag)));
    }
    let done = openecraft_core::cross_select::delete_device(prj, tag);
    Ok(json!({ "tag": tag, "symbols": done.symbols, "items": done.items, "kept": done.kept }))
    })
}

fn rename_symbol_device(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
    let id=a.int("id").unwrap_or_default() as u64;let new=a.req("new_tag").trim();
    let changed=ops::rename_symbol_device(prj,id,new)?;
    Ok(json!({"id":id,"new_tag":new,"changed":changed}))
    })
}

fn adopt_device_tag(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let id = a.int("id").unwrap_or_default() as u64;
        let changed = openecraft_core::adoption::adopt_tag(prj, id)?;
        let symbols = prj.symbol_table();
        let s = prj.pages.iter().flat_map(|pg| &pg.symbols).find(|s| s.id == id).ok_or_else(|| tr_fmt!("No symbol with id {}", id))?;
        let mut out = super::common::symbol_json(prj, &symbols, s);
        out["changed"] = changed.into();
        Ok(out)
    })
}

/// The part `number` of the project or the built-in catalog, for `assign_part`; the
/// front end may ask a parts server for one not found.
pub fn find_part(prj: &Project, number: &str) -> Option<parts::Part> {
    parts::lookup(prj, Some(&PartsDb::default()), number).cloned()
}

/// Why `assign_part` found no part `number`; `server`: the error of the parts server asked.
pub fn unknown_part(prj: Option<&Project>, number: &str, server: Option<String>) -> String {
    let similar: Vec<&str> = parts::similar(prj, number, 8).into_iter().map(|p| p.number.as_str()).collect();
    match (server, similar.is_empty()) {
        (_, false) => crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown part: {}; similar parts of the project and the built-in catalog: {}", number, similar.join(", "))),
        (Some(e), true) => crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown part {} (parts server: {})", number, e)),
        (None, true) => crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown part: {}", number)),
    }
}

/// That `tag` is a device of the project, placed or not: `assign_part` asks before it looks for the part.
pub fn check_tag(prj: &Project, tag: &str) -> Result<(), String> {
    match !tag.is_empty() && (prj.all_tags().iter().any(|t| t == tag) || prj.unplaced_tags().any(|t| t == tag)) {
        true => Ok(()),
        false => Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No device {}", tag))),
    }
}

/// `assign_part` of the device `tag` in `a` with the part its `number` names: `found` by the front end, with the
/// parts it requires when they are not at hand here.
pub fn assign_part(prj: &mut Project, found: Vec<parts::Part>, a: &Args) -> Result<Value, String> {
    let (tag, number) = (a.req("tag"), a.req("number"));
    check_tag(prj, tag)?;
    let count = u32::try_from(a.int("count").unwrap_or(1).max(1)).map_err(|_| crate::builtin::common::too_large("count", a.value("count")))?;
    let mut db = PartsDb::default();
    found.into_iter().for_each(|p| db.upsert(p));
    if a.flag("replace") {
        prj.devices.entry(tag.to_string()).or_default().parts.clear();
    }
    let number = &openecraft_core::variant_rules::by_rule(prj, Some(&db), tag, number)?;
    let had = row_ids(prj, tag);
    parts::assign_part(prj, &db, tag, number, count)?;
    let assigned: Vec<Value> = prj.devices[tag].parts.iter().map(|r| json!({ "number": r.number, "count": r.count })).collect();
    let designated = parts::apply_designations(prj, Some(&db), tag);
    Ok(json!({ "tag": tag, "parts": assigned, "designations_applied": designated, "accessories": accessories_added(prj, tag, &had), "offered_accessories": offered(prj, &db, tag) }))
}

#[cfg(test)]
mod tests;
