use std::path::{Component, Path, PathBuf};

use anyhow::Result;

/// Fold the `.` and `..` components out of a path, lexically.
///
/// `FileResolver::resolve` is documented to return a canonical path, but a
/// frontend backed by a virtual filesystem cannot always canonicalise — it may
/// only be able to join components. That matters because `PathBuf` equality is
/// component-based and keeps `..`: a lexically joined `src/../lib/util.h` is a
/// *different* value from `lib/util.h`, so the same header would get two dedup
/// keys and be expanded twice.
///
/// The folding is purely lexical — it never touches the filesystem, and a
/// leading `..` that cannot be cancelled is preserved rather than guessed at.
/// Callers that *can* canonicalise should still do so; this only guarantees the
/// result has no `.` or `..` components left.
pub fn normalize_path(path: &Path) -> PathBuf {
    let mut stack: Vec<Component<'_>> = Vec::new();

    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(stack.last(), Some(Component::Normal(_))) {
                    // `..` cancels the component before it
                    stack.pop();
                } else if !matches!(
                    stack.last(),
                    Some(Component::RootDir | Component::Prefix(_))
                ) {
                    // a leading `..` run cannot be resolved lexically, so keep it
                    stack.push(component);
                }
                // otherwise the path is already at its root: drop the `..`
            }
            other => stack.push(other),
        }
    }

    let mut normalized = PathBuf::new();
    for component in stack {
        normalized.push(component.as_os_str());
    }
    normalized
}

/// Trait for abstracting file I/O across platforms.
///
/// Each frontend (CLI, VSCode) implements this to provide file contents
/// from its own storage layer. `texpand-core` never calls `std::fs` directly.
pub trait FileResolver {
    /// Resolve an `#include` path.
    ///
    /// * `includer_path` — the file that contains the `#include` directive
    ///   (useful for resolving relative includes).
    /// * `include_path` — the path as written in the `#include` directive.
    ///
    /// Returns `canonical_path` on success.
    fn resolve(&self, includer_path: &Path, include_path: &str) -> Result<PathBuf>;

    /// Read content from a resolved path
    ///
    /// * `resolved_path` — the resolved path of a included file.
    ///
    /// Returns the content of the file on success.
    fn read_content(&self, resolved_path: &Path) -> Result<String>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_cur_dir() {
        assert_eq!(normalize_path(Path::new("/a/./b.h")), Path::new("/a/b.h"));
        assert_eq!(normalize_path(Path::new("./b.h")), Path::new("b.h"));
    }

    #[test]
    fn folds_parent_dir() {
        assert_eq!(
            normalize_path(Path::new("/a/src/../b.h")),
            Path::new("/a/b.h")
        );
        assert_eq!(
            normalize_path(Path::new("src/bits/../../lib/u.h")),
            Path::new("lib/u.h")
        );
    }

    #[test]
    fn keeps_uncancellable_leading_parent_dirs() {
        assert_eq!(normalize_path(Path::new("../a.h")), Path::new("../a.h"));
        assert_eq!(
            normalize_path(Path::new("../../a.h")),
            Path::new("../../a.h")
        );
        assert_eq!(
            normalize_path(Path::new("a/../../b.h")),
            Path::new("../b.h")
        );
    }

    #[test]
    fn never_pops_past_the_root() {
        assert_eq!(normalize_path(Path::new("/../a.h")), Path::new("/a.h"));
        assert_eq!(normalize_path(Path::new("/..")), Path::new("/"));
    }

    #[test]
    fn leaves_clean_paths_alone() {
        assert_eq!(normalize_path(Path::new("/a/b/c.h")), Path::new("/a/b/c.h"));
        assert_eq!(normalize_path(Path::new("b/c.h")), Path::new("b/c.h"));
    }

    #[test]
    fn makes_two_spellings_of_one_file_compare_equal() {
        // The property the expander's dedup relies on.
        assert_eq!(
            normalize_path(Path::new("src/../lib/util.h")),
            normalize_path(Path::new("src/bits/../../lib/util.h"))
        );
    }
}
