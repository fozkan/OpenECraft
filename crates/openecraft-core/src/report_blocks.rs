//! Report blocks and report pages: a report block generates the pages of one report
//! with a scheme (filter, sort order, grouping) – one page set per strip, plug,
//! cable, device … if wanted – and replaces them when it is generated again. Report
//! pages can also be output into other projects as fixed pages.

use openecraft_i18n::{tr, tr_fmt};
use crate::forms::{self, ReportForm};
use crate::model::*;
use crate::table::Table;
use crate::analysis::Analysis;
use crate::sections;
use crate::model::structure::Aspect;
use std::collections::VecDeque;
pub use crate::model::report_blocks::{BlockNumbering, LineupBox, PageTable, ReportBlock, ReportPart, RowKind, RowMark};

/// Rows per report page if the form sets none.
pub const ROWS_PER_PAGE: usize = 40;
/// Rows per page of the terminal line-up (the drawing of the strip takes space).
pub const LINEUP_ROWS_PER_PAGE: usize = 24;

pub fn column(table: &Table, name: &str) -> Option<usize> {
    forms::find_column(&table.headers, name)
}

/// The rows of a report filtered and sorted by a form (a sorted table loses its tree),
/// without the report's own total rows ([`Table::sum_rows`]).
pub fn scheme_table(table: &Table, form: Option<&ReportForm>) -> Table {
    let Some(form) = form else { return table.clone() };
    // The report's own total rows give way to those of the form (`totals`).
    let data = table.rows.len().saturating_sub(table.sum_rows);
    let filters: Vec<(usize, &forms::RowFilter)> = form.filters.iter().filter_map(|f| Some((column(table, &f.column)?, f))).collect();
    // (cells, jump target, depth, row in the table)
    type Row = (Vec<String>, Option<(usize, u64)>, u8, usize);
    let mut rows: Vec<Row> = table
        .rows
        .iter()
        .zip(&table.targets)
        .take(data)
        .enumerate()
        .filter(|(_, (r, _))| filters.iter().all(|(c, f)| f.passes(r.get(*c).map(String::as_str).unwrap_or(""))))
        .map(|(i, (r, t))| (r.clone(), *t, table.depth.get(i).copied().unwrap_or(0), i))
        .collect();
    let sorts: Vec<(usize, bool)> = form.sort.iter().filter_map(|k| Some((column(table, &k.column)?, k.descending))).collect();
    // By the headings first, so that each comes once; in the direction the form sorts their column.
    let mut keys: Vec<(usize, bool)> = heading_columns(table, form).into_iter().map(|c| (c, sorts.contains(&(c, true)))).collect();
    let own: Vec<(usize, bool)> = sorts.into_iter().filter(|k| !keys.iter().any(|x| x.0 == k.0)).collect();
    keys.extend(own);
    let mut out = table.clone_layout();
    out.headers = table.headers.clone();
    out.widths = table.widths.clone();
    if !keys.is_empty() {
        rows.sort_by(|a, b| {
            keys.iter().fold(std::cmp::Ordering::Equal, |o, (c, desc)| {
                o.then_with(|| {
                    let ord = natural_cmp(a.0.get(*c).map(String::as_str).unwrap_or(""), b.0.get(*c).map(String::as_str).unwrap_or(""));
                    if *desc { ord.reverse() } else { ord }
                })
            })
        });
        out.tree_column = None;
    }
    for (r, t, d, i) in rows {
        out.rows.push(r);
        out.set_parts(table.parts_of(i).to_vec());
        out.targets.push(t);
        if out.tree_column.is_some() {
            out.depth.push(d);
        }
    }
    out
}

/// The columns of the headings of a form, outermost first.
fn heading_columns(table: &Table, form: &ReportForm) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    for c in form.headings.iter().filter_map(|h| column(table, h)) {
        if !out.contains(&c) {
            out.push(c);
        }
    }
    out
}

/// A line of the pages of a report.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Line {
    /// A row of the table.
    Row(usize),
    /// The heading of a level with the first row below it.
    Heading(u8, usize),
    /// The sums below the rows of a heading: its level and the range of its rows among those of the page set.
    Sum(u8, usize, usize),
}

/// The lines the rows `rows` of `table` (as [`scheme_table`] gives them) take on their pages: themselves with the
/// headings of the form where a value changes and its subtotals. `plain`: a graphic or drawn form, which has neither.
fn lines(table: &Table, rows: &[usize], form: Option<&ReportForm>, plain: bool) -> Vec<Line> {
    let cols = form.filter(|_| !plain).map(|f| heading_columns(table, f)).unwrap_or_default();
    let subtotals = !cols.is_empty() && form.is_some_and(|f| f.subtotals);
    let mut out = Vec::with_capacity(rows.len());
    // The first row (among `rows`) of the open heading of each level.
    let mut open: Vec<usize> = Vec::new();
    let close = |out: &mut Vec<Line>, open: &mut Vec<usize>, level: usize, to: usize| {
        while open.len() > level {
            let from = open.pop().unwrap_or(to);
            if subtotals {
                out.push(Line::Sum(open.len() as u8, from, to));
            }
        }
    };
    for (k, &i) in rows.iter().enumerate() {
        let changed = match k.checked_sub(1).map(|b| rows[b]) {
            Some(before) => cols.iter().position(|&c| table.rows[before].get(c) != table.rows[i].get(c)),
            None => (!cols.is_empty()).then_some(0),
        };
        if let Some(level) = changed {
            close(&mut out, &mut open, level, k);
            for l in level..cols.len() {
                open.push(k);
                out.push(Line::Heading(l as u8, i));
            }
        }
        out.push(Line::Row(i));
    }
    close(&mut out, &mut open, 0, rows.len());
    out
}

/// The lines a new page starts with since a column of [`ReportForm::new_page`] changes, in their order: the headings
/// above the row go with it.
fn breaks(table: &Table, lines: &[Line], form: Option<&ReportForm>) -> Vec<usize> {
    let cols: Vec<usize> = form.map(|f| f.new_page.iter().filter_map(|c| column(table, c)).collect()).unwrap_or_default();
    let mut out = Vec::new();
    if cols.is_empty() {
        return out;
    }
    let (mut before, mut at) = (None, 0);
    for (k, line) in lines.iter().enumerate() {
        match *line {
            Line::Row(i) => {
                if before.is_some_and(|b: usize| cols.iter().any(|&c| table.rows[b].get(c) != table.rows[i].get(c))) {
                    out.push(at);
                }
                (before, at) = (Some(i), k + 1);
            }
            // The sums belong to the rows above them.
            Line::Sum(..) => at = k + 1,
            Line::Heading(..) => {}
        }
    }
    out
}

/// The first line of `breaks` after line `at`.
fn next_break(breaks: &[usize], at: usize) -> Option<usize> {
    breaks.get(breaks.partition_point(|b| *b <= at)).copied()
}

/// The first line of every page of `per_page` lines; headings at the end of a page go to the next one, and so does a
/// group (`group` of a line) of which less than `keep` lines fit ([`rows_from`]). Every line of `breaks` ([`breaks`]) starts one.
fn page_starts<'a>(lines: &[Line], breaks: &[usize], per_page: usize, keep: usize, group: &dyn Fn(&Line) -> &'a str) -> Vec<usize> {
    let groups: Vec<&str> = if keep < 2 { Vec::new() } else { lines.iter().map(group).collect() };
    let mut out = vec![0];
    let mut at = 0;
    loop {
        let mut next = at + if keep < 2 { per_page.max(1) } else { rows_from(&groups, at, per_page, keep) };
        if let Some(b) = next_break(breaks, at).filter(|b| *b <= next) {
            out.push(b);
            at = b;
            continue;
        }
        if next >= lines.len() {
            return out;
        }
        while next > at + 1 && matches!(lines[next - 1], Line::Heading(..)) {
            next -= 1;
        }
        out.push(next);
        at = next;
    }
}

/// A page of `form` with `view` has no headings, subtotals and carried sums: a graphic, the user's own drawing or the
/// drawing of a terminal strip.
fn is_plain(kind: ReportId, form: Option<&ReportForm>, view: &crate::model::report_blocks::ReportView) -> bool {
    form.is_some_and(|f| f.layout.is_some()) || view_graphic(kind, form, view) || kind == ReportId::from(ReportKind::TerminalLineup)
}

/// Column that groups the rows: the form's group column, otherwise the first one.
pub fn group_column(table: &Table, form: Option<&ReportForm>) -> usize {
    form.and_then(|f| column(table, &f.group)).unwrap_or(0)
}

/// Rows per page of a report page drawn graphically or as a table.
pub fn page_rows(kind: ReportId, form: Option<&ReportForm>, graphic: bool) -> usize {
    if let Some(rows) = fixed_rows(kind, graphic) {
        return rows;
    }
    let default = if graphic {
        GRAPHIC_ROWS_PER_PAGE
    } else if kind == ReportId::from(ReportKind::TerminalLineup) {
        LINEUP_ROWS_PER_PAGE
    } else {
        ROWS_PER_PAGE
    };
    form.map(|f| f.rows).filter(|r| *r > 0).unwrap_or(default)
}

/// Rows per page no report form changes: the drawing of the copper bars has room for
/// [`BAR_DRAWINGS_PER_PAGE`] bars.
pub fn fixed_rows(kind: ReportId, graphic: bool) -> Option<usize> {
    (graphic && kind == ReportId::from(ReportKind::CopperBars)).then_some(BAR_DRAWINGS_PER_PAGE)
}

/// Rows per page of graphical report pages.
pub const GRAPHIC_ROWS_PER_PAGE: usize = 26;
/// Bars per page of the drawing of the copper bars.
pub const BAR_DRAWINGS_PER_PAGE: usize = 2;

/// The report has a graphical form (terminal diagrams, cable and plug diagrams, PLC
/// assignment, the drawing of the copper bars).
pub fn has_graphic(kind: impl Into<ReportId>) -> bool {
    let kind = kind.into();
    [ReportKind::TerminalDiagram, ReportKind::CableDiagram, ReportKind::PlugDiagram, ReportKind::PlcAssignment, ReportKind::CopperBars].into_iter().any(|k| kind == ReportId::from(k))
}

/// The report is drawn in its graphical form: as its form asks; the copper bars are
/// drawn without a form too.
pub fn is_graphic(kind: impl Into<ReportId>, form: Option<&ReportForm>) -> bool {
    let kind = kind.into();
    form.map_or(kind == ReportId::from(ReportKind::CopperBars), |f| f.graphic) && has_graphic(kind)
}

/// A page with `view` is drawn graphically: as the view says, else as [`is_graphic`].
pub fn view_graphic(kind: ReportId, form: Option<&ReportForm>, view: &crate::model::report_blocks::ReportView) -> bool {
    has_graphic(kind) && view.graphic.unwrap_or_else(|| is_graphic(kind, form))
}

/// The columns (English headers) the graphical form of `kind` can leave out when the
/// page hides them; the graphic draws the others always.
pub fn graphic_columns(kind: impl Into<ReportId>) -> &'static [&'static str] {
    if kind.into() == ReportId::from(ReportKind::TerminalDiagram) {
        &["Potential", "Function text", "Location"]
    } else {
        &[]
    }
}

/// The columns of a report only its graphic reads (the jumper kind and conductor as
/// codes, the devices wired directly, the geometry of a copper bar) and the PLC address behind
/// a terminal or pin: the table form leaves them out unless its report form names them.
pub fn helper_columns(kind: impl Into<ReportId>) -> &'static [&'static str] {
    let kind = kind.into();
    if kind == ReportId::from(ReportKind::TerminalDiagram) {
        &["Jumper kind", "Conductor kind", "External wired", "Internal wired", "PLC address", "Terminal type"]
    } else if kind == ReportId::from(ReportKind::PlugDiagram) {
        &["PLC address"]
    } else if kind == ReportId::from(ReportKind::CopperBars) {
        &["Geometry"]
    } else {
        &[]
    }
}

/// The report of page `pi` is drawn graphically when the page does not choose the form
/// itself: as the report form says, without one the terminal wiring diagram is.
pub fn page_default_graphic(prj: &Project, pi: usize) -> bool {
    let Some(pg) = prj.pages.get(pi) else { return false };
    let PageKind::Report(kind) = pg.kind else { return false };
    let scheme = pg.report.as_ref().map(|r| r.scheme.clone()).unwrap_or_default();
    let form = forms::report_form(prj, kind, &scheme);
    form.is_none_or(|f| f.layout.is_none()) && is_graphic(kind, form)
}

