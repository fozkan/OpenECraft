//! The rows of the views of the places of a project that a symbol can stand for: the channels of
//! the PLC cards (root `plc_point`), the terminals of the strips (root `strip_terminal`) and the
//! pins of the plugs (root `plug_contact`), those without a symbol among them; and all that no symbol
//! stands for yet (root `unplaced`). Each list is made
//! with a fixed number of walks through the pages, whatever the number of cards, strips, plugs and
//! devices; its names are read without the interpreter.

use openecraft_core::analysis::Analysis;
use openecraft_core::format_lang::Value;
use openecraft_core::model::{natural_cmp, Project};
use openecraft_core::parts::PartsDb;
use openecraft_core::plc::{self, address_key, AddressKey};
use openecraft_core::properties::{keep_device_symbols, Object};
use openecraft_core::strips::{self, ElementKind};
use openecraft_core::symbols::Func;
use openecraft_core::unplaced::{self, Unplaced};
use openecraft_core::plugs;
use openecraft_core::{netlist, pinout};
use openecraft_core::parts::PinSide;
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{BTreeSet, HashMap};

/// The value of a name among `names`, which stand in the order of `values`.
pub(crate) fn named<const N: usize>(names: [&str; N], text: &str, values: [&dyn Fn() -> Value; N]) -> Option<Value> {
    names.iter().position(|n| *n == text.trim()).map(|i| values[i]())
}

pub(crate) fn text(s: &str) -> Value {
    Value::Text(s.to_string())
}

/// A channel of a PLC card.
#[derive(Clone, Debug, PartialEq)]
pub enum PlcPoint {
    /// Placed in the schematic.
    Placed(Box<plc::Point>),
    /// A channel no symbol stands for.
    Free(Unplaced),
    /// A card without channels: its row stands for the card.
    Card(String),
}

/// Where the card of a channel is and what it is: the name of its station, the number of its
/// rack and its type designation, empty for none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CardPlace {
    pub station: String,
    pub rack: String,
    pub kind: String,
}

impl CardPlace {
    fn of(prj: &Project, card: &str) -> CardPlace {
        let at = prj.plc_cards.get(card);
        CardPlace {
            station: at.map(|c| prj.plc.card_station(c).to_string()).unwrap_or_default(),
            rack: at.map(|c| prj.plc.card_rack(c).to_string()).unwrap_or_default(),
            kind: openecraft_core::structure::type_designation(prj, card).unwrap_or_default(),
        }
    }
}

/// The names a view of PLC channels reads: card, address, designation, connection point, kind
/// (`DI`, `AO`, …), function text, connected devices, place, whether it is placed, symbolic address shown,
/// then the station, the rack and the type of the card.
pub const CHANNEL_NAMES: [&str; 13] = [
    "channel.card",
    "channel.address",
    "channel.name",
    "channel.terminal",
    "channel.kind",
    "channel.text",
    "channel.connected",
    "channel.location",
    "channel.placed",
    "channel.symbolic",
    "channel.station",
    "channel.rack",
    "channel.type",
];

impl PlcPoint {
    pub fn card(&self) -> &str {
        match self {
            PlcPoint::Placed(p) => &p.card,
            PlcPoint::Free(u) => &u.tag,
            PlcPoint::Card(c) => c,
        }
    }

    pub fn address(&self) -> &str {
        match self {
            PlcPoint::Placed(p) => &p.address,
            PlcPoint::Free(u) => &u.label,
            PlcPoint::Card(_) => "",
        }
    }

    fn point(&self) -> Option<&plc::Point> {
        match self {
            PlcPoint::Placed(p) => Some(p),
            PlcPoint::Free(_) | PlcPoint::Card(_) => None,
        }
    }

    /// The page and the symbol of a placed one.
    pub fn place(&self) -> Option<(usize, u64)> {
        self.point().map(|p| (p.page, p.id))
    }

