use super::*;

#[test]
fn cable_label_hit_areas_follow_the_drawn_text_without_changing_its_layout() {
    let mut prj = Project::default();
    prj.cables.push(Cable { id: 10, tag: "-W1".into(), cable_type: "NYM-J".into(), cores: "BN BU GNYE".into(), cross_section: "1.5".into(), ..Default::default() });
    for (a, b) in [(p(40., 60.), p(80., 60.)), (p(80., 60.), p(40., 60.)), (p(60., 40.), p(60., 80.)), (p(60., 80.), p(60., 40.))] {
        let cd = CableDef { id: 20, a, b, cable: "-W1".into(), shield: false, ..Default::default() };
        let mut draw = Rec::default();
        draw_cable_def(&mut draw, &prj, &prj.pages[0], &cd, Ink::Line);
        let areas = cable_def_text_bounds(&prj, &prj.pages[0], &cd);
        assert_eq!(draw.texts.len(), 3);
        assert_eq!(draw.line_positions, [(a, b)]);
        for ((q, text, size, anchor), area) in draw.texts.iter().zip(&areas) {
            let width = text_width(text, *size).max(*size);
            let offset = match anchor { Anchor::Left => width / 2., Anchor::Center => 0., Anchor::Right => -width / 2. };
            assert!(area.center().dist(*q + p(offset, 0.)) < 0.001);
        }
        if a == p(40., 60.) {
            assert_eq!(draw.texts[0].0, p(81.2, 57.));
            assert_eq!(draw.texts[1].0, p(81.2, 60.));
            assert_eq!(draw.texts[2].0, p(81.2, 63.));
        }
    }
}

#[test]
fn the_name_of_a_drawn_shield_stands_before_the_start_of_the_line() {
    let mut prj = Project::default();
    prj.cables.push(Cable { id: 10, tag: "-W1".into(), ..Default::default() });
    for (a, b, at) in [(p(40., 60.), p(80., 60.), p(38.8, 60.)), (p(80., 60.), p(40., 60.), p(81.2, 60.)), (p(60., 40.), p(60., 80.), p(60., 38.)), (p(60., 80.), p(60., 40.), p(60., 82.))] {
        let mut cd = CableDef { id: 20, a, b, cable: "-W1".into(), shield: true, shield_name: "S1".into(), ..Default::default() };
        let texts = |cd: &CableDef| {
            let mut draw = Rec::default();
            draw_cable_def(&mut draw, &prj, &prj.pages[0], cd, Ink::Line);
            draw.texts.iter().map(|t| (t.0, t.1.clone())).collect::<Vec<_>>()
        };
        let drawn = texts(&cd);
        assert_eq!((drawn.len(), &drawn[1].1), (2, &"S1".to_string()));
        assert!(drawn[1].0.dist(at) < 0.001, "{:?}", drawn[1].0);
        let areas = cable_def_text_bounds(&prj, &prj.pages[0], &cd);
        assert_eq!(areas.len(), 2);
        assert!(!areas[1].crosses(a, b) && !areas[1].overlaps(&areas[0]));
        cd.shield = false;
        assert_eq!((texts(&cd).len(), cable_def_text_bounds(&prj, &prj.pages[0], &cd).len()), (1, 1), "no shield drawn, no name");
    }
}

#[test]
fn frame_artwork_uses_live_page_properties_without_page_objects() {
    use crate::symbols::{PropertyBlock,BlockAlign};
    let mut project=Project::default();
    project.pages[0].frame="Source frame".into();
    project.pages[0].description="Initial caption".into();
    project.forms.frames.push(crate::frame::PlotFrame {name:"Source frame".into(),artwork:vec![
        Prim::Line {a:p(1.,2.),b:p(10.,2.),dashed: Default::default(), color: None, width: 0.0 },
        Prim::PropertyBlock(PropertyBlock {rows:vec![BlockRow::Property("page.description".into())],pos:p(10.,20.),
            step:p(0.,3.),size:2.,anchor:Anchor::Left,angle:0.,align:BlockAlign::Start,color:None})],..Default::default()});
    let mut first=Rec::default();draw_frame(&mut first,&project,0);
    assert_eq!(first.line_positions,vec![(p(1.,2.),p(10.,2.))]);
    assert!(first.rects.is_empty());
    assert!(first.texts.iter().any(|(_,text,_,_)|text=="Initial caption"));
    project.pages[0].description="Updated caption".into();
    let saved=serde_json::to_string(&project).unwrap();
    let reopened:Project=serde_json::from_str(&saved).unwrap();
    let mut second=Rec::default();draw_frame(&mut second,&reopened,0);
    assert!(second.texts.iter().any(|(_,text,_,_)|text=="Updated caption"));
    assert!(reopened.pages[0].symbols.is_empty() && reopened.pages[0].graphics().shapes().is_empty());
    project.forms.frames[0].visible=false;
    let mut hidden=Rec::default();draw_frame(&mut hidden,&project,0);
    assert!(hidden.line_positions.is_empty() && hidden.texts.is_empty());
}

#[test]
fn a_frame_numbers_its_columns_over_a_structure_level_and_shows_its_special_texts() {
    use crate::frame::{ColumnNumbering, PlotFrame};
    use crate::structure::Aspect;
    let mut prj = Project::default();
    prj.pages.clear();
    for (i, function) in ["A1", "A1", "A2"].into_iter().enumerate() {
        let mut page = crate::model::Page::new(i as u64 + 1, &(i + 1).to_string(), "", PageKind::Schematic);
        page.function = function.into();
        prj.pages.push(page);
    }
    crate::frame::set(&mut prj, PlotFrame { name: "Paths".into(), column_numbering: ColumnNumbering::Structure(Aspect::Function), ..Default::default() }).unwrap();
    prj.forms.default_frame = "Paths".into();
    // Column and row texts of the strips: the second page of =A1 goes on, =A2 starts again.
    let strip = |page: usize| {
        let mut d = Rec::default();
        draw_frame(&mut d, &prj, page);
        let top = crate::frame::of_page(&prj, page).border().min.y + 2.5;
        let mut columns: Vec<(f32, String)> = d.texts.iter().filter(|(q, ..)| q.y == top).map(|(q, t, ..)| (q.x, t.clone())).collect();
        columns.sort_by(|a, b| a.0.total_cmp(&b.0));
        (columns.into_iter().map(|c| c.1).collect::<Vec<_>>(), d.texts.iter().any(|(_, t, ..)| t == "A"))
    };
    let expect = |from: usize| ((from..from + 10).map(|c| c.to_string()).collect::<Vec<_>>(), true);
    assert_eq!(strip(0), expect(1));
    assert_eq!(strip(1), expect(11));
    assert_eq!(strip(2), expect(1));
    // Cross references name the column the strip shows.
    assert_eq!(crate::frame::reference(&prj, 1, p(16., 50.)), format!("/2{}11", prj.xref.separator));
    // Special texts of a frame drawing: project and page properties, frame properties and
    // the column and row at the text.
    prj.info.name = "Plant".into();
    let text = |pos: P, text: &str| Prim::Text { pos, text: text.into(), size: 2.5, anchor: Anchor::Left, angle: None, color: None, width_factor: 1.0 };
    prj.forms.frames[0].artwork = vec![
        text(p(20., 290.), "{project} {page}"),
        text(p(120., 290.), "{frame} {frame.paper} {frame.columns}x{frame.rows}"),
        text(p(220., 290.), "{frame.column.first}-{frame.column.last}"),
        text(p(16., 60.), "{frame.column}{frame.row}"),
    ];
    let mut d = Rec::default();
    draw_frame(&mut d, &prj, 1);
    let texts: Vec<&str> = d.texts.iter().map(|(_, t, ..)| t.as_str()).collect();
    assert_eq!(texts, ["Plant =A1/2", "Paths A3 10x6", "11-20", "11B"]);
}

#[test]
fn frame_texts_escape_and_trim_like_title_blocks_and_stay_empty_on_pages_without_strips() {
    use crate::frame::{ColumnNumbering, PlotFrame};
    let mut prj = Project::default();
    let at = prj.pages.len();
    crate::ops::add_page(&mut prj, PageKind::Report(ReportId::new("plugin_contents")), at);
    let text = |pos: P, text: &str| Prim::Text { pos, text: text.into(), size: 2.5, anchor: Anchor::Left, angle: None, color: None, width_factor: 1.0 };
    let artwork = vec![text(p(16., 60.), "{{frame.column}} { frame.row }"), text(p(16., 290.), "[{frame.column}|{frame.column.first}]")];
    crate::frame::set(&mut prj, PlotFrame { name: "Paths".into(), column_numbering: ColumnNumbering::Project, artwork, ..Default::default() }).unwrap();
    prj.forms.default_frame = "Paths".into();
    let drawn = |page: usize| {
        let mut d = Rec::default();
        draw_frame(&mut d, &prj, page);
        d.texts.into_iter().map(|t| t.1).collect::<Vec<_>>()
    };
    assert_eq!(drawn(0), ["{frame.column} B", "[1|1]"]);
    // A report page has no columns: neither its own nor a range of the next page's.
    assert_eq!(drawn(at), ["{frame.column} ", "[|]"]);
    assert_eq!(crate::frame::column_range(&prj, at), (String::new(), String::new()));
}

/// A freely drawn frame names its columns and rows by its path areas, in its texts and
/// its references; a generated frame draws its strips over them.
#[test]
fn path_areas_fill_the_texts_of_a_free_frame_and_the_strips() {
    use crate::frame::PlotFrame;
    let mut prj = Project::default();
    let text = |pos: P, text: &str| Prim::Text { pos, text: text.into(), size: 2.5, anchor: Anchor::Left, angle: None, color: None, width_factor: 1.0 };
    let (column_areas, row_areas) = (vec![[20.0, 200.0], [220.0, 40.0], [260.0, 140.0]], vec![[20.0, 30.0], [50.0, 200.0]]);
    let artwork = vec![text(p(100., 15.), "{frame.column}"), text(p(230., 15.), "{frame.column}"), text(p(15., 100.), "{frame.row}")];
    crate::frame::set(&mut prj, PlotFrame { name: "Free".into(), column_areas: column_areas.clone(), row_areas: row_areas.clone(), artwork, ..Default::default() }).unwrap();
    prj.forms.default_frame = "Free".into();
    let mut d = Rec::default();
    draw_frame(&mut d, &prj, 0);
    assert_eq!(d.texts.iter().map(|t| t.1.as_str()).collect::<Vec<_>>(), ["1", "2", "B"]);
    assert_eq!(crate::frame::column_of(&prj, 0, p(240.0, 100.0)), "2");
    assert_eq!(crate::frame::column_range(&prj, 0), ("1".into(), "3".into()));
    let generated = PlotFrame { column_areas, row_areas, ..Default::default() };
    let mut d = Rec::default();
    draw_plot_frame(&mut d, &prj, 0, &generated);
    let strip = |top: bool| d.texts.iter().filter(|t| if top { t.0.y < 14.0 } else { t.0.x < 14.0 && t.0.y < 250.0 }).map(|t| (t.0, t.1.as_str())).collect::<Vec<_>>();
    assert_eq!(strip(true).iter().map(|t| t.1).collect::<Vec<_>>(), ["1", "2", "3"]);
    assert!((strip(true)[1].0.x - 240.0).abs() < 1e-3);
    assert_eq!(strip(false).iter().map(|t| (t.1, t.0.y)).collect::<Vec<_>>(), [("A", 35.0), ("B", 150.0)]);
}

/// The frame editor's preview draws the title block in the edited frame, also when the
/// page uses another one.
#[test]
fn the_title_block_follows_the_frame_drawn() {
    let project = Project::default();
    let standard = crate::frame::PlotFrame::default();
    let low = crate::frame::PlotFrame { name: "Low".into(), title_height: 16.0, ..Default::default() };
    let (mut a, mut b) = (Rec::default(), Rec::default());
    draw_plot_frame(&mut a, &project, 0, &standard);
    draw_plot_frame(&mut b, &project, 0, &low);
    let below = |r: &Rec, y: f32| r.texts.iter().filter(|t| t.0.y > y).map(|t| (t.0, t.1.clone())).collect::<Vec<_>>();
    let (high, lower) = (below(&a, standard.area().max.y), below(&b, low.area().max.y));
    assert!(!high.is_empty());
    assert_eq!(high.len(), lower.len());
    for ((q, text), (q2, text2)) in high.iter().zip(&lower) {
        assert_eq!(text, text2);
        assert!((q2.y - q.y - 16.0).abs() < 1e-3 && (q2.x - q.x).abs() < 1e-3);
    }
}

/// The strokes a drawing takes: width and ink.
#[derive(Default)]
struct Strokes(Vec<(f32, Ink)>);

impl Draw for Strokes {
    fn line(&mut self, _: P, _: P, width: f32, ink: Ink, _: bool) {
        self.0.push((width, ink));
    }
    fn poly(&mut self, _: &[P], _: bool, width: f32, ink: Ink, _: bool) {
        self.0.push((width, ink));
    }
    fn circle(&mut self, _: P, _: f32, _: f32, _: Ink, _: bool) {}
    fn text(&mut self, _: P, _: &str, _: f32, _: Anchor, _: VAnchor, _: Ink) {}
    fn rect(&mut self, _: P, _: P, _: f32, _: Ink, _: bool) {}
}

/// Lines and polygons of a symbol are drawn in their own colour and width, those without in the
/// line colour and the width of the symbols; a colour gives way to a highlight.
#[test]
fn lines_and_polygons_of_a_symbol_keep_their_own_colour_and_width() {
    let red = [200, 30, 40];
    let line = |color, width| Prim::Line { a: p(0.0, 0.0), b: p(8.0, 0.0), dashed: Default::default(), color, width };
    let poly = |color, width| Prim::Poly { pts: vec![p(0.0, 0.0), p(8.0, 0.0), p(8.0, 8.0)], closed: true, fill: false, color, width, dashed: Default::default(), paint: Default::default() };
    let prims = [line(None, 0.0), line(Some(red), 0.7), poly(None, 0.0), poly(Some(red), 0.7)];
    let drawn = |ink| {
        let mut d = Strokes::default();
        draw_prims(&mut d, &prims, &SymbolInst::default(), ink);
        d.0
    };
    let (plain, own) = ((SYMBOL_W, Ink::Line), (0.7, Ink::Color(red)));
    assert_eq!(drawn(Ink::Line), [plain, own, plain, own]);
    assert!(drawn(Ink::Text).iter().all(|(_, ink)| *ink == Ink::Text));
}

/// The fills and outlines a drawing takes, in their order: what it is, its width and its ink.
#[derive(Default)]
struct Painted(Vec<(&'static str, f32, Ink)>);

impl Draw for Painted {
    fn line(&mut self, _: P, _: P, width: f32, ink: Ink, dashed: bool) {
        self.0.push((if dashed { "dash" } else { "line" }, width, ink));
    }
    fn poly(&mut self, _: &[P], _: bool, width: f32, ink: Ink, fill: bool) {
        self.0.push((if fill { "fill" } else { "outline" }, width, ink));
    }
    fn circle(&mut self, _: P, _: f32, width: f32, ink: Ink, fill: bool) {
        self.0.push((if fill { "fill" } else { "outline" }, width, ink));
    }
    fn text(&mut self, _: P, _: &str, _: f32, _: Anchor, _: VAnchor, _: Ink) {}
    fn rect(&mut self, _: P, _: P, _: f32, _: Ink, _: bool) {}
}

#[test]
fn a_shape_is_drawn_with_its_fill_under_its_outline_each_in_its_colour() {
    use crate::symbols::Paint;
    let (red, blue) = ([255, 0, 0], [0, 0, 255]);
    let drawn = |prim: Prim, ink| {
        let mut d = Painted::default();
        draw_prims(&mut d, &[prim], &SymbolInst::default(), ink);
        d.0
    };
    let shapes = |dashed: bool, paint| {
        let dashed = dashed.into();
        let pts = vec![p(0.0, 0.0), p(8.0, 0.0), p(8.0, 8.0)];
        [
            Prim::Poly { pts: pts.clone(), closed: true, fill: true, color: Some(red), width: 0.5, dashed, paint },
            Prim::Path { pts, closed: true, fill: true, color: Some(red), width: 0.5, dashed, paint },
            Prim::Circle { c: p(0.0, 0.0), r: 4.0, fill: true, color: Some(red), width: 0.5, dashed, paint },
        ]
    };
    let two = Paint { fill_color: Some(blue), no_stroke: false };
    for prim in shapes(false, two) {
        assert_eq!(drawn(prim.clone(), Ink::Line), [("fill", 0.0, Ink::Color(blue)), ("outline", 0.5, Ink::Color(red))], "{prim:?}");
        assert!(drawn(prim, Ink::Selected).iter().all(|x| x.2 == Ink::Selected), "a highlight takes both");
    }
    for prim in shapes(false, Paint { no_stroke: true, ..two }) {
        assert_eq!(drawn(prim, Ink::Line), [("fill", 0.0, Ink::Color(blue))]);
    }
    for prim in shapes(true, two) {
        let all = drawn(prim.clone(), Ink::Line);
        assert_eq!(all[0], ("fill", 0.0, Ink::Color(blue)), "{prim:?}");
        assert!(all.len() > 3 && all[1..].iter().all(|x| x.0 != "fill" && x.2 == Ink::Color(red)), "{all:?}");
    }
    for prim in shapes(false, Paint::default()) {
        assert_eq!(drawn(prim, Ink::Line), [("fill", 0.5, Ink::Color(red))], "one colour is one shape, as before");
    }
}

/// A coloured logo in the artwork of a plot frame keeps its colours; what has none is
/// drawn in the frame colour.
#[test]
fn frame_artwork_keeps_its_own_colours() {
    let mut project = Project::default();
    project.pages[0].frame = "Logo frame".into();
    let red = [200, 30, 40];
    project.forms.frames.push(crate::frame::PlotFrame {
        name: "Logo frame".into(),
        artwork: vec![
            Prim::Path { pts: vec![p(1., 1.), p(5., 1.), p(5., 5.)], closed: true, fill: true, width: 0.25, color: Some(red), dashed: Default::default(), paint: Default::default() },
            Prim::Path { pts: vec![p(10., 1.), p(20., 1.)], closed: false, fill: false, width: 0.25, color: None, dashed: Default::default(), paint: Default::default() },
        ],
        ..Default::default()
    });
    let mut d = Rec::default();
    draw_frame(&mut d, &project, 0);
    let inks: Vec<Ink> = d.polys.iter().map(|x| x.1).collect();
    assert_eq!(inks, [Ink::Color(red), Ink::Frame]);
}

#[test]
fn live_reference_rows_flow_and_keep_page_links_under_every_symbol_transform() {
    use crate::symbols::{BlockAlign,PropertyBlock};
    let block = PropertyBlock { rows:vec![BlockRow::Field(FieldKind::FunctionText),BlockRow::Property(references::PROPERTY.into()),BlockRow::Text("Tail".into())],
        pos:p(2.,3.),step:p(0.,3.),size:2.,anchor:Anchor::Left,angle:90.,align:BlockAlign::End,color:None };
    let refs = vec![references::Reference {text:"/11.4".into(),page:Some(0),sym_id:11},references::Reference {text:"/12.2".into(),page:Some(1),sym_id:12}];
    for rot in 0..4 { for mirror in [false,true] {
        let mut s = SymbolInst {pos:p(40.,40.),rot,mirror,function_text:"Header".into(),..Default::default()};
        let mut draw = Rec::default();
        draw_property_block(&mut draw,&block,&s,Ink::Line,&|_|String::new().into(),&|_|Some(refs.clone()),None);
        assert_eq!(draw.styled.iter().map(|(_,t,_)|t.as_str()).collect::<Vec<_>>(),["Header","/11.4","/12.2","Tail"]);
        assert_eq!(draw.page_links.iter().map(|(_,_,page)|*page).collect::<Vec<_>>(),[0,1]);
        assert_eq!(draw.link_symbols,[11,12]);
        for ((min,max,_),(pos,text,style)) in draw.page_links.iter().zip(draw.styled.iter().skip(1)) {
            let actual = text::bounds(&TextItem {pos:*pos,size:style.size,align:style.h,valign:style.v,angle:style.angle,..Default::default()},text);
            assert_eq!((*min,*max),(actual.min,actual.max));
        }
        s.function_text.clear();
        let mut short = Rec::default();
        draw_property_block(&mut short,&block,&s,Ink::Line,&|_|String::new().into(),&|_|Some(refs.clone()),None);
        assert_eq!(short.styled.len(),3);
        assert_eq!(short.styled[0].0,s.pos+block.row_pos(0,3).transform(rot,mirror));
    }}
}

#[test]
fn the_rows_of_a_property_block_are_one_grid_with_links() {
    use crate::format_lang::{Align, Rich, Tab};
    use crate::symbols::{BlockAlign,PropertyBlock};
    let block = PropertyBlock { rows: vec![BlockRow::Text("Head".into()), BlockRow::Property("a".into()), BlockRow::Property("b".into())],
        pos: p(2., 3.), step: p(0., 3.), size: 2., anchor: Anchor::Left, angle: 0., align: BlockAlign::Start, color: None };
    let row = |first: &str, element: &str| {
        let link = Some(Link::Element(element.into()));
        let column = Tab { gap: 5., at: None, align: Align::Left };
        let parts = Rich { runs: vec![Run { text: first.into(), ..Run::default() }, Run { text: " ".into(), tab: Some(column), ..Run::default() }, Run { text: "x".into(), link, ..Run::default() }] };
        Shown { text: parts.text(), parts: Some(parts), targets: vec![("function:7".into(), (3, 7))] }
    };
    let property = |key: &str| if key == "a" { row("I0.0", "function:7") } else { row("I0.10 long", "function:8") };
    for rot in 0..4 {
        let s = SymbolInst { pos: p(40., 40.), rot, ..Default::default() };
        let mut draw = Rec::default();
        draw_property_block(&mut draw, &block, &s, Ink::Line, &property, &|_| None, None);
        let at = |t: &str| draw.styled.iter().filter(|(_, shown, _)| shown == t).map(|(q, _, _)| *q).collect::<Vec<_>>();
        assert_eq!((at("Head").len(), at("I0.0").len(), at("I0.10 long").len()), (1, 1, 1));
        // The second column of both rows is as far from their own starts.
        let far = |first: &str| at("x").into_iter().map(|q| q.dist(at(first)[0])).fold(f32::MAX, f32::min);
        assert!((far("I0.0") - far("I0.10 long")).abs() < 1e-3);
        // An element without a place on a page has no link.
        assert_eq!((draw.link_symbols.as_slice(), draw.page_links.len(), draw.page_links[0].2), ([7u64].as_slice(), 1, 3));
    }
}

#[test]
fn neighbours_keep_the_references_to_their_own_placements() {
    let mut prj = Project::default();
    let symbol = |id: u64, sym: &str, x: f32, y: f32, function: u64| SymbolInst { id, sym: sym.into(), tag: "-K1".into(), pos: p(x, y), function, ..Default::default() };
    let page = |name: &str, kind, symbols| {
        let mut page = Page::new(0, name, "", kind);
        page.symbols = symbols;
        page
    };
    prj.pages = vec![
        page("1", PageKind::Schematic, vec![symbol(7, "coil", 200., 200., 0), symbol(8, "no", 100., 100., 0), symbol(9, "no", 108., 100., 0)]),
        page("2", PageKind::Overview, vec![symbol(18, "no", 100., 60., 8), symbol(19, "no", 100., 100., 9)]),
    ].into();
    let idx = Index::build(&prj);
    let ids = |i: usize| {
        let s = &prj.pages[0].symbols[i];
        symbol_targets(&prj, &idx, 0, &prj.symbol(&s.sym).unwrap(), s).iter().map(|l| l.2).collect::<Vec<_>>()
    };
    // The reference to the coil stands at the first contact only.
    assert_eq!((ids(1), ids(2)), (vec![7, 18], vec![19]));
}

#[test]
fn an_explicit_reference_field_suppresses_only_duplicate_automatic_references() {
    use crate::symbols::{BlockAlign,PropertyBlock};
    let mut prj = Project::default();
    prj.pages[0].symbols=vec![SymbolInst {id:1,sym:"coil".into(),tag:"-K1".into(),pos:p(40.,40.),..Default::default()},
        SymbolInst {id:2,sym:"no".into(),tag:"-K1".into(),pos:p(80.,40.),..Default::default()}];
    let symbol=&prj.pages[0].symbols[1];let idx=Index::build(&prj);
    let mut def=(*prj.symbol("no").unwrap()).clone();
    let mut automatic=Rec::default();draw_annotations(&mut automatic,&prj,&idx,0,false,true,&def,symbol,Ink::Line);
    assert_eq!(automatic.page_links.len(),1);
    def.prims.push(Prim::PropertyBlock(PropertyBlock {rows:vec![BlockRow::Property(references::PROPERTY.into())],
        pos:p(0.,0.),step:p(0.,3.),size:2.,anchor:Anchor::Left,angle:0.,align:BlockAlign::Start,color:None}));
    let mut explicit=Rec::default();draw_annotations(&mut explicit,&prj,&idx,0,false,true,&def,symbol,Ink::Line);
    assert!(explicit.page_links.is_empty());
    assert!(explicit.texts.iter().any(|(_,t,_,_)|t=="-K1"));
}

#[test]
fn cabinet_front_artwork_and_text_follow_explicit_half_turn() {
    let model=Model2d {width:20.,height:40.,prims:vec![
        Prim2d::Line {a:[3.,7.],b:[5.,11.]},
        Prim2d::Text {pos:[3.,7.],text:"A1".into(),size:2.},
    ]};
    let item=PanelItem {x:100.,y:200.,w:20.,h:40.,rotation:Some(panel::PanelRotation::Deg180),..Default::default()};
    let mut draw=Rec::default();
    draw_model_2d(&mut draw,&model,&item,&p,1.,Ink::Line);
    assert_eq!(draw.line_positions[0],(p(117.,233.),p(115.,229.)));
    assert_eq!(draw.styled[0].0,p(117.,233.));assert_eq!(draw.styled[0].2.angle,-180.);
}

#[test]
fn placed_wire_labels_render_live_values_despite_hidden_automatic_labels_after_reopen() {
    use crate::model::wiring::WireLabel;
    let mut prj=Project::default();
    prj.pages[0].wires.push(Wire {id:10,a:p(40.,40.),b:p(80.,40.),core:"BN".into(),hide_labels:true,
        labels:vec![WireLabel {along:0.25,offset:p(-0.5,-0.25),angle:-90.,..Default::default()}],..Default::default()});
    for value in ["BN","BU",""] {
        prj.pages[0].wires[0].core=value.into();
        prj=Project::from_json(&prj.to_json()).unwrap();
        let an=Analysis::build(&prj);let mut draw=Rec::default();
        let cores = netlist::wire_cores(&an.connections);
        draw_wire_labels(&mut draw,&prj,(&an.netlist,&an.open),0,(&core_labels_with_index(&prj,&an.index,&cores,0), &cores), None, false);
        if value.is_empty() {assert!(draw.styled.is_empty());}
        else {
            assert_eq!(draw.styled.len(),1);
            assert_eq!(draw.styled[0].0,p(49.5,39.75));assert_eq!(draw.styled[0].1,value);
            assert_eq!(draw.styled[0].2.angle,-90.);
        }
    }
}

#[test]
fn attribute_blocks_flow_live_values_and_transform_every_line() {
    use crate::symbols::{BlockAlign, PropertyBlock};
    let block = PropertyBlock {
        rows: vec![BlockRow::Field(FieldKind::FunctionText), BlockRow::Property("function.selection_text".into()), BlockRow::Text("Last".into())],
        pos: p(2., 3.), step: p(3., 0.), size: 2., anchor: Anchor::Left, angle: 90., align: BlockAlign::End, color: None,
    };
    for rot in 0..4 {
        for mirror in [false, true] {
            let mut s = SymbolInst { pos: p(40., 40.), rot, mirror, ..Default::default() };
            s.values.insert("function.selection_text".into(), "Choice".into());
            let mut draw = Rec::default();
            draw_prims(&mut draw, &[Prim::PropertyBlock(block.clone())], &s, Ink::Line);
            assert_eq!(draw.styled.len(), 2);
            assert_eq!(draw.styled[0].0, s.pos + p(-1., 3.).transform(rot, mirror));
            assert_eq!(draw.styled[1].0, s.pos + p(2., 3.).transform(rot, mirror));
            s.function_text = "First\n\nThird".into();
            let mut draw = Rec::default();
            draw_prims(&mut draw, &[Prim::PropertyBlock(block.clone())], &s, Ink::Line);
            assert_eq!(draw.styled.iter().map(|(_, text, _)| text.as_str()).collect::<Vec<_>>(), ["First", "Third", "Choice", "Last"]);
            assert_eq!(draw.styled[0].0, s.pos + p(-10., 3.).transform(rot, mirror));
            assert_eq!(draw.styled[3].0, s.pos + p(2., 3.).transform(rot, mirror));
            assert!(draw.styled.iter().all(|(_, _, style)| style.angle > -90. && style.angle <= 90.));
        }
    }
}

#[test]
fn attribute_block_part_values_use_full_identity_on_structured_pages() {
    use crate::symbols::{BlockAlign, PropertyBlock};
    let mut prj = Project::default();
    prj.pages[0].name = "=F1+L1/1".into();
    prj.symbols.push(crate::symlib::UserSymbol {
        key: "user:block".into(), show_tag: true,
        prims: vec![Prim::PropertyBlock(PropertyBlock {
            rows: vec![BlockRow::Field(FieldKind::FunctionText), BlockRow::Property("part.number".into()), BlockRow::Property("function.manufacturer".into())],
            pos: p(0., 0.), step: p(0., 3.), size: 2., anchor: Anchor::Left, angle: 0., align: BlockAlign::Start, color: None,
        })], ..Default::default()
    });
    prj.parts.push(crate::model::Part { number: "SECOND".into(), manufacturer: "Maker".into(), ..Default::default() });
    prj.devices.insert("=F1+L1-K1".into(), crate::model::DeviceData {
        parts: vec![crate::model::PartRef { number: "FIRST".into(), count: 1, total:false, ..Default::default() }, crate::model::PartRef { number: "SECOND".into(), count: 1, total:false, ..Default::default() }], ..Default::default()
    });
    prj.pages[0].symbols.push(SymbolInst {
        id: 10, sym: "user:block".into(), tag: "=F1+L1-K1".into(), function_text: "Live".into(), pos: p(40., 40.),
        values: [("function.part_number".into(), "SECOND".into())].into_iter().collect(), ..Default::default()
    });
    let prj = Project::from_json(&prj.to_json()).unwrap();
    let an = Analysis::build(&prj);
    let mut draw = Rec::default();
    draw_page(&mut draw, &prj, &an.index, &an, 0, &Opts::default());
    assert!(draw.texts.iter().any(|(_, text, _, _)| text == "SECOND"));
    assert!(draw.texts.iter().any(|(_, text, _, _)| text == "Maker"));
    assert_eq!(draw.texts.iter().filter(|(_, text, _, _)| text == "Live").count(), 1);
}

#[test]
#[allow(deprecated)]
fn separately_annotated_wires_keep_properties_without_duplicate_labels() {
    let mut prj = Project::default();
    prj.pages[0].wires.push(Wire { id: 10, a: p(20., 20.), b: p(80., 20.), number: "101".into(), cable: "-W1".into(), core: "BN".into(), hide_labels: true, ..Default::default() });
    let prj = Project::from_json(&prj.to_json()).unwrap();
    let analysis = Analysis::build(&prj);
    let mut hidden = Rec::default();
    let cores = netlist::wire_cores(&analysis.connections);
    draw_wire_labels(&mut hidden, &prj, (&analysis.netlist, &analysis.open), 0, (&core_labels_with_index(&prj, &analysis.index, &cores, 0), &cores), None, false);
    assert!(hidden.texts.is_empty() && hidden.lines.is_empty(), "nor the point the number moved onto");
    assert_eq!((prj.pages[0].conn_defs[0].number.as_str(), prj.pages[0].conn_defs[0].hidden), ("101", true));
    let mut visible = prj.clone();
    visible.pages[0].wires[0].hide_labels = false;
    let mut draw = Rec::default();
    draw_wire_labels(&mut draw, &visible, (&analysis.netlist, &analysis.open), 0, (&core_labels_with_index(&visible, &analysis.index, &cores, 0), &cores), None, false);
    assert_eq!(draw.texts.iter().filter(|(_,text,_,_)| text == "101").count(), 1, "the number once");
    assert!(draw.texts.iter().any(|(_,text,_,_)| text == "-W1"));
    assert!(draw.texts.iter().any(|(_,text,_,_)| text == "BN"));
    assert!(!serde_json::from_str::<Wire>("{}").unwrap().hide_labels);
}

#[test]
fn imported_pin_fields_follow_instance_designations_and_explicit_angles() {
    let mut prj = Project::default();
    prj.symbols.push(crate::symlib::UserSymbol {
        key: "user:pin_field".into(), show_tag: false,
        pins: vec![crate::symlib::UserPin { pos: p(0., 0.), label: "13".into(), internal: false, ..Default::default() }],
        prims: vec![Prim::Field { kind: FieldKind::Pin(0), pos: p(0., 2.), size: 2., anchor: Anchor::Left, angle: Some(90.) }],
        ..Default::default()
    });
    prj.pages[0].symbols.push(SymbolInst { id: 2, sym: "user:pin_field".into(), pos: p(40., 40.), rot: 1, pins: vec!["99".into()], ..Default::default() });
    let analysis = Analysis::build(&prj);
    let mut draw = Rec::default();
    draw_page(&mut draw, &prj, &analysis.index, &analysis, 0, &Opts::default());
    let field = draw.styled.iter().find(|(_, text, _)| text == "99").unwrap();
    assert_eq!(field.2.angle, 0.);
}

#[derive(Default)]
struct Rec {
    rects: Vec<(P, P)>,
    texts: Vec<(P, String, f32, Anchor)>,
    styled: Vec<(P, String, TextStyle)>,
    polys: Vec<(Vec<P>, Ink, bool)>,
    urls: Vec<(P, P, String)>,
    lines: Vec<Ink>,
    line_positions: Vec<(P,P)>,
    line_widths: Vec<f32>,
    page_links: Vec<(P,P,usize)>,
    images: Vec<(String, [P; 4])>,
    now: Option<String>,
    line_layers: Vec<Option<String>>,
    text_inks: Vec<(String, Ink)>,
    circles: Vec<(P, f32)>,
    inks: Vec<Ink>,
    link_symbols: Vec<u64>,
}

impl Draw for Rec {
    fn line(&mut self, a: P, b: P, width: f32, ink: Ink, _: bool) {
        self.lines.push(ink);
        self.line_widths.push(width);
        self.line_positions.push((a,b));
        self.line_layers.push(self.now.clone());
    }
    fn poly(&mut self, pts: &[P], _: bool, _: f32, ink: Ink, fill: bool) {
        self.polys.push((pts.to_vec(), ink, fill));
    }
    fn circle(&mut self, c: P, r: f32, _: f32, _: Ink, _: bool) {
        self.circles.push((c, r));
    }
    fn text(&mut self, pos: P, text: &str, size: f32, h: Anchor, _: VAnchor, ink: Ink) {
        self.texts.push((pos, text.into(), size, h));
        self.inks.push(ink);
    }
    fn styled_text(&mut self, pos: P, text: &str, style: &TextStyle, ink: Ink) {
        self.styled.push((pos, text.into(), *style));
        self.text_inks.push((text.into(), ink));
        self.text(pos, text, style.size, style.h, style.v, ink);
    }
    fn rect(&mut self, a: P, b: P, _: f32, _: Ink, _: bool) {
        self.rects.push((a, b));
    }
    fn link_url(&mut self, min: P, max: P, url: &str) {
        self.urls.push((min, max, url.into()));
    }
    fn link(&mut self, min:P, max:P, page:usize) { self.page_links.push((min,max,page)); }
    fn link_symbol(&mut self, id: u64) { self.link_symbols.push(id); }
    fn layer(&mut self, name: Option<&str>) { self.now = name.map(String::from); }
    fn image_quad(&mut self, img: &ImageItem, corners: &[P; 4]) {
        self.images.push((img.file.name.clone(), *corners));
    }
}

/// The start of a PNG of `w` × `h` pixels (as far as its size goes) in base64.
fn png(w: u32, h: u32) -> String {
    let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    bytes.extend(w.to_be_bytes());
    bytes.extend(h.to_be_bytes());
    bytes.extend([8, 2, 0, 0, 0]);
    openecraft_parts::base64::encode(&bytes)
}

fn upright(min: P, max: P) -> [P; 4] {
    [min, p(max.x, min.y), max, p(min.x, max.y)]
}

#[test]
fn part_pictures_show_the_picture_of_the_chosen_part_fitted_into_their_area() {
    use crate::symbols::PictureSource;
    let mut prj = Project::default();
    let area = upright(p(0., 0.), p(20., 10.));
    for (key, source, fallback) in [("user:main", PictureSource::Part(1), false), ("user:second", PictureSource::Part(2), false),
        ("user:function", PictureSource::Function, false), ("user:fallback", PictureSource::Part(1), true)] {
        let (name, data) = if fallback { ("logo.png".to_string(), png(10, 10).into()) } else { (String::new(), Default::default()) };
        prj.symbols.push(crate::symlib::UserSymbol { key: key.into(), show_tag: false,
            prims: vec![Prim::PartPicture { source, corners: area, name, data }], ..Default::default() });
    }
    prj.parts.push(crate::model::Part { number: "WIDE".into(), picture: png(400, 100), ..Default::default() });
    prj.parts.push(crate::model::Part { number: "TALL".into(), picture: png(100, 200), ..Default::default() });
    prj.parts.push(crate::model::Part { number: "BARE".into(), ..Default::default() });
    let part = |number: &str| crate::model::PartRef { number: number.into(), count: 1, total: false, ..Default::default() };
    prj.devices.insert("-K1".into(), crate::model::DeviceData { parts: vec![part("WIDE"), part("TALL")], ..Default::default() });
    prj.devices.insert("-K2".into(), crate::model::DeviceData { parts: vec![part("BARE")], ..Default::default() });
    let place = |id, sym: &str, tag: &str, pos, rot| SymbolInst { id, sym: sym.into(), tag: tag.into(), pos, rot, ..Default::default() };
    let symbols = &mut prj.pages[0].symbols;
    symbols.push(place(1, "user:main", "-K1", p(40., 40.), 0));
    symbols.push(place(2, "user:second", "-K1", p(100., 40.), 0));
    symbols.push(SymbolInst { values: [("function.part_number".into(), "TALL".into())].into_iter().collect(), ..place(3, "user:function", "-K1", p(40., 100.), 0) });
    // Turned with the symbol, the picture stays upright in the area it covers.
    symbols.push(place(4, "user:main", "-K1", p(160., 40.), 1));
    // Without a picture of the part: the fallback image or nothing.
    symbols.push(place(5, "user:main", "-K2", p(40., 160.), 0));
    symbols.push(place(6, "user:fallback", "-K2", p(100., 160.), 0));
    let prj = Project::from_json(&prj.to_json()).unwrap();
    let an = Analysis::build(&prj);
    let mut draw = Rec::default();
    draw_page(&mut draw, &prj, &an.index, &an, 0, &Opts::default());
    let turned = R::from_points(p(160., 40.) + p(20., 10.).transform(1, false), p(160., 40.));
    let mid = turned.center();
    assert_eq!(draw.images, vec![
        ("WIDE.png".to_string(), upright(p(40., 42.5), p(60., 47.5))),
        ("TALL.png".to_string(), upright(p(107.5, 40.), p(112.5, 50.))),
        ("TALL.png".to_string(), upright(p(47.5, 100.), p(52.5, 110.))),
        ("WIDE.png".to_string(), upright(mid - p(5., 1.25), mid + p(5., 1.25))),
        ("logo.png".to_string(), upright(p(105., 160.), p(115., 170.))),
    ]);
    // No frames of the placeholders on a page, only that of the page.
    assert_eq!(draw.rects.len(), 1);
    assert!(!draw.texts.iter().any(|(_, text, _, _)| text == "Part picture"));
}

#[test]
fn part_pictures_show_their_frame_where_no_project_is_at_hand() {
    use crate::symbols::PictureSource;
    let prim = Prim::PartPicture { source: PictureSource::Function, corners: upright(p(0., 0.), p(20., 10.)), name: String::new(), data: Default::default() };
    let mut draw = Rec::default();
    draw_prims(&mut draw, std::slice::from_ref(&prim), &SymbolInst { pos: p(10., 10.), ..Default::default() }, Ink::Line);
    assert_eq!(draw.rects, vec![(p(10., 10.), p(30., 20.))]);
    assert!(draw.texts.iter().any(|(q, text, _, _)| text == "Part picture" && *q == p(20., 15.)));
    assert!(draw.images.is_empty());
    let saved = serde_json::to_string(&prim).unwrap();
    assert!(!saved.contains("name") && !saved.contains("data"), "{saved}");
    assert_eq!(serde_json::from_str::<Prim>(&saved).unwrap(), prim);
}

#[test]
fn pictures_fill_as_much_of_their_area_as_their_aspect_ratio_allows() {
    let area = R::from_points(p(0., 0.), p(40., 20.));
    assert_eq!(part_picture::fit(area, Some([100, 100])), R::from_points(p(10., 0.), p(30., 20.)));
    assert_eq!(part_picture::fit(area, Some([800, 100])), R::from_points(p(0., 7.5), p(40., 12.5)));
    assert_eq!(part_picture::fit(area, None), area);
    assert_eq!(part_picture::fit(area, Some([0, 10])), area);
    assert_eq!(part_picture::pixels(&png(640, 480)), Some([640, 480]));
    assert_eq!(part_picture::pixels("not a picture"), None);
}

#[test]
fn imported_page_can_hide_generated_frame_while_retaining_paper_geometry() {
    let mut project=Project::default();
    let frame=crate::frame::PlotFrame { name:"Imported".into(), visible:false, ..Default::default() };
    project.pages[0].frame=frame.name.clone();
    project.forms.frames.push(frame);
    let mut drawing=Rec::default();
    draw_frame(&mut drawing,&project,0);
    assert!(drawing.rects.is_empty() && drawing.lines.is_empty() && drawing.texts.is_empty());
    assert_eq!(crate::frame::of_page(&project,0).size(),(420.,297.));
    let old:crate::frame::PlotFrame=serde_json::from_str("{}").unwrap();
    assert!(old.visible);
    assert_eq!(crate::frame::Labels::ZeroBasedNumbers.label(0),"0");
}

#[test]
fn component_tag_field_omits_inherited_structure_and_stays_dynamic() {
    let project=Project::default();
    let mut definition=(*project.symbol("coil").unwrap()).clone();
    definition.show_tag=false;
    definition.prims=vec![Prim::Field {kind:FieldKind::TagName,pos:p(0.,0.),size:2.,anchor:Anchor::Left,angle:None}];
    let mut drawing=Rec::default();
    draw_symbol(&mut drawing,&definition,&SymbolInst {tag:"=F1+L1-K2".into(),..Default::default()},Ink::Line);
    assert!(drawing.texts.iter().any(|(_,text,_,_)| text=="-K2"));
    assert!(drawing.texts.iter().all(|(_,text,_,_)| !text.contains("L1")));
}

#[test]
fn product_fields_follow_renames_and_preserve_only_requested_levels() {
    let project = Project::default();
    let mut definition = (*project.symbol("coil").unwrap()).clone();
    definition.show_tag = false;
    for (levels, tag, expected) in [
        (2, "=FIELD+M350-CAB-350-WE1", "-350-WE1"),
        (2, "=FIELD+M350-CAB-351-WE2", "-351-WE2"),
        (1, "=FIELD+M350-CAB-351-WE2", "-WE2"),
        (20, "=FIELD+M350-350-WE1", "-350-WE1"),
        (0, "=FIELD+M350-350-WE1", "-WE1"),
        (2, "=FIELD+M350", ""),
        (2, "-Ä1-K2", "-Ä1-K2"),
    ] {
        definition.prims = vec![Prim::Field { kind: FieldKind::Product(levels), pos: p(0., 0.), size: 2., anchor: Anchor::Left, angle: None }];
        let serialized = serde_json::to_string(&definition.prims).unwrap();
        let prims: Vec<Prim> = serde_json::from_str(&serialized).unwrap();
        let mut drawing = Rec::default();
        draw_prims(&mut drawing, &prims, &SymbolInst { tag: tag.into(), ..Default::default() }, Ink::Line);
        let texts: Vec<_> = drawing.texts.iter().map(|(_, text, _, _)| text.as_str()).collect();
        if expected.is_empty() { assert!(texts.is_empty()); } else { assert_eq!(texts, vec![expected]); }
    }
}

#[test]
fn live_function_fields_match_source_text_layout_and_follow_edits() {
    for (rot, mirror) in [(0, false), (1, false), (0, true), (2, true)] {
        let mut s = SymbolInst { pos: p(40., 40.), rot, mirror, function_text: "First\nSecond".into(), ..Default::default() };
        let field = Prim::Field { kind: FieldKind::FunctionText, pos: p(2., 3.), size: 2., anchor: Anchor::Left, angle: Some(0.) };
        let text = Prim::Text { pos: p(2., 3.), text: s.function_text.clone(), size: 2., anchor: Anchor::Left, angle: Some(0.), color: None, width_factor: 1.0 };
        let mut live = Rec::default();
        let mut source = Rec::default();
        draw_prims(&mut live, std::slice::from_ref(&field), &s, Ink::Line);
        draw_prims(&mut source, &[text], &s, Ink::Line);
        assert_eq!(live.texts, source.texts);
        assert_eq!(live.styled.len(), 2);
        for (a, b) in live.styled.iter().zip(&source.styled) { assert_eq!((a.2.angle, a.2.h), (b.2.angle, b.2.h)); }
        s.function_text = "Changed".into();
        let mut updated = Rec::default();
        draw_prims(&mut updated, &[field], &s, Ink::Line);
        assert_eq!(updated.texts.len(), 1);
        assert_eq!(updated.texts[0].1, "Changed");
    }
}

#[test]
fn explicit_function_field_avoids_a_second_automatic_annotation() {
    let mut prj = Project::default();
    prj.symbols.push(crate::symlib::UserSymbol {
        key: "user:live_function".into(),
        prims: vec![Prim::Field { kind: FieldKind::FunctionText, pos: p(0., 0.), size: 2., anchor: Anchor::Left, angle: Some(0.) }],
        ..Default::default()
    });
    prj.pages[0].symbols.push(SymbolInst { id: 50, sym: "user:live_function".into(), pos: p(40., 40.), tag: "-K1".into(), function_text: "Live note".into(), ..Default::default() });
    let analysis = Analysis::build(&prj);
    let mut drawing = Rec::default();
    draw_page(&mut drawing, &prj, &analysis.index, &analysis, 0, &Opts::default());
    assert_eq!(drawing.texts.iter().filter(|(_, t, _, _)| t == "Live note").count(), 1);
    let def = prj.symbol("user:live_function").unwrap();
    let mut instance = prj.pages[0].symbols[0].clone();
    instance.tag.clear();
    assert!(tag_block_bounds(&prj, &Index::build(&prj), 0, &def, &instance).is_none());
}

#[test]
fn transformed_imported_labels_stay_upright_at_their_pin() {
    let label = Prim::Text { pos: p(2., 0.), text: "U1".into(), size: 2., anchor: Anchor::Left, angle: Some(0.), color: None, width_factor: 1.0 };
    for (rot, mirror, anchor) in [(0, true, Anchor::Right), (2, false, Anchor::Right), (2, true, Anchor::Left)] {
        let s = SymbolInst { rot, mirror, ..Default::default() };
        let mut draw = Rec::default();
        draw_prims(&mut draw, std::slice::from_ref(&label), &s, Ink::Line);
        let (pos, _, style) = &draw.styled[0];
        assert_eq!(*pos, p(2., 0.).transform(rot, mirror));
        assert_eq!((style.angle, style.h), (0., anchor));
    }
}

/// Issue #818: the name of a potential turned on its side runs away from the symbol
/// instead of across its triangle and conductor.
#[test]
fn the_name_of_a_turned_potential_keeps_clear_of_its_graphics() {
    let prj = Project::default();
    let def = prj.symbol("pot_24").unwrap();
    for mirror in [false, true] {
        for (rot, anchor) in [(0, Anchor::Center), (1, Anchor::Left), (2, Anchor::Center), (3, Anchor::Right)] {
            let s = SymbolInst { pos: p(50., 50.), rot, mirror, label: "+24V".into(), ..Default::default() };
            let mut draw = Rec::default();
            draw_prims(&mut draw, &def.prims, &s, Ink::Line);
            let (pos, text, size, h) = draw.texts.iter().find(|t| t.1 == "+24V").unwrap();
            assert_eq!(*h, anchor, "rot {rot}, mirror {mirror}");
            let w = text_width(text, *size);
            let x0 = match h { Anchor::Left => pos.x, Anchor::Center => pos.x - w / 2., Anchor::Right => pos.x - w };
            let area = R::from_points(p(x0, pos.y - size / 2.), p(x0 + w, pos.y + size / 2.));
            let graphics = def.world_bounds(s.pos, rot, mirror).expand(-0.5);
            let apart = area.max.x <= graphics.min.x || area.min.x >= graphics.max.x || area.max.y <= graphics.min.y || area.min.y >= graphics.max.y;
            assert!(apart, "rot {rot}, mirror {mirror}: {area:?} on {graphics:?}");
        }
    }
    // A centred text inside the graphics stays centred.
    let ai = prj.symbol("plc_ai").unwrap();
    let s = SymbolInst { rot: 1, label: "IW64".into(), ..Default::default() };
    let mut draw = Rec::default();
    draw_prims(&mut draw, &ai.prims, &s, Ink::Line);
    assert_eq!(draw.texts.iter().find(|t| t.1 == "IW64").unwrap().3, Anchor::Center);
}

#[test]
fn free_texts_are_drawn_with_style_background_and_link() {
    let mut prj = Project::default();
    prj.info.name = "Pump station".into();
    prj.pages[0].texts.push(TextItem {
        id: 1,
        pos: p(100.0, 100.0),
        text: "{project}\nline 2".into(),
        angle: 90.0,
        bold: true,
        background: true,
        frame: true,
        link: "https://example.org".into(),
        ..Default::default()
    });
    let an = Analysis::build(&prj);
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, 0, &Opts::default());
    let mine: Vec<_> = d.styled.iter().filter(|(_, _, st)| st.angle == 90.0).collect();
    assert_eq!(mine.len(), 2);
    assert_eq!(mine[0].1, "Pump station", "placeholders are filled in");
    assert!(mine[0].2.bold && mine[0].2.v == VAnchor::Middle);
    assert!((mine[1].0.x - 104.2).abs() < 0.01 && (mine[1].0.y - 100.0).abs() < 0.01, "second line to the right: {:?}", mine[1].0);
    assert!(d.polys.iter().any(|(pts, ink, fill)| pts.len() == 4 && *ink == Ink::Paper && *fill), "background");
    assert!(d.polys.iter().any(|(pts, ink, fill)| pts.len() == 4 && *ink == Ink::Line && !*fill), "frame");
    assert_eq!(d.urls.len(), 1);
    assert_eq!(d.urls[0].2, "https://example.org");
    let b = text_bounds(&prj, 0, &prj.pages[0].texts[0]);
    assert!((b.min.x - 97.9).abs() < 0.01 && (b.max.x - 106.3).abs() < 0.01, "{b:?}");
    assert!((b.min.y - 75.13).abs() < 0.01 && (b.max.y - 100.0).abs() < 0.01, "{b:?}");
}

#[test]
fn cover_rows_sit_centred_inside_their_box() {
    let mut prj = crate::sample::demo_project();
    prj.info.company = "Schaltanlagenbau Musterstadt GmbH & Co. KG, Werk Nord".into();
    let cover = prj.pages.iter().position(|pg| pg.kind == PageKind::Cover).unwrap();
    let mut d = Rec::default();
    draw_cover(&mut d, &prj, &crate::frame::of_page(&prj, cover), false);
    let (a, b) = *d.rects.last().unwrap();
    let rows: Vec<_> = d.texts.iter().filter(|t| t.0.y > a.y).collect();
    assert_eq!(rows.len(), 10);
    for (pos, text, size, h) in &rows {
        let w = text_width(text, *size);
        let (x0, x1) = match h {
            Anchor::Left => (pos.x, pos.x + w),
            Anchor::Right => (pos.x - w, pos.x),
            Anchor::Center => (pos.x - w / 2.0, pos.x + w / 2.0),
        };
        assert!(x0 > a.x && x1 < b.x, "{text} sticks out of the box");
        assert!(pos.y - size / 2.0 > a.y && pos.y + size / 2.0 < b.y, "{text} overlaps the box");
    }
    let first = rows.iter().map(|t| t.0.y).fold(f32::INFINITY, f32::min);
    let last = rows.iter().map(|t| t.0.y).fold(f32::NEG_INFINITY, f32::max);
    assert!(((first - a.y) - (b.y - last)).abs() < 0.01);
}

#[test]
fn mounting_pages_show_every_face_with_items() {
    let mut prj = crate::sample::demo_project();
    let pi = prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    let PageKind::Mounting(id) = prj.pages[pi].kind else { unreachable!() };
    let e = prj.layout.enclosures.iter_mut().find(|e| e.id == id).unwrap();
    let mut fan = e.items.iter().find(|i| i.face == crate::panel::Face::Plate).cloned().unwrap();
    fan.id = 987_654;
    fan.face = crate::panel::Face::Roof;
    fan.x = 10.0;
    fan.y = 10.0;
    e.items.push(fan);
    let an = Analysis::build(&prj);
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, pi, &Opts::default());
    let texts: Vec<&str> = d.texts.iter().map(|t| t.1.as_str()).collect();
    assert!(texts.contains(&"Mounting plate") && texts.contains(&"Roof"), "{texts:?}");
}