/// Values of the group column in order of appearance.
pub fn groups(table: &Table, col: usize) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for r in &table.rows {
        let g = r.get(col).cloned().unwrap_or_default();
        if v.last() != Some(&g) && !v.contains(&g) {
            v.push(g);
        }
    }
    v
}

/// `pattern` matches `text`: wildcards `*` and `?`, several patterns separated by `,`
/// or `;`, case-insensitive; an empty pattern matches everything.
pub fn matches(pattern: &str, text: &str) -> bool {
    let text = text.to_lowercase();
    let mut any = false;
    for p in pattern.split([',', ';']).map(str::trim).filter(|p| !p.is_empty()) {
        any = true;
        if openecraft_parts::wildcard(&p.to_lowercase(), &text) {
            return true;
        }
    }
    !any
}

/// The names of the potentials, which look like tags but are none (`+24V-1`).
fn potential_names(an: &Analysis) -> std::collections::HashSet<&str> {
    an.netlist.nets.iter().filter(|n| n.named).map(|n| n.name.as_str()).collect()
}

/// Shortens the tags of the tag columns among `cols`, the columns of `rows`. Gives the rows with
/// the full tags, none when no tag became shorter.
fn shorten_rows(rows: &mut [Vec<String>], table: &Table, cols: &[usize], parts: &crate::model::TagParts, keep: &std::collections::HashSet<&str>) -> Vec<Vec<String>> {
    let short: Vec<usize> = (0..cols.len()).filter(|&i| table.all_tag_columns().any(|c| c == cols[i])).collect();
    let full = rows.to_vec();
    for row in &mut *rows {
        for &i in &short {
            row[i] = shorten_tags(&row[i], parts, keep);
        }
    }
    if full == *rows { Vec::new() } else { full }
}

/// The rows of a report as a page shows them, the device tags still in full
/// ([`shorten_tags`]): its tree only when the view asks for it.
pub fn view_table(table: &Table, view: &crate::model::report_blocks::ReportView) -> Table {
    let mut out = table.clone();
    if !view.tree {
        out.tree_column = None;
        out.depth.clear();
    }
    out
}

/// Every device tag in `cell` (words starting with the sign of an aspect, separated by blanks
/// or commas, also with a connection point: `=A1-X1:3`) with the aspects `parts` only. A word
/// without a device name (`+CAB1`) and the names `keep` (potentials: `+24V-1`) stay.
fn shorten_tags(cell: &str, parts: &crate::model::TagParts, keep: &std::collections::HashSet<&str>) -> String {
    let mut out = String::new();
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        let (tag, point) = word.split_at(word.find(':').unwrap_or(word.len()));
        let signed = ["==", "++", "=", "+", "#", "-"].iter().find_map(|s| tag.strip_prefix(s));
        if signed.is_some_and(|t| t.starts_with(char::is_alphanumeric)) && !keep.contains(word.as_str()) && !crate::model::structure::Dt::parse(tag).name.is_empty() {
            out.push_str(&parts.apply(tag));
            out.push_str(point);
        } else {
            out.push_str(word);
        }
        word.clear();
    };
    for ch in cell.chars() {
        if ch == ' ' || ch == ',' {
            flush(&mut word, &mut out);
            out.push(ch);
        } else {
            word.push(ch);
        }
    }
    flush(&mut word, &mut out);
    out
}

/// The columns (English headers) whose cells are project texts, shown in the display languages.
const TEXT_COLUMNS: [&str; 2] = ["Function text", "Description"];

/// The title of a report page in `lang`: that of its form or kind with its group.
fn title_in(prj: &Project, form: Option<&ReportForm>, kind: &ReportId, group: Option<&str>, lang: &str) -> String {
    let base = form.map(|f| f.title.as_str()).filter(|t| !t.is_empty()).map_or_else(|| kind.title(), |t| prj.languages.translate(t, lang));
    match group {
        Some(g) if !g.is_empty() => format!("{base} {g}"),
        _ => base,
    }
}

/// Puts the project texts of the rows (`shown` and `cols`: the rows and columns of `table` they have) in the display
/// languages; the description of the part a row names is in the texts of that part.
fn show_texts(prj: &Project, table: &Table, (shown, cols): (&[usize], &[usize]), rows: &mut [Vec<String>]) {
    let langs = &prj.languages;
    if langs.display.is_empty() {
        return;
    }
    let numbers: std::collections::HashSet<&str> = prj.parts.iter().filter(|p| !p.descriptions.is_empty() || p.inherits()).map(|p| p.number.as_str()).collect();
    // Behind the quantity: `2× NUMBER`.
    let number = |cell: &String| numbers.get(cell.split_once("× ").map_or(cell.as_str(), |(_, n)| n)).or_else(|| numbers.get(cell.as_str())).copied();
    let texts: Vec<usize> = (0..cols.len()).filter(|&i| TEXT_COLUMNS.iter().any(|k| *table.headers[cols[i]] == **k)).collect();
    for (row, &at) in rows.iter_mut().zip(shown) {
        let part = if numbers.is_empty() { None } else { table.rows[at].iter().find_map(number) };
        let described = || part.and_then(|n| prj.part_description(n));
        for &i in &texts {
            let Some(cell) = row.get_mut(i) else { continue };
            *cell = if described().is_some_and(|d| d == *cell) {
                langs.one_line(&|_| described().unwrap_or_default())
            } else {
                langs.one_line(&|lang| langs.translate(cell, lang))
            };
        }
    }
}

