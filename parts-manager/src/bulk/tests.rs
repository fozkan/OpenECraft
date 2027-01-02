use super::*;
use openecraft_parts::api::PartList;
use openecraft_ui::client::Reply;

fn session() -> Session {
    let part = |number: &str| Part { number: number.into(), ..Default::default() };
    let variant = Part { variant_of: "A".into(), variant: "V1".into(), ..part("A-V1") };
    let mut s = Session::default();
    s.apply(&Reply::Parts(Ok(PartList { revision: 1, parts: vec![part("A"), variant, part("B")], ..Default::default() })));
    s
}

/// Draws the buttons and the card once.
fn draw(bulk: &mut Bulk, session: &Session) -> Option<Upload> {
    let ctx = egui::Context::default();
    let mut upload = None;
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        bulk.buttons(ui, session, None, true);
        upload = bulk.card(ui, session, None, true);
    });
    out.textures_delta.clear();
    upload
}

#[test]
fn only_a_part_with_variants_asks_what_to_copy() {
    let mut s = session();
    let mut bulk = Bulk::default();
    assert!(!bulk.ask_copy(&s), "no part is open");
    s.select("B");
    assert!(!bulk.ask_copy(&s));
    s.select("A");
    assert!(bulk.ask_copy(&s));
    assert_eq!(bulk.copy, ("A".to_string(), "A_COPY".to_string(), ["A-V1".to_string()].into()));
    assert_eq!(draw(&mut bulk, &s), None);
    assert!(bulk.shown == Some(Shown::Copy));
    s.select("B");
    draw(&mut bulk, &s);
    assert!(bulk.shown.is_none(), "another part is open");
}

#[test]
fn the_comparison_closes_when_fewer_than_two_parts_are_checked() {
    let mut s = session();
    s.checked = ["A", "B"].map(String::from).into();
    let mut bulk = Bulk { shown: Some(Shown::Compare), ..Default::default() };
    draw(&mut bulk, &s);
    assert!(bulk.shown == Some(Shown::Compare));
    s.checked.remove("B");
    draw(&mut bulk, &s);
    assert!(bulk.shown.is_none());
}
