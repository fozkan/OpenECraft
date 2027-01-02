//! Headless project model of OpenECraft, shared by the editor and the command line /
//! MCP front end: pages, symbols, devices, netlist, checks, reports, panel layout and
//! the SVG / DXF export. Contains no UI code. PDF, DWG and the 3D exchange files are in
//! `openecraft-formats`.
#![cfg_attr(not(test), warn(clippy::too_many_lines))]

pub use openecraft_base::{
    cancel, charset, child, error_kind, finite, format_lang, formula, fsys, geom, issue, item_number, keywords, limits, parallel, params, phases, qr, raster, sexpr, sort_key, table, text_height, ttf, units, uuid, wallscan, xlsx, xml, zip,
};
pub use openecraft_design::{
    adoption,
    beyond,
    bill,
    cable_ends,
    cable_numbering,
    cable_selection,
    cable_voltage,
    cabledef,
    cablegen,
    climate,
    conductors,
    conndef,
    core_rules,
    device_boxes,
    device_merge,
    drawn_jumpers,
    dxf_header,
    electrical,
    electrofluid,
    flow,
    fluid,
    function_texts,
    harness,
    index,
    installation,
    interchange,
    interruption,
    knx,
    letter_codes,
    lighting,
    line,
    loads,
    macro_boxes,
    macro_class,
    macros,
    manufacturing,
    member_numbers,
    member_order,
    netlist,
    ops,
    panel,
    part_devices,
    part_macros,
    placement_ops,
    placing,
    plc,
    plc_hw,
    plugs,
    potentials,
    production,
    protection,
    ratings,
    references,
    routing,
    routing3d,
    rules,
    section_cut,
    shield_point,
    shield_symbol,
    shortcircuit,
    shortest,
    sizing,
    strips,
    structure_boxes,
    structure_edit,
    symbol_inputs,
    terminal_gen,
    terminal_join,
    terminal_optimize,
    tracking,
    wirenum,
};
pub use openecraft_model::{
    allocation,
    block_format,
    changes,
    checks,
    devdesc,
    document,
    draw,
    engine,
    frame,
    functions,
    graphics,
    history,
    id_use,
    identity,
    item_schemes,
    maintenance,
    model,
    mounting,
    names,
    objectid,
    options,
    parts,
    placements,
    planning,
    points,
    properties,
    property_gallery,
    props,
    release_guard,
    representation,
    schema,
    sections,
    settings,
    settings_scheme,
    snap_lines,
    solidcraft,
    structure,
    symbols,
    symlib,
    text,
    text_sizes,
    translation,
    us,
    variant_rules,
    working_copy,
};

pub mod archive;
pub mod assembly;
pub mod branch;
pub mod arrange;
pub mod collab;
pub mod collected_files;
pub mod compare;
pub mod config;
pub mod cover;
pub mod cross_select;
pub mod analysis;
pub mod dxf;
pub mod emc;
pub mod ext;
pub mod field;
pub mod export3d;
pub mod exporters;
pub mod forms;
pub mod grid;
pub mod grips;
pub mod inspection;
pub mod item_numbers;
pub mod dxf_geometry;
pub mod ref_drawing;
pub mod design_spec;
pub mod marking;
pub mod merge_check;
pub mod modelview;
pub mod numbering;
pub mod object_history;
pub mod page_templates;
pub mod nailboard;
pub mod page_select;
pub mod preplanning;
pub mod pinout;
pub mod plotstyle;
pub mod process;
pub mod project_copy;
pub mod restore;
pub mod project_templates;
pub mod project_wizard;
pub mod projects;
pub mod render;
pub mod report_blocks;
pub mod report_queries;
pub mod review;
pub mod numbers;
pub mod rescue;
pub mod revision;
pub mod safety;
pub mod search;
pub mod seen_file;
pub mod page_tree;
pub mod share;
pub mod signoff;
pub mod sample;
pub mod simulation;
pub mod singleline;
pub mod spatial;
pub mod storage;
pub mod store;
pub mod subproject;
pub mod transfer;
pub mod svg;
pub mod symbol_image;
pub mod symbol_svg;
pub mod title_block_svg;
pub mod tables;
pub mod text_fields;
pub mod verify;
#[cfg(any(test, feature = "testkit"))]
pub mod testkit;
pub mod unplaced;
pub mod unused_items;
pub mod wiring;
pub mod working_sections;
