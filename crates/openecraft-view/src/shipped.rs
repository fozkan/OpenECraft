//! The views OpenECraft ships: the devices by structure and by type, the pages by section and by
//! the page tree, the connections (numbering units), the cables, the messages of the check by
//! category, the comments of the review, the channels of the PLC cards, the terminals of the strips,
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
    vec![
        devices("devices_by_structure", tr_const!("Devices by structure"), LevelKey::Structure),
        devices("devices_by_type", tr_const!("Devices by type"), LevelKey::Type),
        pages("pages", tr_const!("Pages by section"), LevelKey::Section),
        pages("pages_by_structure", tr_const!("Pages by structure"), LevelKey::PageTree),
        ViewDef {
            name: "connections".into(),
            title: tr_const!("Connections").into(),
            root: ReportRoot::WireUnit,
            inputs: vec![ViewInput { name: "text".into(), label: tr_const!("Filter connections…").into(), of: crate::WIRE_NAMES.iter().map(|n| n.to_string()).collect() }],
            ..Default::default()
        },
        ViewDef { name: "cables".into(), title: tr_const!("Cables").into(), root: ReportRoot::Cable, ..Default::default() },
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
        places("plc", tr_const!("PLC"), ReportRoot::PlcPoint, "channel.card"),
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
