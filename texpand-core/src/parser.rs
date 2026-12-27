//! Group logical directives into branches. Ordinary code stays in source spans.
use crate::{
    compressor::Compressor,
    lexer::{Input, Span},
};
use anyhow::{Result, bail, ensure};

pub(crate) struct File {
    pub source: String,
    pub items: Vec<Item>,
    pub guard: Option<String>,
    pub identifiers: Vec<String>,
}

pub(crate) struct Item {
    pub span: Span,
    pub line: usize,
    pub kind: Kind,
}

pub(crate) enum Kind {
    Text,
    Trivia,
    Local(String),
    System,
    Once,
    Define(String),
    Undef(String),
    Barrier,
    Unsupported(String),
    Conditional(Vec<Arm>, Span),
}

pub(crate) struct Arm {
    pub directive: Span,
    pub test: Test,
    pub items: Vec<Item>,
}

pub(crate) enum Test {
    Constant(bool),
    Defined(String, bool),
    Unknown,
    Else,
}

enum Line {
    Simple(Kind),
    Start(Test),
    Alternative(Test),
    End,
}

fn classify(words: &[&str], mode: Mode) -> Line {
    use Kind::*;
    use Line::*;
    use Test::*;
    let Some((&name, args)) = words.split_first() else {
        return Simple(Text);
    };
    let first = args.first().copied().unwrap_or("");
    if matches!(mode, Mode::CompressOnly) && name != "define" {
        return Simple(Text);
    }
    match name {
        "ifdef" | "ifndef" => Start(Defined(first.into(), name == "ifdef")),
        "elifdef" | "elifndef" => Alternative(Defined(first.into(), name == "elifdef")),
        "if" | "elif" => {
            let test = match args {
                ["0"] => Constant(false),
                ["1"] => Constant(true),
                ["!", "defined", id] | ["!", "defined", "(", id, ")"] => {
                    Defined((*id).into(), false)
                }
                ["defined", id] | ["defined", "(", id, ")"] => Defined((*id).into(), true),
                _ => Unknown,
            };
            if name == "if" {
                Start(test)
            } else {
                Alternative(test)
            }
        }
        "else" => Alternative(Else),
        "endif" => End,
        "include" => Simple(match args {
            [s] if s.starts_with('"') && s.ends_with('"') && s.len() > 2 => {
                Local(s[1..s.len() - 1].into())
            }
            [s] if s.starts_with('<') && s.ends_with('>') => System,
            _ => Unsupported(format!("cannot resolve #include {}", args.join(" "))),
        }),
        "pragma" if args == ["once"] => Simple(Once),
        "pragma" => Simple(Barrier),
        "define" => {
            // A replacement like "STR(" can start stringification without a
            // visible argument list at the call site.
            if !matches!(mode, Mode::Expand) {
                let mut depth = 0;
                for &arg in args {
                    match arg {
                        "(" => depth += 1,
                        ")" => depth -= 1,
                        _ => {}
                    }
                    if depth < 0 {
                        break;
                    }
                }
                if depth != 0 {
                    return Simple(Unsupported(format!(
                        "cannot safely compress unbalanced replacement for {first}"
                    )));
                }
            }
            Simple(Define(first.into()))
        }
        "undef" => Simple(Undef(first.into())),
        "include_next" | "import" | "embed" => Simple(Unsupported(format!("unsupported #{name}"))),
        _ => Simple(Text),
    }
}

pub(crate) fn significant(items: &[Item]) -> impl Iterator<Item = &Item> {
    items
        .iter()
        .filter(|item| !matches!(item.kind, Kind::Trivia))
}

fn guard_name(items: &[Item]) -> Option<String> {
    let mut body = significant(items);
    let Kind::Conditional(arms, _) = &body.next()?.kind else {
        return None;
    };
    let [arm] = arms.as_slice() else { return None };
    let Test::Defined(name, false) = &arm.test else {
        return None;
    };
    let Kind::Define(id) = &significant(&arm.items).next()?.kind else {
        return None;
    };
    (body.next().is_none() && name == id).then(|| name.clone())
}

#[derive(Clone, Copy)]
pub(crate) enum Mode {
    Expand,
    ExpandCompressed,
    CompressOnly,
}

// A partly read conditional, with its enclosing sequence saved until #endif.
struct Conditional {
    parent: Vec<Item>,
    line: usize,
    arms: Vec<Arm>,
}

