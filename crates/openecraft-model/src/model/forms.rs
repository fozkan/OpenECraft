//! Data of `crate::forms` that the project file holds (see `docs/architecture.md`).

use crate::model::ReportKind;
use crate::geom::P;
use super::ReportId;
use super::document::Document;
use super::properties::ObjectClass;
use crate::properties::DerivedKind;
use crate::symbols::Anchor;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use openecraft_i18n::{tr, tr_const};
use crate::geom::p;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Forms {
    /// Title blocks defined for the project.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub title_blocks: Vec<Form>,
    /// Title block of pages that do not choose one; empty: the standard one.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub default_title_block: String,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub reports: BTreeMap<ReportId, ReportForm>,
    /// Named report forms.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub schemes: Vec<ReportScheme>,
    /// Reports of the project made of formats (roadmap 3.20), published beside the
    /// built-in ones under their names.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub report_defs: Vec<ReportDef>,
    /// Views of the project (roadmap 2.41), listed beside the shipped ones under their names.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub view_defs: Vec<ViewDef>,
    /// Plot frames defined for the project.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub frames: Vec<super::frame::PlotFrame>,
    /// Plot frame of pages that do not choose one; empty: A3 landscape.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub default_frame: String,
    /// Title blocks by page type (`schematic`, `report` …, `crate::forms::PAGE_TYPES`)
    /// for pages that do not choose one; before the plot frame's and the project default.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub page_type_title_blocks: BTreeMap<String, String>,
    /// Stamp drawn across every page while the project is not released.
    #[serde(skip_serializing_if = "Stamp::is_off")]
    pub stamp: Stamp,
}

impl Forms {
    /// Whether `self` and `other` hold the same forms, a measure that is not a number too (of a plot frame, the stamp
    /// or a report form): `==` never finds such forms equal to themselves.
    pub fn same(&self, other: &Forms) -> bool {
        self == other
            || (self.frames.len() == other.frames.len()
                && self.frames.iter().zip(&other.frames).all(|(a, b)| a.same(b))
                && self.float_bits() == other.float_bits()
                && self.bare() == other.bare())
    }

    /// The report forms of the project and of its schemes.
    fn report_forms(&self) -> impl Iterator<Item = &ReportForm> {
        self.reports.values().chain(self.schemes.iter().map(|s| &s.form))
    }

    /// The measures of the stamp, the report forms and the report definitions, as bits.
    fn float_bits(&self) -> Vec<u32> {
        let mut out = vec![self.stamp.size.to_bits(), self.stamp.angle.to_bits()];
        for f in self.report_forms() {
            out.push(f.text_size.to_bits());
            out.extend(f.widths.values().map(|w| w.to_bits()));
        }
        out.extend(self.report_defs.iter().flat_map(|d| &d.columns).map(|c| c.width.to_bits()));
        out
    }

    /// The forms without plot frames and without the measures of [`Forms::float_bits`].
    fn bare(&self) -> Forms {
        let mut f = Forms { frames: Vec::new(), ..self.clone() };
        f.stamp.size = 0.0;
        f.stamp.angle = 0.0;
        let zero = |r: &mut ReportForm| {
            r.text_size = 0.0;
            r.widths.values_mut().for_each(|w| *w = 0.0);
        };
        f.reports.values_mut().for_each(zero);
        f.schemes.iter_mut().for_each(|s| zero(&mut s.form));
        f.report_defs.iter_mut().flat_map(|d| &mut d.columns).for_each(|c| c.width = 0.0);
        f
    }
}

/// A large text across the pages that follows the revision workflow, e.g. "DRAFT"
/// while a revision is being prepared; texts take placeholders, empty: no stamp.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stamp {
    /// While a revision is a draft (also before the first release).
    pub draft: String,
    /// While a revision is in review (or was rejected).
    pub review: String,
    /// When the revision in review is approved but not released yet.
    pub approved: String,
    /// When every revision is released.
    pub released: String,
    /// Text height in mm; 0: fitted to the page.
    pub size: f32,
    /// Degrees, counter-clockwise.
    pub angle: f32,
    pub color: [u8; 3],
}

impl Default for Stamp {
    fn default() -> Self {
        Stamp { draft: String::new(), review: String::new(), approved: String::new(), released: String::new(), size: 0.0, angle: 30.0, color: [230, 150, 150] }
    }
}

impl Stamp {
    pub fn is_off(&self) -> bool {
        [&self.draft, &self.review, &self.approved, &self.released].iter().all(|t| t.trim().is_empty())
    }
}

/// A named report form of one report, e.g. "Terminals for the workshop"; report
/// blocks choose it by name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReportScheme {
    pub name: String,
    pub kind: ReportId,
    pub form: ReportForm,
}

