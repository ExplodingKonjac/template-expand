---
sources:
  - "texpand-core/src/*.rs"
  - "texpand-core/tests/*.rs"
  - "texpand-cli/src/*.rs"
  - "texpand-vscode/src/*.rs"
  - "texpand-vscode/extension/src/*.ts"
  - "README.md"
---

# Implementation Details

## Entry Points

| Target | File | Purpose |
|--------|------|---------|
| Core library | `texpand-core/src/lib.rs` | Re-exports parser, expander, resolver, and compressor modules |
| CLI binary | `texpand-cli/src/main.rs` | Parses flags, loads config, resolves files, and chooses stdout/file/clipboard output |
| CLI config | `texpand-cli/src/config.rs` | Loads `texpand.toml` from explicit path or XDG/home defaults |
| WASI binary | `texpand-vscode/src/main.rs` | Reads `TEXPAND_*` env vars, invokes `expand`, and prints JSON |
| VS Code extension | `texpand-vscode/extension/src/extension.ts` | Registers commands and coordinates user-facing output handling |
| VS Code WASI bridge | `texpand-vscode/extension/src/wasm.ts` | Compiles/caches WASM, mounts paths, runs the WASI process |

## Key Algorithms & Logic

- `parser.rs` uses tree-sitter to classify includes as local or system headers, which lets the expander inline only the local subset.
- `expander.rs` recursively walks the syntax tree, tracks the current preprocessor conditional stack, and deduplicates expansions by `(resolved_path, PreprocContext)`.
- Context normalization is token-based rather than whitespace-based, so logically identical conditions like `#if A == B` and `#if A==B` are treated the same.
- Circular includes are detected via an `expanding` set representing the active recursion stack.
- `compressor.rs` walks AST leaves and removes comments/extra whitespace while preserving token boundaries, preprocessor newlines, and macro spacing.
- Standalone compression and expansion-time compression now share the same leaf-emission helper. That helper preserves user-defined literal suffixes and keeps object-like macros such as `#define LC (i << 1)` from being rewritten into function-like macros.
- The VS Code wrapper converts host paths into WASI-visible paths and mounts absolute include paths only when they exist.

## Error Handling Strategy

- Rust crates use `anyhow::Result` with contextual messages for file access, parsing, config loading, and clipboard operations.
- CLI main returns `Result<()>`, letting Cargo print concise failures without custom panic handling.
- The WASI frontend serializes success/error into JSON so the extension can present user-facing messages.
- The extension special-cases circular dependency errors to surface a more specific message in VS Code.

## Testing Strategy

| Test level | Location | What it covers |
|-----------|---------|---------------|
| Unit | `texpand-core/src/parser.rs` test module and similar co-located tests | Include classification and low-level parser behavior |
| Integration | `texpand-core/tests/*.rs` | Deep expansion chains, deduplication, circular detection, compression, conditionals, system includes |
| E2E | `fixtures/` plus CLI/manual runs | Representative filesystem trees for real-world expansion scenarios |

Recent regression coverage explicitly checks user-defined literal suffixes plus object-like and function-like macro spacing on the compressed expansion path.

## Performance Considerations

- Parse trees are cached for the duration of a single expansion run.
- Compression reuses a dedicated state machine instead of reparsing transformed output.
- The extension caches the compiled WASM module between invocations.
- No async/concurrency layer is needed; the workload is dominated by local file reads and AST traversal.
