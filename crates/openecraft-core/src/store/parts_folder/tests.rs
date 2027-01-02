use super::*;
use crate::fsys::MemoryFs;
use openecraft_parts::quality::Severity;

fn part(number: &str) -> Part {
    let rest = number.split_once('.').map(|(_, rest)| rest).unwrap_or(number);
    Part { number: number.into(), description: "Contactor".into(), manufacturer: "ACME".into(), licence: "Datasheet of ACME".into(), order_number: rest.into(), type_number: rest.into(), ..Default::default() }
}

/// A parts folder with `parts` in a new memory file system.
fn folder(parts: &[Part]) -> (MemoryFs, &'static Path) {
    let fs = MemoryFs::new();
    let dir = Path::new("/catalog");
    fs.create_dir_all(&dir.join(PARTS)).unwrap();
    write(&fs, dir, parts).unwrap();
    (fs, dir)
}

fn checks(fs: &MemoryFs, dir: &Path) -> Vec<(String, &'static str)> {
    check(fs, dir, true).into_iter().map(|f| (f.file, f.finding.check)).collect()
}

#[test]
fn a_folder_written_as_a_project_writes_its_parts_passes() {
    let (fs, dir) = folder(&[part("ACME.K1"), part("ACME.k2"), part("ACME.CON")]);
    assert_eq!(fs.read(&dir.join("parts/ACME/K1.json")).ok().and_then(|b| library::read_parts(&b)).map(|mut p| p.remove(0).number), Some("ACME.K1".into()));
    assert_eq!(check(&fs, dir, true), Vec::new());
}

#[test]
fn a_slash_in_the_part_number_is_kept_and_escaped_in_the_file_name() {
    let numbers = [
        "TB.LNPG/M63",
        "ASS.A-MCSSP-80200/G",
        "WAGO.750-306/000-005",
        "PXC.0825670:/",
        "PXC.IBS RBC-T/",
        "PXC.SAC-4P-M12MS-M8FS SH BK/.../.",
        "PXC.SAC-3P-M12Y-2XM12FR-2LB/.../..",
        "TB.A//B",
        "TB.A\\B",
        "/TB.X",
    ];
    let parts: Vec<Part> = numbers.iter().map(|n| part(n)).collect();
    let (fs, dir) = folder(&parts);
    assert!(fs.exists(&dir.join("parts/TB/LNPG%2FM63.json")));
    assert!(fs.exists(&dir.join("parts/ASS/A-MCSSP-80200%2FG.json")));
    assert!(fs.exists(&dir.join("parts/WAGO/750-306%2F000-005.json")));
    assert!(fs.exists(&dir.join("parts/PXC/0825670%3A%2F.json")));
    assert!(fs.exists(&dir.join("parts/TB/A%2F%2FB.json")));
    assert!(fs.exists(&dir.join("parts/TB/A%5CB.json")));
    assert!(fs.exists(&dir.join("parts/%2FTB/X.json")));
    assert!(!fs.exists(&dir.join("parts/TB/LNPG/M63.json")));
    let read = read(&fs, dir);
    let mut got: Vec<&str> = read.iter().map(|p| p.number.as_str()).collect();
    got.sort();
    let mut want = numbers.to_vec();
    want.sort();
    assert_eq!(got, want);
    for part in &read {
        let bytes = fs.read(&dir.join(format!("parts/{}.json", part_file::stem(&part.number)))).unwrap();
        let stored = library::read_parts(&bytes).unwrap().remove(0);
        assert_eq!(stored.number, part.number);
    }
    assert_eq!(check(&fs, dir, true), Vec::new());
}

fn example(number: &str, manufacturer: &str, order_number: &str, type_number: &str, description: &str) -> Part {
    Part {
        number: number.into(),
        manufacturer: manufacturer.into(),
        order_number: order_number.into(),
        type_number: type_number.into(),
        description: description.into(),
        licence: format!("Datasheet of {manufacturer}"),
        ..Default::default()
    }
}

#[test]
fn manufacturer_examples_with_dots_and_special_characters_round_trip_side_by_side() {
    let parts = [
        example("PXC.0825670", "Phoenix Contact", "0825670", "SD-WMS 3 (SY)R YE", "Wire marking tag"),
        example("PXC.0825670:/", "Phoenix Contact", "0825670:/", "SD-WMS 3 (SY)R YE:/", "Wire marking tag labelled /"),
        example("FES.5111184", "Festo", "5111184", "CMMT-AS-...-3A-...", "Servo drive"),
        example("HAR.09140060313", "HARTING", "09140060313", "Han-Modular hinged frame 6B a..b", "Hinged frame"),
        example("RIT.3584000", "Rittal", "3584000", "SV 3584.000", "Copper busbar"),
        example("SLZ.10.01.29.00396", "Schmalz", "10.01.29.00396", "SNGi-AE 10 1.2 V 10 IOL", "Electric needle gripper"),
    ];
    assert_ne!(part_file::stem("PXC.0825670"), part_file::stem("PXC.0825670:/"));
    let (fs, dir) = folder(&parts);
    assert!(fs.exists(&dir.join("parts/PXC/0825670.json")));
    assert!(fs.exists(&dir.join("parts/PXC/0825670%3A%2F.json")));
    assert!(fs.exists(&dir.join("parts/FES/5111184.json")));
    assert!(fs.exists(&dir.join("parts/HAR/09140060313.json")));
    assert!(fs.exists(&dir.join("parts/RIT/3584000.json")));
    assert!(fs.exists(&dir.join("parts/SLZ/10.01.29.00396.json")));
    let read = read(&fs, dir);
    let mut got: Vec<(&str, &str, &str)> = read.iter().map(|p| (p.number.as_str(), p.order_number.as_str(), p.type_number.as_str())).collect();
    got.sort();
    let mut want: Vec<(&str, &str, &str)> = parts.iter().map(|p| (p.number.as_str(), p.order_number.as_str(), p.type_number.as_str())).collect();
    want.sort();
    assert_eq!(got, want);
    assert_eq!(check(&fs, dir, true), Vec::new());
}

#[test]
fn a_malformed_part_number_and_an_unescaped_slash_path_are_errors() {
    let (fs, dir) = folder(&[part("ACME.K1"), part("TB.LNPG/M63")]);
    // A file whose path takes the `/` of the number as a folder is not the file of that number.
    let nested = fs.read(&dir.join("parts/TB/LNPG%2FM63.json")).unwrap();
    fs.create_dir_all(&dir.join("parts/TB/LNPG")).unwrap();
    fs.write(&dir.join("parts/TB/LNPG/M63.json"), &nested).unwrap();
    let found = checks(&fs, dir);
    assert!(found.iter().any(|(file, check)| file == "parts/TB/LNPG/M63.json" && *check == "file_name"), "{found:?}");
    // Control characters and blanks at the ends stay refused.
    let bad = folder(&[part("TB.LNPG/\nM63"), part(" TB.LNPG"), part("TB.LNPG ")]);
    let found = check(&bad.0, bad.1, true);
    assert!(found.iter().filter(|f| f.finding.check == "part").count() >= 3, "{found:?}");
}

