//! The views OpenECraft ships: the devices by structure and by type, the pages by section and by
//! the page tree, the connections (numbering units), the cables, the messages of the check by
//! category, the comments of the review, the channels of the PLC cards by station and rack and by
//! the type of the card, the terminals of the strips,
//! the pins of the plugs, by plug and with a row for each side, and what is not placed yet.

use openecraft_core::forms::{LevelKey, ReportColumn, ReportRoot, ViewDef, ViewInput, ViewLevel};
use openecraft_core::structure::FURTHER_DESIGNATIONS;
use openecraft_i18n::tr_const;

/// The shipped views; their titles and labels are English, translated where they are shown.
pub fn shipped() -> Vec<ViewDef> {
    let devices = |name: &str, title: &'static str, by: LevelKey| ViewDef {
        name: name.into(),
        title: title.into(),
        root: ReportRoot::Device,
        levels: vec![ViewLevel { by }],
        inputs: vec![ViewInput { name: "text".into(), label: tr_const!("Filter devices…").into(), of: vec!["device.tag".into(), FURTHER_DESIGNATIONS.into()] }],
        ..Default::default()
    };
    let pages = |name: &str, title: &'static str, by: LevelKey| ViewDef {
        name: name.into(),
        title: title.into(),
        root: ReportRoot::Page,
        levels: vec![ViewLevel { by }, ViewLevel { by: LevelKey::PanelLayout }],
        ..Default::default()
    };
    let places = |name: &str, title: &'static str, root: ReportRoot, by: &str| ViewDef {
        name: name.into(),
        title: title.into(),
        root,
        levels: vec![ViewLevel { by: LevelKey::Format(by.into()) }],
        ..Default::default()
    };
    let channels = |name: &str, title: &'static str, by: &[&str]| ViewDef {
        name: name.into(),
        title: title.into(),
        root: ReportRoot::PlcPoint,
        levels: by.iter().map(|f| ViewLevel { by: LevelKey::Format(f.to_string()) }).collect(),
        inputs: vec![ViewInput {
            name: "text".into(),
            label: tr_const!("Filter channels…").into(),
            of: ["channel.station", "channel.rack", "channel.card", "channel.name", "channel.address", "channel.symbolic"].map(String::from).to_vec(),
        }],
        ..Default::default()
    };
    let cables = |name: &str, title: &'static str, by: Option<LevelKey>| ViewDef {
        name: name.into(),
        title: title.into(),
        root: ReportRoot::Cable,
        levels: by.into_iter().map(|by| ViewLevel { by }).collect(),
        inputs: vec![ViewInput { name: "text".into(), label: tr_const!("Filter cables…").into(), of: ["cable.tag", "cable.type", "cable.part", "cable.description"].map(String::from).to_vec() }],
        ..Default::default()
    };
    let connections = |name: &str, title: &'static str, by: &[&str]| ViewDef {
        name: name.into(),
        title: title.into(),
        root: ReportRoot::WireUnit,
        levels: by.iter().map(|f| ViewLevel { by: LevelKey::Format(f.to_string()) }).collect(),
        inputs: vec![ViewInput { name: "text".into(), label: tr_const!("Filter connections…").into(), of: crate::WIRE_NAMES[..3].iter().map(|n| n.to_string()).collect() }],
        ..Default::default()
    };
    vec![
        devices("devices_by_structure", tr_const!("Devices by structure"), LevelKey::Structure),
        devices("devices_by_type", tr_const!("Devices by type"), LevelKey::Type),
        pages("pages", tr_const!("Pages by section"), LevelKey::Section),
        pages("pages_by_structure", tr_const!("Pages by structure"), LevelKey::PageTree),
        ViewDef {
            name: "page_list".into(),
            title: tr_const!("Page list").into(),
            root: ReportRoot::Page,
            // Without headers: the list shows the names of the properties.
            columns: ["page.designation", "page.name", "page.description", "page.type"].map(|f| ReportColumn { format: f.into(), ..Default::default() }).to_vec(),
            ..Default::default()
        },
        connections("connections", tr_const!("Connections"), &[]),
        connections("connections_by_device", tr_const!("Connections by source and target"), &["wire.source", "wire.target"]),
        connections("connections_by_potential", tr_const!("Connections by potential"), &["wire.potential"]),
        connections("connections_by_class", tr_const!("Connections by class"), &["wire.class"]),
        connections("connections_by_cable", tr_const!("Connections by cable"), &["wire.cable"]),
        connections("connections_by_page", tr_const!("Connections by page"), &["wire.page"]),
        cables("cables", tr_const!("Cables"), None),
        cables("cables_by_structure", tr_const!("Cables by structure"), Some(LevelKey::Structure)),
        cables("cables_by_type", tr_const!("Cables by type"), Some(LevelKey::Format("cable.type".into()))),
        cables("cables_by_part", tr_const!("Cables by part"), Some(LevelKey::Format("cable.part".into()))),
        ViewDef {
            name: "messages".into(),
            title: tr_const!("Messages").into(),
            root: ReportRoot::Issue,
            levels: vec![ViewLevel { by: LevelKey::Format("issue.category".into()) }],
            columns: vec![column(tr_const!("Check"), "issue.check"), column(tr_const!("Message"), "issue.message"), column(tr_const!("Page"), "issue.page"), column(tr_const!("Object"), "issue.object")],
            inputs: vec![ViewInput { name: "text".into(), label: tr_const!("Filter").into(), of: ["issue.message", "issue.code", "issue.page", "issue.object", "issue.check"].map(String::from).to_vec() }],
            ..Default::default()
        },
        ViewDef {
            name: "comments".into(),
            title: tr_const!("Comments").into(),
            root: ReportRoot::Comment,
            columns: vec![column(tr_const!("Number"), "comment.number"), column(tr_const!("Status"), "comment.status"), column(tr_const!("Page"), "comment.page"), column(tr_const!("Author"), "comment.author"), column(tr_const!("Text"), "comment.text")],
            ..Default::default()
        },
        channels("plc", tr_const!("PLC"), &["channel.station", "channel.rack", "channel.card"]),
        channels("plc_by_type", tr_const!("PLC cards by type"), &["channel.type", "channel.card"]),
        places("terminal_strips", tr_const!("Terminal strips"), ReportRoot::StripTerminal, "strip.tag"),
        places("plugs", tr_const!("Plugs"), ReportRoot::PlugContact, "plug.tag"),
        ViewDef {
            name: "plug_sides".into(),
            title: tr_const!("Plug sides").into(),
            root: ReportRoot::PlugSide,
            // The counterpart and whether a side is placed are offered, not shown at first.
            columns: side_columns().into_iter().take(10).collect(),
            inputs: vec![ViewInput { name: "text".into(), label: tr_const!("Filter pins…").into(), of: crate::SIDE_NAMES.iter().filter(|n| !["plug.side", "plug.placed"].contains(n)).map(|n| n.to_string()).collect() }],
            ..Default::default()
        },
        ViewDef {
            name: "unplaced".into(),
            title: tr_const!("Unplaced").into(),
            root: ReportRoot::Unplaced,
            levels: ["unplaced.kind", "unplaced.device"].map(|f| ViewLevel { by: LevelKey::Format(f.into()) }).to_vec(),
            ..Default::default()
        },
        ViewDef {
            name: "harness_items".into(),
            title: tr_const!("Harnesses").into(),
            root: ReportRoot::HarnessItem,
            levels: ["harness.tag", "harness.kind"].map(|f| ViewLevel { by: LevelKey::Format(f.into()) }).to_vec(),
            columns: vec![column(tr_const!("Name"), "harness.name"), column(tr_const!("Wire number"), "harness.number"), column(tr_const!("Colour"), "harness.color"), column(tr_const!("Cross-section"), "harness.cross_section"), column(tr_const!("Part number"), "harness.part"), column(tr_const!("Location"), "harness.location"), column(tr_const!("Description"), "harness.text")],
            inputs: vec![ViewInput { name: "text".into(), label: tr_const!("Filter").into(), of: ["harness.tag", "harness.name", "harness.number", "harness.text", "harness.part", "harness.location"].map(String::from).to_vec() }],
            ..Default::default()
        },
    ]
}

/// The columns a view of the sides of plug pins can show without a format of its own, in their order.
pub fn side_columns() -> Vec<ReportColumn> {
    [
        (tr_const!("Plug"), 0.8),
        (tr_const!("Pin"), 0.6),
        (tr_const!("Side"), 0.7),
        (tr_const!("Housing part"), 1.4),
        (tr_const!("Contacts"), 1.6),
        (tr_const!("Connected to"), 1.4),
        (tr_const!("Potential"), 0.9),
        (tr_const!("Cable core"), 0.9),
        (tr_const!("Function text"), 1.4),
        (tr_const!("Location"), 1.4),
        (tr_const!("Counterpart"), 1.0),
        (tr_const!("Placed"), 0.7),
    ]
    .into_iter()
    .zip(crate::SIDE_NAMES)
    .map(|((header, width), format)| ReportColumn { width, ..column(header, format) })
    .collect()
}

/// A column of a shipped view.
fn column(header: &'static str, format: &str) -> ReportColumn {
    ReportColumn { header: header.into(), format: format.into(), ..Default::default() }
}
