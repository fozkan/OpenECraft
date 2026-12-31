use super::*;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("openecraft-server-master-data-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

const EXPORT: &str = r#"<?xml version="1.0" encoding="utf-8"?><EplanPxfRoot Name="LAMPS" Type="SymbolLibrary"></EplanPxfRoot>"#;

fn upload(libraries: &Libraries, file: &str, text: &str) -> Result<Library, String> {
    let part = libraries.receiving(file);
    std::fs::write(part.path(), text).unwrap();
    libraries.received(file, &part)
}

#[test]
fn the_libraries_of_the_folder_and_the_uploaded_ones_are_listed_and_used_uploaded_first() {
    let dir = temp("list");
    let server = dir.join("eplan");
    std::fs::create_dir_all(&server).unwrap();
    std::fs::write(server.join("IEC_symbol.esl"), EXPORT).unwrap();
    std::fs::write(server.join("readme.txt"), "not a library").unwrap();
    let libraries = Libraries::new(Some(server.clone()), &dir.join("parts-db.sqlite")).unwrap();
    let uploaded = upload(&libraries, "SPECIAL.esl", EXPORT).unwrap();
    assert_eq!((uploaded.id.as_str(), uploaded.origin, uploaded.enabled), ("uploaded/SPECIAL.esl", Origin::Uploaded, true));
    let ids: Vec<String> = libraries.list().into_iter().map(|l| l.id).collect();
    assert_eq!(ids, ["uploaded/SPECIAL.esl", "server/IEC_symbol.esl"]);
    assert_eq!(libraries.sources(), [dir.join("parts-db.master-data").join("SPECIAL.esl"), server.join("IEC_symbol.esl")]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_switched_off_library_is_not_used_and_stays_off_for_the_next_start() {
    let dir = temp("off");
    let server = dir.join("eplan");
    std::fs::create_dir_all(&server).unwrap();
    std::fs::write(server.join("IEC_symbol.esl"), EXPORT).unwrap();
    let data = dir.join("parts-db.sqlite");
    let libraries = Libraries::new(Some(server.clone()), &data).unwrap();
    assert!(!libraries.set_enabled("server/IEC_symbol.esl", false).unwrap().enabled);
    assert!(libraries.sources().is_empty());
    let again = Libraries::new(Some(server), &data).unwrap();
    assert!(!again.list()[0].enabled, "kept beside the database");
    assert!(again.set_enabled("server/IEC_symbol.esl", true).unwrap().enabled);
    assert_eq!(again.sources().len(), 1);
    assert!(again.set_enabled("server/gone.esl", false).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn only_uploaded_libraries_are_deleted_and_only_exports_are_taken() {
    let dir = temp("delete");
    let server = dir.join("eplan");
    std::fs::create_dir_all(&server).unwrap();
    std::fs::write(server.join("IEC_symbol.esl"), EXPORT).unwrap();
    let libraries = Libraries::new(Some(server.clone()), &dir.join("parts-db.sqlite")).unwrap();
    assert!(libraries.delete("server/IEC_symbol.esl").is_err());
    assert!(server.join("IEC_symbol.esl").exists());
    upload(&libraries, "mine.esl", EXPORT).unwrap();
    libraries.set_enabled("uploaded/mine.esl", false).unwrap();
    libraries.delete("uploaded/mine.esl").unwrap();
    assert_eq!(libraries.list().len(), 1);
    assert!(upload(&libraries, "fake.esl", "PK\u{3}\u{4} a zip").is_err());
    assert_eq!(std::fs::read_dir(dir.join("parts-db.master-data")).unwrap().count(), 0, "a file that is no export is removed");
    assert_eq!(libraries.list().len(), 1);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn only_esl_files_are_taken_by_their_name() {
    assert_eq!(file_name("C:\\fakepath\\IEC_symbol.ESL").unwrap(), "IEC_symbol.ESL");
    assert_eq!(file_name("../../a.esl").unwrap(), "a.esl");
    assert!(file_name("parts.edz").is_err());
    assert!(file_name(".esl").is_err());
    assert!(file_name("a;b.esl").is_err(), "the importer is given a list separated by semicolons");
    assert!(file_name("a\nb.esl").is_err(), "no forged lines in the log");
    assert!(file_name("C:a.esl").is_err(), "a drive would leave the folder of the libraries");
    assert!(file_name("a:b.esl").is_err(), "a stream of another file");
}

#[test]
fn an_upload_that_breaks_off_leaves_nothing_and_does_not_disturb_another_of_its_name() {
    let dir = temp("broken");
    let libraries = Libraries::new(None, &dir.join("parts-db.sqlite")).unwrap();
    let (broken, whole) = (libraries.receiving("a.esl"), libraries.receiving("a.esl"));
    std::fs::write(broken.path(), "<Epl").unwrap();
    std::fs::write(whole.path(), EXPORT).unwrap();
    let left = broken.path().to_path_buf();
    drop(broken);
    assert!(!left.exists());
    assert_eq!(libraries.received("a.esl", &whole).unwrap().bytes, EXPORT.len() as u64);
    drop(whole);
    assert_eq!(libraries.list().len(), 1, "the received library stays");
    std::fs::remove_dir_all(dir).unwrap();
}
