//! Physical target paths through user-defined junctions with spaced connection points.

use super::*;
use crate::model::{Junction, TeeDir};
use std::collections::{HashMap, HashSet};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

pub(super) struct TracedPaths {
    pub pairs: Vec<[PinRef;2]>,
    pub wire_routes: Vec<Vec<(usize,u64)>>,
}

#[derive(Clone, PartialEq)]
struct Site {
    page: usize,
    symbol: Option<u64>,
    points: Vec<P>,
    links: Vec<(usize, usize)>,
    arms: Vec<TeeDir>,
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Key {
    Pin(usize, u64, usize),
    Wire(usize, u64, (i64, i64)),
    Port(usize, usize),
    Named(String),
}

impl Site {
    fn key(&self, site: usize, port: usize) -> Key {
        if self.arms.is_empty() { Key::Pin(self.page, self.symbol.expect("symbol junction"), port) } else { Key::Port(site, port) }
    }
}

#[derive(PartialEq)]
pub(super) struct Paths {
    nets: HashMap<usize, Vec<Site>>,
    attachments: HashMap<usize,Vec<Attachment>>,
    /// The cable and core of each connection a core row carries (plan 2.29, PR 3b-2). Rows of
    /// cores a wire names are left out: the wires say where those run, and the row is out of
    /// date once such a wire is reconnected.
    pub rows: Rows,
    /// Those rows in the order of the cables, and their places by the lower end of the connection.
    cores: Vec<(CoreName,ConnectionKey)>,
    by_end: HashMap<(u64,usize),Vec<usize>>,
}

/// A cable tag and the name of a core of it.
type CoreName=(String,String);

/// The core rows with a connection whose core no wire names ([`Paths::rows`]).
fn unnamed_rows(prj:&Project)->Vec<(CoreName,ConnectionKey)> {
    if prj.cables.iter().all(|c|c.core_rows.is_empty()) {return Vec::new();}
    rows_but(&prj.cables,&prj.pages.iter().flat_map(named_on).collect())
}

/// The cable and core of the wires of a page that name both.
fn named_on(pg:&Page)->impl Iterator<Item=(&str,&str)> {
    pg.wires.iter().filter(|w|!w.cable.is_empty() && !w.core.is_empty()).map(|w|(w.cable.as_str(),w.core.as_str()))
}

/// The core rows of `cables` with a connection but for the cores `named`.
fn rows_but(cables:&[crate::model::Cable],named:&HashSet<(&str,&str)>)->Vec<(CoreName,ConnectionKey)> {
    let mut out=Vec::new();
    for c in cables {
        let names=c.core_list();
        for r in c.core_rows.iter().filter(|r|names.contains(&r.name) && !named.contains(&(c.tag.as_str(),r.name.as_str()))) {
            if let Some(key)=r.connection {out.push(((c.tag.clone(),r.name.clone()),key));}
        }
    }
    out
}

/// Whether the drawn targets of the wire `w` of `pg` count: its net is traced.
fn targets_drawn(pg:&Page,w:&crate::model::Wire)->bool {
    pg.values.use_drawn_wire_targets() || w.explicit_junctions==Some(true)
}

/// What [`Paths::new`] reads of one page to tell whether a net is traced, and all it reads of it where none is.
#[derive(PartialEq)]
pub(super) struct PageRoutes {
    /// A net is traced for what is on this page.
    pub traced: bool,
    /// The cable and core of the wires that name both.
    named: std::collections::BTreeSet<CoreName>,
}

impl PageRoutes {
    /// Those of `pg`; `prj` has the symbols.
    pub fn new(prj:&Project,pg:&Page,open:&Netlist)->Self {
        let wired=|id:Option<&usize>|id.is_some_and(|id|!open.nets[*id].fluid);
        let symbols=prj.symbol_table();
        let routed=|s:&SymbolInst|symbols.get(&s.sym).filter(|d|d.directed_junction).is_some_and(|d|(0..d.pins.len()).any(|i|wired(open.connection_point_net.get(&(s.id,i)))));
        Self {
            traced: pg.wires.iter().any(|w|targets_drawn(pg,w) && wired(open.wire_net.get(&w.id))) || pg.symbols.iter().any(routed),
            named: named_on(pg).map(|(cable,core)|(cable.to_string(),core.to_string())).collect(),
        }
    }
}

#[derive(Clone, PartialEq)]
struct Attachment {
    page: usize,
    point: P,
    symbol: u64,
    pin: usize,
    mask: u8,
    side_contact: bool,
    name: Option<String>,
    bridges: Vec<usize>,
}

impl Paths {
    pub fn new(prj: &Project, open: &Netlist) -> Self {
        Self::with_local_routes(prj,open,false)
    }

