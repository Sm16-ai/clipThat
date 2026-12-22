# PROGRESS — Sm16 / Tm26 Clip That

Suivi strict de l'exécution séquentielle de `SPEC.md` avec portes de validation et checkpoints Git.

---

## Phase 0 : Vérification & Auto-installation de l'environnement Windows
- [x] Vérifier `git`, `rustc`, `cargo`, `node`, `npm`, `ffmpeg`, compilateur C/C++ et WebView2
- [x] Installer les outils manquants (`Gyan.FFmpeg`, `OpenJS.NodeJS.LTS`) et persister le `PATH`
- [x] Initialiser le dépôt Git (`git init`), créer `.gitignore` et `PROGRESS.md`
- [x] Validation Phase 0 (`rustc --version`, `cargo --version`, `node --version`, `npm --version`, `ffmpeg -version`) + commit `chore(phase-0): setup environment and progress tracker`

## Phase 1 : Monorepo, Contrats Partagés (`crates/shared`) & Base SQLite
- [x] Initialiser le workspace Cargo (`crates/shared`, `crates/server`, `crates/capture-engine`) et `apps/web` (Vite + React + TS + Tailwind + Lucide)
- [x] Définir tous les DTOs/contrats sérialisables dans `crates/shared` avec tests unitaires
- [x] Rédiger les migrations SQLite complètes (`crates/server/migrations/0001_initial.sql`) avec tous les index requis
- [x] Validation Phase 1 (`cargo check --workspace`, `cargo test -p shared`) + commit `feat(phase-1): monorepo scaffold, shared contracts, and sqlite schema`

## Phase 2 : Serveur Rust (`crates/server`), Sécurité & Connecteur Google Drive
- [x] Implémenter Axum + SQLite WAL + migrations embarquées + seed Argon2id (`Sm16` / `Tm26`, sans route `/register`)
- [x] Implémenter auth (cookies `HttpOnly`/`SameSite=Lax`/`Secure` + Bearer token), rate-limit `/api/auth/login`, URLs signées HMAC, chiffrement AES-256-GCM des tokens Drive, en-têtes sécurité, contrôle strict `owner_id` (`403 Forbidden`)
- [x] Implémenter CRUD complet (clips, captures, renommage, albums, mots-clés, favoris, réactions `😂 🔥 👍 🤯 💀`, commentaires, changement mot de passe, liens de partage révocables + OpenGraph `/s/:token`)
- [x] Implémenter client Google Drive API v3 (`drive.file`, OAuth `/api/admin/drive/connect` & `callback`, resumable upload création & remplacement, suppression, proxy streaming `Range` / `206 Partial Content`, cache miniatures `/data/thumbnails`, quota Drive, service SPA statique)
- [x] Écrire et valider les tests d'intégration (`cargo test -p server` à 100 %) + commit `feat(phase-2): axum server, auth security, permissions, and google drive api`

## Phase 3 : Moteur de Capture Natif Windows (`crates/capture-engine`)
- [x] Détection de fenêtre de jeu actif + table d'alias personnalisable + recherche PID processus
- [x] Capture `Windows.Graphics.Capture` fenêtre jeu uniquement (zéro bascule bureau) + encodeur GPU auto-détecté (NVENC / AMF / QSV / fallback libx264) + ring buffer circulaire unique en RAM
- [x] Capture audio multi-piste WASAPI (Process Loopback jeu, Micro sélectionné, Process Loopback Discord) + muxing MP4 `-movflags +faststart` (Piste 1 mix + Pistes 2–4 isolées)
- [x] Capture screenshot (`F7`), hooks clavier globaux configurables (`F7`/`F8`/`F9`) et 4 sons de feedback WAV synthétisés via `rodio` (zéro overlay)
- [x] Module éditeur FFmpeg : filmstrip, démuxage pistes isolées `-c copy`, Trim lossless `-c copy`, Cut/Split, Vitesse/Ralenti (`atempo`), Crop, Mixeur multi-pistes, Export Discord `< 9.5 Mo`
- [x] Validation Phase 3 (`cargo check -p capture-engine`, `cargo test -p capture-engine`) + commit `feat(phase-3): windows capture engine, wasapi multitrack, hotkeys, and ffmpeg editor`

