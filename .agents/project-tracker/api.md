---
sources:
  - "texpand-cli/src/*.rs"
  - "texpand-vscode/src/*.rs"
  - "texpand-vscode/extension/src/*.ts"
  - "texpand-vscode/extension/package.json"
  - "README.md"
---

# API Reference

N/A — the repository exposes a CLI and a VS Code command surface, not an HTTP or RPC API.

## Endpoints

| Method | Path | Auth | Description |
|--------|------|------|-------------|
| N/A | N/A | N/A | No network endpoints are implemented |

## Request / Response

### CLI surface

- Input: source file path or `-` for stdin, plus flags for include paths, compression, output file, clipboard, and config.
- Output: expanded C/C++ text to stdout, a file, or the clipboard.

### VS Code WASI process contract

**Request:**

- Environment variables:
  - `TEXPAND_ENTRY_PATH`
  - `TEXPAND_COMPRESS`
  - `TEXPAND_INCLUDE_PATHS`

**Response:**

```json
{
  "success": true,
  "data": "expanded C/C++ text",
  "error": null
}
```

The extension surface remains local-only; the current manifest version is `0.2.2`, but the request/response contract is unchanged by this maintenance update.

## Rate Limiting

| Window | Limit | Behavior |
|--------|-------|----------|
| N/A | N/A | No network service exists |

## Pagination

Not applicable.
