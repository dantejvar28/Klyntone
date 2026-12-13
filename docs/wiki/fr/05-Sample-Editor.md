[English](../en/05-Sample-Editor.md) · **Français** · [Español](../es/05-Sample-Editor.md) · [中文 (简体)](../zh/05-Sample-Editor.md)

# 5. Éditeur d'échantillon

L'**Éditeur d'échantillon** est un studio de retouche audio intégré qui vous permet de nettoyer, réparer et transformer n'importe quel clip audio en détail.

![Interface de l'Éditeur d'échantillon dans Klyntone](../../screenshots/ui-redesign/sample-editor-after.png)
*L'Éditeur d'échantillon avec affichage de la forme d'onde, outils de nettoyage, dynamique et traitement Temps/Hauteur.*

> 💡 **Travaillez sans risque :** toutes les modifications effectuées dans l'Éditeur d'échantillon sont appliquées à une **nouvelle version de l'audio**. Votre fichier audio original reste intact, et vous disposez de boutons **Annuler** et **Rétablir** dédiés à l'intérieur de l'éditeur.

---

## Ouvrir l'Éditeur d'échantillon

1. Cliquez sur le clip audio que vous souhaitez retoucher sur la timeline.
2. Ouvrez l'éditeur de l'une des façons suivantes :
   - Via le menu **`Édition → Éditeur d'échantillon…`**.
   - En cliquant sur le bouton **Éditeur** dans le panneau **Inspecteur** à droite.
   - Avec la recherche rapide **`Ctrl+K`** → *Éditeur d'échantillon*.

---

## Sélectionner une zone

- **Appliquer à un passage précis** : cliquez et faites glisser la souris sur la forme d'onde pour sélectionner une plage.
- **Appliquer à tout le clip** : si rien n'est sélectionné (ou si vous choisissez **Tout le clip**), le traitement s'applique à l'ensemble du clip.
- Utilisez les boutons **Couper**, **Copier**, **Coller** et **Supprimer** pour retirer un silence, un mot bafouillé ou dupliquer un passage.

---

## Les outils de l'Éditeur d'échantillon

### Volume et dynamique
- **Normaliser** : remonte le volume du clip pour qu'il atteigne un niveau confortable sans saturer.
- **Loudness** : ajuste automatiquement le volume perçu selon la norme **EBU R128** (idéal pour les podcasts, vidéos YouTube et diffusions).
- **Fondu entrée / Fondu sortie** : crée une montée ou une descente progressive du volume aux bords de la sélection pour éviter les coupures sèches.
- **Compresseur** : réduit les écarts entre les passages forts et les passages faibles (très utile pour rendre une voix plus régulière et présente).
- **Gate** : coupe automatiquement les bruits de fond pendant les silences entre deux phrases.

### Nettoyage et réparation
- **Réduction de bruit** : supprime le souffle d'un micro ou le bruit d'un ventilateur.
  > *Astuce :* sélectionnez d'abord une courte zone contenant uniquement le bruit de fond (les **0,5 premières secondes** de votre sélection servent de profil de bruit), puis cliquez sur **Réduction de bruit**.
- **Anti-ronflette** (*De-hum*) : élimine les bourdonnements électriques graves (50/60 Hz).
- **Dé-clic** (*De-click*) : atténue les petits clics ou craquements numériques.
- **Suppr. DC** : corrige un léger décalage technique du signal pour éviter les « plocs » au montage.

### Tonalité et effets créatifs
- **EQ** : ajustez rapidement les **Graves**, les **Médiums** et les **Aigus** du clip.
- **Inverser sens** (*Reverse*) : retourne l'audio pour qu'il soit lu à l'envers.
- **Inverser phase** : inverse la polarité du signal (utile si deux micros s'annulent partiellement).
- **Temps/Hauteur** : modifiez la **Durée** (étirement temporel) sans changer la note, ou changez la **Hauteur** (en demi-tons) sans changer la vitesse, grâce au moteur haute qualité Rubber Band.

---

[← Précédent : Mixeur, effets et plugins](04-Mixer-Effects-and-Plugins.md) · [Accueil du Wiki](Home.md) · [Suivant → Exportation et raccourcis](06-Export-and-Shortcuts.md) · [Retour au README (Français)](../../i18n/README.fr.md)
