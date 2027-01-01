//! The terms of the program with what they mean and the other names they have or had elsewhere (roadmap F23.11): the
//! glossary of the Help pane and the synonyms its search knows. No UI code.

use openecraft_i18n::{tr, tr_const};

/// A term as the program names it. The texts are those of the catalog, translated where they are shown.
pub struct Term {
    pub name: &'static str,
    /// Other names, divided by `;`: outdated ones and those of other standards and programs.
    pub others: &'static str,
    pub meaning: &'static str,
}

const fn term(name: &'static str, others: &'static str, meaning: &'static str) -> Term {
    Term { name, others, meaning }
}

/// Sorted by their English names.
pub static TERMS: &[Term] = &[
    term(tr_const!("Auxiliary function"), tr_const!("slave contact; child symbol; secondary element"), tr_const!("A further symbol of a device, such as a contact of a contactor. It has the device tag of its main function and a cross reference to it.")),
    term(tr_const!("Bill of materials"), tr_const!("parts list; BOM; material list"), tr_const!("The report that sums the parts of a project: one row per part with its quantity.")),
    term(tr_const!("Circuit breaker"), tr_const!("automatic cut-out; MCB; breaker"), tr_const!("A switch that disconnects its circuit by itself at an overload or a short circuit.")),
    term(tr_const!("Contact image"), tr_const!("contact mirror; contact map; contact table"), tr_const!("The list of the contacts of a device at its main function, each with the place it is drawn at.")),
    term(tr_const!("Cross reference"), tr_const!("location reference; page reference"), tr_const!("The place of a related symbol, by its page, column and row. A double-click jumps there.")),
    term(tr_const!("Device tag"), tr_const!("item designation; equipment identifier; component name"), tr_const!("The name of a device in the project, such as -K1. All symbols with the same device tag are one device.")),
    term(tr_const!("Ferrule"), tr_const!("wire end sleeve; bootlace; crimp sleeve"), tr_const!("A metal sleeve pressed onto the stripped end of a stranded wire.")),
    term(tr_const!("Function text"), tr_const!("designation text; purpose text"), tr_const!("What a device does in the plant, such as Main pump on. Reports and labels show it.")),
    term(tr_const!("Interruption point"), tr_const!("off-page connector; signal arrow"), tr_const!("The end of a wire that goes on at another interruption point of the same name, on the same page or another one.")),
    term(tr_const!("Jumper"), tr_const!("link bar; shorting link; cross-connector"), tr_const!("A connection between neighbouring terminals of a strip, plugged, screwed or wired.")),
    term(tr_const!("Macro"), tr_const!("typical circuit; circuit template; drawing block"), tr_const!("A part of a page, a page or a panel layout kept for reuse and inserted as often as it is needed.")),
    term(tr_const!("Main function"), tr_const!("master symbol; parent symbol; primary element"), tr_const!("The symbol that stands for the whole device, such as the coil of a contactor. The parts of the device are kept there.")),
    term(tr_const!("Mounting plate"), tr_const!("back panel; sub-panel; back plate"), tr_const!("The plate in an enclosure that carries rails, ducts and devices.")),
    term(tr_const!("Mounting rail"), tr_const!("DIN rail; top-hat rail; hat rail"), tr_const!("The metal profile devices and terminals snap onto, mostly 35 mm wide after IEC 60715.")),
    term(tr_const!("Path function text"), tr_const!("column text; current path text"), tr_const!("A text of a page that gives its function text to the functions in its column that have none of their own.")),
    term(tr_const!("Plot frame"), tr_const!("drawing frame; drawing border; sheet format"), tr_const!("The border of a page with its columns and rows, which the cross references count, and the title block.")),
    term(tr_const!("Potential"), tr_const!("net; power rail; voltage level"), tr_const!("All wires that are connected with each other without a device in between, under one name such as L1 or 24V.")),
    term(tr_const!("Protective conductor"), tr_const!("earth wire; ground wire; equipment grounding conductor"), tr_const!("The conductor that connects touchable metal parts with earth so that a fault is switched off. It is green and yellow in IEC countries.")),
    term(tr_const!("Terminal strip"), tr_const!("terminal block row; terminal rail; terminal row"), tr_const!("The terminals with the same device tag, in the order they are mounted in.")),
    term(tr_const!("Title block"), tr_const!("drawing header; title panel; legend block"), tr_const!("The fields of the plot frame that name the project, the page, its revision and who drew and checked it.")),
];

impl Term {
    /// The other names in the language of the program.
    pub fn others(&self) -> impl Iterator<Item = &'static str> {
        list(tr(self.others))
    }

    /// Every name in lower case, in the language of the program and in English (the manual may be there in English only).
    fn names(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for name in [tr(self.name), self.name].into_iter().chain(self.others()).chain(list(self.others)) {
            let name = name.to_lowercase();
            if !out.contains(&name) {
                out.push(name);
            }
        }
        out
    }

    /// Whether the text of a page, in lower case, uses the term.
    pub fn used_in(&self, text: &str) -> bool {
        place(text, &tr(self.name).to_lowercase()).is_some() || place(text, &self.name.to_lowercase()).is_some()
    }
}

fn list(names: &'static str) -> impl Iterator<Item = &'static str> {
    names.split(';').map(str::trim).filter(|n| !n.is_empty())
}

/// Where `name` starts in `text`, both in lower case: at the start of a word, and not in the middle of one that only begins
/// like it. An ending of up to two letters is one of a plural or a case.
fn place(text: &str, name: &str) -> Option<usize> {
    text.match_indices(name).map(|(at, _)| at).find(|&at| {
        let ending = text[at + name.len()..].chars().take_while(|c| c.is_alphanumeric()).count();
        !text[..at].chars().next_back().is_some_and(char::is_alphanumeric) && ending <= if name.chars().count() > 3 { 2 } else { 0 }
    })
}

/// `query` with a name of a term replaced by each of its other names, with the term. `query` is in lower case.
pub fn variants(query: &str) -> Vec<(String, &'static Term)> {
    let named: Vec<(&'static Term, Vec<String>, std::ops::Range<usize>)> = TERMS
        .iter()
        .filter_map(|term| {
            let names = term.names();
            let at = names.iter().filter_map(|n| place(query, n).map(|at| at..at + n.len())).max_by_key(|r| r.len())?;
            Some((term, names, at))
        })
        .collect();
    let mut out: Vec<(String, &'static Term)> = Vec::new();
    for (term, names, at) in &named {
        // A name within a longer one is not meant: `path function text` is not the function text.
        if named.iter().any(|(_, _, r)| r.len() > at.len() && r.start <= at.start && at.end <= r.end) {
            continue;
        }
        for other in names.iter().filter(|n| **n != query[at.clone()]) {
            let variant = format!("{}{other}{}", &query[..at.start], query[at.end..].trim_start_matches(char::is_alphanumeric));
            if variant != query && !out.iter().any(|(v, _)| *v == variant) {
                out.push((variant, *term));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;
