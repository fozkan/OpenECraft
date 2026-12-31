//! The characters an export target accepts in its names (roadmap 4.16). An exporter
//! declares a [`Charset`] for the names it writes (PLC tags, block names), maps every
//! name through a [`Names`] and lists what it had to change, so that nothing is
//! changed silently: a space becomes `_`, `ä` becomes `ae`, a name too long is cut and
//! two names that end up alike are told apart by a number.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// What a target accepts in a name. Letters and digits are always accepted, only ASCII
/// ones unless `unicode`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Charset {
    /// Characters accepted besides letters and digits.
    #[serde(default)]
    pub extra: String,
    /// What a character the target does not accept becomes; one of `extra`.
    #[serde(default = "underscore")]
    pub replacement: char,
    /// Letters of any script are accepted, not only ASCII ones.
    #[serde(default)]
    pub unicode: bool,
    /// The most characters a name may have.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_len: Option<usize>,
    /// A name must not start with a digit: it gets the replacement in front.
    #[serde(default)]
    pub no_leading_digit: bool,
    /// No two replacements in a row and none at the start or the end (IEC 61131-3
    /// identifiers).
    #[serde(default)]
    pub collapse: bool,
}

fn underscore() -> char {
    '_'
}

/// A name the export had to change.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Changed {
    /// The name in the project.
    pub from: String,
    /// The name in the exported file.
    pub to: String,
}

impl Charset {
    /// Identifiers of IEC 61131-3 (PLC variables): ASCII letters, digits and single
    /// underscores, not starting with a digit.
    pub fn iec_identifier() -> Charset {
        Charset { extra: "_".into(), replacement: '_', unicode: false, max_len: None, no_leading_digit: true, collapse: true }
    }

    /// The same with at most `n` characters.
    pub fn with_max_len(mut self, n: usize) -> Charset {
        self.max_len = Some(n);
        self
    }

    /// Whether the target takes the character as it is.
    pub fn accepts(&self, c: char) -> bool {
        (if self.unicode { c.is_alphanumeric() } else { c.is_ascii_alphanumeric() }) || self.extra.contains(c)
    }

    /// Whether the target takes the name as it is.
    pub fn accepts_name(&self, name: &str) -> bool {
        self.map(name) == name
    }

    /// The name in the characters of the target: a letter with a mark is written
    /// without it (`ä` as `ae`, `ß` as `ss`, `é` as `e`), any other character the target
    /// does not take becomes the replacement, then the length is cut. The result may
    /// be empty for a name of only replaced characters.
    pub fn map(&self, name: &str) -> String {
        let mut s = String::with_capacity(name.len());
        for c in name.trim().chars() {
            if self.accepts(c) {
                s.push(c);
            } else if let Some(t) = plain_letters(c).filter(|t| t.chars().all(|c| self.accepts(c))) {
                s.push_str(t);
            } else {
                s.push(self.replacement);
            }
        }
        if self.collapse {
            let r = self.replacement;
            let mut collapsed = String::with_capacity(s.len());
            for c in s.chars() {
                if !(c == r && collapsed.ends_with(r)) {
                    collapsed.push(c);
                }
            }
            s = collapsed.trim_matches(r).to_string();
        }
        if self.no_leading_digit && s.starts_with(|c: char| c.is_ascii_digit()) {
            s.insert(0, self.replacement);
        }
        self.cut(&s, 0)
    }

    /// The first characters of `s` that leave room for `room` more.
    fn cut(&self, s: &str, room: usize) -> String {
        match self.max_len {
            Some(n) => {
                let t: String = s.chars().take(n.saturating_sub(room)).collect();
                if self.collapse { t.trim_end_matches(self.replacement).to_string() } else { t }
            }
            None => s.to_string(),
        }
    }
}

