<p align="center">
  <img src="https://raw.githubusercontent.com/0xAuro/NativeFirstPerson/refs/heads/main/assets/icon.png" alt="Logo NativeFirstPerson" width="100">
</p>

<h1 align="center">NativeFirstPerson</h1>

<p align="center">
  Plugin <a href="https://github.com/letilav0/VISE">VISE</a> autonome qui active le basculement natif en vue à la première personne et un champ de vision horizontal indépendant à pied et en véhicule. Chaque option se met à jour en direct depuis le menu Pause.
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
  <a href="../../README.md">English</a> | <strong>Français</strong> | <a href="README.de.md">Deutsch</a> | <a href="README.it.md">Italiano</a> | <a href="README.es.md">Español</a> | <a href="README.pt.md">Português</a> | <a href="README.pl.md">Polski</a><br>
  <a href="README.ru.md">Русский</a> | <a href="README.ko.md">한국어</a> | <a href="README.ja.md">日本語</a> | <a href="README.zh.md">简体中文</a> | <a href="README.zh-tw.md">繁體中文</a> | <a href="README.tr.md">Türkçe</a>
</p>

## Installation

Nécessite Windows 10 ou 11 x64 et [VISE](https://github.com/letilav0/VISE) `v1.2.0+` recommandé, ou `v0.9.10+` minimum.

1. Téléchargez `NativeFirstPerson-vX.Y.Z.zip` depuis la page [Releases](https://github.com/0xAuro/NativeFirstPerson/releases).
2. Extrayez `NativeFirstPerson.asi` et `NativeFirstPerson.ini` dans votre dossier `plugins/`.
3. En jeu, ouvrez le menu caméra à la manette et appuyez sur **Y** sur l'invite **First Person**, ou ouvrez le menu Pause, VISE Plugins, Native First Person pour régler le FOV en direct.

## Fonctionnalités

### Basculement en caméra première personne

Ajoute l'invite native **First Person** au menu caméra de la manette en jeu afin de passer de la première à la troisième personne à tout moment.

- **Chaînage propre des hooks.** Coexiste sans conflit avec d'autres mods de caméra ou hooks de l'hôte, et revient à la troisième personne à chaque lancement sans modifier les fichiers de sauvegarde.
- **Vérifications de sécurité intégrées.** Vérifie les octets cibles avant de s'attacher et se désactive automatiquement sur les versions non prises en charge.

<p align="center">
  <img src="../../assets/camera-menu-prompt.jpg" alt="Menu caméra en jeu à la manette affichant l'invite Y First Person" width="100%"><br>
  <sub><b>Menu caméra en jeu.</b> Ouvrez le menu caméra à la manette et appuyez sur Y pour basculer entre la première et la troisième personne.</sub>
</p>

---

### FOV horizontal indépendant

Réglez le champ de vision horizontal en 16:9 séparément pour quatre vues : à pied en première personne, en véhicule en première personne, à pied en troisième personne et en véhicule en troisième personne.

- **Plage standard et étendue.** Les curseurs couvrent par défaut de 70 à 120 degrés (90 degrés en première personne, caméra du jeu inchangée en troisième personne). Activez **Unlock Upper FOV Cap** dans les paramètres pour étendre chaque curseur jusqu'à 150 degrés.
- **Synchronisation F10 en direct.** Sur les hôtes compatibles disposant d'un menu image F10, modifier le curseur FOV première personne de F10 met à jour en direct les deux vues première personne sans écraser les autres réglages de `NativeFirstPerson.ini`.

<div align="center">
<table>
  <tr>
    <td align="center" width="50%">
      <img src="../../assets/settings-menu.png" alt="Onglet Camera de Native First Person dans le menu Pause avec les curseurs FOV à pied et en véhicule" width="100%"><br>
      <sub><b>Onglet Camera.</b> Définissez un FOV horizontal indépendant à pied et en véhicule, en première et en troisième personne.</sub>
    </td>
    <td align="center" width="50%">
      <img src="../../assets/settings-options.png" alt="Onglet Options de Native First Person avec Unlock Upper FOV Cap et Update Alerts" width="100%"><br>
      <sub><b>Onglet Options.</b> Étendez la limite supérieure du FOV à 150 degrés et activez ou désactivez les alertes de mise à jour au démarrage.</sub>
    </td>
  </tr>
</table>
</div>

---

### Paramètres en direct et commandes

- **Toutes les entrées.** Prend en charge la manette, le clavier et la souris dans la page des paramètres avec les icônes de boutons correspondantes.
- **Synchronisation INI en direct.** Les modifications dans le menu Pause s'appliquent immédiatement et s'enregistrent dans `NativeFirstPerson.ini`. Les modifications manuelles du fichier INI se rechargent également à chaud en cours de partie.
- **Alertes de mise à jour.** Notifications facultatives au démarrage lorsqu'une nouvelle version de NativeFirstPerson ou de VISE est disponible.

## Paramètres en jeu

Toutes les options se trouvent dans 2 onglets du menu Pause sous Pause Menu, VISE Plugins, Native First Person sur VISE `v1.2.0+` (avec un panneau de secours intégré sur les versions plus anciennes VISE ABI 1.5+). Les changements prennent effet immédiatement et sont enregistrés dans `NativeFirstPerson.ini`.

| Onglet | Options | Clés INI |
| :--- | :--- | :--- |
| Camera | Custom On-Foot FOV, On-Foot FOV, Custom In-Vehicle FOV, In-Vehicle FOV, Custom Third-Person FOV, Third-Person FOV, Custom Vehicle Third-Person FOV, Vehicle Third-Person FOV | `fov_on_foot`, `fov_in_vehicle`, `fov_third_person`, `fov_third_person_vehicle` |
| Options | Unlock Upper FOV Cap (70 à 150 degrés), Update Alerts | `unlock_fov_cap`, `check_updates` |

> [!NOTE]
> Les modifications manuelles de `NativeFirstPerson.ini` sont rechargées à chaud pendant que le jeu tourne, y compris `warn_outdated_vise` et `pause_menu` pour activer ou désactiver l'alerte VISE obsolète ou l'entrée du menu Pause. Toutes les clés sont listées dans [NativeFirstPerson.ini.example](../../NativeFirstPerson.ini.example). Les journaux sont écrits dans `NativeFirstPerson.log` à côté du plugin.

## Versions

Consultez [CHANGELOG.md](../../CHANGELOG.md) pour l'historique complet des versions.

## Compiler depuis les sources ![Static Badge](https://img.shields.io/badge/Devs-o?color=purple)

Nécessite [Rust](https://www.rust-lang.org/) via [`rust-toolchain.toml`](../../rust-toolchain.toml).

```powershell
git clone https://github.com/0xAuro/NativeFirstPerson.git
cd NativeFirstPerson
cargo build --release --locked
```

Renommez `target\release\NativeFirstPerson.dll` en `NativeFirstPerson.asi`, copiez `NativeFirstPerson.ini.example` en `NativeFirstPerson.ini`, puis placez les deux fichiers dans `plugins/`.

## Crédits

NativeFirstPerson s'appuie sur les projets open source suivants :

- Plugin NativeFirstPerson, interface du menu Pause et synchronisation du FOV par [@0xAuro](https://github.com/0xAuro).
- Recherches initiales sur la caméra première personne et l'invite par [@reqlay](https://github.com/reqlay).
- [VISE](https://github.com/letilav0/VISE) (MIT) pour le chargeur de plugins hôte et l'API de pages GameUI.
- [Kenney Input Prompts](https://kenney.nl/assets/input-prompts) (CC0 1.0 Domaine public), adaptés via [@thyaguster](https://github.com/thyaguster) (MIT), pour les icônes manette et clavier.

## Licence

GPL-3.0-or-later. Non affilié au détenteur des droits du jeu. Ce dépôt ne contient aucun fichier de jeu, ressource, sauvegarde ou binaire SDK propriétaire. Voir [LICENSE](../../LICENSE).
