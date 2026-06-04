---
sources:
  - ".claude/CLAUDE.md"
  - "Cargo.toml"
  - "texpand-core/Cargo.toml"
  - "texpand-cli/Cargo.toml"
  - "texpand-vscode/Cargo.toml"
  - "texpand-vscode/extension/eslint.config.mjs"
  - "texpand-vscode/extension/tsconfig.json"
  - "texpand-vscode/extension/src/*.ts"
  - "texpand-core/src/*.rs"
---

# Project Conventions

> Agents MUST read and follow these conventions.

## Coding Conventions

| Aspect | Rule | Config |
|--------|------|--------|
| Formatter | Use `rustfmt` defaults for Rust sources | default `rustfmt` |
| Linter | `cargo clippy --workspace -- -D warnings` must pass | workspace/CI |
| Max line length | Not explicitly configured | — |
| Indentation | Rust uses standard formatter output; TypeScript codebase uses 4-space indentation in practice | source files |
| Quote style | Rust strings normal; TypeScript uses single quotes | `texpand-vscode/extension/src/*.ts` |
| Semicolons | Required in TypeScript; standard Rust statement style | source files |
| Trailing commas | Preferred where formatter inserts them | source files |

## Naming Conventions

| Category | Convention | Example |
|----------|-----------|---------|
| Files / modules | Rust modules use `snake_case`; docs use kebab/flat names | `expander.rs`, `test_basic_expansion.rs` |
| Variables | `snake_case` in Rust, `camelCase` in TypeScript | `include_paths`, `outputMode` |
| Constants | `UPPER_SNAKE_CASE` | `WASI_SDK_VERSION` |
| Functions / methods | `snake_case` in Rust, `camelCase` in TypeScript | `extract_subject`, `showConfigQuickPick` |
| Types / classes / components | `PascalCase` | `ExpandOptions`, `FixtureResolver` |

## Architectural Rules

- `texpand-core` must remain I/O-free. All file access goes through the `FileResolver` trait.
- Frontends should stay thin and adapt runtime-specific inputs/outputs into the shared `expand` API.
- System includes (`#include <...>`) are preserved; local includes are expanded.
- Compression must remain syntax-aware and should not be replaced with regex-based minification.
- Object-like macro spacing must be preserved during compression; shared compressor helpers should be preferred over duplicated emission logic.
- **Forbidden**: direct `std::fs`/`std::io` use inside `texpand-core`.

## File Organization

| What | Where | Notes |
|------|-------|-------|
| Source code | `texpand-core/src`, `texpand-cli/src`, `texpand-vscode/src`, `texpand-vscode/extension/src` | Organized by crate/frontend responsibility |
| Tests | `texpand-core/tests` | Integration-style coverage around the expansion engine |
| Configuration | repo root, `.github/workflows/`, `texpand-vscode/extension/` | Cargo and npm metadata live next to their package roots |
| Documentation | `README.md`, `.claude/CLAUDE.md`, `.agents/project-tracker/` | README is user-facing; tracker docs are maintenance-facing |

## Import / Module Conventions

- **Import style**: Rust uses explicit module paths; TypeScript uses relative imports between extension files.
- **Module visibility**: public exports are intentionally small in `texpand-core`; helper state stays private to module files.
- **Circular dependencies**: code-level circular module dependencies are avoided; circular C/C++ include graphs are treated as runtime errors by the product.

## Error Handling

- **Error representation**: `anyhow::Result` is the common error type across Rust crates.
- **Error propagation**: use `?` and add `.context(...)` where the failing operation needs file/path context.
- **Error context**: missing files, parse failures, config failures, and clipboard problems should retain actionable context.
- **Panics / asserts**: acceptable in tests; production paths should return errors instead.

## Testing Conventions

- **Test location**: core behavior is covered in separate files under `texpand-core/tests`.
- **Test naming**: `test_<behavior>.rs` or descriptive snake_case test functions.
- **Coverage target**: no repository-enforced threshold, but change work should maintain broad coverage of parser/expander/compressor behavior.
- **Mocking strategy**: prefer `FixtureResolver` and in-memory source maps rather than external filesystem fixtures for unit/integration tests.

## Documentation Conventions

- **Doc comments**: present on key public APIs and module-level responsibilities in Rust.
- **README**: acts as the primary end-user guide for CLI and extension usage.
- **CHANGELOG**: not present; recent intent is inferred from git history and tracker docs.

## Agent Instructions

- Use the Rust workspace as the source of truth; do not bypass `texpand-core` invariants in frontend changes.
- Prefer `cargo build --workspace`, `cargo test --workspace`, `cargo fmt --all`, and `cargo clippy --workspace -- -D warnings` for verification.
- When touching extension code, also run `npm run typecheck` from `texpand-vscode/extension/`.
- Keep changes small, preserve monorepo boundaries, and document any new runtime/config assumptions.