    /// The value of one of [`CHANNEL_NAMES`]; `place`: that of its card.
    pub(crate) fn value(&self, place: &CardPlace, name: &str) -> Option<Value> {
        let of = |f: fn(&plc::Point) -> &str| text(self.point().map(f).unwrap_or_default());
        named(CHANNEL_NAMES, name, [
            &|| text(self.card()),
            &|| text(self.address()),
            &|| of(|p| &p.channel),
            &|| of(|p| &p.terminal),
            &|| of(|p| p.io_kind()),
            &|| of(|p| &p.function_text),
            &|| of(|p| &p.connected),
            &|| of(|p| &p.location),
            &|| Value::Bool(self.point().is_some()),
            &|| of(plc::Point::shown_symbolic),
            &|| text(&place.station),
            &|| text(&place.rack),
            &|| text(&place.kind),
        ])
    }

    /// The title of its row: designation and connection point, address, kind and function text,
    /// then what is connected; `I0.3  –` for a free one.
    pub fn title(&self) -> String {
        let p = match self {
            PlcPoint::Placed(p) => p,
            // A point kept without an address (F10.2) shows its designation and channel data.
            PlcPoint::Free(u) if u.label.is_empty() => return format!("{}  –", u.title),
            PlcPoint::Free(u) => return format!("{}  –", u.label),
            PlcPoint::Card(_) => return tr("No channels").to_string(),
        };
        let kind = p.io_kind();
        // A supply point has no address.
        if p.group.is_supply() && p.address.is_empty() {
            let text = format!("{kind}  {}", p.function_text);
            return if p.connected.is_empty() { text } else { format!("{text}  › {}", p.connected) };
        }
        let mut text = format!("{}  {kind}  {}", p.address, p.function_text);
        if p.channel == p.address && !p.channel.is_empty() {
            text = format!("{} ({})  {kind}  {}", p.channel, p.terminal, p.function_text);
        } else if !p.channel.is_empty() {
            text = format!("{} ({})  {text}", p.channel, p.terminal);
        }
        if !p.connected.is_empty() {
            text = format!("{text}  › {}", p.connected);
        }
        text
    }
}

/// The channels of the PLC cards of `prj`, card by card in address order: those placed, with what
/// the analysis `an` connects them to, and the free ones of the cards with a device description; a
/// card without either has a row of its own. Each with where its card is.
pub fn plc_points(prj: &Project, an: &Analysis) -> Vec<(PlcPoint, std::sync::Arc<CardPlace>)> {
    // Linked channels are read by the ids and tags of their symbols.
    let _kept = keep_device_symbols(prj);
    let placed = plc::points(prj, an.drawn(prj)).into_iter().map(|p| PlcPoint::Placed(Box::new(p)));
    let mut all: Vec<(AddressKey, PlcPoint)> = placed.chain(unplaced::plc_channels(prj).into_iter().map(PlcPoint::Free)).map(|p| (address_key(p.address()), p)).collect();
    let with: BTreeSet<&str> = all.iter().map(|(_, p)| p.card()).collect();
    let empty: Vec<PlcPoint> = plc::cards(prj).into_iter().filter(|c| !with.contains(c.as_str())).map(PlcPoint::Card).collect();
    all.extend(empty.into_iter().map(|p| (address_key(""), p)));
    // The placed ones of an address stay before the free ones.
    all.sort_by(|(x, a), (y, b)| natural_cmp(a.card(), b.card()).then_with(|| a.card().cmp(b.card())).then_with(|| x.cmp(y)));
    let mut places: HashMap<String, std::sync::Arc<CardPlace>> = HashMap::new();
    all.into_iter().map(|(_, p)| {
        let place = places.entry(p.card().to_string()).or_insert_with_key(|c| std::sync::Arc::new(CardPlace::of(prj, c))).clone();
        (p, place)
    }).collect()
}

/// A terminal of a terminal strip, or a spare one.
#[derive(Clone, Debug, PartialEq)]
pub struct StripTerminal {
    pub strip: String,
    /// What the strip calls it.
    pub label: String,
    /// The designations of the levels of its block, ` / ` between them.
    pub levels: String,
    /// The page and the symbol of its first placement.
    pub place: Option<(usize, u64)>,
    /// Not in the schematic.
    pub spare: bool,
    /// The id and symbol of a terminal of the strip that is on no page yet, to place it.
    pub stored: Option<(u64, &'static str)>,
}

/// The names a view of terminals reads: strip, designation (all levels of a block), whether it is
/// a spare one.
pub const TERMINAL_NAMES: [&str; 3] = ["strip.tag", "strip.terminal", "strip.spare"];

impl StripTerminal {
    /// The value of one of [`TERMINAL_NAMES`].
    pub(crate) fn value(&self, name: &str) -> Option<Value> {
        named(TERMINAL_NAMES, name, [&|| text(&self.strip), &|| text(&self.levels), &|| Value::Bool(self.spare)])
    }

