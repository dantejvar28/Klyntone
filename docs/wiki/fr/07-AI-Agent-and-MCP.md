[English](../en/07-AI-Agent-and-MCP.md) · **Français** · [Español](../es/07-AI-Agent-and-MCP.md) · [中文 (简体)](../zh/07-AI-Agent-and-MCP.md)

# 7. Agent IA et MCP

Klyntone intègre **Klyntone AI**, un assistant de production directement dans l'espace de travail, ainsi que **`klyntone-mcp`**, un serveur Model Context Protocol (MCP) standard pour les clients d'IA externes.

![Bulle flottante et fenêtre de chat Klyntone AI](../../screenshots/ai-agent-floating-chat.png)

---

## Ouvrir le chat IA flottant

- Cliquez sur la **bulle circulaire avec l'icône IA** en bas à droite de l'espace de travail, appuyez sur **`Ctrl+Shift+I`**, ou ouvrez **`Ctrl+K`** et recherchez **`AI Agent Panel`**.
- **Fenêtre flottante par défaut et ancrable** : L'espace de travail s'ouvre par défaut en fenêtre flottante avec un bouton **`Dock` / `Float`** dans l'en-tête pour l'ancrer au panneau latéral droit ou le détacher. Déplacez et redimensionnez la fenêtre librement : la taille reste contrôlée par l'utilisateur et les réponses de l'agent ne la redimensionnent jamais automatiquement. Cliquez sur **`−`** pour la réduire en bulle.
- **Barre de navigation latérale gauche** : Naviguez entre **`Chat`**, **`History`**, **`Tools`**, **`Project`** et **`Settings`**, avec un bouton dédié **Hum-to-MIDI (`Tararear`)** représenté par une icône de chanteur.
- **Rendu Markdown pendant le streaming** : Les réponses de l'assistant affichent proprement titres, gras/italique, code en ligne, liens, listes, citations et blocs de code copiables en temps réel. Le presse-papiers (`Ctrl+C`/`Ctrl+V` + bouton Copier) fonctionne dans le champ de saisie et les messages.
- **Actions rapides et cartes de tour enrichies** :
  - Utilisez les pilules d'action rapide au-dessus de la zone de saisie (**`Apply EQ`**, **`Apply Compression`**, **`Analyze Mix`**, **`More ▾`**) pour lancer des tâches courantes en un clic.
  - Les modifications appliquées sont regroupées dans une carte repliable **Applied Changes** incluant une mini courbe de fréquence EQ (**`20`–`10k` Hz**) et le bouton **`Undo Turn`**.
  - Une barre de lecture intégrée **`Preview mix`** permet d'écouter le mixage directement depuis le chat.

---

## Dictée vocale (Speech-to-Text double) et Fredonnement vers MIDI

![Pipeline Dictée vocale et Fredonnement vers MIDI](../../screenshots/ai-agent-voice-hum-to-midi.png)

### Speech-to-Text (STT) double

Dictez vos instructions au microphone depuis la barre de saisie, avec réglage dans **Settings → Voice / Speech-to-Text** :

- **Sélecteur de microphone et VU-mètre dB perceptuel** : Choisissez votre entrée audio et visualisez le niveau en temps réel.
- **Whisper local (`whisper-cli` / `whisper.cpp`)** : Fonctionne hors ligne avec des modèles GGML téléchargeables (**`tiny`**, **`base`**, **`small`**).
- **API personnalisée compatible OpenAI** : Connectez **OpenAI**, **Groq** ou un serveur local **faster-whisper / Speaches** via **Base URL**, **Model**, **API Key** optionnelle et **Language**.

### Fredonnement vers MIDI (Hum-to-MIDI / `Tararear`)

Transformez une mélodie fredonnée directement en clip MIDI :

1. Cliquez sur l'icône de **personne qui chante (`Tararear`)** dans la barre latérale gauche et fredonnez votre mélodie.
2. Un suivi de hauteur **YIN** en Rust pur (normalisé automatiquement pour les microphones faibles, avec compensation globale de dérive de hauteur et détection de tonalité **Krumhansl-Schmuckler**) analyse l'enregistrement.
3. Les notes détectées sont envoyées silencieusement en arrière-plan à l'agent IA, qui corrige les hauteurs fausses ou incohérentes pour produire un clip MIDI musicalement cohérent.

