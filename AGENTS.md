# AGENTS.md

These instructions apply throughout the repository. Template-Expand turns a C or C++ project into a single source file for submission to an online judge. Preserve preprocessing behavior first. When optimizing output size, compare the generated files for the same inputs, include paths, and flags.

## Where to make changes

- Keep shared behavior in `texpand-core`. It performs no file I/O. Both frontends pass the entry source to `expander::expand` and implement `FileResolver` for dependencies.
- In `texpand-core/src/`, `lexer.rs` recognizes preprocessing tokens, `parser.rs` groups logical directives and conditional branches, `expander.rs` plans replacements in source order, and `compressor.rs` removes comments and unnecessary whitespace. Keep tokenization shared between expansion and compression.
- `texpand-cli` owns native file access, CLI arguments, configuration, and clipboard output. The Cargo binary is `texpand-cli`. The README uses `texpand` as shorthand.
- `texpand-vscode/src/main.rs` and `texpand-vscode/extension/src/wasm.ts` implement the two sides of the WASI interface. Check both when changing mounted paths, environment variables, or the result format. Reserve stdout for a single JSON result and send logs to stderr.

## Expansion and compression

- Expand quoted includes at their original location. Use `include_candidates` to search the immediate includer's directory first, then configured directories in order. Key file identity by the resolved path. The CLI canonicalizes native paths and WASI normalizes guest paths.
- Caching a parsed file does not imply it can be skipped. Preserve repeated system includes and unguarded local includes. X-macro lists can produce different code on each inclusion. A conventional guard can be cleared by `#undef`.
- Apply `#pragma once` only when execution reaches it. At a conditional join, intersect the branches' `must` sets and take the union of their `may` sets. Include the fallthrough path when a conditional can select no arm. Skip a file protected on every reachable path. If only some paths protect it, emit a guard macro around the later expansion.
- Skip dependencies in provably inactive branches. Report unresolved active includes and unprotected cycles with source context. See the root README for unsupported constructs.
- Preserve logical directive lines, continuations, literals, token boundaries, and whitespace observable through macro stringification. For example, joining `x + ++y` as `x+++y` changes which operand is incremented.

## Verification

Run the Rust CI checks from the repository root with stable Rust (edition 2024).

```sh
cargo check --workspace
cargo fmt --all -- --check
cargo clippy --workspace -- -D warnings
cargo test --workspace
```

The workspace tests include `texpand-cli/tests/differential.rs`. Install `gcc`, `g++`, `clang`, and `clang++` with C17 and C++23 support. Keep these tests enabled in the normal test run.

- Reproduce parsing and expansion bugs with small cases in `texpand-core/tests/` using `FixtureResolver`. Run `cargo test -p texpand-core` for fast feedback.
- For behavior that depends on preprocessing, add a differential case with the relevant macro configurations. The harness compares exit status and stdout for the original, expanded, and compressed programs. Generated files compile without access to the project's headers.
- Inspect actual output with `cargo run -p texpand-cli -- fixtures/diamond/main.cpp -c`. Use `--no-compress` in place of `-c` to inspect expansion alone.

For CLI and WASI parity, install the `wasm32-wasip1` target and Wasmtime, then run from the root.

```sh
cargo build -p texpand-vscode --target wasm32-wasip1 --release
TEXPAND_TEST_WASM="$PWD/target/wasm32-wasip1/release/texpand-vscode.wasm" \
  cargo test -p texpand-cli --test differential
```

## VS Code extension

Use Node.js 22 in `texpand-vscode/extension/`. Run `npm ci` and `npm run typecheck` as in CI. For a VSIX build, create `pkg/` with `mkdir -p pkg`, run `npm run package`, and verify the archive contains `extension/pkg/texpand-vscode.wasm`.

Use `vscode.l10n` for runtime strings and `package.nls*.json` for manifest strings. Run `npm run l10n:export` after changing runtime strings and update the translations in `l10n/`. Keep the English and Chinese extension READMEs in sync when changing user-facing behavior. The root README is in Chinese.
