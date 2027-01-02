<p align="center">
  <img src="https://raw.githubusercontent.com/0xAuro/NativeFirstPerson/refs/heads/main/assets/icon.png" alt="Logo NativeFirstPerson" width="100">
</p>

<h1 align="center">NativeFirstPerson</h1>

<p align="center">
  Plugin <a href="https://github.com/letilav0/VISE">VISE</a> autonomo che abilita il passaggio nativo alla visuale in prima persona e un FOV orizzontale indipendente a piedi e in veicolo. Ogni opzione si aggiorna in tempo reale dal menu Pausa.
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
  <a href="../../README.md">English</a> | <a href="README.fr.md">Français</a> | <a href="README.de.md">Deutsch</a> | <strong>Italiano</strong> | <a href="README.es.md">Español</a> | <a href="README.pt.md">Português</a> | <a href="README.pl.md">Polski</a><br>
  <a href="README.ru.md">Русский</a> | <a href="README.ko.md">한국어</a> | <a href="README.ja.md">日本語</a> | <a href="README.zh.md">简体中文</a> | <a href="README.zh-tw.md">繁體中文</a> | <a href="README.tr.md">Türkçe</a>
</p>

## Installazione

Richiede Windows 10 o 11 x64 e [VISE](https://github.com/letilav0/VISE) `v1.2.0+` consigliato, oppure `v0.9.10+` minimo.

1. Scarica `NativeFirstPerson-vX.Y.Z.zip` da [Releases](https://github.com/0xAuro/NativeFirstPerson/releases).
2. Estrai `NativeFirstPerson.asi` e `NativeFirstPerson.ini` nella cartella `plugins/`.
3. In gioco, apri il menu telecamera con il controller e premi **Y** sul comando **First Person**, oppure apri Menu Pausa, VISE Plugins, Native First Person per regolare il FOV in tempo reale.

## Funzionalità

### Cambio telecamera in prima persona

Aggiunge il comando nativo **First Person** al menu telecamera del controller in gioco, permettendoti di passare tra prima e terza persona in qualsiasi momento.

- **Concatenazione pulita degli hook.** Funziona senza conflitti accanto ad altre mod di telecamera o hook dell'host e torna in terza persona a ogni avvio senza modificare i file di salvataggio.
- **Controlli di sicurezza integrati.** Verifica i byte di destinazione prima di collegarsi e si disattiva automaticamente sulle build non supportate.

<p align="center">
  <img src="../../assets/camera-menu-prompt.jpg" alt="Menu telecamera in gioco su controller con il comando Y First Person" width="100%"><br>
  <sub><b>Menu telecamera in gioco.</b> Apri il menu telecamera con il controller e premi Y per passare tra prima e terza persona.</sub>
</p>

---

### FOV orizzontale indipendente

Regola il campo visivo orizzontale in 16:9 separatamente per quattro visuali: a piedi in prima persona, in veicolo in prima persona, a piedi in terza persona e in veicolo in terza persona.

- **Intervallo standard e sbloccato.** Gli slider coprono da 70 a 120 gradi per impostazione predefinita (90 gradi in prima persona, telecamera originale del gioco in terza persona). Attiva **Unlock Upper FOV Cap** nelle opzioni per estendere ogni slider fino a 150 gradi.
- **Sincronizzazione F10 in tempo reale.** Sugli host compatibili dotati di menu immagine F10, modificare lo slider FOV in prima persona di F10 aggiorna in tempo reale entrambe le visuali in prima persona senza sovrascrivere gli altri valori in `NativeFirstPerson.ini`.

<div align="center">
<table>
  <tr>
    <td align="center" width="50%">
      <img src="../../assets/settings-menu.png" alt="Scheda Camera di Native First Person nel menu Pausa con gli slider FOV a piedi e in veicolo" width="100%"><br>
      <sub><b>Scheda Camera.</b> Imposta un FOV orizzontale indipendente per le visuali a piedi e in veicolo, in prima e terza persona.</sub>
    </td>
    <td align="center" width="50%">
      <img src="../../assets/settings-options.png" alt="Scheda Options di Native First Person con Unlock Upper FOV Cap e Update Alerts" width="100%"><br>
      <sub><b>Scheda Options.</b> Estendi il limite massimo del FOV a 150 gradi e attiva o disattiva gli avvisi di aggiornamento all'avvio.</sub>
    </td>
  </tr>
</table>
</div>

---

### Impostazioni in tempo reale e controlli

- **Qualsiasi input.** Supporta controller, tastiera e mouse nella pagina delle impostazioni con icone dei tasti coerenti.
- **Sincronizzazione INI in tempo reale.** Le modifiche dal menu Pausa si applicano subito e vengono salvate in `NativeFirstPerson.ini`. Anche le modifiche manuali al file INI si ricaricano al volo durante la partita.
- **Avvisi di aggiornamento.** Notifiche opzionali all'avvio quando è disponibile una nuova versione di NativeFirstPerson o VISE.

## Impostazioni in gioco

Tutte le opzioni sono organizzate in 2 schede del menu Pausa sotto Pause Menu, VISE Plugins, Native First Person su VISE `v1.2.0+` (con un pannello di fallback integrato sulle build VISE ABI 1.5+ meno recenti). Le modifiche hanno effetto immediato e vengono salvate in `NativeFirstPerson.ini`.

| Scheda | Opzioni | Chiavi INI |
| :--- | :--- | :--- |
| Camera | Custom On-Foot FOV, On-Foot FOV, Custom In-Vehicle FOV, In-Vehicle FOV, Custom Third-Person FOV, Third-Person FOV, Custom Vehicle Third-Person FOV, Vehicle Third-Person FOV | `fov_on_foot`, `fov_in_vehicle`, `fov_third_person`, `fov_third_person_vehicle` |
| Options | Unlock Upper FOV Cap (da 70 a 150 gradi), Update Alerts | `unlock_fov_cap`, `check_updates` |

> [!NOTE]
> Le modifiche manuali a `NativeFirstPerson.ini` si ricaricano al volo mentre il gioco è in esecuzione, incluse `warn_outdated_vise` e `pause_menu` per attivare o disattivare l'avviso di VISE obsoleto o la voce nel menu Pausa. Tutte le chiavi sono elencate in [NativeFirstPerson.ini.example](../../NativeFirstPerson.ini.example). I log vengono salvati in `NativeFirstPerson.log` accanto al plugin.

## Versioni

Consulta [CHANGELOG.md](../../CHANGELOG.md) per la cronologia completa delle versioni.

## Compilazione dal codice sorgente ![Static Badge](https://img.shields.io/badge/Devs-o?color=purple)

Richiede [Rust](https://www.rust-lang.org/) tramite [`rust-toolchain.toml`](../../rust-toolchain.toml).

```powershell
git clone https://github.com/0xAuro/NativeFirstPerson.git
cd NativeFirstPerson
cargo build --release --locked
```

Rinomina `target\release\NativeFirstPerson.dll` in `NativeFirstPerson.asi`, copia `NativeFirstPerson.ini.example` in `NativeFirstPerson.ini` e posiziona entrambi i file in `plugins/`.

## Crediti

NativeFirstPerson si basa su questi progetti open source:

- Plugin NativeFirstPerson, interfaccia del menu Pausa e sincronizzazione FOV di [@0xAuro](https://github.com/0xAuro).
- Ricerca originale sulla telecamera in prima persona e sul comando di [@reqlay](https://github.com/reqlay).
- [VISE](https://github.com/letilav0/VISE) (MIT) per il caricatore di plugin host e l'API delle pagine GameUI.
- [Kenney Input Prompts](https://kenney.nl/assets/input-prompts) (CC0 1.0 Pubblico dominio), adattati tramite [@thyaguster](https://github.com/thyaguster) (MIT), per le icone di controller e tastiera.

## Licenza

GPL-3.0-or-later. Non affiliato al titolare dei diritti del gioco. Questo repository non distribuisce file di gioco, asset, salvataggi o binari SDK proprietari. Vedi [LICENSE](../../LICENSE).
