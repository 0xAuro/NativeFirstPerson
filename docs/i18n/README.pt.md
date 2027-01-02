<p align="center">
  <img src="https://raw.githubusercontent.com/0xAuro/NativeFirstPerson/refs/heads/main/assets/icon.png" alt="Logotipo NativeFirstPerson" width="100">
</p>

<h1 align="center">NativeFirstPerson</h1>

<p align="center">
  Plugin <a href="https://github.com/letilav0/VISE">VISE</a> independente que ativa a alternância nativa da câmera em primeira pessoa e campo de visão (FOV) horizontal separado a pé e em veículos. Todas as opções são atualizadas ao vivo pelo Menu de Pausa.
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
  <a href="../../README.md">English</a> | <a href="README.fr.md">Français</a> | <a href="README.de.md">Deutsch</a> | <a href="README.it.md">Italiano</a> | <a href="README.es.md">Español</a> | <strong>Português</strong> | <a href="README.pl.md">Polski</a><br>
  <a href="README.ru.md">Русский</a> | <a href="README.ko.md">한국어</a> | <a href="README.ja.md">日本語</a> | <a href="README.zh.md">简体中文</a> | <a href="README.zh-tw.md">繁體中文</a> | <a href="README.tr.md">Türkçe</a>
</p>

## Instalação

