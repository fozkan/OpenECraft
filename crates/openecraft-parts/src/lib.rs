//! Shared parts model of OpenECraft, used by the editor and by the parts server.
//!
//! - [`Part`], [`FunctionTemplate`], [`PartsDb`] … – the part data (EPLAN style
//!   product groups, commercial / technical / mounting data, function templates)
//! - part tree filter and grouping ([`PartFilter`])
//! - CSV / JSON import and export ([`to_csv`], [`from_csv`], [`import`]), BMEcat
//!   catalogs with ETIM / eCl@ss features ([`from_bmecat`]), EPLAN parts XML
//!   ([`from_eplan_xml`], [`to_eplan_xml`])
//! - 2D / 3D models of parts with SVG, STL, OBJ and IFC import ([`Model2d`], [`Mesh3d`])
//!   and the import settings of 3D data ([`import3d::ImportOptions`])
//! - the generic example catalog ([`default_catalog`]) and the manufacturer catalogs
//!   shipped with OpenECraft ([`bundled`])
//! - role based access control of the servers ([`access`])
//! - the HTTP API types of the parts server ([`api`]), its data portal model
//!   (catalogs, lifecycle, attachments, users, faceted search, update check: [`portal`])
//! - links of parts and catalogs to the manufacturer's pages and files ([`PartLink`])
//! - conflicting claims of several sources about a field of a part ([`Discrepancy`])
//! - accessories that fit other parts ([`accessory`])
//! - meter cabinets, their panels and the roles of devices in them ([`cabinet`])
//! - the EPLAN product groups with their exchange numbers ([`productgroups`])
//! - pin layouts and mating faces of plug connectors ([`connector`])
//! - light distributions of luminaires from LDT and IES files ([`photometry`])
//! - the version history of `CHANGELOG.md` ([`changelog`])
//! - sizes of fluid ports ([`port_size`])
//! - the file name of a part ([`part_file`]) and the quality gate of parts ([`quality`])

pub mod access;
pub mod accessory;
pub mod api;
pub mod areas;
pub mod base64;
mod bmecat;
pub mod bundled;
pub mod bvh;
pub mod cabinet;
mod catalog;
pub mod certificate;
pub mod classes;
pub mod changelog;
pub mod compare;
mod connection;
pub mod connector;
mod csv;
pub mod dashboard;
pub mod discrepancy;
mod eplan;
pub mod eplan_variants;
mod filter;
mod front_view;
mod graphics;
pub mod mechanics;
pub mod merge;
mod ifc;
pub mod import3d;
pub mod knx;
pub mod legal;
mod link;
mod localized;
pub mod manufacturers;
mod mounting;
mod part;
pub mod part_file;
mod parts_db;
pub mod parts_import;
pub mod photometry;
pub mod port_size;
pub mod portal;
pub mod productgroups;
pub mod quality;
pub mod search;
mod shared;
pub mod symbol_copies;
mod text;
pub mod tidy;
pub mod variant;
pub mod vec3;
pub mod xml;

pub use accessory::{AccessoryList, AccessoryMount};
pub use bmecat::{from_bmecat, is_bmecat, read_catalog, CatalogOptions, CatalogParts};
pub use catalog::{add_generated_models, default_catalog, nozzles, shaft, Nozzle, Shaft, GLAND_GAP};
pub use connection::{default_connection_points, ferrule_lengths, opening_depth, points_from_text, points_to_text, upper_side, ConnectionPoint, Exit, DEFAULT_OPENING_DEPTH};
pub use csv::{csv_escape, from_csv, import, import_with, parse_csv, to_csv};
pub use discrepancy::{is_part_field, is_ymd, part_json_keys, Discrepancy, PartSource, MAX_DISCREPANCIES, MAX_SOURCES};
pub use eplan::{awg_mm2, from_eplan_documents, from_eplan_documents_with, from_eplan_xml, from_project_properties, function_templates_from_export, is_eplan_xml, language_entries, language_text, to_eplan_xml, to_eplan_xml_with, variant_number, variant_numbers, written_entries};
pub use filter::{complete_enclosure, count_value, CategoryOrder, distinct_counts, distinct_values, enclosure_on_floor, is_enclosure, is_enclosure_body, opening_size, set_mounting_plate, side_openings, size_from_text, EnclosureFilter, EnclosureMounting, EnclosureSort, Grouping, PartFilter, SideOpening, SizeRange};
pub use ifc::{parse_ifc, parse_properties as parse_ifc_properties, IfcElement, IfcProperty};
pub use link::{apply_archive_links, archive_links_to_text, check_links, collected_name, is_http_url, links_from_text, links_to_text, percent_encode, LinkKind, PartLink, COLLECTED, MAX_LINKS, MAX_LINK_LEN, MAX_LINK_TITLE_LEN};
pub use localized::{text_in, ListPrice};
pub use manufacturers::{Manufacturers, Refused, BUILT_IN};
pub use mounting::{celsius, cutout_outline, cutouts_text, kilograms, length_mm, parse_cutouts, watts, Cutout, DrillingPattern, MountingData, PartPoint, PlacedCutout, PointRole, RailMount, RestrictedArea, Restriction, ENCLOSURE_FACES, MOUNTING_KEYS};
pub use front_view::{front_view, NoFrontView};
pub use graphics::{path_lines, text_width, parse_mesh, parse_obj, parse_obj_in, parse_stl, parse_stl_in, parse_svg, read_svg, read_svg_true_size, Svg, SvgElement, SvgShape, SVG_GRAPHIC, SVG_LAYER, SVG_PIN, Mesh3d, MeshBuilder, Model2d, Prim2d, DOOR_PAINT, MAX_TRIANGLES, UNPAINTED};
pub use part::*;
pub use parts_db::{Loader, PartsDb};
pub use photometry::{parse_photometry, Photometry};
pub use shared::Shared;
pub use text::{date_from_unix, date_time_from_unix, natural_cmp, unix_from_date, wildcard, NaturalKey};
