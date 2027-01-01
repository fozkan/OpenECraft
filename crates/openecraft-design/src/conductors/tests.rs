use super::*;
use crate::model::electrical::Nfpa;

fn us(id: &str, insulation: u32) -> Project {
    let mut prj = Project::default();
    prj.electrical.conditions.ambient = 30.0;
    prj.electrical.conditions.nfpa = Nfpa { tables: id.into(), insulation: Some(insulation), ..Default::default() };
    prj
}

fn sizes(rows: &[Row<Size>]) -> Vec<Size> {
    rows.iter().map(|r| r.key).collect()
}

/// Areas rise from row to row, values never fall down a column.
fn rising(name: &str, rows: &[Row<Size>], columns: usize) {
    assert!(rows.windows(2).all(|w| w[0].key.mm2() < w[1].key.mm2()), "{name}: sizes");
    for c in 0..columns {
        let values: Vec<Option<f32>> = rows.iter().map(|r| r.values[c]).collect();
        let first = values.iter().position(Option::is_some).unwrap();
        assert!(values[first..].iter().all(Option::is_some), "{name}: gap in column {c}");
        assert!(values[first..].windows(2).all(|w| w[0] < w[1]), "{name}: column {c}");
    }
    for r in rows {
        assert_eq!(r.values.len(), columns, "{name}");
        let row: Vec<f32> = r.values.iter().flatten().copied().collect();
        assert!(row.windows(2).all(|w| w[0] <= w[1]), "{name}: {:?}", r.key);
    }
}

#[test]
fn sizes_are_read_and_written_as_they_are_sold() {
    for (text, size, label) in [
        ("14 AWG", Size::Awg(14), "14 AWG"),
        ("AWG 1/0", Size::Awg(0), "1/0 AWG"),
        ("#4/0 awg", Size::Awg(-3), "4/0 AWG"),
        ("250 kcmil", Size::Kcmil(250), "250 kcmil"),
        ("500MCM", Size::Kcmil(500), "500 kcmil"),
        ("2,5 mm²", Size::Mm2(2.5), "2.5 mm²"),
    ] {
        assert_eq!(Size::parse(text), Some(size), "{text}");
        assert_eq!(size.label(), label);
    }
    assert!(["", "thick", "AWG", "kcmil", "0 mm²"].iter().all(|t| Size::parse(t).is_none()));
}

#[test]
fn the_ampacity_tables_have_the_shape_of_a_table() {
    for t in all() {
        assert!(!t.note.is_empty() && (t.metric() || !t.edition.is_empty()) && by_id(&t.id).is_some());
        assert!(t.columns.windows(2).all(|w| w[0] < w[1]));
        for a in &t.ampacity {
            rising(&format!("{} {} {}", t.id, a.table, a.material), &a.rows, t.columns.len());
        }
        t.rules();
    }
    // No size left out between 14 AWG and 1000 kcmil.
    let power = [14, 12, 10, 8, 6, 4, 3, 2, 1, 0, -1, -2, -3].map(Size::Awg).into_iter().chain([250, 300, 350, 400, 500, 600, 700, 750, 800, 900, 1000].map(Size::Kcmil));
    let power: Vec<Size> = power.collect();
    for (id, free_air) in [(NFPA_79, false), (NFPA_70, false), (NFPA_70, true)] {
        let found = sizes(&by_id(id).unwrap().table(Material::Copper, free_air).unwrap().rows);
        assert!(power.iter().all(|s| found.contains(s)), "{id}");
    }
}

#[test]
fn fixed_points_of_the_ampacity_tables() {
    let at = |id: &str, material, free_air, size: Size| by_id(id).unwrap().table(material, free_air).unwrap().rows.iter().find(|r| r.key == size).map(|r| r.values.clone());
    let v = |a: f32, b: f32, c: f32| Some(vec![Some(a), Some(b), Some(c)]);
    use Material::*;
    assert_eq!(at(NFPA_79, Copper, false, Size::Awg(12)), v(20.0, 25.0, 30.0));
    assert_eq!(at(NFPA_79, Copper, false, Size::Awg(-3)), v(195.0, 230.0, 260.0));
    assert_eq!(at(NFPA_70, Copper, false, Size::Awg(12)), v(20.0, 25.0, 30.0));
    assert_eq!(at(NFPA_70, Aluminium, false, Size::Awg(12)), v(15.0, 20.0, 25.0));
    assert_eq!(at(NFPA_70, Copper, true, Size::Awg(12)), v(30.0, 35.0, 40.0));
    // Where the two standards differ, both keep their value.
    assert_eq!(at(NFPA_79, Copper, false, Size::Kcmil(600)), v(355.0, 420.0, 475.0));
    assert_eq!(at(NFPA_70, Copper, false, Size::Kcmil(600)), v(350.0, 420.0, 475.0));
    assert_eq!(at(NFPA_79, Copper, false, Size::Awg(16)), v(10.0, 10.0, 18.0));
    assert_eq!(at(NFPA_70, Copper, false, Size::Awg(16)), v(10.0, 15.0, 20.0));
    // The aluminium column of 14 AWG is for copper-clad aluminium only.
    assert_eq!(at(NFPA_70, Aluminium, false, Size::Awg(14)), None);
}

