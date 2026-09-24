use tree_sitter::Tree;

// ── CompressorState: reusable compression state machine ─────────────────────

/// Reusable state machine for compressing C/C++ token output during a
/// tree-sitter tree walk.
pub struct CompressorState {
    pub output: String,
    prev_last: Option<char>,
    compound_depth: usize,
    /// Whether the newline that separates the enclosing compound directive's
    /// header (`#ifdef FOO`) from its body still has to be emitted.
    pending_body_newline: bool,
}

impl CompressorState {
    pub fn new(capacity: usize) -> Self {
        Self {
            output: String::with_capacity(capacity),
            prev_last: None,
            compound_depth: 0,
            pending_body_newline: false,
        }
    }

    /// Ensure the output ends with a newline (used when a skipped preproc
    /// node would have triggered `enter_preproc_directive` in the compressor).
    pub fn ensure_newline(&mut self) {
        if !self.output.is_empty() && !self.output.ends_with('\n') {
            self.output.push('\n');
            self.prev_last = None;
        }
    }

    /// Ensure the output ends with a space (used after `#define` macro
    /// names to separate them from the replacement text).
    pub fn ensure_trailing_space(&mut self) {
        if self.prev_last != Some(' ') {
            self.output.push(' ');
            self.prev_last = Some(' ');
        }
    }

    /// Emit a single token, applying identifier-spacing rules.
    ///
    /// Set `skip_space_before` to `true` to suppress the identifier-space
    /// insertion for the current token (used for `literal_suffix` inside a
    /// `user_defined_literal` node, where `123_km` must remain `123_km`).
    pub fn emit_token(&mut self, text: &str, skip_space_before: bool) {
        if let Some(ch) = text.chars().next() {
            if !skip_space_before
                && let Some(prev) = self.prev_last
                && is_ident_char(prev)
                && is_ident_char(ch)
            {
                self.output.push(' ');
            }
            self.output.push_str(text);
            self.prev_last = text.chars().last();
        }
    }

    /// Emit a token that opens a preprocessor directive line (`#include`,
    /// `#endif`, `#pragma`, …), making sure it starts on a fresh line.
    ///
    /// Whether a token opens a directive is decided by the caller from the node
    /// kind (see `opens_preproc_line`) and not from the token text: inside a
    /// directive argument a leading `#` is the stringize operator and must be
    /// left where it is.
    pub fn emit_directive(&mut self, text: &str) {
        if !self.output.is_empty() && !self.output.ends_with('\n') {
            self.output.push('\n');
        }
        self.emit_token(text, false);
    }

    /// Called before entering any preproc directive node.
    pub fn enter_preproc_directive(&mut self) {
        self.ensure_newline();
    }

    /// Called when entering a compound preproc directive (#ifdef, #if).
    pub fn enter_compound_directive(&mut self) {
        self.compound_depth += 1;
        self.pending_body_newline = true;
    }

    /// Called after `goto_next_sibling` inside a compound preproc directive, to
    /// separate the directive header (`#ifdef FOO`) from its body.
    ///
    /// Whether the sibling is body content is decided from the grammar's field
    /// names, not by counting siblings. In every conditional rule the body is
    /// the unfielded `repeat(...)`, while the header's own parts are fielded
    /// (`condition`, `name`, `parameters`, `value`, `alternative`). A counting
    /// scheme gets this wrong whenever the condition is a bare identifier — a
    /// leaf, so it is never counted — and whenever the directive carries a
    /// non-leaf sub-element such as a macro's `parameters`.
    pub fn on_next_sibling(&mut self, cursor: &tree_sitter::TreeCursor, source: &str) {
        if !self.pending_body_newline || self.compound_depth == 0 {
            return;
        }

        let node = cursor.node();

        // Bare tokens (`#endif`, `;`, …) are leaves and never need a separator
        // of their own.
        if node.child_count() == 0 {
            return;
        }

        // A fielded child belongs to the directive's own syntax, not its body.
        if cursor.field_name().is_some() {
            return;
        }

        // A nested directive opens its own line through `emit_directive`.
        if node
            .utf8_text(source.as_bytes())
            .is_ok_and(|text| text.starts_with('#'))
        {
            return;
        }

        self.ensure_newline();
        self.pending_body_newline = false;
    }

    /// Called when exiting a preproc directive (via goto_parent).
    pub fn exit_preproc_directive(&mut self, kind: &str) {
        self.ensure_newline();
        self.prev_last = None;
        if is_compound_directive(kind) {
            self.compound_depth = self.compound_depth.saturating_sub(1);
        }
        self.pending_body_newline = false;
    }

