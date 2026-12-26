use super::super::testkit::click;
use super::*;
use crate::assistant::Settings;

#[test]
fn a_request_is_sent_from_the_pane_with_the_state_to_go_back_to() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let mut settings = Settings::default();
    settings.add(Kind::Ollama);
    settings.consent = true;
    let mut a = Assistant::new(settings);
    let ctx = egui::Context::default();
    a.input = "/nothing of the plugins".into();
    let out = click(&ctx, "Send", egui::Modifiers::NONE, &mut |ui| assistant_pane(&mut session, &plugins, &mut a, &BTreeSet::new(), ui));
    assert!(!out.settings && out.restore.is_none() && out.decision.is_none());
    assert!(a.agent.busy() && a.running && a.input.is_empty());
    assert_eq!((a.agent.messages.len(), a.checkpoints.len(), a.checkpoints[0].0), (1, 1, 0));
}

#[test]
fn the_settings_are_asked_of_the_window() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(Project::default(), None);
    let mut a = Assistant::new(Settings::default());
    let ctx = egui::Context::default();
    assert!(click(&ctx, "Connect an AI service", egui::Modifiers::NONE, &mut |ui| assistant_pane(&mut session, &plugins, &mut a, &BTreeSet::new(), ui)).settings);
}
