use openecraft_core::manufacturing::*;
// uses of the module
use openecraft_core::model::manufacturing::{NcLayer, ThreadCircle};
use openecraft_core::model::Project;
use openecraft_core::panel::Face;
use openecraft_core::sample::demo_project;

#[test]
fn numbers_names_and_checksums() {
    assert_eq!(num(4.2), "4.2");
    assert_eq!(num(10.0), "10");
    assert_eq!(num(-0.0001), "0");
    assert_eq!(num(12.345), "12.345");
    assert_eq!(file_stem("+CAB1"), "CAB1");
    assert_eq!(file_stem("=A1+S 2"), "A1_S_2");
    assert_eq!(checksum("abc"), checksum("abc"));
    assert_ne!(checksum("abc"), checksum("abd"));
    assert_eq!(checksum("").len(), 16);
}

#[test]
fn default_data_is_not_stored() {
    let mut prj = demo_project();
    let json = serde_json::to_string(&prj).unwrap();
    assert!(!json.contains("\"manufacturing\""));
    prj.layout.manufacturing.face_machines.insert("door".into(), "punch_turret".into());
    assert_eq!(prj.layout.manufacturing.machine_of(Face::Door), "punch_turret");
    assert_eq!(prj.layout.manufacturing.machine_of(Face::Plate), machines::DEFAULT_SHEET);
    let back: Project = serde_json::from_str(&serde_json::to_string(&prj).unwrap()).unwrap();
    assert_eq!(back.layout.manufacturing, prj.layout.manufacturing);
    assert_eq!(enclosure_index(&prj, "+CAB1"), Some(0));
    assert_eq!(enclosure_index(&prj, "+X"), None);
}

/// The settings of the NC data are left out while they are the default ones, and come back from every form of a project.
#[test]
fn the_nc_data_settings_are_stored_only_when_changed() {
    use openecraft_core::{archive, storage, store::layout::ProjectFolder};
    let dir = std::env::temp_dir().join(format!("oec-nc-settings-{}", std::process::id()));
    let mut prj = demo_project();
    for (name, changed) in [("default", false), ("changed", true)] {
        if changed {
            prj.layout.manufacturing.sheet_machine = "punch_turret".into();
            let s = &mut prj.layout.manufacturing.nc_dxf;
            s.holes = NcLayer { name: "DRILL_{diameter}".into(), color: 30 };
            (s.limit_diameter, s.thread_circle, s.file_name) = (12.5, ThreadCircle::Core, "{project}-{face}".into());
        } else {
            // Another setting is stored without them.
            prj.layout.manufacturing.sheet_machine = "drill_mill_heidenhain".into();
        }
        let manifest = dir.join(name).join("p.oecproj");
        ProjectFolder::create_at(&manifest, &prj).unwrap();
        let folder = ProjectFolder::open(&manifest).unwrap().load().unwrap().project;
        let files = storage::split(&prj).unwrap();
        let (archived, ..) = archive::restore(&archive::archive_with(&prj, &Default::default(), Vec::new()).unwrap()).unwrap();
        for (form, back) in [("file", Project::from_json(&prj.to_json()).unwrap()), ("archive", archived), ("split", storage::join(&files).unwrap().0), ("folder", folder)] {
            assert_eq!(back.layout.manufacturing, prj.layout.manufacturing, "{form}");
        }
        assert_eq!(prj.to_json().contains("\"nc_dxf\""), changed);
        assert_eq!(text_of(&dir.join(name)).contains("\"nc_dxf\""), changed);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// All files of a folder as one text.
fn text_of(dir: &std::path::Path) -> String {
    std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).map(|p| if p.is_dir() { text_of(&p) } else { String::from_utf8_lossy(&std::fs::read(p).unwrap()).into_owned() }).collect()
}