## Phase 4 : Application Desktop Tauri v2 (`apps/desktop`)
- [x] Configurer Tauri v2 + destruction complète de WebView2 à la fermeture/minimisation dans le System Tray + recréation dynamique (`Sm16 Clip That` / `Tm26 Clip That`)
- [x] Implémenter commandes Tauri (capture status, périphériques audio, `%APPDATA%\ClipThat\config.json`, démarrage auto Windows `HKCU\...\Run`, stockage token dans Windows Credential Manager via `keyring`, éditeur FFmpeg + progression + export Discord + presse-papiers `CF_HDROP`)
- [x] Implémenter file d'upload Google Drive 100 % autonome en Rust (resumable upload + confirmation serveur + suppression immédiate des fichiers temporaires + reprise résiliente hors-ligne)
- [x] Préparer configuration sidecar FFmpeg pour packaging `.msi`/`.exe`
- [x] Validation Phase 4 (`cargo check --workspace`) + commit `feat(phase-4): tauri desktop shell, zero-webview tray, keyring, and drive upload queue`

## Phase 5 : Frontend Unifié Desktop + Web Mobile (`apps/web`)
- [x] Implémenter la DA stricte Medal noire mate anti-tics IA (`#0B0B0D` / `#121215` / `#16161A` / `#222227`, thèmes Bordeaux `Sm16` / Violet `Tm26`, `tabular-nums`, zéro glassmorphism/néon/emoji hors réactions)
- [x] Écran de connexion, Top bar Desktop (statut jeu temps réel, keycaps `[F8]` `[F9]` `[F7]`, sync Drive, contrôles fenêtre), rail gauche (`Ma Bibliothèque` / `Bibliothèque de l'autre` / `Paramètres`), sidebar (`Clips`, `Captures d'écran`, `Favoris`, `Jeux`, `Mots-clés`, `Albums`, jauge stockage Drive 5 To)
- [x] Grille chronologique avec séparateurs de date, filtres compacts, recherche instantanée, cartes 16:9, popover rapide de mots-clés cumulables et assignation d'albums
- [x] Gestionnaire de mots-clés perso, page Paramètres (sections locales masquées en Web, changement mot de passe, connexion Drive admin) et responsive mobile fluide
- [x] Validation Phase 5 (`tsc --noEmit`, `npm run build`) + commit `feat(phase-5): medal-inspired frontend for desktop and mobile web`

## Phase 6 : Modale Lecteur, Éditeur Visuel Complet & Social
- [x] Modale plein cadre Clip & Lightbox Capture d'écran avec flèches `<` `>`, lecteur central, overlay Crop interactif et timeline filmstrip (zoom, `-5s`/`+5s`, poignées trim, marqueurs cut/split)
- [x] Panneau `Détails` (titre + mots-clés cumulables, albums, jeu, date, barre réactions `😂 🔥 👍 🤯 💀`, commentaires horodatés, partage révocable) et respect strict lecture seule sur les clips de l'autre profil
- [x] Onglet `Édition` Desktop : pré-écoute temps réel Web Audio API des pistes isolées (Jeu/Micro/Discord), Trim/Cut/Vitesse/Crop/Mixeur, Export Discord `< 10 Mo`, Sauvegarde Drive (Remplacer ou Nouvelle copie) avec progression temps réel
- [x] Validation Phase 6 (`tsc --noEmit`, `npm run build`, `cargo check --workspace`) + commit `feat(phase-6): clip modal, full visual editor, reactions, and comments`

## Phase 7 : Packaging Docker, Build Final & Documentation Déploiement
- [x] Créer `Dockerfile` multi-stage optimisé, `docker-compose.yml` (volume `./data:/data`, prêt Cloudflare Tunnel) et `.env.example` complet
- [x] Rédiger `README.md` complet en français (Google Cloud Console OAuth `drive.file`, `.env`, déploiement Docker VPS -> PC portable RTX 2050 + `cloudflared`, build Windows `npm run tauri build`)
- [x] Validation Finale (`cargo check --workspace`, `cargo test --workspace`, `npm run build`) + commit `chore(phase-7): docker deployment, docs, and final verification`

