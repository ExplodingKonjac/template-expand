---
sources:
  - "texpand-vscode/Cargo.toml"
  - "texpand-vscode/src/*.rs"
  - "texpand-vscode/extension/package.json"
  - "texpand-vscode/extension/README*.md"
  - "texpand-vscode/extension/l10n/*.json"
  - "texpand-vscode/extension/package.nls*.json"
  - "texpand-vscode/extension/src/*.ts"
---

# Module: texpand-vscode

## Responsibility

VS Code frontend composed of a Rust WASI process and a TypeScript extension host wrapper. It runs the same core expansion logic inside editor workflows and returns results to the clipboard or a sibling file.

The Rust crate, extension manifest, and extension lockfile are now aligned on version `0.2.2`, and this module owns the extension-localized strings and README surface.

## Entry Points

- `texpand-vscode/src/main.rs`
- `texpand-vscode/extension/src/extension.ts`
- `texpand-vscode/extension/src/wasm.ts`

## Key Dependencies

- `texpand-core`
- `serde_json`
- `@vscode/wasm-wasi`
- `esbuild`
- `@vscode/vsce`

## Notable Patterns

- The Rust side communicates with the extension through a JSON stdout envelope.
- Host paths are translated into WASI-visible mount points before process launch.
- The extension caches the compiled WebAssembly module and dynamically mounts absolute include paths.