/// Layout of a report page.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReportForm {
    /// Heading of the page; empty: the name of the report.
    pub title: String,
    /// Columns shown, in this order (header names); empty: all columns.
    pub columns: Vec<String>,
    /// Rows per page; 0: the default.
    pub rows: usize,
    /// Only rows that pass all filters are shown.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub filters: Vec<RowFilter>,
    /// Sort order (first key first); empty: the order of the report.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sort: Vec<SortKey>,
    /// Column that groups the rows: report blocks start new pages for every value;
    /// empty: the first column.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub group: String,
    /// Values of the first shown column that repeat the row above are left blank.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub blank_repeats: bool,
    /// Relative column widths by header name (instead of the report's).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub widths: BTreeMap<String, f32>,
    /// Text size of the rows (mm); 0: fitted to the rows per page.
    pub text_size: f32,
    /// Drawn as a graphic (terminal and cable diagrams) instead of a table.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub graphic: bool,
    /// Drawn by the user's own form (form editor) instead of a table.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout: Option<FormLayout>,
    /// Columns summed in a total row below the last row (header names).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub totals: Vec<String>,
    /// Leaves out the sums the report makes itself (the prices of the parts list per
    /// currency); otherwise they are summed in the total row with the columns of `totals`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hide_sums: bool,
    /// Every second row shaded.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub shade_rows: bool,
    /// Columns whose value starts a new page of a report page whenever it differs from that of the row above.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub new_page: Vec<String>,
    /// Columns whose value, whenever it changes, stands in a heading above the rows (outermost first); the rows are
    /// sorted by them before [`ReportForm::sort`].
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub headings: Vec<String>,
    /// A row with the sums of the total row below the rows of every heading.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub subtotals: bool,
    /// The sums so far below the last row of a page that continues and above the first row of the next one.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub carry: bool,
    /// Alignment of columns by header name (default: left).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub align: BTreeMap<String, Anchor>,
}

/// A report form drawn by the user: graphics drawn once per page and a row drawing
/// repeated for every row of the page. Texts take the column names of the report as
/// placeholders (`{Terminal}`, `{Target}`; the English name or the one shown) besides
/// those of title blocks (`{project}`, `{page}` …). Coordinates in mm from the top
/// left corner of the drawing area of the plot frame.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FormLayout {
    /// Drawn once per page.
    pub header: Vec<FormItem>,
    /// Drawn for every row, relative to the row's origin.
    pub row: Vec<FormItem>,
    /// Origin of the first row.
    pub first_row: P,
    /// From one row to the next: downwards for lists, sideways to draw the rows
    /// side by side (e.g. terminals of a strip).
    pub step: P,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SortKey {
    pub column: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub descending: bool,
}

/// Keeps the rows whose cell in `column` passes (case-insensitive), or with `negated` those whose cell does not.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RowFilter {
    pub column: String,
    pub op: FilterOp,
    pub value: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub negated: bool,
    /// Kept in the form without filtering.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub inactive: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FilterOp {
    #[default]
    Contains,
    NotContains,
    Equals,
    NotEquals,
    StartsWith,
    Empty,
    NotEmpty,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Form {
    pub name: String,
    pub items: Vec<FormItem>,
}

/// When an element is drawn; the default: always.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Show {
    /// Drawn only when this text (with placeholders) is not empty, e.g. `{rev.2.name}`
    /// for a row of a revision table.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub filled: String,
    /// Drawn only on pages of these types (`schematic`, `report` …); empty: on all.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub page_types: Vec<String>,
}

impl Show {
    pub fn is_always(&self) -> bool {
        self.filled.trim().is_empty() && self.page_types.is_empty()
    }
}

/// Elements of title blocks and drawn forms. `color` replaces the frame or text
/// colour; `show` limits where the element is drawn.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum FormItem {
    Line {
        a: P,
        b: P,
        width: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<[u8; 3]>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        dashed: bool,
        #[serde(default, skip_serializing_if = "Show::is_always")]
        show: Show,
    },
    Rect {
        a: P,
        b: P,
        width: f32,
        #[serde(default)]
        fill: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<[u8; 3]>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        dashed: bool,
        #[serde(default, skip_serializing_if = "Show::is_always")]
        show: Show,
    },
    /// Text with placeholders. `label` texts are drawn in the frame colour;
    /// `max_width` > 0 shrinks long values to fit (by the widths of the letters as
    /// the exports draw them); `width_factor` narrows or widens the letters; `angle`
    /// in degrees, counter-clockwise.
    Text {
        pos: P,
        text: String,
        size: f32,
        anchor: Anchor,
        #[serde(default)]
        label: bool,
        #[serde(default)]
        max_width: f32,
        #[serde(default = "super::unit", skip_serializing_if = "super::is_unit")]
        width_factor: f32,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        bold: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        italic: bool,
        #[serde(default, skip_serializing_if = "is_zero")]
        angle: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<[u8; 3]>,
        #[serde(default, skip_serializing_if = "Show::is_always")]
        show: Show,
    },
    /// A bitmap fitted into the rectangle `a`..`b` keeping its aspect ratio, e.g.
    /// the company logo; without a picture the logo of the project.
    Image {
        a: P,
        b: P,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        picture: Option<Picture>,
        #[serde(default, skip_serializing_if = "Show::is_always")]
        show: Show,
    },
    /// A QR code of `size` mm with its top left corner at `a`; the text takes
    /// placeholders (e.g. a link to the project in the document management).
    Qr {
        a: P,
        size: f32,
        text: String,
        #[serde(default, skip_serializing_if = "Show::is_always")]
        show: Show,
    },
    /// A filled outline without the `holes` in it (a drawn logo, a HATCH of a CAD program), in the
    /// frame colour without a `color`.
    Area {
        pts: Vec<P>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        holes: Vec<Vec<P>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<[u8; 3]>,
        #[serde(default, skip_serializing_if = "Show::is_always")]
        show: Show,
    },
}

