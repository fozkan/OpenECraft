use super::*;
use openecraft_parts::api::{ImportResult, PartList, ServerInfo};

fn part(number: &str) -> Part {
    Part { number: number.into(), ..Default::default() }
}

fn loaded(numbers: &[&str]) -> Session {
    let mut s = Session::default();
    let list = PartList { revision: 4, parts: numbers.iter().map(|n| part(n)).collect(), ..Default::default() };
    assert_eq!(s.apply(&Reply::Parts(Ok(list))), None);
    s
}

#[test]
fn connecting_loads_the_parts_once_per_revision() {
    let mut s = Session::default();
    let info = |revision| Reply::Info(Ok(ServerInfo { revision, ..Default::default() }));
    assert_eq!(s.apply(&info(4)), Some(FollowUp::Reload));
    let list = PartList { revision: 4, parts: vec![part("B10"), part("B9")], ..Default::default() };
    s.apply(&Reply::Parts(Ok(list)));
    assert!(s.loaded);
    assert_eq!(s.parts[0].number, "B9", "natural sort order");
    assert_eq!(s.apply(&info(4)), None);
    assert_eq!(s.apply(&info(5)), Some(FollowUp::Reload));
}

#[test]
fn editing_marks_the_draft_dirty_until_reverted() {
    let mut s = loaded(&["A", "B"]);
    assert!(!s.dirty());
    s.select("A");
    assert_eq!(s.selected(), Some("A"));
    assert!(!s.dirty());
    s.draft.as_mut().unwrap().part.description = "changed".into();
    assert!(s.dirty());
    s.revert();
    assert!(!s.dirty());
    assert_eq!(s.draft.as_ref().unwrap().part.description, "");
}

#[test]
fn new_parts_get_unique_numbers_and_are_dirty() {
    let mut s = loaded(&["NEW.PART"]);
    s.new_part();
    let d = s.draft.as_ref().unwrap();
    assert_eq!((d.original.clone(), d.part.number.as_str()), (None, "NEW.PART_1"));
    assert!(s.dirty());
    assert_eq!(s.save_problem(), None);
    s.copy_part();
    assert_eq!(s.draft.as_ref().unwrap().part.number, "NEW.PART_1_COPY");
    s.revert();
    assert!(s.draft.is_none());
}

#[test]
fn existing_or_empty_numbers_cannot_be_saved() {
    let mut s = loaded(&["A", "B"]);
    s.select("A");
    s.draft.as_mut().unwrap().part.number = "B".into();
    assert!(s.number_taken());
    assert!(s.save_problem().is_some());
    s.draft.as_mut().unwrap().part.number = " ".into();
    assert!(s.save_problem().is_some());
    s.draft.as_mut().unwrap().part.number = "A".into();
    assert_eq!(s.save_problem(), None);
    s.draft.as_mut().unwrap().part.number = "TB.LNPG/M63".into();
    assert_eq!(s.save_problem(), None);
    s.draft.as_mut().unwrap().part.number = "TB.LNPG\\M63".into();
    assert_eq!(s.save_problem(), None);
    s.draft.as_mut().unwrap().part.number = "TB.LNPG/../M63".into();
    assert_eq!(s.save_problem(), None);
    s.draft.as_mut().unwrap().part.number = "PXC.0825670:/".into();
    assert_eq!(s.save_problem(), None);
    s.draft.as_mut().unwrap().part.number = " TB.LNPG/M63".into();
    assert!(s.save_problem().is_some());
    s.draft.as_mut().unwrap().part.number = "TB.LNPG/\nM63".into();
    assert!(s.save_problem().is_some());
}

#[test]
fn incomplete_parts_can_be_saved_and_are_warned() {
    let mut s = loaded(&["A"]);
    s.select("A");
    assert_eq!(s.save_problem(), None);
    let found = s.consistency_findings();
    assert!(found.iter().any(|f| f.template.contains("order number is missing")), "{found:?}");
    assert!(found.iter().any(|f| f.template.contains("type number is missing")), "{found:?}");
    assert!(found.iter().all(|f| f.severity == openecraft_parts::quality::Severity::Warning), "{found:?}");
    s.draft.as_mut().unwrap().part.order_number = "A".into();
    s.draft.as_mut().unwrap().part.type_number = "A".into();
    s.draft.as_mut().unwrap().part.manufacturer = "ACME".into();
    s.draft.as_mut().unwrap().part.description = "Contactor".into();
    s.draft.as_mut().unwrap().part.number = "ACME.A".into();
    assert_eq!(s.save_problem(), None);
    assert!(s.consistency_findings().is_empty(), "{:?}", s.consistency_findings());
}