#[test]
fn a_file_that_is_no_part_or_not_named_by_its_number_is_an_error() {
    let (fs, dir) = folder(&[part("ACME.K1"), part("ACME.K2")]);
    fs.rename(&dir.join("parts/ACME/K2.json"), &dir.join("parts/ACME/K9.json")).unwrap();
    fs.write(&dir.join("parts/ACME/broken.json"), b"{ \"number\": \"ACME.X\" }\n").unwrap();
    // A model beside a part is no part file.
    fs.write(&dir.join("parts/ACME/K1.mesh.json"), b"{}").unwrap();
    assert_eq!(checks(&fs, dir), vec![("parts/ACME/K9.json".into(), "file_name"), ("parts/ACME/broken.json".into(), "read")]);
}

#[test]
fn a_file_not_laid_out_as_a_project_writes_it_is_an_error() {
    let (fs, dir) = folder(&[part("ACME.K1")]);
    let path = dir.join("parts/ACME/K1.json");
    let value: serde_json::Value = serde_json::from_slice(&fs.read(&path).unwrap()).unwrap();
    fs.write(&path, serde_json::to_string(&value).unwrap().as_bytes()).unwrap();
    assert_eq!(checks(&fs, dir), vec![("parts/ACME/K1.json".into(), "canonical")]);
}

#[test]
fn a_file_with_the_line_ends_of_windows_is_written_as_a_project_writes_it() {
    // A checkout by git with `core.autocrlf` (Git for Windows) writes `\r\n`.
    let (fs, dir) = folder(&[part("ACME.K1")]);
    let path = dir.join("parts/ACME/K1.json");
    let text = String::from_utf8(fs.read(&path).unwrap()).unwrap();
    assert!(text.contains('\n') && !text.contains('\r'));
    fs.write(&path, text.replace('\n', "\r\n").as_bytes()).unwrap();
    assert_eq!(check(&fs, dir, true), Vec::new());
}

#[test]
fn the_findings_of_the_parts_name_their_files() {
    let (fs, dir) = folder(&[part("ACME.K1"), Part { licence: String::new(), ..part("ACME.K2") }]);
    let found = check(&fs, dir, true);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!((found[0].file.as_str(), found[0].number.as_str(), found[0].finding.check, found[0].finding.severity), ("parts/ACME/K2.json", "ACME.K2", "part", Severity::Error));
}

fn with_files() -> Part {
    let mesh = Mesh3d { vertices: vec![[0.0, 0.0, 0.0], [45.0, 0.0, 0.0], [0.0, 90.5, 0.0]], triangles: vec![[0, 1, 2]], colors: Vec::new() };
    let server = Attachment { id: "f-17".into(), name: "manual.pdf".into(), kind: AttachmentKind::Manual, size: 3 };
    Part { picture: base64::encode(b"\xff\xd8 picture"), model_3d: Some(Shared::new(mesh)), attachments: vec![server], ..part("ACME.K1") }
}

#[test]
fn the_picture_and_the_model_go_beside_the_part_file_and_come_back_on_read() {
    let (fs, dir) = folder(&[with_files(), part("ACME.K2")]);
    assert_eq!(fs.read(&dir.join("parts/ACME/K1.jpg")).unwrap(), b"\xff\xd8 picture");
    assert!(fs.exists(&dir.join("parts/ACME/K1.mesh.json")));
    let stored = library::read_parts(&fs.read(&dir.join("parts/ACME/K1.json")).unwrap()).unwrap().remove(0);
    assert!(stored.picture.is_empty() && stored.model_3d.is_none());
    assert_eq!(stored.attachments, with_files().attachments, "attachments on a server stay in the part file");
    let read = read(&fs, dir);
    assert_eq!(read.iter().map(|p| p.number.as_str()).collect::<Vec<_>>(), ["ACME.K1", "ACME.K2"]);
    assert_eq!(read[0], with_files());
    assert_eq!(check(&fs, dir, true), Vec::new());
}

#[test]
fn other_files_of_a_part_are_attachments_by_their_folder() {
    let (fs, dir) = folder(&[part("ACME.K1")]);
    fs.create_dir_all(&dir.join("files/ACME/K1")).unwrap();
    fs.write(&dir.join("files/ACME/K1/sheet.pdf"), b"%PDF-").unwrap();
    let k1 = read(&fs, dir).remove(0);
    assert_eq!(k1.attachments, vec![Attachment { id: "files/ACME/K1/sheet.pdf".into(), name: "sheet.pdf".into(), kind: AttachmentKind::Datasheet, size: 5 }]);
    assert_eq!(check(&fs, dir, true), Vec::new());
    // Written again, the part file does not name the file of the folder.
    write(&fs, dir, &[k1]).unwrap();
    assert!(library::read_parts(&fs.read(&dir.join("parts/ACME/K1.json")).unwrap()).unwrap().remove(0).attachments.is_empty());
}

#[test]
fn a_file_of_no_part_and_a_picture_in_the_part_file_are_errors() {
    let (fs, dir) = folder(&[part("ACME.K1")]);
    fs.write(&dir.join("parts/ACME/K9.jpg"), b"jpg").unwrap();
    fs.write(&dir.join("parts/ACME/notes.txt"), b"text").unwrap();
    fs.create_dir_all(&dir.join("files/ACME/K9")).unwrap();
    fs.write(&dir.join("files/ACME/K9/sheet.pdf"), b"pdf").unwrap();
    fs.write(&dir.join("parts/ACME/K1.mesh.json"), b"[1, 2]").unwrap();
    assert_eq!(
        checks(&fs, dir),
        vec![("parts/ACME/K1.mesh.json".into(), "read"), ("parts/ACME/K9.jpg".into(), "stray"), ("parts/ACME/notes.txt".into(), "stray"), ("files/ACME/K9/sheet.pdf".into(), "stray")]
    );
    // A project's part file keeps its picture inside; in a parts folder it is beside it.
    let inline = Project { parts: vec![Part { picture: base64::encode(b"jpg"), ..part("ACME.K2") }], ..Default::default() };
    let mut files = split(&inline).unwrap();
    library::extract(&mut files).unwrap();
    fs.write(&dir.join("parts/ACME/K2.json"), &files[&format!("{}ACME/K2.json", library::part_dir())]).unwrap();
    assert!(checks(&fs, dir).contains(&("parts/ACME/K2.json".into(), "beside")));
}