/// The IEC values the program had before the tables became data.
#[test]
fn the_iec_table_is_unchanged() {
    let old: [(f32, f32); 14] = [
        (0.75, 7.6), (1.0, 10.4), (1.5, 13.5), (2.5, 18.3), (4.0, 25.0), (6.0, 32.0), (10.0, 44.0),
        (16.0, 60.0), (25.0, 77.0), (35.0, 97.0), (50.0, 117.0), (70.0, 149.0), (95.0, 180.0), (120.0, 208.0),
    ];
    let rows: Vec<(f32, f32)> = by_id(IEC_60204_1).unwrap().ampacity[0].rows.iter().map(|r| (r.key.mm2(), r.values[0].unwrap())).collect();
    assert_eq!(rows, old);
    assert_eq!(old.map(|x| crate::sizing::ampacity(x.0)), old.map(|x| Some(x.1)));
    assert_eq!(crate::sizing::sections().collect::<Vec<_>>(), old.iter().map(|x| x.0).chain([150.0, 185.0, 240.0, 300.0]).collect::<Vec<_>>());
}

#[test]
fn the_factors_cover_their_range_without_a_gap() {
    for t in all().iter().filter(|t| !t.metric()) {
        for f in [t.correction.as_ref().unwrap(), t.bundling.as_ref().unwrap()] {
            assert!(f.rows.windows(2).all(|w| w[0][1].unwrap() + 1.0 == w[1][0].unwrap()), "{} {}", t.id, f.table);
            for c in 2..f.rows[0].len() {
                let column: Vec<f32> = f.rows.iter().map_while(|r| r[c]).collect();
                assert!(column.windows(2).all(|w| w[0] > w[1]), "{} {}", t.id, f.table);
                assert!(f.rows[column.len()..].iter().all(|r| r[c].is_none()));
            }
        }
        let c = t.correction.as_ref().unwrap();
        assert_eq!(c.at(30.0).unwrap(), [Some(1.0); 3]);
        assert_eq!(c.at(40.0).unwrap(), [Some(0.82), Some(0.88), Some(0.91)]);
        assert_eq!(c.at(30.5).unwrap(), c.at(35.0).unwrap(), "between two ranges the hotter one");
        assert_eq!(t.bundling.as_ref().unwrap().at(50.0).unwrap(), [Some(0.35)]);
    }
}

#[test]
fn motor_tables() {
    let (t79, t70) = (by_id(NFPA_79).unwrap(), by_id(NFPA_70).unwrap());
    let p = |t: &Tables, d: &str, i: f32| t.motor_protection.as_ref().unwrap().percent(d, i);
    assert_eq!(p(t79, "breaker", 14.0), Some((250.0, 400.0)));
    assert_eq!(p(t70, "breaker", 120.0), Some((250.0, 300.0)));
    assert_eq!((p(t79, "td_j", 14.0), p(t79, "td_cc", 14.0)), (Some((175.0, 225.0)), Some((300.0, 400.0))));
    assert_eq!((p(t70, "td", 14.0), p(t70, "ntd", 14.0)), (Some((175.0, 225.0)), Some((300.0, 400.0))));
    assert_eq!(p(t79, "ntd_r", 14.0), Some((300.0, 300.0)));
    for (phases, hp, volts, amps) in [(3, "10", 460.0, 14.0), (3, "10 HP", 480.0, 14.0), (3, "1/2", 230.0, 2.2), (3, "7 1/2", 208.0, 24.2), (1, "7.5", 230.0, 40.0), (1, "1/6", 115.0, 4.4)] {
        assert_eq!(t79.motor_current(phases, horsepower(hp).unwrap(), volts).map(|x| x.0), Some(amps), "{hp}");
    }
    assert_eq!(t79.motor_current(3, 10.0, 400.0), None, "no column for 400 V");
    assert_eq!(t79.motor_current(3, 11.0, 460.0), None, "no row");
    assert_eq!((horsepower("5.5 kW"), horsepower("")), (None, None));
    for t in &t70.motor_current {
        let hp: Vec<f32> = t.rows.iter().map(|r| horsepower(&r.key).unwrap()).collect();
        assert!(hp.windows(2).all(|w| w[0] < w[1]), "{}", t.table);
        assert!(t.volts.windows(2).all(|w| w[0] < w[1]));
        for c in 0..t.volts.len() {
            let column: Vec<f32> = t.rows.iter().filter_map(|r| r.values[c]).collect();
            assert!(column.windows(2).all(|w| w[0] < w[1]), "{} {}", t.table, t.volts[c]);
        }
        assert!(t.rows.iter().all(|r| r.values.len() == t.volts.len() && r.values.iter().flatten().collect::<Vec<_>>().windows(2).all(|w| w[0] >= w[1])));
    }
    let group = &t79.group_protection.as_ref().unwrap().rows;
    rising("table 7.2.10.4", group, 1);
    assert_eq!((group[0].values[0], group[12].values[0]), (Some(60.0), Some(800.0)));
}