#[test]
fn a_mounting_page_of_the_door_alone_draws_the_legend_plates() {
    let mut prj = crate::sample::demo_project();
    let pi = prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    let PageKind::Mounting(id) = prj.pages[pi].kind else { unreachable!() };
    let e = prj.layout.enclosures.iter_mut().find(|e| e.id == id).unwrap();
    let lamp = PanelItem { id: 987_655, kind: ItemKind::Device, face: Face::Door, tag: "-P99".into(), x: 300.0, y: 300.0, w: 29.0, h: 29.0, ..Default::default() };
    e.items.push(lamp);
    prj.devices.entry("-P99".into()).or_default().values.insert("device.legend".into(), "PUMP|RUNNING".into());
    let texts = |prj: &Project| {
        let an = Analysis::build(prj);
        let mut d = Rec::default();
        draw_page(&mut d, prj, &an.index, &an, pi, &Opts::default());
        d.texts.iter().map(|t| t.1.clone()).collect::<Vec<String>>()
    };
    // All faces side by side: no plates.
    assert!(!texts(&prj).iter().any(|t| t == "PUMP"));
    prj.pages[pi].mounting_face = Some(Face::Door);
    let alone = texts(&prj);
    assert!(alone.iter().any(|t| t == "PUMP") && alone.iter().any(|t| t == "RUNNING"), "{alone:?}");
    assert!(!alone.iter().any(|t| t == "Mounting plate"), "the door alone: {alone:?}");
    assert!(alone.iter().any(|t| t == "Door (front view)"), "the page names its face: {alone:?}");
}

#[test]
fn a_window_cuts_what_crosses_its_edge() {
    let mut d = Rec::default();
    let mut w = Window { d: &mut d, r: R::from_points(p(0.0, 0.0), p(10.0, 10.0)) };
    // A rail longer than the window: its area and its two long edges end at the window.
    w.poly(&[p(-5.0, 4.0), p(15.0, 4.0), p(15.0, 6.0), p(-5.0, 6.0)], true, 0.0, Ink::Plate, true);
    w.poly(&[p(-5.0, 4.0), p(15.0, 4.0), p(15.0, 6.0), p(-5.0, 6.0)], true, 0.2, Ink::Line, false);
    w.poly(&[p(20.0, 4.0), p(25.0, 4.0), p(25.0, 6.0)], true, 0.0, Ink::Plate, true);
    w.text(p(12.0, 5.0), "outside", 2.0, Anchor::Center, VAnchor::Middle, Ink::Text);
    assert_eq!(d.polys.len(), 1, "{:?}", d.polys);
    let cut = &d.polys[0].0;
    assert!(cut.len() == 4 && cut.iter().all(|q| q.x.abs() < 0.001 || (q.x - 10.0).abs() < 0.001), "{cut:?}");
    assert_eq!(d.line_positions.len(), 2, "{:?}", d.line_positions);
    assert!(d.texts.is_empty());
}

#[test]
fn a_window_keeps_the_rotation_of_texts() {
    let mut d = Rec::default();
    let mut w = Window { d: &mut d, r: R::from_points(p(0.0, 0.0), p(10.0, 10.0)) };
    let style = TextStyle { angle: 90.0, ..TextStyle::plain(2.0, Anchor::Center, VAnchor::Middle) };
    w.styled_text(p(5.0, 5.0), "upright", &style, Ink::Text);
    w.styled_text(p(12.0, 5.0), "outside", &style, Ink::Text);
    assert_eq!(d.styled.len(), 1, "{:?}", d.styled);
    assert_eq!((d.styled[0].1.as_str(), d.styled[0].2.angle), ("upright", 90.0));
}

/// A rail of `n` remote I/O modules, 15 mm wide, in the enclosure +1E62.
fn rail_of_modules(n: usize) -> Enclosure {
    let items = (0..n)
        .map(|i| PanelItem { id: 10 + i as u64, kind: ItemKind::Device, face: Face::Plate, tag: format!("+1E62-ADI{}", i + 1), x: 100.0 + 15.0 * i as f32, y: 200.0, w: 15.0, h: 100.0, ..Default::default() })
        .collect();
    Enclosure { name: "+1E62".into(), width: 1600.0, height: 1200.0, items, ..Default::default() }
}

#[test]
fn a_mounting_page_prints_the_tag_without_the_location_of_its_enclosure() {
    let mut e = rail_of_modules(2);
    e.items[1].tag = "+2E1-K1".into();
    let (page, editor) = (PageTags::page(None), PageTags::default());
    let mut prj = Project::default();
    assert_eq!(page.text(&prj, &e, &e.items[0]), "-ADI1");
    assert_eq!(page.text(&prj, &e, &e.items[1]), "+2E1-K1", "another location stays");
    assert_eq!(editor.text(&prj, &e, &e.items[0]), "+1E62-ADI1");
    // In the notation of the project (plan 4.6 PR 3).
    prj.structures.notation.set(crate::structure::Aspect::Product, Some("~"), None);
    prj.structures.notation.set(crate::structure::Aspect::Location, Some("@"), None);
    assert_eq!(page.text(&prj, &e, &e.items[1]), "@2E1~K1");
    assert_eq!(editor.text(&prj, &e, &e.items[0]), "@1E62~ADI1");
    assert_eq!((page.size(0.35), editor.size(0.35)), (PAGE_TAG_MIN, 0.35));
}

#[test]
fn the_window_of_a_face_holds_its_rails_and_ducts() {
    let prj = Project::default();
    let mut e = rail_of_modules(2);
    let devices = face_window(&prj, &e, Face::Plate);
    let duct = PanelItem { id: 90, kind: ItemKind::Duct, face: Face::Plate, x: 50.0, y: 800.0, w: 1000.0, h: 60.0, ..Default::default() };
    e.items.push(duct.clone());
    let m = e.face_offset(Face::Plate);
    let r = face_window(&prj, &e, Face::Plate);
    assert!(r.max.x >= 1050.0 + m.x && r.max.y >= 860.0 + m.y, "{r:?}");
    assert!(r.max.x > devices.max.x && r.max.y > devices.max.y, "{devices:?} {r:?}");
    // A door alone shows its devices: the ducts behind it, drawn dashed without a label, do not widen it.
    for i in &mut e.items {
        i.face = Face::Door;
    }
    let with = face_window(&prj, &e, Face::Door);
    e.items.retain(|i| i.kind != ItemKind::Duct);
    assert_eq!(with, face_window(&prj, &e, Face::Door));
    // Without devices the whole face shows, as before.
    e.items = vec![duct];
    let (w, h) = e.view_size(Face::Plate);
    assert_eq!(face_window(&prj, &e, Face::Plate), R::from_points(p(0.0, 0.0), p(w, h)));
}

#[test]
fn the_label_of_an_upright_duct_stays_in_the_duct_on_a_page_of_one_face() {
    let mut prj = Project::default();
    let item = |id, kind, x, y, w, h| PanelItem { id, kind, face: Face::Plate, x, y, w, h, ..Default::default() };
    // The duct reaches far over the devices beside it.
    let items = vec![
        item(3, ItemKind::Device, 60.0, 250.0, 80.0, 60.0),
        item(4, ItemKind::Device, 340.0, 250.0, 80.0, 60.0),
        item(5, ItemKind::Duct, 220.0, 60.0, 40.0, 500.0),
    ];
    prj.layout.enclosures.push(Enclosure { id: 2, width: 600.0, height: 600.0, items, ..Default::default() });
    let mut d = Rec::default();
    prj.pages.push(plate_page());
    let frame = crate::frame::of_page(&prj, prj.pages.len() - 1);
    draw_mounting_page(&mut d, &prj, 2, prj.pages.len() - 1, &frame);
    let (c, text, style) = d.styled.iter().find(|t| t.1.contains("500 mm")).expect("the label of the duct");
    assert_eq!(style.angle, 90.0);
    let half = p(0.0, text_width(text, style.size) / 2.0);
    // The outline of the duct is whole and holds the label from end to end.
    let outlines = d.polys.iter().filter(|o| !o.2).map(|o| o.0.iter().skip(1).fold(R::from_points(o.0[0], o.0[0]), |mut r, q| {
        r.extend(*q);
        r
    }));
    let duct = |r: &R| ((r.max.y - r.min.y) / (r.max.x - r.min.x) - 500.0 / 40.0).abs() < 0.1;
    assert!(outlines.into_iter().any(|r| duct(&r) && r.contains(*c - half) && r.contains(*c + half)), "{c:?} {half:?} {:?}", d.polys);
}

#[test]
fn the_label_beside_a_full_rail_stays_on_a_page_of_one_face() {
    let mut prj = Project::default();
    let item = |id, kind, x, y, w, h| PanelItem { id, kind, face: Face::Plate, x, y, w, h, ..Default::default() };
    // A device covers the whole rail: its label stands under it.
    let items = vec![item(3, ItemKind::Device, 180.0, 60.0, 100.0, 200.0), item(4, ItemKind::Rail, 210.0, 60.0, 35.0, 200.0)];
    prj.layout.enclosures.push(Enclosure { id: 2, width: 600.0, height: 800.0, items, ..Default::default() });
    let e = &prj.layout.enclosures[0];
    let (t, label, size) = profile_label_place(e, &e.items[1], 1.0, Default::default()).expect("room beside the rail");
    let m = e.face_offset(Face::Plate);
    let end = t + m.y + text_width(&label, size) / 2.0;
    assert!(end > 260.0 + m.y + 40.0, "the label reaches further than the margin: {end}");
    assert!(face_window(&prj, e, Face::Plate).max.y >= end);
    let mut d = Rec::default();
    prj.pages.push(plate_page());
    let frame = crate::frame::of_page(&prj, prj.pages.len() - 1);
    draw_mounting_page(&mut d, &prj, 2, prj.pages.len() - 1, &frame);
    assert!(d.styled.iter().any(|t| t.1 == label && t.2.angle == 90.0), "{:?}", d.styled);
}

#[test]
fn a_mounting_page_shows_the_dimensions_of_the_layout_in_its_units() {
    use crate::model::panel::DimensionEnd;
    let mut prj = Project::default();
    let rail = PanelItem { id: 3, kind: ItemKind::Rail, x: 60.0, y: 200.0, w: 400.0, h: 35.0, d: 7.5, ..Default::default() };
    prj.layout.enclosures.push(Enclosure { id: 2, name: "+C1".into(), width: 600.0, height: 800.0, depth: 210.0, items: vec![rail], ..Default::default() });
    prj.pages.push(Page::new(1, "1", "", PageKind::Mounting(2)));
    let page = |prj: &Project| {
        let mut d = Rec::default();
        draw_mounting_page(&mut d, prj, 2, prj.pages.len() - 1, &crate::frame::PlotFrame::default());
        d
    };
    let texts = |d: &Rec| d.texts.iter().map(|t| t.1.clone()).collect::<Vec<_>>();
    let plain = page(&prj);
    assert!(texts(&plain).iter().any(|t| t.contains("600 x 800 x 210 mm")), "{:?}", texts(&plain));

    let end = |x, y| DimensionEnd { at: p(x, y), on: None };
    let d = |id, face, a, b, offset| panel::LayoutDimension { id, face, kind: DimKind::Horizontal, a, b, offset };
    prj.layout.enclosures[0].face_dimensions = vec![d(20, Face::Plate, end(60.0, 200.0), end(137.5, 200.0), 30.0), d(21, Face::Door, end(0.0, 0.0), end(254.0, 0.0), 300.0)];
    prj.layout.units = LayoutUnits::FractionalInches;
    let with = page(&prj);
    let shown = texts(&with);
    // The door has nothing but its dimension and shows for it; every size is in the units of the layout.
    for text in ["3 1/16\"", "10\"", "23 5/8\"", "31 1/2\""] {
        assert!(shown.iter().any(|t| t == text), "{text}: {shown:?}");
    }
    assert!(shown.iter().any(|t| t.contains("23 5/8\" x 31 1/2\" x 8 1/4\"")), "{shown:?}");
    assert!(shown.iter().any(|t| t.contains("L = 15 3/4\"")) && !shown.iter().any(|t| t.contains(" mm")), "{shown:?}");
    // The dimension far above the door stays on the sheet.
    let ten = with.texts.iter().find(|t| t.1 == "10\"").unwrap();
    assert!(crate::frame::PlotFrame::default().area().contains(ten.0), "{:?}", ten.0);
    // Without dimensions the page is the one it was.
    prj.layout.enclosures[0].face_dimensions.clear();
    prj.layout.units = LayoutUnits::Millimetres;
    assert!(page(&prj).texts == plain.texts);
}

#[test]
fn the_text_of_a_mirrored_layout_dimension_stays_beside_its_line() {
    let dm = Dimension { kind: DimKind::Vertical, a: p(10.0, 10.0), b: p(10.0, 90.0), offset: 20.0, text: "80".into(), ..Default::default() };
    let anchor = |mirrored| {
        let mut d = Rec::default();
        draw_layout_dimension(&mut d, &dm, p(0.0, 0.0), 1.0, LayoutDimensionLook { size: 4.0, mirrored }, Ink::Line);
        let (at, _, size, anchor) = d.texts[0].clone();
        assert!(at.x > 30.0 && size == DIMENSION_TEXT * 4.0);
        anchor
    };
    assert_ne!(anchor(false), anchor(true));
}

#[test]
fn tags_that_do_not_fit_their_devices_are_numbered_from_left_to_right() {
    let prj = Project::default();
    let mut e = rail_of_modules(9);
    e.items.reverse();
    let (numbers, list) = numbered_tags(&prj, &[(&e, &plate(10.0))]);
    assert_eq!(list, (1..=9).map(|i| format!("-ADI{i}")).collect::<Vec<_>>());
    assert_eq!(numbers.len(), 9);
    for i in 0..9u64 {
        assert_eq!(numbers[&(10 + i)], TagNumber { number: i as usize + 1, rank: i as usize });
    }
    // At 1:1 every tag fits its device.
    assert!(numbered_tags(&prj, &[(&e, &plate(1.0))]).1.is_empty());
    // Modules with the same tag share a number; a terminal of a strip is not numbered.
    e.items[0].tag = e.items[1].tag.clone();
    e.items[2].terminal = "3".into();
    let (numbers, list) = numbered_tags(&prj, &[(&e, &plate(10.0))]);
    assert_eq!((list.len(), numbers.len()), (7, 8));
    assert_eq!(numbers[&e.items[0].id].number, numbers[&e.items[1].id].number);
}