    /// [`Paths::new`] of a project of the cables `cables` and the pages `pages`, none of which has a traced net.
    pub(super) fn untraced(cables:&[crate::model::Cable],pages:&[Arc<PageRoutes>])->Self {
        Self::of_cores(rows_but(cables,&pages.iter().flat_map(|p|&p.named).map(|(cable,core)|(cable.as_str(),core.as_str())).collect()))
    }

    /// Whether the net `net` is traced.
    pub fn traced(&self,net:usize)->bool {
        self.nets.contains_key(&net)
    }

    fn with_local_routes(prj:&Project,open:&Netlist,all:bool)->Self {
        let mut nets: HashMap<usize, Vec<Site>> = HashMap::new();
        let symbols=prj.symbol_table();
        for pg in &prj.pages {
            for w in &pg.wires {
                if all || targets_drawn(pg,w) {
                    if let Some(&id)=open.wire_net.get(&w.id).filter(|id|!open.nets[**id].fluid) {nets.entry(id).or_default();}
                }
            }
        }
        for (page, pg) in prj.pages.iter().enumerate() {
            for s in &pg.symbols {
                let Some(def) = symbols.get(&s.sym).filter(|d| d.directed_junction) else { continue };
                let site = Site { page, symbol: Some(s.id), points: (0..def.pins.len()).map(|i| def.pin_world(i, s.pos, s.rot, s.mirror)).collect(), links: def.bridges.clone(), arms: Vec::new() };
                let ids: HashSet<usize> = (0..def.pins.len()).filter_map(|i| open.connection_point_net.get(&(s.id, i)).copied()).collect();
                for id in ids {
                    if open.nets[id].fluid {continue;}
                    nets.entry(id).or_default().push(site.clone());
                }
            }
        }
        // Without a traced net nothing is attached to one.
        if nets.is_empty() {return Self::of_cores(unnamed_rows(prj));}
        let mut attachments:HashMap<usize,Vec<Attachment>>=HashMap::new();
        let shown=super::shown_keys(prj,open.nets.iter().flat_map(|n|n.view_pins.iter()));
        for (page,pg) in prj.pages.iter().enumerate() {
            for s in &pg.symbols {
                let Some(def)=symbols.get(&s.sym) else {continue;};
                let name=match def.func {
                    Func::Potential if !s.label.is_empty()=>Some(format!("pot:{}",s.label)),
                    Func::Interruption if !s.label.is_empty()=>Some(format!("int:{}",s.interruption_key())),
                    _=>None,
                };
                for pin in 0..def.pins.len() {
                    let Some(&id)=open.connection_point_net.get(&(s.id,pin)).filter(|id|nets.contains_key(id)) else {continue;};
                    let bridges=if !def.directed_junction && !def.func.has_tag() {
                        def.bridges.iter().filter(|(a,_)|*a==pin).map(|(_,b)|*b).collect()
                    } else {s.passages(&def).into_iter().filter_map(|(a,b)|if a==pin {Some(b)} else {(b==pin).then_some(a)}).collect()};
                    attachments.entry(id).or_default().push(Attachment {page,point:def.pin_world(pin,s.pos,s.rot,s.mirror),symbol:s.id,pin,mask:def.pin_connection_directions(pin,s.rot,s.mirror),side_contact:def.pins[pin].internal || !def.func.has_tag(),name:name.clone().or_else(||super::shown_name(&shown,s,pin)),bridges});
                }
            }
        }
        Self { nets,attachments,..Self::of_cores(unnamed_rows(prj)) }
    }

