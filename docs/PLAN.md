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
| M2 | No host writes in portable mode: autostart (Run key and Discord's own), shortcuts, adopting an install, early-access discovery, the NSIS self-update | ✅ merged (Nanda070/phoecord#693) |
| M3 | Proxy CA: trust when a portable launch picks the proxy, untrust when Discord exits; a leftover from a crash is removed on the next start | ✅ changed by the owner 2026-12-13 after the P5 re-run (a Windows prompt on every launch; an unanswered one stopped the launch): the CA is trusted once per PC and kept (Nanda070/phoecord#731, first in the release after 1.0.4); was per session (#713) |
| M4 | Every release also publishes `phoecord-v<version>-windows-x86_64.zip` (the binaries, no installer) with its minisign signature, for the launcher | ✅ merged (Nanda070/phoecord#690): `phoecord-v<version>-windows-x86_64.zip`, no top folder, `phoecord.exe` + `loader/version.dll`, covered by SHA256SUMS and its minisign signature; first seen on the next release |
| M5 | Settings window (`phoecord-installer-gui`) on the same path resolution; ship it in portable if easy, else launcher only | ✅ merged (Nanda070/phoecord#716): `phoecord-installer.exe` ships in the zip, host-writing actions hidden in portable; the launcher entry is P8 |
| M6 | Optional polish for P3: a stable progress and exit-code contract for `phoecord phoenix install` (spec at the end of this file). P3 works without it | ✅ PRs open: PhoeCord side Nanda070/phoecord#720 (`--progress`, exit codes 10/11/12; `launch --install-missing` skipped, the launcher runs install itself), launcher side Nanda070/phoecord-portable#5 (reads `progress:` lines, falls back to the human line when `--progress` is rejected, one message per exit code) |
| M7 | Own proxy in portable mode: a portable launch found the installed PhoeCord's proxy on 127.0.0.1:18463 and went through it (with the PC's config and plugins). Portable must start its own proxy on a free port and never reuse one it did not start | ✅ merged (Nanda070/phoecord#724): own proxy on a free port, `data\phoecord\proxy.port`; live run with the P5 re-run |
| M8 | Sign-in only in the folder: Phoenix keeps its token in Windows Credential Manager (`…token.com.discord.libdiscord.storage`, machine-wide), so the portable client signed in with the PC's account at once and would leave its own token on a foreign PC. In portable mode the loader redirects `CredReadW`/`CredWriteW`/`CredEnumerateW`/`CredDeleteW` for those targets to a DPAPI-protected file in `data\` | ✅ merged (Nanda070/phoecord#725): import-slot hooks on `CredReadW`/`CredWriteW`/`CredDeleteW`/`CredFree`, plain `data\phoecord\credentials.bin` (owner: like portapps, the folder carries the sign-in); live run with the P5 re-run |
| M9 | Phoenix wrote `%LOCALAPPDATA%\DiscordPhoenix\` (cache: `hw-caps-v1.json`, `camera-survey-v1.json`; `logs\`) despite `LOCALAPPDATA` and `LIBDISCORD_DATA_DIR` pointing into `data\`: it resolves the known folder itself. Redirect `SHGetKnownFolderPath(FOLDERID_LocalAppData)` in portable mode (loader) | ✅ merged (Nanda070/phoecord#725), owner's choice: no hook, `launch` deletes `%LOCALAPPDATA%\DiscordPhoenix` after the client exits when the client created it (marker `data\phoecord\phoenix-appdata.created` for a crash); live run with the P5 re-run |

### In this repo

| # | Task | Status |
|:---|:---|:---|
| P1 | Launcher `PhoeCord Portable.exe` (Rust, no console, icon): first start downloads the latest PhoeCord zip and signature from GitHub releases, checks it with PhoeCord's release key (`update-key-2.pub`), unpacks to `app\`, writes `portable.txt`, runs `app\phoecord.exe launch --channel phoenix` | ✅ merged (this repo #1) |
| P2 | Self-update: every start checks the latest release; a newer one is downloaded, checked and swapped into `app\`, the previous one kept until the new one starts | ✅ merged (this repo #1: `app.new\` → `app\` swap, `app.old\` removed on the next start, rollback) |
| P3 | Phoenix on first start and its updates through PhoeCord's downloader into `phoenix\` (needs M1) | 🔨 PR open (branch `feat/phoenix-download`): first start asks, then runs `app\phoecord.exe --lang en phoenix install --accept-terms` with a small progress window; updates are PhoeCord's (see below); live test with P5; optional polish in M6 |
| P4 | CI: build the launcher, package `PhoeCord-Portable-<version>-win-x64.zip` (launcher, `portable.txt`, empty `data\`), publish a release | ✅ merged (this repo #2: `ci.yml`, `release.yml`, README release steps) |
| P5 | Live test: unzip to a test folder, sign in, use, close; diff `%APPDATA%`, `%LOCALAPPDATA%`, `%TEMP%`, `HKCU\Software` before and after; decide cleanup | 🔨 run on 1.0.5 (2026-12-13, C:\PhoeCordPortableTest4, beside a running installed PhoeCord): launcher fetched and checked 1.0.5, downloaded Phoenix, own proxy on a free port, own pipe per folder, sign-in in `data\phoecord\credentials.bin` (signed in through the browser; nothing new in Credential Manager), `%LOCALAPPDATA%\DiscordPhoenix` deleted after exit (M9 ✅), no change in `%APPDATA%`, `%LOCALAPPDATA%`, HKCU, Run, Start menu. Left behind: the folder's own CA cert in CurrentUser\Root, a second PhoeCord CA next to the installed one. Owner's decision: one CA per PC (fix in the PhoeCord repo); a last check after it ships Re-run on 1.0.7 (2026-12-14): one CA per PC ✅ (C:\PhoeCordPortableTest4 removed its own CA, a fresh folder C:\PhoeCordPortableTest5 trusted nothing new and used the PC's one), fresh unzip downloads Phoenix and signs in through the browser ✅, nothing in Run/HKCU ✅. Two bugs found and fixed in PhoeCord, live with 1.0.8: a folder whose `data` is fresh but whose `phoenix\` is there did not find its Phoenix (Nanda070/phoecord#837); after Phoenix's launcher handed over to another process, PhoeCord kept serving after Discord closed, so the exit cleanup (`%LOCALAPPDATA%\DiscordPhoenix`) never ran (Nanda070/phoecord#838). One more short run after 1.0.8, then the first release. |
| P6 | Website: the Portable card on phoecord.dev/download points at this repo's latest release (prepared in the PhoeCord repo, live with the first release) | ✅ prepared: `Download.astro` shows "soon" until this repo has a release, then the zip button (no change needed at release) |
| P7 | ~~Linux~~ dropped: PhoeCord Portable is Windows only (owner, 2026-12-13: "portable только на windows") | ❌ not planned |
| P8 | Settings entry: `PhoeCord Settings.exe` (second `[[bin]]`, no console, same icon) and `PhoeCord Portable.exe --settings` run the same first-start/update steps, then start `app\phoecord-installer.exe` detached and exit; without Discord or Phoenix. A missing installer (PhoeCord 1.0.3 or older) is a message box that a newer PhoeCord brings it. Shipped in the zip root | 🔨 PR open (branch `feat/settings-entry`) |

Order: M1 → M2 → M4 → P1 → P2 → P3 → M3 → P4 → P5 → M5 → P6 (P8 after M5) (M6 any time after P3).

## P3: how Phoenix gets into `phoenix\` (checked in PhoeCord's source, 2026-12-13)

- **Download.** `phoecord phoenix install [--release stable|canary] [--accept-terms]` (`install_command` in `crates/phoecord-cli/src/phoenix_release.rs`) downloads the newest Phoenix package from Discord's manifest, checks its SHA-256, and unpacks it. In portable mode (M1) "the PC's `%LOCALAPPDATA%`" is `<root>\phoenix`, so it lands in `<root>\phoenix\DiscordPhoenix\app`; the Phoenix or Discord of the PC is never looked at. Shortcuts are skipped there (M2). Resumable: a stopped download continues from its `.part` file.
- **`launch` does not download a missing Phoenix.** `phoecord launch --channel phoenix` with nothing in `phoenix\` stops with "Phoenix is not installed" (`ChooseError::NotInstalled`); it downloads only a *build of a release* beside an installed client (`follow` in the same file). So the launcher runs `phoenix install` itself when `phoenix\DiscordPhoenix\app` has no client, then `launch`.
- **Updates need nothing from the launcher.** Every `launch` of an installed Phoenix starts `phoecord phoenix-update` in the background (no window); the newer build goes beside the installed one (`phoecord-builds`, data under `data\phoenix`) and starts on the next launch if it passes `phoecord check`. `phoecord phoenix-update`'s log is `data\phoecord\phoenix-update.log`.
- **Launcher side (this repo).** Order of a start: update `app\` (P2), then, if no client is in `phoenix\DiscordPhoenix\app`, an OK / Cancel question (Discord's binaries are downloaded from Discord, not shipped; the question names the ban risk and links PhoeCord's terms, whose acceptance `--accept-terms` records), then `phoenix install --progress` with no console window and a small window ("Downloading Discord Phoenix: 30%", fed from PhoeCord's `progress: <stage> <percent>` lines; an older PhoeCord that rejects `--progress` is run again without it and its English human line (`--lang en`) is read, M6), then `launch`. Cancel starts nothing. A failed download is a message box: PhoeCord's exit code 10, 11 or 12 gets its own text (network, damaged download, disk full or not writable), anything else the last lines PhoeCord printed; the next start continues it.

### M6 spec (PhoeCord repo; done, see the table)

What is missing is a machine-readable contract; the launcher reads the human progress line today (the `(NN%)` of `cli-phoenix-update-downloading` in English) and the last stderr lines on failure. Asked for in `phoecord phoenix install`:

1. `--progress` (or always when stdout is not a terminal): one line per step on stdout, `progress: <stage> <percent>` with `stage` one of `download`, `verify`, `unpack`, `done`, not localized.
2. Distinct exit codes: `0` installed or already installed, `10` network, `11` hash mismatch / bad package, `12` disk (full, no rights), `1` anything else.
3. (Nice to have) `phoecord launch --channel phoenix --install-missing`: the same install when nothing is in `phoenix\`, so a restart of a half-installed folder needs no launcher step. `--accept-terms` stays explicit.

The launcher then reads the lines instead of `%` and shows the exit code's meaning instead of the raw tail.
