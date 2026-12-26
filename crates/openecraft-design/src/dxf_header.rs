//! The header and the tables of a DXF file: line types, the text style and the layers.

use std::collections::HashMap;
use std::fmt::Write;

/// Text style of all texts and its font.
pub const TEXT_STYLE: &str = "OEC";
const FONT: &str = "arial.ttf";
/// Layer of the attributes not to be seen, switched off: not every program heeds their own
/// mark.
pub const HIDDEN_LAYER: &str = "OEC_DATA";

/// The layer of the blocks of a symbol: its settings, connection points, dynamic texts, pictures (not drawn on a page).
pub const LOGIC_LAYER: &str = "OEC_LOGIC";

/// The layer of the markers of virtual blocks (their name in a box, yellow).
pub const VIRTUAL_LAYER: &str = "OEC_VIRTUAL";

/// The layer of the bridges of a symbol: a LINE between the two connection points it links.
pub const BRIDGE_LAYER: &str = "OEC_BRIDGE";

/// The layer of guides that help to draw and are not read back: locked and not plotted.
pub const HELP_LAYER: &str = "OEC_HELP";

/// The layer of the points of the grid, as [`HELP_LAYER`].
pub const GRID_LAYER: &str = "OEC_GRID";

/// The blocks of the drawing of a symbol that hold a connection point, the settings, a dynamic text, an attribute block
/// and a picture in their fields: what they show is only a marker.
pub const MARKER_BLOCKS: [&str; 5] = ["OEC_PIN", "OEC_SYMBOL", "OEC_TEXT", "OEC_BLOCK", "OEC_IMAGE"];

/// What the names of the blocks begin with that show and carry a graphic of a symbol no plain DXF object holds; the
/// name of a placed symbol has no `$`.
pub const GRAPHIC_BLOCK: &str = "OEC_$GRAPHIC_";

/// Whether a block belongs to the drawing of a symbol: it is no symbol placed on a page.
pub fn is_logic_block(name: &str) -> bool {
    MARKER_BLOCKS.contains(&name) || name.starts_with(GRAPHIC_BLOCK)
}

/// DXF header with line types, the text style and the given layers (name, AutoCAD
/// colour index).
pub fn header(out: &mut String, layers: &[(String, u8)]) {
    header_with(out, layers, &HashMap::new());
}

/// [`header`] where `attrs` give the line type and further group codes of layers.
pub fn header_with(out: &mut String, layers: &[(String, u8)], attrs: &HashMap<String, String>) {
    out.push_str("0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1009\n9\n$INSUNITS\n70\n4\n9\n$FILLMODE\n70\n1\n0\nENDSEC\n");
    out.push_str("0\nSECTION\n2\nTABLES\n");
    out.push_str("0\nTABLE\n2\nLTYPE\n70\n3\n");
    out.push_str("0\nLTYPE\n2\nCONTINUOUS\n70\n0\n3\nSolid line\n72\n65\n73\n0\n40\n0.0\n");
    out.push_str("0\nLTYPE\n2\nDASHED\n70\n0\n3\nDashed\n72\n65\n73\n2\n40\n2.5\n49\n1.5\n49\n-1.0\n");
    out.push_str("0\nLTYPE\n2\nDASHDOT\n70\n0\n3\nDash dot\n72\n65\n73\n4\n40\n8.8\n49\n6.0\n49\n-1.2\n49\n0.4\n49\n-1.2\n");
    out.push_str("0\nENDTAB\n");
    out.push_str("0\nTABLE\n2\nSTYLE\n70\n3\n");
    out.push_str("0\nSTYLE\n2\nSTANDARD\n70\n0\n40\n0.0\n41\n1.0\n50\n0.0\n71\n0\n42\n2.5\n3\ntxt\n4\n\n");
    out.push_str("0\nSTYLE\n2\nMONO\n70\n0\n40\n0.0\n41\n1.0\n50\n0.0\n71\n0\n42\n2.5\n3\ncour.ttf\n4\n\n");
    let _ = write!(out, "0\nSTYLE\n2\n{TEXT_STYLE}\n70\n0\n40\n0.0\n41\n1.0\n50\n0.0\n71\n0\n42\n2.5\n3\n{FONT}\n4\n\n0\nENDTAB\n");
    let _ = write!(out, "0\nTABLE\n2\nLAYER\n70\n{}\n", layers.len());
    for (name, color) in layers {
        let line = attrs.get(name).map_or("6\nCONTINUOUS\n", |a| a.as_str());
        // A negative colour switches the layer off.
        let off = if name == HIDDEN_LAYER { "-" } else { "" };
        let (locked, plot) = if [HELP_LAYER, GRID_LAYER].contains(&name.as_ref()) { (4, "290\n0\n") } else { (0, "") };
        let _ = write!(out, "0\nLAYER\n2\n{name}\n70\n{locked}\n62\n{off}{color}\n{line}{plot}");
    }
    out.push_str("0\nENDTAB\n0\nENDSEC\n");
}
