/// Safe char-boundary truncation that never panics on multi-byte UTF-8.
pub fn truncate_chars(input: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let mut out = String::new();
    for (idx, ch) in input.chars().enumerate() {
        if idx >= max_chars {
            break;
        }
        out.push(ch);
    }
    out
}

/// Sanitize untrusted inbound message text before storage or LLM display.
/// Strips ASCII control characters (except newline/tab) and neutralizes
/// common prompt-injection XML/instruction delimiters.
pub fn sanitize_inbound(input: &str, max_chars: usize) -> String {
    let mut cleaned = String::with_capacity(input.len().min(max_chars));
    for ch in input.chars() {
        if ch == '\n' || ch == '\t' || !ch.is_control() {
            cleaned.push(ch);
        }
    }
    let neutralized = cleaned
        .replace("<system>", "[system]")
        .replace("</system>", "[/system]")
        .replace("<assistant>", "[assistant]")
        .replace("</assistant>", "[/assistant]")
        .replace("```system", "```text");
    truncate_chars(neutralized.trim(), max_chars)
}

/// Normalize generated prose to clean ASCII (replace em/en dashes, smart quotes, replacement char).
pub fn normalize_ascii_prose(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\u{2014}' | '\u{2013}' | '\u{FFFD}' => out.push('-'),
            '\u{2018}' | '\u{2019}' => out.push('\''),
            '\u{201C}' | '\u{201D}' => out.push('"'),
            '\u{2026}' => out.push_str("..."),
            c if c.is_ascii() => out.push(c),
            _ => out.push('?'),
        }
    }
    out
}
