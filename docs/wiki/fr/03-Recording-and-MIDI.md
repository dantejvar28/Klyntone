[English](../en/03-Recording-and-MIDI.md) · **Français** · [Español](../es/03-Recording-and-MIDI.md) · [中文 (简体)](../zh/03-Recording-and-MIDI.md)

# 3. Enregistrement et MIDI

Klyntone vous permet d'enregistrer des voix et des instruments acoustiques ou électriques, mais aussi de composer et d'enregistrer des parties MIDI avec des synthétiseurs et des instruments virtuels.

---

## Enregistrer de l'audio (micro, guitare, voix…)

1. **Vérifiez votre entrée** dans `Paramètres… → Audio` :
   - Sélectionnez votre carte son ou microphone dans **Entrée**.
   - Choisissez **1 (mono)** pour un micro ou une guitare, ou **2 (stéréo)** pour un synthé ou une source stéréo.
   - Activez **Écoute directe** si vous souhaitez vous entendre dans votre casque pendant l'enregistrement.
2. **Créez une piste audio** (`Ctrl+T` → **Piste audio**) ou sélectionnez-en une existante.
3. **Armez la piste** en cliquant sur le bouton **Armer** dans l'en-tête de la piste.
4. Placez la tête de lecture où vous voulez commencer, puis cliquez sur le bouton **Enregistrer** dans la barre de transport en haut.
5. Cliquez sur **Arrêter l'enregistrement** (ou appuyez sur `Espace`) lorsque vous avez terminé.

Votre prise apparaît immédiatement sous forme de clip audio sur la timeline, prêt à être monté ou retouché.

![Enregistrement audio sur une piste armée dans Klyntone](../../screenshots/f2-recording.png)
*Enregistrement audio en direct sur une piste armée avec affichage de la forme d'onde.*

---

## Pistes d'instrument et choix d'un synthétiseur

Pour jouer des notes MIDI, vous avez besoin d'une piste contenant un instrument :

1. Appuyez sur **`Ctrl+T`** et choisissez **Piste instrument** (ou `Piste → Ajouter une piste d'instrument`).
2. Dans l'onglet **Mixeur** ou dans l'**Inspecteur** à droite, choisissez l'instrument à charger sur cette piste :
   - Un instrument inclus avec Klyntone (comme **Klyntone NOCTYRA**, **Klyntone Fracture** ou **Klyntone Orchestra**).
   - Ou n'importe quel instrument virtuel VST3 / VST2 / LV2 installé sur votre ordinateur.

---

## Jouer sans clavier MIDI (Clavier d'ordinateur)

Vous n'avez pas de clavier maître sous la main ? Vous pouvez jouer directement avec votre clavier d'ordinateur :

- Activez le **Clavier MIDI** depuis la barre d'état en bas ou via `Affichage → Clavier MIDI d'ordinateur`.
- Ouvrez l'onglet **Clavier** dans le dock inférieur pour voir le piano à l'écran.
- Jouez les notes avec les touches **`Z/S/X…`** et **`Q/2/W…`** (vous pouvez aussi cliquer directement sur les touches du piano à l'écran).
- Changez d'octave avec les touches **`[`** (octave inférieure) et **`]`** (octave supérieure).

> 💡 Assurez-vous que votre piste d'instrument est bien sélectionnée et qu'elle n'est pas en sourdine (**Muet**) pour entendre le son !

---

## Enregistrer du MIDI avec un clavier externe

1. Branchez votre clavier ou contrôleur MIDI, puis ouvrez `Paramètres… → MIDI`.
2. Sélectionnez votre périphérique dans **Port** (cliquez sur **Actualiser les ports** s'il vient d'être branché).
3. Réglez si besoin la **Quantification** pour caler automatiquement les notes enregistrées sur le rythme.
4. **Armez** votre piste d'instrument, lancez l'enregistrement depuis la barre de transport et jouez.

---

## Éditer les notes dans le Piano roll

Le **Piano roll** est l'éditeur visuel qui permet de dessiner, corriger et peaufiner vos mélodies et accords MIDI :

- **Ouvrir le Piano roll** : double-cliquez sur un clip MIDI, cliquez sur **Ouvrir le piano roll** dans l'Inspecteur ou le Mixeur (s'il n'y a pas encore de clip sur la piste, Klyntone en crée un automatiquement), ou passez par `Piste → Ajouter un clip MIDI`.
- **Docké ou flottant** : le Piano roll peut rester ancré dans le dock inférieur, ou s'ouvrir dans une fenêtre séparée grâce au bouton de fenêtre flottante (pratique si vous avez un grand écran ou deux écrans).
- **Modifier les notes** :
  - Cliquez pour ajouter une note.
  - Faites glisser une note pour changer sa hauteur ou sa position dans le temps.
  - Tirez le bord droit d'une note pour ajuster sa durée.
  - Ajustez la vélocité (force de frappe) en bas du Piano roll pour rendre votre jeu plus expressif.

![Éditeur Piano roll ancré dans le dock inférieur](../../screenshots/piano-roll-dock.png)
*Le Piano roll ancré dans le dock inférieur pour dessiner, déplacer et ajuster vos notes MIDI.*

---

[← Précédent : Timeline audio et vidéo](02-Audio-and-Video-Timeline.md) · [Accueil du Wiki](Home.md) · [Suivant → Mixeur, effets et plugins](04-Mixer-Effects-and-Plugins.md) · [Retour au README (Français)](../../i18n/README.fr.md)
