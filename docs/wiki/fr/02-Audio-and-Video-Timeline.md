[English](../en/02-Audio-and-Video-Timeline.md) · **Français** · [Español](../es/02-Audio-and-Video-Timeline.md) · [中文 (简体)](../zh/02-Audio-and-Video-Timeline.md)

# 2. Timeline audio et vidéo

La timeline est l'endroit où vous assemblez vos sons, vos musiques et vos vidéos. Toutes les opérations sur la timeline sont **non destructives** : vos fichiers d'origine sur le disque ne sont jamais modifiés.

---

## Créer et organiser des pistes

Pour ajouter une piste, cliquez sur le bouton **+** situé sous les en-têtes de pistes, appuyez sur **`Ctrl+T`**, ou passez par le menu **Piste** :

- **Piste audio** : pour importer des fichiers audio ou enregistrer une voix/un instrument.
- **Piste vidéo** : pour importer une vidéo et afficher sa pellicule d'images (*filmstrip*) sur la timeline.
- **Piste instrument** : pour jouer des synthétiseurs et des instruments virtuels avec des clips MIDI.
- **Piste bus** : pour regrouper plusieurs pistes (par exemple toutes vos voix ou toute votre batterie) et les traiter ensemble dans le mixeur.

Dans l'en-tête d'une piste (ou via un clic droit sur l'en-tête), vous pouvez :
- **Renommer la piste…** pour garder un projet bien rangé.
- Activer **Muet** (couper le son de la piste) ou **Solo** (n'écouter que cette piste).
- Changer la hauteur de piste (**Hauteur : petite / moyenne / grande**).
- **Monter**, **Descendre**, **Dupliquer la piste** ou **Supprimer la piste**.

---

## Importer de l'audio et de la vidéo

- **Importer de l'audio** : allez dans `Fichier → Importer de l'audio…` (formats pris en charge : WAV, FLAC, MP3, OGG, M4A).
- **Importer une vidéo** : allez dans `Fichier → Importer une vidéo…`. Klyntone place la vidéo sur une piste dédiée avec ses miniatures d'images et synchronise automatiquement sa lecture avec le moteur audio.

Vous pouvez aussi démarrer un projet vide et importer vos médias à tout moment : l'interface reste fluide pendant le décodage.

---

## Naviguer et éditer les clips sur la timeline

### Zoom et déplacement
- **Zoomer / dézoomer** : maintenez **`Ctrl+Molette`** de la souris. Le zoom reste centré sur la position de votre curseur.
- **Tout afficher** : appuyez sur **`F`** (`Affichage → Ajuster le zoom à la fenêtre`) pour voir l'ensemble de votre projet d'un seul coup d'œil.
- **Lire / mettre en pause** : appuyez sur **`Espace`**.

### Manipuler les clips
- **Déplacer un clip** : cliquez sur un clip et faites-le glisser horizontalement (dans le temps) ou verticalement (vers une autre piste compatible).
- **Aligner sur la grille** : activez le bouton aimant dans la barre de transport pour caler automatiquement vos déplacements et découpes sur la grille.
- **Rogner un clip** : placez le curseur sur le bord gauche ou droit d'un clip et faites glisser pour raccourcir ou rallonger sa lecture.
- **Créer des fondus** : tirez les poignées de fondu dans les coins supérieurs du clip pour adoucir l'entrée ou la sortie du son.
- **Scinder à la tête de lecture** : placez la tête de lecture à l'endroit souhaité, sélectionnez le clip et utilisez `Édition → Scinder à la tête de lecture`.
- **Supprimer un clip** : sélectionnez le clip et appuyez sur **`Suppr`**.

### Annuler et rétablir
Vous avez fait une erreur ?
- **`Ctrl+Z`** : **Annuler** la dernière action.
- **`Ctrl+Shift+Z`** : **Rétablir** l'action annulée.

### Automation du volume et du panoramique
Vous pouvez dessiner des courbes d'automation directement sur la timeline pour faire évoluer le volume ou le panoramique d'une piste dans le temps.

![Courbes d'automation du volume et du panoramique sur la timeline](../../screenshots/automation.png)
*Édition des courbes d'automation du volume et du panoramique directement sur la timeline.*

---

## Travailler avec le moniteur vidéo

Si votre projet contient une vidéo, vous pouvez adapter l'affichage à votre écran :
- Ouvrez le menu **Affichage** et choisissez **Moniteur vidéo : haut**, **bas**, **gauche**, **droite** ou **Masquer le moniteur vidéo**.
- Faites glisser le bord du moniteur vidéo pour l'agrandir ou le réduire selon vos besoins.

![Moniteur vidéo synchronisé avec la timeline](../../screenshots/f3-video-preview.png)
*Le moniteur vidéo intégré reste synchronisé avec la piste vidéo et l'audio de la timeline.*

---

## Enregistrer et sécuriser votre projet

- **Ouvrir un projet** : **`Ctrl+O`** (`Fichier → Ouvrir…`).
- **Enregistrer** : **`Ctrl+S`** (`Fichier → Enregistrer` ou `Enregistrer sous…`).
- **Sauvegarde automatique** : Klyntone enregistre automatiquement une copie de secours toutes les 30 secondes. En cas de coupure, utilisez `Fichier → Récupérer la sauvegarde auto` pour retrouver votre travail.

---

[← Précédent : Premier lancement et interface](01-First-Launch-and-Interface.md) · [Accueil du Wiki](Home.md) · [Suivant → Enregistrement et MIDI](03-Recording-and-MIDI.md) · [Retour au README (Français)](../../i18n/README.fr.md)
