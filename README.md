<p align="center">
  <img src="https://raw.githubusercontent.com/0xAuro/NativeFirstPerson/refs/heads/main/assets/icon.png" alt="NFP Logo" width="100">
</p>

<h1 align="center">NativeFirstPerson</h1>

<p align="center">
  Standalone <a href="https://github.com/letilav0/VISE">VISE</a> plugin that enables the native first-person camera and customizable horizontal FOV (with an in-game Pause Menu settings page and sidecar INI) across any compatible port. Open the in-game camera menu on gamepad and press <strong>Y</strong> on the first-person prompt.
</p>

---

<div align="center">

[![GitHub Downloads (all assets, all releases)](https://img.shields.io/github/downloads/0xAuro/NativeFirstPerson/total?label=Total%20Downloads&style=for-the-badge)](https://github.com/0xAuro/NativeFirstPerson/releases)
[![GitHub Downloads (specific asset, latest release)](https://img.shields.io/github/downloads/0xAuro/NativeFirstPerson/latest/NativeFirstPerson-v0.6.0.zip?displayAssetName=false&style=for-the-badge)](https://github.com/0xAuro/NativeFirstPerson/releases/tag/v0.6.0)
[![GitHub Release Date](https://img.shields.io/github/release-date/0xAuro/NativeFirstPerson?style=for-the-badge)](https://github.com/0xAuro/NativeFirstPerson/releases/latest)
[![GitHub Release Version](https://img.shields.io/github/v/release/0xAuro/NativeFirstPerson?style=for-the-badge)](https://github.com/0xAuro/NativeFirstPerson/releases/latest)

[![Mod size](https://img.shields.io/badge/Mod_Size-228.0_KiB-0891b2?style=for-the-badge)](https://github.com/0xAuro/NativeFirstPerson/releases/tag/v0.6.0)
![GitHub repo size](https://img.shields.io/github/repo-size/0xAuro/NativeFirstPerson?style=for-the-badge)
[![GitHub Issues](https://img.shields.io/github/issues/0xAuro/NativeFirstPerson?style=for-the-badge)](https://github.com/0xAuro/NativeFirstPerson/issues)

[![GitHub License](https://img.shields.io/github/license/0xAuro/NativeFirstPerson?label=License&style=for-the-badge&logo=gnu&logoColor=white)](https://github.com/0xAuro/NativeFirstPerson/blob/main/LICENSE)
[![Rust 1.100.1](https://img.shields.io/badge/Rust-1.100.1-orange?style=for-the-badge&logo=rust&logoColor=white)](https://github.com/0xAuro/NativeFirstPerson/blob/main/rust-toolchain.toml)
[![VISE plugin](https://img.shields.io/static/v1?label=VISE&message=plugin&labelColor=555555&color=8B5CF6&style=for-the-badge)](https://github.com/letilav0/VISE)

</div>

## Disclaimer

GPL-3.0-or-later. Not affiliated with the game's rights holder. This repo ships no game files, assets, saves, or proprietary SDK binaries.

> [!WARNING]
> `.asi` plugins run native code inside the host. Only use mods from sources you trust.

## Compatibility & Requirements

- Windows 10 or 11 x64
- A supported title build on any VISE-compatible host runtime that does not already ship a native first-person toggle (if already present, byte prechecks safely disable the plugin instead of conflicting)
- [VISE loader](https://github.com/letilav0/VISE) (`v1.0.1+` recommended; `v0.9.10+` minimum) installed with a working `plugins/` folder

## Quick start

### Install ![Static Badge](https://img.shields.io/badge/Easiest-o)

1. Download **`NativeFirstPerson-vX.Y.Z.zip`** from [Releases](https://github.com/0xAuro/NativeFirstPerson/releases) (match the release version).
2. Extract `NativeFirstPerson.asi` and `NativeFirstPerson.ini` into the host `plugins/` directory next to your other VISE modules.

No Rust or `cargo` needed.

### Build from source ![Static Badge](https://img.shields.io/badge/Devs-o?color=purple)

- [Rust](https://www.rust-lang.org/) via [`rust-toolchain.toml`](rust-toolchain.toml)

```powershell
git clone https://github.com/0xAuro/NativeFirstPerson.git
cd NativeFirstPerson
cargo build --release --locked
```

Rename `target\release\NativeFirstPerson.dll` to `NativeFirstPerson.asi`, copy `NativeFirstPerson.ini.example` to `NativeFirstPerson.ini`, and install both in `plugins/`.

> [!NOTE]
> AV heuristics sometimes flag `target/` build outputs. Prefer Releases if you do not want to compile locally.

## Config / How to use

- Open the in-game **camera menu** on gamepad and press **Y** on the first-person prompt to toggle first-person view.
- `NativeFirstPerson.ini` lives beside `NativeFirstPerson.asi` and hot-reloads while you play.

### Option 1: In-game Pause Menu (all ports, VISE ABI 1.5+)

- Open the game's **Pause Menu** and select **Native First Person** to adjust **On-Foot FOV (`70–120` / Default, up to `150` with cap unlocked)**, **In-Vehicle FOV (`70–120` / Default)**, **Third-Person FOV (`70–120` / Default)**, **Third-Person Vehicle FOV (`70–120` / Default)**, **Unlock FOV Cap**, **Startup Update Alerts**, or **Reset FOV to Default** live with gamepad (`D-Pad` / Left Stick, `LB`/`RB` ±5°, `A`, `B`), keyboard (`Arrows`/`WASD`, `Shift` ±5°, `Enter`/`Space`, `Esc`/`Backspace`), or mouse (hover, click, and drag sliders).
- Changes apply immediately and save atomically to `NativeFirstPerson.ini` without removing custom comments.

### Option 2: Edit the INI (all ports)

- Set `fov_on_foot` and `fov_in_vehicle` independently to `default` or a number from **70** to **120** (horizontal at 16:9; up to **150** when `unlock_fov_cap = true`). Invalid values reset to **90°**.
- Set `fov_third_person` to `default` (leave the game's third-person camera untouched) or a number from **70** to **120** (horizontal at 16:9; up to **150** when `unlock_fov_cap = true`). Invalid values reset to `default`.
- Set `fov_third_person_vehicle` to `default` (inherit `fov_third_person`) or a number from **70** to **120** (horizontal at 16:9; up to **150** when `unlock_fov_cap = true`). Invalid values reset to `default`.
- Set `unlock_fov_cap = true` or `false` (default) to extend the maximum horizontal FOV cap from **120°** to **150°**.
- Set `check_updates = true` (default) or `false` to control the one-shot startup check against `https://github.com/0xAuro/NativeFirstPerson/releases/latest` (shows an in-game VISE overlay toast when a newer release is available).
- Set `warn_outdated_vise = true` (default) or `false` to toggle the startup warning when the installed VISE bundle is below this release's minimum recommended version.
- Set `pause_menu = true` (default) or `false` to show or hide the **Native First Person** entry in the in-game Pause Menu (applies live).

### Option 3: Live F10 FOV slider (compatible hosts)

- On hosts that expose an **F10** picture menu writing `settings.ini`, moving the **First-person FOV** slider (`70–120`) and confirming applies live and writes that value to both slots in `NativeFirstPerson.ini`.
- Changing unrelated F10 settings does not overwrite your `NativeFirstPerson.ini` values.

> [!NOTE]
> Diagnostic output is written to `NativeFirstPerson.log` next to the plugin.

## Releases

See [CHANGELOG.md](CHANGELOG.md).

## Credits

**Standalone VISE plugin** bringing the native first-person camera toggle and customizable horizontal FOV to any [VISE](https://github.com/letilav0/VISE)-compatible host running the supported title build.

Original first-person camera and prompt research: [@reqlay](https://github.com/reqlay).

Standalone VISE plugin, pause menu UI, and FOV INI sync: [@0xAuro](https://github.com/0xAuro).

Button prompt icons: [Kenney Input Prompts](https://kenney.nl/assets/input-prompts) (CC0 1.0 Public Domain), adapted via [@thyaguster](https://github.com/thyaguster) (MIT).

## License

Copyright © 0xAuro. **GPL-3.0-or-later**. See [LICENSE](LICENSE).