    /// Whether a core row carries a connection: only then [`Paths::of_nets`] asks for symbols.
    pub fn carries(&self) -> bool {
        !self.cores.is_empty()
    }

    /// What [`Paths::trace`] and the pairs read of these for the nets `nets` of `open` alone, by their place in `nets`;
    /// `symbol`: the ID of the symbol of a connection point.
    pub fn of_nets(&self, symbol: impl Fn(&PinRef) -> u64, open: &Netlist, nets: &[usize]) -> Self {
        let mut at: Vec<usize> = Vec::new();
        if !self.cores.is_empty() {
            let ends = nets.iter().flat_map(|&ni| &open.nets[ni].pins).map(|p| (symbol(p), p.pin));
            at = ends.filter_map(|end| self.by_end.get(&end)).flatten().copied().collect();
            at.sort_unstable();
            at.dedup();
        }
        let of = |i: usize| nets.get(i).copied();
        let mut out = Self::of_cores(at.into_iter().map(|i| self.cores[i].clone()).collect());
        out.nets = (0..nets.len()).filter_map(|i| Some((i, self.nets.get(&of(i)?)?.clone()))).collect();
        out.attachments = (0..nets.len()).filter_map(|i| Some((i, self.attachments.get(&of(i)?)?.clone()))).collect();
        out
    }

    fn of_cores(cores: Vec<(CoreName, ConnectionKey)>) -> Self {
        let (mut rows, mut by_end) = (Rows::new(), HashMap::new());
        for (i, (core, key)) in cores.iter().enumerate() {
            rows.entry(*key).or_insert_with(|| core.clone());
            by_end.entry(key.ends()[0]).or_insert_with(Vec::new).push(i);
        }
        Self { nets: HashMap::new(), attachments: HashMap::new(), rows, cores, by_end }
    }

    /// The connections between connection points of `net` the core rows carry, with their cable
    /// and core (a row names the two ends of its connection, not its wires).
    fn rows_on(&self,prj:&Project,net:&Net)->Vec<(CoreName,[PinRef;2])> {
        if self.cores.is_empty() {return Vec::new();}
        let ends:HashMap<(u64,usize),PinRef>=net.pins.iter().map(|p|((prj.pages[p.page].symbols[p.sym].id,p.pin),*p)).collect();
        let mut at:Vec<usize>=ends.keys().filter_map(|end|self.by_end.get(end)).flatten().copied().collect();
        at.sort_unstable();
        at.into_iter().filter_map(|i| {
            let (core,key)=&self.cores[i];
            let [a,b]=key.ends();
            Some((core.clone(),[*ends.get(&a)?,*ends.get(&b)?]))
        }).collect()
    }

    pub fn trace(&self, prj: &Project, open: &Netlist, net: &Net, native: &[(usize, &Junction)]) -> Option<TracedPaths> {
        let id = open.wire_net.get(&net.wires.first()?.1)?;
        let mut sites = self.nets.get(id)?.clone();
        for &(page, j) in native {
            let arms = j.arms();
            let links = j.links().into_iter().filter_map(|(a,b)| Some((arms.iter().position(|d| *d == a)?, arms.iter().position(|d| *d == b)?))).collect();
            sites.push(Site { page, symbol: None, points: vec![j.pos; arms.len()], links, arms });
        }
        Some(trace(prj, net, &sites,self.attachments.get(id).map(Vec::as_slice).unwrap_or_default(),&self.rows_on(prj,net)))
    }
}

/// Traces drawn routes between exact connection points, without named cross-page
/// jumps. This includes virtual endpoints such as interruption points and junction
/// ports. The index of the project is built once for any number of routes.
pub struct LocalRoutes<'a> {
    prj:&'a Project,
    open:&'a Netlist,
    paths:Paths,
    tees:junctions::Tees<'a>,
    pages:HashMap<u64,usize>,
}

