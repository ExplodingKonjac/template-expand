---
sources:
  - ".github/workflows/*.yml"
  - ".cargo/config.toml"
  - "Cargo.toml"
  - "Cargo.lock"
  - "texpand-vscode/extension/package.json"
  - "texpand-vscode/extension/package-lock.json"
  - "texpand-vscode/extension/tsconfig.json"
  - "texpand-vscode/extension/eslint.config.mjs"
  - ".claude/CLAUDE.md"
---

# Toolchain & Dev Setup

## Build System

| Tool | Command | Output |
|------|---------|--------|
| Cargo workspace | `cargo build --workspace` | All Rust crates |
| Cargo release build | `cargo build -p texpand-cli --release --target <triple>` | Native CLI binary per target |
| Cargo WASI build | `cargo build -p texpand-vscode --target wasm32-wasip1 --release` | `texpand-vscode.wasm` |
| npm scripts | `npm run vscode:prepublish` | Optimized WASM + bundled extension JS |
| VSCE | `npm run package` | `.vsix` extension artifact |

Current package metadata is aligned for the next `0.2.2` release cut across the Cargo workspace, the VS Code extension manifest, and the extension npm lockfile.

## Linting & Formatting

| Tool | Config file | Run command |
|------|-----------|-------------|
| `rustfmt` | default config | `cargo fmt --all -- --check` |
| `clippy` | workspace defaults | `cargo clippy --workspace -- -D warnings` |
| TypeScript compiler | `texpand-vscode/extension/tsconfig.json` | `npm run typecheck` |
| ESLint | `texpand-vscode/extension/eslint.config.mjs` | ad hoc/local use; CI currently relies on `tsc` rather than a dedicated lint step |

## Testing

| Aspect | Detail |
|--------|--------|
| Framework | Rust built-in test harness |
| Coverage target | No automated coverage gate in repo; ECC instructions require 80%+ for changes |
| Coverage tool | Not configured |
| E2E / integration | `texpand-core/tests/` uses an in-memory `FixtureResolver`; `fixtures/` supports CLI-style scenarios |

## CI/CD Pipeline

- `ci.yml` runs `cargo check`, `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test --workspace`, and extension `npm run typecheck`.
- `release.yml` triggers on tags matching `v*`.
- Release jobs build CLI binaries for Linux, macOS, and Windows, then build/package the VS Code extension on Ubuntu.
- Tagged artifacts are uploaded and attached to a GitHub Release via `softprops/action-gh-release`.

## Development Environment

| Requirement | Value |
|-----------|-------|
| Required tools | Rust stable toolchain, Cargo, Node.js 22 for extension work, npm, `wasm32-wasip1` target |
| Environment variables | `HOME` or `XDG_CONFIG_HOME` for CLI config discovery; `TEXPAND_*` variables are set by the VS Code wrapper at runtime |
| Dev server / watcher | `npm run watch` from `texpand-vscode/extension/` for extension bundling |
