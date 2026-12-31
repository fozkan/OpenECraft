use super::*;
use crate::geom::p;
use crate::model::{SymbolInst, Wire};
use crate::symlib::{UserPin, UserSymbol};

#[test]
fn local_route_keeps_the_exact_interruption_endpoint_without_named_shortcuts() {
    let mut prj=Project::default();
    prj.symbols.push(UserSymbol {key:"user:point".into(),pins:vec![UserPin::default()],..Default::default()});
    prj.symbols.push(UserSymbol {key:"user:arrow".into(),func:Func::Interruption,pins:vec![UserPin::default()],..Default::default()});
    prj.pages[0].values.insert("page.explicit_wire_junctions".into(),"true".into());
    for (id,pos,key) in [(1,p(0.,0.),"user:point"),(2,p(10.,0.),"user:arrow"),(3,p(100.,0.),"user:arrow"),(4,p(110.,0.),"user:point")] {
        prj.pages[0].symbols.push(SymbolInst {id,sym:key.into(),pos,label:"PE".into(),..Default::default()});
    }
    for (id,a,b) in [(10,p(0.,0.),p(10.,0.)),(11,p(0.,0.),p(0.,20.)),(12,p(0.,20.),p(100.,20.)),(13,p(100.,20.),p(100.,0.)),(14,p(100.,0.),p(110.,0.))] {
        prj.pages[0].wires.push(Wire {id,a,b,..Default::default()});
    }
    let open=Netlist::build(&prj,false);
    assert_eq!(LocalRoutes::new(&prj,&open).route((1,0),(3,0)),Some(vec![(0,11),(0,12),(0,13)]));
    prj.pages[0].wires.retain(|w|w.id!=12);
    let open=Netlist::build(&prj,false);
    assert_eq!(open.connection_point_net[&(1,0)],open.connection_point_net[&(3,0)]);
    assert_eq!(LocalRoutes::new(&prj,&open).route((1,0),(3,0)),None);
    assert_eq!(LocalRoutes::new(&prj,&open).route((1,99),(3,0)),None);
}

#[test]
fn a_loop_can_return_to_another_port_of_the_starting_junction() {
    let pin=PinRef {page:0,sym:1,pin:0};let other=PinRef {page:0,sym:2,pin:0};
    let sites=vec![
        Site {page:0,symbol:Some(100),points:vec![p(0.,0.);3],links:vec![(0,1),(1,2)],arms:Vec::new()},
        Site {page:0,symbol:Some(100),points:vec![p(0.,0.);3],links:vec![(0,1),(0,2)],arms:Vec::new()},
    ];
    // Wires join port 0 and port 1 of both; a device lies at port 2 of each.
    let through=HashMap::from([((0,0),vec![(1,0)]),((1,0),vec![(0,0)]),((0,1),vec![(1,1)]),((1,1),vec![(0,1)])]);
    let context=Context::new(&sites,HashMap::from([((0,2),vec![pin]),((1,2),vec![other])]),through);
    assert_eq!(context.beyond(0,0).into_iter().collect::<HashSet<_>>(),HashSet::from([(pin,false),(other,false)]));
}

#[test]
fn physical_targets_stop_at_the_first_device_pin_on_each_branch() {
    let a=PinRef {page:0,sym:1,pin:0};let b=PinRef {page:0,sym:2,pin:0};let c=PinRef {page:0,sym:3,pin:0};
    let graph=graph_of(5,&[(0,1,1,None),(1,2,1,None),(2,3,1,None),(1,4,1,None)]);
    let pins=HashMap::from([(2,vec![a]),(3,vec![b]),(4,vec![c])]);
    assert_eq!(reachable_pins(&graph,&pins,0),vec![a,c]);
}

#[test]
fn drawn_targets_preserve_a_branch_at_a_device_connection_point() {
    let mut prj=Project::default();
    prj.symbols.push(UserSymbol {key:"user:point".into(),pins:vec![UserPin::default()],..Default::default()});
    for (id,pos) in [(1,p(40.,40.)),(2,p(80.,40.)),(3,p(100.,20.))] {
        prj.pages[0].symbols.push(SymbolInst {id,sym:"user:point".into(),tag:format!("-A{id}"),pos,..Default::default()});
    }
    for (i,(a,b)) in [(p(40.,40.),p(80.,40.)),(p(40.,40.),p(40.,20.)),(p(40.,20.),p(100.,20.))].into_iter().enumerate() {
        prj.pages[0].wires.push(Wire {id:10+i as u64,a,b,..Default::default()});
    }
    assert_eq!(endpoint_pairs(&prj),HashSet::from([(1,2),(2,3)]));
    prj.pages[0].values.insert("page.use_drawn_wire_targets".into(),"true".into());
    assert_eq!(endpoint_pairs(&prj),HashSet::from([(1,2),(1,3)]));
}