    /// Called after `enter_preproc_directive` for any preproc directive that
    /// lives inside a compound block (including `#else`, `#elif`), so that
    /// `on_next_sibling` can separate its header from its body.
    pub fn enter_preproc_child(&mut self) {
        if self.compound_depth > 0 {
            self.pending_body_newline = true;
        }
    }

    /// Consume and return the compressed output.
    pub fn finish(self) -> String {
        self.output
    }
}

pub(crate) fn emit_leaf_token(
    st: &mut CompressorState,
    node: &tree_sitter::Node,
    cursor: &tree_sitter::TreeCursor,
    source: &str,
) {
    if node.kind() == "comment" {
        return;
    }

    if let Ok(text) = node.utf8_text(source.as_bytes())
        && !text.is_empty()
    {
        if opens_preproc_line(node.kind()) {
            st.emit_directive(text);
        } else {
            st.emit_token(text, node.kind() == "literal_suffix");
        }

        // `#define FOO …` needs a separating space after the macro name so
        // object-like macros do not become function-like macros. A macro with
        // no replacement list at all (`#define GUARD`) needs none.
        if cursor.field_name() == Some("name")
            && let Some(parent) = node.parent()
            && parent.kind() == "preproc_def"
            && parent.child_by_field_name("value").is_some()
        {
            st.ensure_trailing_space();
        }
    }
}

// ── Public API ──────────────────────────────────────────────────────────────

/// Compress C/C++ source code while preserving semantic correctness.
///
/// Rules:
/// - Discard comments (AST node kind `"comment"`).
/// - Insert a space between two adjacent identifier-like tokens
///   (last char and first char are both `[a-zA-Z0-9_]`).
/// - Concatenate symbols directly without added spaces.
/// - Force `'\n'` around every `preproc_*` directive line, and put a compound
///   directive's body on its own line below the header.
pub fn compress(tree: &Tree, source: &str) -> String {
    let mut st = CompressorState::new(source.len() / 2);
    let mut cursor = tree.walk();

    loop {
        let node = cursor.node();
        let is_leaf = node.child_count() == 0;

        if is_leaf {
            emit_leaf_token(&mut st, &node, &cursor, source);
        }

        // Children are entered as usual — including the ones whose text is
        // dropped — so that enter/exit_preproc_directive stay balanced on the
        // way back up the tree.
        if cursor.goto_first_child() {
            if is_preproc_directive(node.kind()) {
                st.enter_preproc_directive();
                if is_compound_directive(node.kind()) {
                    st.enter_compound_directive();
                } else {
                    st.enter_preproc_child();
                }
            }
            continue;
        }

        loop {
            if cursor.goto_next_sibling() {
                st.on_next_sibling(&cursor, source);
                break;
            }
            if !cursor.goto_parent() {
                return st.finish();
            }
            if is_preproc_directive(cursor.node().kind()) {
                st.exit_preproc_directive(cursor.node().kind());
            }
        }
    }
}

// ── Node-kind predicates ────────────────────────────────────────────────────

/// Whether a token opens a preprocessor *directive line* and therefore has to
/// start on a fresh line — `#include`, `#endif`, `#define`, `#pragma`, …
///
/// This is deliberately a node-kind test rather than `text.starts_with('#')`:
/// inside a directive argument `#` and `##` are the stringize and token-paste
/// operators, so `#define STR(x) #x` must keep its replacement list in place.
pub(crate) fn opens_preproc_line(kind: &str) -> bool {
    kind.starts_with('#') || kind == "preproc_directive"
}

/// Top-level preprocessor *directive* nodes — these open a preprocessing
/// line or block.  Sub-element nodes like `preproc_params` and `preproc_arg`
/// live inside a directive and must *not* trigger a separating newline.
fn is_preproc_sub_element(kind: &str) -> bool {
    matches!(kind, "preproc_params" | "preproc_arg" | "preproc_defined")
}

/// Top-level preprocessor directive — any `preproc_*` node that is not
/// a sub-element.
pub(crate) fn is_preproc_directive(kind: &str) -> bool {
    kind.starts_with("preproc_") && !is_preproc_sub_element(kind)
}

/// Whether this directive node is a *compound* directive whose body
/// spans multiple logical lines (e.g. `#ifdef … #endif`).
pub(crate) fn is_compound_directive(kind: &str) -> bool {
    kind == "preproc_ifdef" || kind == "preproc_if"
}

