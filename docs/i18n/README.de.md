<p align="center">
  <img src="https://raw.githubusercontent.com/0xAuro/NativeFirstPerson/refs/heads/main/assets/icon.png" alt="NativeFirstPerson Logo" width="100">
</p>

<h1 align="center">NativeFirstPerson</h1>

<p align="center">
  Eigenständiges <a href="https://github.com/letilav0/VISE">VISE</a>-Plugin, das den nativen Wechsel in die Ego-Perspektive sowie ein unabhängiges horizontales Sichtfeld (FOV) zu Fuß und in Fahrzeugen ermöglicht. Alle Optionen werden direkt im Pausenmenü aktualisiert.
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
  <a href="../../README.md">English</a> | <a href="README.fr.md">Français</a> | <strong>Deutsch</strong> | <a href="README.it.md">Italiano</a> | <a href="README.es.md">Español</a> | <a href="README.pt.md">Português</a> | <a href="README.pl.md">Polski</a><br>
  <a href="README.ru.md">Русский</a> | <a href="README.ko.md">한국어</a> | <a href="README.ja.md">日本語</a> | <a href="README.zh.md">简体中文</a> | <a href="README.zh-tw.md">繁體中文</a> | <a href="README.tr.md">Türkçe</a>
</p>

## Installation