#[test]
fn parts_that_would_take_one_file_are_refused_and_reported() {
    // `ACME.K1.MESH` would be written over the model of `ACME.K1` where case is ignored.
    let fs = MemoryFs::new();
    let dir = Path::new("/catalog");
    assert!(write(&fs, dir, &[with_files(), part("ACME.K1.MESH")]).unwrap_err().contains("ACME.K1.MESH"));
    assert!(write(&fs, dir, &[part("ACME.K1"), part("ACME.K1")]).unwrap_err().contains("same file"));
    assert!(!fs.exists(&dir.join("parts/ACME/K1.json")), "nothing is written");
    // Put there by another program, the part file in the model's place is named.
    let (fs, dir) = folder(&[part("ACME.K1")]);
    fs.write(&dir.join("parts/ACME/K1.mesh.json"), &fs.read(&dir.join("parts/ACME/K1.json")).unwrap()).unwrap();
    assert_eq!(checks(&fs, dir), vec![("parts/ACME/K1.mesh.json".into(), "clash")]);
}

#[test]
fn the_parts_take_the_licence_of_the_catalog_and_a_catalog_that_does_not_read_is_named() {
    let (fs, dir) = folder(&[Part { licence: String::new(), ..part("ACME.K1") }]);
    fs.write(&dir.join(CATALOG), br#"{ "catalog": { "id": "acme", "licence": "Datasheets of ACME" } }"#).unwrap();
    assert_eq!(check(&fs, dir, true), Vec::new());
    fs.write(&dir.join(CATALOG), b"{ \"catalog\": ").unwrap();
    assert_eq!(checks(&fs, dir), vec![(CATALOG.to_string(), "read"), ("parts/ACME/K1.json".into(), "part")]);
}

#[test]
fn a_path_named_in_a_part_file_is_not_taken() {
    let (fs, dir) = folder(&[part("ACME.K1")]);
    // Put there by hand or by another program: write never names a file of the folder.
    let secret = Attachment { id: "files/../../secret".into(), name: "secret".into(), kind: AttachmentKind::Other, size: 1 };
    let named = Project { parts: vec![Part { attachments: vec![secret], ..part("ACME.K2") }], ..Default::default() };
    let mut files = split(&named).unwrap();
    library::extract(&mut files).unwrap();
    fs.write(&dir.join("parts/ACME/K2.json"), &files[&format!("{}ACME/K2.json", library::part_dir())]).unwrap();
    assert_eq!(checks(&fs, dir), vec![("parts/ACME/K2.json".into(), "beside")]);
    assert!(read(&fs, dir).iter().all(|p| p.attachments.is_empty()));
}

#[test]
fn a_file_of_the_folder_that_is_not_in_it_is_refused_on_write() {
    // Left out of the part file, it would be lost.
    let fs = MemoryFs::new();
    let dir = Path::new("/catalog");
    let sheet = Attachment { id: "files/ACME/K1/sheet.pdf".into(), name: "sheet.pdf".into(), kind: AttachmentKind::Datasheet, size: 5 };
    let k1 = Part { attachments: vec![sheet], ..part("ACME.K1") };
    assert!(write(&fs, dir, std::slice::from_ref(&k1)).unwrap_err().contains("files/ACME/K1/sheet.pdf"));
    assert!(!fs.exists(&dir.join("parts/ACME/K1.json")), "nothing is written");
    // Another part's folder is not this part's.
    let k2 = Part { attachments: k1.attachments.clone(), ..part("ACME.K2") };
    fs.create_dir_all(&dir.join("files/ACME/K1")).unwrap();
    fs.write(&dir.join("files/ACME/K1/sheet.pdf"), b"%PDF-").unwrap();
    assert!(write(&fs, dir, &[k2]).is_err());
    write(&fs, dir, &[k1]).unwrap();
    assert_eq!(read(&fs, dir)[0].attachments.len(), 1);
}

/// #1071: the bundled catalogs are parts folders that pass the gate, and their parts are the
/// ones the project's reader of part files reads from them.
#[test]
fn the_bundled_catalogs_are_parts_folders_that_pass() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../openecraft-parts/catalogs");
    for id in openecraft_parts::bundled::ids() {
        let dir = root.join(id);
        let found = check(&crate::fsys::Native, &dir, true);
        assert!(found.is_empty(), "{id}: {found:?}");
        // `bundled::load` and `build.rs` take the part files only: a picture, model or other file
        // beside a bundled part would be lost until they read them too.
        let beside = read(&crate::fsys::Native, &dir).into_iter().filter(|p| !p.picture.is_empty() || p.model_3d.is_some() || p.attachments.iter().any(|a| a.id.starts_with(FILES))).map(|p| p.number).collect::<Vec<_>>();
        assert!(beside.is_empty(), "{id}: bundled::load does not read the files beside these parts yet: {beside:?}");
        let mut read: Vec<String> = walk_listed(&crate::fsys::Native, &dir.join(PARTS)).into_iter().filter_map(|(path, _)| library::read_parts(&std::fs::read(path).unwrap())).flatten().map(|p| p.number).collect();
        let mut loaded: Vec<String> = openecraft_parts::bundled::load(id).unwrap().parts.into_iter().map(|p| p.number).collect();
        read.sort();
        loaded.sort();
        assert!(!read.is_empty());
        assert_eq!(read, loaded, "{id}");
    }
}

#[test]
fn sync_removes_the_files_of_parts_gone_and_writes_only_what_changed() {
    let (fs, dir) = folder(&[with_files(), part("ACME.K2"), part("ACME.K3")]);
    fs.write(&dir.join(CATALOG), b"{}").unwrap();
    fs.create_dir_all(&dir.join("files/ACME/K2")).unwrap();
    fs.write(&dir.join("files/ACME/K2/sheet.pdf"), b"%PDF-").unwrap();
    fs.write(&dir.join("parts/ACME/notes.txt"), b"mine").unwrap();
    // K1 loses its picture and model, K2 is deleted, K3 is renumbered to K4.
    let k1 = Part { picture: String::new(), model_3d: None, ..with_files() };
    let synced = sync(&fs, dir, &[k1.clone(), part("ACME.K4")]).unwrap();
    // K1's part file holds no picture or model: only K4 is written.
    assert_eq!(synced, Synced { written: 1, removed: 4, ..Synced::default() });
    assert_eq!(read(&fs, dir).iter().map(|p| p.number.as_str()).collect::<Vec<_>>(), ["ACME.K1", "ACME.K4"]);
    for gone in ["parts/ACME/K1.jpg", "parts/ACME/K1.mesh.json", "parts/ACME/K2.json", "parts/ACME/K3.json"] {
        assert!(!fs.exists(&dir.join(gone)), "{gone}");
    }
    // What is no part file stays: the catalog, the files of a part, other files.
    for kept in [CATALOG, "files/ACME/K2/sheet.pdf", "parts/ACME/notes.txt"] {
        assert!(fs.exists(&dir.join(kept)), "{kept}");
    }
    // Nothing changed: nothing written, also when a checkout made the line ends `\r\n`.
    let k4 = dir.join("parts/ACME/K4.json");
    let crlf = String::from_utf8(fs.read(&k4).unwrap()).unwrap().replace('\n', "\r\n");
    fs.write(&k4, crlf.as_bytes()).unwrap();
    assert_eq!(sync(&fs, dir, &[k1, part("ACME.K4")]).unwrap(), Synced::default());
}

