//! The program format of a machine described as data ([`Machine::template`]): settings, then a section of lines for
//! every step of a program, with placeholders. What a template has no section for is named in the plan and left to
//! the hand.

use super::machines::{Machine, MachineKind, ToolExt};
use super::strategy::{OpKind, Operation, Plan};
use super::{num, post};
use crate::geom::P;
use crate::model::manufacturing::Dialect;
use openecraft_i18n::{tr, tr_fmt};

/// The ISO format of the drilling and milling centres as a template, to start from.
pub const EXAMPLE: &str = "\
# Settings, then a section for every step of a program.
extension = nc
decimals = 3

[header]
%
O0001 (OPENECRAFT {enclosure} {SHEET})
(SHEET {width} X {height} X {thickness})
G21 G90 G17 G40 G49 G80
G0 Z50

[rework]
M0 (REWORK CUTS THE TABS: BREAK OUT OR HOLD THE PIECES FIRST)

[tool]
T{tool} M6 ({tool_name})
S{speed} M3

[drill]
G81 X{x} Y{y} Z-{depth} R2 F150

[drill_next]
X{x} Y{y}

[drill_end]
G80

[tap]
G84 X{x} Y{y} Z-{depth} R4 F{tap_feed}

[tap_next]
X{x} Y{y}

[tap_end]
G80

[mill_start]
G0 X{x} Y{y}
G0 Z2
G1 Z-{depth} F{plunge}

[line]
G1 X{x} Y{y} F{feed}

[arc_cw]
G2 X{x} Y{y} I{i} J{j} F{feed}

[arc_ccw]
G3 X{x} Y{y} I{i} J{j} F{feed}

[mill_lift]
G0 Z2
G0 X{x} Y{y}
G1 Z-{depth} F{plunge}

[mill_end]
G0 Z50

[manual]
({text})

[footer]
G0 Z50
M30
%
";

/// The placeholders of every section.
pub const SHEET: &[&str] = &["enclosure", "sheet", "program", "width", "height", "thickness", "depth"];
const TOOL: &[&str] = &["tool", "tool_name", "diameter", "speed", "feed", "plunge"];
const PLACE: &[&str] = &["x", "y", "item", "seq"];

/// A template may come from a file: longer than this it is none, and its programs would fill the memory.
const LONGEST: usize = 10_000;

/// The sections with the placeholders each has beside those of the sheet.
pub const SECTIONS: &[(&str, &[&[&str]])] = &[
    ("header", &[]),
    ("rework", &[]),
    ("tool", &[TOOL]),
    ("drill", &[TOOL, PLACE]),
    ("drill_next", &[TOOL, PLACE]),
    ("drill_end", &[TOOL]),
    ("tap", &[TOOL, PLACE, &["thread", "pitch", "tap_feed"]]),
    ("tap_next", &[TOOL, PLACE, &["thread", "pitch", "tap_feed"]]),
    ("tap_end", &[TOOL]),
    ("mill_start", &[TOOL, PLACE]),
    ("line", &[TOOL, PLACE]),
    ("arc_cw", &[TOOL, PLACE, &["i", "j", "cx", "cy"]]),
    ("arc_ccw", &[TOOL, PLACE, &["i", "j", "cx", "cy"]]),
    ("mill_lift", &[TOOL, PLACE]),
    ("mill_end", &[TOOL]),
    ("punch", &[TOOL, PLACE]),
    ("punch_turned", &[TOOL, PLACE]),
    ("manual", &[PLACE, &["text"]]),
    ("footer", &[]),
];

/// A part of a line.
#[derive(Clone, Debug, PartialEq)]
enum Part {
    Text(String),
    /// A placeholder; written in capitals its value is too.
    Value(String, bool),
}