#[test]
fn numbers_of_narrow_devices_take_turns_on_three_heights_and_stay_readable() {
    let prj = Project::default();
    let e = rail_of_modules(9);
    let (numbers, _) = numbered_tags(&prj, &[(&e, &plate(10.0))]);
    let mut d = Rec::default();
    let tags = PageTags::page(Some(&numbers));
    draw_enclosure_tagged(&mut d, &e, Face::Plate, false, p(0.0, 0.0), 0.1, &BTreeSet::new(), &BTreeSet::new(), &prj, &tags);
    let mut texts: Vec<&(P, String, f32, Anchor)> = d.texts.iter().filter(|t| t.1.parse::<usize>().is_ok()).collect();
    texts.sort_by(|a, b| a.1.cmp(&b.1));
    assert_eq!(texts.len(), 9);
    assert!(d.texts.iter().all(|t| !t.1.contains("1E62")), "{:?}", d.texts);
    assert!(texts.iter().all(|t| t.2 >= PAGE_TAG_MIN), "at least 2 mm on paper");
    for pair in texts.windows(2) {
        assert!(pair[1].0.x > pair[0].0.x, "left to right");
        assert!((pair[1].0.y - pair[0].0.y).abs() > 2.0, "neighbours on different heights: {pair:?}");
    }
}

#[test]
fn devices_of_different_heights_on_one_rail_share_a_row() {
    // A 90 mm module between two 45 mm relays, all centred on a rail at y = 75: their
    // tops lie in different 50 mm bands. A second rail at y = 300 is the next row.
    let device = |id: u64, x: f32, y: f32, h: f32| PanelItem { id, kind: ItemKind::Device, face: Face::Plate, tag: format!("-K{id}"), x, y, w: 15.0, h, ..Default::default() };
    let items = vec![device(1, 130.0, 52.5, 45.0), device(2, 100.0, 30.0, 90.0), device(3, 115.0, 52.5, 45.0), device(4, 10.0, 255.0, 90.0), device(5, 85.0, 52.5, 45.0)];
    let order: Vec<u64> = reading_order(items.iter().collect()).iter().map(|i| i.id).collect();
    assert_eq!(order, [5, 2, 3, 1, 4]);
    let e = Enclosure { name: "+1E62".into(), width: 600.0, height: 400.0, items, ..Default::default() };
    let (numbers, list) = numbered_tags(&Project::default(), &[(&e, &plate(10.0))]);
    assert_eq!(list, ["-K5", "-K2", "-K3", "-K1", "-K4"]);
    assert_eq!(numbers[&4], TagNumber { number: 5, rank: 4 });
}

#[test]
fn neighbours_with_the_same_tag_still_take_turns() {
    let prj = Project::default();
    let mut e = rail_of_modules(5);
    for (it, tag) in e.items.iter_mut().zip(["-K1", "-K2", "-K3", "-K1", "-K4"]) {
        it.tag = tag.into();
    }
    let (numbers, list) = numbered_tags(&prj, &[(&e, &plate(10.0))]);
    assert_eq!(list.len(), 4);
    assert_eq!(numbers.values().map(|n| n.number).collect::<Vec<_>>(), [1, 2, 3, 1, 4]);
    let mut d = Rec::default();
    draw_enclosure_tagged(&mut d, &e, Face::Plate, false, p(0.0, 0.0), 0.1, &BTreeSet::new(), &BTreeSet::new(), &prj, &PageTags::page(Some(&numbers)));
    let mut texts: Vec<&(P, String, f32, Anchor)> = d.texts.iter().filter(|t| t.1.parse::<usize>().is_ok()).collect();
    texts.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    assert_eq!(texts.iter().map(|t| t.1.as_str()).collect::<Vec<_>>(), ["1", "2", "3", "1", "4"]);
    for pair in texts.windows(2) {
        assert!((pair[1].0.y - pair[0].0.y).abs() > 2.0, "neighbours on different heights: {pair:?}");
    }
}

#[test]
fn the_editor_labels_front_views_and_busbar_terminals_as_before() {
    // The tag on a label is 0.8 of the size of the device, also on busbar terminals
    // whose part has no front view.
    let mut prj = crate::sample::example("industrial_main_distribution").unwrap();
    let (ei, it) = crate::panel::locate(&prj, "=GRID+HV1-X01").map(|(e, it)| (e, it.clone())).unwrap();
    for x in prj.parts.iter_mut().filter(|x| x.number == it.part) {
        (x.model_2d, x.eplan_variants) = (None, Vec::new());
    }
    assert!(prj.parts.iter().find(|x| x.number == it.part).and_then(|x| prj.symbol_cache.front_view(x)).is_none());
    assert!(crate::panel::busbars::terminals_on_bars(&prj, &it).is_some());
    let e = prj.layout.enclosures[ei].clone();
    let mut d = Rec::default();
    draw_enclosure(&mut d, &e, it.face, false, p(0.0, 0.0), 1.0, &BTreeSet::new(), &BTreeSet::new(), &prj);
    let label = d.texts.iter().find(|t| t.1 == it.tag).unwrap();
    assert!((label.2 - (it.w.min(it.h) * 0.22).clamp(3.0, 9.0) * 0.8).abs() < 1e-4, "{label:?}");
    // A device with a front view: on a label too.
    let mut prj = Project::default();
    let e = rail_of_modules(1);
    let model = Model2d { width: 15.0, height: 100.0, prims: Vec::new() };
    prj.parts.push(crate::model::Part { number: "ADI".into(), model_2d: Some(model.into()), ..Default::default() });
    let mut e2 = e.clone();
    e2.items[0].part = "ADI".into();
    let mut d = Rec::default();
    draw_enclosure(&mut d, &e2, Face::Plate, false, p(0.0, 0.0), 1.0, &BTreeSet::new(), &BTreeSet::new(), &prj);
    let label = d.texts.iter().find(|t| t.1 == "+1E62-ADI1").unwrap();
    assert!((label.2 - 3.3 * 0.8).abs() < 1e-4, "{label:?}");
    assert!(tag_labelled(&prj, &e2.items[0]) && !tag_labelled(&prj, &e.items[0]));
}

#[test]
fn the_legend_keeps_to_at_most_eight_columns_beside_the_views() {
    // 600 modules with tags of their own: more than 8 columns of legend on A3.
    let mut prj = Project::default();
    let items = (0..600)
        .map(|i| PanelItem { id: 10 + i as u64, kind: ItemKind::Device, face: Face::Plate, tag: format!("+1E62-ADI{}", i + 1), x: 20.0 + 15.0 * (i % 100) as f32, y: 50.0 + 190.0 * (i / 100) as f32, w: 15.0, h: 100.0, ..Default::default() })
        .collect();
    let e = Enclosure { name: "+1E62".into(), width: 1600.0, height: 1200.0, items, ..Default::default() };
    let mut page = Page::new(77, "9", "", PageKind::Mounting(e.id));
    page.generated = true;
    prj.layout.enclosures.push(e);
    prj.pages.push(page);
    let pi = prj.pages.len() - 1;
    let an = Analysis::build(&prj);
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, pi, &Opts::default());
    let entries: Vec<&(P, String, f32, Anchor)> = d.texts.iter().filter(|t| t.1.contains("  -ADI")).collect();
    let columns: BTreeSet<i64> = entries.iter().map(|t| t.0.x.round() as i64).collect();
    assert_eq!(columns.len(), 8, "{columns:?}");
    assert!(entries.len() < 600 && entries.len().is_multiple_of(8), "{}", entries.len());
    // The numbers on the devices (beyond those of the frame's grid and the dimensions).
    let numbers = d.texts.iter().filter(|t| t.1.parse::<usize>().is_ok_and(|n| (21..=600).contains(&n)));
    let right = numbers.map(|t| t.0.x).fold(f32::MIN, f32::max);
    assert!(right < *columns.first().unwrap() as f32 - 3.0, "the views stay left of the legend: {right}");
    // Only as many entries as there are places for.
    let mut d = Rec::default();
    draw_tag_legend(&mut d, &(1..=20).map(|i| format!("-K{i}")).collect::<Vec<_>>(), p(0.0, 0.0), 4, 2);
    assert_eq!(d.texts.len(), 1 + 8);
}

#[test]
fn the_editor_prints_the_full_tag_as_before() {
    let prj = Project::default();
    let e = rail_of_modules(2);
    let mut d = Rec::default();
    draw_enclosure(&mut d, &e, Face::Plate, false, p(0.0, 0.0), 1.0, &BTreeSet::new(), &BTreeSet::new(), &prj);
    let tags: Vec<&(P, String, f32, Anchor)> = d.texts.iter().filter(|t| t.1.contains("ADI")).collect();
    assert_eq!(tags.iter().map(|t| t.1.as_str()).collect::<Vec<_>>(), ["+1E62-ADI1", "+1E62-ADI2"]);
    assert!(tags.iter().all(|t| (t.2 - 3.3).abs() < 1e-4), "{tags:?}");
}

#[test]
fn a_mounting_page_lists_the_numbered_tags_in_a_legend() {
    let mut prj = Project::default();
    let e = rail_of_modules(9);
    let mut page = Page::new(77, "9", "", PageKind::Mounting(e.id));
    page.generated = true;
    prj.layout.enclosures.push(e);
    prj.pages.push(page);
    let pi = prj.pages.len() - 1;
    let an = Analysis::build(&prj);
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, pi, &Opts::default());
    let texts: Vec<&str> = d.texts.iter().map(|t| t.1.as_str()).collect();
    assert!(texts.contains(&"Tag") && texts.contains(&"1  -ADI1") && texts.contains(&"9  -ADI9"), "{texts:?}");
    assert!(!texts.iter().any(|t| t.contains("+1E62-ADI")), "{texts:?}");
}

#[test]
fn a_row_of_terminals_shows_the_strip_tag_once() {
    let mut prj = Project::default();
    for (i, x) in [100.0, 112.0, 124.0, 200.0].into_iter().enumerate() {
        let label = (i + 1).to_string();
        prj.pages[0].symbols.push(SymbolInst { id: 10 + i as u64, sym: "term".into(), pos: p(x, 100.0), tag: "-X1".into(), label, ..Default::default() });
    }
    let an = Analysis::build(&prj);
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, 0, &Opts::default());
    let tags: Vec<f32> = d.texts.iter().filter(|t| t.1 == "-X1").map(|t| t.0.x).collect();
    assert_eq!(tags.len(), 2, "first terminal of each row: {tags:?}");
    assert!(tags.iter().all(|x| *x < 100.0 || (*x > 180.0 && *x < 200.0)), "{tags:?}");
}

#[test]
fn a_row_of_plug_sockets_shows_the_plug_tag_once() {
    let mut prj = Project::default();
    for (i, (sym, x)) in [("plug_f", 100.0), ("plug_f", 108.0), ("plug_f", 116.0), ("plug_m", 200.0), ("plug_m", 208.0)].into_iter().enumerate() {
        let label = (i + 1).to_string();
        prj.pages[0].symbols.push(SymbolInst { id: 10 + i as u64, sym: sym.into(), pos: p(x, 100.0), tag: "-1X6".into(), label, ..Default::default() });
    }
    let an = Analysis::build(&prj);
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, 0, &Opts::default());
    let tags: Vec<f32> = d.texts.iter().filter(|t| t.1 == "-1X6").map(|t| t.0.x).collect();
    assert_eq!(tags.len(), 2, "first socket and first pin of each row: {tags:?}");
    assert!(tags.iter().all(|x| *x < 100.0 || (*x > 180.0 && *x < 200.0)), "{tags:?}");
    let numbers: Vec<&str> = d.texts.iter().filter(|t| (t.0.y - 100.0).abs() < 5.0 && t.1 != "-1X6").map(|t| t.1.as_str()).collect();
    assert_eq!(numbers, ["1", "2", "3", "4", "5"], "every pin keeps its number");
}

fn spd(id: u64, x: f32, tag: &str, function_text: &str) -> SymbolInst {
    SymbolInst { id, sym: "spd".into(), pos: p(x, 180.0), tag: tag.into(), function_text: function_text.into(), pins: vec!["L1".into(), "PE".into()], ..Default::default() }
}

/// Area of each placed symbol except `s`.
fn other_bodies(prj: &Project, s: &SymbolInst) -> Vec<R> {
    prj.pages[0].symbols.iter().filter(|o| o.id != s.id).map(|o| prj.symbol(&o.sym).unwrap().world_bounds(o.pos, o.rot, o.mirror)).collect()
}

#[test]
fn adjacent_functions_of_one_device_show_the_tag_once() {
    // Example 13: four surge protective devices 8 mm apart, all -F1.
    let mut prj = Project::default();
    for (i, x) in [140.0, 148.0, 156.0, 164.0].into_iter().enumerate() {
        prj.pages[0].symbols.push(spd(10 + i as u64, x, "-F1", if i == 0 { "Surge protection" } else { "" }));
    }
    let an = Analysis::build(&prj);
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, 0, &Opts::default());
    let tags: Vec<f32> = d.texts.iter().filter(|t| t.1 == "-F1").map(|t| t.0.x).collect();
    assert_eq!(tags.len(), 1, "{tags:?}");
    assert!(tags[0] < 140.0, "{tags:?}");
    for s in &prj.pages[0].symbols {
        let def = prj.symbol(&s.sym).unwrap();
        let block = tag_block_bounds(&prj, &Index::build(&prj), 0, &def, s).unwrap();
        assert!(other_bodies(&prj, s).iter().all(|b| !b.overlaps(&block)), "{}: {block:?}", s.pos.x);
    }
    // Far enough apart, each shows its tag.
    prj.pages[0].symbols[1].pos.x = 160.0;
    prj.pages[0].symbols.truncate(2);
    let an = Analysis::build(&prj);
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, 0, &Opts::default());
    assert_eq!(d.texts.iter().filter(|t| t.1 == "-F1").count(), 2);
}

#[test]
fn adjacent_functions_of_one_device_show_their_cross_references_once() {
    // The poles of a surge protective device whose signalling contact is on page 2.
    let mut prj = Project::default();
    for (i, x) in [140.0, 148.0, 156.0, 164.0].into_iter().enumerate() {
        prj.pages[0].symbols.push(spd(10 + i as u64, x, "-F1", if i == 0 { "Surge protection" } else { "" }));
    }
    let id = prj.new_id();
    prj.pages.push(Page::new(id, "2", "", PageKind::Schematic));
    prj.pages[1].symbols.push(SymbolInst { id: 20, sym: "co".into(), pos: p(100.0, 100.0), tag: "-F1".into(), pins: vec!["11".into(), "12".into(), "14".into()], ..Default::default() });
    let an = Analysis::build(&prj);
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, 0, &Opts::default());
    let refs: Vec<f32> = d.texts.iter().filter(|t| t.1.starts_with("/2")).map(|t| t.0.x).collect();
    assert_eq!(refs.len(), 1, "{refs:?}");
}

/// The poles of `-F1` on page 1, its signalling contact on page 2: the references
/// drawn on page `page` that point to page `to`.
fn surge_refs(prj: &Project, page: usize, to: &str) -> usize {
    let an = Analysis::build(prj);
    let mut d = Rec::default();
    draw_page(&mut d, prj, &an.index, &an, page, &Opts::default());
    d.texts.iter().filter(|t| t.1.starts_with(to)).count()
}

fn surge_device() -> Project {
    let mut prj = Project::default();
    for (i, x) in [140.0, 148.0].into_iter().enumerate() {
        prj.pages[0].symbols.push(spd(10 + i as u64, x, "-F1", ""));
    }
    let id = prj.new_id();
    prj.pages.push(Page::new(id, "2", "", PageKind::Schematic));
    prj.pages[1].symbols.push(SymbolInst { id: 20, sym: "co".into(), pos: p(100.0, 100.0), tag: "-F1".into(), pins: vec!["11".into(), "12".into(), "14".into()], ..Default::default() });
    prj
}

#[test]
fn the_display_switch_hides_or_shows_the_references_of_a_function() {
    let mut prj = surge_device();
    assert_eq!(surge_refs(&prj, 0, "/2"), 1, "automatic: once beside each other");
    // Always: the second pole shows them too.
    prj.pages[0].symbols[1].values.insert(references::DISPLAY_PROPERTY.into(), "Always".into());
    assert_eq!(surge_refs(&prj, 0, "/2"), 2);
    // Never at the first pole: the second, set to always, still shows them.
    prj.pages[0].symbols[0].values.insert(references::DISPLAY_PROPERTY.into(), "Never".into());
    assert_eq!(surge_refs(&prj, 0, "/2"), 1);
    // A placed reference field follows the switch too.
    prj.pages[0].symbols[1].values.insert(references::DISPLAY_PROPERTY.into(), "Never".into());
    prj.pages[1].symbols[0].props.push(PlacedProp { key: references::PROPERTY.into(), offset: p(0., 8.), size: 2.0, ..Default::default() });
    assert_eq!(surge_refs(&prj, 0, "/2"), 0);
    // The contact names both poles.
    assert_eq!(surge_refs(&prj, 1, "/1"), 2);
    prj.pages[1].symbols[0].values.insert(references::DISPLAY_PROPERTY.into(), "Never".into());
    assert_eq!(surge_refs(&prj, 1, "/1"), 0);
}

#[test]
fn a_main_function_set_to_never_draws_no_contact_image() {
    let mut prj = Project::default();
    prj.pages[0].symbols.push(SymbolInst { id: 10, sym: "coil".into(), pos: p(100.0, 100.0), tag: "-K1".into(), ..Default::default() });
    prj.pages[0].symbols.push(SymbolInst { id: 11, sym: "no".into(), pos: p(200.0, 100.0), tag: "-K1".into(), pins: vec!["13".into(), "14".into()], ..Default::default() });
    let def = prj.symbol("coil").unwrap();
    let image = |prj: &Project| contact_image(prj, &Index::build(prj), 0, &def, &prj.pages[0].symbols[0]);
    assert!(image(&prj).is_some());
    prj.pages[0].symbols[0].values.insert(references::DISPLAY_PROPERTY.into(), "Never".into());
    assert!(image(&prj).is_none());
    assert!(!shows_contact_image(&prj, &def, &prj.pages[0].symbols[0]));
}

#[test]
fn the_display_switch_of_a_device_applies_to_its_functions_without_their_own() {
    let mut prj = surge_device();
    prj.devices.insert("-F1".into(), crate::model::DeviceData::default());
    prj.devices.get_mut("-F1").unwrap().values.insert(references::DEVICE_DISPLAY_PROPERTY.into(), "Never".into());
    assert_eq!(surge_refs(&prj, 0, "/2"), 0);
    assert_eq!(surge_refs(&prj, 1, "/1"), 0);
    prj.pages[1].symbols[0].values.insert(references::DISPLAY_PROPERTY.into(), "Automatic".into());
    assert_eq!(surge_refs(&prj, 1, "/1"), 2);
    // Only the first pole with the first per representation type.
    prj.xref.first_only = true;
    assert_eq!(surge_refs(&prj, 1, "/1"), 1);
}

#[test]
fn a_main_function_beside_an_auxiliary_one_keeps_its_cross_references() {
    // -Q1: an auxiliary contact left of its main function, two more contacts on page 2.
    let mut prj = Project::default();
    let at = |id, sym: &str, x| SymbolInst { id, sym: sym.into(), pos: p(x, 180.0), tag: "-Q1".into(), ..Default::default() };
    prj.pages[0].symbols.extend([at(10, "no", 150.0), at(11, "cb1", 160.0)]);
    let id = prj.new_id();
    prj.pages.push(Page::new(id, "2", "", PageKind::Schematic));
    prj.pages[1].symbols.extend([at(20, "no", 100.0), at(21, "no", 200.0)]);
    let an = Analysis::build(&prj);
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, 0, &Opts::default());
    let refs: Vec<&str> = d.texts.iter().filter(|t| t.1.starts_with("/2")).map(|t| t.1.as_str()).collect();
    assert!(!refs.is_empty(), "the main function shows the contacts on page 2: {:?}", d.texts);
}

#[test]
fn a_tag_block_moves_to_the_side_clear_of_neighbouring_symbols() {
    let mut prj = Project::default();
    prj.pages[0].symbols.push(spd(10, 100.0, "-F1", ""));
    prj.pages[0].symbols.push(spd(11, 108.0, "-F2", ""));
    let def = prj.symbol("spd").unwrap();
    let s = prj.pages[0].symbols[1].clone();
    let block = tag_block_bounds(&prj, &Index::build(&prj), 0, &def, &s).unwrap();
    assert!(block.min.x > 108.0, "right of -F2: {block:?}");
    assert!(other_bodies(&prj, &s).iter().all(|b| !b.overlaps(&block)));
    let an = Analysis::build(&prj);
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, 0, &Opts::default());
    let f2 = d.texts.iter().find(|t| t.1 == "-F2").unwrap();
    assert!(f2.0.x > 108.0 && f2.3 == Anchor::Left, "{f2:?}");
    // The first keeps its usual place on the left.
    let first = tag_block_bounds(&prj, &Index::build(&prj), 0, &def, &prj.pages[0].symbols[0]).unwrap();
    assert!(first.max.x < 100.0, "{first:?}");
    // With symbols on both sides it goes above, unless a wire runs there too.
    prj.pages[0].symbols.push(spd(12, 116.0, "-F3", ""));
    let block = tag_block_bounds(&prj, &Index::build(&prj), 0, &def, &prj.pages[0].symbols[1]).unwrap();
    assert!(block.max.y < 176.0 && block.min.x < 108.0 && block.max.x > 108.0, "{block:?}");
    prj.pages[0].wires.push(Wire { id: 20, a: p(108.0, 160.0), b: p(108.0, 176.0), ..Default::default() });
    prj.pages[0].wires.push(Wire { id: 21, a: p(108.0, 184.0), b: p(108.0, 200.0), ..Default::default() });
    let block = tag_block_bounds(&prj, &Index::build(&prj), 0, &def, &prj.pages[0].symbols[1]).unwrap();
    assert!(block.max.x < 108.0, "stays on its usual side: {block:?}");
}

#[test]
fn a_moved_tag_block_keeps_its_cross_references_clear_of_wires() {
    // Like -QM2 of building services 4.3: the tag fits beside the symbol, the cross
    // reference below it would lie on a wire.
    let mut prj = Project::default();
    prj.pages[0].symbols.push(SymbolInst { id: 1, sym: "coil".into(), pos: p(300.0, 100.0), tag: "-K1".into(), ..Default::default() });
    prj.pages[0].symbols.push(SymbolInst { id: 2, sym: "no".into(), pos: p(100.0, 100.0), tag: "-K1".into(), ..Default::default() });
    let def = prj.symbol("no").unwrap();
    let b = def.world_bounds(p(100.0, 100.0), 0, false);
    prj.pages[0].symbols.push(SymbolInst { id: 3, sym: "spd".into(), pos: p(b.min.x - 4.0, b.center().y), tag: "-F9".into(), ..Default::default() });
    let y = b.center().y + 2.0;
    prj.pages[0].wires.push(Wire { id: 4, a: p(b.max.x + 1.0, y), b: p(b.max.x + 30.0, y), ..Default::default() });
    let an = Analysis::build(&prj);
    let contact = prj.pages[0].symbols[1].clone();
    let block = tag_block_bounds(&prj, &an.index, 0, &def, &contact).unwrap();
    assert!(block.max.y <= b.min.y, "above, not right with the reference on the wire: {block:?}");
    assert!(block.height() > TAG_SIZE * 1.35 + 1.0, "the area covers the cross reference: {block:?}");
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, 0, &Opts::default());
    let tag = d.texts.iter().find(|t| t.1 == "-K1" && t.0.x < 200.0).unwrap();
    assert!(block.contains(tag.0), "{tag:?} in {block:?}");
}

#[test]
fn a_tag_block_placed_by_hand_stays_where_it_is() {
    let mut prj = Project::default();
    prj.pages[0].symbols.push(spd(10, 100.0, "-F1", ""));
    let mut s = spd(11, 108.0, "-F1", "Second");
    s.tag_offset = Some(p(-9.0, -1.0));
    prj.pages[0].symbols.push(s.clone());
    let def = prj.symbol("spd").unwrap();
    let block = tag_block_bounds(&prj, &Index::build(&prj), 0, &def, &s).unwrap();
    assert_eq!(block.min, p(99.0, 179.0));
    let an = Analysis::build(&prj);
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, 0, &Opts::default());
    assert_eq!(d.texts.iter().filter(|t| t.1 == "-F1").count(), 2, "the tag placed by hand is shown");
}

#[test]
fn the_contact_image_of_a_turned_coil_stays_clear_of_its_pins() {
    let mut prj = Project::default();
    let sym = |id: u64, key: &str, pos: P, rot: u8, pins: &[&str]| SymbolInst {
        id,
        sym: key.into(),
        pos,
        rot,
        tag: "-K1".into(),
        pins: pins.iter().map(|s| s.to_string()).collect(),
        ..Default::default()
    };
    prj.pages[0].symbols.push(sym(1, "coil", p(200.0, 100.0), 1, &["A1", "A2"]));
    prj.pages[0].symbols.push(sym(2, "no", p(100.0, 60.0), 0, &["13", "14"]));
    let an = Analysis::build(&prj);
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, 0, &Opts::default());
    let def = prj.symbol("coil").unwrap();
    let b = def.world_bounds(p(200.0, 100.0), 1, false);
    // The rows of the contact image ("13", "14") lie below the coil, nothing of it
    // beside the coil where A1 and A2 are.
    let near = |t: &&(P, String, f32, Anchor)| (t.0.x - b.center().x).abs() < 20.0;
    let image: Vec<_> = d.texts.iter().filter(near).filter(|t| t.1 == "13" || t.1 == "14").collect();
    assert_eq!(image.len(), 2, "{:?}", d.texts);
    assert!(image.iter().all(|t| t.0.y > b.max.y), "{image:?} {b:?}");
}

fn coil_with_contact(pin_text: Option<ArrangedText>, contact_text: Option<ArrangedText>) -> Rec {
    let mut prj = Project::default();
    let sym = |id: u64, key: &str, pos: P, pins: &[&str]| SymbolInst {
        id,
        sym: key.into(),
        pos,
        tag: "-K1".into(),
        pins: pins.iter().map(|s| s.to_string()).collect(),
        ..Default::default()
    };
    prj.pages[0].symbols.push(SymbolInst { pin_text, contact_text, ..sym(1, "coil", p(200.0, 100.0), &["A1", "A2"]) });
    prj.pages[0].symbols.push(sym(2, "no", p(100.0, 60.0), &["13", "14"]));
    let an = Analysis::build(&prj);
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, 0, &Opts::default());
    d
}

fn text_of<'a>(d: &'a Rec, text: &str, near_x: f32) -> Vec<&'a (P, String, f32, Anchor)> {
    d.texts.iter().filter(|t| t.1 == text && (t.0.x - near_x).abs() < 20.0).collect()
}

#[test]
fn the_arrangement_entry_of_the_connection_point_designations_changes_their_drawing() {
    let plain = coil_with_contact(None, None);
    let base = text_of(&plain, "A1", 200.0);
    assert_eq!(base.len(), 1);
    assert!(plain.styled.iter().all(|(_, t, _)| t != "A1"), "without an entry the plain text call is used");

    let entry = ArrangedText { size: 3.0, offset: p(2.0, 1.0), angle: 90.0, text: PropText { bold: true, width_factor: 0.8, ..Default::default() } };
    let arranged = coil_with_contact(Some(entry), None);
    let moved = text_of(&arranged, "A1", 200.0);
    assert_eq!(moved.len(), 1);
    assert_eq!(moved[0].0, base[0].0 + p(2.0, 1.0));
    assert_eq!(moved[0].2, 3.0);
    let style = arranged.styled.iter().find(|(_, t, _)| t == "A1").map(|s| s.2).unwrap();
    assert!(style.bold && style.angle == 90.0 && style.width == 0.8);
    // The other designations of the same symbol follow the entry, the other symbols do not.
    assert_eq!(text_of(&arranged, "A2", 200.0)[0].2, 3.0);
    assert_eq!(text_of(&arranged, "13", 100.0)[0].2, SMALL_SIZE);

    let hidden = coil_with_contact(Some(ArrangedText { text: PropText { hidden: true, ..Default::default() }, ..Default::default() }), None);
    assert!(text_of(&hidden, "A1", 200.0).is_empty() && text_of(&hidden, "A2", 200.0).is_empty());
    assert_eq!(text_of(&hidden, "13", 100.0).len(), 1);
}

#[test]
fn the_arrangement_entry_of_the_contact_image_changes_its_drawing() {
    // The rows of the image repeat the contact designations below the coil.
    let in_image = |d: &Rec, text: &str| d.texts.iter().filter(|t| t.1 == text && (t.0.x - 200.0).abs() < 20.0 && t.0.y > 100.0).cloned().collect::<Vec<_>>();
    let plain = coil_with_contact(None, None);
    let base = in_image(&plain, "13");
    assert_eq!(base.len(), 1, "{:?}", plain.texts);
    let lines = plain.line_positions.len();

    let entry = ArrangedText { size: 3.0, offset: p(0.0, 4.0), text: PropText { italic: true, ..Default::default() }, ..Default::default() };
    let arranged = coil_with_contact(None, Some(entry));
    let moved = in_image(&arranged, "13");
    assert_eq!(moved.len(), 1);
    assert_eq!(moved[0].0, base[0].0 + p(0.0, 4.0));
    assert_eq!(moved[0].2, 3.0);
    assert!(arranged.styled.iter().any(|(_, t, s)| t == "13" && s.italic));
    // The contact glyph moves with the texts; the pin designations of the coil stay.
    assert_eq!(arranged.line_positions.len(), lines);
    assert_eq!(text_of(&arranged, "A1", 200.0)[0].2, SMALL_SIZE);

    let hidden = coil_with_contact(None, Some(ArrangedText { text: PropText { hidden: true, ..Default::default() }, ..Default::default() }));
    assert!(in_image(&hidden, "13").is_empty() && in_image(&hidden, "14").is_empty());
    assert!(hidden.line_positions.len() < lines, "the glyph of the image is not drawn either");
}

fn coil_page(prj_setup: impl Fn(&mut Project), pin_text: Option<ArrangedText>, contact_text: Option<ArrangedText>, second_contact: bool) -> Rec {
    let mut prj = Project::default();
    prj_setup(&mut prj);
    let sym = |id: u64, key: &str, pos: P, pins: &[&str]| SymbolInst { id, sym: key.into(), pos, tag: "-K1".into(), pins: pins.iter().map(|s| s.to_string()).collect(), ..Default::default() };
    prj.pages[0].symbols.push(SymbolInst { pin_text, contact_text, ..sym(1, "coil", p(200.0, 100.0), &["A1", "A2"]) });
    prj.pages[0].symbols.push(sym(2, "no", p(100.0, 60.0), &["13", "14"]));
    if second_contact {
        prj.pages[0].symbols.push(sym(3, "no", p(140.0, 60.0), &["23", "24"]));
    }
    let an = Analysis::build(&prj);
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, 0, &Opts::default());
    d
}

fn in_contact_image<'a>(d: &'a Rec, text: &str) -> Vec<&'a (P, String, TextStyle)> {
    d.styled.iter().filter(|t| t.1 == text && (t.0.x - 200.0).abs() < 20.0 && t.0.y > 100.0).collect()
}

#[test]
fn colour_underline_and_layer_of_both_entries_reach_the_drawing() {
    let layer = |visible: bool| move |prj: &mut Project| {
        let mut l = crate::graphics::Layer::new("Marks");
        l.visible = visible;
        l.color = Some([9, 8, 7]);
        prj.layers.push(l);
    };
    let entry = ArrangedText { text: PropText { underline: true, color: Some([1, 2, 3]), layer: "Marks".into(), ..Default::default() }, ..Default::default() };
    let d = coil_page(layer(true), Some(entry.clone()), Some(entry.clone()), false);
    for (text, found) in [("A1", d.styled.iter().filter(|t| t.1 == "A1").collect::<Vec<_>>()), ("13", in_contact_image(&d, "13"))] {
        assert_eq!(found.len(), 1, "{text}");
        assert!(found[0].2.underline, "{text}");
        assert!(d.text_inks.contains(&(text.to_string(), Ink::Color([1, 2, 3]))), "{text}: {:?}", d.text_inks);
    }
    // The glyphs of the image are on the layer of the entry too.
    let plain = coil_page(|_| {}, None, None, false);
    let glyph = d.line_layers.iter().filter(|l| l.as_deref() == Some("Marks")).count();
    assert!(glyph >= 2, "{:?}", d.line_layers);
    assert_eq!(d.line_positions.len(), plain.line_positions.len());

    // A hidden layer and the hidden flag draw nothing of the entry: no text, no glyph, no link.
    let by_layer = coil_page(layer(false), Some(entry.clone()), Some(entry), false);
    let by_flag = coil_page(|_| {}, Some(ArrangedText { text: PropText { hidden: true, ..Default::default() }, ..Default::default() }), Some(ArrangedText { text: PropText { hidden: true, ..Default::default() }, ..Default::default() }), false);
    assert!(by_layer.styled.iter().all(|t| t.1 != "A1" && t.1 != "13") && by_layer.texts.iter().all(|t| t.1 != "A1" || t.0.x < 100.0));
    assert_eq!(by_layer.line_positions, by_flag.line_positions);
    assert_eq!(by_layer.page_links, by_flag.page_links);
}

#[test]
fn the_contact_image_stays_upright_and_its_rows_keep_clear_of_each_other() {
    let rows = |d: &Rec| {
        let y = |text: &str| d.texts.iter().find(|t| t.1 == text && (t.0.x - 200.0).abs() < 20.0 && t.0.y > 100.0).map(|t| t.0.y).unwrap();
        y("23") - y("13")
    };
    let plain = coil_page(|_| {}, None, None, true);
    let big = coil_page(|_| {}, None, Some(ArrangedText { size: 6.0, ..Default::default() }), true);
    assert_eq!(rows(&plain), 3.0);
    assert!((rows(&big) - 3.0 * 6.0 / SMALL_SIZE).abs() < 0.01, "{}", rows(&big));
    // The angle of the entry is no setting of the image: nothing turns, nothing moves.
    let turned = coil_page(|_| {}, None, Some(ArrangedText { size: 6.0, angle: 90.0, ..Default::default() }), true);
    assert!(turned.styled.iter().filter(|t| t.0.y > 100.0 && (t.0.x - 200.0).abs() < 20.0).all(|t| t.2.angle == 0.0));
    assert_eq!(turned.texts.iter().map(|t| t.0).collect::<Vec<_>>(), big.texts.iter().map(|t| t.0).collect::<Vec<_>>());
    assert_eq!(turned.line_positions, big.line_positions);
}