/// An embedded bitmap (PNG, JPEG) with its size in pixels.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Picture {
    pub file: Document,
    pub px: [u32; 2],
}

fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

impl Default for ReportScheme {
    fn default() -> Self {
        ReportScheme { name: String::new(), kind: ReportKind::DeviceList.into(), form: ReportForm::default() }
    }
}

impl RowFilter {
    pub fn passes(&self, cell: &str) -> bool {
        self.inactive || self.matches(cell) != self.negated
    }

    fn matches(&self, cell: &str) -> bool {
        let (c, v) = (cell.to_lowercase(), self.value.trim().to_lowercase());
        match self.op {
            FilterOp::Contains => c.contains(&v),
            FilterOp::NotContains => !c.contains(&v),
            FilterOp::Equals => c == v,
            FilterOp::NotEquals => c != v,
            FilterOp::StartsWith => c.starts_with(&v),
            FilterOp::Empty => c.trim().is_empty(),
            FilterOp::NotEmpty => !c.trim().is_empty(),
        }
    }
}

impl FilterOp {
    pub const ALL: [FilterOp; 7] =
        [FilterOp::Contains, FilterOp::NotContains, FilterOp::Equals, FilterOp::NotEquals, FilterOp::StartsWith, FilterOp::Empty, FilterOp::NotEmpty];

    pub fn title(self) -> &'static str {
        match self {
            FilterOp::Contains => tr("contains"),
            FilterOp::NotContains => tr("does not contain"),
            FilterOp::Equals => tr("is"),
            FilterOp::NotEquals => tr("is not"),
            FilterOp::StartsWith => tr("starts with"),
            FilterOp::Empty => tr("is empty"),
            FilterOp::NotEmpty => tr("is not empty"),
        }
    }

    /// Needs a value to compare with.
    pub fn has_value(self) -> bool {
        !matches!(self, FilterOp::Empty | FilterOp::NotEmpty)
    }
}

impl FormItem {
    pub fn kind_name(&self) -> &'static str {
        match self {
            FormItem::Line { .. } => tr("Line"),
            FormItem::Rect { .. } => tr("Rectangle"),
            FormItem::Text { .. } => tr("Text"),
            FormItem::Image { picture: Some(_), .. } => tr("Image"),
            FormItem::Image { picture: None, .. } => tr("Project logo"),
            FormItem::Qr { .. } => tr("QR code"),
            FormItem::Area { .. } => tr("Filled area"),
        }
    }

    pub fn line(a: P, b: P, width: f32) -> FormItem {
        FormItem::Line { a, b, width, color: None, dashed: false, show: Show::default() }
    }

    pub fn rect(a: P, b: P, width: f32, fill: bool) -> FormItem {
        FormItem::Rect { a, b, width, fill, color: None, dashed: false, show: Show::default() }
    }

    /// A plain text (no label, no limit, not rotated).
    pub fn text(pos: P, text: &str, size: f32, anchor: Anchor) -> FormItem {
        FormItem::Text { pos, text: text.into(), size, anchor, label: false, max_width: 0.0, width_factor: 1.0, bold: false, italic: false, angle: 0.0, color: None, show: Show::default() }
    }

    /// A label: a text in the frame colour.
    pub fn label(pos: P, text: &str, size: f32, max_width: f32) -> FormItem {
        let mut t = FormItem::text(pos, text, size, Anchor::Left);
        if let FormItem::Text { label, max_width: m, .. } = &mut t {
            (*label, *m) = (true, max_width);
        }
        t
    }

    pub fn image(a: P, b: P, picture: Option<Picture>) -> FormItem {
        FormItem::Image { a, b, picture, show: Show::default() }
    }

    pub fn qr(a: P, size: f32, text: &str) -> FormItem {
        FormItem::Qr { a, size, text: text.into(), show: Show::default() }
    }

    /// Where the element is drawn.
    pub fn show(&self) -> &Show {
        match self {
            FormItem::Line { show, .. } | FormItem::Rect { show, .. } | FormItem::Text { show, .. } | FormItem::Image { show, .. } | FormItem::Qr { show, .. } | FormItem::Area { show, .. } => show,
        }
    }

    pub fn show_mut(&mut self) -> &mut Show {
        match self {
            FormItem::Line { show, .. } | FormItem::Rect { show, .. } | FormItem::Text { show, .. } | FormItem::Image { show, .. } | FormItem::Qr { show, .. } | FormItem::Area { show, .. } => show,
        }
    }

    /// Corners of the area of an image or QR code.
    pub fn area(&self) -> Option<(P, P)> {
        match self {
            FormItem::Image { a, b, .. } => Some((p(a.x.min(b.x), a.y.min(b.y)), p(a.x.max(b.x), a.y.max(b.y)))),
            FormItem::Qr { a, size, .. } => Some((*a, *a + p(*size, *size))),
            _ => None,
        }
    }

    pub fn translate(&mut self, d: P) {
        match self {
            FormItem::Line { a, b, .. } | FormItem::Rect { a, b, .. } | FormItem::Image { a, b, .. } => {
                *a = *a + d;
                *b = *b + d;
            }
            FormItem::Text { pos, .. } | FormItem::Qr { a: pos, .. } => *pos = *pos + d,
            FormItem::Area { pts, holes, .. } => pts.iter_mut().chain(holes.iter_mut().flatten()).for_each(|q| *q = *q + d),
        }
    }
}