/// A template that was read.
#[derive(Clone, Debug, PartialEq)]
pub struct Template {
    pub extension: String,
    decimals: usize,
    trailing_zeros: bool,
    /// Whole numbers end with a point: `10.`.
    whole_point: bool,
    /// Coordinates carry their sign: `+10`.
    plus_sign: bool,
    crlf: bool,
    /// Step of the line numbers; 0: none.
    line_numbers: u32,
    line_prefix: String,
    sections: Vec<(&'static str, Vec<Vec<Part>>)>,
}

/// A line break or another character that a line of a program must not hold.
fn breaks(c: char) -> bool {
    c.is_control() || matches!(c, '\u{2028}' | '\u{2029}')
}

/// A text of the project in a program: what could end a comment or a line is written as `_`.
pub fn clean(text: &str) -> String {
    text.chars().map(|c| if c.is_alphanumeric() || " +-=._:/,&°".contains(c) { c } else { '_' }).collect()
}

/// The parts of a line of the section `name`; `{{` and `}}` are braces.
fn parts(line: &str, name: &str, known: &[&[&str]]) -> Result<Vec<Part>, String> {
    let mut v = Vec::new();
    let mut text = String::new();
    let mut rest = line.chars().peekable();
    let open = || tr("a brace has no counterpart").to_string();
    while let Some(c) = rest.next() {
        if (c == '{' || c == '}') && rest.peek() == Some(&c) {
            rest.next();
            text.push(c);
        } else if c == '{' {
            let mut word = String::new();
            loop {
                match rest.next() {
                    Some('}') => break,
                    Some(c) => word.push(c),
                    None => return Err(open()),
                }
            }
            let lower = word.to_ascii_lowercase();
            if !SHEET.contains(&lower.as_str()) && !known.iter().any(|k| k.contains(&lower.as_str())) {
                return Err(tr_fmt!("the section [{}] has no placeholder \"{}\"", name, word));
            }
            if !text.is_empty() {
                v.push(Part::Text(std::mem::take(&mut text)));
            }
            let capitals = word != lower;
            v.push(Part::Value(lower, capitals));
        } else if c == '}' {
            return Err(open());
        } else {
            text.push(c);
        }
    }
    if !text.is_empty() {
        v.push(Part::Text(text));
    }
    Ok(v)
}

impl Template {
    /// Reads a template; the error names the line.
    pub fn parse(text: &str) -> Result<Template, String> {
        let mut t = Template {
            extension: Dialect::Template.extension().into(),
            decimals: 3,
            trailing_zeros: false,
            whole_point: false,
            plus_sign: false,
            crlf: false,
            line_numbers: 0,
            line_prefix: "N".into(),
            sections: Vec::new(),
        };
        if text.chars().count() > LONGEST {
            return Err(tr_fmt!("The template is longer than {} characters", LONGEST));
        }
        for (i, line) in text.lines().enumerate() {
            t.read(line.trim_end()).map_err(|e| tr_fmt!("Template, line {}: {}", i + 1, e))?;
        }
        for (_, lines) in &mut t.sections {
            while lines.last().is_some_and(Vec::is_empty) {
                lines.pop();
            }
        }
        if t.sections.is_empty() {
            return Err(tr("The template has no section").into());
        }
        t.check_sections()?;
        Ok(t)
    }

    /// Refuses sections that would write a wrong program: a move without its place, an arc without its centre, a tool
    /// change without the tool, a way over a holding tab on which the tool stays down.
    fn check_sections(&self) -> Result<(), String> {
        for (name, lines) in &self.sections {
            let all = |keys: &[&str]| keys.iter().all(|k| self.uses(name, k));
            let needs = match *name {
                "tool" if !self.names_tool(name) => "{tool}",
                "arc_cw" | "arc_ccw" if !(all(&["x", "y", "i", "j"]) || all(&["x", "y", "cx", "cy"])) => "{x}, {y}, {i}, {j}",
                "drill" | "drill_next" | "tap" | "tap_next" | "mill_start" | "line" | "mill_lift" | "punch" | "punch_turned" if !all(&["x", "y"]) => "{x}, {y}",
                _ => "",
            };
            if !needs.is_empty() {
                return Err(tr_fmt!("The section [{}] needs the placeholders {}", name, needs));
            }
            if *name == "mill_lift" {
                let lines: Vec<&Vec<Part>> = lines.iter().filter(|l| !l.is_empty()).collect();
                let moves = |l: &&Vec<Part>| l.iter().any(|p| matches!(p, Part::Value(k, _) if k == "x" || k == "y"));
                if lines.first().is_none_or(moves) || lines.last().is_none_or(moves) {
                    return Err(tr("The section [mill_lift] has to lift the tool in a line before {x} and {y} and to lower it in a line after them").into());
                }
            }
        }
        Ok(())
    }

