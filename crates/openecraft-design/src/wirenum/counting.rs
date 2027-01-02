//! The numbers of a run of the wire numbering: each group counts on its own, and no number is given twice by accident.

use super::{kind_code, potential_of, wires_of, Plan, Start};
use crate::model::{NumberScheme, Project};
use crate::netlist::{Net, Netlist};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

pub(super) struct Counting<'a> {
    prj: &'a Project,
    bridged: &'a Netlist,
    units: &'a [Cow<'a, Net>],
    plan: &'a Plan,
    /// The numbers taken, and the designations that have a subcounter behind them.
    pub used: HashSet<String>,
    /// The next count of each group.
    counters: Vec<u64>,
    /// By group and text of its format: the next count.
    texts: HashMap<(usize, String), u64>,
    /// By group, page and column: the last count.
    per_column: HashMap<(usize, usize, usize), u32>,
    hoses: u32,
    /// The designation before the subcounter, by [`Plan::designation`].
    designations: HashMap<usize, String>,
    /// By group, designation and [`Plan::scope`]: the last count of the subcounter.
    subs: HashMap<(usize, String, usize), u64>,
    /// The numbers with a subcounter by the group that gave them: it may give them again in another scope.
    given: HashMap<String, usize>,
}

impl<'a> Counting<'a> {
    pub fn new(prj: &'a Project, bridged: &'a Netlist, units: &'a [Cow<'a, Net>], plan: &'a Plan, used: HashSet<String>) -> Counting<'a> {
        // Counted in u64: a start near the largest u32 cannot overflow.
        let counters = plan.groups().iter().map(|g| u64::from(g.start)).collect();
        Counting {
            prj, bridged, units, plan, used, counters,
            texts: HashMap::new(), per_column: HashMap::new(), hoses: 0, designations: HashMap::new(), subs: HashMap::new(), given: HashMap::new(),
        }
    }

    /// The unit `u` stays out of the run with its automatic number `number`: those that share its designation go on with it.
    pub fn stays(&mut self, u: usize, number: &str) {
        let Some(sub) = &self.plan.group(u).sub else { return };
        let designation = number.trim_end_matches(|c: char| c.is_ascii_digit());
        let Some(designation) = designation.strip_suffix(sub.separator()).filter(|d| !d.is_empty() && designation.len() < number.len()) else { return };
        self.used.insert(designation.to_string());
        self.designations.entry(self.plan.designation(u)).or_insert_with(|| designation.to_string());
    }

    /// The number of the connection that starts at `st`.
    pub fn next(&mut self, st: &Start) -> String {
        let (plan, u) = (self.plan, st.net);
        let sub = plan.group(u).sub.as_ref().filter(|_| !self.units[u].fluid);
        let Some(sub) = sub else {
            let number = self.designation(st);
            self.used.insert(number.clone());
            return number;
        };
        let designation = match self.designations.get(&plan.designation(u)) {
            Some(d) => d.clone(),
            None => {
                let d = self.designation(st);
                self.used.insert(d.clone());
                self.designations.insert(plan.designation(u), d.clone());
                d
            }
        };
        let group = plan.group_index(u);
        let count = self.subs.entry((group, designation.clone(), plan.scope(u, &self.units[u]))).or_insert(0);
        loop {
            *count += 1;
            let number = format!("{designation}{}{count}", sub.separator());
            if !self.used.contains(&number) || self.given.get(&number) == Some(&group) {
                self.used.insert(number.clone());
                self.given.insert(number.clone(), group);
                return number;
            }
        }
    }

    /// What the scheme of its group gives the connection, without a subcounter.
    fn designation(&mut self, st: &Start) -> String {
        let (plan, at) = (self.plan, self.plan.group_index(st.net));
        let (group, net) = (plan.group(st.net), &self.units[st.net]);
        match group.scheme {
            _ if net.fluid => loop {
                self.hoses += 1;
                let n = format!("{}{}", self.prj.fluid.prefix, self.hoses);
                if !self.used.contains(&n) {
                    return n;
                }
            },
            NumberScheme::Sequential => self.counted(at),
            NumberScheme::PageColumn => loop {
                let k = self.per_column.entry((at, st.page, st.col)).or_insert(0);
                *k += 1;
                let n = format!("{}{}.{}.{k}", group.prefix, self.prj.pages[st.page].name, st.shown_col);
                if !self.used.contains(&n) {
                    return n;
                }
            },
            NumberScheme::Potential => match potential_of(self.prj, net, self.bridged) {
                // Shared on purpose by all connections of the potential.
                Some(pot) if pot.named => pot.name.clone(),
                _ => self.counted(at),
            },
            NumberScheme::Format => self.formatted(at, st),
        }
    }

    fn count_text(&self, at: usize, n: u64) -> String {
        let digits = usize::from(self.plan.groups()[at].digits);
        format!("{n:0digits$}")
    }

    fn step(&self, at: usize) -> u64 {
        u64::from(self.plan.groups()[at].step.max(1))
    }

    fn counted(&mut self, at: usize) -> String {
        let step = self.step(at);
        loop {
            let n = format!("{}{}", self.plan.groups()[at].prefix, self.count_text(at, self.counters[at]));
            self.counters[at] += step;
            if !self.used.contains(&n) {
                return n;
            }
        }
    }

    fn formatted(&mut self, at: usize, st: &Start) -> String {
        let (prj, group, net) = (self.prj, &self.plan.groups()[at], &self.units[st.net]);
        let pot = potential_of(prj, net, self.bridged).filter(|p| p.named);
        let def = pot.and_then(|p| prj.potentials.iter().find(|d| d.name == p.name));
        let w = wires_of(prj, net);
        let color = w.iter().map(|w| w.color.as_str()).find(|c| !c.is_empty()).or(def.map(|d| d.color.as_str())).unwrap_or("");
        let cs = w.iter().map(|w| w.cross_section.as_str()).find(|c| !c.is_empty()).or(def.map(|d| d.cross_section.as_str())).unwrap_or("");
        let format = if group.format.trim().is_empty() { "{n}" } else { group.format.as_str() };
        let text = format
            .replace("{page}", &prj.pages[st.page].name)
            .replace("{column}", &st.shown_col.to_string())
            .replace("{row}", &st.row)
            .replace("{potential}", pot.map(|p| p.name.as_str()).unwrap_or(""))
            .replace("{kind}", def.map(|d| kind_code(d.kind)).unwrap_or(""))
            .replace("{color}", color)
            .replace("{cross_section}", &cs.replace(' ', ""));
        let text = format!("{}{text}", group.prefix);
        if !text.contains("{n}") {
            // Shared by all connections with the same text.
            return text;
        }
        let mut count = self.texts.get(&(at, text.clone())).copied().unwrap_or(u64::from(group.start));
        loop {
            let n = text.replace("{n}", &self.count_text(at, count));
            count += self.step(at);
            if !self.used.contains(&n) {
                self.texts.insert((at, text), count);
                return n;
            }
        }
    }
}
