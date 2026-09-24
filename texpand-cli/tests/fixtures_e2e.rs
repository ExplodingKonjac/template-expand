//! End-to-end tests that run the compiled `texpand-cli` binary against the
//! real C/C++ files in the repository's `fixtures/` directory.
//!
//! Unlike the in-memory `FixtureResolver` tests in `texpand-core/tests/`, these
//! exercise the whole CLI path: `std::fs`-backed resolution, `canonicalize`,
//! relative include lookup from each includer's directory, and stdout output.

use std::path::Path;
use std::process::Output;

use assert_cmd::Command;

/// Repository root, derived from the crate manifest location at compile time.
fn repo_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("texpand-cli must live one directory below the repo root")
}

fn fixture_path(fixture: &str, entry: &str) -> String {
    repo_root()
        .join("fixtures")
        .join(fixture)
        .join(entry)
        .to_string_lossy()
        .into_owned()
}

/// Run `texpand-cli` with an empty (nonexistent) config home so a developer's
/// local `~/.config/texpand.toml` cannot leak `default_compress` or
/// `include_paths` into these tests.
fn texpand(args: &[&str]) -> Output {
    Command::cargo_bin("texpand-cli")
        .expect("texpand-cli binary must be built")
        .env("XDG_CONFIG_HOME", "/nonexistent-texpand-config")
        .env("HOME", "/nonexistent-texpand-home")
        .args(args)
        .output()
        .expect("failed to run texpand-cli")
}

fn stdout_str(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr_str(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn occurrences(haystack: &str, needle: &str) -> usize {
    haystack.matches(needle).count()
}

/// Expand a fixture entry point and assert it succeeded, returning stdout.
fn expand_ok(fixture: &str, entry: &str) -> String {
    let path = fixture_path(fixture, entry);
    let out = texpand(&[&path]);
    assert!(
        out.status.success(),
        "{} should expand successfully, stderr:\n{}",
        entry,
        stderr_str(&out)
    );
    stdout_str(&out)
}

/// No local `#include "..."` directive may survive expansion.
fn assert_no_local_includes(output: &str) {
    assert!(
        !output.contains(r#"#include ""#),
        "local include directives must be inlined, got:\n{output}"
    );
}

#[test]
fn basic_expands_greet_once_and_keeps_system_includes() {
    let out = expand_ok("basic", "main.cpp");

    assert_eq!(
        occurrences(&out, "std::string greet("),
        1,
        "greet definition must appear exactly once"
    );
    assert_no_local_includes(&out);
    assert!(out.contains("#include <iostream>"), "iostream preserved");
    assert!(
        out.contains("#include <string>"),
        "string (from greet.h) preserved"
    );
    assert!(out.contains("int main()"), "main body present");
}

#[test]
fn deep_expands_each_level_once() {
    let out = expand_ok("deep", "main.cpp");

    for level in 1..=4 {
        let needle = format!("int level{level} =");
        assert_eq!(
            occurrences(&out, &needle),
            1,
            "level{level} definition must appear exactly once"
        );
    }
    assert_no_local_includes(&out);
    assert!(out.contains("#include <cstdio>"), "cstdio preserved");
}

#[test]
fn diamond_dedups_base_header() {
    let out = expand_ok("diamond", "main.cpp");

    assert_eq!(
        occurrences(&out, "int base = 42;"),
        1,
        "base.h must be expanded only once"
    );
    assert_eq!(occurrences(&out, "int left = base * 2;"), 1);
    assert_eq!(occurrences(&out, "int right = base / 2;"), 1);
    assert_no_local_includes(&out);
    assert!(out.contains("#include <cstdio>"), "cstdio preserved");
}

#[test]
fn multiple_expands_each_header_once() {
    let out = expand_ok("multiple", "main.cpp");

    for sym in ["int alpha() {", "int beta() {", "int gamma() {"] {
        assert_eq!(
            occurrences(&out, sym),
            1,
            "{sym} definition must appear exactly once"
        );
    }
    assert_no_local_includes(&out);
    assert!(out.contains("#include <cstdio>"), "cstdio preserved");
}

#[test]
fn nested_resolves_relative_includes() {
    let out = expand_ok("nested", "main.cpp");

    assert_eq!(occurrences(&out, "int engine(int x) {"), 1);
    assert_eq!(occurrences(&out, "int helper(int x) {"), 1);
    assert_no_local_includes(&out);
    assert!(out.contains("#include <cstdio>"), "cstdio preserved");
}

#[test]
fn pragma_once_is_stripped() {
    let out = expand_ok("pragma-once", "main.cpp");

    assert!(
        !out.contains("#pragma once"),
        "#pragma once must be stripped from dependencies"
    );
    assert_eq!(occurrences(&out, "int forty_two();"), 1);
    assert_no_local_includes(&out);
    assert!(out.contains("#include <iostream>"), "iostream preserved");
}

#[test]
fn system_include_fixture_preserves_system_headers() {
    let out = expand_ok("system-include", "main.cpp");

    assert_eq!(occurrences(&out, "int answer() {"), 1);
    assert_no_local_includes(&out);
    assert!(out.contains("#include <vector>"), "vector preserved");
    assert!(out.contains("#include <algorithm>"), "algorithm preserved");
}

#[test]
fn circular_reports_circular_dependency() {
    let path = fixture_path("circular", "main.cpp");
    let out = texpand(&[&path]);

    assert!(
        !out.status.success(),
        "circular include must fail with a non-zero exit code"
    );
    let stderr = stderr_str(&out);
    assert!(
        stderr.contains("circular"),
        "stderr must mention a circular dependency, got:\n{stderr}"
    );
}

#[test]
fn compress_removes_comments() {
    let path = fixture_path("compress", "main.cpp");
    let out = texpand(&["-c", &path]);

    assert!(
        out.status.success(),
        "compress fixture should expand, stderr:\n{}",
        stderr_str(&out)
    );
    let stdout = stdout_str(&out);

    assert!(!stdout.contains("//"), "line comments removed:\n{stdout}");
    assert!(!stdout.contains("/*"), "block comments removed:\n{stdout}");
    assert_no_local_includes(&stdout);
    assert!(stdout.contains("#include <cstdio>"), "cstdio preserved");
    assert!(stdout.contains("int main()"), "main body present");
}

#[test]
fn compress_without_flag_keeps_comments() {
    let path = fixture_path("compress", "main.cpp");
    let out = texpand(&[&path]);

    assert!(
        out.status.success(),
        "compress fixture should expand, stderr:\n{}",
        stderr_str(&out)
    );
    let stdout = stdout_str(&out);

    assert!(
        stdout.contains("//") && stdout.contains("/*"),
        "comments must survive without -c"
    );
}