    pub fn title(&self) -> String {
        if self.stored.is_some() {
            tr_fmt!("{} (not placed)", self.levels)
        } else if self.spare {
            tr_fmt!("{} (spare)", self.levels)
        } else {
            self.levels.clone()
        }
    }
}

/// The terminals and spare terminals of the strips of `prj`, strip by strip in rail order; of a block
/// each terminal on no page yet by itself, as they are placed one by one.
pub fn strip_terminals(prj: &Project) -> Vec<StripTerminal> {
    let tags = strips::strip_tags(prj);
    let _kept = strips::keep_strips(prj, &tags.iter().map(String::as_str).collect::<BTreeSet<&str>>());
    let table = prj.symbol_table();
    let mut places: HashMap<(&str, &str), (usize, u64)> = HashMap::new();
    for (pi, pg) in prj.pages.iter().enumerate() {
        for s in pg.symbols.iter().filter(|s| table.get(&s.sym).is_some_and(|d| s.func(&d) == Func::Terminal)) {
            places.entry((&s.tag, &s.label)).or_insert((pi, s.id));
        }
    }
    let mut out = Vec::new();
    for tag in &tags {
        let unplaced = strips::unplaced_terminals(prj, tag);
        for e in strips::strip_layout(prj, tag) {
            let (label, spare) = match &e.kind {
                ElementKind::Terminal(l) => (l.clone(), false),
                ElementKind::Spare(l) => (l.clone(), true),
                _ => continue,
            };
            let names = e.designations();
            let waiting: Vec<&strips::Terminal> = unplaced.iter().filter(|t| names.contains(&t.key.as_str())).collect();
            if !waiting.is_empty() {
                let drawn: Vec<&str> = names.iter().copied().filter(|n| !waiting.iter().any(|t| t.key == *n)).collect();
                if let Some(first) = drawn.first() {
                    let place = drawn.iter().find_map(|n| places.get(&(tag.as_str(), *n))).copied();
                    out.push(StripTerminal { strip: tag.clone(), label: first.to_string(), levels: drawn.join(" / "), place, spare: false, stored: None });
                }
                for t in waiting {
                    let symbol = prj.unplaced_functions().find(|s| s.id == t.id).and_then(|s| table.get(&s.sym)).map_or("term", |d| d.key);
                    out.push(StripTerminal { strip: tag.clone(), label: t.key.clone(), levels: t.key.clone(), place: None, spare: true, stored: Some((t.id, symbol)) });
                }
                continue;
            }
            let place = if spare { None } else { places.get(&(tag.as_str(), label.as_str())).copied() };
            let levels = if e.levels.is_empty() { label.clone() } else { e.designations().join(" / ") };
            out.push(StripTerminal { strip: tag.clone(), label, levels, place, spare, stored: None });
        }
    }
    out
}

/// A pin of a plug, or an unused one of its parts.
#[derive(Clone, Debug, PartialEq)]
pub struct PlugContact {
    pub plug: String,
    pub label: String,
    /// The connection points wired to its socket side, then those of its pin side.
    pub connected: String,
    /// The page and the symbol of its first placement; none for an unused pin.
    pub place: Option<(usize, u64)>,
    /// The symbol an unused one is placed with.
    pub symbol: &'static str,
}

/// The names a view of plug pins reads: plug, designation, connected connection points and whether
/// it is placed.
pub const CONTACT_NAMES: [&str; 4] = ["plug.tag", "plug.pin", "plug.connected", "plug.placed"];

impl PlugContact {
    /// The value of one of [`CONTACT_NAMES`].
    pub(crate) fn value(&self, name: &str) -> Option<Value> {
        named(CONTACT_NAMES, name, [&|| text(&self.plug), &|| text(&self.label), &|| text(&self.connected), &|| Value::Bool(self.place.is_some())])
    }

