//! Function definitions: what a placed symbol represents (coil, NO contact, motor,
//! PLC input …). A definition gives the identifying letter, the default symbol and
//! connection point designations, default property values, the placement scheme
//! and which property groups apply. Built-in definitions cover the symbol library;
//! projects add their own reusable ones (also through property library files).

use openecraft_i18n::{tr, tr_fmt};
use crate::model::*;
use crate::parts::{FnKind, Part};
use crate::properties::Group;
use crate::symbols::{self, Func};
use std::sync::OnceLock;
pub use crate::model::functions::{builtin, builtin_def, get, kind_of, FnCategory, FunctionDef};
use crate::model::functions::{ROWS, THROUGH};

impl FnCategory {
    pub const ALL: [FnCategory; 21] = [
        FnCategory::Relays,
        FnCategory::Contacts,
        FnCategory::Switches,
        FnCategory::Sensors,
        FnCategory::Protection,
        FnCategory::Motors,
        FnCategory::Drives,
        FnCategory::Signal,
        FnCategory::Measuring,
        FnCategory::PowerSupply,
        FnCategory::Installation,
        FnCategory::Terminals,
        FnCategory::Plugs,
        FnCategory::Plc,
        FnCategory::Passive,
        FnCategory::Semiconductors,
        FnCategory::BlackBox,
        FnCategory::Potentials,
        FnCategory::Fluid,
        FnCategory::Process,
        FnCategory::General,
    ];

    pub fn title(self) -> &'static str {
        match self {
            FnCategory::Relays => tr("Relays, contactors"),
            FnCategory::Contacts => tr("Contacts"),
            FnCategory::Switches => tr("Switches, pushbuttons"),
            FnCategory::Sensors => tr("Sensors"),
            FnCategory::Protection => tr("Protective devices"),
            FnCategory::Motors => tr("Motors"),
            FnCategory::Drives => tr("Drives"),
            FnCategory::Signal => tr("Signal devices"),
            FnCategory::Measuring => tr("Measuring instruments"),
            FnCategory::PowerSupply => tr("Power supplies, transformers"),
            FnCategory::Installation => tr("Installation devices"),
            FnCategory::Terminals => tr("Terminals"),
            FnCategory::Plugs => tr("Plugs"),
            FnCategory::Plc => tr("PLC"),
            FnCategory::Passive => tr("Passive components"),
            FnCategory::Semiconductors => tr("Semiconductor components"),
            FnCategory::BlackBox => tr("Black boxes"),
            FnCategory::Potentials => tr("Potentials, interruption points"),
            FnCategory::Fluid => tr("Fluid power"),
            FnCategory::Process => tr("Process engineering"),
            FnCategory::General => tr("General"),
        }
    }

    /// Property groups that apply besides the common ones ([`Group::is_common`]).
    pub fn groups(self) -> &'static [Group] {
        use Group::*;
        match self {
            FnCategory::Relays => &[Electrical, Control, Contacts, Safety],
            FnCategory::Contacts => &[Electrical, Contacts],
            FnCategory::Switches => &[Electrical, Contacts, Signal, Safety],
            FnCategory::Sensors => &[Electrical, Sensor, Communication, Safety, Process],
            FnCategory::Protection => &[Electrical, Protection, Contacts],
            FnCategory::Motors => &[Electrical, Motor],
            FnCategory::Drives => &[Electrical, Drive, Communication, Safety],
            FnCategory::Signal => &[Electrical, Signal],
            FnCategory::Measuring => &[Electrical, Sensor, PowerSupply],
            FnCategory::PowerSupply => &[Electrical, PowerSupply],
            FnCategory::Installation | FnCategory::Terminals | FnCategory::Plugs | FnCategory::Passive | FnCategory::Semiconductors | FnCategory::Potentials => &[Electrical],
            FnCategory::Plc => &[Electrical, Plc, Communication, Safety],
            FnCategory::Fluid => &[Electrical, Control, Fluid],
            FnCategory::Process => &[Process, Fluid, Sensor],
            FnCategory::BlackBox | FnCategory::General => &Group::ALL,
        }
    }
}

impl FunctionDef {
    pub fn title(&self) -> String {
        match self.builtin.then(|| ROWS.iter().find(|r| r.0 == self.key)).flatten() {
            Some(r) => tr(r.1).to_string(),
            None => self.name.clone(),
        }
    }

    pub fn pin_list(&self) -> Vec<String> {
        self.pins.split_whitespace().map(String::from).collect()
    }

