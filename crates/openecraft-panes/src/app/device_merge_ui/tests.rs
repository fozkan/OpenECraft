use super::*;
use crate::session::Session;
use crate::test_steps::{click, texts_seen};
use openecraft_core::model::DeviceData;

#[test]
fn a_value_is_chosen_for_the_two_devices_shown() {
    let mut prj = Project::new_default();
    for (tag, description) in [("-K1", "Pump"), ("-K2", "Fan"), ("-K3", "Lamp")] {
        prj.devices.insert(tag.into(), DeviceData { description: description.into(), ..Default::default() });
    }
    let session = Session::new(prj, None);
    let ctx = egui::Context::default();
    let mut list = MergeConflicts::default();
    let shown = texts_seen(&ctx, |ui| list.show(ui, &session.prj, "-K1", "-K2"));
    assert!(shown.contains(&"Fan".to_string()) && shown.contains(&"Pump".to_string()), "{shown:?}");
    assert_eq!(list.taken("-K1", "-K2"), Vec::<String>::new(), "the existing device keeps its values");
    click(&ctx, "Pump", |ui| list.show(ui, &session.prj, "-K1", "-K2"));
    assert_eq!(list.taken("-K1", "-K2"), ["device.description"]);
    assert_eq!(list.taken("-K1", "-K3"), Vec::<String>::new());
    texts_seen(&ctx, |ui| list.show(ui, &session.prj, "-K1", "-K3"));
    texts_seen(&ctx, |ui| list.show(ui, &session.prj, "-K1", "-K2"));
    assert_eq!(list.taken("-K1", "-K2"), Vec::<String>::new(), "a choice is for the devices it was made for");
}
