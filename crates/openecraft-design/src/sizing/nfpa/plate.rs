//! The voltages and currents the data of a motor state. What cannot be read completely is told as such: a value
//! left out could be the one that holds.

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Number(f32),
    /// In lower case.
    Word(String),
    Sign(char),
}

use Token::{Number, Sign, Word};

/// The numbers, words and signs of a text. A comma between digits belongs to the number (`17,5`) unless it stands
/// between two of three digits (`230,460`).
fn tokens(text: &str) -> Vec<Token> {
    let chars: Vec<char> = text.chars().collect();
    let digits = |from: usize| chars[from.min(chars.len())..].iter().take_while(|c| c.is_ascii_digit()).count();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < chars.len() {
        let start = i;
        if chars[i].is_ascii_digit() {
            i += digits(i);
            let after = if matches!(chars.get(i), Some('.' | ',')) { digits(i + 1) } else { 0 };
            if after > 0 && !(chars[i] == ',' && i - start == 3 && after == 3) {
                i += 1 + after;
            }
            let number: String = chars[start..i].iter().collect();
            out.push(number.replace(',', ".").parse().map_or(Sign('?'), Number));
        } else if chars[i].is_alphabetic() {
            i += chars[i..].iter().take_while(|c| c.is_alphabetic()).count();
            out.push(Word(chars[start..i].iter().collect::<String>().to_lowercase()));
        } else if chars[i..].starts_with(&['.', '.', '.']) {
            i += 3;
            out.push(Sign('…'));
        } else {
            i += 1;
            if !chars[start].is_whitespace() {
                out.push(Sign(chars[start]));
            }
        }
    }
    out
}

fn word(t: Option<&Token>, of: &[&str]) -> bool {
    matches!(t, Some(Word(w)) if of.contains(&w.as_str()))
}

const VOLTS: [&str; 3] = ["v", "vac", "vdc"];

/// Without the tolerance (`±10 %`), the frequency (`50/60 Hz`) and the number of phases (`3 x`, `3~`, `/3/60`).
fn voltages_alone(text: &str) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::new();
    let all = tokens(text);
    for (i, t) in all.iter().enumerate() {
        match t {
            Sign('%') => {
                while let Some(Number(_) | Sign('+' | '-' | '–' | '/' | '±')) = out.last() {
                    if matches!(out.pop(), Some(Sign('+' | '±'))) {
                        break;
                    }
                }
            }
            Word(w) if w == "hz" => {
                out.pop_if(|t| matches!(t, Number(_)));
                while let [.., Number(50.0 | 60.0), Sign('/' | '-' | '–' | ',')] = out[..] {
                    out.truncate(out.len() - 2);
                }
            }
            Number(n) if [1.0, 2.0, 3.0].contains(n) && !word(all.get(i + 1), &VOLTS) => {}
            // `460/3/60`
            Number(50.0 | 60.0) if matches!(all[..i], [.., Number(1.0 | 3.0), Sign('/')]) && !word(all.get(i + 1), &VOLTS) => {}
            t => out.push(t.clone()),
        }
    }
    out
}

/// The voltages of a text, each with the highest of its range: `208-230/460 V`, `230 V / 460 V`. `None`: there is more
/// in it than can be read.
pub(super) fn volts(text: &str) -> Option<Vec<(f32, f32)>> {
    const KNOWN: [&str; 18] = ["ac", "dc", "x", "ph", "phase", "phases", "n", "pe", "y", "yy", "d", "dd", "δ", "δδ", "delta", "wye", "star", "or"];
    let tokens = voltages_alone(text);
    let units = tokens.iter().any(|t| word(Some(t), &VOLTS));
    let mut out: Vec<(f32, f32)> = Vec::new();
    // Those with a unit behind them; the end of a range follows.
    let (mut stated, mut range) = (0, false);
    for t in &tokens {
        match t {
            Number(u) if *u <= 0.0 => return None,
            Number(u) if range => {
                let last = out.last_mut()?;
                *last = (last.0.min(*u), last.1.max(*u));
                stated = stated.min(out.len() - 1);
            }
            Number(u) => out.push((*u, *u)),
            Word(w) if VOLTS.contains(&w.as_str()) => stated = out.len(),
            Word(w) if w == "to" || w == "and" || KNOWN.contains(&w.as_str()) => {}
            Sign('/' | ',' | ';' | '(' | ')' | '-' | '–' | '~' | '|' | '…' | '.') => {}
            _ => return None,
        }
        range = matches!(t, Sign('-' | '–' | '…')) || word(Some(t), &["to"]);
        range &= !out.is_empty();
    }
    (stated == out.len() || !units).then_some(out)
}

/// How many currents a text states.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Currents {
    /// One, or none that can be read.
    One,
    /// In their order.
    Several(Vec<f32>),
    /// More than one number that may be the current: a range, one for a voltage (`28 A (230 V), 14 A`).
    Unclear,
}

pub(super) fn currents(text: &str) -> Currents {
    /// Before a number that is no value: `AC-3`, `S1`, `IP 55`, `SF 1.15`.
    const CODES: [&str; 8] = ["ac", "dc", "s", "ie", "ip", "cl", "class", "sf"];
    const OTHER: [&str; 9] = ["hz", "kw", "w", "hp", "c", "f", "rpm", "min", "ph"];
    let all = tokens(text);
    // The unit of a number, over the others in a row with it: `28/14 A`.
    let joins = |t: &Token| matches!(t, Number(_) | Sign('/' | ',' | ';' | '-' | '–' | '…' | '+' | '±' | '°')) || word(Some(t), &["to", "or", "and"]);
    let unit = |i: usize| all[i + 1..].iter().find(|t| !joins(t));
    let is_code = |i: usize| word(all[..i].last(), &CODES) || matches!(&all[..i], [.., Word(w), Sign('-')] if CODES.contains(&w.as_str()));
    let (mut found, mut clear): (Vec<f32>, bool) = (Vec::new(), true);
    for (i, t) in all.iter().enumerate() {
        match t {
            Number(_) if is_code(i) => clear = false,
            Number(n) => match unit(i) {
                Some(Word(w)) if w == "a" => found.push(*n),
                Some(Word(w)) if OTHER.contains(&w.as_str()) => clear = false,
                Some(Sign('%')) => clear = false,
                // Another unit (V, mA) or none: what it is for is not known.
                _ => {
                    found.push(f32::NAN);
                    clear = false;
                }
            },
            Word(w) if w == "a" || w == "or" || w == "and" => {}
            Sign('/' | ',' | ';' | '(' | ')') => {}
            _ => clear = false,
        }
    }
    let first = found.iter().copied().find(|i| !i.is_nan());
    match first {
        Some(first) if found.iter().any(|i| *i != first) => if clear { Currents::Several(found) } else { Currents::Unclear },
        _ => Currents::One,
    }
}

#[cfg(test)]
mod tests;
