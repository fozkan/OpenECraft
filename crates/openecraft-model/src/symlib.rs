//! Project symbol library: user defined symbols (symbol editor). They are stored in
//! the project, shared as library files and placed like built-in symbols; placed
//! instances refer to them by key; a project's [`SymbolCache`] resolves them for
//! [`Project::symbol`](crate::model::Project::symbol).
//!
//! A placed user symbol can be drawn larger or smaller: its key then carries the
//! factor (`user:ema:x@0.5`, [`scaled_key`]), and the table resolves it to the symbol
//! with its graphics and connection points scaled and its texts at their size
//! ([`scale_def`]), so that imported symbols fit the drawing and their texts stay as
//! large as all others.

use openecraft_i18n::{tr, tr_fmt};
use crate::geom::{dist_to_segment, inside_polygon, p, P, R, GRID};
use crate::model::standards::{Standards, GENERAL};
use crate::model::Project;
use crate::symbols::{self, Anchor, Category, FieldKind, Func, PinDef, Prim, SymbolDef, SymbolRef, SymbolDomain};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, OnceLock};
pub use crate::model::symlib::{order_cmp, InputKind, SymbolInput, UserPin, UserSymbol};
pub use inputs::library_key;
pub mod dxf_keys;
pub mod ema;
mod front_view;
pub mod inputs;

/// The kind of library item of symbols.
const SYMBOL: &str = "symbol";
/// Keys of user symbols start with this prefix.
pub const PREFIX: &str = "user:";
/// Snap of graphics in the symbol editor (pins snap to the 4 mm grid).
pub const DRAW_SNAP: f32 = 0.5;
/// Separates the scale factor of a placed user symbol from its key.
const SCALE_MARK: char = '@';
/// Smallest and largest scale factor of a placed symbol.
pub const SCALE_RANGE: (f32, f32) = (0.1, 10.0);

/// The key of user symbol `key` drawn `factor` times its size (`user:x@0.5`): the key
/// itself for the factor 1 and for built-in symbols. The factor is limited to
/// [`SCALE_RANGE`] and kept to three decimals.
pub fn scaled_key(key: &str, factor: f32) -> String {
    let (base, _) = scale_of(key);
    let factor = if factor.is_finite() { factor.clamp(SCALE_RANGE.0, SCALE_RANGE.1) } else { 1.0 };
    let text = format!("{factor:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if !base.starts_with(PREFIX) || text == "1" {
        base.to_string()
    } else {
        format!("{base}{SCALE_MARK}{text}")
    }
}

/// The symbol a key refers to and its scale factor (1 for keys without one).
pub fn scale_of(key: &str) -> (&str, f32) {
    match key.rsplit_once(SCALE_MARK) {
        Some((base, f)) if base.starts_with(PREFIX) => match f.parse::<f32>() {
            Ok(f) if f.is_finite() && f > 0.0 => (base, f),
            _ => (key, 1.0),
        },
        _ => (key, 1.0),
    }
}

/// A symbol drawn `factor` times its size under the key `key`: the graphics, the
/// connection points and the places of its texts scale, the texts keep their size.
pub fn scale_def(def: &SymbolDef, factor: f32, key: &str) -> SymbolDef {
    let q = |v: P| v * factor;
    let prims: Vec<Prim> = def
        .prims
        .iter()
        .map(|prim| match prim {
            Prim::Image { name, data, corners } => Prim::Image { name: name.clone(), data: data.clone(), corners: corners.map(q) },
            Prim::PartPicture { source, name, data, corners } => Prim::PartPicture { source: *source, name: name.clone(), data: data.clone(), corners: corners.map(q) },
            Prim::Line { a, b, dashed, color, width } => Prim::Line { a: q(*a), b: q(*b), dashed: *dashed, color: *color, width: *width },
            Prim::Poly { pts, closed, fill, color, width, dashed, paint } => Prim::Poly { pts: pts.iter().copied().map(q).collect(), closed: *closed, fill: *fill, color: *color, width: *width, dashed: *dashed, paint: *paint },
            Prim::Path { pts, closed, fill, color, width, dashed, paint } => {
                Prim::Path { pts: pts.iter().copied().map(q).collect(), closed: *closed, fill: *fill, color: *color, width: *width, dashed: *dashed, paint: *paint }
            }
            Prim::Circle { c, r, fill, color, width, dashed, paint } => Prim::Circle { c: q(*c), r: r * factor, fill: *fill, color: *color, width: *width, dashed: *dashed, paint: *paint },
            Prim::Text { pos, text, size, anchor, angle, color, width_factor } => Prim::Text { pos: q(*pos), text: text.clone(), size: *size, anchor: *anchor, angle: *angle, color: *color, width_factor: *width_factor },
            Prim::Field { kind, pos, size, anchor, angle } => Prim::Field { kind: *kind, pos: q(*pos), size: *size, anchor: *anchor, angle: *angle },
            Prim::PropertyBlock(block) => Prim::PropertyBlock(symbols::PropertyBlock { pos: q(block.pos), ..block.clone() }),
            Prim::When { .. } => prim.clone(), // a definition has none
        })
        .collect();
    let pins: Vec<PinDef> = def.pins.iter().map(|x| PinDef { pos: q(x.pos), ..x.clone() }).collect();
    SymbolDef { key: intern(key), bounds: symbols::bounds_of(&prims, pins.iter().map(|x| x.pos)), prims, pins, ..def.clone() }
}

impl Default for UserSymbol {
    fn default() -> Self {
        UserSymbol {
            key: String::new(),
            ema_revision: None,
            source_data: None,
            based_on: String::new(),
            plc_point: None,
            plc_channel: None,
            plc_channels: Vec::new(),
            name: "New symbol".into(),
            library: "User".into(),
            sort_key: String::new(),
            number: String::new(),
            letter: "A".into(),
            class: String::new(),
            func: Func::Main { mirror: false },
            domain: SymbolDomain::Electrical,
            single_line: false,
            default_label: String::new(),
            default_function_text: String::new(),
            default_values: Default::default(),
            auto_number: false,
            show_tag: true,
            show_pin_labels: true,
            inputs: Vec::new(),
            prims: Vec::new(),
            pins: Vec::new(),
            fluid_ports: Default::default(),
            pin_directions: Default::default(),
            pin_label_sides: Default::default(),
            directed_junction: false,
            bridges: Vec::new(),
            category: None,
            function_kind: None,
            latching: false,
            retired: false,
        }
    }
}

/// File format for exchanging symbols between projects.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SymbolLibrary {
    pub symbols: Vec<UserSymbol>,
}

impl SymbolLibrary {
    /// A symbol library file, or a file with a single symbol. (Every object would parse
    /// as an empty library because of the defaults, so the key decides.)
    pub fn from_json(text: &str) -> Result<SymbolLibrary, String> {
        let value: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if value.get("symbols").is_some() {
            serde_json::from_value(value).map_err(|e| e.to_string())
        } else {
            serde_json::from_value::<UserSymbol>(value).map(|u| SymbolLibrary { symbols: vec![u] }).map_err(|e| e.to_string())
        }
    }
}

/// Interned copy of a string: user symbols need `&'static str` like the built-in
/// definitions; equal strings share one allocation, so editing leaks nothing new.
fn intern(s: &str) -> &'static str {
    static NAMES: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
    let mut names = NAMES.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    match names.get(s) {
        Some(n) => n,
        None => {
            let n: &'static str = Box::leak(s.to_string().into_boxed_str());
            names.insert(n);
            n
        }
    }
}

/// Definition of a user symbol as the editor and the netlist see it; one with inputs as its
/// defaults draw it.
pub fn to_def(u: &UserSymbol) -> SymbolDef {
    let u = &*inputs::resolve(u, &Default::default()).0;
    SymbolDef {
        key: intern(&u.key),
        name: intern(&u.name),
        category: u.category.unwrap_or(match u.domain {
            SymbolDomain::Electrical if u.single_line => Category::SingleLine,
            SymbolDomain::Electrical => Category::User,
            SymbolDomain::Fluid => Category::Fluid,
            SymbolDomain::Process => Category::Process,
        }),
        library: intern(&u.library),
        letter: intern(&u.letter),
        func: u.func,
        plc_point: u.plc_point.filter(|_| u.func == Func::Plc),
        plc_channel: u.plc_channel.clone(),
        plc_channels: u.plc_channels.clone(),
        prims: u.prims.clone(),
        pins: u.pins.iter().map(|x| PinDef { pos: x.pos, label: intern(&x.label), internal: x.internal }).collect(),
        fluid_ports: u.fluid_ports.iter().filter(|(i, _)| **i < u.pins.len()).map(|(i, kind)| (*i, *kind)).collect(),
        pin_directions: u.pin_directions.iter().filter(|(i,_)|**i<u.pins.len()).map(|(i,mask)|(*i,*mask&15)).collect(),
        pin_label_sides: u.pin_label_sides.iter().filter(|(i, _)| **i < u.pins.len()).map(|(i, side)| (*i, *side)).collect(),
        directed_junction: u.directed_junction && u.func == Func::Junction,
        bridges: u.bridges.iter().copied().filter(|(a, b)| *a < u.pins.len() && *b < u.pins.len()).collect(),
        default_label: intern(&u.default_label),
        auto_number: u.auto_number,
        show_tag: u.show_tag && u.func.has_tag(),
        show_pin_labels: u.show_pin_labels,
        bounds: symbols::bounds_of(&u.prims, u.pins.iter().map(|x| x.pos)),
    }
}