    fn read(&mut self, line: &str) -> Result<(), String> {
        if line.chars().any(|c| breaks(c) && c != '\t') {
            return Err(tr("the line has a control character").into());
        }
        // A heading that is not written well is no line of a program.
        if let Some(name) = line.trim_start().strip_prefix('[') {
            let (name, _) = SECTIONS.iter().find(|(n, _)| name.strip_suffix(']') == Some(*n)).ok_or_else(|| tr_fmt!("there is no section [{}]", name.trim_end_matches(']')))?;
            if self.section(name).is_some() {
                return Err(tr_fmt!("the section [{}] is there twice", name));
            }
            self.sections.push((name, Vec::new()));
            return Ok(());
        }
        if let Some((name, lines)) = self.sections.last_mut() {
            let known = SECTIONS.iter().find(|(n, _)| n == name).map_or(&[][..], |(_, k)| *k);
            lines.push(parts(line, name, known)?);
            return Ok(());
        }
        if line.is_empty() || line.starts_with('#') {
            return Ok(());
        }
        let (key, value) = line.split_once('=').map(|(k, v)| (k.trim(), v.trim())).ok_or_else(|| tr_fmt!("\"{}\" is no setting", line))?;
        let wrong = || tr_fmt!("\"{}\" is no value of {}", value, key);
        let flag = || match value {
            "yes" => Ok(true),
            "no" => Ok(false),
            _ => Err(wrong()),
        };
        match key {
            "extension" => {
                // Programs for a control, none that Windows starts.
                let starts = ["bat", "cmd", "com", "cpl", "exe", "hta", "js", "jse", "lnk", "msi", "pif", "ps1", "reg", "scr", "url", "vbe", "vbs", "wsf", "wsh"];
                let fits = (1..=8).contains(&value.len()) && value.chars().all(|c| c.is_ascii_alphanumeric()) && !starts.contains(&value.to_ascii_lowercase().as_str());
                self.extension = fits.then(|| value.to_string()).ok_or_else(wrong)?;
            }
            // With fewer a hole would be off its place, and a pitch of 1.25 mm a wrong one.
            "decimals" => self.decimals = value.parse().ok().filter(|v| (2..=6).contains(v)).ok_or_else(wrong)?,
            "trailing_zeros" => self.trailing_zeros = flag()?,
            "whole_point" => self.whole_point = flag()?,
            "plus_sign" => self.plus_sign = flag()?,
            "line_end" => {
                self.crlf = match value {
                    "crlf" => true,
                    "lf" => false,
                    _ => return Err(wrong()),
                }
            }
            "line_numbers" => self.line_numbers = value.parse().ok().filter(|v| *v <= 1000).ok_or_else(wrong)?,
            "line_prefix" => self.line_prefix = value.into(),
            _ => return Err(tr_fmt!("\"{}\" is no setting", key)),
        }
        Ok(())
    }

    fn section(&self, name: &str) -> Option<&Vec<Vec<Part>>> {
        self.sections.iter().find(|(n, _)| *n == name).map(|(_, l)| l)
    }

    /// Whether a section has a placeholder.
    fn uses(&self, name: &str, key: &str) -> bool {
        self.section(name).is_some_and(|l| l.iter().flatten().any(|p| matches!(p, Part::Value(k, _) if k == key)))
    }

    /// Whether a section says which tool it takes.
    fn names_tool(&self, name: &str) -> bool {
        ["tool", "tool_name", "diameter"].iter().any(|k| self.uses(name, k))
    }

