//! Plan replacements in source order, then emit only the once markers that
//! some later include actually needs.
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    rc::Rc,
};

use crate::{
    lexer::Span,
    parser::{self, Arm, File, Item, Kind, Test, significant},
    resolver::FileResolver,
};
use anyhow::{Result, bail};

#[derive(Default)]
pub struct ExpandOptions {
    /// Compact ordinary code while preserving preprocessing boundaries.
    pub compress: bool,
}

type FileId = usize;

#[derive(Clone, Default)]
struct Bits(Vec<u64>);

impl Bits {
    fn contains(&self, id: FileId) -> bool {
        self.0
            .get(id / 64)
            .is_some_and(|word| word & (1 << (id % 64)) != 0)
    }

    fn insert(&mut self, id: FileId) {
        if self.0.len() <= id / 64 {
            self.0.resize(id / 64 + 1, 0);
        }
        self.0[id / 64] |= 1 << (id % 64);
    }
}

#[derive(Clone, Default)]
struct State {
    must: Bits,
    may: Bits,
    defined: HashSet<String>,
}

impl State {
    fn mark(&mut self, id: FileId) {
        self.must.insert(id);
        self.may.insert(id);
    }

    // Missing words represent files first discovered on another path.
    fn join(&mut self, other: Self) {
        self.must.0.truncate(other.must.0.len());
        for (a, b) in self.must.0.iter_mut().zip(other.must.0) {
            *a &= b;
        }
        self.may
            .0
            .resize(self.may.0.len().max(other.may.0.len()), 0);
        for (a, b) in self.may.0.iter_mut().zip(other.may.0) {
            *a |= b;
        }
        self.defined.retain(|id| other.defined.contains(id));
    }
}

enum Part {
    Source(FileId, Span),
    Mark(FileId),
    Unless(FileId),
    End,
    Newline,
}

struct Expansion<'a> {
    resolver: &'a dyn FileResolver,
    mode: parser::Mode,
    ids: HashMap<PathBuf, FileId>,
    files: Vec<(PathBuf, Rc<File>)>,
    stack: Vec<FileId>,
    parts: Vec<Part>,
    dynamic: Bits,
}

/// Expand literal local includes, preserving system includes and conditional
/// compilation. Unsupported or unresolved dependencies return a diagnostic.
pub fn expand(
    entry_path: &Path,
    entry_source: &str,
    resolver: &dyn FileResolver,
    opts: &ExpandOptions,
) -> Result<String> {
    let mut expansion = Expansion {
        resolver,
        mode: if opts.compress {
            parser::Mode::ExpandCompressed
        } else {
            parser::Mode::Expand
        },
        ids: HashMap::new(),
        files: Vec::new(),
        stack: Vec::new(),
        parts: Vec::new(),
        dynamic: Bits::default(),
    };
    let entry = expansion.cache(entry_path.to_owned(), entry_source)?;
    expansion.visit(entry, &mut State::default())?;
    Ok(expansion.render())
}