impl<'a> LocalRoutes<'a> {
    pub fn new(prj:&'a Project,open:&'a Netlist)->Self {
        let mut pages=HashMap::new();
        for (index,page) in prj.pages.iter().enumerate() {
            for s in &page.symbols {pages.entry(s.id).or_insert(index);}
        }
        Self {prj,open,paths:Paths::with_local_routes(prj,open,true),tees:junctions::Tees::new(prj),pages}
    }

    /// The wires from one connection point to another, if a drawn route joins them.
    pub fn route(&self,from:(u64,usize),to:(u64,usize))->Option<Vec<(usize,u64)>> {
        let (prj,open,paths)=(self.prj,self.open,&self.paths);
        let id=*open.connection_point_net.get(&from)?;
        if open.connection_point_net.get(&to)!=Some(&id) {return None;}
        let net=&open.nets[id];
        let mut sites=paths.nets.get(&id)?.clone();
        for (page,j) in self.tees.on_net(prj,net) {
            let arms=j.arms();
            let links=j.links().into_iter().filter_map(|(a,b)|Some((arms.iter().position(|d|*d==a)?,arms.iter().position(|d|*d==b)?))).collect();
            sites.push(Site {page,symbol:None,points:vec![j.pos;arms.len()],links,arms});
        }
        let graph=contacts::build(prj,net,&sites,paths.attachments.get(&id)?.as_slice());
        let pin_key=|(symbol,pin)| Some(Key::Pin(*self.pages.get(&symbol)?,symbol,pin));
        let a=*graph.nodes.get(&pin_key(from)?)?;
        let b=*graph.nodes.get(&pin_key(to)?)?;
        let mut edges=graph.local_edges;
        for (i,site) in sites.iter().enumerate() {
            for &(a,b) in &site.links {
                if let (Some(a),Some(b))=(graph.nodes.get(&site.key(i,a)),graph.nodes.get(&site.key(i,b))) {edges.push((*a,*b,0,None));}
            }
        }
        let graph=graph_of(graph.uf.parent.len(),&edges);
        if !reachable_nodes(&graph,&HashMap::new(),a).contains(&b) {return None;}
        Some(wire_route(&graph,a,b))
    }
}

fn node(nodes: &mut HashMap<Key, usize>, uf: &mut Uf, key: Key) -> usize {
    *nodes.entry(key).or_insert_with(|| uf.add())
}

fn wire_key(sites: &[Site], page: usize, wire: u64, q: P, other: P) -> Key {
    for (i, site) in sites.iter().enumerate().filter(|(_,s)| s.page == page && !s.arms.is_empty()) {
        if !site.points[0].same(q) { continue; }
        let delta = other - q;
        let direction = if delta.x.abs() > delta.y.abs() { if delta.x > 0. { TeeDir::Right } else { TeeDir::Left } }
                        else if delta.y > 0. { TeeDir::Down } else { TeeDir::Up };
        if let Some(port) = site.arms.iter().position(|d| *d == direction) { return site.key(i, port); }
    }
    Key::Wire(page, wire, q.key())
}

