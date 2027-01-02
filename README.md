<p align="center">
  <img src="https://raw.githubusercontent.com/0xAuro/NativeFirstPerson/refs/heads/main/assets/icon.png" alt="NativeFirstPerson Logo" width="100">
</p>

<h1 align="center">NativeFirstPerson</h1>

<p align="center">
  Standalone <a href="https://github.com/letilav0/VISE">VISE</a> plugin that enables the native first-person camera toggle and independent horizontal FOV for on-foot and vehicle views. Every option updates live from the Pause Menu.
</p>

---

<div align="center">

[![GitHub Downloads (all assets, all releases)](https://img.shields.io/github/downloads/0xAuro/NativeFirstPerson/total?label=Total%20Downloads&style=for-the-badge)](https://github.com/0xAuro/NativeFirstPerson/releases)
[![GitHub Downloads (specific asset, latest release)](https://img.shields.io/github/downloads/0xAuro/NativeFirstPerson/latest/NativeFirstPerson-v0.7.1.zip?displayAssetName=false&style=for-the-badge)](https://github.com/0xAuro/NativeFirstPerson/releases/tag/v0.7.1)
[![GitHub Release Date](https://img.shields.io/github/release-date/0xAuro/NativeFirstPerson?style=for-the-badge)](https://github.com/0xAuro/NativeFirstPerson/releases/latest)
[![GitHub Release Version](https://img.shields.io/github/v/release/0xAuro/NativeFirstPerson?style=for-the-badge)](https://github.com/0xAuro/NativeFirstPerson/releases/latest)

[![Mod size](https://img.shields.io/badge/Mod_Size-278.7_KiB-0891b2?style=for-the-badge)](https://github.com/0xAuro/NativeFirstPerson/releases/tag/v0.7.1)
![GitHub repo size](https://img.shields.io/github/repo-size/0xAuro/NativeFirstPerson?style=for-the-badge)
[![GitHub Issues](https://img.shields.io/github/issues/0xAuro/NativeFirstPerson?style=for-the-badge)](https://github.com/0xAuro/NativeFirstPerson/issues)

[![GitHub License](https://img.shields.io/github/license/0xAuro/NativeFirstPerson?label=License&style=for-the-badge&logo=gnu&logoColor=white)](https://github.com/0xAuro/NativeFirstPerson/blob/main/LICENSE)
[![Rust 1.100.1](https://img.shields.io/badge/Rust-1.100.1-orange?style=for-the-badge&logo=rust&logoColor=white)](https://github.com/0xAuro/NativeFirstPerson/blob/main/rust-toolchain.toml)
[![VISE plugin](https://img.shields.io/static/v1?label=VISE&message=plugin&labelColor=555555&color=8B5CF6&style=for-the-badge)](https://github.com/letilav0/VISE)

</div>

<p align="center">
  <strong>English</strong> | <a href="docs/i18n/README.fr.md">Français</a> | <a href="docs/i18n/README.de.md">Deutsch</a> | <a href="docs/i18n/README.it.md">Italiano</a> | <a href="docs/i18n/README.es.md">Español</a> | <a href="docs/i18n/README.pt.md">Português</a> | <a href="docs/i18n/README.pl.md">Polski</a><br>
  <a href="docs/i18n/README.ru.md">Русский</a> | <a href="docs/i18n/README.ko.md">한국어</a> | <a href="docs/i18n/README.ja.md">日本語</a> | <a href="docs/i18n/README.zh.md">简体中文</a> | <a href="docs/i18n/README.zh-tw.md">繁體中文</a> | <a href="docs/i18n/README.tr.md">Türkçe</a>
</p>

## Install

Requires Windows 10 or 11 x64 and [VISE](https://github.com/letilav0/VISE) `v1.3.0+` recommended, or `v0.9.10+` minimum.

1. Download `NativeFirstPerson-vX.Y.Z.zip` from [Releases](https://github.com/0xAuro/NativeFirstPerson/releases).
2. Extract `NativeFirstPerson.asi` and `NativeFirstPerson.ini` into your `plugins/` folder.
3. In-game, open the camera menu on gamepad and press **Y** on the **First Person** prompt, or open Pause Menu, VISE Plugins, Native First Person to tune FOV live.

## Features

### First-person camera toggle

Adds the native **First Person** prompt to the in-game gamepad camera menu so you can switch between first-person and third-person at any time.

- **Clean hook chaining.** Chains cleanly alongside other camera mods or host hooks instead of conflicting, and resets back to third-person on every launch without modifying save files.
- **Built-in safety checks.** Verifies target bytes before attaching and disables itself automatically on unsupported builds.

<p align="center">
  <img src="assets/camera-menu-prompt.jpg" alt="In-game gamepad camera menu showing the First Person Y prompt" width="100%"><br>
  <sub><b>In-game camera menu.</b> Open the camera menu on gamepad and press Y to switch between first-person and third-person.</sub>
</p>

---

### Independent horizontal FOV

Adjust horizontal field of view at 16:9 separately across four camera slots: on-foot first-person, in-vehicle first-person, on-foot third-person, and in-vehicle third-person.

- **Standard and unlocked range.** Sliders cover 70 to 120 degrees by default (90 degrees for first-person, untouched game camera for third-person). Turn on **Unlock Upper FOV Cap** in settings to extend every slider to 150 degrees.
- **Live F10 sync.** On compatible hosts with an F10 picture menu, changing the F10 first-person FOV slider updates both first-person slots live without overwriting unrelated `NativeFirstPerson.ini` values.

<div align="center">
<table>
  <tr>
    <td align="center" width="50%">
      <img src="assets/settings-menu.png" alt="Native First Person Camera tab in the Pause Menu with on-foot and vehicle FOV sliders" width="100%"><br>
      <sub><b>Camera tab.</b> Set independent horizontal FOV for on-foot and vehicle views in first-person and third-person.</sub>
    </td>
    <td align="center" width="50%">
      <img src="assets/settings-options.png" alt="Native First Person Options tab with Unlock Upper FOV Cap and Update Alerts" width="100%"><br>
      <sub><b>Options tab.</b> Extend the upper FOV cap to 150 degrees and toggle startup update alerts.</sub>
    </td>
  </tr>
</table>
</div>

---

### Live settings and input

- **Any input.** Supports controller, keyboard, and mouse in the settings page with matching button prompts.
- **Live INI sync.** Changes in the Pause Menu apply immediately and save to `NativeFirstPerson.ini`. Manual INI edits also hot-reload while you play.
- **Update alerts.** Optional startup notices when a newer NativeFirstPerson or VISE release is out.

## In-game settings

All options live in 2 Pause Menu tabs under Pause Menu, VISE Plugins, Native First Person on VISE `v1.2.0+` (with a built-in fallback panel on older VISE ABI 1.5+ builds). Changes take effect immediately and save to `NativeFirstPerson.ini`.

| Tab | Options | INI keys |
| :--- | :--- | :--- |
| Camera | Custom On-Foot FOV, On-Foot FOV, Custom In-Vehicle FOV, In-Vehicle FOV, Custom Third-Person FOV, Third-Person FOV, Custom Vehicle Third-Person FOV, Vehicle Third-Person FOV | `fov_on_foot`, `fov_in_vehicle`, `fov_third_person`, `fov_third_person_vehicle` |
| Options | Unlock Upper FOV Cap (70 to 150 degrees), Update Alerts, Language | `unlock_fov_cap`, `check_updates`, `language` |

> [!NOTE]
> Manual edits to `NativeFirstPerson.ini` hot-reload while the game runs, including `warn_outdated_vise` and `pause_menu` to toggle the outdated VISE notice or Pause Menu entry. Every key is listed in [NativeFirstPerson.ini.example](NativeFirstPerson.ini.example). Logs write to `NativeFirstPerson.log` next to the plugin.

## Releases

See [CHANGELOG.md](CHANGELOG.md) for the full release history.

## Build from source ![Static Badge](https://img.shields.io/badge/Devs-o?color=purple)

Requires [Rust](https://www.rust-lang.org/) via [`rust-toolchain.toml`](rust-toolchain.toml).

```powershell
git clone https://github.com/0xAuro/NativeFirstPerson.git
cd NativeFirstPerson
cargo build --release --locked
```

Rename `target\release\NativeFirstPerson.dll` to `NativeFirstPerson.asi`, copy `NativeFirstPerson.ini.example` to `NativeFirstPerson.ini`, and place both in `plugins/`.

## Credits

NativeFirstPerson builds on these open-source projects:

- NativeFirstPerson plugin, Pause Menu UI, and FOV sync by [@0xAuro](https://github.com/0xAuro).
- Original first-person camera and prompt research by [@reqlay](https://github.com/reqlay).
- [VISE](https://github.com/letilav0/VISE) (MIT) for the host plugin loader and GameUI page API.
- [Kenney Input Prompts](https://kenney.nl/assets/input-prompts) (CC0 1.0 Public Domain), adapted via [@thyaguster](https://github.com/thyaguster) (MIT), for controller and keyboard icons.

## License

GPL-3.0-or-later. Not affiliated with the game's rights holder. This repository ships no game files, assets, saves, or proprietary SDK binaries. See [LICENSE](LICENSE).