#[test]
fn saving_a_renamed_part_deletes_the_old_number() {
    let mut s = loaded(&["A"]);
    s.select("A");
    s.draft.as_mut().unwrap().part.number = "A2".into();
    let follow = s.apply(&Reply::Saved(Ok(Box::new(part("A2")))));
    assert_eq!(follow, Some(FollowUp::Delete("A".into())));
    assert_eq!(s.draft.as_ref().unwrap().original.as_deref(), Some("A2"));
    // Deleting the old number keeps the renamed part in the editor.
    s.apply(&Reply::Deleted("A".into(), Ok(())));
    assert_eq!(s.parts.iter().map(|p| p.number.as_str()).collect::<Vec<_>>(), ["A2"]);
    assert_eq!(s.selected(), Some("A2"));
    assert!(!s.dirty());
}

#[test]
fn saving_a_new_part_adds_it() {
    let mut s = loaded(&["A"]);
    s.new_part();
    let number = s.draft.as_ref().unwrap().part.number.clone();
    assert_eq!(s.apply(&Reply::Saved(Ok(Box::new(part(&number))))), None);
    assert!(s.get(&number).is_some());
    assert!(!s.dirty());
}

#[test]
fn deleting_the_selected_part_closes_the_editor() {
    let mut s = loaded(&["A", "B"]);
    s.select("B");
    s.apply(&Reply::Deleted("B".into(), Ok(())));
    assert!(s.draft.is_none());
    assert_eq!(s.parts.len(), 1);
    // Failed requests change nothing.
    s.select("A");
    s.apply(&Reply::Deleted("A".into(), Err("missing or wrong access token".into())));
    assert_eq!(s.selected(), Some("A"));
}

#[test]
fn reloading_keeps_unsaved_changes() {
    let mut s = loaded(&["A"]);
    s.select("A");
    s.draft.as_mut().unwrap().part.description = "mine".into();
    let mut theirs = part("A");
    theirs.description = "theirs".into();
    s.apply(&Reply::Parts(Ok(PartList { revision: 5, parts: vec![theirs.clone()], ..Default::default() })));
    assert_eq!(s.draft.as_ref().unwrap().part.description, "mine");
    // Without changes the editor shows the new server state.
    s.revert();
    assert_eq!(s.draft.as_ref().unwrap().part.description, "theirs");
    assert_eq!(s.apply(&Reply::Imported(Ok(ImportResult { imported: 3, revision: 6, ..Default::default() }))), Some(FollowUp::Reload));
}

fn catalog(id: &str, name: &str) -> Catalog {
    Catalog { id: id.into(), name: name.into(), ..Default::default() }
}

#[test]
fn new_catalogs_get_an_id_from_their_name() {
    let mut s = Session::default();
    s.apply(&Reply::Catalogs(Ok(vec![catalog("acme_2026", "ACME 2026")])));
    s.select_catalog(None, "ACME");
    assert_eq!(s.catalog.as_ref().unwrap().catalog.manufacturer, "ACME");
    assert_eq!(s.catalog_to_save(), Err("The catalog needs a name"));
    s.catalog.as_mut().unwrap().catalog.name = "ACME 2026".into();
    assert_eq!(s.catalog_to_save(), Err("A catalog with this id exists already"));
    s.catalog.as_mut().unwrap().catalog.name = "ACME Relays 2027".into();
    assert_eq!(s.catalog_to_save().unwrap().id, "acme_relays_2027");
    // The open catalog may keep its id.
    s.select_catalog(Some("acme_2026"), "");
    assert_eq!(s.catalog_to_save().unwrap().id, "acme_2026");
}

