//! Editing operations on a page: placement defaults, move, rotate, delete, copy/paste.

use openecraft_i18n::{tr, tr_const, tr_fmt};
use crate::model::allocation::{DeviceGroup, Insertion};
use crate::geom::{on_segment_interior, P, R, GRID};
use crate::model::*;
use crate::model::region;
use crate::model::released::Refusal;
use crate::model::structure::Aspect;
use crate::sections;
use crate::symlib::{stacked, Order, Symbols};
use crate::symbols::{ContactKind, Func, PinKind, SymbolDef};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
pub use crate::model::ops::Clip;
pub use crate::symlib::merge_symbol_definitions;

/// Context remembered between placements (e.g. the coil contacts belong to).
#[derive(Default, Clone)]
pub struct PlaceCtx {
    /// identifying letter -> last used main function tag
    pub last_main: HashMap<String, String>,
    pub last_strip: Option<String>,
    /// symbol key -> last PLC card
    pub last_plc: HashMap<String, String>,
    pub plc_article: Option<String>,
    pub last_plug: Option<String>,
    /// The tag was given (a tag typed for the insert, the command's `tag`): it wins over the
    /// search direction, and [`new_symbol`] marks no tag as given automatically.
    pub tag_given: bool,
}

impl PlaceCtx {
    /// The context of a function of `def` placed with the tag `tag` given: it decides the device the function
    /// belongs to, like the last placed main function in the editor.
    pub fn of_tag(def: &SymbolDef, tag: &str) -> PlaceCtx {
        let mut ctx = PlaceCtx { tag_given: true, ..Default::default() };
        match def.func {
            Func::Aux(_) | Func::Overview | Func::Connection => {
                ctx.last_main.insert(def.letter.into(), tag.into());
            }
            Func::Terminal => ctx.last_strip = Some(tag.into()),
            Func::Plug(_) => ctx.last_plug = Some(tag.into()),
            Func::Plc => {
                ctx.last_plc.insert(def.key.into(), tag.into());
            }
            _ => {}
        }
        ctx
    }

    pub fn remember(&mut self, prj: &Project, s: &SymbolInst) {
        let Some(def) = prj.symbol(&s.sym) else { return };
        if s.tag.is_empty() {
            return;
        }
        match def.func {
            Func::Main { .. } => {
                self.last_main.insert(def.letter.to_string(), s.tag.clone());
            }
            Func::Terminal => self.last_strip = Some(s.tag.clone()),
            Func::Plc => {
                if def.plc_channel.is_none() {
                    self.last_plc.insert(s.sym.clone(), s.tag.clone());
                }
            }
            Func::Plug(_) => self.last_plug = Some(s.tag.clone()),
            Func::Connection if !s.is_shield_point() => {
                self.last_main.insert(def.letter.to_string(), s.tag.clone());
            }
            _ => {}
        }
    }
}

fn symbols_with_tag<'a>(prj: &'a Project, tag: &'a str) -> impl Iterator<Item = &'a SymbolInst> + 'a {
    prj.pages.iter().flat_map(|pg| pg.symbols.iter()).filter(move |s| s.tag == tag && !s.is_placement())
}

/// Connection point designations for the next auxiliary contact of a device
/// (13/14, 21/22, 31/32/34 ...; first digit = ordinal number).
pub fn next_contact_pins(prj: &Project, tag: &str, kind: ContactKind, exclude: Option<u64>) -> Vec<String> {
    let mut used = BTreeSet::new();
    for s in symbols_with_tag(prj, tag) {
        if Some(s.id) == exclude {
            continue;
        }
        if let Some(def) = prj.symbol(&s.sym) {
            if def.auto_number || matches!(def.func, Func::Main { .. }) {
                for pin in &s.pins {
                    if pin.len() == 2 {
                        if let Some(d) = pin.chars().next().and_then(|c| c.to_digit(10)) {
                            used.insert(d);
                        }
                    }
                }
            }
        }
    }
    let o = (1..=9).find(|o| !used.contains(o)).unwrap_or(9);
    match kind {
        ContactKind::No | ContactKind::MainNo => vec![format!("{o}3"), format!("{o}4")],
        ContactKind::Nc => vec![format!("{o}1"), format!("{o}2")],
        ContactKind::Changeover => vec![format!("{o}1"), format!("{o}2"), format!("{o}4")],
        // Time-delayed contacts: x5/x6 (NC), x7/x8 (NO).
        ContactKind::NcOnDelay | ContactKind::NcOffDelay => vec![format!("{o}5"), format!("{o}6")],
        ContactKind::NoOnDelay | ContactKind::NoOffDelay => vec![format!("{o}7"), format!("{o}8")],
    }
}

fn next_terminal(prj: &Project, strip: &str) -> String {
    let max = symbols_with_tag(prj, strip)
        .chain(prj.unplaced_functions().filter(|s| s.tag == strip))
        .filter(|s| prj.symbol(&s.sym).map(|d| s.func(&d)) == Some(Func::Terminal))
        .filter_map(|s| s.label.parse::<u32>().ok())
        .max()
        .unwrap_or(0);
    (max + 1).to_string()
}

/// Next free pin number of a plug for pins of this kind (a pair counts as both): the first pin of
/// its definition no symbol shows, else the number after the highest one.
fn next_plug_pin(prj: &Project, plug: &str, kind: PinKind) -> String {
    if let Some((label, _)) = crate::plugs::open_pins(prj, plug).into_iter().find(|(_, k)| *k == kind || *k == PinKind::Pair) {
        return label;
    }
    let defined = crate::model::plugs::definition(prj, plug).into_iter().flat_map(|d| d.pins.keys()).filter_map(|l| l.parse::<u32>().ok()).max();
    let max = symbols_with_tag(prj, plug)
        .filter(|s| match prj.symbol(&s.sym).map(|d| s.func(&d)) {
            Some(Func::Plug(k)) => k == kind || k == PinKind::Pair || kind == PinKind::Pair,
            _ => false,
        })
        .filter_map(|s| s.label.parse::<u32>().ok())
        .chain(defined)
        .max()
        .unwrap_or(0);
    (max + 1).to_string()
}

/// The designation and the connection point designations of the function `s` in the strip, plug or
/// device `tag`: its own, or the next free ones where `tag` has them already.
pub fn designation_for(prj: &Project, def: &SymbolDef, s: &SymbolInst, tag: &str) -> (String, Vec<String>) {
    let same = |o: &SymbolInst, func: fn(Func) -> bool| o.id != s.id && prj.symbol(&o.sym).is_some_and(|d| func(o.func(&d)));
    let others = |func: fn(Func) -> bool| symbols_with_tag(prj, tag).filter(move |o| same(o, func));
    let (mut label, mut pins) = (s.label.clone(), s.pins.clone());
    match def.func {
        Func::Terminal if others(|f| f == Func::Terminal).any(|o| o.label == label) => label = next_terminal(prj, tag),
        Func::Plug(kind) if others(|f| matches!(f, Func::Plug(_))).any(|o| o.label == label) => label = next_plug_pin(prj, tag, kind),
        Func::Aux(kind) if def.auto_number && others(|_| true).any(|o| o.pins.iter().any(|x| !x.is_empty() && pins.contains(x))) => pins = next_contact_pins(prj, tag, kind, Some(s.id)),
        _ => {}
    }
    (label, pins)
}

/// Name for a new page inserted at `at`: one more than the highest page number of the
/// section it comes into (see [`insert_page`]).
pub fn next_page_name(prj: &Project, at: usize) -> String {
    sections::next_page_name(prj, sections::section_at(prj, at))
}

/// The start page of a new project (its only page, a schematic page without content),
/// which a command building a set of pages fills, keeping its name, instead of
/// adding a page beside it.
pub fn blank_page(prj: &Project) -> Option<usize> {
    match prj.pages.as_arcs() {
        [pg] if pg.kind == PageKind::Schematic && pg.is_empty() => Some(0),
        _ => None,
    }
}

/// Inserts a page at `at` (clamped), into the section of the page before it. Returns
/// its index.
pub fn insert_page(prj: &mut Project, at: usize, mut page: Page) -> usize {
    let at = at.min(prj.pages.len());
    page.section = sections::section_at(prj, at);
    prj.pages.insert(at, page);
    at
}

/// Moves the page at `from` to position `to` (both existing, in the same section).
/// Returns the index the page has afterwards.
pub fn move_page(prj: &mut Project, from: usize, to: usize) -> usize {
    if from >= prj.pages.len() || to >= prj.pages.len() || sections::of_page(prj, from) != sections::of_page(prj, to) {
        return from;
    }
    let page = prj.pages.remove(from);
    prj.pages.insert(to, page);
    to
}

/// Inserts a new page of `kind` at position `at` (clamped), its number marked as given automatically. Returns its
/// index.
pub fn add_page(prj: &mut Project, kind: PageKind, at: usize) -> usize {
    let id = prj.new_id();
    let desc = match kind {
        PageKind::Schematic => tr("Schematic").to_string(),
        PageKind::Cover => tr("Cover sheet").to_string(),
        PageKind::Report(r) => r.title(),
        PageKind::Mounting(id) => {
            let name = prj.layout.enclosures.iter().find(|e| e.id == id).map(|e| e.name.clone()).unwrap_or_default();
            tr_fmt!("Mounting layout {}", name)
        }
        PageKind::Drilling(id) => {
            let name = prj.layout.enclosures.iter().find(|e| e.id == id).map(|e| e.name.clone()).unwrap_or_default();
            tr_fmt!("Drilling pattern {}", name)
        }
        PageKind::Model(id) => {
            let name = prj.layout.enclosures.iter().find(|e| e.id == id).map(|e| e.name.clone()).unwrap_or_default();
            tr_fmt!("Model view {}", name)
        }
        PageKind::Overview => tr("Overview").to_string(),
        PageKind::Graphic => tr("Graphics").to_string(),
        PageKind::Document => tr("Document").to_string(),
        PageKind::InstallationPlan(level) => {
            match prj.layout.buildings.iter().find_map(|b| b.levels.iter().find(|l| l.id == level).map(|l| format!("{} {}", b.name, l.name))) {
                Some(name) => tr_fmt!("Installation plan {}", name),
                None => tr("Installation plan").to_string(),
            }
        }
    };
    let page = Page::new(id, &next_page_name(prj, at), &desc, kind);
    let at = insert_page(prj, at, page);
    prj.page_number_given(at);
    at
}

/// Adds a new page of `kind` after the pages of a section (0: top level). Returns its
/// index.
pub fn add_page_in(prj: &mut Project, kind: PageKind, section: u64) -> usize {
    let at = add_page(prj, kind, prj.pages.len());
    sections::place_new_page(prj, at, section)
}

/// Inserts a schematic sub-page of page `of` (`3` → `3.1`, then `3.2`, …) after the
/// page and its sub-pages, in the page's structure and section; returns its index.
/// Once the project has sections, sub-pages are lettered (`3.a`, `1.2.a`), so that
/// they cannot be mistaken for the pages of a section.
pub fn add_subpage(prj: &mut Project, of: usize) -> usize {
    let section = sections::of_page(prj, of);
    let local = sections::local_name(prj, of);
    let main = format!("{}{}", sections::prefix(prj, section), local.split_once('.').map_or(local, |(m, _)| m));
    let sub = |name: &str| name.strip_prefix(main.as_str()).and_then(|r| r.strip_prefix('.')).filter(|r| !r.is_empty()).map(str::to_string);
    let subs: Vec<String> = (0..prj.pages.len()).filter(|&i| sections::of_page(prj, i) == section).filter_map(|i| sub(&prj.pages[i].name)).collect();
    let next = if prj.sections.is_empty() {
        (subs.iter().filter_map(|n| n.parse::<u32>().ok()).max().unwrap_or(0) + 1).to_string()
    } else {
        (0..).map(letters).find(|l| !subs.contains(l)).unwrap_or_default()
    };
    let mut at = of + 1;
    while at < prj.pages.len() && sections::of_page(prj, at) == section && sub(&prj.pages[at].name).is_some() {
        at += 1;
    }
    let at = add_page(prj, PageKind::Schematic, at);
    let structure = crate::structure::Dt::of_page(&prj.pages[of]);
    prj.give_page_number(at, format!("{main}.{next}"));
    structure.apply_to(&mut prj.pages[at]);
    at
}

/// `a` … `z`, `aa`, `ab` … for 0, 1, 2 …
pub fn letters(n: usize) -> String {
    let mut n = n + 1;
    let mut out = Vec::new();
    while n > 0 {
        n -= 1;
        out.push(b'a' + (n % 26) as u8);
        n /= 26;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

/// The key of a page's own search direction; none: the project's setting `project.search_direction`.
pub const PAGE_SEARCH_DIRECTION: &str = "page.search_direction";

/// The direction in which a new terminal or a function without a tag of its own looks for the
/// strip or tag it adopts (F08.10, F04.4): the page's, else the project's setting, as a step
/// on the page (y down). `None` while neither names one: it joins the one placed last.
pub fn search_direction(prj: &Project, page: usize) -> Option<P> {
    let own = prj.pages.get(page).and_then(|p| p.own(prj, PAGE_SEARCH_DIRECTION)).map(|v| v.into_owned());
    // The setting resolved through its levels (`settings::SEARCH_DIRECTION`).
    let value = own.unwrap_or_else(|| crate::properties::get(prj, &crate::properties::Object::Project, "project.search_direction"));
    match value.to_ascii_lowercase().as_str() {
        "left" => Some(crate::geom::p(-1.0, 0.0)),
        "right" => Some(crate::geom::p(1.0, 0.0)),
        "up" => Some(crate::geom::p(0.0, -1.0)),
        "down" => Some(crate::geom::p(0.0, 1.0)),
        _ => None,
    }
}

/// Functions that adopt a strip or tag, grouped: terminals join strips, plug pins plugs,
/// PLC points cards (F10.2, E-10-024), the others devices.
fn adoption_group(f: Func) -> Option<u8> {
    match f {
        Func::Terminal => Some(0),
        Func::Plug(_) => Some(1),
        Func::Main { .. } | Func::Aux(_) | Func::Overview | Func::Auxiliary | Func::Connection => Some(2),
        Func::Plc => Some(3),
        _ => None,
    }
}

/// The key of a function's own way to look for the tag it adopts ([`SearchMode`]).
pub const FUNCTION_SEARCH_DIRECTION: &str = "function.tag_search_direction";

/// Where a function looks for the tag it adopts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SearchMode {
    /// In the search direction of its page.
    #[default]
    Page,
    /// Across it: up where the page looks to the left, down where it looks to the right, and the reverse.
    Across,
    /// Only the device box it lies in gives it a tag.
    BoxesOnly,
}

impl SearchMode {
    /// The values of [`FUNCTION_SEARCH_DIRECTION`]; without one [`SearchMode::Page`].
    pub const KEYS: [&'static str; 2] = ["Across", "Boxes only"];

    pub fn of(prj: &Project, s: &SymbolInst) -> SearchMode {
        match s.own(prj, FUNCTION_SEARCH_DIRECTION).as_deref().map(str::trim) {
            Some(v) if v.eq_ignore_ascii_case(Self::KEYS[0]) => SearchMode::Across,
            Some(v) if v.eq_ignore_ascii_case(Self::KEYS[1]) => SearchMode::BoxesOnly,
            _ => SearchMode::Page,
        }
    }

    /// The direction on `page` as a step (y down); `None` where the function looks in none.
    pub fn direction(self, prj: &Project, page: usize) -> Option<P> {
        let dir = search_direction(prj, page)?;
        match self {
            SearchMode::Page => Some(dir),
            SearchMode::Across => Some(crate::geom::p(dir.y, dir.x)),
            SearchMode::BoxesOnly => None,
        }
    }
}

/// The tag a function of `def` placed at `pos` adopts: that of the nearest function of its
/// group and letter on the page whose outline the search direction from `pos` meets (a PLC point:
/// of any PLC symbol, whatever its letter). In a device box only the functions in the same box count, then
/// the tag of the box. `None` for a function that does not look; `Some(None)` when none lies that way (a new strip or device).
pub fn adopted_tag(prj: &Project, page: usize, def: &SymbolDef, pos: P, mode: SearchMode) -> Option<Option<String>> {
    // A shield point has a cable, no device. A main function and a PLC module, which is the card itself, keep tags of their own.
    let group = adoption_group(def.func).filter(|_| def.key != crate::symbols::CABLE_SHIELD && !matches!(def.func, Func::Main { .. }) && def.plc_channels.is_empty())?;
    let dir = mode.direction(prj, page);
    if dir.is_none() && mode != SearchMode::BoxesOnly {
        return None;
    }
    let pg = &prj.pages[page];
    let around = crate::device_boxes::box_at(prj, pg, pos);
    let letter = crate::letter_codes::letter(prj, def);
    let found = dir.and_then(|dir| {
        let near = pg.symbols.iter().filter(|s| !s.tag.is_empty()).filter_map(|s| {
            let d = prj.symbol(&s.sym)?;
            let b = s.bounds(&d);
            let distance = (s.pos.x - pos.x) * dir.x + (s.pos.y - pos.y) * dir.y;
            let across = if dir.x != 0.0 { (b.min.y..=b.max.y).contains(&pos.y) } else { (b.min.x..=b.max.x).contains(&pos.x) };
            let fits = across && distance > 1e-3 && adoption_group(d.func) == Some(group) && (group == 3 || crate::letter_codes::letter(prj, &d) == letter);
            let inside = |b: &SymbolInst| !crate::device_boxes::is_box(s) && crate::device_boxes::box_at(prj, pg, s.pos).is_some_and(|o| o.id == b.id);
            (fits && around.is_none_or(inside)).then_some((distance, &s.tag))
        });
        near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, tag)| tag.clone())
    });
    Some(found.or_else(|| around.map(|b| b.tag.clone()).filter(|t| !t.is_empty())))
}

/// The tag a function shows while it hangs on the cursor: the one it adopts in the search
/// direction, or `-X?` (its letter) where it starts a new strip or device. `None` without a
/// search direction or for a function that adopts nothing.
pub fn preview_tag(prj: &Project, page: usize, def: &SymbolDef, pos: P) -> Option<String> {
    let adopted = adopted_tag(prj, page, def, pos, SearchMode::of(prj, &symbol_preview(prj, def)))?;
    // A connection point or PLC point in a device box takes the device of the box, as `new_symbol` gives it.
    if let Some(tag) = crate::device_boxes::tag_at(prj, page, pos).filter(|_| matches!(def.func, Func::Connection | Func::Plc)) {
        return Some(tag);
    }
    // A PLC point that finds no card that way joins the one placed last; without a tag nothing is to be shown.
    let untagged = || prj.device_tags.insertion_of(def, false) == Insertion::Empty && !matches!(def.func, Func::Terminal | Func::Plug(_) | Func::Splice);
    if adopted.is_none() && (def.func == Func::Plc || untagged()) {
        return None;
    }
    Some(adopted.unwrap_or_else(|| {
        let letter = crate::letter_codes::letter(prj, def);
        let letter = if letter.is_empty() && def.func == Func::Terminal { "X".to_string() } else { letter };
        format!("{}-{letter}?", crate::structure::scope(&prj.pages[page], pos).structure())
    }))
}

/// Placement defaults without allocating an ID or changing the project.
pub fn symbol_preview(prj: &Project, def: &SymbolDef) -> SymbolInst {
    let mut s = SymbolInst {
        sym: def.key.into(), label: def.default_label.into(),
        pins: def.pins.iter().map(|x| x.label.to_string()).collect(), ..Default::default()
    };
    if let Some(u) = crate::symlib::project_symbol(prj, def.key) {
        s.function_text.clone_from(&u.default_function_text);
        s.values = u.default_values.clone().into();
    }
    s
}

