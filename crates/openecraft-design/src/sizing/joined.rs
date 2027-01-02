//! The connection points joined with each other by connections, jumpers and terminals, neutral
//! and minus conductors left out.

use super::*;

/// The neutral pole of a switch or residual current device ("N", "N'").
pub(super) fn neutral_pole(s: &SymbolInst, pin: usize) -> bool {
    s.pins.get(pin).is_some_and(|x| x.trim().trim_end_matches('\'').eq_ignore_ascii_case("n"))
}

pub(super) struct Joined<'a> {
    prj: &'a Project,
    ends: HashMap<PinRef, Vec<PinRef>>,
    /// The cable each wire names, and the cables with a drawn or assigned connection.
    named: HashMap<(usize, u64), &'a str>,
    drawn: HashSet<&'a str>,
    /// The splices a conductor runs through in one piece, by both of its ends, and its ends by the splice.
    taps: HashMap<PinRef, Vec<Tap>>,
    /// The points of the terminal at each point of a piece of it, and the other way round.
    pieces: HashMap<PinRef, Vec<PinRef>>,
}

/// A splice on a conductor that runs through it: what is tapped there hangs on the conductor.
#[derive(Clone, Copy)]
struct Tap {
    /// Where it leads to: a point of the splice, or an end of the conductor.
    to: PinRef,
    /// The ends of the conductor.
    of: (PinRef, PinRef),
    /// Seen from the end it is listed at, it lies in front of the wires of the cable of the conductor.
    near: bool,
}

impl<'a> Joined<'a> {
    pub fn new(prj: &'a Project, conns: &[Connection]) -> Joined<'a> {
        let (mut ends, mut taps): (HashMap<PinRef, Vec<PinRef>>, HashMap<PinRef, Vec<Tap>>) = Default::default();
        let passing: HashSet<usize> = prj.pages.iter().enumerate().filter(|(_, p)| p.symbols.iter().any(|s| s.may_let_through() && !s.conductor_passes())).map(|(pi, _)| pi).collect();
        // The neutral and the minus join every circuit: they do not lead to the loads of a cable.
        use crate::model::potentials::PotentialKind::{DcMinus, N};
        let neutral = |name: &str| matches!(crate::potentials::net_kind(prj, name), N | DcMinus);
        for k in conns.iter().filter(|k| !neutral(&k.net) && !neutral(&k.potential)) {
            ends.entry(k.a).or_default().push(k.b);
            ends.entry(k.b).or_default().push(k.a);
            for splice in splices(prj, k, &passing) {
                for end in [k.a, k.b] {
                    taps.entry(end).or_default().push(Tap { to: splice, of: (k.a, k.b), near: near(prj, k, splice, end) });
                    taps.entry(splice).or_default().push(Tap { to: end, of: (k.a, k.b), near: false });
                }
            }
        }
        let wires = prj.pages.iter().enumerate().flat_map(|(pi, p)| p.wires.iter().map(move |w| (pi, w)));
        let named: HashMap<(usize, u64), &str> = wires.filter(|(_, w)| !w.cable.is_empty()).map(|(pi, w)| ((pi, w.id), w.cable.as_str())).collect();
        let rows = prj.cables.iter().filter(|c| c.core_rows.iter().any(|r| r.connection.is_some())).map(|c| c.tag.as_str());
        let drawn = named.values().copied().chain(rows).collect();
        Joined { prj, ends, named, drawn, taps, pieces: join_pieces(prj) }
    }

    /// The drawing does not tell which connections the cable has (`on`: those it is taken to
    /// have): a wire or a row of its cores names one and no connection does, or theirs run over wires of another cable.
    /// One between the source and the target the cable states (`place_installation`) is told.
    pub fn untraced(&self, cable: &Cable, on: &[&Connection]) -> bool {
        let tag = cable.tag.as_str();
        if on.is_empty() {
            return self.drawn.contains(tag);
        }
        let other = |w: &(usize, u64)| self.named.get(w).is_some_and(|c| *c != tag);
        let stated = |key: &str| cable.own(self.prj, key).filter(|t| !t.is_empty());
        let ends = stated("cable.source").zip(stated("cable.target"));
        let told = |k: &Connection| {
            let [a, b] = [k.a, k.b].map(|p| self.prj.pages[p.page].symbols[p.sym].tag.as_str());
            ends.as_ref().is_some_and(|(s, t)| (a == s.as_ref() && b == t.as_ref()) || (b == s.as_ref() && a == t.as_ref()))
        };
        on.iter().filter(|k| !crate::potentials::is_protective(self.prj, &k.net)).any(|k| k.wires.iter().any(other) && !told(k))
    }

    /// The connection points a connection leads to from `p`.
    pub fn next(&self, p: PinRef) -> &[PinRef] {
        self.ends.get(&p).map_or(&[], |v| v)
    }

    /// The splices the conductors from `p` run through, or the ends of those that run through the splice `p` is a point
    /// of, but for the conductors `cut` has.
    pub fn taps<'b>(&'b self, p: PinRef, cut: impl Fn((PinRef, PinRef)) -> bool + 'b) -> impl Iterator<Item = PinRef> + 'b {
        self.taps.get(&p).into_iter().flatten().filter(move |t| !cut(t.of)).map(|t| t.to)
    }

    /// The splices between the cable of the conductor from `at` to `other` and `at`: the cable feeds what is tapped there.
    pub fn tapped(&self, at: PinRef, other: PinRef) -> impl Iterator<Item = PinRef> + '_ {
        self.taps.get(&at).into_iter().flatten().filter(move |t| t.near && [(at, other), (other, at)].contains(&t.of)).map(|t| t.to)
    }

