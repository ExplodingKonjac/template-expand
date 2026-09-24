//! Regression tests for `../path` includes (GitHub issue #9).
//!
//! A frontend backed by a virtual filesystem can only join paths lexically, so
//! it hands back values like `src/../lib/util.h`. `PathBuf` equality is
//! component-based and keeps `..`, so without normalisation the same header
//! reached through two spellings gets two dedup keys and is expanded twice —
//! which shows up as a redefinition error in the expanded output.

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use texpand_core::expander::{ExpandOptions, expand};
use texpand_core::resolver::FileResolver;

const UTIL: &str = "int util_fn() { return 7; }\n";

/// Joins lexically and never normalises — what the VSCode/WASI frontend does.
///
/// It is deliberately strict about paths containing `.` or `..`, so a path that
/// reaches it unnormalised fails loudly instead of quietly expanding twice.
struct LexicalResolver;

impl FileResolver for LexicalResolver {
    fn resolve(&self, includer_path: &Path, include_path: &str) -> Result<PathBuf> {
        let dir = includer_path.parent().unwrap_or(Path::new(""));
        Ok(dir.join(include_path))
    }

    fn read_content(&self, resolved_path: &Path) -> Result<String> {
        let path = resolved_path.to_string_lossy();
        if path.contains("./") || path.contains("/..") || path.starts_with("..") {
            bail!("resolver received an unnormalised path: {path}");
        }
        match path.as_ref() {
            "lib/util.h" => Ok(UTIL.to_string()),
            "src/bits/helper.h" => Ok("#include \"../../lib/util.h\"\n".to_string()),
            other => bail!("unexpected path: {other}"),
        }
    }
}

fn expand_entry(source: &str) -> String {
    expand(
        Path::new("src/main.cpp"),
        source,
        &LexicalResolver,
        &ExpandOptions::default(),
    )
    .unwrap()
}

#[test]
fn parent_dir_include_is_expanded() {
    let result = expand_entry("#include \"../lib/util.h\"\nint main() { return util_fn(); }\n");

    assert!(result.contains(UTIL), "header not expanded: {result}");
    assert!(
        !result.contains("#include"),
        "include left behind: {result}"
    );
}

/// The header is reachable two ways: `src/bits/helper.h` includes it as
/// `../../lib/util.h`, and the entry includes it as `../lib/util.h`. Without
/// folding those are two distinct dedup keys.
#[test]
fn same_header_via_two_dotdot_spellings_is_expanded_once() {
    let source = "#include \"bits/helper.h\"\n#include \"../lib/util.h\"\nint main() { return util_fn(); }\n";
    let result = expand_entry(source);

    assert_eq!(
        result.matches(UTIL).count(),
        1,
        "`bits/../../lib/util.h` and `../lib/util.h` name one file and must be \
         expanded once: {result}"
    );
}
