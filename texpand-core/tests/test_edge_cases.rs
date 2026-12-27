mod common;
use common::*;

#[test]
fn empty_file() {
    let resolver = FixtureResolver::empty();
    let result = expand_default("empty.cpp", "", &resolver).unwrap();
    assert_eq!(result, "");
}

#[test]
fn pragma_once_stripped() {
    let resolver = FixtureResolver::empty();
    let result = expand_default("header.h", "#pragma once\nint a = 1;\n", &resolver).unwrap();
    assert!(
        !result.contains("#pragma once"),
        "#pragma once should be stripped"
    );
    assert!(result.contains("int a = 1;"));
}

#[test]
fn file_with_only_includes() {
    let resolver = FixtureResolver::new([("a.h", "int a = 1;\n"), ("b.h", "int b = 2;\n")]);
    let src = "#include \"a.h\"\n#include \"b.h\"\n";
    let result = expand_default("main.cpp", src, &resolver).unwrap();

    assert!(result.contains("int a = 1;"));
    assert!(result.contains("int b = 2;"));
    assert!(!result.contains("#include"));
}

#[test]
fn unresolvable_include() {
    let resolver = FixtureResolver::empty();
    let src = "#include \"nonexistent.h\"\nint main() {}\n";
    let err = expand_default("main.cpp", src, &resolver).unwrap_err();
    assert!(
        format!("{err:#}").contains("nonexistent.h"),
        "error should mention the missing file"
    );
}

#[test]
fn unresolvable_transitive_include() {
    let resolver = FixtureResolver::new([("a.h", "#include \"missing.h\"\nint a;\n")]);
    let src = "#include \"a.h\"\nint main() {}\n";
    let err = expand_default("main.cpp", src, &resolver).unwrap_err();
    assert!(
        format!("{err:#}").contains("missing.h"),
        "error should mention the transitive missing file"
    );
}

#[test]
fn includes_follow_logical_lines_only() {
    let resolver = FixtureResolver::new([("data.inc", "1,2,3")]);
    let src = r###"const char *s=R"tag(
#include "not-a-header"
)tag";
// comment \
#include "not-a-header"
int a[]={
# /*comment*/ inc\
lude /* comment */ "data.inc" /* multi
line */
};
"###;
    for out in [
        expand_default("main.cpp", src, &resolver),
        expand_compressed("main.cpp", src, &resolver),
    ] {
        let out = out.unwrap();
        assert!(out.contains("\n1,2,3\n};"));
        assert!(out.contains("R\"tag(\n#include \"not-a-header\"\n)tag\""));
    }
}

#[test]
fn pragma_only_removes_the_directive() {
    let resolver = FixtureResolver::new([(
        "x.h",
        "\u{feff}#define T 1\r\n# pragma once // comment\r\nint x[T];",
    )]);
    let src = "#include \"x.h\"\r\n#include \"x.h\"";
    assert_eq!(
        expand_default("main.cpp", src, &resolver).unwrap(),
        "#define T 1\r\nint x[T];\n"
    );
}

#[test]
fn unsupported_includes_and_location_macros_are_diagnosed() {
    let resolver = FixtureResolver::empty();
    for (src, token) in [
        ("#define H \"x.h\"\n#include H\n", "#include H"),
        ("\nint x=__LINE__;\n", "__LINE__"),
        ("\n#if __has_include(\"x.h\")\n#endif\n", "__has_include"),
    ] {
        let err = expand_default("main.cpp", src, &resolver)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("main.cpp") && err.contains('2') && err.contains(token),
            "{err}"
        );
    }
}

#[test]
fn repeat_unguarded_and_system_includes() {
    let resolver = FixtureResolver::new([("x.h", "int NAME;\n")]);
    let src = "#include <cassert>\n#define NAME a\n#include \"x.h\"\n#undef NAME\n#define NAME b\n#include \"x.h\"\n#define NDEBUG\n#include <cassert>\n";
    let out = expand_default("main.cpp", src, &resolver).unwrap();
    assert_eq!(out, src.replace("#include \"x.h\"", "int NAME;"));
    assert_eq!(resolver.reads(), 1);
}