#[test]
fn ratings_and_impedances() {
    let t = by_id(NFPA_70).unwrap();
    let r = t.ratings.as_ref().unwrap();
    assert!(r.values.windows(2).all(|w| w[0] < w[1]));
    assert_eq!((r.values.len(), r.values[0], r.values[37]), (38, 10.0, 6000.0));
    assert_eq!((r.at_least(24.5, false), r.at_least(25.0, false), r.at_least(4.0, false), r.at_least(4.0, true)), (25.0, 25.0, 10.0, 6.0));
    let falling = |t: &BySize, columns: std::ops::Range<usize>| {
        assert!(t.rows.windows(2).all(|w| w[0].key.mm2() < w[1].key.mm2()), "{}", t.table);
        for c in columns {
            let column: Vec<f32> = t.rows.iter().filter_map(|r| r.values[c]).collect();
            assert!(column.windows(2).all(|w| w[0] > w[1]), "{} column {c}", t.table);
        }
    };
    falling(t.resistance.as_ref().unwrap(), 1..3);
    falling(t.impedance.as_ref().unwrap(), 2..8);
    // The areas of the table are those of the definition, within the rounding of the table.
    for r in &t.resistance.as_ref().unwrap().rows {
        assert!((r.values[0].unwrap() / r.key.mm2() - 1.0).abs() < 0.01, "{:?}", r.key);
    }
    let z = t.impedance(Material::Copper, Size::Awg(10)).unwrap();
    assert!((z.0 - 3.9f32.hypot(0.207)).abs() < 1e-4);
    // Table 9 has neither 18 AWG nor 600 V conductors above 1000 kcmil: the resistance of table 8.
    assert_eq!(t.impedance(Material::Copper, Size::Awg(18)), Some((26.1, "chapter 9, table 8")));
    assert_eq!(t.impedance(Material::Copper, Size::Awg(20)), None);
}

#[test]
fn a_capacity_takes_the_factors_and_the_terminals() {
    let t = by_id(NFPA_79).unwrap();
    // 12 AWG, 90 °C, 40 °C, six conductors: 30 × 0.91 × 0.8 = 21.8 A, the 60 °C terminals end at 20 A.
    let mut prj = us(NFPA_79, 90);
    prj.electrical.conditions.ambient = 40.0;
    prj.electrical.conditions.grouped = 2;
    let c = t.capacity(&prj, Size::Awg(12), None).unwrap();
    assert_eq!((c.current, c.small, c.basis.conductors, c.basis.terminals), (20.0, Some(20.0), 6, Some(60.0)));
    assert_eq!(c.basis.text(), "NFPA 79:2024, table 12.5.1: 12 AWG at 90 °C, ambient 40 °C × 0.91, 6 conductors × 0.8; number of conductors not stated; terminals not stated, by the size (NFPA 70, 110.14(C)); limited by the terminals to the 60 °C column");
    prj.electrical.conditions.nfpa.terminals = Some(75);
    let c = t.capacity(&prj, Size::Awg(12), None).unwrap();
    assert!((c.current - 21.84).abs() < 1e-3 && c.basis.terminals.is_none());
    // Conductors, not circuits: the count given wins.
    prj.electrical.conditions.nfpa.conductors = Some(3);
    assert!((t.capacity(&prj, Size::Awg(12), None).unwrap().current - 25.0).abs() < 1e-3);
    // The cores of a cable count where the project states no number; what the number decides is told.
    prj.electrical.conditions.nfpa.conductors = None;
    prj.electrical.conditions.grouped = 1;
    let c = t.capacity(&prj, Size::Awg(12), Some(24)).unwrap();
    assert!(c.basis.conductors == 24 && (c.current - 30.0 * 0.91 * 0.45).abs() < 1e-3);
    assert_eq!(t.undecided(&prj, Size::Awg(12), Some(24), |c| c.current >= 20.0), Some(Gap::Conductors));
    // Above 1 AWG the terminals are for 75 °C.
    assert_eq!(t.capacity(&us(NFPA_79, 90), Size::Awg(0), None).unwrap().current, 150.0);
    // mm² counts as the size below it.
    let c = t.capacity(&us(NFPA_79, 75), Size::Mm2(2.5), None).unwrap();
    assert_eq!((c.current, c.basis.size), (15.0, Size::Awg(14)));
    assert_eq!(t.row_size(Size::Mm2(3.3)), Some(Size::Awg(12)));
}

