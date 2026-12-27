# Sync and mobile support: discussion notes

This document captures the starting point and the options for multi-platform
sync and mobile support. Option B (sync server with a change log) is now
implemented as `zephyr-server` with an embedded Safari-friendly web app used
instead of a mobile app — see `docs/SYNC_SERVER.md` for the deployed setup.
The rest of this document remains the design rationale and future options
(CRDTs, E2E encryption, native mobile shells).

## Where the app stands today

- One SQLite database per device, in WAL mode, opening with a busy timeout.
- Notes have UUID string ids, `created_at` / `updated_at` as Unix seconds, and
  plain-text titles and bodies.
- Deletes are hard deletes; there are no tombstones or version columns yet.
- Search is SQLite FTS5 kept in sync by triggers.
- Two processes may write to the same database on one machine: the app and the
  MCP server.

Any sync design must account for the MCP server writing directly to the file,
not through the app's UI.

## What sync has to solve

1. **Moving data** between devices (macOS, Windows, Linux, Android, iOS).
2. **Concurrent edits** to the same note while offline.
3. **Deletes** that propagate instead of resurrecting notes.
4. **MCP/agent writes** on a device, possibly while the app is not running.
5. **Clock skew** between devices.
6. **Attachments** later (images, files), which need a different treatment
   from small text rows.

## Option A: sync a folder of files (lowest effort)

Store each note as a small JSON or Markdown file (front matter for id and
timestamps) in a synced folder: iCloud Drive on Apple devices, OneDrive on
Windows, Syncthing or a self-hosted WebDAV elsewhere. The SQLite database
becomes a local cache rebuilt from the files.

- Pros: no server to run; works with services users already have; notes stay
  human-readable and easy to export.
- Cons: syncing the SQLite file itself is unsafe (WAL sidecars, locks, whole
  database conflicts). Per-file sync is safer but still needs conflict
  handling: two devices editing the same file produce a conflict copy or
  silent last-writer-wins. iCloud on Windows is weak, and Syncthing mobile
  background behaviour varies by OS.
- Verdict: a good **export/backup** feature and a decent short-term bridge,
  but not a dependable two-way sync foundation.

## Option B: sync server with a change log (recommended first real sync)

Run a small sync service the user can self-host (or that ships with Zephyr).
Each device keeps its local SQLite database and adds a local outbox:

- Schema additions:
  - `notes`: add `version` (incremented per edit, or Lamport clock) and
    `deleted_at` (tombstones instead of hard deletes).
  - `meta`: `device_id`, `last_synced_seq`.
- The server assigns a monotonically increasing sequence number to every
  accepted change.
- Client push: send pending local changes since the last sync; server accepts
  the newer version per note (last-writer-wins per note) and returns the
  winning record plus all changes since the client's last sequence number.
- Client pull: apply remote changes; conflicts are rare because the edit
  granularity is a whole note. Optional conflict UI could keep "the other
  version" as a second note.
- Transport: HTTPS REST (simple request/response) or WebSocket for live
  updates. The server can be a small Rust binary sharing `zephyr-core`.

Caveats:

- Whole-note last-writer-wins loses one side's edits if two devices edit the
  same note offline. That is usually acceptable for notes; it should be raised
  in the UI ("updated on another device") rather than silently overwritten.
- Timestamps must not be trusted for ordering; use the per-note `version` and
  the server sequence.
- Deleting must write a tombstone so an offline device does not re-upload the
  note.
- The MCP server currently opens SQLite directly. With sync in place it should
  write through the same local store (including bumping `version` and writing
  an outbox entry). That is an argument for a small shared local API/daemon or
  for keeping all write logic in `zephyr-core`.
- End-to-end encryption would hide note text from the relay. It is doable
  (encrypt note title/body on device, relay only opaque blobs) but breaks
  server-side search; FTS stays local, which is already how the app works.

## Option C: CRDT per note body (best convergence, more machinery)

