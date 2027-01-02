//! Jumpers from the drawing (roadmap F08.7): a line between two terminals of one strip that stand
//! side by side is a jumper in the making. [`drawn`] lists these lines with what keeps one from
//! being a jumper, [`make`] turns those that fit into jumper links ([`StripData::links`]).

use openecraft_i18n::{tr, tr_fmt};
use crate::model::*;
use crate::netlist::Connection;
use crate::strips::{self, ElementKind, Terminal};

/// Why a line between two terminals stays a wire.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// Other terminals stand between them.
    Apart(Vec<String>),
    /// An end plate or end bracket lies between them.
    Blocked,
    DifferentLevels,
    /// They have different parts.
    MixedParts,
    /// The terminal with this key does not take the kind of jumper.
    Kind(String),
}

impl Why {
    pub fn text(&self) -> String {
        match self {
            Why::Apart(between) => tr_fmt!("not side by side: {} between them", between.join(", ")),
            Why::Blocked => tr("an end plate or end bracket lies between them").into(),
            Why::DifferentLevels => tr("on different levels").into(),
            Why::MixedParts => tr("of different parts").into(),
            Why::Kind(key) => tr_fmt!("terminal {} does not take this kind of jumper", key),
        }
    }
}

/// A line drawn between two terminals of a strip, in strip order.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    pub terminals: [Terminal; 2],
    /// Why it stays a wire; none: a jumper of the kind asked for fits.
    pub why: Option<Why>,
}

impl Drawn {
    pub fn title(&self) -> String {
        format!("{} – {}", self.terminals[0].key, self.terminals[1].key)
    }
}

/// The lines between two terminals of `strip` that no jumper replaces yet, in strip order: wires of
/// `conns` that are no cable cores. `kind`: the jumper they are to become.
pub fn drawn(prj: &Project, conns: &[Connection], strip: &str, kind: JumperKind) -> Vec<Drawn> {
    let list = strips::terminals(prj, strip);
    let layout = strips::strip_layout(prj, strip);
    let at = |t: &Terminal| layout.iter().position(|e| e.designations().contains(&t.key.as_str()));
    let place = |page: usize, sym: usize| list.iter().position(|t| (t.page, t.sym) == (page, sym));
    let mut pairs: Vec<(usize, usize)> = conns
        .iter()
        .filter(|c| c.cable.is_empty() && c.joint.is_empty())
        .filter_map(|c| {
            let (a, b) = (place(c.a.page, c.a.sym)?, place(c.b.page, c.b.sym)?);
            (list[a].key != list[b].key).then_some((a.min(b), a.max(b)))
        })
        .collect();
    pairs.sort_unstable();
    pairs.dedup();
    pairs
        .into_iter()
        .map(|(a, b)| {
            let (a, b) = (&list[a], &list[b]);
            let refuses = |t: &&Terminal| {
                let kinds = strips::accepted_kinds(prj, &prj.pages[t.page].symbols[t.sym], 0);
                !kinds.is_empty() && !kinds.iter().any(|k| k == kind.code())
            };
            let why = match (at(a), at(b)) {
                _ if a.level != b.level => Some(Why::DifferentLevels),
                (Some(i), Some(j)) => {
                    let (i, j) = (i.min(j), i.max(j));
                    let between = &layout[(i + 1).min(j)..j];
                    let terminals: Vec<String> = between.iter().filter(|e| matches!(e.kind, ElementKind::Terminal(_) | ElementKind::Spare(_))).map(|e| e.kind.title()).collect();
                    if !terminals.is_empty() {
                        Some(Why::Apart(terminals))
                    } else if !between.is_empty() {
                        Some(Why::Blocked)
                    } else if layout[i].part != layout[j].part {
                        Some(Why::MixedParts)
                    } else {
                        [a, b].iter().find(|t| refuses(t)).map(|t| Why::Kind(t.key.clone()))
                    }
                }
                _ => None,
            };
            Drawn { terminals: [a.clone(), b.clone()], why }
        })
        .collect()
}

/// Makes jumpers of `kind` of the lines of [`drawn`] that fit, and returns all of them: those with
/// a reason stay wires. The lines stay in the drawing.
pub fn make(prj: &mut Project, conns: &[Connection], strip: &str, kind: JumperKind) -> Vec<Drawn> {
    let list = drawn(prj, conns, strip, kind);
    let new: Vec<JumperLink> = list.iter().filter(|d| d.why.is_none()).map(|d| JumperLink::new(d.terminals[0].id, d.terminals[1].id, kind)).collect();
    if !new.is_empty() {
        let links = &mut prj.strips.entry(strip.to_string()).or_default().links;
        for l in new {
            // A jumper begun on one of the two alone goes on with this link.
            links.retain(|x| !(x.is_lone() && (l.touches(x.a.symbol))));
            links.push(l);
        }
    }
    list
}
