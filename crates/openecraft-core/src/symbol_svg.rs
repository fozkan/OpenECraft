//! A user symbol as an SVG drawing and back. Lines, shapes, texts and pictures are plain elements that other programs
//! show and change. What SVG has no element for is written beside them as data: the settings of the symbol at the
//! `<svg>` element, a connection point and a graphic that would not come back as it was at a group of its own.

use crate::dxf::{pin_values, setting_text, symbol_values, text_corners, texts_of, SymbolText, PIN_FIELDS, SYMBOL_FIELDS};
use crate::dxf_geometry::{extent, field, read_measures, SymbolParts, MAX_OBJECTS, MAX_SYMBOL_BYTES};
use crate::geom::{p, GRID, P};
use crate::model::document::Document;
use crate::model::symlib::UserSymbol;
use crate::render::{baseline, VAnchor, SYMBOL_W};
use crate::symbols::{Anchor, Dash, LabelSide, Paint, PortKind, Prim};
use crate::symlib::translate;
use crate::text_height::{em, ARIAL_CAP};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_parts::{read_svg, read_svg_true_size, Prim2d, SvgElement, SvgShape, SVG_GRAPHIC, SVG_LAYER, SVG_PIN};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;

/// The settings of the symbol at the `<svg>` element: the fields of `OEC_SYMBOL` in a DXF drawing.
const SYMBOL: &str = "data-oec-symbol";
/// The file name of a picture.
const PICTURE: &str = "data-oec-name";
/// The connection points a bridge linked when the symbol was exported, by index.
const BRIDGE: &str = "data-oec-bridge";
/// The layers of the drawing; Inkscape shows a group with its marks as a layer.
const GRAPHICS: &str = "Graphics";
const BRIDGES: &str = "Bridges";
const PINS: &str = "Connection points";
/// The grid of the connection points, a help to draw on that is not read back.
const GUIDES: &str = "Grid";
/// The radius of the mark of a connection point: a line that ends in it ends at the connection point.
const PIN_RADIUS: f32 = 0.6;
/// Free space around the symbol, in mm.
const MARGIN: f32 = 2.0;
/// The texts at a connection point, in mm: the height of its designation, the line below it, the distance of the rows and
/// the room they take. The rows are small: connection points lie 4 mm apart.
const PIN_NAME_SIZE: f32 = 1.2;
const PIN_ROWS_AT: f32 = -0.4;
const PIN_ROW: f32 = 0.28;
const PIN_TEXT_WIDTH: f32 = 6.0;
/// The words of the bits of a contact direction.
const DIRECTIONS: [(&str, u8); 4] = [("up", 1), ("right", 2), ("down", 4), ("left", 8)];

