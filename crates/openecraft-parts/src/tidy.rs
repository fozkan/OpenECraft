//! Imported part data written one way, so that the filters of the search find each value
//! once: manufacturers by their name (`SIE` → `Siemens`), as the catalogs have it, electrical
//! values with their unit (`24V`, `24` → `24 V`), the quantity unit of single pieces, lines
//! ended by `\n` alone. Applied to the parts of EPLAN parts files when they are read; a value it cannot read
//! with certainty stays as it is.

use crate::manufacturers::{Manufacturers, BUILT_IN};
use crate::Part;

/// EPLAN manufacturer codes and the names of the manufacturers. The name is what parts
/// carry; EPLAN files (`P_ARTICLE_MANUFACTURER`) and part numbers have the code.
pub const MANUFACTURERS: &[(&str, &str)] = &[
    ("A-B", "Allen-Bradley"),
    ("ABB", "ABB"),
    ("AVE", "AVENTICS"),
    ("BAL", "Balluff"),
    ("BEL", "Belden"),
    ("BEN", "Bender"),
    ("CDF", "Cardiff Cable"),
    ("CG", "Carlo Gavazzi"),
    ("CHT", "Chint"),
    ("DAN", "Danfoss"),
    ("DOLD", "E. Dold & Söhne"),
    ("EKF", "EKF Elektrotechnica"),
    ("FBK", "Faber Kabel"),
    ("FES", "Festo"),
    ("FIN", "Finder"),
    ("GCC", "General Cable"),
    ("GE", "General Electric"),
    ("HELU", "Helukabel"),
    ("ISK", "Iskra"),
    ("JAN", "Janitza"),
    ("JFC", "Jinfeng Cable"),
    ("KLM", "Klemsan"),
    ("LAPP", "Lapp Kabel"),
    ("LOV", "Lovato Electric"),
    ("LSIS", "LS Industrial Systems"),
    ("MIT", "Mitsubishi Electric"),
    ("MOE", "Eaton (Moeller)"),
    ("MOL", "Molex"),
    ("NEX", "Nexans"),
    ("OEZ", "OEZ"),
    ("OMR", "Omron"),
    ("P+F", "Pepperl+Fuchs"),
    ("PILZ", "Pilz"),
    ("PXC", "Phoenix Contact"),
    ("RIT", "Rittal"),
    ("RXT", "Roxtec"),
    ("SAN", "Sassin"),
    ("SBA", "SBA-TrafoTech"),
    ("SCHM", "Schmersal"),
    ("SCHR", "Schrack Technik"),
    ("SE", "Schneider Electric"),
    ("SEW", "SEW-Eurodrive"),
    ("SICK", "SICK"),
    ("SIE", "Siemens"),
    ("SIG", "Sigmatek"),
    ("SIN", "Sinomags"),
    ("SKF", "SKF"),
    ("SMC", "SMC Corporation"),
    ("SNK", "Schunk"),
    ("STA", "R. Stahl"),
    ("TE", "TE Connectivity"),
    ("VAC", "Vacon"),
    ("VEGA", "VEGA"),
    ("VSY", "Vishay ESTA"),
    ("WAGO", "WAGO"),
    ("WEI", "Weidmüller"),
    ("WIE", "Wieland Electric"),
    ("ZIE", "Ziehl industrie-elektronik"),
];

/// Other spellings of a manufacturer that parts carry instead of its code or name.
pub(crate) const ALIASES: &[(&str, &str)] = &[
    ("Schneider", "SE"),
    ("Weidmueller", "WEI"),
    ("Moeller", "MOE"),
    ("Eaton", "MOE"),
    ("Pepperl Fuchs", "P+F"),
    ("Dold", "DOLD"),
    ("Stahl", "STA"),
    ("Lapp", "LAPP"),
    ("Iskra MIS", "ISK"),
    ("Janitza electronics", "JAN"),
];

/// A name compared without case, spaces and signs: `Phoenix Contact` = `PHOENIX-CONTACT`.
pub(crate) fn key(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric() || *c == '+').flat_map(char::to_lowercase).collect()
}

/// The name of the manufacturer of an EPLAN code (`SIE` → `Siemens`) in the built-in table.
/// These functions know that table only; [`crate::Manufacturers`] has the user's changes too.
pub fn manufacturer_name(code: &str) -> Option<&'static str> {
    BUILT_IN.name(code)
}

/// The EPLAN code of a manufacturer given by its code, its name or another spelling
/// (`Siemens`, `Phoenix Contact`, `Weidmüller`); `None` for one the table does not know.
pub fn manufacturer_code(text: &str) -> Option<&'static str> {
    BUILT_IN.code(text)
}

/// The name of a manufacturer given by its code, its name or another spelling; `None` for
/// one the table does not know.
pub fn known_manufacturer(text: &str) -> Option<&'static str> {
    BUILT_IN.known(text)
}

/// The manufacturer as filters show and compare it: the name of an EPLAN code (parts stored
/// with one stay as they are), any other text as it is.
pub fn shown_manufacturer(text: &str) -> &str {
    BUILT_IN.shown(text)
}