/// Creates a symbol instance for a page with sensible defaults (tag in the structure
/// in effect at `pos`, numbering, ...). A new device gets its tag from the counters
/// (`Project::allocate_device_tag`): by the project's tag format, which may name the
/// page, column and row of `pos`, or one to be numbered later or none, as [`Insertion`] says.
/// With [`PlaceCtx::tag_given`] the caller sets the tag, and
/// the one from the counters keeps no mark of an automatic tag: it can be the one typed.
pub fn new_symbol(prj: &mut Project, page: usize, ctx: &PlaceCtx, def: &SymbolDef, pos: P, rot: u8, mirror: bool) -> SymbolInst {
    let marks = prj.numbering.given.len();
    let structure = crate::structure::scope(&prj.pages[page], pos).structure();
    let letter = crate::letter_codes::letter(prj, def);
    let letter = letter.as_str();
    let mode = prj.device_tags.insertion_of(def, ctx.plc_article.is_some());
    let give = |prj: &mut Project, letter: &str| match mode {
        Insertion::Later => {
            let mut taken = prj.tags_in_use().map(String::from).collect();
            open_tag(&format!("{structure}-{letter}"), letter, &BTreeSet::new(), &mut taken)
        }
        Insertion::Number | Insertion::Empty => prj.allocate_device_tag(Some((page, pos)), &structure, letter),
    };
    let new_tag = |prj: &mut Project| give(prj, letter);
    // Without a tag: neither the next one nor that of the device placed last, which it need not belong to.
    let empty = mode == Insertion::Empty && !ctx.tag_given && ctx.plc_article.is_none() && def.key != crate::symbols::DEVICE_BOX;
    // With a search direction the strip or device found that way, not the one placed last.
    let adopted = if ctx.tag_given { None } else { adopted_tag(prj, page, def, pos, SearchMode::of(prj, &symbol_preview(prj, def))) };
    let last = |placed: Option<&String>| adopted.clone().unwrap_or_else(|| placed.cloned());
    let own = |prj: &mut Project, placed: Option<&String>| if empty { adopted.clone().flatten().unwrap_or_default() } else { last(placed).unwrap_or_else(|| new_tag(prj)) };
    let mut s = SymbolInst {
        id: prj.new_id(),
        pos,
        rot,
        mirror,
        ..symbol_preview(prj, def)
    };
    // A device box keeps its size of its own.
    if def.key == crate::symbols::DEVICE_BOX {
        s.size = Some(def.bounds.max - def.bounds.min);
    }
    match def.func {
        Func::Main { .. } if empty => {}
        Func::Main { .. } | Func::Splice => s.set_tag(new_tag(prj)),
        Func::Overview | Func::Auxiliary => s.set_tag(own(prj, ctx.last_main.get(def.letter))),
        Func::Aux(kind) => {
            s.set_tag(own(prj, ctx.last_main.get(def.letter)));
            if def.auto_number && !s.tag.is_empty() {
                s.pins = next_contact_pins(prj, &s.tag, kind, None);
            }
        }
        Func::Terminal => {
            let letter = if letter.is_empty() { "X" } else { letter };
            s.set_tag(last(ctx.last_strip.as_ref()).unwrap_or_else(|| give(prj, letter)));
            if def.default_label.chars().all(|c| c.is_ascii_digit()) {
                s.label = next_terminal(prj, &s.tag);
            }
        }
        Func::Plug(kind) => {
            s.set_tag(last(ctx.last_plug.as_ref()).unwrap_or_else(|| new_tag(prj)));
            s.label = next_plug_pin(prj, &s.tag, kind);
        }
        Func::Plc => {
            // A point takes the card of the box it sits in, then of the PLC symbol in the search direction (E-10-024).
            let adopted = if ctx.tag_given || !def.plc_channels.is_empty() { None } else {
                crate::device_boxes::tag_at(prj, page, pos).or_else(|| adopted.clone().flatten())
            };
            if let Some(c) = &def.plc_channel {
                let previous = prj.latest_imported_card(&c.family, ctx.plc_article.as_deref())
                    .filter(|tag| !prj.channel_placed(tag, &c.family, c.input, c.index));
                let found = adopted.or_else(|| ctx.last_plc.get(def.key).cloned()).or_else(|| previous.map(str::to_owned));
                s.set_tag(found.unwrap_or_else(|| new_tag(prj)));
                crate::plc_hw::claim_start_bytes(prj, &s.tag, c.analog.is_some());
                s.label = c.address_for(prj, &s.tag);
                s.function_text = c.function_text.clone();
            } else if !def.plc_channels.is_empty() {
                s.set_tag(new_tag(prj));
                s.label.clear();
            } else {
                s.set_tag(adopted.or_else(|| ctx.last_plc.get(def.key).cloned()).unwrap_or_else(|| new_tag(prj)));
                let analog = def.analog_input();
                crate::plc_hw::claim_start_bytes(prj, &s.tag, analog.is_some());
                s.label = next_plc_address(prj, def, &s.tag);
            }
        }
        // Its cable and shield are chosen once it is placed (`shield_point::choose`).
        Func::Connection if def.key == crate::symbols::CABLE_SHIELD => {}
        Func::Connection => {
            s.set_tag(crate::device_boxes::tag_at(prj, page, pos)
                .unwrap_or_else(|| own(prj, ctx.last_main.get(def.letter))));
            if s.pins.len() == 1 {
                s.pins[0] = crate::device_boxes::designation_at(prj, page, pos, &s.tag);
            }
        }
        Func::Potential | Func::Interruption | Func::Junction | Func::Graphic => {}
    }
    s.adopted = !s.tag.is_empty() && def.func != Func::Plc && adopted.flatten().as_ref() == Some(&s.tag);
    if ctx.tag_given {
        prj.numbering.given.truncate(marks);
    }
    crate::properties::apply_default_scheme(prj, &mut s);
    s
}

/// Places the scheme of a symbol again after its size changed.
pub fn place_scheme_again(prj: &Project, s: &mut SymbolInst) {
    crate::properties::place_scheme_again(prj, s);
}

/// Area of a text as written (placeholders not filled in; `render::text_bounds`
/// knows the project).
pub fn text_bounds(t: &TextItem) -> R {
    crate::text::rows_bounds(t, t.text.clone(), "")
}

/// Bounding box of any item on a page.
pub fn item_bounds(symbols: &Symbols, page: &Page, id: u64) -> Option<R> {
    if let Some(s) = page.symbols.iter().find(|s| s.id == id) {
        return symbols.get(&s.sym).map(|d| s.bounds(&d));
    }
    if let Some(w) = page.wires.iter().find(|w| w.id == id) {
        let mut bounds = R::from_points(w.a, w.b);
        if w.bend.is_some() { for q in w.drawn_points() { bounds.extend(q); } }
        return Some(bounds);
    }
    if let Some(t) = page.texts.iter().find(|t| t.id == id) {
        return Some(text_bounds(t));
    }
    let g = page.graphics();
    if let Some(s) = g.shapes().iter().find(|s| s.id == id) {
        return Some(crate::graphics::shape_bounds(s));
    }
    if let Some(d) = g.dimensions().iter().find(|d| d.id == id) {
        return Some(crate::graphics::dim_bounds(d));
    }
    if let Some(i) = g.images().iter().find(|i| i.id == id) {
        return Some(crate::graphics::image_bounds(i));
    }
    if let Some(c) = page.conn_defs.iter().find(|c| c.id == id) {
        return Some(R::from_points(c.pos, c.pos).expand(1.0));
    }
    if let Some(j) = page.junctions.iter().find(|j| j.id == id) {
        return Some(R::from_points(j.pos, j.pos).expand(1.0));
    }
    if let Some(b) = page.structure_boxes.iter().find(|b| b.id == id) {
        return Some(b.rect());
    }
    if let Some(r) = page.regions.iter().find(|r| r.id == id) {
        return Some(r.bounds());
    }
    page.cable_defs.iter().find(|c| c.id == id).map(|c| R::from_points(c.a, c.b))
}

pub fn all_ids(page: &Page) -> Vec<u64> {
    let g = page.graphics();
    page.symbols
        .iter()
        .map(|s| s.id)
        .chain(page.wires.iter().map(|w| w.id))
        .chain(page.texts.iter().map(|t| t.id))
        .chain(g.shapes().iter().map(|s| s.id))
        .chain(g.dimensions().iter().map(|s| s.id))
        .chain(g.images().iter().map(|s| s.id))
        // A point placed for a number is its wire's number, never an item of its own; a planned
        // one is not on the sheet.
        .chain(page.conn_defs.iter().filter(|s| !s.hidden && s.planned().is_none()).map(|s| s.id))
        .chain(page.cable_defs.iter().map(|s| s.id))
        .chain(page.junctions.iter().map(|s| s.id))
        .chain(page.structure_boxes.iter().map(|s| s.id))
        .chain(page.regions.iter().map(|s| s.id))
        .collect()
}

/// The items `sel` of the page `page` with every other item of it of their types: the same symbol (a copy of it in the
/// project is the same one), the same form of a shape, the same kind of connection symbol, else the same kind of item.
/// An item on a hidden or locked layer is not added.
pub fn same_type(prj: &Project, page: usize, sel: &BTreeSet<u64>) -> BTreeSet<u64> {
    let Some(page) = prj.pages.get(page).filter(|_| !sel.is_empty()) else { return sel.clone() };
    let g = page.graphics();
    let free = |layer: &str| crate::graphics::shown(prj, layer, false) && !crate::graphics::locked(prj, layer);
    let plain = |kind: &'static str, id: u64| (id, (kind, String::new()), true);
    let form = |s: &Shape| format!("{:?} {} {}", s.kind, s.pie, s.spline);
    let items: Vec<(u64, (&str, String), bool)> = page
        .symbols
        .iter()
        .map(|s| (s.id, ("symbol", prj.origin_symbol(&s.sym).to_string()), true))
        .chain(page.wires.iter().map(|w| plain("wire", w.id)))
        .chain(page.texts.iter().map(|t| (t.id, ("text", String::new()), free(&t.layer))))
        .chain(g.shapes().iter().map(|s| (s.id, ("shape", form(s)), free(&s.layer))))
        .chain(g.dimensions().iter().map(|d| (d.id, ("dimension", String::new()), free(&d.layer))))
        .chain(g.images().iter().map(|i| (i.id, ("image", String::new()), free(&i.layer))))
        .chain(page.conn_defs.iter().filter(|c| !c.hidden && c.planned().is_none()).map(|c| plain("connection_definition", c.id)))
        .chain(page.cable_defs.iter().map(|c| plain("cable_definition", c.id)))
        .chain(page.junctions.iter().map(|j| (j.id, ("junction", format!("{:?}", j.kind)), true)))
        .chain(page.structure_boxes.iter().map(|b| plain("structure_box", b.id)))
        .chain(page.regions.iter().map(|r| plain("region", r.id)))
        .collect();
    let types: BTreeSet<&(&str, String)> = items.iter().filter(|(id, ..)| sel.contains(id)).map(|(_, kind, _)| kind).collect();
    items.iter().filter(|(_, kind, free)| *free && types.contains(kind)).map(|(id, ..)| *id).chain(sel.iter().copied()).collect()
}

/// [`same_type`] within the innermost frame around `sel` ([`frame_around`]) alone; `sel` as it is without one.
pub fn same_type_in_frame(prj: &Project, page: usize, sel: &BTreeSet<u64>) -> BTreeSet<u64> {
    let Some(pg) = prj.pages.get(page) else { return sel.clone() };
    let Some((frame, outline)) = frame_around(prj, pg, sel) else { return sel.clone() };
    let inside = places(prj, pg, &same_type(prj, page, sel)).into_iter().filter(|(id, at)| *id != frame && region::encloses(&outline, at));
    inside.map(|(id, _)| id).collect()
}

/// The innermost frame of the page that holds all items `sel` and is none of them, with its outline: a structure box, a
/// region or a device box.
pub fn frame_around(prj: &Project, page: &Page, sel: &BTreeSet<u64>) -> Option<(u64, Vec<P>)> {
    let devices = page.symbols.iter().filter(|s| crate::device_boxes::is_box(s) && !sel.contains(&s.id));
    let mut frames: Vec<(u64, Vec<P>)> = page
        .structure_boxes
        .iter()
        .map(|b| (b.id, b.outline().to_vec()))
        .chain(page.regions.iter().map(|r| (r.id, r.polygon.clone())))
        .filter(|(id, _)| !sel.contains(id))
        .chain(devices.filter_map(|s| Some((s.id, crate::device_boxes::corners(prj, s)?))))
        .collect();
    if frames.is_empty() {
        return None;
    }
    let placed = places(prj, page, sel);
    frames.sort_by(|a, b| region::area(&a.1).total_cmp(&region::area(&b.1)));
    frames.into_iter().find(|(_, outline)| !placed.is_empty() && placed.iter().all(|(_, at)| region::encloses(outline, at)))
}

/// The points by which the items `ids` of the page lie in a frame: the insertion point, as for the structure of a device,
/// the ends of a line, the corners of what has an extent.
fn places(prj: &Project, page: &Page, ids: &BTreeSet<u64>) -> Vec<(u64, Vec<P>)> {
    let g = page.graphics();
    let symbol = |s: &SymbolInst| Some(s).filter(|s| crate::device_boxes::is_box(s)).and_then(|s| crate::device_boxes::corners(prj, s)).unwrap_or_else(|| vec![s.pos]);
    let corners = |r: R| r.corners().to_vec();
    let mut out: Vec<(u64, Vec<P>)> = Vec::new();
    out.extend(page.symbols.iter().filter(|s| ids.contains(&s.id)).map(|s| (s.id, symbol(s))));
    out.extend(page.wires.iter().filter(|w| ids.contains(&w.id)).map(|w| (w.id, w.drawn_points())));
    out.extend(page.texts.iter().filter(|t| ids.contains(&t.id)).map(|t| (t.id, vec![t.pos])));
    out.extend(g.shapes().iter().filter(|s| ids.contains(&s.id)).map(|s| (s.id, corners(crate::graphics::shape_bounds(s)))));
    out.extend(g.dimensions().iter().filter(|d| ids.contains(&d.id)).map(|d| (d.id, corners(crate::graphics::dim_bounds(d)))));
    out.extend(g.images().iter().filter(|i| ids.contains(&i.id)).map(|i| (i.id, corners(crate::graphics::image_bounds(i)))));
    out.extend(page.conn_defs.iter().filter(|c| ids.contains(&c.id)).map(|c| (c.id, vec![c.pos])));
    out.extend(page.cable_defs.iter().filter(|c| ids.contains(&c.id)).map(|c| (c.id, vec![c.a, c.b])));
    out.extend(page.junctions.iter().filter(|j| ids.contains(&j.id)).map(|j| (j.id, vec![j.pos])));
    out.extend(page.structure_boxes.iter().filter(|b| ids.contains(&b.id)).map(|b| (b.id, b.outline().to_vec())));
    out.extend(page.regions.iter().filter(|r| ids.contains(&r.id)).map(|r| (r.id, r.polygon.clone())));
    out
}

/// Whether the selection holds a drawn item (shape, dimension, image), so that edits of
/// symbols, wires and texts alone never take the drawn fields for writing. Decided by the
/// ids of the drawn items alone: an id a drawn item shares with an engineering item (before
/// Verify › Repair) still counts.
fn selects_drawn(page: &Page, sel: &BTreeSet<u64>) -> bool {
    if sel.is_empty() || !page.has_graphics() {
        return false;
    }
    let g = page.graphics();
    g.shapes().iter().any(|s| sel.contains(&s.id))
        || g.dimensions().iter().any(|d| sel.contains(&d.id))
        || g.images().iter().any(|i| sel.contains(&i.id))
}

/// Applies `f` to the points of the selected items other than symbols and wires.
fn map_items(page: &mut Page, sel: &BTreeSet<u64>, f: impl Fn(P) -> P) {
    for t in page.texts.iter_mut().filter(|t| sel.contains(&t.id)) {
        t.pos = f(t.pos);
    }
    if selects_drawn(page, sel) {
        for s in page.graphics_mut().shapes_mut().iter_mut().filter(|s| sel.contains(&s.id)) {
            crate::graphics::map_shape(s, &f);
        }
        for d in page.graphics_mut().dimensions_mut().iter_mut().filter(|d| sel.contains(&d.id)) {
            let leg = f(d.a + d.leg);
            d.a = f(d.a);
            d.b = f(d.b);
            if d.kind == DimKind::Angle {
                d.leg = leg - d.a;
            }
        }
        for i in page.graphics_mut().images_mut().iter_mut().filter(|i| sel.contains(&i.id)) {
            let (a, b) = (f(i.a), f(i.b));
            let r = R::from_points(a, b);
            i.a = r.min;
            i.b = r.max;
        }
    }
    for c in page.conn_defs.iter_mut().filter(|c| sel.contains(&c.id)) {
        c.pos = f(c.pos);
    }
    for c in page.cable_defs.iter_mut().filter(|c| sel.contains(&c.id)) {
        c.map(&f);
    }
    for j in page.junctions.iter_mut().filter(|j| sel.contains(&j.id)) {
        j.pos = f(j.pos);
    }
    for b in page.structure_boxes.iter_mut().filter(|b| sel.contains(&b.id)) {
        let r = R::from_points(f(b.a), f(b.b));
        b.a = r.min;
        b.b = r.max;
    }
    for r in page.regions.iter_mut().filter(|r| sel.contains(&r.id)) {
        r.polygon.iter_mut().for_each(|q| *q = f(*q));
    }
}

/// World positions of all connection points of the selected symbols and the end
/// points of the selected wires.
pub fn selection_points(symbols: &Symbols, page: &Page, sel: &BTreeSet<u64>) -> Vec<P> {
    let mut pts = Vec::new();
    for s in page.symbols.iter().filter(|s| sel.contains(&s.id)) {
        if let Some(def) = symbols.get(&s.sym) {
            for i in 0..def.pins.len() {
                pts.push(def.pin_world(i, s.pos, s.rot, s.mirror));
            }
        }
    }
    for w in page.wires.iter().filter(|w| sel.contains(&w.id)) {
        pts.push(w.a);
        pts.push(w.b);
    }
    pts
}

/// Draws placed symbol `id` of page `page` `factor` times the size of its symbol of the
/// symbol library ([`crate::symlib::scaled_key`]; texts keep their size): the wire ends
/// and junctions at its connection points move with them.
pub fn set_symbol_scale(prj: &mut Project, page: usize, id: u64, factor: f32) -> Result<(), String> {
    let symbols = prj.symbol_table();
    let pg = prj.pages.get(page).ok_or_else(|| tr_fmt!("No page {}", page + 1))?;
    let s = pg.symbols.iter().find(|s| s.id == id).ok_or_else(|| tr_fmt!("No symbol with id {}", id))?;
    let (base, _) = crate::symlib::scale_of(&s.sym);
    if !base.starts_with(crate::symlib::PREFIX) {
        // Built-in symbols have their own size only.
        let unchanged = crate::symlib::scaled_key("user:", factor) == "user:";
        return if unchanged { Ok(()) } else { Err(tr("Only symbols of the symbol library can be scaled").to_string()) };
    }
    let key = crate::symlib::scaled_key(base, factor);
    if key == s.sym {
        return Ok(());
    }
    let unknown = || tr_fmt!("Unknown symbol: {}", s.sym);
    let (old, new) = (symbols.get(&s.sym).ok_or_else(unknown)?, symbols.get(&key).ok_or_else(unknown)?);
    let moves: Vec<(P, P)> = (0..old.pins.len().min(new.pins.len()))
        .map(|i| (old.pin_world(i, s.pos, s.rot, s.mirror), new.pin_world(i, s.pos, s.rot, s.mirror)))
        .filter(|(a, b)| !a.same(*b))
        .collect();
    let pg = &mut prj.pages[page];
    follow_points(pg, &moves);
    if let Some(s) = pg.symbols.iter_mut().find(|s| s.id == id) {
        s.sym = key;
    }
    Ok(())
}

/// Draws placed symbol `id` of page `page` with symbol `key` instead of its own: its
/// tag, designation (terminal number, PLC address …), function text, connection point
/// designations, properties and so its parts stay. The wire ends and junctions at its
/// connection points move to those of the new symbol: to the point of the same
/// designation when both symbols have the same ones and the function has no further placement,
/// in their order otherwise (`crate::routing::replace_symbol` keeps the wires square); values of its inputs
/// that the new symbol takes too are kept (`crate::symlib::inputs`); connection points
/// the new symbol has in addition get its designations, those it lacks leave their
/// wires open. A library symbol given without a scale factor is drawn at the scale of
/// the old one. A function definition the new symbol does not fit is cleared (an unknown
/// one is kept). Potentials, interruption points, junctions and graphics are only
/// exchanged with symbols of their own kind (their designation names nets); device
/// boxes are drawn to their size and are not exchanged. The connection points keep their
/// stable numbers and logic attributes with their designations (`openecraft_model::points`); returns
/// the numbers and designations of the points the new symbol lacks. For the same symbol with other
/// values the points are matched as [`crate::symbol_inputs::set_symbol_inputs`] does, and one with a
/// wire is not taken away.
pub fn replace_symbol(prj: &mut Project, page: usize, id: u64, key: &str) -> Result<Vec<(u32, String)>, String> {
    let symbols = prj.symbol_table();
    let pg = prj.pages.get(page).ok_or_else(|| tr_fmt!("No page {}", page + 1))?;
    let s = pg.symbols.iter().find(|s| s.id == id).ok_or_else(|| tr_fmt!("No symbol with id {}", id))?;
    let scaled = crate::symlib::scale_of(key).0 != key;
    let key = crate::symlib::inputs::taken_over(prj, key, &s.sym);
    let key = if scaled { key } else { crate::symlib::scaled_key(&key, crate::symlib::scale_of(&s.sym).1) };
    if s.sym == key {
        return Ok(Vec::new());
    }
    let library = crate::symlib::library_key(&key) == s.library_key() && crate::symlib::library_symbol(prj, &key).is_some();
    if library && crate::symlib::inputs::values_of(&key) != crate::symlib::inputs::values_of(&s.sym) {
        return crate::symbol_inputs::redraw_as(prj, page, id, &key);
    }
    let old = symbols.get(&s.sym).ok_or_else(|| tr_fmt!("Unknown symbol: {}", s.sym))?;
    let new = symbols.get(&key).ok_or_else(|| tr_fmt!("Unknown symbol: {}", key))?;
    refuse_replace(prj, page, s, &old, &key, &new)?;
    let relabelled = if has_further_placements(prj, s) { None } else { pins_by_label(&old, &new) };
    let from: Vec<usize> = relabelled.clone().unwrap_or_else(|| (0..old.pins.len().min(new.pins.len())).collect());
    let moves: Vec<(P, P)> = from
        .iter()
        .enumerate()
        .map(|(to, &from)| (old.pin_world(from, s.pos, s.rot, s.mirror), new.pin_world(to, s.pos, s.rot, s.mirror)))
        .filter(|(a, b)| !a.same(*b))
        .collect();
    let pg = &mut prj.pages[page];
    follow_points(pg, &moves);
    let Some(s) = pg.symbols.iter_mut().find(|s| s.id == id) else { return Ok(Vec::new()) };
    s.sym = key;
    if let Some(from) = &relabelled {
        let map: Vec<Option<usize>> = from.iter().map(|&pin| Some(pin)).collect();
        s.map_points(old.pins.len(), &map, &new.pins.iter().map(|pin| pin.label).collect::<Vec<_>>());
    }
    // A further placement has the points of its function, which keeps them.
    let dropped: Vec<(u32, String)> = match s.is_placement() {
        true => Vec::new(),
        false => {
            let designations: Vec<String> = (new.pins.len()..old.pins.len()).map(|pin| s.point_value(&old, pin, "designation").unwrap_or_default()).collect();
            s.fit_points(new.pins.len()).into_iter().zip(designations).collect()
        }
    };
    s.pins.truncate(new.pins.len());
    s.pins.extend(new.pins.iter().skip(s.pins.len()).map(|pin| pin.label.to_string()));
    s.pin_placements.truncate(new.pins.len());
    s.pin_ends.retain(|pin, _| *pin < new.pins.len());
    drop_misfits(prj, page, id);
    Ok(dropped)
}

