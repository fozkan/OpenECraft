//! Data of `crate::report_blocks` that the project file holds (see `docs/architecture.md`).

use super::*;

use serde::{Deserialize, Serialize};

/// What a report page shows.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReportPart {
    /// Name of the report block that generated the page (output pages: the block of the source project). It follows
    /// `block_id`, which says whose page it is.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub block: String,
    /// Hidden ID of that block ([`ReportBlock::id`]); 0: none of this project, or a file of an older version, which
    /// [`Project::settle_report_blocks`] links by the name.
    #[serde(skip_serializing_if = "is_zero_u64")]
    pub block_id: u64,
    /// Report scheme; empty: the form of the report.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub scheme: String,
    /// Only the rows of this value of the group column; none: all rows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// First row shown.
    pub first: usize,
    /// Fixed content: output from another project, or of the block of the page when that is frozen (`held`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frozen: Option<PageTable>,
    /// `frozen` holds what the page showed when its block ([`ReportBlock::frozen`]) was frozen.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub held: bool,
    /// Only the groups matching these patterns (`-X*`, several separated by `,`); empty:
    /// all (a page of a report block shows the groups of the block).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub groups: String,
    /// Most rows shown, where the next page of the block starts before this one is full ([`ReportBlock::group_rows`]);
    /// 0: as many as fit. Like `first` it stays until the block is generated again.
    #[serde(skip_serializing_if = "is_zero")]
    pub rows: usize,
    /// How the page shows the rows.
    #[serde(skip_serializing_if = "ReportView::is_default")]
    pub view: ReportView,
}

impl ReportPart {
    /// The page belongs to the report block `b`: not a page the user made nor one output from another project.
    pub fn is_of(&self, b: &ReportBlock) -> bool {
        self.names(b) && (self.held || self.frozen.is_none())
    }

    /// [`Self::is_of`], or a page of `b` whose content was fixed for itself. A block without ID (a project not
    /// settled yet) is named by its name.
    pub fn names(&self, b: &ReportBlock) -> bool {
        self.block_id == b.id && (b.id != 0 || !b.name.is_empty() && self.block == b.name && !self.is_output())
    }

    /// The page was output from another project: `block` names a block of that one.
    pub fn is_output(&self) -> bool {
        self.frozen.as_ref().is_some_and(|f| !f.source.is_empty())
    }
}

/// How a report page shows the rows of its report: the columns it hides, the aspects
/// of the device tags it shows and whether it draws the report's tree.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReportView {
    /// Columns not shown (as stored in forms: English keys or plugin texts).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hidden: Vec<String>,
    /// Aspects of the device tags shown; none: the full tags.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag_parts: Option<TagParts>,
    /// The report's tree column as a tree (each row indented below the row it depends on).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub tree: bool,
    /// Drawn graphically (`Some(true)`) or as a table (`Some(false)`); none: as the form
    /// of the report says.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub graphic: Option<bool>,
    /// The graphic draws the conductors in the colours of IEC 60445 (L1 brown, L2 black,
    /// L3 grey, N blue, PE green and yellow); without, everything black as printed.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub colors: bool,
    /// The terminal diagram names every device of the potential of each terminal; without
    /// (the default), only the devices wired directly to it (with cable and core).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub potential: bool,
    /// The graphic leaves out the numbers of the jumpers.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hide_jumper_numbers: bool,
}

impl ReportView {
    pub fn is_default(&self) -> bool {
        *self == ReportView::default()
    }
}

