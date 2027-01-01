//! The names of the CNC programs, as the machine of each wants them ([`Machine::program_name`]): a control may take
//! short names or numbers only. Two programs of a project never get the same name.

use super::machines::{self, Machine};
use crate::model::manufacturing::REWORK_SUFFIX;
use crate::model::Project;
use crate::panel::Sheet;
use crate::production::{sheets, SheetExt};
use openecraft_i18n::{tr, tr_fmt};

/// The format of a machine without one of its own: `CAB1_plate`.
const DEFAULT: &str = "{enclosure}_{sheet}";
/// What a format may hold. A number takes a width: `{number:4}` is `0001`.
const PLACEHOLDERS: [&str; 6] = ["project", "revision", "enclosure", "sheet", "enclosure_number", "number"];
const WIDEST: usize = 8;
/// Characters of a format and of the name it gives: the name of a project can be longer than that of a file.
const LONGEST: usize = 100;
/// Characters of the end that the name of a second program gets.
const LONGEST_SUFFIX: usize = 20;

enum Piece<'a> {
    Text(&'a str),
    Value(&'a str, usize),
}

/// The pieces of a format.
fn parse(format: &str) -> Result<Vec<Piece<'_>>, String> {
    let list = || PLACEHOLDERS.map(|k| format!("{{{k}}}")).join(", ");
    let unknown = || tr_fmt!("{} has an unknown placeholder. Known are: {}", format, list());
    let mut v = Vec::new();
    let mut rest = format.trim();
    while let Some(i) = rest.find(['{', '}']) {
        let end = rest[i..].find('}').map(|n| i + n).filter(|n| *n > i).ok_or_else(unknown)?;
        let (key, width) = rest[i + 1..end].split_once(':').unwrap_or((&rest[i + 1..end], "0"));
        let width = width.parse::<usize>().ok().filter(|w| *w <= WIDEST && (*w == 0 || key.ends_with("number"))).ok_or_else(unknown)?;
        if !PLACEHOLDERS.contains(&key) {
            return Err(unknown());
        }
        v.extend([Piece::Text(&rest[..i]), Piece::Value(key, width)]);
        rest = &rest[end + 1..];
    }
    v.push(Piece::Text(rest));
    Ok(v)
}

/// Why the format of a machine cannot be used.
pub fn check(m: &Machine) -> Result<(), String> {
    let format = m.program_name.trim();
    if format.is_empty() {
        return Ok(());
    }
    let wrong = |e: String| format!("{}: {e}", m.name);
    if format.chars().count() > LONGEST {
        return Err(wrong(tr_fmt!("The program name is longer than {} characters", LONGEST)));
    }
    let pieces = parse(format).map_err(wrong)?;
    let has = |keys: [&str; 2]| pieces.iter().any(|p| matches!(p, Piece::Value(k, _) if keys.contains(k)));
    if pieces.iter().any(|p| matches!(p, Piece::Text(t) if t.chars().any(|c| !c.is_ascii_alphanumeric() && c != '-' && c != '_'))) {
        return Err(wrong(tr("A program name takes letters from A to Z, digits, - and _ beside its placeholders").into()));
    }
    if !has(["sheet", "number"]) || !has(["enclosure", "enclosure_number"]) {
        return Err(wrong(tr("Two programs would get the same name: it needs {enclosure} or {enclosure_number}, and {sheet} or {number}").into()));
    }
    // 1 and 11 is 11 and 1.
    let open = |p: &&Piece| matches!(p, Piece::Value(k, 0) if k.ends_with("number"));
    let filled: Vec<&Piece> = pieces.iter().filter(|p| !matches!(p, Piece::Text(""))).collect();
    if filled.windows(2).any(|w| w.iter().all(open)) {
        return Err(wrong(tr("Two numbers side by side cannot be told apart: give one a width, as in {number:3}").into()));
    }
    Ok(())
}

/// The name of a sheet in the names of the files; none: the copper bars.
fn key(prj: &Project, enc: usize, sheet: Option<Sheet>) -> String {
    sheet.map_or_else(|| "bars".into(), |s| s.key(&prj.layout.enclosures[enc]))
}