fn hash_point(q: P, h: &mut impl Hasher) {
    q.x.to_bits().hash(h);
    q.y.to_bits().hash(h);
}

/// A colour and width of its own of a line or polygon. Without them nothing is hashed, so that the
/// revisions projects were saved with before these existed stay valid ([`legacy_revision`]).
fn hash_stroke(color: Option<[u8; 3]>, width: f32, h: &mut impl Hasher) {
    if color.is_some() || width != 0.0 {
        ("stroke", color, width.to_bits()).hash(h);
    }
}

/// What a shape has beyond its first properties, hashed only where it is set, as in [`hash_stroke`].
fn hash_paint(width: f32, dashed: symbols::Dash, paint: symbols::Paint, h: &mut impl Hasher) {
    if width != 0.0 || !dashed.is_solid() || !paint.is_plain() {
        ("paint", width.to_bits(), dashed, paint.fill_color, paint.no_stroke).hash(h);
    }
}

fn hash_prim(prim: &Prim, h: &mut impl Hasher) {
    std::mem::discriminant(prim).hash(h);
    match prim {
        Prim::Image { name, data, corners } => {
            for q in corners { hash_point(*q, h); }
            name.hash(h);
            data.as_str().hash(h);
        }
        Prim::PartPicture { source, name, data, corners } => {
            for q in corners { hash_point(*q, h); }
            source.hash(h);
            name.hash(h);
            data.as_str().hash(h);
        }
        Prim::Line { a, b, dashed, color, width } => {
            hash_point(*a, h);
            hash_point(*b, h);
            dashed.hash(h);
            hash_stroke(*color, *width, h);
        }
        Prim::Poly { pts, closed, fill, color, width, dashed, paint } => {
            for q in pts {
                hash_point(*q, h);
            }
            (closed, fill).hash(h);
            hash_stroke(*color, *width, h);
            hash_paint(0.0, *dashed, *paint, h);
        }
        Prim::Circle { c, r, fill, color, width, dashed, paint } => {
            color.hash(h);
            hash_point(*c, h);
            r.to_bits().hash(h);
            fill.hash(h);
            hash_paint(*width, *dashed, *paint, h);
        }
        Prim::Path {pts,closed,fill,color,width,dashed,paint} => {
            for point in pts {hash_point(*point,h);}
            (closed,fill,color,width.to_bits(),dashed).hash(h);
            hash_paint(0.0, symbols::Dash::Solid, *paint, h);
        }
        Prim::Text { pos, text, size, anchor, angle, color, width_factor } => {
            color.hash(h);
            angle.map(f32::to_bits).hash(h);
            hash_point(*pos, h);
            text.hash(h);
            size.to_bits().hash(h);
            std::mem::discriminant(anchor).hash(h);
            // Nothing for the usual width: the fingerprints and revisions kept stay valid.
            if *width_factor != 1.0 {
                ("width_factor", width_factor.to_bits()).hash(h);
            }
        }
        Prim::Field { pos, size, anchor, kind, angle } => {
            angle.map(f32::to_bits).hash(h);
            hash_point(*pos, h);
            size.to_bits().hash(h);
            std::mem::discriminant(anchor).hash(h);
            kind.hash(h);
        }
        Prim::PropertyBlock(block) => {
            block.rows.hash(h);
            hash_point(block.pos, h);
            hash_point(block.step, h);
            (block.size.to_bits(), std::mem::discriminant(&block.anchor), block.angle.to_bits(), block.align, block.color).hash(h);
        }
        Prim::When { when, draw } => {
            when.hash(h);
            hash_prim(draw, h);
        }
    }
}

/// Fingerprint of a symbol list: changes whenever a symbol is added, removed or
/// edited (so that a project's symbol table is rebuilt exactly then).
pub fn fingerprint(list: &[UserSymbol]) -> u64 {
    hash_symbols(list, std::collections::hash_map::DefaultHasher::new())
}

// Reproduce pre-v1 revisions saved on the other supported pointer width.
pub fn legacy_revision(symbol: &UserSymbol, width: u32) -> u64 {
    struct LegacyHasher(std::collections::hash_map::DefaultHasher, u32);
    impl Hasher for LegacyHasher {
        fn finish(&self) -> u64 { self.0.finish() }
        fn write(&mut self, bytes: &[u8]) { self.0.write(bytes); }
        fn write_usize(&mut self, n: usize) {
            if self.1 == 32 { self.0.write_u32(n as u32); } else { self.0.write_u64(n as u64); }
        }
        fn write_isize(&mut self, n: isize) {
            if self.1 == 32 { self.0.write_i32(n as i32); } else { self.0.write_i64(n as i64); }
        }
    }
    hash_symbols(std::slice::from_ref(symbol), LegacyHasher(Default::default(), width))
}

fn hash_symbols(list: &[UserSymbol], mut h: impl Hasher) -> u64 {
    list.len().hash(&mut h);
    for u in list {
        (&u.key, &u.name, &u.library, &u.letter, &u.default_label, u.auto_number, u.show_tag, u.show_pin_labels).hash(&mut h);
        if !u.default_function_text.is_empty() { ("default_function_text", &u.default_function_text).hash(&mut h); }
        if !u.default_values.is_empty() { ("default_values", &u.default_values).hash(&mut h); }
        if !u.plc_channels.is_empty() { ("plc_channels",&u.plc_channels).hash(&mut h); }
        if let Some(point) = u.plc_point { ("plc_point", point).hash(&mut h); }
        format!("{:?}", u.func).hash(&mut h);
        std::mem::discriminant(&u.domain).hash(&mut h);
        if let Some(channel) = &u.plc_channel {
            // Keep revisions of digital definitions imported by earlier versions.
            (&channel.family, channel.input, channel.index, &channel.designation, &channel.address, &channel.function_text).hash(&mut h);
            if let Some(pin) = &channel.digital_terminal { pin.hash(&mut h); }
            if let Some(signal) = &channel.analog {
                signal.hash(&mut h);
            }
        }
        for p in &u.prims {
            hash_prim(p, &mut h);
        }
        for pin in &u.pins {
            hash_point(pin.pos, &mut h);
            pin.label.hash(&mut h);
            if pin.internal { true.hash(&mut h); }
            if !pin.when.is_empty() { ("when", &pin.when).hash(&mut h); }
        }
        u.bridges.hash(&mut h);
        if !u.fluid_ports.is_empty() {
            ("fluid_ports", &u.fluid_ports).hash(&mut h);
        }
        if !u.pin_directions.is_empty() {("pin_directions",&u.pin_directions).hash(&mut h);}
        if !u.pin_label_sides.is_empty() {
            ("pin_label_sides", &u.pin_label_sides).hash(&mut h);
        }
        if u.directed_junction { "directed_junction".hash(&mut h); }
        if let Some(category) = u.category { ("category", format!("{category:?}")).hash(&mut h); }
        if let Some(kind) = u.function_kind { ("function_kind", kind).hash(&mut h); }
        if u.latching { "latching".hash(&mut h); }
        if !u.inputs.is_empty() { ("inputs", &u.inputs).hash(&mut h); }
    }
    h.finish()
}

/// User symbol definitions by key.
type Defs = Arc<HashMap<String, Arc<SymbolDef>>>;

/// Finds the 2D front view of a part.
pub type FrontViews = Box<dyn Fn(&openecraft_parts::Part) -> Option<openecraft_parts::Shared<openecraft_parts::Model2d>>>;

/// [`SymbolCache::front_view`] for views that show parts without a project (the part
/// editor, the data portal).
pub fn front_views() -> FrontViews {
    let cache = SymbolCache::default();
    Box::new(move |part| cache.front_view(part))
}

/// Finds the drawing of a symbol variant (an entry of `Part::eplan_variants`) of the part with the given number.
pub type VariantViews = Box<dyn Fn(&str, &openecraft_parts::Shared<serde_json::Value>) -> Option<openecraft_parts::Shared<openecraft_parts::Model2d>>>;

/// The drawings of the symbol variants of parts for the part editor, fitted into `size`.
pub fn variant_views(size: [f32; 2]) -> VariantViews {
    let cache = front_view::FrontCache::default();
    Box::new(move |number, variant| cache.drawing(number, variant, size))
}

/// The user symbols of one state of a project, their definitions by key and what was made from them.
type Table = (crate::model::symlib::SymbolList, Defs, Arc<Made>);

/// The user symbols of one project by key, rebuilt when the list changes. A
/// [`Project`] carries one; clones of a project share it until their symbols differ.
#[derive(Clone, Default)]
pub struct SymbolCache(Arc<Mutex<Option<Table>>>, front_view::FrontCache, Arc<Mutex<Option<Arc<SymbolStandards>>>>);

/// Most scaled symbols kept: dragging a factor looks up a new one in every frame.
pub const MAX_SCALED: usize = 64;

/// Most symbols with values of their own kept: a project places far fewer combinations.
const MAX_VARIANTS: usize = 1024;