#[test]
fn the_arrangement_entries_reach_svg_and_dxf_like_the_screen() {
    let project = |entry: Option<ArrangedText>| {
        let mut prj = Project::default();
        prj.pages[0].symbols.push(SymbolInst { id: 1, sym: "coil".into(), tag: "-K1".into(), pos: p(200.0, 100.0), pins: vec!["A1".into(), "A2".into()], pin_text: entry.clone(), contact_text: entry, ..Default::default() });
        prj.pages[0].symbols.push(SymbolInst { id: 2, sym: "no".into(), tag: "-K1".into(), pos: p(100.0, 60.0), pins: vec!["13".into(), "14".into()], ..Default::default() });
        prj
    };
    let lines = |prj: &Project, text: &str| crate::svg::page_svg_with(prj, &Analysis::build(prj), 0).lines().filter(|l| l.starts_with("<text") && l.ends_with(&format!(">{text}</text>"))).map(String::from).collect::<Vec<_>>();
    let entry = ArrangedText { text: PropText { bold: true, width_factor: 0.8, font: PropFont::Mono, ..Default::default() }, ..Default::default() };
    let plain = project(None);
    let arranged = project(Some(entry));
    for text in ["A1", "13"] {
        let (before, after) = (lines(&plain, text), lines(&arranged, text));
        assert!(!before[0].contains("font-weight") && before[0].contains(">"), "{before:?}");
        // "13" is also the designation of the contact itself, the coil's image is the second one.
        let drawn = after.iter().find(|l| l.contains("font-weight=\"bold\"")).unwrap_or_else(|| panic!("{text}: {after:?}"));
        assert!(drawn.contains("scale(0.800 1)"), "{drawn}");
    }
    let (before, after) = (crate::dxf::pages_dxf_with(&plain, &Analysis::build(&plain), &[0], true), crate::dxf::pages_dxf_with(&arranged, &Analysis::build(&arranged), &[0], true));
    assert!(!before.contains("7\nMONO\n") && after.contains("7\nMONO\n"));
    assert!(after.contains("41\n0.800\n"));
}

/// An overload relay F1 at (100, 100) with an auxiliary contact 95-96 on page 1.
fn overload_relay() -> Project {
    let mut prj = Project::default();
    let sym = |id: u64, key: &str, pos: P, pins: &[&str]| SymbolInst { id, sym: key.into(), pos, tag: "-F1".into(), pins: pins.iter().map(|s| s.to_string()).collect(), ..Default::default() };
    prj.pages[0].symbols.push(sym(1, "ol3", p(100.0, 100.0), &["1", "2", "3", "4", "5", "6"]));
    prj.pages[0].symbols.push(sym(2, "nc", p(300.0, 60.0), &["95", "96"]));
    prj
}

fn image_of(prj: &Project, id: u64) -> Option<ContactImage> {
    let an = Analysis::build(prj);
    let s = prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap();
    contact_image(prj, &an.index, 0, &prj.symbol(&s.sym).unwrap(), s)
}

#[test]
fn the_contact_image_of_an_overload_relay_stays_clear_of_its_conductors() {
    let prj = overload_relay();
    let image = image_of(&prj, 1).unwrap();
    assert_eq!(image.rows.len(), 1);
    // The third pole runs down at x = 116; the image with its designations lies right of it.
    assert!(image.bounds().min.x > 117.0, "{:?}", image.bounds());
    assert!(image.origin.y > 104.0);
}

#[test]
fn a_contact_image_placed_by_hand_is_drawn_there() {
    let mut prj = overload_relay();
    prj.pages[0].symbols[0].contact_image_offset = Some(p(-30.0, 20.0));
    let image = image_of(&prj, 1).unwrap();
    assert_eq!(image.origin, p(70.0, 120.0));
    let an = Analysis::build(&prj);
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, 0, &Opts::default());
    assert!(d.texts.iter().any(|t| t.1 == "95" && t.0 == p(70.0 - 3.6, 120.0)), "{:?}", d.texts);
    assert!(image.bounds().contains(p(70.0, 120.0)));
}

#[test]
fn contact_images_can_be_drawn_at_the_bottom_of_the_page() {
    let mut prj = overload_relay();
    let bottom = crate::frame::of_page(&prj, 0).area().max.y;
    prj.xref.contact_image_place = ContactImagePlace::PageBottom;
    let image = image_of(&prj, 1).unwrap();
    assert!(image.bounds().max.y < bottom && image.bounds().max.y > bottom - 5.0, "{:?} {bottom}", image.bounds());
    // A symbol keeps its own place.
    prj.pages[0].symbols[0].contact_image_place = Some(ContactImagePlace::Symbol);
    assert!(image_of(&prj, 1).unwrap().origin.y < 120.0);
}

#[test]
fn other_main_functions_draw_a_contact_image_of_their_contacts_if_the_project_says_so() {
    let mut prj = overload_relay();
    prj.pages[0].symbols[0].sym = "mps3".into();
    assert!(image_of(&prj, 1).is_none());
    prj.xref.contact_image_devices = true;
    let image = image_of(&prj, 1).unwrap();
    assert_eq!((image.rows.len(), image.rows[0].left.as_str(), image.rows[0].kind), (1, "95", ContactKind::Nc));
    prj.xref.hide_contact_image = true;
    assert!(image_of(&prj, 1).is_none());
}

#[test]
fn an_auxiliary_function_that_is_no_contact_has_its_own_symbol_in_the_contact_image() {
    let mut prj = Project::default();
    let p2 = prj.new_id();
    prj.pages.push(Page::new(p2, "2", "", PageKind::Schematic));
    prj.symbols.push(crate::symlib::UserSymbol {
        key: "user:breaker_mirror".into(),
        func: Func::Main { mirror: true },
        show_tag: true,
        ..Default::default()
    });
    prj.symbols.push(crate::symlib::UserSymbol {
        key: "user:coil_block".into(),
        func: Func::Auxiliary,
        show_tag: true,
        prims: vec![Prim::Circle { c: p(0.0, 0.0), r: 4.0, fill: false, color: None, width: 0.0, dashed: Default::default(), paint: Default::default() }, Prim::Text { pos: p(0.0, 0.0), text: "M".into(), size: 2.5, anchor: Anchor::Center, angle: None, color: None, width_factor: 1.0 }],
        ..Default::default()
    });
    prj.pages[0].symbols.push(SymbolInst {
        id: 1,
        sym: "user:breaker_mirror".into(),
        pos: p(80.0, 120.0),
        tag: "-Q3".into(),
        ..Default::default()
    });
    prj.pages[1].symbols.push(SymbolInst {
        id: 2,
        sym: "user:coil_block".into(),
        pos: p(140.0, 120.0),
        tag: "-Q3".into(),
        pins: vec!["A1".into(), "A2".into(), "C1".into(), "C2".into()],
        ..Default::default()
    });

    // Drawn small with its own graphics, not as a normally open contact.
    let image = image_of(&prj, 1).unwrap();
    assert_eq!(image.rows.len(), 1);
    assert_eq!((image.rows[0].symbol.as_deref(), image.rows[0].left.as_str(), image.rows[0].right.as_str()), (Some("user:coil_block"), "A1", "A2"));
    let mut d = Rec::default();
    draw_contact_image(&mut d, &prj, false, None, &image, Ink::Text);
    assert!(d.lines.is_empty() && d.circles.len() == 1, "{:?} {:?}", d.lines, d.circles);
    let (c, r) = d.circles[0];
    assert!(c.dist(image.origin) < 0.01 && r > 0.5 && r <= 1.31, "{c:?} {r}");
    assert!(!d.texts.iter().any(|t| t.1 == "M"));

    // Its cross reference is in the contact image and nowhere else.
    let pages = |prj: &Project| -> Vec<usize> {
        let an = Analysis::build(prj);
        let main = &prj.pages[0].symbols[0];
        let mut pages: Vec<usize> = symbol_links(prj, &an.index, 0, &prj.symbol(&main.sym).unwrap(), main).iter().map(|(_, page)| *page).collect();
        pages.sort_unstable();
        pages
    };
    assert_eq!(pages(&prj), [1]);

    // A contact and a box with more connection points of the device on a third page.
    let p3 = prj.new_id();
    prj.pages.push(Page::new(p3, "3", "", PageKind::Schematic));
    prj.pages[2].symbols.push(SymbolInst {
        id: 3,
        sym: "nc".into(),
        pos: p(100.0, 100.0),
        tag: "-Q3".into(),
        pins: vec!["21".into(), "22".into()],
        ..Default::default()
    });
    let mut kinds: Vec<_> = image_of(&prj, 1).unwrap().rows.into_iter().map(|r| (r.left, r.symbol.is_some())).collect();
    kinds.sort();
    assert_eq!(kinds, [("21".to_string(), false), ("A1".to_string(), true)]);
    assert_eq!(pages(&prj), [1, 2]);
    // The cross has columns for contacts only: the function is in the tag block instead.
    prj.xref.contact_image_form = ContactImageForm::Cross;
    let image = image_of(&prj, 1).unwrap();
    assert_eq!(image.rows.iter().map(|r| (r.kind, r.symbol.is_some())).collect::<Vec<_>>(), [(ContactKind::Nc, false)]);
    assert_eq!(pages(&prj), [1, 2]);
    // Further boxes of the device on other pages are in the tag block.
    let p4 = prj.new_id();
    prj.pages.push(Page::new(p4, "4", "", PageKind::Schematic));
    prj.pages[3].symbols.push(SymbolInst { id: 4, sym: "user:breaker_mirror".into(), pos: p(100.0, 100.0), tag: "-Q3".into(), box_role: DeviceBoxRole::Extension, ..Default::default() });
    assert_eq!(pages(&prj), [1, 2, 3]);
}

#[test]
fn the_contact_image_of_a_coil_keeps_wide_designations_clear_of_its_outgoing_wire() {
    // Issue #378: "1 3 5" of a 3-pole main contact ran over the wire leaving A2.
    let mut prj = Project::default();
    let sym = |id: u64, key: &str, pos: P, pins: &[&str]| SymbolInst {
        id,
        sym: key.into(),
        pos,
        tag: "-K1".into(),
        pins: pins.iter().map(|s| s.to_string()).collect(),
        ..Default::default()
    };
    prj.pages[0].symbols.push(sym(1, "coil", p(152.0, 120.0), &["A1", "A2"]));
    prj.pages[0].symbols.push(sym(2, "main3", p(40.0, 60.0), &["1", "3", "5", "2", "4", "6"]));
    prj.pages[0].symbols.push(sym(3, "no", p(80.0, 60.0), &["13", "14"]));
    let an = Analysis::build(&prj);
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, 0, &Opts::default());
    let b = prj.symbol("coil").unwrap().world_bounds(p(152.0, 120.0), 0, false);
    let axis = b.center().x;
    let left: Vec<_> = d.texts.iter().filter(|t| t.0.y > b.max.y && t.3 == Anchor::Right && (t.1 == "1 3 5" || t.1 == "13")).collect();
    assert_eq!(left.len(), 2, "{:?}", d.texts);
    for t in left {
        let start = t.0.x - t.1.chars().count() as f32 * t.2 * 0.6;
        assert!(start > axis, "{t:?} starts left of the wire at {axis}");
    }
}

#[test]
fn black_wires_are_drawn_black_not_in_the_wire_ink() {
    let mut prj = Project { wire_colors: true, ..Default::default() };
    let black = crate::potentials::color_rgb("BK").unwrap();
    let red = crate::potentials::color_rgb("RD").unwrap();
    prj.pages[0].wires.push(Wire { id: 1, a: p(100.0, 100.0), b: p(200.0, 100.0), color: "BK".into(), ..Default::default() });
    prj.pages[0].wires.push(Wire { id: 2, a: p(100.0, 150.0), b: p(200.0, 150.0), color: "RD".into(), ..Default::default() });
    let an = Analysis::build(&prj);
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, 0, &Opts::default());
    assert!(d.lines.contains(&Ink::Color(black)), "{:?}", d.lines);
    assert!(d.lines.contains(&Ink::Color(red)));
    assert!(!d.lines.contains(&Ink::Wire), "no wire falls back to the wire ink");
}

/// F06.6: the layer of a definition point gives its connection line weight, line type and, where the wire shows no
/// colour of its own, colour; a hidden layer hides no connection.
#[test]
fn a_connection_is_drawn_as_the_layer_of_its_definition_point() {
    let mut prj = Project { wire_colors: true, ..Default::default() };
    prj.potentials.clear();
    prj.wire_defaults = Default::default();
    prj.layers.push(graphics::Layer { color: Some([200, 0, 0]), weight: 0.7, visible: false, print: false, ..graphics::Layer::new("Power") });
    prj.pages[0].wires.push(Wire { id: 1, a: p(100.0, 100.0), b: p(200.0, 100.0), ..Default::default() });
    prj.pages[0].wires.push(Wire { id: 2, a: p(100.0, 150.0), b: p(200.0, 150.0), ..Default::default() });
    prj.pages[0].conn_defs.push(ConnDef { id: 3, pos: p(150.0, 100.0), line: 1, t: 0.5, layer: "Power".into(), ..Default::default() });
    let drawn = |prj: &Project, opts: &Opts| {
        let an = Analysis::build(prj);
        let mut d = Rec::default();
        draw_page(&mut d, prj, &an.index, &an, 0, opts);
        let at = |y: f32| d.line_positions.iter().enumerate().filter(|(_, l)| l.0.y == y && l.1.y == y && l.0.x.min(l.1.x) >= 100.0 && l.0.x.max(l.1.x) <= 200.0 && l.0.dist(l.1) > 0.1).map(|(i, _)| (d.line_widths[i], d.lines[i])).collect::<Vec<_>>();
        let dashes = d.polys.iter().filter(|q| q.0.iter().all(|c| c.y == 100.0)).count();
        (at(100.0), at(150.0), dashes)
    };
    for screen in [true, false] {
        let (thick, plain, _) = drawn(&prj, &Opts { screen, ..Default::default() });
        assert!(thick.contains(&(0.7, Ink::Color([200, 0, 0]))), "{thick:?}");
        assert!(plain.contains(&(WIRE_W, Ink::Wire)), "{plain:?}");
    }
    let selected = Opts { selected: [1].into_iter().collect(), ..Default::default() };
    assert!(drawn(&prj, &selected).0.contains(&(0.7, Ink::Selected)));
    prj.pages[0].wires[0].color = "BK".into();
    let black = Ink::Color(crate::potentials::color_rgb("BK").unwrap());
    assert!(drawn(&prj, &Opts::default()).0.contains(&(0.7, black)), "the colour of the wire wins");
    prj.layers.last_mut().unwrap().line_type = graphics::LineType::Dashed;
    let (lines, _, dashes) = drawn(&prj, &Opts::default());
    assert!(lines.len() + dashes > 30, "100 mm in dashes of 1.5 mm: {} {dashes}", lines.len());
}

#[test]
fn only_web_links_are_exported() {
    let mut prj = Project::default();
    for (id, link) in [(1, "javascript:alert(1)"), (2, "file:///C:/Windows/System32/calc.exe"), (3, "mailto:anna@example.org")] {
        prj.pages[0].texts.push(TextItem { id, pos: p(100.0, 100.0 + id as f32 * 10.0), text: "x".into(), link: link.into(), ..Default::default() });
    }
    let an = Analysis::build(&prj);
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, 0, &Opts::default());
    let urls: Vec<&str> = d.urls.iter().map(|u| u.2.as_str()).collect();
    assert_eq!(urls, ["mailto:anna@example.org"]);
}

#[test]
fn interruption_texts_are_drawn_where_they_were_placed() {
    let mut prj = Project::default();
    let id = prj.new_id();
    prj.pages.push(Page::new(id, "2", "", PageKind::Schematic));
    for page in [0, 1] {
        let id = prj.new_id();
        prj.pages[page].symbols.push(SymbolInst { id, sym: "intr".into(), pos: p(100.0, 100.0), rot: 3, label: "L1_OUT".into(), ..Default::default() });
    }
    let s = &mut prj.pages[0].symbols[0];
    s.label_place = Some(TextPlace { offset: p(2.0, -5.0), anchor: Anchor::Center, angle: 0.0 });
    s.xref_place = Some(TextPlace { offset: p(6.0, 5.0), anchor: Anchor::Right, angle: 0.0 });
    let an = Analysis::build(&prj);
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, 0, &Opts::default());
    let names: Vec<_> = d.texts.iter().filter(|t| t.1 == "L1_OUT").collect();
    assert_eq!(names.len(), 1, "the name is drawn once, not also by the label field");
    assert_eq!((names[0].0, names[0].3), (p(102.0, 95.0), Anchor::Center));
    let xref = d.texts.iter().find(|t| t.1.starts_with('/')).expect("cross reference to page 2");
    assert_eq!((xref.0, xref.3), (p(106.0, 105.0), Anchor::Right));
}

#[test]
fn cable_cores_line_up_at_the_cable_definition_line_and_keep_their_offset() {
    let mut prj = Project::default();
    for (i, len) in [40.0, 60.0, 80.0, 100.0, 120.0].into_iter().enumerate() {
        let y = 100.0 + i as f32 * 8.0;
        prj.pages[0].wires.push(Wire { id: 1 + i as u64, a: p(100.0, y), b: p(100.0 + len, y), ..Default::default() });
    }
    prj.fix_next_id();
    crate::cabledef::add(&mut prj, 0, p(130.0, 95.0), p(130.0, 140.0), "");
    let names = ["L1", "L2", "L3", "N", "PE"];
    prj.cables[0].cores = names.join(" ");
    for (w, c) in prj.pages[0].wires.iter_mut().zip(names) {
        w.core = c.into();
    }
    let cores = |prj: &Project| {
        let an = Analysis::build(prj);
        let mut d = Rec::default();
        draw_page(&mut d, prj, &an.index, &an, 0, &Opts::default());
        ["L1", "L2", "L3", "N", "PE"].map(|c| d.texts.iter().find(|t| t.1 == c).map(|t| t.0).expect(c))
    };
    let at = cores(&prj);
    assert!(at.iter().all(|q| q.x < 130.), "cores clear of the definition line: {at:?}");
    assert!(at.iter().all(|q| (q.x - at[0].x).abs() < 1e-4), "unobstructed core texts share a column: {at:?}");
    let labels = core_labels(&prj, 0);
    let w = &prj.pages[0].wires[2];
    assert!(core_text_bounds(&labels, w, CoreText::Core).is_some_and(|r| r.contains(at[2])));
    assert!(core_text_bounds(&labels, w, CoreText::Cable).is_none(), "the cable tag is on the first wire only");
    assert!(core_text_bounds(&labels, &prj.pages[0].wires[0], CoreText::Cable).is_some_and(|r| r.max.x < 130.));

    prj.pages[0].wires[2].core_offset = Some(p(3.0, 1.5));
    let moved = cores(&prj);
    let legacy = wire_text_place(&prj.pages[0].wires[2], 0.375, true).0;
    assert_eq!(moved[2], legacy + p(3.0, 1.5), "existing manual offsets retain their legacy meaning");
    assert_eq!(moved[1], at[1], "the other cores stay");
    // The offset follows the cable definition line.
    prj.pages[0].cable_defs[0].a.x = 120.0;
    prj.pages[0].cable_defs[0].b.x = 120.0;
    assert_eq!(cores(&prj)[2], moved[2] + p(-10., 0.));
    prj.pages[0].cable_defs.clear();
    assert!((cores(&prj)[4].x - (100.0 + 0.3 * 120.0)).abs() < 1e-3, "without a cable definition line at 30 %");
}

#[test]
fn hatches_stay_in_their_rectangle() {
    for rising in [true, false] {
        let mut d = Rec::default();
        hatch(&mut d, R::from_points(p(10.0, 20.0), p(30.0, 25.0)), 2.5, rising);
        assert!(d.line_positions.len() >= 9, "{}", d.line_positions.len());
        for (a, b) in &d.line_positions {
            for q in [a, b] {
                assert!((9.99..=30.01).contains(&q.x) && (19.99..=25.01).contains(&q.y), "{q:?}");
            }
            // 45°: rising to the right goes up (y down).
            let slope = (b.y - a.y) / (b.x - a.x);
            assert!((slope - if rising { -1.0 } else { 1.0 }).abs() < 1e-4, "{slope}");
        }
    }
    let mut d = Rec::default();
    hatch(&mut d, R::from_points(p(0.0, 0.0), p(0.0, 5.0)), 2.5, true);
    assert!(d.line_positions.is_empty());
}

#[test]
fn restricted_areas_are_drawn_on_their_face() {
    let mut prj = Project::default();
    let mut part = crate::parts::Part { number: "ENC".into(), ..Default::default() };
    part.mounting_data.restricted = vec![crate::parts::RestrictedArea { kind: crate::parts::Restriction::Cutout, face: "door".into(), x: 0.0, y: 0.0, w: 20.0, h: 20.0 }];
    prj.parts.push(part);
    let count = |part: &str, face: Face| {
        let e = Enclosure { part: part.into(), ..Default::default() };
        let mut d = Rec::default();
        draw_enclosure(&mut d, &e, face, false, p(0.0, 0.0), 1.0, &BTreeSet::new(), &BTreeSet::new(), &prj);
        d.lines.iter().filter(|i| matches!(i, Ink::Frame)).count()
    };
    assert!(count("ENC", Face::Door) > count("", Face::Door) + 4, "outline and hatch");
    assert_eq!(count("ENC", Face::Plate), count("", Face::Plate));
}

#[test]
fn the_door_shows_its_hinges_on_the_hinge_side() {
    let prj = Project::default();
    let hinges = |hinge: panel::DoorHinge| {
        let e = Enclosure { width: 600.0, height: 800.0, door_hinge: hinge, ..Default::default() };
        let mut d = Rec::default();
        draw_enclosure(&mut d, &e, Face::Door, false, p(0.0, 0.0), 1.0, &BTreeSet::new(), &BTreeSet::new(), &prj);
        // The hinges: 6 mm wide on the door's edge.
        d.rects.iter().filter(|(a, b)| (b.x - a.x - 6.0).abs() < 1e-3).map(|(a, _)| a.x).collect::<Vec<f32>>()
    };
    assert_eq!(hinges(panel::DoorHinge::Left), [-3.0, -3.0]);
    assert_eq!(hinges(panel::DoorHinge::Right), [597.0, 597.0]);
}

#[test]
fn the_door_shows_its_crossings_with_their_names() {
    let prj = Project::default();
    let mut e = Enclosure { width: 600.0, height: 800.0, ..Default::default() };
    e.door_crossings.push(crate::model::routing3d::DoorCrossing { id: 5, name: "Signals".into(), y: 300.0, width: 60.0, ..Default::default() });
    let drawn = |e: &Enclosure, face: Face, inside: bool, selected: &[u64]| {
        let mut d = Rec::default();
        draw_enclosure(&mut d, e, face, inside, p(0.0, 0.0), 1.0, &selected.iter().copied().collect(), &BTreeSet::new(), &prj);
        d
    };
    for hinge in [panel::DoorHinge::Left, panel::DoorHinge::Right] {
        e.door_hinge = hinge;
        for inside in [false, true] {
            let d = drawn(&e, Face::Door, inside, &[]);
            let at = d.texts.iter().find(|t| t.1 == "Signals").map(|t| t.0).expect("its name");
            assert!((at.y - 300.0).abs() < 1.0 && (at.x < 60.0) == (hinge == panel::DoorHinge::Left), "{at:?}");
            // Its edges along the hinge.
            let edge = if hinge == panel::DoorHinge::Left { 0.0 } else { 600.0 };
            assert!(d.line_positions.iter().any(|(a, b)| a.x == edge && b.x == edge && (a.y - b.y).abs() == 60.0), "{hinge:?}");
        }
    }
    assert!(drawn(&e, Face::Door, false, &[5]).lines.contains(&Ink::Selected));
    assert!(drawn(&e, Face::Plate, false, &[]).texts.iter().all(|t| t.1 != "Signals"));
}

#[test]
fn curve_dash_phase_continues_over_short_segments() {
    let path: Vec<_> = (0..=16).map(|i| p(i as f32 * 0.25, 0.)).collect();
    let mut record = Rec::default();
    dashed_wire_path(&mut record, &path, WIRE_W, Ink::Wire);
    assert_eq!(record.polys.len(), 2);
    for ((points, _, _), start) in record.polys.iter().zip([0., 2.5]) {
        assert!(points.first().unwrap().same(p(start, 0.)));
        assert!(points.last().unwrap().same(p(start + 1.5, 0.)));
    }
}

#[test]
fn the_links_of_a_symbol_are_those_drawn_with_it_also_in_a_reference_field() {
    use crate::symbols::{BlockAlign,PropertyBlock};
    let mut prj = Project::default();
    let id = prj.new_id();
    prj.pages.push(Page::new(id, "2", "", PageKind::Schematic));
    for (page, id) in [(0, 7), (1, 8)] {
        prj.pages[page].symbols.push(SymbolInst {id,sym:"intr".into(),pos:p(100.,100.),label:"L1_OUT".into(),..Default::default()});
    }
    let idx = Index::build(&prj);
    let s = &prj.pages[0].symbols[0];
    let mut def = (*prj.symbol("intr").unwrap()).clone();
    let plain = symbol_links(&prj,&idx,0,&def,s);
    assert_eq!(plain.iter().map(|l|l.1).collect::<Vec<_>>(),[1]);
    let xref = interruption_text_bounds(&prj,&idx,0,&def,s).into_iter().find(|t|t.0==IntrText::Xref).unwrap().1;
    assert!(plain[0].0.contains(xref.center()));
    def.prims.push(Prim::PropertyBlock(PropertyBlock {rows:vec![BlockRow::Property(references::PROPERTY.into())],
        pos:p(0.,8.),step:p(0.,3.),size:2.,anchor:Anchor::Left,angle:0.,align:BlockAlign::Start,color:None}));
    let field = symbol_links(&prj,&idx,0,&def,s);
    assert_eq!(field.iter().map(|l|l.1).collect::<Vec<_>>(),[1],"the reference field links instead");
    assert!(!field[0].0.contains(xref.center()));
}

#[test]
fn turned_interruption_texts_are_drawn_upright_with_an_upright_link() {
    let mut prj = Project::default();
    let id = prj.new_id();
    prj.pages.push(Page::new(id, "2", "", PageKind::Schematic));
    for page in [0, 1] {
        let id = prj.new_id();
        prj.pages[page].symbols.push(SymbolInst { id, sym: "intr".into(), pos: p(100.0, 100.0), rot: 0, label: "L1_OUT".into(), text_along: page == 0, ..Default::default() });
    }
    let an = Analysis::build(&prj);
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, 0, &Opts::default());
    let name = d.styled.iter().find(|t| t.1 == "L1_OUT").expect("the name is turned");
    assert_eq!(name.2.angle, 90.0);
    let xref = d.styled.iter().find(|t| t.1.starts_with('/')).expect("the cross reference is turned");
    assert_eq!(xref.2.angle, 90.0);
    let link = d.page_links.iter().find(|l| l.2 == 1).expect("link to page 2");
    assert!(link.1.y - link.0.y > link.1.x - link.0.x, "the link area stands upright too");
    // The second page keeps its horizontal texts.
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, 1, &Opts::default());
    assert!(d.styled.iter().all(|t| t.1 != "L1_OUT"));
}

#[test]
fn report_pages_without_their_report_say_so() {
    let mut prj = crate::sample::demo_project();
    let at = prj.pages.len();
    crate::ops::add_page(&mut prj, PageKind::Report(ReportId::new("plugin_contents")), at);
    let an = Analysis::build(&prj);
    let svg = crate::svg::page_svg_with(&prj, &an, at);
    assert!(svg.contains("Report plugin_contents is not available: the plugin that provides it is not loaded"));
    // A frozen table stands in for the report.
    prj.pages[at].report = Some(crate::report_blocks::ReportPart { frozen: Some(crate::report_blocks::PageTable { title: "Frozen contents".into(), headers: vec!["Page".into()], ..Default::default() }), ..Default::default() });
    let svg = crate::svg::page_svg_with(&prj, &an, at);
    assert!(svg.contains("Frozen contents") && !svg.contains("is not available"));
}

/// Three wires leaving (100, 60) left, right and down, with a T-junction whose
/// source is the stem (down), first target left and second target right.
fn tee_page(dot: bool) -> Project {
    let mut prj = Project::default();
    let page = &mut prj.pages[0];
    for (id, b) in [(1, p(60., 60.)), (2, p(140., 60.)), (3, p(100., 86.))] {
        page.wires.push(Wire { id, a: p(100., 60.), b, ..Default::default() });
    }
    page.junctions.push(Junction { id: 4, pos: p(100., 60.), dir: TeeDir::Down, variant: 3, dot, ..Default::default() });
    prj
}

/// The lines of the first page with their ink, `selected` items selected.
fn drawn(prj: &Project, selected: &[u64]) -> Vec<(P, P, Ink)> {
    let an = Analysis::build(prj);
    let mut draw = Rec::default();
    let opts = Opts { selected: selected.iter().copied().collect(), ..Default::default() };
    draw_page(&mut draw, prj, &an.index, &an, 0, &opts);
    draw.line_positions.into_iter().zip(draw.lines).map(|((a, b), ink)| (a, b, ink)).collect()
}

/// The inks of the lines from `a` to `b` (either way round).
fn inks(lines: &[(P, P, Ink)], a: P, b: P) -> Vec<Ink> {
    lines.iter().filter(|(x, y, _)| (x.same(a) && y.same(b)) || (x.same(b) && y.same(a))).map(|l| l.2).collect()
}

#[test]
fn the_wire_to_the_second_target_of_a_t_junction_bends_into_its_diagonal() {
    let lines = drawn(&tee_page(false), &[]);
    // The branch leaves the stem at an angle, drawn once: by the wire.
    assert_eq!(inks(&lines, p(100., 62.), p(102., 60.)), vec![Ink::Wire]);
    assert_eq!(inks(&lines, p(102., 60.), p(140., 60.)), vec![Ink::Wire]);
    assert!(inks(&lines, p(100., 60.), p(140., 60.)).is_empty());
    // The first target lies straight on.
    assert_eq!(inks(&lines, p(100., 60.), p(60., 60.)), vec![Ink::Wire]);
    assert_eq!(inks(&lines, p(100., 60.), p(100., 86.)), vec![Ink::Wire]);
}

#[test]
fn the_diagonal_takes_the_selection_of_its_wire_and_of_its_junction() {
    // The selected wire draws its diagonal selected, the junction adds none.
    let lines = drawn(&tee_page(false), &[2]);
    assert_eq!(inks(&lines, p(100., 62.), p(102., 60.)), vec![Ink::Selected]);
    assert_eq!(inks(&lines, p(102., 60.), p(140., 60.)), vec![Ink::Selected]);
    // A selected junction draws its diagonal on top of the wire's.
    let lines = drawn(&tee_page(false), &[4]);
    assert_eq!(inks(&lines, p(100., 62.), p(102., 60.)), vec![Ink::Wire, Ink::Selected]);
}

#[test]
fn the_diagonal_takes_the_colour_of_its_wire() {
    let mut prj = tee_page(false);
    prj.wire_colors = true;
    prj.pages[0].wires[1].color = "GNYE".into();
    let an = Analysis::build(&prj);
    let colors = crate::potentials::wire_colors(&prj, &an.netlist, &an.open, None);
    let parts = crate::potentials::color_parts(&colors[&2]);
    assert_eq!(parts.len(), 2);
    // Both colours of the green-yellow wire, the second dashed over the first.
    let lines = drawn(&prj, &[]);
    assert_eq!(inks(&lines, p(100., 62.), p(102., 60.)), parts.iter().map(|c| Ink::Color(*c)).collect::<Vec<_>>());
}

#[test]
fn a_page_after_the_first_shows_the_colours_of_its_wires() {
    let mut prj = Project { wire_colors: true, ..Default::default() };
    let mut page = Page::new(2, "2", "", PageKind::Schematic);
    page.wires.push(Wire { id: 1, a: p(60., 60.), b: p(140., 60.), color: "RD".into(), ..Default::default() });
    prj.pages.push(page);
    let an = Analysis::build(&prj);
    let mut draw = Rec::default();
    draw_page(&mut draw, &prj, &an.index, &an, 1, &Opts::default());
    assert!(draw.lines.contains(&Ink::Color(crate::potentials::color_parts("RD")[0])));
}

#[test]
fn a_t_junction_drawn_as_a_dot_keeps_its_wires_straight() {
    let lines = drawn(&tee_page(true), &[]);
    assert_eq!(inks(&lines, p(100., 60.), p(140., 60.)), vec![Ink::Wire]);
    assert!(inks(&lines, p(100., 62.), p(102., 60.)).is_empty());
}

#[test]
fn a_wire_running_through_a_t_junction_bends_into_its_diagonal_too() {
    let mut prj = tee_page(false);
    let page = &mut prj.pages[0];
    page.wires.retain(|w| w.id == 3);
    page.wires.push(Wire { id: 5, a: p(60., 60.), b: p(140., 60.), ..Default::default() });
    let lines = drawn(&prj, &[]);
    assert_eq!(inks(&lines, p(60., 60.), p(100., 60.)), vec![Ink::Wire]);
    assert_eq!(inks(&lines, p(100., 62.), p(102., 60.)), vec![Ink::Wire]);
    assert_eq!(inks(&lines, p(102., 60.), p(140., 60.)), vec![Ink::Wire]);
}

#[test]
fn a_short_wire_between_two_t_junctions_bends_at_both_ends() {
    // Two T-junctions on neighbouring grid points whose second targets face each
    // other across a 4 mm wire, drawn either way round.
    for (a, b) in [(p(100., 60.), p(104., 60.)), (p(104., 60.), p(100., 60.))] {
        let mut prj = Project::default();
        let page = &mut prj.pages[0];
        for (id, (s, e)) in [(p(60., 60.), p(100., 60.)), (a, b), (p(104., 60.), p(140., 60.)), (p(100., 60.), p(100., 86.)), (p(104., 60.), p(104., 86.))].into_iter().enumerate() {
            page.wires.push(Wire { id: id as u64 + 1, a: s, b: e, ..Default::default() });
        }
        page.junctions.push(Junction { id: 10, pos: p(100., 60.), dir: TeeDir::Down, variant: 3, ..Default::default() });
        page.junctions.push(Junction { id: 11, pos: p(104., 60.), dir: TeeDir::Down, variant: 4, ..Default::default() });
        let lines = drawn(&prj, &[]);
        // Two diagonals that meet in the middle of the wire, each drawn once.
        assert_eq!(inks(&lines, p(100., 62.), p(102., 60.)), vec![Ink::Wire]);
        assert_eq!(inks(&lines, p(104., 62.), p(102., 60.)), vec![Ink::Wire]);
        assert!(inks(&lines, p(100., 60.), p(104., 60.)).is_empty());
    }
}

