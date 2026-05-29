---
sources:
  - "texpand-cli/Cargo.toml"
  - "texpand-cli/src/*.rs"
  - "README.md"
---

# Module: texpand-cli

## Responsibility

Native command-line frontend for expanding files from the local filesystem, reading optional user config, and returning output through stdout, a file, or the clipboard.

This frontend now benefits from the shared compressed-emission fix because the `-c` path goes through `texpand-core`'s expansion-time compressor.

## Entry Points

- `texpand-cli/src/main.rs`
- `texpand-cli/src/config.rs`

## Key Dependencies

- `texpand-core`
- `clap`
- `toml`
- `arboard`
- `nix` on Linux for clipboard persistence via fork

## Notable Patterns

- CLI flags override config values where both are present.
- `-` is supported as stdin input, with the current directory used as the include base.
- Linux clipboard writes fork a child process so clipboard ownership survives parent exit.
