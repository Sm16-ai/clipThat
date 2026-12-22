# RÔLE & MODE D'ORCHESTRATION

Tu agis en tant qu'architecte logiciel senior (Planner) et ingénieur full-stack Rust/Windows/Web (Executor) pour concevoir, implémenter, compiler et vérifier une application complète de capture et gestion de clips de jeu vidéo (concurrent ultra-léger de Medal) destinée à deux utilisateurs privés : **Sm16** et **Tm26**.

## PROTOCOLE STRICT D'EXÉCUTION ET DE CHECKPOINTS (ANTI-COUPURE QUOTA)
1. **Ne code pas à l'aveugle.** Avant toute implémentation métier, crée à la racine du dépôt un fichier `PROGRESS.md` contenant la checklist détaillée des Phases 0 à 7 ci-dessous.
2. **Contrats stricts d'abord :** Verrouille les types partagés (`crates/shared`), les schémas SQLite et les contrats API avant d'implémenter le serveur, le moteur Windows et le frontend.
3. **Portes de validation obligatoires à chaque phase :** Une phase n'est considérée terminée qu'après passage au vert de ses commandes de vérification (`cargo check --workspace`, `cargo test`, `npm run build` selon la phase). Ne passe jamais à la phase suivante sur un code qui ne compile pas.
4. **Checkpoints Git :** À la fin de chaque phase validée, coche les items dans `PROGRESS.md`, documente toute décision technique importante en 2-3 lignes dans `PROGRESS.md`, puis exécute un commit Git local propre (`chore(phase-X): <résumé>`).
5. **En cas de reprise de session :** Lis toujours `PROGRESS.md` et `git status` en premier pour reprendre exactement à la première tâche non cochée sans réécrire ce qui compile déjà.

---

# CAHIER DES CHARGES COMPLET (V1)

## 1. Identité, Comptes & Permissions
- **Nom dynamique de l'application :**
  - Si connecté en tant que `Sm16` : **Sm16 Clip That** (titre de fenêtre, logo top-left, tooltip tray, `<title>` web).
  - Si connecté en tant que `Tm26` : **Tm26 Clip That**.
- **Deux comptes privés fixes (`Sm16` et `Tm26`) :**
  - **Aucune route publique d'inscription** (`/register` interdit). Les 2 comptes sont initialisés au premier démarrage du serveur via `.env` (mots de passe initiaux hachés immédiatement en **Argon2id**). Chaque utilisateur peut changer son propre mot de passe depuis ses Paramètres.
- **Permissions strictes côté serveur (`owner_id`) :**
  - Chaque clip, capture d'écran et album appartient à `sm16` ou `tm26`.
  - Un utilisateur peut parcourir librement la bibliothèque de l'autre (streaming, recherche, filtres, téléchargement, ajout à *ses* favoris personnels, réactions emojis et commentaires).
  - Toute mutation sur le contenu de l'autre (renommer, éditer, supprimer, changer d'album, modifier les mots-clés, remplacer sur Drive) est strictement bloquée côté serveur (`403 Forbidden`) et les boutons correspondants sont masqués dans l'UI.
  - Chacun ne peut supprimer que ses propres commentaires.