#[test]
fn logos_are_changed_on_saved_catalogs_only() {
    let mut s = Session::default();
    s.apply(&Reply::Catalogs(Ok(vec![catalog("acme", "ACME")])));
    assert_eq!(s.logo_target(), None, "nothing open");
    s.select_catalog(Some("acme"), "");
    assert_eq!(s.logo_target(), Some("acme"));
    s.catalog.as_mut().unwrap().catalog.version = "2".into();
    assert_eq!(s.logo_target(), None, "unsaved changes would be lost");
    s.select_catalog(None, "ACME");
    assert_eq!(s.logo_target(), None, "a new catalog is saved first");
}

#[test]
fn catalog_replies_keep_the_list_and_draft_current() {
    let mut s = Session::default();
    s.apply(&Reply::Catalogs(Ok(vec![catalog("b", "Beta"), catalog("a", "Alpha")])));
    s.select_catalog(Some("a"), "");
    s.catalog.as_mut().unwrap().catalog.version = "2".into();
    // A reload keeps local changes …
    s.apply(&Reply::Catalogs(Ok(vec![catalog("a", "Alpha")])));
    assert_eq!(s.catalog.as_ref().unwrap().catalog.version, "2");
    // … saving shows the server state.
    s.apply(&Reply::CatalogSaved(Ok(Catalog { version: "2".into(), parts: 4, ..catalog("a", "Alpha") })));
    assert_eq!(s.catalog.as_ref().unwrap().catalog.parts, 4);
    s.apply(&Reply::CatalogSaved(Ok(catalog("c", "Gamma"))));
    assert_eq!(s.catalogs.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["a", "c"]);
    s.apply(&Reply::CatalogDeleted("c".into(), Ok(())));
    assert!(s.catalog.is_none());
    assert_eq!(s.catalogs.len(), 1);
}

#[test]
fn users_are_checked_before_saving() {
    let mut s = Session::default();
    let ann = User { name: "ann".into(), role: Role::Editor, manufacturer: String::new(), ..Default::default() };
    s.apply(&Reply::Users(Ok(vec![ann.clone()])));
    s.select_user(None);
    assert_eq!(s.user_problem(), Some("The user name must not be empty or contain blanks"));
    s.user.as_mut().unwrap().name = "ANN".into();
    assert_eq!(s.user_problem(), Some("A user with this name exists already"));
    s.user.as_mut().unwrap().name = "max".into();
    assert_eq!(s.user_problem(), Some("A new user needs a password"));
    s.user.as_mut().unwrap().update = UserUpdate { role: Role::Manufacturer, manufacturer: " ".into(), password: "pw".into(), groups: None };
    assert_eq!(s.user_problem(), Some("A manufacturer user needs a manufacturer"));
    s.user.as_mut().unwrap().update.manufacturer = "ACME".into();
    assert_eq!(s.user_problem(), None);
    // Existing users keep their password when none is given.
    s.select_user(Some("ann"));
    assert_eq!(s.user.as_ref().unwrap().update.role, Role::Editor);
    assert_eq!(s.user_problem(), None);

    s.apply(&Reply::UserSaved(Ok(User { name: "max".into(), role: Role::Manufacturer, manufacturer: "ACME".into(), ..Default::default() })));
    assert_eq!(s.users.len(), 2);
    assert_eq!(s.user.as_ref().unwrap().name, "max");
    assert!(s.user.as_ref().unwrap().update.password.is_empty());
    s.apply(&Reply::UserDeleted("max".into(), Ok(())));
    assert!(s.user.is_none());
    assert_eq!(s.users, [ann]);
}

#[test]
fn groups_of_local_and_directory_users() {
    let mut s = Session::default();
    let ann = User { name: "ann".into(), groups: vec!["qa".into(), "buyers".into()], ..Default::default() };
    let dir = User { name: "dora".into(), provider: "corp".into(), groups: vec!["corp:Staff".into()], ..Default::default() };
    s.apply(&Reply::Users(Ok(vec![ann, dir])));
    s.select_user(Some("ann"));
    let d = s.user.as_mut().unwrap();
    assert_eq!(d.groups, "qa, buyers");
    d.groups = "qa, , purchasing ,".into();
    assert_eq!(d.request().groups, Some(vec!["qa".to_string(), "purchasing".into()]));
    s.select_user(Some("dora"));
    let d = s.user.as_mut().unwrap();
    assert_eq!(d.provider, "corp");
    d.update.password = "typed".into();
    assert_eq!((d.request().groups, d.request().password), (None, String::new()), "the directory keeps groups and password");
}

