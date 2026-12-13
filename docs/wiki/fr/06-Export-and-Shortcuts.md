[English](../en/06-Export-and-Shortcuts.md) · **Français** · [Español](../es/06-Export-and-Shortcuts.md) · [中文 (简体)](../zh/06-Export-and-Shortcuts.md)

# 6. Exportation et raccourcis

Une fois votre montage et votre mixage terminés, vous pouvez exporter votre projet en fichier audio ou en fichier vidéo prêt à être partagé.

---

## Exporter l'audio (`Ctrl+E`)

Allez dans **`Fichier → Exporter l'audio…`** (ou appuyez sur **`Ctrl+E`**) :

- **Format** : choisissez entre **WAV** (non compressé, idéal pour le mastering ou l'archivage) et **FLAC** (**sans perte**, plus léger que le WAV).
- **Canaux** : **Stéréo** (recommandé pour la musique et la vidéo) ou **Mono (mixage réduit)**.
- **Fréquence** : gardez la fréquence du projet (par exemple `48000 Hz` pour la vidéo ou `44100 Hz` pour la musique) ou choisissez-en une autre.
- **Normaliser le pic à -1 dBFS** : cochez cette option si vous souhaitez que votre export atteigne un niveau maximal propre, juste en dessous de la saturation.

L'exportation prend en compte l'ensemble de votre mixage : clips, instruments virtuels, effets de pistes, bus, automatisations et effets sur le **Master**. L'interface reste utilisable pendant l'exportation.

![Chaîne d'effets sur le Master avant exportation](../../screenshots/f4-master-fx.png)
*Les effets appliqués sur la tranche Master (limiteur, égaliseur…) sont inclus lors de l'exportation audio et vidéo.*

---

## Exporter la vidéo

Si votre projet contient une piste vidéo, allez dans **`Fichier → Exporter la vidéo…`**.

Klyntone exporte votre vidéo originale au format **MP4** en remplaçant sa bande-son par votre nouveau mixage audio complet, parfaitement synchronisé.

---

## Mémo des raccourcis clavier

Ces raccourcis fonctionnent à tout moment dans Klyntone :

| Raccourci | Action |
| :--- | :--- |
| **`Espace`** | Lecture / Pause |
| **`Ctrl+K`** | **Rechercher des commandes** (ouvre la palette de recherche rapide) |
| **`Ctrl+Shift+I`** | Afficher / masquer le panneau **Klyntone AI** |
| **`Ctrl+T`** | **Ajouter une piste** (audio, vidéo, instrument ou bus) |
| **`Ctrl+O`** | **Ouvrir…** un projet |
| **`Ctrl+S`** | **Enregistrer** le projet |
| **`Ctrl+Z`** | **Annuler** la dernière action |
| **`Ctrl+Shift+Z`** | **Rétablir** l'action annulée |
| **`Ctrl+E`** | **Exporter l'audio…** |
| **`Suppr`** | **Supprimer le clip** sélectionné |
| **`F`** | **Ajuster le zoom à la fenêtre** (voir toute la timeline) |
| **`Ctrl+Molette`** | Zoomer / dézoomer sur la timeline (centré sur le curseur) |
| **`[`** / **`]`** | Baisser / monter d'une octave sur le clavier MIDI d'ordinateur |

---

## Dépannage rapide

- **Aucun son ne sort ?**
  Ouvrez `Paramètres… → Audio`, vérifiez que le bon périphérique de **Sortie** est sélectionné et cliquez sur **Tonalité de test 440 Hz**. Vérifiez aussi qu'aucune piste n'est en **Muet** (ou qu'une autre piste n'est pas en **Solo**).
- **Mauvaise langue affichée dans les menus ?**
  Cliquez sur l'icône globe **🌐** située tout en haut entre **Affichage** et **Aide** (les 4e et 6e menus en partant de la gauche) et choisissez **Français**.
- **Vous cherchez une fonction précise ?**
  Appuyez sur **`Ctrl+K`** et tapez ce que vous voulez faire : Klyntone vous y emmène directement.

---

[← Précédent : Éditeur d'échantillon](05-Sample-Editor.md) · [Accueil du Wiki](Home.md) · [Suivant : Agent IA et MCP →](07-AI-Agent-and-MCP.md) · [Retour au README (Français)](../../i18n/README.fr.md)
