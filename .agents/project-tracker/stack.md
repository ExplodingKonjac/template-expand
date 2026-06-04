---
sources:
  - "Cargo.toml"
  - "Cargo.lock"
  - "texpand-core/Cargo.toml"
  - "texpand-cli/Cargo.toml"
  - "texpand-vscode/Cargo.toml"
  - "texpand-vscode/extension/package.json"
  - "texpand-vscode/extension/package-lock.json"
  - ".github/workflows/*.yml"
---

# Technology Stack

## Language & Runtime

| Property | Value |
|----------|-------|
| Language | Rust 2024 edition, TypeScript |
| Runtime / VM | Native binaries for CLI, WASI/WASM for VS Code core, Node.js 22 in CI for extension tooling |
| Package manager | Cargo workspace + npm (`package-lock.json`) |
| Release version | `0.2.2` across workspace crates, VS Code package metadata, and npm lockfile |

## Frameworks & Libraries

| Dependency | Version | Purpose |
|-----------|---------|---------|
| `tree-sitter` | `0.24` | Parse C/C++ source into ASTs instead of using regex/string heuristics. |
| `tree-sitter-cpp` | `0.23` | C/C++ grammar backing include extraction and token-aware traversal. |
| `anyhow` | `1` | Context-rich error propagation across CLI and WASM boundaries. |
| `serde` / `serde_json` | `1` | Config parsing and JSON result exchange for the WASM process. |
| `clap` | `4` | Structured CLI argument parsing and help generation. |
| `toml` | `1` | Read user config from `texpand.toml`. |
| `arboard` | `3` | Clipboard support for the CLI output path. |
| `@vscode/wasm-wasi` | `^1.0.0` | Runs the Rust frontend as a WASI process inside VS Code. |
| `esbuild` | `^0.28.0` | Bundles the extension TypeScript entry point. |
| `@vscode/vsce` | `^3.9.1` | Packages the extension as a VSIX for release. |

## Database & Storage

| Component | Technology | Purpose |
|-----------|-----------|---------|
| Primary DB | N/A | This project has no database layer. |
| ORM / Client | N/A | No persistent relational or document store. |
| Cache | In-memory parse tree cache in `expander.rs` | Avoid reparsing the same include graph within one expansion run. |
| File storage | Local filesystem / VS Code workspace FS | Reads source/header files and writes optional CLI / extension outputs. |

## Infrastructure & Services

- GitHub Actions -- workspace CI, cross-platform binary builds, and tagged release packaging.
- GitHub Releases -- distribution channel for CLI binaries and the VS Code `.vsix`.
- VS Code Marketplace-compatible packaging -- extension bundle output via `vsce`.
