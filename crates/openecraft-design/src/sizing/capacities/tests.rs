use super::*;

const MATERIALS: [Material; 2] = [Material::Copper, Material::Aluminium];
const INSULATIONS: [Insulation; 2] = [Insulation::Pvc, Insulation::Xlpe];

fn conditions(insulation: Insulation, material: Material, ambient: f32, grouped: u32) -> Conditions {
    Conditions { insulation, material, ambient, grouped, ..Default::default() }
}

/// IEC 60364-5-52, tables B.52.4 and B.52.5, method B1, 30 °C.
#[test]
fn the_values_of_the_tables() {
    let at = |insulation, material| [150.0, 185.0, 240.0, 300.0].map(|a| capacity(&conditions(insulation, material, 30.0, 1), a).unwrap().round());
    assert_eq!(at(Insulation::Pvc, Material::Copper), [262.0, 296.0, 346.0, 394.0]);
    assert_eq!(at(Insulation::Pvc, Material::Aluminium), [204.0, 230.0, 269.0, 306.0]);
    assert_eq!(at(Insulation::Xlpe, Material::Copper), [342.0, 384.0, 450.0, 514.0]);
    assert_eq!(at(Insulation::Xlpe, Material::Aluminium), [267.0, 300.0, 351.0, 402.0]);
}

/// The table of IEC 60204-1 is for 40 °C, the one above it for 30 °C.
#[test]
fn a_larger_cross_section_never_carries_less() {
    for (insulation, material) in INSULATIONS.into_iter().flat_map(|i| MATERIALS.map(|m| (i, m))) {
        for ambient in (-10..=95).step_by(5) {
            for grouped in [1, 2, 3, 5, 9, 20, 50] {
                let c = conditions(insulation, material, ambient as f32, grouped);
                let all: Vec<f32> = (1..=600).map(|k| capacity(&c, k as f32 * 0.5).unwrap()).collect();
                assert!(all.windows(2).all(|w| w[0] <= w[1]), "{c:?}");
            }
        }
    }
}

#[test]
fn the_step_between_the_tables_rounds_down() {
    let c = Conditions::default();
    assert_eq!((capacity(&c, 120.0), capacity(&c, 140.0)), (Some(208.0), Some(208.0)));
    assert!((capacity(&c, 150.0).unwrap() - 262.0 * (40f32 / 40.0 * 30.0 / 40.0).sqrt()).abs() < 0.01);
    assert_eq!(capacity(&c, 200.0), capacity(&c, 185.0));
    assert_eq!((capacity(&c, 400.0), capacity(&c, 0.0), capacity(&c, -1.0)), (None, None, None));
    assert_eq!((carries(&c, 400.0, 300.0), carries(&c, 400.0, 400.0), carries(&c, 300.0, 400.0), carries(&c, 0.0, 1.0)), (Some(true), None, Some(false), None));
}

#[test]
fn the_basis_names_the_table_of_the_value() {
    let c = conditions(Insulation::Xlpe, Material::Aluminium, 30.0, 2);
    assert_eq!(basis(&c, Some(240.0)), "IEC 60364-5-52, table B.52.5, installation method B1, Aluminium × 0.80");
    for mm2 in [Some(120.0), Some(130.0), None] {
        assert!(basis(&c, mm2).starts_with("IEC 60204-1, table 6 × "), "{}", basis(&c, mm2));
    }
}

/// The conductor material of a cable: its own, else the one of its part, else that of the project.
#[test]
fn a_cable_has_the_conductor_material_it_states() {
    let mut prj = Project::default();
    let mut cable = Cable { tag: "-W1".into(), ..Default::default() };
    assert_eq!(of_cable(&prj, &cable).material, Material::Copper);
    cable.part = "GEN.CBL-NAYY-4X240".into();
    assert_eq!(of_cable(&prj, &cable).material, Material::Aluminium);
    cable.values.insert("cable.conductor_material".into(), "Tinned copper".into());
    assert_eq!(of_cable(&prj, &cable).material, Material::Copper);
    (cable.part, prj.electrical.conditions.material) = ("GEN.CBL-NYY-4X150".into(), Material::Aluminium);
    cable.values.clear();
    assert_eq!(of_cable(&prj, &cable).material, Material::Aluminium);
}
