use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

use crate::{
    compressor::{self, CompressorState},
    parser::{Include, classify_include, parse_source},
    resolver::{FileResolver, normalize_path},
};

use anyhow::{Result, bail};

/// Options for the expansion.
#[derive(Default)]
pub struct ExpandOptions {
    /// Whether to apply semantic-safe code compression.
    pub compress: bool,
}

// ── Preproc context types ───────────────────────────────────────────────────

/// A token sequence extracted from a preprocessor conditional directive,
/// used for structural equivalence comparison.
type Subject = Vec<String>;

/// A single level in the preprocessor conditional context stack.
#[derive(Debug, Clone, Hash, PartialEq, Eq)]
enum PreprocDirective {
    If(Subject),
    Ifdef(Subject),
    Ifndef(Subject),
    Elif(Subject),
    Elifdef(Subject),
    Elifndef(Subject),
    Else,
}

/// The current preprocessing context at some point in the source — a stack of
/// enclosing conditional directives.
///
/// Together with the file path this forms the dedup key for completed
/// expansions (see `ExpandState::completed`). The context deliberately tracks
/// *only* the conditional-directive structure — it does not observe
/// `#define`/`#undef`. Two `#ifdef FOO` regions are therefore treated as one
/// context even when a `#undef FOO` followed by a re-`#define FOO` between
/// them changes the macro's meaning. That is an accepted trade-off: tracking
/// macro state would make the key unbounded, and the common same-context case
/// still dedups correctly.
#[derive(Debug, Clone, Hash, PartialEq, Eq, Default)]
struct PreprocContext(Vec<PreprocDirective>);

// ── Subject extraction from tree-sitter nodes ───────────────────────────────

/// Extract the subject token sequence from a preprocessor conditional node.
fn extract_subject(node: &tree_sitter::Node, source: &str) -> Subject {
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        let kind = child.kind();

        match kind {
            "preproc_directive" | "preproc_else" | "preproc_elif" | "preproc_elifdef" => continue,
            _ => {}
        }

        if let Ok(text) = child.utf8_text(source.as_bytes())
            && (text.trim().starts_with('#') || text.trim().is_empty())
        {
            continue;
        }

        let mut tokens: Subject = Vec::new();
        collect_leaf_tokens(&child, source, &mut tokens);
        if !tokens.is_empty() {
            return tokens;
        }
    }
    Subject::new()
}

/// The keyword token that opens a conditional directive (`#ifdef`, `#ifndef`,
/// `#elifdef`, `#elifndef`), with all whitespace folded out.
///
/// tree-sitter aliases `#ifdef` and `#ifndef` onto the *same* `preproc_ifdef`
/// node kind (and `#elifdef`/`#elifndef` onto `preproc_elifdef`), so the variant
/// has to be recovered from the leading token. Without this, `#ifdef X` and
/// `#ifndef X` would collapse into one preprocessing context and the second
/// branch would silently lose its includes.
fn conditional_keyword(node: &tree_sitter::Node, source: &str) -> Option<String> {
    let keyword = node.child(0)?;
    if keyword.child_count() != 0 {
        return None;
    }
    let text = keyword.utf8_text(source.as_bytes()).ok()?;
    Some(text.split_whitespace().collect())
}

/// Whether a `preproc_call` node is a `#pragma once`.
///
/// Matched structurally (`#pragma` + `once`) instead of comparing the node's
/// whole text, so that `#pragma once // comment`, `#pragma\tonce` and
/// `#  pragma  once` are all recognised — a text comparison misses all three.
fn is_pragma_once(node: &tree_sitter::Node, source: &str) -> bool {
    let (Some(directive), Some(argument)) = (
        node.child_by_field_name("directive"),
        node.child_by_field_name("argument"),
    ) else {
        return false;
    };

    let (Ok(directive), Ok(argument)) = (
        directive.utf8_text(source.as_bytes()),
        argument.utf8_text(source.as_bytes()),
    ) else {
        return false;
    };

    // A trailing comment lives inside the argument token, so only its first
    // token is significant.
    directive.split_whitespace().collect::<String>() == "#pragma"
        && argument.split_whitespace().next() == Some("once")
}

