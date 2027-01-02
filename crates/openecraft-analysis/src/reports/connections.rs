//! The connection list: after a change of device tags only the rows that name one of them are made again.

use super::kept::{Changed, State};
use super::{connection_cells, connection_target, pin_place, Table};
use openecraft_core::frame;
use openecraft_core::model::Project;
use openecraft_core::netlist::{as_drawn, connections_as_drawn, opened_terminals, supply_connections, Connection, Netlist, PinRef};
use openecraft_core::report_queries::Reader;
use openecraft_i18n::tr_const;
use std::collections::HashSet;

/// The connection list with what it was made from, for the next one.
struct List {
    state: State,
    /// The connections of its last rows.
    supplies: Vec<Connection>,
    table: Table,
}

/// The connection list of the reader's project, from the one before where only device tags changed.
pub(super) fn connection_list_kept(rd: &Reader) -> Table {
    const NAME: &str = "connection_list";
    let before = rd.take_kept::<List>(NAME).and_then(|mut l| l.follow(rd).then_some(l));
    let list = before.unwrap_or_else(|| List::new(State::read(rd)));
    let table = list.table.clone();
    rd.keep(NAME, list);
    table
}

/// The connections, then the supply connections ([`supply_connections`]) with their
/// potential as the source.
pub(super) fn connection_list(prj: &Project, nl: &Netlist, open: &Netlist, conns: &[Connection]) -> Table {
    let (nl, conns) = (as_drawn(prj, nl), connections_as_drawn(prj, conns));
    table(prj, &conns, &supply_connections(prj, &nl, open, &conns))
}

fn table(prj: &Project, conns: &[Connection], supplies: &[Connection]) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Wire no."), 0.8),
        (tr_const!("Potential"), 1.0),
        (tr_const!("From"), 1.6),
        (tr_const!("To"), 1.6),
        (tr_const!("Page"), 0.8),
        (tr_const!("Colour"), 0.8),
        ("Cross-section", 1.0),
        (tr_const!("Cable"), 1.0),
        (tr_const!("Core"), 0.6),
        (tr_const!("Wire type"), 1.0),
    ]);
    t.other_tag_columns = vec![2, 3, 7];
    for c in conns {
        t.push(row(prj, c), connection_target(prj, c));
    }
    push_supplies(&mut t, prj, supplies);
    t
}

fn row(prj: &Project, c: &Connection) -> Vec<String> {
    #[cfg(test)]
    super::kept::MADE.with(|m| m.set((m.get().0, m.get().1 + 1)));
    connection_cells(prj, c).into()
}

fn supply_row(prj: &Project, c: &Connection) -> Vec<String> {
    let mut cells = row(prj, c);
    cells[2] = c.net.clone();
    cells[4] = pin_place(prj, c.b);
    cells
}

fn push_supplies(t: &mut Table, prj: &Project, supplies: &[Connection]) {
    for c in supplies {
        t.push(supply_row(prj, c), Some((c.b.page, prj.pages[c.b.page].symbols[c.b.sym].id)));
    }
}

impl List {
    fn new(state: State) -> List {
        let State { prj, netlist, open, connections, .. } = &state;
        let (supplies, table) = frame::with_column_offsets(prj, || {
            let (nl, conns) = (as_drawn(prj, netlist), connections_as_drawn(prj, connections));
            let supplies = supply_connections(prj, &nl, open, &conns);
            let table = table(prj, &conns, &supplies);
            (supplies, table)
        });
        List { state, supplies, table }
    }

    /// Goes on to the project of now; `false` when it has to be made anew.
    fn follow(&mut self, rd: &Reader) -> bool {
        let Some(changed) = self.state.follow(rd) else { return false };
        if changed.tags.is_empty() && !changed.sources {
            return true;
        }
        let State { prj, netlist, open, connections, .. } = &self.state;
        // The nets of the state have every terminal closed.
        if opened_terminals(prj).next().is_some() {
            return false;
        }
        let numbers = numbers_may_change(prj, open, &changed, &self.supplies);
        let (table, supplies) = (&mut self.table, &mut self.supplies);
        frame::with_column_offsets(prj, || {
            let named = |c: &Connection| [c.a, c.b].iter().any(|p| changed.named.contains(&(p.page, p.sym)));
            for (cells, c) in table.rows.iter_mut().zip(connections.iter()).filter(|(_, c)| named(c)) {
                *cells = row(prj, c);
            }
            let first = connections.len();
            if numbers {
                *supplies = supply_connections(prj, netlist, open, connections);
                table.rows.truncate(first);
                table.targets.truncate(first);
                push_supplies(table, prj, supplies);
            } else {
                for (cells, c) in table.rows[first..].iter_mut().zip(supplies.iter()).filter(|(_, c)| named(c)) {
                    *cells = supply_row(prj, c);
                }
            }
        });
        true
    }
}

/// Whether the number of a supply connection may be another one: of two definition points on a connection between two
/// connection points the one nearer its source gives it, and the tags of the two can say which one that is
/// ([`openecraft_core::netlist::source_of`]).
fn numbers_may_change(prj: &Project, open: &Netlist, changed: &Changed, supplies: &[Connection]) -> bool {
    // Which connections a group by wire takes can change with anything in the project.
    let parts = prj.wire_numbering.by_wire();
    if changed.sources || parts && prj.wire_numbering.per != openecraft_core::model::NumberPer::Wire {
        return true;
    }
    let to: HashSet<PinRef> = supplies.iter().map(|c| c.b).collect();
    // A number of its own for each wire: a part of any net can lie between two points.
    changed.nets(open).into_iter().map(|n| &open.nets[n].pins).any(|pins| (parts || pins.iter().collect::<HashSet<_>>().len() == 2) && pins.iter().any(|p| to.contains(p)))
}