#[test]
fn history_of_the_open_part() {
    let mut s = loaded(&["A"]);
    s.apply(&Reply::History("A".into(), Ok(vec![HistoryEntry { revision: 3, ..Default::default() }])));
    assert_eq!(s.history.as_ref().unwrap().1[0].revision, 3);
}

#[test]
fn files_of_an_edz_file_are_attached_after_its_parts_are_uploaded() {
    let mut s = loaded(&[]);
    let file = EdzFile { part: "SIE.LOGO".into(), name: "logo.png".into(), kind: openecraft_parts::portal::AttachmentKind::Image, data: vec![1] };
    s.pending_files = vec![file.clone()];
    assert_eq!(s.apply(&Reply::Imported(Ok(ImportResult::default()))), Some(FollowUp::Attach(vec![file.clone()])));
    assert!(s.pending_files.is_empty());
    assert_eq!(s.apply(&Reply::Imported(Ok(ImportResult::default()))), Some(FollowUp::Reload), "a later upload attaches nothing");
    s.pending_files = vec![file];
    assert_eq!(s.apply(&Reply::Imported(Err("denied".into()))), None);
    assert!(s.pending_files.is_empty(), "a failed upload drops the files");
    assert!(s.import_package("part.edz", b"no archive").is_err());
    // A large file goes up in batches, one after the other, then its files.
    let batch = |n: &str| vec![part(n)];
    s.pending_parts = vec![batch("C"), batch("B")];
    s.pending_files = vec![EdzFile { part: "C".into(), name: "c.png".into(), kind: openecraft_parts::portal::AttachmentKind::Image, data: vec![1] }];
    assert_eq!(s.apply(&Reply::Imported(Ok(ImportResult::default()))), Some(FollowUp::Upload(batch("B"))));
    assert_eq!(s.apply(&Reply::Imported(Ok(ImportResult::default()))), Some(FollowUp::Upload(batch("C"))));
    assert!(matches!(s.apply(&Reply::Imported(Ok(ImportResult::default()))), Some(FollowUp::Attach(_))));
    s.pending_parts = vec![batch("D")];
    assert_eq!(s.apply(&Reply::Imported(Err("denied".into()))), None);
    assert!(s.pending_parts.is_empty(), "a failed upload drops the other batches");
}

/// Regression: the server lets a stored variant follow a part of a later batch (#1489).
#[test]
fn the_variants_of_an_import_are_uploaded_after_their_parts() {
    let xml = br#"<partsmanagement><part P_ARTICLE_PARTNR="ACME.K1"><variant P_ARTICLE_VARIANT="2" P_ARTICLE_VOLTAGE="230 V"/><variant P_ARTICLE_VARIANT="1" P_ARTICLE_VOLTAGE="24 V"/></part></partsmanagement>"#;
    let parts = Session::default().import_package("parts.xml", xml).unwrap();
    assert_eq!(parts.iter().map(|p| p.number.as_str()).collect::<Vec<_>>(), ["ACME.K1", "ACME.K1-V2"]);
}

#[test]
fn enclosure_packages_are_imported_with_their_files() {
    let mut zip = openecraft_core::zip::ZipWriter::new("2026-11-11");
    zip.add("CSV_article_list\\bill-of-material.csv", b"1360000;1;Pc(s.);AX Compact enclosure, WHD: 600x600x350 mm, sheet steel;4028177813168\n");
    zip.add("Product_description\\Product_Description.pdf", b"%PDF-1.7");
    let mut s = Session::default();
    let parts = s.import_package("geos.zip", &zip.finish()).unwrap();
    assert_eq!((parts[0].number.as_str(), parts[0].height), ("1360000", 600.0));
    assert_eq!(s.pending_files.iter().map(|f| (f.part.as_str(), f.name.as_str())).collect::<Vec<_>>(), [("1360000", "Product_Description.pdf")]);
}