Requer Windows 10 ou 11 x64 e [VISE](https://github.com/letilav0/VISE) `v1.2.0+` recomendado, ou `v0.9.10+` no mínimo.

1. Baixe `NativeFirstPerson-vX.Y.Z.zip` em [Releases](https://github.com/0xAuro/NativeFirstPerson/releases).
2. Extraia `NativeFirstPerson.asi` e `NativeFirstPerson.ini` para a pasta `plugins/`.
3. No jogo, abra o menu de câmera no controle e pressione **Y** no aviso **First Person**, ou abra Menu de Pausa, VISE Plugins, Native First Person para ajustar o FOV em tempo real.

## Recursos

### Alternância de câmera em primeira pessoa

Adiciona o aviso nativo **First Person** ao menu de câmera do controle no jogo para alternar entre primeira e terceira pessoa a qualquer momento.

- **Encadeamento limpo de hooks.** Funciona em conjunto com outros mods de câmera ou hooks do host sem conflitos e retorna à terceira pessoa a cada inicialização sem alterar arquivos de save.
- **Verificações de segurança integradas.** Valida os bytes de destino antes de aplicar o hook e se desativa automaticamente em builds não suportadas.

<p align="center">
  <img src="../../assets/camera-menu-prompt.jpg" alt="Menu de câmera no jogo pelo controle mostrando o aviso Y First Person" width="100%"><br>
  <sub><b>Menu de câmera no jogo.</b> Abra o menu de câmera no controle e pressione Y para alternar entre primeira e terceira pessoa.</sub>
</p>

---

### FOV horizontal independente

Ajuste o campo de visão horizontal em 16:9 separadamente para quatro câmeras: a pé em primeira pessoa, em veículo em primeira pessoa, a pé em terceira pessoa e em veículo em terceira pessoa.

- **Faixa padrão e estendida.** Os controles deslizantes vão de 70 a 120 graus por padrão (90 graus em primeira pessoa e câmera original do jogo em terceira pessoa). Ative **Unlock Upper FOV Cap** nas opções para estender cada controle até 150 graus.
- **Sincronização F10 ao vivo.** Em hosts compatíveis com menu de imagem F10, alterar o controle de FOV em primeira pessoa do F10 atualiza ao vivo as duas câmeras em primeira pessoa sem sobrescrever outras configurações de `NativeFirstPerson.ini`.

<div align="center">
<table>
  <tr>
    <td align="center" width="50%">
      <img src="../../assets/settings-menu.png" alt="Aba Camera do Native First Person no Menu de Pausa com controles de FOV a pé e em veículo" width="100%"><br>
      <sub><b>Aba Camera.</b> Defina um FOV horizontal independente para visões a pé e em veículo, em primeira e terceira pessoa.</sub>
    </td>
    <td align="center" width="50%">
      <img src="../../assets/settings-options.png" alt="Aba Options do Native First Person com Unlock Upper FOV Cap e Update Alerts" width="100%"><br>
      <sub><b>Aba Options.</b> Estenda o limite superior de FOV para 150 graus e ative ou desative os avisos de atualização ao iniciar.</sub>
    </td>
  </tr>
</table>
</div>

---

### Configurações ao vivo e entrada

- **Qualquer dispositivo.** Suporta controle, teclado e mouse na página de configurações com ícones de botões correspondentes.
- **Sincronização INI ao vivo.** Alterações no Menu de Pausa entram em vigor imediatamente e são salvas em `NativeFirstPerson.ini`. Edições manuais no INI também são recarregadas automaticamente durante o jogo.
- **Avisos de atualização.** Notificações opcionais na inicialização quando houver uma versão mais recente do NativeFirstPerson ou do VISE.

## Configurações no jogo

Todas as opções ficam em 2 abas no Menu de Pausa em Pause Menu, VISE Plugins, Native First Person no VISE `v1.2.0+` (com um painel alternativo integrado em builds mais antigas com VISE ABI 1.5+). As mudanças têm efeito imediato e são salvas em `NativeFirstPerson.ini`.

| Aba | Opções | Chaves INI |
| :--- | :--- | :--- |
| Camera | Custom On-Foot FOV, On-Foot FOV, Custom In-Vehicle FOV, In-Vehicle FOV, Custom Third-Person FOV, Third-Person FOV, Custom Vehicle Third-Person FOV, Vehicle Third-Person FOV | `fov_on_foot`, `fov_in_vehicle`, `fov_third_person`, `fov_third_person_vehicle` |
| Options | Unlock Upper FOV Cap (70 a 150 graus), Update Alerts | `unlock_fov_cap`, `check_updates` |

> [!NOTE]
> Edições manuais em `NativeFirstPerson.ini` são recarregadas com o jogo em execução, incluindo `warn_outdated_vise` e `pause_menu` para alternar o aviso de VISE desatualizado ou a entrada do Menu de Pausa. Todas as chaves estão listadas em [NativeFirstPerson.ini.example](../../NativeFirstPerson.ini.example). Os logs são gravados em `NativeFirstPerson.log` ao lado do plugin.

## Versões

Veja [CHANGELOG.md](../../CHANGELOG.md) para o histórico completo de lançamentos.

## Compilar a partir do código-fonte ![Static Badge](https://img.shields.io/badge/Devs-o?color=purple)

Requer [Rust](https://www.rust-lang.org/) via [`rust-toolchain.toml`](../../rust-toolchain.toml).

```powershell
git clone https://github.com/0xAuro/NativeFirstPerson.git
cd NativeFirstPerson
cargo build --release --locked
```

Renomeie `target\release\NativeFirstPerson.dll` para `NativeFirstPerson.asi`, copie `NativeFirstPerson.ini.example` para `NativeFirstPerson.ini` e coloque ambos em `plugins/`.

## Créditos

NativeFirstPerson se baseia nestes projetos de código aberto:

- Plugin NativeFirstPerson, interface do Menu de Pausa e sincronização de FOV por [@0xAuro](https://github.com/0xAuro).
- Pesquisa original da câmera em primeira pessoa e do aviso por [@reqlay](https://github.com/reqlay).
- [VISE](https://github.com/letilav0/VISE) (MIT) pelo carregador de plugins host e pela API de páginas GameUI.
- [Kenney Input Prompts](https://kenney.nl/assets/input-prompts) (CC0 1.0 Domínio Público), adaptados via [@thyaguster](https://github.com/thyaguster) (MIT), para ícones de controle e teclado.

## Licença

GPL-3.0-or-later. Sem afiliação com o detentor dos direitos do jogo. Este repositório não distribui arquivos do jogo, recursos, saves ou binários de SDK proprietários. Veja [LICENSE](../../LICENSE).