    /// The pairs of connection points the current passes through ([`FunctionDef::through`])
    /// on the placed symbol `symbol`: its own, else (a built-in definition, or one stored
    /// before it declared them) those of the built-in definition of the placed symbol.
    /// Those of a protective device only carry the potential on ([`declares_pairs`](Self::declares_pairs)).
    pub fn through_pairs<'a>(&'a self, symbol: &str) -> impl Iterator<Item = (&'a str, &'a str)> {
        through_tokens(self.through_text(symbol)).filter_map(|p| p.split_once(':')).filter(|(a, b)| !a.is_empty() && !b.is_empty())
    }

    /// The pairs that apply to the definition's own symbol and whether they are inherited:
    /// without pairs of its own (a built-in definition, or one stored before it declared
    /// them) it takes those of the built-in definition of the symbol it is placed on.
    pub fn through_effective(&self) -> (&str, bool) {
        (self.through_text(&self.symbol), self.through.is_none() && self.declares_pairs())
    }

    fn through_text(&self, symbol: &str) -> &str {
        match &self.through {
            _ if !self.declares_pairs() => "",
            Some(own) => own,
            None if passes_through(self.kind) => builtin_through(symbol),
            None => library_poles(symbol).map_or("", |p| p.0.as_str()),
        }
    }

    /// Whether the pairs of the definition are read: those of a meter or generic function by
    /// the calculations, the simulation and the potentials ([`passes_through`]), those of a
    /// function that passes the potential on by the potentials only.
    pub fn declares_pairs(&self) -> bool {
        passes_through(self.kind) || passes_potential_by_default(self.kind) || self.passes_potential()
    }

    /// The potential continues through the poles of the function ([`FunctionDef::pass_potential`]):
    /// as set on the definition, else as its kind has it ([`passes_potential_by_default`]).
    pub fn passes_potential(&self) -> bool {
        self.pass_potential.unwrap_or_else(|| passes_potential_by_default(self.kind))
    }
}

/// Whether the potential continues through the poles of a function of the kind unless its
/// definition says otherwise: protective devices, main switches and main contacts, the
/// primary of a current transformer and meters (through the pairs the current passes
/// through); the wire after a circuit breaker is still L1 for the reader.
pub fn passes_potential_by_default(kind: FnKind) -> bool {
    use FnKind as K;
    matches!(
        kind,
        K::Breaker1 | K::Breaker2 | K::Breaker3 | K::Breaker4 | K::ResidualCurrent | K::MotorProtection | K::Overload | K::Fuse | K::Fuse3 | K::Disconnector3 | K::Disconnector4 | K::MainContacts3 | K::MainContacts4 | K::MainContact | K::CurrentTransformer | K::Meter
    )
}

/// Whether a function of the kind opens and closes the poles it passes the potential through in
/// operation: main switches and main contacts, not protective devices and meters.
pub fn switches(kind: FnKind) -> bool {
    use FnKind as K;
    matches!(kind, K::Disconnector3 | K::Disconnector4 | K::MainContacts3 | K::MainContacts4 | K::MainContact)
}

/// The pole pairs of the built-in definitions that pass the potential on
/// ([`passes_potential_by_default`]), by the marks the poles of protective and switching
/// devices carry: of these each symbol has those that name two of its connection points.
const POLES: &[(&str, &str)] = &[
    ("1", "2"),
    ("3", "4"),
    ("5", "6"),
    ("7", "8"),
    ("N", "N'"),
    ("L", "L'"),
    ("L1", "L1'"),
    ("L2", "L2'"),
    ("L3", "L3'"),
    ("L1", "T1"),
    ("L2", "T2"),
    ("L3", "T3"),
    ("1/L1", "2/T1"),
    ("3/L2", "4/T2"),
    ("5/L3", "6/T3"),
];

/// Whether a function of the kind is a consumer between the potentials at its connection points: not a device that
/// makes another voltage of them (power supplies, transformers, drives).
pub fn consumes(kind: FnKind) -> bool {
    use FnKind as K;
    matches!(kind, K::Motor3 | K::Motor1 | K::MotorDc | K::Heater | K::SocketOutlet | K::Coil | K::Valve | K::Brake | K::Signal)
}

/// The [`POLES`] of a symbol: as [`FunctionDef::through`] writes them, and the other side of
/// each connection point.
type SymbolPoles = (String, Vec<Option<usize>>);

/// The poles of a symbol of the library.
fn library_poles(symbol: &str) -> Option<&'static SymbolPoles> {
    static FITTED: OnceLock<std::collections::HashMap<&'static str, SymbolPoles>> = OnceLock::new();
    let fitted = FITTED.get_or_init(|| {
        let poles = |d: &symbols::SymbolDef| {
            let has = |label: &str| d.pins.iter().any(|p| p.label == label);
            let text = POLES.iter().filter(|p| has(p.0) && has(p.1)).map(|p| format!("{}:{}", p.0, p.1)).collect::<Vec<_>>().join(" ");
            (text, (0..d.pins.len()).map(|pin| pole_of(&d.pins, |p| p.label, pin)).collect())
        };
        symbols::library().iter().map(|d| (d.key, poles(d))).collect()
    });
    fitted.get(symbol)
}

/// The other side of the pole of `pin` by the [`POLES`], for a definition without pairs of its
/// own: they name the labels of the library symbol, so that other designations given to the
/// placed symbol do not matter, else the designations of the placed symbol.
pub fn builtin_pole(prj: &Project, s: &SymbolInst, pin: usize) -> Option<usize> {
    let by_label = match library_poles(&s.sym) {
        Some((_, poles)) => poles.get(pin).copied().flatten(),
        None => prj.symbol(&s.sym).and_then(|def| pole_of(&def.pins, |p| p.label, pin)),
    };
    by_label.or_else(|| pole_of(&s.pins, |p| p.as_str(), pin))
}