/// Regression: every ZIP archive was taken for an enclosure package (#2379).
#[test]
fn a_parts_xml_in_a_zip_is_imported() {
    let mut zip = openecraft_core::zip::ZipWriter::new("2026-12-28");
    zip.add("part.xml", br#"<partsmanagement><part P_ARTICLE_PARTNR="ACME.K1"/></partsmanagement>"#);
    let parts = Session::default().import_package("part_xml.zip", &zip.finish()).unwrap();
    assert_eq!(parts.iter().map(|p| p.number.as_str()).collect::<Vec<_>>(), ["ACME.K1"]);
}

#[test]
fn an_imported_part_is_merged_into_the_part_of_a_shipped_catalog() {
    // A package whose part is the Striebel & John distribution panel by its order number.
    let mut zip = openecraft_core::zip::ZipWriter::new("2026-11-24");
    zip.add("CSV_article_list\\bill-of-material.csv", b"2CPX054002R9999;1;Pc(s.);Distribution panel FV17;4011617540021\n");
    zip.add("Product_description\\Product_Description.pdf", b"%PDF-1.7");
    let mut s = Session::default();
    let parts = s.import_package("fv17.zip", &zip.finish()).unwrap();
    let p = &parts[0];
    assert_eq!((p.number.as_str(), p.subgroup.as_str(), p.tech_value("Rows")), ("SJ.2CPX054002R9999", "Distribution panel", Some("7")));
    assert_eq!(s.pending_files.iter().map(|f| f.part.as_str()).collect::<Vec<_>>(), ["SJ.2CPX054002R9999"]);
    assert!(s.skipped_files.is_empty());
    // A file larger than the server takes is left out and named.
    let mut zip = openecraft_core::zip::ZipWriter::new("2026-11-24");
    zip.add("CSV_article_list/bill-of-material.csv", b"2CPX054002R9999;1;Pc(s.);Distribution panel FV17;4011617540021");
    zip.add("Product_description/Huge.pdf", &vec![b'x'; openecraft_parts::api::MAX_BODY + 1]);
    s.import_package("big.zip", &zip.finish()).unwrap();
    assert_eq!((s.pending_files.len(), s.skipped_files.clone()), (0, vec!["Huge.pdf".to_string()]));
}

#[test]
fn parts_are_only_editable_with_the_right_to_change_them() {
    use openecraft_parts::access::{Access, Grant, Policy, Subject};
    use openecraft_parts::portal::PartsRight;
    let mut s = loaded(&["ACME.1", "OTHER.1"]);
    s.parts[0].manufacturer = "ACME".into();
    s.parts[1].manufacturer = "Other".into();
    s.select("ACME.1");
    // Not connected, or anonymous on a server that only lets read.
    assert!(!s.may_change(None));
    let reader = ServerInfo { access: Access::default(), ..Default::default() };
    assert!(!s.may_change(Some(&reader)));
    // A manufacturer user changes the parts of its manufacturer only.
    let grant = Grant::new(Subject::User("max".into()), "manufacturer", "ACME");
    let access = Policy::<PartsRight>::default().access(&Default::default(), &[grant]);
    let acme = ServerInfo { access, ..Default::default() };
    assert!(s.may_change(Some(&acme)));
    s.select("OTHER.1");
    assert!(!s.may_change(Some(&acme)));
    // A new part needs the right to change parts anywhere.
    s.new_part();
    assert!(s.may_change(Some(&acme)));
    assert!(!s.may_change(Some(&reader)));
}

#[test]
fn numbers_that_differ_only_in_case_are_taken() {
    let mut s = loaded(&["A.1", "B.1"]);
    s.select("A.1");
    s.draft.as_mut().unwrap().part.number = "b.1".into();
    assert!(s.number_taken());
    // Also the part's own number in other case, as on the server.
    s.draft.as_mut().unwrap().part.number = "a.1".into();
    assert!(s.number_taken());
    s.draft.as_mut().unwrap().part.number = "A.1".into();
    assert!(!s.number_taken());
}

#[test]
fn both_starts_install_the_settings_of_this_computer_for_the_import_of_3d_data() {
    // The 3D models of parts and enclosure packages are read with `openecraft_step::import_options`,
    // the settings levels of this computer: the parts manager reads them as the editor does.
    let main = include_str!("../main.rs");
    let starts: Vec<&str> = main.split("fn main()").skip(1).collect();
    assert_eq!(starts.len(), 2, "the native and the web start");
    for start in starts {
        assert!(start.split("\n}\n").next().unwrap().contains("    install_settings();"), "{start}");
    }
    assert!(main.contains("openecraft_client::places::install_settings()"));
}

fn makers(entries: &[(&str, &str)]) -> Manufacturers {
    let mut list = Manufacturers::default();
    entries.iter().for_each(|(code, name)| list.set(None, code, name).unwrap());
    list
}

#[test]
fn unsaved_manufacturers_stay_when_the_list_is_loaded_again() {
    let mut s = Session::default();
    s.apply(&Reply::Manufacturers(Ok(Some(makers(&[("ACME", "Acme")])))));
    assert!(!s.makers_dirty() && s.makers_kept);
    s.makers_draft.set(None, "ZEN", "Zenith").unwrap();
    assert!(s.makers_dirty());
    s.apply(&Reply::Manufacturers(Ok(Some(makers(&[("ACME", "Acme"), ("ELSE", "Someone Else")])))));
    assert_eq!(s.makers_draft, makers(&[("ACME", "Acme"), ("ELSE", "Someone Else"), ("ZEN", "Zenith")]));
    assert!(s.makers_dirty());
    s.apply(&Reply::ManufacturersSaved(Err("offline".into())));
    assert!(s.makers_dirty(), "a failed save keeps them");
    let saved = s.makers_draft.clone();
    s.apply(&Reply::ManufacturersSaved(Ok(saved)));
    assert!(!s.makers_dirty());
}

#[test]
fn the_manufacturers_are_changed_with_the_right_on_every_catalog() {
    use openecraft_parts::portal::User;
    let info = |role| ServerInfo { user: Some(User { name: "u".into(), role, manufacturer: "ACME".into(), ..Default::default() }), ..Default::default() };
    let mut s = Session::default();
    s.apply(&Reply::Manufacturers(Ok(Some(Manufacturers::default()))));
    let may = |s: &Session| [Role::Reader, Role::Manufacturer, Role::Editor, Role::Admin].map(|r| s.may_change_makers(Some(&info(r))));
    assert_eq!(may(&s), [false, false, true, true]);
    assert!(!s.may_change_makers(None));
    s.apply(&Reply::Manufacturers(Ok(None)));
    assert_eq!(may(&s), [false; 4], "a server of an older version keeps no list");
}

#[test]
fn imports_checks_and_exports_use_the_manufacturers_of_the_server() {
    let mut s = Session::default();
    s.apply(&Reply::Manufacturers(Ok(Some(makers(&[("ACME", "Acme Controls")])))));
    let xml = br#"<partsmanagement><part P_ARTICLE_PARTNR="ACME.K1" P_ARTICLE_MANUFACTURER="ACME"/></partsmanagement>"#;
    let mut zip = openecraft_core::zip::ZipWriter::new("2026-12-28");
    zip.add("part.xml", xml);
    for (name, bytes) in [("acme.xml", xml.to_vec()), ("acme.zip", zip.finish())] {
        assert_eq!(s.import_package(name, &bytes).unwrap()[0].manufacturer, "Acme Controls", "{name}");
    }
    assert_eq!(s.database().manufacturers, s.makers);
    let odd = Part { manufacturer: "Acme Controls".into(), order_number: "1".into(), type_number: "1".into(), ..part("X.1") };
    s.draft = Some(Draft { original: None, part: odd });
    assert!(s.consistency_findings().iter().any(|f| f.args.iter().any(|a| a.contains("ACME"))), "{:?}", s.consistency_findings());
}

/// The server's answer for someone who may change the parts of ACME.
fn acme_editor() -> ServerInfo {
    use openecraft_parts::access::{Grant, Policy, Subject};
    let access = Policy::<PartsRight>::default().access(&Default::default(), &[Grant::new(Subject::User("max".into()), "manufacturer", "ACME")]);
    ServerInfo { access, ..Default::default() }
}

fn with_parts(parts: Vec<Part>) -> Session {
    let mut s = Session::default();
    s.apply(&Reply::Parts(Ok(PartList { revision: 4, parts, ..Default::default() })));
    s
}

fn acme(number: &str) -> Part {
    Part { manufacturer: "ACME".into(), description: number.into(), ..part(number) }
}

#[test]
fn the_open_part_gives_its_areas_to_the_checked_parts_the_user_may_change() {
    let source = Part { voltage: "24 V".into(), ..acme("ACME.1") };
    let mut s = with_parts(vec![source, Part { voltage: "230 V".into(), power: "4 kW".into(), ..acme("ACME.2") }, Part { voltage: "24 V".into(), ..acme("ACME.3") }, Part { manufacturer: "OTHER".into(), ..part("OTHER.1") }]);
    let info = acme_editor();
    s.checked = ["ACME.1", "ACME.2", "ACME.3", "OTHER.1"].map(String::from).into();
    assert!(s.paste_targets(Some(&info)).0.is_empty(), "no part is open");
    s.select("ACME.1");
    let (targets, held) = s.paste_targets(Some(&info));
    assert_eq!((targets.iter().map(|p| p.number.as_str()).collect::<Vec<_>>(), held), (vec!["ACME.2", "ACME.3"], 1));
    let sent = s.pasted(Some(&info), &[Area::Technical].into());
    assert_eq!(sent.len(), 1, "ACME.3 has the same data already");
    assert_eq!((sent[0].number.as_str(), sent[0].voltage.as_str(), sent[0].power.as_str(), sent[0].description.as_str()), ("ACME.2", "24 V", "", "ACME.2"));
    s.draft.as_mut().unwrap().part.voltage = "48 V".into();
    assert!(s.paste_targets(Some(&info)).0.is_empty(), "the changes are saved first");
}

#[test]
fn a_part_is_copied_with_the_variants_chosen_and_opened_once_it_is_loaded() {
    let base = Part { erp_number: "4711".into(), ..acme("ACME.1") };
    let variant = |n: &str, id: &str| Part { variant_of: "ACME.1".into(), variant: id.into(), ..acme(n) };
    let mut s = with_parts(vec![base, variant("ACME.1-A", "A"), variant("ACME.1-B", "B")]);
    s.select("ACME.1");
    let parts = s.copied("ACME.1", "ACME.2", &["ACME.1-B".to_string()].into()).unwrap();
    assert_eq!(parts.iter().map(|p| (p.number.as_str(), p.variant_of.as_str(), p.erp_number.as_str())).collect::<Vec<_>>(), [("ACME.2", "", ""), ("ACME.2-B", "ACME.2", "")]);
    let first = s.start_upload(parts.clone(), Some("ACME.2".into()));
    assert_eq!(first, parts);
    assert_eq!(s.apply(&Reply::Imported(Ok(ImportResult::default()))), Some(FollowUp::Reload));
    let list = s.parts.iter().cloned().chain(parts).collect();
    s.apply(&Reply::Parts(Ok(PartList { revision: 5, parts: list, ..Default::default() })));
    assert_eq!(s.selected(), Some("ACME.2"));
    // A refused upload opens nothing later.
    s.open_next = Some("ACME.1".into());
    s.apply(&Reply::Imported(Err("refused".into())));
    assert!(s.open_next.is_none());
}

#[test]
fn a_copy_is_a_record_of_its_own() {
    let mut s = with_parts(vec![Part { erp_number: "4711".into(), pdm_number: "P1".into(), revision: 3, ..acme("ACME.1") }]);
    s.select("ACME.1");
    s.copy_part();
    let copy = &s.draft.as_ref().unwrap().part;
    assert_eq!((copy.number.as_str(), copy.erp_number.as_str(), copy.pdm_number.as_str(), copy.revision), ("ACME.1_COPY", "", "", 0));
    assert_eq!(copy.description, "ACME.1");
}

#[test]
fn a_part_that_is_gone_is_checked_no_longer() {
    let mut s = loaded(&["A", "B", "C"]);
    s.checked = ["A", "B", "C"].map(String::from).into();
    assert_eq!(s.compared(2).iter().map(|p| p.number.as_str()).collect::<Vec<_>>(), ["A", "B"]);
    s.apply(&Reply::Deleted("A".into(), Ok(())));
    s.apply(&Reply::Parts(Ok(PartList { revision: 5, parts: vec![part("B")], ..Default::default() })));
    assert_eq!(s.checked.iter().collect::<Vec<_>>(), ["B"]);
}