/// Collect all non-empty, non-`#` leaf token texts from a subtree.
fn collect_leaf_tokens(node: &tree_sitter::Node, source: &str, tokens: &mut Subject) {
    if node.child_count() == 0 {
        if let Ok(text) = node.utf8_text(source.as_bytes()) {
            let t = text.trim();
            if !t.is_empty() && !t.starts_with('#') {
                tokens.push(t.to_string());
            }
        }
        return;
    }

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if child.child_count() > 0 {
            collect_leaf_tokens(&child, source, tokens);
        } else if let Ok(text) = child.utf8_text(source.as_bytes()) {
            let t = text.trim();
            if !t.is_empty() && !t.starts_with('#') {
                tokens.push(t.to_string());
            }
        }
    }
}

/// Whether a file is protected against double inclusion by an idempotence
/// guard — either a top-level `#pragma once`, or a leading top-level `#ifndef`
/// whose body starts with a `#define` (the classic include-guard idiom).
///
/// Guarded files are safe to include twice: the guard makes the second
/// inclusion expand to nothing, so re-entering one while it is already on the
/// recursion stack is a no-op, not a cycle.
fn has_include_guard(tree: &tree_sitter::Tree, source: &str) -> bool {
    let root = tree.root_node();
    let mut cursor = root.walk();

    // `#pragma once` guards the whole file wherever it appears at top level.
    // For the classic guard only the *first* top-level directive matters.
    let mut first_directive: Option<tree_sitter::Node> = None;

    for child in root.children(&mut cursor) {
        let kind = child.kind();
        if kind == "preproc_call" && is_pragma_once(&child, source) {
            return true;
        }
        if compressor::is_preproc_directive(kind) && first_directive.is_none() {
            first_directive = Some(child);
        }
    }

    if let Some(first) = first_directive
        && first.kind() == "preproc_ifdef"
        && conditional_keyword(&first, source).as_deref() == Some("#ifndef")
    {
        return ifndef_body_starts_with_define(&first);
    }
    false
}

/// Whether the body of a `#ifndef` directive starts with a `#define` — the
/// classic include-guard idiom.
///
/// tree-sitter nests the whole guarded body (the `#define`, the contents and
/// the closing `#endif`) *inside* the `preproc_ifdef` node, so the `#define` is
/// not a top-level sibling; it is recovered here as the first body item.
fn ifndef_body_starts_with_define(guard: &tree_sitter::Node) -> bool {
    let mut cursor = guard.walk();
    let children: Vec<tree_sitter::Node> = guard.children(&mut cursor).collect();

    // children[0] is the `#ifndef` keyword and children[1] the macro name
    // (`identifier`); the body starts at index 2. Skip any leading comments.
    for child in children.iter().skip(2) {
        match child.kind() {
            "comment" => continue,
            "preproc_def" => return true,
            _ => return false,
        }
    }
    false
}

// ── ExpandState ─────────────────────────────────────────────────────────────

struct ExpandState<'a> {
    /// Files that have been fully expanded in a given context.
    ///
    /// The key is `(path, PreprocContext)`, where the context covers only the
    /// conditional-directive stack (see [`PreprocContext`]) — macro state from
    /// `#define`/`#undef` is deliberately not part of the key.
    completed: HashSet<(PathBuf, PreprocContext)>,
    /// Files currently on the recursion stack (for cycle detection).
    expanding: HashSet<PathBuf>,
    /// Files protected against double inclusion by an idempotence guard
    /// (`#pragma once`, or a leading `#ifndef`/`#define` pair). Re-entering one
    /// of these while it is already on the recursion stack is a no-op rather
    /// than a cycle error.
    guarded: HashSet<PathBuf>,
    /// Parsed tree-sitter trees cached by file path.
    tree_cache: HashMap<PathBuf, tree_sitter::Tree>,
    resolver: &'a dyn FileResolver,
}

impl<'a> ExpandState<'a> {
    fn new(resolver: &'a dyn FileResolver) -> Self {
        Self {
            completed: HashSet::new(),
            expanding: HashSet::new(),
            guarded: HashSet::new(),
            tree_cache: HashMap::new(),
            resolver,
        }
    }
}

// ── Public API ──────────────────────────────────────────────────────────────

