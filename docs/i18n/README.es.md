<p align="center">
  <img src="https://raw.githubusercontent.com/0xAuro/NativeFirstPerson/refs/heads/main/assets/icon.png" alt="Logo de NativeFirstPerson" width="100">
</p>

<h1 align="center">NativeFirstPerson</h1>

<p align="center">
  Plugin independiente de <a href="https://github.com/letilav0/VISE">VISE</a> que activa el cambio nativo a cámara en primera persona y un campo de visión horizontal independiente a pie y en vehículos. Cada opción se actualiza al instante desde el menú de Pausa.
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
  <a href="../../README.md">English</a> | <a href="README.fr.md">Français</a> | <a href="README.de.md">Deutsch</a> | <a href="README.it.md">Italiano</a> | <strong>Español</strong> | <a href="README.pt.md">Português</a> | <a href="README.pl.md">Polski</a><br>
  <a href="README.ru.md">Русский</a> | <a href="README.ko.md">한국어</a> | <a href="README.ja.md">日本語</a> | <a href="README.zh.md">简体中文</a> | <a href="README.zh-tw.md">繁體中文</a> | <a href="README.tr.md">Türkçe</a>
</p>

## Instalación

Requiere Windows 10 u 11 x64 y [VISE](https://github.com/letilav0/VISE) `v1.2.0+` recomendado, o `v0.9.10+` como mínimo.

1. Descarga `NativeFirstPerson-vX.Y.Z.zip` desde [Releases](https://github.com/0xAuro/NativeFirstPerson/releases).
2. Extrae `NativeFirstPerson.asi` y `NativeFirstPerson.ini` en tu carpeta `plugins/`.
3. En el juego, abre el menú de cámara con el mando y pulsa **Y** en el aviso **First Person**, o abre Menú de Pausa, VISE Plugins, Native First Person para ajustar el FOV en directo.

## Características

### Cambio de cámara en primera persona

Añade el aviso nativo **First Person** al menú de cámara del mando en el juego para alternar entre primera y tercera persona en cualquier momento.

- **Encadenado limpio de hooks.** Convive sin conflictos con otros mods de cámara o hooks del host, y vuelve a tercera persona en cada inicio sin modificar las partidas guardadas.
- **Comprobaciones de seguridad integradas.** Verifica los bytes de destino antes de conectarse y se desactiva automáticamente en compilaciones no compatibles.

<p align="center">
  <img src="../../assets/camera-menu-prompt.jpg" alt="Menú de cámara en el juego con mando mostrando el aviso Y de First Person" width="100%"><br>
  <sub><b>Menú de cámara en el juego.</b> Abre el menú de cámara con el mando y pulsa Y para alternar entre primera y tercera persona.</sub>
</p>

---

### FOV horizontal independiente

Ajusta el campo de visión horizontal en 16:9 por separado en cuatro vistas: a pie en primera persona, en vehículo en primera persona, a pie en tercera persona y en vehículo en tercera persona.

- **Rango estándar y ampliado.** Los deslizadores cubren de 70 a 120 grados por defecto (90 grados en primera persona y la cámara original del juego en tercera persona). Activa **Unlock Upper FOV Cap** en las opciones para ampliar cada deslizador hasta 150 grados.
- **Sincronización F10 en directo.** En hosts compatibles con menú de imagen F10, mover el deslizador de FOV en primera persona de F10 actualiza al instante ambas vistas en primera persona sin sobrescribir otros valores de `NativeFirstPerson.ini`.

<div align="center">
<table>
  <tr>
    <td align="center" width="50%">
      <img src="../../assets/settings-menu.png" alt="Pestaña Camera de Native First Person en el menú de Pausa con deslizadores de FOV a pie y en vehículo" width="100%"><br>
      <sub><b>Pestaña Camera.</b> Configura un FOV horizontal independiente para vistas a pie y en vehículo, en primera y tercera persona.</sub>
    </td>
    <td align="center" width="50%">
      <img src="../../assets/settings-options.png" alt="Pestaña Options de Native First Person con Unlock Upper FOV Cap y Update Alerts" width="100%"><br>
      <sub><b>Pestaña Options.</b> Amplía el límite superior de FOV a 150 grados y activa o desactiva las alertas de actualización al iniciar.</sub>
    </td>
  </tr>
</table>
</div>

---

### Ajustes en directo y controles

- **Cualquier entrada.** Compatible con mando, teclado y ratón en la página de ajustes con iconos de botones acordes.
- **Sincronización INI en directo.** Los cambios en el menú de Pausa se aplican al instante y se guardan en `NativeFirstPerson.ini`. Las ediciones manuales del INI también se recargan en caliente mientras juegas.
- **Alertas de actualización.** Avisos opcionales al iniciar cuando haya una versión más reciente de NativeFirstPerson o VISE.

## Ajustes en el juego

Todas las opciones se encuentran en 2 pestañas del menú de Pausa en Pause Menu, VISE Plugins, Native First Person en VISE `v1.2.0+` (con un panel alternativo integrado en versiones anteriores con VISE ABI 1.5+). Los cambios se aplican de inmediato y se guardan en `NativeFirstPerson.ini`.

| Pestaña | Opciones | Claves INI |
| :--- | :--- | :--- |
| Camera | Custom On-Foot FOV, On-Foot FOV, Custom In-Vehicle FOV, In-Vehicle FOV, Custom Third-Person FOV, Third-Person FOV, Custom Vehicle Third-Person FOV, Vehicle Third-Person FOV | `fov_on_foot`, `fov_in_vehicle`, `fov_third_person`, `fov_third_person_vehicle` |
| Options | Unlock Upper FOV Cap (70 a 150 grados), Update Alerts | `unlock_fov_cap`, `check_updates` |

> [!NOTE]
> Las ediciones manuales en `NativeFirstPerson.ini` se recargan en caliente con el juego en marcha, incluidas `warn_outdated_vise` y `pause_menu` para activar o desactivar el aviso de VISE desactualizado o la entrada del menú de Pausa. Todas las claves aparecen en [NativeFirstPerson.ini.example](../../NativeFirstPerson.ini.example). Los registros se escriben en `NativeFirstPerson.log` junto al plugin.

## Versiones

Consulta [CHANGELOG.md](../../CHANGELOG.md) para ver el historial completo de versiones.

## Compilar desde el código fuente ![Static Badge](https://img.shields.io/badge/Devs-o?color=purple)

Requiere [Rust](https://www.rust-lang.org/) según [`rust-toolchain.toml`](../../rust-toolchain.toml).

```powershell
git clone https://github.com/0xAuro/NativeFirstPerson.git
cd NativeFirstPerson
cargo build --release --locked
```

Renombra `target\release\NativeFirstPerson.dll` a `NativeFirstPerson.asi`, copia `NativeFirstPerson.ini.example` como `NativeFirstPerson.ini` y coloca ambos archivos en `plugins/`.

## Créditos

NativeFirstPerson se apoya en estos proyectos de código abierto:

- Plugin NativeFirstPerson, interfaz del menú de Pausa y sincronización de FOV por [@0xAuro](https://github.com/0xAuro).
- Investigación original de la cámara en primera persona y del aviso por [@reqlay](https://github.com/reqlay).
- [VISE](https://github.com/letilav0/VISE) (MIT) por el cargador de plugins host y la API de páginas GameUI.
- [Kenney Input Prompts](https://kenney.nl/assets/input-prompts) (CC0 1.0 Dominio público), adaptados a través de [@thyaguster](https://github.com/thyaguster) (MIT), para los iconos de mando y teclado.

## Licencia

GPL-3.0-or-later. Sin afiliación con el titular de los derechos del juego. Este repositorio no incluye archivos del juego, recursos, partidas guardadas ni binarios de SDK propietarios. Consulta [LICENSE](../../LICENSE).