#[test]
fn a_chain_of_directed_junctions_keeps_the_common_source() {
    let mut prj=Project::default();
    prj.symbols.push(UserSymbol {key:"user:bus".into(),func:Func::Junction,directed_junction:true,
        pins:[p(-5.,0.),p(5.,0.),p(0.,5.)].into_iter().map(|pos|UserPin {pos,..Default::default()}).collect(),
        bridges:vec![(0,1),(0,2)],..Default::default()});
    prj.pages[0].symbols.push(SymbolInst {id:1,sym:"coil".into(),tag:"-K1".into(),pos:p(20.,100.),rot:1,..Default::default()});
    for (i,x) in [100.,180.,260.].into_iter().enumerate() {
        prj.pages[0].symbols.push(SymbolInst {id:2+i as u64,sym:"coil".into(),tag:format!("-K{}",i+2),pos:p(x,180.),..Default::default()});
        prj.pages[0].symbols.push(SymbolInst {id:10+i as u64,sym:"user:bus".into(),pos:p(x,100.),..Default::default()});
    }
    prj.pages[0].symbols.push(SymbolInst {id:5,sym:"coil".into(),tag:"-K5".into(),pos:p(340.,100.),rot:1,..Default::default()});
    let segments=[(p(24.,100.),p(95.,100.)),(p(105.,100.),p(175.,100.)),(p(185.,100.),p(255.,100.)),(p(265.,100.),p(336.,100.)),
                  (p(100.,105.),p(100.,176.)),(p(180.,105.),p(180.,176.)),(p(260.,105.),p(260.,176.))];
    for (i,(a,b)) in segments.into_iter().enumerate() {prj.pages[0].wires.push(Wire {id:100+i as u64,a,b,..Default::default()});}
    assert_eq!(endpoint_pairs(&prj),HashSet::from([(1,2),(1,3),(1,4),(1,5)]));
}

#[test]
fn cyclic_target_paths_have_a_bounded_traversal() {
    let sites:Vec<_>=(0..16).map(|_|Site {page:0,symbol:Some(100),points:vec![p(0.,0.);3],links:vec![(0,1),(0,2)],arms:Vec::new()}).collect();
    let all:Vec<_>=(0..sites.len()).flat_map(|site|(0..3).map(move |port|(site,port))).collect();
    let context=Context::new(&sites,HashMap::new(),all.iter().map(|p|(*p,all.clone())).collect());
    assert!(context.beyond(0,0).is_empty());
}

#[test]
fn coincident_pin_records_keep_electrical_membership_without_a_phantom_wire() {
    let mut prj=Project::default();
    prj.symbols.push(UserSymbol {key:"user:alias".into(),pins:vec![UserPin::default();2],..Default::default()});
    prj.pages[0].symbols=vec![
        SymbolInst {id:1,sym:"user:alias".into(),tag:"-A1".into(),pos:p(20.,40.),..Default::default()},
        SymbolInst {id:2,sym:"coil".into(),tag:"-K1".into(),pos:p(20.,80.),..Default::default()},
    ];
    prj.pages[0].wires.push(Wire {id:10,a:p(20.,40.),b:p(20.,76.),..Default::default()});
    let (nl,open)=(Netlist::build(&prj,true),Netlist::build(&prj,false));
    assert_eq!(connections(&prj,&nl,&open).len(),2,"implicit pages keep a connection per pin");
    prj.pages[0].values.insert("page.use_drawn_wire_targets".into(),"true".into());
    assert_eq!(nl.pin_net[&(1,0)],nl.pin_net[&(1,1)]);
    let physical=connections(&prj,&nl,&open);
    assert_eq!(physical.len(),1);
    assert_eq!((physical[0].a.sym,physical[0].a.pin,physical[0].b.sym),(0,0,1));
}