    pub fn title(&self) -> String {
        if self.place.is_none() {
            tr_fmt!("{} (unused)", self.label)
        } else if self.connected.is_empty() {
            self.label.clone()
        } else {
            format!("{}  › {}", self.label, self.connected)
        }
    }
}

/// The pins of the plugs of `prj` with what the analysis `an` connects them to, plug by plug in
/// plug order, each followed by the unused pins of its parts.
pub fn plug_contacts(prj: &Project, an: &Analysis) -> Vec<PlugContact> {
    let contact = |plug: &str, r: plugs::Row| {
        let connected = [r.socket.as_str(), r.pin.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" | ");
        PlugContact { plug: plug.to_string(), label: r.label, connected, place: r.pins.first().map(|p| (p.page, p.id)), symbol: plugs::pin_symbol(r.open.unwrap_or_default()) }
    };
    plugs::all_rows(prj, an.drawn(prj), &an.open).into_iter().flat_map(|(plug, rows)| rows.into_iter().map(move |r| contact(&plug, r)).collect::<Vec<_>>()).collect()
}

/// One side of a pin of a plug.
#[derive(Clone, Debug, PartialEq)]
pub struct PlugSide {
    pub row: plugs::SideRow,
    /// Cable and core of the wire at it.
    pub core: String,
}

/// The names a view of the sides of plug pins reads: plug, designation, side (`male`, `female`), part numbers of
/// the housings and of the contacts, connected connection points, potential, cable core, function text, place,
/// the plug coupled with it and whether the side is placed. Every other name is a property of the placed
/// symbol; for a side without one, one of the plug, and a property only a symbol has is empty.
pub const SIDE_NAMES: [&str; 12] = [
    "plug.tag", "plug.pin", "plug.side", "plug.housing", "plug.contacts", "plug.connected", "plug.potential", "plug.core", "plug.function_text", "plug.location",
    "plug.counterpart", "plug.placed",
];

impl PlugSide {
    /// The value of one of [`SIDE_NAMES`].
    pub(crate) fn value(&self, name: &str) -> Option<Value> {
        let r = &self.row;
        named(SIDE_NAMES, name, [
            &|| text(&r.plug),
            &|| text(&r.label),
            &|| text(r.side.name()),
            &|| text(&r.housing.join(", ")),
            &|| text(&r.contacts.join(", ")),
            &|| text(&r.connected),
            &|| text(&r.potential),
            &|| text(&self.core),
            &|| text(&r.text),
            &|| text(&r.location),
            &|| text(r.counterpart.as_deref().unwrap_or_default()),
            &|| Value::Bool(!r.pins.is_empty()),
        ])
    }

    /// The page and the symbol of its first placement.
    pub fn place(&self) -> Option<(usize, u64)> {
        self.row.pins.first().map(|p| (p.page, p.id))
    }

    /// The object whose properties its formats read.
    pub(crate) fn reads(&self) -> Object {
        self.place().map_or_else(|| Object::Device(self.row.plug.clone()), |(_, id)| Object::Function(id))
    }

    pub fn title(&self) -> String {
        format!("{}:{} ({})", self.row.plug, self.row.label, side_title(self.row.side))
    }
}

/// The name of a side as it is shown.
pub fn side_title(side: PinSide) -> &'static str {
    match side {
        PinSide::Male => tr("male"),
        PinSide::Female => tr("female"),
    }
}

/// The sides of the pins of the plugs `keep` takes, plug by plug in plug order ([`plugs::sides`]).
pub fn plug_sides(prj: &Project, an: &Analysis, keep: impl Fn(&str) -> bool) -> Vec<PlugSide> {
    with_cores(prj, an, plugs::sides(prj, an.drawn(prj), &an.open, keep))
}

/// The sides of the pins of `plug` and of the plug coupled with it, those of one designation together.
pub(crate) fn pair_sides(prj: &Project, an: &Analysis, plug: &str) -> Vec<PlugSide> {
    with_cores(prj, an, plugs::pair_sides(prj, an.drawn(prj), &an.open, plug))
}