    /// A number as the control reads it.
    fn number(&self, v: f32) -> String {
        let s = format!("{v:.*}", self.decimals);
        let mut s = if s.contains('.') && !self.trailing_zeros { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
        if s.trim_start_matches('-').chars().all(|c| c == '0' || c == '.') {
            s = s.trim_start_matches('-').into();
        }
        if self.whole_point && !s.contains('.') {
            s.push('.');
        }
        s
    }

    fn coordinate(&self, v: f32) -> String {
        let s = self.number(v);
        if self.plus_sign && !s.starts_with('-') { format!("+{s}") } else { s }
    }

    /// Whether a program can stop before it cuts the holding tabs: `[rework]` has a line with more than placeholders and
    /// a comment in `( )` or behind `;`.
    pub fn stops(&self) -> bool {
        let code = |line: &Vec<Part>| {
            let text: String = line.iter().filter_map(|p| if let Part::Text(t) = p { Some(t.as_str()) } else { None }).collect();
            let mut comment = false;
            text.chars().take_while(|c| *c != ';').any(|c| {
                comment = (comment || c == '(') && c != ')';
                !comment && c.is_alphanumeric()
            })
        };
        self.section("rework").is_some_and(|lines| lines.iter().any(code))
    }

    /// The section an operation needs and the template does not have.
    pub fn missing(&self, o: &Operation) -> Option<&'static str> {
        let mut needs: Vec<&'static str> = match &o.kind {
            OpKind::Drill { .. } => vec!["drill"],
            OpKind::Tap { .. } => vec!["tap"],
            OpKind::Punch { turned: true } => vec!["punch_turned"],
            OpKind::Punch { .. } | OpKind::Nibble { .. } => vec!["punch"],
            OpKind::MillCircle { .. } => vec!["mill_start", "arc_cw", "mill_end"],
            OpKind::MillRect { .. } => vec!["mill_start", "line", "mill_end"],
            OpKind::MillContour { path, .. } => {
                let moves = path.iter().skip(1).map(|m| match (m.centre, m.clockwise) {
                    (None, _) => "line",
                    (_, true) => "arc_cw",
                    _ => "arc_ccw",
                });
                ["mill_start", "mill_end"].into_iter().chain(moves).collect()
            }
            OpKind::Stud { .. } | OpKind::Manual { .. } => vec![],
        };
        // The tool is changed in a section of its own, or each operation says which one it takes.
        if needs.first().is_some_and(|name| !self.names_tool(name)) {
            needs.push("tool");
        }
        needs.into_iter().find(|name| self.section(name).is_none_or(|l| l.iter().all(Vec::is_empty)))
    }
}

/// Whether a place or a size can be written: a number of a file may be too large to be one.
pub fn usable(v: f32) -> bool {
    v.abs() < 1e6
}

/// The template of a machine, none for one with a built-in format; an error if it cannot be used.
pub fn check(m: &Machine) -> Result<Option<Template>, String> {
    if m.dialect != Dialect::Template {
        return Ok(None);
    }
    let t = if m.kind == MachineKind::Busbar { Err(tr("A template writes programs of sheets, not of copper bars").to_string()) } else { Template::parse(&m.template) };
    t.map(Some).map_err(|e| format!("{}: {e}", m.name))
}

type Values = Vec<(&'static str, String)>;

struct Writer<'a> {
    t: &'a Template,
    sheet: Values,
    out: Vec<String>,
}

impl Writer<'_> {
    /// Writes a section; false: the template has none.
    fn write(&mut self, name: &str, values: &[&Values]) -> bool {
        let Some(lines) = self.t.section(name) else { return false };
        let value = |key: &str| values.iter().copied().chain([&self.sheet]).flatten().find(|(k, _)| *k == key).map_or("", |(_, v)| v.as_str());
        for line in lines {
            let text = line.iter().map(|p| match p {
                Part::Text(t) => t.clone(),
                Part::Value(key, true) => value(key).to_uppercase(),
                Part::Value(key, false) => value(key).to_string(),
            });
            self.out.push(text.collect());
        }
        true
    }

    fn text(self) -> String {
        let end = if self.t.crlf { "\r\n" } else { "\n" };
        let mut n: u64 = 0;
        let mut out = String::new();
        for line in self.out {
            // The start and the end of a file have no number.
            if self.t.line_numbers > 0 && !line.is_empty() && !line.starts_with('%') {
                n += u64::from(self.t.line_numbers);
                out.push_str(&format!("{}{n} ", self.t.line_prefix));
            }
            out.push_str(&line);
            out.push_str(end);
        }
        out
    }
}

