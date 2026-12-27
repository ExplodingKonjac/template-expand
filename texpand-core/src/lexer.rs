//! Preprocessing tokens, before macro expansion. Offsets refer to the spliced
//! input. Only the original spelling is emitted (notably for raw strings).
use std::{borrow::Cow, ops::Range};

use anyhow::{Result, bail, ensure};

pub(crate) type Span = Range<usize>;

pub(crate) struct Input<'a> {
    original: &'a str,
    pub text: Cow<'a, str>,
    // At each splice, record the cumulative number of removed bytes.
    splices: Vec<(usize, usize)>,
}

impl<'a> Input<'a> {
    pub fn new(original: &'a str) -> Self {
        let original = original.strip_prefix('\u{feff}').unwrap_or(original);
        let mut text = String::new();
        let mut from = 0;
        let mut splices = Vec::new();
        for (pos, _) in original.match_indices('\\') {
            let rest = &original[pos + 1..];
            let len = if rest.starts_with('\n') {
                2
            } else if rest.starts_with("\r\n") {
                3
            } else {
                continue;
            };
            text.push_str(&original[from..pos]);
            from = pos + len;
            splices.push((text.len(), from - text.len()));
        }
        let text = if splices.is_empty() {
            Cow::Borrowed(original)
        } else {
            text.push_str(&original[from..]);
            Cow::Owned(text)
        };
        Self {
            original,
            text,
            splices,
        }
    }

    fn offset(&self, pos: usize) -> usize {
        let n = self.splices.partition_point(|&(i, _)| i < pos);
        pos + self.splices[..n].last().map_or(0, |&(_, count)| count)
    }

    pub fn raw(&self, span: Span) -> &'a str {
        &self.original[self.offset(span.start)..self.offset(span.end)]
    }

    // Raw string matching must use the unspliced body: a backslash-newline
    // can otherwise manufacture a closing delimiter that isn't there.
    fn raw_end(&self, start: usize, prefix: usize) -> Result<usize> {
        let body = self.offset(start + prefix);
        let end = body + raw_body_len(&self.original[body..])?;
        let n = self.splices.partition_point(|&(i, count)| i + count <= end);
        let logical_end = end - self.splices[..n].last().map_or(0, |&(_, count)| count);
        Ok(with_suffix(&self.text, logical_end))
    }

    /// Return one logical line. A block comment or raw string may span lines.
    pub fn line(&self, pos: &mut usize, tokens: &mut Vec<Span>) -> Result<()> {
        tokens.clear();
        while *pos < self.text.len() {
            let s = &self.text[*pos..];
            if s.starts_with('\n') {
                *pos += 1;
                break;
            }
            if s.as_bytes()[0].is_ascii_whitespace() || s.starts_with('\x0b') {
                *pos += 1;
            } else if s.starts_with("//") {
                *pos += s.find('\n').unwrap_or(s.len());
            } else if let Some(body) = s.strip_prefix("/*") {
                let Some(end) = body.find("*/") else {
                    bail!("unterminated block comment")
                };
                *pos += end + 4;
            } else {
                let directive =
                    if tokens.len() >= 2 && matches!(&self.text[tokens[0].clone()], "#" | "%:") {
                        &self.text[tokens[1].clone()]
                    } else {
                        ""
                    };
                let end =
                    if tokens.len() == 2 && directive == "include" && s.starts_with(['<', '"']) {
                        let close = if s.starts_with('<') { '>' } else { '"' };
                        let end = s[1..].find([close, '\n']).map_or(s.len(), |i| i + 1);
                        *pos + end + usize::from(s[end..].starts_with(close))
                    } else if matches!(directive, "error" | "warning") && s.starts_with('\'') {
                        // An apostrophe in diagnostic prose need not start a literal.
                        *pos + 1
                    } else if !self.splices.is_empty()
                        && let Some(prefix) = raw_prefix(s)
                    {
                        self.raw_end(*pos, prefix)?
                    } else {
                        *pos + token_len(s)?
                    };
                tokens.push(*pos..end);
                *pos = end;
            }
        }
        Ok(())
    }
}

pub(crate) fn ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$' || b >= 128
}

fn unprefixed(s: &str) -> &str {
    s.strip_prefix("u8")
        .or_else(|| s.strip_prefix(['u', 'U', 'L']))
        .unwrap_or(s)
}

fn raw_prefix(s: &str) -> Option<usize> {
    let raw = unprefixed(s).strip_prefix("R\"")?;
    Some(s.len() - raw.len())
}

fn raw_body_len(raw: &str) -> Result<usize> {
    let Some(open) = raw.find('(') else {
        bail!("invalid raw string delimiter")
    };
    ensure!(open <= 16, "invalid raw string delimiter");
    let close = format!("){}\"", &raw[..open]);
    let Some(end) = raw.find(&close) else {
        bail!("unterminated raw string")
    };
    Ok(end + close.len())
}

fn with_suffix(s: &str, end: usize) -> usize {
    end + s[end..].bytes().take_while(|&c| ident(c)).count()
}

fn literal_len(s: &str) -> Result<Option<usize>> {
    let body = unprefixed(s);
    let prefix = s.len() - body.len();
    if let Some(raw) = body.strip_prefix("R\"") {
        return Ok(Some(prefix + 2 + raw_body_len(raw)?));
    }
    if body.starts_with(['\'', '"']) {
        let quote = body.as_bytes()[0];
        let mut escaped = false;
        for (i, b) in body.bytes().enumerate().skip(1) {
            if b == b'\n' {
                break;
            }
            if !escaped && b == quote {
                return Ok(Some(prefix + i + 1));
            }
            escaped = !escaped && b == b'\\';
        }
        bail!("unterminated literal");
    }
    Ok(None)
}

/// Maximal munch, including pp-numbers, digraphs and C++ literal suffixes.
pub(crate) fn token_len(s: &str) -> Result<usize> {
    let b = s.as_bytes();
    if matches!(b[0], b'\'' | b'"' | b'L' | b'R' | b'u' | b'U')
        && let Some(end) = literal_len(s)?
    {
        return Ok(with_suffix(s, end));
    }
    if b[0].is_ascii_digit() || (b[0] == b'.' && b.get(1).is_some_and(u8::is_ascii_digit)) {
        let mut i = 1;
        while i < b.len()
            && (ident(b[i])
                || b[i] == b'.'
                || (b[i] == b'\'' && b.get(i + 1).is_some_and(|&c| ident(c)))
                || (matches!(b[i], b'+' | b'-') && matches!(b[i - 1], b'e' | b'E' | b'p' | b'P')))
        {
            i += 1;
        }
        return Ok(i);
    }
    if ident(b[0]) {
        return Ok(b.iter().take_while(|&&c| ident(c)).count());
    }
    if s.starts_with("<::") && !matches!(b.get(3), Some(b':' | b'>')) {
        return Ok(1);
    }
    for op in [
        "%:%:", ">>=", "<<=", "<=>", "->*", "...", "##", "::", ".*", "->", "++", "--", "<<", ">>",
        "<=", ">=", "==", "!=", "&&", "||", "*=", "/=", "%=", "+=", "-=", "&=", "^=", "|=", "<:",
        ":>", "<%", "%>", "%:",
    ] {
        if s.starts_with(op) {
            return Ok(op.len());
        }
    }
    Ok(1)
}
