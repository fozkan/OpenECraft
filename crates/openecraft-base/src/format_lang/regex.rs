//! Regular expressions: `regex_match`, `regex_find`, `regex_find_all`, `regex_replace`,
//! `regex_split` and `regex_captures` (decision 10 of plan 2-7), on `fancy-regex`.
//!
//! A pattern without backreferences and look-arounds is run by the linear time engine of
//! `regex-automata`, so no input makes it slow. One with them backtracks: its backtrack
//! limit is the steps the evaluation has left (times [`BACKTRACKS_PER_STEP`], rounded down
//! to a power of two so that the compiled patterns can be kept), and a pattern that
//! exceeds it gives the error value of a format over its budget, on every computer the
//! same. A call pays before it runs for the sizes of its text and its pattern, and a step
//! more for every match it takes.
//!
//! Patterns are compiled once: a literal pattern is checked when the format is parsed
//! ([`check_literals`], a bad one is an error of the format) and kept, a computed one goes
//! through the same small cache, keyed by pattern, flags and limit. Flags are letters:
//! `i` (ignore case), `m` (`^` and `$` at every line), `s` (`.` matches a line break) and
//! `x` (blanks and `#` comments in the pattern). A blank text or a blank pattern gives a
//! blank value. The functions are listed here for their arity and cost; the evaluators call
//! [`call`], which has what they cannot give a plain function: the steps left.

use super::eval::{weight_of, Eval, Fail, Res, MAX_SIZE, WEIGHT_PER_STEP};
use super::functions::{function, too_long, Function};
use super::parse::{children, Expr, Kind};
use super::value::Value;
use super::FormatError;
use fancy_regex::{Error, Regex, RegexBuilder, RuntimeError};
use openecraft_i18n::tr_fmt;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

pub(super) const FUNCTIONS: &[Function] = &[
    function("regex_match", 2, Some(3), cost, never),
    function("regex_find", 2, Some(3), cost, never),
    function("regex_find_all", 2, Some(3), cost, never),
    function("regex_replace", 3, Some(4), cost, never),
    function("regex_split", 2, Some(3), cost, never),
    function("regex_captures", 2, Some(3), cost, never),
];

/// How many backtracks of a pattern one step of the budget pays for.
const BACKTRACKS_PER_STEP: usize = 64;

/// The smallest first backtrack limit of a call.
const MIN_LIMIT: usize = 1 << 10;

/// The longest pattern, in bytes.
pub const MAX_PATTERN: usize = 1_000;

/// The size a compiled pattern may take (bytes, also of its lazy DFA).
const COMPILED_SIZE: usize = 1 << 20;

/// The compiled patterns kept; the cache is emptied when it is full.
const CACHE_SIZE: usize = 64;

/// The steps a call pays for its sizes: the text, the pattern and, for a pattern that
/// backtracks, the two together. Without values, what does not depend on them.
fn cost(values: &[Value]) -> u64 {
    match values {
        [text, pattern, ..] => {
            let (t, p) = (weight_of(text), weight_of(pattern));
            2 + (t / WEIGHT_PER_STEP + p / 8 + t.saturating_mul(p) / (WEIGHT_PER_STEP * 100)) as u64
        }
        _ => 2,
    }
}

/// The code of the table: never run, the evaluators call [`call`] for these names.
pub(super) fn never(_: &[Value]) -> Result<Value, String> {
    Err(tr_fmt!("This function runs only inside the evaluator"))
}

/// Whether this is a function [`call`] runs.
pub(super) fn is_regex(name: &str) -> bool {
    FUNCTIONS.iter().any(|f| f.name == name)
}

// ------------------------------------------------------------------------ the cache

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    pattern: String,
    flags: String,
    limit: usize,
}

thread_local! {
    static CACHE: RefCell<HashMap<Key, Arc<Regex>>> = RefCell::new(HashMap::new());
}

/// The compiled pattern, from the cache or newly compiled; or why it is not one.
fn compiled(pattern: &str, flags: &str, limit: usize) -> Result<Arc<Regex>, String> {
    let key = Key { pattern: pattern.to_string(), flags: flags.to_string(), limit };
    if let Some(found) = CACHE.with(|c| c.borrow().get(&key).cloned()) {
        return Ok(found);
    }
    if pattern.len() > MAX_PATTERN {
        return Err(tr_fmt!("The regular expression is longer than {} characters", MAX_PATTERN));
    }
    let mut builder = RegexBuilder::new(pattern);
    for flag in flags.chars() {
        match flag {
            'i' => builder.case_insensitive(true),
            'm' => builder.multi_line(true),
            's' => builder.dot_matches_new_line(true),
            'x' => builder.ignore_whitespace(true),
            c if c.is_whitespace() => &mut builder,
            c => return Err(tr_fmt!("Unknown flag {} of a regular expression (use i, m, s or x)", c)),
        };
    }
    builder.backtrack_limit(limit).delegate_size_limit(COMPILED_SIZE).delegate_dfa_size_limit(COMPILED_SIZE).max_prog_size(COMPILED_SIZE);
    let regex = Arc::new(builder.build().map_err(|e| tr_fmt!("Invalid regular expression {}: {}", pattern, e))?);
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() >= CACHE_SIZE {
            c.clear();
        }
        c.insert(key, regex.clone());
    });
    Ok(regex)
}

