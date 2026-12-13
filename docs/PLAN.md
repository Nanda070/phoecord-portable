# PhoeCord Portable: plan

Owner and executor: **Nanda** (all tasks). Agreed 2026-12-12.

Goal: a portable Discord Phoenix with PhoeCord built in, like [portapps/discord-portable](https://github.com/portapps/discord-portable), that **(A)** updates PhoeCord and Phoenix by itself with nothing to do by hand and **(B)** is easy to build and keep: this repo holds only a small launcher and its packaging; PhoeCord itself is never copied here.

## Decisions (owner, 2026-12-12)

| | |
|:---|:---|
| Repository | Separate repo (`Nanda070/phoecord-portable`), downloadable from the website (phoecord.dev/download) |
| Phoenix | Not shipped in the zip (Discord's binaries are not ours to redistribute); downloaded on first start by PhoeCord's own downloader |
| Proxy certificate | Trusted only for a session that has to use the proxy, removed when Discord closes (and on the next start after a crash) |
| PhoeCord updates | Automatic: the launcher checks every start and swaps `app\` (A) |
| Cleanup | First see in the live test what Phoenix leaves on the PC, then decide: delete on exit or only report |
| Settings window | The full PhoeCord settings window in portable mode if that is easy; if not, launcher only for the first version |

## How it works

- Phoenix reads its data folders from `LIBDISCORD_DATA_DIR` and `LIBDISCORD_ROAMING_DIR`. PhoeCord already uses them for builds kept beside the installed one (`build_env()` in `crates/phoecord-cli/src/main.rs`, checked live 2026-12-10).
- PhoeCord reads `PHOECORD_CONFIG` and `PHOECORD_DATA`; the loader builds its own paths from `LOCALAPPDATA`. A few call sites use `dirs::data_dir()` / `config_dir()` directly and need portable handling.
- `phoecord.exe` sees `portable.txt` next to it (or one folder up) and points every path into the folder, so restarts (Ctrl+R, the updater's relaunch) stay portable too.

## Tasks

### In the PhoeCord repo (`Nanda070/phoecord`)

| # | Task | Status |
|:---|:---|:---|
| M1 | Portable mode in `phoecord.exe`: `portable.txt` → `PHOECORD_CONFIG`, `PHOECORD_DATA`, `LOCALAPPDATA` (loader), `LIBDISCORD_DATA_DIR`, `LIBDISCORD_ROAMING_DIR`, `TEMP` into `data\`; Phoenix only from `phoenix\`; the `dirs::*` call sites handled; unit tests for path resolution | ✅ merged (Nanda070/phoecord#687, 2026-12-12); live run with P5 |
| M2 | No host writes in portable mode: autostart (Run key and Discord's own), shortcuts, adopting an install, early-access discovery, the NSIS self-update | 🔨 in progress (branch `feat/portable-no-host-writes` in the PhoeCord repo) |
| M3 | Proxy CA: trust when a portable launch picks the proxy, untrust when Discord exits; a leftover from a crash is removed on the next start | ⏳ |
| M4 | Every release also publishes `phoecord-v<version>-windows-x86_64.zip` (the binaries, no installer) with its minisign signature, for the launcher | ✅ merged (Nanda070/phoecord#690): `phoecord-v<version>-windows-x86_64.zip`, no top folder, `phoecord.exe` + `loader/version.dll`, covered by SHA256SUMS and its minisign signature; first seen on the next release |
| M5 | Settings window (`phoecord-installer-gui`) on the same path resolution; ship it in portable if easy, else launcher only | ⏳ |

### In this repo

| # | Task | Status |
|:---|:---|:---|
| P1 | Launcher `PhoeCord Portable.exe` (Rust, no console, icon): first start downloads the latest PhoeCord zip and signature from GitHub releases, checks it with PhoeCord's release key (`update-key-2.pub`), unpacks to `app\`, writes `portable.txt`, runs `app\phoecord.exe launch --channel phoenix` | 🔨 PR open (branch `feat/launcher`) |
| P2 | Self-update: every start checks the latest release; a newer one is downloaded, checked and swapped into `app\`, the previous one kept until the new one starts | 🔨 PR open (same PR as P1: `app.new\` → `app\` swap, `app.old\` removed on the next start, rollback) |
| P3 | Phoenix on first start and its updates through PhoeCord's downloader into `phoenix\` (needs M1) | ⏳ |
| P4 | CI: build the launcher, package `PhoeCord-Portable-<version>-win-x64.zip` (launcher, `portable.txt`, empty `data\`), publish a release | 🔨 PR open (branch `feat/ci-release`: `ci.yml`, `release.yml`, README release steps) |
| P5 | Live test: unzip to a test folder, sign in, use, close; diff `%APPDATA%`, `%LOCALAPPDATA%`, `%TEMP%`, `HKCU\Software` before and after; decide cleanup | ⏳ |
| P6 | Website: the Portable card on phoecord.dev/download points at this repo's latest release (prepared in the PhoeCord repo, live with the first release) | ⏳ |
| P7 | ~~Linux~~ dropped: PhoeCord Portable is Windows only (owner, 2026-12-13: "portable только на windows") | ❌ not planned |

Order: M1 → M2 → M4 → P1 → P2 → P3 → M3 → P4 → P5 → M5 → P6.
