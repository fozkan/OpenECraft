use super::*;
use openecraft_core::plotstyle::OutputMode;
use openecraft_core::{sample, xml, zip};

#[test]
fn exports_valid_multipage_vsdx_and_roundtrips_back() {
    let prj = sample::demo_project();
    let an = openecraft_analysis::builtin_analysis(&prj);
    let sel: Vec<usize> = (0..prj.pages.len().min(2)).collect();
    let vsdx = export_pages(&prj, &an, &sel, OutputMode::Colour);

    // Valid ZIP archive with required Visio OPC parts
    assert!(vsdx.starts_with(b"PK\x03\x04"));
    let entries = zip::read_zip(&vsdx).expect("valid ZIP");
    let names: Vec<&str> = entries.iter().map(|(n, _)| n.as_str()).collect();
    for required in [
        "[Content_Types].xml",
        "_rels/.rels",
        "visio/document.xml",
        "visio/_rels/document.xml.rels",
        "visio/pages/pages.xml",
        "visio/pages/_rels/pages.xml.rels",
        "visio/pages/page1.xml",
    ] {
        assert!(names.contains(&required), "missing {required} in {names:?}");
    }

    // Every XML entry must parse cleanly and contain grouped symbols
    for (name, data) in &entries {
        let txt = std::str::from_utf8(data).expect("utf-8 xml");
        xml::parse(txt).unwrap_or_else(|e| panic!("invalid XML in {name}: {e}"));
    }
    let page2 = String::from_utf8(entries.iter().find(|(n, _)| n == "visio/pages/page2.xml").unwrap().1.clone()).unwrap();
    assert!(page2.contains("Type=\"Group\""), "expected grouped symbols in exported Visio schematic page");

    // Round-trip: import the exported VSDX back into an OpenECraft Project
    let imported = import(&vsdx).expect("round-trip VSDX import");
    assert_eq!(imported.project.pages.len(), sel.len());
    assert!(!imported.project.pages[1].graphics().shapes().is_empty());
    assert!(!imported.project.pages[1].texts.is_empty());
}

#[test]
fn imports_vdx_xml_with_group_connector_ellipse_and_text() {
    let vdx = r#"<?xml version="1.0" encoding="utf-8"?>
<VisioDocument xmlns="http://schemas.microsoft.com/visio/2003/core">
  <Pages>
    <Page ID="1" Name="Main Circuit">
      <PageSheet>
        <PageProps>
          <PageWidth>16.5354</PageWidth>
          <PageHeight>11.6929</PageHeight>
        </PageProps>
      </PageSheet>
      <Shapes>
        <Shape ID="1" Type="Group" Name="-K1">
          <XForm>
            <PinX>4.0</PinX>
            <PinY>6.0</PinY>
            <Width>2.0</Width>
            <Height>1.0</Height>
            <LocPinX>1.0</LocPinX>
            <LocPinY>0.5</LocPinY>
          </XForm>
          <Shapes>
            <Shape ID="2" Type="Shape">
              <XForm><PinX>1.0</PinX><PinY>0.5</PinY><Width>1.0</Width><Height>1.0</Height><LocPinX>0.5</LocPinX><LocPinY>0.5</LocPinY></XForm>
              <Line><LineWeight>0.01</LineWeight><LineColor>#0000ff</LineColor><LinePattern>1</LinePattern></Line>
              <Geom><Ellipse><X>0.5</X><Y>0.5</Y><A>1.0</A><B>0.5</B><C>0.5</C><D>1.0</D></Ellipse></Geom>
              <Text>-K1</Text>
            </Shape>
          </Shapes>
        </Shape>
        <Shape ID="3" Type="Shape">
          <XForm1D><BeginX>1.0</BeginX><BeginY>6.0</BeginY><EndX>3.0</EndX><EndY>6.0</EndY></XForm1D>
          <Line><LineWeight>0.015</LineWeight><LineColor>#cc0000</LineColor><LinePattern>2</LinePattern></Line>
        </Shape>
      </Shapes>
    </Page>
  </Pages>
</VisioDocument>"#;

    let imported = import(vdx.as_bytes()).expect("VDX import");
    assert_eq!(imported.project.pages.len(), 1);
    let page = &imported.project.pages[0];
    assert_eq!(page.description, "Main Circuit");
    assert_eq!(page.graphics().shapes().len(), 2);
    assert_eq!(page.texts.len(), 1);
    assert_eq!(page.texts[0].text, "-K1");
    assert!(page.graphics().shapes().iter().any(|s| s.kind == openecraft_core::model::ShapeKind::Circle));
    assert!(page.graphics().shapes().iter().any(|s| s.kind == openecraft_core::model::ShapeKind::Line && s.dashed));
}