pub(crate) fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The user symbol `u` as an SVG drawing that [`symbol_parts`] reads back whole.
/// `grid`: with the grid of the connection points around it as lines on a locked layer.
pub fn symbol_svg(u: &UserSymbol, grid: bool) -> String {
    let mut area = extent(&u.prims, &u.pins);
    u.prims.iter().flat_map(texts_of).flat_map(|t| text_corners(&t)).for_each(|q| area.extend(q));
    // Room for the texts at the connection points.
    u.pins.iter().for_each(|pin| area.extend(pin.pos + p(PIN_TEXT_WIDTH, 0.4 + PIN_ROW * PIN_FIELDS.len() as f32)));
    let widest = u.prims.iter().map(line_width).fold(0.0, f32::max);
    let area = if area.is_valid() { area.expand(MARGIN + widest / 2.0) } else { crate::geom::R::from_points(P::default(), p(10.0, 10.0)) };
    let (w, h) = (area.width(), area.height());
    let settings: BTreeMap<&str, String> = SYMBOL_FIELDS.into_iter().zip(symbol_values(u, "", "")).collect();
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:inkscape=\"http://www.inkscape.org/namespaces/inkscape\" xmlns:sodipodi=\"http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"{} {} {w} {h}\" font-family=\"Arial, Helvetica, sans-serif\" {SYMBOL}=\"{}\">\n",
        area.min.x,
        area.min.y,
        esc(&setting_text(&settings))
    );
    let layer = |name: &str| format!("<g {SVG_LAYER}=\"{name}\" inkscape:groupmode=\"layer\" inkscape:label=\"{name}\">\n");
    if grid && w < 3000.0 && h < 3000.0 {
        // Beyond the page too, to place further connection points on.
        let around = area.expand(16.0 * GRID);
        let lines = |from: f32, to: f32| ((from / GRID).ceil() as i32..=(to / GRID).floor() as i32).map(|k| k as f32 * GRID);
        let _ = write!(out, "{}<path fill=\"none\" stroke=\"#c8c8c8\" stroke-width=\"0.05\" d=\"", layer(GUIDES).replacen("<g ", "<g sodipodi:insensitive=\"true\" ", 1));
        lines(around.min.x, around.max.x).for_each(|x| out.push_str(&format!("M {x} {} V {} ", around.min.y, around.max.y)));
        lines(around.min.y, around.max.y).for_each(|y| out.push_str(&format!("M {} {y} H {} ", around.min.x, around.max.x)));
        out.push_str("\"/>\n</g>\n");
    }
    out.push_str(&layer(GRAPHICS));
    for prim in &u.prims {
        let drawn = plain(prim);
        // Kept as data too, unless its plain elements give it back.
        if comes_back(prim, &drawn) {
            out.push_str(&drawn);
        } else {
            let _ = writeln!(out, "<g {SVG_GRAPHIC}=\"{}\">\n{drawn}</g>", esc(&setting_text(prim)));
        }
    }
    let _ = write!(out, "</g>\n{}", layer(BRIDGES));
    for (a, b) in &u.bridges {
        let (Some(from), Some(to)) = (u.pins.get(*a), u.pins.get(*b)) else { continue };
        let _ = writeln!(
            out,
            "<line {BRIDGE}=\"{a} {b}\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"#c000c0\" stroke-width=\"0.2\"/>",
            from.pos.x, from.pos.y, to.pos.x, to.pos.y
        );
    }
    let _ = write!(out, "</g>\n{}", layer(PINS));
    for (i, pin) in u.pins.iter().enumerate() {
        let fields: HashMap<String, String> = PIN_FIELDS.into_iter().map(String::from).zip(pin_values(u, i, pin)).collect();
        let _ = writeln!(
            out,
            "<g {SVG_PIN}=\"{}\" transform=\"translate({} {})\"><circle cx=\"0\" cy=\"0\" r=\"{PIN_RADIUS}\" fill=\"none\" stroke=\"#c00000\" stroke-width=\"0.1\"/>",
            esc(&setting_text(&fields.iter().collect::<BTreeMap<_, _>>())),
            pin.pos.x,
            pin.pos.y
        );
        let mut y = PIN_ROWS_AT;
        for (k, row) in pin_rows(&fields).iter().enumerate() {
            let size = if k == 0 { PIN_NAME_SIZE } else { PIN_ROW * 0.8 };
            let _ = writeln!(out, "<text x=\"0.8\" y=\"{y}\" font-size=\"{size}\" fill=\"#c00000\" xml:space=\"preserve\">{}</text>", esc(row));
            // The fields lie below the line of a bridge.
            y += if k == 0 { 0.8 } else { PIN_ROW };
        }
        out.push_str("</g>\n");
    }
    out.push_str("</g>\n</svg>\n");
    out
}

/// A line that may be a bridge: one on their layer or one that was a bridge, with the connection points it linked.
struct BridgeLine {
    ends: [P; 2],
    held: Option<[usize; 2]>,
    /// The line as a graphic.
    line: Option<Prim>,
}

fn bridge_line(e: &SvgElement) -> Option<BridgeLine> {
    let held = e.data.get(BRIDGE).and_then(|v| {
        let (a, b) = v.split_once(' ')?;
        Some([a.parse().ok()?, b.parse().ok()?])
    });
    if held.is_none() && e.layer.as_deref() != Some(BRIDGES) {
        return None;
    }
    let (a, b) = match &e.shape {
        SvgShape::Prim(Prim2d::Line { a, b }) => (a, b),
        // A line drawn with the pen of another program.
        SvgShape::Prim(Prim2d::Polyline { pts, closed: false, .. }) => match &pts[..] {
            [a, b] => (a, b),
            _ => return None,
        },
        _ => return None,
    };
    Some(BridgeLine { ends: [p(a[0], a[1]), p(b[0], b[1])], held, line: graphic(e, true) })
}

/// Links the connection points the `lines` end at. An end that lies at none stays with the connection point it was at,
/// which may have been moved. A line that links none is a graphic, unless it was a bridge.
fn take_bridges(out: &mut SymbolParts, lines: Vec<BridgeLine>) {
    for BridgeLine { ends, held, line } in lines {
        let far = |i: usize, k: usize| out.pins[i].pos.dist(ends[k]);
        let end = |k: usize, other: Option<usize>| {
            let was = held.and_then(|held| out.places.get(&held[k]).copied());
            let nearest = (0..out.pins.len()).filter(|i| Some(*i) != other && far(*i, k) <= PIN_RADIUS).min_by(|a, b| far(*a, k).total_cmp(&far(*b, k)));
            was.filter(|i| far(*i, k) <= PIN_RADIUS).or(nearest).or(was)
        };
        let a = end(0, None);
        match a.zip(end(1, a)) {
            Some((a, b)) if a != b => {
                if !out.bridges.contains(&(a, b)) && !out.bridges.contains(&(b, a)) {
                    out.bridges.push((a, b));
                }
            }
            _ if held.is_none() => out.prims.extend(line),
            _ => {}
        }
    }
}