    /// The points of the pieces of the distributed terminal `p` is a point of, or those of the terminal of a piece.
    pub fn pieces(&self, p: PinRef) -> &[PinRef] {
        self.pieces.get(&p).map_or(&[], |v| v)
    }
}

/// A point of each splice the conductor of `k` runs through ([`SymbolInst::passages`]), on the pages `passing` with such
/// splices. Told by its wires and not by [`Connection::feedthroughs`], which names none where several connections share
/// the wires: there a load is rather counted at each of them than at none.
fn splices(prj: &Project, k: &Connection, passing: &HashSet<usize>) -> Vec<PinRef> {
    let mut out = Vec::new();
    let pages: BTreeSet<usize> = k.wires.iter().map(|w| w.0).filter(|p| passing.contains(p)).collect();
    for page in pages {
        let wires: Vec<&Wire> = prj.pages[page].wires.iter().filter(|w| k.wires.contains(&(page, w.id))).collect();
        for (sym, s) in prj.pages[page].symbols.iter().enumerate().filter(|(_, s)| s.may_let_through() && !s.conductor_passes()) {
            let Some(def) = prj.symbol(&s.sym) else { continue };
            let on = |pin: usize| wires.iter().any(|w| crate::netlist::junctions::touches(w, def.pin_world(pin, s.pos, s.rot, s.mirror)));
            out.extend(s.passages(&def).into_iter().filter(|(a, b)| on(*a) || on(*b)).map(|(pin, _)| PinRef { page, sym, pin }));
        }
    }
    out
}

/// Whether the splice lies on the side of `end` of the wires of the cable of `k`: they do not lie between the two. True too
/// where the drawing does not tell, so that nothing tapped is left out.
fn near(prj: &Project, k: &Connection, splice: PinRef, end: PinRef) -> bool {
    let page = splice.page;
    let points = |p: PinRef| {
        let s = &prj.pages[p.page].symbols[p.sym];
        prj.symbol(&s.sym).map(|def| def.pin_world(p.pin, s.pos, s.rot, s.mirror))
    };
    let free: Vec<&Wire> = prj.pages[page].wires.iter().filter(|w| k.wires.contains(&(page, w.id)) && w.cable != k.cable).collect();
    let passages = crate::netlist::junctions::passages(prj, &prj.pages[page]);
    let Some(from) = points(splice) else { return true };
    let (mut reached, mut todo) = (HashSet::new(), vec![from]);
    let touches = crate::netlist::junctions::touches;
    while let Some(q) = todo.pop() {
        if !reached.insert(q.key()) {
            continue;
        }
        todo.extend(passages.iter().filter(|(a, b)| a.same(q) || b.same(q)).flat_map(|(a, b)| [*a, *b]));
        for w in free.iter().filter(|w| touches(w, q)) {
            todo.extend([w.a, w.b]);
            // Wires that end on this one, away from its ends.
            todo.extend(free.iter().flat_map(|o| [o.a, o.b]).filter(|p| touches(w, *p)));
        }
    }
    let reaches = |p: PinRef| p.page == page && points(p).is_some_and(|q| reached.contains(&q.key()));
    let other = if end == k.a { k.b } else { k.a };
    reaches(end) || !reaches(other)
}

/// The points of terminals and their pieces that are one: as the netlist joins them, which keeps the pieces apart where
/// the sides of the terminals are.
fn join_pieces(prj: &Project) -> HashMap<PinRef, Vec<PinRef>> {
    let mut out: HashMap<PinRef, Vec<PinRef>> = HashMap::new();
    let pieces = prj.pieces();
    if pieces.is_empty() {
        return out;
    }
    for (page, sym, s) in prj.pages.iter().enumerate().filter(|(_, p)| prj.analysed(p)).flat_map(|(pi, p)| p.symbols.iter().enumerate().map(move |(si, s)| (pi, si, s))) {
        for &(piece_page, piece) in pieces.get(&s.id).into_iter().flatten() {
            for pin in 0..prj.pages[piece_page].symbols[piece].pins.len() {
                let Some(last) = s.pins.len().checked_sub(1) else { continue };
                let (own, there) = (PinRef { page, sym, pin: pin.min(last) }, PinRef { page: piece_page, sym: piece, pin });
                out.entry(own).or_default().push(there);
                out.entry(there).or_default().push(own);
            }
        }
    }
    out
}
