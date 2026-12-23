use super::*;
use crate::model::DeviceData;
use crate::panel::PanelItem;
use crate::parts::{Part, PartRef};

fn close(a: f32, b: f32, tolerance: f32) -> bool {
    (a - b).abs() <= tolerance
}

fn climate(installation: Installation) -> Climate {
    Climate { installation, ..Default::default() }
}

#[test]
fn the_worked_example_of_abb() {
    // ABB, Electrical installation handbook vol. 1, annex B: a wall mounted enclosure
    // of 1.44 x 2.0 x 0.84 m without openings and partitions with 784 W.
    let v = calculate(&climate(Installation::WallMounted), 1.44, 2.0, 0.84, 784.0);
    assert_eq!(v.len(), 1);
    let c = v[0];
    // Ae = 1.4 · 1.21 + 0.9 · 2.88 + 0.5 · 2.88 + 2 · 0.9 · 1.68 = 8.749 m².
    assert!(close(c.surface, 8.749, 1e-3), "{}", c.surface);
    // k between 8.5 m² (0.115) and 9 m² (0.11); f = 2^1.35 / (1.44 · 0.84) with c of
    // installation type 3 between f = 2 (1.25) and 2.5 (1.275).
    assert!(close(c.k, 0.11251, 1e-4) && close(c.shape, 2.1074, 1e-3) && close(c.c, 1.25537, 1e-4), "{c:?}");
    assert_eq!((c.d, c.x, c.beyond_curves), (1.0, 0.804, false));
    assert!(close(c.half, 23.889, 0.01) && close(c.top, 29.990, 0.01), "{c:?}");
    // ABB reads k as 0.112: 23.8 K and 29.8 K.
    assert!(close(c.half, 23.8, 0.15) && close(c.top, 29.8, 0.25));
    // The characteristic: a straight line through mid-height and the top.
    assert!(close(c.rise_at(0.75), (c.half + c.top) / 2.0, 1e-3));
    assert!(close(c.rise_at(1.0), c.top, 1e-4) && c.rise_at(0.2) < c.half);
}

#[test]
fn small_enclosures_keep_the_rise_of_three_quarters_up_to_the_roof() {
    // 0.6 x 0.8 x 0.25 m on a wall: Ae = 1.4 · 0.15 + 1.4 · 0.48 + 1.8 · 0.2 = 1.242 m².
    let c = calculate(&climate(Installation::WallMounted), 0.6, 0.8, 0.25, 100.0)[0];
    assert!(close(c.surface, 1.242, 1e-4));
    // k between 1.2 (0.54) and 1.25 m² (0.524); c by g = h / w = 1.333 between 1.3
    // (1.22) and 1.4 (1.226); no factor d.
    assert!(close(c.k, 0.52656, 1e-4) && close(c.c, 1.222, 1e-4) && close(c.shape, 1.3333, 1e-3), "{c:?}");
    assert_eq!((c.d, c.x), (1.0, 0.804));
    assert!(close(c.half, 21.352, 0.01) && close(c.top, 26.093, 0.01), "{c:?}");
    assert!(close(c.rise_at(0.75), c.top, 1e-4) && close(c.rise_at(1.0), c.top, 1e-4));
    assert!(close(c.rise_at(0.625), 23.723, 0.01));
    // Partitions do not count up to 1.25 m².
    let mut cl = climate(Installation::WallMounted);
    cl.partitions = 2;
    assert_eq!(calculate(&cl, 0.6, 0.8, 0.25, 100.0)[0], c);
}

#[test]
fn ventilation_openings_and_partitions() {
    // 1.0 x 2.0 x 0.6 m free-standing, 300 cm² inlet, two partitions, 500 W:
    // Ae = 1.4 · 0.6 + 1.8 · 2.0 + 1.8 · 1.2 = 6.6 m².
    let mut cl = climate(Installation::FreeStanding);
    (cl.inlet, cl.outlet, cl.partitions) = (300.0, 400.0, 2);
    let c = calculate(&cl, 1.0, 2.0, 0.6, 500.0)[0];
    assert!(close(c.surface, 6.6, 1e-4));
    // k of the 300 cm² row between 6 (0.115) and 7 m² (0.106); c of the 300 cm² row
    // by f = 2^1.35 / 0.6 = 4.2485 between 4 (1.82) and 5 (1.86); d = 1.1, x = 0.715.
    assert!(close(c.k, 0.1096, 1e-4) && close(c.c, 1.82994, 1e-4) && close(c.d, 1.1, 1e-6), "{c:?}");
    assert_eq!(c.x, 0.715);
    assert!(close(c.half, 10.256, 0.01) && close(c.top, 18.767, 0.01), "{c:?}");
    // Without openings the same enclosure takes d = 1.15 and x = 0.804.
    cl.inlet = 0.0;
    let closed = calculate(&cl, 1.0, 2.0, 0.6, 500.0)[0];
    assert_eq!((closed.d, closed.x), (1.15, 0.804));
    // Openings below 10 cm² do not count.
    cl.inlet = 5.0;
    assert_eq!(calculate(&cl, 1.0, 2.0, 0.6, 500.0)[0], closed);
}

