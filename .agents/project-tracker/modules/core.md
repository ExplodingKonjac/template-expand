---
sources:
  - "texpand-core/Cargo.toml"
  - "texpand-core/src/*.rs"
  - "texpand-core/tests/*.rs"
---

# Module: texpand-core

## Responsibility

Shared expansion engine for all frontends. It parses C/C++ code, resolves local includes through an abstract resolver, preserves system includes, and optionally compresses the final output.

## Entry Points

- `texpand-core/src/lib.rs`
- `texpand-core/src/expander.rs`
- `texpand-core/src/parser.rs`
- `texpand-core/src/compressor.rs`
- `texpand-core/src/resolver.rs`

## Key Dependencies

- `tree-sitter`
- `tree-sitter-cpp`
- `anyhow`
- `serde`

## Notable Patterns

- No direct filesystem I/O.
- Expansion deduplication is keyed by preprocessing context.
- Shared compressor leaf emission avoids semantic drift between standalone compression and compressed expansion, including user-defined literal suffixes and object-like macro spacing.
- Integration tests use `FixtureResolver` to keep scenarios deterministic and fast.