#[test]
#[allow(deprecated)]
fn internal_component_bridges_are_not_external_wires_or_shared_cable_properties() {
    let mut prj = Project::default();
    prj.symbols.push(UserSymbol { key: "user:internal".into(),func:Func::Main {mirror:false},
        pins:[p(-10.,0.),p(10.,0.)].into_iter().map(|pos|UserPin {pos,..Default::default()}).collect(),
        bridges:vec![(0,1)],..Default::default() });
    prj.pages[0].symbols=vec![
        SymbolInst {id:1,sym:"coil".into(),tag:"-K1".into(),pos:p(20.,100.),rot:1,..Default::default()},
        SymbolInst {id:2,sym:"user:internal".into(),tag:"-A1".into(),pos:p(100.,100.),..Default::default()},
        SymbolInst {id:3,sym:"coil".into(),tag:"-K2".into(),pos:p(180.,100.),rot:1,..Default::default()},
    ];
    prj.pages[0].wires=vec![
        Wire {id:10,a:p(24.,100.),b:p(90.,100.),cable:"-W1".into(),core:"BN".into(),color:"BU".into(),number:"101".into(),..Default::default()},
        Wire {id:11,a:p(110.,100.),b:p(176.,100.),cable:"-W2".into(),core:"BK".into(),color:"RD".into(),number:"102".into(),..Default::default()},
    ];
    let (nl,open)=(Netlist::build(&prj,true),Netlist::build(&prj,false));
    assert_eq!(nl.pin_net[&(1,0)],nl.pin_net[&(3,1)]);
    assert!(connections(&prj,&nl,&open).iter().all(|c|!c.route_traced),"device bridges alone do not start path tracing");
    prj.pages[0].values.insert("page.use_drawn_wire_targets".into(),"true".into());
    let connections=connections(&prj,&nl,&open);
    assert_eq!(connections.len(),2);
    assert!(!connections.iter().any(|c|c.a.sym==1 && c.b.sym==1));
    let properties:HashSet<_>=connections.iter().map(|c|(c.cable.as_str(),c.core.as_str(),c.color.as_str(),c.number.as_str())).collect();
    assert_eq!(properties,HashSet::from([("-W1","BN","BU","101"),("-W2","BK","RD","102")]));
}

fn star_project()->Project {
    let mut prj = Project::default();
    prj.symbols.push(UserSymbol { key: "user:star".into(), func: Func::Junction, directed_junction: true,
        pins: [p(-5.,0.),p(0.,-5.),p(5.,0.)].into_iter().map(|pos| UserPin { pos,..Default::default() }).collect(),
        bridges: vec![(0,1),(0,2)],..Default::default() });
    prj.pages[0].symbols = vec![
        SymbolInst { id:1,sym:"coil".into(),tag:"-K1".into(),pos:p(20.,100.),rot:1,..Default::default() },
        SymbolInst { id:2,sym:"coil".into(),tag:"-K2".into(),pos:p(100.,20.),..Default::default() },
        SymbolInst { id:3,sym:"coil".into(),tag:"-K3".into(),pos:p(180.,100.),rot:1,..Default::default() },
        SymbolInst { id:4,sym:"user:star".into(),pos:p(100.,100.),..Default::default() },
    ];
    for (i,(a,b)) in [(p(24.,100.),p(95.,100.)),(p(100.,24.),p(100.,95.)),(p(105.,100.),p(176.,100.))].into_iter().enumerate() {
        prj.pages[0].wires.push(Wire {id:10+i as u64,a,b,..Default::default()});
    }
    prj
}

fn endpoint_pairs(prj:&Project)->HashSet<(u64,u64)> {
    let (nl,open)=(Netlist::build(prj,true),Netlist::build(prj,false));
    connections(prj,&nl,&open).iter().map(|c| {
        let a=prj.pages[c.a.page].symbols[c.a.sym].id;
        let b=prj.pages[c.b.page].symbols[c.b.sym].id;
        (a.min(b),a.max(b))
    }).collect()
}

#[test]
fn imported_paths_combine_with_new_native_t_junctions() {
    let mut prj=star_project();
    prj.pages[0].symbols.push(SymbolInst {id:5,sym:"coil".into(),tag:"-K4".into(),pos:p(60.,180.),..Default::default()});
    prj.pages[0].wires.push(Wire {id:20,a:p(60.,100.),b:p(60.,176.),..Default::default()});
    prj.pages[0].junctions.push(Junction {id:21,..Junction::new(crate::model::JunctionKind::Tee,p(60.,100.))});
    assert_eq!(endpoint_pairs(&prj),HashSet::from([(1,5),(2,5),(3,5)]));
}

#[test]
fn spaced_junction_ports_preserve_the_authored_fanout_after_reopen() {
    let mut prj = Project::from_json(&star_project().to_json()).unwrap();
    assert_eq!(endpoint_pairs(&prj),HashSet::from([(1,2),(1,3)]));
    let before = crate::symlib::fingerprint(&prj.symbols);
    prj.symbols[0].directed_junction = false;
    assert_ne!(before,crate::symlib::fingerprint(&prj.symbols));
    assert_eq!(endpoint_pairs(&prj),HashSet::from([(1,2),(2,3)]));
}