fn trace(prj: &Project, net: &Net, sites: &[Site], attachments:&[Attachment], rows:&[(CoreName,[PinRef;2])]) -> TracedPaths {
    let contacts::Graph {mut uf,nodes,mut edges,mut local_edges,names}=contacts::build(prj,net,sites,attachments);
    let mut pins: HashMap<usize,Vec<PinRef>> = HashMap::new();
    let physical=chained_pins(prj,net);
    let mut pin_nodes:HashMap<usize,Vec<PinRef>>=HashMap::new();
    for &pin in &physical {
        let s = &prj.pages[pin.page].symbols[pin.sym];
        let key = Key::Pin(pin.page,s.id,pin.pin);
        if let Some(n) = nodes.get(&key) {
            pins.entry(uf.find(*n)).or_default().push(pin);
            pin_nodes.entry(*n).or_default().push(pin);
        }
    }
    let ContactGraph {graph:connections,pins:contact_pins,canonical}=contact_graph(uf.parent.len(),&edges,&pin_nodes);
    let mut components = HashMap::new();
    for (i,site) in sites.iter().enumerate() {
        for port in 0..site.points.len() {
            if let Some(n) = nodes.get(&site.key(i,port)) {
                components.insert((i,port),canonical[*n]);
            }
        }
    }
    let places:HashMap<PinRef,usize>=physical.iter().enumerate().map(|(i,p)|(*p,i)).collect();
    let reached=components.keys().filter_map(|&(site,port)| {
        let start=*nodes.get(&sites[site].key(site,port))?;
        let mut reached=reachable_pins(&connections,&contact_pins,canonical[start]);
        // The first in schematic order starts the connections of a source.
        if let Some(first)=(0..reached.len()).min_by_key(|&i|places[&reached[i]]) {reached[..=first].rotate_right(1);}
        Some(((site,port),reached))
    }).collect();
    let through=components.keys().filter_map(|&(site,port)| {
        let start=*nodes.get(&sites[site].key(site,port))?;
        let visited=reachable_nodes(&connections,&contact_pins,canonical[start]);
        let mut others:Vec<_>=components.keys().filter(|&&(s,p)|nodes.get(&sites[s].key(s,p)).is_some_and(|n|visited.contains(&canonical[*n]))).copied().collect();
        others.sort_unstable();
        Some(((site,port),others))
    }).collect();
    let context = Context::new(sites,reached,through);
    for (i,site) in sites.iter().enumerate() {
        for &(a,b) in &site.links {
            if let (Some(a),Some(b))=(nodes.get(&site.key(i,a)),nodes.get(&site.key(i,b))) {
                edges.push((*a,*b,0,None));
                uf.union(*a,*b);
            }
        }
    }
    let mut collected=Collected::new(&physical);
    let mut handed=Vec::new();
    for i in 0..sites.len() {
        for &(a,b) in &context.links[i] {
            let targets=context.beyond(i,b);
            for (from,from_handed) in context.beyond(i,a) {
                for &(to,to_handed) in &targets {
                    if context.sourceless[i] || from_handed || to_handed {handed.push([from,to]);} else {collected.add(from,to,false);}
                }
            }
        }
    }
    let mut groups: Vec<_> = pins.values().collect();
    groups.sort_by_key(|p| (p[0].page,p[0].sym,p[0].pin));
    local_edges.extend(names);
    let ContactGraph {graph:local_graph,pins:local_pins,..}=contact_graph(uf.parent.len(),&local_edges,&pin_nodes);
    for [a,b] in drawn_pairs(&local_graph,&local_pins) {collected.add(a,b,false);}
    for group in stretches(&local_graph,&local_pins,&physical) { for pair in group.windows(2) { collected.add(pair[0],pair[1],true); } }
    // Between the targets of a site without a source and of two sites with a common one there is only a wire where nothing else joins them.
    for [a,b] in handed {collected.add(a,b,true);}
    for group in groups { for pair in group.windows(2) { collected.add(pair[0],pair[1],true); } }
    let key_of=|pin:PinRef| {
        let s=&prj.pages[pin.page].symbols[pin.sym];
        nodes.get(&Key::Pin(pin.page,s.id,pin.pin)).copied()
    };
    // The devices the sites of a ring link that are still apart, as in [`super::junctions::trace`] (#2791).
    let mut last=HashMap::new();
    for &pin in &physical {
        let Some(at)=key_of(pin) else {continue;};
        if let Some(before)=last.insert(uf.find(at),pin) {collected.add(before,pin,true);}
    }
    let pairs=collected.pairs;
    let graph=graph_of(uf.parent.len(),&edges);
    let wire_routes=pairs.iter().map(|pair| {
        match (key_of(pair[0]),key_of(pair[1])) {
            (Some(a),Some(b))=>wire_route(&graph,a,b),
            _=>Vec::new(),
        }
    }).collect();
    let mut traced=TracedPaths {pairs,wire_routes};
    core_routes::extend(prj,net,&edges,&pin_nodes,&nodes,rows,&mut traced);
    traced
}

