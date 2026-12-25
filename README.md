<h1 align="center">PhoeCord Portable</h1>

<p align="center">
  <strong>Discord Phoenix with <a href="https://github.com/Nanda070/phoecord">PhoeCord</a> built in, in one folder.</strong><br />
  No installer, no admin rights, nothing left in AppData. Run it from any folder or a USB stick.
</p>

<p align="center">
  <a href="https://phoecord.dev/download">Download</a> ·
  <a href="https://github.com/Nanda070/phoecord">PhoeCord</a> ·
  <a href="docs/PLAN.md">Plan</a> ·
  <a href="https://discord.gg/dV3pVd2aDY">Discord</a>
</p>

> **Status: released.** [PhoeCord Portable 0.1.3](https://github.com/phoecord/phoecord-portable/releases/latest) (2026-12-25), running PhoeCord 1.0.8 or newer. Download it from [phoecord.dev/download](https://phoecord.dev/download) or the [releases](https://github.com/phoecord/phoecord-portable/releases). What was done and what is open: [docs/PLAN.md](docs/PLAN.md).

## Getting started

1. Download `PhoeCord-Portable-<version>-win-x64.zip` and unzip it anywhere (a folder you can write to, or a USB stick).
2. Run `PhoeCord Portable.exe`. On first start it downloads PhoeCord, then asks before downloading Discord Phoenix from Discord (about 650 MB).
3. Sign in. Next starts are quick and update PhoeCord and Phoenix by themselves.

Windows may warn on first run: the binaries are not code-signed yet. Smart App Control (Windows 11) blocks unsigned programs outright; it has no per-file exception.

## What it is

A small launcher, `PhoeCord Portable.exe`. On first start it downloads the latest signed PhoeCord release into the folder, and PhoeCord downloads Discord Phoenix next to it. Everything Discord and PhoeCord keep (your sign-in, config, plugins, themes, logs) lives in the folder's `data\`.

```
PhoeCord Portable\
  PhoeCord Portable.exe   the launcher
  PhoeCord Settings.exe   opens PhoeCord's settings window
  portable.txt            turns PhoeCord's portable mode on
  app\                    PhoeCord (downloaded and updated by the launcher)
  phoenix\                Discord Phoenix (downloaded and updated by PhoeCord)
  data\                   sign-in, config, plugins, themes, logs
```

- **Updates itself.** Every start checks for a new PhoeCord release (signature checked with the same key as the installer's updater) and swaps `app\`; Phoenix updates as it does in a normal install. Nothing to download by hand.
- **No Discord inside the zip.** Phoenix is downloaded from Discord on first start, the same way the installer does it.
- **Leaves the PC clean.** No autostart, no shortcuts, no registry entries of its own. The sign-in is kept in `data\` (not in Windows' Credential Manager), and the cache Phoenix writes to `%LOCALAPPDATA%\DiscordPhoenix` is removed when Discord closes. If PhoeCord routes Discord through its local proxy, it needs one trusted certificate per PC: it reuses the installed PhoeCord's, else makes one shared by every portable folder (`%LOCALAPPDATA%\PhoeCord-Portable\`), trusted once and kept.
- **Runs beside an installed Discord or PhoeCord** with its own proxy, settings and plugins, without touching theirs.

### Settings

Run `PhoeCord Settings.exe` (or `PhoeCord Portable.exe --settings`) to open PhoeCord's settings window for this folder. It does the same first-start and update steps as the launcher to have `app\` in place (download, signature, unpack), then starts `app\phoecord-installer.exe` and exits. It never starts Discord and never downloads Phoenix. PhoeCord 1.0.3 and older have no settings window: a message says it comes with a newer PhoeCord, and the launcher fetches it on the next update.

Windows (x64) only.

## Building

Windows, Rust 1.88 or newer (MSVC toolchain; the TLS library needs `cmake` and a C compiler, as PhoeCord's own build does).

```
cargo build --release
copy target\release\phoecord-portable.exe "PhoeCord Portable.exe"
copy target\release\phoecord-settings.exe "PhoeCord Settings.exe"
```

Cargo cannot name a binary with a space, so the release builds are renamed when they are packaged (by the release workflow). To try it, put `PhoeCord Portable.exe` in an empty folder and start it: it creates `portable.txt` and `data\`, downloads the latest PhoeCord release into `app\`, and starts `app\phoecord.exe launch --channel phoenix`. Every step is written to `data\launcher.log`.

Checks: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (no network in the tests).

### How a start goes

1. `portable.txt` and `data\` are made if missing; `data\launcher.lock` is held for the whole start, so a second start in the same folder waits 5 seconds and then says the first one is still at work; a leftover `app.new\` is removed, and `app.old\` is removed once `app\` works (it was started once).
2. `releases/latest/download/SHA256SUMS.minisig` is read (5 seconds, 20 on the first start; no GitHub API, so no rate limit). Its trusted comment `phoecord <version>` is the latest version.
3. If `app\` is missing or its `version.txt` is older than the latest release (or `phoecord.exe` or `loader\version.dll` is gone), a small window says PhoeCord is downloaded, `SHA256SUMS` is downloaded and checked against the signature with PhoeCord's release key (`update-key-2.pub`, built into the launcher), then `phoecord-v<version>-windows-x86_64.zip` is downloaded and checked against its hash in that list, and unpacked into `app.new\`.
4. `app\` becomes `app.old\`, `app.new\` becomes `app\`. A folder with a file held open (an antivirus scanning it) is tried again for 10 seconds. If any step fails, the old `app\` stays, and a full disk or a refused release is said in a message; if the new one does not start, it is rolled back.
5. If `phoenix\DiscordPhoenix\app` has no Discord client (the first start), a question says Discord is downloaded from Discord into `phoenix\`, names the account risk and links PhoeCord's terms; OK runs `app\phoecord.exe --lang en phoenix install --accept-terms --progress` (PhoeCord's own downloader, checked against Discord's SHA-256) with a small window showing the percent, read from PhoeCord's `progress:` lines (an older PhoeCord without `--progress` is run again without it and its human percent line is read). Cancel starts nothing. A failed download is a message box (a clear text for no network, a damaged download, and a full or read-only disk); the next start continues it.
6. `app\phoecord.exe launch --channel phoenix` is started and the launcher exits. Phoenix updates are PhoeCord's: every launch starts the update of Phoenix in the background and the new build is used on the next start.

Offline with PhoeCord and Phoenix already in place just starts them. Offline on the first start, a refused release, or a failed Phoenix download shows a message box.

## Releasing

Only the owner tags. CI (`.github/workflows/ci.yml`) runs `cargo fmt --check`, `clippy -D warnings` and `cargo test` on Windows for every push to main and every PR.

1. Bump `version` under `[workspace.package]` in `Cargo.toml` (and `Cargo.lock`: run `cargo check`), commit, merge to main.
2. Tag the merge commit `vX.Y.Z` (a tag with `-`, like `v0.2.0-rc.1`, is a prerelease) and push the tag.
3. `.github/workflows/release.yml` fails if the tag differs from the `Cargo.toml` version; otherwise it tests, builds, and publishes a release with `PhoeCord-Portable-X.Y.Z-win-x64.zip` and `SHA256SUMS`.

The zip holds `PhoeCord Portable.exe`, `PhoeCord Settings.exe`, `portable.txt`, `data\README.txt` (so the folder exists) and `LICENSE`. Its name is a contract: phoecord.dev/download and the Discord bot find it with `^PhoeCord-Portable-.*-win-x64\.zip$`.

## License

GPL-3.0, like PhoeCord. Client mods break Discord's Terms, as Vencord does: use at your own risk.
