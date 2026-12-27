# Zephyr sync server (any host or IP) + Safari web app

`zephyr-server` gives Zephyr multi-device sync and a built-in web app. It can
run on **any** machine that your devices can reach by IP address or hostname:
a Raspberry Pi over Tailscale (for example `ping raspi`), a LAN server, a VPS,
a Docker container, or even your own laptop on localhost.

```
 desktop app (macOS / Windows / Linux)  <--HTTP /api/sync-->  zephyr-server
 desktop app (another machine)          <--HTTP /api/sync-->   + SQLite
 Safari (phone / tablet / laptop)       <--HTTP web app----->  (any host/IP)
```

## How it works

- Each desktop client keeps its local SQLite database and works offline.
  Local edits bump `version` and set a `dirty` flag. Every few seconds the
  client POSTs its pending notes (including deletions as tombstones) to
  `/api/sync` with its last cursor and applies the server's changes since that
  cursor. Conflicts are resolved per note: higher `version` wins, then higher
  `updated_at`.
- The server stores the merged notes in SQLite and keeps an append-only
  `sync_log` of changed note ids; `/api/sync` returns the current record for
  every note changed after the client's cursor.
- The web app is served by the same server. Edits from Safari go straight into
  the server database and are recorded in the sync log, so desktop clients
  pick them up on the next sync (and likewise the web app sees desktop edits).
- Notebooks are synced by name on each note and tags as a list of names on
  each note. Empty notebooks are local-only until a note uses them.

## 1. Run the server

Build from source on the machine (or cross-compile for it):

```sh
cargo build --release -p zephyr-server
./target/release/zephyr-server --bind 0.0.0.0:8787 --db /var/lib/zephyr/notes.db
```

Options:

- `--bind ADDR` listen address (default `0.0.0.0:8787`)
- `--db PATH` SQLite database path (default is Zephyr's platform data path)

Health check from any device that can reach the host:

```sh
curl http://<server-ip-or-host>:8787/api/health
# {"name":"zephyr-server","ok":true,"version":"0.1.0"}
```

### Example: Raspberry Pi on Tailscale

On a Pi reachable as `raspi`:

```sh
# On the Pi
cargo build --release -p zephyr-server
sudo install -m 755 target/release/zephyr-server /home/pi/bin/zephyr-server
```

Or cross-compile for 64-bit ARM Linux and copy the binary:

```sh
rustup target add aarch64-unknown-linux-musl
cargo build --release -p zephyr-server --target aarch64-unknown-linux-musl
scp target/aarch64-unknown-linux-musl/release/zephyr-server pi@raspi:/home/pi/bin/
```

`/etc/systemd/system/zephyr-server.service`:

```ini
[Unit]
Description=Zephyr notes sync server
After=network-online.target tailscaled.service
Wants=network-online.target

[Service]
User=pi
WorkingDirectory=/home/pi
ExecStart=/home/pi/bin/zephyr-server --bind 0.0.0.0:8787 --db /home/pi/zephyr-data/notes.db
Restart=on-failure
RestartSec=2

[Install]
WantedBy=multi-user.target
```

```sh
sudo systemctl daemon-reload
sudo systemctl enable --now zephyr-server
journalctl -u zephyr-server -f
```

Clients can then use `raspi` (or its IP) as the server address.

### Network and exposure

`zephyr-server` speaks plain HTTP and has no authentication of its own; use it
on a trusted network, a private VPN, or Tailscale. With Tailscale you can bind
only to the tailnet interface/address and keep it off the public internet:

```sh
zephyr-server --bind "$(tailscale ip -4):8787" --db /home/pi/zephyr-data/notes.db
```

With ufw on a Pi/Tailscale setup:

```sh
sudo ufw allow in on tailscale0 to any port 8787 proto tcp
```

Do not port-forward `8787` from the internet.

## 2. Configure desktop clients

Open **Settings → Sync** in the desktop app, enter the server address (IP,
hostname or URL) and press **Apply** (or Enter):

- `192.168.1.20` → `http://192.168.1.20:8787`
- `raspi` → `http://raspi:8787`
- `10.0.0.5:9000` → `http://10.0.0.5:9000`
- `https://notes.example.com` → kept as-is (TLS via a reverse proxy if you
  provide one)

The address is saved to `config.toml` and sync is enabled automatically when
an address is present:

```toml
[sync]
enabled = true
server_url = "http://192.168.1.20:8787"
interval_secs = 3
```

The sync dot in the sidebar footer and editor status bar:

- **green**: last sync succeeded and there are no local pending changes
- **grey**: pending local changes, or the server is unreachable / not yet
  synced
- hidden when sync is switched off (Settings → Sync → Off)

## 3. Use the web app in Safari

Open `http://<server-address>:8787/` in Safari from any device that can reach
the server. It offers:

- responsive layout: list first on narrow screens with a back button, two
  panes on wide screens
- search, notebook filter and tag filters
- note editor with title, notebook selector, comma-separated tags
- Edit / Split / Preview views with client-side markdown rendering
- light/dark appearance following system preference
- autosave with a Saved indicator; `Cmd/Ctrl+S` saves immediately

On iPhone/iPad use Safari's Share → Add to Home Screen for an app-like
launcher.

## Data, backup and API

- Server database: the path passed to `--db`, in WAL mode. Back it up with
  `sqlite3 notes.db ".backup backup.db"` or copy the files while the service
  is stopped. Each desktop client keeps a full local copy of synced notes.
- REST endpoints used by the web app: `GET/POST /api/notes`,
  `GET/PATCH/DELETE /api/notes/<id>`, `GET/POST /api/notebooks`,
  `DELETE /api/notebooks/<id>`, `GET /api/tags`, `POST /api/sync`,
  `GET /api/health`.
- Sync request: `POST /api/sync` with `{"cursor": <int>, "changes": [note...]}`;
  response: `{"cursor": <int>, "changes": [note...], "resolutions": [note...]}`.
  A note record includes `id, title, body, created_at, updated_at, version,
  deleted_at, notebook, tags`.

## Limitations

- Whole-note last-writer-wins: if two devices edit the same note offline, the
  higher `(version, updated_at)` wins and the other edit is overwritten.
- Plain HTTP, no server authentication beyond network/VPN (Tailscale, LAN,
  reverse proxy with TLS if needed).
- The web app does not include vim mode or syntax highlighting; it is a
  convenient browser companion while the desktop app is the primary editor.
