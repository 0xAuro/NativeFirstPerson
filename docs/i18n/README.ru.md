<p align="center">
  <img src="https://raw.githubusercontent.com/0xAuro/NativeFirstPerson/refs/heads/main/assets/icon.png" alt="Логотип NativeFirstPerson" width="100">
</p>

<h1 align="center">NativeFirstPerson</h1>

<p align="center">
  Автономный плагин <a href="https://github.com/letilav0/VISE">VISE</a>, включающий встроенное переключение камеры от первого лица и независимый горизонтальный FOV пешком и в транспорте. Все настройки применяются на лету из меню паузы.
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
  <a href="../../README.md">English</a> | <a href="README.fr.md">Français</a> | <a href="README.de.md">Deutsch</a> | <a href="README.it.md">Italiano</a> | <a href="README.es.md">Español</a> | <a href="README.pt.md">Português</a> | <a href="README.pl.md">Polski</a><br>
  <strong>Русский</strong> | <a href="README.ko.md">한국어</a> | <a href="README.ja.md">日本語</a> | <a href="README.zh.md">简体中文</a> | <a href="README.zh-tw.md">繁體中文</a> | <a href="README.tr.md">Türkçe</a>
</p>

## Установка

Требуется Windows 10 или 11 x64 и [VISE](https://github.com/letilav0/VISE) версии `v1.2.0+` (рекомендуется) или минимум `v0.9.10+`.

1. Скачайте `NativeFirstPerson-vX.Y.Z.zip` со страницы [Releases](https://github.com/0xAuro/NativeFirstPerson/releases).
2. Распакуйте `NativeFirstPerson.asi` и `NativeFirstPerson.ini` в папку `plugins/`.
3. В игре откройте меню камеры на геймпаде и нажмите **Y** на подсказке **First Person**, либо откройте Меню паузы, VISE Plugins, Native First Person, чтобы настраивать FOV на лету.

## Возможности

### Переключение камеры от первого лица

Добавляет встроенную подсказку **First Person** в игровое меню камеры на геймпаде, позволяя переключаться между первым и третьим лицом в любой момент.

- **Аккуратная цепочка хуков.** Работает без конфликтов рядом с другими модами камеры и хуками хоста, а при каждом запуске возвращается к виду от третьего лица, не затрагивая файлы сохранений.
- **Встроенные проверки безопасности.** Проверяет целевые байты перед подключением и автоматически отключается на неподдерживаемых сборках.

<p align="center">
  <img src="../../assets/camera-menu-prompt.jpg" alt="Игровое меню камеры на геймпаде с подсказкой Y First Person" width="100%"><br>
  <sub><b>Игровое меню камеры.</b> Откройте меню камеры на геймпаде и нажмите Y, чтобы переключиться между первым и третьим лицом.</sub>
</p>

---

### Независимый горизонтальный FOV

Настраивайте горизонтальный угол обзора (16:9) отдельно для четырёх режимов камеры: пешком от первого лица, в транспорте от первого лица, пешком от третьего лица и в транспорте от третьего лица.

- **Стандартный и расширенный диапазон.** По умолчанию ползунки охватывают от 70 до 120 градусов (90 градусов от первого лица и стандартная камера игры от третьего лица). Включите **Unlock Upper FOV Cap** в параметрах, чтобы расширить каждый ползунок до 150 градусов.
- **Живая синхронизация с F10.** На совместимых хостах с меню изображения F10 изменение ползунка FOV от первого лица в F10 сразу обновляет оба режима от первого лица, не перезаписывая остальные параметры в `NativeFirstPerson.ini`.

<div align="center">
<table>
  <tr>
    <td align="center" width="50%">
      <img src="../../assets/settings-menu.png" alt="Вкладка Camera плагина Native First Person в меню паузы с ползунками FOV пешком и в транспорте" width="100%"><br>
      <sub><b>Вкладка Camera.</b> Задайте отдельный горизонтальный FOV для видов пешком и в транспорте от первого и третьего лица.</sub>
    </td>
    <td align="center" width="50%">
      <img src="../../assets/settings-options.png" alt="Вкладка Options плагина Native First Person с параметрами Unlock Upper FOV Cap и Update Alerts" width="100%"><br>
      <sub><b>Вкладка Options.</b> Расширьте верхний предел FOV до 150 градусов и включайте или отключайте уведомления об обновлениях при запуске.</sub>
    </td>
  </tr>
</table>
</div>

---

### Настройки на лету и управление

- **Любое устройство ввода.** На странице настроек поддерживаются геймпад, клавиатура и мышь с соответствующими значками кнопок.
- **Синхронизация INI на лету.** Изменения в меню паузы применяются мгновенно и сохраняются в `NativeFirstPerson.ini`. Ручные правки INI-файла также подхватываются во время игры.
- **Уведомления об обновлениях.** Необязательные оповещения при запуске о выходе новой версии NativeFirstPerson или VISE.

## Настройки в игре

Все параметры находятся в 2 вкладках меню паузы по пути Pause Menu, VISE Plugins, Native First Person в VISE `v1.2.0+` (для более старых сборок VISE ABI 1.5+ предусмотрена встроенная резервная панель). Изменения вступают в силу сразу и сохраняются в `NativeFirstPerson.ini`.

| Вкладка | Параметры | Ключи INI |
| :--- | :--- | :--- |
| Camera | Custom On-Foot FOV, On-Foot FOV, Custom In-Vehicle FOV, In-Vehicle FOV, Custom Third-Person FOV, Third-Person FOV, Custom Vehicle Third-Person FOV, Vehicle Third-Person FOV | `fov_on_foot`, `fov_in_vehicle`, `fov_third_person`, `fov_third_person_vehicle` |
| Options | Unlock Upper FOV Cap (от 70 до 150 градусов), Update Alerts | `unlock_fov_cap`, `check_updates` |

> [!NOTE]
> Ручные правки `NativeFirstPerson.ini` подхватываются во время работы игры, включая `warn_outdated_vise` и `pause_menu` для включения или отключения предупреждения об устаревшем VISE и пункта меню паузы. Полный список ключей приведён в [NativeFirstPerson.ini.example](../../NativeFirstPerson.ini.example). Журнал записывается в `NativeFirstPerson.log` рядом с плагином.

## Релизы

Полная история версий находится в [CHANGELOG.md](../../CHANGELOG.md).

## Сборка из исходного кода ![Static Badge](https://img.shields.io/badge/Devs-o?color=purple)

Требуется [Rust](https://www.rust-lang.org/) версии из [`rust-toolchain.toml`](../../rust-toolchain.toml).

```powershell
git clone https://github.com/0xAuro/NativeFirstPerson.git
cd NativeFirstPerson
cargo build --release --locked
```

Переименуйте `target\release\NativeFirstPerson.dll` в `NativeFirstPerson.asi`, скопируйте `NativeFirstPerson.ini.example` как `NativeFirstPerson.ini` и поместите оба файла в `plugins/`.

## Благодарности

NativeFirstPerson использует следующие проекты с открытым исходным кодом:

- Плагин NativeFirstPerson, интерфейс меню паузы и синхронизация FOV — [@0xAuro](https://github.com/0xAuro).
- Исходное исследование камеры от первого лица и подсказки — [@reqlay](https://github.com/reqlay).
- [VISE](https://github.com/letilav0/VISE) (MIT) — загрузчик плагинов хоста и API страниц GameUI.
- [Kenney Input Prompts](https://kenney.nl/assets/input-prompts) (CC0 1.0 Public Domain), адаптированные через [@thyaguster](https://github.com/thyaguster) (MIT) — значки геймпада и клавиатуры.

## Лицензия

GPL-3.0-or-later. Не аффилирован с правообладателем игры. Этот репозиторий не содержит игровых файлов, ресурсов, сохранений или проприетарных бинарных файлов SDK. Подробнее в [LICENSE](../../LICENSE).
