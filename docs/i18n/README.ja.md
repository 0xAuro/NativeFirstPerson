<p align="center">
  <img src="https://raw.githubusercontent.com/0xAuro/NativeFirstPerson/refs/heads/main/assets/icon.png" alt="NativeFirstPerson ロゴ" width="100">
</p>

<h1 align="center">NativeFirstPerson</h1>

<p align="center">
  ネイティブの一人称カメラ切替と、徒歩時・乗り物時それぞれ独立した水平FOVを有効にするスタンドアロン <a href="https://github.com/letilav0/VISE">VISE</a> プラグインです。すべての設定はポーズメニューからリアルタイムに反映されます。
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
  <a href="README.ru.md">Русский</a> | <a href="README.ko.md">한국어</a> | <strong>日本語</strong> | <a href="README.zh.md">简体中文</a> | <a href="README.zh-tw.md">繁體中文</a> | <a href="README.tr.md">Türkçe</a>
</p>

## インストール

Windows 10 または 11 x64 と [VISE](https://github.com/letilav0/VISE) `v1.2.0+`（推奨）または最低 `v0.9.10+` が必要です。

1. [Releases](https://github.com/0xAuro/NativeFirstPerson/releases) から `NativeFirstPerson-vX.Y.Z.zip` をダウンロードします。
2. `NativeFirstPerson.asi` と `NativeFirstPerson.ini` を `plugins/` フォルダに展開します。
3. ゲーム内でゲームパッドのカメラメニューを開き、**First Person** プロンプトで **Y** を押すか、ポーズメニュー > VISE Plugins > Native First Person からFOVをリアルタイム調整します。

## 機能

### 一人称カメラ切替

ゲーム内のゲームパッド用カメラメニューにネイティブの **First Person** プロンプトを追加し、いつでも一人称と三人称を切り替えられます。

- **安全なフック連携。** 他のカメラModやホストフックと競合せず共存でき、セーブデータを変更することなく起動ごとに三人称へリセットされます。
- **組み込みの安全チェック。** アタッチ前に対象バイトを検証し、未対応ビルドでは自動的に無効化されます。

<p align="center">
  <img src="../../assets/camera-menu-prompt.jpg" alt="First Person の Y プロンプトが表示されたゲーム内ゲームパッドのカメラメニュー" width="100%"><br>
  <sub><b>ゲーム内カメラメニュー。</b> ゲームパッドでカメラメニューを開き、Y を押して一人称と三人称を切り替えます。</sub>
</p>

---

### 独立した水平FOV

16:9基準の水平視野角を、徒歩・一人称、乗り物・一人称、徒歩・三人称、乗り物・三人称の4スロットで個別に調整できます。

- **標準範囲と上限解放。** スライダーのデフォルト範囲は 70〜120 度です（一人称は 90 度、三人称はゲーム標準カメラのまま）。設定で **Unlock Upper FOV Cap** を有効にすると、すべてのスライダーを 150 度まで拡張できます。
- **F10 リアルタイム同期。** F10 ピクチャーメニューを備えた対応ホストでは、F10 の一人称FOVスライダーを変更すると、`NativeFirstPerson.ini` の他の項目を上書きせずに両方の一人称スロットへ即時反映されます。

<div align="center">
<table>
  <tr>
    <td align="center" width="50%">
      <img src="../../assets/settings-menu.png" alt="徒歩および乗り物FOVスライダーを備えたポーズメニューの Native First Person Camera タブ" width="100%"><br>
      <sub><b>Camera タブ。</b> 一人称・三人称それぞれについて、徒歩時と乗り物時の水平FOVを個別に設定します。</sub>
    </td>
    <td align="center" width="50%">
      <img src="../../assets/settings-options.png" alt="Unlock Upper FOV Cap と Update Alerts を備えた Native First Person Options タブ" width="100%"><br>
      <sub><b>Options タブ。</b> FOV上限を 150 度まで拡張し、起動時のアップデート通知を切り替えられます。</sub>
    </td>
  </tr>
</table>
</div>

---

### リアルタイム設定と入力対応

- **あらゆる入力に対応。** 設定ページではコントローラー、キーボード、マウスに対応し、入力に合わせたボタンアイコンを表示します。
- **INI リアルタイム同期。** ポーズメニューでの変更は即座に適用され、`NativeFirstPerson.ini` に保存されます。INI ファイルを手動で編集した場合もプレイ中に自動で再読み込みされます。
- **アップデート通知。** NativeFirstPerson または VISE の新しいリリースがある場合に、起動時にお知らせを表示できます（任意）。

## ゲーム内設定

VISE `v1.2.0+` では、ポーズメニュー > VISE Plugins > Native First Person 内の 2 つのタブにすべてのオプションがあります（古い VISE ABI 1.5+ ビルドでは組み込みのフォールバックパネルが表示されます）。変更は即座に反映され、`NativeFirstPerson.ini` に保存されます。

| タブ | オプション | INI キー |
| :--- | :--- | :--- |
| Camera | Custom On-Foot FOV, On-Foot FOV, Custom In-Vehicle FOV, In-Vehicle FOV, Custom Third-Person FOV, Third-Person FOV, Custom Vehicle Third-Person FOV, Vehicle Third-Person FOV | `fov_on_foot`, `fov_in_vehicle`, `fov_third_person`, `fov_third_person_vehicle` |
| Options | Unlock Upper FOV Cap（70〜150度）, Update Alerts | `unlock_fov_cap`, `check_updates` |

> [!NOTE]
> ゲーム実行中に `NativeFirstPerson.ini` を手動編集すると自動で再読み込みされます。古い VISE の通知を切り替える `warn_outdated_vise` やポーズメニュー項目を切り替える `pause_menu` も含まれます。すべてのキーは [NativeFirstPerson.ini.example](../../NativeFirstPerson.ini.example) に記載されています。ログはプラグインと同じ場所の `NativeFirstPerson.log` に出力されます。

## リリース

完全な変更履歴は [CHANGELOG.md](../../CHANGELOG.md) をご覧ください。

## ソースからビルド ![Static Badge](https://img.shields.io/badge/Devs-o?color=purple)

[`rust-toolchain.toml`](../../rust-toolchain.toml) で指定された [Rust](https://www.rust-lang.org/) が必要です。

```powershell
git clone https://github.com/0xAuro/NativeFirstPerson.git
cd NativeFirstPerson
cargo build --release --locked
```

`target\release\NativeFirstPerson.dll` を `NativeFirstPerson.asi` にリネームし、`NativeFirstPerson.ini.example` を `NativeFirstPerson.ini` としてコピーして、両方を `plugins/` に配置してください。

## クレジット

NativeFirstPerson は以下のオープンソースプロジェクトを活用しています。

- NativeFirstPerson プラグイン、ポーズメニュー UI、FOV 同期: [@0xAuro](https://github.com/0xAuro)
- 初期の一人称カメラおよびプロンプト調査: [@reqlay](https://github.com/reqlay)
- ホストプラグインローダーおよび GameUI ページ API: [VISE](https://github.com/letilav0/VISE) (MIT)
- コントローラー・キーボードアイコン: [Kenney Input Prompts](https://kenney.nl/assets/input-prompts)（CC0 1.0 パブリックドメイン）、[@thyaguster](https://github.com/thyaguster) (MIT) 経由で適用

## ライセンス

GPL-3.0-or-later。ゲームの権利者とは一切関係ありません。本リポジトリにはゲームファイル、アセット、セーブデータ、およびプロプライエタリな SDK バイナリは含まれていません。詳細は [LICENSE](../../LICENSE) を参照してください。
