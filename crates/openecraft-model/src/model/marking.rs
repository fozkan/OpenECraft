//! Data of `crate::marking` that the project file holds (see `docs/architecture.md`).


use serde::{Deserialize, Serialize};
use openecraft_i18n::tr;

/// Marking settings of a project: wire marker text and the marker material per kind.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub wire_text: WireText,
    pub device_material: String,
    /// Legend plates of door devices.
    pub door_material: String,
    pub terminal_material: String,
    pub wire_material: String,
    pub cable_material: String,
    /// Labeling scheme used for the export (name of a built-in or project scheme).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub scheme: String,
    /// Labeling schemes of the project; one with the name of a built-in scheme replaces it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub schemes: Vec<Scheme>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Device,
    Terminal,
    Wire,
    Cable,
}

/// A column of a labeling scheme.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Column {
    Material,
    Category,
    Text,
    Count,
    Enclosure,
    Group,
    /// Running number of the row.
    Number,
    /// Data of the part of what is marked (roadmap F14.12): of the device, the terminal or the cable.
    PartNumber,
    TypeNumber,
    OrderNumber,
    Manufacturer,
    Description,
}

/// Output layout for a marking program (EPLAN: labeling scheme): which markers, which
/// columns in which order, separator, header and whether every printed label gets its
/// own row.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Scheme {
    pub name: String,
    pub columns: Vec<Column>,
    /// Field separator of the text export (`;`, `,` or a tab).
    pub separator: String,
    pub header: bool,
    /// UTF-8 byte order mark at the start of the text export.
    pub bom: bool,
    /// One row per printed label instead of a count column.
    pub one_row_per_label: bool,
    /// Markers exported; empty = all.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub categories: Vec<Category>,
}

impl Default for Scheme {
    fn default() -> Self {
        Scheme {
            name: String::new(),
            columns: vec![Column::Material, Column::Category, Column::Text, Column::Count, Column::Enclosure, Column::Group],
            separator: ";".into(),
            header: true,
            bom: true,
            one_row_per_label: false,
            categories: Vec::new(),
        }
    }
}

/// What a wire marker shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireText {
    /// The wire number, the same on both ends.
    #[default]
    Number,
    /// At each end the connection point at the other end (destination marking).
    Destination,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            wire_text: WireText::Number,
            device_material: "GEN.MARK-DEV".into(),
            door_material: "GEN.MARK-LEG".into(),
            terminal_material: "GEN.MARK-TB-5".into(),
            wire_material: "GEN.MARK-WIRE".into(),
            cable_material: "GEN.MARK-CABLE".into(),
            scheme: String::new(),
            schemes: Vec::new(),
        }
    }
}

impl Settings {
    pub fn is_default(&self) -> bool {
        *self == Settings::default()
    }
}

impl Column {
    pub const ALL: [Column; 12] = [
        Column::Material, Column::Category, Column::Text, Column::Count, Column::Enclosure, Column::Group, Column::Number,
        Column::PartNumber, Column::TypeNumber, Column::OrderNumber, Column::Manufacturer, Column::Description,
    ];

    /// Header in the export and code in commands (not translated).
    pub fn code(self) -> &'static str {
        match self {
            Column::Material => "Material",
            Column::Category => "Category",
            Column::Text => "Text",
            Column::Count => "Count",
            Column::Enclosure => "Enclosure",
            Column::Group => "Group",
            Column::Number => "No",
            Column::PartNumber => "PartNumber",
            Column::TypeNumber => "TypeNumber",
            Column::OrderNumber => "OrderNumber",
            Column::Manufacturer => "Manufacturer",
            Column::Description => "Description",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Column::Material => tr("Material"),
            Column::Category => tr("Category"),
            Column::Text => tr("Text"),
            Column::Count => tr("Count"),
            Column::Enclosure => tr("Enclosure"),
            Column::Group => tr("Group"),
            Column::Number => tr("Number"),
            Column::PartNumber => tr("Part number"),
            Column::TypeNumber => tr("Type number"),
            Column::OrderNumber => tr("Order number"),
            Column::Manufacturer => tr("Manufacturer"),
            Column::Description => tr("Description"),
        }
    }

    pub fn parse(code: &str) -> Option<Column> {
        Column::ALL.into_iter().find(|c| c.code().eq_ignore_ascii_case(code.trim()))
    }
}

impl Category {
    pub const ALL: [Category; 4] = [Category::Device, Category::Terminal, Category::Wire, Category::Cable];

    pub fn parse(code: &str) -> Option<Category> {
        Category::ALL.into_iter().find(|c| c.code() == code.trim())
    }

    /// Code in the CSV export.
    pub fn code(self) -> &'static str {
        match self {
            Category::Device => "device",
            Category::Terminal => "terminal",
            Category::Wire => "wire",
            Category::Cable => "cable",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Category::Device => tr("Device marker"),
            Category::Terminal => tr("Terminal marker"),
            Category::Wire => tr("Wire marker"),
            Category::Cable => tr("Cable marker"),
        }
    }
}
