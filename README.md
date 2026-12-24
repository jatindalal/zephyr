# Zephyr

A notes app that feels like a breeze. Local-first, markdown-friendly, built in
Rust with GPUI and SQLite, with an MCP server so agents can read and write your
notes.

## Features

- Create, edit, search and delete notes, stored in a single SQLite file.
- Full-text search (SQLite FTS5) across titles and bodies.
- Markdown preview rendered natively in GPUI, with three view modes: editor,
  half-split editor + preview, and preview only.
- Notebooks and tags: organise notes into notebooks, tag them, filter the list
  by notebook, tag and search query, and assign both from the editor header.
- Vim mode enabled by default with configurable keybindings, plus vim-style
  keyboard navigation for the note list.
- Light and dark built-in themes, plus custom themes defined in the config
  file. Toggle themes at runtime from the sidebar footer or with a shortcut.
- Autosave on every edit; no save button.
- Notes created or edited by an agent through the MCP server show up in the
  open app within about a second.
- Native desktop window on macOS, Windows and Linux via [GPUI](https://gpui.rs).
- IME, text selection, copy/cut/paste and undo/redo.

## Workspace

```
crates/
  zephyr-core/   SQLite store, note model, search, notebooks, tags. No UI deps.
  zephyr-app/    GPUI desktop app. Binary: zephyr
  zephyr-mcp/    MCP stdio server. Binary: zephyr-mcp
docs/
  SYNC_AND_MOBILE.md   Notes on sync ideas and mobile support.
config.example.toml    Every configuration option with defaults.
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

### Where data lives

Both binaries open the same database at the platform data directory:

- macOS: `~/Library/Application Support/zephyr/notes.db`
- Linux: `$XDG_DATA_HOME/zephyr/notes.db` (or `~/.local/share/zephyr/notes.db`)
- Windows: `%APPDATA%\zephyr\notes.db`

Set `ZEPHYR_DB=/path/to/notes.db` to override it for either binary.

Configuration lives at:

- macOS: `~/Library/Application Support/zephyr/config.toml`
- Linux: `$XDG_CONFIG_HOME/zephyr/config.toml` (or `~/.config/zephyr/config.toml`)
- Windows: `%APPDATA%\zephyr\config.toml`

Set `ZEPHYR_CONFIG=/path/to/config.toml` to override it. See
[`config.example.toml`](config.example.toml) for a complete example.

## Keyboard shortcuts

`secondary` means Cmd on macOS and Ctrl on Windows/Linux.

| Action                         | Default                          |
| ------------------------------ | -------------------------------- |
| New note                       | `secondary-n`                    |
| Focus search                   | `secondary-f`                    |
| Focus notes list / editor      | `ctrl-h` / `ctrl-l`              |
| Cycle view mode (edit/split/preview) | `secondary-e`              |
| Cycle theme                    | `secondary-shift-t`              |
| Undo / redo                    | `secondary-z` / `secondary-shift-z` |
| Select all, copy, cut, paste   | `secondary-a/c/x/v`              |
| Quit                           | `secondary-q`                    |

All of these are configurable under `[keys]` in `config.toml`.

### Notes list navigation

Click the notes list or press `ctrl-h` to focus it; the list has its own
keybinding context (`NoteList`):

| Action             | Default  |
| ------------------ | -------- |
| Next / previous    | `j` / `k` |
| First / last       | `g g` / `G` |
| Open note and focus body | `enter` |
| Back to editor     | `h`      |
| Focus search       | `/`      |
| New note           | `o`      |
| Delete note        | `d d`    |

## Vim mode

Vim editing is enabled by default (`[vim] enabled = true`). The title and body
editors start in Normal mode when a note is opened; new notes start with the
title in Insert mode. The status bar at the bottom shows the current mode.

Supported normal/visual commands:

- Motions: `h j k l`, `w b e`, `0 ^ $`, `gg G`, `f/F/t/T{char}`, with counts
  (`3j`, `d2w`, …).
- Enter insert mode: `i a I A o O`.
- Operators: `d`, `c`, `y` with motions or doubled for lines (`dd`, `cc`,
  `yy`), plus `x`, `X`, `r<char>`, `J` (`d$`/`c$` work as expected).
- Paste: `p`, `P`; undo: `u` (and `secondary-z`).
- Visual mode: `v`, `V` with motions and `d`/`c`/`y`.
- `Esc` (or `ctrl-c` in Insert mode) returns to Normal mode.

Every command can be remapped under `[vim.keys]` in `config.toml`; key names
match the sections in `config.example.toml`. Setting `enabled = false` turns
off modal editing entirely (the app-wide note list bindings still work).

## Markdown and views

Bodies are edited as markdown. Press `secondary-e` or use the Edit / Split /
Preview buttons in the header to switch between:

- **Edit** — full-width editor.
- **Split** — editor and rendered preview side by side.
- **Preview** — full-width rendered markdown.

The preview renders headings, paragraphs, emphasis, strikethrough, inline code
and fenced code blocks, links, images (as labelled placeholders), ordered and
unordered lists, task lists, block quotes, horizontal rules and tables. The
starting view mode can be set with `view = "editor" | "split" | "preview"`.

## Themes

`theme = "light"` and `theme = "dark"` are built in. Add custom themes under
`[themes.<name>]` in `config.toml`; any omitted color inherits from the light
palette (or the dark palette for a theme named `dark`). Colors are `#rrggbb`
or `#rrggbbaa`. Switch themes at runtime with the sidebar footer button or
`secondary-shift-t`; the selected theme in the config file is used on startup.

## Notebooks and tags

- The sidebar lists notebooks and tags above the notes list. Click a notebook
  or tag to filter; click again to clear a tag. Search, notebook and tag
  filters combine.
- Create a notebook with `+` in the Notebooks header; delete one with `×`
  (notes are kept and become unfiled).
- In the editor header, click the notebook pills under the title to file the
  note, click `×` on a tag chip to remove it, and type in the tag field then
  press Enter to add one or more tags (separated by spaces or commas).
- New notes inherit the selected notebook filter and clear the tag filter.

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

| Tool              | Arguments                                  | Purpose                                              |
| ----------------- | ------------------------------------------ | ---------------------------------------------------- |
| `list_notes`      | `query?`, `notebook?`, `tag?`              | List notes, newest first, with optional filters.     |
| `search_notes`    | `query`, `notebook?`, `tag?`               | Full-text search, returns previews.                  |
| `get_note`        | `id`                                       | Fetch one note with body, notebook and tags.         |
| `create_note`     | `title?`, `body?`, `notebook?`, `tags?`    | Create a note (notebook created if missing).         |
| `update_note`     | `id`, `title?`, `body?`, `notebook?`, `tags?` | Update fields; `null` notebook clears it.         |
| `delete_note`     | `id`                                       | Delete a note permanently.                           |
| `list_notebooks`  | —                                          | List notebooks with note counts.                     |
| `create_notebook` | `name`                                     | Create a notebook (or return the existing one).      |
| `delete_notebook` | `id`                                       | Delete a notebook; its notes become unfiled.         |
| `list_tags`       | —                                          | List tags with note counts.                          |

Notes are returned as JSON objects with `id`, `title`, `body`, `created_at`,
`updated_at`, `notebook_id` and `tags`; list results contain `id`, `title`,
`preview`, `updated_at`, `notebook_id` and `tags`.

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
- The app watches SQLite's `PRAGMA data_version` and refreshes the note list,
  notebooks, tags and open note when another process (for example the MCP
  server) commits a change.
- Schema migrations are versioned with `PRAGMA user_version`; version 1
  databases are upgraded in place to the notebook/tag schema (version 2).
- Note IDs are UUIDs and timestamps are Unix seconds, chosen with future sync
  in mind. See [docs/SYNC_AND_MOBILE.md](docs/SYNC_AND_MOBILE.md).