/// Expand an entry file by recursively inlining its `#include` dependencies.
pub fn expand(
    entry_path: &Path,
    entry_source: &str,
    resolver: &dyn FileResolver,
    opts: &ExpandOptions,
) -> Result<String> {
    let mut state = ExpandState::new(resolver);
    let ctx = PreprocContext::default();
    expand_recursive(entry_path, entry_source, &ctx, &mut state, opts.compress)
}

// ── Core recursive expansion ────────────────────────────────────────────────

fn expand_recursive(
    path: &Path,
    source: &str,
    parent_context: &PreprocContext,
    state: &mut ExpandState,
    compress: bool,
) -> Result<String> {
    // AST cache: avoid re-parsing the same file more than once. The tree is
    // needed *before* cycle detection, because deciding whether a file carries
    // an idempotence guard requires the AST.
    let tree = if let Some(cached) = state.tree_cache.get(path) {
        cached.clone()
    } else {
        let tree = parse_source(source)?;
        state.tree_cache.insert(path.to_owned(), tree.clone());
        tree
    };

    // Determine idempotence protection (`#pragma once` / include guard).
    let is_guarded = has_include_guard(&tree, source);

    // Cycle detection
    if !state.expanding.insert(path.to_owned()) {
        // A guarded file re-entered while already on the stack is a no-op: the
        // guard guarantees the second inclusion expands to nothing, so skipping
        // it matches the preprocessor's behaviour. A real (unguarded) cycle is
        // still an error.
        if state.guarded.contains(path) {
            return Ok(String::new());
        }
        let mut cycle_participants: Vec<_> = state.expanding.iter().cloned().collect();
        cycle_participants.push(path.to_owned());
        bail!(
            "circular dependency detected: {}",
            cycle_participants
                .iter()
                .map(|p| format!("{}", p.display()))
                .collect::<Vec<_>>()
                .join(" -> ")
        );
    }

    if is_guarded {
        state.guarded.insert(path.to_owned());
    }

    let mut output = String::with_capacity(source.len());
    let mut byte_pos = 0;
    let mut cs = compress.then(|| CompressorState::new(source.len() / 2));
    let mut cp = parent_context.0.clone();
    let mut saved_depths = Vec::new();
    let mut cursor = tree.walk();

    // ── DFS walk ──────────────────────────────────────────────────────────

    loop {
        let node = cursor.node();
        let node_start = node.start_byte();
        let node_end = node.end_byte();

        let mut skip_children = false;

        match node.kind() {
            // ── #include ──────────────────────────────────────────────
            "preproc_include" => {
                skip_children = true;
                // One gap emission call — only needed in uncompressed mode.
                if !compress && node_start > byte_pos {
                    output.push_str(&source[byte_pos..node_start]);
                }

                // When a preproc_include node is the body of a compound
                // directive, the compressor inserts `\n` via enter_preproc
                // before entering children. Since we skip children of
                // include nodes, simulate that newline here.
                if let Some(ref mut cs) = cs {
                    cs.ensure_newline();
                }

                let ctx = PreprocContext(cp.clone());
                match classify_include(&node, source) {
                    Some(Include::Local(inc_path)) => {
                        // Normalise before the path is used for anything: the
                        // dedup key below, the cycle-detection set, the parse
                        // cache, and the `includer_path` handed to recursive
                        // calls all compare paths by value, and `PathBuf`
                        // equality keeps `..`. A frontend that can only join
                        // lexically would otherwise treat two spellings of one
                        // header as two different files.
                        let inc_path = normalize_path(&state.resolver.resolve(path, inc_path)?);
                        let key = (inc_path.clone(), ctx.clone());
                        if !state.completed.contains(&key) {
                            let content = state.resolver.read_content(&inc_path)?;
                            let expanded =
                                expand_recursive(&inc_path, &content, &ctx, state, compress)?;

                            let out = match cs.as_mut() {
                                Some(cs) => &mut cs.output,
                                None => &mut output,
                            };
                            out.push_str(&expanded);
                            if !expanded.ends_with('\n') {
                                out.push('\n');
                            }
                            state.completed.insert(key);
                        }
                    }
                    Some(Include::System(path)) => {
                        let key = (format!("<{path}>").into(), ctx);
                        if !state.completed.contains(&key) {
                            if let Some(cs) = cs.as_mut() {
                                if let Ok(text) = node.utf8_text(source.as_bytes()) {
                                    cs.emit_directive(text);
                                }
                            } else {
                                output.push_str(&source[node_start..node_end]);
                            }
                            state.completed.insert(key);
                        }
                    }
                    None => {
                        // A non-string include (`#include MACRO`,
                        // `#include STR(HEADER)`, …) is left to the user's own
                        // preprocessing. Keep the line verbatim — like a system
                        // include — instead of silently dropping it.
                        if let Some(cs) = cs.as_mut() {
                            if let Ok(text) = node.utf8_text(source.as_bytes()) {
                                cs.emit_directive(text);
                            }
                        } else {
                            output.push_str(&source[node_start..node_end]);
                        }
                    }
                }

                // Advance past the include line — only needed in uncompressed
                // mode (compressed mode never emits it for local includes,
                // and handles system includes in the seen-or-not branch above).
                if !compress {
                    byte_pos = node_end;
                }
            }

            // ── #pragma once — strip entirely ─────────────────────────
            "preproc_call" => {
                if is_pragma_once(&node, source) {
                    skip_children = true;
                    if !compress {
                        // Flush whatever precedes the directive before jumping
                        // past it — otherwise everything between the previous
                        // stripped directive and this one is silently dropped.
                        if node_start > byte_pos {
                            output.push_str(&source[byte_pos..node_start]);
                        }
                        byte_pos = node_end;
                    }
                }
                // Other preproc_call nodes (#define, #undef, etc.)
                // fall through — children are entered naturally and
                // leaf texts emitted by `_ =>`.
            }

            // ── Compound conditional directives ───────────────────────
            //
            // There is no `preproc_ifndef` node kind: tree-sitter reports both
            // `#ifdef` and `#ifndef` as `preproc_ifdef`, so the variant has to
            // come from the keyword token.
            "preproc_ifdef" => {
                let subject = extract_subject(&node, source);
                let directive = if conditional_keyword(&node, source).as_deref() == Some("#ifndef")
                {
                    PreprocDirective::Ifndef(subject)
                } else {
                    PreprocDirective::Ifdef(subject)
                };
                cp.push(directive);
                saved_depths.push(cp.len());
            }
            "preproc_if" => {
                cp.push(PreprocDirective::If(extract_subject(&node, source)));
                saved_depths.push(cp.len());
            }

            // ── Alternative branches (just push; parent stays on stack) ─
            "preproc_else" => {
                cp.push(PreprocDirective::Else);
            }
            "preproc_elif" => {
                cp.push(PreprocDirective::Elif(extract_subject(&node, source)));
            }
            "preproc_elifdef" => {
                let subject = extract_subject(&node, source);
                let directive =
                    if conditional_keyword(&node, source).as_deref() == Some("#elifndef") {
                        PreprocDirective::Elifndef(subject)
                    } else {
                        PreprocDirective::Elifdef(subject)
                    };
                cp.push(directive);
            }

            // ── Everything else (leaf → emit text) ────────────────────
            //
            // Only the compressed path emits leaves individually. The
            // uncompressed path instead splices the source around the ranges it
            // drops: `byte_pos` is advanced past a stripped directive and
            // everything else is appended verbatim, either by the gap flush in
            // the arms above or by the final flush at the end of the walk.
            _ => {
                if node.child_count() == 0
                    && node.kind() != "comment"
                    && let Some(ref mut cs) = cs
                {
                    compressor::emit_leaf_token(cs, &node, &cursor, source);
                }
            }
        }

        // Enter children (skip nodes we've fully handled at this level)
        if !skip_children && cursor.goto_first_child() {
            if let Some(ref mut cs) = cs
                && compressor::is_preproc_directive(node.kind())
            {
                cs.enter_preproc_directive();
                if compressor::is_compound_directive(node.kind()) {
                    cs.enter_compound_directive();
                } else {
                    cs.enter_preproc_child();
                }
            }
            continue;
        }

        // Backtrack
        loop {
            if cursor.goto_next_sibling() {
                if let Some(ref mut cs) = cs {
                    cs.on_next_sibling(&cursor, source);
                }
                break;
            }
            if !cursor.goto_parent() {
                state.expanding.remove(path);
                let result = if compress {
                    cs.unwrap().finish()
                } else {
                    if source.len() > byte_pos {
                        output.push_str(&source[byte_pos..]);
                    }
                    output
                };
                return Ok(result);
            }
            // Exiting a compound directive — truncate everything added
            // inside this block (#ifdef + any #else / #elif branches).
            let parent_kind = cursor.node().kind();
            if matches!(
                parent_kind,
                "preproc_ifdef" | "preproc_ifndef" | "preproc_if"
            ) && let Some(saved) = saved_depths.pop()
            {
                cp.truncate(saved - 1);
            }
            if let Some(ref mut cs) = cs
                && compressor::is_preproc_directive(parent_kind)
            {
                cs.exit_preproc_directive(parent_kind);
            }
        }
    }
}

// ── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resolver::FileResolver;

    struct MockResolver;

    impl FileResolver for MockResolver {
        fn resolve(&self, _includer_path: &Path, include_path: &str) -> Result<PathBuf> {
            match include_path {
                "a.h" => Ok("a.h".into()),
                "b.h" => Ok("b.h".into()),
                _ => bail!("file not found: {include_path}"),
            }
        }
        fn read_content(&self, resolved_path: &Path) -> Result<String> {
            match resolved_path.to_string_lossy().as_ref() {
                "a.h" => Ok("int a = 1;\n".into()),
                "b.h" => Ok("int b = 2;\n".into()),
                _ => bail!("file not found: {}", resolved_path.display()),
            }
        }
    }

    fn expand_default(
        entry: impl AsRef<Path>,
        src: &str,
        resolver: &dyn FileResolver,
    ) -> Result<String> {
        expand(entry.as_ref(), src, resolver, &ExpandOptions::default())
    }

    fn expand_compressed(
        entry: impl AsRef<Path>,
        src: &str,
        resolver: &dyn FileResolver,
    ) -> Result<String> {
        expand(
            entry.as_ref(),
            src,
            resolver,
            &ExpandOptions { compress: true },
        )
    }

    #[test]
    fn test_no_includes() {
        let src = "int main() { return 0; }\n";
        let result = expand_default("main.cpp", src, &MockResolver).unwrap();
        assert_eq!(result, "int main() { return 0; }\n");
    }

    #[test]
    fn test_single_include() {
        let src = "#include \"a.h\"\nint main() { return a; }\n";
        let result = expand_default("main.cpp", src, &MockResolver).unwrap();
        assert!(result.contains("int a = 1;"));
        assert!(result.contains("int main() { return a; }"));
        assert!(!result.contains("#include \"a.h\""));
    }

    #[test]
    fn test_system_include_preserved() {
        let src = "#include <vector>\n#include \"a.h\"\nint main() { return a; }\n";
        let result = expand_default("main.cpp", src, &MockResolver).unwrap();
        assert!(result.contains("#include <vector>"));
        assert!(!result.contains("#include \"a.h\""));
        assert!(result.contains("int a = 1;"));
    }

    #[test]
    fn test_system_include_in_dependency() {
        let src_a = "#include <string>\nint a = 1;\n";
        let result = expand_default("a.h", src_a, &MockResolver).unwrap();
        assert!(result.contains("#include <string>"));
        assert!(result.contains("int a = 1;"));
    }

    #[test]
    fn test_transitive_order() {
        let src_a = "#include \"b.h\"\nint a = b + 1;\n";
        let result = expand_default("a.h", src_a, &MockResolver).unwrap();
        let pos_b = result.find("int b = 2;").unwrap();
        let pos_a = result.find("int a = b + 1;").unwrap();
        assert!(pos_b < pos_a, "dependencies must come first");
    }

    #[test]
    fn test_pragma_once_stripped() {
        let src_a = "#pragma once\nint a = 1;\n";
        let result = expand_default("a.h", src_a, &MockResolver).unwrap();
        assert!(!result.contains("#pragma once"));
        assert!(result.contains("int a = 1;"));
    }

    #[test]
    fn test_expand_with_compression() {
        let src = "#include \"a.h\"\nint main() { return a; }\n";
        let result = expand_compressed("main.cpp", src, &MockResolver).unwrap();
        assert!(result.contains("int a=1;"));
        assert!(result.contains("int main(){return a;}"));
        assert!(!result.contains("#include \"a.h\""));
    }

    // ── Conditional compilation context tests ───────────────────────────

    #[test]
    fn test_same_file_same_context_dedup() {
        let src = "#include \"a.h\"\n#include \"a.h\"\n";
        let result = expand_default("main.cpp", src, &MockResolver).unwrap();
        assert_eq!(result.matches("int a = 1;").count(), 1);
    }

    #[test]
    fn test_include_inside_ifdef() {
        let src = "#ifdef USE_FOO\n#include \"a.h\"\n#endif\nint x;\n";
        let result = expand_default("main.cpp", src, &MockResolver).unwrap();
        assert!(result.contains("#ifdef USE_FOO"));
        assert!(result.contains("int a = 1;"));
        assert!(result.contains("int x;"));
    }

    #[test]
    fn test_same_file_different_contexts() {
        let src = "#ifdef X\n#include \"a.h\"\n#else\n#include \"a.h\"\n#endif\n";
        let result = expand_default("main.cpp", src, &MockResolver).unwrap();
        assert_eq!(
            result.matches("int a = 1;").count(),
            2,
            "a.h must be expanded in both branches"
        );
        assert!(result.contains("#ifdef X\nint a = 1;\n#else\nint a = 1;\n#endif"));
    }

    // ── Compression integration tests ───────────────────────────────────

    #[test]
    fn test_compressed_no_includes() {
        let src = "int main() { return 0; }\n";
        let result = expand_compressed("main.cpp", src, &MockResolver).unwrap();
        assert_eq!(result, "int main(){return 0;}");
    }

    #[test]
    fn test_compressed_with_local_include() {
        let src = "#include \"a.h\"\nint main() { return a; }\n";
        let result = expand_compressed("main.cpp", src, &MockResolver).unwrap();
        assert!(result.contains("int a=1;"));
        assert!(result.contains("int main(){return a;}"));
        assert!(!result.contains("#include \"a.h\""));
    }

    #[test]
    fn test_compressed_system_include() {
        let src = "#include <vector>\n#include \"a.h\"\nint main() { return a; }\n";
        let result = expand_compressed("main.cpp", src, &MockResolver).unwrap();
        assert!(result.contains("#include<vector>") || result.contains("#include <vector>"));
        assert!(result.contains("int a=1;"));
    }

    #[test]
    fn test_compressed_user_defined_literal() {
        let src = "int x = 1_i64;\n";
        let result = expand_compressed("main.cpp", src, &MockResolver).unwrap();
        assert!(
            result.contains("1_i64"),
            "must not break user-defined literal: {result:?}"
        );
    }

    #[test]
    fn test_compressed_ifdef_include() {
        let src = "#ifdef USE_FOO\n#include \"a.h\"\n#endif\nint x;\n";
        let result = expand_compressed("main.cpp", src, &MockResolver).unwrap();
        assert!(result.contains("#ifdef USE_FOO\nint a=1;"));
        assert!(result.contains("int x;"));
    }

    #[test]
    fn test_compressed_object_like_macro_keeps_space() {
        let src = "#define LC (i << 1)\nint x = LC;\n";
        let result = expand_compressed("main.cpp", src, &MockResolver).unwrap();
        assert!(
            result.contains("#define LC ("),
            "object-like macro spacing broken: {result:?}"
        );
        assert!(
            !result.contains("#define LC("),
            "object-like macro became function-like: {result:?}"
        );
    }

    #[test]
    fn test_compressed_function_like_macro_keeps_no_space() {
        let src = "#define LC(i) ((i) << 1)\nint x = LC(2);\n";
        let result = expand_compressed("main.cpp", src, &MockResolver).unwrap();
        assert!(
            result.contains("#define LC("),
            "function-like macro formatting broken: {result:?}"
        );
        assert!(
            !result.contains("#define LC (i)"),
            "function-like macro got false object-like spacing: {result:?}"
        );
    }
}