/// For each connection point of `new` the one of `old` with its designation, when both symbols
/// have the same designations, each once, in another order.
fn pins_by_label(old: &SymbolDef, new: &SymbolDef) -> Option<Vec<usize>> {
    let once = |def: &SymbolDef, label: &str| def.pins.iter().filter(|pin| pin.label == label).count() == 1;
    if old.pins.len() != new.pins.len() {
        return None;
    }
    let from: Vec<usize> = new
        .pins
        .iter()
        .map(|pin| old.pins.iter().position(|o| o.label == pin.label && !pin.label.is_empty() && once(old, pin.label) && once(new, pin.label)))
        .collect::<Option<_>>()?;
    from.iter().enumerate().any(|(to, from)| to != *from).then_some(from)
}

/// Whether the connection points of `s` are shared with another placement of its function,
/// which knows them by their order.
fn has_further_placements(prj: &Project, s: &SymbolInst) -> bool {
    s.is_placement() || prj.pages.iter().flat_map(|pg| &pg.symbols).any(|x| x.id != s.id && x.is_placement() && prj.function_of(x).id == s.id)
}

/// Why the placed symbol `s` of page `page`, drawn with `old`, is not exchanged for `new` (key `key`) ([`replace_symbol`]).
fn refuse_replace(prj: &Project, page: usize, s: &SymbolInst, old: &SymbolDef, key: &str, new: &SymbolDef) -> Result<(), String> {
    if s.is_placement() && !crate::placements::can_be_placement(prj, page, key) {
        return Err(crate::placements::no_placement(&s.tag));
    }
    if crate::device_boxes::is_box(s) || key == crate::symbols::DEVICE_BOX {
        return Err(tr("A device box is not exchanged for another symbol, nor a symbol for a device box").to_string());
    }
    if (!old.func.has_tag() || !new.func.has_tag()) && old.func != new.func {
        return Err(tr("Potentials, interruption points, junctions and graphics are only exchanged with symbols of their own kind").to_string());
    }
    Ok(())
}

/// A symbol placed symbols can be exchanged for ([`replacements`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replacement {
    pub key: String,
    /// The number of its connection points.
    pub pins: usize,
    /// It stands for functions of the category of every one of them ([`crate::functions::same_category`]).
    pub same_category: bool,
}

/// The symbols offered to exchange every one of the placed symbols `ids` of page `page` for ([`replace_symbol`]): the
/// built-in ones and the user symbols of the project, without the one they are all drawn with, those with more
/// connection points than one of them and the retired ones ([`crate::symlib::retired_keys`]); an exchange that names
/// such a symbol is not refused. Ids that are not symbols of the page are passed over; with none left there are none.
pub fn replacements(prj: &Project, page: usize, ids: &[u64]) -> Vec<Replacement> {
    let placed: Vec<(usize, u64)> = ids.iter().map(|id| (page, *id)).collect();
    replacements_for(prj, &placed)
}

/// [`replacements`] for placed symbols on any pages (page index, id), as [`of_symbol_type`] finds them.
pub fn replacements_for(prj: &Project, placed: &[(usize, u64)]) -> Vec<Replacement> {
    let symbols = prj.symbol_table();
    let placed: Vec<(usize, &SymbolInst, crate::symbols::SymbolRef)> = placed
        .iter()
        .filter_map(|(page, id)| prj.pages.get(*page)?.symbols.iter().find(|s| s.id == *id).map(|s| (*page, s)))
        .filter_map(|(page, s)| symbols.get(&s.sym).map(|d| (page, s, d)))
        .collect();
    let Some((_, first, _)) = placed.first() else { return Vec::new() };
    let base = crate::symlib::library_key(&first.sym);
    let same = placed.iter().all(|(_, s, _)| crate::symlib::library_key(&s.sym) == base);
    let points = placed.iter().map(|(_, _, d)| d.pins.len()).min().unwrap_or_default();
    let retired = crate::symlib::retired_keys(prj);
    // Each kind of function once: there can be thousands of placements for hundreds of symbols.
    let functions: HashMap<(&str, &str), &SymbolInst> = placed.iter().map(|(_, s, _)| ((prj.function_of(s).function_def.as_str(), prj.function_of(s).sym.as_str()), *s)).collect();
    let categories: BTreeSet<_> = functions.into_values().map(|s| crate::functions::category_of_function(prj, s)).collect();
    let same_category = |key: &str| {
        let new = crate::functions::category_of_symbol(prj, key);
        categories.iter().all(|c| crate::functions::same_category(*c, new))
    };
    let keys = crate::symbols::library().iter().map(|d| d.key.to_string()).chain(prj.symbols.iter().map(|u| u.key.clone()));
    keys.filter(|key| !(same && key == base) && !retired.contains(key.as_str()))
        .filter_map(|key| symbols.get(&key).map(|new| (key, new)))
        .filter(|(_, new)| new.pins.len() <= points)
        .filter(|(key, new)| placed.iter().all(|(page, s, old)| refuse_replace(prj, *page, s, old, key, new).is_ok()))
        .map(|(key, new)| Replacement { pins: new.pins.len(), same_category: same_category(&key), key })
        .collect()
}

/// The one of the built-in symbols `keys` the placed symbol `s` is drawn with a copy of, by the
/// function definition it kept ([`copy_symbol_to_project`]); `None` for a symbol that says nothing about it.
pub fn copied_from(prj: &Project, s: &SymbolInst, keys: impl IntoIterator<Item = &'static str>) -> Option<&'static str> {
    let def = prj.function_of(s).function_def.as_str();
    if def.is_empty() || def == "fn.generic" || !prj.symbols.iter().any(|u| u.key == s.sym) {
        return None;
    }
    keys.into_iter().find(|key| crate::functions::default_for_symbol(prj, key).key == def)
}

/// Copies the symbol the placed symbols `ids` of page `page` are drawn with into the user symbols of the project and
/// draws them with the copy, at their scale ([`replace_symbol`]); gives the key of the copy. They must share one symbol.
/// A built-in symbol is copied as the symbol editor's Copy built-in copies it, a user symbol as a copy of its own; the
/// functions drawn with a built-in one get the function definition it stood for, so that they stay what they were.
pub fn copy_symbol_to_project(prj: &mut Project, page: usize, ids: &[u64]) -> Result<String, String> {
    let pg = prj.pages.get(page).ok_or_else(|| tr_fmt!("No page {}", page + 1))?;
    let mut keys: Vec<&str> = Vec::new();
    for id in ids {
        let s = pg.symbols.iter().find(|s| s.id == *id).ok_or_else(|| tr_fmt!("No symbol with id {}", id))?;
        let base = crate::symlib::library_key(&s.sym);
        if !keys.contains(&base) {
            keys.push(base);
        }
    }
    let key = match keys[..] {
        [key] => key.to_string(),
        [] => return Err(tr("Select a placed symbol").to_string()),
        _ => return Err(tr("The selected symbols are drawn with different symbols").to_string()),
    };
    let placed: Vec<(usize, u64)> = ids.iter().map(|id| (page, *id)).collect();
    copy_and_draw(prj, &key, &placed, None)
}

/// What [`copy_symbol_for_all`] did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CopiedForAll {
    /// The key of the copy.
    pub key: String,
    /// The placements drawn with the copy now.
    pub drawn: usize,
    /// Placements on pages that may not change (released, generated), left drawn with the symbol.
    pub locked: usize,
    /// Placements on the pages another user of a shared project holds, left as well.
    pub held: usize,
}

/// [`copy_symbol_to_project`] for every placement of the symbol `key` (a scale factor of it is passed over) in the
/// project, the copy named `name` (empty: as [`crate::symlib::from_def`] names it): so that a change of the copy shows
/// wherever the symbol is drawn. Placements on pages that may not change and on the pages `held` (ids: locked by
/// other users) stay drawn with the symbol and are counted.
pub fn copy_symbol_for_all(prj: &mut Project, key: &str, name: &str, held: &BTreeSet<u64>) -> Result<CopiedForAll, String> {
    let key = crate::symlib::library_key(key);
    let found = of_symbol_type(prj, key, held);
    let done = CopiedForAll { drawn: found.placed.len(), locked: found.released + found.generated, held: found.held, ..Default::default() };
    let key = copy_and_draw(prj, key, &found.placed, Some(name).filter(|n| !n.trim().is_empty()))?;
    Ok(CopiedForAll { key, ..done })
}

/// The placements of one symbol in the project, by the pages they are on ([`of_symbol_type`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OfSymbolType {
    /// The placements (page index, id) on pages that may change.
    pub placed: Vec<(usize, u64)>,
    /// Ids of the released pages with placements, in page order.
    pub released_pages: Vec<u64>,
    /// Placements on released pages.
    pub released: usize,
    /// Placements on generated pages (reports, forms).
    pub generated: usize,
    /// Placements on the pages another user of a shared project holds.
    pub held: usize,
}

/// Every placement of the symbol `key` in the project, a scale factor of it passed over: those on pages that may
/// change, and those left on released pages, generated pages and the pages `held` (ids: locked by other users)
/// ([`copy_symbol_for_all`], [`replace_symbol_for_all`]).
pub fn of_symbol_type(prj: &Project, key: &str, held: &BTreeSet<u64>) -> OfSymbolType {
    let key = crate::symlib::library_key(key);
    let mut out = OfSymbolType::default();
    for (i, pg) in prj.pages.iter().enumerate() {
        let ids: Vec<u64> = pg.symbols.iter().filter(|s| crate::symlib::library_key(&s.sym) == key).map(|s| s.id).collect();
        out.add(prj, i, ids, held);
    }
    out
}

impl OfSymbolType {
    /// Counts the placements `ids` of the page of index `i` by what may change on it.
    fn add(&mut self, prj: &Project, i: usize, ids: Vec<u64>, held: &BTreeSet<u64>) {
        let pg = &prj.pages[i];
        if ids.is_empty() {
            return;
        }
        if pg.locked {
            self.released += ids.len();
            self.released_pages.push(pg.id);
        } else if !prj.page_editable(pg) {
            self.generated += ids.len();
        } else if held.contains(&pg.id) {
            self.held += ids.len();
        } else {
            self.placed.extend(ids.into_iter().map(|id| (i, id)));
        }
    }

    /// The number of all placements, those left on pages that may not change too.
    pub fn total(&self) -> usize {
        self.placed.len() + self.released + self.generated + self.held
    }
}

/// The symbols placed in the project by their keys (a scale factor passed over), each with its placements as
/// [`of_symbol_type`] finds them, in one pass over the pages; device boxes and placements of unknown symbols are left
/// out, since they are not exchanged ([`replace_symbol`]).
pub fn symbol_types(prj: &Project, held: &BTreeSet<u64>) -> BTreeMap<String, OfSymbolType> {
    let mut out: BTreeMap<String, OfSymbolType> = BTreeMap::new();
    let mut known: HashMap<&str, bool> = HashMap::new();
    for (i, pg) in prj.pages.iter().enumerate() {
        let mut ids: BTreeMap<&str, Vec<u64>> = BTreeMap::new();
        for s in &pg.symbols {
            let key = crate::symlib::library_key(&s.sym);
            let exchanged = *known.entry(key).or_insert_with(|| key != crate::symbols::DEVICE_BOX && prj.symbol(key).is_some());
            if exchanged && !crate::device_boxes::is_box(s) {
                ids.entry(key).or_default().push(s.id);
            }
        }
        for (key, ids) in ids {
            out.entry(key.to_string()).or_default().add(prj, i, ids, held);
        }
    }
    out
}

/// What [`replace_symbol_for_all`] did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReplacedForAll {
    /// Placements drawn with the new symbol now.
    pub replaced: usize,
    /// Placements on released pages, left as they were.
    pub released: usize,
    /// Placements on generated pages, left as they were.
    pub generated: usize,
    /// Placements on the pages `held` by other users, left as they were.
    pub held: usize,
}

/// [`replace_symbol`] for every placement of the symbol `key` (a scale factor of it is passed over) in the project:
/// each is drawn with `new` at its scale. Placements on released pages, generated pages and the pages `held` (ids:
/// locked by other users) stay as they are and are counted. With none left to change it is refused, by the refusal of
/// the released pages when there are any; a placement `new` cannot stand for refuses the whole change.
pub fn replace_symbol_for_all(prj: &mut Project, key: &str, new: &str, held: &BTreeSet<u64>) -> Result<ReplacedForAll, String> {
    if prj.symbol(new).is_none() {
        return Err(tr_fmt!("Unknown symbol: {}", new));
    }
    let found = of_symbol_type(prj, key, held);
    if found.placed.is_empty() {
        if !found.released_pages.is_empty() {
            return Err(Refusal::of(prj, found.released_pages).refuse());
        }
        return Err(tr("No editable symbol of this type was found").to_string());
    }
    for (page, id) in &found.placed {
        replace_symbol(prj, *page, *id, new)?;
    }
    Ok(ReplacedForAll { replaced: found.placed.len(), released: found.released, generated: found.generated, held: found.held })
}

/// Copies the symbol `key` into the user symbols of the project (named `name`, else as a copy) and draws the placed
/// symbols `placed` (page, id) with the copy ([`copy_symbol_to_project`]).
fn copy_and_draw(prj: &mut Project, key: &str, placed: &[(usize, u64)], name: Option<&str>) -> Result<String, String> {
    // The functions keep what they are: the built-in definition the symbol stood for is assigned to them, the copy
    // stands for none.
    // Also one a standard of the project holds in place of the built-in symbol, whose key it has.
    let builtin = !key.starts_with(crate::symlib::PREFIX);
    let own: Vec<(u64, String)> = placed
        .iter()
        .filter_map(|(page, id)| prj.pages.get(*page)?.symbols.iter().find(|s| s.id == *id))
        .filter(|s| builtin && prj.function_of(s).id == s.id && prj.function_of(s).function_def.is_empty())
        .map(|s| (s.id, crate::functions::default_for_symbol(prj, key).key.clone()))
        .filter(|(_, d)| d != "fn.generic")
        .collect();
    let mut copy = match crate::symlib::project_symbol(prj, key) {
        Some(u) => {
            let mut copy = u.clone();
            if builtin {
                copy.based_on = key.to_string();
            }
            copy.name = format!("{} (copy)", u.name);
            copy.sort_key.clear();
            copy.retired = false;
            copy
        }
        None => {
            let def = crate::symbols::builtin(key).ok_or_else(|| tr_fmt!("Unknown symbol: {}", key))?;
            let mut copy = crate::symlib::from_def(def, &prj.symbols);
            if copy.class.is_empty() {
                copy.class = crate::letter_codes::class_of_symbol(def).unwrap_or_default().to_string();
            }
            copy
        }
    };
    if let Some(name) = name {
        copy.name = name.to_string();
    }
    copy.name = crate::symlib::unique_name(&prj.symbols, &copy.library, &copy.name);
    copy.key = crate::symlib::new_key(&prj.symbols, &copy.name);
    copy.number.clear();
    let new = copy.key.clone();
    prj.symbols.push(copy);
    for (page, id) in placed {
        // The values go along as they are, also one its input does not take: the copy draws what the symbol did.
        let sym = prj.pages.get(*page).and_then(|pg| pg.symbols.iter().find(|s| s.id == *id)).map(|s| s.sym.clone()).unwrap_or_default();
        replace_symbol(prj, *page, *id, &crate::symlib::inputs::placed_as(&new, &sym))?;
    }
    for (id, d) in own {
        crate::functions::assign(prj, id, &d)?;
    }
    Ok(new)
}

/// Drops what the symbol `id` of page `page` cannot hold of the data of the function it took: PLC channels it lacks, the
/// level of a terminal and a known function definition of another kind.
pub(crate) fn drop_misfits(prj: &mut Project, page: usize, id: u64) {
    let Some(new) = prj.pages[page].symbols.iter().find(|s| s.id == id).and_then(|s| prj.symbol(&s.sym)) else { return };
    let (channels, terminal) = (new.plc_channels.len(), new.func == Func::Terminal);
    if let Some(s) = prj.pages[page].symbols.iter_mut().find(|s| s.id == id) {
        s.plc_bindings.retain(|index, _| *index < channels);
        if !terminal {
            s.level = None;
        }
    }
    let misfit = prj.pages[page].symbols.iter().find(|s| s.id == id).is_some_and(|s| {
        crate::functions::get(prj, &s.function_def).is_some() && !crate::functions::fitting(prj, s).iter().any(|d| d.key == s.function_def)
    });
    if misfit {
        if let Some(s) = prj.pages[page].symbols.iter_mut().find(|s| s.id == id) {
            s.function_def.clear();
        }
    }
}

/// Moves the wire ends and junctions at the first point of each of `moves` to its second;
/// the definition points on those wires keep their share of the drawn length.
pub(crate) fn follow_points(page: &mut Page, moves: &[(P, P)]) {
    let to = |q: P| moves.iter().find(|(a, _)| a.same(q)).map(|(_, b)| *b);
    let lines: HashMap<u64, usize> = page.wires.iter().enumerate().map(|(i, w)| (w.id, i)).collect();
    let held: Vec<(usize, f32)> = page.conn_defs.iter().enumerate().filter_map(|(i, c)| {
        let w = &page.wires[*lines.get(&c.line)?];
        c.lies_on(w).then(|| (i, w.share_at(c.pos)))
    }).collect();
    for w in &mut page.wires {
        if let Some(b) = to(w.a) {
            w.a = b;
        }
        if let Some(b) = to(w.b) {
            w.b = b;
        }
    }
    for j in &mut page.junctions {
        if let Some(b) = to(j.pos) {
            j.pos = b;
        }
    }
    for (i, share) in held {
        let c = &mut page.conn_defs[i];
        if let Some(w) = lines.get(&c.line).map(|&at| &page.wires[at]) {
            (c.pos, c.t) = (w.at_share(share), share);
        }
    }
}

/// Wire ends (wire id, is end `a`) of unselected wires touching the selection, so they
/// can be stretched ("rubber band") while moving: at its connection points and wire
/// ends, and branching off a selected wire (a drop from a rail).
pub fn attached_wire_ends(symbols: &Symbols, page: &Page, sel: &BTreeSet<u64>) -> Vec<(u64, bool)> {
    let pts = selection_points(symbols, page, sel);
    let moved: Vec<&Wire> = page.wires.iter().filter(|w| sel.contains(&w.id)).collect();
    let touches = |q: P| pts.iter().any(|x| x.same(q)) || moved.iter().any(|m| on_segment_interior(q, m.a, m.b));
    let mut v = Vec::new();
    for w in page.wires.iter().filter(|w| !sel.contains(&w.id)) {
        if touches(w.a) {
            v.push((w.id, true));
        }
        if touches(w.b) {
            v.push((w.id, false));
        }
    }
    v
}

