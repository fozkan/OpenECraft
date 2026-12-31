use super::*;

fn hash(number: &str) -> String {
    blake3::hash(number.as_bytes()).to_hex()[..8].to_string()
}

#[test]
fn the_path_follows_from_the_part_number() {
    assert_eq!(stem("SIE.3RT2015-1BB41"), "SIE/3RT2015-1BB41");
    assert_eq!(stem("PXC.3209510.A"), "PXC/3209510.A");
    // Without a `.`: the folder `_`; a prefix `_` of its own is escaped, so the two never meet.
    assert_eq!(stem("CABLE-4G1.5"), "CABLE-4G1/5");
    assert_eq!(stem("TERMINAL"), "_/TERMINAL");
    assert_eq!(stem("_.TERMINAL"), "%5F/TERMINAL");
    // An empty prefix or rest is a name of its own.
    assert_eq!(stem(".X"), "%/X");
    assert_eq!(stem("X."), "X/%");
    assert_eq!(stem(""), "_/%");
}

#[test]
fn a_slash_in_the_number_is_written_as_percent_two_f() {
    assert_eq!(stem("TB.LNPG/M63"), "TB/LNPG%2FM63");
    assert_eq!(stem("TB.LNPB/M63"), "TB/LNPB%2FM63");
    assert_eq!(stem("ASS.A-MCSSP-80200/G"), "ASS/A-MCSSP-80200%2FG");
    assert_eq!(stem("ETN.FAZ-B5/1-NA"), "ETN/FAZ-B5%2F1-NA");
    assert_eq!(stem("ALPHA.1181/15C"), "ALPHA/1181%2F15C");
    assert_eq!(stem("FAN.R-2000iC/210F"), format!("FAN/R-2000iC%2F210F~{}", hash("FAN.R-2000iC/210F")));
    assert_eq!(stem("LUE.A3321/004"), "LUE/A3321%2F004");
    assert_eq!(stem("WAGO.750-306/000-005"), "WAGO/750-306%2F000-005");
    // The `/` of the number is not a folder: the stem still has one `/`, of the prefix.
    for number in ["TB.LNPG/M63", "WAGO.750-306/000-005", "ASS.A-MCSSP-80200/G"] {
        assert_eq!(stem(number).matches('/').count(), 1, "{number}");
        assert!(!stem(number).contains("/M63") && !stem(number).split('/').nth(1).unwrap().contains('/'), "{number}");
    }
    // `%` is escaped too, so a number that already holds `%2F` is another file.
    assert_eq!(stem("TB.LNPG%2FM63"), "TB/LNPG%252FM63");
    assert_ne!(stem("TB.LNPG/M63"), stem("TB.LNPG%2FM63"));
    assert_ne!(stem("TB.LNPG/M63"), stem("TB.LNPG_M63"));
}

/// A stem every system takes: `<prefix>/<rest>`, no empty, `.` or `..` component, no `\`,
/// no trailing dot or space, no unescaped Windows reserved name.
fn assert_stem_safe(number: &str) {
    const RESERVED: &[&str] = &[
        "CON", "CONIN$", "CONOUT$", "PRN", "AUX", "NUL", "COM0", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT0", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8",
        "LPT9",
    ];
    let stem = stem(number);
    assert!(!stem.contains('\\'), "{number}: {stem}");
    let parts: Vec<&str> = stem.split('/').collect();
    assert_eq!(parts.len(), 2, "{number}: {stem}");
    for name in parts {
        assert!(!name.is_empty() && name != "." && name != "..", "{number}: {stem}");
        assert!(!name.ends_with('.') && !name.ends_with(' '), "{number}: {stem}");
        let base = name.split('.').next().unwrap_or_default().trim_end_matches(' ');
        assert!(!RESERVED.iter().any(|reserved| base.eq_ignore_ascii_case(reserved)), "{number}: {stem}");
    }
}

