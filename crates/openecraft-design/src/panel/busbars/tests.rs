use super::*;

#[test]
fn bar_sizes_are_read_however_they_are_written() {
    let s = |bars, width, thickness| Some(Section { bars, width, thickness });
    for (text, want) in [
        ("Cu 12 x 5 mm", s(1, 12.0, 5.0)),
        ("12x5", s(1, 12.0, 5.0)),
        ("20 X 5mm", s(1, 20.0, 5.0)),
        ("30 mm × 10 mm", s(1, 30.0, 10.0)),
        ("5 x 12", s(1, 12.0, 5.0)),
        ("12,5 x 2.5 mm, 60 mm centre distance", s(1, 12.5, 2.5)),
        ("Cu 2 x 12 x 5 mm", s(2, 12.0, 5.0)),
        ("2x(30x10)", s(2, 30.0, 10.0)),
        ("5 poles, 12 x 5 mm", s(1, 12.0, 5.0)),
        ("Cu 12 x 5 mm, 5 poles", s(1, 12.0, 5.0)),
        ("30 x 10 x 1000", None),
        ("5 poles in the lower connection room", None),
        ("0 x 5", None),
        ("max. 60 mm", None),
        ("", None),
    ] {
        assert_eq!(section(text), want, "{text}");
    }
}