fn pole_of<T>(points: &[T], label: impl Fn(&T) -> &str, pin: usize) -> Option<usize> {
    let own = label(points.get(pin)?).trim();
    POLES.iter().find_map(|&(a, b)| {
        let other = if own == a {
            b
        } else if own == b {
            a
        } else {
            return None;
        };
        points.iter().position(|p| label(p).trim() == other)
    })
}

/// The pairs of the built-in definition of a symbol that name two of its connection points
/// (`wh_meter`: 1:2).
fn builtin_through(symbol: &str) -> &'static str {
    fitted_through(symbol).unwrap_or("")
}

/// [`builtin_through`] of a symbol whose built-in definition declares pairs, none for others.
fn fitted_through(symbol: &str) -> Option<&'static str> {
    static FITTED: OnceLock<Vec<(&'static str, String)>> = OnceLock::new();
    let fitted = FITTED.get_or_init(|| {
        let mut out = Vec::new();
        for r in ROWS {
            let Some(text) = THROUGH.iter().find(|t| t.0 == r.0).map(|t| t.1) else { continue };
            for &sym in r.5 {
                let labels: Vec<&str> = symbols::builtin(sym).map(|d| d.pins.iter().map(|p| p.label).collect()).unwrap_or_default();
                let fits = |p: &&str| p.split_once(':').is_some_and(|(a, b)| labels.contains(&a) && labels.contains(&b));
                out.push((sym, through_tokens(text).filter(fits).collect::<Vec<_>>().join(" ")));
            }
        }
        out
    });
    fitted.iter().find(|f| f.0 == symbol).map(|f| f.1.as_str())
}

/// Whether the calculations and the simulation follow the pairs a function of the kind
/// declares: only of one without a model of its own there (meters, generic functions);
/// switching, protective devices and loads keep theirs, the pairs of the first two carry
/// the potential on ([`FunctionDef::declares_pairs`]).
pub fn passes_through(kind: FnKind) -> bool {
    matches!(kind, FnKind::Meter | FnKind::Generic)
}

fn through_tokens(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| c.is_whitespace() || c == ',' || c == ';').filter(|t| !t.is_empty())
}

/// The connection points the pairs of a definition may name: its own designations, as many
/// as its symbol has connection points, else the labelled ones of its symbol; none without
/// either.
pub fn through_points(prj: &Project, d: &FunctionDef) -> Vec<String> {
    let symbol = (!d.symbol.is_empty()).then(|| prj.symbol(&d.symbol)).flatten();
    if !d.pins.trim().is_empty() {
        let mut points = d.pin_list();
        if let Some(sym) = symbol {
            points.truncate(sym.pins.len());
        }
        return points;
    }
    let Some(sym) = symbol else { return Vec::new() };
    // Unlabelled connection points cannot be named: the definition needs designations.
    sym.pins.iter().filter(|p| !p.label.is_empty()).map(|p| p.label.to_string()).collect()
}

/// Pairs of connection points the current passes through as written by the user (`1:2 3:4`,
/// separated by blanks, commas or semicolons) in the stored form `1:2 3:4`; refused: a
/// pair that is not two designations joined by one `:`, a connection point not among
/// `points`, a pair of one point and a point in two pairs.
pub fn check_through(text: &str, points: &[String]) -> Result<String, String> {
    let mut out = Vec::new();
    let mut seen = Vec::new();
    for t in through_tokens(text) {
        let mut sides = t.split(':');
        match (sides.next(), sides.next(), sides.next()) {
            (Some(a), Some(b), None) if !a.is_empty() && !b.is_empty() => {
                if let Some(p) = [a, b].into_iter().find(|p| !points.iter().any(|q| q == p)) {
                    return Err(tr_fmt!("The pairs the current passes through name connection point {}, which the definition does not have", p));
                }
                if a == b {
                    return Err(tr_fmt!("A pair the current passes through joins connection point {} to itself", a));
                }
                if let Some(p) = [a, b].into_iter().find(|p| seen.contains(p)) {
                    return Err(tr_fmt!("Connection point {} is in more than one pair the current passes through", p));
                }
                seen.extend([a, b]);
                out.push(t);
            }
            _ => return Err(tr("Write each pair of connection points the current passes through as 1:2, the pairs separated by blanks").into()),
        }
    }
    Ok(out.join(" "))
}

/// The pairs of a definition in their stored form, refused where they no longer fit `points`
/// ([`through_points`]); inherited ones (`None`) follow the symbol it is placed on. A definition
/// whose pairs are not read ([`FunctionDef::declares_pairs`]) keeps them as written, unused.
pub fn refit_through(d: &FunctionDef, points: &[String]) -> Result<Option<String>, String> {
    if !d.declares_pairs() {
        return Ok(d.through.clone());
    }
    d.through.as_deref().map(|t| check_through(t, points)).transpose()
}