/// The user symbols and, by their key, those made of them when they are first looked up.
#[derive(Default)]
pub struct Made {
    list: crate::model::symlib::SymbolList,
    pub scaled: Mutex<HashMap<String, Arc<SymbolDef>>>,
    /// Symbols drawn with values of their own ([`inputs`]).
    variants: Mutex<HashMap<String, Arc<SymbolDef>>>,
    /// Their function kinds ([`Project::symbol_kind`]).
    kinds: Mutex<HashMap<String, Option<openecraft_parts::FnKind>>>,
}

impl Made {
    /// The definition of the key `key` (without a scale) with values; `None` for one without.
    fn variant(&self, key: &str) -> Option<Arc<SymbolDef>> {
        let library = library_key(key);
        if library == key {
            return None;
        }
        let mut variants = self.variants.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(d) = variants.get(key) {
            return Some(d.clone());
        }
        let u = self.list.iter().find(|u| u.key == library)?;
        let drawn = inputs::resolve(u, &inputs::values_of(key)).0;
        let def = Arc::new(SymbolDef { key: intern(key), ..to_def(&drawn) });
        if variants.len() >= MAX_VARIANTS {
            variants.clear();
        }
        variants.insert(key.to_string(), def.clone());
        Some(def)
    }
}

/// The shipped symbol of `key`, a key with values, as `standards` draw it. The shipped symbols are
/// the same for every project: so are these.
fn shipped_variant(standards: Option<&SymbolStandards>, key: &str) -> Option<SymbolRef> {
    type Variants = HashMap<String, Vec<(&'static str, Arc<SymbolDef>)>>;
    static VARIANTS: OnceLock<Mutex<Variants>> = OnceLock::new();
    let library = library_key(key);
    if library == key {
        return None;
    }
    let (standard, def, _) = resolve(standards, library)?;
    let Some(u) = symbols::source(standard, library) else { return Some(SymbolRef::Builtin(def)) };
    let mut variants = VARIANTS.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, d)) = variants.get(key).and_then(|v| v.iter().find(|(s, _)| *s == standard)) {
        return Some(SymbolRef::User(d.clone()));
    }
    let drawn = inputs::resolve(u, &inputs::values_of(key)).0;
    let drawn = Arc::new(SymbolDef { key: intern(key), name: def.name, letter: def.letter, category: def.category, ..to_def(&drawn) });
    if variants.len() >= MAX_VARIANTS {
        variants.clear();
    }
    variants.entry(key.to_string()).or_default().push((standard, drawn.clone()));
    Some(SymbolRef::User(drawn))
}

/// The symbol of the project `prj` that the placed key `key` draws as: one of General or one the project holds for a
/// standard, also in place of a shipped symbol; `None` for a shipped one.
pub fn project_symbol<'a>(prj: &'a Project, key: &str) -> Option<&'a UserSymbol> {
    let key = library_key(key);
    if key.starts_with(PREFIX) {
        return prj.resolve_with("symbol", key, |s| s.symbol.iter().find(|u| u.key == key));
    }
    if prj.standards.libraries.values().all(|l| l.symbol.is_empty()) {
        return None;
    }
    let table = prj.symbol_table();
    let (standard, _) = table.standards.as_deref()?.own_standard(key, false)?;
    prj.standards.libraries.get(standard)?.symbol.iter().find(|u| u.key == key)
}

/// Installs definitions without replacing local revisions; returns a key per input. The manual
/// order is the project's: it makes no definition differ, and a new one comes without a place. So is whether a symbol it
/// has is retired, and the item number a definition without one gets there; a new one comes as it is defined.
pub fn merge_symbol_definitions(prj: &mut Project, definitions: &[UserSymbol]) -> Vec<String> {
    let mut library_keys = Vec::with_capacity(definitions.len());
    for definition in definitions {
        let mut incoming = definition.clone();
        let mut suffix = 0;
        loop {
            // Also one the project draws from a standard: it is not added to General again.
            match prj.symbols.iter().find(|s| s.key == incoming.key).or_else(|| project_symbol(prj, &incoming.key)) {
                Some(existing) => {
                    incoming.sort_key.clone_from(&existing.sort_key);
                    incoming.retired = existing.retired;
                    if definition.number.is_empty() {
                        incoming.number.clone_from(&existing.number);
                    }
                    if *existing == incoming {
                        break;
                    }
                    suffix += 1;
                    incoming.key = format!("{}_import_{}", definition.key, suffix);
                }
                None => {
                    incoming.sort_key.clear();
                    // Not the state of the different symbol whose key it had.
                    incoming.retired = definition.retired;
                    incoming.number.clone_from(&definition.number);
                    prj.symbols.push(incoming.clone());
                    break;
                }
            }
        }
        library_keys.push(incoming.key);
    }
    library_keys
}

/// The keys of the symbols of `prj` that are no longer offered for new placements ([`UserSymbol::retired`]).
pub fn retired_keys(prj: &Project) -> HashSet<&str> {
    prj.own_symbols().into_iter().filter(|u| u.retired).map(|u| u.key.as_str()).collect()
}

/// The symbol a placed key names as its library has it, with its inputs and conditions: one of
/// the project ([`project_symbol`]), or a shipped one with inputs as the project's standards draw it.
pub fn library_symbol<'a>(prj: &'a Project, key: &str) -> Option<&'a UserSymbol> {
    let key = library_key(key);
    project_symbol(prj, key).or_else(|| {
        if !symbols::has_inputs(symbols::alias(key).map_or(key, |(_, key)| key)) {
            return None;
        }
        let (standard, _, _) = resolve(prj.symbol_table().standards.as_deref(), key)?;
        symbols::source(standard, key)
    })
}

/// Function kind of a built-in symbol: the one its shipped file names, of a national set that of the IEC symbol.
fn shipped_kind(key: &str) -> Option<openecraft_parts::FnKind> {
    symbols::iec_kind(symbols::iec_equivalent(key).unwrap_or(key))
}

impl Project {
    /// The placed symbol is one of the project's own library.
    pub fn draws_own(&self, s: &crate::model::SymbolInst) -> bool {
        project_symbol(self, s.library_key()).is_some()
    }

    /// Function kind of the symbol `key` as the project has it: for a symbol of the project that of its PLC point, else the kind it
    /// names, else that of the symbol it is a copy of while it has the same function, else that of its contact or of its class
    /// ([`symbols::kind_of_class`]). A PLC card has none.
    pub fn symbol_kind(&self, key: &str) -> Option<openecraft_parts::FnKind> {
        if let Some(kind) = shipped_kind(key) {
            return Some(kind);
        }
        // Asked for every placed symbol: kept with the symbols of the project, unless a list of standards has a say in it.
        let table = self.symbol_table();
        if table.standards.is_some() {
            return self.own_symbol_kind(key);
        }
        let key = scale_of(key).0;
        let known = table.made.kinds.lock().unwrap_or_else(|e| e.into_inner()).get(key).copied();
        known.unwrap_or_else(|| {
            let kind = self.own_symbol_kind(key);
            let mut kinds = table.made.kinds.lock().unwrap_or_else(|e| e.into_inner());
            if kinds.len() >= MAX_VARIANTS.max(2 * table.made.list.len()) {
                kinds.clear();
            }
            kinds.insert(key.to_string(), kind);
            kind
        })
    }

    /// The IEC symbol `key` stands for: of a national set the one it is drawn like, of the project the one it is a copy of,
    /// directly or through other copies, while it has the same function. `key` itself for one that is neither.
    pub fn origin_symbol<'a>(&'a self, key: &'a str) -> &'a str {
        let mut at = key;
        // Copies that name each other in a circle end here.
        for _ in 0..8 {
            at = match project_symbol(self, at) {
                Some(u) if !u.based_on.is_empty() && self.symbol(&u.based_on).is_some_and(|d| d.func == u.func) => &u.based_on,
                _ => break,
            };
        }
        symbols::iec_equivalent(at).unwrap_or(at)
    }

    fn own_symbol_kind(&self, key: &str) -> Option<openecraft_parts::FnKind> {
        use openecraft_parts::FnKind;
        let known = |key: &str| {
            let own = || library_symbol(self, key).and_then(|u| u.function_kind).filter(|k| *k != FnKind::Generic);
            shipped_kind(key).or_else(own)
        };
        let def = self.symbol(key)?;
        let func = def.func;
        if func == Func::Plc {
            if !def.plc_channels.is_empty() {
                return None;
            }
            // A copy of an input can be made an output or an analog point.
            match (def.analog_input(), def.digital_input()) {
                (Some(true), _) => return Some(FnKind::PlcAnalogInput),
                (Some(false), _) => return Some(FnKind::PlcAnalogOutput),
                (None, Some(true)) => return Some(FnKind::PlcInput),
                (None, Some(false)) => return Some(FnKind::PlcOutput),
                (None, None) => {}
            }
        }
        if let Some(kind) = known(key) {
            return Some(kind);
        }
        // A copy of a copy names that one; a symbol that names itself in the end has no kind from there.
        let mut base = key;
        for _ in 0..8 {
            base = match library_symbol(self, base) {
                Some(u) if !u.based_on.is_empty() => &u.based_on,
                _ => break,
            };
            if self.symbol(base).is_none_or(|d| d.func != func) {
                break;
            }
            if let Some(kind) = known(base) {
                return Some(kind);
            }
        }
        let Func::Aux(contact) = func else { return library_symbol(self, key).and_then(|u| symbols::kind_of_class(u.class.trim(), func, def.pins.len())) };
        Some(match (contact.function(), def.pins.len()) {
            (FnKind::MainContact, 6) => FnKind::MainContacts3,
            (FnKind::MainContact, 8) => FnKind::MainContacts4,
            (kind, _) => kind,
        })
    }
}