#[test]
fn manufacturer_numbers_with_slashes_and_dots_map_to_a_safe_stem() {
    assert_eq!(stem("PXC.0825670"), "PXC/0825670");
    assert_eq!(stem("PXC.0825670:/"), "PXC/0825670%3A%2F");
    assert_ne!(stem("PXC.0825670"), stem("PXC.0825670:/"));
    assert_eq!(stem("FES.5111184"), "FES/5111184");
    assert_eq!(stem("HAR.09140060313"), "HAR/09140060313");
    assert_eq!(stem("RIT.3584000"), "RIT/3584000");
    assert_eq!(stem("SLZ.10.01.29.00396"), "SLZ/10.01.29.00396");
    assert_eq!(stem("PXC.IBS RBC-T/"), "PXC/IBS RBC-T%2F");
    assert_eq!(stem("PXC.SAC-4P-M12MS-M8FS SH BK/.../."), "PXC/SAC-4P-M12MS-M8FS SH BK%2F...%2F%2E");
    assert_eq!(stem("PXC.SAC-3P-M12Y-2XM12FR-2LB/.../.."), "PXC/SAC-3P-M12Y-2XM12FR-2LB%2F...%2F.%2E");
    assert_eq!(stem("TB.A//B"), "TB/A%2F%2FB");
    assert_eq!(stem("TB.A\\B"), "TB/A%5CB");
    assert_eq!(stem("/TB.X"), "%2FTB/X");
    assert_eq!(stem("."), "%/%");
    assert_eq!(stem(".."), "%/%2E");
    for number in [
        "PXC.0825670",
        "PXC.0825670:/",
        "FES.5111184",
        "HAR.09140060313",
        "RIT.3584000",
        "SLZ.10.01.29.00396",
        "PXC.IBS RBC-T/",
        "PXC.SAC-4P-M12MS-M8FS SH BK/.../.",
        "PXC.SAC-3P-M12Y-2XM12FR-2LB/.../..",
        "TB.A//B",
        "TB.A\\B",
        "/TB.X",
        ".",
        "..",
        "TB.LNPG/",
        "CON",
        "NUL.X",
    ] {
        assert_stem_safe(number);
        assert_eq!(stem(number).matches('/').count(), 1, "{number}");
    }
}

#[test]
fn each_unsafe_character_is_escaped() {
    for (c, hex) in [('/', "2F"), ('\\', "5C"), (':', "3A"), ('*', "2A"), ('?', "3F"), ('"', "22"), ('<', "3C"), ('>', "3E"), ('|', "7C"), ('%', "25"), ('~', "7E"), ('`', "60"), ('\t', "09"), ('\u{7f}', "7F")] {
        assert_eq!(stem(&format!("A1.B{c}C")), format!("A1/B%{hex}C"), "{c:?}");
        assert_eq!(stem(&format!("A{c}.B")), format!("A%{hex}/B"), "{c:?}");
    }
    // Other ASCII characters stay.
    assert_eq!(stem("ABB.1 (2)+3,4;5'6#[7]{8}!@$&^="), "ABB/1 (2)+3,4;5'6#[7]{8}!@$&^=");
}

#[test]
fn every_name_is_ascii_whatever_the_number_holds() {
    // Each byte of a character beyond ASCII: no file system normalizes or folds it.
    assert_eq!(stem("ABB.\u{c4}-1"), "ABB/%C3%84-1");
    // The two forms of one character (NFC, NFD) are two files, each the same everywhere.
    let (nfc, nfd) = (stem("MUE.\u{c4}B-1"), stem("MUE.A\u{308}B-1"));
    assert_eq!(nfd, "MUE/A%CC%88B-1");
    assert_ne!(nfc.to_lowercase(), nfd.to_lowercase());
    // The Kelvin sign and K, the ohm sign and omega, title case and upper case.
    for (a, b) in [("X.K", "X.\u{212a}"), ("X.\u{3a9}", "X.\u{2126}"), ("\u{1c5}.1", "\u{1c4}.1")] {
        assert_ne!(stem(a).to_lowercase(), stem(b).to_lowercase(), "{a} {b}");
    }
    // Characters the browser's file access refuses: format characters, other spaces.
    for number in ["SIE.3RT2015\u{ad}1BB41", "SIE.A\u{200b}B", "SIE.\u{feff}A", "SIE.\u{a0}A\u{a0}", "\u{3000}X.Y"] {
        let name = stem(number);
        assert!(name.bytes().all(|b| b.is_ascii_graphic() || b == b' '), "{name}");
    }
    // A long number of characters beyond ASCII stays within the limits, in bytes.
    let cjk = format!("X.{}", "\u{90e8}".repeat(100));
    let name = stem(&cjk);
    assert!(name.split('/').all(|part| part.len() + 5 <= 255) && name.len() <= MAX_PREFIX + 1 + MAX_REST, "{name}");
}

#[test]
fn a_leading_or_trailing_dot_or_space_is_escaped() {
    assert_eq!(stem("A1.B."), "A1/B%2E");
    assert_eq!(stem("A1.B "), "A1/B%20");
    assert_eq!(stem("A1 .B"), "A1%20/B");
    assert_eq!(stem(" A1.B"), "%20A1/B");
    // A double dot: no hidden file.
    assert_eq!(stem("SIE..A1"), "SIE/%2EA1");
    assert_eq!(stem("SIE. A1"), "SIE/%20A1");
    // Inside the name they stay.
    assert_eq!(stem("A1.B C.D"), "A1/B C.D");
}

