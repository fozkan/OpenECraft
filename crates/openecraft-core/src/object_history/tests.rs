use super::*;
use crate::engine::journal::Line;
use crate::engine::{ClientId, Op, Origin, Txn, PROJECT};
use crate::fsys::MemoryFs;
use crate::model::prop_value::PropValue;
use crate::model::properties::PropId;
use crate::model::structure::{StructureBox, StructureSegment};
use crate::model::PageKind;
use crate::store::journal_history::{clean, keep, segment_path};

const DAY: u64 = 86_400_000;

fn dir() -> &'static Path {
    Path::new("/plant")
}

fn line(seq: u64, ops: Vec<TypedOp>) -> Line {
    Line::at(seq, 12, "a1b2", &Txn::new(ClientId(12), Origin::Editor, "edit", 0, ops.into_iter().map(Op::Typed).collect()), 1_796_256_000_000 + seq).by("Ann")
}

fn symbol(id: u64, tag: &str) -> SymbolInst {
    SymbolInst { id, tag: tag.into(), ..Default::default() }
}

fn page(id: u64, symbols: Vec<SymbolInst>) -> Page {
    let mut page = Page::new(id, &id.to_string(), "", PageKind::Schematic);
    page.symbols = symbols;
    page
}

fn at(parent: u64) -> Place {
    Place { parent, index: 0 }
}

fn moved(object: u64, page: u64) -> TypedOp {
    TypedOp::SetProp { object, page, prop: PropRef::SymbolPos, before: Value::Pos(crate::geom::p(0.0, 0.0)), after: Value::Pos(crate::geom::p(10.0, 0.0)) }
}

fn tagged(object: u64, page: u64, before: &str, after: &str) -> TypedOp {
    TypedOp::SetProp { object, page, prop: PropRef::SymbolTag, before: Value::Text(before.into()), after: Value::Text(after.into()) }
}

fn id_of(tag: &str, before: Option<u64>, after: Option<u64>) -> TypedOp {
    TypedOp::DeviceId { tag: tag.into(), before, after }
}

/// Two pages with functions of one device, which is renamed, and its old tag given to another one.
fn plant() -> (MemoryFs, Names) {
    let create = |parent: u64, s: SymbolInst| TypedOp::Create { at: at(parent), object: Object::Symbol(Box::new(s)) };
    let mut whole = line(10, Vec::new());
    whole.ops = vec![LineOp::Fields(vec!["pages".into()])];
    let lines = [
        line(1, vec![TypedOp::Create { at: at(PROJECT), object: Object::Page(Box::new(page(10, vec![symbol(11, "-K1")]))) }, id_of("-K1", None, Some(77))]),
        line(2, vec![create(20, symbol(21, "-K1"))]),
        line(3, vec![moved(12, 10)]),
        line(4, vec![moved(21, 20)]),
        line(5, vec![TypedOp::RenameDevice { id: 77, before: "-K1".into(), after: "-K2".into() }, tagged(11, 10, "-K1", "-K2"), tagged(21, 20, "-K1", "-K2")]),
        line(6, vec![create(10, symbol(13, "-K1")), id_of("-K1", None, Some(88))]),
        line(7, vec![moved(13, 10)]),
        line(8, vec![TypedOp::Delete { at: at(20), object: Object::Symbol(Box::new(symbol(21, "-K2"))) }]),
        line(9, vec![TypedOp::Delete { at: at(PROJECT), object: Object::Page(Box::new(page(20, Vec::new()))) }, id_of("-K9", Some(99), None)]),
        whole,
    ];
    let fs = MemoryFs::default();
    keep(&fs, dir(), &lines).unwrap();
    let mut prj = Project { pages: vec![page(10, vec![symbol(11, "-K2"), symbol(12, "-K5"), symbol(13, "-K1")])].into(), ..Default::default() };
    for (tag, id) in [("-K2", 77), ("-K5", 55), ("-K1", 88)] {
        prj.names.insert(tag.into(), id);
    }
    (fs, Names::of(&prj))
}

/// The numbers of the lines, by their time.
fn seqs(found: &About) -> Vec<u64> {
    found.entries.iter().map(|e| e.time[20..23].parse().unwrap()).collect()
}

