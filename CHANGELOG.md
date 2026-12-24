# Changelog

All notable changes to Zephyr are recorded here. A section is added each time
a batch of changes is reviewed and approved, so the entries below the baseline
commit describe what changed since that commit.

## Unreleased (approved 2026-12-24)

Changes since `9bfcd59` ("add tags, notebook, vim keybinds and markdown
support (majorly)").

### Added

- Much fuller vim emulation:
  - Text objects `iw/aw`, `iW/aW`, `i"/a"`, `i'/a'`, `` i`/a` ``,
    `i(/a(`, `i[/a[`, `i{/a{`, `i</a<`, `ip/ap`, usable with operators and in
    Visual mode.
  - Additional motions: `W B E`, `ge`/`gE`, `g_`, `+`/`-`, `%` bracket
    matching, `{`/`}`, `f/F/t/T` repeat with `;`/`,`, counted `gg`/`G`,
    in-buffer search `/` and `?` with `n`/`N` (prompt shown in the status
    bar), and `*`/`#` word search.
  - Operators and edits: `D`, `C`, `Y`, `s`, `S`, `~`, `>>`/`<<` (4-space
    indent), `gu`/`gU`/`g~`, `gJ`/`J`, dot repeat `.` for changes (operators,
    motions, text objects, insert sessions, `x`, `r`, `~`, `J`, `p`, `>>`),
    and Replace mode `R`.
  - Named registers (`"a`–`"z`, `"A` append), system clipboard registers
    `"+`/`"*`, black-hole `"_`, and clipboard fallback for unnamed paste.
  - Visual mode: `o` swap ends, `gv` reselect, `p` replace, `r<char>`,
    `>`/`<` indent, `J` join, `u`/`U`/`~` case changes, text objects.
  - Insert mode: `ctrl-w` deletes the word before the cursor, `ctrl-u`
    deletes to the start of the line, `ctrl-c` returns to Normal mode.
- Neovim-style pane navigation: `ctrl-h` notes list, `ctrl-l` editor,
  `ctrl-k`/`ctrl-j` previous/next note from anywhere; in Normal mode
  `space e` / `; b` focus the notes list and `; f` / `; r` / `; l` focus
  search; notes list accepts `l` as an alias for open, `h` to return.
- Search qualifiers mixable with full-text words: `tag:`, `notebook:`,
  `date:` (`today`, `yesterday`, `week`, `month`, `year`, `YYYY-MM-DD`,
  `YYYY-MM`, `YYYY`), `after:`, `before:`; core `NoteFilter` gained
  `updated_after` and `updated_before`.
- Random-note shortcut (`secondary-r`, configurable as `random_note`).
- Settings panel opened from the sidebar footer or `secondary-,`; change
  theme, startup view mode and vim on/off, with changes written back to
  `config.toml`.
- Resizable notes list: drag the divider (200–560px), width saved as
  `sidebar_width` in the config.
- Responsive layout: below ~1040px Split stacks editor and preview vertically;
  below ~820px the app switches to a single-pane mobile-style layout with a
  `← Notes` back button.
- GPUI test harness for the text editor with vim tests covering text objects,
  dot repeat, operators, visual mode, search, registers, replace mode,
  indentation, insert controls and open-line commands.

### Changed

- Config file is now written back when settings change (theme cycling, startup
  view, vim toggle, sidebar width) while preserving custom themes, keymaps and
  vim key overrides.
- Keys under `[keys]` accept comma-separated alternatives for the same action;
  new `next_note`, `previous_note`, `random_note`, `open_settings`,
  `normal_list` and `normal_search` options; updated defaults for `list_open`
  and `list_search`. `[vim.keys]` gained remapping names for all new vim
  commands.
- Status bar shows the active vim mode and search prompt.
- README and `config.example.toml` updated for vim features, filters,
  settings, responsive layout and new key options.

### Fixed

- `ctrl-c` and `ctrl-w` in Insert mode now work: `ctrl-c` exits to Normal
  (mode key contexts moved onto the focus path); `ctrl-w` deletes a word
  backwards instead of exiting Insert.
- `o` in Normal mode opens a line below and enters Insert mode (it was
  shadowed by the visual-only `o` swap-anchor binding; command resolution is
  now mode-aware).
- Undo/redo grouping around insert sessions, operators and dot repeats.

## 9bfcd59 — tags, notebooks, vim, markdown and themes (approved 2026-12-24)

Changes since `c2670bd` ("initial commit, implement the backbone and first
prototype").

### Added

- Markdown rendering for note bodies with a native GPUI renderer: headings,
  emphasis, strikethrough, inline and fenced code, links, images (labelled
  placeholders), ordered and unordered lists, task lists, block quotes,
  horizontal rules and tables.
- View modes: Edit, Split (editor + live preview) and Preview. Switch with the
  header buttons or `secondary-e`; set the initial mode with `view` in the
  config file.
- Configuration file (`config.toml`) with a documented example
  (`config.example.toml`), loaded from the platform config directory or the
  path in `ZEPHYR_CONFIG`.
- Theme system with built-in light and dark palettes, custom palettes via
  `[themes.<name>]`, runtime theme cycling (`secondary-shift-t` and the
  sidebar footer button), and cursor/selection/placeholder/preview colors
  driven by the active theme.
- Vim mode enabled by default for the title and body editors: Normal, Insert,
  Visual and VisualLine modes; motions (`h j k l`, `w b e`, `0 ^ $`, `gg G`,
  `f/F/t/T`, counts), operators (`d`, `c`, `y`, `dd`, `cc`, `yy`, `x`, `X`,
  `r<char>`, `J`), `p`/`P`, `u`, block cursor and a mode indicator in the
  status bar.
- Vim-style app navigation: `ctrl-h` focuses the notes list, `ctrl-l` focuses
  the editor, and the list gets its own keybinding context (`j/k`, `gg/G`,
  `enter`, `/`, `o`, `dd`, `h`).
- Configurable keybindings: editor vim commands under `[vim.keys]` and app /
  note-list shortcuts under `[keys]`; `[vim] enabled = false` disables modal
  editing.
- Notebooks and tags: new schema version 2 with `notebooks`, `tags` and
  `note_tags` tables plus `notes.notebook_id`, and an in-place migration from
  version 1 databases.
- Sidebar notebook and tag sections with note counts, add/delete notebook,
  and clickable notebook/tag filters combined with full-text search.
- Editor header notebook pills, removable tag chips and an inline tag input.
- New MCP tools: `list_notebooks`, `create_notebook`, `delete_notebook` and
  `list_tags`; notebook/tag arguments on `create_note` and `update_note`;
  notebook/tag filtering on `list_notes` and `search_notes`.
- Undo/redo for the text editors (`u` in Normal mode and `secondary-z` /
  `secondary-shift-z`), with grouped edits.

### Changed

- The editor header now hosts the title, view-mode buttons and delete action;
  note metadata (notebook, tags) sits in a row underneath.
- Notes created while a notebook filter is active inherit that notebook;
  creating a note clears the search and tag filters.
- `delete_note` cleans up tags that no longer belong to any note.
- Documentation updated (`README.md`) for themes, vim mode, markdown views,
  notebooks/tags and the expanded MCP tools.

### Fixed

- The cursor now appears in empty fields (placeholders are no longer treated
  as "no cursor") and initial focus is applied after the first frame so the
  cursor shows immediately on launch.
- Clicking the sidebar and switching notes keeps text input, focus and
  metadata in sync.

## c2670bd — initial prototype

Baseline commit: Rust workspace with `zephyr-core` (SQLite + FTS5 store),
`zephyr-app` (GPUI desktop app with note list, search, title and multi-line
body editor, autosave, live refresh from the database), `zephyr-mcp` (stdio
MCP server with note CRUD and search tools), initial README and
`docs/SYNC_AND_MOBILE.md` notes on sync and mobile support.