/// Content of a report page; `None` for other pages.
#[allow(clippy::too_many_lines)]
pub fn page_table(prj: &Project, an: &Analysis, page_i: usize) -> Option<PageTable> {
    let page = prj.pages.get(page_i)?;
    let PageKind::Report(kind) = page.kind else { return None };
    let part = page.report.clone().unwrap_or_default();
    if let Some(mut frozen) = part.frozen {
        frozen.targets = frozen.links.iter().map(|l| l.and_then(|[page, item]| Some((prj.pages.iter().position(|p| p.id == page)?, item)))).collect();
        return Some(frozen);
    }
    let report = an.report(prj, kind)?;
    // Why there is no table is shown on every page of the block, whatever rows and columns it chose.
    let part = if report.failed { ReportPart::default() } else { ReportPart { frozen: None, ..part } };
    let form = forms::report_form(prj, kind, &part.scheme).filter(|_| !report.failed);
    let whole = scheme_table(&report, form);
    let table = view_table(&whole, &part.view);
    let gc = group_column(&table, form);
    // By the full tags, as the block has its groups: the page may show them shortened at the end.
    let in_group = |i: usize| {
        let g = whole.rows[i].get(gc).map(String::as_str).unwrap_or("");
        part.group.as_deref().is_none_or(|own| own == g) && matches(&part.groups, g)
    };
    let rows: Vec<usize> = (0..table.rows.len()).filter(|&i| in_group(i)).collect();
    let layout = form.and_then(|f| f.layout.clone());
    let graphic = layout.is_none() && view_graphic(kind, form, &part.view);
    let per_page = page_rows(kind, form, graphic);
    // By the full tags, as the block counts the lines of its pages.
    let all_lines = lines(&whole, &rows, form, is_plain(kind, form, &part.view));
    // To the start of the next page; a page the block has not generated again yet shows as many lines as fit.
    let breaks = breaks(&whole, &all_lines, form);
    let starts = page_starts(&all_lines, &breaks, per_page, 0, &|_| "");
    let end = match starts.iter().position(|s| *s == part.first) {
        Some(k) => starts.get(k + 1).copied().unwrap_or(all_lines.len()),
        None => (part.first + per_page).min(next_break(&breaks, part.first).unwrap_or(usize::MAX)),
    };
    let end = if part.rows > 0 { end.min(part.first + part.rows) } else { end }.min(all_lines.len());
    let page_lines: &[Line] = all_lines.get(part.first..end).unwrap_or_default();
    // The rows of the page.
    let shown: Vec<usize> = page_lines.iter().filter_map(|l| if let Line::Row(i) = l { Some(*i) } else { None }).collect();
    let more = all_lines[end..].iter().filter(|l| matches!(l, Line::Row(_))).count();
    // The next page of the block may have nothing but the sums below the last rows.
    let goes_on = !part.block.is_empty() && end < all_lines.len();
    // Graphical and drawn forms read the columns in the report's own order.
    let cols: Vec<usize> = if graphic || layout.is_some() {
        (0..table.headers.len()).collect()
    } else {
        forms::report_columns(form, &table).into_iter().filter(|&c| !part.view.hidden.iter().any(|h| crate::table::header_matches(&table.headers[c], h))).collect()
    };
    let width = |c: usize| form.and_then(|f| forms::header_value(&f.widths, &table.headers[c])).copied().filter(|w| *w > 0.0).unwrap_or(table.widths[c]);
    let mut out_rows: Vec<Vec<String>> = shown.iter().map(|&i| cols.iter().map(|&c| table.rows[i].get(c).cloned().unwrap_or_default()).collect()).collect();
    // The terminal diagram with only the devices wired directly to each terminal.
    if !part.view.potential && kind == ReportId::from(ReportKind::TerminalDiagram) {
        let at = |name: &str| cols.iter().position(|&c| *table.headers[c] == *name);
        let pairs = [(at("External (top)"), at("External wired")), (at("Internal (bottom)"), at("Internal wired"))];
        // Rows of terminals only (they have a potential or a wire); end brackets, end
        // plates and jumpers keep their part in these columns.
        let potential = at("Potential");
        for row in &mut out_rows {
            let terminal = pairs.iter().any(|(_, w)| w.is_some_and(|w| !row[w].is_empty())) || potential.is_some_and(|p| !row[p].is_empty());
            for (all, wired) in pairs {
                if let (Some(a), Some(w), true) = (all, wired, terminal) {
                    row[a] = row[w].clone();
                }
            }
        }
    }
    // The table form leaves out the columns only the graphic reads.
    let (cols, mut out_rows) = if graphic || layout.is_some() {
        (cols, out_rows)
    } else {
        let named = |c: usize| form.is_some_and(|f| f.columns.iter().any(|n| forms::find_column(&table.headers, n) == Some(c)));
        let keep: Vec<usize> = (0..cols.len()).filter(|&i| named(cols[i]) || !helper_columns(kind).iter().any(|h| *table.headers[cols[i]] == **h)).collect();
        // A jumper kind named by the form is shown in the language of the page.
        let kind_col = keep.iter().position(|&i| *table.headers[cols[i]] == *"Jumper kind");
        let rows = out_rows
            .into_iter()
            .map(|r| {
                let mut row: Vec<String> = keep.iter().map(|&i| r.get(i).cloned().unwrap_or_default()).collect();
                if let Some(cell) = kind_col.and_then(|k| row.get_mut(k)) {
                    *cell = match JumperKind::from_code(cell) {
                        Some(k) => k.title().to_string(),
                        None if cell == JumperKind::RAIL => tr("mounting rail").to_string(),
                        None => std::mem::take(cell),
                    };
                }
                row
            })
            .collect();
        (keep.iter().map(|&i| cols[i]).collect(), rows)
    };
    // The graphic keeps every column in its place; the hidden ones it can leave out stay empty.
    let mut blank: Vec<usize> = Vec::new();
    if graphic {
        blank = cols
            .iter()
            .enumerate()
            .filter(|(_, &c)| graphic_columns(kind).iter().any(|k| *table.headers[c] == **k) && part.view.hidden.iter().any(|h| crate::table::header_matches(&table.headers[c], h)))
            .map(|(i, _)| i)
            .collect();
        // Rows of jumpers (no target, a jumper number) keep their texts: the graphic lists
        // them below the strip.
        let jumper_col = cols.iter().position(|&c| *table.headers[c] == *"Jumper");
        for (k, row) in out_rows.iter_mut().enumerate() {
            let jumper_row = table.targets.get(shown[k]).copied().flatten().is_none() && jumper_col.is_some_and(|j| !row[j].is_empty());
            if jumper_row {
                continue;
            }
            for &i in &blank {
                if let Some(cell) = row.get_mut(i) {
                    cell.clear();
                }
            }
        }
    }
    if form.is_some_and(|f| f.blank_repeats) && !graphic && layout.is_none() {
        // Not below a heading or sums: the row above is not beside it.
        let mut below_row = Vec::new();
        let mut after_row = false;
        for l in page_lines {
            let is_row = matches!(l, Line::Row(_));
            if is_row {
                below_row.push(after_row);
            }
            after_row = is_row;
        }
        for i in (1..out_rows.len()).rev().filter(|&i| below_row.get(i).copied().unwrap_or(true)) {
            if !out_rows[i].is_empty() && out_rows[i][0] == out_rows[i - 1][0] {
                out_rows[i][0].clear();
            }
        }
    }
    let langs = &prj.languages;
    let tag_parts = part.view.tag_parts.filter(|t| !t.is_all());
    let group = part.group.as_ref().map(|g| tag_parts.filter(|_| table.all_tag_columns().any(|c| c == gc)).map_or_else(|| g.clone(), |parts| shorten_tags(g, &parts, &potential_names(an))));
    let title_in = |lang: &str| title_in(prj, form, &kind, group.as_deref(), lang);
    // Graphical and drawn forms have room for one line of title and place the header texts themselves.
    let stacks = !graphic && layout.is_none();
    let title = if stacks { langs.compose(&crate::model::PropLanguages::Source, &title_in) } else { langs.one_line(&title_in) };
    let header = |c: usize| if stacks { langs.compose(&crate::model::PropLanguages::Source, &|_| table.header_text(c).to_string()) } else { table.header_text(c).to_string() };
    show_texts(prj, &table, (&shown, &cols), &mut out_rows);
    let lineup = if kind == ReportId::from(ReportKind::TerminalLineup) { lineup_boxes(&table, &shown) } else { Vec::new() };
    let table_form = form.filter(|_| !graphic && layout.is_none());
    let summed = table_form.map(|f| form_totals(&report, f)).unwrap_or_default();
    // No total row when no summed column is shown.
    let sums = |rows: &[usize], label: &str| {
        let mut out = if summed.is_empty() { Vec::new() } else { total_row(&table, rows, &cols, &summed) };
        if out.iter().all(String::is_empty) {
            return Vec::new();
        }
        // In place of "Total", unless the first column is summed.
        if !label.is_empty() && cols.first().is_some_and(|&c| !summed.iter().any(|s| forms::find_column(&table.headers, s) == Some(c))) {
            out[0] = label.to_string();
        }
        out
    };
    let rows_before = |line: usize| all_lines[..line.min(all_lines.len())].iter().filter(|l| matches!(l, Line::Row(_))).count();
    let carry = table_form.is_some_and(|f| f.carry) && !is_plain(kind, form, &part.view);
    let totals = match table_form {
        Some(_) if more == 0 && !goes_on => sums(&rows, ""),
        Some(_) if carry => sums(&rows[..rows_before(part.first + page_lines.len())], tr("Carried forward")),
        _ => Vec::new(),
    };
    // The rows with the headings and sums between them.
    let mut marks: Vec<RowMark> = Vec::new();
    let mut line_rows: Vec<Option<usize>> = Vec::new();
    let heads = table_form.filter(|_| !is_plain(kind, form, &part.view)).map(|f| heading_columns(&table, f)).unwrap_or_default();
    if !heads.is_empty() || carry && part.first > 0 {
        let heading = |level: u8, row: usize| {
            let mut cells = vec![String::new(); cols.len()];
            if let (Some(cell), Some(&c)) = (cells.first_mut(), heads.get(level as usize)) {
                let value = table.rows[row].get(c).map(|v| v.trim()).filter(|v| !v.is_empty()).unwrap_or("–");
                let mut shown = [vec![value.to_string()]];
                show_texts(prj, &table, (&[row], &[c]), &mut shown);
                *cell = format!("{}: {}", table.header_text(c), shown[0][0]);
            }
            cells
        };
        let mut data = std::mem::take(&mut out_rows).into_iter();
        let mut push = |cells: Vec<String>, kind, level, row| {
            if !cells.is_empty() {
                out_rows.push(cells);
                marks.push(RowMark { kind, level });
                line_rows.push(row);
            }
        };
        if carry && part.first > 0 {
            push(sums(&rows[..rows_before(part.first)], tr("Brought forward")), RowKind::Sum, 0, None);
        }
        // The headings the rows of the page before stand under, again.
        let again = match page_lines.first().filter(|_| part.first > 0) {
            Some(Line::Row(i)) => Some((heads.len() as u8, *i)),
            Some(Line::Heading(first, i)) => Some((*first, *i)),
            Some(Line::Sum(level, from, _)) => Some((*level + 1, rows[*from])),
            None => None,
        };
        if let Some((levels, i)) = again {
            for level in 0..levels {
                push(heading(level, i), RowKind::Heading, level, None);
            }
        }
        for line in page_lines {
            match line {
                Line::Row(i) => push(data.next().unwrap_or_default(), RowKind::Row, 0, Some(*i)),
                Line::Heading(level, i) => push(heading(*level, *i), RowKind::Heading, *level, None),
                Line::Sum(level, from, to) => {
                    let value = rows.get(*from).and_then(|&i| table.rows[i].get(*heads.get(*level as usize)?)).map(|v| v.trim()).filter(|v| !v.is_empty()).unwrap_or("–");
                    push(sums(&rows[*from..*to], &tr_fmt!("Total {}", value)), RowKind::Sum, *level, None);
                }
            }
        }
    } else {
        line_rows = shown.iter().map(|&i| Some(i)).collect();
    }
    let of_line = |r: &Option<usize>| r.and_then(|i| table.targets[i]);
    let align = table_form
        .filter(|f| !f.align.is_empty())
        .map(|f| cols.iter().map(|&c| forms::header_value(&f.align, &table.headers[c]).copied().unwrap_or(crate::symbols::Anchor::Left)).collect())
        .unwrap_or_default();
    // The device tags of a table form link to their main functions.
    let device_links: Vec<usize> = if !graphic && layout.is_none() {
        table.device_link_columns.iter().filter_map(|dc| cols.iter().position(|c| c == dc)).collect()
    } else {
        Vec::new()
    };
    let layout_kept = layout.is_some();
    // Last: up to here the full tags tell the rows apart, and the drawing finds devices by them.
    let full_rows = tag_parts.map(|parts| shorten_rows(&mut out_rows, &table, &cols, &parts, &potential_names(an))).unwrap_or_default();
    Some(PageTable {
        title,
        // A column the graphic leaves out has no header either.
        headers: cols.iter().enumerate().map(|(i, &c)| if blank.contains(&i) { String::new() } else { header(c) }).collect(),
        widths: cols.iter().map(|&c| width(c)).collect(),
        rows: out_rows,
        full_rows,
        targets: line_rows.iter().map(of_line).collect(),
        links: Vec::new(),
        // Graphics and drawn forms place the plain texts.
        parts: if graphic || layout_kept { Vec::new() } else { cell_parts(&table, &line_rows, &cols) },
        per_page,
        text_size: form.map(|f| f.text_size).unwrap_or(0.0),
        more,
        continued: goes_on,
        lineup,
        source: String::new(),
        graphic,
        keys: if layout.is_some() { table.header_keys().into_iter().map(String::from).collect() } else { Vec::new() },
        layout,
        totals,
        marks,
        shade_rows: table_form.is_some_and(|f| f.shade_rows),
        align,
        tree: table.tree_column.and_then(|c| cols.iter().position(|&k| k == c)).filter(|_| !graphic && !table.depth.is_empty()),
        depth: if table.depth.is_empty() { Vec::new() } else { line_rows.iter().map(|r| r.and_then(|i| table.depth.get(i)).copied().unwrap_or(0)).collect() },
        colors: part.view.colors,
        jumper_numbers: !part.view.hide_jumper_numbers,
        link_column: table.tag_columns.iter().find_map(|tc| cols.iter().position(|&c| c == *tc)).filter(|_| !graphic),
        tag_pages: if graphic { tag_pages(prj) } else { Default::default() },
        mains: if device_links.is_empty() { Default::default() } else { an.index.devices.iter().filter_map(|(tag, d)| d.mains.first().map(|l| (tag.clone(), (l.page, l.pos)))).collect() },
        device_links,
    })
}

/// The cells with parts of the lines `shown` (none: no row of the table), at the shown columns `cols`.
fn cell_parts(table: &Table, shown: &[Option<usize>], cols: &[usize]) -> Vec<Vec<crate::table::CellParts>> {
    if table.parts.is_empty() {
        return Vec::new();
    }
    let at = |c: &crate::table::CellParts| Some(crate::table::CellParts { column: cols.iter().position(|&k| k == c.column)?, ..c.clone() });
    shown.iter().map(|r| r.map(|i| table.parts_of(i).iter().filter_map(at).collect()).unwrap_or_default()).collect()
}

/// The page of the first schematic symbol of every device tag.
pub fn tag_pages(prj: &Project) -> std::collections::BTreeMap<String, usize> {
    let mut out = std::collections::BTreeMap::new();
    for (pi, pg) in prj.pages.iter().enumerate().filter(|(_, p)| prj.analysed(p)) {
        for s in pg.symbols.iter().filter(|s| !s.tag.is_empty()) {
            out.entry(s.tag.clone()).or_insert(pi);
        }
    }
    out
}

/// The leading number of a cell (`1.5 m`, `2,5`) and the text after it.
pub fn cell_number(cell: &str) -> Option<(f64, &str)> {
    let cell = cell.trim();
    let end = cell.char_indices().find(|(i, c)| !(c.is_ascii_digit() || *c == '.' || *c == ',' || (*i == 0 && (*c == '-' || *c == '+')))).map(|(i, _)| i).unwrap_or(cell.len());
    let n: f64 = cell[..end].replace(',', ".").parse().ok()?;
    Some((n, cell[end..].trim()))
}

/// Total row of the rows `rows` of `table` for the shown columns `cols`: the sums
/// of the columns named in `summed` with the unit of their values, values of different
/// units (of [`Table::units`] too: currencies) apart and side by side, "Total" in the
/// first column when it is not summed. A value not known (`?`, `2.5 + ?`) makes the sum
/// `… + ?`.
pub fn total_row(table: &Table, rows: &[usize], cols: &[usize], summed: &[String]) -> Vec<String> {
    let mut out: Vec<String> = cols
        .iter()
        .map(|&c| {
            if !summed.iter().any(|s| forms::find_column(&table.headers, s) == Some(c)) {
                return String::new();
            }
            let unit_column = table.units.iter().find(|u| u.0 == c).map(|u| u.1);
            // (unit, sum, decimal places, a value, a value not known) in the order of the rows
            let mut sums: Vec<(&str, f64, usize, bool, bool)> = Vec::new();
            for &i in rows {
                let Some(cell) = table.rows[i].get(c).map(|s| s.trim()) else { continue };
                let (value, rest) = match cell_number(cell) {
                    Some((n, rest)) => (Some((n, decimals(cell))), rest),
                    None if cell == "?" => (None, ""),
                    None => continue,
                };
                let unknown = rest.ends_with('?');
                let own = rest.trim_end_matches('?').trim_end().trim_end_matches('+').trim_end();
                let unit = match unit_column {
                    Some(u) => table.rows[i].get(u).and_then(|cell| cell_number(cell)).and_then(|(_, rest)| rest.split_whitespace().last()).filter(|w| !w.starts_with('/')).unwrap_or(""),
                    None => own,
                };
                let at = match sums.iter().position(|s| s.0 == unit) {
                    Some(at) => at,
                    None => {
                        sums.push((unit, 0.0, 0, false, false));
                        sums.len() - 1
                    }
                };
                let s = &mut sums[at];
                if let Some((n, places)) = value {
                    s.1 += n;
                    s.2 = s.2.max(places);
                    s.3 = true;
                }
                s.4 |= unknown || value.is_none();
            }
            if sums.is_empty() {
                return "0".into();
            }
            // Values not known without a unit beside values with one: their sums are not known.
            let loose = sums.len() > 1 && sums.iter().any(|s| s.0.is_empty() && !s.3);
            if loose {
                sums.retain(|s| !s.0.is_empty() || s.3);
                if let Some(last) = sums.last_mut() {
                    last.4 = true;
                }
            }
            let several = sums.len() > 1;
            let texts: Vec<String> = sums
                .into_iter()
                .map(|(unit, sum, places, known, unknown)| {
                    let mut s = if known || !unknown { format!("{sum:.places$}") } else { "?".into() };
                    if s.starts_with('-') && s.chars().all(|c| matches!(c, '-' | '0' | '.')) {
                        s.remove(0);
                    }
                    // A currency is named by the column of the unit price unless there are several.
                    if !unit.is_empty() && (unit_column.is_none() || several) {
                        s = format!("{s} {unit}");
                    }
                    if known && unknown { format!("{s} + ?") } else { s }
                })
                .collect();
            texts.join(", ")
        })
        .collect();
    if out.iter().any(|c| !c.is_empty()) && out.first().is_some_and(String::is_empty) {
        out[0] = tr("Total").into();
    }
    out
}