impl SymbolCache {
    /// The 2D front view of a part: its own, else the mounting panel drawing of its
    /// EPLAN macro (or its overview) fitted to the size of the part.
    pub fn front_view(&self, part: &openecraft_parts::Part) -> Option<openecraft_parts::Shared<openecraft_parts::Model2d>> {
        part.model_2d.clone().or_else(|| self.1.get(part))
    }
    /// The symbols of a project with the user symbols `list` and the standards `standards`,
    /// as a snapshot.
    pub fn table(&self, list: &crate::model::symlib::SymbolList, standards: &Standards) -> Symbols {
        let standards = self.standards(standards);
        if list.is_empty() {
            return Symbols { standards, ..Symbols::default() };
        }
        let mut cache = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if cache.as_ref().is_none_or(|(have, _, _)| !have.same_snapshot(list)) {
            let defs = list.iter().map(|u| (u.key.clone(), Arc::new(to_def(u)))).collect();
            *cache = Some((list.clone(), Arc::new(defs), Arc::new(Made { list: list.clone(), ..Made::default() })));
        }
        Symbols { user: cache.as_ref().map(|(_, defs, _)| defs.clone()), made: cache.as_ref().map(|(_, _, m)| m.clone()).unwrap_or_default(), standards }
    }

    /// The list of standards of `standards` for symbols, kept while it stays the same.
    fn standards(&self, standards: &Standards) -> Option<Arc<SymbolStandards>> {
        if SymbolStandards::is_default(standards) {
            return None;
        }
        let mut cache = self.2.lock().unwrap_or_else(|e| e.into_inner());
        if cache.as_ref().is_none_or(|have| !have.is_of(standards)) {
            *cache = Some(Arc::new(SymbolStandards::of(standards)));
        }
        cache.clone()
    }
}

/// A project's list of standards for symbols and its pins of symbols (roadmap 3.32): a key
/// resolves from the standard it is pinned to, else from the first standard of the list
/// with a drawing of it, else as without a list ([`symbols::builtin`]). A standard draws with
/// the symbols the project holds for it, then with the shipped ones of its name
/// ([`symbols::drawing`]); an alias draws as its standard, whatever the list ([`symbols::alias`]).
#[derive(Clone, Default)]
pub struct SymbolStandards {
    /// The list of symbols, General last ([`Standards::list`]).
    pub list: Vec<String>,
    /// The pins of symbols to a standard of the list, by key.
    pub pins: std::collections::BTreeMap<String, String>,
    /// The standards of the list the project holds symbols for, with their definitions.
    own: Vec<Own>,
}

/// The symbols the project holds for one standard other than General.
#[derive(Clone)]
struct Own {
    standard: String,
    defs: Defs,
    made: Arc<Made>,
}

impl Own {
    fn of(standard: &str, list: &crate::model::symlib::SymbolList) -> Own {
        let defs = list.iter().rev().map(|u| (u.key.clone(), Arc::new(to_def(u)))).collect();
        Own { standard: standard.into(), defs: Arc::new(defs), made: Arc::new(Made { list: list.clone(), ..Made::default() }) }
    }
}

impl SymbolStandards {
    /// Whether `standards` resolve every symbol as a project without a list does.
    pub fn is_default(standards: &Standards) -> bool {
        Self::listed(standards).all(|s| s == GENERAL) && standards.pins.get(SYMBOL).is_none_or(|p| p.is_empty())
    }

    /// The list of symbols of `standards` ([`Standards::list`]) without a new vector: every
    /// lookup of a symbol asks.
    fn listed(standards: &Standards) -> impl Iterator<Item = &str> {
        let own = standards.kinds.get(SYMBOL).unwrap_or(&standards.order);
        own.iter().enumerate().filter(move |(i, s)| *s != GENERAL && !own[..*i].contains(*s)).map(|(_, s)| s.as_str()).chain(std::iter::once(GENERAL))
    }

    fn pins_of<'a>(standards: &'a Standards, list: &'a [String]) -> impl Iterator<Item = (&'a String, &'a String)> {
        standards.pins.get(SYMBOL).into_iter().flatten().filter(move |(_, s)| list.contains(*s))
    }

    pub fn of(standards: &Standards) -> SymbolStandards {
        let list: Vec<String> = Self::listed(standards).map(str::to_string).collect();
        let pins = Self::pins_of(standards, &list).map(|(k, s)| (k.clone(), s.clone())).collect();
        let own = Self::held(standards, &list).map(|(s, symbols)| Own::of(s, symbols)).collect();
        SymbolStandards { list, pins, own }
    }

    /// The symbols `standards` hold for the standards of `list`, in its order.
    fn held<'a>(standards: &'a Standards, list: &'a [String]) -> impl Iterator<Item = (&'a str, &'a crate::model::symlib::SymbolList)> {
        let of = |s: &'a String| standards.libraries.get(s).map(|l| (s.as_str(), &l.symbol));
        list.iter().filter(|s| *s != GENERAL).filter_map(of).filter(|(_, symbols)| !symbols.is_empty())
    }

    /// The standard whose symbol of the project the key `key` (without scale and values) draws as and whether it is
    /// pinned there; `None` when a shipped symbol or General's own is drawn. `in_general`: General has the key.
    fn own(&self, key: &str, in_general: bool) -> Option<(&Own, bool)> {
        if self.own.is_empty() || symbols::alias(key).is_some() {
            return None;
        }
        let has = |s: &str| self.own.iter().find(|o| o.standard == s && o.defs.contains_key(key));
        if let Some(pin) = self.pins.get(key) {
            if let Some(own) = has(pin) {
                return Some((own, true));
            }
            if symbols::drawing(pin, key).is_some() || (pin == GENERAL && in_general) {
                return None;
            }
        }
        for s in &self.list {
            if let Some(own) = has(s) {
                return Some((own, false));
            }
            if symbols::drawing(s, key).is_some() {
                return None;
            }
        }
        None
    }

    /// The standard whose symbol of the project the shipped or user key `key` draws as ([`SymbolStandards::own`]).
    pub fn own_standard(&self, key: &str, in_general: bool) -> Option<(&str, bool)> {
        self.own(library_key(key), in_general).map(|(own, pinned)| (own.standard.as_str(), pinned))
    }

    /// Whether both resolve every symbol alike: the same list, pins and symbols of the project.
    pub fn same(&self, other: &Self) -> bool {
        let own = |s: &Own, o: &Own| s.standard == o.standard && s.made.list.same_snapshot(&o.made.list);
        self.list == other.list && self.pins == other.pins && self.own.len() == other.own.len() && self.own.iter().zip(&other.own).all(|(s, o)| own(s, o))
    }

    fn is_of(&self, standards: &Standards) -> bool {
        self.list.iter().map(String::as_str).eq(Self::listed(standards)) && self.pins.iter().eq(Self::pins_of(standards, &self.list))
            && self.own.iter().map(|o| o.standard.as_str()).eq(Self::held(standards, &self.list).map(|(s, _)| s))
            && self.own.iter().zip(Self::held(standards, &self.list)).all(|(o, (_, symbols))| o.made.list.same_snapshot(symbols))
    }

    /// The standard the shipped symbol `key` resolves from, its drawing and whether it is
    /// pinned there; `None` for a key no standard of the list draws (and for a user symbol). A symbol the project holds
    /// for a standard is asked for before ([`SymbolStandards::own_standard`]).
    pub fn resolve(&self, key: &str) -> Option<(&'static str, &'static SymbolDef, bool)> {
        if let Some((standard, _)) = symbols::alias(key) {
            return symbols::builtin(key).map(|d| (standard, d, true));
        }
        if let Some((standard, def)) = self.pins.get(key).and_then(|s| symbols::drawing(s, key)) {
            return Some((standard, def, true));
        }
        self.list.iter().find_map(|s| symbols::drawing(s, key)).map(|(standard, def)| (standard, def, false))
    }
}

/// The standard the shipped symbol `key` resolves from with the list `standards` (`None`:
/// without a list), whether it is pinned there and its drawing. A symbol the project holds for a standard is asked for
/// before ([`SymbolStandards::own_standard`]).
pub fn resolve(standards: Option<&SymbolStandards>, key: &str) -> Option<(&'static str, &'static SymbolDef, bool)> {
    if key.starts_with(PREFIX) {
        return None;
    }
    let key = library_key(key);
    if let Some(found) = standards.and_then(|s| s.resolve(key)) {
        return Some(found);
    }
    let def = symbols::builtin(key)?;
    let standard = match symbols::alias(key) {
        Some((standard, _)) => standard,
        None => symbols::standards_of(key).first().copied().unwrap_or(GENERAL),
    };
    Some((standard, def, symbols::alias(key).is_some()))
}

