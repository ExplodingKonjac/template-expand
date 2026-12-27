mod common;
use common::*;

#[test]
fn include_inside_ifdef() {
    let resolver = FixtureResolver::new([("foo.h", "int foo_val;\n")]);
    let src = "#ifdef USE_FOO\n#include \"foo.h\"\n#endif\nint x;\n";
    let result = expand_default("main.cpp", src, &resolver).unwrap();

    assert!(result.contains("#ifdef USE_FOO"));
    assert!(result.contains("int foo_val;"));
    assert!(result.contains("int x;"));
    assert!(!result.contains("#include \"foo.h\""));
}

#[test]
fn different_files_in_branches() {
    let resolver = FixtureResolver::new([("a.h", "int a_val;\n"), ("b.h", "int b_val;\n")]);
    let src = "#ifdef A\n#include \"a.h\"\n#else\n#include \"b.h\"\n#endif\n";
    let result = expand_default("main.cpp", src, &resolver).unwrap();

    assert!(result.contains("#ifdef A\nint a_val;\n#else\nint b_val;\n#endif"));
    assert!(!result.contains("#include \"a.h\""));
    assert!(!result.contains("#include \"b.h\""));
}

#[test]
fn exhaustive_branches_share_only_an_identical_include() {
    let resolver = FixtureResolver::new([("x.h", "#pragma once\nint x;\n")]);
    let src = "#ifdef A\n#include \"x.h\"\n#elifdef B\n#include \"x.h\"\n#else\n#include \"x.h\"\n#endif\n#include \"x.h\"\n";
    assert_eq!(
        expand_default("main.cpp", src, &resolver).unwrap(),
        "int x;\n"
    );
}

#[test]
fn intersection_at_join_drops_only_must_includes() {
    let resolver = FixtureResolver::new([
        ("x.h", "#pragma once\nint x;\n"),
        ("y.h", "#pragma once\nint y;\n"),
    ]);
    let src = r#"#ifdef A
#include "x.h"
#include "y.h"
#else
#include "x.h"
#endif
#include "x.h"
#include "y.h"
#include "y.h"
"#;
    let result = expand_default("main.cpp", src, &resolver).unwrap();
    assert_eq!(result.matches("int x;").count(), 2);
    assert_eq!(result.matches("int y;").count(), 2);
    assert_eq!(result.matches("#ifndef TX").count(), 1);
}

#[test]
fn macro_changes_and_opposite_conditions_keep_both_sites() {
    let resolver = FixtureResolver::new([("x.h", "#pragma once\nint x;\n")]);
    for middle in ["#ifndef A", "#define A\n#ifdef A", "#ifdef A"] {
        let src = format!(
            "#ifdef A\n#include \"x.h\"\n#endif\n{middle}\n#include \"x.h\"\n#endif\nint TX0;\n"
        );
        let result = expand_default("main.cpp", &src, &resolver).unwrap();
        assert_eq!(result.matches("int x;").count(), 2);
        assert!(result.contains("#ifndef TX1"));
        assert!(!result.contains("#define TX0"));
    }
}

#[test]
fn guarded_body_can_be_skipped_with_its_children() {
    let resolver = FixtureResolver::new([
        (
            "x.h",
            "#pragma once\n#ifdef NEED\n#include \"y.h\"\n#endif\n",
        ),
        ("y.h", "#pragma once\nint y;\n"),
    ]);
    let src =
        "#ifdef A\n#include \"x.h\"\n#endif\n#define NEED\n#include \"x.h\"\n#include \"y.h\"\n";
    let out = expand_default("main.cpp", src, &resolver).unwrap();
    assert_eq!(out.matches("int y;").count(), 3);
    assert!(out.ends_with("int y;\n#endif\n"));
}

#[test]
fn do_not_resolve_dead_includes() {
    let src = "#if /* disabled */ 0\n#error can't compile\n#include \"absent.h\"\n#elif 1\nint x;\n#else\n#include HEADER\n#endif\n";
    let out = expand_default("main.cpp", src, &FixtureResolver::empty()).unwrap();
    assert!(out.contains("int x;"));
    assert!(!out.contains("#include"));
}

#[test]
fn traditional_guards_respect_undef_and_external_changes() {
    let resolver =
        FixtureResolver::new([("x.h", "#if !defined(X_H)\n#define X_H\nint x;\n#endif\n")]);
    let src = "#include \"x.h\"\n#include \"x.h\"\n#undef X_H\n#include \"x.h\"\n#include <other>\n#include \"x.h\"\n";
    let out = expand_default("main.cpp", src, &resolver).unwrap();
    assert_eq!(out.matches("int x;").count(), 3);
}

#[test]
fn identical_branch_chains_do_not_grow_exponentially() {
    let resolver = FixtureResolver::new(
        (0..12)
            .map(|i| {
                (
                    format!("{i}.h"),
                    format!(
                        "#if FLAG{i}\n#include \"{0}.h\"\n#else\n#include \"{0}.h\"\n#endif\n",
                        i + 1
                    ),
                )
            })
            .chain([("12.h".to_owned(), "#pragma once\nstruct X {};\n".to_owned())]),
    );
    let result = expand_default("main.cpp", "#include \"0.h\"\n", &resolver).unwrap();
    assert_eq!(result.matches("struct X").count(), 1);
    assert_eq!(result.matches("#if FLAG").count(), 12);
}

#[test]
fn once_bits_cover_more_than_one_word() {
    let resolver = FixtureResolver::new(
        (0..130).map(|i| (format!("{i}.h"), format!("#pragma once\nint x{i};\n"))),
    );
    let src: String = (0..130).map(|i| format!("#include \"{i}.h\"\n")).collect();
    let out = expand_default(
        "main.cpp",
        &format!("#ifdef A\n{src}#endif\n{src}{src}"),
        &resolver,
    )
    .unwrap();
    assert_eq!(out.matches("#ifndef TX").count(), 130);
    assert_eq!(out.matches("int x").count(), 260);
    assert_eq!(resolver.reads(), 130);
}