#[test]
fn places_connector_label_at_midpoint_and_honours_txt_pin() {
    let vdx = r#"<?xml version="1.0" encoding="utf-8"?>
<VisioDocument xmlns="http://schemas.microsoft.com/visio/2003/core">
  <Pages>
    <Page ID="1" Name="Labels">
      <PageSheet><PageProps><PageWidth>10.0</PageWidth><PageHeight>10.0</PageHeight></PageProps></PageSheet>
      <Shapes>
        <Shape ID="1" Type="Shape">
          <XForm1D><BeginX>2.0</BeginX><BeginY>4.0</BeginY><EndX>6.0</EndX><EndY>4.0</EndY></XForm1D>
          <Line><LinePattern>1</LinePattern><LineColor>#ef4444</LineColor></Line>
          <Text>+24V</Text>
        </Shape>
        <Shape ID="2" Type="Shape">
          <XForm><PinX>5.0</PinX><PinY>7.0</PinY><Width>2.0</Width><Height>2.0</Height><LocPinX>1.0</LocPinX><LocPinY>1.0</LocPinY></XForm>
          <TextXForm><TxtPinX>1.0</TxtPinX><TxtPinY>2.5</TxtPinY></TextXForm>
          <Geom><MoveTo><X>0</X><Y>0</Y></MoveTo><LineTo><X>2</X><Y>0</Y></LineTo><LineTo><X>2</X><Y>2</Y></LineTo><LineTo><X>0</X><Y>2</Y></LineTo><LineTo><X>0</X><Y>0</Y></LineTo></Geom>
          <Text>F1</Text>
        </Shape>
      </Shapes>
    </Page>
  </Pages>
</VisioDocument>"#;
    let imported = import(vdx.as_bytes()).expect("import");
    let page = &imported.project.pages[0];
    let t_wire = page.texts.iter().find(|t| t.text == "+24V").unwrap();
    let t_f1 = page.texts.iter().find(|t| t.text == "F1").unwrap();
    // +24V must be near the midpoint x = 4 in (~101.6 mm), NOT at x = 0!
    assert!(t_wire.pos.x > 80.0, "+24V landed at wrong x: {:?}", t_wire.pos);
    // F1 TxtPinY = 2.5 is ABOVE the shape centre (y=7.0 -> y_mm smaller than centre)
    assert!(t_f1.pos.y < t_wire.pos.y, "F1 label should sit above wire: {:?} vs {:?}", t_f1.pos, t_wire.pos);
}

#[test]
fn refuses_garbage_bytes_cleanly() {
    assert!(import(b"not a visio file").is_err());
}

/// A `.vdx` drawing of one page 10 inches high with these shapes.
fn vdx_page(shapes: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<VisioDocument xmlns="http://schemas.microsoft.com/visio/2003/core">
  <Pages>
    <Page ID="1" Name="P">
      <PageSheet><PageProps><PageWidth>10.0</PageWidth><PageHeight>10.0</PageHeight></PageProps></PageSheet>
      <Shapes>{shapes}</Shapes>
    </Page>
  </Pages>
</VisioDocument>"#
    )
}

