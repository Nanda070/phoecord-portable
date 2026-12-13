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

> **Status: the launcher, its CI and release workflows, and Phoenix's first-start download are written (P1 to P4); the first release is not.** The work is tracked in [docs/PLAN.md](docs/PLAN.md). Until the first release, use the regular installer from [phoecord.dev/download](https://phoecord.dev/download).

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
- **Leaves the PC clean.** No autostart, no shortcuts, no registry entries of its own. If PhoeCord has to route Discord through its local proxy, its certificate is trusted only for that session and removed when Discord closes.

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

1. `portable.txt` and `data\` are made if missing; a leftover `app.new\` is removed, and `app.old\` is removed once `app\` works (it was started once).
2. `releases/latest/download/SHA256SUMS.minisig` is read (5 seconds in all, 20 on the first start; no GitHub API, so no rate limit). Its trusted comment `phoecord <version>` is the latest version.
3. If `app\` is missing or its `version.txt` is older than the latest release, `SHA256SUMS` is downloaded and checked against the signature with PhoeCord's release key (`update-key-2.pub`, built into the launcher), then `phoecord-v<version>-windows-x86_64.zip` is downloaded and checked against its hash in that list, and unpacked into `app.new\`.
4. `app\` becomes `app.old\`, `app.new\` becomes `app\`. If any step fails, the old `app\` stays; if the new one does not start, it is rolled back.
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