#[test]
fn sync_refuses_clashing_parts_before_it_changes_anything() {
    let (fs, dir) = folder(&[part("ACME.K1")]);
    assert!(sync(&fs, dir, &[part("ACME.K2"), part("ACME.K2")]).is_err());
    assert_eq!(read(&fs, dir).iter().map(|p| p.number.as_str()).collect::<Vec<_>>(), ["ACME.K1"]);
}

#[test]
fn update_writes_the_edits_and_leaves_the_parts_others_added_or_changed() {
    let (fs, dir) = folder(&[with_files(), part("ACME.K2"), part("ACME.K3")]);
    // Another program adds K5 and changes K3 after the folder was read.
    write(&fs, dir, &[part("ACME.K5"), Part { description: "Changed elsewhere".into(), ..part("ACME.K3") }]).unwrap();
    // The edits: K1 loses its picture and model, K2 is deleted, K4 is new.
    let k1 = Part { picture: String::new(), model_3d: None, ..with_files() };
    let all = [k1.clone(), part("ACME.K3"), part("ACME.K4")];
    let synced = update(&fs, dir, &all, &[k1, part("ACME.K4")], &["ACME.K2".into()], &|_| String::new()).unwrap();
    assert_eq!((synced.written, synced.removed, synced.skipped.len()), (1, 3, 0));
    let read = read(&fs, dir);
    assert_eq!(read.iter().map(|p| p.number.as_str()).collect::<Vec<_>>(), ["ACME.K1", "ACME.K3", "ACME.K4", "ACME.K5"]);
    assert_eq!(read[1].description, "Changed elsewhere");
    assert!(read[0].picture.is_empty() && read[0].model_3d.is_none());
    // A picture that is no base64 is left out and named; the part file is written.
    let bad = Part { picture: "not base64!".into(), ..part("ACME.K6") };
    let synced = update(&fs, dir, std::slice::from_ref(&bad), std::slice::from_ref(&bad), &[], &|_| String::new()).unwrap();
    assert_eq!(synced.skipped, ["ACME.K6"]);
    assert!(fs.exists(&dir.join("parts/ACME/K6.json")));
    // Clashes among all the parts are refused before anything changes.
    assert!(update(&fs, dir, &[part("ACME.K7"), part("ACME.K7")], &[part("ACME.K7")], &["ACME.K1".into()], &|_| String::new()).is_err());
    assert!(fs.exists(&dir.join("parts/ACME/K1.json")) && !fs.exists(&dir.join("parts/ACME/K7.json")));
}

#[test]
fn one_part_is_read_as_the_whole_folder_reads_it() {
    let (fs, dir) = folder(&[with_files(), part("ACME.K2")]);
    fs.create_dir_all(&dir.join("files/ACME/K2")).unwrap();
    fs.write(&dir.join("files/ACME/K2/sheet.pdf"), b"%PDF-").unwrap();
    fs.write(&dir.join(CATALOG), br#"{ "catalog": { "licence": "CC-BY 4.0" } }"#).unwrap();
    let mut no_licence = part("ACME.K3");
    no_licence.licence.clear();
    update(&fs, dir, &[no_licence.clone()], &[no_licence], &[], &|_| String::new()).unwrap();
    let licence = licence(&fs, dir);
    assert_eq!(licence, "CC-BY 4.0");
    for whole in read(&fs, dir) {
        let rel = format!("{PARTS}/{}.json", part_file::stem(&whole.number));
        assert_eq!(read_part(&fs, dir, &rel, &whole.number, &licence), Some(whole.clone()), "{rel}");
    }
    assert_eq!(read_part(&fs, dir, "parts/ACME/K1.mesh.json", "ACME.K1", ""), None, "a 3D model is no part");
}

#[test]
fn every_bundled_part_is_read_alone_as_the_folder_reads_it() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../openecraft-parts/catalogs");
    for id in openecraft_parts::bundled::ids() {
        let dir = root.join(id);
        let licence = licence(&crate::fsys::Native, &dir);
        for whole in read(&crate::fsys::Native, &dir) {
            let rel = format!("{PARTS}/{}.json", part_file::stem(&whole.number));
            assert_eq!(read_part(&crate::fsys::Native, &dir, &rel, &whole.number, &licence).as_ref(), Some(&whole), "{id}: {rel}");
        }
    }
}

/// A part with values in fields a variant can set back, and three variants of it.
fn family() -> Vec<Part> {
    let k1 = Part { weight: 0.4, width: 45.0, price: 12.5, voltage: "24 V".into(), accessories: vec!["ACME.AUX".into()], datasheet: "k1.pdf".into(), revision: 7, ..with_files() };
    let of = |id: &str, number: &str, p: &Part| {
        let rest = number.split_once('.').map(|(_, rest)| rest).unwrap_or(number);
        Part { number: number.into(), order_number: rest.into(), type_number: rest.into(), variant_of: "ACME.K1".into(), variant: id.into(), revision: 3, ..p.clone() }
    };
    let v2 = Part { voltage: "230 V".into(), ..of("2", "ACME.K1-V2", &k1) };
    // Everything the base has and this one does not.
    let v3 = Part { weight: 0.0, accessories: Vec::new(), datasheet: String::new(), description: String::new(), picture: String::new(), model_3d: None, attachments: Vec::new(), ..of("10", "ACME.K1-V10", &k1) };
    // A number of its own, a picture of its own.
    let own = Part { picture: base64::encode(b"\xff\xd8 own"), ..of("B", "OTHER.77", &k1) };
    vec![k1, v2, v3, own]
}

fn none(_: &str) -> String {
    String::new()
}

fn raw(fs: &MemoryFs, dir: &Path, rel: &str) -> serde_json::Value {
    serde_json::from_slice(&fs.read(&dir.join(rel)).unwrap()).unwrap()
}

fn by_number(mut parts: Vec<Part>) -> Vec<Part> {
    parts.sort_by(|a, b| a.number.cmp(&b.number));
    parts
}