#[test]
fn what_the_tables_do_not_have_is_a_gap() {
    let t = by_id(NFPA_79).unwrap();
    // Without the insulation the lowest column counts, and the basis says so.
    let mut prj = us(NFPA_79, 75);
    prj.electrical.conditions.nfpa.insulation = None;
    let c = t.capacity(&prj, Size::Awg(14), None).unwrap();
    assert_eq!(c.current, 15.0);
    assert!(c.basis.text().contains("insulation not stated, 60 °C column used"));
    // 26 AWG has no value there, and the one at 75 °C is no lower bound.
    assert_eq!(t.capacity(&prj, Size::Awg(26), None), Err(Gap::Insulation));
    let decides = |prj: &Project, amps: f32| t.undecided(prj, Size::Awg(1), None, |c| c.current >= amps);
    // 1 AWG: 110 A at 60 °C, 145 A at 90 °C insulation and terminals.
    assert_eq!((decides(&prj, 140.0), decides(&prj, 150.0)), (Some(Gap::Insulation), None));
    prj.electrical.conditions.nfpa.insulation = Some(75);
    assert_eq!((decides(&prj, 130.0), decides(&prj, 140.0)), (Some(Gap::Terminals), None));
    prj.electrical.conditions.nfpa.terminals = Some(60);
    assert_eq!(decides(&prj, 130.0), None);
    assert_eq!(t.capacity(&us(NFPA_79, 70), Size::Awg(14), None), Err(Gap::Value));
    assert_eq!(t.capacity(&us(NFPA_79, 75), Size::Awg(13), None), Err(Gap::Value));
    assert_eq!(t.capacity(&us(NFPA_79, 75), Size::Kcmil(1250), None), Err(Gap::Value));
    assert_eq!(t.capacity(&us(NFPA_79, 75), Size::Mm2(0.01), None), Err(Gap::Value));
    assert_eq!(t.capacity(&us(NFPA_79, 75), Size::Awg(28), None), Err(Gap::Value), "no value for terminals of 60 °C");
    let mut hot = us(NFPA_79, 60);
    hot.electrical.conditions.ambient = 60.0;
    assert_eq!(t.capacity(&hot, Size::Awg(14), None), Err(Gap::Ambient));
    let mut aluminium = us(NFPA_79, 75);
    aluminium.electrical.conditions.material = Material::Aluminium;
    assert_eq!(t.capacity(&aluminium, Size::Awg(6), None), Err(Gap::Value));
}

#[test]
fn the_standard_of_the_project_chooses_the_tables() {
    let id = |prj: &Project| of(prj).map(|t| t.id.as_str());
    let mut prj = Project::default();
    assert_eq!(id(&prj), Some(IEC_60204_1));
    for (set, tables) in [("ul508a", NFPA_79), ("nfpa79", NFPA_79), ("nfpa70", NFPA_70), ("iec60204-1", IEC_60204_1), ("emc", IEC_60204_1)] {
        prj.electrical.standards = vec![set.into()];
        assert_eq!(id(&prj), Some(tables), "{set}");
    }
    // A new project with the US conventions has no rule set yet; one that names IEC keeps it.
    let mut prj = Project::default();
    openecraft_model::us::adopt(&mut prj).unwrap();
    assert_eq!(id(&prj), Some(NFPA_79));
    prj.electrical.standards = vec!["iec60204-1".into()];
    assert_eq!(id(&prj), Some(IEC_60204_1));
    prj.electrical.conditions.nfpa.tables = NFPA_70.into();
    assert_eq!(id(&prj), Some(NFPA_70));
    prj.electrical.conditions.nfpa.tables = "nfpa70-2099".into();
    assert_eq!(id(&prj), None);
    assert_eq!(crate::sizing::capacity(&prj, 2.5), None, "no other table instead");
}
