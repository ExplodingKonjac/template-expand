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

/// Stripping `#pragma once` must not swallow the text that precedes it.
#[test]
fn content_before_pragma_once_is_preserved() {
    let resolver = FixtureResolver::empty();
    let src = "int before;\n#pragma once\nint after;\n";
    let result = expand_default("header.h", src, &resolver).unwrap();

    assert!(
        result.contains("int before;"),
        "code preceding #pragma once must not be dropped: {result:?}"
    );
    assert!(result.contains("int after;"), "got {result:?}");
    assert!(!result.contains("#pragma once"), "got {result:?}");
}

#[test]
fn comment_before_pragma_once_is_preserved() {
    let resolver = FixtureResolver::empty();
    let src = "// licence header\n#pragma once\nint x;\n";
    let result = expand_default("header.h", src, &resolver).unwrap();

    assert!(
        result.contains("// licence header"),
        "text preceding #pragma once must not be dropped: {result:?}"
    );
    assert!(!result.contains("#pragma once"), "got {result:?}");
    assert!(result.contains("int x;"), "got {result:?}");
}

/// The trailing comment belongs to the directive's argument token, so a whole
/// node-text comparison would fail to recognise the directive at all.
#[test]
fn pragma_once_with_trailing_comment_is_stripped() {
    let resolver = FixtureResolver::empty();
    let result =
        expand_default("header.h", "#pragma once // keep out\nint x;\n", &resolver).unwrap();

    assert!(
        !result.contains("#pragma once"),
        "#pragma once with a trailing comment must still be stripped: {result:?}"
    );
    assert!(result.contains("int x;"), "got {result:?}");
}

#[test]
fn pragma_once_with_unusual_spacing_is_stripped() {
    let resolver = FixtureResolver::empty();
    let result = expand_default("header.h", "#  pragma  once\nint x;\n", &resolver).unwrap();

    assert!(
        !result.contains("pragma"),
        "#pragma once with unusual spacing must still be stripped: {result:?}"
    );
    assert!(result.contains("int x;"), "got {result:?}");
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
