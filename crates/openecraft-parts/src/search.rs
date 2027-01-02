//! The search text of the Insert center and the part lists: words that must all be found, `AND`,
//! `OR` and `NOT` between them (in capitals, so that the words "and" and "not" can be searched),
//! and texts in quotes. `NOT` binds before `AND`, `AND` before `OR`:
//! `contact NOT "changeover contact" OR relay`. What a word is found in is up to the caller.

/// A word or a quoted text of a search.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Term {
    pub text: String,
    /// In quotes: searched as it is written, `*` and `?` are no placeholders.
    pub quoted: bool,
    /// After `NOT`: must not be found.
    not: bool,
}

/// A search text taken apart once, asked for many entries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    /// The alternatives of `OR`; all terms of one must hold. None: everything is found.
    any: Vec<Vec<Term>>,
}

impl Query {
    /// Takes the text apart. One being typed is no error: an operator without its word is left
    /// out and a quote without its end reaches to the end of the text.
    pub fn parse(text: &str) -> Query {
        let mut any: Vec<Vec<Term>> = vec![Vec::new()];
        let mut not = false;
        let mut rest = text.trim_start();
        while !rest.is_empty() {
            let quoted = rest.starts_with('"');
            let (word, after) = if quoted {
                rest[1..].split_once('"').unwrap_or((&rest[1..], ""))
            } else {
                // A quote inside a word (`3/4"`) belongs to it.
                rest.split_at(rest.find(char::is_whitespace).unwrap_or(rest.len()))
            };
            rest = after.trim_start();
            match word {
                "AND" if !quoted => {}
                "NOT" if !quoted => not = true,
                "OR" if !quoted => {
                    not = false;
                    any.push(Vec::new());
                }
                _ if word.trim().is_empty() => {}
                _ => {
                    let list = any.last_mut().expect("never empty");
                    list.push(Term { text: word.to_string(), quoted, not: std::mem::take(&mut not) });
                }
            }
        }
        any.retain(|terms| !terms.is_empty());
        Query { any }
    }

    pub fn is_empty(&self) -> bool {
        self.any.is_empty()
    }

    /// The text every entry found holds, for an index to narrow the entries by; empty when there is
    /// none (several alternatives, only terms that must not be found, placeholders).
    pub fn common(&self) -> &str {
        let [terms] = self.any.as_slice() else { return "" };
        let holds = |t: &&Term| !t.not && (t.quoted || !t.text.contains(['*', '?']));
        terms.iter().filter(holds).map(|t| t.text.as_str()).max_by_key(|t| t.len()).unwrap_or_default()
    }

    /// Whether an entry is found, `found` telling whether it holds a term.
    pub fn matches(&self, mut found: impl FnMut(&Term) -> bool) -> bool {
        self.any.is_empty() || self.any.iter().any(|terms| terms.iter().all(|t| found(t) != t.not))
    }
}

#[cfg(test)]
mod tests;
