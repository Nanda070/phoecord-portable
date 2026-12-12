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

> **Status: planned, not released yet.** The work is tracked in [docs/PLAN.md](docs/PLAN.md). Until the first release, use the regular installer from [phoecord.dev/download](https://phoecord.dev/download).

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

## License

GPL-3.0, like PhoeCord. Client mods break Discord's Terms, as Vencord does: use at your own risk.
