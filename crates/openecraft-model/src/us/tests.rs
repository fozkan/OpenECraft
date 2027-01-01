use super::*;
use crate::geom::p;

#[test]
fn a_project_measures_in_millimetres_until_it_adopts_the_us_conventions() {
    let mut prj = Project::default();
    assert!(!inches(&prj));
    assert_eq!(prj.layout.units, LayoutUnits::Millimetres);
    assert_eq!(dimension_units(&prj, 1.0), (1.0, "", 0));
    adopt(&mut prj).unwrap();
    assert!(inches(&prj));
    let (per_mm, unit, decimals) = dimension_units(&prj, 1.0);
    assert!((per_mm * INCH - 1.0).abs() < 1e-6);
    assert_eq!((unit, decimals), ("in", 2));
    assert_eq!(prj.standards.order, ["nfpa"]);
    assert_eq!(properties::get(&prj, &Object::Project, "project.standard"), "NFPA");
    assert_eq!(prj.layout.units, LayoutUnits::Inches);
    prj.layout.units = LayoutUnits::FractionalInches;
    adopt(&mut prj).unwrap();
    assert_eq!(prj.standards.order, ["nfpa"], "taken up once");
    assert_eq!(prj.layout.units, LayoutUnits::FractionalInches, "fractions chosen before stay");
}

#[test]
fn the_ladder_frame_numbers_its_rungs_after_the_page() {
    let mut prj = Project::default();
    adopt(&mut prj).unwrap();
    prj.pages[0].name = "20".into();
    let f = crate::frame::of_page(&prj, 0);
    assert_eq!((f.paper, f.column_count(), f.row_count()), (crate::frame::Paper::Tabloid, 2, 30));
    let (x0, x1) = (f.column_centre(0), f.column_centre(1));
    let (top, bottom) = (f.row_centre(0), f.row_centre(29));
    assert_eq!(f.rung("20", p(x0, top)).as_deref(), Some("2001"));
    assert_eq!(f.rung("20", p(x0, bottom)).as_deref(), Some("2030"));
    assert_eq!(f.rung("20", p(x1, top)).as_deref(), Some("2031"));
    assert_eq!(f.rung("20", p(x1, bottom)).as_deref(), Some("2060"));
    assert_eq!(crate::frame::column_range(&prj, 0), ("2001".to_string(), "2060".to_string()));
    // A cross reference names the rung alone: it names the page too.
    assert_eq!(crate::frame::reference(&prj, 0, p(x1, top)), format!("{}2031", prj.xref.prefix));
    assert_eq!(crate::frame::column_of(&prj, 0, p(x0, bottom)), "2030");
    let zero = crate::frame::PlotFrame { ladder: Some(crate::frame::Ladder { first: 0, page_prefix: false }), ..f.clone() };
    assert_eq!(zero.rung("20", p(x1, top)).as_deref(), Some("30"));
    assert_eq!(crate::frame::of_page(&Project::default(), 0).rung("1", p(x0, top)), None, "other frames have columns");
}

#[test]
fn layout_units_write_millimetres_as_before_and_inches_with_decimals_or_fractions() {
    let [mm, inch, fraction] = LayoutUnits::ALL;
    assert_eq!(LayoutUnits::default(), mm);
    assert_eq!((mm.value(600.4), mm.length(940.0), mm.size(&[600.0, 800.0]), mm.drawn(600.0)), ("600".into(), "940 mm".into(), "600 × 800 mm".into(), "600".into()));
    assert_eq!((mm.dimension(35.0), mm.dimension(12.54)), ("35".into(), "12.5".into()));
    assert_eq!((inch.length(600.0), inch.size(&[600.0, 800.0]), inch.dimension(12.7)), ("23.62 in".into(), "23.62 × 31.50 in".into(), "0.50 in".into()));
    assert_eq!(fraction.size(&[600.0, 800.0]), "23 5/8\" × 31 1/2\"");
    for u in LayoutUnits::ALL {
        assert_eq!(LayoutUnits::from_key(u.key()), Some(u));
    }
}

#[test]
fn fractions_of_an_inch_are_rounded_to_a_sixteenth_and_reduced() {
    let sixteenths = |n: f32| fractional_inches(n * INCH / 16.0);
    let expected = ["0\"", "1/16\"", "1/8\"", "3/16\"", "1/4\"", "5/16\"", "3/8\"", "7/16\"", "1/2\"", "9/16\"", "5/8\"", "11/16\"", "3/4\"", "13/16\"", "7/8\"", "15/16\"", "1\""];
    for (n, text) in expected.into_iter().enumerate() {
        assert_eq!(sixteenths(n as f32), text);
    }
    assert_eq!(sixteenths(198.0), "12 3/8\"");
    assert_eq!(sixteenths(15.6), "1\"", "rounded up to a whole inch");
    assert_eq!((sixteenths(-24.0), sixteenths(-0.4)), ("-1 1/2\"".into(), "0\"".into()));
}

#[test]
fn a_new_dimension_takes_the_settings_before_the_places_of_its_unit() {
    let mut prj = Project::default();
    adopt(&mut prj).unwrap();
    assert_eq!(new_dimension(&prj, 1.0).decimals, 2);
    crate::settings::set(&mut prj, "dimension_decimals", "3").unwrap();
    crate::settings::set(&mut prj, "dimension_ends", "dot").unwrap();
    let d = new_dimension(&prj, 1.0);
    assert_eq!((d.decimals, d.unit.as_str(), d.end.key()), (3, "in", "dot"));
}