/// The symbols a project can place: the built-in ones and its user symbols. A cheap
/// snapshot without a borrow of the project (for loops that change the project).
#[derive(Clone, Default)]
pub struct Symbols {
    pub user: Option<Defs>,
    pub made: Arc<Made>,
    /// The project's list of standards for symbols; `None`: without a list.
    pub standards: Option<Arc<SymbolStandards>>,
}

impl Symbols {
    /// Whether both tables share the same immutable definition snapshot.
    pub fn same_snapshot(&self, other: &Self) -> bool {
        let user = match (&self.user, &other.user) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            _ => false,
        };
        let standards = match (&self.standards, &other.standards) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            _ => false,
        };
        user && standards
    }

    pub fn get(&self, key: &str) -> Option<SymbolRef> {
        if let Some(standards) = self.standards.as_deref().filter(|s| !s.own.is_empty()) {
            let library = library_key(key);
            if let Some((own, _)) = standards.own(library, self.user.as_ref().is_some_and(|u| u.contains_key(library))) {
                return made_of(&own.defs, &own.made, key);
            }
        }
        if let Some(d) = self.standards.as_deref().and_then(|s| s.resolve(key)) {
            return Some(SymbolRef::Builtin(d.1));
        }
        if let Some(d) = symbols::builtin_plain(key) {
            return Some(SymbolRef::Builtin(d));
        }
        if !key.starts_with(PREFIX) {
            return shipped_variant(self.standards.as_deref(), key);
        }
        made_of(self.user.as_ref()?, &self.made, key)
    }
}

/// The symbol `key` of the definitions `defs`, with its values and at its scale (kept in `made`).
fn made_of(defs: &Defs, made: &Made, key: &str) -> Option<SymbolRef> {
    if let Some(d) = defs.get(key) {
        return Some(SymbolRef::User(d.clone()));
    }
    let (base, factor) = scale_of(key);
    let def = match defs.get(base) {
        Some(d) => d.clone(),
        None => made.variant(base)?,
    };
    if base == key {
        return Some(SymbolRef::User(def));
    }
    let mut scaled = made.scaled.lock().unwrap_or_else(|e| e.into_inner());
    if scaled.len() >= MAX_SCALED && !scaled.contains_key(key) {
        scaled.clear();
    }
    let d = scaled.entry(key.to_string()).or_insert_with(|| Arc::new(scale_def(&def, factor, key)));
    Some(SymbolRef::User(d.clone()))
}

/// What of a symbol the project holds for a standard in place of a shipped one differs beside its drawing: the nets of the
/// pages that place it depend on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OtherThanShipped {
    pub key: String,
    pub standard: String,
    /// Other connection points, by designation, position or order: a placed symbol keeps its designations by their order.
    pub points: bool,
    /// Another function ([`Func`]).
    pub function: bool,
    /// Other bridges, internal points, fluid ports or directions at the same points.
    pub connections: bool,
}

/// The symbols of the standards that are drawn in place of a shipped one and differ from it in more than the drawing.
pub fn other_than_shipped(prj: &Project) -> Vec<OtherThanShipped> {
    let keys: BTreeSet<&str> = prj.standards.libraries.values().flat_map(|l| l.symbol.iter()).map(|u| u.key.as_str()).filter(|k| !k.is_empty() && !k.starts_with(PREFIX)).collect();
    if keys.is_empty() {
        return Vec::new();
    }
    let mut standards = prj.standards.of_symbols();
    standards.libraries.clear();
    let plain = Project { standards, ..Default::default() };
    let (table, shipped) = (prj.symbol_table(), plain.symbol_table());
    let point = |d: &SymbolDef, i: usize| d.pins.get(i).map(|p| (p.label.to_string(), (p.pos.x * 100.0).round() as i64, (p.pos.y * 100.0).round() as i64));
    let points = |d: &SymbolDef| -> Vec<_> { (0..d.pins.len()).filter_map(|i| point(d, i)).collect() };
    let joined = |d: &SymbolDef| {
        let bridges: BTreeSet<_> = d.bridges.iter().map(|&(a, b)| (point(d, a), point(d, b))).map(|(a, b)| if a <= b { (a, b) } else { (b, a) }).collect();
        let internal: BTreeSet<_> = (0..d.pins.len()).filter(|&i| d.pins[i].internal).map(|i| point(d, i)).collect();
        let ports: BTreeSet<_> = d.fluid_ports.iter().map(|(&i, kind)| (point(d, i), *kind)).collect();
        // The directions a junction joins and the sides a wire may come from decide which ends meet.
        let directions: BTreeSet<_> = d.pin_directions.iter().filter(|(_, mask)| **mask != 15).map(|(&i, mask)| (point(d, i), *mask)).collect();
        (bridges, internal, ports, d.directed_junction, directions)
    };
    keys.into_iter()
        .filter_map(|key| {
            let (standard, _) = table.standards.as_deref()?.own_standard(key, false)?;
            let (own, of) = (table.get(key)?, shipped.get(key)?);
            let other_points = own.pins.len() != of.pins.len() || points(&own) != points(&of);
            let connections = !other_points && joined(&own) != joined(&of);
            Some(OtherThanShipped { key: key.to_string(), standard: standard.to_string(), points: other_points, function: own.func != of.func, connections })
        })
        .filter(|d| d.points || d.function || d.connections)
        .collect()
}

/// That the symbol `key` keeps its connection points when `new` replaces `old`: designations, positions and order.
pub(crate) fn same_points(key: &str, old: &[(String, P)], new: &[(String, P)]) -> Result<(), String> {
    let missing = |from: &[(String, P)], of: &[(String, P)]| -> Vec<String> {
        from.iter().filter(|(label, at)| !of.iter().any(|(l, p)| l == label && (p.x - at.x).abs() < 0.01 && (p.y - at.y).abs() < 0.01)).map(|(label, at)| format!("{label} ({}, {})", at.x, at.y)).collect()
    };
    let (gone, added) = (missing(old, new), missing(new, old));
    if !gone.is_empty() || !added.is_empty() || old.len() != new.len() {
        let list = |points: Vec<String>| if points.is_empty() { "-".to_string() } else { points.join(", ") };
        return Err(tr_fmt!("The symbol {} would have other connection points than the one it replaces: missing {}; new {}. Give both the same designations and positions", key, list(gone), list(added)));
    }
    let moved = old.iter().zip(new).any(|((l, p), (label, at))| l != label || (p.x - at.x).abs() >= 0.01 || (p.y - at.y).abs() >= 0.01);
    if moved {
        let order = |points: &[(String, P)]| points.iter().map(|(label, at)| format!("{label} ({}, {})", at.x, at.y)).collect::<Vec<_>>().join(", ");
        return Err(tr_fmt!("The symbol {} would have its connection points in another order than the one it replaces: {} instead of {}. Give both the same order", key, order(new), order(old)));
    }
    Ok(())
}

/// Refuses a change of the standards from `before` to `after` in which a symbol the project holds for a standard takes
/// the place of one with other connection points, or gives it back: wires end at the points of a placed symbol, which
/// have to stay. The points are compared by designation and position, and by their order, by which a placed symbol keeps
/// its designations; the first symbol is named with those that differ.
pub fn refuse_other_points(before: &Project, after: &Project) -> Result<(), String> {
    let held = |prj: &Project| -> BTreeSet<String> { prj.standards.libraries.values().flat_map(|l| l.symbol.iter()).map(|u| u.key.clone()).collect() };
    let mut keys = held(before);
    keys.append(&mut held(after));
    if keys.is_empty() {
        return Ok(());
    }
    let (was, is) = (before.symbol_table(), after.symbol_table());
    for key in keys.iter().filter(|k| !k.is_empty()) {
        let (Some(old), Some(new)) = (was.get(key), is.get(key)) else { continue };
        let points = |d: &SymbolDef| -> Vec<(String, P)> { d.pins.iter().map(|p| (p.label.to_string(), p.pos)).collect() };
        same_points(key, &points(&old), &points(&new))?;
    }
    Ok(())
}

impl PartialEq for SymbolCache {
    /// Caches never make projects differ.
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for SymbolCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SymbolCache")
    }
}

/// `name`, or with the first free number after it (`Heater (copy) 2`) when a symbol of the library `library` has it
/// already: the names of the symbols of a library stay apart in the lists, as their keys do.
pub fn unique_name(existing: &[UserSymbol], library: &str, name: &str) -> String {
    let name = name.trim();
    let taken = |n: &str| existing.iter().any(|u| u.library.trim() == library.trim() && u.name.trim() == n);
    if !taken(name) {
        return name.to_string();
    }
    (2..).map(|n| format!("{name} {n}")).find(|n| !taken(n)).unwrap_or_default()
}

/// A new unique key for a symbol name, e.g. `user:motor_starter_2`.
pub fn new_key(existing: &[UserSymbol], name: &str) -> String {
    let slug: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect::<String>()
        .split('_')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("_");
    let base = format!("{PREFIX}{}", if slug.is_empty() { "symbol" } else { &slug });
    let mut key = base.clone();
    let mut n = 2;
    while existing.iter().any(|u| u.key == key) {
        key = format!("{base}_{n}");
        n += 1;
    }
    key
}