/// The pairs of `d`, edited from `base` (the definition it was, or the one it is derived from):
/// pairs left as `base` had them, those of the built-in definition of its symbol, follow a
/// new symbol or new connection points as that symbol's built-in pairs, where its built-in
/// definition declares pairs; elsewhere they stay. Pairs that no longer fit are left to the
/// caller ([`refit_through`]) and are not used ([`fitting_pairs`]).
pub fn follow_through(base: &FunctionDef, d: &mut FunctionDef) {
    let moved = d.symbol != base.symbol || d.pins != base.pins;
    // Inherited pairs (`None`) keep following the symbol the definition is placed on.
    let builtin_pairs = fitted_through(&base.symbol).is_some_and(|f| base.through.as_deref() == Some(f));
    if let Some(fitted) = fitted_through(&d.symbol).filter(|_| moved && builtin_pairs && d.through == base.through) {
        d.through = Some(fitted.into());
    }
}

/// Whether the pairs of `d` apply: inherited ones, or its own where they fit its connection
/// points ([`through_points`]); pairs that do not fit are not used.
pub fn fitting_pairs(prj: &Project, d: &FunctionDef) -> bool {
    d.through.is_none() || check_through(d.through.as_deref().unwrap_or_default(), &through_points(prj, d)).is_ok()
}

/// The other end of the primary of a current transformer (P1 ↔ P2): the conductor
/// passes through it. A symbol of the project may show the secondary alone or first (S1 S2, k l): no conductor.
pub fn primary_partner(prj: &Project, s: &SymbolInst, pin: usize) -> Option<usize> {
    if pin >= 2 || s.pins.len() < 2 || prj.symbol_kind(&s.sym) != Some(FnKind::CurrentTransformer) {
        return None;
    }
    let def = prj.symbol(&s.sym)?;
    let secondary = def.pins.iter().take(2).any(|p| p.label.starts_with(['S', 's', 'k', 'l']));
    (!secondary).then(|| 1 - pin)
}

/// Property of a function: the conductor runs through the device in one piece ([`SymbolInst::conductor_passes`]).
pub const CONDUCTOR_PASSES: &str = "function.conductor_passes";

/// Property of a splice: the pairs of its connection points a conductor runs through uncut, e.g. `1:2` or `1:2 3:4`.
pub const CONTINUOUS_POINTS: &str = "function.continuous_points";

/// The other connection point of a pair the current passes through as the function
/// definition of the symbol declares them ([`FunctionDef::through`]:
/// a direct energy meter 1 ↔ 2 … N ↔ N'). A pair of its own names connection points by the
/// designations of the definition, without them by the labels of the symbol, as the
/// definition checks them ([`through_points`]); inherited pairs name the labels
/// of the placed symbol. The placed symbol's own designations do not matter, a pair to a
/// connection point the placed symbol lacks joins nothing, and pairs of its own that do not
/// fit the definition ([`fitting_pairs`]) join none. None for a kind with a model of its own
/// ([`passes_through`]), such as a circuit breaker: the calculations would follow it twice.
pub fn declared_partner(prj: &Project, s: &SymbolInst, pin: usize) -> Option<usize> {
    let d = meant_by(prj, s).filter(|d| passes_through(d.kind))?;
    pair_partner(prj, s, d, pin)
}

/// The other connection point of a pair of `d`, the definition of `s`, whatever its kind
/// ([`declared_partner`] says which names the pairs use).
pub fn pair_partner(prj: &Project, s: &SymbolInst, d: &FunctionDef, pin: usize) -> Option<usize> {
    if !fitting_pairs(prj, d) {
        return None;
    }
    let mut pairs = d.through_pairs(prj.origin_symbol(&s.sym)).peekable();
    pairs.peek()?;
    let def = prj.symbol(&s.sym)?;
    let index = |name: &str| {
        let i = if d.pins.trim().is_empty() || d.through.is_none() { def.pins.iter().position(|p| p.label == name) } else { d.pins.split_whitespace().position(|p| p == name) };
        i.filter(|&i| i < def.pins.len())
    };
    pairs.find_map(|(a, b)| {
        let (a, b) = (index(a)?, index(b)?);
        if a == pin {
            Some(b)
        } else if b == pin {
            Some(a)
        } else {
            None
        }
    })
}

/// The item number of a built-in definition.
pub fn number(key: &str) -> Option<&'static str> {
    ROWS.iter().find(|r| r.0 == key).map(|r| r.6)
}

/// All definitions: built-in, then the project's own.
pub fn all(prj: &Project) -> impl Iterator<Item = &FunctionDef> {
    builtin().iter().chain(prj.property_db.functions.iter())
}