pub fn translate(page: &mut Page, sel: &BTreeSet<u64>, attached: &[(u64, bool)], d: P) {
    // A T-junction that is not selected follows the point where its wires meet when
    // every wire there moves (the whole wire or that end).
    let moving_end = |w: &Wire, is_a: bool| sel.contains(&w.id) || attached.contains(&(w.id, is_a));
    let follow: Vec<u64> = page
        .junctions
        .iter()
        .filter(|j| !sel.contains(&j.id))
        .filter(|j| {
            let touching: Vec<&Wire> = page.wires.iter().filter(|w| w.a.same(j.pos) || w.b.same(j.pos) || on_segment_interior(j.pos, w.a, w.b)).collect();
            !touching.is_empty()
                && touching.iter().all(|w| if w.a.same(j.pos) { moving_end(w, true) } else if w.b.same(j.pos) { moving_end(w, false) } else { sel.contains(&w.id) })
        })
        .map(|j| j.id)
        .collect();
    for j in page.junctions.iter_mut().filter(|j| follow.contains(&j.id)) {
        j.pos = j.pos + d;
    }
    for s in page.symbols.iter_mut().filter(|s| sel.contains(&s.id)) {
        s.pos = s.pos + d;
    }
    for w in page.wires.iter_mut() {
        if sel.contains(&w.id) {
            w.a = w.a + d;
            w.b = w.b + d;
        } else {
            for &(id, is_a) in attached {
                if id == w.id {
                    if is_a {
                        w.a = w.a + d;
                    } else {
                        w.b = w.b + d;
                    }
                }
            }
        }
    }
    map_items(page, sel, |q| q + d);
}

/// Rotates the selection by 90° clockwise around its (grid snapped) centre.
pub fn rotate(symbols: &Symbols, page: &mut Page, sel: &BTreeSet<u64>) {
    let mut bounds = R::nothing();
    for &id in sel {
        if let Some(b) = item_bounds(symbols, page, id) {
            bounds.union(b);
        }
    }
    if !bounds.is_valid() {
        return;
    }
    // A single symbol rotates around its own origin.
    let single = page.symbols.iter().find(|s| sel.contains(&s.id)).filter(|_| sel.len() == 1);
    let c = single.map(|s| s.pos).unwrap_or_else(|| bounds.center().snap(GRID));
    let attached = attached_wire_ends(symbols, page, sel);
    let before = selection_points(symbols, page, sel);
    let rot = |q: P| c + (q - c).transform(1, false);
    for s in page.symbols.iter_mut().filter(|s| sel.contains(&s.id)) {
        s.pos = rot(s.pos);
        s.rot = (s.rot + 1) % 4;
    }
    for w in page.wires.iter_mut().filter(|w| sel.contains(&w.id)) {
        w.a = rot(w.a);
        w.b = rot(w.b);
        if let Some(c) = &mut w.bend { *c = c.map(|v| v.transform(1, false)); }
        for label in &mut w.labels {
            label.offset = label.offset.transform(1, false);
            label.angle = (label.angle - 90.).rem_euclid(360.);
        }
    }
    for t in page.texts.iter_mut().filter(|t| sel.contains(&t.id)) {
        t.angle = (t.angle - 90.0).rem_euclid(360.0);
    }
    for j in page.junctions.iter_mut().filter(|j| sel.contains(&j.id)) {
        j.turn();
    }
    // Images keep their size and turn: their middle goes round.
    let images: Vec<(u64, P, P)> = if selects_drawn(page, sel) {
        page.graphics().images().iter().filter(|i| sel.contains(&i.id)).map(|i| (i.id, i.a, i.b)).collect()
    } else {
        Vec::new()
    };
    map_items(page, sel, rot);
    for (id, a, b) in images {
        if let Some(i) = page.graphics_mut().images_mut().iter_mut().find(|i| i.id == id) {
            let half = (b - a) * 0.5;
            let mid = rot(a + half);
            (i.a, i.b) = (mid - half, mid + half);
            i.angle = (i.angle - 90.0).rem_euclid(360.0);
        }
    }
    // Attached wire ends follow their connection point.
    for (id, is_a) in attached {
        if let Some(w) = page.wires.iter_mut().find(|w| w.id == id) {
            let e = if is_a { &mut w.a } else { &mut w.b };
            if before.iter().any(|q| q.same(*e)) {
                *e = rot(*e);
            }
        }
    }
}

/// Mirrors the selected symbols and junctions where they are. The wires at a connection
/// point the symbol no longer has follow it; where it still has one, they stay.
pub fn mirror(symbols: &Symbols, page: &mut Page, sel: &BTreeSet<u64>) {
    let mut moves = Vec::new();
    for s in page.symbols.iter_mut().filter(|s| sel.contains(&s.id)) {
        if let Some(def) = symbols.get(&s.sym) {
            let at = |mirror: bool| (0..def.pins.len()).map(|i| def.pin_world(i, s.pos, s.rot, mirror)).collect::<Vec<P>>();
            let (old, new) = (at(s.mirror), at(!s.mirror));
            moves.extend(old.into_iter().zip(new.iter().copied()).filter(|(a, _)| !new.iter().any(|q| q.same(*a))));
        }
        s.mirror = !s.mirror;
    }
    follow_points(page, &moves);
    for j in page.junctions.iter_mut().filter(|j| sel.contains(&j.id)) {
        j.mirror();
    }
}

pub fn delete(page: &mut Page, sel: &BTreeSet<u64>) {
    let drawn = selects_drawn(page, sel);
    page.symbols.retain(|s| !sel.contains(&s.id));
    keep_numbers(page, sel);
    page.wires.retain(|w| !sel.contains(&w.id));
    page.texts.retain(|t| !sel.contains(&t.id));
    if drawn {
        page.graphics_mut().shapes_mut().retain(|s| !sel.contains(&s.id));
        page.graphics_mut().dimensions_mut().retain(|s| !sel.contains(&s.id));
        page.graphics_mut().images_mut().retain(|s| !sel.contains(&s.id));
    }
    // A point placed for a number goes with its wire, when no other took it.
    page.conn_defs.retain(|s| !sel.contains(&s.id) && !(s.hidden && sel.contains(&s.line)));
    page.cable_defs.retain(|s| !sel.contains(&s.id));
    page.junctions.retain(|s| !sel.contains(&s.id));
    page.structure_boxes.retain(|s| !sel.contains(&s.id));
    page.regions.retain(|s| !sel.contains(&s.id));
}

/// Moves the placements `sel` (symbols, texts, pictures, shapes, dimensions) in the drawing order of
/// their kind: to the front, to the back, or a step over or under the next one that overlaps them.
/// Items are drawn in the order of their list. Returns how many moved.
pub fn restack(symbols: &Symbols, page: &mut Page, sel: &BTreeSet<u64>, to: Order) -> usize {
    fn order<T>(items: &mut Vec<T>, id: impl Fn(&T) -> u64, bounds: impl Fn(&T) -> Option<R>, sel: &BTreeSet<u64>, to: Order) -> usize {
        let chosen: Vec<bool> = items.iter().map(|t| sel.contains(&id(t))).collect();
        if !chosen.contains(&true) {
            return 0;
        }
        let areas: Vec<Option<R>> = if matches!(to, Order::Forward | Order::Backward) { items.iter().map(bounds).collect() } else { Vec::new() };
        let overlap = |i: usize, j: usize| matches!((&areas[i], &areas[j]), (Some(a), Some(b)) if a.overlaps(b));
        let new = stacked(items.len(), |i| chosen[i], overlap, to);
        let mut old: Vec<Option<T>> = std::mem::take(items).into_iter().map(Some).collect();
        *items = new.iter().filter_map(|&i| old[i].take()).collect();
        // The selected items that changed their place.
        new.iter().enumerate().filter(|&(at, &i)| chosen[i] && at != i).count()
    }
    let mut n = order(&mut page.symbols, |s| s.id, |s| symbols.get(&s.sym).map(|d| s.bounds(&d)), sel, to);
    n += order(&mut page.texts, |t| t.id, |t| Some(text_bounds(t)), sel, to);
    if selects_drawn(page, sel) {
        n += order(page.graphics_mut().shapes_mut(), |s| s.id, |s| Some(crate::graphics::shape_bounds(s)), sel, to);
        n += order(page.graphics_mut().dimensions_mut(), |d| d.id, |d| Some(crate::graphics::dim_bounds(d)), sel, to);
        n += order(page.graphics_mut().images_mut(), |i| i.id, |i| Some(crate::graphics::image_bounds(i)), sel, to);
    }
    n
}

/// Moves the points placed for a number on the wires `gone`, about to be removed, onto a wire that
/// stays, touches an end of theirs and holds no such point yet: before numbers were kept on points,
/// the other wires kept it. One of an automatic number only where the wires left with it hold none.
fn keep_numbers(page: &mut Page, gone: &BTreeSet<u64>) {
    let ends: HashMap<u64, [P; 2]> = page.wires.iter().filter(|w| gone.contains(&w.id)).map(|w| (w.id, [w.a, w.b])).collect();
    if ends.is_empty() {
        return;
    }
    let mut held: HashSet<u64> = page.conn_defs.iter().filter(|c| c.hidden && !gone.contains(&c.line)).map(|c| c.line).collect();
    let Page { wires, conn_defs, .. } = page;
    let left: Vec<&Wire> = wires.iter().filter(|w| !gone.contains(&w.id) && !w.a.same(w.b)).collect();
    // Those set by hand first.
    for fixed in [true, false] {
        for c in conn_defs.iter_mut().filter(|c| c.hidden && !c.number.is_empty() && c.fixed == fixed) {
            let Some(ends) = ends.get(&c.line) else { continue };
            let Some(w) = left.iter().find(|w| !held.contains(&w.id) && ends.iter().any(|&e| w.distance_to(e) < crate::model::ON_WIRE)) else { continue };
            if fixed || !holds_number(&left, w, &held) {
                (c.line, c.t, c.pos) = (w.id, 0.5, w.at_share(0.5));
                held.insert(w.id);
            }
        }
    }
}

/// Whether one of the wires `wires` joined to `from`, end on wire, is among `held`.
fn holds_number(wires: &[&Wire], from: &Wire, held: &HashSet<u64>) -> bool {
    let touch = |a: &Wire, b: &Wire| [a.a, a.b].iter().any(|&e| b.distance_to(e) < crate::model::ON_WIRE);
    let mut seen = HashSet::from([from.id]);
    let mut open = vec![from];
    while let Some(w) = open.pop() {
        if held.contains(&w.id) {
            return true;
        }
        open.extend(wires.iter().copied().filter(|x| (touch(x, w) || touch(w, x)) && seen.insert(x.id)));
    }
    false
}

/// Removes zero length wires and merges exact duplicates; the definition points of a duplicate
/// go to the wire that stays.
pub fn cleanup_wires(page: &mut Page) {
    let empty: BTreeSet<u64> = page.wires.iter().filter(|w| w.a.same(w.b)).map(|w| w.id).collect();
    keep_numbers(page, &empty);
    page.wires.retain(|w| !w.a.same(w.b));
    page.conn_defs.retain(|c| !(c.hidden && empty.contains(&c.line)));
    let mut seen:HashMap<_,Vec<usize>> = HashMap::new();
    let mut kept: Vec<Wire> = Vec::new();
    let mut gone: Vec<(u64, u64)> = Vec::new();
    for w in std::mem::take(&mut page.wires) {
        let (a, b) = (w.a.key(), w.b.key());
        let k = if a <= b { (a, b) } else { (b, a) };
        let group=seen.entry(k).or_default();
        if let Some(&index) = group.iter().find(|&&index| w.same_properties(&kept[index])) {
            let target = &mut kept[index];
            gone.push((w.id, target.id));
            for mut label in w.labels.clone() {
                label.rebase(&w, target.a, target.b);
                if !target.labels.contains(&label) {target.labels.push(label);}
            }
        } else {group.push(kept.len());kept.push(w);}
    }
    page.wires = kept;
    for c in &mut page.conn_defs {
        if let Some(&(_, id)) = gone.iter().find(|g| g.0 == c.line) {
            c.line = id;
            c.bind(&page.wires);
        }
    }
    crate::model::connection::join_numbers(&mut page.conn_defs, &gone.iter().map(|g| g.1).collect());
}

const CLIP_MAGIC: &str = "openecraft-clipboard-v1";

/// Copies the selected items. Tags are stored in the structure of the page: a device
/// copied out of a structure box takes the structure of the place it is pasted to.
pub fn copy(page: &Page, sel: &BTreeSet<u64>) -> Clip {
    let here = crate::structure::Dt::of_page(page);
    let in_page_structure = |s: &SymbolInst| {
        let mut s = s.clone();
        if !s.tag.is_empty() && crate::structure::has_givers(page) {
            s.set_tag(here.complete(&crate::structure::relative_at(page, s.pos, &s.tag)));
        }
        s
    };
    let drawn = selects_drawn(page, sel);
    Clip {
        magic: CLIP_MAGIC.into(),
        anchor: None,
        assignment: page.assignment.clone(),
        function: page.function.clone(),
        installation: page.installation.clone(),
        location: page.location.clone(),
        other: page.other.clone(),
        product: page.product.clone(),
        symbols: page.symbols.iter().filter(|s| sel.contains(&s.id)).map(in_page_structure).collect(),
        symbol_defs: Default::default(),
        devices: BTreeMap::new(),
        device_part_additions: BTreeMap::new(),
        parts: Vec::new(),
        cables: Vec::new(),
        strips: BTreeMap::new(),
        plugs: BTreeMap::new(),
        plc_cards: BTreeMap::new(),
        plc_stations: Vec::new(),
        left_auxiliary: BTreeSet::new(),
        wires: page.wires.iter().filter(|s| sel.contains(&s.id)).cloned().collect(),
        texts: page.texts.iter().filter(|s| sel.contains(&s.id)).cloned().collect(),
        shapes: if drawn { page.graphics().shapes().iter().filter(|s| sel.contains(&s.id)).cloned().collect() } else { Vec::new() },
        dimensions: if drawn { page.graphics().dimensions().iter().filter(|s| sel.contains(&s.id)).cloned().collect() } else { Vec::new() },
        images: if drawn { page.graphics().images().iter().filter(|s| sel.contains(&s.id)).cloned().collect() } else { Vec::new() },
        conn_defs: page.conn_defs.iter().filter(|s| sel.contains(&s.id)).cloned().collect(),
        cable_defs: page.cable_defs.iter().filter(|s| sel.contains(&s.id)).cloned().collect(),
        layers: Vec::new(),
        symbol_cache: Default::default(),
        junctions: page.junctions.iter().filter(|s| sel.contains(&s.id)).cloned().collect(),
        structure_boxes: page.structure_boxes.iter().filter(|s| sel.contains(&s.id)).cloned().collect(),
        regions: page.regions.iter().filter(|s| sel.contains(&s.id)).cloned().collect(),
    }
}

/// [`copy`] of the items `sel` of page `page_i` with the project data they need where
/// they are pasted: their devices with the parts, the parts, cables, symbol definitions
/// and strip, plug and PLC data ([`Clip::include_project_data`]).
pub fn copy_with_data(prj: &Project, page_i: usize, sel: &BTreeSet<u64>) -> Clip {
    let mut clip = copy(&prj.pages[page_i], sel);
    clip.include_project_data(prj);
    // The cores on the rows go with the wires; the step of the paste moves them onto the rows there.
    crate::line::give_shown(prj, &mut clip.wires);
    clip
}

/// [`copy_with_data`] for items that are deleted next: the clip knows the auxiliary functions left of the devices whose
/// main function it takes ([`Clip::left_auxiliary`]).
pub fn cut_with_data(prj: &Project, page_i: usize, sel: &BTreeSet<u64>) -> Clip {
    let mut clip = copy_with_data(prj, page_i, sel);
    let mains: BTreeSet<&str> = prj.pages[page_i].symbols.iter().filter(|s| sel.contains(&s.id) && !s.auxiliary && crate::placements::draws_main(prj, s)).map(|s| s.tag.as_str()).collect();
    clip.left_auxiliary = prj.pages.iter().flat_map(|p| &p.symbols).filter(|s| s.auxiliary && !sel.contains(&s.id) && mains.contains(s.tag.as_str()) && crate::placements::draws_main(prj, s)).map(|s| s.id).collect();
    clip
}

/// How far [`paste`] moves the items of `clip` for the point `at`: the top left corner
/// goes to `at`, in steps of the connection point grid.
pub fn paste_offset(clip: &Clip, at: P) -> P {
    (at - clip.anchor.unwrap_or_else(|| clip.bounds().min)).snap(GRID)
}

/// `clip` with a main function for each device it has only auxiliary ones of: the copy is a device of its own, its first
/// one the main function.
fn with_main_functions<'a>(prj: &Project, clip: &'a Clip) -> std::borrow::Cow<'a, Clip> {
    let draws_main = |s: &&SymbolInst| !s.is_placement() && s.box_role.is_device() && clip.symbol(prj, &s.sym).is_some_and(|d| matches!(d.func, Func::Main { .. }));
    let auxiliary: Vec<&SymbolInst> = clip.symbols.iter().filter(|s| s.auxiliary).filter(draws_main).collect();
    if auxiliary.is_empty() {
        return std::borrow::Cow::Borrowed(clip);
    }
    let mut mains: BTreeSet<&str> = clip.symbols.iter().filter(|s| !s.auxiliary).filter(draws_main).map(|s| s.tag.as_str()).collect();
    let first: BTreeSet<u64> = auxiliary.into_iter().filter(|s| mains.insert(&s.tag)).map(|s| s.id).collect();
    let mut clip = clip.clone();
    clip.symbols.iter_mut().filter(|s| first.contains(&s.id)).for_each(|s| s.auxiliary = false);
    std::borrow::Cow::Owned(clip)
}

fn paste_devices(prj:&mut Project,clip:&Clip,source:&crate::structure::Dt,target:&crate::structure::Dt,rename:&HashMap<String,String>) {
    let mapped=|tag:&str| {let full=target.complete(&source.relative(tag));rename.get(&full).cloned().unwrap_or(full)};
    for (tag,device) in &clip.devices {
        let mut device=device.clone();
        // A copy of a part reference is a row of its own (roadmap 2.22).
        crate::model::part_refs::renew(&mut device.parts,&mut ||prj.new_id());
        // A device that gets a new tag is a device of its own only with its main
        // function: a lone contact of it brings no parts.
        let full=target.complete(&source.relative(tag));
        let main=|s:&SymbolInst| s.tag==*tag && clip.symbol(prj,&s.sym).is_some_and(|d|matches!(s.func(&d),Func::Main{..}|Func::Plug(_)|Func::Splice));
        if rename.get(&full).is_some_and(|n|*n!=full) && !clip.symbols.iter().any(main) {device.parts.clear();}
        if let Some(owner)=device.values.get_mut("device.material_owner") {
            *owner=if clip.devices.contains_key(owner.as_str()) || clip.symbols.iter().any(|s|s.tag==*owner) {mapped(owner)} else {String::new()};
        }
        match prj.devices.entry(mapped(tag)) {
            crate::model::by_device::Entry::Vacant(entry)=>{entry.insert(device);}
            crate::model::by_device::Entry::Occupied(mut entry)=>{
                let incoming=entry.get_mut();
                if incoming.description.is_empty() {incoming.description=device.description;}
                // The articles of an existing device stay; only a missing count mode of
                // one of them, a selected article or an explicit accessory is added.
                let assigned=!incoming.parts.is_empty();
                for reference in device.parts {
                    let known=incoming.parts.iter().any(|p|p.number==reference.number);
                    let selected=clip.symbols.iter().any(|s|s.tag==*tag && s.values.get("function.part_number")==Some(&reference.number));
                    let additional=reference.total && clip.device_part_additions.get(tag).is_some_and(|numbers|numbers.contains(&reference.number));
                    if (known || selected || additional || !assigned) && !incoming.parts.iter().any(|p|p.number==reference.number && p.total==reference.total) {incoming.parts.push(reference);}
                }
                for (key,value) in device.values {incoming.values.entry(key).or_insert(value);}
            }
        }
    }
}

fn paste_cables(prj:&mut Project,clip:&Clip,source:&crate::structure::Dt,target:&crate::structure::Dt,
                existing:&BTreeSet<String>,reserved:&mut BTreeSet<String>,rename:&mut HashMap<String,String>)->HashMap<String,String> {
    let mut cable_tags=HashMap::new();
    for cable in &clip.cables {
        if cable.tag.is_empty() || cable_tags.contains_key(&cable.tag) {continue}
        let tag=target.complete(&source.relative(&cable.tag));
        // The cable the clip was cut from: nothing uses it any more, the wires go back to it.
        if prj.cables.iter().any(|c|c==cable && c.tag==tag) && !cable_in_use(prj,&tag) {
            reserved.insert(tag.clone());
            cable_tags.insert(cable.tag.clone(),tag);
            continue;
        }
        let new_tag=if existing.contains(&tag) {
            let dt=crate::structure::Dt::parse(&tag);
            let letter=crate::structure::letters_of(&dt.name).unwrap_or_else(||"W".into());
            prj.allocate_tag_reserved(&dt.structure(),&letter,reserved)
        } else {tag.clone()};
        reserved.insert(new_tag.clone());rename.insert(tag,new_tag.clone());
        cable_tags.insert(cable.tag.clone(),new_tag.clone());
        let mut incoming=cable.copied(||prj.new_id());incoming.tag=new_tag;
        prj.cables.push(incoming);
    }
    // A clip or macro of an older version has the shields in the fields before the rows.
    prj.migrate_shields();
    cable_tags
}

