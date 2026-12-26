use super::*;
// uses of the module
use openecraft_core::model::report_blocks::ReportPart;

#[test]
fn looking_at_the_options_gives_a_page_no_report_part() {
    let mut report = None;
    store(&mut report, ReportPart::default());
    assert_eq!(report, None, "no change, no undo step");
    let mut edited = ReportPart::default();
    edited.view.tree = true;
    store(&mut report, edited.clone());
    assert_eq!(report.as_ref(), Some(&edited));
    store(&mut report, ReportPart::default());
    assert_eq!(report, Some(ReportPart::default()), "a part set back to the default stays");
}