#[test]
fn a_wire_too_short_to_bend_leaves_the_diagonal_to_the_junction_in_its_ink() {
    let mut prj = tee_page(false);
    prj.pages[0].wires[1].b = p(101., 60.);
    let lines = drawn(&prj, &[2]);
    assert_eq!(inks(&lines, p(100., 60.), p(101., 60.)), vec![Ink::Selected]);
    assert_eq!(inks(&lines, p(100., 62.), p(102., 60.)), vec![Ink::Selected]);
}

#[test]
fn crossings_and_bridges_keep_their_wires_straight() {
    for kind in [JunctionKind::Crossing, JunctionKind::Bridge] {
        let mut prj = Project::default();
        let page = &mut prj.pages[0];
        for (id, b) in [(1, p(60., 60.)), (2, p(140., 60.)), (3, p(100., 20.)), (4, p(100., 100.))] {
            page.wires.push(Wire { id, a: p(100., 60.), b, ..Default::default() });
        }
        page.junctions.push(Junction { id: 5, ..Junction::new(kind, p(100., 60.)) });
        let lines = drawn(&prj, &[]);
        for b in [p(60., 60.), p(140., 60.), p(100., 20.), p(100., 100.)] {
            assert_eq!(inks(&lines, p(100., 60.), b), vec![Ink::Wire], "{kind:?} to {b:?}");
        }
    }
}

#[test]
fn the_arms_of_a_preview_start_where_the_wires_do() {
    let j = Junction { pos: p(0., 0.), dir: TeeDir::Down, variant: 3, ..Default::default() };
    let arms = junction_arms(&j, 8.);
    assert!(arms.iter().any(|(a, b)| a.same(p(2., 0.)) && b.same(p(8., 0.))));
    assert!(arms.iter().any(|(a, b)| a.same(p(0., 0.)) && b.same(p(-8., 0.))));
    assert!(arms.iter().any(|(a, b)| a.same(p(0., 0.)) && b.same(p(0., 8.))));
    // Corners, crossings and dots keep all arms at the point.
    for j in [Junction { dot: true, ..j.clone() }, Junction::new(JunctionKind::Crossing, p(0., 0.)), Junction::new(JunctionKind::Corner, p(0., 0.))] {
        assert!(junction_arms(&j, 8.).iter().all(|(a, _)| a.same(p(0., 0.))));
    }
}
/// Row labels on both sides and column labels at the top and the bottom.
#[test]
fn frame_strips_can_repeat_on_the_right_and_at_the_bottom() {
    let project = Project::default();
    let labels = |r: &Rec, text: &str| r.texts.iter().filter(|t| t.1 == text).map(|t| t.0).collect::<Vec<_>>();
    let plain = crate::frame::PlotFrame::default();
    let mut d = Rec::default();
    draw_plot_frame(&mut d, &project, 0, &plain);
    assert_eq!(labels(&d, "B").len(), 1);
    let all = crate::frame::PlotFrame { right_strip: true, bottom_strip: true, ..Default::default() };
    let (b, a) = (all.border(), all.area());
    let mut d = Rec::default();
    draw_plot_frame(&mut d, &project, 0, &all);
    let rows = labels(&d, "B");
    assert_eq!(rows.len(), 2);
    assert!((rows[0].x - (b.min.x + a.min.x) / 2.0).abs() < 1e-3 && (rows[1].x - (a.max.x + b.max.x) / 2.0).abs() < 1e-3);
    let columns = labels(&d, "10");
    assert_eq!(columns.len(), 2);
    assert!((columns[1].y - (a.max.y + all.title_origin().y) / 2.0).abs() < 1e-3);
    assert!(columns[1].x < b.max.x - all.strip);
    // The strips are closed by lines along the area.
    assert!(d.line_positions.contains(&(p(a.max.x, b.min.y), p(a.max.x, all.title_origin().y))));
    assert!(d.line_positions.contains(&(p(b.min.x, a.max.y), p(b.max.x, a.max.y))));
}

#[test]
fn a_wide_row_strip_leaves_the_column_strip_as_it_is() {
    let project = Project::default();
    let one = crate::frame::PlotFrame { strip: 4.0, right_strip: true, ..Default::default() };
    let own = crate::frame::PlotFrame { row_strip: Some(12.0), ..one.clone() };
    let drawn = |f: &crate::frame::PlotFrame, text: &str| {
        let mut d = Rec::default();
        draw_plot_frame(&mut d, &project, 0, f);
        d.texts.into_iter().filter(|t| t.1 == text).map(|t| (t.0, t.2)).collect::<Vec<_>>()
    };
    assert_eq!(drawn(&one, "B").iter().map(|t| t.0.x).collect::<Vec<_>>(), [12.0, 408.0]);
    assert_eq!(drawn(&own, "B").iter().map(|t| t.0.x).collect::<Vec<_>>(), [16.0, 404.0]);
    // Each strip has the letters its own size has room for.
    assert_eq!((drawn(&one, "B")[0].1, drawn(&own, "B")[0].1), (2.0, 2.5));
    let (one, own) = (drawn(&one, "3")[0], drawn(&own, "3")[0]);
    assert_eq!((one.0.y, one.1), (own.0.y, own.1));
}

#[test]
fn report_cells_wrap_at_words() {
    assert_eq!(wrap_cell("Socket outlet: -XD1, -XD2", 14, 3), ["Socket outlet:", "-XD1, -XD2"]);
    assert_eq!(wrap_cell("short", 14, 3), ["short"]);
    assert_eq!(wrap_cell("", 14, 3), [""]);
    // A word longer than the line without syllables is cut, the last line ends with an ellipsis.
    assert_eq!(wrap_cell("0123456789", 4, 2), ["0123", "456…"]);
    assert_eq!(wrap_cell("a b c d e f", 3, 2), ["a b", "c …"]);
}

/// Review R13 (N16): a word too long for its cell breaks between syllables with a hyphen,
/// by the rules of the language the report is written in.
#[test]
fn report_cells_break_long_words_between_syllables() {
    use openecraft_i18n::{with_lang, Lang};
    let de = with_lang(Lang::De, || wrap_cell("Fehlerstromschutzschalter 2-polig", 12, 4));
    assert_eq!(de, ["Fehlerstrom-", "schutzschal-", "ter 2-polig"]);
    let de = with_lang(Lang::De, || wrap_cell("Typ Fehlerstromschutzschalter", 12, 4));
    assert_eq!(de, ["Typ Fehler-", "stromschutz-", "schalter"]);
    let es = with_lang(Lang::Es, || wrap_cell("Interruptor diferencial", 10, 4));
    assert_eq!(es, ["Interrup-", "tor dife-", "rencial"]);
    // Russian has no rules here: cut as before.
    let ru = with_lang(Lang::Ru, || wrap_cell("Выключатель", 4, 3));
    assert_eq!(ru, ["Выкл", "ючат", "ель"]);
    // A full line before a long word: the word starts on the next line (no room left).
    let full = with_lang(Lang::De, || wrap_cell("Typ1 Fehlerstromschutzschalter", 4, 9));
    assert_eq!(full[0], "Typ1");
    assert!(full.iter().all(|l| l.chars().count() <= 4), "{full:?}");
}

/// The tree of a report page: a line from every row to its parent, no symbols before the
/// tags (they start right after the line).
#[test]
fn report_trees_are_drawn_with_lines_only() {
    let mut d = Rec::default();
    // -Q1 with -F1 and -F2 below, -F2 with -K1 below; -Q2 alone.
    let depth = [0u8, 1, 1, 2, 0];
    let tops: Vec<(f32, f32)> = (0..5).map(|i| (10.0 + 5.0 * i as f32, 5.0)).collect();
    draw_tree(&mut d, &depth, &tops, 0.0, 3.2, 10.0);
    assert!(d.polys.is_empty() && d.rects.is_empty(), "no folder or sheet symbols");
    assert!(!d.line_positions.is_empty());
    // No line reaches below the last row of a branch: nothing below -Q2's row is drawn
    // at the first level, and -K1's level ends at its row.
    let level1 = 0.96;
    assert!(d.line_positions.iter().filter(|(a, b)| (a.x - level1).abs() < 0.01 && (b.x - level1).abs() < 0.01).all(|(a, b)| a.y.max(b.y) <= 30.0 + 2.5 + 0.01), "{:?}", d.line_positions);
    // The horizontal line of -K1 (depth 2) ends where its text begins.
    assert!(d.line_positions.iter().any(|(a, b)| (a.y - 27.5).abs() < 0.01 && (b.y - 27.5).abs() < 0.01 && (b.x - 6.7).abs() < 0.01), "{:?}", d.line_positions);
}

/// A header too long for its column is wrapped instead of running over the next one.
#[test]
fn report_headers_wrap_in_narrow_columns() {
    let t = crate::report_blocks::PageTable { headers: vec!["Conductor kind of the terminal".into(), "B".into()], widths: vec![0.6, 10.0], rows: vec![vec!["N".into(), "x".into()]], per_page: 10, ..Default::default() };
    let prj = crate::sample::demo_project();
    let frame = crate::frame::of_page(&prj, 0);
    let mut d = Rec::default();
    draw_report(&mut d, &t, &frame);
    let texts: Vec<&str> = d.texts.iter().map(|t| t.1.as_str()).collect();
    assert!(!texts.contains(&"Conductor kind of the terminal"), "{texts:?}");
    assert!(texts.iter().any(|t| t.starts_with("Conductor")), "{texts:?}");
}

/// A terminal on a level of its block shows its designation; the level stands beside it.
#[test]
fn terminals_on_levels_show_their_designation() {
    assert_eq!(report_graphics::designation("3@2"), "3");
    assert_eq!(report_graphics::designation("PE"), "PE");
}

/// The levels of one terminal (3, 3@2, 3@3) are drawn as one block: one frame around
/// them with the designation once; a terminal without levels has a frame of its own.
#[test]
fn levels_of_a_terminal_are_one_block() {
    use crate::model::ReportKind;
    let row = |label: &str, level: &str, conductor: &str| {
        let mut r = vec!["-X1".to_string(), label.into(), level.into(), String::new(), "-F1:2".into(), String::new(), String::new(), String::new(), String::new(), String::new(), conductor.into()];
        r.resize(13, String::new());
        r
    };
    let rows = vec![row("3", "1", "L1"), row("3@2", "2", "N"), row("3@3", "3", "PE"), row("4", "", "L2")];
    let t = crate::report_blocks::PageTable { targets: vec![Some((0, 1)); 4], rows, per_page: 30, graphic: true, ..Default::default() };
    let prj = crate::sample::demo_project();
    let frame = crate::frame::of_page(&prj, 0);
    let mut d = Rec::default();
    report_graphics::draw(&mut d, ReportKind::TerminalDiagram.into(), &t, &frame);
    let boxes: Vec<&(P, P)> = d.rects.iter().filter(|(a, b)| ((b.x - a.x).abs() - 18.0).abs() < 0.1).collect();
    assert_eq!(boxes.len(), 2, "one block of three levels and one terminal: {boxes:?}");
    let texts: Vec<&str> = d.texts.iter().map(|t| t.1.as_str()).collect();
    assert_eq!(texts.iter().filter(|t| **t == "3").count(), 2, "the designation once, beside the level 3: {texts:?}");
    assert!(texts.contains(&"PE") && texts.contains(&"N"), "{texts:?}");
}

/// Rows of a terminal diagram page for the graphic: (designation, jumper, kind, conductor).
fn terminal_rows(rows: &[(&str, &str, &str, &str)]) -> crate::report_blocks::PageTable {
    let rows: Vec<Vec<String>> = rows
        .iter()
        .map(|(label, jumper, kind, conductor)| {
            let mut r = vec!["-X1".to_string(), (*label).into(), String::new(), (*jumper).into(), "-F1:2".into(), String::new(), String::new(), String::new(), String::new(), (*kind).into(), (*conductor).into()];
            r.resize(13, String::new());
            r
        })
        .collect();
    crate::report_blocks::PageTable { targets: vec![Some((0, 1)); rows.len()], rows, per_page: 30, graphic: true, ..Default::default() }
}

/// Jumpers one after the other share a track; only overlapping ones lie side by side.
#[test]
fn jumpers_one_after_the_other_share_a_track() {
    let plug = crate::model::JumperKind::PlugIn.title();
    let t = terminal_rows(&[("1", "1", plug, "N"), ("2", "1", plug, "N"), ("3", "2", plug, "N"), ("4", "2", plug, "N"), ("5", "3", plug, "L1"), ("6", "", "", ""), ("7", "3", plug, "L1")]);
    let tracks = report_graphics::jumper_tracks(&t);
    assert_eq!((tracks["-X1/1"], tracks["-X1/2"]), (0, 0), "one after the other: {tracks:?}");
    let t = terminal_rows(&[("1", "1", plug, "N"), ("2", "2", plug, "N"), ("3", "1", plug, "N"), ("4", "2", plug, "N")]);
    let tracks = report_graphics::jumper_tracks(&t);
    assert_ne!(tracks["-X1/1"], tracks["-X1/2"], "overlapping: {tracks:?}");
}

/// In colours a jumper takes the colour of its conductor (an N jumper blue); black else.
#[test]
fn jumpers_take_the_colour_of_their_conductor() {
    use crate::model::ReportKind;
    let plug = crate::model::JumperKind::PlugIn.title();
    let mut t = terminal_rows(&[("1", "1", plug, "N"), ("2", "1", plug, "N")]);
    let prj = crate::sample::demo_project();
    let frame = crate::frame::of_page(&prj, 0);
    let vertical_blue = |d: &Rec| d.lines.iter().zip(&d.line_positions).any(|(ink, (a, b))| *ink == Ink::Color([30, 100, 200]) && (a.x - b.x).abs() < 0.01 && (a.y - b.y).abs() > 3.0);
    let mut d = Rec::default();
    report_graphics::draw(&mut d, ReportKind::TerminalDiagram.into(), &t, &frame);
    assert!(!vertical_blue(&d));
    t.colors = true;
    let mut d = Rec::default();
    report_graphics::draw(&mut d, ReportKind::TerminalDiagram.into(), &t, &frame);
    assert!(vertical_blue(&d), "the N jumper blue");
}

#[test]
fn a_pe_jumper_is_green_yellow_in_colours() {
    use crate::model::ReportKind;
    let bus = crate::model::JumperKind::Busbar.title();
    let mut t = terminal_rows(&[("1", "1", bus, "PE"), ("2", "1", bus, "PE")]);
    let prj = crate::sample::demo_project();
    let frame = crate::frame::of_page(&prj, 0);
    let vertical = |d: &Rec, ink: Ink| d.lines.iter().zip(&d.line_positions).any(|(i, (a, b))| *i == ink && (a.x - b.x).abs() < 0.01 && (a.y - b.y).abs() > 3.0);
    let (green, yellow) = (Ink::Color([0, 140, 60]), Ink::Color([230, 200, 0]));
    let mut d = Rec::default();
    report_graphics::draw(&mut d, ReportKind::TerminalDiagram.into(), &t, &frame);
    assert!(!vertical(&d, yellow), "black and white without yellow");
    t.colors = true;
    let mut d = Rec::default();
    report_graphics::draw(&mut d, ReportKind::TerminalDiagram.into(), &t, &frame);
    assert!(vertical(&d, green) && vertical(&d, yellow), "the PE jumper green with yellow dashes");
}

/// Long designations at the internal side end before the function text (capitals are
/// wider than the mean character).
#[test]
fn internal_targets_end_before_the_function_text() {
    use crate::model::ReportKind;
    let mut t = terminal_rows(&[("1", "", "", "N")]);
    t.rows[0][5] = (1..=12).map(|k| format!("=HV+HWR-X1:{k}@2")).collect::<Vec<_>>().join(", ");
    t.rows[0][8] = "N-Schiene".into();
    let prj = crate::sample::demo_project();
    let frame = crate::frame::of_page(&prj, 0);
    let mut d = Rec::default();
    report_graphics::draw(&mut d, ReportKind::TerminalDiagram.into(), &t, &frame);
    let int = d.texts.iter().find(|x| x.1.starts_with("=HV+HWR-X1:1@2")).expect("internal targets");
    let ft = d.texts.iter().find(|x| x.1 == "N-Schiene").expect("function text");
    // Width of capitals and signs: about 0.75 of the size each.
    let end = int.0.x + int.1.chars().count() as f32 * int.2 * 0.75;
    assert!(end < ft.0.x, "internal text up to {end} runs into the function text at {}", ft.0.x);
}

/// A jumper plugged only into its first and last terminal shows where it is plugged: a
/// dot wider than the bar there, none at the terminals it passes (user review R12).
#[test]
fn a_jumper_shows_the_terminals_it_is_plugged_into() {
    use crate::model::ReportKind;
    let bus = crate::model::JumperKind::Busbar.title();
    // Busbar 2 on N1 and N4, busbar 1 on N2 – N3 between them.
    let t = terminal_rows(&[("N1", "2", bus, "N"), ("N2", "1", bus, "N"), ("N3", "1", bus, "N"), ("N4", "2", bus, "N")]);
    let prj = crate::sample::demo_project();
    let frame = crate::frame::of_page(&prj, 0);
    let mut d = Rec::default();
    report_graphics::draw(&mut d, ReportKind::TerminalDiagram.into(), &t, &frame);
    let tracks = report_graphics::jumper_tracks(&t);
    assert_ne!(tracks["-X1/1"], tracks["-X1/2"]);
    let big: Vec<&(P, f32)> = d.circles.iter().filter(|(_, r)| *r > crate::render::SYMBOL_W * 3.0).collect();
    let xs: std::collections::BTreeSet<i32> = big.iter().map(|(c, _)| (c.x * 10.0) as i32).collect();
    assert_eq!(xs.len(), 2, "two tracks: {big:?}");
    let outer = *xs.iter().find(|&&x| big.iter().filter(|(c, _)| (c.x * 10.0) as i32 == x).count() == 2).expect("busbar 2 plugged twice");
    assert_eq!(big.iter().filter(|(c, _)| (c.x * 10.0) as i32 == outer).count(), 2, "no dot where busbar 2 passes N2 and N3");
}

/// The number of a jumper stands inside the box beside its first dot, away from the frame
/// (review R13), and the page can leave the numbers out; the first jumper keeps room from
/// the left edge of the boxes.
#[test]
fn jumper_numbers_stand_inside_the_box_and_can_be_hidden() {
    use crate::model::ReportKind;
    let plug = crate::model::JumperKind::PlugIn.title();
    let mut t = terminal_rows(&[("1", "7", plug, "N"), ("2", "7", plug, "N")]);
    t.jumper_numbers = true;
    let prj = crate::sample::demo_project();
    let frame = crate::frame::of_page(&prj, 0);
    let mut d = Rec::default();
    report_graphics::draw(&mut d, ReportKind::TerminalDiagram.into(), &t, &frame);
    let boxes: Vec<(P, P)> = d.rects.iter().filter(|(a, b)| ((b.x - a.x).abs() - 18.0).abs() < 0.1).map(|(a, b)| (p(a.x.min(b.x), a.y.min(b.y)), p(a.x.max(b.x), a.y.max(b.y)))).collect();
    let first = boxes.iter().min_by(|a, b| a.0.y.total_cmp(&b.0.y)).copied().unwrap();
    let number = d.texts.iter().find(|t| t.1 == "7").expect("the number");
    assert!(number.0.y > first.0.y + 1.5 && number.0.y < first.1.y - 0.5, "inside the box, not on its frame: {:?} {first:?}", number.0);
    let bar = d.lines.iter().zip(&d.line_positions).filter(|(ink, (a, b))| **ink == Ink::Line && (a.x - b.x).abs() < 0.01 && (a.y - b.y).abs() > 3.0).map(|(_, (a, _))| a.x).next().unwrap();
    assert!(bar - first.0.x >= 3.0, "room left of the first jumper: {bar} {first:?}");
    t.jumper_numbers = false;
    let mut d = Rec::default();
    report_graphics::draw(&mut d, ReportKind::TerminalDiagram.into(), &t, &frame);
    assert!(!d.texts.iter().any(|t| t.1 == "7"), "numbers hidden");
}

/// Review R13 (N14): only the device's cell of a row is a link, in the colour of cross references.
#[test]
fn only_the_device_cell_of_a_report_row_is_a_link() {
    let mut t = crate::report_blocks::PageTable { headers: vec!["Device".into(), "Text".into()], widths: vec![20.0, 40.0], rows: vec![vec!["-F1".into(), "Light".into()]], targets: vec![Some((3, 0))], per_page: 10, ..Default::default() };
    let prj = crate::sample::demo_project();
    let frame = crate::frame::of_page(&prj, 0);
    let ink = |d: &Rec, s: &str| d.inks[d.texts.iter().position(|t| t.1 == s).unwrap()];
    let mut d = Rec::default();
    draw_report(&mut d, &t, &frame);
    let whole = d.page_links[0];
    assert_eq!((ink(&d, "-F1"), ink(&d, "Light")), (Ink::Text, Ink::Text));
    t.link_column = Some(0);
    let mut d = Rec::default();
    draw_report(&mut d, &t, &frame);
    let (a, b, page) = d.page_links[0];
    assert_eq!(page, 3);
    assert!((b.x - a.x) < (whole.1.x - whole.0.x) / 2.0, "only the cell: {a:?} {b:?} {whole:?}");
    assert_eq!((ink(&d, "-F1"), ink(&d, "Light")), (Ink::CrossRef, Ink::Text));
}

#[test]
fn the_parts_of_a_report_cell_have_their_own_links_and_looks() {
    use crate::format_lang::{Link, Look, Rich, Run};
    let run = |text: &str, look: Look, element: &str| Run { text: text.into(), look, link: (!element.is_empty()).then(|| Link::Element(element.into())), tab: None };
    let rich = Rich {
        runs: vec![
            run("first", Look::default(), "function:7"),
            run(" and ", Look::default(), ""),
            run("second", Look { bold: Some(true), color: Some([192, 0, 0]), bigger: 0.4, ..Look::default() }, "function:9"),
        ],
    };
    let targets = vec![("function:7".to_string(), (3, 7)), ("function:9".to_string(), (5, 9))];
    let mut t = crate::report_blocks::PageTable {
        headers: vec!["Device".into(), "Text".into()],
        widths: vec![20.0, 80.0],
        rows: vec![vec!["-F1".into(), rich.text()]],
        targets: vec![Some((1, 0))],
        parts: vec![vec![crate::table::CellParts { column: 1, rich, targets }]],
        per_page: 10,
        ..Default::default()
    };
    let prj = crate::sample::demo_project();
    let frame = crate::frame::of_page(&prj, 0);
    let mut d = Rec::default();
    draw_report(&mut d, &t, &frame);
    // The cell leads to both places, the row to none of its own.
    assert_eq!(d.page_links.iter().map(|l| l.2).collect::<Vec<_>>(), [3, 5]);
    assert_eq!(d.link_symbols, [7, 9]);
    assert!(d.page_links[0].1.x < d.page_links[1].0.x, "beside each other");
    let style = |s: &str| d.styled.iter().find(|(_, t, _)| t == s).map(|x| x.2).unwrap();
    assert!(style("second").bold && !style("first").bold);
    assert!((style("second").size - style("first").size - 0.4).abs() < 1e-3);
    // Wrapped, every piece keeps its link.
    t.widths = vec![95.0, 5.0];
    let mut d = Rec::default();
    draw_report(&mut d, &t, &frame);
    assert!(d.page_links.iter().any(|l| l.2 == 3) && d.page_links.iter().any(|l| l.2 == 5));
    assert!(d.page_links.last().unwrap().0.y > d.page_links[0].0.y, "on another line");
    // A cell that shows another text (a kept or changed one) is plain, and the row leads on.
    t.rows[0][1] = "other".into();
    let mut d = Rec::default();
    draw_report(&mut d, &t, &frame);
    assert_eq!(d.page_links.iter().map(|l| l.2).collect::<Vec<_>>(), [1]);
}

/// Review R13 (N15): the devices a terminal is wired to link to their page and stand in blue.
#[test]
fn terminal_targets_link_to_their_devices() {
    use crate::model::ReportKind;
    let mut t = terminal_rows(&[("1", "", "", "N")]);
    t.tag_pages.insert("-F1".into(), 4);
    let prj = crate::sample::demo_project();
    let frame = crate::frame::of_page(&prj, 0);
    let mut d = Rec::default();
    report_graphics::draw(&mut d, ReportKind::TerminalDiagram.into(), &t, &frame);
    let i = d.texts.iter().position(|t| t.1 == "-F1:2").expect("the target");
    assert_eq!(d.inks[i], Ink::CrossRef);
    let pos = d.texts[i].0;
    assert!(d.page_links.iter().any(|(a, b, pg)| *pg == 4 && a.x < pos.x && b.x >= pos.x - 0.5 && a.y < pos.y && b.y > pos.y), "{:?} {pos:?}", d.page_links);
}

/// Two strips, cables, plugs or PLC cards of the same name in two cabinets stay apart when the page
/// shows their tags without the cabinet, and the targets link by their full tags.
#[test]
fn shortened_tags_do_not_join_the_devices_of_a_graphic() {
    use crate::model::ReportKind;
    let prj = crate::sample::demo_project();
    let frame = crate::frame::of_page(&prj, 0);
    let row = |cells: &[&str]| cells.iter().map(|c| c.to_string()).chain(std::iter::repeat_n(String::new(), 13 - cells.len())).collect::<Vec<_>>();
    for (kind, tag) in [(ReportKind::TerminalDiagram, "-X1"), (ReportKind::CableDiagram, "-X1"), (ReportKind::PlugDiagram, "-X1"), (ReportKind::PlcAssignment, "-X1")] {
        let full = vec![row(&["+A-X1", "1", "", "1", "+A-F1:2"]), row(&["+B-X1", "1", "", "1", "+B-F1:2"])];
        let rows = vec![row(&["-X1", "1", "", "1", "-F1:2"]), row(&["-X1", "1", "", "1", "-F1:2"])];
        let tag_pages = [("+A-F1".to_string(), 4), ("+B-F1".to_string(), 5), ("-F1".to_string(), 6)].into_iter().collect();
        let t = crate::report_blocks::PageTable { targets: vec![Some((0, 1)); 2], rows, full_rows: full, tag_pages, per_page: 30, graphic: true, ..Default::default() };
        let mut d = Rec::default();
        report_graphics::draw(&mut d, kind.into(), &t, &frame);
        assert_eq!(d.texts.iter().filter(|t| t.1 == tag).count(), 2, "{kind:?}: {:?}", d.texts);
        assert!(!d.texts.iter().any(|t| t.1.contains('+')), "{kind:?}: {:?}", d.texts);
        if kind == ReportKind::TerminalDiagram {
            assert_eq!(report_graphics::jumper_tracks(&t).len(), 2, "a jumper of each strip");
            assert_eq!(d.page_links.iter().map(|l| l.2).filter(|p| *p > 0).collect::<Vec<_>>(), [4, 5]);
        }
    }
}

/// The graphic reads the jumper kind and the mounting rail from codes, so that a page
/// output into another project (its rows kept as they were) draws the same in any
/// language.
#[test]
fn jumper_kinds_are_read_from_codes_in_any_language() {
    use crate::model::{JumperKind, ReportKind};
    use openecraft_i18n::{with_lang, Lang};
    let row = |label: &str, jumper: &str, kind: &str, conductor: &str| {
        let mut r = vec!["-X1".to_string(), label.into(), String::new(), jumper.into(), "-F1:2".into(), String::new(), String::new(), String::new(), String::new(), kind.into(), conductor.into()];
        r.resize(13, String::new());
        r
    };
    let rows = vec![row("1", "1", "busbar", "N"), row("2", "1", "busbar", "N"), row("PE", "", JumperKind::RAIL, "PE"), row("PE2", "", JumperKind::RAIL, "PE")];
    let t = crate::report_blocks::PageTable { targets: vec![Some((0, 1)); 4], rows, per_page: 30, graphic: true, ..Default::default() };
    let prj = crate::sample::demo_project();
    let frame = crate::frame::of_page(&prj, 0);
    for lang in [Lang::En, Lang::De] {
        let mut d = Rec::default();
        with_lang(lang, || report_graphics::draw(&mut d, ReportKind::TerminalDiagram.into(), &t, &frame));
        let texts: Vec<&str> = d.texts.iter().map(|t| t.1.as_str()).collect();
        let (busbar, rail) = with_lang(lang, || (JumperKind::Busbar.title(), openecraft_i18n::tr("mounting rail")));
        assert!(texts.contains(&busbar) && texts.contains(&rail), "{lang:?}: {texts:?}");
        assert!(!texts.contains(&JumperKind::PlugIn.title()), "{texts:?}");
    }
}

#[test]
fn plc_points_show_their_function_text_beside_the_card_tag_and_address() {
    let mut prj = Project::default();
    for (id, sym, x, label, text) in [(1, "plc_in", 60.0, "I0.0", "Start button"), (2, "plc_out", 140.0, "Q0.0", "Motor on"), (3, "plc_ai", 220.0, "IW64", "")] {
        prj.pages[0].symbols.push(SymbolInst { id, sym: sym.into(), pos: p(x, 180.0), tag: "-A1".into(), label: label.into(), function_text: text.into(), ..Default::default() });
    }
    let an = Analysis::build(&prj);
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, 0, &Opts::default());
    let at = |text: &str| d.texts.iter().filter(|t| t.1 == text).map(|t| t.0.x).collect::<Vec<_>>();
    assert_eq!(at("Start button").len(), 1);
    assert!(at("Start button")[0] < 55.0, "left of the input: {:?}", at("Start button"));
    assert!(at("Motor on")[0] < 135.0, "left of the output: {:?}", at("Motor on"));
    // The card tag and the address stay in their fields, once per point.
    let tags = at("-A1");
    assert!(tags.len() == 3 && tags.iter().zip([60.0, 140.0, 220.0]).all(|(t, x)| (t - x - 5.6).abs() < 0.01), "{tags:?}");
    assert_eq!((at("I0.0"), at("Q0.0")), (vec![60.0], vec![140.0]));
    // The block is picked and kept clear where it is drawn.
    let s = &prj.pages[0].symbols[0];
    let block = tag_block_bounds(&prj, &an.index, 0, &prj.symbol(&s.sym).unwrap(), s).unwrap();
    assert!(block.max.x < 55.0 && block.width() > 10.0, "{block:?}");
}

#[test]
fn a_plc_point_without_function_text_has_no_tag_block_bounds() {
    let mut prj = Project::default();
    for (id, text) in [(1, ""), (2, "Start button")] {
        prj.pages[0].symbols.push(SymbolInst { id, sym: "plc_in".into(), pos: p(60.0 * id as f32, 180.0), tag: "-A1".into(), label: "I0.0".into(), function_text: text.into(), ..Default::default() });
    }
    let an = Analysis::build(&prj);
    let bounds = |i: usize| {
        let s = &prj.pages[0].symbols[i];
        tag_block_bounds(&prj, &an.index, 0, &prj.symbol(&s.sym).unwrap(), s)
    };
    assert!(bounds(0).is_none(), "{:?}", bounds(0));
    assert!(bounds(1).is_some_and(|b| b.width() > 10.0));
}

#[test]
fn a_symbol_with_a_tag_field_writes_its_tag_once() {
    let mut prj = Project::default();
    prj.symbols.push(crate::symlib::UserSymbol { key: "user:tagged".into(), show_tag: true,
        prims: vec![Prim::Line { a: p(0., -4.), b: p(0., 4.), dashed: Default::default(), color: None, width: 0.0 }, Prim::Field { kind: FieldKind::Tag, pos: p(3., 0.), size: 2., anchor: Anchor::Left, angle: None }],
        pins: vec![crate::symlib::UserPin { pos: p(0., -4.), label: "1".into(), internal: false, ..Default::default() }], ..Default::default() });
    prj.pages[0].symbols.push(SymbolInst { id: 1, sym: "user:tagged".into(), pos: p(100.0, 100.0), tag: "-B1".into(), function_text: "Level".into(), ..Default::default() });
    let an = Analysis::build(&prj);
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, 0, &Opts::default());
    assert_eq!(d.texts.iter().filter(|t| t.1 == "-B1").count(), 1);
    assert_eq!(d.texts.iter().filter(|t| t.1 == "Level").count(), 1);
}

/// The tag fields parse the stored tag and show their part in the notation of the project
/// (plan 4.6 PR 3).
#[test]
fn the_tag_fields_of_a_symbol_follow_the_notation() {
    let mut prj = Project::default();
    let field = |kind, y| Prim::Field { kind, pos: p(3., y), size: 2., anchor: Anchor::Left, angle: None };
    prj.symbols.push(crate::symlib::UserSymbol { key: "user:fields".into(), show_tag: true,
        prims: vec![Prim::Line { a: p(0., -4.), b: p(0., 4.), dashed: Default::default(), color: None, width: 0.0 }, field(FieldKind::Tag, -3.), field(FieldKind::TagName, 0.), field(FieldKind::Product(2), 3.)],
        pins: vec![crate::symlib::UserPin { pos: p(0., -4.), label: "1".into(), internal: false, ..Default::default() }], ..Default::default() });
    prj.pages[0].symbols.push(SymbolInst { id: 1, sym: "user:fields".into(), pos: p(100.0, 100.0), tag: "=A1-U1-K1".into(), ..Default::default() });
    prj.structures.notation.set(crate::structure::Aspect::Function, Some("!"), None);
    prj.structures.notation.set(crate::structure::Aspect::Product, Some("~"), None);
    let an = Analysis::build(&prj);
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, 0, &Opts::default());
    let texts: Vec<&str> = d.texts.iter().map(|t| t.1.as_str()).collect();
    for shown in ["!A1~U1~K1", "~K1", "~U1~K1"] {
        assert!(texts.contains(&shown), "{shown}: {texts:?}");
    }
    assert!(texts.iter().all(|t| !t.contains("-K1")), "{texts:?}");
    assert_eq!(prj.pages[0].symbols[0].tag, "=A1-U1-K1");
}