impl Expansion<'_> {
    fn cache(&mut self, path: PathBuf, source: &str) -> Result<FileId> {
        let file = parser::parse(source, self.mode)
            .map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
        let id = self.files.len();
        self.ids.insert(path.clone(), id);
        self.files.push((path, Rc::new(file)));
        Ok(id)
    }

    fn include(&mut self, from: FileId, name: &str, line: usize, state: &mut State) -> Result<()> {
        let path = &self.files[from].0;
        let resolved = self
            .resolver
            .resolve(path, name)
            .map_err(|e| anyhow::anyhow!("{}:{line}: {e:#}", path.display()))?;
        let id = if let Some(&id) = self.ids.get(&resolved) {
            id
        } else {
            let source = self.resolver.read_content(&resolved).map_err(|e| {
                anyhow::anyhow!("{}:{line}: {}: {e:#}", path.display(), resolved.display())
            })?;
            self.cache(resolved, &source)?
        };
        if state.must.contains(id)
            || self.files[id]
                .1
                .guard
                .as_ref()
                .is_some_and(|g| state.defined.contains(g))
        {
            return Ok(());
        }
        if let Some(start) = self.stack.iter().position(|&f| f == id) {
            let chain = self.stack[start..]
                .iter()
                .chain([&id])
                .map(|&i| self.files[i].0.display().to_string())
                .collect::<Vec<_>>()
                .join(" -> ");
            bail!(
                "{}:{line}: circular dependency detected: {chain}",
                self.files[from].0.display()
            );
        }

        if state.may.contains(id) {
            self.dynamic.insert(id);
            self.parts.push(Part::Unless(id));
            // The body and its transitive includes run only on the unmarked path.
            let mut skipped = state.clone();
            skipped.mark(id);
            state.may.0[id / 64] &= !(1 << (id % 64));
            self.visit(id, state)?;
            state.join(skipped);
            self.parts.push(Part::End);
        } else {
            self.visit(id, state)?;
        }
        self.parts.push(Part::Newline);
        Ok(())
    }

    fn visit(&mut self, id: FileId, state: &mut State) -> Result<()> {
        let file = Rc::clone(&self.files[id].1);
        self.stack.push(id);
        self.walk(id, &file.items, state)?;
        self.stack.pop();
        Ok(())
    }

    fn walk(&mut self, id: FileId, items: &[Item], state: &mut State) -> Result<()> {
        for item in items {
            match &item.kind {
                Kind::Once => {
                    state.mark(id);
                    self.parts.push(Part::Mark(id));
                    continue;
                }
                Kind::Local(name) => {
                    self.include(id, name, item.line, state)?;
                    continue;
                }
                Kind::Conditional(arms, end) => {
                    self.conditional(id, arms, end, state)?;
                    continue;
                }
                Kind::Unsupported(reason) => {
                    bail!("{}:{}: {reason}", self.files[id].0.display(), item.line)
                }
                Kind::Define(name) => {
                    state.defined.insert(name.clone());
                }
                Kind::Undef(name) => {
                    state.defined.remove(name);
                }
                Kind::System | Kind::Barrier => state.defined.clear(),
                Kind::Text | Kind::Trivia => {}
            }
            self.parts.push(Part::Source(id, item.span.clone()));
        }
        Ok(())
    }

    fn conditional(
        &mut self,
        id: FileId,
        arms: &[Arm],
        end: &Span,
        state: &mut State,
    ) -> Result<()> {
        // Factoring before recursion avoids expanding the same subtree 2^n
        // times. Retain unknown expressions: evaluating them can have effects.
        let pure = arms.iter().all(|a| !matches!(a.test, Test::Unknown));
        if let Some((name, line)) = common_include(arms) {
            if !pure {
                for arm in arms {
                    self.parts.push(Part::Source(id, arm.directive.clone()));
                }
                self.parts.push(Part::Source(id, end.clone()));
            }
            return self.include(id, name, line, state);
        }

        let begin = self.parts.len();
        let mut remaining = Some(std::mem::take(state));
        let mut joined: Option<State> = None;
        for arm in arms {
            self.parts.push(Part::Source(id, arm.directive.clone()));
            let Some(mut input) = remaining.take() else {
                continue;
            };
            let test = match &arm.test {
                Test::Constant(b) => Some(*b),
                Test::Else => Some(true),
                Test::Defined(name, positive) if input.defined.contains(name) => Some(*positive),
                _ => None,
            };
            if test != Some(true) {
                let mut other = input.clone();
                if let Test::Defined(name, false) = &arm.test {
                    other.defined.insert(name.clone());
                }
                remaining = Some(other);
            }
            if test == Some(false) {
                continue;
            }
            if let Test::Defined(name, true) = &arm.test {
                input.defined.insert(name.clone());
            }
            self.walk(id, &arm.items, &mut input)?;
            if let Some(total) = &mut joined {
                total.join(input)
            } else {
                joined = Some(input)
            }
        }
        // Without an exhaustive else the path taking no arm also reaches here.
        *state = match (joined, remaining) {
            (Some(mut a), Some(b)) => {
                a.join(b);
                a
            }
            (Some(a), None) | (None, Some(a)) => a,
            (None, None) => unreachable!(),
        };
        if pure && self.parts.len() == begin + arms.len() {
            self.parts.truncate(begin);
        } else {
            self.parts.push(Part::Source(id, end.clone()));
        }
        Ok(())
    }

    fn render(self) -> String {
        let identifiers: HashSet<_> = self
            .files
            .iter()
            .flat_map(|(_, file)| file.identifiers.iter().map(String::as_str))
            .collect();
        let mut names = (0usize..)
            .map(|i| format!("TX{i}"))
            .filter(|s| !identifiers.contains(s.as_str()));
        let guards: HashMap<_, _> = (0..self.files.len())
            .filter(|&i| self.dynamic.contains(i))
            .zip(&mut names)
            .collect();
        let mut out = String::new();
        for part in self.parts {
            match part {
                Part::Source(id, span) => out.push_str(&self.files[id].1.source[span]),
                Part::Mark(id) => {
                    if let Some(name) = guards.get(&id) {
                        newline(&mut out);
                        out.push_str("#define ");
                        out.push_str(name);
                        out.push('\n');
                    }
                }
                Part::Unless(id) => {
                    newline(&mut out);
                    out.push_str("#ifndef ");
                    out.push_str(&guards[&id]);
                    out.push('\n');
                }
                Part::End => {
                    newline(&mut out);
                    out.push_str("#endif\n");
                }
                Part::Newline => newline(&mut out),
            }
        }
        out
    }
}

fn newline(out: &mut String) {
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
}

fn common_include(arms: &[Arm]) -> Option<(&str, usize)> {
    if !matches!(arms.last()?.test, Test::Else) {
        return None;
    }
    let mut common = None;
    for arm in arms {
        let mut body = significant(&arm.items);
        let item = body.next()?;
        let Kind::Local(name) = &item.kind else {
            return None;
        };
        if body.next().is_some() || common.is_some_and(|(other, _)| other != name) {
            return None;
        }
        common.get_or_insert((name.as_str(), item.line));
    }
    common
}