type Edge=(usize,u64,Option<(usize,u64)>);
type Segment=(usize,usize,u64,Option<(usize,u64)>);

fn graph_of(size:usize,edges:&[Segment])->Vec<Vec<Edge>> {
    let mut graph=vec![Vec::new();size];
    for &(a,b,length,wire) in edges {
        graph[a].push((b,length,wire));graph[b].push((a,length,wire));
    }
    graph
}

struct ContactGraph {
    graph: Vec<Vec<Edge>>,
    pins: HashMap<usize,Vec<PinRef>>,
    canonical: Vec<usize>,
}

fn contact_graph(size:usize,edges:&[Segment],pins:&HashMap<usize,Vec<PinRef>>)->ContactGraph {
    let mut uf=Uf {parent:(0..size).collect()};
    for &(a,b,length,wire) in edges {if length==0 && wire.is_none() {uf.union(a,b);}}
    let canonical:Vec<_>=(0..size).map(|n|uf.find(n)).collect();
    let segments:Vec<_>=edges.iter().filter_map(|&(a,b,length,wire)| {
        let (a,b)=(canonical[a],canonical[b]);(a!=b).then_some((a,b,length,wire))
    }).collect();
    let mut contacts:HashMap<usize,Vec<PinRef>>=HashMap::new();
    for (&at,pins) in pins {contacts.entry(canonical[at]).or_default().extend(pins);}
    ContactGraph {graph:graph_of(size,&segments),pins:contacts,canonical}
}

fn reachable_pins(graph:&[Vec<Edge>],pins:&HashMap<usize,Vec<PinRef>>,start:usize)->Vec<PinRef> {
    let mut out:Vec<_>=reachable_nodes(graph,pins,start).iter().filter_map(|at|pins.get(at)).flatten().copied().collect();
    out.sort_by_key(|p: &PinRef|(p.page,p.sym,p.pin));out.dedup();out
}

fn reachable_nodes(graph:&[Vec<Edge>],pins:&HashMap<usize,Vec<PinRef>>,start:usize)->HashSet<usize> {
    let mut stack=vec![start];let mut visited=HashSet::new();
    while let Some(at)=stack.pop() {
        if !visited.insert(at) {continue;}
        if pins.contains_key(&at) {continue;}
        stack.extend(graph[at].iter().map(|e|e.0));
    }
    visited
}

fn drawn_pairs(graph:&[Vec<Edge>],pins:&HashMap<usize,Vec<PinRef>>)->Vec<[PinRef;2]> {
    let mut out=Vec::new();
    for (&start,physical) in pins {
        for &pin in physical {
            let mut stack=vec![start];let mut visited=HashSet::new();
            while let Some(at)=stack.pop() {
                if !visited.insert(at) {continue;}
                if let Some(others)=pins.get(&at) {
                    for &other in others {if other!=pin {out.push([pin,other]);}}
                    if at!=start {continue;}
                }
                let mut exits=HashSet::new();
                for next in graph[at].iter().map(|e|e.0).filter(|n|*n!=at) {
                    exits.insert(next);
                    // A name can have an exit on every page: they are not all looked at from each of them.
                    if at!=start && exits.len()>2 {break;}
                }
                if at!=start && exits.len()>2 {continue;}
                stack.extend(exits);
            }
        }
    }
    for pair in &mut out {
        if (pair[0].page,pair[0].sym,pair[0].pin)>(pair[1].page,pair[1].sym,pair[1].pin) {pair.swap(0,1);}
    }
    out.sort_by_key(|p|(p[0].page,p[0].sym,p[0].pin,p[1].page,p[1].sym,p[1].pin));
    out.dedup();
    out
}

