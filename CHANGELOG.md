# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.7.2](https://github.com/0xAuro/NativeFirstPerson/compare/v0.7.1...v0.7.2) (2027-01-02)


### Bug Fixes

* add the missing Warn Outdated VISE toggle to the in-game settings menu across all 13 languages ([215e7e0](https://github.com/0xAuro/NativeFirstPerson/commit/215e7e02d6a7b260367a06dfff6680066c5931b819f157165644ddd9c743da8b))
* compatibility patch for newer runners, Wine/macOS, and VISE v1.3.0 (improves startup reliability and separated-folder config and version detection) ([d2c92d8](https://github.com/0xAuro/NativeFirstPerson/commit/d2c92d808c50e0b769adc2b7f27892f68429255c1c0860f89cef46b801c555e9))
* translate the in-game settings menu into all 13 game languages with automatic language detection and a manual Language selector in the Options tab ([68b5e38](https://github.com/0xAuro/NativeFirstPerson/commit/68b5e381ff021d810accdbe7c9b63b6237234271c36d115c40399409403efdb4))

## [0.7.1](https://github.com/0xAuro/NativeFirstPerson/compare/v0.7.0...v0.7.1) (2026-12-31)


### Bug Fixes

* restore the D-pad Down first-person camera toggle prompt when another runtime or mod hook is already active on the same camera function (fixes issues on host runtimes with built-in controller first-person shortcuts or runners that conflict with this mod) ([ecd12d7](https://github.com/0xAuro/NativeFirstPerson/commit/ecd12d7806759367525865a1b6bb55c6b931a2639e57a67aad6f80f449d7516e))

## [0.7.0](https://github.com/0xAuro/NativeFirstPerson/compare/v0.6.1...v0.7.0) (2026-12-28)


### Features

* redesign the in-game FOV settings menu using the native game settings screen with tabs, sliders, toggles, and built-in Restore Default / Restore All support (automatically falls back on older VISE builds) ([f16d70e](https://github.com/0xAuro/NativeFirstPerson/commit/f16d70e8692d4cd5c84f09a185b3cd76a05a478ac6d8855c95fd2c7692ae1cac))

## [0.6.1](https://github.com/0xAuro/NativeFirstPerson/compare/v0.6.0...v0.6.1) (2026-12-27)


### Bug Fixes

* fix pause menu lag on external Frame Generation overlays and improve camera and controller compatibility ([0a7c787](https://github.com/0xAuro/NativeFirstPerson/commit/0a7c787c931219e77f9e4c8891b36031d29f8936c93c6ebddcb78a6ce97611e3))
* improve controller and Bluetooth PlayStation support in the settings menu and overall stability ([d808604](https://github.com/0xAuro/NativeFirstPerson/commit/d808604633570041e7e137a8fcd8af8bdc900a2613cd248519033a92d8f0ae79))


### Performance Improvements

* smoother frame pacing while driving and adjusting camera settings in the pause menu ([3cee278](https://github.com/0xAuro/NativeFirstPerson/commit/3cee2787ac1252059cca0e08de991ed287dd8d30851cbb23eae051b85ad3d8fc))

## [0.6.0](https://github.com/0xAuro/NativeFirstPerson/compare/v0.5.1...v0.6.0) (2026-12-24)


### Features

* **fov:** add separate third-person in-vehicle FOV setting ([#78](https://github.com/0xAuro/NativeFirstPerson/issues/78)) ([2b5a40b](https://github.com/0xAuro/NativeFirstPerson/commit/2b5a40b123e029623512c419bfeb2e1df57aed93fad969eba29930023c90d0ad))
* **fov:** add toggle to bypass upper FOV cap ([#77](https://github.com/0xAuro/NativeFirstPerson/issues/77)) ([e4dc3b8](https://github.com/0xAuro/NativeFirstPerson/commit/e4dc3b8ef419dc8a8c30b1f57523aa833924205fc77e51986058b95b5fdb49f0))

## [0.5.1](https://github.com/0xAuro/NativeFirstPerson/compare/v0.5.0...v0.5.1) (2026-12-23)


### Bug Fixes

* **config:** atomic in-place INI writes, transient-lock retry, and divider-safe sync ([#73](https://github.com/0xAuro/NativeFirstPerson/issues/73)) ([cbc7772](https://github.com/0xAuro/NativeFirstPerson/commit/cbc777247ecc4e3a08ccf9a5a30fb028bf06835798d31b68495e7b98ac1505ca))
* **hooks:** zero-heap paused patching, context-safe icon canvases, and Sony HID restart ([#74](https://github.com/0xAuro/NativeFirstPerson/issues/74)) ([d5b4237](https://github.com/0xAuro/NativeFirstPerson/commit/d5b423722701f05572fcf691a9f1d94e4735c5b74ed641f8826751a0bd6abd33))
* **ui:** guard unfocused/modifier input, clip toasts, and join update workers ([#75](https://github.com/0xAuro/NativeFirstPerson/issues/75)) ([b1221b4](https://github.com/0xAuro/NativeFirstPerson/commit/b1221b49488ab1a35bb40425e1c4815252728478609d066c9aece0a5d2b85b83))
* **ui:** use cleaner rectangular Enter keycap icon ([#67](https://github.com/0xAuro/NativeFirstPerson/issues/67)) ([4e0334e](https://github.com/0xAuro/NativeFirstPerson/commit/4e0334e857ad2d0d6803be8bee1a89966cb848e809cd3a1ec7ec6cc88e6be8a8))

## [0.5.0](https://github.com/0xAuro/NativeFirstPerson/compare/v0.4.0...v0.5.0) (2026-12-23)


### Features

* support pruning explicitly deprecated keys from NativeFirstPerson.ini ([#51](https://github.com/0xAuro/NativeFirstPerson/issues/51)) ([9e5cb70](https://github.com/0xAuro/NativeFirstPerson/commit/9e5cb70b5951770ce88aa75e56a23966e8bc3a602b32ca028903e8e5b97b9210))


### Bug Fixes

* **pause:** eliminate XInput polling stalls on settings page ([#65](https://github.com/0xAuro/NativeFirstPerson/issues/65)) ([946e7f2](https://github.com/0xAuro/NativeFirstPerson/commit/946e7f277f2bd05680fb3906488539ce018f4c362af552f45290e6417ebbfef6))

## [0.4.0](https://github.com/0xAuro/NativeFirstPerson/compare/v0.3.2...v0.4.0) (2026-12-21)


### Features

* add unified NativeSeries one-time feature alerts ([#46](https://github.com/0xAuro/NativeFirstPerson/issues/46)) ([14eb283](https://github.com/0xAuro/NativeFirstPerson/commit/14eb283affbd0d4833b1c52832d93711b7e9b95ddd13007c07dc73f697fdd417))
* append missing template keys to outdated NativeFirstPerson.ini ([#49](https://github.com/0xAuro/NativeFirstPerson/issues/49)) ([5749b6d](https://github.com/0xAuro/NativeFirstPerson/commit/5749b6d1374706a38c71d500776e1e25be7d4a571ff3f615a14ad032a322056e))


### Bug Fixes

* cap cross-mod toasts at 4 slots and defer overflow ([#48](https://github.com/0xAuro/NativeFirstPerson/issues/48)) ([b59654f](https://github.com/0xAuro/NativeFirstPerson/commit/b59654fe1d27a6945b432610490af28a67a12e69b3d02b6b6e11156e1e7cb4cc))

## [0.3.2] - 2026-12-20

### Added
- Embedded [Kenney Input Prompts](https://kenney.nl/assets/input-prompts) (CC0 1.0, adapted via `@thyaguster` MIT) rendered via VISE ABI 1.10 canvases (`create_canvas`/`update_canvas`/`draw_canvas`), auto-adapting to Xbox, PlayStation, Nintendo Switch, and Keyboard/Mouse across footer prompts (including horizontal D-Pad and paired bumpers), action rows, and inline description hints.
- Shared overlapped PlayStation HID reader (`sony_hid.rs`) so DualSense, DualSense Edge, and DualShock 4 controllers work over USB and Bluetooth even on hosts that hide Sony pads from SDL3.

### Changed
- Polished the Pause Menu settings page to match the native Settings UI proportions, warm plum-magenta backdrop gradient, grouped section headers (`FIELD OF VIEW` and `GENERAL`), rounded pill toggle switch, and thin native sliders.
- Moved listing images from `docs/portwatch/` into `assets/` and removed `.portwatch`.

### Fixed
- Held Pause Menu page ownership until Back (`B` / `Esc` / `Backspace`) is released and settled so a slightly held press cannot leak through and close the entire Pause Menu.

## [0.3.1] - 2026-12-20

### Added

- Remote `vise-compat.json` version check with separate `min_vise_version` (required, orange-red alert) and `recommended_vise_version` (recommended, amber alert) pins fetched on startup, falling back to compiled-in `0.9.1` constants when offline.

## [0.3.0] - 2026-12-20

### Added

- Optional **Third-Person FOV** slider (`70-120` or `Default` to leave the game camera untouched) in the Pause Menu and `fov_third_person` in `NativeFirstPerson.ini` (closes #33).
- Startup VISE version check (`MIN_VISE_VERSION = 0.9.1`) that warns when the installed VISE bundle is outdated, deduplicated across `0xAuro` plugins so only one warning is shown per game session, with `warn_outdated_vise = true` in `NativeFirstPerson.ini` to opt out.
- Live 30-second countdown (`(hiding alert in Ns)`) on startup alerts, with the VISE warning stacked cleanly above mod update cards.

### Changed

- Uses VISE ABI 1.9 stock Photo Studio icon on the Pause Menu entry and VISE ABI 1.10 GPU gradients (`draw_rect_gradient`) when available, with automatic fallback on older hosts.

## [0.2.2] - 2026-12-18

### Changed

- Redesigned the in-game **Native First Person** Pause Menu settings page to be a full-screen layout with a smooth purple gradient backdrop, sharper text, clean sliders, and a side panel that explains each highlighted option.
- Button hints at the bottom of the settings page now automatically switch between controller and keyboard/mouse as you play.
- Startup update alert popups now use sharper, easier-to-read text.

### Fixed

- Pressing Back (`B` or `Esc`) to leave the **Native First Person** settings page now reliably returns you to the Pause Menu instead of closing the whole Pause Menu.
- If you unpause while the settings page is fading out, it now closes cleanly right away.

## [0.2.1] - 2026-12-18

### Added

- Added a `pause_menu` setting in `NativeFirstPerson.ini` (defaults to `true`) so you can hide the **Native First Person** entry from the Pause Menu at any time without restarting the game.

### Fixed

- Expanded controller and keyboard support on the Pause Menu settings page across all ports (including PlayStation/DualSense, Xbox, generic controllers, and arrow/WASD keys).
- Update alert popups now stack neatly instead of overlapping if multiple mods show an update notice at the same time.

## [0.2.0] - 2026-12-18

### Added

- Native Pause Menu entry (**Native First Person**, VISE ABI 1.5 `register_pause_entry`) opening an in-game settings page with live **On-Foot FOV (`70–120`)** and **In-Vehicle FOV (`70–120`)** sliders, **Startup Update Alerts** toggle, and **Reset FOV to Default**, with full gamepad (SDL3 + XInput: D-Pad/stick, LB/RB ±5°, A/B), mouse (hover, click & slider drag), and keyboard support on all ports.

### Fixed

- On-foot vs. in-vehicle FOV separation now checks `PED::IS_PED_IN_ANY_VEHICLE` via VISE natives (with corrected fallback camera class hashes) so `fov_on_foot` and `fov_in_vehicle` remain strictly independent.

## [0.1.2] - 2026-12-17

### Added

- Startup update check (`check_updates = true` in `NativeFirstPerson.ini`) that shows a left-aligned DX12 overlay toast via VISE `register_hud` (with `VISE::_SHOW_HINT` fallback) when a newer GitHub release is available.
- Unit tests for hook helpers, view-state toggle logic, FOV math, INI sync, update checks, and release scripts, plus a GitHub Actions CI workflow (`fmt`, `clippy`, `test`).

### Changed

- Expanded supported horizontal FOV range to **70–120** (matching the host F10 slider) in both `NativeFirstPerson.ini` and `settings.ini`.
- GitHub Releases ship only `NativeFirstPerson-v{version}.zip` (no loose `.asi` / `.ini` assets).

### Fixed

- Moved runtime initialization out of `DllMain` (avoiding OS loader-lock I/O and thread-spawn hazards) and serialized hook installation so `on_tick` cannot race or deadlock.
- Pre-validated all hook and patch sites before modifying code, stopping per-tick retry/log spam on incompatible builds or hosts that already hook those sites.
- Throttled INI mtime polling to 250 ms instead of stat'ing files on every rendered camera frame.
- Prevented unchanged `settings.ini` values or unrelated F10 setting edits from overriding manual `NativeFirstPerson.ini` edits, and preserved `default` when resetting an invalid sibling key.

## [0.1.1] - 2026-12-16

Same intended ship as `0.1.0`: Windows VISE plugin build with `NativeFirstPerson.asi`, example `NativeFirstPerson.ini`, and `NativeFirstPerson-v0.1.1.zip` release assets.

### Release recovery

The GitHub tag **`v0.1.0` cannot be reused** for publishing: an earlier release was deleted while GitHub immutable releases still reserved the tag name (`gh release create v0.1.0` returns HTTP 422: `tag_name was used by an immutable release`). Ship from **`v0.1.1`** instead (Release workflow → `workflow_dispatch`, tag `v0.1.1`, `force` false).

## [0.1.0] - 2026-12-16

### Added

- Initial public release: VISE plugin for first-person camera toggle and horizontal FOV on supported title builds.
- First-person camera behavior credit [@reqlay](https://github.com/reqlay).
- Example `NativeFirstPerson.ini` and release workflow artifacts (`NativeFirstPerson.asi`).
