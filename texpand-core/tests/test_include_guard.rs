//! Include-guard cycle detection.
//!
//! A pair of mutually-including headers with an idempotence guard
//! (`#ifndef`/`#define` or `#pragma once`) is legal C/C++: the guard makes the
//! second inclusion a no-op. The expander must therefore skip the re-entered
//! file instead of reporting a circular dependency. Real (unguarded) cycles
//! must still fail — see `test_circular_dep.rs`.

mod common;
use common::*;

#[test]
fn ifndef_guard_mutual_include_is_not_a_cycle() {
    let resolver = FixtureResolver::new([
        (
            "a.h",
            "#ifndef A_H\n#define A_H\n#include \"b.h\"\nint a;\n#endif\n",
        ),
        (
            "b.h",
            "#ifndef B_H\n#define B_H\n#include \"a.h\"\nint b;\n#endif\n",
        ),
    ]);
    let src = "#include \"a.h\"\nint main() {}\n";
    let result = expand_default("main.cpp", src, &resolver).unwrap();

    assert_eq!(
        result.matches("int a;").count(),
        1,
        "a.h must be expanded exactly once: {result}"
    );
    assert_eq!(
        result.matches("int b;").count(),
        1,
        "b.h must be expanded exactly once: {result}"
    );
}

#[test]
fn pragma_once_mutual_include_is_not_a_cycle() {
    let resolver = FixtureResolver::new([
        ("a.h", "#pragma once\n#include \"b.h\"\nint a;\n"),
        ("b.h", "#pragma once\n#include \"a.h\"\nint b;\n"),
    ]);
    let src = "#include \"a.h\"\nint main() {}\n";
    let result = expand_default("main.cpp", src, &resolver).unwrap();

    assert_eq!(
        result.matches("int a;").count(),
        1,
        "a.h must be expanded exactly once: {result}"
    );
    assert_eq!(
        result.matches("int b;").count(),
        1,
        "b.h must be expanded exactly once: {result}"
    );
}

/// A guarded file that includes itself directly must also be a no-op on the
/// second entry, not a cycle.
#[test]
fn guarded_self_include_is_not_a_cycle() {
    let resolver = FixtureResolver::new([("a.h", "#pragma once\n#include \"a.h\"\nint a;\n")]);
    let src = "#include \"a.h\"\nint main() {}\n";
    let result = expand_default("main.cpp", src, &resolver).unwrap();

    assert_eq!(result.matches("int a;").count(), 1, "got {result}");
}