/// A report built from formats (roadmap 3.20): the objects of one kind that a filter
/// keeps, in the order of its sorts, with a column per format; objects equal in all its
/// group formats share one row. A project keeps its own in [`Forms::report_defs`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReportDef {
    pub name: String,
    pub title: String,
    pub root: ReportRoot,
    /// A format that gives true for the objects listed; empty: all of them.
    pub filter: String,
    /// A set of each object (`device_functions`, `connection_points[kind = "PE"]`) that gives a
    /// row per element, whose sorts, groups and columns are read at the element first and then at the
    /// object; empty: a row per object.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub each: String,
    /// Formats sorted by, first one first; objects equal in all keep their order.
    pub sorts: Vec<ReportSort>,
    /// Formats whose values together make one row of all objects that give them, in the
    /// place of the first of them; empty or all blank: a row per object.
    pub groups: Vec<String>,
    pub columns: Vec<ReportColumn>,
    /// A last row with the aggregates of all objects ([`ReportColumn::aggregate`]); none
    /// below no rows.
    pub total: bool,
    /// The name of a code step of a plugin that turns the table of the definition into the
    /// table shown; empty: none. The step makes the whole table of a definition that has nothing
    /// else ([`ReportDef::is_step`]).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub code: String,
}

impl ReportDef {
    /// Whether its code step makes the whole table: it has a step and no columns, formats or total row. Such a
    /// definition lists no objects and reads only what its step does.
    pub fn is_step(&self) -> bool {
        !self.code.is_empty() && !self.total && self.columns.is_empty() && self.formats().all(|f| f.trim().is_empty())
    }

    /// Its formats: the filter, the set of `each`, the sorts, the groups, the columns.
    pub fn formats(&self) -> impl Iterator<Item = &String> {
        [&self.filter, &self.each].into_iter().chain(self.sorts.iter().map(|s| &s.format)).chain(&self.groups).chain(self.columns.iter().map(|c| &c.format))
    }

    /// The format `i` of [`ReportDef::formats`] written for the object, with the place its own text begins: one read
    /// at the elements of `each` as a `map` over them, where its names are looked up as they are read.
    pub fn at_object(&self, i: usize, text: &str) -> (String, usize) {
        let each = self.each.trim();
        if i < 2 || each.is_empty() || text.trim().is_empty() {
            return (text.to_string(), 0);
        }
        // Line ends: a comment ends there.
        let before = format!("map({each}\n, (");
        (format!("{before}{text}{}", Self::AFTER), before.len())
    }

    /// What [`ReportDef::at_object`] writes after the text of a format at the elements.
    pub const AFTER: &'static str = "\n))";

    /// The name of its root or of an aggregate this version does not know: the definition does not run here.
    pub fn unknown(&self) -> Option<&str> {
        let root = match &self.root {
            ReportRoot::Unknown(name) => Some(name.as_str()),
            _ => None,
        };
        root.or_else(|| {
            self.columns.iter().find_map(|c| match &c.aggregate {
                Some(Aggregate::Unknown(name)) => Some(name.as_str()),
                _ => None,
            })
        })
    }

    /// [`ReportDef::formats`] to change, in the same order.
    pub fn formats_mut(&mut self) -> impl Iterator<Item = &mut String> {
        [&mut self.filter, &mut self.each].into_iter().chain(self.sorts.iter_mut().map(|s| &mut s.format)).chain(&mut self.groups).chain(self.columns.iter_mut().map(|c| &mut c.format))
    }
}