#[test]
fn a_device_keeps_the_lines_of_its_functions_and_old_tags() {
    let (fs, names) = plant();
    let of = |subject| about(&fs, dir(), names.clone(), subject);
    let device = of(Subject::Device(77));
    assert_eq!(seqs(&device), [10, 8, 5, 4, 2, 1], "on both pages, before and after the rename");
    assert_eq!(seqs(&of(Subject::Device(88))), [10, 7, 6], "the device that has the old tag now");
    assert_eq!(seqs(&of(Subject::Device(55))), [10, 3]);
    assert_eq!(device.entries[2].author, "Ann");
    let named: Vec<(What, &str, &[String])> = device.entries[2].changes.iter().map(|c| (c.what, c.name.as_str(), c.properties.as_slice())).collect();
    assert_eq!(named, [(What::Device, "-K2", &["Device tag".to_string()][..]), (What::Object(ObjectKind::Symbol), "-K2", &["Device tag".to_string()][..])]);
    // A field set whole names no object.
    assert_eq!((device.entries[0].changes[0].what, device.entries[0].changes[0].name.as_str()), (What::Fields, "pages"));
}

/// The rename of a level names no page: the line is of those at the level or below it then, by themselves or by a box.
#[test]
fn a_renamed_level_is_of_the_pages_at_it() {
    let rename = |id, before: &str, after: &str| TypedOp::RenameSegment { id, before: before.into(), after: after.into() };
    let located = |object, before: &str, after: &str| TypedOp::SetProp { object, page: PROJECT, prop: PropRef::PageLocation, before: Value::Text(before.into()), after: Value::Text(after.into()) };
    let row = |id, aspect, identifier: &str| StructureSegment { id, aspect, identifier: identifier.into(), description: String::new(), defined: true, sort_key: String::new() };
    let at_level = |id, location: &str| {
        let mut page = page(id, Vec::new());
        page.location = location.into();
        page
    };
    let mut prj = Project { pages: vec![at_level(10, "B1.P2"), at_level(20, "C1"), page(30, Vec::new()), page(40, Vec::new())].into(), ..Default::default() };
    prj.pages[2].structure_boxes.push(StructureBox { id: 31, structure: Dt { location: "B1".into(), ..Default::default() }, ..Default::default() });
    // The same text in another aspect.
    prj.pages[3].function = "B1".into();
    prj.structures.segments = vec![row(1, Aspect::Location, "B1"), row(2, Aspect::Function, "B1")];
    // A level removed since.
    let mut before = prj.structures.clone();
    before.segments.push(row(3, Aspect::Location, "C1"));
    let removed = TypedOp::set_field(FieldValue::structures(before), FieldValue::structures(prj.structures.clone()));
    let lines = [
        line(1, vec![rename(1, "A0", "A1")]),
        line(2, vec![located(20, "A1", "C0")]),
        line(3, vec![rename(1, "A1", "B1")]),
        line(4, vec![rename(3, "C0", "C1")]),
        line(5, vec![removed]),
    ];
    let fs = MemoryFs::default();
    keep(&fs, dir(), &lines).unwrap();
    let of = |id| about(&fs, dir(), Names::of(&prj), Subject::Page(id));
    assert_eq!([10, 20, 30, 40].map(|id| seqs(&of(id))), [vec![3, 1], vec![4, 2, 1], vec![3, 1], vec![]]);
    let changes = &of(10).entries[0].changes;
    assert_eq!((changes.len(), changes[0].what, &changes[0].properties[..]), (1, What::Object(ObjectKind::Page), &["Structure".to_string()][..]));
}

#[test]
fn a_page_deleted_since_keeps_its_lines_and_is_named() {
    let (fs, names) = plant();
    let found = about(&fs, dir(), names, Subject::Page(20));
    assert_eq!(seqs(&found), [10, 9, 8, 5, 4, 2]);
    assert_eq!((found.entries[1].changes[0].kind, found.entries[1].changes[0].what), (Kind::Removed, What::Object(ObjectKind::Page)));
    assert_eq!(found.gone.iter().map(|(subject, _)| *subject).collect::<Vec<_>>(), [Subject::Device(99), Subject::Page(20)]);
    assert!(found.gone[1].1.contains("20"));
}

/// The key is that of the line in the file, whatever its line end; a line with many changes names the first.
#[test]
fn a_line_is_found_by_its_text_and_names_a_few_changes() {
    let fs = MemoryFs::default();
    let texts = (1..=8).map(|id| TypedOp::Create { at: at(10), object: Object::Symbol(Box::new(symbol(id, &format!("-K{id}")))) }).collect();
    keep(&fs, dir(), &[line(1, texts), line(2, vec![moved(1, 10)])]).unwrap();
    let found = about(&fs, dir(), Names::default(), Subject::Page(10));
    assert_eq!((found.entries[1].changes.len(), found.entries[1].more), (NAMED, 8 - NAMED));
    let content = fs.read(&dir().join(segment_path("12", "2026-12-03", "a1b2"))).unwrap();
    let keys: Vec<[u8; 32]> = content.split_inclusive(|b| *b == b'\n').skip(1).map(line_key).collect();
    assert_eq!(keys, [found.entries[1].key, found.entries[0].key]);
    assert_eq!(line_key(b"a line\r\n"), line_key(b"a line"));
    assert_eq!(found.entries[0].segment, "12/2026-12-03-a1b2.jsonl");
}

