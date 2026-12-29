//! Writes tokens as text that looks like their source.

use sankode_core::{Token, TokenKind};
use sankode_lexer::Lexer;

/// What to write in place of a token.
pub enum Write {
    Keep,
    Text(String),
    /// Whole lines, between those of the tokens around it.
    Lines(String),
    /// Nothing, not even the space before the token.
    Skip,
}

/// Writes `tokens`, which are neighbours in `source`, without comments. Lines after
/// the first keep their indentation relative to the first, on top of `indent`.
pub fn layout(source: &str, tokens: &[Token], indent: &str, mut write: impl FnMut(usize) -> Write) -> String {
    let base = indentation(source, tokens[0].span.start).chars().count();
    let mut out = String::new();
    let mut after_lines = false;
    for (i, token) in tokens.iter().enumerate() {
        let text = match write(i) {
            Write::Keep => source[token.span.start..token.span.end].to_string(),
            Write::Text(text) => text,
            Write::Lines(lines) => {
                if !lines.is_empty() {
                    out.push('\n');
                    out.push_str(&lines);
                }
                after_lines = true;
                continue;
            }
            Write::Skip => continue,
        };
        if i > 0 {
            let mut gap = without_comments(&source[tokens[i - 1].span.end..token.span.start]);
            if std::mem::take(&mut after_lines) && !gap.contains('\n') {
                gap = format!("\n{}", " ".repeat(base));
            }
            match gap.rfind('\n') {
                Some(line) => {
                    let depth = gap[line + 1..].chars().count().saturating_sub(base);
                    out.push('\n');
                    out.push_str(indent);
                    out.push_str(&" ".repeat(depth));
                }
                None if gap.is_empty() => {}
                None => out.push(' '),
            }
        }
        out.push_str(&text);
    }
    out
}

/// The white space at the start of the line of the byte `at`.
pub fn indentation(source: &str, at: usize) -> &str {
    let line = source[..at].rfind('\n').map_or(0, |at| at + 1);
    let text = &source[line..];
    &text[..text.len() - text.trim_start_matches([' ', '\t']).len()]
}

/// The comments in text between tokens.
pub fn comments(gap: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = gap;
    while let Some(start) = rest.find('॥') {
        let inside = &rest[start + '॥'.len_utf8()..];
        let length = match inside.find(['॥', '\n']) {
            Some(end) if inside[end..].starts_with('॥') => end + '॥'.len_utf8(),
            Some(end) => end,
            None => inside.len(),
        };
        let end = start + '॥'.len_utf8() + length;
        found.push(rest[start..end].trim_end());
        rest = &rest[end..];
    }
    found
}

fn without_comments(gap: &str) -> String {
    let mut out = String::new();
    let mut rest = gap;
    for comment in comments(gap) {
        let at = rest.find(comment).expect("comments come in order");
        out.push_str(&rest[..at]);
        rest = &rest[at + comment.len()..];
    }
    out + rest
}

/// Moves whole lines so that the one furthest to the left begins with `indent`.
pub fn reindent(text: &str, indent: &str) -> String {
    let lines: Vec<&str> = text.lines().map(str::trim_end).skip_while(|line| line.is_empty()).collect();
    let width = |line: &str| line.len() - line.trim_start_matches([' ', '\t']).len();
    let base = lines.iter().filter(|line| !line.is_empty()).map(|line| width(line)).min().unwrap_or(0);
    let mut out: Vec<String> = Vec::new();
    for line in &lines {
        out.push(if line.is_empty() { String::new() } else { format!("{}{}", indent, &line[base..]) });
    }
    while out.last().is_some_and(String::is_empty) {
        out.pop();
    }
    out.join("\n")
}

/// Puts the statements of a block on lines of their own. `text` begins right after what
/// comes before the block, so its first line has no indentation.
pub fn block(text: &str, indent: &str) -> String {
    let has_long_string = Lexer::new(text).tokenize().is_ok_and(|tokens| {
        tokens.iter().any(|token| matches!(token.kind, TokenKind::StringLiteral(_)) && text[token.span.start..token.span.end].contains('\n'))
    });
    let (first, rest) = text.split_once('\n').unwrap_or((text, ""));
    let first = first.trim();
    // Moving a line inside a string would change the string.
    let rest = if has_long_string { rest.trim_end().to_string() } else { reindent(rest, indent) };
    match (first, rest.as_str()) {
        ("", rest) => rest.to_string(),
        (first, "") => format!("{}{}", indent, first),
        (first, rest) => format!("{}{}\n{}", indent, first, rest),
    }
}