/// Built-in definition a library symbol stands for (a symbol of a national set the one of
/// the IEC symbol it is drawn like).
pub fn default_for_symbol(prj: &Project, sym: &str) -> &'static FunctionDef {
    let iec = symbols::iec_equivalent(sym).unwrap_or_else(|| crate::symlib::library_key(sym));
    let by_list = ROWS.iter().position(|r| r.5.contains(&iec));
    let i = by_list.or_else(|| {
        let def = prj.symbol(sym)?;
        let key = match def.func {
            Func::Potential => "fn.potential",
            Func::Interruption => "fn.interruption",
            Func::Terminal => "fn.terminal",
            Func::Plug(_) => "fn.plug_pair",
            Func::Splice => "fn.splice",
            Func::Plc => match (def.analog_input(), def.digital_input()) {
                (Some(true), _) => "fn.plc_ai",
                (Some(false), _) => "fn.plc_ao",
                (None, Some(false)) => "fn.plc_do",
                (None, _) => "fn.plc_di",
            },
            _ => match crate::parts::kind_of_symbol(sym) {
                Some(kind) => return ROWS.iter().position(|r| r.3 == kind),
                None if def.category == symbols::Category::BlackBox => "fn.black_box",
                None => return None,
            },
        };
        ROWS.iter().position(|r| r.0 == key)
    });
    let generic = || builtin().iter().position(|d| d.key == "fn.generic").unwrap_or(0);
    &builtin()[i.unwrap_or_else(generic)]
}

/// The category of the functions a symbol stands for: that of its built-in definition, for a user symbol that of its
/// kind of function or of the built-in symbol it is a copy of; `None` for one that says nothing about it.
pub fn category_of_symbol(prj: &Project, sym: &str) -> Option<FnCategory> {
    let own = default_for_symbol(prj, sym);
    if own.key != "fn.generic" {
        return Some(own.category);
    }
    let u = crate::symlib::library_symbol(prj, sym)?;
    if let Some(row) = u.function_kind.filter(|k| *k != FnKind::Generic).and_then(|k| ROWS.iter().find(|r| r.3 == k)) {
        return Some(row.2);
    }
    // Not asked for its own category in turn: the symbol of a standard can have the key of the one it is a copy of.
    if symbols::builtin(&u.based_on).is_some_and(|d| d.func == u.func) {
        let base = default_for_symbol(prj, &u.based_on);
        if base.key != "fn.generic" {
            return Some(base.category);
        }
    }
    matches!(u.func, Func::Aux(_)).then_some(FnCategory::Contacts)
}

/// The category of the function of the placed symbol `s`: that of the definition assigned to it, else that of its symbol
/// ([`category_of_symbol`]).
pub fn category_of_function(prj: &Project, s: &SymbolInst) -> Option<FnCategory> {
    let assigned = of_symbol(prj, s).filter(|d| d.key != "fn.generic").map(|d| d.category);
    assigned.or_else(|| category_of_symbol(prj, &prj.function_of(s).sym))
}

/// Whether a function ([`category_of_function`]) is of the category of a symbol ([`category_of_symbol`]). One that says
/// nothing about its category stands for any device function, not for a contact, terminal, plug pin, PLC connection
/// point or potential (they follow from the kind of the symbol).
pub fn same_category(function: Option<FnCategory>, symbol: Option<FnCategory>) -> bool {
    match (function, symbol) {
        (Some(a), Some(b)) => a == b,
        (Some(c), None) | (None, Some(c)) => !matches!(c, FnCategory::Contacts | FnCategory::Terminals | FnCategory::Plugs | FnCategory::Plc | FnCategory::Potentials),
        (None, None) => true,
    }
}

/// The definition of a placed symbol: the one assigned to it, otherwise the
/// symbol's built-in one; of a further placement that of its function.
pub fn of_symbol<'a>(prj: &'a Project, s: &SymbolInst) -> Option<&'a FunctionDef> {
    let s = prj.function_of(s);
    if !s.function_def.is_empty() {
        if let Some(d) = get(prj, &s.function_def) {
            return Some(d);
        }
    }
    Some(default_for_symbol(prj, &s.sym))
}

/// What a placed symbol is in the calculations: the definition assigned to it, else the built-in one of its symbol; a copy
/// in the project, which has none ([`of_symbol`]), is what the symbol it is a copy of is, unless it says another kind itself.
/// Not for what has to be stated: a residual current release ([`residual_release`]), and that the potential goes on.
pub fn meant_by<'a>(prj: &'a Project, s: &SymbolInst) -> Option<&'a FunctionDef> {
    if !prj.function_of(s).function_def.is_empty() {
        return of_symbol(prj, s);
    }
    Some(default_of_origin(prj, &prj.function_of(s).sym))
}

fn default_of_origin(prj: &Project, sym: &str) -> &'static FunctionDef {
    let own = default_for_symbol(prj, sym);
    let origin = prj.origin_symbol(sym);
    if own.key != "fn.generic" || origin == sym {
        return own;
    }
    let copied = default_for_symbol(prj, origin);
    let same_kind = prj.symbol_kind(sym).is_none_or(|k| k == copied.kind || k == FnKind::Generic);
    if same_kind { copied } else { own }
}