/// The columns a form sums: those of its `totals` and, unless it hides them
/// ([`ReportForm::hide_sums`]), those the report sums itself in its total rows
/// ([`Table::sum_rows`], without [`Table::not_summed`]).
pub fn form_totals(report: &Table, form: &ReportForm) -> Vec<String> {
    let mut out = form.totals.clone();
    if !form.hide_sums {
        let sums = &report.rows[report.rows.len().saturating_sub(report.sum_rows)..];
        for (c, header) in report.headers.iter().enumerate().filter(|(c, _)| !report.not_summed.contains(c)) {
            let summed = sums.iter().any(|r| r.get(c).is_some_and(|v| v.trim() == "?" || cell_number(v).is_some()));
            if summed && !out.iter().any(|t| forms::find_column(std::slice::from_ref(header), t).is_some()) {
                out.push(header.to_string());
            }
        }
    }
    out
}

/// Decimal places of the leading number of a cell (at most 3).
fn decimals(cell: &str) -> usize {
    let digits = cell.trim().trim_start_matches(['-', '+']);
    let number = &digits[..digits.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ',')).unwrap_or(digits.len())];
    number.find(['.', ',']).map(|i| number.len() - i - 1).unwrap_or(0).min(3)
}

/// Drawing elements of the terminal line-up rows (all columns of the report).
fn lineup_boxes(table: &Table, rows: &[usize]) -> Vec<LineupBox> {
    let (Some(element), Some(label), Some(jumper), Some(width)) =
        (column(table, tr("Element")), column(table, tr("Designation")), column(table, tr("Jumper")), column(table, tr("Width (mm)")))
    else {
        return Vec::new();
    };
    rows.iter()
        .map(|&i| {
            let r = &table.rows[i];
            let kind = r[element].as_str();
            LineupBox {
                label: r[label].clone(),
                width: r[width].parse().unwrap_or(crate::strips::TERMINAL_WIDTH),
                jumper: r[jumper].parse().unwrap_or(0),
                accessory: r[label].is_empty(),
                spare: kind == tr("Spare terminal"),
            }
        })
        .collect()
}

/// How many of `rows` (their groups) a page shows from row `first` on: `per_page`, fewer where the next page then starts
/// with a group of which less than `keep` rows would fit on this one ([`ReportBlock::group_rows`]).
fn rows_from(rows: &[&str], first: usize, per_page: usize, keep: usize) -> usize {
    let end = first.saturating_add(per_page);
    if end >= rows.len() || keep < 2 {
        return per_page;
    }
    let cut = rows[first..end].iter().rev().take_while(|g| **g == rows[end]).count();
    // A group that fills the page from its first row goes on on the next one.
    if cut < keep && cut < per_page { per_page - cut } else { per_page }
}

/// Whether a block applies to the project ([`ReportBlock::condition`]). A condition that does not parse or fails is an
/// error: the block would lose its pages without a word.
pub fn applies(prj: &Project, b: &ReportBlock) -> Result<bool, String> {
    use crate::block_format::{describe, evaluate_text};
    let text = b.condition.trim();
    if text.is_empty() {
        return Ok(true);
    }
    match evaluate_text(prj, &crate::properties::Object::Project, text).map(|c| c.value) {
        Ok(crate::format_lang::Value::Error(e)) => Err(tr_fmt!("The condition of the report block {} fails: {}", b.name, e)),
        Ok(v) => Ok(v.truth()),
        Err(e) => Err(tr_fmt!("The condition of the report block {} fails: {}", b.name, describe(text, &e))),
    }
}

/// The names of the blocks that show the report `kind`.
pub fn blocks_of(prj: &Project, kind: ReportId) -> Vec<String> {
    prj.report_blocks.iter().filter(|b| b.kind == kind).map(|b| b.name.clone()).collect()
}

/// The pages of a block: (group, first row) per page.
pub fn block_pages(prj: &Project, an: &Analysis, block: &ReportBlock) -> Vec<(Option<String>, usize)> {
    block_pages_of(prj, an.report(prj, block.kind).as_deref(), block)
}

/// The rows of a report as a scheme shows them.
struct Shown<'a> {
    scheme: String,
    form: Option<&'a ReportForm>,
    table: Table,
}

impl<'a> Shown<'a> {
    fn new(prj: &'a Project, table: &Table, kind: ReportId, scheme: &str) -> Shown<'a> {
        let form = forms::report_form(prj, kind, scheme);
        Shown { scheme: scheme.to_string(), form, table: scheme_table(table, form) }
    }

    fn group(&self, row: usize) -> &str {
        self.table.rows[row].get(group_column(&self.table, self.form)).map_or("", String::as_str)
    }

    /// The rows of a group, by their place in the table.
    fn rows_of<'b>(&'b self, group: &'b str) -> impl Iterator<Item = usize> + 'b {
        let by = group_column(&self.table, self.form);
        (0..self.table.rows.len()).filter(move |&i| self.table.rows[i].get(by).is_some_and(|g| g == group))
    }

    /// The first line ([`lines`]) of each page of `per_page` lines of the rows `own`; `keep`: [`ReportBlock::group_rows`].
    fn starts(&self, own: &[usize], plain: bool, per_page: usize, keep: usize) -> Vec<usize> {
        let of_line = |l: &Line| match *l {
            Line::Row(i) | Line::Heading(_, i) => self.group(i),
            Line::Sum(_, from, _) => self.group(own[from]),
        };
        let all = lines(&self.table, own, self.form, plain);
        page_starts(&all, &breaks(&self.table, &all, self.form), per_page, keep, &of_line)
    }
}

/// The rows of a report block: as its scheme shows them, and as those the devices of its groups have of their own.
struct BlockRows<'a> {
    block: Shown<'a>,
    own: std::collections::BTreeMap<String, Shown<'a>>,
    /// The scheme in `own` of a group.
    of: std::collections::BTreeMap<String, String>,
}

impl<'a> BlockRows<'a> {
    fn new(prj: &'a Project, table: &Table, b: &ReportBlock) -> BlockRows<'a> {
        let block = Shown::new(prj, table, b.kind, &b.scheme);
        let (mut own, mut of) = (std::collections::BTreeMap::new(), std::collections::BTreeMap::new());
        if b.per_group {
            let by = group_column(&block.table, block.form);
            for g in groups(&block.table, by).into_iter().filter(|g| matches(&b.groups, g)) {
                let name = forms::own_scheme(prj, &g);
                // Of another report, or gone: the block's.
                let Some(form) = (!name.is_empty() && name != b.scheme).then(|| prj.library_report_scheme(b.kind, &name)).flatten().map(|s| &s.form) else { continue };
                // By another column its rows would be those of other groups.
                if group_column(&block.table, Some(form)) != by {
                    continue;
                }
                own.entry(name.clone()).or_insert_with(|| Shown::new(prj, table, b.kind, &name));
                of.insert(g, name);
            }
        }
        BlockRows { block, own, of }
    }

    fn shown(&self, group: Option<&str>) -> &Shown<'a> {
        group.and_then(|g| self.own.get(self.of.get(g)?)).unwrap_or(&self.block)
    }
}

/// A page of block `b` has another scheme than its group takes, since a device got or lost one of its own.
fn other_schemes(prj: &Project, b: &ReportBlock, rows: &BlockRows) -> bool {
    b.per_group && prj.pages.iter().filter_map(|p| p.report.as_ref()).any(|r| r.is_of(b) && r.scheme != rows.shown(r.group.as_deref()).scheme)
}

/// [`block_pages`] for a report table already made (none or a failed one: the report is not there).
pub fn block_pages_of(prj: &Project, table: Option<&Table>, block: &ReportBlock) -> Vec<(Option<String>, usize)> {
    match table.filter(|t| !t.failed) {
        Some(table) => pages_of_rows(prj, &BlockRows::new(prj, table, block), block),
        None => vec![(None, 0)],
    }
}

/// The pages of a block whose rows are made; none when it does not apply to the project ([`applies`]).
fn pages_of_rows(prj: &Project, block_rows: &BlockRows, block: &ReportBlock) -> Vec<(Option<String>, usize)> {
    if applies(prj, block) == Ok(false) {
        return Vec::new();
    }
    let per_page = |form: Option<&ReportForm>| page_rows(block.kind, form, form.is_none_or(|f| f.layout.is_none()) && view_graphic(block.kind, form, &block.view));
    let plain = |form: Option<&ReportForm>| is_plain(block.kind, form, &block.view);
    let all = &block_rows.block;
    if !block.per_group {
        let own: Vec<usize> = (0..all.table.rows.len()).filter(|&i| matches(&block.groups, all.group(i))).collect();
        return all.starts(&own, plain(all.form), per_page(all.form), block.group_rows).into_iter().map(|f| (None, f)).collect();
    }
    let mut out = Vec::new();
    for g in groups(&all.table, group_column(&all.table, all.form)).into_iter().filter(|g| matches(&block.groups, g)) {
        let shown = block_rows.shown(Some(&g));
        let own: Vec<usize> = shown.rows_of(&g).collect();
        out.extend(shown.starts(&own, plain(shown.form), per_page(shown.form), 0).into_iter().map(|f| (Some(g.clone()), f)));
    }
    if out.is_empty() && block.empty_page {
        out.push((None, 0));
    }
    out
}

/// The rows the page of block `b` from row `first` on is limited to ([`ReportPart::rows`]), `want` the pages of the block:
/// up to the next page where groups end pages early.
fn rows_until_next(b: &ReportBlock, want: &[(Option<String>, usize)], first: usize) -> usize {
    if b.per_group || b.group_rows < 2 {
        return 0;
    }
    want.iter().find(|w| w.1 > first).map_or(0, |w| w.1 - first)
}

/// The pages of block `b` are those of `want`, each once and with its rows.
fn has_pages(prj: &Project, b: &ReportBlock, want: Vec<(Option<String>, usize)>) -> bool {
    let mut have: Vec<_> = prj.pages.iter().filter_map(|p| p.report.as_ref()).filter(|r| r.is_of(b)).map(|r| (r.group.clone(), r.first, r.rows)).collect();
    let mut need: Vec<_> = want.iter().map(|(group, first)| (group.clone(), *first, rows_until_next(b, &want, *first))).collect();
    have.sort();
    need.sort();
    have == need
}

/// A page of all groups in block `b` with pages for every group ([`ReportBlock::empty_page`]) is limited to groups the
/// block no longer takes: neither its place nor its rows tell.
fn other_groups(prj: &Project, b: &ReportBlock) -> bool {
    b.per_group && prj.pages.iter().filter_map(|p| p.report.as_ref()).any(|r| r.is_of(b) && r.group.is_none() && r.groups != b.groups)
}

/// The title of a report with `form`: that of the form, else its own.
fn title_of(kind: ReportId, form: Option<&ReportForm>) -> String {
    form.map(|f| f.title.clone()).filter(|t| !t.is_empty()).unwrap_or_else(|| kind.title())
}

/// The description of a page without a text of its block.
fn plain_description(title: &str, group: Option<&str>) -> String {
    match group {
        Some(g) if !g.is_empty() => format!("{title} {g}"),
        _ => title.to_string(),
    }
}