/// The content of one report page, ready to draw.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PageTable {
    pub title: String,
    pub headers: Vec<String>,
    /// Relative column widths.
    pub widths: Vec<f32>,
    pub rows: Vec<Vec<String>>,
    /// The rows with the full device tags when `rows` show only some of their aspects; empty: they
    /// are full. Read through [`Self::full_cell`] to tell devices apart or to look one up.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub full_rows: Vec<Vec<String>>,
    /// Page index and item each row leads to, made from `links` or the report.
    #[serde(skip)]
    pub targets: Vec<Option<(usize, u64)>>,
    /// Kept with a frozen table: page id and item (0: the page) each row leads to.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<Option<[u64; 2]>>,
    /// The cells of each row that have parts (`CellParts::column` is the shown column); a kept
    /// table has the plain texts.
    #[serde(skip)]
    pub parts: Vec<Vec<crate::table::CellParts>>,
    /// Rows the row height is fitted to.
    pub per_page: usize,
    /// Text size of the rows (mm); 0: fitted.
    pub text_size: f32,
    /// Rows of the report that follow this page.
    pub more: usize,
    /// The rows continue on the next page of the report block.
    pub continued: bool,
    /// Terminal line-up drawn above the table.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lineup: Vec<LineupBox>,
    /// Project the page was output from.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub source: String,
    /// Drawn by the graphical form of the report (all columns in the report's order).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub graphic: bool,
    /// Drawn by the user's form (all columns in the report's order).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout: Option<super::forms::FormLayout>,
    /// Column names as stored in forms (English), for the placeholders of `layout`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<String>,
    /// Total row below the last row (a cell per column); empty: none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub totals: Vec<String>,
    /// What each row is when some are not rows of the report; empty: all are.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<RowMark>,
    /// Every second row shaded.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub shade_rows: bool,
    /// Alignment per column; empty: all left.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub align: Vec<crate::symbols::Anchor>,
    /// Column drawn as a tree (like the folders of a file manager), with the depth of
    /// every row below the row it depends on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tree: Option<usize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub depth: Vec<u8>,
    /// The graphic draws in colours (`ReportView::colors`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub colors: bool,
    /// The graphic writes the numbers of the jumpers (`ReportView::hide_jumper_numbers`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub jumper_numbers: bool,
    /// The column of the device a row jumps to: only its cell is a link (in the colour
    /// of cross references); none: the whole row.
    #[serde(skip)]
    pub link_column: Option<usize>,
    /// The page of the first schematic symbol of each device tag, for the devices a
    /// graphic names in its texts (the targets of a terminal diagram).
    #[serde(skip)]
    pub tag_pages: std::collections::BTreeMap<String, usize>,
    /// Columns whose device tags link to the main function of their device
    /// (`Table::device_link_columns`); the rows then have no link of their own.
    #[serde(skip)]
    pub device_links: Vec<usize>,
    /// Page and position of the main function of each device tag of `device_links`.
    #[serde(skip)]
    pub mains: std::collections::BTreeMap<String, (usize, P)>,
}

impl PageTable {
    /// The cell of a row with its full device tags.
    pub fn full_cell(&self, row: usize, column: usize) -> &str {
        self.full_rows.get(row).or_else(|| self.rows.get(row)).and_then(|r| r.get(column)).map_or("", String::as_str)
    }
}

/// What a row of a [`PageTable`] is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RowMark {
    pub kind: RowKind,
    /// The level of a heading and of the sums below its rows; the outermost has 0.
    #[serde(skip_serializing_if = "super::is_zero")]
    pub level: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RowKind {
    /// The heading of the rows below it, its text in the first cell.
    Heading,
    /// Sums of rows above it.
    Sum,
    /// A row of the report; also a kind of a newer version.
    #[default]
    #[serde(other)]
    Row,
}

/// One element of the terminal line-up drawing.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LineupBox {
    pub label: String,
    pub width: f32,
    pub jumper: u32,
    /// End bracket or end plate.
    pub accessory: bool,
    pub spare: bool,
}

/// The page numbers of a report block: they count on from the last page before the block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BlockNumbering {
    /// Distance of the first page from the page before it; 1: the next number.
    pub offset: u32,
    /// The first page takes the next multiple of this number (page 12 and an offset of 5 give 20 for 10); 0 or 1: any.
    pub round: u32,
    /// Offset and rounding for the first page of every group, not only for the first page of the block.
    pub every_group: bool,
    /// The further pages of a group are subpages of its first one (`20.1`, `20.2`).
    pub subpages: bool,
}

impl Default for BlockNumbering {
    fn default() -> Self {
        BlockNumbering { offset: 1, round: 0, every_group: false, subpages: false }
    }
}

impl BlockNumbering {
    /// The number of a first page after the page numbered `last`.
    pub fn next(&self, last: u64) -> u64 {
        let n = last.saturating_add(u64::from(self.offset.max(1)));
        n.checked_next_multiple_of(u64::from(self.round.max(1))).unwrap_or(n)
    }
}