#[test]
fn a_tag_row_of_a_property_block_counts_as_a_tag_field() {
    use crate::symbols::{BlockAlign, PropertyBlock};
    let prj = Project::default();
    for row in [BlockRow::Field(FieldKind::Tag), BlockRow::Property("device.tag".into())] {
        let mut def = (*prj.symbol("no").unwrap()).clone();
        assert!(!def.has_tag_field());
        def.prims.push(Prim::PropertyBlock(PropertyBlock { rows: vec![row], pos: p(4., 0.), step: p(0., 3.), size: 2., anchor: Anchor::Left, angle: 0., align: BlockAlign::End, color: None }));
        assert!(def.has_tag_field());
    }
}

#[test]
fn a_tag_block_moved_off_its_usual_side_keeps_clear_of_the_card_tag() {
    let mut prj = Project::default();
    // The point on the left blocks the usual side; the right one holds the card tag.
    for (id, x, text) in [(1, 90.0, ""), (2, 100.0, "Pump 1\nthermal\nfault")] {
        prj.pages[0].symbols.push(SymbolInst { id, sym: "plc_in".into(), pos: p(x, 100.0), tag: "-A1".into(), label: "I0.0".into(), function_text: text.into(), ..Default::default() });
    }
    let an = Analysis::build(&prj);
    let s = &prj.pages[0].symbols[1];
    let block = tag_block_bounds(&prj, &an.index, 0, &prj.symbol(&s.sym).unwrap(), s).unwrap();
    let card_tag = pin_labels::text_box(p(105.6, 104.5), "-A1", 1.8, Anchor::Left, VAnchor::Middle);
    assert!(!block.overlaps(&card_tag), "{block:?} {card_tag:?}");
    assert!(block.max.y < 95.5, "above the point: {block:?}");
}

#[test]
fn a_dash_dot_edge_takes_bounded_strokes_however_long_it_is() {
    use crate::model::region::Region;
    let count = |x: f32| {
        let mut draw = Rec::default();
        let r = Region { polygon: vec![p(0.0, 0.0), p(x, 0.0), p(x, x), p(0.0, x)], ..Default::default() };
        draw_region(&mut draw, &r, Ink::Line);
        draw.lines.len()
    };
    // A 100 mm edge is dashed: 11 patterns of a dash and a dot and the start of a 12th.
    assert!((4 * 2 * 11..=4 * 2 * 12).contains(&count(100.0)), "{}", count(100.0));
    // Long edges stay within the most patterns; far beyond (a file written without the limit of
    // an outline) each edge is one solid stroke.
    assert!(count(1.0e5) <= 4 * 2 * 20_000);
    assert_eq!(count(2.0e8), 4);
}

#[test]
fn a_dashed_spline_keeps_its_gaps_along_the_whole_curve() {
    let spline = |dashed: bool| Shape {
        kind: ShapeKind::Polyline,
        pts: vec![p(20.0, 20.0), p(40.0, 30.0), p(60.0, 20.0)],
        spline: true,
        dashed,
        ..Default::default()
    };
    let (pts, _) = graphics::outline(&spline(true));
    let len: f32 = pts.windows(2).map(|w| w[0].dist(w[1])).sum();
    let mut draw = Rec::default();
    draw_shape(&mut draw, &spline(true), Ink::Line);
    // The strokes are dashes of 1.5 mm with gaps of 1 mm, not the short steps of the curve.
    assert!(draw.lines.is_empty());
    let n = draw.polys.len() as f32;
    assert!(n >= (len / 2.5).floor() && n <= (len / 2.5).ceil(), "{n} strokes on {len} mm");
    for (stroke, _, fill) in &draw.polys {
        assert!(!fill);
        let l: f32 = stroke.windows(2).map(|w| w[0].dist(w[1])).sum();
        assert!(l <= 1.5 + 1e-3, "{l}");
    }
    let gap = draw.polys[0].0.last().unwrap().dist(draw.polys[1].0[0]);
    assert!((gap - 1.0).abs() < 0.05, "{gap}");
    // Solid, it is one curve.
    let mut solid = Rec::default();
    draw_shape(&mut solid, &spline(false), Ink::Line);
    assert!(solid.lines.is_empty() && solid.polys.len() == 1, "{:?}", solid.polys.len());
}

#[test]
fn a_dash_dot_spline_draws_its_dashes_across_the_steps_of_the_curve() {
    let s = Shape {
        kind: ShapeKind::Polygon,
        pts: vec![p(0.0, 0.0), p(40.0, 0.0), p(40.0, 30.0), p(0.0, 30.0)],
        spline: true,
        ..Default::default()
    };
    let mut prj = Project::default();
    prj.layers.push(graphics::Layer { line_type: graphics::LineType::DashDot, ..graphics::Layer::new("Hidden") });
    let look = graphics::Look::of(&prj, "Hidden");
    let mut draw = Rec::default();
    draw_shape_on_layer(&mut draw, &s, Ink::Line, look);
    let longest = draw.polys.iter().map(|(q, _, _)| q.windows(2).map(|w| w[0].dist(w[1])).sum::<f32>()).fold(0.0, f32::max);
    assert!((longest - 6.0).abs() < 1e-3, "{longest}");
}

#[test]
fn arrow_heads_are_drawn_at_the_ends_and_the_line_stops_at_a_filled_one() {
    let line = Shape { a: p(0.0, 0.0), b: p(40.0, 0.0), start_arrow: LineEnd::Open, end_arrow: LineEnd::Filled, ..Default::default() };
    let mut draw = Rec::default();
    draw_shape(&mut draw, &line, Ink::Line);
    // The open head is two strokes from the tip, the filled one a filled and an outlined triangle.
    let open: Vec<_> = draw.polys.iter().filter(|(q, _, _)| q[1].same(p(0.0, 0.0))).collect();
    assert_eq!(open.len(), 1, "{:?}", draw.polys);
    assert!((open[0].0[0].x - 2.5).abs() < 1e-3);
    let filled: Vec<_> = draw.polys.iter().filter(|(q, _, _)| q[1].same(p(40.0, 0.0))).collect();
    assert_eq!(filled.iter().map(|f| f.2).collect::<Vec<_>>(), [true, false]);
    // The line runs from the start to the base of the filled head.
    assert_eq!(draw.line_positions.len(), 1);
    let (a, b) = draw.line_positions[0];
    assert!(a.same(p(0.0, 0.0)) && b.same(p(37.5, 0.0)), "{a:?} {b:?}");
    // A ghost (while drawn) fills nothing.
    let mut ghost = Rec::default();
    draw_shape(&mut ghost, &line, Ink::Ghost);
    assert!(ghost.polys.iter().all(|(_, _, fill)| !fill));
}

#[test]
fn arrow_heads_grow_with_the_width_of_the_layer() {
    let line = Shape { a: p(0.0, 0.0), b: p(40.0, 0.0), end_arrow: LineEnd::Closed, layer: "Thick".into(), ..Default::default() };
    let mut prj = Project::default();
    prj.layers.push(graphics::Layer { weight: 0.5, ..graphics::Layer::new("Thick") });
    let mut draw = Rec::default();
    draw_shape_on_layer(&mut draw, &line, Ink::Line, graphics::Look::of(&prj, "Thick"));
    let head = &draw.polys[0].0;
    assert!((head[0].x - 35.0).abs() < 1e-3, "{head:?}");
    assert!(draw.line_positions[0].1.same(p(35.0, 0.0)));
}

#[test]
fn a_spline_with_an_arrow_keeps_its_curve_up_to_the_head() {
    let s = Shape { kind: ShapeKind::Polyline, pts: vec![p(0.0, 0.0), p(20.0, 10.0), p(40.0, 0.0)], spline: true, end_arrow: LineEnd::Filled, ..Default::default() };
    let mut draw = Rec::default();
    draw_shape(&mut draw, &s, Ink::Line);
    let curve = draw.polys.iter().find(|(q, _, _)| q.len() > 3).unwrap();
    assert!(curve.0[0].same(p(0.0, 0.0)));
    let end = *curve.0.last().unwrap();
    assert!((end.dist(p(40.0, 0.0)) - 2.5).abs() < 1e-3, "{end:?}");
    // An open head leaves the curve whole: it is still drawn by its pieces.
    struct Pieces(usize);
    impl Draw for Pieces {
        fn line(&mut self, _: P, _: P, _: f32, _: Ink, _: bool) {}
        fn poly(&mut self, _: &[P], _: bool, _: f32, _: Ink, _: bool) {}
        fn circle(&mut self, _: P, _: f32, _: f32, _: Ink, _: bool) {}
        fn text(&mut self, _: P, _: &str, _: f32, _: Anchor, _: VAnchor, _: Ink) {}
        fn curve(&mut self, pieces: &[crate::geom::Cubic], _: bool, _: f32, _: Ink, _: bool) {
            self.0 += pieces.len();
        }
    }
    let mut pieces = Pieces(0);
    draw_shape(&mut pieces, &Shape { end_arrow: LineEnd::Open, ..s.clone() }, Ink::Line);
    assert_eq!(pieces.0, 2);
    let mut pieces = Pieces(0);
    draw_shape(&mut pieces, &s, Ink::Line);
    assert_eq!(pieces.0, 0);
}

#[test]
fn a_dashed_spline_with_a_filled_head_keeps_its_dashes_up_to_the_head() {
    let s = Shape {
        kind: ShapeKind::Polyline,
        pts: vec![p(0.0, 0.0), p(20.0, 10.0), p(40.0, 0.0)],
        spline: true,
        dashed: true,
        end_arrow: LineEnd::Filled,
        ..Default::default()
    };
    let cut = graphics::arrow_cut(&s, SYMBOL_W).unwrap();
    let len: f32 = cut.windows(2).map(|w| w[0].dist(w[1])).sum();
    let mut draw = Rec::default();
    draw_shape(&mut draw, &s, Ink::Line);
    // Dashes of 1.5 mm with gaps of 1 mm along the curve, not one per short step of it.
    assert!(draw.lines.is_empty(), "{}", draw.lines.len());
    let tip = p(40.0, 0.0);
    let n = draw.polys.iter().filter(|(q, _, _)| !q.iter().any(|c| c.same(tip))).count() as f32;
    assert!(n >= (len / 2.5).floor() && n <= (len / 2.5).ceil(), "{n} strokes on {len} mm");
    // The same on a dash-dot layer: the longest stroke is the 6 mm dash.
    let mut prj = Project::default();
    prj.layers.push(graphics::Layer { line_type: graphics::LineType::DashDot, ..graphics::Layer::new("Hidden") });
    let mut dotted = Rec::default();
    draw_shape_on_layer(&mut dotted, &Shape { dashed: false, ..s }, Ink::Line, graphics::Look::of(&prj, "Hidden"));
    assert!(dotted.lines.is_empty());
    let longest = dotted
        .polys
        .iter()
        .filter(|(q, _, _)| !q.iter().any(|c| c.same(tip)))
        .map(|(q, _, _)| q.windows(2).map(|w| w[0].dist(w[1])).sum::<f32>())
        .fold(0.0, f32::max);
    assert!((longest - 6.0).abs() < 1e-3, "{longest}");
}

#[test]
fn regions_are_drawn_on_screen_and_not_printed() {
    use crate::model::region::Region;
    let mut prj = Project::default();
    prj.pages[0].regions.push(Region { id: 9, name: "Field zone".into(), polygon: vec![p(20.0, 20.0), p(120.0, 20.0), p(120.0, 90.0), p(20.0, 90.0)], ..Default::default() });
    let an = Analysis::build(&prj);
    let named = |screen: bool| {
        let mut draw = Rec::default();
        draw_page(&mut draw, &prj, &an.index, &an, 0, &Opts { screen, hide_frame: true, ..Default::default() });
        (draw.texts.iter().any(|(_, text, _, _)| text == "Field zone"), draw.lines.len())
    };
    let (on_screen, screen_lines) = named(true);
    let (printed, print_lines) = named(false);
    assert!(on_screen && screen_lines > 0);
    assert!(!printed);
    assert_eq!(print_lines, 0);
}

#[test]
fn resulting_labels_fall_back_to_the_values_of_the_wire() {
    use crate::model::wiring::{WireLabel, WireLabelKind};
    let mut prj = Project::default();
    // Built before the wire exists, so that the wire has no net and no resulting values.
    let an = Analysis::build(&prj);
    let labels = [
        WireLabelKind::Color,
        WireLabelKind::CrossSection,
        WireLabelKind::Unknown,
    ]
    .map(|kind| WireLabel {
        kind,
        ..Default::default()
    })
    .to_vec();
    prj.pages[0].wires.push(Wire {
        id: 10,
        a: p(40., 40.),
        b: p(80., 40.),
        color: "RD".into(),
        cross_section: "1.5 mm²".into(),
        labels,
        ..Default::default()
    });
    assert!(an.open.net_of_wire(10).is_none());
    let mut draw = Rec::default();
    let cores = netlist::wire_cores(&an.connections);
    draw_wire_labels(
        &mut draw,
        &prj,
        (&an.netlist, &an.open),
        0,
        (&core_labels_with_index(&prj, &an.index, &cores, 0), &cores),
        None,
        false,
    );
    assert_eq!(
        draw.styled.iter().map(|s| s.1.as_str()).collect::<Vec<_>>(),
        ["RD", "1.5 mm²"]
    );
}

/// A device tag the wrapping of a cell broke or cut short links nowhere: a piece of it may
/// be the tag of another device (`-K10` of a cut `-K100`).
#[test]
fn a_device_tag_broken_by_the_wrapping_links_nowhere() {
    struct Links(Vec<usize>);
    impl Draw for Links {
        fn line(&mut self, _: P, _: P, _: f32, _: Ink, _: bool) {}
        fn poly(&mut self, _: &[P], _: bool, _: f32, _: Ink, _: bool) {}
        fn circle(&mut self, _: P, _: f32, _: f32, _: Ink, _: bool) {}
        fn text(&mut self, _: P, _: &str, _: f32, _: Anchor, _: VAnchor, _: Ink) {}
        fn link_at(&mut self, _: P, _: P, page: usize, _: P) {
            self.0.push(page);
        }
    }
    let t = crate::report_blocks::PageTable { mains: [("-K1".to_string(), (1, p(10.0, 20.0))), ("-K10".to_string(), (2, p(30.0, 40.0)))].into_iter().collect(), ..Default::default() };
    // `-K100` cut after four letters (no syllable break), behind `-K1`.
    let cell = "-K1, -K100";
    let lines = vec!["-K1, -K10".to_string(), "0".to_string()];
    assert_eq!(broken_ends(cell, &lines), [(false, true, Some(0)), (true, false, Some(9))]);
    let mut d = Links(Vec::new());
    assert!(device_tag_links(&mut d, &t, cell, None, &lines, 0.0, Anchor::Left, (0.0, 10.0), 2.0, 2.5));
    assert_eq!(d.0, [1], "-K1, not -K10");
    // Broken with a hyphen, then cut short; whole words at the ends of the lines.
    assert_eq!(broken_ends("-K10 Motor", &["-K1-".to_string(), "0 Mo…".to_string()]), [(false, true, Some(0)), (true, true, Some(3))]);
    assert_eq!(broken_ends("-K1, -K10", &["-K1,".to_string(), "-K10".to_string()]), [(false, false, Some(0)), (false, false, Some(5))]);
    let mut d = Links(Vec::new());
    assert!(device_tag_links(&mut d, &t, "-K1, -K10", None, &["-K1,".to_string(), "-K10".to_string()], 0.0, Anchor::Left, (0.0, 10.0), 2.0, 2.5));
    assert_eq!(d.0, [1, 2]);
    // Shown shortened, every tag links by its full one, also when two are shown the same.
    let t = crate::report_blocks::PageTable { mains: [("+A-K1".to_string(), (1, p(10.0, 20.0))), ("+B-K1".to_string(), (2, p(30.0, 40.0))), ("-K1".to_string(), (3, p(0.0, 0.0)))].into_iter().collect(), ..Default::default() };
    let mut d = Links(Vec::new());
    assert!(device_tag_links(&mut d, &t, "-K1, -K1", Some("+A-K1, +B-K1"), &["-K1,".to_string(), "-K1".to_string()], 0.0, Anchor::Left, (0.0, 10.0), 2.0, 2.5));
    assert_eq!(d.0, [1, 2]);
}

#[test]
fn resulting_labels_show_the_values_of_the_connection_class() {
    use crate::model::wiring::{WireLabel, WireLabelKind};
    use crate::potentials::ConnectionClass;
    let mut prj = Project::default();
    prj.connection_classes.push(ConnectionClass { name: "Safety".into(), color: "RD".into(), cross_section: "1 mm²".into(), ..Default::default() });
    let labels = [WireLabelKind::Color, WireLabelKind::CrossSection].map(|kind| WireLabel { kind, ..Default::default() }).to_vec();
    prj.pages[0].wires.push(Wire { id: 10, a: p(40., 40.), b: p(80., 40.), class: "Safety".into(), labels, ..Default::default() });
    let an = Analysis::build(&prj);
    assert!(an.open.net_of_wire(10).is_some());
    let mut draw = Rec::default();
    let cores = netlist::wire_cores(&an.connections);
    draw_wire_labels(&mut draw, &prj, (&an.netlist, &an.open), 0, (&core_labels_with_index(&prj, &an.index, &cores, 0), &cores), None, false);
    assert_eq!(draw.styled.iter().map(|s| s.1.as_str()).collect::<Vec<_>>(), ["RD", "1 mm²"]);
}

/// A placed label of the wire number prints the number of the definition point.
#[test]
#[allow(deprecated)]
fn a_placed_number_label_shows_the_number_of_a_definition_point() {
    use crate::model::wiring::{WireLabel, WireLabelKind};
    let mut prj = Project::default();
    let labels = vec![WireLabel { kind: WireLabelKind::Number, ..Default::default() }];
    prj.pages[0].wires.push(Wire { id: 10, a: p(40., 40.), b: p(80., 40.), number: "5".into(), hide_labels: true, labels, ..Default::default() });
    let drawn = |prj: &Project| {
        let an = Analysis::build(prj);
        let mut draw = Rec::default();
        let cores = netlist::wire_cores(&an.connections);
        draw_wire_labels(&mut draw, prj, (&an.netlist, &an.open), 0, (&core_labels_with_index(prj, &an.index, &cores, 0), &cores), None, false);
        draw.styled.iter().map(|s| s.1.clone()).collect::<Vec<_>>()
    };
    assert_eq!(drawn(&prj), ["5"]);
    prj.pages[0].conn_defs.push(ConnDef { id: 11, line: 10, t: 0.5, pos: p(60., 40.), number: "W7".into(), ..Default::default() });
    assert_eq!(drawn(&prj), ["W7"]);
    prj.pages[0].wires[0].number.clear();
    assert_eq!(drawn(&prj), ["W7"]);
}

/// A source whose loads wait for the front end (the browser), with a line on every page.
#[derive(Default)]
struct Deferred {
    loads: std::sync::atomic::AtomicUsize,
}

impl crate::model::page_graphics::GraphicsSource for Deferred {
    fn load(&self, _page: u64, hash: &str) -> Result<(crate::model::page_graphics::Drawing, String), String> {
        self.loads.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let shapes = vec![Shape { id: 7, a: p(123., 77.), b: p(150., 77.), ..Default::default() }];
        Ok((crate::model::page_graphics::Drawing { shapes, ..Default::default() }, hash.to_string()))
    }

    fn deferred(&self) -> bool {
        true
    }
}

/// Plan 3.27 PR 12: the editor's canvas draws a page whose drawing loads without it and never
/// waits for the load; an export loads it.
#[test]
fn a_drawing_drawn_when_ready_waits_for_no_load() {
    use crate::model::page_graphics;
    let source = std::sync::Arc::new(Deferred::default());
    let mut prj = Project::default();
    prj.pages[0].put_on_disk(source.clone(), "h".into(), page_graphics::Summary::default());
    let an = Analysis::build(&prj);
    let line = (p(123., 77.), p(150., 77.));
    let ready = Opts { drawing_ready: true, hide_frame: true, ..Default::default() };
    let mut frame = Rec::default();
    draw_page(&mut frame, &prj, &an.index, &an, 0, &ready);
    assert!(!frame.line_positions.contains(&line), "drawn without the drawing");
    assert_eq!(source.loads.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert_eq!(page_graphics::load_requested(), 1);
    let mut next = Rec::default();
    draw_page(&mut next, &prj, &an.index, &an, 0, &ready);
    assert!(next.line_positions.contains(&line), "the next frame draws it");
    // An export of a page on disk loads its drawing.
    let mut other = Project::default();
    other.pages[0].put_on_disk(source.clone(), "h".into(), page_graphics::Summary::default());
    let mut export = Rec::default();
    draw_page(&mut export, &other, &an.index, &an, 0, &Opts { hide_frame: true, ..Default::default() });
    assert!(export.line_positions.contains(&line));
    assert_eq!(source.loads.load(std::sync::atomic::Ordering::SeqCst), 2);
}

/// The clouds of a revision style draw the sheet once more to find the changed items: in a frame
/// that does not load the drawing either.
#[test]
fn the_revision_clouds_of_a_page_whose_drawing_loads_load_nothing() {
    use crate::model::revision_style::{Change, RevisionStyle};
    use std::sync::atomic::Ordering;
    let mut prj = crate::sample::demo_project();
    crate::revision::create(&mut prj, "A", "2026-10-20", "NS", "first release", false);
    prj.pages[1].symbols[0].function_text = "changed".into();
    let was = prj.clone();
    let mut style = RevisionStyle::builtin();
    style.name = "Clouds".into();
    style.rules.get_mut(&Change::Changed).unwrap().mark.cloud = Some(true);
    prj.revision_marking.styles.push(style);
    prj.sync_library_ids(&was);
    let id = prj.library_id("revision_style", "Clouds");
    prj.choose_revision_style(&id).unwrap();
    let an = Analysis::build(&prj);
    let source = std::sync::Arc::new(Deferred::default());
    prj.pages[1].put_on_disk(source.clone(), "h".into(), crate::model::page_graphics::Summary::default());
    draw_page(&mut Rec::default(), &prj, &an.index, &an, 1, &Opts { drawing_ready: true, ..Default::default() });
    assert_eq!(source.loads.load(Ordering::SeqCst), 0, "the frame loads nothing");
    draw_page(&mut Rec::default(), &prj, &an.index, &an, 1, &Opts::default());
    assert!(source.loads.load(Ordering::SeqCst) >= 2, "an export reads it for the page and for the clouds");
}

/// The lengths of the strokes a recorder took as polylines.
fn stroke_lengths(draw: &Rec) -> Vec<f32> {
    draw.polys.iter().map(|(q, _, _)| q.windows(2).map(|w| w[0].dist(w[1])).sum::<f32>()).collect()
}

#[test]
fn a_line_type_of_the_table_draws_its_pattern_at_the_pattern_length() {
    let mut prj = Project::default();
    prj.line_types.push(graphics::LineTypeDef { name: "Hidden 2".into(), pattern: vec![3.0, -1.0], ..Default::default() });
    let line = Shape { a: p(0.0, 0.0), b: p(40.0, 0.0), line_type: "Hidden 2".into(), dashed: true, ..Default::default() };
    let mut draw = Rec::default();
    draw_shape_on_layer(&mut draw, &line, Ink::Line, graphics::Look::of(&prj, ""));
    // Ten patterns of a 3 mm stroke and a 1 mm gap, as single strokes (not the dashes of the back ends).
    assert!(draw.lines.is_empty());
    let strokes = stroke_lengths(&draw);
    assert_eq!(strokes.len(), 10);
    assert!(strokes.iter().all(|l| (l - 3.0).abs() < 1e-3), "{strokes:?}");
    // The pattern length of the shape stretches the pattern: 8 mm = a 6 mm stroke and a 2 mm gap.
    let mut long = Rec::default();
    draw_shape_on_layer(&mut long, &Shape { pattern_length: 8.0, ..line.clone() }, Ink::Line, graphics::Look::of(&prj, ""));
    let strokes = stroke_lengths(&long);
    assert_eq!(strokes.len(), 5);
    assert!(strokes.iter().all(|l| (l - 6.0).abs() < 1e-3), "{strokes:?}");
    // The length of the line type itself, when the shape has none.
    prj.line_types[0].length = 20.0;
    let mut table = Rec::default();
    draw_shape_on_layer(&mut table, &line, Ink::Line, graphics::Look::of(&prj, ""));
    assert_eq!(stroke_lengths(&table).len(), 2);
}

#[test]
fn a_shape_without_the_table_falls_back_to_its_dashed_flag() {
    // A name the project does not define: dashed as older versions draw it.
    let line = Shape { a: p(0.0, 0.0), b: p(40.0, 0.0), line_type: "Gone".into(), dashed: true, ..Default::default() };
    let mut draw = Rec::default();
    draw_shape(&mut draw, &line, Ink::Line);
    assert_eq!(draw.lines.len(), 1);
    assert!(draw.polys.is_empty());
    // An own solid line type wins over the dashed one of the layer.
    let mut prj = Project::default();
    prj.layers.push(graphics::Layer { line_type: graphics::LineType::DashDot, ..graphics::Layer::new("Hidden") });
    let solid = Shape { line_type: "solid".into(), dashed: false, layer: "Hidden".into(), ..line };
    let mut draw = Rec::default();
    draw_shape_on_layer(&mut draw, &solid, Ink::Line, graphics::Look::of(&prj, "Hidden"));
    assert_eq!(draw.lines.len(), 1);
}

#[test]
fn the_projection_decides_whether_the_pattern_starts_anew_at_a_corner() {
    let mut prj = Project::default();
    prj.line_types.push(graphics::LineTypeDef { name: "Long".into(), pattern: vec![3.0, -2.0], ..Default::default() });
    // Two legs of 4 mm: anew at the corner each starts with a 3 mm stroke and ends in 1 mm of the gap.
    let corner = Shape { kind: ShapeKind::Polyline, pts: vec![p(0.0, 0.0), p(4.0, 0.0), p(4.0, 4.0)], line_type: "Long".into(), ..Default::default() };
    let mut draw = Rec::default();
    draw_shape_on_layer(&mut draw, &corner, Ink::Line, graphics::Look::of(&prj, ""));
    let strokes = stroke_lengths(&draw);
    assert_eq!(strokes.len(), 2);
    assert!(strokes.iter().all(|l| (l - 3.0).abs() < 1e-3), "{strokes:?}");
    // Continuous: the 8 mm run on across the corner, a stroke at 0 and one at 5 to 8 mm.
    prj.line_types[0].projection = graphics::Projection::Continuous;
    let mut draw = Rec::default();
    draw_shape_on_layer(&mut draw, &corner, Ink::Line, graphics::Look::of(&prj, ""));
    let strokes = stroke_lengths(&draw);
    assert_eq!(strokes.len(), 2);
    assert!(draw.polys[1].0[0].same(p(4.0, 1.0)), "{:?}", draw.polys);
}

#[test]
fn a_layer_line_type_of_the_table_draws_its_dots_and_its_colour_index() {
    let mut prj = Project::default();
    prj.line_types.push(graphics::LineTypeDef { name: "Signal".into(), pattern: vec![0.0, -2.0], color_index: 1, ..Default::default() });
    let mut layer = graphics::Layer::new("Signals");
    layer.set_line_type("Signal", &prj.line_types);
    assert_eq!(layer.line_type, graphics::LineType::Dashed, "the nearest look for older versions");
    prj.layers.push(layer);
    let id = prj.new_id();
    prj.pages[0].graphics_mut().shapes_mut().push(Shape { id, a: p(10.0, 10.0), b: p(30.0, 10.0), layer: "Signals".into(), ..Default::default() });
    let mut draw = Rec::default();
    let an = Analysis::build(&prj);
    draw_page(&mut draw, &prj, &an.index, &an, 0, &Opts::default());
    let dots: Vec<_> = draw.polys.iter().filter(|(q, _, _)| q[0].y == 10.0 && q.len() == 2).collect();
    assert_eq!(dots.len(), 10, "{:?}", draw.polys);
    assert!(dots.iter().all(|(q, ink, _)| q[0].dist(q[1]) <= SYMBOL_W + 1e-3 && *ink == Ink::Color([255, 0, 0])));
    // A colour of its own wins over the colour index.
    prj.pages[0].graphics_mut().shapes_mut()[0].color = Some([0, 0, 255]);
    let mut draw = Rec::default();
    let an = Analysis::build(&prj);
    draw_page(&mut draw, &prj, &an.index, &an, 0, &Opts::default());
    assert!(draw.polys.iter().filter(|(q, _, _)| q[0].y == 10.0).all(|(_, ink, _)| *ink == Ink::Color([0, 0, 255])));
}

/// Property texts and connection point designations take the text style and the transparency of their layer, by the
/// rules of the free texts (roadmap 1.23): height replaced, bold and italic added, colour mixed with the paper.
#[test]
fn symbol_texts_follow_the_text_style_of_their_layer() {
    use crate::model::{arrangement::ArrangedText, graphics::Layer};
    let mut kit = crate::testkit::Kit::new();
    let id = kit.sym("coil", 100.0, 100.0, "-K1", "");
    let mut prj = kit.prj;
    prj.layers.push(Layer { name: "L".into(), visible: true, print: true, text_size: 4.0, text_italic: true, transparency: 50, ..Default::default() });
    let s = prj.pages[0].symbols.iter_mut().find(|s| s.id == id).unwrap();
    s.pins = vec!["A1".into(), "A2".into()];
    let mut prop = PlacedProp { key: "device.tag".into(), offset: p(0.0, 20.0), size: 2.0, ..Default::default() };
    prop.text.layer = "L".into();
    s.props.push(prop);
    let mut pins = ArrangedText::default();
    pins.text.layer = "L".into();
    s.pin_text = Some(pins);
    let drawn = |prj: &Project, screen: bool| {
        let an = Analysis::build(prj);
        let mut d = Rec::default();
        draw_page(&mut d, prj, &an.index, &an, 0, &Opts { screen, show_pins: true, ..Opts::default() });
        d
    };
    let paper = drawn(&prj, false);
    for text in ["-K1", "A1"] {
        let i = paper.styled.iter().position(|(_, t, st)| t == text && st.size == 4.0).unwrap_or_else(|| panic!("{text}: {:?}", paper.styled));
        assert!(paper.styled[i].2.italic && !paper.styled[i].2.bold);
        assert_eq!(paper.text_inks.iter().find(|(t, ink)| t == text && *ink != Ink::Text).map(|x| x.1), Some(Ink::Color([127, 127, 127])), "{text}");
    }
    // On screen a text without a colour keeps the ink of the theme.
    assert!(drawn(&prj, true).text_inks.iter().filter(|(t, _)| t == "A1").all(|(_, ink)| *ink == Ink::Text));
    // The area the editor picks is that of the text as drawn.
    let area = |prj: &Project| {
        let s = prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap();
        props_bounds(prj, 0, s, prj.symbol(&s.sym).as_deref())[0]
    };
    let large = area(&prj);
    prj.layers[0].text_size = 0.0;
    assert!((large.height() / area(&prj).height() - 2.0).abs() < 0.01);
}

/// The tag block takes the colour, the text style and the visibility of its layer (roadmap 1.23); its references keep
/// their ink. A new name of the layer, and its removal, reach the texts of symbols.
#[test]
fn the_tag_block_follows_its_layer() {
    use crate::graphics::Layer;
    use crate::text_fields::{format_of, set_format, FieldKey, Format};
    let mut kit = crate::testkit::Kit::new();
    let id = kit.sym("coil", 100.0, 100.0, "-K1", "");
    let mut prj = kit.prj;
    prj.layers.push(Layer { text_size: 5.0, text_bold: true, color: Some([200, 0, 0]), ..Layer::new("Tags") });
    let tag = |prj: &Project, screen: bool| {
        let an = Analysis::build(prj);
        let mut d = Rec::default();
        draw_page(&mut d, prj, &an.index, &an, 0, &Opts { screen, ..Opts::default() });
        let style = d.styled.iter().find(|(_, t, _)| t == "-K1").map(|(_, _, st)| (st.size, st.bold));
        (style, d.text_inks.iter().find(|(t, _)| t == "-K1").map(|x| x.1))
    };
    let height = |prj: &Project| {
        let (an, s) = (Analysis::build(prj), prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap());
        tag_block_bounds(prj, &an.index, 0, &prj.symbol(&s.sym).unwrap(), s).unwrap().height()
    };
    let before = height(&prj);
    assert!(set_format(&mut prj, 0, id, FieldKey::Tag, &Format { layer: Some("Tags".into()), ..Format::default() }));
    assert_eq!(format_of(&prj, 0, id, FieldKey::Tag).layer.as_deref(), Some("Tags"));
    assert_eq!(tag(&prj, false), (Some((5.0, true)), Some(Ink::Color([200, 0, 0]))));
    assert!((height(&prj) / before - 5.0 / TAG_SIZE).abs() < 0.01, "the area picked is that drawn");
    prj.layers[0].print = false;
    assert_eq!(tag(&prj, false), (None, None), "not on paper");
    assert!(tag(&prj, true).1.is_some(), "on screen");
    // A symbol a switched-off option holds follows too.
    let held = prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap().clone();
    let parked = crate::model::options::Parked { item: crate::model::options::Item::Symbol(Box::new(held)), page: 0, index: 0, order: Vec::new() };
    prj.model_options.hold(vec![parked]);
    crate::graphics::rename_layer(&mut prj, "Tags", "Marks");
    let Some(crate::model::options::Item::Symbol(held)) = prj.switched_off().next() else { panic!() };
    assert_eq!(held.tag_text.as_ref().unwrap().text.layer, "Marks");
    assert_eq!(format_of(&prj, 0, id, FieldKey::Tag).layer.as_deref(), Some("Marks"));
    crate::graphics::remove_layer(&mut prj, "Marks");
    assert_eq!(format_of(&prj, 0, id, FieldKey::Tag).layer.as_deref(), Some(""));
}

/// The area a contact image is picked at is that of its texts at the height of their layer.
#[test]
fn the_area_of_a_contact_image_follows_the_height_of_its_layer() {
    let mut prj = overload_relay();
    let usual = image_of(&prj, 1).unwrap().bounds();
    prj.layers.push(crate::graphics::Layer { text_size: 2.0 * SMALL_SIZE, ..crate::graphics::Layer::new("L") });
    let mut at = crate::model::arrangement::ArrangedText { offset: p(4.0, 0.0), ..Default::default() };
    at.text.layer = "L".into();
    prj.pages[0].symbols[0].contact_text = Some(at);
    let image = image_of(&prj, 1).unwrap();
    assert!((image.bounds().height() / usual.height() - 2.0).abs() < 0.01, "{:?} {usual:?}", image.bounds());
    let an = Analysis::build(&prj);
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, 0, &Opts::default());
    let (at, ..) = d.styled.iter().find(|(_, t, st)| t == "95" && st.size == 2.0 * SMALL_SIZE).unwrap();
    assert!(image.bounds().contains(*at) && at.y == image.row_at(0).y, "{at:?} {:?}", image.bounds());
}