Represent each note as a replicated document using
[Automerge](https://automerge.org/), [Loro](https://loro.dev/) or
[loro/automerge crates]. Every device can edit offline and merges are
deterministic and lossless; no central ordering is required, only a relay or
peer transport to exchange sync messages.

- Pros: true multi-device concurrent editing; room to grow into real-time
  collaboration; merges never lose characters.
- Cons: note bodies become binary CRDT documents (stored as a BLOB alongside
  plain-text export); document history grows until compacted; dependency and
  integration complexity; metadata (list ordering, titles) still wants
  LWW registers; debugging sync issues is harder.
- FTS: index reconstructed from the merged plain text; triggers on the notes
  table need to be replaced by explicit reindex-on-merge.
- Verdict: attractive later, especially if collaborative editing is a goal.
  Overkill for v1 sync where "edits on one device at a time, occasional
  offline conflicts" is the common case.

`cr-sqlite` is a middle path: a SQLite extension that makes tables
CRDT-replicated. It keeps SQL, but relies on a loadable extension per platform
and adds a sync layer; worth evaluating, though `rusqlite` bundled would need
the extension compiled in.

## Clock and identity details worth deciding early

- **IDs:** already UUID v4. ULID/time-prefixed ids would sort naturally but are
  not required.
- **Versions:** a per-note integer bumped on each write is simple and robust
  together with a server sequence. Hybrid logical clocks are only needed for a
  serverless CRDT design.
- **Tombstones:** replace `DELETE FROM notes` with `deleted_at` in the sync
  schema so deletes replicate. Local database can still compact tombstones
  after every device has acknowledged them.
- **Device identity:** a UUID generated once per installation, stored in the
  database or config directory.
- **Attachments:** content-addressed by hash, uploaded separately over a blob
  endpoint or synced as files; note bodies reference them.

## Recommended path

1. Add `version`, `updated_by_device`, `deleted_at` to the schema now (cheap
   while there are no existing users) and route every write through
   `zephyr-core` so the app and MCP server share the same logic.
2. Ship **file-per-note export/import** (Markdown + front matter or JSON) and
   optional folder mirroring. This is useful on its own and matches the "notes
   you own" ethos.
3. Build **Option B**: a small Rust sync server (or a pluggable backend for
   WebDAV/S3-style storage) with whole-note LWW and tombstones. Use HTTPS
   request/response first; add WebSocket push only if latency matters.
4. Revisit CRDTs (Option C) if live collaboration or lossless offline merging
   becomes a requirement.

## Mobile support

### What already works in our favour

`zephyr-core` is pure Rust with no GPUI dependency, and the schema is plain
SQLite. It can be compiled for iOS and Android as-is.

### UI options

- **GPUI on iOS:** GPUI's own documentation describes iOS support as
  experimental; it can target iOS through Metal. This is the shortest path to
  reusing the desktop UI code, but it is not a stable foundation yet and text
  input / IME / accessibility need real-device testing.
- **GPUI on Android:** not supported. There is no path to reuse the GPUI view
  layer on Android today.
- **Native shells over FFI (recommended near-term):** expose `zephyr-core`
  through [UniFFI](https://mozilla.github.io/uniffi-rs/) or direct C ABI and
  build thin native UIs: SwiftUI/Jetpack Compose. The core stays single-source
  and the UI matches each platform's conventions, including keyboard and share
  sheet integration.
- **Mobile as a sync client only:** a small native app or even a web view
  talking to the sync server. Fastest to ship, but editing quality depends on
  the web layer.

A pragmatic order is Android first with a native UI over the shared core
(since GPUI cannot help there), then iOS either with SwiftUI or GPUI once the
iOS backend matures.

### Mobile-specific constraints

- Each app is sandboxed; the database lives in the app container. The MCP
  server does not belong on mobile — agents connect to the desktop app (or to
  a headless sync node) instead.
- Background execution is limited: sync must be resumable and triggered on
  app foreground, push notifications, or OS background-job APIs. Avoid
  long-lived connections.
- SQLite on mobile works well (both platforms ship it; bundling our own
  ensures FTS5 and a consistent SQLite version).
- Touch editing needs dedicated UI work: selection handles, word-level
  actions, soft keyboard insets, undo/redo. The desktop text editor's action
  set (backspace/delete/arrows/copy/paste) maps reasonably to an editor built
  on `zephyr-core` events, so keep editing logic (insert/delete/selection)
  independent of the GPUI layer if mobile reuses it.

## Questions to settle together

1. Is sync expected to be **server-hosted by us**, **self-hosted by users**,
   or **folder-based** (iCloud/Dropbox/Syncthing)?
2. How important is end-to-end encryption versus convenience and searchable
   server data?
3. Is simultaneous editing of the same note a real scenario, or is
   last-writer-wins per note acceptable (with a conflict notice)?
4. For mobile: native SwiftUI/Compose over a shared Rust core, or a
   cross-platform UI later? Which platform comes first?
5. Should MCP keep opening the SQLite file directly, or move to a local
   daemon/IPC so app, agents and sync share one writer?
