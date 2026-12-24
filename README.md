# Zephyr

A notes app that feels like a breeze. Local-first, plain text, built in Rust
with GPUI and SQLite, with an MCP server so agents can read and write your
notes.

## Features

- Create, edit, search and delete notes, stored in a single SQLite file.
- Full-text search (SQLite FTS5) across titles and bodies.
- Autosave on every edit; no save button.
- Notes created or edited by an agent through the MCP server show up in the
  open app within about a second.
- Native desktop window on macOS, Windows and Linux via [GPUI](https://gpui.rs).
- Keyboard support: text selection, copy/cut/paste, multi-line editing, IME.

## Workspace

```
crates/
  zephyr-core/   SQLite store, note model, search. No UI dependencies.
  zephyr-app/    GPUI desktop app. Binary: zephyr
  zephyr-mcp/    MCP stdio server. Binary: zephyr-mcp
docs/
  SYNC_AND_MOBILE.md   Notes on sync ideas and mobile support.
```

`zephyr-core` is deliberately UI-free so it can be reused by a sync daemon,
a CLI or mobile bindings later.

## Prerequisites

- Latest stable Rust (`rustup update stable`).
- macOS: Xcode / Metal shader tools.
- Windows: MSVC C++ build tools and the Windows SDK.
- Linux: `pkg-config`, `clang`/`libclang` (bindgen), and the Wayland/X11
  development packages. See <https://gpui.rs/docs/installation/>.

SQLite is compiled from source (`rusqlite` `bundled`), so no system SQLite is
needed.

## Build and run

```sh
cargo run -p zephyr-app        # desktop app -> target/debug/zephyr
cargo run -p zephyr-mcp        # MCP server -> target/debug/zephyr-mcp
cargo test --workspace
```

### Where notes live

Both binaries open the same database at the platform data directory:

- macOS: `~/Library/Application Support/zephyr/notes.db`
- Linux: `$XDG_DATA_HOME/zephyr/notes.db` (or `~/.local/share/zephyr/notes.db`)
- Windows: `%APPDATA%\zephyr\notes.db`

Set `ZEPHYR_DB=/path/to/notes.db` to override it for either binary.

## Keyboard shortcuts

| Action                | macOS  | Windows / Linux |
| --------------------- | ------ | --------------- |
| New note              | Cmd+N  | Ctrl+N          |
| Focus search          | Cmd+F  | Ctrl+F          |
| Move title to body    | Enter in title | Enter in title |
| Select all            | Cmd+A  | Ctrl+A          |
| Copy / cut / paste    | Cmd+C/X/V | Ctrl+C/X/V   |
| Quit                  | Cmd+Q  | Ctrl+Q         |

In the body editor, Enter inserts a newline, Home/End move to the start/end of
the visual line, and Up/Down move between wrapped lines, with Shift extending
the selection.

## MCP server

`zephyr-mcp` speaks MCP over stdio (newline-delimited JSON-RPC 2.0) and
operates directly on the same SQLite database as the app. All logs go to
stderr; stdout is reserved for the protocol.

Example client configuration (Claude Desktop, Cursor, or any stdio MCP client):

```json
{
  "mcpServers": {
    "zephyr": {
      "command": "/absolute/path/to/zephyr-mcp"
    }
  }
}
```

Add `"env": { "ZEPHYR_DB": "/absolute/path/to/notes.db" }` if you use a custom
database location. The server accepts the `2025-06-18`, `2025-03-26` and
`2024-11-05` protocol versions.

Tools:

| Tool           | Arguments                          | Purpose                                      |
| -------------- | ---------------------------------- | -------------------------------------------- |
| `list_notes`   | `query?`                           | List notes, newest first; optional search.   |
| `search_notes` | `query`                            | Full-text search, returns previews.          |
| `get_note`     | `id`                               | Fetch one note with its full body.           |
| `create_note`  | `title?`, `body?`                  | Create a note and return it.                 |
| `update_note`  | `id`, `title?`, `body?`            | Update fields, leaving omitted ones intact.  |
| `delete_note`  | `id`                               | Delete a note permanently.                   |

Notes are returned as JSON objects with `id`, `title`, `body`, `created_at`
and `updated_at` (Unix seconds); list results contain `id`, `title`, `preview`
and `updated_at`.

## Release builds and static linking

The release profile enables LTO, a single codegen unit, symbol stripping and
`panic = "abort"`. `.cargo/config.toml` enables the static C runtime for
Windows MSVC and Linux musl targets.

- **Linux (statically linked Rust/SQLite):**

  ```sh
  rustup target add x86_64-unknown-linux-musl
  cargo build --release --target x86_64-unknown-linux-musl -p zephyr-app -p zephyr-mcp
  ```

  The Rust standard library, SQLite and the C runtime are linked statically.
  The desktop app still loads the platform's X11/Wayland/GL libraries at
  runtime, as any GUI app must.

- **Windows (single self-contained `.exe`):**

  ```sh
  cargo build --release --target x86_64-pc-windows-msvc -p zephyr-app -p zephyr-mcp
  ```

  The MSVC CRT and SQLite are linked statically; only the standard Windows
  system DLLs are used.

- **macOS:** Apple does not support fully static binaries because applications
  must dynamically link system frameworks (Metal, AppKit, CoreText). The
  produced binaries link only against macOS system libraries and are otherwise
  self-contained. Build arm64 and x86_64 separately (or with `lipo`) for a
  universal app.

`zephyr-mcp` has no GUI dependency on any platform, so it is fully static on
Linux and Windows and needs only system libraries on macOS.

## Design notes

- All edits write to SQLite immediately. WAL mode and a busy timeout let the
  app and the MCP server use the same database concurrently.
- The app watches SQLite's `PRAGMA data_version` and refreshes the note list
  when another process (for example the MCP server) commits a change.
- Note IDs are UUIDs and timestamps are Unix seconds, chosen with future sync
  in mind. See [docs/SYNC_AND_MOBILE.md](docs/SYNC_AND_MOBILE.md).