/// The description of the page `key` of block `b`, whose pages are `want`: the title of the report with the group, or the
/// text of the block ([`ReportBlock::description`]) with its placeholders: `{report}` (that title), `{group}`, `{from}`
/// and `{to}` (the groups of the first and last row of the page), `{page}` and `{pages}` (of the group) and the columns
/// of the report by their header, as in the first row of the page. A name that is none of them stays as typed. Title
/// and rows are those of the scheme the group has of its own. `block_rows`: none when the report is not there.
fn describe(prj: &Project, block_rows: Option<&BlockRows>, b: &ReportBlock, want: &[(Option<String>, usize)], key: &(Option<String>, usize)) -> String {
    let (group, first) = (key.0.as_deref(), key.1);
    let shown = block_rows.map(|r| r.shown(group));
    let (form, table) = (shown.map_or_else(|| forms::report_form(prj, b.kind, &b.scheme), |s| s.form), shown.map(|s| &s.table));
    let title = title_of(b.kind, form);
    if b.description.is_empty() {
        return plain_description(&title, group);
    }
    let of_group: Vec<usize> = want.iter().filter(|w| w.0 == key.0).map(|w| w.1).collect();
    let page = of_group.iter().position(|f| *f == first).unwrap_or(0);
    let gc = table.map_or(0, |t| group_column(t, form));
    let of_row = |r: &Vec<String>| r.get(gc).cloned().unwrap_or_default();
    let rows: Vec<&Vec<String>> = table
        .iter()
        .flat_map(|t| {
            let rows: Vec<usize> = (0..t.rows.len()).filter(|&i| group.map_or_else(|| matches(&b.groups, &of_row(&t.rows[i])), |g| of_row(&t.rows[i]) == g)).collect();
            let page = lines(t, &rows, form, is_plain(b.kind, form, &b.view)).into_iter().skip(first).take(of_group.get(page + 1).map_or(usize::MAX, |next| next - first));
            page.filter_map(|l| if let Line::Row(i) = l { Some(&t.rows[i]) } else { None }).collect::<Vec<_>>()
        })
        .collect();
    let value = |name: &str| -> Option<String> {
        let cell = |r: Option<&&Vec<String>>| r.map(|r| of_row(r)).unwrap_or_default();
        Some(match name {
            "report" => title.clone(),
            "group" => group.unwrap_or_default().to_string(),
            "from" => cell(rows.first()),
            "to" => cell(rows.last()),
            "page" => (page + 1).to_string(),
            "pages" => of_group.len().to_string(),
            _ => {
                let c = column(table?, name)?;
                rows.first().and_then(|r| r.get(c)).cloned().unwrap_or_default()
            }
        })
    };
    let mut out = String::new();
    let mut rest = b.description.as_str();
    while let Some((before, after)) = rest.split_once('{') {
        out.push_str(before);
        match after.split_once('}').and_then(|(name, tail)| Some((value(name.trim())?, tail))) {
            Some((text, tail)) => {
                out.push_str(&text);
                rest = tail;
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out.trim().to_string()
}

/// Gives a page of `group` the structure of the device tag the group is, when the block wants it
/// ([`ReportBlock::own_structure`]); a tag without one leaves that of the block.
fn take_structure(prj: &mut Project, i: usize, b: &ReportBlock, group: &Option<String>) {
    let Some(tag) = group.as_deref().filter(|_| b.own_structure) else { return };
    let dt = crate::structure::Dt::parse(tag);
    let own = [dt.assignment, dt.function, dt.installation, dt.location];
    let new = if own.iter().all(String::is_empty) { [String::new(), b.function.clone(), String::new(), b.location.clone()] } else { own };
    let pg = &prj.pages[i];
    // Compared first: a page written to is a page changed.
    if [&pg.assignment, &pg.function, &pg.installation, &pg.location] != new.each_ref() {
        let pg = &mut prj.pages[i];
        [pg.assignment, pg.function, pg.installation, pg.location] = new;
    }
}

/// Numbers the pages `pages` of a block, in their order: on from the last page before them in their section (with page
/// numbers per designation: from the highest page of their designation), past the numbers other pages have.
fn number_pages(prj: &mut Project, pages: &[usize], n: BlockNumbering) {
    let Some(&start) = pages.iter().min() else { return };
    let per = prj.structures.page_numbers == crate::model::structure::PageNumbers::PerDesignation;
    let mut names: Vec<String> = Vec::new();
    // (a page of the count, its last number); per designation a count each.
    let mut counts: Vec<(usize, u64)> = Vec::new();
    // The group before and the name of its first page with how many subpages it has.
    let mut head: Option<(Option<String>, String, u32)> = None;
    for &i in pages {
        let group = prj.pages[i].report.as_ref().and_then(|r| r.group.clone());
        let alike = |a: usize| sections::of_page(prj, a) == sections::of_page(prj, i) && (!per || sections::same_designation(prj, &prj.pages[a], &prj.pages[i]));
        let taken = |name: &str| {
            let others = prj.pages.iter().enumerate().filter(|(j, _)| !pages.contains(j)).any(|(j, p)| p.name == name && (!per || sections::same_designation(prj, &prj.pages[j], &prj.pages[i])));
            others || pages.iter().zip(&names).any(|(&j, own)| own == name && (!per || sections::same_designation(prj, &prj.pages[j], &prj.pages[i])))
        };
        let further = head.as_ref().is_some_and(|h| h.0 == group);
        if let Some((_, base, k)) = head.as_mut().filter(|_| further && n.subpages) {
            let (last, name) = (*k + 1..).map(|k| (k, format!("{base}.{k}"))).find(|(_, name)| !taken(name)).expect("a number is free");
            *k = last;
            names.push(name);
            continue;
        }
        let at = counts.iter().position(|c| alike(c.0));
        let last = match at {
            Some(c) => counts[c].1,
            None => (0..prj.pages.len()).filter(|j| (per || *j < start) && !pages.contains(j) && alike(*j)).filter_map(|j| sections::page_number(prj, j)).max().unwrap_or(0),
        };
        let first = at.is_none() || n.every_group && !further;
        let mut number = if first { n.next(last) } else { last.saturating_add(1) };
        let prefix = sections::prefix(prj, sections::of_page(prj, i));
        while taken(&format!("{prefix}{number}")) {
            number = if first && n.round > 1 { n.next(number) } else { number.saturating_add(1) };
        }
        let name = format!("{prefix}{number}");
        match at {
            Some(c) => counts[c].1 = number,
            None => counts.push((i, number)),
        }
        head = Some((group, name.clone(), 0));
        names.push(name);
    }
    for (&i, name) in pages.iter().zip(names) {
        prj.give_page_number(i, name);
    }
}

/// Refuses to change the pages that `mine` selects when one is locked or protected.
fn refuse_held(prj: &Project, mine: impl Fn(&Page) -> bool) -> Result<(), String> {
    if let Some(pg) = prj.pages.iter().find(|p| mine(p) && p.locked) {
        return Err(tr_fmt!("Page {} is locked", pg.name));
    }
    if let Some(pg) = prj.pages.iter().find(|p| mine(p) && prj.protection.objects.contains_key(&p.id)) {
        return Err(tr_fmt!("Page {} is protected: remove its protection to change or delete it", pg.name));
    }
    Ok(())
}

/// Removes the pages that `mine` selects and returns where they were and their names.
fn take_pages(prj: &mut Project, mine: impl Fn(&Page) -> bool) -> Result<(usize, VecDeque<String>), String> {
    refuse_held(prj, &mine)?;
    let at = prj.pages.iter().position(&mine).unwrap_or(prj.pages.len());
    let names = prj.pages.iter().filter(|p| mine(p)).map(|p| p.name.clone()).collect();
    prj.pages.retain(|p| !mine(p));
    Ok((at, names))
}

/// The analysis has the rows of report `kind`: it knows the report, and its table did not fail ([`Table::failed`]).
fn available(prj: &Project, an: &Analysis, kind: ReportId) -> bool {
    an.report(prj, kind).is_some_and(|t| !t.failed)
}

/// The groups of the report of a block in the order of its rows (none: the report is
/// not there).
fn block_groups(prj: &Project, an: &Analysis, b: &ReportBlock) -> Vec<String> {
    let Some(table) = an.report(prj, b.kind) else { return Vec::new() };
    let form = forms::report_form(prj, b.kind, &b.scheme);
    let table = scheme_table(&table, form);
    groups(&table, group_column(&table, form))
}

/// The hash of what block `b` shows of its report ([`ReportBlock::result`]): the filtered and sorted rows of its groups
/// and the pages they take. None: the report is not there.
fn result(prj: &Project, an: &Analysis, b: &ReportBlock) -> Option<String> {
    let table = an.report(prj, b.kind).filter(|t| !t.failed)?;
    let block_rows = BlockRows::new(prj, &table, b);
    let shown = &block_rows.block;
    let rows: Vec<&Vec<String>> = (0..shown.table.rows.len()).filter(|&i| matches(&b.groups, shown.group(i))).map(|i| &shown.table.rows[i]).collect();
    let mut content = serde_json::to_vec(&(b.kind.as_str(), &b.scheme, pages_of_rows(prj, &block_rows, b), shown.table.header_keys(), rows)).ok()?;
    for (group, scheme) in &block_rows.of {
        let shown = block_rows.shown(Some(group));
        content.extend(serde_json::to_vec(&(group, scheme, shown.table.header_keys(), shown.rows_of(group).map(|i| &shown.table.rows[i]).collect::<Vec<_>>())).ok()?);
    }
    // Settings that change the pages, only once used: the hashes of older files stay as they are.
    if !b.description.is_empty() || b.own_structure || b.numbering.is_some() {
        content.extend(serde_json::to_vec(&(&b.description, b.own_structure, &b.numbering)).ok()?);
    }
    // Only once used: the hashes of older files stay as they are.
    if !b.condition.is_empty() {
        content.extend(b.condition.as_bytes());
    }
    Some(format!("{}:{}", openecraft_i18n::lang().code(), &blake3::hash(&content).to_hex()[..16]))
}

/// The report of block `b` changed since its pages were generated, by an analysis in the language of its hash. A block
/// without a hash, or one that follows the project, only tells whether it has the pages its rows need. A
/// frozen block is never out of date; none: the report is not there.
fn out_of_date(prj: &Project, an: &Analysis, b: &ReportBlock) -> Option<bool> {
    if b.frozen {
        return Some(false);
    }
    let table = an.report(prj, b.kind).filter(|t| !t.failed)?;
    // Without the catalog of its language the texts of the report would be English: its hash tells nothing then.
    let readable = b.result.split_once(':').and_then(|(code, _)| openecraft_i18n::Lang::from_code(code)).is_none_or(openecraft_i18n::loaded);
    let changed = !b.auto && !b.result.is_empty() && readable && result(prj, an, b).is_some_and(|now| now != b.result);
    let rows = BlockRows::new(prj, &table, b);
    Some(changed || !has_pages(prj, b, pages_of_rows(prj, &rows, b)) || other_groups(prj, b) || other_schemes(prj, b, &rows))
}

/// Whether each report block is out of date (derived, nothing is stored; none: its report is not there). `analyse`
/// gives the analysis of `prj` with its reports; it runs once for each language the blocks were generated in, so that
/// another language of the program is no change of a report.
pub fn out_of_date_blocks(prj: &Project, mut analyse: impl FnMut() -> Analysis) -> Vec<Option<bool>> {
    let lang_of = |b: &ReportBlock| b.result.split_once(':').filter(|_| !b.auto && !b.frozen).and_then(|(code, _)| openecraft_i18n::Lang::from_code(code)).unwrap_or_else(openecraft_i18n::lang);
    let mut out = vec![None; prj.report_blocks.len()];
    let mut done = Vec::new();
    for lang in prj.report_blocks.iter().map(lang_of) {
        if done.contains(&lang) {
            continue;
        }
        done.push(lang);
        openecraft_i18n::with_lang(lang, || {
            let an = analyse();
            for (state, b) in out.iter_mut().zip(&prj.report_blocks) {
                if lang_of(b) == lang {
                    *state = out_of_date(prj, &an, b);
                }
            }
        });
    }
    out
}

/// What [`regenerate_outdated`] did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Regenerated {
    /// The blocks generated again.
    pub blocks: Vec<String>,
    /// Why others that are out of date were not, a sentence each.
    pub refused: Vec<String>,
}

/// The message that a report block got no pages, with the reason.
pub fn stays_out_of_date(block: &str, reason: &str) -> String {
    tr_fmt!("Report block {} stays out of date: {}", block, reason)
}

/// A block a batch may generate again: a frozen one stays as it is, one that follows the project does so by itself
/// ([`follow`]), and a branch limited to a working section leaves the report pages to the project it is merged into.
pub fn regenerates(prj: &Project) -> bool {
    prj.branch_limit().is_none() && prj.report_blocks.iter().any(|b| !b.frozen && !b.auto)
}

/// Generates the report blocks that are out of date ([`out_of_date_blocks`]) again, each in the language of its pages.
/// One with a locked or protected page stays as it is, out of date, and is named; the others are generated all the same.
/// One round: a report the pages made here change once more (a table of contents) may be out of date again. `analyse`
/// gives the analysis of a project with its reports and its 3D routing.
pub fn regenerate_outdated(prj: &mut Project, mut analyse: impl FnMut(&Project) -> Analysis) -> Regenerated {
    use openecraft_i18n::{lang, loaded, with_lang, Lang};
    let mut out = Regenerated::default();
    if !regenerates(prj) {
        return out;
    }
    let states = out_of_date_blocks(prj, || analyse(prj));
    let mut stale: Vec<(Lang, usize)> = Vec::new();
    for (i, b) in prj.report_blocks.iter().enumerate().filter(|(i, b)| !b.auto && states[*i] == Some(true)) {
        // Without the catalog of its language the pages would get English texts.
        let of = b.result.split_once(':').and_then(|(code, _)| Lang::from_code(code)).filter(|l| loaded(*l));
        stale.push((of.unwrap_or_else(lang), i));
    }
    while let Some(&(of, _)) = stale.first() {
        let (now, later): (Vec<_>, Vec<_>) = stale.into_iter().partition(|(l, _)| *l == of);
        stale = later;
        let blocks: Vec<usize> = now.into_iter().map(|(_, i)| i).collect();
        let reasons = with_lang(of, || {
            let an = analyse(prj);
            let names: Vec<String> = blocks.iter().map(|&i| prj.report_blocks[i].name.clone()).collect();
            tables_first(prj, &an, |b| names.contains(&b.name));
            let before = report_pages_now(prj);
            let (mut made, mut reasons) = (Vec::new(), Vec::new());
            for &i in &blocks {
                let mut next = prj.clone();
                let done = generate_pages(&mut next, &an, i).and_then(|_| crate::model::protection::refused(prj, &next, "generate_report_blocks").map_or(Ok(()), Err));
                match done {
                    Ok(()) => {
                        *prj = next;
                        made.push(i);
                    }
                    Err(reason) => reasons.push((i, reason)),
                }
            }
            keep_results(prj, &an, &made, &before);
            out.blocks.extend(made.iter().map(|&i| prj.report_blocks[i].name.clone()));
            reasons
        });
        // Told in the language of the program.
        out.refused.extend(reasons.into_iter().map(|(i, reason)| stays_out_of_date(&prj.report_blocks[i].name, &reason)));
    }
    out
}

/// The report pages with their places: what a generation changes.
fn report_pages_now(prj: &Project) -> Vec<(usize, Page)> {
    prj.pages.iter().enumerate().filter(|(_, p)| p.report.is_some()).map(|(i, p)| (i, p.clone())).collect()
}

/// The analysis of `prj` with the reports of `an`, with its 3D routing: `an` may hold an interim one
/// ([`Analysis::routes_pending`]), whose rows are not to be kept.
/// shortcut: built from nothing, also for a report without routes; hand over the queries of the session when it is felt.
fn complete(prj: &Project, an: &Analysis) -> Analysis {
    let mut now = Analysis::build(prj);
    now.set_reports(an.reports().to_vec());
    now
}

/// Keeps the hash of the report the pages of `blocks` were just generated from. Pages added or removed can change the
/// reports themselves (a table of contents), so the hash is then of the project with them.
fn keep_results(prj: &mut Project, an: &Analysis, blocks: &[usize], before: &[(usize, Page)]) {
    let hashed: Vec<usize> = blocks.iter().copied().filter(|&i| !prj.report_blocks[i].auto).collect();
    let rebuilt = (!hashed.is_empty() && report_pages_now(prj) != before).then(|| complete(prj, an));
    let an = rebuilt.as_ref().unwrap_or(an);
    for &i in blocks {
        let b = &prj.report_blocks[i];
        let now = if b.auto { Some(String::new()) } else { result(prj, an, b) };
        if let Some(now) = now {
            prj.report_blocks[i].result = now;
        }
    }
}

/// Generates the pages of a report block ([`generate_pages`]) and keeps the hash of its report, which tells later
/// whether it is out of date. A frozen block is refused.
pub fn generate(prj: &mut Project, an: &Analysis, block: usize) -> Result<usize, String> {
    let routed = an.routes_pending.then(|| complete(prj, an));
    let an = routed.as_ref().unwrap_or(an);
    let before = report_pages_now(prj);
    let n = generate_pages(prj, an, block)?;
    keep_results(prj, an, &[block], &before);
    Ok(n)
}

/// Freezes report block `block` (its pages keep the content they show with `an`, the analysis of `prj`) or lets it
/// follow the report again (its pages show the rows as they are now; it may be out of date).
pub fn set_frozen(prj: &mut Project, an: &Analysis, block: usize, frozen: bool) -> Result<(), String> {
    let b = prj.report_blocks.get(block).cloned().ok_or_else(|| tr_fmt!("No report block {}", block + 1))?;
    if b.frozen == frozen {
        return Ok(());
    }
    let mut routed = (frozen && an.routes_pending).then(|| complete(prj, an));
    // A block that follows the project may have the pages of an interim routing.
    if frozen && !fits(prj, routed.as_ref().unwrap_or(an), &b, false) {
        generate_pages(prj, routed.as_ref().unwrap_or(an), block)?;
        routed = Some(complete(prj, an));
    }
    let an = routed.as_ref().unwrap_or(an);
    let own: Vec<usize> = (0..prj.pages.len()).filter(|&i| prj.pages[i].report.as_ref().is_some_and(|r| r.is_of(&b))).collect();
    if let Some(&i) = own.iter().find(|&&i| prj.pages[i].locked) {
        return Err(tr_fmt!("Page {} is locked", prj.pages[i].name));
    }
    if frozen && !available(prj, an, b.kind) {
        return Err(tr_fmt!("The report of block {} is not available", b.name));
    }
    // All tables first: they are of the project as the analysis knows it.
    let tables: Vec<Option<PageTable>> = own.iter().map(|&i| if frozen { page_table(prj, an, i).map(|t| fixed(prj, t)) } else { None }).collect();
    for (&i, table) in own.iter().zip(tables) {
        if let Some(r) = prj.pages[i].report.as_mut() {
            r.held = table.is_some();
            r.frozen = table;
        }
    }
    prj.report_blocks[block].frozen = frozen;
    Ok(())
}

/// Detaches the pages of the frozen report block `block`: they become pages of their own that keep their content, and
/// the block has none until it is unfrozen and generated. Returns their names. A block that is not frozen and a locked
/// or protected page are refused.
pub fn detach_pages(prj: &mut Project, block: usize) -> Result<Vec<String>, String> {
    let b = prj.report_blocks.get(block).cloned().ok_or_else(|| tr_fmt!("No report block {}", block + 1))?;
    if !b.frozen {
        return Err(tr_fmt!("Report block {} is not frozen", b.name));
    }
    let mine = |p: &Page| p.report.as_ref().is_some_and(|r| r.is_of(&b));
    refuse_held(prj, mine)?;
    let mut names = Vec::new();
    for p in prj.whole_pages_mut_if(mine) {
        names.push(p.name.clone());
        if let Some(r) = p.report.as_mut() {
            r.block.clear();
            (r.block_id, r.held) = (0, false);
        }
    }
    Ok(names)
}

/// The table as a fixed page keeps it: what the file does not hold left out, its rows leading to pages by their ids.
fn fixed(prj: &Project, mut table: PageTable) -> PageTable {
    table.links = table.targets.iter().map(|t| t.and_then(|(page, item)| Some([prj.pages.get(page)?.id, item]))).collect();
    if table.links.iter().all(Option::is_none) {
        table.links.clear();
    }
    table.targets.clear();
    table.parts.clear();
    table.link_column = None;
    table.device_links.clear();
    table.mains.clear();
    table.tag_pages.clear();
    table
}

/// Removes report block `block`; the pages it generated stay as pages of their own, which no later block of the same
/// name takes over.
pub fn remove_block(prj: &mut Project, block: usize) {
    let b = prj.report_blocks.remove(block);
    // A page fixed for itself too. One output from another project names the block of that project and keeps it.
    for r in prj.whole_pages_mut_if(|p| p.report.as_ref().is_some_and(|r| r.names(&b))).filter_map(|p| p.report.as_mut()) {
        r.block.clear();
        r.block_id = 0;
        // Nothing could unfreeze a page the block froze: it is live from now on.
        if std::mem::take(&mut r.held) {
            r.frozen = None;
        }
    }
}

/// Generates the pages of a report block: the pages it generated before stay where they
/// are in their section (also after the user moved them) with their names and views,
/// pages no longer needed go, new ones come after the page before them in the block (of
/// the same group first), with the view of a page of their group. The pages of a block
/// are kept in one section: the block's [`ReportBlock::section`], else the section of
/// its first page (a first page moved into another section takes the others with it).
/// Returns the number of pages.
fn generate_pages(prj: &mut Project, an: &Analysis, block: usize) -> Result<usize, String> {
    let b = prj.report_blocks.get(block).cloned().ok_or_else(|| tr_fmt!("No report block {}", block + 1))?;
    if b.frozen {
        return Err(tr_fmt!("Report block {} is frozen", b.name));
    }
    let mine = |p: &Page| p.report.as_ref().is_some_and(|r| r.is_of(&b));
    if let Some(pg) = prj.pages.iter().find(|p| mine(p) && p.locked) {
        return Err(tr_fmt!("Page {} is locked", pg.name));
    }
    // A report the analysis does not know (a plugin's, read without its plugins) or that
    // failed keeps the pages it has.
    if !available(prj, an, b.kind) && prj.pages.iter().any(mine) {
        return Ok(prj.pages.iter().filter(|p| mine(p)).count());
    }
    applies(prj, &b)?;
    let want = block_pages(prj, an, &b);
    if want.is_empty() && !prj.pages.is_empty() && prj.pages.iter().all(mine) {
        return Err(tr("The last page cannot be deleted").into());
    }
    // The texts of the pages, and the scheme of each group that has one of its own.
    let (texts, own) = {
        let table = an.report(prj, b.kind).filter(|t| !t.failed);
        let rows = table.as_deref().map(|t| BlockRows::new(prj, t, &b));
        let texts: Vec<String> = want.iter().map(|key| describe(prj, rows.as_ref(), &b, &want, key)).collect();
        (texts, rows.map(|r| r.of).unwrap_or_default())
    };
    let scheme_of = |group: &Option<String>| group.as_ref().and_then(|g| own.get(g)).unwrap_or(&b.scheme);
    let titles: std::collections::BTreeMap<&String, String> = own.values().chain([&b.scheme]).map(|s| (s, title_of(b.kind, forms::report_form(prj, b.kind, s)))).collect();
    let at_first = prj.pages.iter().position(mine).unwrap_or(prj.pages.len());
    let describe = |key: &(Option<String>, usize)| match want.iter().position(|w| w == key) {
        Some(i) => texts[i].clone(),
        None => plain_description(&titles[scheme_of(&key.0)], key.0.as_deref()),
    };
    let key_of = |p: &Page| p.report.as_ref().map(|r| (r.group.clone(), r.first));
    // The order of the pages in the block: by the groups of the report, then by row.
    let order = if prj.pages.iter().any(mine) { block_groups(prj, an, &b) } else { Vec::new() };
    let rank = |p: &Page| key_of(p).map(|(g, first)| (g.map_or(0, |g| order.iter().position(|o| *o == g).unwrap_or(order.len())), first));
    let first_page = (0..prj.pages.len()).filter(|&i| mine(&prj.pages[i])).min_by_key(|&i| (rank(&prj.pages[i]), i));
    // New pages look like the first one.
    let look = first_page.map(|i| (prj.pages[i].frame.clone(), prj.pages[i].title_block.clone())).unwrap_or_default();
    let section = match sections::get(prj, b.section) {
        Some(s) => Some(s.id),
        None => first_page.map(|i| sections::of_page(prj, i)),
    };
    // Pages no longer wanted, or there twice (two branches that each generated them, merged),
    // take the place of the wanted ones that have none (in the order of the block, those in
    // its section first, keeping their names and places); the rest go.
    let have: Vec<(Option<String>, usize)> = prj.pages.iter().filter(|p| mine(p)).filter_map(key_of).collect();
    let mut missing = want.iter().filter(|w| !have.contains(w));
    let mut seen = std::collections::BTreeSet::new();
    let mut spare: Vec<usize> = (0..prj.pages.len()).filter(|&i| mine(&prj.pages[i]) && !key_of(&prj.pages[i]).is_some_and(|k| want.contains(&k) && seen.insert(k))).collect();
    spare.sort_by_key(|&i| (section.is_some_and(|s| sections::of_page(prj, i) != s), rank(&prj.pages[i]), i));
    let mut gone = Vec::new();
    for i in spare {
        match missing.next() {
            Some((group, first)) => {
                let p = &mut prj.pages[i];
                if let Some(r) = p.report.as_mut() {
                    r.group = group.clone();
                    r.first = *first;
                }
                p.description = describe(&(group.clone(), *first));
            }
            None => gone.push(i),
        }
    }
    gone.sort_unstable();
    for i in gone.into_iter().rev() {
        prj.pages.remove(i);
    }
    let find = |prj: &Project, key: &(Option<String>, usize)| prj.pages.iter().position(|p| mine(p) && p.report.as_ref().is_some_and(|r| r.group == key.0 && r.first == key.1));
    for (k, key) in want.iter().enumerate() {
        if find(prj, key).is_some() {
            continue;
        }
        // After the page before it in the block, else where the block's pages were (at the
        // end of the block's section when that is elsewhere).
        let before = want[..k].iter().rev().find_map(|w| find(prj, w));
        let at = match (before, section) {
            (Some(i), _) => i + 1,
            (None, Some(s)) if sections::section_at(prj, at_first.min(prj.pages.len())) != s => {
                (0..prj.pages.len()).rev().find(|&i| sections::of_page(prj, i) == s).map_or(at_first.min(prj.pages.len()), |i| i + 1)
            }
            _ => at_first.min(prj.pages.len()),
        };
        let view = prj.pages.iter().filter(|p| mine(p)).filter_map(|p| p.report.as_ref()).find(|r| r.group == key.0).map(|r| r.view.clone()).unwrap_or_else(|| b.view.clone());
        // A page after the first of the block is named after it: S3, S3.1, S3.2 …
        let name = match want[..k].iter().find_map(|w| find(prj, w)).map(|i| prj.pages[i].name.clone()) {
            Some(base) => (k..).map(|n| format!("{base}.{n}")).find(|n| !prj.pages.iter().any(|p| &p.name == n)).unwrap_or(base),
            None => match section {
                Some(s) => sections::next_page_name(prj, s),
                None => crate::ops::next_page_name(prj, at),
            },
        };
        // The page before it with the same rows says what they are, also in the words of the user.
        let same = before.filter(|&i| prj.pages[i].report.as_ref().is_some_and(|r| r.group == key.0));
        let description = same.map_or_else(|| describe(key), |i| prj.pages[i].description.clone());
        let id = prj.new_id();
        let mut page = Page::new(id, &name, &description, PageKind::Report(b.kind));
        page.function = b.function.clone();
        page.location = b.location.clone();
        (page.frame, page.title_block) = look.clone();
        let groups = b.page_groups(key.0.as_deref()).to_string();
        page.report = Some(ReportPart { block: b.name.clone(), block_id: b.id, scheme: scheme_of(&key.0).clone(), group: key.0.clone(), first: key.1, view, groups, rows: rows_until_next(&b, &want, key.1), ..Default::default() });
        let i = crate::ops::insert_page(prj, at, page);
        prj.page_number_given(i);
        // The first page of the block in a section that has no pages yet.
        if let Some(s) = section.filter(|&s| before.is_none() && sections::of_page(prj, i) != s) {
            prj.pages[i].section = s;
            sections::sort_pages(prj);
        }
    }
    // Pages of the block in another section join it, after the page before them.
    if let Some(s) = section {
        for (k, key) in want.iter().enumerate() {
            let Some(i) = find(prj, key).filter(|&i| sections::of_page(prj, i) != s) else { continue };
            let before = want[..k].iter().rev().find_map(|w| find(prj, w)).filter(|&j| sections::of_page(prj, j) == s).map(|j| j + 1);
            sections::move_page_to(prj, i, s, before).map_err(|e| tr(e).to_string())?;
        }
    }
    // The kept pages take the block's report, scheme, groups and rows.
    let kind = PageKind::Report(b.kind);
    let other = |p: &&Page| mine(p) && (p.kind != kind || p.report.as_ref().is_some_and(|r| r.scheme != *scheme_of(&r.group) || r.groups != b.page_groups(r.group.as_deref()) || r.rows != rows_until_next(&b, &want, r.first)));
    for p in prj.pages.iter_mut().filter(other) {
        let Some(r) = p.report.as_mut() else { continue };
        r.scheme = scheme_of(&r.group).clone();
        r.groups = b.page_groups(r.group.as_deref()).to_string();
        r.rows = rows_until_next(&b, &want, r.first);
        if p.kind != kind {
            p.kind = kind;
            let key = (r.group.clone(), r.first);
            p.description = describe(&key);
        }
    }
    for (key, text) in want.iter().zip(&texts) {
        let Some(i) = find(prj, key) else { continue };
        // Compared first: a page written to is a page changed.
        if !b.description.is_empty() && prj.pages[i].description != *text {
            prj.pages[i].description = text.clone();
        }
        take_structure(prj, i, &b, &key.0);
    }
    if let Some(numbering) = b.numbering {
        let pages: Vec<usize> = want.iter().filter_map(|key| find(prj, key)).collect();
        number_pages(prj, &pages, numbering);
    }
    // Pages that went take their PDM links with them.
    prj.integration.drop_deleted_pages(&prj.pages);
    Ok(want.len())
}

/// The report blocks that follow the project ([`ReportBlock::auto`]) whose pages no
/// longer fit their rows are generated again with the analysis `an` of the project (the
/// one the editor holds anyway, so that this costs no analysis of its own). Returns the
/// number of blocks generated.
pub fn follow(prj: &mut Project, an: &Analysis) -> usize {
    follow_beside(prj, an, false)
}

/// [`follow`] where an edit may be `open`: the groups of a page may be typed at this moment then, so that a page with
/// other groups than its block is left until the edit is committed.
pub fn follow_beside(prj: &mut Project, an: &Analysis, open: bool) -> usize {
    if !follows(prj) {
        return 0;
    }
    tables_first(prj, an, |b| b.auto);
    let mut n = 0;
    for i in 0..prj.report_blocks.len() {
        let b = prj.report_blocks[i].clone();
        if !fits(prj, an, &b, open) && generate_pages(prj, an, i).is_ok() {
            n += 1;
        }
    }
    n
}

/// [`follow`] would generate a block again: one that follows the project no longer fits its rows. It only reads the
/// project, so that a caller copies the project for [`follow`] only when there is something to do.
pub fn outdated(prj: &Project, an: &Analysis) -> bool {
    outdated_beside(prj, an, false)
}

/// [`outdated`] for [`follow_beside`].
pub fn outdated_beside(prj: &Project, an: &Analysis, open: bool) -> bool {
    if !follows(prj) {
        return false;
    }
    tables_first(prj, an, |b| b.auto);
    prj.report_blocks.iter().any(|b| !fits(prj, an, b, open))
}

/// Whether a block follows the project; none does on a branch limited to a working section, which leaves the report pages
/// to the project it is merged into.
fn follows(prj: &Project) -> bool {
    prj.branch_limit().is_none() && prj.report_blocks.iter().any(|b| b.auto)
}

/// Block `b` needs no new pages: it does not follow the project, its report is not there, or its pages fit its rows
/// (and, with no edit `open`, its groups).
fn fits(prj: &Project, an: &Analysis, b: &ReportBlock, open: bool) -> bool {
    if !b.auto || b.frozen {
        return true;
    }
    let Some(table) = an.report(prj, b.kind).filter(|t| !t.failed) else { return true };
    let rows = BlockRows::new(prj, &table, b);
    let want = pages_of_rows(prj, &rows, b);
    if !open && !b.description.is_empty() {
        // Its texts can come from the rows.
        let texts: std::collections::BTreeMap<_, _> = want.iter().map(|key| (key.clone(), describe(prj, Some(&rows), b, &want, key))).collect();
        let mut own = prj.pages.iter().filter_map(|p| Some((p, p.report.as_ref().filter(|r| r.is_of(b))?)));
        if own.any(|(p, r)| texts.get(&(r.group.clone(), r.first)).is_some_and(|t| *t != p.description)) {
            return false;
        }
    }
    has_pages(prj, b, want) && (open || !other_groups(prj, b)) && !other_schemes(prj, b, &rows)
}

/// Makes the tables of the blocks `which` takes before the first block changes the pages: a table is of the
/// project its analysis was built from, not of one with the report pages of a block before it.
fn tables_first(prj: &Project, an: &Analysis, which: impl Fn(&ReportBlock) -> bool) {
    // Without queries (an analysis that was not built) nothing would be kept.
    if an.id == 0 {
        return;
    }
    for b in prj.report_blocks.iter().filter(|b| which(b)) {
        an.report(prj, b.kind);
    }
}

/// Sets the groups of the report block named `block` and generates its pages again, so
/// that all of them show these groups. Returns the number of pages.
pub fn set_groups(prj: &mut Project, an: &Analysis, block: &str, groups: &str) -> Result<usize, String> {
    let i = prj.report_blocks.iter().position(|b| b.name == block).ok_or_else(|| tr_fmt!("No report block named {}", block))?;
    prj.report_blocks[i].groups = groups.trim().to_string();
    generate(prj, an, i)
}

/// Makes report page `page_i` the first page of a report block that follows the project
/// ([`ReportBlock::auto`]): its rows continue on pages added after it (and the pages go
/// again when the rows shrink); with `per_group` every group (strip, board …) starts on
/// a page of its own. The block takes the page's name, report, scheme, groups and view.
/// Returns the name of the block.
pub fn continue_page(prj: &mut Project, an: &Analysis, page_i: usize, per_group: bool) -> Result<String, String> {
    let pg = prj.pages.get(page_i).ok_or_else(|| tr_fmt!("No page {}", page_i + 1))?;
    let PageKind::Report(kind) = pg.kind else { return Err(tr_fmt!("Page {} is no report page", pg.name)) };
    let part = pg.report.clone().unwrap_or_default();
    refuse_fixed(pg)?;
    if let Some(i) = block_of(prj, page_i) {
        let b = &mut prj.report_blocks[i];
        b.auto = true;
        b.per_group = per_group;
        let name = b.name.clone();
        generate(prj, an, i)?;
        return Ok(name);
    }
    let base = if pg.name.trim().is_empty() { kind.title() } else { pg.name.clone() };
    let name = std::iter::once(base.clone()).chain((2..).map(|i| format!("{base} ({i})"))).find(|n| !prj.report_blocks.iter().any(|b| &b.name == n)).unwrap_or(base);
    let groups = match (&part.group, part.groups.trim()) {
        (_, g) if !g.is_empty() => g.to_string(),
        (Some(g), _) => g.clone(),
        _ => String::new(),
    };
    let block = ReportBlock {
        name: name.clone(),
        kind,
        scheme: part.scheme.clone(),
        per_group,
        groups,
        function: pg.function.clone(),
        location: pg.location.clone(),
        section: 0,
        view: part.view.clone(),
        auto: true,
        ..Default::default()
    };
    let id = prj.new_id();
    prj.report_blocks.push(ReportBlock { id, ..block });
    let r = prj.pages[page_i].report.get_or_insert_default();
    (r.block, r.block_id) = (name.clone(), id);
    generate(prj, an, prj.report_blocks.len() - 1)?;
    Ok(name)
}

/// The report block of page `page_i` (its index).
pub fn block_of(prj: &Project, page_i: usize) -> Option<usize> {
    let r = prj.pages.get(page_i)?.report.as_ref()?;
    prj.report_blocks.iter().position(|b| r.names(b))
}

/// Refuses a page with fixed content, saying whose it is.
pub fn refuse_fixed(page: &Page) -> Result<(), String> {
    match &page.report {
        Some(r) if r.held => Err(tr_fmt!("The report of page {} is frozen", page.name)),
        Some(r) if r.is_output() => Err(tr_fmt!("Page {} is a fixed page output from another project", page.name)),
        Some(r) if r.frozen.is_some() => Err(tr_fmt!("Page {} has fixed content", page.name)),
        _ => Ok(()),
    }
}

/// The blocks out of date ([`out_of_date_blocks`]) by name: those that can be generated, and those that cannot because
/// a page of theirs is locked or protected.
pub fn stale_blocks(prj: &Project, analyse: impl FnMut() -> Analysis) -> (Vec<String>, Vec<String>) {
    let stale = out_of_date_blocks(prj, analyse);
    let blocks = prj.report_blocks.iter().zip(stale).filter(|(_, stale)| *stale == Some(true)).map(|(b, _)| b);
    let (free, held): (Vec<_>, Vec<_>) = blocks.partition(|b| refuse_held(prj, |p| p.report.as_ref().is_some_and(|r| r.is_of(b))).is_ok());
    let names = |list: Vec<&ReportBlock>| list.into_iter().map(|b| b.name.clone()).collect();
    (names(free), names(held))
}

/// Renames a report block and its pages. Fails for empty names and names in use.
pub fn rename_block(prj: &mut Project, old: &str, new: &str) -> bool {
    prj.report_blocks.iter().position(|b| b.name == old).is_some_and(|i| rename_block_at(prj, i, new))
}

/// [`rename_block`] of the block at `block`.
pub fn rename_block_at(prj: &mut Project, block: usize, new: &str) -> bool {
    let new = new.trim();
    if new.is_empty() || prj.report_blocks.iter().any(|b| b.name == new) {
        return false;
    }
    let Some(b) = prj.report_blocks.get(block).cloned() else { return false };
    prj.report_blocks[block].name = new.to_string();
    for r in prj.whole_pages_mut_if(|p| p.report.as_ref().is_some_and(|r| r.names(&b))).filter_map(|p| p.report.as_mut()) {
        r.block = new.to_string();
    }
    true
}

/// Generates all report blocks but the frozen ones with the reports of a registry (built-in and of plugins).
pub fn generate_all_with(prj: &mut Project, reports: Vec<crate::ext::Report>) -> Result<usize, String> {
    let mut an = Analysis::build(prj);
    an.set_reports(reports);
    generate_all_from(prj, &an)
}

/// Generates all report blocks but the frozen ones from `an`, the analysis of `prj` with its reports.
pub fn generate_all_from(prj: &mut Project, an: &Analysis) -> Result<usize, String> {
    let routed = an.routes_pending.then(|| complete(prj, an));
    let an = routed.as_ref().unwrap_or(an);
    tables_first(prj, an, |b| !b.frozen);
    let live: Vec<usize> = (0..prj.report_blocks.len()).filter(|&i| !prj.report_blocks[i].frozen).collect();
    let before = report_pages_now(prj);
    let mut n = 0;
    for &i in &live {
        n += generate_pages(prj, an, i)?;
    }
    keep_results(prj, an, &live, &before);
    Ok(n)
}

/// Report pages of a project (all, or those of the report block named `block`).
pub fn report_pages(prj: &Project, block: Option<&str>) -> Vec<usize> {
    let of = block.map(|name| prj.report_blocks.iter().find(|b| b.name == name));
    (0..prj.pages.len())
        .filter(|&i| matches!(prj.pages[i].kind, PageKind::Report(_)))
        .filter(|&i| of.is_none_or(|b| b.is_some_and(|b| prj.pages[i].report.as_ref().is_some_and(|r| r.names(b)))))
        .collect()
}

/// Outputs report pages of `src` into `target` as fixed pages (they keep their
/// content when the target is changed). Pages output from the same project before
/// are replaced; those of a project without a name are not known again and stay.
/// Returns the number of pages.
pub fn output_to_project(src: &Project, an: &Analysis, pages: &[usize], target: &mut Project) -> Result<usize, String> {
    let routed = an.routes_pending.then(|| complete(src, an));
    let an = routed.as_ref().unwrap_or(an);
    let source = src.info.name.clone();
    // Without a source are also the pages of the target's own frozen blocks and copies of them.
    let from_here = |p: &Page| !source.is_empty() && p.report.as_ref().and_then(|r| r.frozen.as_ref()).is_some_and(|f| f.source == source);
    let (at, mut names) = take_pages(target, from_here)?;
    target.fix_next_id();
    let mut n = 0;
    for &pi in pages {
        let Some(mut table) = page_table(src, an, pi) else { continue };
        table.source = source.clone();
        // The rows of another project lead nowhere here.
        table.targets.clear();
        table.parts.clear();
        table.links.clear();
        table.device_links.clear();
        table.mains.clear();
        table.tag_pages.clear();
        table.continued = table.continued || table.more > 0;
        let sp = &src.pages[pi];
        let kept = names.pop_front();
        let given = kept.is_none();
        let name = kept.unwrap_or_else(|| crate::ops::next_page_name(target, at + n));
        let id = target.new_id();
        let mut page = Page::new(id, &name, &sp.description, sp.kind);
        page.function = sp.function.clone();
        page.location = sp.location.clone();
        // Without the name of its project nothing would tell the block from one of the target.
        let block = sp.report.as_ref().filter(|_| !source.is_empty()).map(|r| r.block.clone()).unwrap_or_default();
        page.report = Some(ReportPart { block, frozen: Some(table), ..Default::default() });
        let i = crate::ops::insert_page(target, at + n, page);
        if given {
            target.page_number_given(i);
        }
        n += 1;
    }
    Ok(n)
}

/// [`output_to_project`] on a project file: returns the changed file content.
pub fn output_to_file(src: &Project, an: &Analysis, pages: &[usize], target: &str) -> Result<(String, usize), String> {
    // Not `Project::from_json`: that registers the symbols of the other project.
    let mut prj = Project::read_json(target)?;
    let n = output_to_project(src, an, pages, &mut prj)?;
    Ok((prj.checked_json()?, n))
}

/// A structure level of the report blocks: a function (`=`) and a location (`+`)
/// identifier, the aspects a block gives its pages; an empty one: any (a node of
/// [`block_tree`] acts on the blocks it shows instead, [`BlockNode::subtree`]). Both empty:
/// the whole project.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BlockLevel {
    pub function: String,
    pub location: String,
}

impl BlockLevel {
    /// The level of `function` and `location`, with or without their signs (`=A1`, `+CAB1`).
    pub fn new(function: &str, location: &str) -> BlockLevel {
        BlockLevel { function: stored(function, '=').to_string(), location: stored(location, '+').to_string() }
    }

    /// Whether the block `b` lies at this level or below it (`=A1.P2` lies below `=A1`, `=A10` does not).
    pub fn holds(&self, b: &ReportBlock) -> bool {
        self.holds_ids(&b.function, &b.location)
    }

    fn holds_ids(&self, function: &str, location: &str) -> bool {
        use crate::model::structure_levels::at_or_below;
        let (function, location) = (stored(function, '='), stored(location, '+'));
        (self.function.is_empty() || at_or_below(Aspect::Function, function, &self.function)) && (self.location.is_empty() || at_or_below(Aspect::Location, location, &self.location))
    }

    /// `=A1+CAB1` (empty: the whole project).
    pub fn designation(&self) -> String {
        crate::model::structure::Dt { function: self.function.clone(), location: self.location.clone(), ..Default::default() }.structure()
    }
}

/// An identifier as a block or page may hold it, without spaces and its sign (` =A1` is `A1`).
fn stored(id: &str, sign: char) -> &str {
    id.trim().trim_start_matches(sign).trim()
}

/// The report blocks at and below `level` (indices).
pub fn blocks_at(prj: &Project, level: &BlockLevel) -> Vec<usize> {
    (0..prj.report_blocks.len()).filter(|&i| level.holds(&prj.report_blocks[i])).collect()
}

/// What [`generate_at`] did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Generated {
    /// The blocks generated, with their number of pages.
    pub blocks: Vec<(String, usize)>,
    /// The blocks of a report the analysis does not know (a plugin's) or that failed: their pages stay.
    pub skipped: Vec<String>,
    /// The frozen blocks: their pages stay.
    pub frozen: Vec<String>,
}

