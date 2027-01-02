<p align="center">
  <img src="https://raw.githubusercontent.com/0xAuro/NativeFirstPerson/refs/heads/main/assets/icon.png" alt="NativeFirstPerson 圖示" width="100">
</p>

<h1 align="center">NativeFirstPerson</h1>

<p align="center">
  獨立的 <a href="https://github.com/letilav0/VISE">VISE</a> 外掛，可啟用原生第一人稱視角切換，並為步行與載具視角提供獨立的水平視野（FOV）。所有選項皆可於暫停選單中即時套用。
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
  <a href="README.ru.md">Русский</a> | <a href="README.ko.md">한국어</a> | <a href="README.ja.md">日本語</a> | <a href="README.zh.md">简体中文</a> | <strong>繁體中文</strong> | <a href="README.tr.md">Türkçe</a>
</p>

## 安裝方式

需要 Windows 10 或 11 x64，建議使用 [VISE](https://github.com/letilav0/VISE) `v1.2.0+`，最低需求為 `v0.9.10+`。

1. 從 [Releases](https://github.com/0xAuro/NativeFirstPerson/releases) 下載 `NativeFirstPerson-vX.Y.Z.zip`。
2. 將 `NativeFirstPerson.asi` 與 `NativeFirstPerson.ini` 解壓縮至 `plugins/` 資料夾。
3. 在遊戲中使用手把開啟鏡頭選單並於 **First Person** 提示上按下 **Y**，或開啟暫停選單 > VISE Plugins > Native First Person 即時調整 FOV。

## 功能特色

### 第一人稱視角切換

在遊戲內手把鏡頭選單中加入原生的 **First Person** 提示，隨時於第一人稱與第三人稱之間切換。

- **無衝突 Hook 串接。** 可與其他鏡頭模組或宿主 Hook 穩定共存，每次啟動皆會重設為第三人稱，且不修改存檔。
- **內建安全檢查。** 掛載前驗證目標位元組，在不支援的版本上會自動停用。

<p align="center">
  <img src="../../assets/camera-menu-prompt.jpg" alt="顯示 First Person Y 提示的遊戲內手把鏡頭選單" width="100%"><br>
  <sub><b>遊戲內鏡頭選單。</b> 使用手把開啟鏡頭選單並按下 Y，即可切換第一人稱與第三人稱視角。</sub>
</p>

---

### 獨立水平 FOV

分別為四種鏡頭調整 16:9 基準的水平視野：步行第一人稱、載具第一人稱、步行第三人稱與載具第三人稱。

- **標準與擴展範圍。** 滑桿預設範圍為 70 至 120 度（第一人稱預設 90 度，第三人稱維持遊戲原版鏡頭）。於選項中開啟 **Unlock Upper FOV Cap** 可將所有滑桿上限擴展至 150 度。
- **F10 即時同步。** 在具備 F10 畫面選單的相容宿主上，調整 F10 第一人稱 FOV 滑桿會即時同步更新兩個第一人稱槽位，且不會覆蓋 `NativeFirstPerson.ini` 中的其他設定。

<div align="center">
<table>
  <tr>
    <td align="center" width="50%">
      <img src="../../assets/settings-menu.png" alt="暫停選單中包含步行與載具 FOV 滑桿的 Native First Person Camera 分頁" width="100%"><br>
      <sub><b>Camera 分頁。</b> 為第一人稱與第三人稱下的步行及載具視角分別設定獨立水平 FOV。</sub>
    </td>
    <td align="center" width="50%">
      <img src="../../assets/settings-options.png" alt="包含 Unlock Upper FOV Cap 與 Update Alerts 的 Native First Person Options 分頁" width="100%"><br>
      <sub><b>Options 分頁。</b> 將 FOV 上限擴展至 150 度，並切換啟動時的更新通知。</sub>
    </td>
  </tr>
</table>
</div>

---

### 即時設定與輸入支援

- **支援多種輸入。** 設定頁面支援手把、鍵盤與滑鼠操作，並顯示對應的按鍵圖示。
- **INI 即時同步。** 暫停選單中的變更會立即套用並儲存至 `NativeFirstPerson.ini`。遊戲執行期間手動編輯 INI 檔案也會自動熱重載。
- **更新通知。** 當 NativeFirstPerson 或 VISE 有新版本推出時，可選擇於啟動時顯示通知。

## 遊戲內設定

在 VISE `v1.2.0+` 上，所有選項位於暫停選單 > VISE Plugins > Native First Person 下的 2 個分頁中（較舊的 VISE ABI 1.5+ 版本提供內建備用面板）。變更會立即生效並儲存至 `NativeFirstPerson.ini`。

| 分頁 | 選項 | INI 鍵名 |
| :--- | :--- | :--- |
| Camera | Custom On-Foot FOV, On-Foot FOV, Custom In-Vehicle FOV, In-Vehicle FOV, Custom Third-Person FOV, Third-Person FOV, Custom Vehicle Third-Person FOV, Vehicle Third-Person FOV | `fov_on_foot`, `fov_in_vehicle`, `fov_third_person`, `fov_third_person_vehicle` |
| Options | Unlock Upper FOV Cap（70 至 150 度）, Update Alerts | `unlock_fov_cap`, `check_updates` |

> [!NOTE]
> 遊戲執行期間手動編輯 `NativeFirstPerson.ini` 會即時熱重載，包含用來切換舊版 VISE 提醒或暫停選單項目的 `warn_outdated_vise` 與 `pause_menu`。所有設定鍵均列於 [NativeFirstPerson.ini.example](../../NativeFirstPerson.ini.example)。日誌會寫入外掛同目錄下的 `NativeFirstPerson.log`。

## 版本紀錄

完整更新紀錄請見 [CHANGELOG.md](../../CHANGELOG.md)。

## 從原始碼建置 ![Static Badge](https://img.shields.io/badge/Devs-o?color=purple)

需要透過 [`rust-toolchain.toml`](../../rust-toolchain.toml) 指定的 [Rust](https://www.rust-lang.org/)。

```powershell
git clone https://github.com/0xAuro/NativeFirstPerson.git
cd NativeFirstPerson
cargo build --release --locked
```

將 `target\release\NativeFirstPerson.dll` 重新命名為 `NativeFirstPerson.asi`，將 `NativeFirstPerson.ini.example` 複製為 `NativeFirstPerson.ini`，再將兩者放入 `plugins/`。

## 致謝

NativeFirstPerson 建構於下列開源專案之上：

- NativeFirstPerson 外掛、暫停選單介面與 FOV 同步：[@0xAuro](https://github.com/0xAuro)。
- 原始第一人稱鏡頭與提示研究：[@reqlay](https://github.com/reqlay)。
- [VISE](https://github.com/letilav0/VISE) (MIT) 提供宿主外掛載入器與 GameUI 頁面 API。
- [Kenney Input Prompts](https://kenney.nl/assets/input-prompts)（CC0 1.0 公眾領域），經由 [@thyaguster](https://github.com/thyaguster) (MIT) 改編，提供手把與鍵盤圖示。

## 授權條款

GPL-3.0-or-later。與遊戲版權持有者無任何關聯。本儲存庫不包含任何遊戲檔案、素材、存檔或專有 SDK 二進位檔。詳情請見 [LICENSE](../../LICENSE)。