#[test]
fn the_fill_of_a_circle_is_a_circle() {
    #[derive(Default)]
    struct Circles(Vec<(f32, Ink, bool)>);
    impl Draw for Circles {
        fn line(&mut self, _: P, _: P, _: f32, _: Ink, _: bool) {}
        fn poly(&mut self, _: &[P], _: bool, _: f32, _: Ink, fill: bool) {
            assert!(!fill, "the fill as a polygon");
        }
        fn circle(&mut self, _: P, r: f32, _: f32, ink: Ink, fill: bool) {
            self.0.push((r, ink, fill));
        }
        fn text(&mut self, _: P, _: &str, _: f32, _: Anchor, _: VAnchor, _: Ink) {}
        fn rect(&mut self, _: P, _: P, _: f32, _: Ink, _: bool) {}
    }
    let paint = crate::symbols::Paint { fill_color: Some([0, 0, 255]), no_stroke: false };
    let circle = Prim::Circle { c: p(0.0, 0.0), r: 4.0, fill: true, color: Some([255, 0, 0]), width: 0.5, dashed: Default::default(), paint };
    let mut d = Circles::default();
    draw_prims(&mut d, &[circle], &SymbolInst::default(), Ink::Line);
    assert_eq!(d.0, [(4.0, Ink::Color([0, 0, 255]), true), (4.0, Ink::Color([255, 0, 0]), false)]);
}

#[test]
fn a_symbol_text_is_drawn_with_its_width_factor_upright_and_turned() {
    let draw = |factor: f32, angle: Option<f32>, rot: u8| {
        let text = Prim::Text { pos: p(2., 3.), text: "Motor".into(), size: 2., anchor: Anchor::Left, angle, color: None, width_factor: factor };
        let mut d = Rec::default();
        draw_prims(&mut d, &[text], &SymbolInst { pos: p(40., 40.), rot, ..Default::default() }, Ink::Line);
        d
    };
    for angle in [None, Some(0.), Some(90.)] {
        for rot in 0..4 {
            let (narrow, usual) = (draw(0.5, angle, rot), draw(1.0, angle, rot));
            assert_eq!(narrow.styled.len(), 1, "{angle:?} {rot}");
            assert_eq!(narrow.styled[0].2.width, 0.5);
            assert_eq!(narrow.texts, usual.texts, "same place, size and anchor: {angle:?} {rot}");
            // Not a factor a text can have: the usual width.
            assert!(draw(0.0, angle, rot).styled.iter().all(|t| t.2.width == 1.0));
        }
    }
}

/// A card whose symbol shows the texts of its I/O points, which are on the second page.
fn card_with_points() -> Project {
    use crate::symbols::{BlockAlign, BlockRow, PropertyBlock};
    let mut prj = Project::default();
    let id = prj.new_id();
    prj.pages.push(crate::model::Page::new(id, "2", "", crate::model::PageKind::Schematic));
    let row = |key: &str, n: usize, x: f32| Prim::PropertyBlock(PropertyBlock { rows: vec![BlockRow::Property(format!("{key}[{n}]"))], pos: p(x, 5.0 * n as f32),
        step: p(0.0, 3.0), size: 2.5, anchor: Anchor::Left, angle: 0.0, align: BlockAlign::Start, color: None });
    let prims = (1..=3).flat_map(|n| [row("function.io_address", n, 0.0), row("function.io_description", n, 12.0), row("function.io_location", n, 47.0)]).collect();
    prj.symbols.push(crate::symlib::UserSymbol { key: "user:card".into(), name: "Card".into(), func: Func::Main { mirror: false }, prims, ..Default::default() });
    prj.pages[0].symbols.push(SymbolInst { id: 10, sym: "user:card".into(), tag: "-A1".into(), pos: p(60., 80.), ..Default::default() });
    for (id, x, label, text) in [(11, 200., "I0.1", "Stop"), (12, 60., "I0.0", "Start")] {
        prj.pages[1].symbols.push(SymbolInst { id, sym: "plc_in".into(), tag: "-A1".into(), label: label.into(), function_text: text.into(), pos: p(x, 180.), ..Default::default() });
    }
    prj
}

/// They are drawn, the locations lead to the exact points and are not listed a second time beside the symbol.
#[test]
fn the_io_point_texts_of_a_card_are_drawn_with_links_to_their_points() {
    let prj = card_with_points();
    let an = Analysis::build(&prj);
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, 0, &Opts::default());
    let at = |text: &str| d.texts.iter().filter(|t| t.1 == text).map(|t| t.0).collect::<Vec<_>>();
    assert_eq!((at("I0.0"), at("Start")), (vec![p(60., 85.)], vec![p(72., 85.)]));
    assert_eq!((at("I0.1"), at("Stop")), (vec![p(60., 90.)], vec![p(72., 90.)]));
    let s = &prj.pages[0].symbols[0];
    let def = prj.symbol(&s.sym).unwrap();
    let targets = symbol_targets(&prj, &an.index, 0, &def, s);
    assert_eq!(targets.iter().map(|t| (t.1, t.2)).collect::<Vec<_>>(), [(1, 12), (1, 11)]);
    assert!(targets[0].0.contains(p(108., 85.)) && targets[1].0.contains(p(108., 90.)));
}

/// The pins of a plug show their mating pins under the tag, the tag of the counterpart once in a row; uncoupled they
/// are drawn as before.
#[test]
fn the_mating_pins_of_a_counterpart_are_drawn_under_the_tag() {
    let mut prj = Project::default();
    let id = prj.new_id();
    prj.pages.push(crate::model::Page::new(id, "2", "", crate::model::PageKind::Schematic));
    // Pins 1 and 2 in a row, 3 on its own, 4 turned with its tag above the conductor.
    for (i, x, rot) in [(1u64, 60.0, 0), (2, 72.0, 0), (3, 140.0, 0), (4, 220.0, 1)] {
        prj.pages[0].symbols.push(SymbolInst { id: 10 + i, sym: "plug_m".into(), tag: "-A1-X1".into(), label: i.to_string(), pos: p(x, 100.0), rot, ..Default::default() });
        prj.pages[1].symbols.push(SymbolInst { id: 20 + i, sym: "plug_f".into(), tag: "-X5".into(), label: i.to_string(), pos: p(x, 100.0), ..Default::default() });
    }
    prj.next_id = 100;
    let drawn = |prj: &Project| {
        let mut d = Rec::default();
        let an = Analysis::build(prj);
        draw_page(&mut d, prj, &an.index, &an, 0, &Opts::default());
        d
    };
    let before = drawn(&prj);
    crate::plugs::couple(&mut prj, "-A1-X1", "-X5").unwrap();
    let after = drawn(&prj);
    let coupled = prj.clone();
    let place = |x: f32| crate::properties::position_from(&coupled, 1, p(x, 100.0), 0);
    let added: Vec<_> = after.texts.iter().filter(|t| !before.texts.contains(t)).cloned().collect();
    assert_eq!(added.iter().map(|t| t.1.clone()).collect::<Vec<_>>(), [format!("-X5 {}", place(60.0)), place(72.0), format!("-X5 {}", place(140.0)), format!("-X5 {}", place(220.0))]);
    assert_eq!((after.texts.len() - before.texts.len(), &after.link_symbols[..], after.page_links.iter().all(|l| l.2 == 1)), (4, &[21, 22, 23, 24][..], true));
    let tags: Vec<P> = after.texts.iter().filter(|t| t.1 == "-A1-X1").map(|t| t.0).collect();
    assert!((added[0].0 - tags[0] - p(0.0, 2.7)).len() < 0.01, "under the tag: {tags:?} {added:?}");
    assert!((added[3].0.y < tags[2].y) == (tags[2].y < 100.0), "away from the conductor: {tags:?} {added:?}");
    // The reference as a field of its own replaces it, and the switch hides it.
    let s = &mut prj.pages[0].symbols[2];
    s.props.push(PlacedProp { key: references::PROPERTY.into(), offset: p(10.0, 10.0), ..Default::default() });
    let moved = drawn(&prj);
    assert_eq!(moved.texts.iter().filter(|t| t.1 == format!("-X5 {}", place(140.0))).map(|t| t.0).collect::<Vec<_>>(), [p(150.0, 110.0)]);
    prj.pages[0].symbols[0].values.insert(references::DISPLAY_PROPERTY.into(), "Never".into());
    let hidden = drawn(&prj);
    assert!(!hidden.link_symbols.contains(&21) && hidden.texts.iter().any(|t| t.1 == format!("-X5 {}", place(72.0))), "the next pin of the row names the counterpart");
}

/// The reference to the mating pin goes where the tag of the placed symbol is, not where its symbol has the tag.
#[test]
fn the_mating_pin_follows_a_moved_tag() {
    let mut prj = Project::default();
    prj.pages.clear();
    for (sym, tag) in [("plug_m", "-A1-X1"), ("plug_f", "-X5")] {
        let id = prj.new_id();
        let mut page = crate::model::Page::new(id, tag, "", crate::model::PageKind::Schematic);
        page.symbols.push(SymbolInst { id: id + 10, sym: sym.into(), tag: tag.into(), label: "1".into(), pos: p(60.0, 100.0), ..Default::default() });
        prj.pages.push(page);
    }
    prj.next_id = 100;
    crate::plugs::couple(&mut prj, "-A1-X1", "-X5").unwrap();
    let drawn = |place: &dyn Fn(&mut SymbolInst)| {
        let mut prj = prj.clone();
        place(&mut prj.pages[0].symbols[0]);
        let mut d = Rec::default();
        let an = Analysis::build(&prj);
        draw_page(&mut d, &prj, &an.index, &an, 0, &Opts::default());
        let find = |start: &str| d.styled.iter().find(|t| t.1.starts_with(start)).map(|t| (t.0, t.2)).unwrap();
        let (at, style) = find("-X5 ");
        (find("-A1-X1").0, at, style, d.page_links)
    };
    // To the right, aligned left and larger: under it, with the link there.
    let set = crate::model::TextSettings { offset: Some(p(8.0, -15.0)), anchor: Some(Anchor::Left), size: Some(4.0), ..Default::default() };
    let texts = |set: crate::model::TextSettings| {
        drawn(&|s| {
            s.user_defined.texts.insert("TAG".into(), set.clone());
        })
    };
    let (tag, at, style, links) = texts(set.clone());
    assert_eq!((tag, style.h), (p(68.0, 85.0), Anchor::Left));
    assert!((at - p(68.0, 89.05)).len() < 0.01, "{at:?}");
    assert!(links.iter().any(|(a, b, page)| *page == 1 && a.x <= at.x && b.x > at.x && a.y < at.y && b.y > at.y), "{links:?}");
    // Turned upright: beside it, turned with it.
    let (tag, at, style, _) = texts(crate::model::TextSettings { angle: Some(90.0), ..set });
    assert_eq!(style.angle, 90.0);
    assert!((at - tag - p(4.05, 0.0)).len() < 0.01, "{tag:?} {at:?}");
    // Placed by the offset of the tag: under it too.
    let (tag, at, style, _) = drawn(&|s| s.tag_offset = Some(p(8.0, -15.0)));
    assert_eq!((tag.x, style.h), (68.0, Anchor::Left));
    assert!(tag.y > 85.0 && tag.y < 88.0 && at.x == 68.0 && at.y > tag.y && at.y - tag.y < 4.1, "{tag:?} {at:?}");
}

#[test]
fn a_device_box_with_corners_is_drawn_along_its_outline_with_its_tag_inside() {
    let mut prj = Project::default();
    // The notch is at the top left: the tag may not stand at the corner of the extent.
    let outline = [p(80.0, 40.0), p(120.0, 40.0), p(120.0, 100.0), p(40.0, 100.0), p(40.0, 68.0), p(80.0, 68.0)];
    crate::device_boxes::add_outline_box(&mut prj, 0, &outline, "-A1", "").unwrap();
    let an = Analysis::build(&prj);
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, 0, &Opts::default());
    for i in 0..6 {
        assert!(d.line_positions.contains(&(outline[i], outline[(i + 1) % 6])), "edge {i}");
    }
    assert!(!d.line_positions.contains(&(p(40.0, 40.0), p(120.0, 40.0))));
    let tag = d.texts.iter().find(|t| t.1 == "-A1").unwrap();
    assert!(crate::model::region::contains(&outline, tag.0), "{tag:?}");
    let dxf = crate::dxf::pages_dxf_with(&prj, &an, &[0], false);
    assert!(dxf.contains("-A1"));
    let svg = crate::svg::page_svg_with(&prj, &an, 0);
    assert!(svg.contains(">-A1</text>"));
}

#[test]
fn a_device_box_scales_its_texts_with_the_page_on_schematic_pages_only() {
    use crate::model::PageKind;
    let mut prj = Project::default();
    let id = crate::device_boxes::add_box(&mut prj, 0, p(40.0, 40.0), p(120.0, 100.0), "-A1", "Control module").unwrap();
    crate::device_boxes::place_point(&mut prj, 0, p(60.0, 40.0), 0, "", "L").unwrap();
    let size = |prj: &Project, text: &str| {
        let an = Analysis::build(prj);
        let mut d = Rec::default();
        draw_page(&mut d, prj, &an.index, &an, 0, &Opts::default());
        d.texts.iter().find(|t| t.1 == text).unwrap_or_else(|| panic!("{text}")).2
    };
    let (tag, text, pin) = (size(&prj, "-A1"), size(&prj, "Control module"), size(&prj, "L"));
    prj.pages[0].scale = 2.0;
    assert_eq!(size(&prj, "-A1"), tag, "a box of an older file keeps its texts");
    crate::device_boxes::set_scale_texts(&mut prj, 0, id, true).unwrap();
    assert_eq!((size(&prj, "-A1"), size(&prj, "Control module"), size(&prj, "L")), (tag / 2.0, text / 2.0, pin));
    prj.pages[0].kind = PageKind::Graphic;
    assert_eq!(size(&prj, "-A1"), tag, "a page that is no schematic keeps the size");
}

#[test]
fn a_legend_plate_is_as_wide_as_its_drawn_text() {
    let mut prj = Project::default();
    let text = "MAIN AMMETER WWWW";
    prj.devices.entry("-P99".into()).or_default().values.insert("device.legend".into(), text.into());
    let mut e = Enclosure::default();
    e.items.push(PanelItem { id: 1, kind: ItemKind::Device, face: Face::Door, tag: "-P99".into(), x: 300.0, y: 300.0, w: 29.0, h: 29.0, ..Default::default() });
    let mut d = Rec::default();
    draw_legend_plates(&mut d, &prj, &e, Face::Door, p(0.0, 0.0), 0.1, LEGEND_TEXT);
    let (a, b) = d.rects[0];
    let drawn = crate::text::drawn_width(text, LEGEND_TEXT, false);
    assert!((b.x - a.x).abs() > drawn + 1.0, "{} for a text of {drawn}", (b.x - a.x).abs());
}

/// A page with a function text, free texts and a description in a project shown in `display`.
fn in_display_languages(display: &[&str]) -> Project {
    let mut prj = Project::default();
    prj.languages.targets = vec!["de".into(), "fr".into()];
    prj.languages.display = display.iter().map(|l| l.to_string()).collect();
    for (line, de, fr) in [("Pump", "Pumpe", "Pompe"), ("Cooling", "Kuehlung", "Refroidissement"), ("Page {page.name}", "Seite {page.name}", "Feuille {page.name}"), ("K1", "WRONG", "WRONG")] {
        prj.languages.set(line, "de", de);
        prj.languages.set(line, "fr", fr);
    }
    let page = &mut prj.pages[0];
    page.name = "7".into();
    page.description = "Cooling".into();
    page.symbols.push(SymbolInst { id: 10, sym: "coil".into(), pos: p(100., 100.), tag: "K1".into(), function_text: "Pump".into(), ..Default::default() });
    page.texts.push(TextItem { id: 11, pos: p(200., 100.), text: "Pump".into(), size: 3., ..Default::default() });
    page.texts.push(TextItem { id: 12, pos: p(200., 150.), text: "Pump".into(), languages: PropLanguages::One("fr".into()), ..Default::default() });
    page.texts.push(TextItem { id: 13, pos: p(200., 180.), text: "Page {page.name}".into(), ..Default::default() });
    prj
}

fn page_in_languages(prj: &Project) -> Rec {
    let mut d = Rec::default();
    draw_page(&mut d, prj, &Index::build(prj), &Analysis::build(prj), 0, &Opts::default());
    d
}

#[test]
fn a_page_shows_two_display_languages_stacked_in_their_order() {
    let at = |d: &Rec, x: f32, y: std::ops::Range<f32>| -> Vec<(String, f32)> { d.texts.iter().filter(|t| t.0.x == x && y.contains(&t.0.y)).map(|t| (t.1.clone(), t.0.y)).collect() };
    let names = |v: Vec<(String, f32)>| v.into_iter().map(|t| t.0).collect::<Vec<_>>();
    for (display, pump, sheet, cooling) in [
        (&[][..], &["Pump"][..], &["Page 7"][..], &["Cooling"][..]),
        (&["de", "fr"], &["Pumpe", "Pompe"], &["Seite 7", "Feuille 7"], &["Kuehlung", "Refroidissement"]),
        (&["fr", "de"], &["Pompe", "Pumpe"], &["Feuille 7", "Seite 7"], &["Refroidissement", "Kuehlung"]),
    ] {
        let d = page_in_languages(&in_display_languages(display));
        let free = at(&d, 200., 95.0..140.0);
        assert_eq!(names(free.clone()), pump, "{display:?}");
        assert!(free.windows(2).all(|w| (w[1].1 - w[0].1 - 3. * text::LINE).abs() < 1e-3), "one line below the other");
        assert_eq!(names(at(&d, 200., 145.0..170.0)), ["Pompe"], "the text limited to French");
        assert_eq!(names(at(&d, 200., 175.0..200.0)), sheet, "a text with a special text");
        // The function text in the tag block and the description in the title block.
        let block: Vec<&str> = d.texts.iter().filter(|t| t.0.x != 200. && pump.contains(&t.1.as_str())).map(|t| t.1.as_str()).collect();
        assert_eq!(block, pump);
        assert_eq!(d.texts.iter().filter(|t| cooling.contains(&t.1.as_str())).map(|t| t.1.as_str()).collect::<Vec<_>>(), cooling);
        assert!(d.texts.iter().any(|t| t.1 == "K1") && !d.texts.iter().any(|t| t.1 == "WRONG"), "a device tag is never translated");
    }
}

#[test]
fn stacked_languages_turn_with_their_text_and_its_area_covers_them() {
    let mut prj = in_display_languages(&["de", "fr"]);
    prj.pages[0].texts[0] = TextItem { angle: 90., align: Anchor::Center, valign: VAnchor::Middle, ..prj.pages[0].texts[0].clone() };
    let mut d = Rec::default();
    let t = &prj.pages[0].texts[0];
    draw_text_item(&mut d, &prj, 0, t, Ink::Text);
    assert_eq!(d.texts.iter().map(|t| t.1.as_str()).collect::<Vec<_>>(), ["Pumpe", "Pompe"]);
    let half = 3. * text::LINE / 2.;
    assert!(d.texts[0].0.dist(p(200. - half, 100.)) < 1e-3 && d.texts[1].0.dist(p(200. + half, 100.)) < 1e-3, "{:?}", d.texts);
    assert!(d.styled.iter().all(|s| s.2.angle == 90. && s.2.h == Anchor::Center));
    let area = text_bounds(&prj, 0, t);
    assert!(d.texts.iter().all(|t| area.contains(t.0)));
}

#[test]
fn a_function_text_field_of_a_symbol_shows_the_languages_on_lines_of_their_own() {
    let prj = in_display_languages(&["de", "fr"]);
    for angle in [None, Some(0.)] {
        let def = SymbolDef { prims: vec![Prim::Field { kind: FieldKind::FunctionText, pos: p(5., 0.), size: 2., anchor: Anchor::Left, angle }], show_tag: false, ..(*prj.symbol("coil").unwrap()).clone() };
        let mut d = Rec::default();
        let s = &prj.pages[0].symbols[0];
        draw_page_symbol(&mut d, &prj, &Index::build(&prj), 0, false, true, false, &def, s, Ink::Line);
        let lines: Vec<(&str, P)> = d.texts.iter().filter(|t| t.1.starts_with('P')).map(|t| (t.1.as_str(), t.0)).collect();
        assert_eq!(lines, [("Pumpe", p(105., 100.)), ("Pompe", p(105., 100. + 2. * text::LINE))], "{angle:?}");
    }
}

#[test]
fn report_headings_and_texts_are_in_the_display_languages() {
    let mut reg = crate::ext::Registry::default();
    reg.report("device_list", "Device list", |_: &Project, _: &Analysis| {
        let mut t = crate::table::Table::new(["Device", "Function text"]);
        t.push(vec!["K1".into(), "Pump".into()], None);
        Ok(t)
    });
    let mut prj = in_display_languages(&["de", "fr"]);
    prj.pages[0] = Page::new(5, "1", "", PageKind::Report(crate::model::ReportKind::DeviceList.into()));
    let shown = |prj: &Project| {
        let mut an = Analysis::build(prj);
        an.set_reports(reg.reports.clone());
        let mut d = Rec::default();
        draw_page(&mut d, prj, &Index::build(prj), &an, 0, &Opts::default());
        d
    };
    let d = shown(&prj);
    let at = |text: &str| d.texts.iter().find(|t| t.1 == text).unwrap_or_else(|| panic!("no {text}: {:?}", d.texts)).0;
    use openecraft_i18n::{translate, Lang};
    for heading in ["Device list", "Function text"] {
        let (de, fr) = (at(translate(heading, Lang::De)), at(translate(heading, Lang::Fr)));
        assert!(de.x == fr.x && de.y < fr.y, "{heading}: {de:?} {fr:?}");
    }
    assert!(at("Pumpe / Pompe").y > at(translate("Function text", Lang::Fr)).y, "the table starts below its headings");
    assert_eq!(at("K1").y, at("Pumpe / Pompe").y);
    assert!(!d.texts.iter().any(|t| t.1 == "WRONG"));
    prj.languages.display.clear();
    assert!(shown(&prj).texts.iter().any(|t| t.1 == "Pump"));
}

#[test]
fn a_report_shows_the_texts_of_the_part_of_a_row_in_the_display_languages() {
    let mut reg = crate::ext::Registry::default();
    reg.report("device_list", "Device list", |prj: &Project, _: &Analysis| {
        let mut t = crate::table::Table::new(["Part number", "Description"]);
        for (cell, number) in [("A", "A"), ("2× B", "B"), ("C", "C")] {
            t.push(vec![cell.into(), crate::parts::shown_part(prj, number).unwrap().description.clone()], None);
        }
        t.push(vec!["A".into(), "Cooling".into()], None);
        Ok(t)
    });
    let mut prj = in_display_languages(&["de", "fr"]);
    // Two parts of one description have texts of their own; one without takes the dictionary.
    let part = |number: &str, texts: &[(&str, &str)]| crate::parts::Part { number: number.into(), description: "Pump".into(), descriptions: texts.iter().map(|(l, t)| (l.to_string(), t.to_string())).collect(), ..Default::default() };
    prj.parts = vec![part("A", &[("de", "Tauchpumpe"), ("fr", "Pompe immergee")]), part("B", &[("de", "Kreiselpumpe")]), part("C", &[])];
    prj.pages[0] = Page::new(5, "1", "", PageKind::Report(crate::model::ReportKind::DeviceList.into()));
    let mut an = Analysis::build(&prj);
    an.set_reports(reg.reports.clone());
    let table = crate::report_blocks::page_table(&prj, &an, 0).unwrap();
    let texts: Vec<&str> = table.rows.iter().map(|r| r[1].as_str()).collect();
    assert_eq!(texts, ["Tauchpumpe / Pompe immergee", "Kreiselpumpe / Pompe", "Pumpe / Pompe", "Kuehlung / Refroidissement"]);
}

#[test]
fn the_function_texts_a_symbol_shows_of_other_functions_are_in_the_display_languages() {
    let mut prj = card_with_points();
    prj.languages = in_display_languages(&["de", "fr"]).languages;
    prj.pages[1].symbols[1].function_text = "Pump".into();
    let point = &mut prj.pages[1].symbols[0];
    point.function_text = "Cooling".into();
    point.props.push(crate::model::PlacedProp { key: "function.automatic_text".into(), offset: p(20., 0.), ..Default::default() });
    let texts = |page: usize| {
        let mut d = Rec::default();
        let an = Analysis::build(&prj);
        draw_page(&mut d, &prj, &an.index, &an, page, &Opts::default());
        d.texts.into_iter().map(|t| t.1).collect::<Vec<_>>()
    };
    let card = texts(0);
    for text in ["Pumpe", "Pompe", "Kuehlung", "Refroidissement", "I0.0"] {
        assert!(card.iter().any(|t| t == text), "{text}: {card:?}");
    }
    assert!(!card.iter().any(|t| t == "Pump"), "{card:?}");
    // The function text in the tag block and the automatic one placed at the symbol.
    let points = texts(1);
    assert_eq!(points.iter().filter(|t| *t == "Refroidissement").count(), 2, "{points:?}");
}

#[test]
fn a_text_limited_to_a_language_is_filled_in_that_language_in_output_in_another() {
    let mut prj = in_display_languages(&["de", "fr"]);
    prj.pages[0].texts = [(20, PropLanguages::One("fr".into())), (21, PropLanguages::Neutral), (22, PropLanguages::Source), (23, PropLanguages::One("en".into()))]
        .map(|(id, languages)| TextItem { id, text: "{page.description}".into(), languages, ..Default::default() })
        .into();
    let shown = |prj: &Project| (0..4).map(|i| text_shown(prj, 0, &prj.pages[0].texts[i])).collect::<Vec<_>>();
    assert_eq!(shown(&prj), ["Refroidissement", "Cooling", "Kuehlung\nRefroidissement", "Cooling"]);
    assert_eq!(shown(&crate::translation::translated(&prj, "de")), ["Refroidissement", "Cooling", "Kuehlung", "Cooling"]);
}

/// Pages name their group, and the panes ask the report, in the language of the user interface.
#[test]
fn a_report_page_keeps_its_group_and_its_table_with_display_languages() {
    use openecraft_i18n::{tr, with_lang, Lang};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    let runs = Arc::new(AtomicUsize::new(0));
    let mut reg = crate::ext::Registry::default();
    let count = runs.clone();
    reg.report("device_list", "Device list", move |_: &Project, _: &Analysis| {
        count.fetch_add(1, Ordering::Relaxed);
        let mut t = crate::table::Table::new(["Type", "Device"]);
        t.push(vec![tr("Cover").into(), "K1".into()], None);
        t.push(vec![tr("Report").into(), "K2".into()], None);
        Ok(t)
    });
    let mut prj = in_display_languages(&["de", "en"]);
    let kind = crate::model::ReportKind::DeviceList;
    prj.pages[0] = Page::new(5, "1", "", PageKind::Report(kind.into()));
    with_lang(Lang::En, || {
        prj.pages[0].report = Some(crate::model::report_blocks::ReportPart { group: Some(tr("Cover").into()), ..Default::default() });
        let mut an = Analysis::build(&prj);
        an.set_reports(reg.reports.clone());
        let drawn = |prj: &Project| {
            let mut d = Rec::default();
            draw_page(&mut d, prj, &an.index, &an, 0, &Opts::default());
            d.texts.into_iter().map(|t| t.1).collect::<Vec<_>>()
        };
        let live = drawn(&prj);
        assert!(live.iter().any(|t| t == "K1") && !live.iter().any(|t| t == "K2"), "{live:?}");
        assert!(live.iter().any(|t| t == openecraft_i18n::translate("Device", Lang::De)), "the headings are in the first display language: {live:?}");
        for _ in 0..3 {
            an.report(&prj, kind);
            drawn(&prj);
        }
        assert_eq!(runs.load(Ordering::Relaxed), 1, "the pane and the page share the table");
        // A frozen page keeps what it shows.
        let table = crate::report_blocks::page_table(&prj, &an, 0);
        prj.pages[0].report.as_mut().unwrap().frozen = table;
        assert_eq!(drawn(&prj), live);
    });
}

#[test]
fn dashed_circles_ellipses_and_arcs_keep_their_gaps() {
    let shape = |kind| Shape { kind, a: p(0.0, 0.0), b: p(10.0, 6.0), sweep: 270.0, ..Default::default() };
    for kind in [ShapeKind::Circle, ShapeKind::Ellipse, ShapeKind::Arc] {
        for (name, longest) in [("dashed", 1.5), ("dash_dot", 6.0)] {
            let mut s = shape(kind);
            graphics::set_shape_line_type(&mut s, name, &[]);
            let mut draw = Rec::default();
            draw_shape(&mut draw, &s, Ink::Line);
            // Strokes across the short steps of the curve, not a pattern that starts anew at each step and closes its gaps.
            assert!(draw.lines.is_empty(), "{kind:?} {name}");
            let (strokes, (pts, closed)) = (stroke_lengths(&draw), graphics::outline(&s));
            let around = pts.windows(2).map(|w| w[0].dist(w[1])).sum::<f32>() + if closed { pts[0].dist(pts[pts.len() - 1]) } else { 0.0 };
            assert!(strokes.len() > 3 && strokes.iter().all(|l| *l < longest + 0.01), "{kind:?} {name} {strokes:?}");
            assert!(strokes.iter().sum::<f32>() < around * 0.8, "{kind:?} {name}");
        }
    }
}

#[test]
fn a_shape_of_a_page_is_filled_in_its_own_colour_with_or_without_its_outline() {
    let (red, blue) = ([255, 0, 0], [0, 0, 255]);
    let drawn = |s: &Shape, ink| {
        let mut d = Painted::default();
        draw_shape(&mut d, s, ink);
        d.0
    };
    let own = Shape { kind: ShapeKind::Polygon, pts: vec![p(0.0, 0.0), p(8.0, 0.0), p(8.0, 8.0)], fill: true, fill_color: Some(blue), width: 0.5, ..Default::default() };
    let outline = ("outline", 0.5, Ink::Color(red));
    assert_eq!(drawn(&own, Ink::Color(red)), [("fill", 0.0, Ink::Color(blue)), outline]);
    assert_eq!(drawn(&Shape { fill_color: None, ..own.clone() }, Ink::Color(red)), [("fill", 0.0, Ink::Color(red)), outline]);
    assert!(drawn(&own, Ink::Selected).iter().all(|x| x.2 == Ink::Selected), "a highlight takes both");
    assert_eq!(drawn(&Shape { no_stroke: true, ..own.clone() }, Ink::Color(red)), [("fill", 0.0, Ink::Color(blue))]);
    assert_eq!(drawn(&Shape { no_stroke: true, fill: false, ..own }, Ink::Color(red)), [outline], "without a fill the outline stays");
}

#[test]
fn a_contact_with_a_symbol_of_the_project_is_no_reserve_as_well() {
    use crate::parts::{FnKind, FunctionTemplate, Part};
    let mut prj = Project::default();
    let sym = |id: u64, key: &str, x: f32, pins: [&str; 2]| SymbolInst { id, sym: key.into(), pos: p(x, 100.0), tag: "-K1".into(), pins: pins.map(String::from).to_vec(), ..Default::default() };
    prj.pages[0].symbols.extend([sym(1, "coil", 200.0, ["A1", "A2"]), sym(2, "no", 40.0, ["13", "14"])]);
    let functions = [(FnKind::Coil, "A1 A2"), (FnKind::No, "13 14"), (FnKind::No, "33 34")].map(|(kind, pins)| FunctionTemplate::new(kind, pins));
    prj.parts.push(Part { number: "K".into(), functions: functions.to_vec(), ..Default::default() });
    prj.devices.entry("-K1".into()).or_default().parts.push(crate::model::PartRef { number: "K".into(), count: 1, ..Default::default() });
    let rows = |prj: &Project| image_of(prj, 1).unwrap().rows.into_iter().map(|r| (r.left, r.reference.is_some())).collect::<Vec<_>>();
    let expected = [("13".to_string(), true), ("33".to_string(), false)];
    assert_eq!(rows(&prj), expected);
    prj.symbols.push(crate::symlib::UserSymbol { key: "user:contact".into(), func: Func::Aux(ContactKind::No), pins: vec![Default::default(); 2], ..Default::default() });
    prj.pages[0].symbols[1].sym = "user:contact".into();
    assert_eq!(rows(&prj), expected);
}

#[test]
fn placed_faces_stand_where_and_as_large_as_they_are_set() {
    let mut prj = crate::sample::demo_project();
    let pi = prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    let texts = |prj: &Project| {
        let an = Analysis::build(prj);
        let mut d = Rec::default();
        draw_page(&mut d, prj, &an.index, &an, pi, &Opts::default());
        d.texts.iter().map(|t| (t.0, t.1.clone())).collect::<Vec<(P, String)>>()
    };
    let at = |t: &[(P, String)], s: &str| t.iter().find(|(_, x)| x.starts_with(s)).map(|(q, _)| *q).unwrap_or_else(|| panic!("no {s} in {t:?}"));
    // Placed where the page drew them, the views stay there.
    let before = at(&texts(&prj), "Mounting plate");
    prj.pages[pi].mounting_views = mounting_views(&prj, pi);
    let after = at(&texts(&prj), "Mounting plate");
    assert!((before.x - after.x).abs() < 0.2 && (before.y - after.y).abs() < 0.2, "{before:?} {after:?}");
    // The top above the bottom, the bottom at another scale; both without items.
    let area = crate::frame::of_page(&prj, pi).area();
    prj.pages[pi].mounting_views = vec![
        FaceView { face: Face::Roof, at: [200.0, 60.0], scale: 10.0, ..FaceView::default() },
        FaceView { face: Face::Bottom, at: [200.0, 150.0], scale: 20.0, ..FaceView::default() },
    ];
    let t = texts(&prj);
    let (top, bottom) = (t.iter().find(|x| x.1.ends_with("1:10")).unwrap().0, t.iter().find(|x| x.1.ends_with("1:20")).unwrap().0);
    assert!((top.x - area.min.x - 200.0).abs() < 0.1 && (bottom.x - top.x).abs() < 0.1 && top.y < bottom.y, "{top:?} {bottom:?}");
    assert!(!t.iter().any(|x| x.1 == "Mounting plate"));
}

