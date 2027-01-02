//! The connection points of a distributed terminal (roadmap F08.9): the function template of its part names them, and the
//! terminal and its pieces ([`Project::pieces`]) show each of them once.

use super::{areas, part_levels, part_of_terminal, terminals, Terminal};
use crate::model::{Project, SymbolInst};
use crate::parts::{FnKind, Part};
use openecraft_i18n::tr_fmt;

/// The number of the part of terminal `t` and the connection points of the function template the terminal fills. None where
/// the part names none, or not which are those of one terminal: a part of several levels as one function.
fn template(prj: &Project, t: &Terminal) -> Option<(String, Vec<String>)> {
    let s = &prj.pages[t.page].symbols[t.sym];
    let own = |part: &Part, place: usize| {
        let functions: Vec<_> = part.functions.iter().filter(|f| f.kind == FnKind::Terminal).collect();
        let f = match functions.as_slice() {
            [one] if part_levels(part) == 1 => one,
            [_, _, ..] => functions.get(place)?,
            _ => return None,
        };
        Some((part.number.clone(), f.pin_list())).filter(|(_, pins)| !pins.is_empty())
    };
    let area = areas::areas(prj, &s.tag).into_iter().find(|a| !a.part.is_empty() && a.terminals.iter().any(|x| x.id == t.id));
    let place = area.as_ref().and_then(|a| a.terminals.iter().position(|x| x.id == t.id));
    let part = part_of_terminal(prj, s)?;
    // Outside an area nothing says which of several functions the terminal is.
    if place.is_none() && part.functions.iter().filter(|f| f.kind == FnKind::Terminal).count() > 1 {
        return None;
    }
    own(&part, place.unwrap_or_default())
}

/// The connection points of the part of terminal `t`, as [`free_points`] gives them out; empty where the part names none.
pub(crate) fn part_points(prj: &Project, t: &Terminal) -> Vec<String> {
    template(prj, t).map(|(_, points)| points).unwrap_or_default()
}

/// The connection points one terminal of the part `number` has; empty where the part names none or is several terminals.
pub fn points_of(prj: &Project, db: &crate::parts::PartsDb, number: &str) -> Vec<String> {
    let part = crate::parts::find_part(prj, Some(db), number);
    let functions: Vec<_> = part.iter().flat_map(|p| &p.functions).collect();
    match functions.as_slice() {
        [one] if one.kind == FnKind::Terminal && part.as_ref().is_some_and(|p| part_levels(p) == 1) => one.pin_list(),
        _ => Vec::new(),
    }
}

/// The symbols of terminal `t`: its own, then those of its pieces.
pub(super) fn drawings<'a>(prj: &'a Project, t: &Terminal, of: &std::collections::HashMap<u64, Vec<(usize, usize)>>) -> Vec<&'a SymbolInst> {
    let further = of.get(&t.id).into_iter().flatten().map(|&(page, sym)| &prj.pages[page].symbols[sym]);
    std::iter::once(&prj.pages[t.page].symbols[t.sym]).chain(further).collect()
}

/// The designations of the `count` connection points of a new piece of terminal `id`: the next ones of its part that
/// nothing shows yet, empty where there are no more or the part names none.
pub fn free_points(prj: &Project, id: u64, count: usize) -> Vec<String> {
    open_points(prj, id).into_iter().chain(std::iter::repeat(String::new())).take(count).collect()
}

/// The connection points of the part of terminal `id` that neither it nor a piece shows, in the order of the part.
pub fn open_points(prj: &Project, id: u64) -> Vec<String> {
    let tag = prj.pages.iter().flat_map(|p| &p.symbols).find(|s| s.id == id).map(|s| s.tag.clone()).unwrap_or_default();
    let terminal = terminals(prj, &tag).into_iter().find(|t| t.id == id);
    let free = terminal.and_then(|t| {
        let shown: Vec<&str> = drawings(prj, &t, &prj.pieces()).into_iter().flat_map(|s| &s.pins).map(String::as_str).collect();
        // A terminal without designations of its own names no point, and neither do its pieces.
        let named = shown.iter().any(|p| !p.is_empty());
        template(prj, &t).filter(|_| named).map(|(_, points)| points.into_iter().filter(|p| !shown.contains(&p.as_str())).collect::<Vec<_>>())
    });
    free.unwrap_or_default()
}

/// What is wrong with the distributed terminals of `strip`, with the ids of their symbols: a connection point that two
/// drawings show, and one the part does not have. `of`: [`Project::pieces`].
pub fn findings(prj: &Project, strip: &str, of: &std::collections::HashMap<u64, Vec<(usize, usize)>>) -> Vec<(String, Vec<u64>)> {
    let mut out = Vec::new();
    if of.is_empty() {
        return out;
    }
    for t in terminals(prj, strip).iter().filter(|t| of.contains_key(&t.id)) {
        let drawn = drawings(prj, t, of);
        let mut points: Vec<&str> = drawn.iter().flat_map(|s| &s.pins).map(String::as_str).filter(|p| !p.is_empty()).collect();
        points.sort_by(|a, b| crate::model::natural_cmp(a, b));
        points.dedup();
        let shows = |p: &str| drawn.iter().filter(|s| s.pins.iter().any(|x| x == p)).map(|s| s.id).collect::<Vec<_>>();
        for p in &points {
            let ids = shows(p);
            if ids.len() > 1 {
                out.push((tr_fmt!("{}: connection point {} of terminal {} is drawn {} times", strip, p, t.key, ids.len()), ids));
            }
        }
        let Some((part, has)) = template(prj, t) else { continue };
        let other: Vec<&str> = points.into_iter().filter(|p| !has.iter().any(|h| h == p)).collect();
        if !other.is_empty() {
            let ids = other.iter().flat_map(|p| shows(p)).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
            out.push((tr_fmt!("{}: terminal {} shows connection points {}, which part {} does not have", strip, t.key, other.join(", "), part), ids));
        }
    }
    out
}