#[test]
fn colours_of_characters_with_several_bytes_do_not_panic() {
    // `#` and six bytes that are no six digits: a, e acute (2 bytes), euro sign (3 bytes).
    let colour = "#a\u{e9}\u{20ac}";
    assert_eq!(colour.len(), 7);
    let shape = format!(r#"<Shape ID="1" Type="Shape"><XForm1D><BeginX>1</BeginX><BeginY>1</BeginY><EndX>3</EndX><EndY>1</EndY></XForm1D><Line><LineColor>{colour}</LineColor></Line></Shape>"#);
    let imported = import(vdx_page(&shape).as_bytes()).expect("import");
    let shapes = imported.project.pages[0].graphics().shapes();
    assert_eq!(shapes.len(), 1);
    assert_eq!(shapes[0].color, None);
}

#[test]
fn numbers_that_are_not_finite_or_too_large_are_left_out() {
    let shapes = r#"<Shape ID="1" Type="Shape"><XForm1D><BeginX>NaN</BeginX><BeginY>1</BeginY><EndX>3</EndX><EndY>1</EndY></XForm1D></Shape>
<Shape ID="2" Type="Shape"><XForm><PinX>inf</PinX><PinY>1e400</PinY><Width>1e300</Width><Height>1</Height></XForm><Geom><MoveTo><X>0</X><Y>0</Y></MoveTo><LineTo><X>1e300</X><Y>1</Y></LineTo></Geom><Text>T</Text></Shape>"#;
    let imported = import(vdx_page(shapes).as_bytes()).expect("import");
    let page = &imported.project.pages[0];
    let finite = |q: openecraft_core::geom::P| q.x.is_finite() && q.y.is_finite();
    for s in page.graphics().shapes() {
        assert!(finite(s.a) && finite(s.b) && s.pts.iter().all(|&q| finite(q)), "shape {} has a point that is not finite", s.id);
    }
    assert_eq!(page.texts.len(), 1);
    assert!(finite(page.texts[0].pos));
}

#[test]
fn follows_relative_page_targets_and_names_the_shapes_of_masters() {
    let mut z = zip::ZipWriter::new("");
    z.add(
        "visio/pages/_rels/pages.xml.rels",
        br#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.microsoft.com/visio/2010/relationships/page" Target="../pages/sheet.xml"/></Relationships>"#,
    );
    z.add(
        "visio/pages/pages.xml",
        br#"<?xml version="1.0"?><Pages xmlns="http://schemas.microsoft.com/office/visio/2012/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><Page ID="0" Name="Plan"><PageSheet><Cell N="PageHeight" V="8"/></PageSheet><Rel r:id="rId1"/></Page></Pages>"#,
    );
    z.add(
        "visio/pages/sheet.xml",
        br#"<?xml version="1.0"?><PageContents xmlns="http://schemas.microsoft.com/office/visio/2012/main"><Shapes>
<Shape ID="1" Master="2"><Cell N="PinX" V="2"/><Cell N="PinY" V="2"/><Text>K1</Text></Shape>
<Shape ID="2"><Cell N="PinX" V="4"/><Cell N="PinY" V="4"/><Cell N="Width" V="1"/><Cell N="Height" V="1"/><Section N="Geometry" IX="0"><Row T="MoveTo" IX="1"><Cell N="X" V="0"/><Cell N="Y" V="0"/></Row><Row T="LineTo" IX="2"><Cell N="X" V="1"/><Cell N="Y" V="1"/></Row></Section></Shape>
</Shapes></PageContents>"#,
    );
    let imported = import(&z.finish()).expect("import");
    assert_eq!(imported.project.pages.len(), 1);
    let page = &imported.project.pages[0];
    assert_eq!(page.description, "Plan");
    assert_eq!(page.graphics().shapes().len(), 1);
    assert!(page.texts.iter().any(|t| t.text == "K1"));
    assert_eq!(imported.left_out.len(), 1, "the shape of a master is named: {:?}", imported.left_out);
}

#[test]
fn imports_vsdx_shapes_placed_from_masters_with_scaling_and_overrides() {
    let mut z = zip::ZipWriter::new("");
    z.add(
        "visio/_rels/document.xml.rels",
        br#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.microsoft.com/visio/2010/relationships/masters" Target="masters/masters.xml"/></Relationships>"#,
    );
    z.add(
        "visio/masters/_rels/masters.xml.rels",
        br#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.microsoft.com/visio/2010/relationships/master" Target="master1.xml"/><Relationship Id="rId2" Type="http://schemas.microsoft.com/visio/2010/relationships/master" Target="../masters/master2.xml"/></Relationships>"#,
    );
    z.add(
        "visio/masters/masters.xml",
        br#"<?xml version="1.0"?><Masters xmlns="http://schemas.microsoft.com/office/visio/2012/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><Master ID="1" NameU="Box"><Rel r:id="rId1"/></Master><Master ID="2" NameU="Resistor"><Rel r:id="rId2"/></Master></Masters>"#,
    );
    // Master 1: 1x1 blue rectangle with default text "DEF"
    z.add(
        "visio/masters/master1.xml",
        br##"<?xml version="1.0"?><MasterContents xmlns="http://schemas.microsoft.com/office/visio/2012/main"><Shapes>
<Shape ID="5" Type="Shape">
  <Cell N="Width" V="1"/><Cell N="Height" V="1"/><Cell N="LocPinX" V="0.5"/><Cell N="LocPinY" V="0.5"/>
  <Cell N="LinePattern" V="1"/><Cell N="LineColor" V="#0055aa"/>
  <Section N="Geometry" IX="0">
    <Row T="MoveTo" IX="1"><Cell N="X" V="0"/><Cell N="Y" V="0"/></Row>
    <Row T="LineTo" IX="2"><Cell N="X" V="1"/><Cell N="Y" V="0"/></Row>
    <Row T="LineTo" IX="3"><Cell N="X" V="1"/><Cell N="Y" V="1"/></Row>
    <Row T="LineTo" IX="4"><Cell N="X" V="0"/><Cell N="Y" V="1"/></Row>
    <Row T="LineTo" IX="5"><Cell N="X" V="0"/><Cell N="Y" V="0"/></Row>
  </Section>
  <Text>DEF</Text>
</Shape>
</Shapes></MasterContents>"##,
    );
    // Master 2: 2x1 Group symbol with body (ID=6) and lead line (ID=7)
    z.add(
        "visio/masters/master2.xml",
        br##"<?xml version="1.0"?><MasterContents xmlns="http://schemas.microsoft.com/office/visio/2012/main"><Shapes>
<Shape ID="5" Type="Group">
  <Cell N="Width" V="2"/><Cell N="Height" V="1"/><Cell N="LocPinX" V="1"/><Cell N="LocPinY" V="0.5"/>
  <Shapes>
    <Shape ID="6" Type="Shape">
      <Cell N="PinX" V="1"/><Cell N="PinY" V="0.5"/><Cell N="Width" V="1"/><Cell N="Height" V="0.5"/><Cell N="LocPinX" V="0.5"/><Cell N="LocPinY" V="0.25"/>
      <Cell N="LinePattern" V="1"/><Cell N="LineColor" V="#000000"/>
      <Section N="Geometry" IX="0">
        <Row T="MoveTo" IX="1"><Cell N="X" V="0"/><Cell N="Y" V="0"/></Row>
        <Row T="LineTo" IX="2"><Cell N="X" V="1"/><Cell N="Y" V="0"/></Row>
        <Row T="LineTo" IX="3"><Cell N="X" V="1"/><Cell N="Y" V="0.5"/></Row>
        <Row T="LineTo" IX="4"><Cell N="X" V="0"/><Cell N="Y" V="0.5"/></Row>
        <Row T="LineTo" IX="5"><Cell N="X" V="0"/><Cell N="Y" V="0"/></Row>
      </Section>
      <Text>R?</Text>
    </Shape>
    <Shape ID="7" Type="Shape">
      <Cell N="PinX" V="0.25"/><Cell N="PinY" V="0.5"/><Cell N="Width" V="0.5"/><Cell N="Height" V="0"/><Cell N="LocPinX" V="0.25"/><Cell N="LocPinY" V="0"/>
      <Cell N="LinePattern" V="1"/>
      <Section N="Geometry" IX="0">
        <Row T="MoveTo" IX="1"><Cell N="X" V="0"/><Cell N="Y" V="0"/></Row>
        <Row T="LineTo" IX="2"><Cell N="X" V="0.5"/><Cell N="Y" V="0"/></Row>
      </Section>
    </Shape>
  </Shapes>
</Shape>
</Shapes></MasterContents>"##,
    );
    z.add(
        "visio/pages/_rels/pages.xml.rels",
        br#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.microsoft.com/visio/2010/relationships/page" Target="page1.xml"/></Relationships>"#,
    );
    z.add(
        "visio/pages/pages.xml",
        br#"<?xml version="1.0"?><Pages xmlns="http://schemas.microsoft.com/office/visio/2012/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><Page ID="0" Name="Schematic"><PageSheet><Cell N="PageHeight" V="8"/></PageSheet><Rel r:id="rId1"/></Page></Pages>"#,
    );
    z.add(
        "visio/pages/page1.xml",
        br##"<?xml version="1.0"?><PageContents xmlns="http://schemas.microsoft.com/office/visio/2012/main"><Shapes>
<Shape ID="10" Master="1">
  <Cell N="PinX" V="2"/><Cell N="PinY" V="5"/><Cell N="Width" V="2"/><Cell N="Height" V="1"/>
</Shape>
<Shape ID="11" Master="2">
  <Cell N="PinX" V="6"/><Cell N="PinY" V="5"/><Cell N="Width" V="4"/><Cell N="Height" V="2"/>
  <Shapes>
    <Shape ID="12" MasterShape="6">
      <Cell N="LineColor" V="#cc0000"/>
      <Text>R1</Text>
    </Shape>
  </Shapes>
</Shape>
</Shapes></PageContents>"##,
    );

    let imported = import_with(&z.finish(), Options { fit: false }).expect("import");
    assert!(imported.left_out.is_empty(), "expected no left_out notes, got {:?}", imported.left_out);
    let page = &imported.project.pages[0];
    let items = page.graphics().shapes();
    assert_eq!(items.len(), 3, "expected 3 shapes (1 box + 2 group children), got {}", items.len());

    // Box from Master 1 inherits blue color and scales Width 1 -> 2 in (50.8 mm)
    let blue_box = items.iter().find(|s| s.color == Some([0x00, 0x55, 0xaa])).expect("blue box from master 1");
    let min_x = blue_box.pts.iter().map(|q| q.x).fold(f32::MAX, f32::min);
    let max_x = blue_box.pts.iter().map(|q| q.x).fold(f32::MIN, f32::max);
    assert!(((max_x - min_x) - 50.8).abs() < 0.5, "expected scaled width ~50.8 mm, got {}", max_x - min_x);

    // Overridden group child from Master 2 gets red color and scaled width 1 -> 2 in (50.8 mm)
    let red_body = items.iter().find(|s| s.color == Some([0xcc, 0x00, 0x00])).expect("red body override");
    let rmin = red_body.pts.iter().map(|q| q.x).fold(f32::MAX, f32::min);
    let rmax = red_body.pts.iter().map(|q| q.x).fold(f32::MIN, f32::max);
    assert!(((rmax - rmin) - 50.8).abs() < 0.5, "expected scaled group child width ~50.8 mm, got {}", rmax - rmin);

    // Non-overridden lead line from Master 2 scales 0.5 -> 1.0 in (25.4 mm)
    let lead = items.iter().find(|s| s.kind == openecraft_core::model::ShapeKind::Line).expect("lead line from master 2");
    assert!(((lead.b.x - lead.a.x).abs() - 25.4).abs() < 0.5, "expected scaled lead ~25.4 mm, got {}", (lead.b.x - lead.a.x).abs());

    // Default text from Master 1 ("DEF") and overridden text on Master 2 child ("R1", replacing "R?")
    let texts: Vec<&str> = page.texts.iter().map(|t| t.text.as_str()).collect();
    assert!(texts.contains(&"DEF"), "missing inherited master text: {texts:?}");
    assert!(texts.contains(&"R1"), "missing overridden child text: {texts:?}");
    assert!(!texts.contains(&"R?"), "placeholder text should have been overridden: {texts:?}");
}

#[test]
fn imports_vdx_shapes_placed_from_masters() {
    let vdx = r#"<?xml version="1.0" encoding="utf-8"?>
<VisioDocument xmlns="http://schemas.microsoft.com/visio/2003/core">
  <Masters>
    <Master ID="1" NameU="Motor">
      <Shapes>
        <Shape ID="5" Type="Shape">
          <XForm><Width>1.0</Width><Height>1.0</Height><LocPinX>0.5</LocPinX><LocPinY>0.5</LocPinY></XForm>
          <Line><LineColor>#008800</LineColor><LinePattern>1</LinePattern></Line>
          <Geom><Ellipse><X>0.5</X><Y>0.5</Y><A>1.0</A><B>0.5</B><C>0.5</C><D>1.0</D></Ellipse></Geom>
          <Text>M</Text>
        </Shape>
      </Shapes>
    </Master>
  </Masters>
  <Pages>
    <Page ID="1" Name="Drive">
      <PageSheet><PageProps><PageWidth>10.0</PageWidth><PageHeight>10.0</PageHeight></PageProps></PageSheet>
      <Shapes>
        <Shape ID="10" Master="1">
          <XForm><PinX>4.0</PinX><PinY>5.0</PinY></XForm>
          <Text>M1</Text>
        </Shape>
      </Shapes>
    </Page>
  </Pages>
</VisioDocument>"#;

    let imported = import(vdx.as_bytes()).expect("VDX master import");
    assert!(imported.left_out.is_empty(), "unexpected left_out: {:?}", imported.left_out);
    let page = &imported.project.pages[0];
    let items = page.graphics().shapes();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].kind, openecraft_core::model::ShapeKind::Circle);
    assert_eq!(items[0].color, Some([0x00, 0x88, 0x00]));
    assert_eq!(page.texts.len(), 1);
    assert_eq!(page.texts[0].text, "M1");
}