/// Editable copy of a built-in (or other) symbol.
pub fn from_def(def: &SymbolDef, existing: &[UserSymbol]) -> UserSymbol {
    let name = unique_name(existing, "User", &format!("{} (copy)", def.name));
    if let Some(source) = symbols::source_of(def) {
        // One with inputs is copied with them, not as its values draw it.
        return UserSymbol { key: new_key(existing, &name), based_on: source.key.clone(), name, library: "User".into(), letter: def.letter.into(), category: None, function_kind: None, latching: false, ..source.clone() };
    }
    UserSymbol {
        key: new_key(existing, &name),
        ema_revision: None,
        source_data: None,
        based_on: def.key.to_string(),
        name,
        library: "User".into(),
        sort_key: String::new(),
        number: String::new(),
        letter: def.letter.into(),
        class: existing.iter().find(|u| u.key == def.key).map(|u| u.class.clone()).unwrap_or_default(),
        func: def.func,
        single_line: def.category == Category::SingleLine,
        domain: match def.category {
            Category::Fluid => SymbolDomain::Fluid,
            Category::Process => SymbolDomain::Process,
            _ => SymbolDomain::Electrical,
        },
        plc_point: def.plc_point,
        plc_channel: def.plc_channel.clone(),
        plc_channels: def.plc_channels.clone(),
        inputs: Vec::new(),
        default_label: def.default_label.into(),
        default_function_text: existing.iter().find(|u| u.key == def.key).map(|u| u.default_function_text.clone()).unwrap_or_default(),
        default_values: existing.iter().find(|u| u.key == def.key).map(|u| u.default_values.clone()).unwrap_or_default(),
        auto_number: def.auto_number,
        show_tag: def.show_tag,
        show_pin_labels: def.show_pin_labels,
        prims: def.prims.clone(),
        pins: def.pins.iter().map(|x| UserPin { pos: x.pos, label: x.label.into(), internal: x.internal, when: String::new() }).collect(),
        fluid_ports: def.fluid_ports.clone(),
        pin_directions: def.pin_directions.clone(),
        pin_label_sides: def.pin_label_sides.clone(),
        directed_junction: def.directed_junction,
        bridges: def.bridges.clone(),
        category: None,
        function_kind: None,
        latching: false,
        retired: false,
    }
}

/// The placed symbols, those of inactive options too: they need their definition when the option is active again.
fn placed(prj: &Project) -> impl Iterator<Item = &crate::model::SymbolInst> {
    prj.pages.iter().flat_map(|pg| pg.symbols.iter()).chain(prj.switched_off().flat_map(|item| item.symbols()))
}

/// Number of placed instances of a symbol, at any scale.
pub fn usage(prj: &Project, key: &str) -> usize {
    placed(prj).filter(|s| library_key(&s.sym) == key).count()
}

/// The number of placed instances of every symbol the pages use, at any scale ([`usage`] of all of them in one
/// pass): the keys of user and built-in symbols alike.
pub fn usage_counts(prj: &Project) -> HashMap<String, usize> {
    let mut counts = HashMap::new();
    for s in placed(prj) {
        *counts.entry(library_key(&s.sym).to_string()).or_insert(0) += 1;
    }
    counts
}

/// The key of the user symbol of `prj` that a symbol selected on page `page` is placed
/// with, if any: the first selected symbol of the page decides, and a placed key with a
/// scale (`user:di@0.5`) gives the key of its definition. A built-in symbol and a user
/// symbol that is gone from the project give `None`.
pub fn selected(prj: &Project, page: usize, selection: &BTreeSet<u64>) -> Option<String> {
    let s = prj.pages.get(page)?.symbols.iter().find(|s| selection.contains(&s.id))?;
    let key = library_key(&s.sym);
    prj.symbols.iter().any(|u| u.key == key).then(|| key.to_string())
}

/// Adds or replaces symbols of a library file; returns (added, replaced). A library `list` has
/// keeps its manual order, the new symbols follow by name; a new library brings its own order.
pub fn merge(list: &mut Vec<UserSymbol>, lib: SymbolLibrary) -> (usize, usize) {
    let (mut added, mut replaced) = (0, 0);
    let own: HashSet<String> = list.iter().map(|u| u.library.clone()).collect();
    for mut u in lib.symbols {
        if own.contains(&u.library) {
            u.sort_key.clear();
        }
        if !u.key.starts_with(PREFIX) {
            u.key = new_key(list, &u.name);
        }
        match list.iter_mut().find(|x| x.key == u.key) {
            Some(x) => {
                x.replace_with(u);
                replaced += 1;
            }
            None => {
                list.push(u);
                added += 1;
            }
        }
    }
    (added, replaced)
}

/// Problems that make a symbol unusable or awkward to connect.
pub fn problems(u: &UserSymbol) -> Vec<String> {
    let mut v = Vec::new();
    if u.name.trim().is_empty() {
        v.push(tr("The symbol has no name.").into());
    }
    if u.pins.is_empty() && !matches!(u.func, Func::Overview | Func::Graphic) {
        v.push(tr("The symbol has no connection points.").into());
    }
    for (i, a) in u.pins.iter().enumerate() {
        if a.pos.x % GRID != 0.0 || a.pos.y % GRID != 0.0 {
            v.push(tr_fmt!("Connection point {} is not on the {} mm grid.", i + 1, GRID));
        }
        if u.pins[..i].iter().any(|b| b.pos.same(a.pos)) {
            v.push(tr_fmt!("Connection point {} lies on another one.", i + 1));
        }
    }
    if u.func.has_tag() && u.letter.trim().is_empty() {
        v.push(tr("No identifying letter for the device tag.").into());
    }
    v.extend(inputs::problems(u));
    v
}

/// Item of a symbol under the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Prim(usize),
    Pin(usize),
}

/// Distance from `q` to a graphic primitive.
pub fn prim_distance(prim: &Prim, q: P) -> f32 {
    match prim {
        Prim::Image { corners, .. } | Prim::PartPicture { corners, .. } => {
            if inside_polygon(corners, q) { 0.0 } else {
                (0..4).map(|i| dist_to_segment(q, corners[i], corners[(i + 1) % 4])).fold(f32::INFINITY, f32::min)
            }
        }
        Prim::Line { a, b, .. } => dist_to_segment(q, *a, *b),
        Prim::Poly { pts, closed, fill, .. } | Prim::Path {pts,closed,fill,..} => {
            let mut d = pts.windows(2).map(|s| dist_to_segment(q, s[0], s[1])).fold(f32::INFINITY, f32::min);
            if *closed && pts.len() > 2 {
                d = d.min(dist_to_segment(q, pts[pts.len() - 1], pts[0]));
                if *fill && inside_polygon(pts, q) {
                    d = 0.0;
                }
            }
            d
        }
        Prim::Circle { c, r, fill, .. } => {
            let d = (q.dist(*c) - r).abs();
            if *fill && q.dist(*c) <= *r { 0.0 } else { d }
        }
        Prim::Text { pos, text, size, anchor, angle, width_factor, .. } => {
            let (s,c) = angle.unwrap_or_default().to_radians().sin_cos();
            let d = q - *pos;
            text_distance(*pos, text, *size, crate::model::width_factor(*width_factor), *anchor, *pos + p(c*d.x-s*d.y,s*d.x+c*d.y))
        }
        Prim::Field { pos, size, anchor, kind, angle } => {
            let (s, c) = angle.unwrap_or_default().to_radians().sin_cos();
            let d = q - *pos;
            text_distance(*pos, field_sample(kind), *size, 1.0, *anchor, *pos + p(c * d.x - s * d.y, s * d.x + c * d.y))
        }
        Prim::PropertyBlock(block) => {
            let (sin, cos) = block.angle.to_radians().sin_cos();
            (0..block.rows.len()).map(|i| {
                let pos = block.row_pos(i, block.rows.len());
                let delta = q - pos;
                text_distance(pos, "…", block.size, 1.0, block.anchor, pos + p(cos * delta.x - sin * delta.y, sin * delta.x + cos * delta.y))
            }).fold(f32::INFINITY, f32::min)
        }
        Prim::When { draw, .. } => prim_distance(draw, q),
    }
}

/// The text a field shows in a symbol, where no device gives its value.
fn field_sample(kind: &FieldKind) -> &'static str {
    if matches!(kind, FieldKind::Tag | FieldKind::TagName | FieldKind::Product(_)) { "-K1" } else { "1" }
}

/// The box around a text of `size` at `pos`, turned by `angle` (its height is the size, its width the letters).
fn text_extent(pos: P, text: &str, size: f32, factor: f32, anchor: Anchor, angle: f32) -> R {
    let w = text.chars().count().max(1) as f32 * size * factor * crate::text::LETTER;
    let x0 = match anchor {
        Anchor::Left => 0.0,
        Anchor::Center => -w / 2.0,
        Anchor::Right => -w,
    };
    let mut b = R::nothing();
    for corner in R::from_points(p(x0, -size * 0.6), p(x0 + w, size * 0.6)).corners() {
        b.extend(pos + corner.turned(angle));
    }
    b
}