#[test]
fn the_variants_of_a_part_are_in_its_file_with_only_what_differs() {
    let (fs, dir) = folder(&family());
    assert_eq!(by_number(read(&fs, dir)), by_number(family()));
    assert_eq!(check(&fs, dir, true).into_iter().filter(|f| f.finding.check != "part").collect::<Vec<_>>(), Vec::new());
    let file = raw(&fs, dir, "parts/ACME/K1.json");
    assert_eq!(file["format"], 2);
    let variants = file["variants"].as_array().unwrap();
    assert_eq!(variants[0], serde_json::json!({ "variant": "2", "number": "ACME.K1-V2", "order_number": "K1-V2", "type_number": "K1-V2", "voltage": "230 V", "revision": 3 }));
    assert_eq!(variants[1]["number"], "ACME.K1-V10", "sorted as people count");
    for key in ["picture", "model_3d"] {
        assert!(variants[1][key].is_null() && variants[1].as_object().unwrap().contains_key(key), "{key}");
    }
    assert_eq!((variants[1]["weight"].as_f64(), variants[1]["description"].as_str()), (Some(0.0), Some("")));
    for rel in ["parts/ACME/K1-V2.json", "parts/ACME/K1-V10.json", "parts/OTHER/77.json", "parts/ACME/K1-V2.jpg", "parts/ACME/K1-V2.mesh.json"] {
        assert!(!fs.exists(&dir.join(rel)), "{rel}");
    }
    assert_eq!(fs.read(&dir.join("parts/OTHER/77.jpg")).unwrap(), b"\xff\xd8 own");
    // One part of the file alone, as the folder read on demand reads it.
    for p in family() {
        assert_eq!(read_part(&fs, dir, "parts/ACME/K1.json", &p.number, ""), Some(p));
    }
    assert_eq!(read_part(&fs, dir, "parts/ACME/K1.json", "ACME.K1-V9", ""), None);
    // A part without variants is written as before.
    let (fs, dir) = folder(&[part("ACME.K1")]);
    let file = raw(&fs, dir, "parts/ACME/K1.json");
    assert!(file["format"] == 1 && file.get("variants").is_none());
}

#[test]
fn a_change_of_the_base_reaches_the_variants_that_do_not_name_the_field() {
    let (fs, dir) = folder(&family());
    let k1 = Part { price: 20.0, voltage: "48 V".into(), description: "New".into(), ..family().remove(0) };
    let all = [std::slice::from_ref(&k1), &family()[1..]].concat();
    update(&fs, dir, &all, &[k1], &[], &none).unwrap();
    let back = read(&fs, dir);
    let get = |n: &str| back.iter().find(|p| p.number == n).unwrap();
    assert_eq!((get("ACME.K1-V2").price, get("ACME.K1-V2").voltage.as_str(), get("ACME.K1-V2").description.as_str()), (20.0, "230 V", "New"));
    assert_eq!((get("ACME.K1-V10").price, get("ACME.K1-V10").description.as_str(), get("ACME.K1-V10").weight), (20.0, "", 0.0));
}

#[test]
fn a_variant_written_alone_keeps_the_others_and_one_removed_goes_alone() {
    let (fs, dir) = folder(&family());
    let v2 = Part { width: 0.0, ..family().remove(1) };
    let mut all = family();
    all[1] = v2.clone();
    update(&fs, dir, &all, std::slice::from_ref(&v2), &[], &none).unwrap();
    assert_eq!(by_number(read(&fs, dir)), by_number(all.clone()));
    // Without a word on the file it was in, a removed variant is known by its base alone.
    let gone = "OTHER.77".to_string();
    all.retain(|p| p.number != gone);
    update(&fs, dir, &all, &[], std::slice::from_ref(&gone), &|n| if n == "OTHER.77" { "ACME.K1".into() } else { String::new() }).unwrap();
    assert_eq!(by_number(read(&fs, dir)), by_number(all));
    assert!(!fs.exists(&dir.join("parts/OTHER/77.jpg")));
}

#[test]
fn the_variants_of_a_removed_part_stay_whole_in_files_of_their_own() {
    let (fs, dir) = folder(&family());
    fs.create_dir_all(&dir.join("files/ACME/K1")).unwrap();
    let rest = family()[1..].to_vec();
    update(&fs, dir, &rest, &[], &["ACME.K1".into()], &none).unwrap();
    assert_eq!(by_number(read(&fs, dir)), by_number(rest.clone()));
    assert!(!fs.exists(&dir.join("parts/ACME/K1.json")) && fs.exists(&dir.join("parts/ACME/K1-V2.json")));
    // The base comes back: each is taken into its file with the next change of it.
    let all = family();
    update(&fs, dir, &all, &all, &[], &none).unwrap();
    assert_eq!(by_number(read(&fs, dir)), by_number(all));
    assert!(fs.exists(&dir.join("parts/ACME/K1.json")) && !fs.exists(&dir.join("parts/ACME/K1-V2.json")) && !fs.exists(&dir.join("parts/OTHER/77.json")));
}

#[test]
fn sync_takes_variants_into_the_file_of_their_base() {
    let (fs, dir) = folder(&family().into_iter().map(|p| Part { variant_of: String::new(), variant: String::new(), ..p }).collect::<Vec<_>>());
    assert!(fs.exists(&dir.join("parts/OTHER/77.json")));
    sync(&fs, dir, &family()).unwrap();
    assert_eq!(by_number(read(&fs, dir)), by_number(family()));
    assert!(!fs.exists(&dir.join("parts/OTHER/77.json")) && !fs.exists(&dir.join("parts/ACME/K1-V2.jpg")));
    assert_eq!(sync(&fs, dir, &family()).unwrap(), Synced::default());
}

#[test]
fn the_files_in_the_folder_of_a_part_are_those_of_its_variants_too() {
    let k1 = part("ACME.K1");
    let v2 = Part { number: "ACME.K1-V2".into(), order_number: "K1-V2".into(), type_number: "K1-V2".into(), variant_of: "ACME.K1".into(), variant: "2".into(), ..k1.clone() };
    let v3 = Part { number: "ACME.K1-V3".into(), order_number: "K1-V3".into(), type_number: "K1-V3".into(), variant: "3".into(), ..v2.clone() };
    let (fs, dir) = folder(&[k1, v2, v3]);
    for (rel, bytes) in [("files/ACME/K1/sheet.pdf", b"sheet"), ("files/ACME/K1/notes.txt", b"notes")] {
        fs.create_dir_all(&dir.join("files/ACME/K1")).unwrap();
        fs.write(&dir.join(rel), bytes).unwrap();
    }
    let mut all = read(&fs, dir);
    assert!(all.iter().all(|p| p.attachments.len() == 2), "{all:?}");
    assert_eq!(check(&fs, dir, true), Vec::new());
    // One that has only some of them gets those into its own folder.
    all[1].attachments.retain(|a| a.name == "sheet.pdf");
    update(&fs, dir, &all, &all[1..2], &[], &none).unwrap();
    let back = read(&fs, dir);
    assert_eq!(back.iter().map(|p| p.attachments.len()).collect::<Vec<_>>(), [2, 1, 2]);
    assert_eq!(back[1].attachments[0].id, "files/ACME/K1-V2/sheet.pdf");
    // Its base gone, a variant that had all of them has them still.
    let mut rest = back[1..].to_vec();
    rest.iter_mut().for_each(|p| p.price = 1.0);
    update(&fs, dir, &rest, &rest, &["ACME.K1".into()], &none).unwrap();
    assert_eq!(read(&fs, dir).iter().map(|p| p.attachments.len()).collect::<Vec<_>>(), [1, 2]);
}