/// The connection points each stretch of joined wires between connection points leads to, in the order of `physical`.
fn stretches(graph:&[Vec<Edge>],pins:&HashMap<usize,Vec<PinRef>>,physical:&[PinRef])->Vec<Vec<PinRef>> {
    let mut uf=Uf {parent:(0..graph.len()).collect()};
    for (at,edges) in graph.iter().enumerate().filter(|(at,_)|!pins.contains_key(at)) {
        for edge in edges.iter().filter(|e|!pins.contains_key(&e.0)) {uf.union(at,edge.0);}
    }
    let node_of:HashMap<PinRef,usize>=pins.iter().flat_map(|(at,pins)|pins.iter().map(|p|(*p,*at))).collect();
    let mut out:Vec<Vec<PinRef>>=Vec::new();
    let mut places=HashMap::new();
    for pin in physical {
        let Some(&at)=node_of.get(pin) else {continue;};
        for edge in graph[at].iter().filter(|e|!pins.contains_key(&e.0)) {
            let place=*places.entry(uf.find(edge.0)).or_insert_with(|| {out.push(Vec::new());out.len()-1});
            if out[place].last()!=Some(pin) {out[place].push(*pin);}
        }
    }
    out
}

struct Collected {
    pairs:Vec<[PinRef;2]>,
    seen:HashSet<(PinRef,PinRef)>,
    pins:HashMap<PinRef,usize>,
    uf:Uf,
}

impl Collected {
    fn new(pins:&[PinRef])->Self {
        Self {pairs:Vec::new(),seen:HashSet::new(),pins:pins.iter().enumerate().map(|(i,p)|(*p,i)).collect(),uf:Uf {parent:(0..pins.len()).collect()}}
    }
    fn add(&mut self,a:PinRef,b:PinRef,only_separate:bool) {
        let (Some(&ia),Some(&ib))=(self.pins.get(&a),self.pins.get(&b)) else {return;};
        if a==b || only_separate && self.uf.find(ia)==self.uf.find(ib) {return;}
        let key=if (a.page,a.sym,a.pin)<=(b.page,b.sym,b.pin) {(a,b)} else {(b,a)};
        if self.seen.insert(key) {self.pairs.push([a,b]);self.uf.union(ia,ib);}
    }
}

fn wire_route(graph:&[Vec<Edge>],start:usize,end:usize)->Vec<(usize,u64)> {
    let mut distances=vec![u64::MAX;graph.len()];
    let mut previous=vec![None;graph.len()];
    let mut queue=BinaryHeap::from([(Reverse(0),start)]);
    distances[start]=0;
    while let Some((Reverse(cost),at))=queue.pop() {
        if at==end {break;}
        if cost!=distances[at] {continue;}
        for &(next,length,wire) in &graph[at] {
            if cost+length<distances[next] {
                distances[next]=cost+length;
                previous[next]=Some((at,wire));
                queue.push((Reverse(cost+length),next));
            }
        }
    }
    let mut out=Vec::new();
    let mut at=end;
    while let Some((from,wire))=previous[at] {
        if let Some(wire)=wire {if !out.contains(&wire) {out.push(wire);}}
        at=from;
    }
    out.reverse();
    out
}

struct Context<'a> {
    sites: &'a [Site],
    reached:HashMap<(usize,usize),Vec<PinRef>>,
    through:HashMap<(usize,usize),Vec<(usize,usize)>>,
    /// The links of each site between the ports that lead to a device, as in [`super::junctions::trace`]: a port without
    /// one hands its place over to the first port linked with it.
    links:Vec<Vec<(usize,usize)>>,
    /// Whether the port several links of a site meet at leads to no device.
    sourceless:Vec<bool>,
    /// The ports whose wires have a device to start from: one lies on them, or a site leads one there through a target port.
    fed:HashSet<(usize,usize)>,
}