/// Whether an item of a page refers to cable `tag`, switched off or not.
pub(crate) fn cable_in_use(prj:&Project,tag:&str)->bool {
    prj.whole_project().pages.iter().any(|pg| pg.wires.iter().any(|w|w.cable==tag) || pg.conn_defs.iter().any(|x|x.cable==tag)
        || pg.cable_defs.iter().any(|x|x.cable==tag) || pg.symbols.iter().any(|s|s.tag==tag || s.values.get("function.cable").is_some_and(|c|c==tag)))
}

/// Tags of the clip's devices that the target holds unchanged with no function placed, or
/// with its contacts placed but not the main function the clip holds: the clip was cut
/// from there, and the paste moves the device back instead of copying it.
fn cut_devices(prj:&Project,clip:&Clip,source:&crate::structure::Dt,target:&crate::structure::Dt)->BTreeSet<String> {
    let symbols=||prj.pages.iter().flat_map(|pg|pg.symbols.iter());
    let placed:BTreeSet<&str>=symbols().map(|s|s.tag.as_str()).collect();
    let placed_main:BTreeSet<&str>=symbols().filter(|s|!clip.left_auxiliary.contains(&s.id) && prj.symbol(&s.sym).is_some_and(|d|matches!(s.func(&d),Func::Main{..}))).map(|s|s.tag.as_str()).collect();
    let clip_main:BTreeSet<String>=clip.symbols.iter().filter(|s|clip.symbol(prj,&s.sym).is_some_and(|d|matches!(s.func(&d),Func::Main{..})))
        .map(|s|target.complete(&source.relative(&s.tag))).collect();
    clip.devices.iter().map(|(tag,device)|(target.complete(&source.relative(tag)),device))
        .filter(|(tag,device)|(!placed.contains(tag.as_str()) || (clip_main.contains(tag) && !placed_main.contains(tag.as_str())))
            && prj.devices.get(tag).is_some_and(|d|d.parts==device.parts && d.description==device.description))
        .map(|(tag,_)|tag).collect()
}

fn paste_symbol_definitions<'a>(prj:&mut Project,clip:&'a Clip)->HashMap<&'a str,String> {
    clip.symbol_defs.iter().zip(merge_symbol_definitions(prj,&clip.symbol_defs))
        .map(|(definition,key)|(definition.key.as_str(),key)).collect()
}

/// New designations of pasted terminals, by strip and designation: (number, levels).
type NewBlocks = Vec<(String, Vec<u8>)>;

/// The numbers pasted terminals take: the levels of one block one number, two terminals
/// of one designation on the same level each a number of their own.
#[derive(Default)]
struct PastedTerminals(HashMap<(String, String), NewBlocks>);

impl PastedTerminals {
    fn number(&mut self, prj: &Project, s: &SymbolInst) -> String {
        let level = s.own_level().unwrap_or(1);
        let blocks = self.0.entry((s.tag.clone(), s.label.clone())).or_default();
        if let Some((new, levels)) = blocks.iter_mut().find(|(_, levels)| !levels.contains(&level)) {
            levels.push(level);
            return new.clone();
        }
        let new = next_terminal(prj, &s.tag);
        blocks.push((new.clone(), vec![level]));
        new
    }
}

/// The tags pasted terminals, plug pins and PLC points got, by their tag in the clip (the first
/// symbol of each).
#[derive(Default)]
struct Relabeled {
    tags: HashMap<String, String>,
}

/// The defined plugs of the target the clip was cut from, or that wait for its pins: the pins join
/// them instead of making a plug of their own. Each pin of the clip has to be missing there: an open
/// pin of the definition or, where the clip holds the same definition, one no symbol shows.
fn joined_plugs(prj: &Project, clip: &Clip, source: &crate::structure::Dt, target: &crate::structure::Dt) -> BTreeSet<String> {
    if clip.plugs.is_empty() && !prj.plugs.values().any(|d| d.definition.is_some()) {
        return BTreeSet::new();
    }
    let mut pins: BTreeMap<String, Vec<(&str, PinKind)>> = BTreeMap::new();
    for s in &clip.symbols {
        if let Some(Func::Plug(kind)) = clip.symbol(prj, &s.sym).map(|d| s.func(&d)) {
            pins.entry(target.complete(&source.relative(&s.tag))).or_default().push((s.label.as_str(), kind));
        }
    }
    let fits = |tag: &str, pins: &[(&str, PinKind)]| {
        let Some(definition) = crate::plugs::definition(prj, tag) else { return false };
        let same = clip.plugs.iter().any(|(t, d)| d.definition.as_ref() == Some(definition) && target.complete(&source.relative(t)) == tag);
        let (open, placed) = (crate::plugs::open_pins(prj, tag), crate::plugs::pins(prj, tag));
        let shown = |label: &str, kind: PinKind| placed.iter().any(|p| p.label == label && (p.kind == kind || p.kind == PinKind::Pair || kind == PinKind::Pair));
        pins.iter().all(|(label, kind)| open.iter().any(|(l, k)| l == label && (k == kind || *k == PinKind::Pair)) || (same && !shown(label, *kind)))
    };
    pins.into_iter().filter(|(tag, pins)| fits(tag, pins)).map(|(tag, _)| tag).collect()
}

/// Next free tag with the letters of `tag` (`-X10` → `-X11`), or with its number before the letters counted when the
/// project says so (`-2K5` → `-3K5`), reserved for the paste.
fn new_tag(prj: &mut Project, tag: &str, letter: &str, reserved: &mut BTreeSet<String>) -> String {
    let dt = crate::structure::Dt::parse(tag);
    let letter = crate::structure::letters_of(&dt.name).unwrap_or_else(|| letter.to_string());
    let by_prefix = prj.device_tags.paste_prefix.then(|| prj.allocate_prefix_reserved(&dt.structure(), &dt.name, reserved)).flatten();
    let n = by_prefix.unwrap_or_else(|| prj.allocate_tag_reserved(&dt.structure(), &letter, reserved));
    reserved.insert(n.clone());
    n
}

/// The new tags of copied devices (`tags`: as they come to the target) that are nested in another one of them that
/// gets a new tag: they follow it (`-A1` → `-A2` takes `-A1-K1` to `-A2-K1`). `numbered`: whether a device gets a new tag.
pub fn renumber_nested(prj: &mut Project, tags: &BTreeSet<String>, numbered: impl Fn(&str) -> bool, existing: &BTreeSet<String>, reserved: &mut BTreeSet<String>, rename: &mut HashMap<String, String>) {
    use crate::device_boxes::nested_in;
    // The tag of a device comes before those nested in it.
    for outer in tags {
        // Sorted: the tags that begin with this one follow it.
        let nested: Vec<&String> = tags.range(outer.clone()..).take_while(|t| t.starts_with(outer.as_str())).filter(|t| nested_in(t, outer) && !rename.contains_key(*t)).collect();
        if nested.is_empty() || (!rename.contains_key(outer) && !numbered(outer)) {
            continue;
        }
        let new = rename.get(outer).cloned().unwrap_or_else(|| loop {
            let new = new_tag(prj, outer, "", reserved);
            let free = |t: &&String| {
                let follows = format!("{new}{}", &t[outer.len()..]);
                !existing.contains(&follows) && !reserved.contains(&follows)
            };
            if nested.iter().all(free) {
                break new;
            }
        });
        for t in nested {
            let follows = format!("{new}{}", &t[outer.len()..]);
            reserved.insert(follows.clone());
            rename.insert(t.clone(), follows);
        }
        rename.insert(outer.clone(), new);
    }
}

/// The first free tag to be numbered later of the structure and letters of `tag`, reserved.
fn open_tag(tag: &str, letter: &str, taken: &BTreeSet<String>, reserved: &mut BTreeSet<String>) -> String {
    let dt = crate::structure::Dt::parse(tag);
    let letter = crate::structure::letters_of(&dt.name).unwrap_or_else(|| letter.to_string());
    let n = (1u64..).map(|n| crate::structure::Dt { name: format!("-{letter}{n}?"), ..dt.clone() }.tag()).find(|t| !taken.contains(t) && !reserved.contains(t)).unwrap_or_default();
    reserved.insert(n.clone());
    n
}

/// Next free address of `card` for a new point of symbol `def`.
fn next_plc_address(prj: &Project, def: &SymbolDef, card: &str) -> String {
    let analog = def.analog_input();
    let input = analog.or_else(|| def.digital_input()).unwrap_or(!def.default_label.starts_with('Q'));
    crate::plc_hw::next_address(prj, card, input, analog.is_some())
}

/// Adds the data of a pasted strip: the links of its jumpers on the pasted terminals (`ids`: the
/// new ID of a symbol of the clip); spare terminals and accessories only to a new strip.
fn paste_strip(prj: &mut Project, tag: &str, data: &StripData, ids: impl Fn(u64) -> Option<u64>, new: bool) {
    let strip = prj.strips.entry(tag.to_string()).or_default();
    if new {
        strip.spares = data.spares;
        strip.manual_accessories = data.manual_accessories;
        strip.external_below = data.external_below;
        strip.no_main_terminals = data.no_main_terminals;
        strip.left_out.clone_from(&data.left_out);
    }
    // A jumper begun on one terminal is shown by its place in the strip, not the number of the clip.
    strip.links.extend(crate::model::jumper_links::remapped(&data.links, ids).into_iter().map(|l| crate::model::JumperLink { number: 0, ..l }));
    if *strip == StripData::default() {
        prj.strips.remove(tag);
    }
}

/// Adds the strip, plug and PLC card data of the clip for its pasted items; `mapped`
/// gives the tag in the target of a clip tag no pasted symbol shows.
fn paste_strip_plug_and_plc_data(prj: &mut Project, clip: &Clip, pasted: &Relabeled, mapped: impl Fn(&str) -> String,
                                 existing: &BTreeSet<String>, ids: &[(u64, u64)]) {
    let new_ids: &BTreeSet<u64> = &ids.iter().map(|(_, id)| *id).collect();
    let to = |tag: &str| pasted.tags.get(tag).cloned().unwrap_or_else(|| mapped(tag));
    for (tag, data) in &clip.strips {
        let to = to(tag);
        let id = |old: u64| ids.iter().rev().find(|(from, _)| *from == old).map(|(_, to)| *to);
        paste_strip(prj, &to, data, id, !existing.contains(&to));
    }
    // The pasted terminals and pins come after those there, in the order of the clip.
    for tag in pasted.tags.keys() {
        crate::model::terminal_order::order_pasted(prj, &to(tag), new_ids);
    }
    for (tag, data) in clip.plugs.iter().filter(|(_, d)| d.definition.is_some()) {
        let to = to(tag);
        if !existing.contains(&to) && crate::model::plugs::definition(prj, &to).is_none() {
            prj.plugs.entry(to).or_default().definition.clone_from(&data.definition);
        }
    }
    for (tag, card) in &clip.plc_cards {
        let to = to(tag);
        if existing.contains(&to) || prj.plc_cards.contains_key(&to) {
            continue;
        }
        // The clip names stations and bus systems: the target's of that name, otherwise the station comes
        // along under a new ID; a bus system or controller the target lacks stays a name and is reported.
        let mut card = card.clone();
        if let Some(station) = clip.plc_stations.iter().find(|s| s.name == card.station_name && !s.name.is_empty()) {
            if prj.plc.station(&station.name).is_none() {
                let id = prj.new_id();
                prj.plc.stations.push(crate::model::plc_hw::Station { id, ..station.clone() });
                prj.plc.resolve_own_names();
            }
            card.station = prj.plc.station_id(&station.name);
            card.station_name.clear();
        }
        prj.plc_cards.insert(to, card);
    }
    // The clip names racks by number: the station's rack of that number, made where it lacks one.
    if !clip.plc_cards.is_empty() {
        prj.settle_racks();
    }
}

/// Pastes the clip so that its top-left corner lands on `at`. Tags move into the
/// structure of the target page, or of the structure box their main function lands
/// in; device tags of main functions that already exist get new numbers
/// (consistently for coil + contacts). Owned cables keep their core assignments
/// under fresh tags; wire numbers are not copied. Terminals and plug pins numbered
/// with digits take the next free numbers, and the order, jumpers and levels of the
/// clip's strips and plugs follow them; a plug the target has already gets a new tag.
/// Points on a PLC card the target has take its next free addresses; a new card is
/// added with its data and station.
pub fn paste(prj: &mut Project, page_i: usize, clip: &Clip, at: P) -> BTreeSet<u64> {
    paste_mapped(prj, page_i, clip, at).items
}

pub use crate::model::allocation::{PasteRule, PasteTags};

/// What [`paste_mapped`] added: the new items, their ids by the ids of the clip, and the device,
/// plug and cable tags the target used already, in the structure of the target page,
/// with the tags the copies got.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pasted {
    /// The new items.
    pub items: BTreeSet<u64>,
    pub ids: BTreeMap<u64, u64>,
    pub renamed: Vec<(String, String)>,
}

/// Binds the pasted shield point `s` to the shield of the pasted cable, which was `clip_tag` in the clip; to none when
/// the clip does not bring the cable, as with a cable definition line.
fn paste_shield(prj: &Project, clip: &Clip, clip_tag: &str, s: &mut SymbolInst) {
    let cable = s.shield_cable().to_string();
    let copy = |from: &Cable| prj.cable(&cable).and_then(|to| from.shields_in(to).find(|(old, _)| *old == s.shield)).map(|(_, new)| new);
    let shield = clip.cables.iter().find(|c| c.tag == clip_tag).and_then(copy).unwrap_or(0);
    s.set_shield(&cable, shield);
}

/// [`paste`], telling which item became which and which tags changed.
pub fn paste_mapped(prj: &mut Project, page_i: usize, clip: &Clip, at: P) -> Pasted {
    paste_as(prj, page_i, clip, at, PasteTags::New)
}

/// [`paste_mapped`] with the tags of the devices the target has already as `rule` says.
pub fn paste_as(prj: &mut Project, page_i: usize, clip: &Clip, at: P, rule: impl Into<PasteRule>) -> Pasted {
    paste_with(prj, page_i, clip, at, false, rule.into())
}

/// Pastes items moved from another page of the project, as [`paste`] but with their tags, terminal numbers and PLC
/// addresses kept: the functions of a device that stays elsewhere go on belonging to it.
pub fn paste_moved(prj: &mut Project, page_i: usize, clip: &Clip, at: P) -> BTreeSet<u64> {
    paste_with(prj, page_i, clip, at, true, PasteTags::New.into()).items
}