#[test]
fn a_variant_of_a_part_of_another_folder_has_a_file_of_its_own() {
    let lone = family().remove(1);
    let (fs, dir) = folder(std::slice::from_ref(&lone));
    assert_eq!(read(&fs, dir), [lone]);
    assert_eq!(raw(&fs, dir, "parts/ACME/K1-V2.json")["item"]["variant_of"], "ACME.K1");
}

#[test]
fn a_variant_file_as_versions_before_wrote_it_is_read_and_taken_in() {
    let k1 = Part { weight: 0.4, ..part("ACME.K1") };
    let sparse = Part { number: "ACME.K1.24V".into(), variant_of: "ACME.K1".into(), voltage: "24 V".into(), ..Default::default() };
    let deep = Part { number: "ACME.DEEP".into(), variant_of: "ACME.K1.24V".into(), width: 5.0, ..Default::default() };
    let (fs, dir) = folder(&[k1, sparse, deep]);
    assert!(fs.exists(&dir.join("parts/ACME/K1.24V.json")));
    let all = read(&fs, dir);
    let get = |n: &str| all.iter().find(|p| p.number == n).unwrap();
    assert_eq!((get("ACME.K1.24V").weight, get("ACME.K1.24V").variant.as_str()), (0.4, "24V"));
    assert_eq!((get("ACME.DEEP").variant_of.as_str(), get("ACME.DEEP").voltage.as_str(), get("ACME.DEEP").variant.as_str()), ("ACME.K1", "24 V", "ACME.DEEP"));
    update(&fs, dir, &all, &all, &[], &none).unwrap();
    assert_eq!(by_number(read(&fs, dir)), by_number(all));
    assert!(!fs.exists(&dir.join("parts/ACME/K1.24V.json")) && !fs.exists(&dir.join("parts/ACME/DEEP.json")));
}

#[test]
fn a_file_with_variants_that_does_not_read_is_never_written_over() {
    let (fs, dir) = folder(&family());
    let path = dir.join("parts/ACME/K1.json");
    let good = String::from_utf8(fs.read(&path).unwrap()).unwrap();
    for (bad, found) in [(good.replace("\"format\": 2", "\"format\": 3"), "read"), (good.replace("\"number\": \"ACME.K1-V2\"", "\"number\": 5"), "variant")] {
        assert_ne!(bad, good);
        fs.write(&path, bad.as_bytes()).unwrap();
        assert!(checks(&fs, dir).contains(&("parts/ACME/K1.json".into(), found)), "{:?}", checks(&fs, dir));
        assert!(update(&fs, dir, &family(), &family()[..1], &[], &none).is_err());
        assert_eq!(fs.read(&path).unwrap(), bad.as_bytes());
    }
}

#[test]
fn an_id_twice_in_a_file_is_an_error() {
    let mut parts = family();
    parts[2].variant = "2".into();
    let (fs, dir) = folder(&parts);
    assert!(checks(&fs, dir).contains(&("parts/ACME/K1.json".into(), "variant")));
    assert_eq!(read(&fs, dir).len(), 4);
}

#[test]
fn a_file_of_a_base_that_does_not_read_is_neither_removed_nor_written_over() {
    let conflicted = |good: &str| format!("<<<<<<< ours\n{good}=======\n{good}>>>>>>> theirs\n");
    // A base without variants in its file, a merge left its markers in it: a change of its variant leaves it.
    let (fs, dir) = folder(&family()[..1]);
    let path = dir.join("parts/ACME/K1.json");
    let bad = conflicted(&String::from_utf8(fs.read(&path).unwrap()).unwrap());
    fs.write(&path, bad.as_bytes()).unwrap();
    let v2 = family().remove(1);
    update(&fs, dir, std::slice::from_ref(&v2), std::slice::from_ref(&v2), &[], &none).unwrap();
    assert_eq!(fs.read(&path).unwrap(), bad.as_bytes());
    assert!(fs.exists(&dir.join("parts/ACME/K1.jpg")) && fs.exists(&dir.join("parts/ACME/K1.mesh.json")) && fs.exists(&dir.join("parts/ACME/K1-V2.json")));
    // A file with variants and the markers of a merge is written over by no change.
    let all = family();
    let (fs, dir) = folder(&all);
    let bad = conflicted(&String::from_utf8(fs.read(&path).unwrap()).unwrap());
    fs.write(&path, bad.as_bytes()).unwrap();
    for changed in [&all[..1], &all[1..2]] {
        assert!(update(&fs, dir, changed, changed, &[], &none).is_err());
        assert_eq!(fs.read(&path).unwrap(), bad.as_bytes());
    }
}

/// Roadmap 4.4: a variant with a text or a price of its own keeps the lists it has, also those equal to its base's.
#[test]
fn the_texts_prices_and_rule_of_a_variant_survive_its_part_file() {
    let list = |price| [("USD".to_string(), openecraft_parts::ListPrice { price, price_unit: 1 })].into();
    let k1 = Part { descriptions: [("de".to_string(), "Schütz".to_string())].into(), prices: list(14.0), ..family().remove(0) };
    let of = |id: &str, p: &Part| Part { number: format!("ACME.K1-V{id}"), order_number: format!("K1-V{id}"), type_number: format!("K1-V{id}"), variant_of: "ACME.K1".into(), variant: id.into(), variant_rule: "true".into(), ..p.clone() };
    let same = of("2", &k1);
    let own = Part { description: "Other".into(), price: 1.0, ..of("3", &k1) };
    let without = Part { description: "Other".into(), descriptions: Default::default(), price: 1.0, prices: Default::default(), ..of("4", &k1) };
    let all = vec![k1, same, own, without];
    let (fs, dir) = folder(&all);
    assert_eq!(by_number(read(&fs, dir)), by_number(all));
    let file = raw(&fs, dir, "parts/ACME/K1.json");
    assert!(file["variants"][0].get("prices").is_none(), "the same as the base");
    assert_eq!(file["variants"].as_array().unwrap().len(), 3, "none has to be a file of its own");
}

