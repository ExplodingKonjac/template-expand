//! Compile and run the original, expanded and compressed programs in isolation.
use std::{env, fs, path::Path, process::Command, time::Duration};

use anyhow::{Context, Result, bail, ensure};
use wait_timeout::ChildExt;

fn checked(cmd: &mut Command) -> Result<Vec<u8>> {
    let output = cmd.output().with_context(|| format!("running {cmd:?}"))?;
    ensure!(
        output.status.success(),
        "{cmd:?} failed with {}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(output.stdout)
}

fn expand(src: &Path, entry: &str, config: &Path, compress: bool) -> Result<Vec<u8>> {
    let mut cli = Command::new(env!("CARGO_BIN_EXE_texpand-cli"));
    cli.arg(src.join(entry))
        .arg("--config")
        .arg(config)
        .arg("-i")
        .arg(src.join("include"));
    if compress {
        cli.arg("-c");
    }
    let data = checked(&mut cli)?;

    if let Some(module) = env::var_os("TEXPAND_TEST_WASM") {
        let json = checked(
            Command::new("wasmtime")
                .arg("run")
                .arg("--dir")
                .arg(format!("{}::/workspace", src.display()))
                .arg("--env")
                .arg(format!("TEXPAND_ENTRY_PATH=/workspace/{entry}"))
                .args(["--env", "TEXPAND_INCLUDE_PATHS=/workspace/include"])
                .arg("--env")
                .arg(format!("TEXPAND_COMPRESS={compress}"))
                .arg(module),
        )?;
        let result: serde_json::Value = serde_json::from_slice(&json)?;
        ensure!(result["success"] == true, "WASI expansion failed: {result}");
        assert_eq!(
            result["data"].as_str(),
            Some(std::str::from_utf8(&data)?),
            "WASI and CLI differ (compress={compress})"
        );
    }
    Ok(data)
}

fn execute(path: &Path, build: &mut Command) -> Result<(i32, Vec<u8>)> {
    let exe = path.with_extension(env::consts::EXE_EXTENSION);
    build.arg(path).arg("-o").arg(&exe);
    checked(build).with_context(|| fs::read_to_string(path).unwrap_or_default())?;

    // Use a file so the child cannot block on a full pipe while we wait.
    let stdout = path.with_extension("stdout");
    let mut child = Command::new(&exe)
        .stdout(fs::File::create(&stdout)?)
        .spawn()?;
    let Some(status) = child.wait_timeout(Duration::from_secs(5))? else {
        child.kill()?;
        child.wait()?;
        bail!("{} timed out", path.display());
    };
    let code = status
        .code()
        .with_context(|| format!("{}: {status}", path.display()))?;
    Ok((code, fs::read(stdout)?))
}

fn check(entry: &str, main: &str, headers: &[(&str, &str)], configs: &[&[&str]]) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let src = root.join("src");
    fs::create_dir_all(src.join("include"))?;
    let config = root.join("empty.toml");
    fs::write(&config, "")?;
    let original = src.join(entry);
    fs::write(&original, main)?;
    for &(name, contents) in headers {
        let path = src.join(name);
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(path, contents)?;
    }

    let (compilers, standard) = match entry {
        "main.c" => (["gcc", "clang"], "-std=c17"),
        "main.cpp" => (["g++", "clang++"], "-std=c++23"),
        _ => unreachable!(),
    };
    let outputs = [
        root.join(format!("plain-{entry}")),
        root.join(format!("min-{entry}")),
    ];
    for (path, compress) in outputs.iter().zip([false, true]) {
        fs::write(path, expand(&src, entry, &config, compress)?)?;
    }
    for compiler in compilers {
        for &flags in configs {
            let compiler_cmd = || {
                let mut cmd = Command::new(compiler);
                cmd.arg(standard).args(flags);
                cmd
            };
            // Only the original has access to the project's include directory.
            let expected = execute(&original, compiler_cmd().arg("-I").arg(src.join("include")))?;
            for path in &outputs {
                assert_eq!(
                    execute(path, &mut compiler_cmd())?,
                    expected,
                    "{compiler} {flags:?} on {}\n{}",
                    path.display(),
                    fs::read_to_string(path)?
                );
            }
        }
    }
    Ok(())
}