/// The kind of object a [`ReportDef`] has a row for.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportRoot {
    #[default]
    Page,
    Device,
    Function,
    Cable,
    Part,
    /// The nets of the analysis.
    Net,
    /// The PLC channels of the analysis, as the PLC assignment lists them.
    PlcChannel,
    /// The hoses of the analysis, as the hose list lists them.
    Hose,
    /// The rows of the tubing list: the hoses of one line type, size, part and medium.
    Tubing,
    /// The PCT loops of the analysis, as the PCT loop list lists them.
    PctLoop,
    /// The markers of the analysis, as the marking report lists them.
    Marker,
    /// The point-to-point connections of the analysis, as the connection list lists them.
    Connection,
    /// The terminals with what is connected on each side, as the terminal connections list them.
    Terminal,
    /// The plug pins with what is connected on each side, as the pin connections list them.
    PlugPin,
    /// The connection points of the devices with their connections, as the device connections list them.
    ConnectionPoint,
    /// The cores of the cables with both ends, as the cable connections list them.
    CableCore,
    /// The terminal strips with their terminals, spares, jumpers and parts, as the terminal strip overview lists them.
    TerminalStrip,
    /// The elements of the terminal strips on the rail, as the terminal line-up lists them.
    StripElement,
    /// The subsystems of the safety functions, each function closing with a row of its own, as the safety functions list them.
    Safety,
    /// The rules of the active rule sets with what they checked and what violates them, as the verification lists them.
    RuleCheck,
    /// The circuits of the inspection and test report, as it lists them.
    InspectionCircuit,
    /// The sources of SELV, PELV and separated circuits, as the inspection and test report lists them.
    InspectionSource,
    /// The data, the visual inspection and the verdict of the inspection and test report, as its summary lists them.
    InspectionItem,
    /// The loads of the mains, the load of each protective device, then the sums, as the load calculation lists them.
    Load,
    /// The devices each power supply feeds, each supply closing with its sum, as the load budget lists them.
    PowerSupplyLoad,
    /// The switchgear assemblies of the layout, as the assembly ratings list them.
    Assembly,
    /// The wires, cables and tubes routed in 3D, as the routing list lists them.
    Route,
    /// The bundles of the 3D routing, as the bundle list lists them.
    Bundle,
    /// The field cables planned through the route network, as the field cable routing lists them.
    FieldCable,
    /// The bonding conductors, then the bonding points, as the equipotential bonding lists them.
    Bonding,
    /// The numbering units of the connections (`wirenum::units`), each by its first wire
    /// ([`crate::properties::Object::Wire`]): what the Connections pane lists. Views only, so not in
    /// [`ReportRoot::ALL`].
    WireUnit,
    /// The messages of the project check, each by the key of its finding
    /// ([`crate::properties::Object::Issue`]): what the Messages pane lists. Views only.
    Issue,
    /// The comments of the review that are not deleted, each by its id
    /// ([`crate::properties::Object::Comment`]): what the Review pane lists. Views only.
    Comment,
    /// The places of the PLC cards: the channels placed and those no symbol stands for
    /// ([`crate::properties::Object::Place`], as the rows of the next two), what the PLC pane
    /// lists. Views only.
    PlcPoint,
    /// The terminals and the spare terminals of the terminal strips, what the Strips / plugs pane
    /// lists. Views only.
    StripTerminal,
    /// The pins of the plugs and the unused pins of their parts, what the Strips / plugs pane
    /// lists. Views only.
    PlugContact,
    /// The sides of the pins of the plugs, one row for the male and one for the female side, what the
    /// list of the Strips / plugs pane and the plug window show. Views only.
    PlugSide,
    /// What the project defines and no symbol stands for yet: free PLC channels, functions of the
    /// parts, potentials (keyed by [`crate::properties::Object::Place`]), what the Unplaced pane
    /// lists. Views only.
    Unplaced,
    /// The harnesses with their connectors, wires, protections, fixings and parts, what the Harness navigator
    /// lists. Views only.
    HarnessItem,
    /// The name of a kind of a newer version, saved as it was read: refusing it would keep the whole
    /// project from being opened for one definition. New kinds therefore are plain names.
    #[serde(untagged)]
    Unknown(String),
}

impl ReportRoot {
    /// The kinds this version knows, in the order they are offered; a new one is entered here and in
    /// [`ReportRoot::title`].
    pub const ALL: &'static [ReportRoot] = &[ReportRoot::Page, ReportRoot::Device, ReportRoot::Function, ReportRoot::Cable, ReportRoot::Part, ReportRoot::Net, ReportRoot::PlcChannel, ReportRoot::Hose, ReportRoot::Tubing, ReportRoot::PctLoop, ReportRoot::Marker, ReportRoot::Connection, ReportRoot::Terminal, ReportRoot::PlugPin, ReportRoot::ConnectionPoint, ReportRoot::CableCore, ReportRoot::Route, ReportRoot::Bundle, ReportRoot::FieldCable, ReportRoot::Bonding, ReportRoot::TerminalStrip, ReportRoot::StripElement, ReportRoot::Safety, ReportRoot::RuleCheck, ReportRoot::InspectionCircuit, ReportRoot::InspectionSource, ReportRoot::InspectionItem, ReportRoot::Load, ReportRoot::PowerSupplyLoad, ReportRoot::Assembly];

