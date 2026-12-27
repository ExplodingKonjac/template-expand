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

#[test]
fn preprocessing_token_boundaries() {
    for (src, expected) in [
        ("x + ++y", "x+ ++y"),
        ("a - -b", "a- -b"),
        ("6 / *p", "6/ *p"),
        ("v<1> == 1", "v<1> ==1"),
        ("0xE + 1", "0xE +1"),
        ("int 变量 = 3;", "int 变量=3;"),
        ("x +/**/+ y", "x+ +y"),
        ("1_i64 + 123_km", "1_i64+123_km"),
        ("\"a\" F", "\"a\" F"),
        ("u8 \"a\"", "u8 \"a\""),
        ("int some\\\nvar;", "int somevar;"),
        ("STR(a /**/ +   b)", "STR(a + b)"),
        ("ID(STR)(a + b)", "ID(STR)(a + b)"),
        (". . .", ". . ."),
    ] {
        let out = expand_compressed("main.cpp", src, &FixtureResolver::empty()).unwrap();
        assert_eq!(out, expected, "{src}");
    }
}

#[test]
fn preserve_entire_literals_and_directives() {
    let src = r###"#ifndef H
#define H
#define STR(x) #x
#define ADD(a,b) ((a)+(b))
#define LC (i << 1)
#if defined(A) && defined(B)
const char*s="abc\n123";
const char*t="#tag";
auto a=u8R"tag(a\
b // comment)tag"_suffix;
#endif
#endif
"###;
    assert_eq!(
        expand_compressed("main.cpp", src, &FixtureResolver::empty()).unwrap(),
        src.replace(";\nconst", ";const")
            .replace(";\nauto", ";auto")
    );
}

#[test]
fn raw_string_terminator_must_be_contiguous_in_original_text() {
    let src = "const char*s=R\"tag(xx)ta\\\ng\"yy)tag\";";
    assert_eq!(texpand_core::compressor::compress(src).unwrap(), src);
}

#[test]
fn unbalanced_replacements_cannot_hide_stringification() {
    let src = "#define S(x) #x\n#define OPEN S(\nconst char*s=OPEN a + b);\n";
    let resolver = FixtureResolver::empty();
    assert_eq!(expand_default("main.cpp", src, &resolver).unwrap(), src);
    assert!(
        expand_compressed("main.cpp", src, &resolver)
            .unwrap_err()
            .to_string()
            .contains("OPEN")
    );
    assert!(texpand_core::compressor::compress(src).is_err());
}
