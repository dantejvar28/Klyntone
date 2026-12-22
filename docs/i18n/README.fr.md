<div align="center">

<img src="../../packaging/icons/hicolor/128x128/apps/klyntone.png" alt="Logo Klyntone" width="128" />

# Klyntone

**Éditeur audio multipiste moderne et non destructif avec timeline vidéo intégrée et prise en charge des plugins VST3, VST2 et LV2.**

[![License: GPL-3.0](https://img.shields.io/badge/License-GPL--3.0--or--later-blue.svg)](../../LICENSE)
[![Platform: Linux · Windows](https://img.shields.io/badge/Platform-Linux%20%C2%B7%20Windows-lightgrey.svg)](#installation)
[![Languages: EN · FR · ES · 中文](https://img.shields.io/badge/Languages-EN%20%C2%B7%20FR%20%C2%B7%20ES%20%C2%B7%20%E4%B8%AD%E6%96%87-informational.svg)](#pourquoi-klyntone)
[![Built with Rust & egui](https://img.shields.io/badge/Built%20with-Rust%20%26%20egui-orange.svg)](../../docs/TECHNICAL.md)

[English](../../README.md) · **Français** · [Español](README.es.md) · [中文 (简体)](README.zh.md)

[⬇️ Téléchargements (Releases)](https://github.com/dantejvar28/Klyntone/releases) · [📖 Wiki Utilisateur](../../docs/wiki/fr/Home.md) · [🤖 Agent IA & MCP (EN)](../../docs/ai-agent-guide.md) · [⚙️ Documentation Technique (EN)](../../docs/TECHNICAL.md)

</div>

---

> [!NOTE]
> **Version `v0.1.3`** — Introduit le **nouvel espace de travail Klyntone AI** (fenêtre flottante par défaut avec bouton `Dock`/`Float`, rail de navigation gauche, rendu Markdown compatible streaming, Quick Actions, carte repliable de modifications avec aperçu de courbe EQ, barre **Preview mix** et persistance strictement par projet), le **Speech-to-Text (STT) double mode** (`whisper-cli` local hors ligne ou API compatible OpenAI), **Tararear (Hum-to-MIDI)** avec détection de hauteur YIN en Rust pur et affinement musical en arrière-plan par l'IA, la **table de mixage verticale dans le dock inférieur** (Master fixé à gauche et tranches verticales défilantes) et les **notifications toast uniques pertinentes en bas à gauche** ! Les paquets précompilés pour **Windows (installateur MSI et ZIP portable)**, **Linux (AppImage)** et **Arch Linux (`.pkg.tar.zst`)** sont disponibles sur **[GitHub Releases](https://github.com/dantejvar28/Klyntone/releases/tag/v0.1.3)**. N'hésitez pas à ouvrir une [issue](https://github.com/dantejvar28/Klyntone/issues) en cas de problème ou pour partager vos retours.

Klyntone est conçu pour éditer l'audio d'une vidéo dans un espace de travail natif et réactif : importez une vidéo, visualisez-la en synchronisation avec votre timeline multipiste, sculptez votre mix avec des effets intégrés ou externes, et exportez l'audio seul ou la vidéo d'origine avec le nouveau mixage.

## Captures d'écran

<div align="center">

| Timeline principale et Mixeur | Éditeur d'échantillons |
| :---: | :---: |
| <img src="../../docs/screenshots/ui-redesign/main-after.png" alt="Espace de travail principal Klyntone" width="100%" /> | <img src="../../docs/screenshots/ui-redesign/sample-editor-after.png" alt="Éditeur d'échantillons Klyntone" width="100%" /> |

</div>

## Pourquoi Klyntone ?

| | |
| :--- | :--- |
| 🎬 **Audio et Vidéo réunis** | Moniteur vidéo intégré synchronisé avec aperçu asynchrone, piste filmstrip sur la timeline et export MP4 direct avec le nouveau mixage audio. |
| 🎚️ **Timeline multipiste, Mixeur vertical et Éditeur d'échantillons** | Timeline multipiste non destructive avec zoom, magnétisme (snap), fondus, routage vers bus, automation et annulation/rétablissement ; table de mixage verticale dans le dock inférieur avec piste Master fixée à gauche et tranches défilantes (l'Inspecteur et les Plugins restent dans le panneau droit) ; ainsi qu'un éditeur d'échantillons (Rubber Band, loudness EBU R128, réduction de bruit, de-hum et de-click). |
| 🎛️ **Effets et Instruments intégrés** | 26 effets natifs (égaliseurs, dynamique, analyseurs, accordeur) et trois instruments VST3 inclus : **Klyntone Orchestra** (sampler sfizz), **Klyntone NOCTYRA** (synthétiseur 8 voix d'inspiration analogique) et **Klyntone Fracture** (synthétiseur cinématique 16 voix). |
| 🔌 **Support ouvert des plugins** | Hébergement VST2, VST3 et LV2 en temps réel avec éditeurs natifs flottants, inserts par piste/bus/Master, compensation de latence (PDC) et pont VST Windows intégré via **yabridge** sous Linux. |
| 🎹 **MIDI et Piano Roll** | Piano Roll ancrable ou flottant avec géométrie mémorisée, entrée MIDI matérielle, jeu au clavier d'ordinateur, enregistrement et quantification. |
| 🤖 **Espace Klyntone AI, STT vocal, Hum-to-MIDI et MCP** | Espace IA flottant ou ancrable (`Ctrl+Shift+I`) avec 43 outils DAW, rendu Markdown, Quick Actions, dictée Speech-to-Text hors ligne/API, bouton **Tararear** (Hum-to-MIDI avec suivi YIN et affinement musical par l'IA), analyse audio et serveur `klyntone-mcp`. |
| 🌍 **Interface multilingue** | Interface et documentation complètes disponibles en **English**, **Français**, **Español** et **中文 (简体)**. |

---

## Installation

### Versions précompilées (Recommandé)

Téléchargez les installateurs et paquets prêts à l'emploi depuis **[GitHub Releases](https://github.com/dantejvar28/Klyntone/releases)** :

- **Windows (x64)** : installateur `.msi` ou archive `.zip` portable
- **Linux (x86_64)** : `.AppImage`
- **Arch Linux / CachyOS** : paquet `.pkg.tar.zst`

### Linux (Empaquetage local)

- **Arch / Manjaro / CachyOS (`PKGBUILD`)** — compile et installe Klyntone ainsi que les plugins VST3 Klyntone Orchestra, NOCTYRA et Fracture :
  ```bash
  makepkg -si
  ```
- **Installation utilisateur (sans `sudo`)** — installe l'application dans `~/.local/bin` et les trois plugins VST3 inclus dans `~/.vst3` :
  ```bash
  ./scripts/install-user.sh
  ```
- **AppImage / AppDir** — génère `packaging/Klyntone.AppDir` (et un fichier `.AppImage` si `appimagetool` est installé) :
  ```bash
  ./packaging/build-appimage.sh
  ```

### Windows (x64)

Compilez le paquet Windows complet (application, DLL FFmpeg, outils `ffmpeg.exe` / `rubberband.exe`, plugins VST3 inclus, installateur `.msi` WiX v4 et archive `.zip` portable dans `packaging/windows/out/`) :

```powershell
pwsh -NoProfile -File packaging/windows/build-installer.ps1
```

Consultez [packaging/windows/README.md](../../packaging/windows/README.md) pour les paramètres d'empaquetage et les détails de vérification.

---

## Compiler depuis les sources

### Linux (Arch / CachyOS)

1. Installez les dépendances système :
   ```bash
   sudo pacman -S --needed base-devel rust ffmpeg pkgconf clang \
     alsa-lib libx11 libxkbcommon wayland vulkan-icd-loader rubberband \
     sfizz-lib pugixml
   ```
2. Compilez et lancez l'application :
   ```bash
   cargo build --release --locked
   cargo run -p klyntone-app --release
   ```

### Windows (PowerShell)

1. **Prérequis** :
   - Windows 10 22H2 ou Windows 11 (x64)
   - Rust stable (`rustup`) avec la cible MSVC :
     ```powershell
     rustup target add x86_64-pc-windows-msvc
     ```
   - Visual Studio Build Tools 2022 avec la charge de travail **Desktop development with C++** (`link.exe` et Windows SDK)
   - [vcpkg](https://github.com/microsoft/vcpkg) avec FFmpeg pour `x64-windows` :
     ```powershell
     vcpkg install ffmpeg:x64-windows
     ```
   - PowerShell 7 (`pwsh`) ou Windows PowerShell 5.1 *(optionnel pour créer le MSI : .NET 8 SDK et WiX v4 via `dotnet tool install --global wix --version 4.*`)*

2. **Configurez les variables d'environnement FFmpeg, compilez et lancez** (adaptez `C:\vcpkg` si nécessaire) :
   ```powershell
   $vcpkgPrefix = "C:\vcpkg\installed\x64-windows"
   $env:FFMPEG_DIR = $vcpkgPrefix
   $env:PKG_CONFIG_PATH = "$vcpkgPrefix\lib\pkgconfig"
   $env:PATH = "$vcpkgPrefix\bin;$vcpkgPrefix\tools\pkgconf;$env:PATH"

   cargo build --release --locked --target x86_64-pc-windows-msvc
   cargo run -p klyntone-app --release --target x86_64-pc-windows-msvc
   ```

---

## Agent IA et MCP

Klyntone intègre l'assistant **Klyntone AI** ainsi qu'un serveur **MCP autonome (`klyntone-mcp`)** reposant sur 43 outils DAW structurés (composition MIDI, DSP natif et plugins VST/LV2, automation, rendu hors ligne et analyse audio BS.1770-4 / FFT) :

- **Espace de travail IA intégré** : Cliquez sur la bulle IA en bas à droite ou appuyez sur **`Ctrl+Shift+I`** pour ouvrir la fenêtre flottante (avec bascule **`Dock`/`Float`** pour l'ancrer à droite, rail de navigation gauche `Chat`, `History`, `Tools`, `Project`, `Settings`, rendu Markdown compatible streaming, Quick Actions, carte repliable de modifications avec aperçu de courbe EQ et annulation par tour, barre **Preview mix** et persistance strictement par projet). Prend en charge **OpenAI**, **Anthropic**, **Google Gemini**, **OpenRouter**, **Ollama** en local et les CLI **ACP** (**Antigravity**, **OpenCode**, **Claude Code**, **Codex CLI**, **Gemini CLI**), avec rôles musicaux (*General*, *Compose*, *Sound Design / FX*, *Mix*, *Master*) et stockage sécurisé dans le trousseau du système.
- **Dictée vocale (STT) et Hum-to-MIDI (`Tararear`)** : Choisissez votre microphone avec vumètre dBFS en direct et dictez vos requêtes via **Whisper local (`whisper-cli` / `whisper.cpp`)** hors ligne (téléchargement intégré des modèles GGML `tiny`, `base`, `small`) ou toute **API compatible OpenAI** (OpenAI, Groq, faster-whisper, Speaches, etc.). Cliquez sur **Tararear** dans le rail gauche pour fredonner une mélodie : Klyntone exécute le suivi de hauteur **YIN** et l'estimation de tonalité en Rust pur, puis transmet l'analyse en arrière-plan à l'agent IA pour produire un clip MIDI juste et musicalement cohérent.
- **MCP externe (`klyntone-mcp`)** : Connectez **T3 Code**, **Claude Desktop** ou tout client MCP via `stdio` en mode **Live** (`klyntone-mcp --live`) pour piloter une session Klyntone ouverte en temps réel, ou en mode **Headless** (`klyntone-mcp --project ...`) pour l'édition et le rendu automatisés.

Consultez **[docs/ai-agent-guide.md](../../docs/ai-agent-guide.md)** *(en anglais)* pour les instructions de configuration, des exemples MCP et la référence complète des outils.

---

## Wiki Utilisateur

> **Vous cherchez des guides d'utilisation étape par étape ?**
> Consultez le **[Wiki Utilisateur Klyntone](../../docs/wiki/fr/Home.md)** pour apprendre à créer des projets, éditer des pistes audio et vidéo, utiliser l'éditeur d'échantillons, configurer des bus, utiliser le MIDI et les plugins VST, et exporter votre mixage final.

---

## Documentation Technique

La documentation destinée aux développeurs et mainteneurs est disponible en anglais dans **[docs/TECHNICAL.md](../../docs/TECHNICAL.md)** : architecture du workspace, fonctionnement du scanner de plugins, intégration de yabridge, pipelines d'icônes et de polices, options CLI et commandes de test.

---

## Licence

Klyntone est un logiciel libre distribué sous licence **GPL-3.0-or-later**. Voir [LICENSE](../../LICENSE) et [THIRD_PARTY_LICENSES.md](../../THIRD_PARTY_LICENSES.md) pour plus de détails.