/// The names of the report blocks at and below `level`; a level without any is refused.
fn names_at(prj: &Project, level: &BlockLevel) -> Result<Vec<String>, String> {
    let names: Vec<String> = blocks_at(prj, level).into_iter().map(|i| prj.report_blocks[i].name.clone()).collect();
    if names.is_empty() {
        let d = level.designation();
        return Err(if d.is_empty() { tr("The project has no report blocks").to_string() } else { tr_fmt!("No report block at or below {}", d) });
    }
    Ok(names)
}

/// Generates the pages of the report blocks at and below `level` again ([`generate`]); the
/// other blocks and the fixed pages output from another project stay as they are. A level
/// without blocks is refused.
pub fn generate_at(prj: &mut Project, an: &Analysis, level: &BlockLevel) -> Result<Generated, String> {
    let names = names_at(prj, level)?;
    generate_blocks(prj, an, &names)
}

/// Generates the pages of the report blocks named `names` again (as [`generate_at`]).
pub fn generate_blocks(prj: &mut Project, an: &Analysis, names: &[String]) -> Result<Generated, String> {
    let routed = an.routes_pending.then(|| complete(prj, an));
    let an = routed.as_ref().unwrap_or(an);
    tables_first(prj, an, |b| names.contains(&b.name));
    let mut out = Generated::default();
    let before = report_pages_now(prj);
    let mut made = Vec::new();
    for name in names {
        let Some(i) = prj.report_blocks.iter().position(|b| &b.name == name) else { continue };
        if prj.report_blocks[i].frozen {
            out.frozen.push(name.clone());
            continue;
        }
        if !available(prj, an, prj.report_blocks[i].kind) {
            out.skipped.push(name.clone());
            continue;
        }
        let n = generate_pages(prj, an, i)?;
        out.blocks.push((name.clone(), n));
        made.push(i);
    }
    keep_results(prj, an, &made, &before);
    Ok(out)
}