#[test]
fn reserved_names_get_a_percent_before_them() {
    for name in ["CON", "PRN", "AUX", "NUL", "COM0", "COM1", "COM9", "LPT0", "LPT1", "LPT9", "CONIN$", "CONOUT$"] {
        assert_eq!(stem(&format!("{name}.{name}")), format!("%{name}/%{name}"));
        // With an extension too: Windows reserves `CON.txt` as well.
        assert_eq!(stem(&format!("X.{name}.1")), format!("X/%{name}.1"));
        assert_eq!(stem(&format!("X.{name} .1")), format!("X/%{name} .1"));
    }
    // The superscript digits are escaped, so no name is reserved.
    assert_eq!(stem("COM\u{b9}.LPT\u{b3}"), "COM%C2%B9/LPT%C2%B3");
    // In any case: the prefix folder is upper case, a lower-case name has the hash.
    assert_eq!(stem("con.X"), format!("%CON/X~{}", hash("con.X")));
    assert_eq!(stem("X.Con"), format!("X/Con~{}", hash("X.Con")));
    // Names that only start like one are not reserved.
    for name in ["CONSOLE", "COM10", "NULL", "AUX1"] {
        assert_eq!(stem(&format!("X.{name}")), format!("X/{name}"));
    }
}

#[test]
fn a_prefix_of_one_hex_letter_is_not_an_older_spread_folder() {
    // Layouts before 6 spread the part files over the folders `0` to `9` and `a` to `f`.
    for (letter, hex) in [("A", "41"), ("b", "42"), ("F", "46")] {
        assert!(stem(&format!("{letter}.123")).starts_with(&format!("%{hex}/")), "{letter}");
    }
    assert_eq!(stem("G.123"), "G/123");
    assert_eq!(stem("AB.123"), "AB/123");
}

#[test]
fn numbers_that_differ_only_in_case_get_two_files() {
    let (upper, lower) = (stem("SIE.3RT2015-1BB41"), stem("SIE.3rt2015-1bb41"));
    assert_eq!(lower, format!("SIE/3rt2015-1bb41~{}", hash("SIE.3rt2015-1bb41")));
    assert_ne!(upper.to_lowercase(), lower.to_lowercase());
    // The prefix folder is one, the files are two.
    let mixed = stem("sie.3RT2015-1BB41");
    assert!(mixed.starts_with("SIE/3RT2015-1BB41~"), "{mixed}");
    let names = [upper, lower, mixed, stem("Sie.3RT2015-1BB41")];
    let folded: std::collections::BTreeSet<String> = names.iter().map(|n| n.to_lowercase()).collect();
    assert_eq!(folded.len(), names.len(), "{names:?}");
}

#[test]
fn long_numbers_are_cut_and_get_the_hash() {
    let fits = format!("X.{}", "A".repeat(MAX_REST));
    assert_eq!(stem(&fits), format!("X/{}", "A".repeat(MAX_REST)));
    let long = format!("X.{}", "A".repeat(MAX_REST + 1));
    let other = format!("X.{}B", "A".repeat(MAX_REST));
    let name = stem(&long);
    assert_eq!(name, format!("X/{}~{}", "A".repeat(MAX_REST - 9), hash(&long)));
    assert_ne!(name, stem(&other));
    assert_eq!(name.split('/').nth(1).unwrap().len(), MAX_REST);
    // Never inside an escape.
    let whole = format!("X.{}{}", "A".repeat(MAX_REST - 12), "/".repeat(5));
    assert_eq!(stem(&whole), format!("X/{}%2F~{}", "A".repeat(MAX_REST - 12), hash(&whole)));
    let cut = format!("X.{}{}", "A".repeat(MAX_REST - 11), "/".repeat(5));
    assert_eq!(stem(&cut), format!("X/{}~{}", "A".repeat(MAX_REST - 11), hash(&cut)));
    // A long prefix is cut; the file name then has the hash.
    let prefix = format!("{}.X", "P".repeat(MAX_PREFIX + 5));
    assert_eq!(stem(&prefix), format!("{}/X~{}", "P".repeat(MAX_PREFIX), hash(&prefix)));
    // A part path is about as long as the record names of layouts before 6 (48 characters and the hash).
    assert!(stem(&format!("{}.{}", "\u{e9}".repeat(40), "/".repeat(40))).len() <= MAX_PREFIX + 1 + MAX_REST);
}
