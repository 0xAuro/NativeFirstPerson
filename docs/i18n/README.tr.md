<p align="center">
  <img src="https://raw.githubusercontent.com/0xAuro/NativeFirstPerson/refs/heads/main/assets/icon.png" alt="NativeFirstPerson Logosu" width="100">
</p>

<h1 align="center">NativeFirstPerson</h1>

<p align="center">
  Yerleşik birinci şahıs kamera geçişini ve yaya ile araç görünümleri için bağımsız yatay görüş alanını (FOV) etkinleştiren bağımsız <a href="https://github.com/letilav0/VISE">VISE</a> eklentisi. Tüm seçenekler Duraklatma Menüsünden anlık olarak güncellenir.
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
  <a href="README.ru.md">Русский</a> | <a href="README.ko.md">한국어</a> | <a href="README.ja.md">日本語</a> | <a href="README.zh.md">简体中文</a> | <a href="README.zh-tw.md">繁體中文</a> | <strong>Türkçe</strong>
</p>

## Kurulum

Windows 10 veya 11 x64 ve [VISE](https://github.com/letilav0/VISE) `v1.2.0+` (önerilen) veya en az `v0.9.10+` gerektirir.

1. [Releases](https://github.com/0xAuro/NativeFirstPerson/releases) sayfasından `NativeFirstPerson-vX.Y.Z.zip` dosyasını indirin.
2. `NativeFirstPerson.asi` ve `NativeFirstPerson.ini` dosyalarını `plugins/` klasörüne çıkarın.
3. Oyun içinde kontrolcüden kamera menüsünü açıp **First Person** isteminde **Y** tuşuna basın veya FOV değerini anlık ayarlamak için Duraklatma Menüsü, VISE Plugins, Native First Person yolunu izleyin.

## Özellikler

### Birinci şahıs kamera geçişi

Oyun içi kontrolcü kamera menüsüne yerleşik **First Person** istemini ekler; böylece istediğiniz zaman birinci ve üçüncü şahıs arasında geçiş yapabilirsiniz.

- **Temiz hook zincirleme.** Diğer kamera modları veya host hook'larıyla çakışmadan birlikte çalışır ve kayıt dosyalarını değiştirmeden her açılışta üçüncü şahıs kameraya döner.
- **Yerleşik güvenlik kontrolleri.** Bağlanmadan önce hedef baytları doğrular ve desteklenmeyen sürümlerde kendini otomatik olarak devre dışı bırakır.

<p align="center">
  <img src="../../assets/camera-menu-prompt.jpg" alt="First Person Y istemini gösteren oyun içi kontrolcü kamera menüsü" width="100%"><br>
  <sub><b>Oyun içi kamera menüsü.</b> Kontrolcüde kamera menüsünü açın ve birinci ile üçüncü şahıs arasında geçmek için Y tuşuna basın.</sub>
</p>

---

### Bağımsız yatay FOV

16:9 yatay görüş alanını dört kamera yuvası için ayrı ayrı ayarlayın: yaya birinci şahıs, araç içi birinci şahıs, yaya üçüncü şahıs ve araç içi üçüncü şahıs.

- **Standart ve genişletilmiş aralık.** Kaydırıcılar varsayılan olarak 70 ile 120 derece arasındadır (birinci şahıs için 90 derece, üçüncü şahıs için oyunun kendi kamerası). Tüm kaydırıcıları 150 dereceye kadar genişletmek için ayarlarda **Unlock Upper FOV Cap** seçeneğini açın.
- **Anlık F10 senkronizasyonu.** F10 görüntü menüsüne sahip uyumlu host'larda, F10 birinci şahıs FOV kaydırıcısını değiştirmek `NativeFirstPerson.ini` içindeki diğer ayarları ezmeden her iki birinci şahıs yuvasını anlık olarak günceller.

<div align="center">
<table>
  <tr>
    <td align="center" width="50%">
      <img src="../../assets/settings-menu.png" alt="Duraklatma Menüsünde yaya ve araç FOV kaydırıcılarını gösteren Native First Person Camera sekmesi" width="100%"><br>
      <sub><b>Camera sekmesi.</b> Birinci ve üçüncü şahısta yaya ve araç görünümleri için bağımsız yatay FOV belirleyin.</sub>
    </td>
    <td align="center" width="50%">
      <img src="../../assets/settings-options.png" alt="Unlock Upper FOV Cap ve Update Alerts seçeneklerini gösteren Native First Person Options sekmesi" width="100%"><br>
      <sub><b>Options sekmesi.</b> Üst FOV sınırını 150 dereceye çıkarın ve başlangıç güncelleme bildirimlerini açıp kapatın.</sub>
    </td>
  </tr>
</table>
</div>

---

### Anlık ayarlar ve giriş desteği

- **Her türlü giriş.** Ayarlar sayfasında kontrolcü, klavye ve fareyi uyumlu tuş simgeleriyle destekler.
- **Anlık INI senkronizasyonu.** Duraklatma Menüsündeki değişiklikler anında uygulanır ve `NativeFirstPerson.ini` dosyasına kaydedilir. INI dosyasında elle yapılan düzenlemeler de oyun sırasında otomatik olarak yeniden yüklenir.
- **Güncelleme bildirimleri.** Yeni bir NativeFirstPerson veya VISE sürümü çıktığında başlangıçta isteğe bağlı bildirim gösterir.

## Oyun içi ayarlar

Tüm seçenekler VISE `v1.2.0+` üzerinde Duraklatma Menüsü, VISE Plugins, Native First Person altında 2 sekmede yer alır (daha eski VISE ABI 1.5+ sürümlerinde yerleşik yedek panel bulunur). Değişiklikler anında etkili olur ve `NativeFirstPerson.ini` dosyasına kaydedilir.

| Sekme | Seçenekler | INI anahtarları |
| :--- | :--- | :--- |
| Camera | Custom On-Foot FOV, On-Foot FOV, Custom In-Vehicle FOV, In-Vehicle FOV, Custom Third-Person FOV, Third-Person FOV, Custom Vehicle Third-Person FOV, Vehicle Third-Person FOV | `fov_on_foot`, `fov_in_vehicle`, `fov_third_person`, `fov_third_person_vehicle` |
| Options | Unlock Upper FOV Cap (70 - 150 derece), Update Alerts | `unlock_fov_cap`, `check_updates` |

> [!NOTE]
> `NativeFirstPerson.ini` üzerinde elle yapılan değişiklikler oyun çalışırken yeniden yüklenir; eski VISE uyarısını veya Duraklatma Menüsü girişini açıp kapatan `warn_outdated_vise` ve `pause_menu` anahtarları da buna dahildir. Tüm anahtarlar [NativeFirstPerson.ini.example](../../NativeFirstPerson.ini.example) dosyasında listelenmiştir. Günlükler eklentinin yanındaki `NativeFirstPerson.log` dosyasına yazılır.

## Sürümler

Tam sürüm geçmişi için [CHANGELOG.md](../../CHANGELOG.md) dosyasına bakın.

## Kaynaktan derleme ![Static Badge](https://img.shields.io/badge/Devs-o?color=purple)

[`rust-toolchain.toml`](../../rust-toolchain.toml) üzerinden [Rust](https://www.rust-lang.org/) gerektirir.

```powershell
git clone https://github.com/0xAuro/NativeFirstPerson.git
cd NativeFirstPerson
cargo build --release --locked
```

`target\release\NativeFirstPerson.dll` dosyasını `NativeFirstPerson.asi` olarak yeniden adlandırın, `NativeFirstPerson.ini.example` dosyasını `NativeFirstPerson.ini` olarak kopyalayın ve ikisini de `plugins/` klasörüne yerleştirin.

## Emeği geçenler

NativeFirstPerson şu açık kaynak projeler üzerine kuruludur:

- NativeFirstPerson eklentisi, Duraklatma Menüsü arayüzü ve FOV senkronizasyonu: [@0xAuro](https://github.com/0xAuro).
- Özgün birinci şahıs kamera ve istem araştırması: [@reqlay](https://github.com/reqlay).
- Host eklenti yükleyicisi ve GameUI sayfa API'si için [VISE](https://github.com/letilav0/VISE) (MIT).
- Kontrolcü ve klavye simgeleri için [@thyaguster](https://github.com/thyaguster) (MIT) aracılığıyla uyarlanan [Kenney Input Prompts](https://kenney.nl/assets/input-prompts) (CC0 1.0 Kamu Malı).

## Lisans

GPL-3.0-or-later. Oyunun hak sahibiyle hiçbir bağlantısı yoktur. Bu depo herhangi bir oyun dosyası, varlık, kayıt dosyası veya tescilli SDK ikili dosyası içermez. Ayrıntılar için [LICENSE](../../LICENSE) dosyasına bakın.
