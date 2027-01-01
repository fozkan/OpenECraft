use super::*;
use crate::panel::{Enclosure, Face};

fn project(names: &[&str]) -> Project {
    let mut prj = Project::default();
    prj.info.name = "Pump station".into();
    prj.info.revision = "B".into();
    for (i, n) in names.iter().enumerate() {
        prj.layout.enclosures.push(Enclosure { id: i as u64 + 1, name: n.to_string(), ..Default::default() });
    }
    prj
}

fn machine(format: &str) -> Machine {
    Machine { program_name: format.into(), ..machines::builtin().remove(0) }
}

fn sheet(face: Face) -> Option<Sheet> {
    Some(face.into())
}

#[test]
fn a_name_follows_the_format_of_the_machine() {
    let prj = project(&["+CAB1", "+CAB2"]);
    let named = |format: &str, enc: usize, sheet: Option<Sheet>| {
        let (name, problem) = name(&prj, enc, sheet, &machine(format));
        assert_eq!(problem, None, "{format}");
        name
    };
    assert_eq!(named("", 0, sheet(Face::Plate)), "CAB1_plate");
    assert_eq!(named("{project}-{revision}-{enclosure}-{sheet}", 1, sheet(Face::Door)), "Pump_station-B-CAB2-door");
    let all = sheets(&prj.layout.enclosures[0]);
    let door = all.iter().position(|s| s.face == Face::Door).unwrap() + 1;
    assert_eq!(named("{enclosure_number:2}{number:2}", 1, sheet(Face::Door)), format!("02{door:02}"));
    assert_eq!(named("{enclosure_number}-{number}", 0, sheet(Face::Door)), format!("1-{door}"));
    // The copper bars come after the sheets, the whole of a door of leaves after them.
    let bars = all.len() + 1;
    assert_eq!(named("", 0, None), "CAB1_bars");
    assert_eq!(named("P{enclosure_number}{number:3}", 0, None), format!("P1{bars:03}"));
    assert_eq!(named("P{enclosure_number}{number:3}", 0, Some(Sheet { face: Face::Door, leaf: Some(7) })), format!("P1{:03}", bars + 1));
}

#[test]
fn a_format_that_gives_one_name_twice_or_no_file_name_is_refused() {
    for good in ["", "  ", "{enclosure}_{sheet}", "{enclosure_number}{number:4}", "{enclosure_number:2}{number}", "{project}-{enclosure}-{number}"] {
        assert_eq!(check(&machine(good)), Ok(()), "{good}");
    }
    let long = "x".repeat(200) + "{enclosure}{sheet}";
    for bad in ["program", "{enclosure}", "{sheet}", "{enclosure}{sheet", "{enclosure}sheet}", "{enclosure}{sheet}{date}", "{enclosure:3}{sheet}", "{enclosure}{number:x}", "{enclosure}{number:99}", "{enclosure}/{sheet}", "..\\{enclosure}{sheet}", "{enclosure}{sheet}?", "{enclosure}{sheet}.", "{enclosure}\n{sheet}", "{}{enclosure}{sheet}", "{enclosure_number}{number}", &long] {
        assert!(check(&machine(bad)).is_err(), "{bad}");
        // From the file of a project: the name without a format, and it is said.
        let (name, problem) = name(&project(&["+CAB1"]), 0, sheet(Face::Plate), &machine(bad));
        assert!(name == "CAB1_plate" && problem.is_some(), "{bad}");
    }
}

/// Every program of a project on the machines it is made on.
fn all_names(prj: &Project) -> Vec<String> {
    let mf = &prj.layout.manufacturing;
    let of = |i: usize, s: Option<Sheet>, id: &str| name(prj, i, s, &machines::get(prj, id).unwrap()).0;
    (0..prj.layout.enclosures.len())
        .flat_map(|i| {
            let mut v: Vec<String> = sheets(&prj.layout.enclosures[i]).into_iter().map(|s| of(i, Some(s), mf.machine_of(s.face))).collect();
            v.push(of(i, None, &mf.bar_machine));
            v
        })
        .collect()
}