#[test]
fn cyclic_and_missing_masters_are_handled_safely() {
    let vdx = r#"<?xml version="1.0" encoding="utf-8"?>
<VisioDocument xmlns="http://schemas.microsoft.com/visio/2003/core">
  <Masters>
    <Master ID="1">
      <Shapes>
        <Shape ID="5" Type="Group" Master="1">
          <Shapes><Shape ID="6" Master="1"/></Shapes>
        </Shape>
      </Shapes>
    </Master>
  </Masters>
  <Pages>
    <Page ID="1" Name="P">
      <PageSheet><PageProps><PageWidth>10.0</PageWidth><PageHeight>10.0</PageHeight></PageProps></PageSheet>
      <Shapes>
        <Shape ID="1" Master="1"><XForm><PinX>2</PinX><PinY>2</PinY></XForm></Shape>
        <Shape ID="2" Master="99"><XForm><PinX>4</PinX><PinY>4</PinY></XForm><Text>Missing</Text></Shape>
      </Shapes>
    </Page>
  </Pages>
</VisioDocument>"#;

    let imported = import(vdx.as_bytes()).expect("cyclic master import must not fail");
    assert_eq!(imported.left_out.len(), 1);
    assert!(imported.project.pages[0].texts.iter().any(|t| t.text == "Missing"));
}

