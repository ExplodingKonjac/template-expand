//! texpand-vscode: VSCode extension WASM frontend (Process mode).
//!
//! Launched by @vscode/wasm-wasi as a WASI process. Parameters passed via
//! environment variables. Accesses workspace files via WASI filesystem
//! (`std::fs`). Writes result JSON to stdout.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Serialize;
use texpand_core::expander::{ExpandOptions, expand};
use texpand_core::resolver::{FileResolver, normalize_path};

// ── File resolver (uses std::fs via WASI) ─────────────────────────────────────

struct WasiFsResolver {
    include_paths: Vec<String>,
}

/// Resolves `#include` paths against the WASI virtual filesystem.
///
/// `std::fs::canonicalize` is not available here: the filesystem the extension
/// hands to the WASI process is a synthetic mount (workspace folder + external
/// mount points), so there is no real OS-level canonicalisation to call — no
/// symlink resolution, no host absolute paths. This resolver therefore only
/// does lexical `normalize_path` folding plus `exists()` probing.
///
/// This is a known, deliberate behaviour difference from `texpand-cli`'s
/// `FsResolver`, which uses `canonicalize` and so resolves symlinks and returns
/// fully-qualified absolute paths. The gap cannot be closed from here, so it is
/// recorded rather than worked around.
impl FileResolver for WasiFsResolver {
    fn resolve(&self, includer_path: &Path, include_path: &str) -> Result<PathBuf> {
        let path = Path::new(include_path);

        if path.is_absolute() {
            let candidate = normalize_path(path);
            if candidate.exists() {
                return Ok(candidate);
            }
            // The absolute path does not exist on the WASI filesystem. Fall
            // through to the include search paths below instead of returning a
            // path that will only produce a fuzzier downstream error.
        } else {
            // Fold `.`/`..` out *before* probing. The WASI filesystem is a virtual
            // one and a `..` component may not resolve there at all, so asking it
            // about `src/../lib/util.h` can report a file as missing even though
            // `lib/util.h` is right there. Normalising first means only clean paths
            // ever reach the filesystem.
            if let Some(parent) = Path::new(includer_path).parent() {
                let candidate = normalize_path(&parent.join(path));
                if candidate.exists() {
                    return Ok(candidate);
                }
            }
        }

        for prefix in &self.include_paths {
            let candidate = normalize_path(&Path::new(prefix).join(path));
            if candidate.exists() {
                return Ok(candidate);
            }
        }

        anyhow::bail!("texpand: file not found in workspace: {}", include_path)
    }

    fn read_content(&self, resolved_path: &Path) -> Result<String> {
        std::fs::read_to_string(resolved_path).with_context(|| "failed to read content")
    }
}

// ── Input / output ───────────────────────────────────────────────────────────

#[derive(Serialize)]
struct ExpandResult {
    success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

// ── Entry point ──────────────────────────────────────────────────────────────

pub fn main() {
    let entry_path: PathBuf = match std::env::var("TEXPAND_ENTRY_PATH") {
        Ok(p) => p.into(),
        Err(e) => {
            println!("{}", error_json(format!("TEXPAND_ENTRY_PATH not set: {e}")));
            return;
        }
    };

    let compress = std::env::var("TEXPAND_COMPRESS")
        .map(|v| v == "true")
        .unwrap_or(false);

    let include_paths: Vec<String> = std::env::var("TEXPAND_INCLUDE_PATHS")
        .unwrap_or_default()
        // Split on newline, not comma: a Windows include path may itself contain
        // a comma (e.g. `C:\Users\Foo,Bar\lib`), which a comma delimiter would
        // silently split into two broken paths. Newlines are effectively
        // impossible in a legitimate path, so they are a safe separator.
        .split('\n')
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect();

    eprintln!("[texpand] entry_path={}", entry_path.display());
    eprintln!("[texpand] compress={}", compress);
    eprintln!("[texpand] include_paths={:?}", include_paths);

    let entry_source = match std::fs::read_to_string(&entry_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("[texpand] failed to read entry file: {e}");
            println!("{}", error_json(format!("failed to read entry file: {e}")));
            return;
        }
    };

    let resolver = WasiFsResolver { include_paths };
    let opts = ExpandOptions { compress };

    let output = match expand(&entry_path, &entry_source, &resolver, &opts) {
        Ok(data) => ExpandResult {
            success: true,
            data: Some(data),
            error: None,
        },
        Err(e) => ExpandResult {
            success: false,
            data: None,
            error: Some(e.to_string()),
        },
    };

    println!(
        "{}",
        serde_json::to_string(&output).unwrap_or_else(|e| format!(
            r#"{{"success":false,"error":"serialization error: {e}"}}"#
        ))
    );
}

fn error_json(msg: String) -> String {
    serde_json::to_string(&ExpandResult {
        success: false,
        data: None,
        error: Some(msg),
    })
    .unwrap_or_else(|e| format!(r#"{{"success":false,"error":"{e}"}}"#))
}