#[test]
fn wide_enclosures_are_divided_into_sections() {
    // 2.4 m wide: two fictitious sections of 1.2 m with 500 W each, the side between
    // them not counted: Ae = 1.4 · 0.72 + 1.8 · 2.4 + 0.9 · 1.2 = 6.408 m².
    let v = calculate(&climate(Installation::FreeStanding), 2.4, 2.0, 0.6, 1000.0);
    assert_eq!(v.len(), 2);
    assert_eq!(v[0], v[1]);
    let c = v[0];
    assert!(close(c.surface, 6.408, 1e-3));
    // k between 6 (0.14) and 6.5 m² (0.135); f = 3.540, c of type 1 between 3.5
    // (1.35) and 4 (1.37).
    assert!(close(c.k, 0.13592, 1e-4) && close(c.c, 1.35162, 1e-4), "{c:?}");
    assert!(close(c.half, 20.103, 0.01) && close(c.top, 27.171, 0.01), "{c:?}");
    // At the end of a suite only the outer side counts.
    let v = calculate(&climate(Installation::EndFreeStanding), 2.4, 2.0, 0.6, 1000.0);
    assert!(v[0].surface > v[1].surface);
}

#[test]
fn surface_factors_and_curves() {
    // Every neighbour, wall or covered roof takes surface away.
    let ae = |i: Installation| calculate(&climate(i), 1.0, 2.0, 0.5, 100.0)[0].surface;
    assert!(ae(Installation::FreeStanding) > ae(Installation::WallMounted));
    assert!(ae(Installation::WallMounted) > ae(Installation::MiddleWallMounted));
    assert!(ae(Installation::MiddleWallMounted) > ae(Installation::MiddleWallMountedCovered));
    assert_eq!(installation_type(Installation::MiddleWallMounted), 5);
    // Outside the curves their last value is taken and the result says so.
    assert_eq!(curve(&K_CLOSED, 20.0), (0.085, true));
    assert_eq!(curve(&K_CLOSED, 1.25), (0.524, false));
    let (k, beyond) = family(&K_OPEN, &K_OPEN_AE, 75.0, 2.0);
    assert!(close(k, 0.275, 1e-4) && !beyond);
    assert!(family(&C_OPEN, &C_OPEN_F, 900.0, 3.0).1);
}

#[test]
fn enclosure_data_of_the_maker() {
    let p = |t: &str| Part { tech_data: t.into(), ..Default::default() };
    assert_eq!(permissible_loss(&p("Rated current: 250 A\nPower loss at 20 K: 87.2 W")), Some((87.2, Some(20.0))));
    assert_eq!(permissible_loss(&p("Permissible power loss: 250 W")), Some((250.0, None)));
    assert_eq!(permissible_loss(&p("Power loss: 7.5 W")), None);
}

fn device(id: u64, tag: &str, part: &str, y: f32) -> PanelItem {
    PanelItem { id, kind: ItemKind::Device, tag: tag.into(), part: part.into(), x: 100.0, y, w: 50.0, h: 100.0, d: 80.0, ..Default::default() }
}

/// A board of 600 x 800 x 250 mm with a 63 A switch of 12 W, three 16 A breakers of
/// 3 W each and a power supply of 8 W without a rated current.
fn board(enclosure_data: &str) -> Project {
    let mut prj = Project::new_default();
    prj.parts.push(Part { number: "ENC".into(), tech_data: enclosure_data.into(), ..Default::default() });
    prj.parts.push(Part { number: "Q63".into(), tech_data: "Rated current: 63 A\nPower loss: 12 W".into(), ..Default::default() });
    prj.parts.push(Part { number: "F16".into(), current: "16 A".into(), tech_data: "Power loss: 3 W\nMax temperature: 50 °C".into(), ..Default::default() });
    prj.parts.push(Part { number: "PS".into(), tech_data: "Power loss: 8 W".into(), ..Default::default() });
    let mut items = Vec::new();
    for (i, (tag, part, y)) in [("-Q1", "Q63", 100.0), ("-F1", "F16", 300.0), ("-F2", "F16", 300.0), ("-F3", "F16", 300.0), ("-T1", "PS", 500.0)].into_iter().enumerate() {
        prj.devices.insert(tag.into(), DeviceData { parts: vec![PartRef { number: part.into(), count: 1, total: false, ..Default::default() }], ..Default::default() });
        items.push(device(i as u64 + 1, tag, part, y));
    }
    prj.layout.enclosures.push(Enclosure { name: "+B1".into(), part: "ENC".into(), width: 600.0, height: 800.0, depth: 250.0, items, ..Default::default() });
    prj
}