/// The name as the format of `m` gives it; `stem`: the [`super::program_stem`] of the enclosure.
fn plain(prj: &Project, enc: usize, stem: &str, sheet: Option<Sheet>, m: &Machine) -> String {
    let e = &prj.layout.enclosures[enc];
    let own = Some(m.program_name.trim()).filter(|f| !f.is_empty() && check(m).is_ok());
    // By their places, so that a hole more or less gives no other program another number.
    let value = |key: &str| match key {
        "project" => super::file_stem(&prj.info.name),
        "revision" => super::file_stem(&prj.info.revision),
        "enclosure" => stem.to_string(),
        "enclosure_number" => (prj.layout.enclosures.iter().take(enc).filter(|x| !x.is_room()).count() + 1).to_string(),
        "number" => {
            let all = sheets(e);
            // The sheets, the copper bars, then the whole of a door of several leaves.
            let place = sheet.map_or(all.len(), |s| all.iter().position(|x| *x == s).unwrap_or(all.len() + 1));
            (place + 1).to_string()
        }
        _ => self::key(prj, enc, sheet),
    };
    let pieces = parse(own.unwrap_or(DEFAULT)).unwrap_or_default();
    let text = pieces.into_iter().map(|p| match p {
        Piece::Text(t) => t.to_string(),
        Piece::Value(k, width) => format!("{:0>width$}", value(k)),
    });
    text.collect()
}

/// A name Windows keeps for a device.
fn reserved(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    let port = |p: &str| name.strip_prefix(p).is_some_and(|n| n.len() == 1 && n != "0" && n.chars().all(|c| c.is_ascii_digit()));
    ["CON", "PRN", "AUX", "NUL"].contains(&name.as_str()) || port("COM") || port("LPT")
}

/// The name, without an extension, of the program that makes a sheet of an enclosure on `m`, or its copper bars (no
/// sheet), and what is wrong with it. A name that another program of the project has too, whatever the order of the
/// two, gets a checksum of what it makes.
pub fn name(prj: &Project, enc: usize, sheet: Option<Sheet>, m: &Machine) -> (String, Option<String>) {
    let mf = &prj.layout.manufacturing;
    let e = &prj.layout.enclosures[enc];
    let name = plain(prj, enc, &super::program_stem(prj, enc), sheet, m);
    let problem = check(m).err();
    let own = !m.program_name.trim().is_empty();
    if !own && mf.machines.iter().all(|m| m.program_name.trim().is_empty()) {
        return (name, problem);
    }
    if !taken(prj, &name, Some((enc, sheet))) && !(own && (reserved(&name) || name.len() > LONGEST)) {
        return (name, problem);
    }
    let (other, text) = with_sum(&name, &format!("{} {} {}", e.name, e.id, key(prj, enc, sheet)));
    (other, problem.or(Some(text)))
}

/// Whether a program of the project beside `own` has the name, in capitals or not.
fn taken(prj: &Project, name: &str, own: Option<(usize, Option<Sheet>)>) -> bool {
    let mf = &prj.layout.manufacturing;
    let all = &prj.layout.enclosures;
    let machines = machines::all(prj);
    (0..all.len()).filter(|i| !all[*i].is_room()).any(|i| {
        let stem = super::program_stem(prj, i);
        let programs = sheets(&all[i]).into_iter().map(|s| (Some(s), mf.machine_of(s.face))).chain([(None, mf.bar_machine.as_str())]);
        programs.filter(|(s, _)| Some((i, *s)) != own).any(|(s, id)| machines.iter().find(|m| m.id == id).is_some_and(|m| plain(prj, i, &stem, s, m).eq_ignore_ascii_case(name)))
    })
}

/// The name with a checksum of `of`, and what tells of it.
fn with_sum(name: &str, of: &str) -> (String, String) {
    let other = format!("{}-{}", name.chars().take(LONGEST).collect::<String>(), &super::checksum(of)[..8]);
    let text = tr_fmt!("The program name {} is taken, reserved or too long: the program is called {}", name, other);
    (other, text)
}

/// Why a text cannot be the end of the name of a second program.
pub fn check_suffix(s: &str) -> Result<(), String> {
    let fits = (1..=LONGEST_SUFFIX).contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if fits { Ok(()) } else { Err(tr_fmt!("\"{}\" cannot be the end of a program name: it takes 1 to {} letters from A to Z, digits, - and _", s, LONGEST_SUFFIX)) }
}

/// The name of the program that cuts the holding tabs the program `first` leaves, and what is wrong with it. It gives
/// way to the names of the other programs, which stay as they are.
pub fn rework(prj: &Project, first: &str) -> (String, Option<String>) {
    let suffix = prj.layout.manufacturing.strategy.rework_suffix.as_str();
    // The file of a project can hold any text.
    let problem = check_suffix(suffix).err();
    let suffix = if problem.is_some() { REWORK_SUFFIX } else { suffix };
    let name = format!("{first}{suffix}");
    if reserved(&name) || name.len() > LONGEST || taken(prj, &name, None) {
        let (other, text) = with_sum(&name, &name);
        return (other, problem.or(Some(text)));
    }
    let number = |s: &str| s.chars().all(|c| c.is_ascii_digit());
    let no_number = (number(first) && !number(suffix)).then(|| tr_fmt!("The program name {} is no number like that of the first program: set digits as its end (rework_suffix)", name));
    (name, problem.or(no_number))
}

#[cfg(test)]
mod tests;