/// A letter with a mark written with plain letters.
fn plain_letters(c: char) -> Option<&'static str> {
    Some(match c {
        'ä' => "ae",
        'ö' => "oe",
        'ü' => "ue",
        'Ä' => "Ae",
        'Ö' => "Oe",
        'Ü' => "Ue",
        'ß' => "ss",
        'à' | 'á' | 'â' | 'ã' | 'å' => "a",
        'À' | 'Á' | 'Â' | 'Ã' | 'Å' => "A",
        'ç' => "c",
        'Ç' => "C",
        'è' | 'é' | 'ê' | 'ë' => "e",
        'È' | 'É' | 'Ê' | 'Ë' => "E",
        'ì' | 'í' | 'î' | 'ï' => "i",
        'Ì' | 'Í' | 'Î' | 'Ï' => "I",
        'ñ' => "n",
        'Ñ' => "N",
        'ò' | 'ó' | 'ô' | 'õ' | 'ø' => "o",
        'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ø' => "O",
        'ù' | 'ú' | 'û' => "u",
        'Ù' | 'Ú' | 'Û' => "U",
        'ý' | 'ÿ' => "y",
        'Ý' => "Y",
        'æ' => "ae",
        'Æ' => "Ae",
        'œ' => "oe",
        'Œ' => "Oe",
        _ => return None,
    })
}

/// The names of one export: each mapped into the [`Charset`] and unique, with the list of
/// those the target did not take as they were.
#[derive(Clone, Debug)]
pub struct Names {
    charset: Charset,
    used: HashSet<String>,
    changed: Vec<Changed>,
}

impl Names {
    pub fn new(charset: Charset) -> Names {
        Names { charset, used: HashSet::new(), changed: Vec::new() }
    }

    /// The name for `name` in the file: mapped, `fallback` if nothing of it is left, and
    /// with `_2`, `_3` … if an earlier name of the export is the same. `kept` says
    /// whether the user is to know of a change: a name typed by the user is, one
    /// generated by the export (from a function text) is not.
    pub fn name(&mut self, name: &str, fallback: &str, kept: bool) -> String {
        let mut base = self.charset.map(name);
        if base.is_empty() {
            base = self.charset.map(fallback);
        }
        if base.is_empty() {
            base = self.charset.replacement.to_string();
        }
        let r = self.charset.replacement;
        let mut out = base.clone();
        let mut i = 2;
        while self.used.contains(&out) {
            let suffix = format!("{r}{i}");
            out = format!("{}{suffix}", self.charset.cut(&base, suffix.chars().count()));
            i += 1;
        }
        self.used.insert(out.clone());
        if kept && out != name {
            self.changed.push(Changed { from: name.to_string(), to: out.clone() });
        }
        out
    }

    /// The names changed so far, in the order of the export.
    pub fn changed(&self) -> &[Changed] {
        &self.changed
    }

    pub fn into_changed(self) -> Vec<Changed> {
        self.changed
    }
}

/// Windows-1252 characters of the bytes 0x80 to 0x9F.
const WINDOWS_1252_HIGH: [u16; 32] = [
    0x20AC, 0x81, 0x201A, 0x192, 0x201E, 0x2026, 0x2020, 0x2021, 0x2C6, 0x2030, 0x160, 0x2039, 0x152, 0x8D, 0x17D, 0x8F, 0x90, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022,
    0x2013, 0x2014, 0x2DC, 0x2122, 0x161, 0x203A, 0x153, 0x9D, 0x17E, 0x178,
];

/// Text of an XML file: UTF-16 with byte order mark, UTF-8, otherwise Windows-1252 (as
/// some manufacturers write their parts).
pub fn xml_text(data: &[u8]) -> String {
    match data {
        [0xFF, 0xFE, rest @ ..] => String::from_utf16_lossy(&rest.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>()),
        [0xFE, 0xFF, rest @ ..] => String::from_utf16_lossy(&rest.as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes(*c)).collect::<Vec<_>>()),
        _ => match std::str::from_utf8(data) {
            Ok(text) => text.to_owned(),
            Err(_) => windows_1252(data),
        },
    }
}

/// Text of bytes in Windows-1252 (Latin-1 with its additions), the code page of older
/// Windows programs.
pub fn windows_1252(bytes: &[u8]) -> String {
    let high = |b: u8| char::from_u32(WINDOWS_1252_HIGH[(b - 0x80) as usize] as u32).unwrap_or('?');
    bytes.iter().map(|&b| if (0x80..0xA0).contains(&b) { high(b) } else { b as char }).collect()
}

#[cfg(test)]
mod tests;
