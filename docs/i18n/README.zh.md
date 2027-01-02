<p align="center">
  <img src="https://raw.githubusercontent.com/0xAuro/NativeFirstPerson/refs/heads/main/assets/icon.png" alt="NativeFirstPerson 图标" width="100">
</p>

<h1 align="center">NativeFirstPerson</h1>

<p align="center">
  独立的 <a href="https://github.com/letilav0/VISE">VISE</a> 插件，用于启用原生第一人称视角切换，并为步行和载具视角提供独立的水平视场角（FOV）。所有选项均可在暂停菜单中实时生效。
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
  <a href="README.ru.md">Русский</a> | <a href="README.ko.md">한국어</a> | <a href="README.ja.md">日本語</a> | <strong>简体中文</strong> | <a href="README.zh-tw.md">繁體中文</a> | <a href="README.tr.md">Türkçe</a>
</p>

## 安装

需要 Windows 10 或 11 x64，推荐使用 [VISE](https://github.com/letilav0/VISE) `v1.2.0+`，最低要求 `v0.9.10+`。

1. 从 [Releases](https://github.com/0xAuro/NativeFirstPerson/releases) 下载 `NativeFirstPerson-vX.Y.Z.zip`。
2. 将 `NativeFirstPerson.asi` 和 `NativeFirstPerson.ini` 解压到 `plugins/` 文件夹。
3. 在游戏中使用手柄打开镜头菜单，并在 **First Person** 提示上按 **Y**，或者打开暂停菜单 > VISE Plugins > Native First Person 实时调整 FOV。

## 功能特性

### 第一人称视角切换

在游戏内手柄镜头菜单中添加原生的 **First Person** 提示，随时在第一人称和第三人称之间切换。

- **无冲突 Hook 链。** 可与其他镜头模组或宿主 Hook 顺畅共存，每次启动都会重置为第三人称，不会修改存档文件。
- **内置安全检查。** 挂载前校验目标字节，在不受支持的版本上自动禁用。

<p align="center">
  <img src="../../assets/camera-menu-prompt.jpg" alt="显示 First Person Y 提示的游戏内手柄镜头菜单" width="100%"><br>
  <sub><b>游戏内镜头菜单。</b> 使用手柄打开镜头菜单并按 Y，在第一人称与第三人称之间切换。</sub>
</p>

---

### 独立水平 FOV

针对四种镜头分别调整 16:9 下的水平视场角：步行第一人称、载具第一人称、步行第三人称和载具第三人称。

- **标准与扩展范围。** 滑块默认范围为 70 到 120 度（第一人称默认 90 度，第三人称保持游戏原版镜头）。在选项中开启 **Unlock Upper FOV Cap** 可将所有滑块上限扩展至 150 度。
- **F10 实时同步。** 在带有 F10 画面菜单的兼容宿主上，调整 F10 第一人称 FOV 滑块会实时同步更新两个第一人称视角槽位，不会覆盖 `NativeFirstPerson.ini` 中的其他设置。

<div align="center">
<table>
  <tr>
    <td align="center" width="50%">
      <img src="../../assets/settings-menu.png" alt="暂停菜单中带有步行和载具 FOV 滑块的 Native First Person Camera 选项卡" width="100%"><br>
      <sub><b>Camera 选项卡。</b> 分别为第一人称和第三人称下的步行与载具视角设置独立的水平 FOV。</sub>
    </td>
    <td align="center" width="50%">
      <img src="../../assets/settings-options.png" alt="带有 Unlock Upper FOV Cap 和 Update Alerts 的 Native First Person Options 选项卡" width="100%"><br>
      <sub><b>Options 选项卡。</b> 将 FOV 上限扩展至 150 度，并切换启动时的更新提示。</sub>
    </td>
  </tr>
</table>
</div>

---

### 实时设置与输入支持

- **全设备支持。** 设置页面支持手柄、键盘和鼠标操作，并显示对应的按键图标。
- **INI 实时同步。** 暂停菜单中的修改会立即生效并保存到 `NativeFirstPerson.ini`。游戏运行时手动编辑 INI 文件也会自动热重载。
- **更新提示。** 当有新版 NativeFirstPerson 或 VISE 发布时，可在启动时显示可选提醒。

## 游戏内设置

在 VISE `v1.2.0+` 上，所有选项位于暂停菜单 > VISE Plugins > Native First Person 下的 2 个选项卡中（较旧的 VISE ABI 1.5+ 版本提供内置备用面板）。更改会立即生效并保存至 `NativeFirstPerson.ini`。

| 选项卡 | 选项 | INI 键名 |
| :--- | :--- | :--- |
| Camera | Custom On-Foot FOV, On-Foot FOV, Custom In-Vehicle FOV, In-Vehicle FOV, Custom Third-Person FOV, Third-Person FOV, Custom Vehicle Third-Person FOV, Vehicle Third-Person FOV | `fov_on_foot`, `fov_in_vehicle`, `fov_third_person`, `fov_third_person_vehicle` |
| Options | Unlock Upper FOV Cap（70 至 150 度）, Update Alerts | `unlock_fov_cap`, `check_updates` |

> [!NOTE]
> 游戏运行时手动编辑 `NativeFirstPerson.ini` 会立即热重载，包括用于开关旧版 VISE 提醒或暂停菜单入口的 `warn_outdated_vise` 和 `pause_menu`。所有配置键均列在 [NativeFirstPerson.ini.example](../../NativeFirstPerson.ini.example) 中。日志会写入插件同目录下的 `NativeFirstPerson.log`。

## 发布记录

完整版本历史请参阅 [CHANGELOG.md](../../CHANGELOG.md)。

## 从源码构建 ![Static Badge](https://img.shields.io/badge/Devs-o?color=purple)

需要通过 [`rust-toolchain.toml`](../../rust-toolchain.toml) 指定的 [Rust](https://www.rust-lang.org/)。

```powershell
git clone https://github.com/0xAuro/NativeFirstPerson.git
cd NativeFirstPerson
cargo build --release --locked
```

将 `target\release\NativeFirstPerson.dll` 重命名为 `NativeFirstPerson.asi`，将 `NativeFirstPerson.ini.example` 复制为 `NativeFirstPerson.ini`，然后把两个文件放入 `plugins/`。

## 致谢

NativeFirstPerson 基于以下开源项目构建：

- NativeFirstPerson 插件、暂停菜单界面与 FOV 同步：[@0xAuro](https://github.com/0xAuro)。
- 原始第一人称镜头与提示研究：[@reqlay](https://github.com/reqlay)。
- [VISE](https://github.com/letilav0/VISE) (MIT) 提供宿主插件加载器与 GameUI 页面 API。
- [Kenney Input Prompts](https://kenney.nl/assets/input-prompts)（CC0 1.0 公共领域），经由 [@thyaguster](https://github.com/thyaguster) (MIT) 适配，提供手柄和键盘图标。

## 许可证

GPL-3.0-or-later。与游戏版权方无任何关联。本仓库不包含任何游戏文件、资源、存档或专有 SDK 二进制文件。详见 [LICENSE](../../LICENSE)。