pub(crate) fn parse(source: &str, mode: Mode) -> Result<File> {
    let compress = !matches!(mode, Mode::Expand);
    let input = Input::new(source);
    let mut out = String::with_capacity(source.len());
    let mut fmt = Compressor::default();
    let mut items: Vec<Item> = Vec::new();
    let mut stack: Vec<Conditional> = Vec::new();
    let mut identifiers = Vec::new();
    let mut tokens = Vec::new();
    let mut pos = 0;
    let mut line = 1;
    while pos < input.text.len() {
        let start = pos;
        let row = line;
        input
            .line(&mut pos, &mut tokens)
            .map_err(|err| anyhow::anyhow!("line {row}: {err}"))?;
        let raw = input.raw(start..pos);
        line += raw.bytes().filter(|&b| b == b'\n').count();
        let word = |t: &Span| &input.text[t.clone()];
        let directive = tokens
            .first()
            .is_some_and(|t| matches!(word(t), "#" | "%:"));
        let mut barrier = false;
        let mut location = None;
        for token in &tokens {
            let s = word(token);
            match s {
                "__FILE__" | "__LINE__" | "__BASE_FILE__" | "__INCLUDE_LEVEL__"
                | "__has_include" | "__has_include_next" => {
                    location = Some(s);
                }
                "_Pragma" | "__pragma" => barrier = true,
                _ if s.starts_with("TX") => identifiers.push(s.to_owned()),
                _ => {}
            }
        }
        if compress && directive {
            fmt.directive(&mut out);
            if let Some(last) = items.last_mut() {
                last.span.end = out.len();
            }
        }
        let offset = out.len();
        if !compress || directive {
            out.push_str(raw);
        } else {
            fmt.code(&input, &tokens, &mut out);
        }
        let span = offset..out.len();
        let mut kind = if directive {
            classify(&tokens[1..].iter().map(word).collect::<Vec<_>>(), mode)
        } else if barrier {
            Line::Simple(Kind::Barrier)
        } else if tokens.is_empty() {
            Line::Simple(Kind::Trivia)
        } else {
            Line::Simple(Kind::Text)
        };
        if let Some(name) = location {
            let msg = format!("unsupported location-dependent {name}");
            if matches!(kind, Line::Simple(_)) {
                kind = Line::Simple(Kind::Unsupported(msg));
            } else {
                bail!("line {row}: {msg}");
            }
        }
        if matches!(mode, Mode::CompressOnly) {
            if let Line::Simple(Kind::Unsupported(msg)) = &kind {
                bail!("line {row}: {msg}");
            }
            continue;
        }
        match kind {
            Line::Simple(kind) => {
                if span.is_empty() {
                    continue;
                }
                if let Some(Item {
                    span: prev,
                    kind: old,
                    ..
                }) = items.last_mut()
                    && matches!(
                        (&*old, &kind),
                        (Kind::Text, Kind::Text) | (Kind::Trivia, Kind::Trivia)
                    )
                {
                    prev.end = span.end;
                } else {
                    items.push(Item {
                        span,
                        line: row,
                        kind,
                    });
                }
            }
            Line::Start(test) => {
                let arm = Arm {
                    directive: span,
                    test,
                    items: Vec::new(),
                };
                stack.push(Conditional {
                    parent: std::mem::take(&mut items),
                    line: row,
                    arms: vec![arm],
                });
            }
            Line::Alternative(test) => {
                let Some(Conditional { arms, .. }) = stack.last_mut() else {
                    bail!("line {row}: unexpected branch")
                };
                let prev = arms.last_mut().unwrap();
                ensure!(
                    !matches!(prev.test, Test::Else),
                    "line {row}: branch after #else"
                );
                prev.items = std::mem::take(&mut items);
                arms.push(Arm {
                    directive: span,
                    test,
                    items: Vec::new(),
                });
            }
            Line::End => {
                let Some(Conditional {
                    mut parent,
                    line: first,
                    mut arms,
                }) = stack.pop()
                else {
                    bail!("line {row}: unexpected #endif")
                };
                arms.last_mut().unwrap().items = items;
                parent.push(Item {
                    line: first,
                    span: arms[0].directive.start..span.end,
                    kind: Kind::Conditional(arms, span),
                });
                items = parent;
            }
        }
    }
    if let Some(Conditional { line: row, .. }) = stack.last() {
        bail!("line {row}: missing #endif");
    }
    let guard = guard_name(&items);
    Ok(File {
        source: out,
        items,
        guard,
        identifiers,
    })
}