/// Whether a placed symbol has a residual current release by its function definition: a
/// residual current device or a circuit breaker with one (RCBO, whose kind is that of the
/// circuit breaker: [`FunctionDef::residual_release`]).
pub fn residual_release(prj: &Project, s: &SymbolInst) -> bool {
    match kind_of(prj, s) {
        Some(FnKind::ResidualCurrent) => true,
        Some(k) if may_release_residual(k) => {
            match of_symbol(prj, s).filter(|d| d.kind != FnKind::Generic) {
                Some(d) => releases_residual(prj, d, &s.sym),
                None => default_for_symbol(prj, &s.sym).residual_release == Some(true),
            }
        }
        _ => false,
    }
}

/// Whether a circuit breaker of the definition has a residual current release (RCBO): as set
/// on it, else as the built-in definition of its symbol has it (`sym`, the placed one, for a
/// definition without a symbol).
pub fn releases_residual(prj: &Project, d: &FunctionDef, sym: &str) -> bool {
    match d.residual_release {
        _ if d.builtin => d.residual_release == Some(true),
        Some(own) => own,
        None => default_for_symbol(prj, if d.symbol.is_empty() { sym } else { &d.symbol }).residual_release == Some(true),
    }
}

/// Whether a definition of the kind can have a residual current release of its own: a circuit
/// breaker ([`FunctionDef::residual_release`]).
pub fn may_release_residual(kind: FnKind) -> bool {
    matches!(kind, FnKind::Breaker1 | FnKind::Breaker2 | FnKind::Breaker3 | FnKind::Breaker4)
}

/// Definitions a symbol can take: those for the same kind of function (built-in
/// ones of its symbol family and the project's ones with the same kind or symbol).
/// A symbol of no known kind (a user symbol, a copy of a built-in one) can take every
/// definition of a device function, a contact symbol every contact: the one picked
/// says what it does, in the simulation too.
/// A further placement takes those of its function, which holds the definition.
pub fn fitting<'a>(prj: &'a Project, s: &SymbolInst) -> Vec<&'a FunctionDef> {
    let s = prj.function_of(s);
    let own = default_for_symbol(prj, &s.sym);
    let func = if own.key == "fn.generic" { prj.symbol(&s.sym).map(|def| def.func) } else { None };
    let open = |d: &FunctionDef| match func {
        Some(Func::Main { .. } | Func::Auxiliary) => of_device(d),
        Some(Func::Aux(_)) => of_contact(d),
        _ => false,
    };
    all(prj).filter(|d| d.key == own.key || d.symbol == s.library_key() || (d.kind == own.kind && (d.kind != FnKind::Generic || !d.builtin)) || open(d)).collect()
}

/// A definition of a device function, not of a terminal, plug pin, PLC connection
/// point or potential (they follow from the kind of the symbol). Project definitions
/// may be filed under any category, so the kind is checked too.
fn of_device(d: &FunctionDef) -> bool {
    !matches!(d.category, FnCategory::Terminals | FnCategory::Plugs | FnCategory::Potentials)
        && !matches!(d.kind, FnKind::Terminal | FnKind::PlugPin | FnKind::PlcInput | FnKind::PlcOutput | FnKind::PlcAnalogInput | FnKind::PlcAnalogOutput)
}

/// A definition of a contact: by its category or, for a project one filed elsewhere, its kind.
fn of_contact(d: &FunctionDef) -> bool {
    d.category == FnCategory::Contacts
        || matches!(d.kind, FnKind::MainContact | FnKind::No | FnKind::Nc | FnKind::Changeover | FnKind::NoOnDelay | FnKind::NcOnDelay | FnKind::NoOffDelay | FnKind::NcOffDelay)
}

/// Adds or replaces a project definition.
pub fn define(prj: &mut Project, mut d: FunctionDef) -> Result<(), String> {
    if d.key.trim().is_empty() || d.name.trim().is_empty() {
        return Err(tr("The function definition needs a key and a name").into());
    }
    if builtin_def(&d.key).is_some() {
        return Err(tr_fmt!("{} is a built-in function definition", d.key));
    }
    if !d.symbol.is_empty() && prj.symbol(&d.symbol).is_none() {
        return Err(tr_fmt!("Unknown symbol {}", d.symbol));
    }
    d.settle_kind(&prj.symbol_table());
    // Pairs that no longer fit stay as written, marked where shown; the command refuses an
    // edit that sets or moves them (`define_function`).
    if let Ok(t) = refit_through(&d, &through_points(prj, &d)) {
        d.through = t;
    }
    let old = prj.property_db.functions.iter().find(|x| x.key == d.key).map(|x| &x.defaults);
    for k in d.defaults.keys() {
        let Some(pd) = crate::properties::valid_key(prj, k) else {
            return Err(tr_fmt!("Unknown property: {}", k));
        };
        // A default kept as it is is no change: locking its property, narrowing its levels or
        // bounds given later do not keep the rest of the definition from being changed.
        if old.and_then(|o| o.get(k)).is_some_and(|o| o.trim() == d.defaults[k].trim()) {
            continue;
        }
        if !d.defaults[k].trim().is_empty() && !pd.allows(crate::properties::OverrideLevel::Function) {
            return Err(tr_fmt!("{} cannot be changed for a function definition", pd.title()));
        }
        if !d.defaults[k].trim().is_empty() && pd.locked() {
            return Err(tr_fmt!("{} is locked and cannot be changed", pd.title()));
        }
        // Defaults are stored like values (a quantity in SI).
        pd.check_limits(d.defaults[k].trim())?;
    }
    let d = FunctionDef { builtin: false, ..d };
    match prj.property_db.functions.iter_mut().find(|x| x.key == d.key) {
        Some(x) => *x = d,
        None => prj.property_db.functions.push(d),
    }
    Ok(())
}

