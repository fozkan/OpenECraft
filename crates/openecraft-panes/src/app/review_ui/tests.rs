use super::super::testkit::click;
use super::*;
use openecraft_core::geom::p;

#[test]
fn clicks_in_the_review_pane_are_one_step_each_by_the_user() {
    let mut prj = openecraft_core::sample::demo_project();
    let page = prj.pages[0].id;
    let id = review::add_comment(&mut prj, page, p(1.0, 1.0), "author", "2026-12-24", "look here");
    let mut session = Session::new(prj, None);
    session.page = 0;
    let (ctx, mut editor, rev) = (egui::Context::default(), Editor::default(), session.history.rev);
    let mut st = ReviewUi { selected: Some(Hit::Comment(id)), ..Default::default() };
    click(&ctx, "Reply", egui::Modifiers::NONE, &mut |ui| review_pane(&mut session, &mut editor, &mut st, "reviewer", ui));
    assert_eq!(session.history.rev, rev, "nothing is typed");
    // The typed reply is kept only for the comment it was typed for.
    st.reply = "done".into();
    let out = click(&ctx, "Reply", egui::Modifiers::NONE, &mut |ui| review_pane(&mut session, &mut editor, &mut st, "reviewer", ui));
    assert!(out.errors.is_empty() && st.reply.is_empty());
    let replies = &session.prj.review.comments[0].replies;
    assert_eq!((replies.len(), replies[0].author.as_str(), replies[0].text.as_str()), (1, "reviewer", "done"));
    assert_eq!(session.history.rev, rev + 1);
    let out = click(&ctx, "Import PDF comments", egui::Modifiers::NONE, &mut |ui| review_pane(&mut session, &mut editor, &mut st, "reviewer", ui));
    assert!(out.import && session.history.rev == rev + 1);
}