/// The extent of a graphic, and of a text, field or property block as the box of its texts.
fn prim_extent(prim: &Prim) -> R {
    match prim {
        Prim::Text { pos, text, size, anchor, angle, width_factor, .. } => text_extent(*pos, text, *size, crate::model::width_factor(*width_factor), *anchor, angle.unwrap_or_default()),
        Prim::Field { pos, size, anchor, kind, angle } => text_extent(*pos, field_sample(kind), *size, 1.0, *anchor, angle.unwrap_or_default()),
        Prim::PropertyBlock(block) => block.rows.iter().enumerate().fold(R::nothing(), |mut b, (i, row)| {
            let sample = match row {
                symbols::BlockRow::Property(name) => name.as_str(),
                symbols::BlockRow::Text(text) => text.as_str(),
                symbols::BlockRow::Field(kind) => field_sample(kind),
            };
            b.union(text_extent(block.row_pos(i, block.rows.len()), sample, block.size, 1.0, block.anchor, block.angle));
            b
        }),
        Prim::When { draw, .. } => prim_extent(draw),
        _ => symbols::prim_bounds(prim),
    }
}

fn text_distance(pos: P, text: &str, size: f32, factor: f32, anchor: Anchor, q: P) -> f32 {
    let w = text.chars().count().max(1) as f32 * size * factor * crate::text::LETTER;
    let x0 = match anchor {
        Anchor::Left => pos.x,
        Anchor::Center => pos.x - w / 2.0,
        Anchor::Right => pos.x - w,
    };
    let dx = (x0 - q.x).max(q.x - (x0 + w)).max(0.0);
    let dy = ((q.y - pos.y).abs() - size * 0.6).max(0.0);
    (dx * dx + dy * dy).sqrt()
}

/// Pins first (they are small), then the nearest graphic within `tol`.
pub fn hit(u: &UserSymbol, q: P, tol: f32) -> Option<Hit> {
    if let Some(i) = u.pins.iter().position(|x| x.pos.dist(q) <= tol.max(1.0)) {
        return Some(Hit::Pin(i));
    }
    u.prims
        .iter()
        .enumerate()
        .map(|(i, prim)| (i, prim_distance(prim, q)))
        .filter(|(_, d)| *d <= tol)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| Hit::Prim(i))
}

/// The pins and graphics in the window `w`: those inside it, or with `crossing` those it touches
/// (a window dragged from right to left). A text, field or property block counts by its box.
pub fn within(u: &UserSymbol, w: R, crossing: bool) -> Vec<Hit> {
    let pins = u.pins.iter().enumerate().filter(|(_, pin)| w.contains(pin.pos)).map(|(i, _)| Hit::Pin(i));
    let prims = u.prims.iter().enumerate().filter_map(|(i, prim)| {
        let b = prim_extent(prim);
        if !b.is_valid() {
            return None;
        }
        let taken = if crossing { b.min.x <= w.max.x && b.max.x >= w.min.x && b.min.y <= w.max.y && b.max.y >= w.min.y } else { w.contains_rect(&b) };
        taken.then_some(Hit::Prim(i))
    });
    pins.chain(prims).collect()
}

/// Every pin and graphic of `u`, texts included: what Select all takes.
pub fn all(u: &UserSymbol) -> Vec<Hit> {
    (0..u.pins.len()).map(Hit::Pin).chain((0..u.prims.len()).map(Hit::Prim)).collect()
}

/// The extent of a pin or graphic of `u`; `None` when it has none.
pub fn hit_bounds(u: &UserSymbol, h: Hit) -> Option<R> {
    let b = match h {
        Hit::Pin(i) => u.pins.get(i).map(|pin| R::from_points(pin.pos, pin.pos))?,
        Hit::Prim(i) => u.prims.get(i).map(prim_extent)?,
    };
    b.is_valid().then_some(b)
}

/// Moves a pin or graphic of `u` by `d`.
pub fn translate_hit(u: &mut UserSymbol, h: Hit, d: P) {
    match h {
        Hit::Pin(i) if i < u.pins.len() => u.pins[i].pos = u.pins[i].pos + d,
        Hit::Prim(i) if i < u.prims.len() => translate(&mut u.prims[i], d),
        _ => {}
    }
}

/// The edges and middles a selection is aligned to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Right,
    Top,
    Bottom,
    HCentre,
    VCentre,
}

/// Moves the other elements of `group` to the edge or middle of its first element, the reference,
/// which stays where it is.
pub fn align(u: &mut UserSymbol, group: &[Hit], how: Align) {
    let items: Vec<(Hit, R)> = group.iter().filter_map(|&h| hit_bounds(u, h).map(|b| (h, b))).collect();
    let Some(&(reference, all)) = items.first() else {
        return;
    };
    for (h, b) in items.into_iter().filter(|(h, _)| *h != reference) {
        let d = match how {
            Align::Left => p(all.min.x - b.min.x, 0.0),
            Align::Right => p(all.max.x - b.max.x, 0.0),
            Align::Top => p(0.0, all.min.y - b.min.y),
            Align::Bottom => p(0.0, all.max.y - b.max.y),
            Align::HCentre => p(all.center().x - b.center().x, 0.0),
            Align::VCentre => p(0.0, all.center().y - b.center().y),
        };
        translate_hit(u, h, d);
    }
}

/// Spaces the elements of `group` evenly along `x` (or `y`), keeping the outermost two.
pub fn distribute(u: &mut UserSymbol, group: &[Hit], vertical: bool) {
    let span = |b: &R| if vertical { (b.min.y, b.max.y) } else { (b.min.x, b.max.x) };
    let mut items: Vec<(Hit, R)> = group.iter().filter_map(|&h| hit_bounds(u, h).map(|b| (h, b))).collect();
    if items.len() < 3 {
        return;
    }
    items.sort_by(|a, b| (span(&a.1).0 + span(&a.1).1).total_cmp(&(span(&b.1).0 + span(&b.1).1)));
    let first = span(&items[0].1).0;
    let last = span(&items[items.len() - 1].1).1;
    let sizes: f32 = items.iter().map(|(_, b)| span(b).1 - span(b).0).sum();
    let gap = (last - first - sizes) / (items.len() - 1) as f32;
    let mut at = first;
    for (h, b) in items {
        let (lo, hi) = span(&b);
        let d = if vertical { p(0.0, at - lo) } else { p(at - lo, 0.0) };
        translate_hit(u, h, d);
        at += hi - lo + gap;
    }
}

/// Spaces the middles of the elements of `group` evenly along `x` (or `y`), keeping the outermost two.
pub fn distribute_centres(u: &mut UserSymbol, group: &[Hit], vertical: bool) {
    let middle = |b: &R| if vertical { b.center().y } else { b.center().x };
    let mut items: Vec<(Hit, f32)> = group.iter().filter_map(|&h| hit_bounds(u, h).map(|b| (h, middle(&b)))).collect();
    if items.len() < 3 {
        return;
    }
    items.sort_by(|a, b| a.1.total_cmp(&b.1));
    let first = items[0].1;
    let step = (items[items.len() - 1].1 - first) / (items.len() - 1) as f32;
    for (i, (h, at)) in items.into_iter().enumerate() {
        let d = first + step * i as f32 - at;
        translate_hit(u, h, if vertical { p(0.0, d) } else { p(d, 0.0) });
    }
}

/// Where [`reorder`] takes the graphics of a selection, and [`stacked`] items of any list: later ones are drawn over
/// earlier ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Front,
    /// Over the next graphic that overlaps the selection.
    Forward,
    /// Under the next graphic that overlaps the selection.
    Backward,
    Back,
}

/// The drawing order of `count` items, by their old index, after `chosen` moved in it; they keep the order among
/// themselves. `overlap` tells whether two items cover each other: a step passes the next one that does.
pub fn stacked(count: usize, chosen: impl Fn(usize) -> bool, overlap: impl Fn(usize, usize) -> bool, to: Order) -> Vec<usize> {
    let mut order: Vec<usize> = (0..count).collect();
    // Backwards is forwards in the list the other way round.
    let back = matches!(to, Order::Backward | Order::Back);
    if back {
        order.reverse();
    }
    // The chosen ones before each place: gone through once, however long the list is.
    let mut before: Vec<usize> = Vec::new();
    let mut target = None;
    for (at, &i) in order.iter().enumerate() {
        if chosen(i) {
            before.push(i);
        } else if !before.is_empty() {
            match to {
                Order::Front | Order::Back => target = Some(at),
                Order::Forward | Order::Backward if before.iter().any(|&c| overlap(c, i)) => {
                    target = Some(at);
                    break;
                }
                Order::Forward | Order::Backward => {}
            }
        }
    }
    if let Some(at) = target {
        let (moved, mut rest): (Vec<usize>, Vec<usize>) = order[..=at].iter().partition(|&&i| chosen(i));
        rest.extend(moved);
        order.splice(..=at, rest);
    }
    if back {
        order.reverse();
    }
    order
}