#[test]
#[allow(deprecated)]
fn a_traced_pair_without_wires_keeps_the_properties_of_its_net() {
    let mut prj=Project::default();
    prj.symbols.push(UserSymbol {key:"user:point".into(),pins:vec![UserPin::default()],..Default::default()});
    for (id,x) in [(1,0.),(2,0.),(3,40.)] {
        prj.pages[0].symbols.push(SymbolInst {id,sym:"user:point".into(),tag:format!("-A{id}"),pos:p(x,0.),..Default::default()});
    }
    prj.pages[0].wires.push(Wire {id:10,a:p(0.,0.),b:p(40.,0.),color:"RD".into(),cross_section:"1.5".into(),number:"101".into(),
        cable:"-W1".into(),core:"BN".into(),explicit_junctions:Some(true),..Default::default()});
    let (nl,open)=(Netlist::build(&prj,true),Netlist::build(&prj,false));
    let all=connections(&prj,&nl,&open);
    let joined=all.iter().find(|c|c.wires.is_empty()).expect("pair without a wire");
    assert!(joined.route_traced);
    assert_eq!((joined.color.as_str(),joined.cross_section.as_str(),joined.number.as_str()),("RD","1.5","101"));
    assert_eq!((joined.cable.as_str(),joined.core.as_str()),("",""),"no conductor of its own");
    assert!(all.iter().any(|c|*c.wires==[(0,10)] && c.cable=="-W1"));
}

/// Plan 2.29, PR 3b-2: the parallel cores of a cable are found from its core rows, where the wires
/// name none: each row of the connection is a route of its own.
#[test]
fn parallel_core_routes_are_read_from_the_rows_without_wire_fields() {
    let mut prj=Project::default();
    prj.symbols.push(UserSymbol {key:"user:point".into(),pins:vec![UserPin::default()],..Default::default()});
    for (id,x) in [(1,-10.),(2,50.)] {
        prj.pages[0].symbols.push(SymbolInst {id,sym:"user:point".into(),tag:format!("-A{id}"),pos:p(x,0.),..Default::default()});
    }
    for (id,a,b) in [(8,p(-10.,0.),p(0.,0.)),(9,p(40.,0.),p(50.,0.)),(10,p(0.,0.),p(40.,0.)),(11,p(0.,0.),p(0.,20.)),
                     (12,p(0.,20.),p(40.,20.)),(13,p(40.,20.),p(40.,0.))] {
        prj.pages[0].wires.push(Wire {id,a,b,explicit_junctions:Some(true),..Default::default()});
    }
    let mut cable=crate::model::Cable {id:90,tag:"-W1".into(),cores:"OG WH".into(),..Default::default()};
    let key=ConnectionKey::new((1,0),(2,0));
    for (id,core) in [(91,"OG"),(92,"WH")] {cable.core_row_mut(core,||id).unwrap().connection=Some(key);}
    let (nl,open)=(Netlist::build(&prj,true),Netlist::build(&prj,false));
    assert_eq!(crate::netlist::connections(&prj,&nl,&open).len(),1,"without rows one connection");
    prj.cables.push(cable);
    let connections=crate::netlist::connections(&prj,&nl,&open);
    let routes:Vec<Vec<(usize,u64)>>=connections.iter().map(|c|c.wires.to_vec()).collect();
    assert_eq!(routes,[vec![(0,8),(0,10),(0,9)],vec![(0,8),(0,11),(0,12),(0,13),(0,9)]]);
    assert!(connections.iter().all(|c|c.key==key && c.route_traced));
}

/// A row carries a connection the drawing makes; one left over from other targets makes none.
#[test]
fn a_row_of_a_pair_the_junction_does_not_join_adds_no_connection() {
    let mut prj=star_project();
    // The connection points of -K2 and -K3 on the junction, as the drawn connections name them.
    let (nl,open)=(Netlist::build(&prj,true),Netlist::build(&prj,false));
    let ends:Vec<(u64,usize)>=connections(&prj,&nl,&open).iter().flat_map(|c|c.key.ends()).collect();
    let end=|id|*ends.iter().find(|e|e.0==id).unwrap();
    let mut cable=crate::model::Cable {id:90,tag:"-W1".into(),cores:"OG".into(),..Default::default()};
    cable.core_row_mut("OG",||91).unwrap().connection=Some(ConnectionKey::new(end(2),end(3)));
    prj.cables.push(cable);
    assert_eq!(endpoint_pairs(&prj),HashSet::from([(1,2),(1,3)]));
}