#[allow(clippy::too_many_lines)]
fn paste_with(prj: &mut Project, page_i: usize, clip: &Clip, at: P, moved: bool, rule: PasteRule) -> Pasted {
    // A moved device is no copy: its main function may be among what stays.
    let own = if moved { std::borrow::Cow::Borrowed(clip) } else { with_main_functions(prj, clip) };
    let clip = &*own;
    // An older clip or macro holds the order of its strips and plugs by designation, or the older keys of imported symbols.
    let upgraded;
    let clip = if clip.has_legacy_order() || clip.has_old_dxf_keys() {
        let mut c = clip.clone();
        c.repair_dxf_keys(prj);
        c.upgrade_terminal_order(prj);
        upgraded = c;
        &upgraded
    } else {
        clip
    };
    let source = clip.structure();
    let target = crate::structure::Dt::of_page(&prj.pages[page_i]);
    // The pages of a macro can have cables without a symbol ([`paste_pages`]).
    if !clip.bounds().is_valid() && (clip.anchor.is_none() || clip.cables.is_empty()) {
        return Pasted::default();
    }
    let library_keys = paste_symbol_definitions(prj,clip);
    for part in &clip.parts {
        if !prj.parts.iter().any(|p| p.number == part.number) {
            let mut part = part.clone();
            // The symbols of the clip are those the part was placed with; its copies of them only go along.
            let (placed, brought) = std::mem::take(&mut part.symbols).into_iter().partition(|e| openecraft_parts::symbol_copies::key(e).is_some_and(|k| library_keys.contains_key(k)));
            part.symbols = brought;
            let _ = crate::model::part_symbols::take_symbols(prj, &mut part, None);
            part.symbols.extend::<Vec<_>>(placed);
            crate::model::part_symbols::rename_symbols(&mut part, |k| library_keys.get(k).cloned());
            prj.parts.push(part);
        }
    }
    let d = paste_offset(clip, at);
    let numbering = prj.numbering.clone();
    let mut existing: BTreeSet<String> = prj.all_tags().into_iter().chain(prj.unplaced_tags().map(String::from))
        .chain(prj.cables.iter().map(|c|c.tag.clone())).chain(prj.harnesses.iter().map(|h|h.tag.clone())).collect();
    for tag in cut_devices(prj,clip,&source,&target) {
        // The main function comes back to its device: the one that took its role is auxiliary again.
        for s in prj.pages.iter_mut().filter(|p| p.symbols.iter().any(|s| s.tag == tag)).flat_map(|p| &mut p.symbols).filter(|s| s.tag == tag && clip.left_auxiliary.contains(&s.id)) {
            s.auxiliary = true;
        }
        existing.remove(&tag);
    }
    let mut reserved:BTreeSet<_>=clip.symbols.iter().map(|s|s.tag.as_str()).chain(clip.devices.keys().map(String::as_str))
        .chain(clip.cables.iter().map(|c|c.tag.as_str()))
        .filter(|tag|!tag.is_empty()).map(|tag|target.complete(&source.relative(tag))).collect();
    let mut rename: HashMap<String, String> = HashMap::new();
    let cable_tags=paste_cables(prj,clip,&source,&target,&existing,&mut reserved,&mut rename);
    // Boxes continuing a device that is not copied with them stay on it, with their points.
    let own_device = |s: &&SymbolInst| s.box_role.is_device() && prj.symbol(&s.sym).is_some_and(|d| matches!(s.func(&d), Func::Main { .. }));
    let copied: BTreeSet<&str> = clip.symbols.iter().filter(own_device).map(|s| s.tag.as_str()).collect();
    let continuing: BTreeSet<String> = clip.symbols.iter().filter(|s| !s.box_role.is_device() && !copied.contains(s.tag.as_str())).map(|s| target.complete(&source.relative(&s.tag))).collect();
    let own_function = |s: &&SymbolInst| !s.is_shield_point() && prj.symbol(&s.sym).is_some_and(|d| matches!(s.func(&d), Func::Main { .. } | Func::Aux(_) | Func::Auxiliary | Func::Connection | Func::Splice));
    let placed_tag = |s: &SymbolInst| target.complete(&source.relative(&s.tag));
    let numbered: BTreeSet<String> = clip.symbols.iter().filter(own_function).map(placed_tag).filter(|t| !moved && existing.contains(t) && !continuing.contains(t)).collect();
    let devices: BTreeSet<String> = clip.symbols.iter().filter(|s| !s.tag.is_empty() && !s.is_shield_point()).map(placed_tag).filter(|t| !continuing.contains(t)).collect();
    // The devices of the groups the project does not number keep their tags, in the box they are in.
    let kept = if rule.by_group { not_numbered(prj, clip, &source, &target) } else { BTreeSet::new() };
    if rule.tags == PasteTags::New {
        renumber_nested(prj, &devices, |t| numbered.contains(t) && !kept.contains(t), &existing, &mut reserved, &mut rename);
    }
    // The new ids by the ids of the clip (those of a clip from elsewhere may repeat).
    let mut new_ids: Vec<(u64, u64)> = Vec::new();
    // Structure boxes first: the symbols take the structure of the place they land.
    paste_structure_boxes(prj, page_i, clip, d, &mut new_ids);
    let joins = joined_plugs(prj, clip, &source, &target);
    // The devices that have a main function: with their tags kept, a pasted one joins them as an auxiliary one.
    let tags_of = |tag: &str| if kept.contains(tag) { PasteTags::Keep } else { rule.tags };
    let mut led: BTreeSet<String> = match rule.tags {
        PasteTags::New | PasteTags::Later if kept.is_empty() => BTreeSet::new(),
        _ => prj.pages.iter().flat_map(|p| &p.symbols).filter(|s| !s.auxiliary && crate::placements::draws_main(prj, s)).map(|s| s.tag.clone()).collect(),
    };
    // Whether a pasted device gets a tag of its own: where the target has its tag, or always when it is numbered later.
    let own_tag = |tag: &String, there: &BTreeSet<String>, given: &BTreeSet<String>| match tags_of(tag) {
        PasteTags::New => there.contains(tag),
        PasteTags::Keep => false,
        PasteTags::Later => !tag.is_empty() && !given.contains(tag),
    };
    // The tags given to be numbered later: the further functions of their devices have them already.
    let mut given: BTreeSet<String> = BTreeSet::new();
    let mut symbols_out = Vec::new();
    let mut terminal_numbers = PastedTerminals::default();
    // A plug is there with a placed pin or with a definition.
    let placed: BTreeSet<String> = prj.all_tags().into_iter().chain(prj.plugs.iter().filter(|(_, d)| d.definition.is_some()).map(|(t, _)| t.clone())).collect();
    // Tags and designations the clip's terminals, pins and PLC points got.
    let mut pasted = Relabeled::default();
    for s in &clip.symbols {
        let clip_tag = s.tag.clone();
        let mut s = s.clone();
        if let Some(key) = library_keys.get(s.library_key()) {
            s.sym = crate::symlib::inputs::placed_as(key, &s.sym);
        }
        let old = s.id;
        s.id = prj.new_id();
        s.pos = s.pos + d;
        if let Some(cable)=s.values.get_mut("function.cable") {
            *cable=cable_tags.get(cable).cloned().unwrap_or_default();
        }
        if !s.tag.is_empty() {
            s.set_tag(target.complete(&source.relative(&s.tag)));
            if let Some(tag)=rename.get(&s.tag) {s.set_tag(tag.clone());}
        }
        if s.is_shield_point() { paste_shield(prj, clip, &clip_tag, &mut s); }
        if let Some(def) = prj.symbol(&s.sym) {
            let tags = tags_of(&s.tag);
            if tags == PasteTags::Keep && !s.tag.is_empty() && !s.is_placement() && s.box_role.is_device() && matches!(def.func, Func::Main { .. }) && !led.insert(s.tag.clone()) {
                s.auxiliary = true;
            }
            match s.func(&def) {
                Func::Main { .. } | Func::Aux(_) | Func::Auxiliary | Func::Connection | Func::Splice if !moved && !s.is_shield_point() && own_tag(&s.tag, &existing, &given) && !continuing.contains(&s.tag) => {
                    if let Some(n) = rename.get(&s.tag) {
                        s.set_tag(n.clone());
                    } else if tags == PasteTags::Later {
                        let n = open_tag(&s.tag, def.letter, &existing, &mut reserved);
                        given.insert(n.clone());
                        rename.insert(s.tag.clone(), n.clone());
                        s.set_tag(n);
                    } else {
                        // The copy keeps the letters of its tag (`-Q1` → `-Q2`).
                        let n = new_tag(prj, &s.tag, def.letter, &mut reserved);
                        // Reserve the tag by temporarily recording it.
                        rename.insert(s.tag.clone(), n.clone());
                        s.set_tag(n);
                    }
                }
                Func::Terminal if !moved && s.label.chars().all(|c| c.is_ascii_digit()) => {
                    s.label = terminal_numbers.number(prj, &s);
                }
                Func::Plug(kind) if !moved => {
                    // A plug is one device: a plug the target has already gets a new tag.
                    if own_tag(&s.tag, &placed, &given) && (tags == PasteTags::Later || !joins.contains(&s.tag)) && !continuing.contains(&s.tag) && !rename.contains_key(&s.tag) {
                        let n = if tags == PasteTags::Later { open_tag(&s.tag, def.letter, &existing, &mut reserved) } else { new_tag(prj, &s.tag, def.letter, &mut reserved) };
                        given.insert(n.clone());
                        rename.insert(s.tag.clone(), n.clone());
                        s.set_tag(n);
                    }
                    // The pins of a definition keep their designations: it comes with them, or they fill it.
                    if clip.plugs.get(&clip_tag).is_none_or(|d| d.definition.is_none()) && !joins.contains(&s.tag) && s.label.chars().all(|c| c.is_ascii_digit()) {
                        s.label = next_plug_pin(prj, &s.tag, kind);
                    }
                }
                // Points on a card the target has already take its next free addresses; kept, only where theirs is taken.
                Func::Plc if !moved && existing.contains(&s.tag) && def.plc_channel.is_none() && def.plc_channels.is_empty()
                    && (tags != PasteTags::Keep || prj.pages.iter().flat_map(|p| &p.symbols).any(|x| x.tag == s.tag && x.label == s.label))
                    && (crate::plc_hw::parse_address(&s.label).is_some() || plc_hw::parse_word_address(&s.label).is_some()) => {
                    s.label = next_plc_address(prj, &def, &s.tag);
                }
                _ => {}
            }
            if matches!(s.func(&def), Func::Terminal | Func::Plug(_) | Func::Plc) && !clip_tag.is_empty() {
                pasted.tags.entry(clip_tag.clone()).or_insert_with(|| s.tag.clone());
            }
        }
        new_ids.push((old, s.id));
        // Push immediately so the next `next_tag` / numbering sees it.
        prj.pages[page_i].symbols.push(s.clone());
        symbols_out.push(s.id);
    }
    link_pasted(prj, page_i, &new_ids, &symbols_out);
    if !moved {
        crate::references::join_order(prj, &symbols_out.iter().copied().collect());
    }
    let copied = |old: u64| new_ids.iter().rev().find(|(from, _)| *from == old).map(|(_, to)| *to);
    crate::model::terminal_blocks::remap(prj.pages[page_i].symbols.iter_mut().filter(|s| symbols_out.contains(&s.id)), copied);
    // A clip cut from this project: the harness wires of its symbols go with them (the symbols they name are gone).
    if prj.harnesses.iter().any(|h| !h.wires.is_empty()) {
        let present: BTreeSet<u64> = prj.pages.iter().flat_map(|p| &p.symbols).map(|s| s.id).collect();
        prj.harnesses.iter_mut().for_each(|h| h.remap_wires(|id| Some(if present.contains(&id) { id } else { copied(id).unwrap_or(id) })));
    }
    paste_devices(prj,clip,&source,&target,&rename);
    let mapped=|tag:&str| {let full=target.complete(&source.relative(tag));rename.get(&full).cloned().unwrap_or(full)};
    paste_strip_plug_and_plc_data(prj, clip, &pasted, mapped, &existing, &new_ids);
    into_structure_boxes(prj, page_i, &symbols_out);
    paste_drawing_items(prj, page_i, clip, d, &cable_tags, &mut new_ids);
    prj.drop_unused_tags(numbering);
    prj.sync_device_ids();
    let mut renamed: Vec<(String, String)> = rename.into_iter().filter(|(from, to)| from != to).collect();
    renamed.sort();
    Pasted { items: new_ids.iter().map(|(_, id)| *id).collect(), ids: new_ids.into_iter().collect(), renamed }
}

/// Pastes the structure boxes and regions of the clip, moved by `d`.
fn paste_structure_boxes(prj: &mut Project, page_i: usize, clip: &Clip, d: P, new_ids: &mut Vec<(u64, u64)>) {
    for x in &clip.structure_boxes {
        let mut x = x.clone();
        let old = x.id;
        x.id = prj.new_id();
        x.a = x.a + d;
        x.b = x.b + d;
        new_ids.push((old, x.id));
        prj.pages[page_i].structure_boxes.push(x);
    }
    for x in &clip.regions {
        let mut x = x.clone();
        let old = x.id;
        x.id = prj.new_id();
        x.polygon.iter_mut().for_each(|q| *q = *q + d);
        new_ids.push((old, x.id));
        prj.pages[page_i].regions.push(x);
    }
}

/// Pastes the drawings `clips` where they are, each on a page of its own: the empty ones without a structure from
/// `first` on, which take that of their drawing. What is drawn on several of them (a device and its contacts, a strip, a
/// plug, a cable) stays one: it gets one new tag if the project has its tag already. The project data of all of them is in
/// the first drawing, and their tags are complete, also in a structure box.
pub(crate) fn paste_pages(prj: &mut Project, first: usize, clips: &[Clip]) {
    let Some(data) = clips.first() else { return };
    // The symbols as one clip without a structure, which leaves the complete tags as they are.
    let all = Clip {
        anchor: Some(P::default()),
        assignment: String::new(),
        function: String::new(),
        installation: String::new(),
        location: String::new(),
        other: String::new(),
        product: String::new(),
        symbols: clips.iter().flat_map(|c| &c.symbols).cloned().collect(),
        wires: Vec::new(),
        texts: Vec::new(),
        shapes: Vec::new(),
        dimensions: Vec::new(),
        images: Vec::new(),
        conn_defs: Vec::new(),
        cable_defs: Vec::new(),
        junctions: Vec::new(),
        structure_boxes: Vec::new(),
        regions: Vec::new(),
        ..data.clone()
    };
    let renamed: HashMap<String, String> = paste_mapped(prj, first, &all, P::default()).renamed.into_iter().collect();
    let none = crate::structure::Dt::default();
    let cable_tags: HashMap<String, String> = all.cables.iter().filter(|c| !c.tag.is_empty()).map(|c| {
        let tag = none.complete(&c.tag);
        (c.tag.clone(), renamed.get(&tag).cloned().unwrap_or(tag))
    }).collect();
    // A paste adds the symbols in the order of the clip.
    let mut symbols = std::mem::take(&mut prj.pages[first].symbols).into_iter();
    for (page_i, clip) in (first..).zip(clips) {
        let page = &mut prj.pages[page_i];
        clip.structure().apply_to(page);
        page.symbols = symbols.by_ref().take(clip.symbols.len()).collect();
        let mut new_ids = Vec::new();
        paste_structure_boxes(prj, page_i, clip, P::default(), &mut new_ids);
        paste_drawing_items(prj, page_i, clip, P::default(), &cable_tags, &mut new_ids);
    }
    prj.sync_device_ids();
}

/// The tags of the clip, as they are in the target, of devices in a group the project does not number. The main function
/// says the group of a device, else its first function, so that a contact stays with its device. Splices are not among
/// them: with a tag that is taken the copy would join the one there.
fn not_numbered(prj: &Project, clip: &Clip, source: &crate::structure::Dt, target: &crate::structure::Dt) -> BTreeSet<String> {
    let off = &prj.device_tags.not_numbered;
    if off.is_empty() {
        return BTreeSet::new();
    }
    let mut groups: BTreeMap<&str, (bool, DeviceGroup)> = BTreeMap::new();
    for s in clip.symbols.iter().filter(|s| !s.tag.is_empty()) {
        let Some(def) = prj.symbol(&s.sym) else { continue };
        let func = s.func(&def);
        if func == Func::Splice {
            continue;
        }
        let main = matches!(func, Func::Main { .. });
        let found = groups.entry(&s.tag).or_insert((main, DeviceGroup::of(&def)));
        if main && !found.0 {
            *found = (true, DeviceGroup::of(&def));
        }
    }
    groups.into_iter().filter(|(_, (_, g))| off.contains(g)).map(|(tag, _)| target.complete(&source.relative(tag))).collect()
}

/// The further placements among the pasted symbols belong to the pasted function, whose device tag they take; without
/// one (a clip from elsewhere) they are functions of their own.
fn link_pasted(prj: &mut Project, page_i: usize, new_ids: &[(u64, u64)], pasted: &[u64]) {
    let placements: Vec<(u64, u64)> = prj.pages[page_i].symbols.iter().filter(|s| s.is_placement() && pasted.contains(&s.id)).map(|s| (s.id, s.function)).collect();
    for (id, old) in placements {
        let function = new_ids.iter().rev().find(|(from, _)| *from == old).map_or(0, |(_, to)| *to);
        let tag = prj.pages[page_i].symbols.iter().find(|s| s.id == function).map(|f| f.tag.clone());
        if let Some(s) = prj.pages[page_i].symbols.iter_mut().find(|s| s.id == id) {
            s.function = function;
            if let Some(tag) = tag {
                s.set_tag(tag);
            }
        }
    }
}

/// Pastes the wires, texts, graphics and connection and cable definitions of the clip,
/// moved by `d`, with the cable tags they got.
fn paste_drawing_items(prj: &mut Project, page_i: usize, clip: &Clip, d: P, cable_tags: &HashMap<String, String>, new_ids: &mut Vec<(u64, u64)>) {
    for l in &clip.layers {
        if !prj.layers.iter().any(|o| o.name == l.name) {
            prj.layers.push(l.clone());
        }
    }
    for w in &clip.wires {
        let mut w = w.clone();
        let old = w.id;
        w.id = prj.new_id();
        w.a = w.a + d;
        w.b = w.b + d;
        w.clear_legacy_number();
        if let Some(tag)=cable_tags.get(&w.cable) {w.set_cable(tag.clone());}
        else {w.set_cable("");w.core.clear();}
        new_ids.push((old, w.id));
        prj.pages[page_i].wires.push(w);
    }
    for t in &clip.texts {
        let mut t = t.clone();
        let old = t.id;
        t.id = prj.new_id();
        t.pos = t.pos + d;
        new_ids.push((old, t.id));
        prj.pages[page_i].texts.push(t);
    }
    for s in &clip.shapes {
        let mut s = s.clone();
        let old = s.id;
        s.id = prj.new_id();
        crate::graphics::map_shape(&mut s, |q| q + d);
        new_ids.push((old, s.id));
        prj.pages[page_i].graphics_mut().shapes_mut().push(s);
    }
    for x in &clip.dimensions {
        let mut x = x.clone();
        let old = x.id;
        x.id = prj.new_id();
        x.a = x.a + d;
        x.b = x.b + d;
        new_ids.push((old, x.id));
        prj.pages[page_i].graphics_mut().dimensions_mut().push(x);
    }
    for x in &clip.images {
        let mut x = x.clone();
        let old = x.id;
        x.id = prj.new_id();
        x.a = x.a + d;
        x.b = x.b + d;
        new_ids.push((old, x.id));
        prj.pages[page_i].graphics_mut().images_mut().push(x);
    }
    // Only cable references backed by a portable definition may be retained. The numbers
    // stay behind, and the points placed for them; so do pre-planned points, which name
    // the connection points they were planned for.
    for x in clip.conn_defs.iter().filter(|x| !x.hidden && x.planned().is_none()) {
        let mut x = x.clone();
        let old = x.id;
        x.id = prj.new_id();
        x.pos = x.pos + d;
        x.number.clear();
        if let Some(tag)=cable_tags.get(&x.cable) {x.set_cable(tag.clone());}
        else {x.set_cable("");x.core.clear();}
        // Bound to its pasted line, or else to the wire it lands on.
        x.line = new_ids.iter().find(|(o, _)| *o == x.line).map_or(0, |(_, n)| *n);
        x.bind(&prj.pages[page_i].wires);
        // The wiring order names the copies of its connection points.
        x.order = x.order.iter().filter_map(|k| new_ids.iter().find(|(o, _)| *o == k.0).map(|(_, n)| crate::model::connection::PinKey(*n, k.1))).collect();
        new_ids.push((old, x.id));
        prj.pages[page_i].conn_defs.push(x);
    }
    for x in &clip.cable_defs {
        let mut x = x.clone();
        let old = x.id;
        x.id = prj.new_id();
        x.a = x.a + d;
        x.b = x.b + d;
        x.set_cable(cable_tags.get(&x.cable).cloned().unwrap_or_default());
        new_ids.push((old, x.id));
        prj.pages[page_i].cable_defs.push(x);
    }
    for x in &clip.junctions {
        let mut x = x.clone();
        let old = x.id;
        x.id = prj.new_id();
        x.pos = x.pos + d;
        new_ids.push((old, x.id));
        prj.pages[page_i].junctions.push(x);
    }
}

/// Pasted devices whose main function lies in a structure box or region take the aspects
/// it sets in place of the page's (a used tag gets the next free number there).
fn into_structure_boxes(prj: &mut Project, page_i: usize, pasted: &[u64]) {
    let page = &prj.pages[page_i];
    if !crate::structure::has_givers(page) {
        return;
    }
    let (here, symbols) = (crate::structure::Dt::of_page(page), prj.symbol_table());
    let mut moves = Vec::new();
    for s in page.symbols.iter().filter(|s| pasted.contains(&s.id) && !s.tag.is_empty()) {
        let Some(def) = symbols.get(&s.sym).filter(|d| matches!(s.func(d), Func::Main { .. })) else { continue };
        let (mut dt, at) = (crate::structure::Dt::parse(&s.tag), crate::structure::Here::at(page, s.pos));
        for a in crate::structure::Aspect::ALL {
            if let Some((_, given)) = at.giver_of(a).filter(|_| dt.get(a) == here.get(a)) {
                *dt.get_mut(a) = given.to_string();
            }
        }
        if dt.tag() != s.tag && !moves.iter().any(|(from, _, _): &(String, _, _)| *from == s.tag) {
            let letter = crate::structure::letters_of(&dt.name).unwrap_or_else(|| def.letter.to_string());
            moves.push((s.tag.clone(), dt, letter));
        }
    }
    for (from, dt, letter) in moves {
        let mut to = dt.tag();
        if crate::structure::device_tags(prj).contains(&to) {
            to = prj.allocate_tag(&dt.structure(), &letter);
        }
        rename_device(prj, &from, &to);
    }
}

/// A device tag starts with its prefix (`-K1`, or with its structure `=A1+CAB1-K1`)
/// and holds no blanks, list separators, `:` (which separates the pin of a connection point,
/// [`crate::model::device_ref::point_tag`]) or reserved characters ([`crate::structure::RESERVED`]);
/// the message says what is wrong.
pub fn check_tag(tag: &str) -> Result<(), String> {
    if tag.trim().is_empty() {
        return Err(openecraft_i18n::tr("A device tag must not be empty").to_string());
    }
    if !tag.starts_with(['-', '=', '+', '#']) {
        return Err(openecraft_i18n::tr_fmt!("Device tag {} must start with -, =, + or #", tag));
    }
    if tag.chars().any(|c| c.is_whitespace() || c.is_control() || matches!(c, ';' | '|' | ',' | ':')) {
        return Err(openecraft_i18n::tr_fmt!("Device tag {} must not contain blanks or the separators ; | , :", tag));
    }
    if let Some(c) = crate::structure::reserved_in(tag) {
        return Err(openecraft_i18n::tr_fmt!("Device tag {} must not contain the reserved character {}", tag, c));
    }
    Ok(())
}

/// [`check_tag`] that also refuses the characters of the project's notation
/// ([`crate::structure::notation::Notation::reserved_in`]).
pub fn check_tag_in(n: &crate::structure::notation::Notation, tag: &str) -> Result<(), String> {
    check_tag(tag)?;
    match n.reserved_in(tag) {
        Some(c) => Err(openecraft_i18n::tr_fmt!("Device tag {} must not contain the reserved character {}", tag, c)),
        None => Ok(()),
    }
}

/// A legacy imported prefix may contain spaces; renaming keeps it unchanged.
pub fn check_renamed_tag(old:&str,new:&str)->Result<(),String> {
    let result=check_tag(new);
    if result.is_ok() {return result}
    if let (Some(before),Some(after))=(old.rfind('-'),new.rfind('-')) {
        let prefix=&new[..after];
        if !prefix.is_empty() && prefix==&old[..before] && prefix.starts_with(['=','+','-','#'])
            && !prefix.chars().any(|c|c.is_control() || matches!(c,';'|'|'|',')) && check_tag(&new[after..]).is_ok() {return Ok(())}
    }
    result
}

/// Renames a device everywhere (all functions with that tag, device, strip, plug and
/// PLC card data, panel layout, harnesses, fluid device groups and links).
/// Why device `old` cannot be renamed to `new` (None: it can): an invalid or used tag,
/// or a function on a released page, which must stay as it is.
pub fn rename_problem(prj: &Project, old: &str, new: &str) -> Option<String> {
    match rename_checked(prj, old, new) {
        Err(Problem::Text(text)) => Some(text),
        Err(Problem::Released(released)) => Some(released.message()),
        Ok(()) => None,
    }
}

/// Why a rename cannot be done: a text, or locked pages it would change.
enum Problem {
    Text(String),
    Released(Refusal),
}

fn rename_checked(prj: &Project, old: &str, new: &str) -> Result<(), Problem> {
    if let Some(id) = sole_cable_id(prj, old) {
        return cable_checked(prj, id, new);
    }
    if new == old {
        return Ok(());
    }
    check_renamed_tag(old, new).map_err(Problem::Text)?;
    if prj.all_tags().iter().any(|t| t == new) || prj.unplaced_tags().any(|t| t == new) {
        return Err(Problem::Text(tr_fmt!("Device {} already exists", new)));
    }
    let released = rename_released(prj, old);
    if released.is_empty() { Ok(()) } else { Err(Problem::Released(released)) }
}

/// The locked pages renaming device `old` would change.
pub fn rename_released(prj: &Project, old: &str) -> Refusal {
    Refusal::of(prj, prj.pages.iter().filter(|pg| pg.symbols.iter().any(|s| s.tag == old && !s.values.get("function.cable").is_some_and(|value| value == old))).map(|pg| pg.id))
}

