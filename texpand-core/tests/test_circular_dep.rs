mod common;
use common::*;

#[test]
fn circular_two_files() {
    let resolver = FixtureResolver::new([
        ("a.h", "#include \"b.h\"\nint a;\n"),
        ("b.h", "#include \"a.h\"\nint b;\n"),
    ]);
    let src = "#include \"a.h\"\nint main() {}\n";
    let err = expand_default("main.cpp", src, &resolver).unwrap_err();
    let msg = format!("{err:#}");
    assert!(
        msg.contains("circular") || msg.contains("cycle"),
        "error should mention circular/cycle: {msg}"
    );
    assert!(
        msg.contains("a.h") && msg.contains("b.h"),
        "error should include cycle participants: {msg}"
    );
}

#[test]
fn circular_three_files() {
    let resolver = FixtureResolver::new([
        ("a.h", "#include \"b.h\"\n"),
        ("b.h", "#include \"c.h\"\n"),
        ("c.h", "#include \"a.h\"\n"),
    ]);
    let src = "#include \"a.h\"\nint main() {}\n";
    let err = expand_default("main.cpp", src, &resolver).unwrap_err();
    let msg = format!("{err:#}");
    assert!(
        msg.contains("circular") || msg.contains("cycle"),
        "error should mention circular/cycle: {msg}"
    );
}

#[test]
fn only_an_executed_guard_stops_recursion() {
    for header in [
        "#pragma once\n#include \"b.h\"\nint x;\n",
        "#ifndef A_H\n#define A_H\n#include \"b.h\"\nint x;\n#endif\n",
    ] {
        let resolver = FixtureResolver::new([("a.h", header), ("b.h", "#include \"a.h\"\n")]);
        let out = expand_default("main.cpp", "#include \"a.h\"\n", &resolver).unwrap();
        assert_eq!(out.matches("int x;").count(), 1);
    }
    let resolver = FixtureResolver::new([
        ("a.h", "#include \"b.h\"\n#pragma once\n"),
        ("b.h", "#include \"a.h\"\n"),
    ]);
    let err = expand_default("main.cpp", "#include \"a.h\"\n", &resolver).unwrap_err();
    assert_eq!(
        err.to_string(),
        "b.h:1: circular dependency detected: a.h -> b.h -> a.h"
    );
}