    /// The name of the kind as it is shown; that of a newer version as it is stored.
    pub fn title(&self) -> &str {
        match self {
            ReportRoot::Page => tr("Pages"),
            ReportRoot::Device => tr("Devices"),
            ReportRoot::Function => tr("Functions"),
            ReportRoot::Cable => tr("Cables"),
            ReportRoot::Part => tr("Parts"),
            ReportRoot::Net => tr("Nets"),
            ReportRoot::PlcChannel => tr("PLC channels"),
            ReportRoot::Hose => tr("Hoses"),
            ReportRoot::Tubing => tr("Tubing"),
            ReportRoot::PctLoop => tr("PCT loops"),
            ReportRoot::Marker => tr("Markers"),
            ReportRoot::Connection => tr("Connections"),
            ReportRoot::Terminal => tr("Terminals"),
            ReportRoot::PlugPin => tr("Plug pins"),
            ReportRoot::ConnectionPoint => tr("Connection points"),
            ReportRoot::CableCore => tr("Cores"),
            ReportRoot::TerminalStrip => tr("Terminal strips"),
            ReportRoot::StripElement => tr("Strip elements"),
            ReportRoot::Safety => tr("Safety functions"),
            ReportRoot::RuleCheck => tr("Rule checks"),
            ReportRoot::InspectionCircuit => tr("Inspection and test report"),
            ReportRoot::InspectionSource => tr("SELV, PELV and separation"),
            ReportRoot::InspectionItem => tr("Inspection and test report: summary"),
            ReportRoot::Load => tr("Loads"),
            ReportRoot::PowerSupplyLoad => tr("Power supply load budget"),
            ReportRoot::Assembly => tr("Assembly ratings (IEC 61439)"),
            ReportRoot::Route => tr("Wires, cables and tubes"),
            ReportRoot::Bundle => tr("Bundles"),
            ReportRoot::FieldCable => tr("Field cables"),
            ReportRoot::Bonding => tr("Equipotential bonding"),
            ReportRoot::WireUnit => tr("Numbering units"),
            ReportRoot::Issue => tr("Messages"),
            ReportRoot::Comment => tr("Comments"),
            ReportRoot::PlcPoint => tr("PLC channels"),
            ReportRoot::StripTerminal => tr("Terminals"),
            ReportRoot::PlugContact => tr("Plug pins"),
            ReportRoot::PlugSide => tr("Plug sides"),
            ReportRoot::Unplaced => tr("Unplaced"),
            ReportRoot::HarnessItem => tr("Harnesses"),
            ReportRoot::Unknown(name) => name,
        }
    }

    /// The kind of object whose properties the formats of a definition read; none for rows of the analysis, which have
    /// names of their own ([`DerivedKind::names`]), and for a root of a newer version.
    pub fn class(&self) -> Option<ObjectClass> {
        Some(match self {
            ReportRoot::Page => ObjectClass::Page,
            ReportRoot::Device => ObjectClass::Device,
            ReportRoot::Function => ObjectClass::Function,
            ReportRoot::Cable => ObjectClass::Cable,
            ReportRoot::Part => ObjectClass::Part,
            ReportRoot::Net | ReportRoot::PlcChannel | ReportRoot::Hose | ReportRoot::Tubing | ReportRoot::PctLoop | ReportRoot::Marker | ReportRoot::Connection | ReportRoot::Terminal | ReportRoot::PlugPin | ReportRoot::ConnectionPoint
            | ReportRoot::CableCore
            | ReportRoot::Route
            | ReportRoot::Bundle
            | ReportRoot::FieldCable
            | ReportRoot::Bonding
            | ReportRoot::TerminalStrip
            | ReportRoot::StripElement
            | ReportRoot::Safety
            | ReportRoot::RuleCheck
            | ReportRoot::InspectionCircuit
            | ReportRoot::InspectionSource
            | ReportRoot::InspectionItem
            | ReportRoot::Load
            | ReportRoot::PowerSupplyLoad
            | ReportRoot::Assembly
            | ReportRoot::WireUnit
            | ReportRoot::Issue
            | ReportRoot::Comment
            | ReportRoot::PlcPoint
            | ReportRoot::StripTerminal
            | ReportRoot::PlugContact
            | ReportRoot::PlugSide
            | ReportRoot::Unplaced
            | ReportRoot::HarnessItem
            | ReportRoot::Unknown(_) => return None,
        })
    }

    /// The rows come from an analysis of the project, not from the project alone.
    pub fn analysed(&self) -> bool {
        self.derived().is_some()
    }

