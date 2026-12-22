# Sm16 / Tm26 Clip That

Application privée et ultra-légère de capture, gestion et édition de clips de jeu vidéo (concurrent privé de Medal), conçue exclusivement pour **Sm16** et **Tm26**, avec stockage **100 % Google Drive (5 To)** et **zéro WebView2 en jeu**.

---

## Architecture du Monorepo

- `crates/shared` : Contrats/DTOs Rust partagés (profils, médias, albums, mots-clés, réactions, commentaires, éditeur, config locale).
- `crates/server` : Serveur Rust **Axum + SQLite (`sqlx` WAL, migrations embarquées)**, authentification **Argon2id** (sans route `/register`), URLs signées HMAC, proxy streaming `Range` (`206 Partial Content`) vers Google Drive API v3, cache miniatures `/data/thumbnails`, liens de partage révocables avec balises OpenGraph Discord (`/s/:token`).
- `crates/capture-engine` : Moteur natif Windows pur Rust (`Windows.Graphics.Capture` fenêtre de jeu uniquement, audio multi-piste **WASAPI + Process Loopback** jeu/micro/Discord sans VB-Cable, ring buffer circulaire unique en RAM, raccourcis globaux `F7`/`F8`/`F9`, 4 sons de feedback WAV sans overlay, éditeur FFmpeg GPU).
- `apps/desktop` : Application Windows **Tauri v2** (destruction complète de WebView2 à la fermeture dans le System Tray, coffre-fort Windows `keyring`, file d'upload Google Drive 100 % autonome en Rust avec purge immédiate des fichiers temporaires).
- `apps/web` : Frontend unifié **React + TypeScript + Vite + Tailwind CSS** (Desktop + Web mobile responsive, DA noire mate fidèle à Medal, thèmes dynamiques Bordeaux pour `Sm16` et Violet pour `Tm26`).

---

## 1. Configuration Google Cloud Console (Google Drive 5 To)

1. Rendez-vous sur [Google Cloud Console](https://console.cloud.google.com/) et créez un nouveau projet (ex. `ClipThat`).
2. Dans **API et services → Bibliothèque**, activez **Google Drive API**.
3. Dans **API et services → Écran de consentement OAuth** :
   - Choisissez **Externe**, renseignez le nom de l'application (`Clip That`).
   - Ajoutez uniquement le champ d'application (scope) restreint :
     `https://www.googleapis.com/auth/drive.file`
   - Passez l'application en **Production** (évite l'expiration du refresh token après 7 jours).
4. Dans **API et services → Identifiants → Créer des identifiants → ID client OAuth** :
   - Type : **Application Web**.
   - URI de redirection autorisé :
     - En production : `https://clips.votre-domaine.fr/api/admin/drive/callback`
     - En dev local : `http://127.0.0.1:8080/api/admin/drive/callback`
   - Copiez le **Client ID** et le **Client Secret**.
5. Sur votre Google Drive 5 To, créez un dossier dédié (ex. `ClipThat`) et récupérez son ID dans l'URL (`https://drive.google.com/drive/folders/<GOOGLE_DRIVE_FOLDER_ID>`).

---

## 2. Configuration `.env` & Autorisation Drive initiale

1. Copiez `.env.example` en `.env` à la racine du projet :
   ```bash
   cp .env.example .env
   ```
2. Renseignez :
   - `PUBLIC_BASE_URL` (ex. `https://clips.votre-domaine.fr`)
   - `COOKIE_SECURE=true` en HTTPS (`false` uniquement en local HTTP)
   - `APP_SECRET` (chaîne aléatoire de 64 caractères : `openssl rand -hex 32`)
   - `SM16_INITIAL_PASSWORD` et `TM26_INITIAL_PASSWORD`
   - `GOOGLE_CLIENT_ID`, `GOOGLE_CLIENT_SECRET`, `GOOGLE_REDIRECT_URI`, `GOOGLE_DRIVE_FOLDER_ID`
3. Démarrez le serveur, connectez-vous sur le site avec `Sm16` ou `Tm26`, ouvrez **Paramètres → Google Drive** et cliquez sur **Connecter Google Drive**.
4. Autorisez l'accès avec le compte 5 To : le serveur stocke immédiatement le `refresh_token` chiffré en **AES-256-GCM** dans SQLite (`/data/clipthat.db`) et renouvelle les access tokens automatiquement.

---

## 3. Déploiement Docker sur VPS puis Migration en 5 min vers PC Portable (RTX 2050)

### A. Déploiement sur VPS
```bash
git clone <url-du-repo> clipthat
cd clipthat
cp .env.example .env
# Éditez .env avec vos valeurs de production
docker compose up -d --build
```
Placez votre reverse proxy HTTPS (Caddy, Nginx ou Cloudflare Tunnel) devant `127.0.0.1:8080`.
Toutes les données persistantes (base SQLite + cache miniatures) résident uniquement dans `./data`.

### B. Migration en 5 minutes vers un PC portable derrière Cloudflare Tunnel
1. Arrêtez le conteneur sur le VPS : `docker compose down`.
2. Copiez le dossier `./data` et le fichier `.env` sur le PC portable (via `scp` / clé USB).
3. Dans [Cloudflare Zero Trust](https://one.dash.cloudflare.com/) → **Networks → Tunnels**, créez un tunnel pointant `https://clips.votre-domaine.fr` vers `http://clipthat:8080` et copiez le `TUNNEL_TOKEN`.
4. Ajoutez `CLOUDFLARE_TUNNEL_TOKEN=...` dans `.env`, décommentez le bloc `cloudflared` dans `docker-compose.yml`, puis lancez :
   ```bash
   docker compose up -d --build
   ```
5. Aucune ouverture de port box n'est nécessaire : les deux applis Desktop (`Sm16` et `Tm26`) et le site web mobile basculent instantanément sans changer d'URL.

---

## 4. Compilation de l'installeur Windows (`.msi` / `.exe`)

### Prérequis Windows
- Rust (`rustup`), Node.js LTS, FFmpeg, WebView2 Runtime.
- *(Note toolchain GNU Windows)* Si le dossier du projet contient des espaces, définissez `CARGO_TARGET_DIR` vers un chemin sans espaces avant la compilation :
  ```powershell
  $env:CARGO_TARGET_DIR = "C:\Games\clipthat-target"
  ```

### Embarquer FFmpeg en sidecar (recommandé pour distribution)
Copiez `ffmpeg.exe` et `ffprobe.exe` dans `apps/desktop/src-tauri/binaries/` avec le suffixe de cible Rust :
- `ffmpeg-x86_64-pc-windows-msvc.exe` (ou `-gnu.exe` selon votre toolchain)
- `ffprobe-x86_64-pc-windows-msvc.exe` (ou `-gnu.exe`)

### Build de l'installeur
```powershell
npm --prefix apps/web install
npm --prefix apps/desktop install

# Build standard (utilise FFmpeg du PATH ou côte à côte) :
npm --prefix apps/desktop run build

# Build avec sidecars FFmpeg/FFprobe embarqués :
npm --prefix apps/desktop run build:sidecar
```
Les installeurs `.msi` et `.exe` (NSIS) sont générés dans `<CARGO_TARGET_DIR>/release/bundle/`.
Il suffit d'envoyer l'installeur à `Sm16` et `Tm26` : chacun renseigne l'URL du serveur et ses identifiants au premier lancement, son token est stocké dans le **Windows Credential Manager**, et l'application tourne silencieusement dans le System Tray avec **zéro WebView2 en jeu**.