/// [`rename_problem`] with the locked pages apart: the problem that stays whatever the revision (a text), or the
/// locked pages the rename would change (empty: none), which the next revision can unlock.
pub fn rename_problem_split(prj: &Project, old: &str, new: &str) -> (Option<String>, Refusal) {
    match rename_checked(prj, old, new) {
        Err(Problem::Text(text)) => (Some(text), Refusal::default()),
        Err(Problem::Released(released)) => (None, released),
        Ok(()) => (None, Refusal::default()),
    }
}

/// [`rename_problem_split`] of the cable `id`.
pub fn cable_rename_problem_split(prj: &Project, id: u64, new: &str) -> (Option<String>, Refusal) {
    match cable_checked(prj, id, new) {
        Err(Problem::Text(text)) => (Some(text), Refusal::default()),
        Err(Problem::Released(released)) => (None, released),
        Ok(()) => (None, Refusal::default()),
    }
}

/// [`rename_problem`] for a command: locked pages keep their list for the next revision ([`crate::model::released::take`]).
pub fn rename_problem_typed(prj: &Project, old: &str, new: &str) -> Option<String> {
    match rename_checked(prj, old, new) {
        Err(Problem::Text(text)) => Some(text),
        Err(Problem::Released(released)) => Some(released.refuse()),
        Ok(()) => None,
    }
}

pub fn rename_device(prj: &mut Project, old: &str, new: &str) {
    if old == new || old.is_empty() {
        return;
    }
    // The hidden id stays with the device.
    let moved = prj.names.remove(old);
    if let Some(id) = moved {
        prj.names.entry(new.to_string()).or_insert(id);
    }
    if let Some(id)=sole_cable_id(prj,old) {
        prj.cables.iter_mut().find(|cable|cable.id==id).unwrap().tag=new.into();
        rename_cable(prj,old,new);
        return;
    }
    // Every field that names a device (`structure::tag_fields`); a request record that
    // named it gets a new revision, so that shared projects take it over.
    let named: Vec<bool> = prj.review.requests.iter().map(|r| r.devices.iter().any(|t| t == old)).collect();
    crate::structure::tag_fields::visit(prj, &mut crate::structure::tag_fields::renamer(old, new));
    for (r, named) in prj.review.requests.iter_mut().zip(named) {
        r.rev += u64::from(named);
    }
    // Only a connection with an end at the new tag changed; the others keep their stored order.
    prj.harnesses
        .iter_mut()
        .flat_map(|h| h.connections.iter_mut())
        .filter(|c| c.iter().any(|e| crate::model::device_ref::point_tag(e) == new))
        .for_each(crate::harness::sort_ends);
    // Every symbol of the device shows the text of its renamed row, with no text edit; a tag
    // renamed to one that exists joins that device (a merge), and a symbol set by text is bound.
    prj.refresh_device_tags();
    prj.bind_devices();
}

/// Deletes a page; released pages and the last page stay.
pub fn delete_page(prj: &mut Project, page: usize) -> Result<Page, &'static str> {
    if prj.pages[page].locked {
        return Err(tr_const!("Released pages cannot be deleted"));
    }
    if prj.pages.len() == 1 {
        return Err(tr_const!("The last page cannot be deleted"));
    }
    Ok(prj.pages.remove(page))
}

/// Renames the enclosure or room `ei` with what refers to it by its name: its copper bars and
/// manufacturing jobs, the rooms of installation plan pages and its place in the plant layout
/// (unless a device has that tag). Refused when a released page names it.
pub fn rename_enclosure(prj: &mut Project, ei: usize, name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(tr("An enclosure needs a name").to_string());
    }
    let layout = &prj.layout;
    if layout.enclosures.iter().enumerate().any(|(i, e)| i != ei && e.name == name) || layout.buildings.iter().any(|b| b.name == name) {
        return Err(tr_fmt!("{} exists already", name));
    }
    let old = layout.enclosures[ei].name.clone();
    if old == name {
        return Ok(());
    }
    if old.is_empty() || layout.enclosures.iter().enumerate().any(|(i, e)| i != ei && e.name == old) {
        prj.layout.enclosures[ei].name = name.into();
        return Ok(());
    }
    let shown: Vec<usize> = (0..prj.pages.len()).filter(|&i| prj.pages[i].plan.rooms.contains(&old)).collect();
    let refusal = crate::model::released::Refusal::of(prj, shown.into_iter().map(|i| prj.pages[i].id));
    if !refusal.is_empty() {
        return Err(refusal.refuse());
    }
    prj.layout.enclosures[ei].name = name.into();
    let made = &mut prj.layout.manufacturing;
    let named = made.bars.iter_mut().map(|b| &mut b.enclosure).chain(made.jobs.iter_mut().map(|j| &mut j.enclosure));
    named.filter(|n| **n == old).for_each(|n| *n = name.into());
    for room in prj.whole_pages_mut_if(|page| page.plan.rooms.contains(&old)).flat_map(|page| &mut page.plan.rooms) {
        if *room == old {
            *room = name.into();
        }
    }
    if !crate::structure::device_tags(prj).contains(&old) {
        use crate::structure::tag_fields::{visit, Kind};
        visit(prj, &mut |kind, text| {
            if matches!(kind, Kind::Place) && *text == old {
                *text = name.into();
            }
        });
    }
    Ok(())
}

/// Adds a cable with the next free tag (`W`, or the code of cables in the project's
/// letter codes) in `structure`. Returns its tag.
pub fn add_cable(prj: &mut Project, structure: &str) -> String {
    let letter = crate::letter_codes::letter_for(prj, Some("cable"), "W");
    let tag = prj.allocate_tag(structure, &letter);
    let id = prj.new_id();
    prj.cables.push(Cable { id, tag: tag.clone(), cores: "BN BK GY GNYE".into(), cross_section: "1.5 mm²".into(), ..Default::default() });
    tag
}

/// Adds a cable with the tag `tag`, which the caller has checked ([`new_cable_problem`]).
pub fn add_cable_as(prj: &mut Project, tag: &str) {
    let id = prj.new_id();
    prj.cables.push(Cable { id, tag: tag.into(), cores: "BN BK GY GNYE".into(), cross_section: "1.5 mm²".into(), ..Default::default() });
}

/// Why a new cable cannot get the tag `tag` (None: it can): an invalid tag, or one of
/// a cable or device that exists.
pub fn new_cable_problem(prj: &Project, tag: &str) -> Option<String> {
    if let Err(problem) = check_tag(tag) {
        return Some(problem);
    }
    if prj.cable(tag).is_some() {
        return Some(tr_fmt!("Cable {} already exists", tag));
    }
    prj.all_tags().iter().any(|t| t == tag).then(|| tr_fmt!("Device {} already exists", tag))
}

/// Why a new terminal strip cannot get the tag `tag` (None: it can): an invalid tag, or
/// one of a device, strip, cable or harness that exists.
pub fn new_strip_problem(prj: &Project, tag: &str) -> Option<String> {
    let tag = tag.trim();
    if let Err(problem) = check_tag(tag) {
        return Some(problem);
    }
    let used = crate::structure::device_tags(prj).contains(tag) || prj.unplaced_tags().any(|t| t == tag);
    used.then(|| tr_fmt!("Device {} already exists", tag))
}

/// The tag the next new terminal strip is offered: the letters of the project's scheme.
pub fn next_strip_tag(prj: &Project) -> String {
    prj.next_tag("", &crate::letter_codes::letter_for(prj, Some("terminal"), "X"))
}

/// A new terminal strip without terminals; spare terminals are added to it and
/// terminals placed with its tag. Returns the tag.
pub fn add_strip(prj: &mut Project, tag: &str) -> Result<String, String> {
    if let Some(problem) = new_strip_problem(prj, tag) {
        return Err(problem);
    }
    let tag = tag.trim().to_string();
    prj.strips.entry(tag.clone()).or_default();
    Ok(tag)
}

/// Moves cable references after renaming the inventory entry.
pub fn rename_cable(prj: &mut Project, old: &str, new: &str) {
    if old.is_empty() || old==new {return}
    rename_cables(prj,&HashMap::from([(old,new)]));
}

/// [`rename_cable`] for several cables in one pass over the project: the new tag by the old one. Tags can change places.
fn rename_cables(prj: &mut Project, tags: &HashMap<&str,&str>) {
    let shared=ordinary_device_tags(prj,tags);
    let owners:HashMap<&str,&str>=tags.iter().filter(|(old,_)|!shared.contains(*old)).map(|(old,new)|(*old,*new)).collect();
    edit_material_owner_references(prj,&owners);
    edit_cable_references(prj,tags);
    for c in &mut prj.plc.connections {
        if let Some(new)=tags.get(c.cable.as_str()) {c.cable.set(*new);}
    }
    prj.field.rename_cables(tags);
    use crate::structure::tag_fields::{visit, Kind};
    visit(prj, &mut |kind, key| if let Some(new) = tags.get(key.as_str()).filter(|_| kind == Kind::Route) { *key = new.to_string() });
    // Every holder that showed the old tag shows the new one now, unbound: one walk binds them (and
    // one set by text in the same step) to the cable of their text, the renamed row.
    prj.bind_devices();
}

/// Commits a complete cable tag edit; invalid drafts leave the project unchanged.
pub fn rename_project_cable(prj:&mut Project,id:u64,new:&str)->Result<bool,String> {
    let index=prj.cables.iter().position(|cable|cable.id==id).ok_or_else(||tr_fmt!("No cable {}",id))?;
    let old=prj.cables[index].tag.clone();let new=new.trim();
    if old==new {return Ok(false)}
    match cable_checked(prj,id,new) {
        Err(Problem::Text(text))=>return Err(text),
        Err(Problem::Released(released))=>return Err(released.refuse()),
        Ok(())=>{}
    }
    retag_cables(prj,&[(id,old,new.into())]);
    Ok(true)
}

/// Gives cables (id, old, new tag) their new tags with everything that names them; the caller checks the tags.
pub(crate) fn retag_cables(prj:&mut Project,renames:&[(u64,String,String)]) {
    let new:HashMap<u64,&String>=renames.iter().map(|(id,_,new)|(*id,new)).collect();
    for cable in &mut prj.cables {
        if let Some(new)=new.get(&cable.id) {cable.tag=new.to_string();}
    }
    let tags:HashMap<&str,&str>=renames.iter().filter(|(_,old,new)|!old.is_empty() && old!=new).map(|(_,old,new)|(old.as_str(),new.as_str())).collect();
    // A cable tag is a device tag: its hidden id moves with it, as in `rename_device`, unless
    // an ordinary device holds the tag too: the id is that device's then.
    let shared=ordinary_device_tags(prj,&tags);
    let moved:Vec<(&str,_)>=tags.iter().filter(|(old,_)|!shared.contains(*old)).filter_map(|(old,new)|Some((*new,prj.names.remove(*old)?))).collect();
    for (new,i) in moved {prj.names.entry(new.to_string()).or_insert(i);}
    rename_cables(prj,&tags);
}

/// Why a complete cable rename cannot be committed.
pub fn cable_rename_problem(prj:&Project,id:u64,new:&str)->Option<String> {
    match cable_checked(prj,id,new) {
        Err(Problem::Text(text))=>Some(text),
        Err(Problem::Released(released))=>Some(released.message()),
        Ok(())=>None,
    }
}

fn cable_checked(prj:&Project,id:u64,new:&str)->Result<(),Problem> {
    let Some(cable)=prj.cables.iter().find(|cable|cable.id==id) else {return Err(Problem::Text(tr_fmt!("No cable {}",id)))};
    let old=&cable.tag;let new=new.trim();
    if old==new {return Ok(())}
    check_renamed_tag(old,new).map_err(Problem::Text)?;
    if prj.cable(new).is_some() {return Err(Problem::Text(tr_fmt!("Cable {} already exists",new)))}
    let released=cable_released(prj,id);
    if released.is_empty() {Ok(())} else {Err(Problem::Released(released))}
}

/// The locked pages renaming the cable `id` would change.
pub fn cable_released(prj:&Project,id:u64)->Refusal {
    let Some(old)=prj.cables.iter().find(|cable|cable.id==id).map(|cable|&cable.tag) else {return Refusal::default()};
    Refusal::of(prj,prj.pages.iter().filter(|page|
        page.wires.iter().any(|wire|&wire.cable==old) || page.conn_defs.iter().any(|point|&point.cable==old) ||
        page.cable_defs.iter().any(|line|&line.cable==old) ||
        page.symbols.iter().any(|symbol|symbol.values.get("function.cable")==Some(old))).map(|page|page.id))
}

/// The tags of the cables that belong to released pages: shown on one, or with a core whose connection ends on one.
pub fn released_cables(prj:&Project)->BTreeSet<String> {
    let locked=||prj.pages.iter().filter(|page|page.locked);
    let symbols:HashSet<u64>=locked().flat_map(|page|page.symbols.iter().map(|s|s.id)).collect();
    let ends=|c:&&Cable|c.core_rows.iter().filter_map(|r|r.connection).any(|key|key.ends().iter().any(|(s,_)|symbols.contains(s)));
    let mut out:BTreeSet<&str>=prj.cables.iter().filter(ends).map(|c|c.tag.as_str()).collect();
    for page in locked() {
        out.extend(page.wires.iter().map(|w|w.cable.as_str()).chain(page.cable_defs.iter().map(|d|d.cable.as_str())));
        out.extend(page.conn_defs.iter().map(|d|d.cable.as_str()).chain(page.symbols.iter().map(|s|prj.function_of(s).values.cable())));
    }
    out.remove("");
    out.into_iter().map(String::from).collect()
}

/// The tag of the symbol is that of a device, not that of the cable it stands for.
fn names_no_cable(symbol:&SymbolInst)->bool {
    symbol.values.get("function.cable")!=Some(&symbol.tag)
}

fn ordinary_device_identity(prj:&Project,tag:&str)->bool {
    let ordinary=|symbol:&SymbolInst| symbol.tag==tag && names_no_cable(symbol);
    if prj.devices.contains_key(tag) || prj.strips.contains_key(tag) || prj.plugs.contains_key(tag) || prj.plc_cards.contains_key(tag)
        || prj.pages.iter().flat_map(|page|&page.symbols).any(ordinary)
        || prj.layout.enclosures.iter().any(|enclosure|enclosure.device_tag==tag || enclosure.items.iter().any(|item|item.tag==tag)) {return true}
    prj.switched_off().flat_map(|item|item.symbols()).any(ordinary)
}

/// The tags of `tags` an ordinary device has too ([`ordinary_device_identity`]), all looked for at once.
pub(crate) fn ordinary_device_tags<'a>(prj:&Project,tags:&HashMap<&'a str,&str>)->HashSet<&'a str> {
    let mut out:HashSet<&'a str>=tags.keys().copied()
        .filter(|t|prj.devices.contains_key(*t) || prj.strips.contains_key(*t) || prj.plugs.contains_key(*t) || prj.plc_cards.contains_key(*t)).collect();
    let mut found=|tag:&str|if let Some((old,_))=tags.get_key_value(tag) {out.insert(*old);};
    let symbols=prj.pages.iter().flat_map(|page|&page.symbols).chain(prj.switched_off().flat_map(|item|item.symbols()));
    symbols.filter(|s|names_no_cable(s)).for_each(|s|found(&s.tag));
    for enclosure in &prj.layout.enclosures {
        found(&enclosure.device_tag);
        enclosure.items.iter().for_each(|item|found(&item.tag));
    }
    out
}

/// The cable whose tag `tag` is, when no device has it too: the row of the names with that tag is the cable's then.
pub fn sole_cable_id(prj:&Project,tag:&str)->Option<u64> {
    prj.cable(tag).filter(|_|!ordinary_device_identity(prj,tag)).map(|cable|cable.id)
}

fn edit_material_owner_references(prj:&mut Project,tags:&HashMap<&str,&str>) {
    if tags.is_empty() {return}
    let new=|owner:&str|tags.get(owner).copied();
    let owned: Vec<(String,&str)> = prj.devices.keys().filter_map(|tag| Some((tag.clone(),new(&prj.device_own(tag, "device.material_owner")?)?))).collect();
    for (tag,new) in owned {
        crate::properties::put(prj, &crate::properties::Object::Device(tag), "device.material_owner", new);
    }
    for enclosure in prj.layout.enclosures.iter_mut().filter(|e|new(&e.owner_device).is_some() || e.items.iter().any(|i|new(&i.owner_device).is_some())) {
        if let Some(new)=new(&enclosure.owner_device) {enclosure.set_owner_device(new);}
        for item in &mut enclosure.items {if let Some(new)=new(&item.owner_device) {item.set_owner_device(new);}}
    }
}

fn symbol_cable_id(prj:&Project,id:u64)->Option<u64> {
    let symbol=prj.pages.iter().flat_map(|page|&page.symbols).find(|symbol|symbol.id==id)?;
    symbol.is_cable_symbol().then(||symbol.values.cable()).and_then(|tag|prj.cable(tag)).map(|cable|cable.id)
}

/// Resolves a rename through the selected function, preserving shared device tags.
pub fn symbol_rename_problem(prj:&Project,id:u64,new:&str)->Option<String> {
    let Some(symbol)=prj.pages.iter().flat_map(|page|&page.symbols).find(|symbol|symbol.id==id) else {return Some(tr_fmt!("No symbol with id {}",id))};
    if let Some(tag)=symbol.is_cable_symbol().then(||symbol.values.cable()) {
        return match prj.cable(tag) {Some(cable)=>cable_rename_problem(prj,cable.id,new),None=>Some(tr_fmt!("No cable {}",tag))};
    }
    rename_problem(prj,&symbol.tag,new.trim())
}

pub fn rename_symbol_device(prj:&mut Project,id:u64,new:&str)->Result<bool,String> {
    if let Some(problem)=symbol_rename_problem(prj,id,new) {return Err(problem)}
    if let Some(cable)=symbol_cable_id(prj,id) {return rename_project_cable(prj,cable,new);}
    let old=prj.pages.iter().flat_map(|page|&page.symbols).find(|symbol|symbol.id==id).unwrap().tag.clone();
    let new=new.trim();if old==new {return Ok(false)}
    rename_device(prj,&old,new);Ok(true)
}

/// Deletes a cable; its wires lose cable and core. The connections of a cable that was a line of a harness stay in
/// the harness as single wires.
pub fn remove_cable(prj: &mut Project, index: usize) -> Cable {
    let cable = prj.cables.remove(index);
    for h in prj.harnesses.iter_mut().filter(|h| h.lines.contains(&cable.id)) {
        h.lines.retain(|l| *l != cable.id);
        for key in cable.core_rows.iter().filter_map(|r| r.connection) {
            if !h.wires.contains(&key) {
                h.wires.push(key);
            }
        }
    }
    if !ordinary_device_identity(prj,&cable.tag) {edit_material_owner_references(prj,&HashMap::from([(cable.tag.as_str(),"")]));}
    if !cable.tag.is_empty() {edit_cable_references(prj,&HashMap::from([(cable.tag.as_str(),"")]));}
    for c in prj.plc.connections.iter_mut().filter(|c| c.cable == cable.tag) {
        c.cable.set("");
    }
    prj.field.routes.retain(|route|route.cable!=cable.tag);
    prj.field.accessories.retain(|accessory|accessory.cable!=cable.tag);
    cable
}

fn edit_cable_symbol(symbol:&mut SymbolInst,tags:&HashMap<&str,&str>) {
    let Some((old,new))=symbol.values.get("function.cable").and_then(|value|tags.get_key_value(value.as_str())) else {return};
    if symbol.tag==*old {symbol.set_tag(*new);}
    symbol.values.set_cable(new);
}

fn edit_cable_wire(wire:&mut Wire,tags:&HashMap<&str,&str>) {
    if let Some(new)=tags.get(wire.cable.as_str()) {wire.set_cable(*new);if new.is_empty() {wire.core.clear();}}
}

fn edit_cable_conn(point:&mut ConnDef,tags:&HashMap<&str,&str>) {
    if let Some(new)=tags.get(point.cable.as_str()) {point.set_cable(*new);if new.is_empty() {point.core.clear();}}
}

fn edit_cable_line(line:&mut CableDef,tags:&HashMap<&str,&str>) {
    if let Some(new)=tags.get(line.cable.as_str()) {line.set_cable(*new);}
}

fn edit_cable_page(page:&mut Page,tags:&HashMap<&str,&str>) {
    for wire in &mut page.wires {edit_cable_wire(wire,tags);}
    for point in &mut page.conn_defs {edit_cable_conn(point,tags);}
    for line in &mut page.cable_defs {edit_cable_line(line,tags);}
    for symbol in &mut page.symbols {edit_cable_symbol(symbol,tags);}
}

/// Gives everything that names a cable of `tags` the tag it stands for; an empty one: none.
fn edit_cable_references(prj:&mut Project,tags:&HashMap<&str,&str>) {
    prj.pages.update(|page|edit_cable_page(page,tags));
    use crate::model::options::Item;
    prj.each_switched_off_mut(&mut |item|match item {
        Item::Page(page)=>edit_cable_page(page,tags),
        Item::Symbol(symbol)=>edit_cable_symbol(symbol,tags),
        Item::Wire(wire)=>edit_cable_wire(wire,tags),
        Item::ConnDef(point)=>edit_cable_conn(point,tags),
        Item::CableDef(line)=>edit_cable_line(line,tags),
        _=>{}
    });
}

