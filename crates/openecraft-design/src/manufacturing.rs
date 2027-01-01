//! Panel manufacturing (in the spirit of EPLAN Pro Panel Production): CNC machines
//! with their tools and controller dialects ([`machines`]), drilling, milling and
//! punching strategies for the faces of an enclosure ([`strategy`], tool paths: [`contour`]), the programs of
//! the machines ([`post`]), bending and drilling of copper bars with cut optimisation
//! ([`bars`]), the exchange with enclosure-system configurators ([`configurator`]),
//! the hand-off of manufacturing jobs to the machines ([`handoff`]) and the feedback
//! of the panel production ([`feedback`]). The drilling pattern itself is in
//! [`crate::production`], its files for other machines in [`nc_files`].

pub mod bars;
pub mod configurator;
pub mod contour;
pub mod feedback;
pub mod handoff;
pub mod machines;
pub mod nc_files;
pub mod post;
pub mod strategy;

pub use bars::{BarPlace, BarRules, Bend, CopperBar};
pub use feedback::Feedback;
pub use handoff::Job;
pub use machines::{Dialect, Machine, MachineKind, Tool, ToolKind};
pub use strategy::{Method, OpKind, Operation, Plan, Strategy};

use crate::model::Project;
pub use crate::model::manufacturing::Manufacturing;

/// Index of an enclosure by name.
pub fn enclosure_index(prj: &Project, name: &str) -> Option<usize> {
    prj.layout.enclosures.iter().position(|e| e.name == name)
}

/// File name part of a text (enclosure names such as "+CAB1").
pub fn file_stem(s: &str) -> String {
    let v: String = s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    v.trim_matches('_').to_string()
}

/// File name part of the programs and jobs of an enclosure: its [`file_stem`], unless that is empty or another
/// enclosure with programs has the same but for upper and lower case. Then each of them gets a checksum of its name
/// and id, whatever their order.
pub fn program_stem(prj: &Project, enc: usize) -> String {
    let all = &prj.layout.enclosures;
    let e = &all[enc];
    let stem = file_stem(&e.name);
    let taken = || (0..all.len()).any(|i| i != enc && file_stem(&all[i].name).eq_ignore_ascii_case(&stem) && handoff::is_machined(prj, i));
    if !stem.is_empty() && !taken() {
        return stem;
    }
    let own = checksum(&format!("{} {}", e.name, e.id));
    format!("{}-{}", if stem.is_empty() { "enclosure" } else { &stem }, &own[..8])
}

/// Checksum of a program (FNV-1a, 64 bit, hex): programs changed since their hand-off.
pub fn checksum(text: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// Numbers in machine files: three decimals at most, no trailing zeros.
pub fn num(v: f32) -> String {
    let s = format!("{:.3}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.to_string() }
}
