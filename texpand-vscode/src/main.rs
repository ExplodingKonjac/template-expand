//! texpand-vscode: VSCode extension WASM frontend (Process mode).
//!
//! Launched by @vscode/wasm-wasi as a WASI process. Parameters passed via
//! environment variables. Accesses workspace files via WASI filesystem
//! (`std::fs`). Writes result JSON to stdout.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Serialize;
use texpand_core::expander::{ExpandOptions, expand};
use texpand_core::resolver::{FileResolver, include_candidates};

// ── File resolver (uses std::fs via WASI) ─────────────────────────────────────

struct WasiFsResolver {
    include_paths: Vec<PathBuf>,
}

// WASI paths name files inside guest mounts. Leave access checks to the
// runtime and use the normalized guest path as the cache/once identity.
fn normalize(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir if out.file_name().is_some() => {
                out.pop();
            }
            _ => out.push(c),
        }
    }
    out
}

impl FileResolver for WasiFsResolver {
    fn resolve(&self, includer_path: &Path, include_path: &str) -> Result<PathBuf> {
        let path = include_candidates(includer_path, include_path, &self.include_paths)
            .find(|candidate| candidate.is_file())
            .with_context(|| format!("include file not found: {include_path}"))?;
        Ok(normalize(&path))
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
        Ok(p) => normalize(Path::new(&p)),
        Err(e) => {
            println!("{}", error_json(format!("TEXPAND_ENTRY_PATH not set: {e}")));
            return;
        }
    };

    let compress = std::env::var("TEXPAND_COMPRESS")
        .map(|v| v == "true")
        .unwrap_or(false);

    let include_paths: Vec<PathBuf> = std::env::var("TEXPAND_INCLUDE_PATHS")
        .unwrap_or_default()
        .split(',')
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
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