/// Takes the catalog type, cores with their pairs, cross section and declared outer diameter.
pub fn apply_cable_part(cable: &mut Cable, part: &Part) {
    let another = cable.part != part.number;
    cable.part = part.number.clone();
    cable.cable_type = part.type_number.clone();
    if let Some(cores) = part.tech_value("Cores") {
        // Pairs typed by hand stay for a part that says nothing about them, as long as it has as many cores.
        let same = cable.core_list().len() == cores.split_whitespace().count();
        cable.cores = cores.to_string();
        match part.tech_value("Core pairs") {
            Some(pairs) => cable.set_pairs(pairs.split_whitespace()),
            None if !same => cable.core_pairs.clear(),
            None => {}
        }
    }
    if let Some(cs) = part.tech_value("Cross-section") {
        cable.cross_section = cs.to_string();
    }
    cable.diameter = part.dimension_mm("Outer diameter").filter(|d| *d > 0.0).unwrap_or(0.0);
    // The rated voltage entered was that of the cable before; that of the part shows where none is entered.
    // The same part taken again leaves it.
    if another && !part.voltage.trim().is_empty() {
        cable.values.remove(Cable::RATED_VOLTAGE);
    }
}

/// Retargets explicit function references that belonged only to this cable article.
pub fn retarget_cable_part_references(prj:&mut Project,tag:&str,old:&str,new:&str)->usize {
    if old==new {return 0}
    let shared=prj.devices.get(tag).is_some_and(|d|d.parts.iter().any(|p|p.number==old));
    let mut changed=0;
    let named=|symbol:&SymbolInst|symbol.values.get("function.part_number").is_some_and(|number|number==old);
    for symbol in prj.pages.iter_mut().filter(|page|page.symbols.iter().any(named)).flat_map(|page|&mut page.symbols) {
        let bound=symbol.values.get("function.cable").is_some_and(|value|value==tag);
        if !bound && (symbol.tag!=tag || shared) {continue}
        if named(symbol) {
            symbol.values.insert("function.part_number".into(),new.into());changed+=1;
        }
    }
    changed
}

/// Applies catalog cable data and keeps its placed function article references live.
pub fn apply_project_cable_part(prj:&mut Project,index:usize,part:&Part)->bool {
    let Some(cable)=prj.cables.get_mut(index) else {return false};
    let (tag,old,cores)=(cable.tag.clone(),cable.part.clone(),cable.core_list());
    apply_cable_part(cable,part);
    retarget_cable_part_references(prj,&tag,&old,&part.number);
    remap_cable_cores(prj,&tag,&cores);
    true
}

/// After the cores of cable `tag` were renamed (a part with other core designations,
/// `old` the designations before): its wires with a core the cable no longer has take
/// the free core at the same place of the list, else the next free one, so that
/// "1 2 3 4" becomes "BN BK GY GNYE". All wires of one core keep sharing it, and so does
/// the row of a core that carries a connection (plan 2.29 PR 3b-2: the core its wires show)
/// where [`Cable::rename_core_rows`] left it under its old name. Returns the number of wires
/// and rows changed.
pub fn remap_cable_cores(prj:&mut Project,tag:&str,old:&[String])->usize {
    let Some(cable)=prj.cables.iter_mut().find(|c|c.tag==tag) else {return 0};
    cable.rename_core_rows(old);
    let new=cable.core_list();
    let carried:Vec<String>=cable.core_rows.iter().filter(|r|r.connection.is_some()).map(|r|r.name.clone()).collect();
    let cores:BTreeSet<String>=prj.pages.iter().flat_map(|page|&page.wires).filter(|w|w.cable==tag && !w.core.is_empty()).map(|w|w.core.clone()).chain(carried).collect();
    let mut free:Vec<&String>=new.iter().filter(|c|!cores.contains(*c)).collect();
    let mut gone:Vec<&String>=cores.iter().filter(|c|!new.contains(c)).collect();
    gone.sort_by_key(|c|old.iter().position(|o|o==*c).unwrap_or(usize::MAX));
    let mut map=HashMap::new();
    for core in gone {
        let place=old.iter().position(|o|o==core).and_then(|i|new.get(i)).and_then(|c|free.iter().position(|f|*f==c));
        let Some(i)=place.or((!free.is_empty()).then_some(0)) else {break};
        map.insert(core.clone(),free.remove(i).clone());
    }
    let mut changed=rename_wire_cores(prj,tag,&map);
    if let Some(cable)=prj.cables.iter_mut().find(|c|c.tag==tag) {
        for (from,to) in &map {
            let Some(at)=cable.core_rows.iter().position(|r|r.name==*from && r.connection.is_some()) else {continue};
            // The free core may have a row of its own already, which then takes the connection.
            match cable.core_rows.iter().position(|r|r.name==*to) {
                Some(free)=>{cable.core_rows[free].connection=cable.core_rows[at].connection.take();}
                None=>cable.core_rows[at].name=to.clone(),
            }
            changed+=1;
        }
    }
    changed
}

/// Gives the wires of cable `tag` that name a core of `map` the core it stands for, all at once, so that two
/// can be exchanged. Returns the number of wires changed.
pub(crate) fn rename_wire_cores(prj:&mut Project,tag:&str,map:&HashMap<String,String>)->usize {
    let mut changed=0;
    // Looked at first: a page written to is no longer shared.
    for w in prj.pages.iter_mut().filter(|page|page.wires.iter().any(|w|w.cable==tag && map.contains_key(&w.core))).flat_map(|page|&mut page.wires).filter(|w|w.cable==tag) {
        if let Some(core)=map.get(&w.core) {w.core=core.clone();changed+=1;}
    }
    changed
}

/// Moves core `core` of cable `tag` before core `before`, or to the end (`None`); wires
/// keep their cores, the next free core is taken in the new order. Cores are found
/// without the blanks around them; a designation the cable has twice is refused, as it
/// does not say which core is meant.
pub fn move_cable_core(prj: &mut Project, tag: &str, core: &str, before: Option<&str>) -> Result<(), String> {
    let cable = prj.cables.iter_mut().find(|c| c.tag == tag).ok_or_else(|| tr_fmt!("No cable {}", tag))?;
    let mut cores = cable.core_list();
    let index = |k: &str| match cores.iter().filter(|c| *c == k.trim()).count() {
        0 => Err(tr_fmt!("No core {} on cable {}", k, tag)),
        1 => Ok(cores.iter().position(|c| c == k.trim()).unwrap_or_default()),
        _ => Err(tr_fmt!("Core {} occurs more than once on cable {}", k.trim(), tag)),
    };
    let i = index(core)?;
    let at = before.map(index).transpose()?;
    if move_in_list(&mut cores, i, at) {
        cable.order_cores(&cores);
    }
    Ok(())
}

/// Where the up and down buttons move core `i` of `cores` ([`list_step`]); `None` also when
/// the core or the one to put it before has a designation the cable has twice
/// ([`move_cable_core`] refuses those).
pub fn core_step(cores: &[String], i: usize, up: bool) -> Option<(String, Option<String>)> {
    let unique = |k: &String| cores.iter().filter(|c| *c == k).count() == 1;
    list_step(cores, i, up).filter(|(core, before)| unique(core) && before.as_ref().is_none_or(unique))
}

/// Assigns wires of a page to the free cores of a cable in order (left to right,
/// top to bottom). The wires of one connection (joined at their ends) share a core,
/// also one they already have of the cable. Returns the number of wires that got a
/// core.
pub fn assign_cores(prj: &mut Project, page: usize, wires: &BTreeSet<u64>, cable: &str) -> usize {
    let given = cores_for(prj, page, wires, cable);
    crate::line::assign(prj, &given);
    given.len()
}

/// [`assign_cores`] but for the cores: the wires get the cable, and their cores (page index,
/// wire id, core) are returned for [`crate::line::assign`].
pub fn cores_for(prj: &mut Project, page: usize, wires: &BTreeSet<u64>, cable: &str) -> Vec<(usize, u64, String)> {
    let Some(c) = prj.cable(cable) else { return Vec::new() };
    let cores = c.core_list();
    // The cores the wires show (plan 2.29 PR 3b-2: on the rows); none of a cable no wire and no row has yet.
    let fresh = !c.core_rows.iter().any(|r| r.connection.is_some()) && !prj.pages.iter().flat_map(|pg| &pg.wires).any(|w| w.cable == cable);
    let shown = if fresh { Vec::new() } else { crate::line::cores_of(prj, cable) };
    let used: Vec<String> = shown.iter().filter(|(pi, id, _)| !(*pi == page && wires.contains(id))).map(|s| s.2.clone()).collect();
    let mut free = cores.into_iter().filter(|c| !used.contains(c));
    let group = wire_groups(&prj.pages[page].wires);
    let mut core_of: HashMap<usize, String> = HashMap::new();
    for (i, w) in prj.pages[page].wires.iter().enumerate() {
        let core = shown.iter().find(|s| s.0 == page && s.1 == w.id).map_or("", |s| s.2.as_str());
        if w.cable == cable && !core.is_empty() && !wires.contains(&w.id) {
            core_of.entry(group[i]).or_insert_with(|| core.to_string());
        }
    }
    let mut sel: Vec<(usize, &mut Wire)> = prj.pages[page].wires.iter_mut().enumerate().filter(|(_, w)| wires.contains(&w.id)).collect();
    sel.sort_by(|(_, a), (_, b)| a.a.x.min(a.b.x).total_cmp(&b.a.x.min(b.b.x)).then(a.a.y.min(a.b.y).total_cmp(&b.a.y.min(b.b.y))));
    let mut given = Vec::new();
    for (i, w) in sel {
        let core = match core_of.get(&group[i]) {
            Some(core) => core.clone(),
            None => {
                let Some(core) = free.next() else { continue };
                core_of.insert(group[i], core.clone());
                core
            }
        };
        w.set_cable(cable);
        given.push((page, w.id, core));
    }
    given
}

/// Connection of each wire: wires joined at an end or ending on another one share
/// one (index of a representative wire).
fn wire_groups(wires: &[Wire]) -> Vec<usize> {
    let mut parent: Vec<usize> = (0..wires.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let mut at_end: HashMap<(i64, i64), usize> = HashMap::new();
    for (i, w) in wires.iter().enumerate() {
        for q in [w.a, w.b] {
            let j = *at_end.entry(q.key()).or_insert(i);
            let (ri, rj) = (root(&mut parent, i), root(&mut parent, j));
            parent[ri] = rj;
            for (k, v) in wires.iter().enumerate() {
                if k != i && crate::geom::on_segment_interior(q, v.a, v.b) {
                    let (ri, rk) = (root(&mut parent, i), root(&mut parent, k));
                    parent[ri] = rk;
                }
            }
        }
    }
    (0..wires.len()).map(|i| root(&mut parent, i)).collect()
}

/// Changes the structure of a page; with `move_devices` the devices on the page
/// move along (all their functions, also on other pages, see [`rename_device`]).
/// Gives the devices that stay because their new tag is used already.
pub fn set_page_structure(prj: &mut Project, page: usize, structure: &crate::structure::Dt, move_devices: bool) -> Vec<String> {
    let old = prj.pages[page].clone();
    structure.apply_to(&mut prj.pages[page]);
    if !move_devices {
        return Vec::new();
    }
    let new = prj.pages[page].clone();
    let mut tags: Vec<String> = old.symbols.iter().filter(|s| !s.tag.is_empty()).map(|s| s.tag.clone()).collect();
    tags.sort();
    tags.dedup();
    let mut kept = Vec::new();
    for tag in tags {
        let moved = crate::structure::complete(&new, &crate::structure::relative(&old, &tag));
        if moved == tag {
            continue;
        }
        if prj.all_tags().contains(&moved) {
            kept.push(tag);
        } else {
            rename_device(prj, &tag, &moved);
        }
    }
    kept
}

/// Pages that go to another structure together ([`move_pages`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageMove {
    /// The indices of the pages.
    pub pages: Vec<usize>,
    /// The new identifier per aspect (empty: none); an aspect left out stays as each page has it.
    pub to: Vec<(Aspect, String)>,
    /// The devices on the pages go along ([`set_page_structure`]).
    pub devices: bool,
    /// The pages whose number is used in the new structure get the next free one.
    pub renumber: bool,
}

/// What [`move_pages`] did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PagesMoved {
    /// The full names before and after of the pages with a new number.
    pub renumbered: Vec<(String, String)>,
    /// The devices that stay because their new tag is used already.
    pub kept: Vec<String>,
}

impl PageMove {
    fn structure(&self, page: &Page) -> crate::structure::Dt {
        let mut dt = crate::structure::Dt::of_page(page);
        for (aspect, id) in &self.to {
            dt.get_mut(*aspect).clone_from(id);
        }
        dt
    }

    /// The designation the page gets, with every aspect; in `prj` the one that names it there.
    fn designation(&self, prj: Option<&Project>, page: &Page) -> String {
        let mut moved = Page::default();
        moved.designation.clone_from(&page.designation);
        self.structure(page).apply_to(&mut moved);
        prj.map_or_else(|| crate::structure::page_designation(&moved), |prj| prj.page_designation(&moved))
    }

    /// The pages whose structure changes, in project order.
    pub fn moving(&self, prj: &Project) -> BTreeSet<usize> {
        self.pages.iter().copied().filter(|&i| prj.pages.get(i).is_some_and(|pg| self.designation(None, pg) != crate::structure::page_designation(pg))).collect()
    }

    /// The moving pages whose number another page has in the new structure: one that is there, or one that moves there
    /// before it. None while page numbers count in the whole project, where a move changes nothing about them.
    pub fn clashes(&self, prj: &Project) -> Vec<usize> {
        if prj.structures.page_numbers != crate::structure::PageNumbers::PerDesignation {
            return Vec::new();
        }
        let moving = self.moving(prj);
        let stay = prj.pages.iter().enumerate().filter(|(i, _)| !moving.contains(i));
        let mut used: HashSet<(String, &str)> = stay.map(|(_, pg)| (prj.page_designation(pg), pg.name.as_str())).collect();
        moving.into_iter().filter(|&i| !used.insert((self.designation(Some(prj), &prj.pages[i]), prj.pages[i].name.as_str()))).collect()
    }
}

/// Moves pages to another structure. Refused before anything changes when one of them is released, or when their numbers
/// are used there and they are not to get new ones.
pub fn move_pages(prj: &mut Project, m: &PageMove) -> Result<PagesMoved, String> {
    let moving = m.moving(prj);
    if moving.iter().any(|&i| prj.pages[i].locked) {
        return Err(Refusal::of(prj, moving.iter().map(|&i| prj.pages[i].id)).refuse());
    }
    let clashes = m.clashes(prj);
    if !clashes.is_empty() && !m.renumber {
        let names: Vec<String> = clashes.iter().map(|&i| prj.page_full_name(&prj.pages[i])).collect();
        return Err(openecraft_base::error_kind::coded(openecraft_base::error_kind::ErrorKind::NameConflict, tr_fmt!("Page numbers already used there: {}", names.join(", "))));
    }
    let before: Vec<String> = clashes.iter().map(|&i| prj.page_full_name(&prj.pages[i])).collect();
    let mut done = PagesMoved::default();
    for i in moving {
        let structure = m.structure(&prj.pages[i]);
        done.kept.extend(set_page_structure(prj, i, &structure, m.devices));
    }
    // Once all are there, so that no page gets the number of one that keeps its own.
    for (i, before) in clashes.into_iter().zip(before) {
        prj.give_page_number(i, sections::next_name_like(prj, i));
        done.renumbered.push((before, prj.page_full_name(&prj.pages[i])));
    }
    // A device kept for the first of its pages may have gone along with another one.
    let tags = prj.all_tags();
    done.kept.retain(|tag| tags.contains(tag));
    done.kept.sort();
    done.kept.dedup();
    Ok(done)
}

pub mod emit;
pub use emit::{delete_ops, emit, move_ops, paste_ops, paste_ops_as, place_symbol_ops, rotate_ops};

/// Inserts a document page with the file after page `after`. Returns its index.
pub fn add_document_page(prj: &mut Project, after: usize, name: &str, bytes: &[u8]) -> usize {
    let at = add_page(prj, PageKind::Document, after + 1);
    let doc = crate::document::Document::new(name, bytes);
    prj.pages[at].description = name.rsplit_once('.').map(|(n, _)| n).unwrap_or(name).to_string();
    *prj.pages[at].graphics_mut().document_mut() = Some(doc);
    at
}

/// Renames an identifier and the levels below it (`A1` → `B1` also makes `A1.P2`
/// `B1.P2`) in the whole project: pages, structure boxes, device tags (with all their
/// data, see [`rename_device`]), cables, harnesses, definitions, work
/// areas, report blocks and pre-planning. Returns the number of renamed pages and devices; fails without changes
/// when a renamed device tag exists already.
///
/// The structure part (the texts of the holders and the rows, [`crate::model::structure_levels`])
/// is [`Project::rename_level`] when nothing joins with an identifier that exists; the command
/// `rename_structure` records it as one operation and [`crate::structure::rename_devices`] as the typed ops of the rest.
pub fn rename_level(prj: &mut Project, aspect: Aspect, old: &str, new: &str) -> Result<usize, String> {
    let (old, new) = (crate::structure::clean_aspect(old), crate::structure::clean_aspect(new));
    if old.is_empty() || new.is_empty() {
        return Err(tr("The identifier must not be empty").into());
    }
    // The new identifier is typed: the rules of a new one ([`crate::structure::check_identifier`]).
    let new = crate::structure::check_identifier(aspect, &new)?;
    if old == new {
        return Ok(0);
    }
    rename_levels_by(prj, &|a, id| if a == aspect { crate::structure::renamed(aspect, id, &old, &new) } else { None })
}

/// [`rename_level`] for any number of identifiers at once: `to` gives the new text of each (None: it stays), which is
/// not checked here.
pub fn rename_levels_by(prj: &mut Project, to: &dyn Fn(Aspect, &str) -> Option<String>) -> Result<usize, String> {
    let plan = crate::structure::plan_rename_by(prj, to)?;
    // The rows of the levels exist before they are renamed, so that they keep their ids.
    prj.sync_structure_ids();
    prj.visit_levels(&mut |_, a, s| {
        if let Some(new) = to(a, s) {
            *s = new;
        }
    });
    rename_level_devices(prj, to, &plan);
    let mut joined = Vec::new();
    for a in Aspect::ALL {
        joined.extend(prj.structures.rename_rows_by(a, &|id| to(a, id)));
    }
    // A level renamed onto one that exists brings its counters along: the further of two counts.
    prj.numbering.join_rows(&joined);
    Ok(plan.count)
}

/// The device part of [`rename_levels_by`]: the tags (with all their data), cables, harnesses and further
/// designations that carry a renamed identifier.
pub fn rename_level_devices(prj: &mut Project, to: &dyn Fn(Aspect, &str) -> Option<String>, plan: &crate::structure::DeviceRenames) {
    for (from, to) in &plan.renames {
        rename_device(prj, from, to);
        if let Some(c) = prj.cables.iter_mut().find(|c| c.tag == *from) {
            c.tag = to.clone();
            rename_cable(prj, from, to);
        }
        for h in prj.harnesses.iter_mut().filter(|h| h.tag == *from) {
            h.tag = to.clone();
        }
    }
    let tags: Vec<String> = prj.devices.keys().cloned().collect();
    for tag in tags {
        let Some(v) = prj.device_own(&tag, crate::structure::FURTHER_DESIGNATIONS).map(|v| v.into_owned()) else { continue };
        let lines: Vec<String> = v
            .lines()
            .map(|l| {
                if !crate::structure::is_designation(l.trim()) {
                    return l.to_string();
                }
                let mut dt = crate::structure::Dt::parse(l.trim());
                let mut changed = false;
                for a in Aspect::ALL {
                    if let Some(id) = to(a, dt.get(a)) {
                        *dt.get_mut(a) = id;
                        changed = true;
                    }
                }
                if changed { dt.tag() } else { l.to_string() }
            })
            .collect();
        let renamed = lines.join("\n");
        if renamed != v {
            crate::properties::put(prj, &crate::properties::Object::Device(tag), crate::structure::FURTHER_DESIGNATIONS, &renamed);
        }
    }
}

/// Behaviour of [`Clip`] that needs more than the model.
pub trait ClipExt {
    /// An empty clip (to be filled with items to insert).
    fn new() -> Self;

    fn from_text(s: &str) -> Option<Clip>;
}

impl ClipExt for Clip {
    fn new() -> Self {
        Clip { magic: CLIP_MAGIC.into(), ..Default::default() }
    }

    fn from_text(s: &str) -> Option<Clip> {
        let c: Clip = serde_json::from_str(s).ok()?;
        (c.magic == CLIP_MAGIC).then_some(c)
    }
}

#[cfg(test)]
mod tests;
