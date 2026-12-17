<p align="center">
  <img src="https://raw.githubusercontent.com/0xAuro/NativeFirstPerson/refs/heads/main/docs/portwatch/icon.png" alt="NFP Logo" width="100">
</p>

<h1 align="center">NativeFirstPerson</h1>

<p align="center">
  VISE plugin for native first-person camera. Open the camera menu on gamepad and press <strong>Y</strong> on the first-person prompt. Horizontal first-person FOV is read from a sidecar ini.
</p>

---

## Disclaimer

GPL-3.0-or-later. Not affiliated with the game's rights holder. This repo ships no game files, assets, saves, or proprietary SDK binaries. You supply your own copy.

`.asi` plugins run native code inside the host. Only use mods from sources you trust.

---

## Requirements

- Windows 10 or 11 x64
- A host with the [VISE loader](https://github.com/letilav0/VISE) installed
- A [vodka](https://github.com/skuza-oss/vodka) or compatible port of that host
- A working `plugins/` folder for VISE modules

---

## Quick start

### Install ![Static Badge](https://img.shields.io/badge/Easiest-o)

1. Download **`NativeFirstPerson-vX.Y.Z.zip`** from [Releases](https://github.com/0xAuro/NativeFirstPerson/releases) (match the release version), extract `NativeFirstPerson.asi` and `NativeFirstPerson.ini` into the host `plugins/` directory next to your other VISE modules.

No Rust or `cargo` needed.

### Build from source ![Static Badge](https://img.shields.io/badge/Devs-o?color=purple)

- [Rust](https://www.rust-lang.org/) via [`rust-toolchain.toml`](rust-toolchain.toml)
- Network reachability to GitHub for `larp-loader` from [skuza-oss/vodka](https://github.com/skuza-oss/vodka) (tag pinned in [`Cargo.toml`](Cargo.toml))

```powershell
git clone https://github.com/0xAuro/NativeFirstPerson.git
cd NativeFirstPerson
cargo build --release
```

Rename `target\release\NativeFirstPerson.dll` to `NativeFirstPerson.asi` and install as above.

AV heuristics sometimes flag `target/` or `.cargo/git/checkouts/` (e.g. `blake3` build scripts). Prefer Releases if you do not want to compile locally.

---

## Config

`NativeFirstPerson.ini` lives beside `NativeFirstPerson.asi`.

`fov_on_foot` and `fov_in_vehicle`: `default` or a number from 80 to 120 (horizontal at 16:9). Invalid values reset to 90°.

If the host mirrors first-person FOV in picture settings, live changes from the in-game picture menu can override on-foot FOV while you play.

Optional `NativeFirstPerson.log` next to the module when logging is on.

---

## Releases

See [CHANGELOG.md](CHANGELOG.md).

---

## Credits

**Port, not a from-scratch camera mod.** This repo brings the larpcity **larp** first-person path to a standalone [VISE](https://github.com/letilav0/VISE) plugin on a [vodka](https://github.com/skuza-oss/vodka) host.

Original first-person view and camera-prompt behavior: larpcity larp PR **#2767**. Implementation: [@reqlay](https://github.com/reqlay).

Port and FOV INI glue: [@0xAuro](https://github.com/0xAuro).

---

## License

Copyright © 0xAuro. **GPL-3.0-or-later** (links `larp-loader` from vodka). See [LICENSE](LICENSE).

Third-party code in `larp-loader` stays under upstream licenses in the vodka repo. If you ship binaries built from this source, GPLv3 section 6 applies: offer matching source for that build on the same terms as the binaries. [GPLv3 §6](https://www.gnu.org/licenses/gpl-3.0.html#section6).
