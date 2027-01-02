<p align="center">
  <img src="https://raw.githubusercontent.com/0xAuro/NativeFirstPerson/refs/heads/main/assets/icon.png" alt="Logo NativeFirstPerson" width="100">
</p>

<h1 align="center">NativeFirstPerson</h1>

<p align="center">
  Samodzielna wtyczka <a href="https://github.com/letilav0/VISE">VISE</a> włączająca natywne przełączanie kamery pierwszoosobowej oraz niezależne poziome pole widzenia (FOV) pieszo i w pojeździe. Wszystkie opcje aktualizują się na żywo z poziomu menu pauzy.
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
  <a href="../../README.md">English</a> | <a href="README.fr.md">Français</a> | <a href="README.de.md">Deutsch</a> | <a href="README.it.md">Italiano</a> | <a href="README.es.md">Español</a> | <a href="README.pt.md">Português</a> | <strong>Polski</strong><br>
  <a href="README.ru.md">Русский</a> | <a href="README.ko.md">한국어</a> | <a href="README.ja.md">日本語</a> | <a href="README.zh.md">简体中文</a> | <a href="README.zh-tw.md">繁體中文</a> | <a href="README.tr.md">Türkçe</a>
</p>

## Instalacja

Wymaga systemu Windows 10 lub 11 x64 oraz [VISE](https://github.com/letilav0/VISE) w zalecanej wersji `v1.2.0+` lub minimalnej `v0.9.10+`.

1. Pobierz `NativeFirstPerson-vX.Y.Z.zip` ze strony [Releases](https://github.com/0xAuro/NativeFirstPerson/releases).
2. Wypakuj `NativeFirstPerson.asi` i `NativeFirstPerson.ini` do folderu `plugins/`.
3. W grze otwórz menu kamery na padzie i naciśnij **Y** przy podpowiedzi **First Person**, albo otwórz Menu pauzy, VISE Plugins, Native First Person, aby regulować FOV na żywo.

## Funkcje

### Przełączanie kamery pierwszoosobowej

Dodaje natywną podpowiedź **First Person** do menu kamery na padzie w grze, dzięki czemu możesz przełączać się między widokiem z pierwszej i trzeciej osoby w dowolnym momencie.

- **Czyste łączenie hooków.** Współpracuje bez konfliktów z innymi modami kamery lub hookami hosta i przy każdym uruchomieniu wraca do widoku z trzeciej osoby bez modyfikowania plików zapisu.
- **Wbudowane zabezpieczenia.** Sprawdza docelowe bajty przed podpięciem i automatycznie wyłącza się na nieobsługiwanych wersjach.

<p align="center">
  <img src="../../assets/camera-menu-prompt.jpg" alt="Menu kamery w grze na padzie z podpowiedzią Y First Person" width="100%"><br>
  <sub><b>Menu kamery w grze.</b> Otwórz menu kamery na padzie i naciśnij Y, aby przełączać między pierwszą a trzecią osobą.</sub>
</p>

---

### Niezależne poziome FOV

Ustawiaj poziome pole widzenia w proporcji 16:9 osobno dla czterech kamer: pieszo w pierwszej osobie, w pojeździe w pierwszej osobie, pieszo w trzeciej osobie oraz w pojeździe w trzeciej osobie.

- **Zakres standardowy i rozszerzony.** Suwaki obejmują domyślnie od 70 do 120 stopni (90 stopni w pierwszej osobie, niezmieniona kamera gry w trzeciej osobie). Włącz **Unlock Upper FOV Cap** w opcjach, aby rozszerzyć każdy suwak do 150 stopni.
- **Synchronizacja F10 na żywo.** Na zgodnych hostach z menu obrazu F10 zmiana suwaka FOV pierwszej osoby pod F10 aktualizuje na żywo oba tryby pierwszoosobowe bez nadpisywania pozostałych ustawień w `NativeFirstPerson.ini`.

<div align="center">
<table>
  <tr>
    <td align="center" width="50%">
      <img src="../../assets/settings-menu.png" alt="Zakładka Camera w Native First Person w menu pauzy z suwakami FOV pieszo i w pojeździe" width="100%"><br>
      <sub><b>Zakładka Camera.</b> Ustaw niezależne poziome FOV dla widoków pieszo i w pojeździe, w pierwszej i trzeciej osobie.</sub>
    </td>
    <td align="center" width="50%">
      <img src="../../assets/settings-options.png" alt="Zakładka Options w Native First Person z opcjami Unlock Upper FOV Cap i Update Alerts" width="100%"><br>
      <sub><b>Zakładka Options.</b> Rozszerz górny limit FOV do 150 stopni i przełączaj powiadomienia o aktualizacjach przy starcie.</sub>
    </td>
  </tr>
</table>
</div>

---

### Ustawienia na żywo i sterowanie

- **Dowolne sterowanie.** Obsługuje kontroler, klawiaturę i mysz na stronie ustawień z dopasowanymi ikonami przycisków.
- **Synchronizacja INI na żywo.** Zmiany w menu pauzy działają natychmiast i zapisują się w `NativeFirstPerson.ini`. Ręczna edycja pliku INI również przeładowuje się w locie podczas gry.
- **Powiadomienia o aktualizacjach.** Opcjonalne komunikaty przy uruchomieniu, gdy pojawi się nowsze wydanie NativeFirstPerson lub VISE.

## Ustawienia w grze

Wszystkie opcje znajdują się w 2 zakładkach menu pauzy w sekcji Pause Menu, VISE Plugins, Native First Person na VISE `v1.2.0+` (z wbudowanym panelem zapasowym dla starszych wersji VISE ABI 1.5+). Zmiany działają natychmiast i są zapisywane w `NativeFirstPerson.ini`.

| Zakładka | Opcje | Klucze INI |
| :--- | :--- | :--- |
| Camera | Custom On-Foot FOV, On-Foot FOV, Custom In-Vehicle FOV, In-Vehicle FOV, Custom Third-Person FOV, Third-Person FOV, Custom Vehicle Third-Person FOV, Vehicle Third-Person FOV | `fov_on_foot`, `fov_in_vehicle`, `fov_third_person`, `fov_third_person_vehicle` |
| Options | Unlock Upper FOV Cap (70 do 150 stopni), Update Alerts | `unlock_fov_cap`, `check_updates` |

> [!NOTE]
> Ręczne zmiany w `NativeFirstPerson.ini` przeładowują się na bieżąco podczas działania gry, w tym `warn_outdated_vise` oraz `pause_menu` do przełączania komunikatu o nieaktualnym VISE lub wpisu w menu pauzy. Pełna lista kluczy znajduje się w [NativeFirstPerson.ini.example](../../NativeFirstPerson.ini.example). Dziennik zdarzeń zapisuje się w pliku `NativeFirstPerson.log` obok wtyczki.

## Wydania

Pełną historię zmian znajdziesz w pliku [CHANGELOG.md](../../CHANGELOG.md).

## Kompilacja ze źródeł ![Static Badge](https://img.shields.io/badge/Devs-o?color=purple)

Wymaga [Rust](https://www.rust-lang.org/) zgodnie z [`rust-toolchain.toml`](../../rust-toolchain.toml).

```powershell
git clone https://github.com/0xAuro/NativeFirstPerson.git
cd NativeFirstPerson
cargo build --release --locked
```

Zmień nazwę `target\release\NativeFirstPerson.dll` na `NativeFirstPerson.asi`, skopiuj `NativeFirstPerson.ini.example` jako `NativeFirstPerson.ini` i umieść oba pliki w `plugins/`.

## Podziękowania

NativeFirstPerson korzysta z następujących projektów open source:

- Wtyczka NativeFirstPerson, interfejs menu pauzy i synchronizacja FOV: [@0xAuro](https://github.com/0xAuro).
- Pierwotne badania nad kamerą pierwszoosobową i podpowiedzią: [@reqlay](https://github.com/reqlay).
- [VISE](https://github.com/letilav0/VISE) (MIT) za loader wtyczek hosta oraz API stron GameUI.
- [Kenney Input Prompts](https://kenney.nl/assets/input-prompts) (CC0 1.0 Domena publiczna), zaadaptowane przez [@thyaguster](https://github.com/thyaguster) (MIT), za ikony kontrolera i klawiatury.

## Licencja

GPL-3.0-or-later. Brak powiązania z właścicielem praw do gry. To repozytorium nie zawiera żadnych plików gry, zasobów, zapisów ani własnościowych binariów SDK. Zobacz [LICENSE](../../LICENSE).