/// A new project definition derived from another one, with a free key.
pub fn derive(prj: &Project, from: &FunctionDef) -> FunctionDef {
    let base = format!("user.{}", from.key.trim_start_matches("fn.").trim_start_matches("user."));
    let mut key = base.clone();
    let mut n = 1;
    while get(prj, &key).is_some() {
        n += 1;
        key = format!("{base}_{n}");
    }
    // The item number stays with `from`: two definitions never have the same one.
    FunctionDef { key, name: from.title(), builtin: false, number: String::new(), ..from.clone() }
}

/// Removes a project definition; symbols using it go back to their default one.
/// Returns the number of symbols changed.
pub fn remove(prj: &mut Project, key: &str) -> usize {
    prj.property_db.functions.retain(|d| d.key != key);
    let mut n = 0;
    prj.each_symbol_mut(&mut |s| {
        if s.function_def == key {
            s.function_def.clear();
            n += 1;
        }
    });
    n
}

/// Why the definition `key` cannot be assigned to the symbol `symbol_id` (roadmap 2.17): it is of another kind of
/// function ([`fitting`]) or has more connection points than the symbol. None also for an unknown one, which [`assign`]
/// refuses.
pub fn assign_problem(prj: &Project, symbol_id: u64, key: &str) -> Option<String> {
    let d = get(prj, key)?;
    let (_, s) = crate::properties::find_symbol(prj, symbol_id)?;
    // The one the function has already, also from before this rule or an import.
    if of_symbol(prj, s).is_some_and(|own| own.key == d.key) {
        return None;
    }
    if !fitting(prj, s).iter().any(|f| f.key == d.key) {
        return Some(tr_fmt!("Function definition {} does not fit the symbol {}: it is for another kind of function", d.key, s.sym));
    }
    let (points, has) = (d.pin_list().len(), s.pins.len());
    // The connection points of a further placement are those of its own symbol, those of a device box symbols of their own.
    (points > has && !s.is_placement() && s.library_key() != crate::symbols::DEVICE_BOX).then(|| tr_fmt!("Function definition {} has {} connection points, the symbol {} only {}", d.key, points, s.sym, has))
}

/// Assigns a definition to a placed symbol: pin designations and placement scheme
/// are taken over when the definition has them. The symbol's built-in definition
/// is stored as "none". At a further placement the definition goes to its function and the
/// placement scheme to the placement.
pub fn assign(prj: &mut Project, symbol_id: u64, key: &str) -> Result<(), String> {
    let symbols = prj.symbol_table();
    let d = get(prj, key).ok_or_else(|| tr_fmt!("Unknown function definition: {}", key))?.clone();
    let (pi, si) = prj
        .pages
        .iter()
        .enumerate()
        .find_map(|(pi, pg)| pg.symbols.iter().position(|s| s.id == symbol_id).map(|si| (pi, si)))
        .ok_or_else(|| tr_fmt!("No symbol with id {}", symbol_id))?;
    let function = prj.editable_function(symbol_id)?;
    let (fp, fi) = prj.function_place(&prj.pages[pi].symbols[si]).and_then(|(page, f)| prj.pages[page].symbols.iter().position(|o| o.id == f.id).map(|i| (page, i))).unwrap_or((pi, si));
    let builtin_own = default_for_symbol(prj, &prj.pages[fp].symbols[fi].sym).key == d.key;
    let scheme = crate::props::scheme(prj, &d.scheme).map(|s| (s.clone(), crate::props::scheme_id(prj, s)));
    prj.pages[fp].symbols[fi].function_def = if builtin_own { String::new() } else { d.key.clone() };
    let s = &mut prj.pages[pi].symbols[si];
    let pins = d.pin_list();
    // The connection points of a further placement are those of its own symbol.
    if !pins.is_empty() && function == symbol_id {
        for (i, p) in pins.into_iter().enumerate().take(s.pins.len()) {
            s.pins[i] = p;
        }
    }
    if let Some((scheme, id)) = scheme {
        crate::props::apply_scheme(&symbols, s, &scheme, &id);
    }
    Ok(())
}

/// Number of placed symbols per definition key.
pub fn usage(prj: &Project) -> std::collections::BTreeMap<String, usize> {
    let mut out = std::collections::BTreeMap::new();
    for s in prj.pages.iter().flat_map(|pg| pg.symbols.iter()).filter(|s| !s.is_placement()) {
        if let Some(d) = of_symbol(prj, s) {
            *out.entry(d.key.clone()).or_insert(0) += 1;
        }
    }
    out
}