#[test]
fn two_programs_of_a_project_never_get_one_name() {
    let names: Vec<String> = (1..=12).map(|i| format!("+A{i}")).chain(["+COM".into(), "+a1".into(), "+".into()]).collect();
    let mut prj = project(&names.iter().map(String::as_str).collect::<Vec<_>>());
    let machine = |id: &str, format: &str| Machine { id: id.into(), ..machine(format) };
    // The text of one format is the number of the other, here for the door and the last sheet.
    let all = sheets(&prj.layout.enclosures[0]);
    let door = all.iter().position(|s| s.face == Face::Door).unwrap() + 1;
    let (long, short) = (format!("{{enclosure_number}}x{door}{{number}}"), format!("{{enclosure_number}}x{{number}}{}", all.len()));
    // A name and a number of two enclosures run into each other: A1 and 11, A11 and 1.
    for (a, b) in [(long.as_str(), short.as_str()), ("{enclosure}{number}", "{enclosure}_{sheet}"), ("{enclosure}{number}", "")] {
        prj.layout.manufacturing.machines = vec![machine("a", a), machine("b", b)];
        prj.layout.manufacturing.sheet_machine = "a".into();
        prj.layout.manufacturing.bar_machine = "b".into();
        prj.layout.manufacturing.face_machines.insert(Face::Door.key().to_string(), "b".into());
        let names = all_names(&prj);
        let different: std::collections::BTreeSet<String> = names.iter().map(|n| n.to_lowercase()).collect();
        assert_eq!(different.len(), names.len(), "{a} {b}: {names:?}");
        assert!(names.iter().all(|n| !reserved(n) && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')), "{names:?}");
        // A name taken twice is changed in both, whatever their order.
        assert!(a != long || names.iter().filter(|n| n.contains('-')).count() >= 2 * prj.layout.enclosures.len(), "{names:?}");
    }
}

#[test]
fn a_name_windows_reserves_or_that_is_too_long_is_changed_and_named() {
    let (name_, problem) = name(&project(&["+COM"]), 0, sheet(Face::ALL[0]), &machine("{enclosure}{number}"));
    assert!(name_.starts_with("COM1-") && problem.unwrap().contains(&name_), "{name_}");
    assert!(reserved("nul") && reserved("Lpt9") && !reserved("COM0") && !reserved("COM12") && !reserved("CONE"));
    let mut prj = project(&["+A"]);
    prj.info.name = "p".repeat(400);
    let names = [Face::Plate, Face::Door].map(|f| name(&prj, 0, sheet(f), &machine("{project}{enclosure}{sheet}")).0);
    assert!(names.iter().all(|n| n.len() < 120) && names[0] != names[1], "{names:?}");
}

#[test]
fn a_second_program_gives_way_to_the_names_of_the_others() {
    let mut prj = project(&["+CAB1", "+CAB1_door"]);
    assert_eq!(rework(&prj, "CAB1_door"), ("CAB1_door_rework".to_string(), None));
    // The left side of the other enclosure is called so.
    prj.layout.manufacturing.strategy.rework_suffix = "_LEFT".into();
    let (taken, problem) = rework(&prj, "CAB1_door");
    assert!(taken.starts_with("CAB1_door_LEFT-") && problem.unwrap().contains(&taken), "{taken}");
    assert_eq!(rework(&prj, "CAB1_plate"), ("CAB1_plate_LEFT".to_string(), None));
    // A control that takes only numbers needs digits at the end too.
    assert!(rework(&prj, "1001").1.unwrap().contains("rework_suffix"));
    prj.layout.manufacturing.strategy.rework_suffix = "9".into();
    assert_eq!(rework(&prj, "1001"), ("10019".to_string(), None));
    assert!(rework(&prj, "COM").0.starts_with("COM9-"));
    // A text in the file of the project that leads out of the folder or is none.
    for bad in ["", "/../x", "a b", "{sheet}", "x.exe", "abcdefghijklmnopqrstu"] {
        prj.layout.manufacturing.strategy.rework_suffix = bad.into();
        let (name, problem) = rework(&prj, "CAB1_door");
        assert!(check_suffix(bad).is_err() && name == "CAB1_door_rework" && problem.is_some(), "{bad}");
    }
}