Erfordert Windows 10 oder 11 x64 sowie [VISE](https://github.com/letilav0/VISE) `v1.2.0+` (empfohlen) oder mindestens `v0.9.10+`.

1. Lade `NativeFirstPerson-vX.Y.Z.zip` von der [Releases](https://github.com/0xAuro/NativeFirstPerson/releases)-Seite herunter.
2. Entpacke `NativeFirstPerson.asi` und `NativeFirstPerson.ini` in deinen Ordner `plugins/`.
3. Öffne im Spiel das Kameramenü per Controller und drücke **Y** bei der Eingabeaufforderung **First Person**, oder öffne Pausenmenü, VISE Plugins, Native First Person, um das FOV live anzupassen.

## Funktionen

### Ego-Perspektive umschalten

Fügt die native Eingabeaufforderung **First Person** zum Controller-Kameramenü hinzu, sodass du jederzeit zwischen Ego- und Third-Person-Ansicht wechseln kannst.

- **Sauberes Hook-Chaining.** Arbeitet konfliktfrei neben anderen Kamera-Mods oder Host-Hooks zusammen und setzt beim Start immer auf die Third-Person-Ansicht zurück, ohne Spielstände zu verändern.
- **Integrierte Sicherheitsprüfungen.** Prüft Zielbytes vor dem Einhängen und deaktiviert sich auf nicht unterstützten Builds automatisch.

<p align="center">
  <img src="../../assets/camera-menu-prompt.jpg" alt="Kameramenü im Spiel auf dem Controller mit der Y-Eingabeaufforderung First Person" width="100%"><br>
  <sub><b>Kameramenü im Spiel.</b> Öffne das Kameramenü per Controller und drücke Y, um zwischen Ego- und Third-Person-Perspektive zu wechseln.</sub>
</p>

---

### Unabhängiges horizontales FOV

Stelle das horizontale Sichtfeld (16:9) getrennt für vier Kamerabereiche ein: zu Fuß in Ego-Perspektive, im Fahrzeug in Ego-Perspektive, zu Fuß in Third-Person und im Fahrzeug in Third-Person.

- **Standard- und erweiterter Bereich.** Die Regler decken standardmäßig 70 bis 120 Grad ab (90 Grad für die Ego-Perspektive, unveränderte Spielkamera für Third-Person). Aktiviere **Unlock Upper FOV Cap** in den Optionen, um alle Regler auf bis zu 150 Grad zu erweitern.
- **Live-F10-Synchronisierung.** Auf kompatiblen Hosts mit F10-Bildmenü aktualisiert das Verstellen des F10-Ego-FOV-Reglers beide Ego-Perspektiven live, ohne andere Werte in `NativeFirstPerson.ini` zu überschreiben.

<div align="center">
<table>
  <tr>
    <td align="center" width="50%">
      <img src="../../assets/settings-menu.png" alt="Camera-Tab von Native First Person im Pausenmenü mit FOV-Reglern zu Fuß und im Fahrzeug" width="100%"><br>
      <sub><b>Camera-Tab.</b> Stelle das horizontale FOV getrennt für Fuß- und Fahrzeugansichten in Ego- und Third-Person ein.</sub>
    </td>
    <td align="center" width="50%">
      <img src="../../assets/settings-options.png" alt="Options-Tab von Native First Person mit Unlock Upper FOV Cap und Update Alerts" width="100%"><br>
      <sub><b>Options-Tab.</b> Erweitere die obere FOV-Grenze auf 150 Grad und schalte Update-Hinweise beim Start um.</sub>
    </td>
  </tr>
</table>
</div>

---

### Live-Einstellungen und Steuerung

- **Beliebige Eingabe.** Unterstützt Controller, Tastatur und Maus auf der Einstellungsseite mit passenden Tastensymbolen.
- **Live-INI-Abgleich.** Änderungen im Pausenmenü wirken sofort und werden in `NativeFirstPerson.ini` gespeichert. Manuelle Änderungen an der INI-Datei werden im laufenden Spiel automatisch neu geladen.
- **Update-Hinweise.** Optionale Benachrichtigungen beim Start, sobald eine neuere Version von NativeFirstPerson oder VISE verfügbar ist.

## Einstellungen im Spiel

Alle Optionen befinden sich in 2 Tabs unter Pausenmenü, VISE Plugins, Native First Person ab VISE `v1.2.0+` (mit integriertem Fallback-Panel auf älteren VISE-Builds ab ABI 1.5+). Änderungen werden sofort übernommen und in `NativeFirstPerson.ini` gespeichert.

| Tab | Optionen | INI-Schlüssel |
| :--- | :--- | :--- |
| Camera | Custom On-Foot FOV, On-Foot FOV, Custom In-Vehicle FOV, In-Vehicle FOV, Custom Third-Person FOV, Third-Person FOV, Custom Vehicle Third-Person FOV, Vehicle Third-Person FOV | `fov_on_foot`, `fov_in_vehicle`, `fov_third_person`, `fov_third_person_vehicle` |
| Options | Unlock Upper FOV Cap (70 bis 150 Grad), Update Alerts | `unlock_fov_cap`, `check_updates` |

> [!NOTE]
> Manuelle Änderungen an `NativeFirstPerson.ini` werden im laufenden Spiel direkt neu geladen, einschließlich `warn_outdated_vise` und `pause_menu` zum Ein- oder Ausschalten der Warnung bei veraltetem VISE bzw. des Pausenmenü-Eintrags. Alle Schlüssel sind in [NativeFirstPerson.ini.example](../../NativeFirstPerson.ini.example) aufgeführt. Protokolle werden in `NativeFirstPerson.log` neben dem Plugin gespeichert.

## Releases

Die vollständige Versionshistorie findest du in [CHANGELOG.md](../../CHANGELOG.md).

## Aus dem Quellcode erstellen ![Static Badge](https://img.shields.io/badge/Devs-o?color=purple)

Erfordert [Rust](https://www.rust-lang.org/) gemäß [`rust-toolchain.toml`](../../rust-toolchain.toml).

```powershell
git clone https://github.com/0xAuro/NativeFirstPerson.git
cd NativeFirstPerson
cargo build --release --locked
```

Benenne `target\release\NativeFirstPerson.dll` in `NativeFirstPerson.asi` um, kopiere `NativeFirstPerson.ini.example` als `NativeFirstPerson.ini` und lege beide Dateien in `plugins/` ab.

## Danksagung

NativeFirstPerson baut auf diesen Open-Source-Projekten auf:

- NativeFirstPerson-Plugin, Pausenmenü-Oberfläche und FOV-Synchronisierung von [@0xAuro](https://github.com/0xAuro).
- Ursprüngliche Forschung zu Ego-Kamera und Eingabeaufforderung von [@reqlay](https://github.com/reqlay).
- [VISE](https://github.com/letilav0/VISE) (MIT) für den Host-Plugin-Loader und die GameUI-Seiten-API.
- [Kenney Input Prompts](https://kenney.nl/assets/input-prompts) (CC0 1.0 Public Domain), angepasst über [@thyaguster](https://github.com/thyaguster) (MIT), für Controller- und Tastatursymbole.

## Lizenz

GPL-3.0-or-later. Keine Verbindung zum Rechteinhaber des Spiels. Dieses Repository enthält keine Spieldateien, Assets, Spielstände oder proprietäre SDK-Binärdateien. Siehe [LICENSE](../../LICENSE).
