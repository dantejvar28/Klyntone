[English](../en/04-Mixer-Effects-and-Plugins.md) · **Français** · [Español](../es/04-Mixer-Effects-and-Plugins.md) · [中文 (简体)](../zh/04-Mixer-Effects-and-Plugins.md)

# 4. Mixeur, effets et plugins

L'onglet **Mixeur** (dans le panneau de droite) centralise l'équilibre des volumes, le placement stéréo, les effets audio et les instruments de votre projet.

---

## Le Mixeur et le routage

Dans le **Mixeur**, chaque piste dispose d'une tranche dédiée avec :
- **Volume et Panoramique (Pan)** : réglez le niveau sonore et placez chaque son à gauche, au centre ou à droite.
- **Vumètres en temps réel** : surveillez le niveau de chaque piste pour éviter la saturation.
- **Routage vers un bus ou vers le Master** : vous pouvez envoyer plusieurs pistes similaires (par exemple toutes vos pistes de voix ou de guitares) vers une **Piste bus** afin de leur appliquer un seul compresseur ou une seule réverbération ensemble.
- **Tranche Master** : tout le mixage converge vers le **Master**, où vous pouvez ajuster le **Gain master** et ajouter des effets finaux (`+ Ajouter un effet au master`, comme un limiteur ou un égaliseur général).

![Panneau Mixeur avec tranches de pistes, bus et Master](../../screenshots/mixer.png)
*Le Mixeur dans le panneau latéral droit avec les tranches de pistes, les bus et la sortie Master.*

### Automation
Vous souhaitez faire monter un volume progressivement ou déplacer un son d'une oreille à l'autre ? Dans le Mixeur, utilisez **Automatiser le gain**, **Automatiser le pan** ou automatisez directement les paramètres d'un effet pour dessiner des courbes d'évolution sur la timeline.

---

## Les 26 effets intégrés

Klyntone inclut **26 effets natifs** prêts à l'emploi, avec des boutons rotatifs virtuels, une option de **Bypass** (désactivation temporaire pour comparer) et une réinitialisation rapide :
- **Dynamique et tonalité** : égaliseurs (EQ), compresseurs, limiteurs, noise gates.
- **Espace et couleur** : réverbérations, délais (échos), saturation, distorsion, modulation (chorus, phaser…).
- **Outils d'analyse** : analyseur de spectre, mesure Peak / RMS / LUFS (loudness) et accordeur (*tuner*).

![Contrôles rotatifs et réglages des effets intégrés](../../screenshots/fx-knobs.png)
*Réglage des effets intégrés avec boutons rotatifs virtuels, option Bypass et réinitialisation rapide.*

---

## Instruments inclus avec Klyntone

Klyntone est livré avec trois instruments virtuels puissants, sans rien avoir à installer de plus :

- **Klyntone NOCTYRA** : un synthétiseur polyphonique à 8 voix inspiré des grands classiques analogiques des années 80. Il propose **50 préréglages** prêts à jouer (nappes cinématographiques, basses, cuivres comme *Atomic Brass*…), un arpégiateur et une réverbération intégrée.
- **Klyntone Fracture** : un synthétiseur cinématographique à 16 voix conçu pour les textures modernes, les paysages sonores profonds et les bandes originales.
- **Klyntone Orchestra** : un échantillonneur orchestral (basé sur *sfizz*) pour jouer des cordes, des cuivres et des instruments symphoniques.

---

## Utiliser des plugins externes (VST3, VST2, LV2)

Vous pouvez ajouter des plugins externes sur n'importe quelle piste, piste bus ou sur le **Master** :

1. Ajoutez un effet ou un instrument dans la tranche correspondante du **Mixeur**.
2. **Réordonnez** vos effets librement dans la chaîne, activez/désactivez le **Bypass** ou ouvrez l'**éditeur natif** du plugin dans sa propre fenêtre flottante.
3. Enregistrez vos propres **Préréglages** utilisateur pour les retrouver d'un projet à l'autre.

### Catalogue de plugins open source
Vous cherchez de bons plugins gratuits ? Passez par le menu **Plugins recommandés…** (ou `Ctrl+K`) pour ouvrir le **Catalogue de plugins open source** et installer facilement des effets ou des bibliothèques orchestrales.

![Catalogue de plugins open source recommandés](../../screenshots/catalog.png)
*Le catalogue de plugins open source permettant de découvrir et d'installer des effets et instruments gratuits.*

### Utiliser des plugins VST Windows sur Linux (Pont VST Windows)
Si vous utilisez Klyntone sous Linux et que vous possédez des plugins VST conçus pour Windows (comme LABS, BBC Symphony Orchestra, Kontakt, etc.), Klyntone intègre un gestionnaire **Pont VST Windows (yabridge)** accessible depuis le menu (ou `Ctrl+K` → *Pont VST Windows*) :
1. Ajoutez votre dossier de plugins Windows ou cliquez sur **Exécuter un installateur Windows** (`.exe` / `.msi`).
2. Cliquez sur **Synchroniser les ponts** puis sur **Analyser les plugins**.
3. Vos plugins Windows apparaissent directement dans la liste des plugins de Klyntone !

![Gestionnaire de pont VST Windows (yabridge) sous Linux](../../screenshots/windows-bridge.png)
*Le gestionnaire Pont VST Windows (yabridge) pour utiliser vos plugins VST Windows sous Linux.*

---

[← Précédent : Enregistrement et MIDI](03-Recording-and-MIDI.md) · [Accueil du Wiki](Home.md) · [Suivant → Éditeur d'échantillon](05-Sample-Editor.md) · [Retour au README (Français)](../../i18n/README.fr.md)