#[test]
fn losses_of_the_circuits_at_80_percent() {
    let prj = board("");
    let v = verify(&prj, &prj.layout.enclosures[0]);
    // 12 + 3 · 3 W with a rated current count 0.64 of it, the power supply all of it.
    assert!(close(v.rated_loss, 29.0, 1e-4) && close(v.loss, 0.64 * 21.0 + 8.0, 1e-4), "{v:?}");
    assert_eq!(v.current, Some(63.0));
    // No permissible loss of the enclosure: calculated with IEC/TR 60890.
    assert_eq!(v.method, Method::Calculation);
    let calc = v.calculation.unwrap();
    assert!(close(calc.surface, 1.242, 1e-4));
    assert!(close(calc.half, 0.52656 * v.loss.powf(0.804), 0.01));
    assert_eq!(v.devices.len(), 5);
    // 35 °C ambient; the breakers in the middle with their 50 °C, the others with the
    // project's 55 °C for devices without data.
    let f1 = v.devices.iter().find(|d| d.tag == "-F1").unwrap();
    assert!(f1.from_part && f1.limit == 50.0 && close(f1.height, 1.0 - (300.0 + crate::panel::PLATE_MARGIN) / 800.0, 1e-3), "{f1:?}");
    let q1 = v.devices.iter().find(|d| d.tag == "-Q1").unwrap();
    assert!(!q1.from_part && q1.limit == 55.0);
    assert!(close(q1.air, 35.0 + calc.rise_at(q1.height), 1e-3));
    assert_eq!(v.passed(), Some(true));
}

#[test]
fn single_compartment_within_the_permissible_loss() {
    let mut prj = board("Power loss at 20 K: 30 W");
    let v = verify(&prj, &prj.layout.enclosures[0]);
    assert_eq!(v.method, Method::Permissible);
    assert_eq!(v.permissible, Some((30.0, Some(20.0))));
    // 21.44 W within 30 W, but the breakers stand only 50 °C, not 35 + 20 °C.
    assert_eq!(v.passed(), Some(false));
    let hot: Vec<&str> = v.devices.iter().filter(|d| d.too_warm()).map(|d| d.tag.as_str()).collect();
    assert_eq!(hot, ["-F1", "-F2", "-F3"]);
    let issues = check_issues(&prj);
    assert_eq!(issues.len(), 3, "{issues:?}");
    prj.parts.retain(|p| p.number != "ENC");
    prj.parts.push(Part { number: "ENC".into(), tech_data: "Permissible power loss: 20 W".into(), ..Default::default() });
    let v = verify(&prj, &prj.layout.enclosures[0]);
    assert_eq!(v.passed(), Some(false));
    assert!(check_issues(&prj)[0].contains("21 W"), "{:?}", check_issues(&prj));
    // Partitions: not a single compartment, calculated instead.
    prj.layout.enclosures[0].climate.partitions = 1;
    assert_eq!(verify(&prj, &prj.layout.enclosures[0]).method, Method::Calculation);
}

#[test]
fn beyond_the_calculation_a_test_is_needed() {
    let mut prj = board("");
    let c = &mut prj.layout.enclosures[0].climate;
    (c.inlet, c.outlet) = (100.0, 105.0);
    let v = verify(&prj, &prj.layout.enclosures[0]);
    assert_eq!((v.method, v.reason, v.passed()), (Method::Test, Some("Air outlet smaller than 1.1 times the inlet"), None));
    prj.layout.enclosures[0].climate.outlet = 0.0;
    prj.layout.enclosures[0].climate.inlet = 0.0;
    prj.parts.iter_mut().find(|p| p.number == "Q63").unwrap().tech_data = "Rated current: 2000 A\nPower loss: 12 W".into();
    assert_eq!(verify(&prj, &prj.layout.enclosures[0]).reason, Some("Rated current above 1600 A"));
    assert!(check_issues(&prj)[0].contains("by test"));
}

#[test]
fn too_much_loss_makes_devices_too_warm() {
    let mut prj = board("");
    prj.layout.enclosures[0].climate.extra_loss = 150.0;
    let v = verify(&prj, &prj.layout.enclosures[0]);
    assert_eq!(v.passed(), Some(false));
    // 13.44 + 8 + 150 W: the air at the top rises by 0.52656 · 171.44^0.804 · 1.222 =
    // 40.25 K.
    assert!(close(v.calculation.unwrap().top, 40.25, 0.02), "{:?}", v.calculation);
    assert!(v.devices.iter().filter(|d| d.too_warm()).count() >= 4);
    let t = table(&prj);
    assert_eq!(t.rows.len(), 1);
    assert!(t.rows[0][9].contains("-Q1"), "{:?}", t.rows[0]);
}

