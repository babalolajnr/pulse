# Pulse

A native, GPU-accelerated HTTP API client written in Rust with **GPUI** (`gpui-kit` 1.1 / official standalone `gpui` 0.3).

## Features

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
  - Collapsible collection, history, and open-request sidebar
  - Four curated themes (Pulse Light, Pulse Dark, Dawn, and Midnight), live theme previews, system appearance, and custom JSON imports
- **Saved collections and sessions**:
  - Nested folders and reusable requests, with explicit Save and Save As and recovered unsaved drafts
  - Complete local history with response bodies, status, timing, headers, and configurable retention (30 days by default)
  - Session restoration including tabs, split layout, and last retained response; startup does not resend requests

## Keyboard Shortcuts

| Action | macOS | Linux / Windows |
| --- | --- | --- |
| Send Request | `Cmd + Enter` | `Ctrl + Enter` |
| Cancel Request | `Esc` | `Esc` |
| New Tab | `Cmd + T` | `Ctrl + T` |
| Close Tab | `Cmd + W` | `Ctrl + W` |
| Save Request | `Cmd + S` | `Ctrl + S` |
| Save Request As | `Cmd + Shift + S` | `Ctrl + Shift + S` |
| Focus URL Bar | `Cmd + L` | `Ctrl + L` |
| Format JSON Body | `Cmd + Shift + F` | `Ctrl + Shift + F` |

## Appearance and local data

Open Settings or the Theme quick switcher to preview and apply a palette. Appearance settings let you import a local GPUI-compatible JSON theme pack. For example:

```json
{
  "name": "My Theme Pack",
  "themes": [{
    "name": "Slate Violet",
    "mode": "dark",
    "colors": {
      "background": "#1c1b29",
      "foreground": "#e9e6f5",
      "primary.background": "#b5a5f4",
      "primary.foreground": "#201b35"
    }
  }]
}
```

Optional GPUI theme properties include `font.size`, `mono_font.size`, `radius`, `highlight`, and additional component or base semantic colors. Missing values inherit the mode's default palette and UI metrics. Pulse validates imported packs and stores accepted files locally. Remove an imported pack in Appearance settings.

Collections are saved in a versioned `collections.toml` file in the configured collections directory. The default is `collections/` within Pulse's OS-local application data directory. History and session snapshots are kept in `workspace.sqlite3`; preferences and imported theme packs are stored alongside it. Settings displays the current locations, and can switch to another collection directory. Complete history contains request and response data, including credentials that are sent. Retention is configurable, and entries can be deleted from History.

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
- **Phase 2 (Complete)**: Git-friendly TOML collections/folders + SQLite request history & session restore, redesigned workspace, and themes
- **Phase 3**: Environments, `{{variable}}` templating & Auth helpers (Bearer, Basic, API Key, OAuth 2.0)
- **Phase 4**: Declarative assertions, embedded JS pre/post scripting (`boa_engine`), and Collection Runner
- **Phase 5**: cURL / Postman / OpenAPI import & export, Command Palette, and cross-platform packaging