/// The definition of the devices of a product subgroup or, where that says nothing, a product group
/// ([`crate::parts::PRODUCT_GROUPS`], and groups of EPLAN that are named otherwise). Empty: its parts are
/// no devices of their own.
const PART_GROUPS: &[(&str, &str)] = &[
    ("Power contactor", "fn.coil"),
    ("Relay", "fn.coil"),
    ("Timer relay", "fn.timer_on"),
    ("Safety relay", "fn.safety_relay"),
    ("Auxiliary contact block", ""),
    ("Motor protection switch", "fn.motor_protection"),
    ("Circuit breaker", "fn.cb1"),
    ("Residual current device", "fn.rcd"),
    ("Fuse", "fn.fuse"),
    ("Overload relay", "fn.overload"),
    ("Auxiliary switch", ""),
    ("Main switch", "fn.main_switch"),
    ("Surge protection", "fn.spd"),
    ("Pushbutton", "fn.pb_no"),
    ("Emergency stop", "fn.estop"),
    ("Selector switch", "fn.selector"),
    ("Key switch", "fn.key_switch"),
    ("Proximity sensor", "fn.proximity"),
    ("Position switch", "fn.position"),
    ("Pressure switch", "fn.pressure_switch"),
    ("Temperature switch", "fn.temperature_switch"),
    ("Level switch", "fn.level_switch"),
    ("Transmitter", "fn.transmitter"),
    ("Contact block", ""),
    ("Indicator lamp", "fn.lamp"),
    ("Horn", "fn.horn"),
    ("Current transformer", "fn.ct"),
    ("Three-phase motor", "fn.motor3"),
    ("Single-phase motor", "fn.motor1"),
    ("DC motor", "fn.motor_dc"),
    ("Frequency converter", "fn.vfd"),
    ("Soft starter", "fn.soft_starter"),
    ("Control transformer", "fn.transformer"),
    ("Battery", "fn.battery"),
    ("Inverter / charger", "fn.inverter"),
    ("Solar charge controller", "fn.solar_charger"),
    ("PV module", "fn.pv_generator"),
    ("Socket outlet", "fn.socket"),
    ("Enclosure heater", "fn.heater"),
    ("PE terminal", "fn.terminal_pe"),
    ("N terminal", "fn.terminal_n"),
    ("Disconnect terminal", "fn.terminal_disconnect"),
    ("Fuse terminal", "fn.terminal_fuse"),
    ("End bracket", ""),
    ("Jumper", ""),
    ("Accessories", ""),
    ("Solenoid valve", "fn.valve_coil"),
    ("Directional valve", "fn.directional_valve"),
    ("Cylinder", "fn.cylinder"),
    ("Pump", "fn.pump"),
    ("Resistor", "fn.resistor"),
    ("Capacitor", "fn.capacitor"),
    ("Varistor", "fn.varistor"),
    ("Diode", "fn.diode"),
    // Groups.
    ("Relays, contactors", "fn.coil"),
    ("Signal devices", "fn.lamp"),
    ("Measuring instruments", "fn.meter"),
    ("Motors", "fn.motor3"),
    ("Drives", "fn.vfd"),
    ("Power supplies, transformers", "fn.psu"),
    ("Installation devices", "fn.installation_device"),
    ("Terminals", "fn.terminal"),
    ("Connectors", "fn.plug_pair"),
    ("Plugs", "fn.plug_pair"),
    ("PLC", "fn.plc_card"),
    ("Valves", "fn.valve_coil"),
    ("Fluid power components", "fn.fluid_component"),
    ("Semiconductors", "fn.diode"),
    ("Cables", ""),
    ("Wiring material", ""),
    ("Marking", ""),
];

/// The groups whose devices differ in their poles or contacts: the function templates of the part say which
/// definition of the same category it is.
const BY_TEMPLATE: [&str; 6] = ["fn.cb1", "fn.fuse", "fn.main_switch", "fn.pb_no", "fn.selector", "fn.position"];

/// The function definition of a device that has this part and no symbol yet: the one of the part's product
/// group, in a group without one that of its function templates. `None` for a part that is no device.
pub fn of_part(part: &Part) -> Option<&'static FunctionDef> {
    let chosen = part.functions.iter().filter(|f| f.default);
    let kinds: Vec<FnKind> = chosen.chain(&part.functions).map(|f| f.kind).filter(|k| *k != FnKind::Generic).collect();
    let row = |name: &str| PART_GROUPS.iter().find(|g| g.0.eq_ignore_ascii_case(name.trim()));
    let Some((_, key)) = row(&part.subgroup).or_else(|| row(&part.group)) else {
        return kinds.iter().find_map(|k| builtin().iter().find(|d| d.kind == *k));
    };
    let of_group = builtin_def(key)?;
    if !BY_TEMPLATE.contains(key) || kinds.contains(&of_group.kind) {
        return Some(of_group);
    }
    let same = |k: &FnKind| builtin().iter().find(|d| d.category == of_group.category && d.kind == *k);
    Some(kinds.iter().find_map(same).unwrap_or(of_group))
}

#[cfg(test)]
mod tests;
