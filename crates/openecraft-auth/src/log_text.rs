//! Text typed by somebody not signed in, written to the log of a server.

/// Characters of a text shown in the log; the rest is cut off.
const MAX_CHARS: usize = 100;

/// `text` for a line of the log: without spaces around it, control characters and other
/// invisible ones (line separators, text direction) escaped as in Rust (`\n`,
/// `\u{202e}`), so that it cannot begin a line of its own or change how the line reads,
/// and at most 100 characters of it, `...` for the rest. Everything else stays as typed.
pub fn log_text(text: &str) -> String {
    let text = text.trim();
    let mut out = String::new();
    for (i, c) in text.chars().enumerate() {
        if i == MAX_CHARS {
            out.push_str("...");
            break;
        }
        if invisible(c) {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    out
}

/// Control characters, line and paragraph separators, characters without width and those
/// that change the direction of the text.
fn invisible(c: char) -> bool {
    c.is_control() || matches!(c, '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

#[cfg(test)]
mod tests;