fn with_cores(prj: &Project, an: &Analysis, rows: Vec<plugs::SideRow>) -> Vec<PlugSide> {
    let cores = netlist::wire_cores(&an.connections);
    let core = |r: &plugs::SideRow| pinout::core_at(prj, &cores, &r.pins, if r.side == PinSide::Male { pinout::Side::Pin } else { pinout::Side::Socket });
    rows.into_iter().map(|row| PlugSide { core: core(&row), row }).collect()
}

/// The kinds of what is not placed yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnplacedKind {
    PlcChannel,
    /// A function the project keeps unplaced with its data.
    Stored,
    /// A function of a part of a device, or a pin defined on a plug.
    Function,
    Potential,
}

impl UnplacedKind {
    /// Its name, as the command `list_unplaced` gives it.
    pub fn key(self) -> &'static str {
        match self {
            UnplacedKind::PlcChannel => "plc_channel",
            UnplacedKind::Stored => "stored",
            UnplacedKind::Function => "function",
            UnplacedKind::Potential => "potential",
        }
    }
}

/// Something of the project no symbol stands for yet.
#[derive(Clone, Debug, PartialEq)]
pub struct UnplacedRow {
    pub kind: UnplacedKind,
    pub item: Unplaced,
}

/// The names a view of what is not placed reads: kind (`plc_channel`, `stored`, `function`, `potential`),
/// device, title, label (address, potential) and symbol.
pub const UNPLACED_NAMES: [&str; 5] = ["unplaced.kind", "unplaced.device", "unplaced.title", "unplaced.label", "unplaced.symbol"];

impl UnplacedRow {
    /// The value of one of [`UNPLACED_NAMES`].
    pub(crate) fn value(&self, name: &str) -> Option<Value> {
        let u = &self.item;
        named(UNPLACED_NAMES, name, [&|| text(self.kind.key()), &|| text(&u.tag), &|| text(&u.title), &|| text(&u.label), &|| text(u.symbol)])
    }

    /// Its key: a channel has that of the view of the PLC channels. The title of a function
    /// is a text to read, so its symbol and connection points stand for it.
    pub(crate) fn object(&self, keys: &mut Keys) -> Object {
        let u = &self.item;
        match self.kind {
            UnplacedKind::PlcChannel => keys.object("plc", &u.tag, &u.label),
            UnplacedKind::Stored => keys.object("stored", &u.tag, &u.id.to_string()),
            UnplacedKind::Function => keys.object("function", &u.tag, &format!("{} {}", u.symbol, if u.label.is_empty() { u.pins.join("-") } else { u.label.clone() })),
            UnplacedKind::Potential => keys.object("potential", &u.tag, &u.label),
        }
    }
}

/// The free PLC channels, the functions of the parts of the devices and the pins defined on the plugs (`db`: the parts database the
/// parts missing in the project are read from) and the potentials of `prj` that no symbol stands for.
pub fn unplaced_rows(prj: &Project, db: Option<&PartsDb>) -> Vec<UnplacedRow> {
    // Linked channels are read by the ids and tags of their symbols.
    let _kept = keep_device_symbols(prj);
    let of = |kind, items: Vec<Unplaced>| items.into_iter().map(move |item| UnplacedRow { kind, item });
    of(UnplacedKind::PlcChannel, unplaced::plc_channels(prj)).chain(of(UnplacedKind::Stored, unplaced::stored(prj))).chain(of(UnplacedKind::Function, unplaced::device_functions(prj, db))).chain(of(UnplacedKind::Function, unplaced::plug_pins(prj))).chain(of(UnplacedKind::Potential, unplaced::potentials(prj))).collect()
}

/// Gives the objects of the rows of places by their keys ([`Object::Place`]); the second place of
/// one name (an address used twice) has `#2` after it.
#[derive(Default)]
pub(crate) struct Keys(HashMap<String, usize>);

impl Keys {
    pub(crate) fn object(&mut self, kind: &str, tag: &str, name: &str) -> Object {
        let key = format!("{kind}:{tag}:{name}");
        let n = self.0.entry(key.clone()).or_default();
        *n += 1;
        Object::Place(if *n > 1 { format!("{key}#{n}") } else { key })
    }
}

#[cfg(test)]
mod tests;