#[test]
fn operator_ordering() -> Result<()> {
    check(
        "main.cpp",
        r##"int main(){int x=4,y=2;return x + ++y;}"##,
        &[],
        &[&[]],
    )
}

#[test]
fn escapes() -> Result<()> {
    check(
        "main.cpp",
        r##"int main(){return "abc\n123"[4];}"##,
        &[],
        &[&[]],
    )
}

#[test]
fn stringification() -> Result<()> {
    check(
        "main.cpp",
        r##"#define STR(x) "prefix" #x
int main(){return sizeof(STR(a + b));}
"##,
        &[],
        &[&[]],
    )
}

#[test]
fn repeat_system_header() -> Result<()> {
    check(
        "main.cpp",
        r##"#include <cassert>
#define NDEBUG
#include <cassert>
int main(){int i=0;assert(++i);return i;}
"##,
        &[],
        &[&[]],
    )
}

#[test]
fn conditional_once() -> Result<()> {
    check(
        "main.cpp",
        r##"#ifdef A
#include "x.h"
#endif
#define NEED
#include "x.h"
#include "y.h"
int main(){return value+extra;}
"##,
        &[
            (
                "x.h",
                "#pragma once\n#ifdef NEED\n#include \"y.h\"\n#endif\nint value=2;\n",
            ),
            ("y.h", "#pragma once\nint extra=4;\n"),
        ],
        &[&[], &["-DA"]],
    )
}

#[test]
fn changed_macro_state() -> Result<()> {
    check(
        "main.cpp",
        r##"#ifdef A
#include "x.h"
#endif
#undef A
#define A
#ifdef A
#include "x.h"
#endif
int main(){return value;}
"##,
        &[("x.h", "#pragma once\nint value=7;\n")],
        &[&[], &["-DA"]],
    )
}

#[test]
fn mixed_guards() -> Result<()> {
    check(
        "main.cpp",
        r##"#include "a.h"
#include "b.h"
int main(){X x;return x.value;}
"##,
        &[
            (
                "a.h",
                "#ifndef A_H\n#define A_H\n#include \"x.h\"\n#endif\n",
            ),
            (
                "b.h",
                "#ifndef B_H\n#define B_H\n#include \"x.h\"\n#endif\n",
            ),
            ("x.h", "#pragma once\nstruct X {int value=3;};\n"),
        ],
        &[&[], &["-DA_H"], &["-DB_H"]],
    )
}

#[test]
fn guest_file_identity_and_search_order() -> Result<()> {
    check(
        "main.cpp",
        r##"#include "lib/x.h"
#include "lib/../lib/x.h"
int main(){return value;}
"##,
        &[
            (
                "lib/x.h",
                "#pragma once\n#include \"val.h\"\nint value=VAL;\n",
            ),
            ("include/val.h", "#define VAL 1\n"),
            ("val.h", "#define VAL 2\n"),
        ],
        &[&[]],
    )
}

#[test]
fn protected_cycle() -> Result<()> {
    check(
        "main.cpp",
        r##"#include "a.h"
int main(){return a;}
"##,
        &[
            ("a.h", "#pragma once\n#include \"b.h\"\nint a=b+1;\n"),
            ("b.h", "#include \"a.h\"\nint b=6;\n"),
        ],
        &[&[]],
    )
}

#[test]
fn conditional_pragma() -> Result<()> {
    check(
        "main.cpp",
        r##"#define NAME a
#include "x.h"
#undef NAME
#define NAME b
#include "x.h"
int main(){
#ifdef ONCE
return a;
#else
return a+b;
#endif
}
"##,
        &[("x.h", "#ifdef ONCE\n#pragma once\n#endif\nint NAME=1;\n")],
        &[&[], &["-DONCE"]],
    )
}

#[test]
fn c_fragments_and_macros() -> Result<()> {
    check(
        "main.c",
        r##"#include <stdio.h>
#ifndef H
#define H
#define DOUBLE(x) ((x) * 2)
#define STR(x) #x
#endif
#define NAME a
#include "decl.h"
#undef NAME
#define NAME b
#include "decl.h"
int values[]={
# /* comment */ inc\
lude "data.inc"
};
int main(void){int *p=values;puts(STR(foo + bar));return DOUBLE(a+b)+6 / *p;}
"##,
        &[("decl.h", "int NAME = 3;"), ("data.inc", "2,3")],
        &[&[]],
    )
}