#[test]
fn the_manufacturers_have_a_file_of_their_own_only_with_changes() {
    let (fs, dir) = folder(&[part("ACME.K1")]);
    let file = dir.join(MANUFACTURERS);
    let none = Manufacturers::default();
    assert_eq!(manufacturers(&fs, dir), Ok(none.clone()), "a folder without the file");
    let mut list = none.clone();
    list.set(None, "ACME", "Acme Controls").unwrap();
    update_manufacturers(&fs, dir, &none, &list).unwrap();
    assert_eq!(fs.read(&file).unwrap(), b"{\n  \"ACME\": \"Acme Controls\"\n}\n");
    assert_eq!(manufacturers(&fs, dir), Ok(list.clone()));
    assert_eq!((check(&fs, dir, true), read(&fs, dir).len()), (Vec::new(), 1), "no stray file");
    update_manufacturers(&fs, dir, &list, &none).unwrap();
    assert!(!fs.exists(&file), "the built-in table again");
    // A file that does not read (a conflict of git) is not written over.
    fs.write(&file, b"<<<<<<< ours").unwrap();
    assert!(manufacturers(&fs, dir).is_err() && update_manufacturers(&fs, dir, &none, &list).is_err());
    assert_eq!(fs.read(&file).unwrap(), b"<<<<<<< ours");
}

/// A part with something in every field, also in the lists and records of a field.
fn full() -> Part {
    use openecraft_parts::*;
    let cutout = serde_json::json!([{ "shape": { "rect": { "w": 9.5, "h": 4.0 } }, "offset": [1.0, 2.5], "angle": 15.0, "radius": 1.0 }]);
    let area = serde_json::json!([{ "kind": "cutout", "face": "door", "x": 1.0, "y": 2.0, "w": 3.0, "h": 4.0 }]);
    let points = serde_json::json!([{ "role": "receiver", "name": "front", "at": [1.0, 2.0, 3.0], "size": [4.0, 5.0] }]);
    let mut json = serde_json::json!({
        "number": "ACME.K1", "type_number": "K1", "order_number": "K1", "manufacturer": "ACME", "supplier": "Shop", "description": "Breaker", "note": "Note",
        "descriptions": { "de": "Schalter" }, "notes": { "de": "Notiz" }, "top_group": "Fluid", "group": "G", "subgroup": "S", "identifier": "Q",
        "erp_number": "E1", "pdm_number": "P1", "price": 12.5, "currency": "CHF", "price_unit": 100, "prices": { "USD": { "price": 3.0, "price_unit": 10 } },
        "pack_quantity": 5, "quantity_unit": "pcs", "voltage": "400 V", "current": "63 A", "power": "1 kW", "tech_data": "A: 1\nB: 2", "certificates": "CE",
        "datasheet": "https://example.com/a.pdf", "links": [{ "url": "https://example.com", "title": "Page", "archive_url": "https://example.com/old" }],
        "discrepancies": [{ "field": "note", "reason": "r", "sources": [{ "value": "v", "source": "s", "url": "u", "archive_url": "a", "retrieved": "2026-01-01" }] }],
        "width": 45.0, "height": 90.5, "depth": 70.0, "weight": 0.3, "mounting": "DIN rail"
    });
    json["mounting_data"] = serde_json::json!({
            "clearance_top": 1.0, "clearance_bottom": 1.0, "clearance_left": 1.0, "clearance_right": 1.0, "clearance_front": 1.0, "emc_clearance": 1.0, "service_space": 1.0,
            "outside": 1.0, "power_loss": 2.5, "hole_thread": "M4", "holes": [[1.0, 2.0]], "door_cutouts": cutout, "front_cutouts": cutout, "cutouts": cutout,
            "fastening": "tapped", "faces": "Left", "collision_class": "c", "terminal_type": "PE", "wall_mount": true, "floor_mount": true, "restricted": area, "points": points,
            "patterns": [{ "name": "turned", "holes": [[1.0, 2.0]] }]
    });
    let rest = serde_json::json!({
        "functions": [{ "kind": "Coil", "pins": "A1 A2", "description": "d", "channel": "0", "signal_type": "DI", "signal_range": "24 V", "data_type": "BOOL", "symbol": "coil", "default": true }],
        "symbol": "coil", "symbols": [{ "x": 1.0 }], "plan_symbol": "inst_socket", "source_data": { "a": [1.0, 2, "x", null, { "b": 0.1 }] }, "eplan_macro": "m.ema",
        "eplan_variants": [{ "symbol": { "key": "user:ema:a:0", "pins": [{ "pos": { "x": 4.0, "y": -0.5 } }] }, "function_type": 1 }],
        "eplan_choices": { "default": "k", "removed": ["r"] }, "native_macro": { "name": "m", "x": 60.0 }, "picture": base64::encode(b"\xff\xd8 picture"),
        "accessories": ["ACME.A"], "required_accessories": ["ACME.R"], "accessory_list": AccessoryList::Choice, "accessory": true, "accessory_mount": AccessoryMount::Left,
        "fits": ["ACME.F"], "components": [{ "number": "ACME.C", "quantity": 2.0 }],
        "model_2d": { "width": 45.0, "height": 90.0, "prims": [{ "type": "text", "pos": [1.0, 2.0], "text": "T", "size": 2.5 }, { "type": "line", "a": [0.0, 0.0], "b": [1.5, 1.0] }] },
        "model_3d": { "vertices": [[0.0, 0.0, 0.0], [45.0, 0.0, 0.0], [0.0, 90.5, 0.0]], "triangles": [[0, 1, 2]], "colors": [[1, 2, 3]] },
        "photometry": { "name": "L", "c": [0.0], "gamma": [0.0, 90.0], "cd": [100.0, 0.5], "lamp_flux": 900.0, "absolute": true, "lamps": 1, "lamp": "LED", "colour": "830", "colour_rendering": "80", "power": 9.0, "luminous": { "c0": 60.0 } },
        "connection_points": [{ "pin": "1", "pos": [1.0, 2.0, 3.0], "min_cross_section": 0.5, "max_cross_section": 4.0, "max_wires": 2, "depth": 9.0, "turn": 45.0, "tilt": -10.0 }],
        "catalog": "c", "lifecycle": portal::Lifecycle::Discontinued, "successor": "ACME.N", "variant_of": "ACME.B", "variant": "1", "variant_rule": "x = 1",
        "attachments": [{ "id": "f-17", "name": "manual.pdf", "size": 3 }], "revision": 7, "modified": 1700000000, "portal_id": "p", "licence": "Own data", "drive_device_type": "d",
        "class": { "system": "TEST-1.0", "code": "1201", "name": "Switches" }
    });
    json.as_object_mut().unwrap().extend(rest.as_object().unwrap().clone());
    let part: Part = serde_json::from_value(json).unwrap();
    let Ok(Value::Object(fields)) = serde_json::to_value(&part) else { panic!("a part is an object") };
    let missing: Vec<&String> = discrepancy::part_json_keys().iter().filter(|key| !fields.contains_key(*key)).collect();
    assert!(missing.is_empty(), "give these fields a value too: {missing:?}");
    part
}