    /// The kind of rows of the analysis it stands for.
    pub fn derived(&self) -> Option<DerivedKind> {
        match self {
            ReportRoot::Net => Some(DerivedKind::Net),
            ReportRoot::PlcChannel => Some(DerivedKind::PlcChannel),
            ReportRoot::Hose => Some(DerivedKind::Hose),
            ReportRoot::Tubing => Some(DerivedKind::Tubing),
            ReportRoot::PctLoop => Some(DerivedKind::Loop),
            ReportRoot::Marker => Some(DerivedKind::Marker),
            ReportRoot::Connection => Some(DerivedKind::Connection),
            ReportRoot::Terminal => Some(DerivedKind::Terminal),
            ReportRoot::PlugPin => Some(DerivedKind::PlugPin),
            ReportRoot::ConnectionPoint => Some(DerivedKind::ConnectionPoint),
            ReportRoot::CableCore => Some(DerivedKind::CableCore),
            ReportRoot::TerminalStrip => Some(DerivedKind::TerminalStrip),
            ReportRoot::StripElement => Some(DerivedKind::StripElement),
            ReportRoot::Safety => Some(DerivedKind::Safety),
            ReportRoot::RuleCheck => Some(DerivedKind::RuleCheck),
            ReportRoot::InspectionCircuit => Some(DerivedKind::InspectionCircuit),
            ReportRoot::InspectionSource => Some(DerivedKind::InspectionSource),
            ReportRoot::InspectionItem => Some(DerivedKind::InspectionItem),
            ReportRoot::Load => Some(DerivedKind::Load),
            ReportRoot::PowerSupplyLoad => Some(DerivedKind::PowerSupplyLoad),
            ReportRoot::Assembly => Some(DerivedKind::Assembly),
            ReportRoot::Route => Some(DerivedKind::Route),
            ReportRoot::Bundle => Some(DerivedKind::Bundle),
            ReportRoot::FieldCable => Some(DerivedKind::FieldCable),
            ReportRoot::Bonding => Some(DerivedKind::Bonding),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReportSort {
    pub format: String,
    pub descending: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReportColumn {
    /// Shown as it is, but a header of a shipped definition, borrowed from the catalog, is
    /// translated where the table is shown.
    pub header: std::borrow::Cow<'static, str>,
    pub format: String,
    /// Relative width; 0: 1.
    pub width: f32,
    /// Left out when it is empty in every row.
    pub optional: bool,
    /// How the values of the objects of a row are combined; none: the first object's.
    pub aggregate: Option<Aggregate>,
    /// The column holds device tags: report pages may show only some of their aspects.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub tags: bool,
    /// The column lists device tags, each linking to the main function of its device on a
    /// report page.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub device_links: bool,
}

/// How a [`ReportColumn`] combines the values of the objects of a group or total row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Aggregate {
    /// The number of objects; the column needs no format.
    Count,
    Sum,
    Min,
    Max,
    Avg,
    /// The different values, separated by `, `.
    List,
    /// The name of one of a newer version, as [`ReportRoot::Unknown`].
    #[serde(untagged)]
    Unknown(String),
}

impl Aggregate {
    /// The aggregates this version knows, in the order they are offered.
    pub const ALL: &'static [Aggregate] = &[Aggregate::Count, Aggregate::Sum, Aggregate::Min, Aggregate::Max, Aggregate::Avg, Aggregate::List];

    /// The name of the aggregate as it is shown; that of a newer version as it is stored.
    pub fn title(&self) -> &str {
        match self {
            Aggregate::Count => tr("Count"),
            Aggregate::Sum => tr("Sum"),
            Aggregate::Min => tr("Minimum"),
            Aggregate::Max => tr("Maximum"),
            Aggregate::Avg => tr("Average"),
            Aggregate::List => tr("List of values"),
            Aggregate::Unknown(name) => name,
        }
    }
}

/// A navigator, tree or list of objects (roadmap 2.41): the objects of one kind that a
/// filter keeps, grouped level by level. A project keeps its own in [`Forms::view_defs`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewDef {
    pub name: String,
    /// Borrowed from the catalog in a shipped view: translated where it is shown.
    pub title: std::borrow::Cow<'static, str>,
    pub root: ReportRoot,
    /// A format that gives true for the objects listed; empty: all of them.
    pub filter: String,
    /// Outermost first; empty: a list.
    pub levels: Vec<ViewLevel>,
    /// The title of a row as a format; empty: the one of its kind.
    pub leaf: String,
    /// Formats sorted by, first one first; empty: the order of the kind (devices: by tag).
    pub sorts: Vec<ReportSort>,
    /// Only the header, the format and the width are read.
    pub columns: Vec<ReportColumn>,
    pub inputs: Vec<ViewInput>,
    /// A working section (roadmap 2.39): the objects listed are a part of the project that exports and
    /// reports can be limited to.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub working_section: bool,
}

impl ViewDef {
    /// Its formats: the filter, the levels by a format, the title of a row, the sorts, the
    /// columns, the formats of the inputs.
    pub fn formats(&self) -> impl Iterator<Item = &String> {
        let levels = self.levels.iter().filter_map(|l| match &l.by {
            LevelKey::Format(f) => Some(f),
            _ => None,
        });
        std::iter::once(&self.filter).chain(levels).chain([&self.leaf]).chain(self.sorts.iter().map(|s| &s.format)).chain(self.columns.iter().map(|c| &c.format)).chain(self.inputs.iter().flat_map(|i| &i.of))
    }

    /// [`ViewDef::formats`] to change, in the same order.
    pub fn formats_mut(&mut self) -> impl Iterator<Item = &mut String> {
        let levels = self.levels.iter_mut().filter_map(|l| match &mut l.by {
            LevelKey::Format(f) => Some(f),
            _ => None,
        });
        std::iter::once(&mut self.filter).chain(levels).chain([&mut self.leaf]).chain(self.sorts.iter_mut().map(|s| &mut s.format)).chain(self.columns.iter_mut().map(|c| &mut c.format)).chain(self.inputs.iter_mut().flat_map(|i| &mut i.of))
    }
}

/// A level of the tree of a [`ViewDef`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewLevel {
    pub by: LevelKey,
}

/// What a [`ViewLevel`] groups by.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LevelKey {
    /// The structure (`=A1.P2+CAB1`), nested by its identifiers and their levels.
    #[default]
    Structure,
    /// The type designation of a device.
    Type,
    /// The page tree of the structure management (`Structures::page_tree`), the groups in the
    /// order their first page occurs.
    PageTree,
    /// The sections of the pages, nested; the pages outside any first.
    Section,
    /// The pages of the panel layout gathered by enclosure, at the place of the first one.
    PanelLayout,
    /// The text of a format.
    Format(String),
}

