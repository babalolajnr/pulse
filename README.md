# Pulse

A native, GPU-accelerated HTTP API client written in Rust with **GPUI** (`gpui-kit` 1.1 / official standalone `gpui` 0.3).

## Phase 1 MVP Features

- **Multi-tab workspace**: Open, switch, and close multiple concurrent API requests side-by-side.
- **Request builder**:
  - Color-coded HTTP method selector (`GET`, `POST`, `PUT`, `PATCH`, `DELETE`, `HEAD`, `OPTIONS`)
  - URL bar with Enter-to-send and **bidirectional query parameter sync** with the **Params** table
  - Toggleable **Params** and **Headers** key-value editors with automatic trailing blank row
  - **Body** editor supporting `None`, `JSON`, `XML`, `HTML`, `Text`, and `Form URL-Encoded`, with syntax highlighting (`syntect`) and one-click **Format JSON**
- **Async HTTP engine**:
  - Powered by `reqwest` (`rustls-tls`, `gzip`, `brotli`, `deflate`, cookie store) on a dedicated Tokio runtime
  - Live in-flight **Cancel** support (`Esc` or Cancel button)
- **Response inspector**:
  - Color-coded HTTP status badge, response latency, and formatted payload size
  - **Pretty / Raw** toggle with read-only syntax-highlighted response viewer (with built-in `Ctrl/Cmd+F` search) and **Copy** button
  - Scrollable **Headers** table with per-header copy
  - Binary payload detection with hex preview
- **Workspace ergonomics**:
  - Resizable horizontal/vertical split layout toggle
  - Light / Dark theme toggle

## Keyboard Shortcuts

| Action | macOS | Linux / Windows |
| --- | --- | --- |
| Send Request | `Cmd + Enter` | `Ctrl + Enter` |
| Cancel Request | `Esc` | `Esc` |
| New Tab | `Cmd + T` | `Ctrl + T` |
| Close Tab | `Cmd + W` | `Ctrl + W` |
| Focus URL Bar | `Cmd + L` | `Ctrl + L` |
| Format JSON Body | `Cmd + Shift + F` | `Ctrl + Shift + F` |

## Architecture

- `crates/core` (`pulse-core`): Pure Rust domain models, URL/body formatters, and async `HttpEngine` (zero GUI dependencies).
- `crates/app` (`pulse-app`, binary `pulse`): GPUI desktop application built on `gpui-kit` 1.1.

## Running & Testing

```bash
# Run core unit & mock-server integration tests
cargo test -p pulse-core

# Run full workspace tests (including headless GPUI UI tests)
cargo test --workspace

# Launch the desktop app (requires macOS Metal, Windows DX11/12, or Linux Wayland/X11 + Vulkan)
cargo run -p pulse-app
```

## Roadmap

- **Phase 1 (Complete)**: Multi-tab HTTP client MVP
- **Phase 2**: Git-friendly TOML collections/folders + SQLite request history & session restore
- **Phase 3**: Environments, `{{variable}}` templating & Auth helpers (Bearer, Basic, API Key, OAuth 2.0)
- **Phase 4**: Declarative assertions, embedded JS pre/post scripting (`boa_engine`), and Collection Runner
- **Phase 5**: cURL / Postman / OpenAPI import & export, Command Palette, and cross-platform packaging