## 2. Architecture Monorepo & Performance
Crée un monorepo propre :
- `crates/shared` : Structs/DTOs Rust partagés (API, métadonnées clips/screenshots, tags, albums, réactions, commentaires, jobs d'édition).
- `crates/server` : Serveur Rust **Axum + SQLite (`sqlx` avec migrations embarquées)** + client **Google Drive API v3 (OAuth2)** + proxy de streaming vidéo authentifié + service des assets statiques du site web compilé.
- `crates/capture-engine` : Moteur natif Windows pur Rust (capture GPU, audio WASAPI multi-piste, ring buffer RAM, raccourcis globaux, sons de feedback, pipeline FFmpeg).
- `apps/desktop` : Application **Tauri v2** (Windows) consommant `crates/capture-engine` et le frontend partagé.
- `apps/web` : Frontend **React + TypeScript + Vite + Tailwind CSS** compilé à la fois pour Tauri (Desktop) et pour le site web responsive (PC + mobile).
- `docker/` (et racine `Dockerfile` + `docker-compose.yml`) : Packaging du serveur Rust + site web compilé dans un unique conteneur léger avec volume persistant `/data` (SQLite + cache miniatures), prêt pour un VPS temporaire puis migration en 5 min vers un PC portable (RTX 2050) derrière Cloudflare Tunnel.

### Règle critique de consommation minimale (Tauri Desktop)
- **Zéro WebView en jeu :** Quand l'utilisateur ferme la fenêtre (`X`) ou la réduit dans le System Tray, l'application **détruit complètement la fenêtre WebView2** et laisse uniquement le cœur Rust tourner en arrière-plan (capture + ring buffer + hotkeys + upload Drive). Un clic sur l'icône du System Tray recrée la fenêtre instantanément.
- **Zéro overlay visuel en jeu :** Aucun toast Windows ni overlay DirectX. Retour 100 % sonore via 4 sons discrets embarqués (WAV synthétisés ou intégrés dans les assets) :
  1. Clip court réussi (`F8`)
  2. Clip long réussi (`F9`)
  3. Capture d'écran réussie (`F7`)
  4. Erreur / aucun jeu actif ou capture bloquée (pas de bascule automatique sur le bureau).

## 3. Capture Windows, Multi-piste Audio & Raccourcis
- **Capture vidéo (`Windows.Graphics.Capture`) :**
  - Détection automatique de la fenêtre du jeu actif (processus plein écran / borderless, détection du nom du jeu pour pré-remplir la métadonnée `game_name`, avec table d'alias personnalisable).
  - Choix configurable dans les Paramètres : résolution (`720p`, `1080p`, `1440p`, `Native`), FPS (`30`, `60`, `120`), bitrate vidéo, encodeur matériel GPU auto-détecté (**NVENC / AMF / QuickSync** via FFmpeg, fallback libx264 ultrafast uniquement en dernier recours).
- **Ring Buffer unique en RAM :**
  - Maintient un seul buffer circulaire calé sur `max(durée_clip_court, durée_clip_long)` (par défaut 60 s) pour éviter toute usure SSD et ne pas doubler la RAM.
- **Raccourcis globaux (tous reconfigurables dans les Paramètres) :**
  - `F8` : Sauvegarde les **30 dernières secondes** (durée réglable).
  - `F9` : Sauvegarde les **60 dernières secondes** (durée réglable).
  - `F7` : Prend une **capture d'écran** instantanée de la frame courante du jeu (PNG ou WebP haute qualité).
- **Audio Multi-piste natif Windows (WASAPI + Process Loopback) :**
  - Aucune dépendance à VB-Cable / Voicemeeter.
  - Capture séparée : Audio du processus jeu, Audio Discord (ou processus audio secondaire configurable), Entrée Microphone (périphérique sélectionnable dans les Paramètres).
  - **Muxing MP4 compatible partout (`-movflags +faststart`) :**
    - **Piste 1 :** Mix stéréo complet AAC (Jeu + Micro + Discord) pour lecture directe sur navigateur, mobile et Discord.
    - **Pistes 2, 3, 4 :** Pistes isolées (Jeu seul, Micro seul, Discord seul) conservées dans le MP4 uploadé sur Google Drive afin de permettre le remixage audio à tout moment après coup.

## 4. Stockage 100 % Google Drive (5 To) & Sécurité Serveur
- **Workflow 100 % Google Drive (zéro stockage permanent sur le PC) :**
  - À la capture (`F7`/`F8`/`F9`), le fichier + miniature sont écrits dans un dossier temporaire système.
  - L'appli PC demande au serveur Rust une URL d'upload **resumable** Google Drive (le serveur possède le token OAuth2 unique avec le scope restreint `https://www.googleapis.com/auth/drive.file`, pointant vers le dossier configuré `GOOGLE_DRIVE_FOLDER_ID`).
  - L'appli PC uploade le fichier **directement vers Google Drive** (sans saturer la bande passante du serveur maison), puis envoie la confirmation + métadonnées au serveur.
  - Dès confirmation serveur (`200 OK`), **le fichier temporaire local est immédiatement supprimé**.
  - **File de reprise résiliente :** Si le réseau coupe, le fichier reste en file d'attente locale temporaire et reprend l'upload automatiquement au retour de la connexion avant de s'auto-supprimer.
- **Streaming & Miniatures :**
  - Le serveur met en cache les miniatures sur `/data/thumbnails` pour un chargement instantané sur PC et mobile.
  - Le serveur expose `/api/media/:id/stream` qui agit comme proxy HTTP **supportant les requêtes `Range` (`206 Partial Content`)** vers l'API Google Drive v3 (`files.get?alt=media`), permettant un seeking fluide sur PC et mobile.
- **Cybersécurité (site privé derrière login) :**
  - Tout le site et l'API sont protégés par authentification (sauf `/login`, `/api/auth/login` et les liens de partage explicitement activés par leur propriétaire).
  - Web : Cookies de session `HttpOnly`, `SameSite=Lax`, `Secure` (activé automatiquement en prod/HTTPS, configurable via `COOKIE_SECURE=true/false` pour dev local).
  - Desktop Tauri : Token de session stocké exclusivement dans le coffre-fort natif Windows (**crate `keyring` / Windows Credential Manager**), jamais en clair dans le JSON de config.
  - **Rate-limiting** anti-bruteforce sur `/api/auth/login` (ex. 5 tentatives/min par IP).
  - Requêtes SQL 100 % préparées (`sqlx`), en-têtes de sécurité (`X-Content-Type-Options`, `X-Frame-Options`, etc.), validation stricte des entrées.
  - **Lien de partage optionnel et révocable :** Un bouton par clip permet au propriétaire de générer/révoquer un token public aléatoire (désactivé par défaut). La page publique `/s/:token` inclut les balises **OpenGraph (`og:video`, `og:image`, `og:title`)** pour une intégration native dans Discord.
- **Initialisation OAuth Drive simple :**
  - Routes admin authentifiées `/api/admin/drive/connect` et `/api/admin/drive/callback` permettant de lier le compte Google Drive 5 To en un clic depuis le navigateur et de stocker le refresh token chiffré (ou sécurisé) en base SQLite, avec rafraîchissement automatique de l'access token.

## 5. Organisation, Navigation, Tags & Interactions
- **Vues séparées :** Onglet **Clips** et onglet **Captures d'écran** distincts dans la sidebar, partageant le même système de dates, albums, mots-clés, recherche et réactions.
- **Affichage chronologique avec séparateurs de date :**
  - Chaque carte affiche sa date.
  - Les éléments sont regroupés par journée avec une **ligne horizontale de séparation de date** (ex. `Aujourd'hui`, `Hier`, `12 décembre 2026` + jeu associé).
- **Constructeur de titres par mots-clés cumulables :**
  - Chaque utilisateur gère sa propre liste de mots-clés rapides (ex. `Double`, `Flip Reset`, `Musty`, `Air Dribble`, `Clutch`), synchronisée sur le serveur.
  - Cliquer sur plusieurs mots-clés à la suite les assemble automatiquement dans le titre (ex. clic `Double` + clic `Flip Reset` → `Double Flip Reset`), tout en laissant l'édition libre au clavier.
  - Ce constructeur est accessible **à deux endroits** :
    1. En **popover rapide directement sur la carte** de la grille (clic sur le titre ou bouton tag → sélection en 1 seconde → Entrée).
    2. Dans le **panneau latéral Détails** de la vue clip/capture.
- **Albums personnalisés :** Création, renommage, suppression d'albums perso dans la sidebar (avec compteur d'éléments et miniature), et assignation rapide d'un clip/capture à un ou plusieurs albums.
- **Recherche & Filtres :** Barre de recherche instantanée par nom/mots-clés + filtres compacts (Jeu, Mot-clé `#`, Album, Favoris, Tri récent/ancien/poids).
- **Réactions rapides & Commentaires :**
  - Barre de réactions rapides en 1 clic (`😂`, `🔥`, `👍`, `🤯`, `💀`) avec compteurs par clip/capture (un clic ajoute/retire la réaction de l'utilisateur connecté).
  - Fil de commentaires horodatés avec auteur (`Sm16` / `Tm26`), permettant aux deux amis de commenter leurs clips.

## 6. Éditeur Vidéo Complet (V1)
Accessible en ouvrant un clip dans la modale dédiée (uniquement modifiable par son propriétaire sur Desktop, lecture + détails + réactions + commentaires + téléchargement sur Web et pour l'autre profil) :
- **Modale plein cadre façon Medal (zéro publicité) :**
  - Flèches `<` et `>` de chaque côté du lecteur pour passer au clip précédent/suivant.
  - Lecteur vidéo central 16:9 avec contrôles épurés (play/pause, temps, volume, plein écran).
  - **Timeline filmstrip en bas** (bande de miniatures générées), curseur de lecture, boutons `-5s` / `+5s`, slider de zoom de la timeline, poignées de trim début/fin.
  - **Panneau latéral droit** avec onglets `Détails` (Titre + chips de mots-clés cumulables, Albums, Jeu, Date, Réactions, Commentaires) et `Édition`.
- **Outils d'édition FFmpeg (accélération GPU si dispo) :**
  1. **Trim (début/fin) :** Si seul le trim est utilisé (aucun autre filtre ni remix audio), utiliser la copie de flux sans ré-encodage (`-c copy`) pour un rendu quasi instantané sans perte.
  2. **Cut / Split :** Permettre de découper des segments et supprimer une portion au milieu du clip.
  3. **Vitesse / Ralenti :** Presets (`0.25x`, `0.5x`, `0.75x`, `1x`, `1.5x`, `2x`) sur le clip entier ou un segment découpé, avec option audio pitch-corrigé (`atempo`) ou muet.
  4. **Recadrage (Crop) :** Prévisualisation interactive sur le lecteur avec ratios `Libre`, `16:9`, `9:16` (vertical), `1:1`.
  5. **Mixeur Audio Multi-pistes :** Sliders de volume (0 % à 200 %) + bouton Mute indépendants pour **Jeu (Piste 2)**, **Micro (Piste 3)** et **Discord (Piste 4)**, régénérant proprement la **Piste 1 (mix complet)** tout en conservant les pistes isolées dans le MP4 final.
  6. **Export rapide Discord (< 10 Mo) :** Calcul automatique du bitrate vidéo/audio selon la durée pour garantir un fichier MP4 sous **9.5 Mo**, avec sauvegarde locale + option copier le fichier dans le presse-papiers Windows.
  7. **Sauvegarde Cloud :** Choix entre **Remplacer le clip sur Drive** (met à jour le même fichier Drive sans casser son lien) ou **Enregistrer comme nouveau clip**, suivi de la suppression automatique des fichiers temporaires locaux.

## 7. Paramètres Locaux (Desktop) vs Serveur
- **Stockés localement dans `%APPDATA%\ClipThat\config.json` (Desktop uniquement) :**
  - URL du serveur, périphériques audio (micro, sortie jeu, processus Discord), paramètres vidéo (résolution, FPS, bitrate, encodeur GPU), durées `F8`/`F9`, raccourcis clavier `F7`/`F8`/`F9`, volume et activation des sons de feedback, démarrage automatique avec Windows (clé Registre `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, sans privilèges admin).
- **Stockés sur le serveur (SQLite) :**
  - Profil, mot de passe, liste de mots-clés personnalisés, albums, favoris, métadonnées clips/captures, réactions, commentaires.

## 8. Direction Artistique Stricte (Reverse-Engineering Medal — ZÉRO TIC IA)
Respecte impérativement ces règles visuelles sur Desktop ET Web (interface entièrement en **français**) :
- **Interdictions strictes (Anti-slop IA) :**
  - **INTERDIT :** glassmorphism (`backdrop-blur` décoratif), halos lumineux/néons, dégradés de fond flashy, cartes sur-arrondies (`rounded-2xl`/`3xl`), ombres portées colorées, animations rebondissantes, emojis dans les menus/titres/boutons de l'UI (les emojis sont autorisés **uniquement** dans la barre de réactions des clips).
- **Palette mate, plate et dense :**
  - Fond principal : `#0B0B0D`
  - Barre supérieure & sidebars : `#121215`
  - Cartes & panneaux : `#16161A` (hover `#1C1C22`)
  - Bordures nettes : `1px solid #222227`
  - Rayons de bordure sobres : `6px` à `8px` max.
  - Typographie : `Inter` / system-ui, dense et lisible, **`font-variant-numeric: tabular-nums`** obligatoire sur toutes les durées (`0:30`), tailles (`56.6 MB`), dates et compteurs. Icônes vectorielles fines monochromes (`lucide-react`).
- **Couleurs d'accent par profil (dosées sobrement sur l'élément actif, le CTA principal et la jauge de stockage uniquement) :**
  - **Sm16 :** Bordeaux profond (`#9E1F3B`, hover `#B92647`, fond subtil `rgba(158, 31, 59, 0.14)`).
  - **Tm26 :** Violet profond (`#7C3AED`, hover `#8B5CF6`, fond subtil `rgba(124, 58, 237, 0.14)`).
- **Layout Desktop fidèle à Medal :**
  - **Top bar (~48px) :** Logo dynamique (`Sm16 Clip That` / `Tm26 Clip That`), flèches retour/avance, statut live (`En attente d'un jeu` ou nom du jeu détecté), **keycaps clavier réalistes** (`[F8] Clip 30s`, `[F9] Clip Long 1m`, `[F7] Capture`), statut sync Drive, pastille profil actif, contrôles de fenêtre natifs/custom.
  - **Rail d'icônes gauche (~56px) :** Ma Bibliothèque, Bibliothèque de l'autre (`Tm26` ou `Sm16`), Paramètres (en bas).
  - **Sidebar Bibliothèque (~220px) :** `Clips` (compteur), `Captures d'écran` (compteur), section `COLLECTIONS` (`Favoris`, `Jeux`, `Mots-clés`, `Albums` + bouton `+` et liste des albums avec compteur), et en bas une jauge compacte `STOCKAGE DRIVE` (espace utilisé / 5 To).
  - **Grille principale :** Barre de filtres compacte (Jeu, Mot-clé `#`, Album, Tri) + compteur total + champ `Rechercher` aligné à droite. Groupes séparés par une **ligne horizontale par date** (`Aujourd'hui`, `Hier`, `12 décembre 2026` + jeu). Cartes 16:9 propres : miniature pleine largeur avec badge durée noir en bas à droite (`0:30`), titre cliquable (ouvre popover tags), ligne de métadonnées compacte (icône jeu • icône Drive • poids • date), pied discret (réactions/commentaires, lien de partage, ouvrir éditeur).
- **Web Mobile Responsive :** Même DA noire mate, sidebar repliée en tiroir/navigation basse, grille 1–2 colonnes, lecteur vidéo tactile fluide.

---

# PLAN D'EXÉCUTION SÉQUENTIEL (CHECKPOINTS OBLIGATOIRES)

## Phase 0 : Vérification & Auto-installation de l'environnement Windows
1. Vérifie dans le terminal la présence de : `git`, `rustc`, `cargo`, `node`, `npm`, `ffmpeg`, les **Visual Studio C++ Build Tools** (`cl.exe` / linker MSVC) et **WebView2**.
2. Installe automatiquement via `winget` (mode silencieux quand supporté) uniquement les outils manquants (`Rustlang.Rustup`, `OpenJS.NodeJS.LTS`, `Gyan.FFmpeg`, `Git.Git`, `Microsoft.VisualStudio.2022.BuildTools` avec workload C++ si absent). Recharge le `PATH` dans la session shell après installation.
3. Initialise le dépôt Git (`git init`) et crée `.gitignore` + `PROGRESS.md`.
4. **Validation Phase 0 :** `rustc --version`, `cargo --version`, `node --version`, `ffmpeg -version` réussissent tous. Commit `chore(phase-0): setup environment and progress tracker`.

## Phase 1 : Monorepo, Contrats Partagés (`crates/shared`) & Base SQLite
1. Initialise le workspace Cargo + projet Vite/React/TS/Tailwind dans `apps/web`.
2. Définis dans `crates/shared` tous les types/DTOs sérialisables (`UserProfile`, `MediaItem`, `MediaType`, `Album`, `KeywordTag`, `Reaction`, `Comment`, `ShareLink`, `EditJobSpec`, `AudioMixConfig`, `LocalConfig`).
3. Rédige les migrations SQLite complètes (`users`, `sessions`, `drive_credentials`, `media_items`, `albums`, `media_albums`, `user_keywords`, `favorites`, `reactions`, `comments`, `share_links`) avec index sur `owner_id`, `media_type`, `created_at` et `game_name`.
4. **Validation Phase 1 :** `cargo check --workspace` et `cargo test -p shared` passent. Mettre à jour `PROGRESS.md` + commit `feat(phase-1): monorepo scaffold, shared contracts, and sqlite schema`.

## Phase 2 : Serveur Rust (`crates/server`), Sécurité & Connecteur Google Drive
1. Implémente le serveur Axum :
   - Seed automatique des comptes `Sm16` et `Tm26` (Argon2id) au démarrage.
   - Auth sécurisée (cookies `HttpOnly`/`Secure`/`SameSite=Lax` + bearer token Desktop), rate-limiting sur `/api/auth/login`, middleware strict d'authentification et vérification `owner_id` (`403 Forbidden`).
   - CRUD complet : clips, captures, renommage, albums, mots-clés perso, favoris, réactions rapides, commentaires, changement de mot de passe, liens de partage révocables + rendu HTML OpenGraph `/s/:token` pour Discord.
   - Client Google Drive API v3 (OAuth2 `drive.file`, routes `/api/admin/drive/connect` et `callback`, rafraîchissement auto du refresh token, création de sessions d'upload *resumable*, remplacement de fichier sur même Drive ID, suppression Drive, proxy streaming `Range`/`206 Partial Content` vers Drive, stockage cache miniatures `/data/thumbnails`, stats de quota Drive).
   - Service des fichiers statiques compilés d'`apps/web` avec fallback SPA.
2. Écris des tests d'intégration (auth, rate-limit, blocage `403` quand Sm16 tente de supprimer/éditer un clip de Tm26, réactions/commentaires).
3. **Validation Phase 2 :** `cargo test -p server` passe à 100 %. Mettre à jour `PROGRESS.md` + commit `feat(phase-2): axum server, auth security, permissions, and google drive api`.

## Phase 3 : Moteur de Capture Natif Windows (`crates/capture-engine`)
1. Implémente la détection du jeu actif sous Windows + résolution du nom de jeu.
2. Implémente la capture vidéo `Windows.Graphics.Capture` de la fenêtre du jeu actif (aucune bascule sur le bureau en cas d'échec) + encodage matériel GPU (NVENC / AMF / QuickSync via pipeline FFmpeg) dans un **ring buffer circulaire unique en RAM** calé sur la durée max configurée.
3. Implémente la capture audio multi-piste **WASAPI** (Process Loopback jeu, Process Loopback Discord/app cible, Micro sélectionné) et le muxing MP4 `-movflags +faststart` (Piste 1 = mix stéréo AAC complet, Pistes 2-4 = pistes isolées).
4. Implémente la capture de screenshot (`F7`), les hooks clavier globaux configurables (`F7`/`F8`/`F9`), et la génération/lecture des 4 sons de feedback distincts (clip court, clip long, screenshot, erreur) via audio natif Rust (ex. `rodio`) sans aucun overlay visuel.
5. Implémente le module **Éditeur FFmpeg** : génération de bande filmstrip, Trim lossless (`-c copy`), Cut/Split, Vitesse/Ralenti, Crop, Mixeur multi-pistes audio (regénération Piste 1 + conservation pistes isolées), et Export Discord (< 9.5 Mo auto-bitrate).
6. **Validation Phase 3 :** `cargo check -p capture-engine` et `cargo test -p capture-engine` (tests unitaires du ring buffer, du générateur de commandes FFmpeg, du calcul de bitrate Discord < 10 Mo et des sons WAV) passent sans erreur. Mettre à jour `PROGRESS.md` + commit `feat(phase-3): windows capture engine, wasapi multitrack, hotkeys, and ffmpeg editor`.

## Phase 4 : Application Desktop Tauri v2 (`apps/desktop`)
1. Configure Tauri v2 avec :
   - **Destruction complète de la WebView2** lors de la fermeture/minimisation dans le System Tray, et recréation propre au clic sur l'icône tray (titre/icône dynamiques `Sm16 Clip That` / `Tm26 Clip That`).
   - Commandes Tauri exposant : état capture en temps réel, périphériques audio Windows disponibles, gestion `%APPDATA%\ClipThat\config.json`, démarrage auto Windows (`HKCU\...\Run`), stockage sécurisé du token de session dans Windows Credential Manager (`keyring`), lancement des jobs d'édition FFmpeg avec progression, export Discord + copie presse-papiers.
   - **Gestionnaire d'upload Drive 100 % cloud :** upload direct vers l'URL resumable retournée par le serveur → confirmation serveur → suppression immédiate du fichier temporaire local, avec file de reprise automatique en cas de coupure réseau.
   - Configuration sidecar FFmpeg prête pour le packaging `.msi`/`.exe`.
2. **Validation Phase 4 :** `cargo check --workspace` passe proprement. Mettre à jour `PROGRESS.md` + commit `feat(phase-4): tauri desktop shell, zero-webview tray, keyring, and drive upload queue`.

## Phase 5 : Frontend Unifié Desktop + Web Mobile (`apps/web`)
1. Implémente l'UI complète en français respectant strictement la DA **Medal anti-tics IA** (`#0B0B0D` / `#121215` / `#16161A` / `#222227`, thèmes dynamiques **Bordeaux** pour `Sm16` et **Violet** pour `Tm26`, `tabular-nums`, zéro néon/glassmorphism/emoji hors réactions).
2. Implémente :
   - Écran de connexion épuré (`Sm16` / `Tm26`).
   - Layout Desktop (Top bar avec statut jeu temps réel & keycaps `[F8]` `[F9]` `[F7]`, rail d'icônes gauche avec switch `Ma Bibliothèque` / `Bibliothèque de Tm26 ou Sm16`, sidebar `Clips`, `Captures d'écran`, `Favoris`, `Jeux`, `Mots-clés`, `Albums` + jauge stockage Drive 5 To).
   - Grille principale : filtres compacts, recherche instantanée, **séparateurs horizontaux par date**, cartes 16:9 avec date et **popover rapide de mots-clés cumulables** + assignation album rapide.
   - Gestionnaire de mots-clés cumulables perso et d'albums perso.
   - Page Paramètres (sections locales Desktop masquées proprement en mode Web + sécurité/changement mot de passe + lien connexion Drive admin).
   - Adaptation **responsive mobile** fluide pour le site web.
3. **Validation Phase 5 :** `npm run build` et vérification TypeScript (`tsc --noEmit`) passent sans erreur. Mettre à jour `PROGRESS.md` + commit `feat(phase-5): medal-inspired frontend for desktop and mobile web`.

## Phase 6 : Modale Lecteur, Éditeur Visuel Complet & Social
1. Implémente la modale Clip/Capture façon Medal :
   - Lecteur central + flèches `<` `>` clip précédent/suivant.
   - Timeline filmstrip interactive avec zoom, `-5s`/`+5s`, poignées de trim, marqueurs cut/split.
   - Panneau droit `Détails` (titre + chips mots-clés cumulables, albums, jeu, date, **barre de réactions rapides `😂 🔥 👍 🤯 💀`**, fil de commentaires horodatés, génération/révocation lien de partage) et onglet `Édition` (Trim, Cut/Split, Vitesse/Ralenti, overlay Crop interactif, Mixeur 3 pistes Jeu/Micro/Discord, Export Discord < 10 Mo, Sauvegarder sur Drive : Remplacer ou Nouvelle copie, avec barre de progression temps réel).
   - Respect visuel strict des permissions en lecture seule sur les clips de l'autre utilisateur.
2. **Validation Phase 6 :** `npm run build` et `cargo check --workspace` passent. Mettre à jour `PROGRESS.md` + commit `feat(phase-6): clip modal, full visual editor, reactions, and comments`.

## Phase 7 : Packaging Docker, Build Final & Documentation Déploiement
1. Crée un `Dockerfile` multi-stage optimisé (compile `apps/web` + `crates/server`, image finale minimale avec certificats CA et `sqlite`), un `docker-compose.yml` (volume `./data:/data`, prêt pour Cloudflare Tunnel), et un `.env.example` complet et commenté.
2. Rédige un `README.md` clair en français expliquant étape par étape :
   - Configuration Google Cloud Console (Drive API + OAuth Production + `drive.file`).
   - Remplissage du `.env` et autorisation Drive initiale.
   - Déploiement Docker sur VPS puis migration sur PC portable + Cloudflare Tunnel (`cloudflared`).
   - Compilation de l'installeur Windows (`npm run tauri build`) pour `Sm16` et `Tm26`.
3. **Validation Finale :** Exécute `cargo check --workspace`, `cargo test --workspace`, et `npm run build`. Marque toutes les phases terminées dans `PROGRESS.md` et commit `chore(phase-7): docker deployment, docs, and final verification`.

## PRÉCISIONS TECHNIQUES CRITIQUES (ANTI-BUGS)
- **Streaming vidéo authentifié sur Tauri Desktop :** Ne dépends pas des cookies cross-origin ni des headers custom sur les balises `<video>`/`<img>`. Implémente un **mini-proxy HTTP local dans le backend Rust Tauri** (qui injecte le Bearer token du `keyring` et relaie les requêtes `Range` vers le serveur Axum) OU des **URLs signées HMAC à courte durée de vie** (ex. 15 min) délivrées par l'API authentifiée, afin que le streaming fonctionne de façon identique sur Desktop Tauri et sur Web mobile.
- **Upload 100 % autonome en arrière-plan (sans WebView) :** Toute la file d'upload vers Google Drive (`resumable upload` + confirmation serveur + suppression du fichier temporaire) tourne exclusivement dans le **backend Rust de Tauri** (`reqwest`), afin que les captures `F7`/`F8`/`F9` s'uploadent et se purgent même quand la fenêtre WebView2 est détruite dans le System Tray.
- **Pré-écoute temps réel du mixeur audio dans l'éditeur :** Lors de l'ouverture de l'onglet `Édition` sur Desktop, FFmpeg démuxe rapidement les pistes isolées (Pistes 2, 3, 4) sans ré-encodage (`-c copy`) vers des fichiers audio temporaires lus en synchronisation via **Web Audio API** (vidéo mutée), permettant d'entendre en direct l'effet des sliders Jeu / Micro / Discord avant de lancer le rendu final.
- **Vue Capture d'écran & Consultation de l'autre profil :** Cliquer sur une capture d'écran (`F7`) ouvre une modale lightbox avec le même panneau `Détails` (titre + mots-clés cumulables, albums, jeu, date, réactions, commentaires, lien de partage, téléchargement). Lorsqu'un utilisateur consulte la bibliothèque de l'autre profil, l'application conserve son propre nom et sa propre couleur d'accent, et affiche un indicateur sobre `Bibliothèque de [Autre] • Lecture seule`.