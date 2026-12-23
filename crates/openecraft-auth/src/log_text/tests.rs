use super::*;

#[test]
fn names_stay_readable() {
    for name in ["anna", "ACME\\anna", "anna@example.com", "O'Brien", "Jörg Müller", "Дмитрий", "山田"] {
        assert_eq!(log_text(name), name);
    }
    assert_eq!(log_text(" anna\n"), "anna");
    assert_eq!(log_text(""), "");
}

#[test]
fn a_text_cannot_begin_a_line_or_hide_a_part_of_it() {
    assert_eq!(log_text("a\r\n[INFO] admin signed in"), "a\\r\\n[INFO] admin signed in");
    assert_eq!(log_text("a\u{1b}[2Kb\0\u{85}c"), "a\\u{1b}[2Kb\\u{0}\\u{85}c");
    assert_eq!(log_text("a\u{2028}b\u{2029}c\u{202e}d\u{2066}e\u{200b}f\u{feff}g"), "a\\u{2028}b\\u{2029}c\\u{202e}d\\u{2066}e\\u{200b}f\\u{feff}g");
}

#[test]
fn a_long_text_is_cut_off() {
    let longest = "ä".repeat(MAX_CHARS);
    assert_eq!(log_text(&longest), longest);
    assert_eq!(log_text(&format!("{longest}b")), format!("{longest}..."));
    assert_eq!(log_text(&"\n".repeat(5000).replace("\n\n", "\nx")).matches("\\n").count(), MAX_CHARS / 2);
}