/// Moves the graphics of `group` in the drawing order; they keep the order among themselves. Gives the new index of every
/// graphic by its old one. Connection points have no order: they are drawn over all graphics.
pub fn reorder(u: &mut UserSymbol, group: &[Hit], to: Order) -> Vec<usize> {
    let chosen: std::collections::BTreeSet<usize> = group.iter().filter_map(|h| if let Hit::Prim(i) = h { Some(*i) } else { None }).collect();
    let bounds: Vec<Option<R>> = (0..u.prims.len()).map(|i| hit_bounds(u, Hit::Prim(i))).collect();
    let overlap = |i: usize, j: usize| matches!((&bounds[i], &bounds[j]), (Some(a), Some(b)) if a.overlaps(b));
    let order = stacked(u.prims.len(), |i| chosen.contains(&i), overlap, to);
    let mut old: Vec<Option<Prim>> = std::mem::take(&mut u.prims).into_iter().map(Some).collect();
    u.prims = order.iter().filter_map(|&i| old[i].take()).collect();
    let mut new = vec![0; order.len()];
    for (at, i) in order.into_iter().enumerate() {
        new[i] = at;
    }
    new
}

/// Moves a primitive by `d`.
pub fn translate(prim: &mut Prim, d: P) {
    match prim {
        Prim::Image { corners, .. } | Prim::PartPicture { corners, .. } => {
            for q in corners { *q = *q + d; }
        }
        Prim::Line { a, b, .. } => {
            *a = *a + d;
            *b = *b + d;
        }
        Prim::Poly { pts, .. } | Prim::Path {pts,..} => pts.iter_mut().for_each(|q| *q = *q + d),
        Prim::Circle { c, .. } => *c = *c + d,
        Prim::Text { pos, .. } | Prim::Field { pos, .. } => *pos = *pos + d,
        Prim::PropertyBlock(block) => block.pos = block.pos + d,
        Prim::When { draw, .. } => translate(draw, d),
    }
}

/// Scales a graphic about the origin by `k` (> 0); its line widths stay, as those of a symbol are the same everywhere.
pub fn scale(prim: &mut Prim, k: f32) {
    match prim {
        Prim::Image { corners, .. } | Prim::PartPicture { corners, .. } => corners.iter_mut().for_each(|q| *q = *q * k),
        Prim::Line { a, b, .. } => {
            *a = *a * k;
            *b = *b * k;
        }
        Prim::Poly { pts, .. } | Prim::Path { pts, .. } => pts.iter_mut().for_each(|q| *q = *q * k),
        Prim::Circle { c, r, .. } => {
            *c = *c * k;
            *r *= k;
        }
        Prim::Text { pos, size, .. } | Prim::Field { pos, size, .. } => {
            *pos = *pos * k;
            *size *= k;
        }
        Prim::PropertyBlock(block) => {
            block.pos = block.pos * k;
            block.step = block.step * k;
            block.size *= k;
        }
        Prim::When { draw, .. } => scale(draw, k),
    }
}

/// Removes a pin and fixes the bridges that refer to pins after it.
pub fn remove_pin(u: &mut UserSymbol, i: usize) {
    if i >= u.pins.len() {
        return;
    }
    u.pins.remove(i);
    u.fluid_ports = u.fluid_ports.iter().filter(|(pin, _)| **pin != i).map(|(pin, kind)| (if *pin > i { *pin - 1 } else { *pin }, *kind)).collect();
    u.pin_directions = u.pin_directions.iter().filter(|(pin,_)|**pin!=i).map(|(pin,mask)|(if *pin>i {*pin-1}else{*pin},*mask)).collect();
    u.pin_label_sides = u.pin_label_sides.iter().filter(|(pin, _)| **pin != i).map(|(pin, side)| (if *pin > i { *pin - 1 } else { *pin }, *side)).collect();
    u.bridges.retain(|(a, b)| *a != i && *b != i);
    for (a, b) in &mut u.bridges {
        if *a > i {
            *a -= 1;
        }
        if *b > i {
            *b -= 1;
        }
    }
}

/// Next free numeric pin designation ("1", "2", …).
pub fn next_pin_label(u: &UserSymbol) -> String {
    let max = u.pins.iter().filter_map(|x| x.label.parse::<u32>().ok()).max().unwrap_or(0);
    (max + 1).to_string()
}

pub fn snap(q: P, step: f32) -> P {
    p((q.x / step).round() * step, (q.y / step).round() * step)
}

/// The symbol `key` of the project as a shipped symbol (roadmap 3.32), to be written by
/// `storage::library::shipped_symbol_file`: under the key `shipped_key` (none: [`shipped_key_of`]), without its
/// library, sort key and the built-in symbol it copies, in the category `category` (none: its own, else the one its
/// domain gives; never User symbols), of the function kind `function_kind` (none: its own, else that of the built-in
/// symbol it copies, whose class and latching it takes too when it has none). A key a shipped symbol has in another
/// standard than `standard` gives another drawing of it: with its connection points (designations and places), its
/// function kind and its class; General draws only keys no other standard has. Refused for a key `standard` draws already, an old key of a national set or of NFPA
/// ([`symbols::alias`]), one of a user symbol, a symbol with [`problems`] and a device symbol without a function kind.
pub fn shipped_symbol(prj: &Project, key: &str, shipped_key: Option<&str>, standard: &str, category: Option<Category>, function_kind: Option<openecraft_parts::FnKind>) -> Result<UserSymbol, String> {
    let mut symbol = prj.symbols.iter().find(|s| s.key == key).cloned().ok_or_else(|| tr_fmt!("No symbol {} in the project", key))?;
    let shipped_key = shipped_key.map(str::trim).filter(|k| !k.is_empty()).map_or_else(|| shipped_key_of(key), str::to_string);
    if !(shipped_key.starts_with(|c: char| c.is_ascii_lowercase()) && shipped_key.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')) {
        return Err(tr_fmt!("{} is no key of a shipped symbol: lowercase letters, digits and _", shipped_key));
    }
    if symbols::alias(&shipped_key).is_some() {
        return Err(tr_fmt!("A shipped symbol has the key {} already", shipped_key));
    }
    if symbols::drawing(standard, &shipped_key).is_some() {
        return Err(tr_fmt!("The standard {} has a drawing of {} already", standard, shipped_key));
    }
    if standard == GENERAL && symbols::builtin(&shipped_key).is_some() {
        return Err(tr_fmt!("{} is drawn in {} already: General holds the symbols no other standard draws", shipped_key, symbols::standards_of(&shipped_key).join(", ")));
    }
    if let Some(problem) = problems(&symbol).into_iter().next() {
        return Err(problem);
    }
    // Another drawing of a shipped key: a project that changes its standard keeps its wires and its functions.
    let mut function_kind = function_kind;
    if let Some(shipped) = symbols::builtin(&shipped_key) {
        let same = symbol.pins.len() == shipped.pins.len() && symbol.pins.iter().zip(&shipped.pins).all(|(a, b)| a.pos == b.pos && a.label == b.label);
        if !same {
            return Err(tr_fmt!("Another drawing of {} needs its connection points: the same designations in the same places", shipped_key));
        }
        let given = function_kind.or(symbol.function_kind);
        if let (Some(kind), Some(given)) = (symbols::iec_kind(&shipped_key), given) {
            // Both as the connection points make them: a 4-pole main switch is written as a 3-pole one.
            let points: Vec<&str> = symbol.pins.iter().map(|p| p.label.as_str()).collect();
            if given.for_points(points.iter().copied()) != kind.for_points(points.iter().copied()) {
                return Err(tr_fmt!("{} has the function kind {} in every standard, not {}", shipped_key, tr(kind.title()), tr(given.title())));
            }
        }
        // The kind as its first drawing names it.
        function_kind = symbols::iec_kind(&shipped_key).or(given);
        symbol.function_kind = function_kind;
        if let Some(class) = symbols::shipped_class(&shipped_key) {
            symbol.class = class.to_string();
        }
    }
    let category = category.or(symbol.category).unwrap_or_else(|| to_def(&symbol).category);
    if category == Category::User {
        return Err(tr("A shipped symbol needs a category of the Insert center other than User symbols").to_string());
    }
    let base = Some(symbol.based_on.as_str()).filter(|b| !b.is_empty());
    symbol.function_kind = function_kind.or(symbol.function_kind).or_else(|| base.and_then(symbols::iec_kind));
    // Devices of these categories have a function definition (parts and function templates).
    let device = matches!(category, Category::Coils | Category::Contacts | Category::Switches | Category::Sensors | Category::Protection | Category::Loads | Category::Measuring | Category::Power);
    if device && symbol.function_kind.is_none() {
        return Err(tr_fmt!("A shipped symbol of the category {} needs a function kind", category.title()));
    }
    if let Some(base) = base {
        if symbol.class.is_empty() {
            symbol.class = symbols::shipped_class(base).unwrap_or_default().to_string();
        }
        symbol.latching |= symbols::latching(base);
    }
    symbol.category = Some(category);
    symbol.key = shipped_key;
    symbol.library.clear();
    symbol.sort_key.clear();
    // A shipped symbol has its number in `item_schemes/symbols.tsv`.
    symbol.number.clear();
    symbol.based_on.clear();
    symbol.retired = false;
    Ok(symbol)
}

/// The key a symbol of the project `key` has as a shipped symbol by default: without [`PREFIX`], in lowercase,
/// every other character than a letter or digit a `_`.
pub fn shipped_key_of(key: &str) -> String {
    let key = key.strip_prefix(PREFIX).unwrap_or(key);
    key.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect()
}

#[cfg(test)]
mod tests;
