# Zephyr

A notes app that feels like a breeze. Local-first, markdown-friendly, built in
Rust with GPUI and SQLite, with an MCP server so agents can read and write your
notes.

## Features

- Create, edit, search and delete notes, stored in a single SQLite file.
- Full-text search (SQLite FTS5) across titles and bodies.
- Markdown preview rendered natively in GPUI, with three view modes: editor,
  half-split editor + preview, and preview only.
- Raw-markdown syntax highlighting in the editor (headings, emphasis, code
  spans/blocks, links, lists, quotes and rules).
- Notebooks and tags: organise notes into notebooks, tag them, filter the list
  by notebook, tag and search query, and assign both from the editor header.
- Search qualifiers for tags, notebooks and dates (`tag:`, `notebook:`,
  `date:`, `after:`, `before:`) plus a random-note shortcut.
- Vim mode enabled by default with configurable keybindings, plus vim-style
  keyboard navigation for the note list and panes (`ctrl-h/j/k/l`).
- Light and dark built-in themes, plus custom themes defined in the config
  file. Toggle themes at runtime from the sidebar footer or with a shortcut.
- Settings panel for theme, startup view, vim mode and sync; changes are
  saved to the config file.
- Multi-device sync through a self-hosted `zephyr-server` on any machine or
  IP address (LAN, Tailscale, VPN, VPS): local-first notes with background
  push/pull, tombstones for deletes and a subtle green/grey sync dot in the
  app. Configure the server address right in the Settings panel.
- Embedded web app served by `zephyr-server` at `/` — a responsive
  Safari-friendly notes editor with markdown preview, notebooks, tags, search
  and filters, so no mobile app deployment is needed.
- Resizable notes list (drag the divider; width is remembered) and a
  responsive layout that switches to a single-pane mobile-style view on
  narrow windows.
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
  zephyr-server/ Sync server + embedded web app. Binary: zephyr-server
docs/
  SYNC_AND_MOBILE.md   Notes on sync ideas and mobile support.
  SYNC_SERVER.md       Sync server + web app guide (any server/IP; Raspberry Pi example).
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
cargo run -p zephyr-server     # sync server + web app (default 0.0.0.0:8787)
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
| Previous / next note           | `ctrl-k` / `ctrl-j`              |
| Random note                    | `secondary-r`                    |
| Open settings                  | `secondary-,`                    |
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
| Open note and focus body | `enter` or `l` |
| Back to editor     | `h`      |
| Focus search       | `/`, `; f` or `; r` |
| New note           | `o`      |
| Delete note        | `d d`    |

## Vim mode

Vim editing is enabled by default (`[vim] enabled = true`) and aims to cover
the everyday VSCodeVim / Zed vim feature set. The title and body editors start
in Normal mode when a note is opened; new notes start with the title in Insert
mode. The status bar shows the current mode (and search prompt).

Modes: Normal, Insert, Visual (`v`), Visual Line (`V`), Replace (`R`).

- **Motions:** `h j k l`, `w b e` and `W B E`, `ge`/`gE`, `0 ^ $`, `g_`,
  `gg`/`G` (with counts, e.g. `5G`), `+`/`-`, `f/F/t/T{char}` with `;`/`,`
  repeat, `%` matching bracket, `{`/`}`, `/` and `?` search with `n`/`N`,
  `*`/`#` word search, counts (`3j`, `d2w`, …).
- **Text objects:** `iw`/`aw`, `iW`/`aW`, `i"`/`a"`, `i'`/`a'`, `` i` ``/`` a` ``,
  `i(`/`a(`, `i[`/`a[`, `i{`/`a{`, `i<`/`a<`, `ip`/`ap` — usable with `d`,
  `c`, `y`, `gu`, `gU`, `~` or in Visual mode (`ciw`, `di"`, `vi(`, …).
- **Operators:** `d`, `c`, `y` with motions, text objects or doubled for lines
  (`dd`, `cc`, `yy`), `x`, `X`, `D`, `C`, `s`, `S`, `Y`, `r<char>`, `~`,
  `J` / `gJ`, `>>` / `<<` (4-space indent), `gu` / `gU` / `g~`.
- **Insert mode:** typing, Enter, Backspace/Delete, arrows, `ctrl-w` (delete
  word before cursor), `ctrl-u` (delete to line start), `ctrl-c` (to Normal).
- **Registers & clipboard:** `"<reg>` prefix (`"ayy`, `"ap`, `"Ayy` append),
  `"+y` / `"+p` for the system clipboard, `"_d` black hole, unnamed register
  with clipboard fallback for `p`/`P`.
- **Visual mode:** motions and text objects, `d`/`x`, `c`/`s`, `y`, `p`, `r`,
  `o` swap ends, `>`/`<`, `J`, `u`/`U`/`~` case changes, `gv` reselect.
- **Repeat & undo:** `.` repeats the last change (including inserted text,
  operators with motions/text objects, `x`, `r`, `~`, `J`, `p`, `>>`), `u`
  (or `secondary-z`) undoes, `secondary-shift-z` redoes.
- **Replace mode:** `R` overwrites characters until `Esc`.

App-wide vim-style navigation (active in Normal mode unless noted):