/// Roadmap 2.25 PR 3: the comparison names who deleted what it misses.
#[test]
fn a_deletion_is_told_with_its_author_and_time() {
    use crate::model::Cable;
    let fs = MemoryFs::default();
    let lines = [
        line(1, vec![TypedOp::Create { at: at(PROJECT), object: Object::Page(Box::new(page_of(10, 11))) }]),
        line(2, vec![TypedOp::Delete { at: at(20), object: Object::Symbol(Box::new(symbol(21, "-K2"))) }]),
        line(3, vec![TypedOp::Delete { at: at(PROJECT), object: Object::Page(Box::new(page(20, Vec::new()))) }, id_of("-K9", Some(99), None)]),
    ];
    keep(&fs, dir(), &lines).unwrap();
    let found = deletions(&fs, dir(), [(20, "Page"), (21, "Symbol"), (99, "Device"), (11, "Symbol"), (12345, "Symbol")], &|| false);
    let ids: Vec<u64> = found.found.keys().copied().collect();
    // The page, the symbol deleted before it and the device; 11 is there and nothing knows 12345.
    assert_eq!((ids, found.cleaned.clone()), (vec![20, 21, 99], None));
    let page = &found.found[&20];
    assert_eq!((page.author.as_str(), page.command.as_str(), page.client.as_str(), page.front_end), ("Ann", "edit", "12", Origin::Editor));
    assert!(found.found[&21].time < page.time, "each with its own line");

    // What lies on a deleted page goes with it, a cable by the list without it.
    let cables = |ids: &[u64]| std::sync::Arc::new(FieldValue::cables(ids.iter().map(|id| Cable { id: *id, ..Default::default() }).collect()));
    let whole = TypedOp::Delete { at: at(PROJECT), object: Object::Page(Box::new(page_of(30, 31))) };
    let fs = MemoryFs::default();
    let lines = [
        line(1, vec![whole]),
        line(2, vec![TypedOp::SetField { before: cables(&[40, 41]), after: cables(&[41, 42]) }]),
        // Taken back by undo, so another way than a line made it go in the end.
        line(3, vec![TypedOp::Delete { at: at(PROJECT), object: Object::Page(Box::new(page_of(50, 51))) }]),
        line(4, vec![TypedOp::Create { at: at(PROJECT), object: Object::Page(Box::new(page_of(50, 51))) }]),
    ];
    keep(&fs, dir(), &lines).unwrap();
    let found = deletions(&fs, dir(), [(30, "Page"), (31, "Symbol"), (40, "Cable"), (41, "Cable"), (42, "Cable"), (50, "Page"), (51, "Symbol")], &|| false);
    assert_eq!(found.found.keys().copied().collect::<Vec<_>>(), [30, 31, 40]);
    assert_eq!(deletions(&MemoryFs::default(), dir(), [(30, "Page")], &|| false), Deletions::default());
}

/// A line without its values may have put an object back or taken it away: nobody is named for a deletion before it.
#[test]
fn nobody_is_named_for_a_deletion_before_a_line_without_values() {
    use crate::model::Cable;
    let cables = |ids: &[u64]| std::sync::Arc::new(FieldValue::cables(ids.iter().map(|id| Cable { id: *id, ..Default::default() }).collect()));
    let told = |other: LineOp, last: bool| -> Vec<u64> {
        let (deleted, without) = if last { (1, 2) } else { (2, 1) };
        let page = TypedOp::Delete { at: at(PROJECT), object: Object::Page(Box::new(page_of(30, 31))) };
        let gone = line(deleted, vec![page, id_of("-K9", Some(99), None), TypedOp::SetField { before: cables(&[40]), after: cables(&[]) }]);
        let mut whole = line(without, Vec::new());
        whole.ops = vec![other];
        let fs = MemoryFs::default();
        keep(&fs, dir(), &if last { [gone, whole] } else { [whole, gone] }).unwrap();
        deletions(&fs, dir(), [(30, "Page"), (31, "Symbol"), (40, "Cable"), (99, "Device")], &|| false).found.into_keys().collect()
    };
    let fields = |name: &str| LineOp::Fields(vec![name.into()]);
    assert_eq!(told(fields("pages"), true), [40, 99]);
    assert_eq!(told(fields("devices"), true), [30, 31, 40]);
    assert_eq!(told(fields("names"), true), [30, 31, 40]);
    assert_eq!(told(fields("cables"), true), [30, 31, 99]);
    assert_eq!(told(fields("wire_colors"), true), [30, 31, 40, 99]);
    assert!(told(LineOp::ReplaceProject, true).is_empty());
    assert_eq!(told(LineOp::ReplaceProject, false), [30, 31, 40, 99], "deleted after it");
}

