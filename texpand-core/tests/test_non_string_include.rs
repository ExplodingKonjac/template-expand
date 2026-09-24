//! Regression: a non-string `#include` (`#include MACRO`, `#include
//! STR(HEADER)`, …) must be kept verbatim, not silently dropped.
//!
//! `classify_include` only recognises `string_literal` and `system_lib_string`
//! paths, so macro includes return `None`. The expander used to drop those
//! lines entirely; now they survive so the user's own preprocessing pass can
//! expand them.

mod common;
use common::*;

#[test]
fn macro_include_line_preserved() {
    let resolver = FixtureResolver::empty();
    let src = "#include MACRO\nint main() {}\n";
    let result = expand_default("main.cpp", src, &resolver).unwrap();

    assert!(
        result.contains("#include MACRO"),
        "macro include line must survive: {result:?}"
    );
    assert!(
        result.contains("int main() {}"),
        "surrounding code must survive: {result:?}"
    );
}

#[test]
fn function_macro_include_line_preserved() {
    let resolver = FixtureResolver::empty();
    let src = "#include STR(HEADER)\nint main() {}\n";
    let result = expand_default("main.cpp", src, &resolver).unwrap();

    assert!(
        result.contains("#include STR(HEADER)"),
        "function-macro include line must survive: {result:?}"
    );
}

#[test]
fn macro_include_line_preserved_when_compressed() {
    let resolver = FixtureResolver::empty();
    let src = "#include MACRO\nint main() {}\n";
    let result = expand_compressed("main.cpp", src, &resolver).unwrap();

    assert!(
        result.contains("#include MACRO"),
        "macro include line must survive compression: {result:?}"
    );
    assert!(
        result.contains("int main(){}"),
        "surrounding code must survive compression: {result:?}"
    );
}
