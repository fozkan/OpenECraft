use super::*;
use crate::panel::{Enclosure, Face, ItemKind, PanelItem};

fn cabinet(id: u64, name: &str, faces: &[Face]) -> Enclosure {
    let items = faces.iter().enumerate().map(|(i, face)| PanelItem { id: id + 1 + i as u64, kind: ItemKind::Cutout, face: *face, x: 100.0, y: 100.0, w: 20.0, h: 20.0, round: true, ..Default::default() }).collect();
    Enclosure { id, name: name.into(), width: 600.0, height: 800.0, depth: 250.0, items, ..Default::default() }
}

fn names(zip: &[u8]) -> Vec<String> {
    crate::zip::read_zip(zip).unwrap().into_iter().map(|f| f.0).collect()
}

#[test]
fn the_zip_holds_every_sheet_with_a_hole_under_a_name_of_its_own() {
    let mut prj = Project::default();
    let write = |enc: usize, s: Sheet| Ok(format!("{enc} {:?}", s.face).into_bytes());
    assert!(enclosure(&prj, None).is_err() && zip(&prj, None, None, "dxf", write).is_err());
    prj.layout.enclosures = vec![cabinet(10, "+A", &[Face::Plate, Face::Door]), cabinet(20, "+B", &[Face::Plate])].into();
    assert_eq!(names(&zip(&prj, None, None, "dxf", write).unwrap()), ["plate_A.dxf", "door_A.dxf", "plate_B.dxf"]);
    assert_eq!(names(&zip(&prj, Some("+B"), None, "csv", write).unwrap()), ["plate_B.csv"]);
    assert!(zip(&prj, Some("+C"), None, "dxf", write).is_err());
    // A name without the face: numbered.
    prj.layout.manufacturing.nc_dxf.file_name = "{enclosure}".into();
    assert_eq!(names(&zip(&prj, Some("+A"), None, "dxf", write).unwrap()), ["_A.dxf", "_A_2.dxf"]);
    // Nothing drilled.
    prj.layout.enclosures[1].items.clear();
    assert!(zip(&prj, Some("+B"), None, "dxf", write).unwrap_err().contains("+B"));
    // One enclosure needs no name, several do.
    assert!(enclosure(&prj, None).is_err());
    prj.layout.enclosures.pop();
    assert_eq!(enclosure(&prj, None), Ok(0));
}