fn page_of(id: u64, symbol_id: u64) -> Page {
    page(id, vec![symbol(symbol_id, "-K1")])
}

#[test]
fn a_clean_up_is_named_with_the_lines_that_stay() {
    let fs = MemoryFs::default();
    keep(&fs, dir(), &[line(1, vec![moved(1, 10)]), line(DAY, vec![moved(1, 10)])]).unwrap();
    clean(&fs, dir(), "2026-12-04", false).unwrap();
    let found = about(&fs, dir(), Names::default(), Subject::Page(10));
    assert_eq!((found.entries.len(), found.cleaned.as_deref()), (1, Some("2026-12-04")));
}

/// The values of properties are set for the whole project: the line is of the objects whose values differ.
#[test]
fn a_changed_property_value_is_of_its_object_and_its_page() {
    let mut prj = Project { pages: vec![page(10, vec![symbol(11, "-K1")]), page(20, vec![symbol(21, "-K1"), symbol(22, "-K2")])].into(), ..Default::default() };
    prj.names.insert("-K1".into(), 77);
    let mut next = prj.clone();
    let set_value = |prj: &mut Project, object| prj.property_rows.set(object, PropId(0xFFFF_0001), 0, Some(PropValue::Text("New".into())));
    set_value(&mut next, 21);
    let set = TypedOp::set_field(FieldValue::property_rows(prj.property_rows.clone()), FieldValue::property_rows(next.property_rows.clone()));
    let mut last = next.clone();
    set_value(&mut last, 77);
    let device = TypedOp::set_field(FieldValue::property_rows(next.property_rows.clone()), FieldValue::property_rows(last.property_rows.clone()));
    let fs = MemoryFs::default();
    keep(&fs, dir(), &[line(1, vec![set]), line(2, vec![device])]).unwrap();
    let of = |subject| about(&fs, dir(), Names::of(&last), subject);
    assert_eq!(seqs(&of(Subject::Page(20))), [1]);
    assert!(of(Subject::Page(10)).entries.is_empty());
    let found = of(Subject::Device(77));
    assert_eq!(seqs(&found), [2, 1]);
    assert_eq!(found.entries.iter().map(|e| (e.changes[0].what, e.changes[0].name.as_str())).collect::<Vec<_>>(), [(What::Device, "-K1"), (What::Object(ObjectKind::Symbol), "-K1")]);
}

/// Roadmap 2.25: the deletion a damaged part of the history held is missing, so an earlier one may be named in its place.
#[test]
fn deletions_from_a_damaged_history_are_told_to_be_uncertain() {
    let gone = || vec![TypedOp::Delete { at: at(PROJECT), object: Object::Page(Box::new(page_of(30, 31))) }];
    let mut ben = line(4, gone());
    (ben.author, ben.client) = ("Ben".into(), "13".into());
    let fs = MemoryFs::default();
    keep(&fs, dir(), &[line(1, gone()), ben.clone()]).unwrap();
    let ask = |stop: bool| deletions(&fs, dir(), [(30, "Page")], &|| stop);
    assert_eq!((ask(false).found[&30].author.as_str(), ask(false).incomplete), ("Ben", false));
    assert!(ask(true).found.is_empty(), "stopped before the first segment");
    let path = dir().join(segment_path("13", ben.date(), &ben.session));
    let mut content = fs.read(&path).unwrap();
    let start = content.iter().position(|b| *b == b'\n').unwrap() + 1;
    content[start] = b'#';
    fs.write(&path, &content).unwrap();
    assert_eq!((ask(false).found[&30].author.as_str(), ask(false).incomplete), ("Ann", true));
}

/// After a merge the numbers of two computers say nothing about which line was last: their times do.
#[test]
fn the_last_of_two_merged_deletions_is_the_later_one() {
    let gone = |seq: u64| line(seq, vec![TypedOp::Delete { at: at(PROJECT), object: Object::Page(Box::new(page_of(30, 31))) }]);
    let (ann, mut ben) = (gone(5), gone(2));
    (ben.author, ben.client) = ("Ben".into(), "13".into());
    let mut told = |time: &str| {
        ben.time = time.into();
        let fs = MemoryFs::default();
        keep(&fs, dir(), &[ann.clone(), ben.clone()]).unwrap();
        deletions(&fs, dir(), [(30, "Page")], &|| false).found[&30].author.clone()
    };
    assert_eq!([told("2999-01-01T00:00:00.000Z"), told("2001-01-01T00:00:00.000Z")], ["Ben", "Ann"]);
}
