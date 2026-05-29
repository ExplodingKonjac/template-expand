---
sources:
  - "Cargo.toml"
  - "texpand-core/src/*.rs"
  - "texpand-cli/src/*.rs"
  - "texpand-vscode/src/*.rs"
---

# Data Model

N/A — the project has no persistent application data model, database schema, or migration layer.

## Entities

| Entity | Key fields | Notes |
|--------|-----------|-------|
| `ExpandOptions` | `compress` | Runtime option passed into expansion requests |
| `PreprocContext` | stack of `PreprocDirective` | Internal structural key used to decide deduplication scope |
| `TexpandConfig` | `include_paths`, `default_compress` | User config loaded by the CLI only |
| `ExpandResult` | `success`, `data`, `error` | JSON envelope emitted by the WASI frontend |
| `CompressorState` | `output`, `prev_last`, `compound_depth`, `body_nl_counter` | Internal state machine that now drives shared leaf emission behavior for compressed output |

## Relationships

| From | To | Cardinality | Description |
|------|----|------------|-------------|
| `ExpandState` | cached parse tree | 1:N | One expansion run caches many parsed files |
| `PreprocContext` | expanded include file | 1:N | A single conditional context may expand multiple headers |
| `TexpandConfig` | CLI invocation | 1:1 | Config is loaded once per command run and overridden by flags |

## Schema Migrations

| Aspect | Detail |
|--------|--------|
| Tool | N/A |
| Location | N/A |
| Strategy | No persistent schema exists |

## Caching

| Cache | Strategy | TTL | Invalidation |
|-------|---------|-----|-------------|
| Tree-sitter tree cache | In-memory per-run | Lifetime of one expansion call | Dropped after the process/request finishes |
| Compiled WASM module | In-memory inside extension host | Extension host lifetime | Rebuilt when extension process reloads |