/// The program of a plan as the template of its machine writes it; empty for a template that cannot be read, or that
/// does not stop before the holding tabs are cut.
pub fn program(plan: &Plan, m: &Machine) -> String {
    let Ok(Some(t)) = check(m) else { return String::new() };
    if plan.is_rework() && !t.stops() {
        return String::new();
    }
    let sheet = vec![
        ("enclosure", clean(&plan.enclosure)),
        ("sheet", plan.sheet.clone()),
        ("program", plan.program.clone()),
        ("width", t.number(plan.width)),
        ("height", t.number(plan.height)),
        ("thickness", t.number(plan.thickness)),
        ("depth", t.number(plan.thickness + 1.0)),
    ];
    let place = |o: &Operation, q: P| vec![("x", t.coordinate(q.x)), ("y", t.coordinate(plan.height - q.y)), ("item", o.item.to_string()), ("seq", o.seq.to_string())];
    let mut w = Writer { t: &t, sheet, out: Vec::new() };
    w.write("header", &[]);
    if plan.is_rework() {
        w.write("rework", &[]);
    }
    let mut tool = None;
    let mut values: Values = Vec::new();
    // The section that ends the cycle under way.
    let mut cycle = "";
    for o in &plan.ops {
        let Some(n) = o.tool else { continue };
        let ends = match o.kind {
            OpKind::Drill { .. } => "drill_end",
            OpKind::Tap { .. } => "tap_end",
            _ => "",
        };
        if tool != Some(n) || cycle != ends {
            w.write(cycle, &[&values]);
            cycle = "";
        }
        let diameter = m.tool_by_number(n).map_or(0.0, |t| t.diameter);
        if tool != Some(n) {
            values = vec![
                ("tool", n.to_string()),
                ("tool_name", m.tool_by_number(n).map(|t| t.name()).unwrap_or_default()),
                ("diameter", t.number(diameter)),
                ("speed", post::speed(m, n).to_string()),
                ("feed", t.number(m.feed)),
                ("plunge", t.number(m.feed / 2.0)),
            ];
            w.write("tool", &[&values]);
            tool = Some(n);
        }
        let first = cycle.is_empty();
        cycle = ends;
        match &o.kind {
            OpKind::Drill { .. } => {
                let at = place(o, o.pos);
                if first || !w.write("drill_next", &[&at, &values]) {
                    w.write("drill", &[&at, &values]);
                }
            }
            OpKind::Tap { thread } => {
                let pitch = post::thread_pitch(thread);
                let mut at = place(o, o.pos);
                at.extend([("thread", thread.clone()), ("pitch", t.number(pitch)), ("tap_feed", t.number(pitch * post::speed(m, n) as f32))]);
                if first || !w.write("tap_next", &[&at, &values]) {
                    w.write("tap", &[&at, &values]);
                }
            }
            OpKind::Punch { turned } => {
                w.write(if *turned { "punch_turned" } else { "punch" }, &[&place(o, o.pos), &values]);
            }
            OpKind::Nibble { hits } => {
                for q in hits {
                    w.write("punch", &[&place(o, *q), &values]);
                }
            }
            OpKind::MillCircle { .. } | OpKind::MillRect { .. } | OpKind::MillContour { .. } => {
                let pieces = post::pieces(o, m, n);
                for (i, path) in pieces.iter().enumerate() {
                    let mut last = place(o, path[0].to);
                    // In a rework the way leads across the piece and what holds it: higher than over a tab.
                    if i == 0 || o.rework || !w.write("mill_lift", &[&last, &values]) {
                        if i > 0 {
                            w.write("mill_end", &[&values]);
                        }
                        w.write("mill_start", &[&last, &values]);
                    }
                    for s in path.windows(2) {
                        let (from, to) = (s[0].to, &s[1]);
                        let mut at = place(o, to.to);
                        // Rounded to where the tool is: an arc would become a full circle.
                        if at == last {
                            continue;
                        }
                        last.clone_from(&at);
                        let name = match to.centre {
                            None => "line",
                            Some(c) => {
                                at.extend([("i", t.coordinate(c.x - from.x)), ("j", t.coordinate(from.y - c.y)), ("cx", t.coordinate(c.x)), ("cy", t.coordinate(plan.height - c.y))]);
                                if to.clockwise { "arc_cw" } else { "arc_ccw" }
                            }
                        };
                        w.write(name, &[&at, &values]);
                    }
                }
                if !pieces.is_empty() {
                    w.write("mill_end", &[&values]);
                }
            }
            OpKind::Stud { .. } | OpKind::Manual { .. } => {}
        }
    }
    w.write(cycle, &[&values]);
    for o in plan.ops.iter().filter(|o| o.tool.is_none()) {
        let (x, y) = (num(o.pos.x), num(plan.height - o.pos.y));
        if let Some(text) = post::manual_text(o, &x, &y) {
            let mut at = place(o, o.pos);
            at.push(("text", clean(&text)));
            w.write("manual", &[&at]);
        }
    }
    w.write("footer", &[]);
    w.text()
}

#[cfg(test)]
mod tests;