/// Deletes the report blocks at and below `level` with the pages they generated; fixed
/// pages output from another project stay. Fails, changing nothing, for a level without
/// blocks, a locked or protected page and when no page would be left. Returns the names
/// of the blocks and of the pages deleted.
pub fn delete_at(prj: &mut Project, level: &BlockLevel) -> Result<(Vec<String>, Vec<String>), String> {
    let names = names_at(prj, level)?;
    delete_blocks(prj, &names)
}

/// Deletes the report blocks named `names` with the pages they generated (as [`delete_at`]).
pub fn delete_blocks(prj: &mut Project, names: &[String]) -> Result<(Vec<String>, Vec<String>), String> {
    let names: Vec<String> = names.iter().filter(|n| prj.report_blocks.iter().any(|b| &b.name == *n)).cloned().collect();
    let blocks: Vec<ReportBlock> = prj.report_blocks.iter().filter(|b| names.contains(&b.name)).cloned().collect();
    let mine = |p: &Page| p.report.as_ref().is_some_and(|r| blocks.iter().any(|b| r.is_of(b)));
    if !prj.pages.is_empty() && prj.pages.iter().all(mine) {
        return Err(tr("The last page cannot be deleted").into());
    }
    let (_, pages) = take_pages(prj, mine)?;
    prj.report_blocks.retain(|b| !names.contains(&b.name));
    prj.integration.drop_deleted_pages(&prj.pages);
    Ok((names, pages.into()))
}