/// The fields of a connection point as the texts beside it: its designation, then `FIELD: value`, a value left open as
/// a word.
fn pin_rows(fields: &HashMap<String, String>) -> Vec<String> {
    let name = field(fields, "DESIGNATION");
    let tagged = PIN_FIELDS.iter().any(|tag| name.trim_start().starts_with(&format!("{tag}:")));
    let first = if name.trim().is_empty() || tagged { format!("DESIGNATION: {name}") } else { name };
    let shown = PIN_FIELDS.into_iter().filter(|tag| !matches!(*tag, "DESIGNATION" | "INDEX")).map(|tag| {
        let value = field(fields, tag);
        let value = match (tag, value.as_str()) {
            ("DESIGNATION_SIDE", "") => "auto".into(),
            ("CONTACT_DIRECTION", "") => "all".into(),
            ("CONTACT_DIRECTION", bits) => bits.parse::<u8>().map_or(value.clone(), |bits| {
                DIRECTIONS.iter().filter(|(_, bit)| bits & bit != 0).map(|(word, _)| *word).collect::<Vec<_>>().join(" ")
            }),
            ("INTERNAL", "1") => "yes".into(),
            ("INTERNAL", _) => "no".into(),
            ("FLUID_PORT", "") => "none".into(),
            _ => value,
        };
        format!("{tag}: {value}")
    });
    std::iter::once(first).chain(shown).collect()
}

/// The value of a field from the text a user wrote; none: not one of its values.
fn pin_value(tag: &str, written: &str) -> Option<String> {
    let word = written.to_lowercase();
    let known = |ok: bool| ok.then(|| word.clone());
    match (tag, word.as_str()) {
        ("DESIGNATION" | "WHEN", _) => Some(written.to_string()),
        ("DESIGNATION_SIDE", "" | "auto") | ("CONTACT_DIRECTION", "" | "all") | ("FLUID_PORT", "" | "none") => Some(String::new()),
        ("DESIGNATION_SIDE", _) => known(serde_json::from_value::<LabelSide>(word.as_str().into()).is_ok()),
        ("FLUID_PORT", _) => known(serde_json::from_value::<PortKind>(word.as_str().into()).is_ok()),
        ("INTERNAL", "yes" | "1") => Some("1".into()),
        ("INTERNAL", "" | "no" | "0") => Some("0".into()),
        ("CONTACT_DIRECTION", _) => {
            let bit = |w: &str| DIRECTIONS.iter().find(|(name, _)| *name == w).map(|(_, bit)| *bit);
            let bits = word.split([' ', ',']).filter(|w| !w.is_empty()).map(bit).collect::<Option<Vec<u8>>>()?;
            Some(bits.into_iter().fold(0, |all, bit| all | bit).to_string()).filter(|v| v != "0")
        }
        _ => None,
    }
}

/// Takes what was changed in the texts of a connection point (`inner`: the content of its group) into its `fields`;
/// gives how many texts have a value their field does not know, which keeps the one it had.
fn take_pin_texts(fields: &mut HashMap<String, String>, inner: &str) -> usize {
    let Ok(svg) = read_svg(&format!("<svg>{inner}</svg>")) else { return 0 };
    let written = pin_rows(fields);
    let mut unknown = 0;
    for e in &svg.elements {
        let SvgShape::Prim(Prim2d::Text { text, .. }) = &e.shape else { continue };
        let text = text.trim();
        if written.iter().any(|row| row.trim() == text) {
            continue;
        }
        let tagged = PIN_FIELDS.into_iter().find_map(|tag| Some((tag, text.strip_prefix(tag)?.strip_prefix(':')?.trim())));
        let (tag, value) = tagged.unwrap_or(("DESIGNATION", text));
        match pin_value(tag, value) {
            Some(value) => {
                fields.insert(tag.to_string(), value);
            }
            None => unknown += 1,
        }
    }
    unknown
}

/// The line width of a graphic; 0: the usual one, or none.
fn line_width(prim: &Prim) -> f32 {
    match prim {
        Prim::Line { width, .. } | Prim::Poly { width, .. } | Prim::Path { width, .. } | Prim::Circle { width, .. } => *width,
        Prim::When { draw, .. } => line_width(draw),
        _ => 0.0,
    }
}

