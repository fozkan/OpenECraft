use super::*;

/// F09.10: what a form made with metres keeps of a length column is shown and changed in a project that shows feet.
#[test]
fn a_length_column_keeps_its_settings_in_the_other_unit() {
    let kept = |names: &'static [&'static str]| move |n: &str| names.contains(&n);
    assert_eq!(stored_as("Length (ft)", kept(&["Length (m)"])), "Length (m)");
    assert_eq!(stored_as("Length (m)", kept(&["Length (ft)"])), "Length (ft)");
    assert_eq!(stored_as("Length (ft)", kept(&["Length (ft)", "Length (m)"])), "Length (ft)");
    assert_eq!(stored_as("Length (ft)", kept(&[])), "Length (ft)");
    assert_eq!(stored_as("Cable", kept(&["Length (m)"])), "Cable");
}