/// `value` with awkward values in the place of each value in it, one at a time, with the path of the place.
fn awkward(value: &Value, path: &str, out: &mut Vec<(String, Value)>) {
    let mut put = |values: Vec<Value>| out.extend(values.into_iter().map(|v| (path.to_string(), v)));
    match value {
        Value::Null => {}
        Value::Bool(b) => put(vec![(!b).into()]),
        Value::Number(_) => put([0.0, -0.0, 1.0, -5.0, 0.1, 60.0, 16_777_217.0, 1e-40, 3.4e38, 1e16].map(Value::from).into_iter().chain([0.into(), 7.into(), u64::MAX.into()]).collect()),
        Value::String(_) => put(["", " ", "  two  blanks ", "a\r\nb\n", "\t\u{0}\u{1f}", "\u{feff}e\u{301}\u{2028}", "\"\\/", "null", "UPPER lower", "Ω µ 中 \u{1f600}"].map(Value::from).to_vec()),
        Value::Array(items) => {
            let twice: Vec<Value> = items.iter().chain(items).cloned().collect();
            put(vec![Value::Array(Vec::new()), Value::Array(twice.into_iter().rev().collect())]);
            for (i, item) in items.iter().enumerate() {
                let mut inner = Vec::new();
                awkward(item, &format!("{path}/{i}"), &mut inner);
                out.extend(inner.into_iter().map(|(at, v)| {
                    let mut items = items.clone();
                    items[i] = v;
                    (at, Value::Array(items))
                }));
            }
        }
        Value::Object(fields) => {
            for (key, field) in fields {
                let mut inner = Vec::new();
                awkward(field, &format!("{path}/{key}"), &mut inner);
                out.extend(inner.into_iter().map(|(at, v)| {
                    let mut fields = fields.clone();
                    fields.insert(key.clone(), v);
                    (at, Value::Object(fields))
                }));
            }
        }
    }
}

#[test]
fn every_field_of_a_part_comes_back_whatever_is_in_it() {
    let full = full();
    let mut cases = Vec::new();
    awkward(&serde_json::to_value(&full).unwrap(), "", &mut cases);
    // Values the field cannot hold (a text that is no kind, a negative count) are none a part has.
    let mut parts = vec![full];
    let mut paths = vec!["as it is".to_string()];
    for (path, value) in cases {
        let Ok(mut part) = serde_json::from_value::<Part>(value) else { continue };
        if path != "/number" {
            part.number = format!("ACME.{}", parts.len());
        }
        if !part.picture.is_empty() && base64::decode(&part.picture).is_none() {
            continue;
        }
        parts.push(part);
        paths.push(path);
    }
    assert!(parts.len() > 800, "{}", parts.len());
    let (fs, dir) = folder(&parts);
    let back: HashMap<String, Part> = read(&fs, dir).into_iter().map(|p| (p.number.clone(), p)).collect();
    let mut wrong = Vec::new();
    for (part, path) in parts.iter().zip(&paths) {
        match back.get(&part.number) {
            Some(read) => wrong.extend(differences(part, read).into_iter().map(|field| format!("{path}: {field}"))),
            None => wrong.push(format!("{path}: no part")),
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn differences_name_the_fields_and_take_a_number_by_its_value() {
    let with = |x: Value| Part { eplan_variants: vec![serde_json::json!({ "x": x }).into()], ..part("ACME.K1") };
    assert_ne!(with(60.0.into()), with(60.into()));
    assert_eq!(differences(&with(60.0.into()), &with(60.into())), Vec::<String>::new());
    assert_eq!(differences(&with(60.5.into()), &with(60.into())), ["eplan_variants"]);
    let other = Part { note: "n".into(), picture: base64::encode(b"other"), ..with_files() };
    assert_eq!(differences(&with_files(), &other), ["note", "picture"]);
    assert_eq!(differences(&with_files(), &Part { model_3d: None, ..with_files() }), ["model_3d"]);
}

#[test]
fn a_variant_with_whole_numbers_in_its_symbols_stays_in_the_file_of_its_base() {
    let base = Part { eplan_variants: vec![serde_json::json!({ "x": 60.0 }).into()], ..part("ACME.K1") };
    let variant = Part { number: "ACME.K1-V2".into(), variant_of: base.number.clone(), variant: "2".into(), description: "Other".into(), ..base.clone() };
    let (fs, dir) = folder(&[base, variant]);
    assert!(!fs.exists(&dir.join("parts/ACME/K1-V2.json")));
    assert_eq!(read(&fs, dir).len(), 2);
}

#[test]
fn the_copies_of_symbols_go_with_the_part_into_the_folder_and_from_there_into_another_project() {
    use crate::model::Project;
    use crate::symlib::{UserPin, UserSymbol};
    use openecraft_parts::{FnKind, FunctionTemplate};
    let mut prj = Project::default();
    let pins = ["1", "2"].map(|l| UserPin { label: l.into(), ..Default::default() }).to_vec();
    prj.symbols.push(UserSymbol { key: "user:valve".into(), name: "Valve".into(), pins, ..Default::default() });
    prj.parts.push(Part { functions: vec![FunctionTemplate { symbol: "user:valve".into(), ..FunctionTemplate::new(FnKind::Coil, "1 2") }], ..part("ACME.V1") });
    let mut db = openecraft_parts::PartsDb::new(Vec::new());
    assert_eq!(crate::parts::transfer_project_to_db(&prj, &mut db, "2026-12-29"), 1);

    let (fs, dir) = folder(&db.to_vec());
    let read = read(&fs, dir);
    assert_eq!(openecraft_parts::symbol_copies::list(&read[0]), openecraft_parts::symbol_copies::list(db.get("ACME.V1").unwrap()));
    assert_eq!(check(&fs, dir, true), Vec::new());
    let mut other = Project::default();
    crate::parts::ensure_in_project(&mut other, &openecraft_parts::PartsDb::new(read), "ACME.V1");
    assert_eq!((&other.symbols[..], other.parts[0].functions[0].symbol.as_str()), (&prj.symbols[..], "user:valve"));
}

#[test]
fn a_folder_is_checked_with_its_own_manufacturers() {
    let (fs, dir) = folder(&[Part { manufacturer: "Acme Controls".into(), ..part("ACME.K1") }]);
    assert_eq!(check(&fs, dir, true), Vec::new());
    let mut list = Manufacturers::default();
    list.set(None, "ACM", "Acme Controls").unwrap();
    update_manufacturers(&fs, dir, &Manufacturers::default(), &list).unwrap();
    assert_eq!(checks(&fs, dir), [("parts/ACME/K1.json".to_string(), "part")], "the prefix is ACM");
    // A list that does not read is told, the parts are checked with the built-in names.
    fs.write(&dir.join(MANUFACTURERS), b"<<<<<<< ours").unwrap();
    assert_eq!(checks(&fs, dir), [(MANUFACTURERS.to_string(), "read")]);
}