/// A set of report pages generated together.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReportBlock {
    /// Hidden ID, which its pages refer to; 0: not settled yet ([`Project::settle_report_blocks`]).
    #[serde(skip_serializing_if = "is_zero_u64")]
    pub id: u64,
    pub name: String,
    pub kind: ReportId,
    /// Report scheme; empty: the form of the report.
    pub scheme: String,
    /// New pages for every value of the group column (strip, plug, cable, device …).
    pub per_group: bool,
    /// With pages for every group: one page without rows while no group has any, so that the report keeps its page. A block
    /// without groups always has a page.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub empty_page: bool,
    /// Groups to generate (`-X*`, several separated by `,`); empty: all.
    pub groups: String,
    /// Several groups on one page (without [`Self::per_group`]): a group starts on a page only where this many of its
    /// rows, or all it has, fit below the rows before it; 0: the rows run on whatever their group.
    #[serde(skip_serializing_if = "is_zero")]
    pub group_rows: usize,
    /// Structure of the generated pages: full identifiers, so each has a row (`structure_refs`).
    #[serde(with = "super::structure_refs::function")]
    pub function: String,
    #[serde(with = "super::structure_refs::location")]
    pub location: String,
    /// Section of the generated pages (`crate::sections`); 0 (or a section that is gone):
    /// the section of the block's first page.
    #[serde(skip_serializing_if = "is_zero_u64")]
    pub section: u64,
    /// How its pages show the rows.
    #[serde(skip_serializing_if = "ReportView::is_default")]
    pub view: ReportView,
    /// Generated again after every change, so that its pages always hold every row
    /// (pages added or removed as the rows grow or shrink).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub auto: bool,
    /// Not generated again: its pages keep the content they had when it was frozen ([`ReportPart::held`]).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub frozen: bool,
    /// Description of the generated pages with placeholders (`crate::report_blocks::describe`); empty: the title of the
    /// report with the group.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// The pages of a group take the structure of its device tag (`=A1+CAB1-X1`: function A1, location CAB1) instead of
    /// that of the block, which stands for a tag without one.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub own_structure: bool,
    /// How its pages are numbered with every generation; none: they keep the names they have.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub numbering: Option<BlockNumbering>,
    /// A format of the project that says whether the block applies (`project.name = "Line 1"`); one that does
    /// not has no pages. Empty: it applies.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub condition: String,
    /// The report the pages were last generated from, as `language:hash` (the rows are texts of a language); empty: not
    /// known (never generated, by an older version, or a block that follows the project). Derived, so it raises no file format.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub result: String,
}

impl Default for ReportBlock {
    fn default() -> Self {
        ReportBlock {
            id: 0,
            name: String::new(),
            kind: ReportKind::TerminalDiagram.into(),
            scheme: String::new(),
            per_group: true,
            empty_page: false,
            groups: String::new(),
            group_rows: 0,
            function: String::new(),
            location: String::new(),
            section: 0,
            view: Default::default(),
            auto: false,
            frozen: false,
            description: String::new(),
            own_structure: false,
            numbering: None,
            condition: String::new(),
            result: String::new(),
        }
    }
}

impl ReportBlock {
    /// The groups its page of `group` shows ([`ReportPart::groups`]): a page of one group needs none.
    pub fn page_groups(&self, group: Option<&str>) -> &str {
        if group.is_some() { "" } else { &self.groups }
    }
}

fn is_zero(v: &usize) -> bool {
    *v == 0
}

fn is_zero_u64(v: &u64) -> bool {
    *v == 0
}

/// The ID a block of an older file gets: from its name, so that two copies of the project opened apart agree.
/// `taken`: the ID is another block's (a name used twice).
pub fn id_by_name(name: &str, taken: impl Fn(u64) -> bool) -> u64 {
    (0..).map(|n| crate::objectid::named(&format!("report block {n} {name}"))).find(|id| !taken(*id)).unwrap_or_default()
}

/// A block as the pages find it.
struct Link {
    id: u64,
    kind: ReportId,
    /// Its name before it got one of its own.
    old: String,
    name: String,
}