/// A box of the pane of a [`ViewDef`]: keeps the rows where one of the formats contains the
/// text typed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewInput {
    pub name: String,
    /// Borrowed from the catalog in a shipped view, as [`ViewDef::title`].
    pub label: std::borrow::Cow<'static, str>,
    pub of: Vec<String>,
}

/// Placeholders offered in the title block editor: (placeholder, meaning).
pub const PLACEHOLDERS: [(&str, &str); 51] = [
    ("{project}", tr_const!("Project name")),
    ("{project.description}", tr_const!("Project description")),
    ("{project.description.line}", tr_const!("Project description on one line")),
    ("{company}", tr_const!("Company")),
    ("{creator}", tr_const!("Created by")),
    ("{date}", tr_const!("Date")),
    ("{revision}", tr_const!("Project revision")),
    ("{software}", tr_const!("OpenECraft")),
    ("{page}", tr_const!("Full page name (=A1+CAB1&EFS/3)")),
    ("{page.name}", tr_const!("Page number")),
    ("{page.description}", tr_const!("Page description")),
    ("{page.structure}", tr_const!("Page structure (=A1+CAB1)")),
    ("{page.function}", tr_const!("Function of the page")),
    ("{page.location}", tr_const!("Location of the page")),
    ("{page.installation}", tr_const!("Installation site of the page")),
    ("{page.product}", tr_const!("Higher-level product of the page")),
    ("{page.function.description}", tr_const!("Description of the page's function (structure management)")),
    ("{page.location.description}", tr_const!("Description of the page's location (structure management)")),
    ("{page.function.supplement}", tr_const!("Supplementary field of the page's function (structure management)")),
    ("{page.location.supplement}", tr_const!("Supplementary field of the page's location (structure management)")),
    ("{page.document}", tr_const!("Document kind of the page (EFS)")),
    ("{page.document.description}", tr_const!("Description of the page's document kind (structure management)")),
    ("{page.document.supplement}", tr_const!("Supplementary field of the page's document kind (structure management)")),
    ("{page.designation}", tr_const!("Page designation (=A1+CAB1&EFS)")),
    ("{page.type}", tr_const!("Page type")),
    ("{frame}", tr_const!("Plot frame of the page")),
    ("{frame.paper}", tr_const!("Paper format of the plot frame")),
    ("{frame.size}", tr_const!("Paper format, orientation and size of the plot frame")),
    ("{frame.columns}", tr_const!("Number of columns of the plot frame")),
    ("{frame.rows}", tr_const!("Number of rows of the plot frame")),
    ("{frame.column.first}", tr_const!("First column of the page (continues over the project or the structure)")),
    ("{frame.column.last}", tr_const!("Last column of the page")),
    ("{sheet}", tr_const!("Sheet number")),
    ("{sheets}", tr_const!("Number of sheets")),
    ("{page.previous}", tr_const!("Previous page")),
    ("{page.next}", tr_const!("Next page")),
    ("{rev.name}", tr_const!("Last revision")),
    ("{rev.date}", tr_const!("Date of the last revision")),
    ("{rev.author}", tr_const!("Author of the last revision")),
    ("{rev.description}", tr_const!("Description of the last revision")),
    ("{rev.1.name}", tr_const!("Revision table: index of the last revision (2: the one before …)")),
    ("{rev.1.date}", tr_const!("Revision table: date of the last revision (2: the one before …)")),
    ("{rev.1.author}", tr_const!("Revision table: author of the last revision (2: the one before …)")),
    ("{rev.1.description}", tr_const!("Revision table: description of the last revision (2: the one before …)")),
    ("{rev.approved_by}", tr_const!("Who approved the last revision (review); {rev.2.approved_by}: the one before")),
    ("{rev.approved_date}", tr_const!("Date of the approval of the last revision")),
    ("{rev.status}", tr_const!("State of the project: draft, in review, approved, released")),
    ("{prop:Name}", "Project property \"Name\""),
    ("{prop:project.customer}", tr_const!("Project property of the property database (by key)")),
    ("{prop:page.drawing_number}", tr_const!("Page property of the property database (by key)")),
    ("{{ }}", tr_const!("Literal braces")),
];

#[cfg(test)]
mod tests;
