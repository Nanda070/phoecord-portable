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

> **Status: the launcher is written (P1, P2), packaging and the first release are not.** The work is tracked in [docs/PLAN.md](docs/PLAN.md). Until the first release, use the regular installer from [phoecord.dev/download](https://phoecord.dev/download).

## What it is

A small launcher, `PhoeCord Portable.exe`. On first start it downloads the latest signed PhoeCord release into the folder, and PhoeCord downloads Discord Phoenix next to it. Everything Discord and PhoeCord keep (your sign-in, config, plugins, themes, logs) lives in the folder's `data\`.

```
PhoeCord Portable\
  PhoeCord Portable.exe   the launcher
  portable.txt            turns PhoeCord's portable mode on
  app\                    PhoeCord (downloaded and updated by the launcher)
  phoenix\                Discord Phoenix (downloaded and updated by PhoeCord)
  data\                   sign-in, config, plugins, themes, logs
```

- **Updates itself.** Every start checks for a new PhoeCord release (signature checked with the same key as the installer's updater) and swaps `app\`; Phoenix updates as it does in a normal install. Nothing to download by hand.
- **No Discord inside the zip.** Phoenix is downloaded from Discord on first start, the same way the installer does it.
- **Leaves the PC clean.** No autostart, no shortcuts, no registry entries of its own. If PhoeCord has to route Discord through its local proxy, its certificate is trusted only for that session and removed when Discord closes.

Windows (x64) first; Linux later.

## Building

Windows, Rust 1.88 or newer (MSVC toolchain; the TLS library needs `cmake` and a C compiler, as PhoeCord's own build does).

```
cargo build --release
copy target\release\phoecord-portable.exe "PhoeCord Portable.exe"
```

Cargo cannot name a binary with a space, so the release build is renamed when it is packaged (task P4). To try it, put `PhoeCord Portable.exe` in an empty folder and start it: it creates `portable.txt` and `data\`, downloads the latest PhoeCord release into `app\`, and starts `app\phoecord.exe launch --channel phoenix`. Every step is written to `data\launcher.log`.

Checks: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (no network in the tests).

### How a start goes

1. `portable.txt` and `data\` are made if missing; a leftover `app.new\` is removed, and `app.old\` is removed once `app\` works (it was started once).
2. `releases/latest/download/SHA256SUMS.minisig` is read (5 seconds in all, 20 on the first start; no GitHub API, so no rate limit). Its trusted comment `phoecord <version>` is the latest version.
3. If `app\` is missing or its `version.txt` is older than the latest release, `SHA256SUMS` is downloaded and checked against the signature with PhoeCord's release key (`update-key-2.pub`, built into the launcher), then `phoecord-v<version>-windows-x86_64.zip` is downloaded and checked against its hash in that list, and unpacked into `app.new\`.
4. `app\` becomes `app.old\`, `app.new\` becomes `app\`. If any step fails, the old `app\` stays; if the new one does not start, it is rolled back.
5. `app\phoecord.exe launch --channel phoenix` is started and the launcher exits.

Offline with PhoeCord already in `app\` just starts it. Offline on the first start, or a refused release, shows a message box.

## License

GPL-3.0, like PhoeCord. Client mods break Discord's Terms, as Vencord does: use at your own risk.
