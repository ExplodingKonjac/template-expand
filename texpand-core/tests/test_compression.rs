mod common;
use common::*;

#[test]
fn expand_with_compression() {
    let resolver = FixtureResolver::new([("a.h", "int a = 1; // header\n")]);
    let src = "// entry\n#include \"a.h\"\nint main() { return a; }\n";
    let result = expand_compressed("main.cpp", src, &resolver).unwrap();

    assert!(!result.contains("// entry"));
    assert!(!result.contains("// header"));
    assert!(
        result.contains("int a=1;"),
        "code should be compacted: {result}"
    );
    assert!(result.contains("int main(){return a;}"));
    assert!(!result.contains("#include \"a.h\""));
}

#[test]
fn expand_with_compression_system_include() {
    let resolver = FixtureResolver::new([("a.h", "int a = 1;\n")]);
    let src = "#include <cstdio>\n#include \"a.h\"\nint main() { return a; }\n";
    let result = expand_compressed("main.cpp", src, &resolver).unwrap();

    assert!(
        result.contains("#include<cstdio>") || result.contains("#include <cstdio>"),
        "system include must survive compression: {result}"
    );
    assert!(result.contains("int a=1;") || result.contains("int a = 1;"));
}

/// A function-like `#define` nested in a conditional carries a non-leaf child
/// (`preproc_params`). It must not be mistaken for the conditional's body.
#[test]
fn compression_keeps_function_macro_inside_conditional() {
    let resolver = FixtureResolver::new([(
        "dbg.h",
        "#ifdef LOCAL\n#define dbg(x) ((x))\n#else\n#define dbg(x) ((void)0)\n#endif\n",
    )]);
    let result = expand_compressed(
        "main.cpp",
        "#include \"dbg.h\"\nint main() { dbg(1); }\n",
        &resolver,
    )
    .unwrap();

    assert_eq!(
        result.matches("#define dbg(x)").count(),
        2,
        "both branches must keep the parameter list: {result}"
    );
    assert!(
        !result.contains("#define dbg\n"),
        "macro parameters were split onto their own line: {result}"
    );
}

/// `#` inside a replacement list is the stringize operator, not the start of a
/// preprocessor directive.
#[test]
fn compression_keeps_stringize_operator() {
    let resolver = FixtureResolver::new([("s.h", "#define STR(x) #x\n")]);
    let result = expand_compressed("main.cpp", "#include \"s.h\"\n", &resolver).unwrap();

    assert!(
        result.contains("#define STR(x)"),
        "macro header must stay on one line: {result}"
    );
    assert!(
        result.contains("#x"),
        "stringize operator must survive: {result}"
    );
    assert!(
        !result.contains("STR(x)\n#x"),
        "replacement list was pushed onto its own line: {result}"
    );
}

/// A bare identifier as a condition is a leaf node, so it cannot be counted the
/// way a compound condition can.
#[test]
fn compression_bare_identifier_condition_keeps_body_intact() {
    let resolver = FixtureResolver::empty();
    let result = expand_compressed("main.cpp", "#if LOCAL\nfoo();\n#endif\n", &resolver).unwrap();

    assert!(
        result.contains("#if LOCAL\nfoo();"),
        "body was split by a stray newline: {result}"
    );
}