/// The other way a manufacturer is written: the name of a code, the code of a name.
pub fn other_manufacturer(text: &str) -> Option<&'static str> {
    BUILT_IN.other(text)
}

/// Kind of current written after an electrical value.
const KINDS: [&str; 4] = ["AC/DC", "AC", "DC", "UC"];

/// An electrical value written one way: number(s) with a point, a space, the unit with its
/// prefix, then the kind of current (`DC 24V` → `24 V DC`, `0,6kV` → `0.6 kV`,
/// `230-480` → `230–480 V`, `24/48 V` stays). A bare number gets `unit`; `0` says nothing
/// and becomes empty. A text that is more than such a value stays as it is (trimmed).
pub fn electrical_value(text: &str, unit: char) -> String {
    let t = text.trim();
    if t == "0" {
        return String::new();
    }
    parse_value(t, unit).unwrap_or_else(|| t.to_string())
}

fn parse_value(text: &str, unit: char) -> Option<String> {
    let mut rest = text;
    let mut kind = None;
    let take_kind = |rest: &mut &str| {
        let found = KINDS.iter().find(|k| rest.len() >= k.len() && rest.is_char_boundary(k.len()) && rest[..k.len()].eq_ignore_ascii_case(k))?;
        *rest = rest[found.len()..].trim_start();
        Some(*found)
    };
    if let Some(k) = take_kind(&mut rest) {
        kind = Some(k);
    }
    let mut numbers: Vec<String> = Vec::new();
    let mut separators: Vec<&str> = Vec::new();
    loop {
        // A point or comma belongs to the number only before a digit (`0...250`).
        let b = rest.as_bytes();
        let end = (0..b.len()).find(|&i| !(b[i].is_ascii_digit() || (matches!(b[i], b'.' | b',') && b.get(i + 1).is_some_and(u8::is_ascii_digit)))).unwrap_or(b.len());
        let number = number(&rest[..end])?;
        numbers.push(number);
        rest = rest[end..].trim_start();
        let separator = ["...", "…", "-", "–", "/"].into_iter().find(|s| rest.starts_with(s));
        match separator {
            Some(s) if rest[s.len()..].trim_start().starts_with(|c: char| c.is_ascii_digit()) => {
                separators.push(if s == "/" { "/" } else { "–" });
                rest = rest[s.len()..].trim_start();
            }
            _ => break,
        }
    }
    let prefix = rest.chars().next().filter(|c| matches!(c, 'm' | 'k' | 'M' | 'µ' | 'u')).filter(|_| rest.chars().nth(1) == Some(unit));
    if let Some(p) = prefix {
        rest = &rest[p.len_utf8()..];
    }
    let has_unit = rest.starts_with(unit);
    if has_unit {
        rest = rest[unit.len_utf8()..].trim_start();
    } else if prefix.is_some() {
        return None;
    }
    if let Some(k) = take_kind(&mut rest) {
        if kind.is_some() {
            return None;
        }
        kind = Some(k);
    }
    if !rest.is_empty() {
        return None;
    }
    let mut out = numbers[0].clone();
    for (s, n) in separators.iter().zip(&numbers[1..]) {
        out.push_str(s);
        out.push_str(n);
    }
    out.push(' ');
    if let Some(p) = prefix {
        out.push(if p == 'u' { 'µ' } else { p });
    }
    out.push(unit);
    if let Some(k) = kind {
        out.push(' ');
        out.push_str(k);
    }
    Some(out)
}

/// A number with a decimal point: a comma before one or two digits is a decimal comma
/// (`0,6`); one before three (`1,000`) could be a thousands separator and is refused.
fn number(text: &str) -> Option<String> {
    if text.is_empty() || !text.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let mut marks = text.match_indices([',', '.']);
    let out = match (marks.next(), marks.next()) {
        (None, _) => text.to_string(),
        (Some((i, m)), None) => {
            let decimals = &text[i + 1..];
            if decimals.is_empty() || (m == "," && decimals.len() > 2) {
                return None;
            }
            format!("{}.{decimals}", &text[..i])
        }
        _ => return None,
    };
    Some(out)
}

/// Names of single pieces as quantity unit, written as `Piece`.
const PIECES: [&str; 8] = ["piece", "pieces", "pc", "pcs", "stück", "stk", "st", "pce"];

/// The quantity unit written one way: single pieces as `Piece`, others as they are.
pub fn quantity_unit(text: &str) -> String {
    let t = text.trim();
    if PIECES.contains(&t.trim_end_matches('.').to_lowercase().as_str()) {
        "Piece".into()
    } else {
        t.to_string()
    }
}

/// Writes the imported data of a part one way (module documentation).
pub fn part(p: &mut Part, makers: &Manufacturers) {
    makers.enter(p);
    p.voltage = electrical_value(&p.voltage, 'V');
    p.current = electrical_value(&p.current, 'A');
    p.power = electrical_value(&p.power, 'W');
    p.quantity_unit = quantity_unit(&p.quantity_unit);
    for text in [&mut p.description, &mut p.note, &mut p.certificates, &mut p.tech_data] {
        if text.contains('\r') {
            *text = text.replace("\r\n", "\n").replace('\r', "\n");
        }
    }
}

#[cfg(test)]
mod tests;