---

## Choisir un fournisseur

Klyntone prend en charge trois types de backends IA :

1. **API directes dans le cloud** — **OpenAI**, **Anthropic**, **Google Gemini**, **OpenRouter**, ou toute URL compatible OpenAI (**Base URL**).
   - Saisissez votre clé dans **Settings → API Key (OS Keyring)**. Les clés sont enregistrées dans le trousseau sécurisé de votre système (ou lues depuis `OPENAI_API_KEY`, `ANTHROPIC_API_KEY`, `GEMINI_API_KEY`, `OPENROUTER_API_KEY`) et ne sont **jamais** stockées dans vos fichiers `.klyntone`.
2. **Modèles locaux avec Ollama** — Sélectionnez **Ollama (local)** (`http://127.0.0.1:11434`), cliquez sur l'icône d'actualisation à côté de **Model** pour lister vos modèles installés et travaillez sans clé API.
3. **Agents ACP locaux** — **Antigravity (ACP)** (`agy acp`), **OpenCode (ACP)** (`opencode acp`), **Claude Code (ACP)** (`claude --acp`), **Codex CLI (ACP)** (`codex --acp`) et **Gemini CLI (ACP)** (`gemini --experimental-acp`). Klyntone affiche leur logo, l'état du CLI, un bouton **Se connecter**, un sélecteur d'**Effort** séparé si pris en charge, et injecte automatiquement `klyntone-mcp --live`.

![Fournisseurs et backends IA pris en charge par Klyntone AI](../../screenshots/ai-agent-providers.png)

---

## Rôles musicaux, contexte et sécurité

- **Rôles musicaux** : Choisissez entre **General**, **Compose**, **Sound Design / FX**, **Mix** et **Master** pour adapter l'approche de l'assistant.
- **Contexte automatique** : Le tempo, la signature rythmique, le nombre de pistes, la piste sélectionnée, le clip sélectionné et les notes du Piano Roll sont joints automatiquement à chaque message.
- **Annulation par tour** : Toutes les modifications d'une réponse sont regroupées en une seule transaction. Appuyez sur **`Ctrl+Z`** ou cliquez sur **`Undo Turn`** sur la carte de l'assistant pour tout annuler en une fois.
- **Mode d'approbation** : Choisissez **Auto** pour un flux continu, ou **Confirm destructive** dans **Paramètres** afin d'approuver ou refuser la suppression de pistes/clips, l'écrasement de projets/fichiers, le remplacement de la chaîne Master ou le chargement de plugins externes.
- **Historique strictement par projet** : Les projets enregistrés conservent leurs conversations isolées dans `~/.local/share/klyntone/agent_chats/` et les restaurent à la réouverture. Les projets non enregistrés gardent leur discussion de façon éphémère en mémoire — sans jamais partager un chat global ni fuiter vers d'autres projets ouverts — et l'enregistrement d'un projet associe automatiquement sa discussion en mémoire à ce fichier.

---

## Utiliser `klyntone-mcp` depuis des clients externes

Les clients MCP externes (comme **T3 Code** ou **Claude Desktop**) peuvent piloter Klyntone via `stdio` :

- **Mode Live** (pilote la fenêtre Klyntone ouverte via `~/.cache/klyntone/live-session.json`) :
  ```bash
  klyntone-mcp --live
  ```
- **Mode Headless** (édite et effectue le rendu d'un fichier `.klyntone` sans interface graphique) :
  ```bash
  klyntone-mcp --project mon-projet.klyntone --render-dir /tmp/renders
  ```

![Architecture de Klyntone AI et MCP](../../screenshots/ai-agent-mcp-architecture.png)

Pour des exemples complets de configuration JSON et la liste des 43 outils, consultez le **[Guide Agent IA & MCP (EN)](../../ai-agent-guide.md)**.

---

[← Précédent : Exportation et raccourcis](06-Export-and-Shortcuts.md) · [Accueil du Wiki](Home.md) · [Retour au README (Français)](../../i18n/README.fr.md)