/// Gives every block an ID and a name of its own.
fn settle(blocks: &mut [ReportBlock]) -> Vec<Link> {
    let mut links: Vec<Link> = Vec::new();
    for i in 0..blocks.len() {
        let old = blocks[i].name.clone();
        let taken = |id: u64| links.iter().any(|l| l.id == id) || blocks[i + 1..].iter().any(|b| b.id == id);
        let id = if blocks[i].id == 0 || links.iter().any(|l| l.id == blocks[i].id) { id_by_name(&old, taken) } else { blocks[i].id };
        let used = |name: &str| links.iter().any(|l| l.name == name);
        let name = if used(&old) { (2..).map(|n| format!("{old} ({n})")).find(|n| !used(n) && !blocks.iter().any(|b| b.name == *n)).unwrap_or_default() } else { old.clone() };
        (blocks[i].id, blocks[i].name) = (id, name.clone());
        links.push(Link { id, kind: blocks[i].kind, old, name });
    }
    links
}

/// The block a page without ID names; of several of the name the one whose report it shows, else the first.
fn unlinked<'a>(pg: &Page, links: &'a [Link]) -> Option<&'a Link> {
    let r = pg.report.as_ref().filter(|r| r.block_id == 0 && !r.block.is_empty() && !r.is_output())?;
    let of_name = || links.iter().filter(|l| l.old == r.block);
    of_name().find(|l| pg.kind == PageKind::Report(l.kind)).or_else(|| of_name().next())
}

fn link(pg: &mut Page, l: &Link, rename: bool) {
    let Some(r) = pg.report.as_mut() else { return };
    r.block_id = l.id;
    if rename {
        r.block = l.name.clone();
    }
}

impl Project {
    /// Gives a block that lost its ID, saved by a version that does not know it, the one its pages still have.
    fn recover_block_ids(&mut self) {
        for i in 0..self.report_blocks.len() {
            let block = &self.report_blocks[i];
            if block.id != 0 || block.name.is_empty() {
                continue;
            }
            let free = |id: u64| id != 0 && !self.report_blocks.iter().any(|b| b.id == id);
            let of_block = |r: &&ReportPart| r.block == block.name && !r.is_output() && free(r.block_id);
            let id = self.pages.iter().filter_map(|pg| pg.report.as_ref()).find(of_block).map(|r| r.block_id);
            if let Some(id) = id {
                self.report_blocks[i].id = id;
            }
        }
    }

    /// Takes the IDs of the report blocks away, as a file of an older version has them.
    pub fn unlink_report_blocks(&mut self) {
        self.report_blocks.iter_mut().for_each(|b| b.id = 0);
        for pg in self.whole_pages_mut_if(|pg| pg.report.as_ref().is_some_and(|r| r.block_id != 0)) {
            if let Some(r) = pg.report.as_mut() {
                r.block_id = 0;
            }
        }
    }

    /// Links the pages of the report blocks by ID (roadmap 2.33): blocks of older files get an ID from their name, a
    /// name two blocks have (a merge of two branches) goes to the first of them, and the pages that only name their
    /// block get its ID; a page with an ID takes the name its block has now. An ID without a block stays: the pages
    /// of a subproject come back to it. The pages of the revisions are linked too, so that they still equal these.
    pub fn settle_report_blocks(&mut self) {
        self.recover_block_ids();
        let links = settle(&mut self.report_blocks);
        let find = |pg: &Page| unlinked(pg, &links).or_else(|| pg.report.as_ref().and_then(|r| links.iter().find(|l| l.id == r.block_id && l.name != r.block)));
        for pg in self.whole_pages_mut_if(|pg| find(pg).is_some()) {
            if let Some(l) = find(pg) {
                link(pg, l, true);
            }
        }
        for r in &mut self.revisions {
            let old = |b: &ReportBlock| b.id == 0;
            if r.project.0.report_blocks.iter().any(old) {
                std::sync::Arc::make_mut(&mut r.project.0).settle_report_blocks();
            }
            if !r.pages.0.iter().any(|pg| pg.report.as_ref().is_some_and(|r| r.block_id == 0 && !r.block.is_empty())) {
                continue;
            }
            // By the blocks the project had then, where the revision keeps it.
            let own = (!r.project.is_default()).then(|| settle(&mut r.project.0.report_blocks.clone()));
            let links = own.as_ref().unwrap_or(&links);
            if r.pages.0.iter().any(|pg| unlinked(pg, links).is_some()) {
                for pg in std::sync::Arc::make_mut(&mut r.pages.0).iter_mut().filter(|pg| unlinked(pg, links).is_some()) {
                    if let Some(l) = unlinked(pg, links) {
                        link(pg, l, false);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
