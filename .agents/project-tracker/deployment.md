---
sources:
  - ".github/workflows/release.yml"
  - "Cargo.toml"
  - "texpand-cli/Cargo.toml"
  - "texpand-vscode/Cargo.toml"
  - "texpand-vscode/extension/package.json"
  - "texpand-vscode/extension/package-lock.json"
---

# Deployment

## Build Artifacts

| Artifact | Format | How to build |
|----------|--------|-------------|
| `texpand-cli` | Native executable | `cargo build -p texpand-cli --release --target <triple>` |
| `texpand-vscode.wasm` | WASI/WASM module | `cargo build -p texpand-vscode --target wasm32-wasip1 --release` |
| `texpand-vscode-<version>.vsix` | VS Code extension package | `npm run vscode:prepublish && npm run package` in `texpand-vscode/extension/` |

## Packaging

- CLI packaging is target-specific binary output renamed to `texpand-<target>`.
- Extension packaging depends on the WASM artifact plus bundled TypeScript output and is wrapped into a `.vsix`.
- The current in-repo manifest/package version target is `0.2.2`, including the extension package lockfile root package entry.
- Release automation uploads all artifacts to a tagged GitHub Release.

## Environments

| Environment | URL / target | Promotion from | Notes |
|------------|-------------|---------------|-------|
| Local development | developer machine | -- | Run Cargo and npm commands directly |
| GitHub Actions release build | GitHub-hosted runners | local/tagged source | Produces distributable binaries and VSIX |
| GitHub Release | repository releases page | release workflow | Distribution target for downloadable artifacts |

## Health Checks

| Check | Endpoint / command | Expected |
|-------|-------------------|----------|
| Rust workspace validation | `cargo check --workspace` | Exit code 0 |
| Test suite | `cargo test --workspace` | Exit code 0 |
| Extension typecheck | `npm run typecheck` | Exit code 0 |
| Packaging smoke check | `npm run package` | `.vsix` created successfully |

## Monitoring & Alerts

- No runtime production service exists, so monitoring is limited to CI/build failures and release workflow status.

## Rollback Procedure

1. Remove or supersede the problematic GitHub Release/tag.
2. Rebuild from the last known good commit/tag.
3. Re-upload corrected CLI binaries and VSIX artifact.
4. If the issue is extension-specific, publish or distribute a replacement VSIX built from the fixed tag.