- `ctrl-h` focuses the notes list, `ctrl-l` focuses the editor, `ctrl-k` /
  `ctrl-j` select the previous / next note from anywhere.
- In Normal mode: `space e` or `; b` focus the notes list; `; f`, `; r` or
  `; l` focus search. These follow the leader/`;` style of
  `github.com/jatindalal/nvim`.

Every command can be remapped under `[vim.keys]` in `config.toml`; key names
match the sections in `config.example.toml`. Setting `enabled = false` turns
off modal editing entirely (the app-wide note list bindings still work). It
can also be toggled from the Settings panel.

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

Layout is responsive:

- Below ~1040px wide, Split stacks the editor above the preview instead of
  side by side.
- Below ~820px wide, the app switches to a single-pane mobile-style layout:
  the notes list fills the window and opening a note shows the editor with a
  `← Notes` back button.
- The divider between the notes list and the editor can be dragged to resize
  the list (200–560px); the width is saved to `sidebar_width` in the config.

## Themes and settings

`theme = "light"` and `theme = "dark"` are built in. Add custom themes under
`[themes.<name>]` in `config.toml`; any omitted color inherits from the light
palette (or the dark palette for a theme named `dark`). Colors are `#rrggbb`
or `#rrggbbaa`. Switch themes at runtime with the sidebar footer button or
`secondary-shift-t`; the choice is saved to the config file.

The **Settings** button next to the theme/vim indicators (or `secondary-,`)
opens a panel to change the theme, the startup view mode and to turn vim mode
on or off. Changes are written back to `config.toml` (including when a custom
config path is set with `ZEPHYR_CONFIG`). `Esc` or clicking the backdrop closes
the panel.

## Notebooks, tags and search filters

- The sidebar lists notebooks and tags above the notes list. Click a notebook
  or tag to filter; click again to clear a tag. Search, notebook and tag
  filters combine.
- Create a notebook with `+` in the Notebooks header; delete one with `×`
  (notes are kept and become unfiled).
- In the editor header, click the notebook pills under the title to file the
  note, click `×` on a tag chip to remove it, and type in the tag field then
  press Enter to add one or more tags (separated by spaces or commas).
- New notes inherit the selected notebook filter and clear the tag filter.

The search field also understands qualifiers that can be mixed with normal
search words:

| Qualifier | Examples | Meaning |
| --------- | -------- | ------- |
| `tag:` | `tag:work` | Notes with that tag (overrides the sidebar tag filter). |
| `notebook:` | `notebook:Work` | Notes in that notebook (case-insensitive). |
| `date:` | `date:today`, `date:week`, `date:month`, `date:year`, `date:2026-12-24`, `date:2026-12`, `date:2026` | Notes updated in that range. `week`/`month`/`year` are rolling 7/30/365 days. |
| `after:` | `after:2026-12-01`, `after:week` | Notes updated on or after a date or rolling point. |
| `before:` | `before:2026-12-24` | Notes updated before a date or rolling point. |

`secondary-r` opens a random note from the current list.

## Sync server and web app

`zephyr-server` is a small self-hosted sync + web server you can run on any
machine that the other devices can reach by IP address or hostname — a
Raspberry Pi over Tailscale, a home server on the LAN, a VPS, or localhost.
Clients connect to whatever address you configure; nothing is tied to a
particular hostname.

- **Server:** stores the authoritative note history in SQLite, exposes
  `/api/sync` for desktop clients plus REST endpoints for notes, notebooks and
  tags, and serves a responsive web app at `/` that works in Safari (add it to
  the home screen on iPhone/iPad if desired).
- **Clients:** every local change bumps the note's `version`, marks it dirty,
  and is pushed in the background every `interval_secs` (default 3s).
  Conflicts are resolved last-writer-wins per note using `(version,
  updated_at)`, with tombstones syncing deletes. Notebooks travel as names
  and tags as names alongside each note.
- **Configuring the server:** open **Settings → Sync**, type the server
  address (IP, hostname or URL) and press **Apply** (or Enter). A bare IP or
  hostname such as `192.168.1.20`, `10.0.0.5` or `raspi` is normalised to
  `http://<host>:8787`; include a port (`192.168.1.20:9000`) or a full URL
  (`http://host:8787`, `https://notes.example.com`) to override. This is
  saved to `config.toml` under `[sync]`, where sync can also be toggled
  on/off. An empty address disables syncing.
- **Sync indicator:** a small dot in the sidebar footer (and in the editor
  status bar) is green when all local changes are synced and the last sync
  succeeded, grey otherwise (pending changes or server unreachable). Hidden
  while sync is off.
- **Web app:** edit notes, search/filter by notebook or tag, switch between
  Edit / Split / Preview markdown views, create notebooks and delete notes
  directly from Safari at `http://<server-address>/`. Changes made in the
  browser are pushed to desktop clients on their next sync, and vice versa.

Configuration (`config.toml`):

```toml
[sync]
enabled = true
server_url = "192.168.1.20"   # normalised to http://192.168.1.20:8787
interval_secs = 3
```

Deployment steps (including a systemd unit and a Raspberry Pi / Tailscale
example) are in [docs/SYNC_SERVER.md](docs/SYNC_SERVER.md).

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
