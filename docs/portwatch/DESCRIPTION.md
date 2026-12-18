NativeFirstPerson is a [VISE](https://github.com/letilav0/VISE) plugin that adds **native first-person camera** on hosts built from **[vodka](https://github.com/skuza-oss/vodka)**.

- Open the in-game **camera menu** on gamepad and press **Y** on the first-person prompt.
- Adjust **horizontal first-person FOV** from vodka’s **F10** menu (picture / first-person FOV), or set defaults in **`NativeFirstPerson.ini`**.

## How to use

`NativeFirstPerson.ini` lives beside `NativeFirstPerson.asi` in **`plugins/`**.

**Edit the INI** — Set `fov_on_foot` and `fov_in_vehicle` to `default` or **80–120** (horizontal at 16:9). Invalid values reset to **90°**. Separate values for on foot and in vehicle.

**vodka F10 FOV slider** — Set first-person FOV in **F10** and confirm. Vodka saves to `settings.ini`; NativeFirstPerson mirrors that into **`NativeFirstPerson.ini`** (both keys set to the same number). One FOV for foot and vehicle. Choosing **default** in F10 stops the override; the INI file is left as-is.

## Install

1. Download **`NativeFirstPerson-vX.Y.Z.zip`** from [Releases](https://github.com/0xAuro/NativeFirstPerson/releases/latest).
2. Extract `NativeFirstPerson.asi` and `NativeFirstPerson.ini` into the host **`plugins/`** folder (next to your other VISE modules).

## Requirements

- Windows 10 or 11 x64
- [VISE loader](https://github.com/letilav0/VISE) with a working `plugins/` folder
- A **vodka** (or compatible) port — primary target **vodka**

## Build from source

```powershell
git clone https://github.com/0xAuro/NativeFirstPerson.git
cd NativeFirstPerson
cargo build --release
```

Rename `target\\release\\NativeFirstPerson.dll` → `NativeFirstPerson.asi`, copy `NativeFirstPerson.ini.example` → `NativeFirstPerson.ini`, and install both in `plugins/`.

## Known issues

- In-game picture settings can override on-foot FOV while you play if the host mirrors first-person FOV there.
- Other vodka-family ports are untested; reports welcome on [GitHub Issues](https://github.com/0xAuro/NativeFirstPerson/issues).

## Credits

- First-person camera behavior from larpcity larp PR #2767 — [@reqlay](https://github.com/reqlay).
- Standalone VISE port and FOV INI glue — [@0xAuro](https://github.com/0xAuro).

## License

GPL-3.0-or-later. This mod ships no game files.