/// A `.vdx` drawing of one page 10 inches high with these masters and shapes.
fn vdx_masters(masters: &str, shapes: &str) -> String {
    vdx_page(shapes).replacen("<Pages>", &format!("<Masters>{masters}</Masters><Pages>"), 1)
}

/// Width and height of the points of a shape in mm.
fn extent(s: &openecraft_core::model::Shape) -> (f32, f32) {
    let span = |v: Vec<f32>| v.iter().copied().fold(f32::MIN, f32::max) - v.iter().copied().fold(f32::MAX, f32::min);
    (span(s.pts.iter().map(|q| q.x).collect()), span(s.pts.iter().map(|q| q.y).collect()))
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.05
}

#[test]
fn masters_that_multiply_are_refused_and_cycles_end() {
    // Every master holds the next one four times: 4^12 copies of a long text.
    let mut masters = String::new();
    for n in 1..=12 {
        let sub: String = (1..=4).map(|i| format!(r#"<Shape ID="{i}" Master="{}"/>"#, n + 1)).collect();
        masters.push_str(&format!(r#"<Master ID="{n}"><Shapes><Shape ID="9" Type="Group"><Shapes>{sub}</Shapes></Shape></Shapes></Master>"#));
    }
    masters.push_str(&format!(r#"<Master ID="13"><Shapes><Shape ID="9"><Text>{}</Text></Shape></Shapes></Master>"#, "x".repeat(1 << 16)));
    assert!(import(vdx_masters(&masters, r#"<Shape ID="1" Master="1"/>"#).as_bytes()).is_err());

    let cycle = r#"<Master ID="1"><Shapes><Shape ID="9" Type="Group"><Text>T</Text><Shapes><Shape ID="1" Master="1"/><Shape ID="2" Master="2"/></Shapes></Shape></Shapes></Master>
<Master ID="2"><Shapes><Shape ID="9" Type="Group"><Shapes><Shape ID="1" Master="1"/><Shape ID="2" Master="1"/></Shapes></Shape></Shapes></Master>"#;
    let imported = import(vdx_masters(cycle, r#"<Shape ID="1" Master="1"/>"#).as_bytes()).expect("a cycle ends");
    assert_eq!(imported.project.pages[0].texts.len(), 1);
    assert!(imported.left_out.is_empty(), "{:?}", imported.left_out);
}

#[test]
fn rows_and_cells_of_a_shape_replace_those_of_its_master() {
    let masters = r#"<Master ID="1"><Shapes><Shape ID="5"><XForm><Width>2</Width><Height>1</Height></XForm>
<Geom IX="0"><MoveTo IX="1"><X>0</X><Y>0</Y></MoveTo><LineTo IX="2"><X>2</X><Y>0</Y></LineTo><LineTo IX="3"><X>2</X><Y>1</Y></LineTo><LineTo IX="4"><X>0</X><Y>1</Y></LineTo><LineTo IX="5"><X>0</X><Y>0</Y></LineTo></Geom>
<Text>T</Text></Shape></Shapes></Master>"#;
    let shapes = r#"<Shape ID="1" Master="1"><XForm><PinX>3</PinX><PinY>3</PinY></XForm><Geom IX="0"><LineTo IX="3"><X>3</X></LineTo></Geom></Shape>
<Shape ID="2" Master="1"><XForm><PinX>3</PinX><PinY>6</PinY><Width>4</Width></XForm><Geom IX="0"><LineTo IX="4" Del="1"/></Geom></Shape>
<Shape ID="3" Master="1"><XForm><PinX>3</PinX><PinY>8</PinY></XForm><Geom IX="0" Del="1"/><Text></Text></Shape>
<Shape ID="4" Master="1"><XForm><PinX>3</PinX><PinY>9</PinY><Height>0</Height></XForm><Text></Text></Shape>"#;
    let imported = import_with(vdx_masters(masters, shapes).as_bytes(), Options { fit: false }).expect("import");
    let page = &imported.project.pages[0];
    let items = page.graphics().shapes();
    assert_eq!(items.len(), 3);
    // One corner moved: only its x is of the shape itself.
    assert_eq!(items[0].pts.len(), 4);
    let (w, h) = extent(&items[0]);
    assert!(near(w, 76.2) && near(h, 25.4), "{w} x {h}");
    // Twice as wide, one corner removed.
    assert_eq!(items[1].pts.len(), 3);
    let (w, h) = extent(&items[1]);
    assert!(near(w, 101.6) && near(h, 25.4), "{w} x {h}");
    // No height left.
    let (w, h) = extent(&items[2]);
    assert!(near(w, 50.8) && near(h, 0.0), "{w} x {h}");
    // An empty text is a text of its own.
    assert_eq!(page.texts.len(), 2);
}

#[test]
fn group_instances_are_mirrored_and_turned_without_their_deleted_shapes() {
    let lead = |id: u32| {
        format!(r#"<Shape ID="{id}"><XForm><PinX>0.25</PinX><PinY>0.5</PinY><Width>0.5</Width><Height>0</Height></XForm><Geom IX="0"><MoveTo IX="1"><X>0</X><Y>0</Y></MoveTo><LineTo IX="2"><X>0.5</X><Y>0</Y></LineTo></Geom></Shape>"#)
    };
    let masters = format!(
        r#"<Master ID="1"><Shapes><Shape ID="5" Type="Group"><XForm><Width>2</Width><Height>1</Height></XForm><Text>G</Text><Shapes>{}{}</Shapes></Shape></Shapes></Master>"#,
        lead(6),
        lead(7)
    );
    let shapes = r#"<Shape ID="1"><XForm1D><BeginX>5</BeginX><BeginY>5</BeginY><EndX>5</EndX><EndY>8</EndY></XForm1D></Shape>
<Shape ID="2" Type="Group" Master="1"><XForm><PinX>5</PinX><PinY>5</PinY><FlipX>1</FlipX></XForm><Shapes><Shape ID="3" MasterShape="7" Del="1"/></Shapes></Shape>
<Shape ID="4" Type="Group" Master="1"><XForm><PinX>5</PinX><PinY>5</PinY><Angle>1.5707963267948966</Angle></XForm><Shapes><Shape ID="5" MasterShape="7" Del="1"/></Shapes></Shape>"#;
    let imported = import_with(vdx_masters(&masters, shapes).as_bytes(), Options { fit: false }).expect("import");
    let page = &imported.project.pages[0];
    let items = page.graphics().shapes();
    assert_eq!(items.len(), 3);
    let pin = items[0].a;
    // The lead at the left end is at the right end of the mirrored group ...
    assert!(near(items[1].a.x - pin.x, 25.4) && near(items[1].b.x - pin.x, 12.7), "{:?} {:?}", items[1].a, items[1].b);
    assert!(near(items[1].a.y, pin.y));
    // ... and at the lower end of the one turned by 90 degrees.
    assert!(near(items[2].a.y - pin.y, 25.4) && near(items[2].b.y - pin.y, 12.7), "{:?} {:?}", items[2].a, items[2].b);
    assert!(near(items[2].a.x, pin.x));
    assert_eq!(page.texts.len(), 2);
    assert!(near(page.texts[0].angle, 0.0) && near(page.texts[1].angle, 90.0));
}

#[test]
fn a_turned_child_is_scaled_along_the_axes_of_its_group() {
    let masters = r#"<Master ID="1"><Shapes><Shape ID="5" Type="Group"><XForm><Width>2</Width><Height>1</Height></XForm><Shapes>
<Shape ID="6"><XForm><PinX>1</PinX><PinY>0.5</PinY><Width>1</Width><Height>0.5</Height><Angle>1.5707963267948966</Angle></XForm>
<Geom IX="0"><RelMoveTo IX="1"><X>0</X><Y>0</Y></RelMoveTo><RelLineTo IX="2"><X>1</X><Y>0</Y></RelLineTo><RelLineTo IX="3"><X>1</X><Y>1</Y></RelLineTo><RelLineTo IX="4"><X>0</X><Y>0</Y></RelLineTo></Geom></Shape>
</Shapes></Shape></Shapes></Master>"#;
    for children in ["", r#"<Shapes><Shape ID="2" MasterShape="6"/></Shapes>"#] {
        let shape = format!(r#"<Shape ID="1" Type="Group" Master="1"><XForm><PinX>5</PinX><PinY>5</PinY><Width>4</Width></XForm>{children}</Shape>"#);
        let imported = import_with(vdx_masters(masters, &shape).as_bytes(), Options { fit: false }).expect("import");
        let items = imported.project.pages[0].graphics().shapes();
        assert_eq!(items.len(), 1);
        let (w, h) = extent(&items[0]);
        assert!(near(w, 25.4) && near(h, 25.4), "{w} x {h} with {children:?}");
    }
}

#[test]
fn connectors_keep_their_route_and_lines_of_a_master_move_with_their_pin() {
    let masters = r#"<Master ID="1"><Shapes><Shape ID="5"><XForm><Width>1</Width><Height>1</Height><Angle>0</Angle></XForm><XForm1D><BeginX>0</BeginX><BeginY>1</BeginY><EndX>1</EndX><EndY>0</EndY></XForm1D>
<Geom IX="0"><MoveTo IX="1"><X>0</X><Y>0</Y></MoveTo><LineTo IX="2"><X>1</X><Y>0</Y></LineTo></Geom></Shape></Shapes></Master>
<Master ID="2"><Shapes><Shape ID="5"><XForm><Width>2</Width></XForm><XForm1D><BeginX>1</BeginX><BeginY>1</BeginY><EndX>3</EndX><EndY>1</EndY></XForm1D></Shape></Shapes></Master>"#;
    let shapes = r#"<Shape ID="1" Master="1"><XForm><PinX>3</PinX><PinY>3.5</PinY><Width>2</Width><Height>3</Height></XForm><XForm1D><BeginX>2</BeginX><BeginY>2</BeginY><EndX>4</EndX><EndY>5</EndY></XForm1D>
<Geom IX="0"><LineTo IX="2"><X>0</X><Y>3</Y></LineTo><LineTo IX="3"><X>2</X><Y>3</Y></LineTo></Geom></Shape>
<Shape ID="2" Master="2"><XForm><PinX>7</PinX><PinY>7</PinY></XForm></Shape>"#;
    let imported = import_with(vdx_masters(masters, shapes).as_bytes(), Options { fit: false }).expect("import");
    let items = imported.project.pages[0].graphics().shapes();
    assert_eq!(items.len(), 2);
    let route = &items[0].pts;
    assert_eq!(route.len(), 3);
    let start = route[0];
    assert!(near(route[1].x - start.x, 0.0) && near(route[1].y - start.y, -76.2), "{route:?}");
    assert!(near(route[2].x - start.x, 50.8) && near(route[2].y - start.y, -76.2), "{route:?}");
    // From (6, 7) to (8, 7), the route starts at (2, 2).
    assert!(near(items[1].a.x - start.x, 101.6) && near(items[1].b.x - start.x, 152.4), "{:?} {:?}", items[1].a, items[1].b);
    assert!(near(items[1].a.y - start.y, -127.0));
}

#[test]
fn masters_of_several_shapes_are_groups_and_missing_ones_are_named_in_groups() {
    let line = |id: u32| {
        format!(r#"<Shape ID="{id}"><XForm><PinX>1</PinX><PinY>1</PinY><Width>1</Width><Height>0</Height></XForm><Geom IX="0"><MoveTo IX="1"><X>0</X><Y>0</Y></MoveTo><LineTo IX="2"><X>1</X><Y>0</Y></LineTo></Geom></Shape>"#)
    };
    let masters = format!(r#"<Master ID="1"><Shapes>{}{}</Shapes></Master>"#, line(5), line(6));
    let shapes = r#"<Shape ID="1" Type="Group" Master="1"><XForm><PinX>3</PinX><PinY>3</PinY><Width>2</Width><Height>2</Height></XForm><Shapes><Shape ID="2" MasterShape="5"/><Shape ID="3" MasterShape="6"/></Shapes></Shape>"#;
    let imported = import(vdx_masters(&masters, shapes).as_bytes()).expect("import");
    assert_eq!(imported.project.pages[0].graphics().shapes().len(), 2);
    assert!(imported.left_out.is_empty(), "{:?}", imported.left_out);

    let missing = r#"<Shape ID="1" Type="Group" Master="99"><XForm><PinX>3</PinX><PinY>3</PinY></XForm><Shapes><Shape ID="2" MasterShape="5"><Text>X</Text></Shape></Shapes></Shape>"#;
    let imported = import(vdx_masters(&masters, missing).as_bytes()).expect("import");
    assert_eq!(imported.project.pages[0].texts.len(), 1);
    assert_eq!(imported.left_out.len(), 1);
}
