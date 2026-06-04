---
sources:
  - "Cargo.toml"
  - "texpand-core/src/*.rs"
  - "texpand-cli/src/*.rs"
  - "texpand-vscode/src/*.rs"
  - "texpand-vscode/extension/src/*.ts"
  - ".claude/CLAUDE.md"
---

# Architecture

## Overview

The repository is a small monorepo: one pure Rust library plus two frontends that provide environment-specific file access and output handling.

```text
+---------------------------+         +-------------------------------+
| User source: main.cpp     |         | VS Code workspace / local FS  |
+-------------+-------------+         +---------------+---------------+
              |                                           |
              v                                           v
      +-------+--------+                         +--------+--------+
      | Frontend layer |                         | FileResolver    |
      | CLI or WASM    +------------------------>+ implementation  |
      +-------+--------+                         +--------+--------+
              |                                           |
              v                                           |
      +-------+-------------------------------------------+--------+
      |                texpand-core                               |
      | parser.rs -> expander.rs -> compressor.rs                 |
      +--------------------------+--------------------------------+
                                 |
                                 v
                    Expanded single-file C/C++ output
```

## Module Breakdown

| Module / Crate | Responsibility | Key types / exports |
|---------------|---------------|--------------------|
| `texpand-core` | Parse C/C++ code, resolve include graphs, inline local headers, preserve or compress output | `expand`, `ExpandOptions`, `FileResolver`, `CompressorState` |
| `texpand-cli` | Native command entry point, config loading, filesystem resolution, clipboard/file/stdout output | `Cli`, `FsResolver`, `TexpandConfig` |
| `texpand-vscode` | Rust WASI entry point that adapts env vars to `texpand-core` and emits JSON | `WasiFsResolver`, `ExpandResult` |
| `texpand-vscode/extension` | VS Code activation, command registration, WASI process orchestration, clipboard/new-file UX | `activate`, `runExpansion`, `expandWithProcess` |

## Data Flow

1. A frontend receives the entry file path and user options such as compression and include paths.
2. The frontend builds a `FileResolver` implementation appropriate to its runtime.
3. `texpand-core::expand` parses the entry file with tree-sitter and recursively walks `#include` directives.
4. Local includes are resolved and expanded once per preprocessing context; system includes are preserved in output.
5. Optional compression rewrites the output by traversing syntax leaves instead of using text-level minification, with shared leaf-emission rules between standalone compression and expansion-time compression.
6. The frontend writes the final text to stdout, clipboard, a file, or a JSON payload.

## Design Patterns

- Resolver abstraction -- `FileResolver` keeps `texpand-core` independent from native filesystem and VS Code workspace APIs.
- Context-sensitive deduplication -- include expansion keys combine file path and preprocessor context so the same header can appear in different conditional branches when required.
- Cached parsing -- `ExpandState` stores parsed trees by path within a run to avoid repeated tree-sitter work.
- Shared token emission -- compressor and compressed-expansion paths reuse the same leaf emission rules so macro spacing semantics stay consistent.
- Thin adapters -- CLI and VS Code crates mainly translate environment concerns into the shared core API.

## Security Boundaries

- Only local/project files are read; there is no network API surface in the codebase.
- The extension constrains WASI file access through explicit mount points rather than arbitrary host access.
- CLI configuration is parsed from TOML and command flags instead of executing user-provided scripts.
- Error messages carry file names and parse context, but there is no secrets/config credential surface in the repo.