fn comes_back(prim: &Prim, drawn: &str) -> bool {
    let Ok(svg) = read_svg(&format!("<svg>{drawn}</svg>")) else { return false };
    matches!(&svg.elements[..], [e] if graphic(e, true).as_ref() == Some(prim))
}

/// The colour of a paint; the line colour is black.
pub(crate) fn hex(color: Option<[u8; 3]>) -> String {
    let [r, g, b] = color.unwrap_or_default();
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// The attributes of the outline and the fill of a shape.
pub(crate) fn look(color: Option<[u8; 3]>, width: f32, dash: Dash, fill: Option<Paint>) -> String {
    let filled = fill.map_or("none".into(), |paint| hex(paint.fill_color.or(color)));
    if fill.is_some_and(|paint| paint.no_stroke) {
        return format!("fill=\"{filled}\" stroke=\"none\"");
    }
    let pattern = crate::graphics::find_line_type(&[], dash.name()).map(|t| t.pattern.iter().map(|v| v.abs().to_string()).collect::<Vec<_>>().join(" "));
    let dashes = pattern.filter(|v| !v.is_empty()).map_or(String::new(), |v| format!(" stroke-dasharray=\"{v}\""));
    format!("fill=\"{filled}\" stroke=\"{}\" stroke-width=\"{}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"{dashes}", hex(color), if width > 0.0 { width } else { SYMBOL_W })
}

/// A graphic as the elements other programs show.
pub(crate) fn plain(prim: &Prim) -> String {
    match prim {
        Prim::Line { a, b, dashed, color, width } => {
            format!("<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" {}/>\n", a.x, a.y, b.x, b.y, look(*color, *width, *dashed, None))
        }
        Prim::Poly { pts, closed, fill, color, width, dashed, paint } | Prim::Path { pts, closed, fill, color, width, dashed, paint } => {
            let tag = if *closed { "polygon" } else { "polyline" };
            let points: Vec<String> = pts.iter().map(|q| format!("{},{}", q.x, q.y)).collect();
            format!("<{tag} points=\"{}\" {}/>\n", points.join(" "), look(*color, *width, *dashed, fill.then_some(*paint)))
        }
        Prim::Circle { c, r, fill, color, width, dashed, paint } => {
            format!("<circle cx=\"{}\" cy=\"{}\" r=\"{r}\" {}/>\n", c.x, c.y, look(*color, *width, *dashed, fill.then_some(*paint)))
        }
        Prim::Text { .. } | Prim::Field { .. } | Prim::PropertyBlock(_) => texts_of(prim).iter().map(text).collect(),
        Prim::Image { name, data, corners } | Prim::PartPicture { name, data, corners, .. } => {
            let file = Document { name: name.clone(), data: data.clone() };
            let mime = file.mime();
            if data.is_empty() || !mime.starts_with("image/") {
                let points: Vec<String> = corners.iter().map(|q| format!("{},{}", q.x, q.y)).collect();
                return format!("<polygon points=\"{}\" {}/>\n", points.join(" "), look(None, 0.0, Dash::Dashed, None));
            }
            let (u, v) = (corners[1] - corners[0], corners[3] - corners[0]);
            format!(
                "<image width=\"1\" height=\"1\" preserveAspectRatio=\"none\" transform=\"matrix({} {} {} {} {} {})\" {PICTURE}=\"{}\" href=\"data:{mime};base64,{}\"/>\n",
                u.x, u.y, v.x, v.y, corners[0].x, corners[0].y, esc(name), **data
            )
        }
        Prim::When { draw, .. } => plain(draw),
    }
}

/// A text at its baseline, turned about its place.
fn text(t: &SymbolText) -> String {
    let (style, down) = (&t.style, t.style.size * baseline(VAnchor::Middle));
    let anchor = match style.h {
        Anchor::Left => "start",
        Anchor::Center => "middle",
        Anchor::Right => "end",
    };
    // SVG rotates clockwise, the angle of a text is counter-clockwise.
    let (place, y) = if style.angle == 0.0 && style.width == 1.0 {
        (format!("x=\"{}\"", t.pos.x), t.pos.y + down)
    } else {
        (format!("transform=\"translate({} {}) rotate({}) scale({} 1)\" x=\"0\"", t.pos.x, t.pos.y, -style.angle, style.width), down)
    };
    format!(
        "<text {place} y=\"{y}\" font-size=\"{}\" text-anchor=\"{anchor}\" fill=\"{}\" xml:space=\"preserve\">{}</text>\n",
        em(style.size, ARIAL_CAP),
        hex(t.color),
        esc(&t.text)
    )
}

/// The colours CSS has names for; any other name is the line colour.
#[rustfmt::skip]
const NAMES: [(&str, [u8; 3]); 147] = [
    ("aliceblue", [240, 248, 255]), ("antiquewhite", [250, 235, 215]), ("aqua", [0, 255, 255]), ("aquamarine", [127, 255, 212]),
    ("azure", [240, 255, 255]), ("beige", [245, 245, 220]), ("bisque", [255, 228, 196]), ("blanchedalmond", [255, 235, 205]),
    ("blue", [0, 0, 255]), ("blueviolet", [138, 43, 226]), ("brown", [165, 42, 42]), ("burlywood", [222, 184, 135]),
    ("cadetblue", [95, 158, 160]), ("chartreuse", [127, 255, 0]), ("chocolate", [210, 105, 30]), ("coral", [255, 127, 80]),
    ("cornflowerblue", [100, 149, 237]), ("cornsilk", [255, 248, 220]), ("crimson", [220, 20, 60]), ("cyan", [0, 255, 255]),
    ("darkblue", [0, 0, 139]), ("darkcyan", [0, 139, 139]), ("darkgoldenrod", [184, 134, 11]), ("darkgray", [169, 169, 169]),
    ("darkgreen", [0, 100, 0]), ("darkgrey", [169, 169, 169]), ("darkkhaki", [189, 183, 107]), ("darkmagenta", [139, 0, 139]),
    ("darkolivegreen", [85, 107, 47]), ("darkorange", [255, 140, 0]), ("darkorchid", [153, 50, 204]), ("darkred", [139, 0, 0]),
    ("darksalmon", [233, 150, 122]), ("darkseagreen", [143, 188, 143]), ("darkslateblue", [72, 61, 139]), ("darkslategray", [47, 79, 79]),
    ("darkslategrey", [47, 79, 79]), ("darkturquoise", [0, 206, 209]), ("darkviolet", [148, 0, 211]), ("deeppink", [255, 20, 147]),
    ("deepskyblue", [0, 191, 255]), ("dimgray", [105, 105, 105]), ("dimgrey", [105, 105, 105]), ("dodgerblue", [30, 144, 255]),
    ("firebrick", [178, 34, 34]), ("floralwhite", [255, 250, 240]), ("forestgreen", [34, 139, 34]), ("fuchsia", [255, 0, 255]),
    ("gainsboro", [220, 220, 220]), ("ghostwhite", [248, 248, 255]), ("gold", [255, 215, 0]), ("goldenrod", [218, 165, 32]),
    ("gray", [128, 128, 128]), ("green", [0, 128, 0]), ("greenyellow", [173, 255, 47]), ("grey", [128, 128, 128]),
    ("honeydew", [240, 255, 240]), ("hotpink", [255, 105, 180]), ("indianred", [205, 92, 92]), ("indigo", [75, 0, 130]),
    ("ivory", [255, 255, 240]), ("khaki", [240, 230, 140]), ("lavender", [230, 230, 250]), ("lavenderblush", [255, 240, 245]),
    ("lawngreen", [124, 252, 0]), ("lemonchiffon", [255, 250, 205]), ("lightblue", [173, 216, 230]), ("lightcoral", [240, 128, 128]),
    ("lightcyan", [224, 255, 255]), ("lightgoldenrodyellow", [250, 250, 210]), ("lightgray", [211, 211, 211]), ("lightgreen", [144, 238, 144]),
    ("lightgrey", [211, 211, 211]), ("lightpink", [255, 182, 193]), ("lightsalmon", [255, 160, 122]), ("lightseagreen", [32, 178, 170]),
    ("lightskyblue", [135, 206, 250]), ("lightslategray", [119, 136, 153]), ("lightslategrey", [119, 136, 153]), ("lightsteelblue", [176, 196, 222]),
    ("lightyellow", [255, 255, 224]), ("lime", [0, 255, 0]), ("limegreen", [50, 205, 50]), ("linen", [250, 240, 230]),
    ("magenta", [255, 0, 255]), ("maroon", [128, 0, 0]), ("mediumaquamarine", [102, 205, 170]), ("mediumblue", [0, 0, 205]),
    ("mediumorchid", [186, 85, 211]), ("mediumpurple", [147, 112, 219]), ("mediumseagreen", [60, 179, 113]), ("mediumslateblue", [123, 104, 238]),
    ("mediumspringgreen", [0, 250, 154]), ("mediumturquoise", [72, 209, 204]), ("mediumvioletred", [199, 21, 133]), ("midnightblue", [25, 25, 112]),
    ("mintcream", [245, 255, 250]), ("mistyrose", [255, 228, 225]), ("moccasin", [255, 228, 181]), ("navajowhite", [255, 222, 173]),
    ("navy", [0, 0, 128]), ("oldlace", [253, 245, 230]), ("olive", [128, 128, 0]), ("olivedrab", [107, 142, 35]),
    ("orange", [255, 165, 0]), ("orangered", [255, 69, 0]), ("orchid", [218, 112, 214]), ("palegoldenrod", [238, 232, 170]),
    ("palegreen", [152, 251, 152]), ("paleturquoise", [175, 238, 238]), ("palevioletred", [219, 112, 147]), ("papayawhip", [255, 239, 213]),
    ("peachpuff", [255, 218, 185]), ("peru", [205, 133, 63]), ("pink", [255, 192, 203]), ("plum", [221, 160, 221]),
    ("powderblue", [176, 224, 230]), ("purple", [128, 0, 128]), ("rebeccapurple", [102, 51, 153]), ("red", [255, 0, 0]),
    ("rosybrown", [188, 143, 143]), ("royalblue", [65, 105, 225]), ("saddlebrown", [139, 69, 19]), ("salmon", [250, 128, 114]),
    ("sandybrown", [244, 164, 96]), ("seagreen", [46, 139, 87]), ("seashell", [255, 245, 238]), ("sienna", [160, 82, 45]),
    ("silver", [192, 192, 192]), ("skyblue", [135, 206, 235]), ("slateblue", [106, 90, 205]), ("slategray", [112, 128, 144]),
    ("slategrey", [112, 128, 144]), ("snow", [255, 250, 250]), ("springgreen", [0, 255, 127]), ("steelblue", [70, 130, 180]),
    ("tan", [210, 180, 140]), ("teal", [0, 128, 128]), ("thistle", [216, 191, 216]), ("tomato", [255, 99, 71]),
    ("turquoise", [64, 224, 208]), ("violet", [238, 130, 238]), ("wheat", [245, 222, 179]), ("white", [255, 255, 255]),
    ("whitesmoke", [245, 245, 245]), ("yellow", [255, 255, 0]), ("yellowgreen", [154, 205, 50]),
];

/// The colour of a paint (lower case); none: black, the line colour, or one that is not known.
fn colour(paint: &str) -> Option<[u8; 3]> {
    let rgb = if let Some(hex) = paint.strip_prefix('#') {
        let digits = |i: usize, n: usize| hex.get(i..i + n).and_then(|d| u8::from_str_radix(d, 16).ok());
        match hex.len() {
            3 | 4 => [digits(0, 1)? * 17, digits(1, 1)? * 17, digits(2, 1)? * 17],
            6 | 8 => [digits(0, 2)?, digits(2, 2)?, digits(4, 2)?],
            _ => return None,
        }
    } else if let Some(args) = paint.strip_prefix("rgb(").or_else(|| paint.strip_prefix("rgba(")) {
        let channel = |v: &str| match v.strip_suffix('%') {
            Some(percent) => percent.parse::<f32>().ok().map(|v| v * 2.55),
            None => v.parse::<f32>().ok(),
        };
        let v: Vec<f32> = args.trim_end_matches(')').split([',', ' ', '/']).filter(|v| !v.is_empty()).take(3).map(channel).collect::<Option<_>>()?;
        let [r, g, b] = v[..] else { return None };
        [r, g, b].map(|c| c.round().clamp(0.0, 255.0) as u8)
    } else if let Some(args) = paint.strip_prefix("hsl(").or_else(|| paint.strip_prefix("hsla(")) {
        let number = |v: &str| v.trim_end_matches(['%', 'd', 'e', 'g']).parse::<f32>().ok();
        let v: Vec<f32> = args.trim_end_matches(')').split([',', ' ', '/']).filter(|v| !v.is_empty()).take(3).map(number).collect::<Option<_>>()?;
        let [h, s, l] = v[..] else { return None };
        let (s, l) = (s.clamp(0.0, 100.0) / 100.0, l.clamp(0.0, 100.0) / 100.0);
        [0.0, 8.0, 4.0].map(|n: f32| {
            let k = (n + h / 30.0).rem_euclid(12.0);
            ((l - s * l.min(1.0 - l) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0).round() as u8
        })
    } else {
        NAMES.iter().find(|(name, _)| *name == paint)?.1
    };
    (rgb != [0; 3]).then_some(rgb)
}

/// The line type of the strokes and gaps of an outline.
fn dash(pattern: &[f32], width: f32) -> Dash {
    if pattern.len() < 2 || pattern.iter().sum::<f32>() <= 0.0 {
        return if pattern.iter().any(|v| *v > 0.0) { Dash::Dashed } else { Dash::Solid };
    }
    let strokes: Vec<f32> = pattern.iter().step_by(2).copied().collect();
    let longest = strokes.iter().copied().fold(0.0, f32::max);
    if longest <= width.max(0.01) && longest < pattern[1] {
        return Dash::Dotted;
    }
    match strokes.iter().filter(|v| **v < longest / 3.0).count() {
        0 => Dash::Dashed,
        1 => Dash::DashDot,
        _ => Dash::DashDotDot,
    }
}

/// A coordinate that was calculated, without the last digits of the calculation.
fn rounded(v: f32) -> f32 {
    (f64::from(v) * 1e4).round() as f32 / 1e4
}

/// An element of a drawing as a graphic; `own`: of a drawing [`symbol_svg`] wrote, where the usual line width is none.
/// None for what is not seen and for a picture that is not in the drawing.
pub(crate) fn graphic(e: &SvgElement, own: bool) -> Option<Prim> {
    let at = |q: &[f32; 2]| p(q[0], q[1]);
    let prim = match &e.shape {
        SvgShape::Data { .. } => return None,
        SvgShape::Image { corners, href } => {
            let data: String = href.strip_prefix("data:")?.split_once(";base64,")?.1.split_whitespace().collect();
            // Its type is known by its name.
            let name = e.data.get(PICTURE).cloned().unwrap_or_else(|| if href.starts_with("data:image/jp") { "image.jpg".into() } else { "image.png".into() });
            let file = Document { name: name.clone(), data: data.into() };
            crate::graphics::image_pixels(&file.bytes().ok()?).filter(|[w, h]| *w > 0 && *h > 0)?;
            return Some(Prim::Image { name, data: file.data, corners: corners.map(|q| p(rounded(q[0]), rounded(q[1]))) });
        }
        SvgShape::Prim(prim) => prim,
    };
    if let Prim2d::Text { pos, text, size } = prim {
        let size = rounded(size * ARIAL_CAP);
        let angle = Some(rounded(-e.angle)).filter(|a| *a != 0.0);
        let anchor = match e.anchor.as_deref() {
            Some("middle") => Anchor::Center,
            Some("end") => Anchor::Right,
            _ => Anchor::Left,
        };
        let q = at(pos) - crate::text::rotate(p(0.0, size * baseline(VAnchor::Middle)), angle.unwrap_or_default());
        return Some(Prim::Text { pos: p(rounded(q.x), rounded(q.y)), text: text.clone(), size, anchor, angle, color: e.fill.as_deref().and_then(colour), width_factor: rounded(e.stretch) });
    }
    // A shape without a fill given is black, a line has none.
    let ink = e.fill.as_deref().unwrap_or("black");
    let has_area = match prim {
        Prim2d::Line { .. } => false,
        Prim2d::Polyline { pts, .. } => pts.len() > 2,
        _ => true,
    };
    let filled = has_area && !matches!(ink, "none" | "transparent");
    // Without a stroke given only a line has one.
    let no_stroke = match e.stroke.as_deref() {
        Some(stroke) => matches!(stroke, "none" | "transparent"),
        None => !matches!(prim, Prim2d::Line { .. }),
    };
    if no_stroke && !filled {
        return None;
    }
    // A gradient or pattern is no colour: its shape keeps the outline.
    let fill = filled && !ink.starts_with("url(");
    let inside = colour(ink);
    let no_stroke = no_stroke && fill;
    let color = if no_stroke { inside } else { e.stroke.as_deref().and_then(colour) };
    let paint = if fill { Paint { fill_color: (inside != color).then(|| inside.unwrap_or_default()), no_stroke } } else { Paint::default() };
    let width = e.width.filter(|w| !no_stroke && *w > 0.0).unwrap_or(0.0);
    let dashed = if no_stroke { Dash::Solid } else { dash(&e.dash, width) };
    let width = if own && (width - SYMBOL_W).abs() < 1e-6 { 0.0 } else { width };
    Some(match prim {
        Prim2d::Line { a, b } => Prim::Line { a: at(a), b: at(b), dashed, color, width },
        Prim2d::Circle { c, r, .. } => Prim::Circle { c: at(c), r: *r, fill, color, width, dashed, paint },
        Prim2d::Rect { min, max, .. } => Prim::Poly { pts: vec![at(min), p(max[0], min[1]), at(max), p(min[0], max[1])], closed: true, fill, color, width, dashed, paint },
        Prim2d::Polyline { pts, closed, .. } => Prim::Poly { pts: pts.iter().map(at).collect(), closed: *closed, fill, color, width, dashed, paint },
        Prim2d::Text { .. } => return None,
    })
}

/// An element of a drawing as graphics ([`graphic`]). A shape with holes is one outline that leaves them out, and the
/// lines along its rings.
fn graphics(e: &SvgElement, own: bool) -> Vec<Prim> {
    match graphic(e, own) {
        Some(Prim::Poly { pts, fill: true, color, width, dashed, paint, .. }) if !e.holes.is_empty() => {
            let holes = holes(e);
            let inside = Paint { no_stroke: true, ..Paint::default() };
            let mut out = vec![Prim::Poly { pts: crate::model::region::joined(&pts, &holes), closed: true, fill: true, color: paint.fill_color.or(color).filter(|c| *c != [0; 3]), width: 0.0, dashed: Dash::Solid, paint: inside }];
            if !paint.no_stroke {
                out.extend(std::iter::once(pts).chain(holes).map(|pts| Prim::Poly { pts, closed: true, fill: false, color, width, dashed, paint: Paint::default() }));
            }
            out
        }
        prim => prim.into_iter().collect(),
    }
}

/// The rings the fill of a shape leaves out.
pub(crate) fn holes(e: &SvgElement) -> Vec<Vec<P>> {
    e.holes.iter().map(|ring| ring.iter().map(|q| p(q[0], q[1])).collect()).collect()
}

/// Whether the content of a file is an SVG drawing.
pub fn is_svg(bytes: &[u8]) -> bool {
    std::str::from_utf8(bytes).is_ok_and(|text| text.contains("<svg"))
}

/// An SVG drawing as a symbol, in mm. One [`symbol_svg`] wrote gives the whole symbol in its coordinates, also when another
/// program changed it; any other has its true size and the least corner of its graphics at the origin.
pub fn symbol_parts(text: &str) -> Result<SymbolParts, String> {
    let (mut parts, unmeasured) = measured_parts(text)?;
    if unmeasured > 0 && parts.prims.is_empty() && parts.pins.is_empty() && parts.settings.is_empty() {
        return Err(tr_fmt!("The change gives {} a value that is not a finite number", "symbols"));
    }
    parts.skipped += unmeasured;
    Ok(parts)
}

/// [`symbol_parts`], with how many elements were left out for a measure no project file can hold; a drawing of nothing else
/// has no parts.
pub(crate) fn measured_parts(text: &str) -> Result<(SymbolParts, usize), String> {
    // Pictures are in the drawing itself.
    let limit = MAX_SYMBOL_BYTES;
    if text.len() > limit {
        return Err(tr_fmt!("The drawing has more than {} MB", limit >> 20));
    }
    // A drawing of a symbol is in mm, also when another program took its size out.
    let svg = if text.contains(SYMBOL) { read_svg(text) } else { read_svg_true_size(text) };
    let svg = svg.map_err(|_| tr("The file is not an SVG drawing").to_string())?;
    if svg.elements.len() > MAX_OBJECTS {
        return Err(tr_fmt!("The drawing has more than {} objects", MAX_OBJECTS));
    }
    let settings: Option<HashMap<String, String>> = svg.root.get(SYMBOL).and_then(|v| serde_json::from_str(v).ok());
    let own = settings.is_some();
    let mut out = SymbolParts { settings: settings.unwrap_or_default(), ..Default::default() };
    let (mut pins, mut lines) = (Vec::new(), Vec::new());
    for e in svg.elements.iter().filter(|e| e.layer.as_deref() != Some(GUIDES)) {
        if let Some(line) = bridge_line(e) {
            lines.push(line);
            continue;
        }
        let SvgShape::Data { at: [x, y], inner } = &e.shape else {
            let drawn = graphics(e, own);
            if drawn.is_empty() && matches!(e.shape, SvgShape::Image { .. }) {
                out.skipped += 1;
            }
            out.prims.extend(drawn);
            continue;
        };
        let place = p(*x, *y);
        if let Some(fields) = e.data.get(SVG_PIN) {
            let Ok(mut fields) = serde_json::from_str::<HashMap<String, String>>(fields) else {
                out.skipped += 1;
                continue;
            };
            out.skipped += take_pin_texts(&mut fields, inner);
            pins.push((field(&fields, "INDEX").parse().unwrap_or(usize::MAX), place, fields));
        } else if let Some(mut prim) = e.data.get(SVG_GRAPHIC).and_then(|v| read_measures::<Prim>(v)) {
            translate(&mut prim, place);
            out.prims.push(prim);
        } else {
            out.skipped += 1;
        }
    }
    out.take_pins(pins);
    take_bridges(&mut out, lines);
    out.follow_pins();
    if out.prims.is_empty() && out.pins.is_empty() && !own && svg.unmeasured == 0 {
        return Err(tr("The file is not an SVG drawing").to_string());
    }
    let least = extent(&out.prims, &out.pins);
    if !own && out.pins.is_empty() && least.is_valid() {
        out.prims.iter_mut().for_each(|prim| translate(prim, -least.min));
    }
    Ok((out, svg.unmeasured))
}

#[cfg(test)]
mod tests;