---

## Décisions techniques
- **Phase 0 :** Environnement vérifié et installé : `git 2.54.0`, `rustc/cargo 1.100.1`, `node v26.15.1` (`npm.cmd` utilisé sous PowerShell 5.1 à cause de la politique d'exécution `npm.ps1`), `ffmpeg 9.1`, `WebView2 159.0.4402.72`. Toolchain Rust active `stable-x86_64-pc-windows-gnu` avec WinLibs GCC 16.2.0 (MSVC Build Tools non installé dans un shell non-élevé ; bascule `msvc` possible ultérieurement si besoin).
- **Phase 1 :** Contrats DTOs partagés verrouillés dans `crates/shared` (4 tests unitaires verts), migrations SQLite complètes créées dans `crates/server/migrations/0001_initial.sql` (11 tables + 10 index), frontend `apps/web` initialisé (React 18 + TS + Vite + Tailwind v3 + Lucide). `apps/desktop/src-tauri` sera ajouté au workspace en Phase 4.
- **Phase 2 :** Serveur Axum complet avec URLs signées HMAC-SHA256 (15 min) pour un streaming `<video>`/`<img>` identique sur Tauri Desktop et Web mobile, chiffrement AES-256-GCM des tokens OAuth Google Drive en SQLite, fallback `404` JSON dédié sous `/api` (garantissant l'absence de `/api/auth/register`), et trait `DriveStorage` avec `GoogleDriveClient` + `MockDriveClient` (3/3 tests d'intégration verts).
- **Phase 3 :** Moteur natif Windows `crates/capture-engine` compilé et testé (7/7 tests verts) avec `windows 0.58` (WGC fenêtre jeu uniquement, WASAPI Process Loopback par PID jeu & Discord + micro, hook clavier bas-niveau `WH_KEYBOARD_LL`), `rodio` pour 4 sons WAV synthétisés en mémoire, ring buffer circulaire RAM unique et générateur FFmpeg complet (trim lossless `-c copy`, cut/split, `atempo` chaîné, crop, mixeur 3 pistes préservant les pistes isolées, calcul bitrate Discord `< 9.5 Mo`). Dépendances Windows isolées sous `[target.'cfg(windows)'.dependencies]` pour compatibilité Docker Linux.
- **Phase 4 :** Shell Desktop Tauri v2 validé (`cargo check --workspace` vert) : destruction complète de WebView2 (`window.destroy()`) à la fermeture vers le System Tray et recréation dynamique, coffre-fort Windows `keyring`, démarrage auto `HKCU\...\Run`, file d'upload resumable Drive 100 % Rust avec purge immédiate des fichiers temporaires après `200 OK`, serveur local loopback (`127.0.0.1:0`) pour pré-écoute éditeur, presse-papiers `CF_HDROP`, et surcharge `tauri.bundle.conf.json` pour le sidecar FFmpeg. Note Windows GNU : définir `CARGO_TARGET_DIR` sans espaces (ex. `C:\Games\clipthat-target`) car GNU `windres` ne tolère pas les espaces dans `OUT_DIR`.
- **Phase 5 :** Frontend unifié React/TS/Tailwind v3 compilé sans erreur (`tsc --noEmit` + `vite build`) respectant strictement la DA Medal noire mate (zéro glassmorphism/néon/emoji hors réactions), avec thèmes dynamiques Bordeaux (`Sm16`) et Violet (`Tm26`), détection Desktop Tauri via `@tauri-apps/api`, client API unifié (cookie Web / Bearer keyring Desktop), séparateurs de date horizontaux, popover rapide de mots-clés cumulables et navigation responsive mobile.
- **Phase 6 :** Modale plein cadre Clip & Lightbox Capture d'écran implémentée (`MediaModal`, `FilmstripTimeline`, `CropOverlay`, `DetailsPanel`, `EditorPanel`, `AudioMixerPreview`) : pré-écoute temps réel des 3 pistes isolées via Web Audio API (`GainNode` Jeu/Micro/Discord synchronisés à la vidéo mutée), indicateur `Copie sans perte (-c copy)` sur trim pur, export Discord `< 10 Mo` + presse-papiers Windows, sauvegarde Drive (Remplacer ou Nouvelle copie) avec barre de progression temps réel, et nettoyage automatique des fichiers temporaires à la fermeture.
- **Phase 7 :** `Dockerfile` multi-stage isolant un workspace serveur-only (`shared` + `server`) pour éviter tout téléchargement de dépendances Windows/Tauri sous Linux, `docker-compose.yml` prêt Cloudflare Tunnel, `.env.example` et `README.md` complets. `clipthat-desktop` configuré en `crate-type = ["rlib"]` (Desktop uniquement) pour éviter la limite d'ordinaux PE DLL sous MinGW. Validation finale verte : `tsc --noEmit`, `vite build`, `cargo check --workspace`, `cargo test --workspace` (14/14 tests verts).
- **Post-Phase 7 (Fix Desktop & Vérification live) :** Passage explicite du `tokio::runtime::Handle` Tauri dans `.setup(...)` (`apps/desktop/src-tauri/src/lib.rs`, `upload_queue.rs`, `crates/capture-engine/src/manager.rs`) pour éliminer le panic Tokio au démarrage Desktop ; ajout de l'exception `!apps/**/*.ts` dans `.gitignore` afin de versionner tous les fichiers TypeScript de `apps/web` ; proxy Vite dynamique aligné sur le `PORT` du `.env` ; ajout de l'utilitaire CLI `reset-passwords` (`crates/server/src/bin/reset_passwords.rs`) et nettoyage des warnings Cargo.

- **Post-Phase 7 (Correctifs test réel en jeu — 7 points) :**
  1. **Login résilient** : timeout `AbortController`, formatage d'erreurs Tauri/HTTP, reset systématique `loading`, commandes keyring/config en `spawn_blocking`, rate-limit ne comptant que les échecs et réinitialisé sur succès.
  2. **Latence hotkeys `F7`/`F8`/`F9`** : WAV pré-synthétisés en cache (`OnceLock`), anti-rebond 350 ms, bip joué immédiatement avant encodage/écriture/muxing, flush MPEG-TS 188 octets toutes les 300 ms.
  3. **Synchro A/V 1:1** : thread Frame Pacer `Instant` découplé de WGC + `-use_wallclock_as_timestamps 1` + `setpts=PTS-STARTPTS` + `-fps_mode cfr`, rééchantillonnage micro 48 kHz + comblement silence horloge système WASAPI, alignement exact durée audio/vidéo et `-fflags +genpts -avoid_negative_ts make_zero -shortest` (vérifié par test `ffprobe`).
  4. **Qualité vidéo HQ** : profil NVENC `-preset p5 -tune hq -rc vbr -cq 19 -b:v 18M+ -maxrate 25M+ -bufsize 36M+ -spatial-aq 1 -temporal-aq 1` (suppression de `-tune ll` et du bitrate par défaut 2 Mbps sur l'éditeur), suppression des downscales redondants en `Source (Native)` / `1440p`.
  5. **Éditeur complet** : pré-écoute vitesse (`0.25x`–`4x`) et `preservesPitch` synchronisés entre `<video>` et les 3 pistes Web Audio API, `asetrate`/`atempo` en export FFmpeg, capture `stderr` FFmpeg, serveur loopback avec `206 Partial Content` + `expose_headers` CORS + `no-store`.
  6. **Vignettes & Captures non noires** : filtrage frames noires WGC + attente frame valide, miniature JPEG 640px (~40 Ko) pour les screenshots + limite `DefaultBodyLimit` 8 Mo sur `/api/media/confirm`, extraction miniature vidéo via `thumbnail=n=24` à 15 % de la durée, fallback serveur screenshot vers Drive et TTL URLs signées porté à 6 h.
  7. **Close-to-Tray zéro WebView2** : interception `RunEvent::ExitRequested` avec `ALLOW_EXIT` (`AtomicBool`), destruction réelle de la fenêtre `main` à la fermeture (`X` / `CloseRequested`) et recréation propre (`#0B0B0D`, `decorations: false`, focus) au clic sur le System Tray.