impl<'a> Context<'a> {
    fn new(sites:&'a [Site],reached:HashMap<(usize,usize),Vec<PinRef>>,through:HashMap<(usize,usize),Vec<(usize,usize)>>)->Self {
        let mut context=Self {sites,reached,through,links:sites.iter().map(|site|site.links.clone()).collect(),sourceless:vec![false;sites.len()],fed:HashSet::new()};
        // All are looked for over the links as drawn, before the first is changed.
        let dead:Vec<_>=(0..sites.len()).flat_map(|i|(0..sites[i].points.len()).map(move |port|(i,port))).filter(|&at|!context.finds_device(at)).collect();
        for at in dead {
            context.sourceless[at.0]|=context.is_source(at);
            let ends:Vec<usize>=context.linked(at).map(|on|on.1).collect();
            let links=&mut context.links[at.0];
            links.retain(|&(a,b)|a!=at.1 && b!=at.1);
            if let Some((&first,others))=ends.split_first() {links.extend(others.iter().map(|&end|(first,end)));}
        }
        let feeding:HashSet<_>=context.through.keys().copied().filter(|&at|!context.is_source(at) && context.linked(at).any(|on|context.leads_to_device(on))).collect();
        context.fed=context.through.iter().filter(|&(at,others)|context.has_pins(*at) || others.iter().any(|on|feeding.contains(on))).map(|(at,_)|*at).collect();
        context
    }

    /// The ports linked with a port of the same site.
    fn linked(&self,(site,port):(usize,usize))->impl Iterator<Item=(usize,usize)>+'_ {
        self.links[site].iter().filter_map(move |&(a,b)|if a==port {Some((site,b))} else if b==port {Some((site,a))} else {None})
    }

    /// Whether several links of its site as drawn meet at a port.
    fn is_source(&self,(site,port):(usize,usize))->bool {
        self.sites[site].links.iter().filter(|&&(a,b)|a==port || b==port).count()>1
    }

    /// Whether the wires of a port lead to a device, over any ports of the other sites.
    fn finds_device(&self,from:(usize,usize))->bool {
        let mut stack=vec![from];
        let mut visited=HashSet::new();
        while let Some(at)=stack.pop() {
            if !visited.insert(at) {continue;}
            if self.has_pins(at) {return true;}
            stack.extend(self.through.get(&at).into_iter().flatten().filter(|entry|entry.0!=at.0));
            if at!=from {stack.extend(self.linked(at));}
        }
        false
    }

    fn has_pins(&self,at:(usize,usize))->bool {
        self.reached.get(&at).is_some_and(|pins|!pins.is_empty())
    }

    /// Whether a device lies beyond a port, over any other sites.
    fn leads_to_device(&self,from:(usize,usize))->bool {
        let mut stack=vec![from];
        let mut visited=HashSet::new();
        while let Some(at)=stack.pop() {
            if !visited.insert(at) {continue;}
            if self.has_pins(at) {return true;}
            for &entry in self.through.get(&at).into_iter().flatten().filter(|entry|entry.0!=at.0 && entry.0!=from.0) {stack.extend(self.linked(entry));}
        }
        false
    }

    /// The devices beyond a port. The flag tells that every way there leads over a site without a source, or from
    /// one source port into another one beside the source both have, as in [`super::junctions::trace`].
    fn beyond(&self,site: usize,port: usize) -> Vec<(PinRef,bool)> {
        let mut out:Vec<(PinRef,bool)> = Vec::new();
        let mut stack=vec![(site,port)];
        // Those ways are followed after all others.
        let (mut later,mut over)=(Vec::new(),false);
        let mut visited=HashSet::new();
        loop {
            let Some(at)=stack.pop() else {
                if later.is_empty() {break;}
                (stack,over)=(std::mem::take(&mut later),true);
                continue;
            };
            if !visited.insert(at) {continue;}
            // Of several devices on the wires of a source the first is it: the others are joined to it there.
            let all=if self.is_source(at) {1} else {usize::MAX};
            for &pin in self.reached.get(&at).into_iter().flatten().take(all) {
                if !out.iter().any(|(found,_)|*found==pin) {out.push((pin,over));}
            }
            let shared=!over && self.fed.contains(&at) && self.is_source(at);
            for &entry in self.through.get(&at).into_iter().flatten() {
                if entry.0==at.0 {continue;}
                let ways=if !over && self.sourceless[entry.0] || shared && self.is_source(entry) {&mut later} else {&mut stack};
                ways.extend(self.linked(entry));
            }
        }
        out
    }
}

mod contacts;

mod core_routes;

#[cfg(test)]
mod tests;