fn check_issues(prj: &Project) -> Vec<String> {
    problems(prj).iter().map(|i| i.message()).collect()
}

/// The power loss set at a device replaces the one of its parts everywhere (#1473).
#[test]
fn power_loss_set_at_a_device() {
    use crate::properties::{get_origin, set, Object, Origin};
    let mut prj = board("");
    let t1 = Object::Device("-T1".into());
    assert_eq!(get_origin(&prj, &t1, "device.power_loss"), ("8".to_string(), Origin::Part));
    set(&mut prj, &t1, "device.power_loss", "100 W").unwrap();
    // Half load at the switch: 6 W, taken as they are instead of at 80 % of the rated current.
    set(&mut prj, &Object::Device("-Q1".into()), "device.power_loss", "6").unwrap();
    let e = &prj.layout.enclosures[0];
    let v = verify(&prj, e);
    assert!(close(v.rated_loss, 115.0, 1e-4) && close(v.loss, 106.0 + 0.64 * 9.0, 1e-4), "{v:?}");
    assert_eq!(v.current, Some(63.0));
    assert!(close(crate::climate::calculate(&prj, e).loss, 115.0, 1e-4));
    let map = crate::panel::thermal::heat_map(&prj, e);
    assert!(map.sources.iter().any(|s| close(s.loss, 100.0, 1e-4)));
    // A device whose part has no power loss is no longer listed.
    prj.parts.iter_mut().find(|p| p.number == "PS").unwrap().tech_data.clear();
    assert!(verify(&prj, &prj.layout.enclosures[0]).without_data.is_empty());
    set(&mut prj, &t1, "device.power_loss", "").unwrap();
    assert_eq!(verify(&prj, &prj.layout.enclosures[0]).without_data, ["-T1"]);
}

/// A strip and some of its terminals placed separately give off the heat of the strip once.
#[test]
fn device_placed_twice_counts_once() {
    let mut prj = board("");
    prj.layout.enclosures[0].items.push(device(9, "-T1", "PS", 650.0));
    let e = &prj.layout.enclosures[0];
    assert!(close(crate::climate::calculate(&prj, e).loss, 29.0, 1e-4));
    let sum: f32 = crate::panel::thermal::heat_map(&prj, e).sources.iter().map(|s| s.loss).sum();
    assert!(close(sum, 29.0, 1e-3), "{sum}");
}

/// Climate and verification count the same devices: a part only the built-in catalog has, a default of the project
/// (reduced to the load like a part's loss) and one of a function definition for a symbol without device data.
#[test]
fn losses_of_the_catalog_and_of_defaults() {
    use crate::model::{functions::FunctionDef, Page, PageKind, SymbolInst};
    let total = |prj: &Project| {
        let e = &prj.layout.enclosures[0];
        let v = verify(prj, e);
        assert!(close(v.rated_loss, crate::climate::calculate(prj, e).loss, 1e-4), "{v:?}");
        (v.rated_loss, v.loss)
    };
    let mut prj = board("");
    prj.devices.get_mut("-T1").unwrap().parts[0].number = "GEN.PS-24DC-5A".into();
    assert!(close(total(&prj).0, 21.0 + 13.0, 1e-4));

    let mut prj = board("");
    prj.parts.iter_mut().find(|p| p.number == "F16").unwrap().tech_data.clear();
    prj.property_db.project_defaults.insert("device.power_loss".into(), "5".into());
    let (rated, loaded) = total(&prj);
    assert!(close(rated, 35.0, 1e-4) && close(loaded, 0.64 * 27.0 + 8.0, 1e-4), "{rated} {loaded}");
    assert_eq!(crate::climate::own_loss(&prj, "-F1"), None);

    let mut prj = board("");
    let def = FunctionDef { key: "own.heater".into(), defaults: [("device.power_loss".to_string(), "40".to_string())].into(), ..Default::default() };
    prj.property_db.functions.push(def);
    let mut page = Page::new(900, "1", "", PageKind::Schematic);
    page.symbols.push(SymbolInst { id: 901, sym: "coil".into(), tag: "-E1".into(), function_def: "own.heater".into(), ..Default::default() });
    prj.pages.push(page);
    prj.layout.enclosures[0].items.push(device(9, "-E1", "", 650.0));
    let (rated, loaded) = total(&prj);
    assert!(close(rated, 69.0, 1e-4) && close(loaded, 0.64 * 21.0 + 48.0, 1e-4), "{rated} {loaded}");
}