/// A mounting layout page of the enclosure 2 that shows its plate alone.
fn plate(scale: f32) -> FaceView {
    FaceView { face: Face::Plate, scale, ..FaceView::default() }
}

fn plate_page() -> Page {
    let mut page = Page::new(1, "1", "", PageKind::Mounting(2));
    page.mounting_face = Some(Face::Plate);
    page
}

#[test]
fn a_region_of_a_face_shows_only_what_lies_in_it() {
    let mut prj = crate::sample::demo_project();
    let pi = prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    let PageKind::Mounting(id) = prj.pages[pi].kind else { unreachable!() };
    let e = prj.layout.enclosures.iter().find(|e| e.id == id).unwrap().clone();
    let it = e.items.iter().find(|i| i.face == Face::Plate && i.kind == ItemKind::Device && !i.tag.is_empty()).unwrap();
    let m = e.face_offset(Face::Plate);
    // The device alone, at 1 : 2.
    let region = [it.x + m.x, it.y + m.y, it.w, it.h];
    let view = FaceView { face: Face::Plate, at: [150.0, 100.0], scale: 2.0, region: Some(region), ..FaceView::default() };
    prj.pages[pi].mounting_views = vec![view.clone()];
    let r = placed_view_rects(&prj, pi)[0];
    assert!((r.width() - it.w / 2.0).abs() < 0.1 && (r.height() - it.h / 2.0).abs() < 0.1, "{r:?}");
    let all = numbered_tags(&prj, &[(&e, &plate(100.0))]).0.len();
    let some = numbered_tags(&prj, &[(&e, &FaceView { scale: 100.0, ..view.clone() })]).0;
    assert!(some.contains_key(&it.id) && some.len() < all, "{} of {all}", some.len());
    // Out of the face it is held to it.
    let out = view_part(&e, &FaceView { region: Some([-50.0, 1e6, 1e6, 0.0]), ..view });
    assert!(out.min.x == 0.0 && out.max.x <= e.view_size(Face::Plate).0 && out.height() >= 1.0, "{out:?}");
}

#[test]
fn neighbouring_cabinets_stand_beside_each_other_on_one_page() {
    let mut prj = crate::sample::demo_project();
    let pi = prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    let kind = prj.pages[pi].kind;
    let first = prj.layout.enclosures.iter().find(|e| Some(e.id) == kind.enclosure()).unwrap().clone();
    let mut second = Enclosure { id: prj.new_id(), name: "+CAB2".into(), ..first.clone() };
    second.height -= 200.0;
    second.items.clear();
    prj.layout.enclosures.push(second.clone());
    let plate = FaceView { face: Face::Plate, at: [100.0, 110.0], scale: 20.0, ..FaceView::default() };
    let next = next_face_view(&prj, kind, std::slice::from_ref(&plate), &second, Face::Plate);
    prj.pages[pi].mounting_views = vec![plate, next.clone()];
    let r = placed_view_rects(&prj, pi);
    assert!((r[0].max.x - r[1].min.x).abs() < 0.01 && (r[0].max.y - r[1].max.y).abs() < 0.01, "{r:?}");
    // Where a view stands already it goes right of all.
    let again = next_face_view(&prj, kind, &[prj.pages[pi].mounting_views[0].clone(), FaceView { enclosure: None, face: Face::Door, ..next }], &second, Face::Plate);
    assert!(again.at[0] > r[1].max.x, "{again:?}");
    let texts = |prj: &Project| {
        let an = Analysis::build(prj);
        let mut d = Rec::default();
        draw_page(&mut d, prj, &an.index, &an, pi, &Opts::default());
        d.texts.iter().map(|t| t.1.clone()).collect::<Vec<_>>()
    };
    let t = texts(&prj);
    assert!(t.iter().any(|x| x.starts_with("+CAB2  -  ")) && t.iter().any(|x| x.starts_with(&format!("{}  -  ", first.name))), "{t:?}");
    // An enclosure that is gone leaves a note.
    prj.layout.enclosures.pop();
    assert!(texts(&prj).iter().any(|x| x == "Enclosure not found"));
}

#[test]
fn a_view_without_numbers_shows_the_tags_on_the_small_devices() {
    let mut prj = crate::sample::demo_project();
    let pi = prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    prj.pages[pi].mounting_views = vec![FaceView { face: Face::Plate, at: [150.0, 100.0], scale: 50.0, ..FaceView::default() }];
    let e = prj.layout.enclosures.iter().find(|e| Some(e.id) == prj.pages[pi].kind.enclosure()).unwrap().clone();
    let (_, list) = numbered_tags(&prj, &[(&e, &plate(50.0))]);
    assert!(!list.is_empty());
    let texts = |prj: &Project| {
        let an = Analysis::build(prj);
        let mut d = Rec::default();
        draw_page(&mut d, prj, &an.index, &an, pi, &Opts::default());
        d.texts.iter().map(|t| t.1.clone()).collect::<Vec<_>>()
    };
    let numbered = format!("1  {}", list[0]);
    assert!(texts(&prj).contains(&numbered), "the legend");
    prj.pages[pi].mounting_views[0].own_tags = true;
    let t = texts(&prj);
    assert!(!t.contains(&numbered) && list.iter().all(|tag| t.contains(tag)), "{t:?}");
    // A height of the view's own holds for every tag that fits.
    prj.pages[pi].mounting_views[0].own_tags = false;
    prj.pages[pi].mounting_views[0].tag_height = Some(5.0);
    prj.pages[pi].mounting_views[0].scale = 2.0;
    let an = Analysis::build(&prj);
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, pi, &Opts::default());
    let (numbers, _) = numbered_tags(&prj, &[(&e, &FaceView { tag_height: Some(5.0), ..plate(2.0) })]);
    let it = e.items.iter().find(|i| i.face == Face::Plate && i.kind == ItemKind::Device && i.terminal.is_empty() && !i.tag.is_empty() && i.label.is_auto() && !numbers.contains_key(&i.id)).unwrap();
    let tag = PageTags::page(None).text(&prj, &e, it);
    assert!(d.texts.iter().any(|t| t.1 == tag && t.2 == 5.0), "{tag}");
    // A narrow device has its tag upright, and never larger than it.
    let (size, angle) = PageTags::default().fitted("-XDI01", 2.0, (2.0, 12.0));
    assert!(angle == 90.0 && size <= 2.0 && text_width("-XDI01", size) <= 12.0);
}

#[test]
fn a_placed_view_has_a_title_above_and_a_text_below() {
    let mut prj = crate::sample::demo_project();
    let pi = prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    let texts = |prj: &Project| {
        let an = Analysis::build(prj);
        let mut d = Rec::default();
        draw_page(&mut d, prj, &an.index, &an, pi, &Opts::default());
        d.texts
    };
    let view = FaceView { face: Face::Roof, at: [200.0, 80.0], scale: 10.0, ..FaceView::default() };
    prj.pages[pi].mounting_views = vec![view.clone()];
    assert!(texts(&prj).iter().any(|t| t.1 == "Roof"));
    prj.pages[pi].mounting_views = vec![FaceView { title: Some("From above".into()), title_below: "Without glands".into(), ..view.clone() }];
    let (t, r) = (texts(&prj), placed_view_rects(&prj, pi)[0]);
    let y = |s: &str| t.iter().find(|x| x.1 == s).unwrap().0.y;
    assert!(y("From above") < r.min.y && y("Without glands") > r.max.y && !t.iter().any(|x| x.1 == "Roof"));
    prj.pages[pi].mounting_views = vec![FaceView { title: Some(String::new()), ..view }];
    assert!(!texts(&prj).iter().any(|t| t.1 == "Roof"), "no title");
}

#[test]
fn a_placed_view_shows_only_what_is_wanted() {
    let mut prj = crate::sample::demo_project();
    let pi = prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    let drawn = |prj: &Project| {
        let an = Analysis::build(prj);
        let mut d = Rec::default();
        draw_page(&mut d, prj, &an.index, &an, pi, &Opts::default());
        (d.texts.iter().map(|t| t.1.clone()).collect::<Vec<_>>(), d.lines.len())
    };
    let view = FaceView { face: Face::Plate, at: [150.0, 110.0], scale: 5.0, own_tags: true, ..FaceView::default() };
    let mut show = |v: FaceView| {
        prj.pages[pi].mounting_views = vec![v];
        drawn(&prj)
    };
    let all = show(view.clone());
    let e = crate::sample::demo_project().layout.enclosures.iter().find(|e| e.items.iter().any(|i| i.face == Face::Door)).unwrap().clone();
    let device = e.items.iter().find(|i| i.face == Face::Plate && i.kind == ItemKind::Device && !i.tag.is_empty()).unwrap();
    let tag = PageTags::page(None).text(&Project::default(), &e, device);
    assert!(all.0.contains(&tag), "{tag}: {:?}", all.0);
    assert!(!show(FaceView { hide_tags: true, ..view.clone() }).0.contains(&tag));
    let without = show(FaceView { hide_devices: true, ..view.clone() });
    assert!(!without.0.contains(&tag));
    assert!(show(FaceView { hide_devices: true, hide_profiles: true, ..view.clone() }).1 < without.1);
    assert!(show(FaceView { door_outline: true, ..view }).1 > all.1);
}

#[test]
fn a_detail_is_framed_with_its_letter_in_the_view_it_enlarges() {
    let mut prj = crate::sample::demo_project();
    let pi = prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    prj.pages[pi].mounting_views = vec![FaceView { face: Face::Plate, at: [100.0, 110.0], scale: 10.0, ..FaceView::default() }];
    let detail = detail_view(&prj, pi, 0, [100.0, 100.0, 200.0, 150.0]).unwrap();
    assert!(detail.independent && detail.detail == "A" && detail.scale == 4.0);
    prj.pages[pi].mounting_views.push(detail);
    assert_eq!(detail_view(&prj, pi, 0, [0.0, 0.0, 50.0, 50.0]).unwrap().detail, "B");
    let an = Analysis::build(&prj);
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, pi, &Opts::default());
    let rects = placed_view_rects(&prj, pi);
    let framed = rects[0].min + p(10.0, 10.0);
    assert!(d.texts.iter().any(|t| t.1 == "A" && t.0.dist(framed + p(3.0, 3.0)) < 0.1), "the letter at the region");
    assert!(d.texts.iter().any(|t| t.1.starts_with("A  -  ") && t.1.contains("1:4")), "the title of the detail");
    // Another face has no region of this one.
    prj.pages[pi].mounting_views[1].show(None, Face::Roof);
    assert!(prj.pages[pi].mounting_views[1].detail.is_empty());
}

#[test]
fn the_legend_of_placed_views_stands_where_it_is_put() {
    let mut prj = crate::sample::demo_project();
    let pi = prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    assert!(placed_legend(&prj, pi).is_some(), "the legend of the automatic places can be put elsewhere too");
    prj.pages[pi].mounting_views = vec![FaceView { face: Face::Plate, at: [150.0, 100.0], scale: 50.0, ..FaceView::default() }];
    let (_, right) = placed_legend(&prj, pi).unwrap();
    prj.pages[pi].tag_legend_at = Some([20.0, 60.0]);
    let (at, r) = placed_legend(&prj, pi).unwrap();
    assert!(at == [20.0, 60.0] && r.max.x < right.min.x, "{r:?} {right:?}");
    prj.pages[pi].mounting_views[0].own_tags = true;
    assert!(placed_legend(&prj, pi).is_none());
}

#[test]
fn the_labels_of_a_region_stay_inside_it() {
    let mut prj = crate::sample::demo_project();
    let pi = prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    let id = prj.pages[pi].kind.enclosure().unwrap();
    let duct = prj.layout.enclosures.iter().find(|e| e.id == id).unwrap().items.iter().find(|i| i.face == Face::Plate && i.kind == ItemKind::Duct && i.w > 300.0).unwrap().clone();
    let e = prj.layout.enclosures.iter().find(|e| e.id == id).unwrap();
    let m = panel::EnclosureExt::face_offset(e, Face::Plate);
    // The left third of a duct, whose label stands at its middle.
    let region = [duct.x + m.x, duct.y + m.y - 20.0, duct.w / 3.0, duct.h + 40.0];
    prj.pages[pi].mounting_views = vec![FaceView { face: Face::Plate, at: [150.0, 100.0], scale: 2.0, region: Some(region), ..FaceView::default() }];
    let an = Analysis::build(&prj);
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, pi, &Opts::default());
    let r = placed_view_rects(&prj, pi)[0];
    let label = d.texts.iter().find(|t| t.1.contains("L = ")).expect("the label of the duct");
    let half = text_width(&label.1, label.2) / 2.0;
    assert!(label.0.x - half >= r.min.x - 0.1 && label.0.x + half <= r.max.x + 0.1, "{label:?} {r:?}");
}

#[test]
fn enclosure_info_and_scale_can_be_left_out() {
    let mut prj = crate::sample::demo_project();
    let pi = prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    let texts = |prj: &Project| {
        let an = Analysis::build(prj);
        let mut d = Rec::default();
        draw_page(&mut d, prj, &an.index, &an, pi, &Opts::default());
        d.texts.iter().map(|t| t.1.clone()).collect::<Vec<_>>()
    };
    let e = prj.layout.enclosures.iter().find(|e| Some(e.id) == prj.pages[pi].kind.enclosure()).unwrap().clone();
    let size = format!("{:.0} x {:.0} x {:.0} mm", e.width, e.height, e.depth);
    let placed = mounting_views(&prj, pi);
    for views in [Vec::new(), placed] {
        prj.pages[pi].mounting_views = views;
        (prj.pages[pi].hide_enclosure_info, prj.pages[pi].hide_scale) = (false, false);
        assert!(texts(&prj).iter().any(|t| t.contains(&size) && t.contains("Scale 1:")));
        // Without the line the titles name the scale.
        prj.pages[pi].hide_enclosure_info = true;
        let t = texts(&prj);
        assert!(!t.iter().any(|t| t.contains(&size)) && t.iter().any(|t| t.contains("Scale 1:")), "{t:?}");
        prj.pages[pi].hide_scale = true;
        assert!(!texts(&prj).iter().any(|t| t.contains("Scale 1:")));
    }
}

#[test]
fn one_face_alone_keeps_its_region_when_its_view_is_placed() {
    let mut prj = crate::sample::demo_project();
    let pi = prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    prj.pages[pi].mounting_face = Some(Face::Plate);
    let views = mounting_views(&prj, pi);
    assert_eq!(views.len(), 1);
    let e = view_enclosure(&prj, prj.pages[pi].kind, &views[0]).unwrap();
    let shown = view_part(e, &views[0]);
    let whole = e.view_size(Face::Plate);
    assert!(views[0].region.is_some() && shown.width() <= whole.0 && shown.height() <= whole.1);
    let before = placed_view_rects(&prj, pi);
    prj.pages[pi].mounting_views = views;
    assert_eq!(before, placed_view_rects(&prj, pi));
}

#[test]
fn a_label_without_room_in_the_region_is_left_out() {
    let mut prj = crate::sample::demo_project();
    let pi = prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    let id = prj.pages[pi].kind.enclosure().unwrap();
    let e = prj.layout.enclosures.iter().find(|e| e.id == id).unwrap().clone();
    let duct = e.items.iter().find(|i| i.face == Face::Plate && i.kind == ItemKind::Duct && i.w > 300.0).unwrap();
    let m = e.face_offset(Face::Plate);
    let region = [duct.x + m.x + 10.0, duct.y + m.y - 5.0, 30.0, 80.0];
    prj.pages[pi].mounting_views = vec![FaceView { face: Face::Plate, at: [150.0, 100.0], scale: 4.0, region: Some(region), ..FaceView::default() }];
    let r = placed_view_rects(&prj, pi)[0];
    let an = Analysis::build(&prj);
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, pi, &Opts::default());
    let inside: Vec<_> = d.texts.iter().filter(|t| r.contains(t.0)).collect();
    assert!(inside.iter().all(|t| text_width(&t.1, t.2) <= r.width().max(r.height())), "{inside:?}");
    assert!(!inside.iter().any(|t| t.1.contains("40 ")), "{inside:?}");
}

#[test]
fn the_label_of_a_rail_keeps_off_the_devices_in_a_part_of_a_face() {
    let mut prj = crate::sample::demo_project();
    let pi = prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    let id = prj.pages[pi].kind.enclosure().unwrap();
    let e = prj.layout.enclosures.iter().find(|e| e.id == id).unwrap().clone();
    let k1 = e.items.iter().find(|i| i.tag == "-K1").unwrap();
    let m = e.face_offset(Face::Plate);
    // The free end of the rail lies outside the part shown for the most.
    let region = [k1.x + m.x - 15.0, k1.y + m.y - 20.0, 230.0, 140.0];
    let scale = 2.0;
    prj.pages[pi].mounting_views = vec![FaceView { face: Face::Plate, at: [150.0, 100.0], scale, region: Some(region), ..FaceView::default() }];
    let corner = placed_view_rects(&prj, pi)[0].min;
    let an = Analysis::build(&prj);
    let mut d = Rec::default();
    draw_page(&mut d, &prj, &an.index, &an, pi, &Opts::default());
    let on_page = |x: f32, y: f32| corner + p(x + m.x - region[0], y + m.y - region[1]) * (1.0 / scale);
    let devices: Vec<R> = e.items.iter().filter(|i| i.face == Face::Plate && i.kind == ItemKind::Device).map(|i| R::from_points(on_page(i.x, i.y), on_page(i.x + i.w, i.y + i.h))).collect();
    for t in d.texts.iter().filter(|t| t.1.contains("L = ")) {
        let half = p(text_width(&t.1, t.2) / 2.0, t.2 / 2.0);
        let label = R::from_points(t.0 - half, t.0 + half);
        assert!(t.2 <= 3.0, "{t:?}");
        assert!(devices.iter().all(|r| r.max.x <= label.min.x || r.min.x >= label.max.x || r.max.y <= label.min.y || r.min.y >= label.max.y), "{t:?} {devices:?}");
    }
}

#[test]
fn the_dimensions_above_a_view_stand_over_its_title() {
    let mut prj = crate::sample::demo_project();
    let pi = prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    let dim = |y, offset| crate::model::FaceDim { kind: crate::model::DimKind::Horizontal, a: [0.0, y], b: [300.0, y], offset, ..Default::default() };
    let height = view_enclosure(&prj, prj.pages[pi].kind, &FaceView::default()).unwrap().view_size(Face::Plate).1;
    let mut view = FaceView { face: Face::Plate, at: [150.0, 110.0], scale: 20.0, title_below: "Below".into(), dims: vec![dim(0.0, 4.0), dim(height, -11.0)], overall: true, ..FaceView::default() };
    view.overall_width.side = Some(crate::model::DimSide::Far);
    prj.pages[pi].mounting_views = vec![view];
    let draw = |prj: &Project| {
        let an = Analysis::build(prj);
        let mut d = Rec::default();
        draw_page(&mut d, prj, &an.index, &an, pi, &Opts::default());
        d
    };
    let r = placed_view_rects(&prj, pi)[0];
    let d = draw(&prj);
    let title = d.texts.iter().find(|t| t.1 == "Mounting plate").unwrap().0.y;
    assert!((title - (r.min.y - 3.0)).abs() < 0.01, "right above the view");
    let lines = |prj: &Project| {
        let v = face_dims::placed(prj, pi, 0).unwrap();
        v.dims().iter().map(|(_, dim)| crate::graphics::dim_geom(&v.dimension(dim)).line.0.y).collect::<Vec<_>>()
    };
    let y = lines(&prj);
    assert!((y[0] - (r.min.y - 13.0)).abs() < 0.01 && (y[2] - (r.min.y - 11.0)).abs() < 0.01, "{y:?} {r:?}");
    assert!(d.texts.iter().find(|t| t.1 == "Below").unwrap().0.y > r.max.y + 11.0);
    // Dropped between the view and its title the line goes right above the title, and comes to where it is dropped above.
    let v = face_dims::placed(&prj, pi, 0).unwrap();
    for (to, stands) in [(r.min.y - 3.0, r.min.y - 7.5), (r.min.y - 20.0, r.min.y - 20.0)] {
        let mut next = v.view.clone();
        v.move_line(&mut next, crate::model::DimRef::Own(0), p(r.center().x, to));
        let mut moved = prj.clone();
        moved.pages[pi].mounting_views = vec![next];
        assert!((lines(&moved)[2] - stands).abs() < 0.3, "{to}: {:?}", lines(&moved));
    }
    // Without a title no room is kept for it.
    prj.pages[pi].mounting_views[0].title = Some(String::new());
    assert!((lines(&prj)[0] - (r.min.y - 6.0)).abs() < 0.01);
}

#[test]
fn a_view_takes_the_settings_of_its_page_it_does_not_have_itself() {
    use crate::model::{Decimals, DimLook, DimSide, DimUnit, FaceDim, MountingDefaults, OverallDim, TagOrientation};
    let page = MountingDefaults {
        title: Some("{enclosure}".into()),
        tag_height: Some(3.0),
        tag_min: Some(1.2),
        tag_orientation: Some(TagOrientation::Vertical),
        look: DimLook { color: Some([255, 0, 0]), height: Some(3.5), decimals: Some(Decimals::Places(2)), unit: Some(DimUnit::M), ..DimLook::default() },
        overall_width: OverallDim { side: Some(DimSide::Far), ..OverallDim::default() },
        ..MountingDefaults::default()
    };
    let own = DimLook { unit: Some(DimUnit::Mm), decimals: Some(Decimals::Auto), text: "x".into(), ..DimLook::default() };
    let view = FaceView { dims: vec![FaceDim { look: own, ..FaceDim::default() }], tag_height: Some(0.0), ..FaceView::default() };
    let v = page.applied(&view);
    assert_eq!((v.title.as_deref(), v.tag_height, v.tag_min, v.tag_orientation), (Some("{enclosure}"), Some(0.0), Some(1.2), Some(TagOrientation::Vertical)));
    assert_eq!((v.overall_width.side, v.overall_width.offset, v.overall_height.side), (Some(DimSide::Far), Some(6.0), Some(DimSide::Near)));
    let look = &v.dims[0].look;
    assert_eq!((look.color, look.height, look.decimals, look.unit, look.text.as_str()), (Some([255, 0, 0]), Some(3.5), Some(Decimals::Auto), Some(DimUnit::Mm), "x"));
    assert_eq!(v.overall_width.look.unit, Some(DimUnit::M));
    // What a view hands to its page looks the same from there.
    let mut page = MountingDefaults::default();
    let mut handed = FaceView { title: Some("{view}".into()), tag_min: Some(1.0), ..view.clone() };
    handed.overall_height.offset = Some(9.0);
    let before = page.applied(&handed);
    page.take_view(&mut handed);
    assert!(handed.title.is_none() && handed.overall_height.offset.is_none() && page.applied(&handed) == before);
    let mut look = handed.dims[0].look.clone();
    page.take_look(&mut look);
    assert_eq!((look.unit, look.text.as_str(), page.look.unit, page.look.text.as_str()), (None, "x", Some(DimUnit::Mm), ""));
}

#[test]
fn a_length_is_written_in_its_unit() {
    use crate::model::{Decimals, DimUnit};
    let text = |unit: DimUnit, mm| unit.text(mm, Decimals::Auto);
    assert_eq!([text(DimUnit::None, 2000.0), text(DimUnit::Mm, 2000.5), text(DimUnit::Cm, 2000.0), text(DimUnit::M, 2000.0), text(DimUnit::In, 2000.0)], ["2000", "2000.5 mm", "200 cm", "2 m", "78.74 in"]);
    assert_eq!(DimUnit::M.text(1234.5, Decimals::Places(2)), "1.23 m");
    assert_eq!(text(DimUnit::None, 0.0), "0");
}

#[test]
fn an_upright_tag_of_a_mounting_page_is_drawn_turned() {
    use crate::model::{MountingDefaults, TagOrientation};
    let mut prj = crate::sample::demo_project();
    let pi = prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    let turned = |prj: &Project| {
        let an = Analysis::build(prj);
        let mut d = Rec::default();
        draw_page(&mut d, prj, &an.index, &an, pi, &Opts::default());
        let tags: BTreeSet<String> = prj.layout.enclosures.iter().flat_map(|e| &e.items).filter(|i| i.kind == ItemKind::Device).map(|i| i.tag.clone()).collect();
        d.styled.iter().filter(|(_, text, style)| style.angle == 90.0 && tags.iter().any(|t| t.ends_with(text.as_str()))).count()
    };
    prj.pages[pi].mounting_defaults = MountingDefaults { tag_orientation: Some(TagOrientation::Horizontal), ..Default::default() };
    assert_eq!(turned(&prj), 0);
    prj.pages[pi].mounting_defaults.tag_orientation = Some(TagOrientation::Vertical);
    assert!(turned(&prj) > 0);
}

#[test]
fn a_tag_lies_stands_or_becomes_a_number() {
    use crate::model::TagOrientation;
    let tags = |orientation, min_size| PageTags { orientation, min_size, ..PageTags::page(None) };
    let placed = |t: PageTags, w, h| t.placed("-F4", 2.0, (w, h)).map(|(size, angle)| ((size * 100.0).round() / 100.0, angle));
    let auto = tags(TagOrientation::Automatic, 2.0);
    assert_eq!(placed(auto, 20.0, 5.0), Some((2.0, 0.0)));
    assert_eq!(placed(auto, 2.5, 9.0), Some((2.0, 90.0)), "too narrow, but high");
    assert_eq!(placed(auto, 1.5, 9.0), None);
    assert_eq!(placed(tags(TagOrientation::Automatic, 1.2), 1.5, 9.0), Some((1.5, 90.0)), "a smaller one fits");
    assert_eq!(placed(tags(TagOrientation::Horizontal, 2.0), 2.5, 9.0), None);
    assert_eq!(placed(tags(TagOrientation::Vertical, 2.0), 20.0, 9.0), Some((2.0, 90.0)));
    // The smallest height does not make the other tags smaller.
    assert_eq!(tags(TagOrientation::Automatic, 1.2).size(0.5), 2.0);
}

#[test]
fn a_ladder_is_drawn_at_every_rung_and_its_area_covers_them() {
    let mut prj = Project::default();
    prj.pages[0].name = "20".into();
    let rungs = crate::frame::Rungs { first: 9, count: 3, ..Default::default() };
    let t = TextItem { id: 7, pos: p(40., 60.), text: text::RUNG.into(), rungs: Some(rungs), ..Default::default() };
    let drawn = |prj: &Project, t: &TextItem| {
        let mut d = Rec::default();
        draw_text_item(&mut d, prj, 0, t, Ink::Text);
        d.texts.into_iter().map(|t| (t.0, t.1)).collect::<Vec<_>>()
    };
    assert_eq!(drawn(&prj, &t), [(p(40., 60.), "2009".to_string()), (p(40., 80.), "2010".to_string()), (p(40., 100.), "2011".to_string())]);
    let area = text_bounds(&prj, 0, &t);
    assert!(area.contains(p(41., 60.)) && area.contains(p(41., 100.)) && !area.contains(p(41., 105.)), "{area:?}");
    // The number in a text, and after one that has no place for it.
    let shown = |text: &str| drawn(&prj, &TextItem { text: text.into(), ..t.clone() })[0].1.clone();
    assert_eq!((shown("<{rung}>"), shown("R")), ("<2009>".to_string(), "R2009".to_string()));
    // Exports draw it as the screen does.
    prj.pages[0].texts.push(t);
    let svg = crate::svg::page_svg_with(&prj, &Analysis::build(&prj), 0);
    assert!(["2009", "2010", "2011"].iter().all(|n| svg.contains(n)) && !svg.contains("{rung}"));
}

#[test]
fn a_moved_cable_definition_text_is_drawn_where_it_is_picked() {
    let mut prj = Project::default();
    prj.cables.push(Cable { id: 10, tag: "-W1".into(), cable_type: "NYM-J".into(), ..Default::default() });
    let mut cd = CableDef { id: 20, a: p(40., 60.), b: p(80., 60.), cable: "-W1".into(), ..Default::default() };
    let drawn = |cd: &CableDef| {
        let mut draw = Rec::default();
        draw_cable_def(&mut draw, &prj, &prj.pages[0], cd, Ink::Line);
        (draw.line_positions.clone(), draw.texts.iter().map(|t| t.0).collect::<Vec<_>>(), cable_def_text_bounds(&prj, &prj.pages[0], cd))
    };
    let (line, texts, areas) = drawn(&cd);
    cd.text_offset = p(-10., 12.);
    let moved = drawn(&cd);
    assert_eq!(moved.0, line);
    for (now, was) in moved.1.iter().zip(&texts).chain(moved.2.iter().map(|r| &r.min).zip(areas.iter().map(|r| &r.min))) {
        assert!((*now - *was).dist(p(-10., 12.)) < 0.001);
    }
    assert_eq!(moved.1.len(), 2);
}

#[test]
fn a_moved_shield_is_drawn_and_found_at_its_place() {
    let mut prj = Project::default();
    prj.pages[0].cable_defs.push(CableDef { id: 20, a: p(40., 60.), b: p(80., 60.), shield: true, shield_offset: p(0., 30.), ..Default::default() });
    let cd = &prj.pages[0].cable_defs[0];
    let mut draw = Rec::default();
    draw_cable_def(&mut draw, &prj, &prj.pages[0], cd, Ink::Line);
    assert_eq!(draw.line_positions, [(p(40., 60.), p(80., 60.))], "the line stays");
    let mut area = R::nothing();
    cd.shield_outline().into_iter().for_each(|q| area.extend(q));
    assert!(area.center().dist(p(60., 90.)) < 0.01 && (area.width() - 40. * 0.84).abs() < 0.01, "{area:?}");
    assert!(CableDef { shield: false, ..cd.clone() }.shield_outline().is_empty());
    let (moved, plain) = (crate::svg::page_svg_with(&prj, &crate::analysis::Analysis::build(&prj), 0), {
        prj.pages[0].cable_defs[0].shield_offset = P::default();
        crate::svg::page_svg_with(&prj, &crate::analysis::Analysis::build(&prj), 0)
    });
    assert_ne!(moved, plain, "the export shows the place too");
}

/// The cable -W1 with a definition line on page 1 and one on page 2, and -W2 on page 1 only.
fn cable_on_two_pages() -> Project {
    let mut prj = Project::default();
    prj.pages.push(crate::model::Page::new(2, "2", "", PageKind::Schematic));
    for (id, tag) in [(10, "-W1"), (11, "-W2")] {
        prj.cables.push(Cable { id, tag: tag.into(), cable_type: "NYM-J".into(), cores: "1 2 3".into(), cross_section: "1.5".into(), ..Default::default() });
    }
    for (page, id, cable, y) in [(0, 20, "-W1", 60.), (1, 21, "-W1", 100.), (0, 22, "-W2", 160.)] {
        prj.pages[page].cable_defs.push(CableDef { id, a: p(40., y), b: p(80., y), cable: cable.into(), ..Default::default() });
    }
    prj
}

#[test]
fn a_cable_on_two_pages_names_the_other_line_at_each_of_its_lines() {
    let prj = cable_on_two_pages();
    let idx = Index::build(&prj);
    let targets = |page: usize, line: usize| cable_reference_targets(&prj, &idx, page, &prj.pages[page].cable_defs[line]).into_iter().map(|(_, page, id)| (page, id)).collect::<Vec<_>>();
    assert_eq!(targets(0, 0), [(1, 21)]);
    assert_eq!(targets(1, 0), [(0, 20)]);
    assert_eq!(targets(0, 1), [], "a cable drawn once has no other line");
    let text = references::text(&references::cable_lines(&prj, &idx, 0, &prj.pages[0].cable_defs[0]));
    assert!(text.starts_with("/2."), "{text}");
}

#[test]
fn the_references_of_a_cable_line_stand_beyond_its_label_in_all_directions() {
    let mut prj = cable_on_two_pages();
    for (a, b) in [(p(40., 60.), p(80., 60.)), (p(80., 60.), p(40., 60.)), (p(60., 40.), p(60., 80.)), (p(60., 80.), p(60., 40.))] {
        (prj.pages[0].cable_defs[0].a, prj.pages[0].cable_defs[0].b) = (a, b);
        let idx = Index::build(&prj);
        let cd = &prj.pages[0].cable_defs[0];
        let area = cable_reference_targets(&prj, &idx, 0, cd)[0].0;
        assert!(cable_def_text_bounds(&prj, &prj.pages[0], cd).iter().all(|r| !r.overlaps(&area)), "{a:?} {b:?}");
        assert!(!area.crosses(a, b), "{a:?} {b:?}");
    }
}

#[test]
fn a_page_draws_the_references_of_its_cable_lines_unless_they_are_left_out() {
    let prj = cable_on_two_pages();
    let idx = Index::build(&prj);
    let nets = netlist::Netlist::build(&prj, true);
    let links = |hide: bool| {
        let mut d = Rec::default();
        let opts = Opts { hide_cross_references: hide, ..Default::default() };
        draw_sheet(&mut d, &prj, &idx, (&nets, &nets), 0, &opts, (&[], &Default::default()));
        d.link_symbols
    };
    assert_eq!(links(false), [21]);
    assert_eq!(links(true), [0u64; 0]);
}

#[test]
fn cable_lines_follow_the_settings_of_the_cross_references() {
    let mut prj = cable_on_two_pages();
    prj.pages.push(crate::model::Page::new(3, "3", "", PageKind::Schematic));
    // Two lines at one place of the page read the same: one reference.
    for (id, y) in [(30, 60.), (31, 60.)] {
        prj.pages[2].cable_defs.push(CableDef { id, a: p(40., y), b: p(80., y), cable: "-W1".into(), ..Default::default() });
    }
    let refs = |prj: &Project| references::cable_lines(prj, &Index::build(prj), 0, &prj.pages[0].cable_defs[0]).iter().map(|r| r.sym_id).collect::<Vec<_>>();
    assert_eq!(refs(&prj), [21, 30]);
    prj.xref.first_only = true;
    assert_eq!(refs(&prj), [21]);
}