/// The number of patterns the cache holds (for tests).
#[cfg(test)]
pub(super) fn cached() -> usize {
    CACHE.with(|c| c.borrow().len())
}

/// The backtrack limit of a property's value pattern: fixed, so a value is refused or
/// taken alike on every computer.
const VALUE_LIMIT: usize = 1 << 16;

/// Whether `text` matches all of `pattern`, the pattern of a property's values (roadmap
/// 2.36): compiled once through the cache. An error for a pattern that is no regular
/// expression and for a value that needs more backtracks than [`VALUE_LIMIT`].
pub fn matches_whole(pattern: &str, text: &str) -> Result<bool, String> {
    // A comment of the flag x would run past the end of the pattern into the anchors around it.
    if pattern.match_indices("(?").any(|(i, _)| pattern[i + 2..].chars().take_while(|c| c.is_ascii_alphabetic() || *c == '-').take_while(|c| *c != '-').any(|c| c == 'x')) {
        return Err(tr_fmt!("The pattern of a property cannot use the flag x: {}", pattern));
    }
    // The pattern alone first, so that an error names it as written.
    compiled(pattern, "", VALUE_LIMIT)?;
    let re = compiled(&format!(r"\A(?:{pattern})\z"), "", VALUE_LIMIT)?;
    re.is_match(text).map_err(|e| tr_fmt!("The regular expression failed: {}", e))
}

/// A pattern to search texts for, compiled once: the find of a project. Matching is given the
/// same fixed backtrack limit as the values of properties.
pub struct Search(Arc<Regex>);

impl Search {
    /// `pattern` with the flags `flags` (`i`: ignore case); why it is no regular expression otherwise.
    pub fn new(pattern: &str, flags: &str) -> Result<Search, String> {
        compiled(pattern, flags, VALUE_LIMIT).map(Search)
    }

    /// Byte ranges of the matches in `text` that are not empty.
    pub fn ranges(&self, text: &str) -> Result<Vec<(usize, usize)>, String> {
        let found: Result<Vec<_>, _> = self.0.find_iter(text).map(|m| m.map(|m| (m.start(), m.end()))).collect();
        Ok(found.map_err(|e| tr_fmt!("The regular expression failed: {}", e))?.into_iter().filter(|(a, b)| a < b).collect())
    }

    /// Byte range of each match that is not empty with what `with` gives for it: `$1` or `${name}` is a group, `$$` a dollar.
    pub fn expand(&self, text: &str, with: &str) -> Result<Vec<(usize, usize, String)>, String> {
        let mut out = Vec::new();
        for found in self.0.captures_iter(text) {
            let found = found.map_err(|e| tr_fmt!("The regular expression failed: {}", e))?;
            let Some(all) = found.get(0).filter(|m| m.start() < m.end()) else { continue };
            let mut new = String::new();
            found.expand(with, &mut new);
            out.push((all.start(), all.end(), new));
        }
        Ok(out)
    }
}

/// `text` as a pattern that matches it literally.
pub fn escape(text: &str) -> String {
    fancy_regex::escape(text).into_owned()
}

// -------------------------------------------------------------- literals at parse time

/// The first literal pattern of a format that is no regular expression, as an error of the
/// format at the place of the pattern. The pattern is compiled into the cache, so a run of
/// the format finds it there. Only patterns written as text are looked at; so are the flags
/// (a flag that is no text leaves the pattern unchecked, it might need it).
pub(super) fn check_literals(root: &Expr) -> Result<(), FormatError> {
    let mut stack = vec![root];
    let mut kids = Vec::new();
    while let Some(e) = stack.pop() {
        if let Kind::Call(name, args) = &e.kind {
            if is_regex(name) && args.iter().all(|a| a.name.is_none()) {
                if let (Some(pattern), flags) = (args.get(1), args.get(if name == "regex_replace" { 3 } else { 2 })) {
                    let flags = match flags.map(|f| &f.value.kind) {
                        None => Some(""),
                        Some(Kind::Text(t)) => Some(t.as_str()),
                        Some(_) => None,
                    };
                    if let (Kind::Text(p), Some(flags)) = (&pattern.value.kind, flags) {
                        if !p.is_empty() {
                            compiled(p, flags, MIN_LIMIT).map_err(|m| FormatError::new(pattern.value.span, m))?;
                        }
                    }
                }
            }
        }
        kids.clear();
        children(e, &mut kids);
        stack.extend(kids.iter().copied());
    }
    Ok(())
}

// ------------------------------------------------------------------------- the calls