pub(crate) fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

// ── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_source;

    fn compress_source(source: &str) -> String {
        let tree = parse_source(source).unwrap();
        compress(&tree, source)
    }

    #[test]
    fn test_comment_removal() {
        let result = compress_source("int a = 1; // comment\n");
        assert_eq!(result, "int a=1;");
    }

    #[test]
    fn test_multi_line_comment_removal() {
        let result = compress_source("/* block\ncomment */ int a;");
        assert_eq!(result, "int a;");
    }

    #[test]
    fn test_identifier_spacing() {
        let result = compress_source("int main() { return 0; }");
        assert_eq!(result, "int main(){return 0;}");
    }

    #[test]
    fn test_symbol_compaction() {
        let result = compress_source("a + b");
        assert_eq!(result, "a+b");
    }

    #[test]
    fn test_keyword_and_identifier_merged() {
        let result = compress_source("int a = 1;");
        assert_eq!(result, "int a=1;");
    }

    #[test]
    fn test_preproc_newline() {
        let result = compress_source("#include \"foo.h\"\nint a;");
        assert!(
            result.contains("\nint a;") || result.ends_with("\nint a;"),
            "preproc should end with \\n: got {result:?}"
        );
    }

    #[test]
    fn test_multiple_preproc() {
        let src = "#include \"a.h\"\n#include \"b.h\"\nint x;";
        let result = compress_source(src);
        assert!(
            result.contains("\n#include\"b.h\"\n"),
            "each preproc gets \\n"
        );
    }

    #[test]
    fn test_define_preserves_newline() {
        let result = compress_source("#define FOO 42\nint a;");
        assert!(
            result.contains("\nint a;"),
            "define must end with newline: got {result:?}"
        );
    }

    #[test]
    fn test_empty_source() {
        assert_eq!(compress_source(""), "");
    }

    #[test]
    fn test_only_comment() {
        assert_eq!(compress_source("// just a comment\n"), "");
    }

    #[test]
    fn test_preproc_ifdef_block() {
        let src = "#ifdef FOO\nint x;\n#endif\n";
        let result = compress_source(src);
        assert!(result.contains("#endif"), "should contain #endif");
        assert!(
            result.contains("\n#endif"),
            "#endif must be on its own line: got {result:?}"
        );
        assert!(
            result.contains("#ifdef FOO\n"),
            "#ifdef must end with a newline: got {result:?}"
        );
    }

    #[test]
    fn test_preproc_ifdef_body_separated() {
        let src = "#ifdef FOO\nint x;\n#endif\nint y;";
        let result = compress_source(src);
        assert!(result.starts_with("#ifdef"), "{result:?}");
        assert!(
            result.contains("\n#endif"),
            "#endif must start on own line: got {result:?}"
        );
        assert!(
            !result.starts_with("#ifdef FOOint x;#endif"),
            "should NOT have #endif on same line as body"
        );
    }

    #[test]
    fn test_preproc_ifdef_ifndef_adjacent() {
        let src = "#ifdef A\n#endif\n#ifdef B\n#endif\n";
        let result = compress_source(src);
        assert!(
            result.contains("#endif\n#ifdef"),
            "adjacent blocks separated: got {result:?}"
        );
    }

    #[test]
    fn test_preproc_if_else_endif() {
        let src = "#define FLAG 1\n#if defined(FLAG)\nint x;\n#else\nint y;\n#endif\n";
        let result = compress_source(src);
        assert!(result.contains("\n#if"), "open gets newline");
        assert!(result.contains("\n#else"), "else gets newline");
        assert!(result.contains("\n#endif"), "endif gets newline");
        assert!(
            result.contains("#else\nint y;"),
            "#else body must be on its own line: got {result:?}"
        );
    }

    #[test]
    fn test_defines() {
        let src = r#"
#ifndef _GUARD
#define _GUARD
#endif
#define F(op) \
    Some Actions
func();
        "#;
        let result = compress_source(src);
        eprintln!("{result}");
        assert!(
            result.contains("Actions\nfunc"),
            "macro body and normal statement must be separated by newline: got {result:?}"
        );
        assert!(
            result.contains("#ifndef _GUARD\n#define _GUARD"),
            "#ifndef and #define must be separated: got {result:?}"
        );
    }

    #[test]
    fn test_define_backslash_continuation() {
        let src = "#define A(b, c) \\\n    some \\\n    actions\nint main() {}\n";
        let result = compress_source(src);
        assert!(
            result.starts_with("#define A(b,c)"),
            "macro name and params must not be line-separated: got {result:?}"
        );
        assert!(
            !result.contains("#define A\n"),
            "backslash continuation must not be broken: got {result:?}"
        );
    }

    #[test]
    fn test_ifdef_body_compressed() {
        let src = "#ifdef FOO\nint x;\nint y;\n#endif\n";
        let result = compress_source(src);
        assert!(
            result.contains("int x;int y;"),
            "ifdef body should be compressed, not line-separated: got {result:?}"
        );
    }

    #[test]
    fn test_preproc_if_condition() {
        let src = r#"
#if defined(__linux__)
    func1();
#endif

#if 2 > 1
    func2();
#else
    func3();
#endif
        "#;
        let result = compress_source(src);
        eprintln!("{result}");
        assert!(
            result.starts_with("#if defined(__linux__)\nfunc1();\n#endif\n#if 2>1\nfunc2();\n#else\nfunc3();\n#endif"),
            "unexpected output: {result:?}"
        );
    }

    #[test]
    fn test_ifdef_nested() {
        let src = "#ifdef A\n#ifdef B\nint x;\n#endif\n#endif\n";
        let result = compress_source(src);
        assert!(
            result.contains("#ifdef B\n"),
            "inner ifdef on own line: {result:?}"
        );
        assert!(
            result.contains("\n#endif\n#endif"),
            "both endifs separated: {result:?}"
        );
    }

    #[test]
    fn test_include_guard() {
        let src = "#ifndef H\n#define H\nint code;\n#endif\n";
        let result = compress_source(src);
        assert!(
            result.contains("#ifndef H\n#define H"),
            "guard pattern: {result:?}"
        );
    }

    #[test]
    fn test_ifdef_ifdef_block() {
        let src = "#ifdef A\n#ifdef B\nint x;\nint y;\n#endif\n#endif\n";
        let result = compress_source(src);
        assert!(result.contains("int x;int y;"), "body compressed");
    }

    #[test]
    fn test_empty_ifdef_body() {
        let src = "#ifdef A\n#endif\n";
        let result = compress_source(src);
        assert!(
            result.contains("#ifdef A\n#endif"),
            "endif immediately follows"
        );
    }

    #[test]
    fn test_preproc_then_statement() {
        let src = "#include \"h\"\nint x;\n";
        let result = compress_source(src);
        assert!(
            result.contains("\nint x;"),
            "newline between include and code"
        );
    }

    #[test]
    fn test_define_space_after_name() {
        // Object-like macros: space between name and replacement
        let s = compress_source("#define FOO BAR\n");
        assert!(s.contains("FOO BAR"), "#define FOO BAR: {s:?}");
        let s = compress_source("#define FOO\"abc\"\n");
        assert!(s.contains("FOO \"abc\""), "#define FOO\"abc\": {s:?}");
        let s = compress_source("#define FOO (X)\n");
        assert!(s.contains("FOO (X)"), "#define FOO (X): {s:?}");
    }

    #[test]
    fn test_define_function_like_no_false_positive() {
        // Function-like macros: `(` must stay immediately after the name.
        let s = compress_source("#define FOO(x) ((x)+(x))\n");
        assert!(
            !s.contains("FOO (x)"),
            "function-like must not get a space: {s:?}"
        );
        assert!(s.contains("FOO(x)"), "function-like FOO(x): {s:?}");
    }

    #[test]
    fn test_user_defined_literal_no_space() {
        // User-defined literals must not get a space between the literal
        // and its suffix: `123_km` not `123 _km`.
        let s = compress_source("auto x = 123_km;\n");
        assert!(s.contains("123_km"), "user-defined literal broken: {s:?}");
        let s = compress_source("auto y = 1_i64;\n");
        assert!(
            s.contains("1_i64"),
            "user-defined float literal broken: {s:?}"
        );
        let s = compress_source("auto y = 114min;\n");
        assert!(
            s.contains("114min"),
            "literal without '_' prefix broken: {s:?}"
        );
    }

    // ── Directives with a value-less or non-leaf header ─────────────────

    #[test]
    fn test_value_less_define_has_no_trailing_space() {
        // `#define GUARD` has no replacement list, so no separator is needed.
        let s = compress_source("#ifndef H\n#define H\n#endif\n");
        assert!(
            !s.contains("#define H \n"),
            "stray trailing space after macro name: {s:?}"
        );
        assert!(s.contains("#define H\n"), "guard define lost: {s:?}");
    }

    #[test]
    fn test_function_like_define_inside_ifdef_keeps_params() {
        // `preproc_params` is a non-leaf child of the directive. It is *not* the
        // compound directive's body and must not be pushed onto its own line.
        let s = compress_source("#ifdef DBG\n#define dbg(x) ((x))\n#endif\n");
        assert!(
            s.contains("#define dbg(x)"),
            "macro header must stay on one line: {s:?}"
        );
        assert!(
            !s.contains("#define dbg\n"),
            "macro params were split off: {s:?}"
        );
    }

    #[test]
    fn test_function_like_define_in_both_branches() {
        let s = compress_source("#ifdef A\n#define M(x) x\n#else\n#define M(x) 0\n#endif\n");
        assert_eq!(
            s.matches("#define M(x)").count(),
            2,
            "both branches must keep the parameter list: {s:?}"
        );
        assert!(!s.contains("#define M\n"), "params split off: {s:?}");
    }

    #[test]
    fn test_object_like_define_inside_ifdef() {
        let s = compress_source("#ifdef A\n#define Y 5\nint z;\n#endif\n");
        assert!(s.contains("#define Y 5\n"), "define value lost: {s:?}");
        assert!(s.contains("\nint z;"), "body not separated: {s:?}");
    }

    // ── Bare-identifier conditions (the condition is a leaf) ────────────

    #[test]
    fn test_bare_identifier_if_condition() {
        // `#if LOCAL` — the condition is a leaf, so a sibling count would be
        // consumed by the body and the separator would land inside it.
        let s = compress_source("#if LOCAL\nfoo();\n#endif\n");
        assert!(
            s.contains("#if LOCAL\nfoo();"),
            "statement split by a stray newline: {s:?}"
        );
        assert!(!s.contains("foo\n"), "statement split: {s:?}");
    }

    #[test]
    fn test_bare_identifier_elif_condition() {
        let s = compress_source("#if A\na();\n#elif B\nb();\n#endif\n");
        assert!(s.contains("#elif B\nb();"), "elif body split: {s:?}");
    }

    #[test]
    fn test_elifdef_body_on_own_line() {
        // `preproc_elifdef` has no `'\n'` token in the grammar, so the body
        // separator has to come from the compressor.
        let s = compress_source("#if A\na();\n#elifdef B\nb();\n#endif\n");
        assert!(s.contains("#elifdef B\nb();"), "body not separated: {s:?}");
    }

    #[test]
    fn test_elifndef_body_on_own_line() {
        let s = compress_source("#if A\na();\n#elifndef B\nb();\n#endif\n");
        assert!(s.contains("#elifndef B\nb();"), "body not separated: {s:?}");
    }

    // ── `#` and `##` inside directive arguments ────────────────────────

    #[test]
    fn test_stringize_in_replacement_list() {
        // `#` here is the stringize operator, not the start of a directive.
        let s = compress_source("#define STR(x) #x\n");
        assert!(
            s.starts_with("#define STR(x)"),
            "macro header must stay on one line: {s:?}"
        );
        assert_eq!(
            s.matches("#x").count(),
            1,
            "stringize operator must survive: {s:?}"
        );
        assert!(
            !s.contains("\n#x"),
            "replacement list was pushed onto its own line: {s:?}"
        );
    }

    #[test]
    fn test_stringize_object_like_macro() {
        let s = compress_source("#define S #x\n");
        assert!(s.contains("#define S #x"), "stringize broken: {s:?}");
    }

    #[test]
    fn test_stringize_inside_conditional() {
        let s = compress_source("#ifdef A\n#define STR(x) #x\n#endif\n");
        assert!(
            s.contains("#define STR(x)#x"),
            "macro header must stay on one line: {s:?}"
        );
    }

    #[test]
    fn test_stringize_not_at_argument_start() {
        let s = compress_source("#define D(x) foo(#x, x)\n");
        assert!(s.contains("foo(#x, x)"), "stringize broken: {s:?}");
    }

    #[test]
    fn test_token_paste_preserved() {
        let s = compress_source("#define CAT(a, b) a ## b\n");
        assert!(
            s.contains("a ## b") || s.contains("a##b"),
            "token paste broken: {s:?}"
        );
    }

    #[test]
    fn test_no_blank_line_between_directives() {
        let s = compress_source("#ifdef A\n#define X 1\n#else\n#define X 2\n#endif\n");
        assert!(
            !s.contains("\n\n"),
            "stray blank line between directives: {s:?}"
        );
    }
}
