# Hummingbird

Visual multi-host ICMP ping monitor for Windows 10 and 11. It pings every host on its list continuously and shows each one in a table or as a tile, with live latency, loss, and threshold coloring, and a latency chart per host. One portable exe: settings and data stay next to it.

**Stack:** Rust · Tauri 2 · SQLite

## Features

- Continuous ICMP monitoring, IPv4 and IPv6, by IP address or host name
- Table layout (the default): one row per host with last, min, max, avg and loss, and a latency chart of the selected host. Sort by status (Offline first) or by a column
- Tile layout: one tile per host with its own chart, with paging when the tiles don't fit
- Range selector for the chart and the statistics, from 1 minute to 1 year
- Add / edit / delete hosts (type a host or IP in the title bar; hover a row or tile for Edit and Delete). A host has a name, a group, its own interval and timeout, and can be disabled
- OK / Warning / Critical / Offline latency thresholds
- Settings for probe defaults, monitor-all, light / dark / system theme, history retention in days, and backups
- Group filter that drives probe scope (unless “monitor all” is on)
- Backups of the database: off, daily or weekly, keeping the last N files. A backup is made when the program starts and one is due
- Updates itself from its GitHub releases (About, in the title bar): checks every week, every month or never, and installs on a click or by itself. Only downloads signed by the author are installed
- **Portable by default** — `hummingbird.json` (settings), `hummingbird.db` (hosts + optional probe history), and `backups/` live next to `hummingbird.exe`
- Optional: disable “Save probe history to database” to keep samples in memory only

## Not built yet

- No button to make a backup now, and none to restore one: a backup is a copy of `hummingbird.db` to put back by hand

## Requirements

- Windows 10/11 with [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/)
- [Rust](https://rustup.rs/) (stable)
- [Node.js](https://nodejs.org/) 18+
- PowerShell 7 (`pwsh`) for the publish script

## Quick start

```powershell
cd tauri-app
npm install
npm run dev
```

## Test

```powershell
cargo test --workspace                              # the libraries and the update code
cd tauri-app
cargo test --manifest-path src-tauri/Cargo.toml     # the app's own tests
npm test                                            # the Updates section of the window
```

## Build / publish

```powershell
pwsh ./scripts/publish-win-x64.ps1
```

Produces `dist/hummingbird.exe` (no installer).

Releases are made by the workflow in `.github/workflows/build.yml`, not by hand: it runs the tests, builds the exe, zips and signs it, and publishes it when the version in `Cargo.toml` has no release yet. Download the newest from [Releases](https://github.com/builtwithrust/hummingbird/releases/latest).

## Project layout

| Path | Role |
|------|------|
| `core` | Models, status classifier, live stats |
| `storage` | SQLite schema/repos, buffered writer, JSON config, backups |
| `probing` | ICMP monitor engine |
| `tauri-app` | Desktop UI: Tauri 2 shell (`src-tauri`) and plain HTML/CSS/JS (`ui`) |
| `update` | Self-update: finds the newest release, checks its signature, swaps the exe, restarts |
| `scripts` | `publish-win-x64.ps1` builds the release exe into `dist`; `package.py` makes the zip and `latest.json` of a release |
| `assets` | The icon (drawn for this app) |

> Windows ICMP uses IP Helper (no Admin, no `ping.exe`). The ping code also has a `surge-ping` path for other systems, but the program is built and released for Windows only.

## License

MIT
