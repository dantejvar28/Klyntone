[English](../en/07-AI-Agent-and-MCP.md) · **Français** · [Español](../es/07-AI-Agent-and-MCP.md) · [中文 (简体)](../zh/07-AI-Agent-and-MCP.md)

# 7. Agent IA et MCP

Klyntone intègre **Klyntone AI**, un assistant de production directement dans l'espace de travail, ainsi que **`klyntone-mcp`**, un serveur Model Context Protocol (MCP) standard pour les clients d'IA externes.

![Bulle flottante et fenêtre de chat Klyntone AI](../../screenshots/ai-agent-floating-chat.png)

---

## Ouvrir le chat IA flottant

- Cliquez sur la **bulle circulaire avec l'icône IA** en bas à droite de l'espace de travail, appuyez sur **`Ctrl+Shift+I`**, ou ouvrez **`Ctrl+K`** et recherchez **`AI Agent Panel`**.
- Déplacez et redimensionnez librement la fenêtre flottante, puis cliquez sur **`−`** pour la réduire en bulle.
- Utilisez **Nouveau chat** pour démarrer une nouvelle discussion, **Historique** (icône d'horloge) pour reprendre ou supprimer les conversations enregistrées du projet, ou **Paramètres** pour configurer les fournisseurs, les clés API et la sécurité.
- L'activité des outils en arrière-plan est regroupée sur une seule ligne compacte (cliquez pour développer) et le presse-papiers (`Ctrl+C`/`Ctrl+V` + bouton Copier) fonctionne dans le champ de saisie et les messages.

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
- **Annulation par tour** : Toutes les modifications d'une réponse sont regroupées en une seule transaction. Appuyez sur **`Ctrl+Z`** ou cliquez sur **`Undo turn`** sur la carte de l'assistant pour tout annuler en une fois.
- **Mode d'approbation** : Choisissez **Auto** pour un flux continu, ou **Confirm destructive** dans **Paramètres** afin d'approuver ou refuser la suppression de pistes/clips, l'écrasement de projets/fichiers, le remplacement de la chaîne Master ou le chargement de plugins externes.
- **Historique par projet** : Les conversations sont enregistrées automatiquement par projet dans `~/.local/share/klyntone/agent_chats/` et restaurées à l'ouverture du projet.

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
