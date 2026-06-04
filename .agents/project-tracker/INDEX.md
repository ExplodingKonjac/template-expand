---
sources:
  - "Cargo.toml"
  - "Cargo.lock"
  - "README.md"
  - ".github/workflows/*.yml"
  - ".cargo/config.toml"
  - "texpand-*/Cargo.toml"
  - "texpand-vscode/extension/package.json"
  - "texpand-vscode/extension/package-lock.json"
---

# PROJECT: Template-Expand

Rust monorepo for expanding local C/C++ template headers into a single-file submission, with both CLI and VS Code frontends.

## Table of Contents

- [Stack](stack.md) — Technology choices and dependencies
- [Toolchain](toolchain.md) — Build, test, CI/CD, dev setup
- [Architecture](architecture.md) — Module layout and data flow
- [Conventions](conventions.md) — Coding standards, naming rules, architectural rules
- [Progress](progress.md) — Current status and roadmap
- [Implementation](implementation.md) — Key implementation details
- [Data Model](data-model.md) — Project data/storage model
- [API](api.md) — Public API surface
- [Deployment](deployment.md) — Build and release packaging
- [Modules](modules/core.md), [CLI](modules/cli.md), [VS Code](modules/vscode.md) — Per-component notes

## Tech Stack Summary

| Layer | Technology | Version |
|-------|-----------|---------|
| Language | Rust | Edition 2024 |
| Frontend | TypeScript for VS Code extension | TypeScript 5.9.x |
| Parser | tree-sitter + tree-sitter-cpp | 0.24 / 0.23 |
| Packaging | Cargo + npm + VSCE | lockfile-managed |
| CI/CD | GitHub Actions | — |

- `texpand-core` is intentionally I/O-free and exposes the reusable expansion engine.
- `texpand-cli` provides local filesystem, config, and clipboard integration.
- `texpand-vscode` compiles the Rust frontend to WASI/WASM and wraps it in a VS Code extension.
- Workspace crate manifests, extension package metadata, and extension lockfile are currently aligned on release version `0.2.2`.
- Releases publish native CLI binaries and a `.vsix` extension artifact.

## Quick Reference Commands

```bash
# Build
cargo build --workspace

# Test
cargo test --workspace

# Run
cargo run -p texpand-cli -- fixtures/basic/main.cpp

# Lint
cargo clippy --workspace -- -D warnings
```

## Project Map

- `texpand-core/` — parser, resolver abstraction, recursive expander, and compression logic.
- `texpand-cli/` — command-line interface, config loading, filesystem-backed resolver, clipboard output.
- `texpand-vscode/` — Rust WASI binary plus the TypeScript VS Code extension wrapper.
- `fixtures/` — C/C++ sample trees used for manual and automated verification.
- `.github/workflows/` — CI validation and tagged release automation.

## Tracking Exclusions

- `target/**` -- build outputs and generated docs are not source-of-truth inputs.
- `texpand-vscode/extension/node_modules/**` -- vendored dependencies are reproducible from `package-lock.json`.
- `texpand-vscode/extension/.vscode/**` -- local VS Code workspace settings are development-only and not architecture-tracked.
- `.claude/settings.local.json` -- local harness/editor preferences are intentionally user-specific.
