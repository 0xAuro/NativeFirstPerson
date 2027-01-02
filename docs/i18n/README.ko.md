<p align="center">
  <img src="https://raw.githubusercontent.com/0xAuro/NativeFirstPerson/refs/heads/main/assets/icon.png" alt="NativeFirstPerson 로고" width="100">
</p>

<h1 align="center">NativeFirstPerson</h1>

<p align="center">
  기본 1인칭 카메라 전환과 도보 및 차량 시점별 독립 수평 시야각(FOV)을 지원하는 독립형 <a href="https://github.com/letilav0/VISE">VISE</a> 플러그인입니다. 모든 옵션은 일시 정지 메뉴에서 실시간으로 반영됩니다.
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
  <a href="README.ru.md">Русский</a> | <strong>한국어</strong> | <a href="README.ja.md">日本語</a> | <a href="README.zh.md">简体中文</a> | <a href="README.zh-tw.md">繁體中文</a> | <a href="README.tr.md">Türkçe</a>
</p>

## 설치 방법

Windows 10 또는 11 x64 및 [VISE](https://github.com/letilav0/VISE) `v1.2.0+` 권장(최소 `v0.9.10+`)이 필요합니다.

1. [Releases](https://github.com/0xAuro/NativeFirstPerson/releases)에서 `NativeFirstPerson-vX.Y.Z.zip`을 다운로드합니다.
2. `NativeFirstPerson.asi`와 `NativeFirstPerson.ini`를 `plugins/` 폴더에 압축 해제합니다.
3. 게임 내에서 게임패드로 카메라 메뉴를 열어 **First Person** 프롬프트에서 **Y**를 누르거나, 일시 정지 메뉴 > VISE Plugins > Native First Person에서 FOV를 실시간으로 조절합니다.

## 주요 기능

### 1인칭 카메라 전환

게임 내 게임패드 카메라 메뉴에 기본 **First Person** 프롬프트를 추가하여 언제든지 1인칭과 3인칭 시점을 전환할 수 있습니다.

- **깔끔한 훅 체이닝.** 다른 카메라 모드나 호스트 훅과 충돌하지 않고 함께 동작하며, 세이브 파일을 건드리지 않고 매 실행 시 3인칭으로 초기화됩니다.
- **내장 안전 검사.** 연결 전에 대상 바이트를 확인하고 지원되지 않는 빌드에서는 자동으로 비활성화됩니다.

<p align="center">
  <img src="../../assets/camera-menu-prompt.jpg" alt="First Person Y 프롬프트가 표시된 게임 내 게임패드 카메라 메뉴" width="100%"><br>
  <sub><b>게임 내 카메라 메뉴.</b> 게임패드로 카메라 메뉴를 열고 Y를 눌러 1인칭과 3인칭을 전환합니다.</sub>
</p>

---

### 독립 수평 FOV

도보 1인칭, 차량 1인칭, 도보 3인칭, 차량 3인칭의 네 가지 카메라 슬롯에 대해 16:9 기준 수평 시야각을 각각 설정할 수 있습니다.

- **기본 및 확장 범위.** 슬라이더는 기본적으로 70도에서 120도까지 지원합니다(1인칭은 90도, 3인칭은 기본 게임 카메라 유지). 설정에서 **Unlock Upper FOV Cap**을 켜면 모든 슬라이더가 150도까지 확장됩니다.
- **실시간 F10 동기화.** F10 화면 메뉴를 지원하는 호스트에서는 F10 1인칭 FOV 슬라이더를 변경하면 `NativeFirstPerson.ini`의 다른 항목을 덮어쓰지 않고 두 1인칭 슬롯에 즉시 반영됩니다.

<div align="center">
<table>
  <tr>
    <td align="center" width="50%">
      <img src="../../assets/settings-menu.png" alt="도보 및 차량 FOV 슬라이더가 있는 일시 정지 메뉴의 Native First Person Camera 탭" width="100%"><br>
      <sub><b>Camera 탭.</b> 1인칭과 3인칭의 도보 및 차량 시점별 수평 FOV를 따로 설정합니다.</sub>
    </td>
    <td align="center" width="50%">
      <img src="../../assets/settings-options.png" alt="Unlock Upper FOV Cap 및 Update Alerts가 있는 Native First Person Options 탭" width="100%"><br>
      <sub><b>Options 탭.</b> 최대 FOV 상한을 150도로 확장하고 시작 시 업데이트 알림을 켜거나 끌 수 있습니다.</sub>
    </td>
  </tr>
</table>
</div>

---

### 실시간 설정 및 입력

- **모든 입력 장치 지원.** 설정 화면에서 컨트롤러, 키보드, 마우스를 모두 지원하며 입력에 맞는 버튼 아이콘을 표시합니다.
- **실시간 INI 동기화.** 일시 정지 메뉴에서 변경한 내용은 즉시 적용되어 `NativeFirstPerson.ini`에 저장됩니다. INI 파일을 직접 수정해도 플레이 중에 바로 다시 불러옵니다.
- **업데이트 알림.** NativeFirstPerson 또는 VISE의 새 버전이 출시되면 시작 시 선택적으로 알림을 표시합니다.

## 게임 내 설정

VISE `v1.2.0+`에서는 일시 정지 메뉴 > VISE Plugins > Native First Person 아래 2개의 탭에서 모든 옵션을 사용할 수 있습니다(이전 VISE ABI 1.5+ 빌드에서는 내장 대체 패널 제공). 변경 사항은 즉시 적용되며 `NativeFirstPerson.ini`에 저장됩니다.

| 탭 | 옵션 | INI 키 |
| :--- | :--- | :--- |
| Camera | Custom On-Foot FOV, On-Foot FOV, Custom In-Vehicle FOV, In-Vehicle FOV, Custom Third-Person FOV, Third-Person FOV, Custom Vehicle Third-Person FOV, Vehicle Third-Person FOV | `fov_on_foot`, `fov_in_vehicle`, `fov_third_person`, `fov_third_person_vehicle` |
| Options | Unlock Upper FOV Cap (70~150도), Update Alerts | `unlock_fov_cap`, `check_updates` |

> [!NOTE]
> 게임 실행 중 `NativeFirstPerson.ini`를 직접 수정하면 즉시 반영되며, 구버전 VISE 알림이나 일시 정지 메뉴 항목을 켜고 끄는 `warn_outdated_vise` 및 `pause_menu`도 포함됩니다. 전체 키 목록은 [NativeFirstPerson.ini.example](../../NativeFirstPerson.ini.example)에서 확인할 수 있습니다. 로그는 플러그인 옆의 `NativeFirstPerson.log`에 기록됩니다.

## 릴리스

전체 변경 이력은 [CHANGELOG.md](../../CHANGELOG.md)를 참고하세요.

## 소스에서 빌드 ![Static Badge](https://img.shields.io/badge/Devs-o?color=purple)

[`rust-toolchain.toml`](../../rust-toolchain.toml)에 지정된 [Rust](https://www.rust-lang.org/)가 필요합니다.

```powershell
git clone https://github.com/0xAuro/NativeFirstPerson.git
cd NativeFirstPerson
cargo build --release --locked
```

`target\release\NativeFirstPerson.dll`의 이름을 `NativeFirstPerson.asi`로 바꾸고 `NativeFirstPerson.ini.example`을 `NativeFirstPerson.ini`로 복사한 뒤 두 파일을 `plugins/`에 넣으세요.

## 크레딧

NativeFirstPerson은 다음 오픈소스 프로젝트를 기반으로 합니다.

- NativeFirstPerson 플러그인, 일시 정지 메뉴 UI 및 FOV 동기화: [@0xAuro](https://github.com/0xAuro)
- 초기 1인칭 카메라 및 프롬프트 연구: [@reqlay](https://github.com/reqlay)
- 호스트 플러그인 로더 및 GameUI 페이지 API: [VISE](https://github.com/letilav0/VISE) (MIT)
- 컨트롤러 및 키보드 아이콘: [Kenney Input Prompts](https://kenney.nl/assets/input-prompts) (CC0 1.0 Public Domain), [@thyaguster](https://github.com/thyaguster) (MIT)를 통해 적용

## 라이선스

GPL-3.0-or-later. 게임 권리 보유자와 무관합니다. 이 저장소에는 게임 파일, 에셋, 세이브 데이터 또는 독점 SDK 바이너리가 포함되어 있지 않습니다. 자세한 내용은 [LICENSE](../../LICENSE)를 참고하세요.