fn runtime(e: Error) -> Fail {
    match e {
        Error::RuntimeError(RuntimeError::BacktrackLimitExceeded | RuntimeError::StackOverflow) => Fail::Budget,
        other => Fail::Error(tr_fmt!("The regular expression failed: {}", other)),
    }
}

/// Runs a function of this module with its evaluated values; `None` when the name is none of them.
pub(super) fn call(ev: &mut Eval, name: &str, a: &[Value]) -> Option<Res> {
    is_regex(name).then(|| run(ev, name, a))
}

/// The first backtrack limit of a call: [`BACKTRACKS_PER_STEP`] times what it paid up front,
/// a power of two (so that the compiled patterns can be kept), at least [`MIN_LIMIT`].
fn start_limit(paid: u64) -> usize {
    let n = usize::try_from(paid).unwrap_or(usize::MAX).saturating_mul(BACKTRACKS_PER_STEP).max(MIN_LIMIT);
    n.checked_next_power_of_two().unwrap_or(1 << (usize::BITS - 1))
}

/// Runs `f` on the pattern with a small backtrack limit; when a match attempt exceeds it, the
/// allowance is paid for (limit / [`BACKTRACKS_PER_STEP`] steps), doubled and `f` runs again.
/// The steps charged are so at least the backtracks done divided by twice that rate, on every
/// computer the same, and a pattern that needs more than the steps left gives the budget error.
fn attempt<T>(ev: &mut Eval, pattern: &str, flags: &str, paid: u64, f: impl Fn(&Regex) -> Result<T, Error>) -> Result<T, Fail> {
    let mut limit = start_limit(paid);
    loop {
        let re = compiled(pattern, flags, limit)?;
        match f(&re) {
            Ok(v) => return Ok(v),
            Err(Error::RuntimeError(RuntimeError::BacktrackLimitExceeded)) => {
                ev.charge_steps((limit / BACKTRACKS_PER_STEP).max(1) as u64)?;
                limit = limit.checked_mul(2).ok_or(Fail::Budget)?;
            }
            Err(e) => return Err(runtime(e)),
        }
    }
}

fn run(ev: &mut Eval, name: &str, a: &[Value]) -> Res {
    if a[0].is_empty() || a[1].is_empty() {
        return Ok(Value::Empty);
    }
    let replacing = name == "regex_replace";
    let flags = a.get(if replacing { 3 } else { 2 }).map(Value::text).unwrap_or_default();
    let pattern = a[1].text();
    let owned = a[0].text();
    let text: &str = &owned;
    let paid = cost(&a[..2]);
    let go = |ev: &mut Eval, f: &dyn Fn(&Regex) -> Result<Value, Error>| attempt(ev, &pattern, &flags, paid, f);
    match name {
        "regex_match" => go(ev, &|re| re.is_match(text).map(Value::Bool)),
        "regex_find" => go(ev, &|re| Ok(re.find(text)?.map_or(Value::Empty, |m| Value::Text(m.as_str().to_string())))),
        "regex_find_all" => {
            let found = go(ev, &|re| re.find_iter(text).map(|m| m.map(|m| Value::Text(m.as_str().to_string()))).collect::<Result<Vec<_>, _>>().map(Value::List))?;
            charge_matches(ev, found)
        }
        "regex_split" => {
            let found = go(ev, &|re| re.split(text).map(|p| p.map(|p| Value::Text(p.to_string()))).collect::<Result<Vec<_>, _>>().map(Value::List))?;
            charge_matches(ev, found)
        }
        "regex_captures" => go(ev, &|re| {
            Ok(match re.captures(text)? {
                Some(c) => Value::List((0..c.len()).map(|i| c.get(i).map_or(Value::Empty, |m| Value::Text(m.as_str().to_string()))).collect()),
                None => Value::Empty,
            })
        }),
        _ => {
            let replacement = a[2].text();
            let done = go(ev, &|re| {
                let (mut out, mut last, mut n) = (String::new(), 0, 0);
                for c in re.captures_iter(text) {
                    let c = c?;
                    let Some(whole) = c.get(0) else { continue };
                    n += 1;
                    out.push_str(&text[last..whole.start()]);
                    c.expand(&replacement, &mut out);
                    last = whole.end();
                    if out.len() > MAX_SIZE {
                        break;
                    }
                }
                out.push_str(&text[last..]);
                Ok(Value::List(vec![Value::Text(out), Value::Num(n as f64)]))
            })?;
            let Value::List(parts) = done else { return Ok(Value::Empty) };
            if let Some(Value::Num(n)) = parts.get(1) {
                ev.charge_steps(*n as u64)?;
            }
            let out = parts[0].text();
            if out.len() > MAX_SIZE {
                return Err(Fail::Error(too_long()));
            }
            Ok(Value::Text(out))
        }
    }
}

/// A step more for every match of a list of them.
fn charge_matches(ev: &mut Eval, found: Value) -> Res {
    if let Value::List(items) = &found {
        ev.charge_steps(items.len() as u64)?;
    }
    Ok(found)
}

#[cfg(test)]
mod tests;