/// A level of the tree of the report blocks ([`block_tree`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BlockNode {
    /// Empty at the top: the blocks without structure.
    pub level: BlockLevel,
    /// The blocks of the level (indices).
    pub blocks: Vec<usize>,
    /// Fixed pages of no block of this project (output from another one, detached), at the level
    /// of their own structure (indices).
    pub fixed: Vec<usize>,
    pub children: Vec<BlockNode>,
}

impl BlockNode {
    /// The blocks the node shows: its own and those of the levels below it (indices).
    pub fn subtree(&self) -> Vec<usize> {
        self.blocks.iter().copied().chain(self.children.iter().flat_map(BlockNode::subtree)).collect()
    }
}

/// The levels from the top down to `id` (`A1`, `A1.P2`).
fn level_chain(aspect: Aspect, id: &str) -> Vec<String> {
    let mut out = vec![id.to_string()];
    let mut at = id;
    while let Some((up, _, _)) = crate::model::structure::split_level(aspect, at) {
        out.push(up.to_string());
        at = up;
    }
    out.reverse();
    out
}

/// The node of the level `function` / `location` below `root`, made with the levels above it when missing.
fn node_mut<'a>(root: &'a mut BlockNode, function: &str, location: &str) -> &'a mut BlockNode {
    let (function, location) = (stored(function, '='), stored(location, '+'));
    let mut steps = Vec::new();
    if !function.is_empty() {
        steps.extend(level_chain(Aspect::Function, function).into_iter().map(|f| BlockLevel { function: f, location: String::new() }));
    }
    if !location.is_empty() {
        steps.extend(level_chain(Aspect::Location, location).into_iter().map(|l| BlockLevel { function: function.to_string(), location: l }));
    }
    let mut node = root;
    for level in steps {
        let i = match node.children.iter().position(|c| c.level == level) {
            Some(i) => i,
            None => {
                node.children.push(BlockNode { level, ..Default::default() });
                node.children.len() - 1
            }
        };
        node = &mut node.children[i];
    }
    node
}

/// The report blocks at and below `level` as a tree by their structure: function levels,
/// then location levels (below a function its lower functions first, then its locations),
/// in the order of the structure management. Fixed pages of no block
/// of this project are placed by their own structure.
pub fn block_tree(prj: &Project, level: &BlockLevel) -> BlockNode {
    let mut root = BlockNode::default();
    for i in blocks_at(prj, level) {
        let b = &prj.report_blocks[i];
        node_mut(&mut root, &b.function, &b.location).blocks.push(i);
    }
    for (i, p) in prj.pages.iter().enumerate() {
        let Some(r) = p.report.as_ref().filter(|r| r.frozen.is_some()) else { continue };
        if !prj.report_blocks.iter().any(|b| r.names(b)) && level.holds_ids(&p.function, &p.location) {
            node_mut(&mut root, &p.function, &p.location).fixed.push(i);
        }
    }
    fn sort(order: &crate::model::structure::IdentifierOrder, node: &mut BlockNode) {
        node.children.sort_by_cached_key(|c| (!c.level.location.is_empty(), order.rank(Aspect::Function, &c.level.function), order.rank(Aspect::Location, &c.level.location)));
        node.children.iter_mut().for_each(|c| sort(order, c));
    }
    sort(&prj.structures.identifier_order(), &mut root);
    root
}

#[cfg(test)]
mod tests;