/// A drawing for [`drawn`]: its wires state their junctions.
#[derive(Clone)]
enum Draw {
    /// ID, page and place of a device.
    Device(u64,usize,P),
    Arrow(&'static str,usize,P),
    Potential(&'static str,usize,P),
    Wire(usize,P,P),
    Tee(usize,P,TeeDir),
}
use Draw::{Arrow,Device,Tee};

fn drawn(items:&[Draw])->Project {
    let mut prj=Project::default();
    for (key,func) in [("user:point",Func::Main {mirror:false}),("user:arrow",Func::Interruption),("user:potential",Func::Potential)] {
        prj.symbols.push(UserSymbol {key:key.into(),func,pins:vec![UserPin::default()],..Default::default()});
    }
    for (i,item) in items.iter().enumerate() {
        let id=1000+i as u64;
        let &(Device(_,page,_)|Arrow(_,page,_)|Draw::Potential(_,page,_)|Draw::Wire(page,..)|Tee(page,..))=item;
        while prj.pages.len()<=page {
            let n=prj.pages.len() as u64+1;
            prj.pages.push(Page::new(500+n,&n.to_string(),"",crate::model::PageKind::Schematic));
        }
        let pg=&mut prj.pages[page];
        let mut place=|id,sym:&str,pos,tag:String,label:&str|pg.symbols.push(SymbolInst {id,sym:sym.into(),pos,tag,label:label.into(),..Default::default()});
        match *item {
            Device(id,_,pos)=>place(id,"user:point",pos,format!("-A{id}"),""),
            Arrow(name,_,pos)=>place(id,"user:arrow",pos,String::new(),name),
            Draw::Potential(name,_,pos)=>place(id,"user:potential",pos,String::new(),name),
            Draw::Wire(_,a,b)=>pg.wires.push(Wire {id,a,b,explicit_junctions:Some(true),..Default::default()}),
            Tee(_,pos,dir)=>pg.junctions.push(Junction {id,dir,variant:1,..Junction::new(crate::model::JunctionKind::Tee,pos)}),
        }
    }
    prj
}

/// The drawing on one page: its pages side by side, a wire in the place of the two arrows of a name.
fn on_one_page(items:&[Draw])->Vec<Draw> {
    let at=|page:usize,q:P|p(q.x+page as f32*1000.,q.y);
    let mut arrows:std::collections::BTreeMap<&str,Vec<P>>=Default::default();
    let mut out=Vec::new();
    for item in items {
        out.push(match *item {
            Device(id,page,q)=>Device(id,0,at(page,q)),
            Arrow(name,page,q)=>{arrows.entry(name).or_default().push(at(page,q));continue;}
            Draw::Potential(name,page,q)=>Draw::Potential(name,0,at(page,q)),
            Draw::Wire(page,a,b)=>Draw::Wire(0,at(page,a),at(page,b)),
            Tee(page,q,dir)=>Tee(0,at(page,q),dir),
        });
    }
    out.extend(arrows.values().map(|q|{assert_eq!(q.len(),2);Draw::Wire(0,q[0],q[1])}));
    out
}

/// The pairs of the drawing, each once.
fn drawn_ends(prj:&Project)->Vec<(u64,u64)> {
    let (nl,open)=(Netlist::build(prj,true),Netlist::build(prj,false));
    let mut out:Vec<(u64,u64)>=connections(prj,&nl,&open).iter().map(|c| {
        let [a,b]=c.key.ends();assert!(c.route_traced && a.0!=b.0);(a.0,b.0)
    }).collect();
    out.sort_unstable();
    let all=out.len();out.dedup();assert_eq!(out.len(),all,"a pair twice");
    out
}

/// Device 1 on page 1 with a wire through `Z1` to device 2 and one through `Z2` to device 3 on page 2.
fn two_interruptions()->Vec<Draw> {
    vec![Device(1,0,p(200.,200.)),Device(2,1,p(120.,200.)),Device(3,1,p(200.,200.)),
        Arrow("Z1",0,p(20.,160.)),Draw::Wire(0,p(200.,200.),p(200.,160.)),Draw::Wire(0,p(200.,160.),p(20.,160.)),
        Arrow("Z1",1,p(20.,160.)),Draw::Wire(1,p(120.,200.),p(120.,160.)),Draw::Wire(1,p(120.,160.),p(20.,160.)),
        Arrow("Z2",0,p(20.,240.)),Draw::Wire(0,p(200.,200.),p(200.,240.)),Draw::Wire(0,p(200.,240.),p(20.,240.)),
        Arrow("Z2",1,p(20.,180.)),Draw::Wire(1,p(200.,200.),p(200.,180.)),Draw::Wire(1,p(200.,180.),p(20.,180.))]
}

/// #2684: the wire list gave 1-2 and 2-3.
#[test]
fn each_wire_goes_through_its_own_interruption_point() {
    let items=two_interruptions();
    let mut prj=drawn(&items);
    assert_eq!(drawn_ends(&prj),[(1,2),(1,3)]);
    assert_eq!(drawn_ends(&drawn(&on_one_page(&items))),[(1,2),(1,3)],"on one page");
    let (nl,open)=(Netlist::build(&prj,true),Netlist::build(&prj,false));
    let wires:Vec<Vec<(usize,u64)>>=connections(&prj,&nl,&open).iter().map(|c|c.wires.to_vec()).collect();
    assert_eq!(wires,[vec![(0,1004),(0,1005),(1,1008),(1,1007)],vec![(0,1010),(0,1011),(1,1014),(1,1013)]]);
    let page=prj.pages.remove(0);prj.pages.push(page);
    assert_eq!(drawn_ends(&prj),[(1,2),(1,3)],"pages in the other order");
}

/// From page 1 through page 2 to page 3 without a device on page 2, and on from device 3 through `Z4`.
#[test]
fn a_wire_goes_on_through_a_chain_of_interruption_points() {
    let mut items=two_interruptions();
    items.retain(|i|!matches!(i,Device(2,..)));
    items.extend([Draw::Wire(1,p(120.,200.),p(120.,300.)),Arrow("Z3",1,p(120.,300.)),Arrow("Z3",2,p(20.,20.)),Draw::Wire(2,p(20.,20.),p(80.,20.)),Device(2,2,p(80.,20.)),
        Draw::Wire(1,p(200.,200.),p(300.,200.)),Arrow("Z4",1,p(300.,200.)),Arrow("Z4",2,p(20.,60.)),Draw::Wire(2,p(20.,60.),p(80.,60.)),Device(4,2,p(80.,60.))]);
    let mut prj=drawn(&items);
    assert_eq!(drawn_ends(&prj),[(1,2),(1,3),(3,4)]);
    assert_eq!(drawn_ends(&drawn(&on_one_page(&items))),[(1,2),(1,3),(3,4)]);
    prj.pages.reverse();
    assert_eq!(drawn_ends(&prj),[(1,2),(1,3),(3,4)]);
}

/// Devices 1 and 5 branch on page 1 before `Z1`, devices 3 and 4 on page 2 behind it; device 2, drawn between
/// them, hangs on device 1 through `Z2` alone.
fn branches_on_both_pages(symbols:bool)->Vec<Draw> {
    let mut items=vec![Device(1,0,p(0.,100.)),Device(5,0,p(50.,140.)),Draw::Wire(0,p(0.,100.),p(50.,100.)),Draw::Wire(0,p(50.,100.),p(50.,140.)),
        Draw::Wire(0,p(50.,100.),p(100.,100.)),Arrow("Z1",0,p(100.,100.)),Draw::Wire(0,p(0.,100.),p(0.,60.)),Arrow("Z2",0,p(0.,60.)),
        Arrow("Z1",1,p(20.,100.)),Draw::Wire(1,p(20.,100.),p(80.,100.)),Draw::Wire(1,p(80.,100.),p(80.,140.)),Draw::Wire(1,p(80.,100.),p(160.,100.)),
        Device(3,1,p(80.,140.)),Device(4,1,p(160.,100.)),
        Arrow("Z2",1,p(100.,20.)),Draw::Wire(1,p(100.,20.),p(120.,20.)),Device(2,1,p(120.,20.))];
    if symbols {items.extend([Tee(0,p(50.,100.),TeeDir::Down),Tee(1,p(80.,100.),TeeDir::Down)]);}
    items
}

#[test]
fn branches_on_both_sides_of_an_interruption_point_keep_to_their_wires() {
    for (symbols,want) in [(false,[(1,2),(1,5),(3,4),(3,5)]),(true,[(1,2),(1,3),(1,4),(1,5)])] {
        let items=branches_on_both_pages(symbols);
        assert_eq!(drawn_ends(&drawn(&items)),want,"symbols: {symbols}");
        assert_eq!(drawn_ends(&drawn(&on_one_page(&items))),want,"on one page, symbols: {symbols}");
    }
}

/// One name on three pages is a branch: the devices it joins are chained, one connection fewer than devices, also
/// where the arrow stands on the connection point.
#[test]
fn a_name_on_three_pages_joins_its_devices_once() {
    let wired=|page|[Arrow("Z1",page,p(20.,20.)),Draw::Wire(page,p(20.,20.),p(80.,20.)),Device(page as u64+1,page,p(80.,20.))];
    let mut items:Vec<Draw>=(0..3).flat_map(wired).collect();
    assert_eq!(drawn_ends(&drawn(&items)),[(1,2),(2,3)]);
    // Device 4 hangs on device 1 alone and stands before device 2 on its page.
    items.extend([Draw::Wire(0,p(80.,20.),p(120.,20.)),Arrow("Z2",0,p(120.,20.)),Arrow("Z2",1,p(20.,80.)),Draw::Wire(1,p(20.,80.),p(40.,80.)),Device(4,1,p(40.,80.))]);
    assert_eq!(drawn_ends(&drawn(&items)),[(1,2),(1,4),(2,3)]);
    let on_point:Vec<Draw>=(0..3).flat_map(|page|[Arrow("Z1",page,p(20.,20.)),Device(page as u64+1,page,p(20.,20.)),Draw::Wire(page,p(20.,20.),p(80.,20.))]).collect();
    assert_eq!(drawn_ends(&drawn(&on_point)),[(1,2),(2,3)]);
}

/// A potential does not say which wire goes on where: its devices stay chained in schematic order.
#[test]
fn devices_on_a_potential_of_several_pages_stay_chained_in_schematic_order() {
    let items:Vec<Draw>=(0..3).flat_map(|page| {
        let id=page as u64*2+1;
        [Draw::Potential("L1",page,p(20.,20.)),Draw::Wire(page,p(20.,20.),p(80.,20.)),Device(id,page,p(80.,20.)),Draw::Wire(page,p(80.,20.),p(140.,20.)),Device(id+1,page,p(140.,20.))]
    }).collect();
    assert_eq!(drawn_ends(&drawn(&items)),[(1,2),(2,3),(3,4),(4,5),(5,6)]);
}

/// A ring drawn over two pages has a wire more than it needs, as on one page.
#[test]
fn a_ring_over_two_pages_keeps_every_drawn_wire() {
    let mut items=two_interruptions();
    items.push(Draw::Wire(1,p(120.,200.),p(200.,200.)));
    assert_eq!(drawn_ends(&drawn(&items)),[(1,2),(1,3),(2,3)]);
    assert_eq!(drawn_ends(&drawn(&on_one_page(&items))),[(1,2),(1,3),(2,3)]);
}

/// #2696: device 1 on page 1 feeds the T-junctions of two pages through one name; their targets are no sources of each other.
#[test]
fn a_device_on_a_name_feeds_the_junctions_of_every_page_once() {
    let mut items=vec![Device(1,0,p(0.,100.)),Draw::Wire(0,p(0.,100.),p(50.,100.)),Arrow("Z1",0,p(50.,100.))];
    for page in 1..3 {
        let id=page as u64*2;
        items.extend([Arrow("Z1",page,p(20.,100.)),Draw::Wire(page,p(20.,100.),p(80.,100.)),Tee(page,p(80.,100.),TeeDir::Down),
            Draw::Wire(page,p(80.,100.),p(80.,140.)),Device(id,page,p(80.,140.)),Draw::Wire(page,p(80.,100.),p(160.,100.)),Device(id+1,page,p(160.,100.))]);
    }
    let mut prj=drawn(&items);
    assert_eq!(drawn_ends(&prj),[(1,2),(1,3),(1,4),(1,5)]);
    prj.pages.reverse();
    assert_eq!(drawn_ends(&prj),[(1,2),(1,3),(1,4),(1,5)],"pages in the other order");
}

/// The sources of two T-junctions face each other and no device feeds them: every pair across stays, on one page and over two.
#[test]
fn sources_facing_each_other_keep_their_pairs() {
    let mut items=vec![];
    for (page,x,dx) in [(0,100.,-1.),(1,100.,1.)] {
        let id=page as u64*2+1;
        items.extend([Tee(page,p(x,100.),TeeDir::Down),Draw::Wire(page,p(x,100.),p(x,140.)),Device(id,page,p(x,140.)),
            Draw::Wire(page,p(x,100.),p(x+dx*50.,100.)),Device(id+1,page,p(x+dx*50.,100.)),Draw::Wire(page,p(x,100.),p(x-dx*50.,100.)),Arrow("Z1",page,p(x-dx*50.,100.))]);
    }
    let sources_inwards=|mut prj:Project| {
        for (i,j) in prj.pages.iter_mut().flat_map(|pg|&mut pg.junctions).enumerate() {j.variant=if i==0 {2} else {1};}
        prj
    };
    for items in [on_one_page(&items),items] {
        assert_eq!(drawn_ends(&sources_inwards(drawn(&items))),[(1,3),(1,4),(2,3),(2,4)]);
    }
}

/// A connection point shown again on two pages: a wire at a view ends at the point it shows.
#[test]
fn wires_at_the_pin_views_of_a_connection_point_end_there() {
    let mut items=vec![Device(1,0,p(0.,0.))];
    for page in 1..3 {items.extend([Draw::Wire(page,p(48.,36.),p(120.,36.)),Device(page as u64+1,page,p(120.,36.))]);}
    let mut prj=drawn(&items);
    prj.pages[0].symbols[0].pins=vec!["1".into()];
    while prj.new_id()<2000 {}
    for page in 1..3 {
        let view=crate::device_boxes::add_box(&mut prj,page,p(40.,40.),p(80.,64.),"-A1","").unwrap();
        prj.pages[page].symbols.iter_mut().find(|s|s.id==view).unwrap().box_role=crate::model::DeviceBoxRole::View;
        crate::device_boxes::place_point(&mut prj,page,p(48.,40.),0,"-A1","1").unwrap();
    }
    assert_eq!(drawn_ends(&prj),[(1,2),(1,3)]);
}

/// The pairs of the drawing without the drawn targets of its wires.
fn default_ends(mut prj:Project)->Vec<(u64,u64)> {
    for w in prj.pages.iter_mut().flat_map(|pg|&mut pg.wires) {w.explicit_junctions=None;}
    let mut out:Vec<_>=endpoint_pairs(&prj).into_iter().collect();
    out.sort_unstable();
    out
}

/// #2708: nothing is at the source of the T-junction but an arrow used nowhere else.
#[test]
fn a_junction_without_a_device_at_its_source_joins_its_targets() {
    let prj=drawn(&[Arrow("Z1",0,p(20.,100.)),Draw::Wire(0,p(20.,100.),p(80.,100.)),Tee(0,p(80.,100.),TeeDir::Down),
        Draw::Wire(0,p(80.,100.),p(80.,140.)),Device(1,0,p(80.,140.)),Draw::Wire(0,p(80.,100.),p(160.,100.)),Device(2,0,p(160.,100.))]);
    assert_eq!(drawn_ends(&prj),[(1,2)]);
    assert_eq!(default_ends(prj),[(1,2)]);
}

/// Two T-junctions on one page start at one wire that device 1 feeds.
#[test]
fn two_junctions_on_one_fed_source_join_each_device_once() {
    let mut items=vec![Device(1,0,p(0.,100.)),Draw::Wire(0,p(0.,100.),p(40.,100.))];
    for (id,y) in [(2,60.),(4,160.)] {
        items.extend([Draw::Wire(0,p(40.,100.),p(40.,y)),Draw::Wire(0,p(40.,y),p(80.,y)),Tee(0,p(80.,y),TeeDir::Down),
            Draw::Wire(0,p(80.,y),p(80.,y+30.)),Device(id,0,p(80.,y+30.)),Draw::Wire(0,p(80.,y),p(160.,y)),Device(id+1,0,p(160.,y))]);
    }
    let prj=drawn(&items);
    assert_eq!(drawn_ends(&prj),[(1,2),(1,3),(1,4),(1,5)]);
    assert_eq!(default_ends(prj),[(1,2),(1,3),(1,4),(1,5)]);
}

/// #2709: devices 1 and 9 meet at a dot before the T-junction; it starts at the first of them in schematic order.
#[test]
fn a_junction_starts_at_one_of_the_devices_on_its_source_wire() {
    let items=[Device(9,0,p(0.,40.)),Device(1,0,p(0.,0.)),Draw::Wire(0,p(0.,0.),p(40.,0.)),Draw::Wire(0,p(0.,40.),p(40.,0.)),Draw::Wire(0,p(40.,0.),p(60.,0.)),Arrow("Z1",0,p(60.,0.)),
        Arrow("Z1",1,p(20.,100.)),Draw::Wire(1,p(20.,100.),p(80.,100.)),Tee(1,p(80.,100.),TeeDir::Down),
        Draw::Wire(1,p(80.,100.),p(80.,140.)),Device(2,1,p(80.,140.)),Draw::Wire(1,p(80.,100.),p(160.,100.)),Device(3,1,p(160.,100.))];
    for items in [items.to_vec(),on_one_page(&items)] {
        let prj=drawn(&items);
        assert_eq!(drawn_ends(&prj),[(1,2),(1,3),(1,9)]);
        assert_eq!(default_ends(prj),[(1,2),(1,3),(1,9)]);
    }
}
