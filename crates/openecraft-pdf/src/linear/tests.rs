use super::*;
use crate::pdf::{document_pages_with, Options};
use crate::protect::{protect_for_web, Protection};
use openecraft_core::sample::demo_project;

fn demo(pages: &[usize], options: Options) -> String {
    let prj = demo_project();
    let an = openecraft_analysis::builtin_analysis(&prj);
    document_pages_with(&prj, &an, pages, options)
}

/// The document with every object replaced by what it holds, so that numbers do not count; pages by their place.
fn shown(doc: &Document) -> Vec<String> {
    let places: HashMap<ObjectId, u32> = doc.get_pages().into_iter().map(|(n, id)| (id, n)).collect();
    fn text(doc: &Document, places: &HashMap<ObjectId, u32>, object: &Object, depth: usize) -> String {
        match object {
            Object::Reference(id) if places.contains_key(id) => format!("page {}", places[id]),
            Object::Reference(_) if depth > 6 => "…".into(),
            Object::Reference(id) => text(doc, places, &doc.objects[id], depth + 1),
            Object::Array(items) => items.iter().map(|o| text(doc, places, o, depth)).collect::<Vec<_>>().join(" "),
            Object::Dictionary(d) => pairs(doc, places, d, depth),
            Object::Stream(s) => format!("{} {:?}", pairs(doc, places, &s.dict, depth), s.content),
            other => format!("{other:?}"),
        }
    }
    fn pairs(doc: &Document, places: &HashMap<ObjectId, u32>, d: &Dictionary, depth: usize) -> String {
        d.iter().filter(|(key, _)| !matches!(key.as_slice(), b"Parent" | b"Prev")).map(|(key, value)| format!("/{} {}", String::from_utf8_lossy(key), text(doc, places, value, depth))).collect()
    }
    let catalog = doc.catalog().unwrap();
    doc.get_pages().into_values().map(|id| pairs(doc, &places, doc.get_dictionary(id).unwrap(), 0))
        .chain([text(doc, &places, catalog.get(b"Outlines").unwrap(), 0), text(doc, &places, doc.trailer.get(b"Info").unwrap(), 0)])
        .collect()
}

/// The places the file promises, checked against what stands there.
fn check(pdf: &[u8], pages: usize) {
    let doc = Document::load_mem_with_options(pdf, lopdf::LoadOptions::with_password("a")).unwrap();
    let said = doc.linearization.as_ref().expect("linearized");
    assert_eq!((said.file_length, said.page_count as usize), (pdf.len() as u64, pages));
    let at = |place: u64, text: &str| assert!(pdf[place as usize..].starts_with(text.as_bytes()), "{text} at {place}");
    let first = doc.get_pages()[&1].0;
    assert_eq!(said.first_page_object, first);
    let (hints, length) = said.hint_streams[0];
    at(hints + length, &format!("{first} 0 obj\n"));
    at(said.main_xref_offset, "\n0000000000 65535 f \n");
    assert!(pdf[..said.first_page_end as usize].ends_with(b"endobj\n") && said.first_page_end < pdf.len() as u64);
    assert_eq!(pdf.len(), pdf.iter().rposition(|b| *b == b'F').unwrap() + 2);
}

#[test]
fn the_document_keeps_its_pages_bookmarks_and_links() {
    for (pages, options) in [
        (vec![0], Options::default()),
        (vec![0, 1, 2, 3, 4], Options { layers: true, ..Options::default() }),
        (vec![2, 0, 3], Options { pdfa: true, ..Options::default() }),
        (vec![1, 2, 3], Options { devices: Some(&Default::default()), jump_chain: true, ..Options::default() }),
    ] {
        let plain = demo(&pages, options);
        let web = fast_web_view(&plain).unwrap();
        let (a, b) = (Document::load_mem(plain.as_bytes()).unwrap(), Document::load_mem(&web).unwrap());
        assert!(shown(&a) == shown(&b), "{pages:?}");
        check(&web, a.get_pages().len());
    }
}

#[test]
fn the_first_page_stands_whole_at_the_front() {
    let web = fast_web_view(&demo(&[0, 1, 2, 3], Options::default())).unwrap();
    let doc = Document::load_mem(&web).unwrap();
    let front = String::from_utf8_lossy(&web[..doc.linearization.as_ref().unwrap().first_page_end as usize]).into_owned();
    let pages = doc.get_pages();
    let stop: HashSet<ObjectId> = pages.values().copied().collect();
    let mut needed = Vec::new();
    references(&doc.objects[&pages[&1]], &[b"Parent"], &mut needed);
    for (number, _) in reached(&doc, needed, &stop) {
        assert!(front.contains(&format!("\n{number} 0 obj\n")), "object {number}");
    }
    assert!(!front.contains(&format!("\n{} 0 obj\n", pages[&2].0)), "the second page follows");
}

/// A layer that only one page draws on stands with this page, though the catalog lists it too.
#[test]
fn what_one_page_alone_uses_stands_with_it() {
    let doc = Document::load_mem(demo(&[0, 1, 2, 3, 4, 5, 6, 7], Options { layers: true, ..Options::default() }).as_bytes()).unwrap();
    let parts = Parts::of(&doc).unwrap();
    let pages: Vec<ObjectId> = doc.get_pages().into_values().collect();
    let stop: HashSet<ObjectId> = pages.iter().copied().collect();
    let used: Vec<HashSet<ObjectId>> = pages.iter().map(|page| {
        let mut next = Vec::new();
        references(&doc.objects[page], &[b"Parent"], &mut next);
        reached(&doc, next, &stop).into_iter().collect()
    }).collect();
    let is_layer = |id: &ObjectId| doc.get_dictionary(*id).is_ok_and(|d| d.has_type(b"OCG"));
    let mut layers = 0;
    for (k, own) in parts.pages.iter().enumerate() {
        let alone: HashSet<ObjectId> = used[k + 1].iter().filter(|id| used.iter().filter(|u| u.contains(id)).count() == 1).chain([&pages[k + 1]]).copied().collect();
        assert_eq!(own.iter().copied().collect::<HashSet<_>>(), alone, "page {}", k + 2);
        layers += own.iter().filter(|id| is_layer(id)).count();
    }
    assert!(layers > 0, "a page of the demo has a layer of its own");
}

#[test]
fn a_protected_document_has_the_order_too() {
    let plain = demo(&[0, 1, 2], Options::default());
    let web = protect_for_web(&plain, Protection { read_only: true, password: "a" }).unwrap();
    check(&web, 3);
    let opened = Document::load_mem_with_options(&web, lopdf::LoadOptions::with_password("a")).unwrap();
    assert!(shown(&opened) == shown(&Document::load_mem(plain.as_bytes()).unwrap()));
    assert!(Document::load_mem_with_options(&web, lopdf::LoadOptions::with_password("b")).is_err());
}

#[test]
fn numbers_of_any_width_fill_the_bytes() {
    let mut bits = Bits::default();
    bits.column([1, 0, 5], 3);
    bits.column([300], 9);
    assert_eq!(bits.bytes, [0b0010_0010, 0b1000_0000, 0b1001_0110, 0]);
    assert_eq!((width(0), width(1), width(255), width(256)), (0, 1, 8, 9));
}
