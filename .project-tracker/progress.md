# Progress

## Current Phase

Preparing the `0.2.2` maintenance release with compressor correctness fixes and aligned package metadata.

## Completed

- [x] Workspace split into `texpand-core`, `texpand-cli`, and `texpand-vscode`
- [x] Tree-sitter-based C/C++ parsing and include classification
- [x] Recursive expansion with circular dependency detection
- [x] Token-aware compression that preserves preprocessor semantics
- [x] VS Code extension commands for clipboard and new-file output
- [x] GitHub Actions CI for check/fmt/clippy/test/typecheck
- [x] Tagged release workflow for native binaries and `.vsix` artifacts
- [x] Localization support and `saveBeforeExpansion` extension setting
- [x] Shared compressor leaf-emission path to preserve object-like macro spacing during compressed expansion
- [x] Version manifests aligned on `0.2.2` across workspace crates and the VS Code extension package

## Known Issues / Technical Debt

- [ ] No automated coverage reporting or coverage gate despite strong test coverage intent
- [ ] No dedicated lint step for the TypeScript extension in CI beyond `tsc`
- [ ] Tracker ownership remains intentionally selective for local editor settings and user-specific harness files

## Recent Work

- local: fixed compressed macro spacing so object-like macros no longer become function-like during expansion
- local: added regression tests for object-like and function-like macro spacing on the compressed path
- local: bumped workspace and extension manifest versions to `0.2.2`
- `be1ebb2` merged PR #7 into `main`
- `d0fff49` fixed formatting to satisfy CI
- `28063d3` updated project tracker materials
- `82fbc62` fixed compression handling for user-defined literals
- `100872e` corrected `zh-cn` localization casing
- `65b49e1` added localization support
- `72d230f` added `saveBeforeExpansion` configuration

## Next Steps

- Add explicit coverage tooling/reporting for the Rust core.
- Consider extension-side lint enforcement in CI.
- Evaluate end-to-end tests for the VS Code wrapper around the WASI process.
- Cut and validate the `0.2.2` release artifacts once remaining lockfile/versioning workflow decisions are settled.
