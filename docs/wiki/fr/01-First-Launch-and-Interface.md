[English](../en/01-First-Launch-and-Interface.md) · **Français** · [Español](../es/01-First-Launch-and-Interface.md) · [中文 (简体)](../zh/01-First-Launch-and-Interface.md)

# 1. Premier lancement et interface

## Choisir votre langue

Au tout premier lancement, Klyntone affiche l'écran **Choisissez votre langue** et détecte automatiquement la langue de votre système (indiquée par le badge **Langue du système**). Sélectionnez **Français** puis cliquez sur **Continuer**.

> 💡 **Vous avez choisi la mauvaise langue ?**
> Pas de panique ! Regardez tout en haut de la fenêtre, dans la barre de menus, entre **Affichage** et **Aide** (ou leurs équivalents dans l'autre langue) : cliquez sur l'icône globe **🌐** (**Langue**) pour revenir immédiatement en français. Vous pouvez aussi changer de langue à tout moment dans `Fichier → Paramètres… → Langue`.

---

## Vue d'ensemble de l'interface

L'espace de travail de Klyntone est organisé de manière claire et modulable :

![Vue d'ensemble de l'interface de Klyntone](../../screenshots/ui-redesign/main-after.png)
*Vue d'ensemble de l'interface : barre de menus, barre de transport, timeline multipiste, panneau latéral et barre d'état.*

1. **La barre de menus (tout en haut)**
   `Fichier · Édition · Piste · Affichage · Langue (🌐) · Aide`
   Elle regroupe toutes les actions principales : ouvrir/enregistrer un projet, importer ou exporter, ajouter des pistes, afficher le moniteur vidéo et accéder aux paramètres.

2. **La barre de transport et de contrôle (sous les menus)**
   - **Commandes de lecture** : Aller au début, Lecture / Pause (`Espace`), Arrêter et revenir au début, Enregistrer.
   - **Aimant (Aligner sur la grille)** : active ou désactive l'alignement automatique des clips sur la grille rythmique.
   - **Tempo** : réglez la vitesse du projet en battements par minute (BPM).
   - **Volume master et vumètre** : contrôlez le niveau général de sortie et surveillez que le signal ne sature pas.

3. **La timeline multipiste (au centre)**
   C'est votre table de montage : chaque piste possède son en-tête à gauche (nom, volume, Muet, Solo, Armer) et ses clips audio, vidéo ou MIDI à droite. Le bouton **+** en bas des en-têtes permet d'ajouter une piste rapidement.

4. **Le moniteur vidéo (optionnel)**
   Lorsque vous travaillez avec une vidéo, son aperçu s'affiche en synchronisation parfaite avec l'audio. Vous pouvez choisir sa position depuis `Affichage` (**Moniteur vidéo : haut / bas / gauche / droite**) ou le masquer (`Masquer le moniteur vidéo`), et redimensionner le panneau en faisant glisser son bord.

5. **Le panneau latéral droit (`Inspecteur` et `Mixeur`)**
   - **Inspecteur** : affiche les détails et réglages rapides de la piste ou du clip sélectionné (y compris le bouton **Éditeur** pour retoucher un échantillon audio).
   - **Mixeur** : permet de régler les niveaux, le panoramique, les effets et le routage de toutes vos pistes et du **Master**.

6. **Le dock inférieur (`Clavier` et `Piano roll`)**
   En bas de la fenêtre, vous pouvez afficher le clavier musical à l'écran ou éditer les notes de vos pistes d'instrument dans le **Piano roll** (qui peut aussi s'ouvrir dans une fenêtre flottante).

7. **La barre d'état (tout en bas)**
   Affiche l'état du moteur audio (**Audio actif**), le bouton **Clavier MIDI**, ainsi que la position de la tête de lecture et le niveau de zoom.

---

## Trouver n'importe quelle action avec `Ctrl+K`

Vous ne savez plus dans quel menu se trouve une fonction ? Appuyez sur **`Ctrl+K`** pour ouvrir la palette **Rechercher des commandes**.

Tapez simplement quelques lettres (par exemple *« exporter »*, *« piste »* ou *« piano »*), naviguez avec les flèches `↑` `↓` et appuyez sur `Entrée` pour exécuter l'action immédiatement.

---

## Configurer votre carte son et vos périphériques

Avant de commencer, vérifiez que le son sort bien par vos enceintes ou votre casque :

1. Ouvrez `Édition` ou `Fichier → Paramètres…` (ou utilisez `Ctrl+K` → *Paramètres*).
2. Allez dans la section **Audio** :
   - **Sortie** : choisissez votre interface audio ou la sortie système.
   - **Entrée** : sélectionnez votre microphone ou carte son si vous souhaitez enregistrer.
   - **Tampon** : une valeur plus petite réduit le retard (latence) lors de l'enregistrement, une valeur plus grande évite les craquements sur les gros projets.
   - Utilisez le bouton **Tonalité de test 440 Hz** pour vérifier que vous entendez bien un son clair.
3. Si vous avez un clavier maître USB/MIDI, vérifiez la section **MIDI** puis cliquez sur **Actualiser les ports**.

---

[← Précédent : Accueil du Wiki](Home.md) · [Accueil du Wiki](Home.md) · [Suivant → Timeline audio et vidéo](02-Audio-and-Video-Timeline.md) · [Retour au README (Français)](../../i18n/README.fr.md)
