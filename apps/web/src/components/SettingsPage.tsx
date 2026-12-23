import React, { useEffect, useState } from 'react';
import {
  Clock,
  Cloud,
  Download,
  Gauge,
  KeyRound,
  LogOut,
  Monitor,
  RefreshCw,
  Save,
  Volume2,
  Wrench,
  Keyboard,
  Mic,
  Cpu,
} from 'lucide-react';
import type { Update } from '@tauri-apps/plugin-updater';
import { api, formatError } from '../lib/api';
import { COMMON_TIMEZONES, formatBytes, getResolvedTimeZone } from '../lib/format';
import { desktop, isTauri } from '../lib/platform';
import type {
  AudioDeviceInfo,
  DriveQuota,
  LocalConfig,
  PerformanceProfile,
  RlApiConnectionState,
  ScreenshotFormat,
  UserProfile,
  VideoEncoderChoice,
  VideoResolution,
} from '../types/api';

export interface UpdateCheckState {
  status: 'idle' | 'checking' | 'up-to-date' | 'available' | 'error';
  message?: string;
}

interface SettingsPageProps {
  user: UserProfile;
  driveQuota: DriveQuota;
  localConfig: LocalConfig | null;
  rlApiState: RlApiConnectionState;
  timezone: string;
  appVersion: string;
  updateCheckState: UpdateCheckState;
  availableUpdate: Update | null;
  updatingApp: boolean;
  updatePercent: number | null;
  onChangeTimezone: (tz: string) => void;
  onCheckForUpdate: () => Promise<void>;
  onInstallUpdate: () => Promise<void>;
  onSaveLocalConfig: (cfg: LocalConfig) => Promise<void>;
  onLogout: () => Promise<void>;
}

const PERFORMANCE_PRESETS: Array<{
  id: PerformanceProfile;
  level: string;
  title: string;
  subtitle: string;
  details: string;
  defaultPauseInGame: boolean;
}> = [
  {
    id: 'eco',
    level: 'Niveau 1',
    title: 'Éco',
    subtitle: 'Co faible & petit SSD',
    details:
      'Pause auto en jeu, upload bridé à ~250 Ko/s (~2 Mbps), FFmpeg priorité basse, bitrate & buffer allégés.',
    defaultPauseInGame: true,
  },
  {
    id: 'balanced',
    level: 'Niveau 2',
    title: 'Équilibré',
    subtitle: 'Ping stable en jeu',
    details:
      'Upload en jeu bridé à ~1 Mo/s (~8 Mbps), FFmpeg priorité basse, qualité vidéo standard.',
    defaultPauseInGame: false,
  },
  {
    id: 'max',
    level: 'Niveau 3',
    title: 'Max',
    subtitle: 'Fibre & NVMe',
    details:
      'Upload immédiat sans limite de débit, performances et qualité maximales.',
    defaultPauseInGame: false,
  },
  {
    id: 'custom',
    level: 'Niveau 4',
    title: 'Personnalisé',
    subtitle: 'Débit libre en Mo/s',
    details:
      'Choisissez librement votre limite d’upload en Mo/s (0 = illimité). Applicable à chaud sans couper l’upload en cours.',
    defaultPauseInGame: false,
  },
];

export function SettingsPage({
  user,
  driveQuota,
  localConfig,
  rlApiState,
  timezone,
  appVersion,
  updateCheckState,
  availableUpdate,
  updatingApp,
  updatePercent,
  onChangeTimezone,
  onCheckForUpdate,
  onInstallUpdate,
  onSaveLocalConfig,
  onLogout,
}: SettingsPageProps) {
  const isDesktop = isTauri();
  const [cfg, setCfg] = useState<LocalConfig | null>(localConfig);
  const [audioDevices, setAudioDevices] = useState<AudioDeviceInfo[]>([]);
  const [savingCfg, setSavingCfg] = useState(false);
  const [cfgSavedMsg, setCfgSavedMsg] = useState<string | null>(null);

  // Password state
  const [curPwd, setCurPwd] = useState('');
  const [newPwd, setNewPwd] = useState('');
  const [pwdMsg, setPwdMsg] = useState<string | null>(null);
  const [pwdErr, setPwdErr] = useState<string | null>(null);

  // Game alias adder
  const [aliasExe, setAliasExe] = useState('');
  const [aliasName, setAliasName] = useState('');

  // Rocket League Stats API setup feedback
  const [configuringRlApi, setConfiguringRlApi] = useState(false);
  const [rlSetupMsg, setRlSetupMsg] = useState<string | null>(null);
  const [rlSetupErr, setRlSetupErr] = useState<string | null>(null);

  const handleConfigureRlApi = async () => {
    setConfiguringRlApi(true);
    setRlSetupMsg(null);
    setRlSetupErr(null);
    try {
      const res = await desktop.configureRlStatsApi();
      if (res.already_configured) {
        setRlSetupMsg(
          `API Rocket League déjà configurée (${res.ini_path}).`,
        );
      } else if (res.restart_required) {
        setRlSetupMsg(
          `TAStatsAPI.ini configuré (${res.ini_path}). Redémarrez Rocket League pour activer l’API.`,
        );
      } else {
        setRlSetupMsg(
          `TAStatsAPI.ini configuré (${res.ini_path}). L’API sera active au prochain lancement de Rocket League.`,
        );
      }
    } catch (err) {
      setRlSetupErr(formatError(err, 'Impossible de configurer TAStatsAPI.ini'));
    } finally {
      setConfiguringRlApi(false);
    }
  };

  useEffect(() => {
    setCfg(localConfig);
  }, [localConfig]);

  useEffect(() => {
    if (isDesktop) {
      desktop.listAudioDevices().then(setAudioDevices).catch(() => {});
    }
  }, [isDesktop]);

  const handleSaveDesktopConfig = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!cfg) return;
    setSavingCfg(true);
    setCfgSavedMsg(null);
    try {
      await onSaveLocalConfig(cfg);
      setCfgSavedMsg('Paramètres locaux enregistrés.');
    } finally {
      setSavingCfg(false);
    }
  };

  const handleChangePassword = async (e: React.FormEvent) => {
    e.preventDefault();
    setPwdMsg(null);
    setPwdErr(null);
    try {
      await api.changePassword(curPwd, newPwd);
      setCurPwd('');
      setNewPwd('');
      setPwdMsg('Mot de passe mis à jour avec succès.');
    } catch (err) {
      setPwdErr(err instanceof Error ? err.message : 'Erreur changement mot de passe');
    }
  };

  const handleConnectDrive = async () => {
    try {
      const url = await api.getDriveConnectUrl();
      window.open(url, '_blank', 'noopener,noreferrer');
    } catch (err) {
      alert(err instanceof Error ? err.message : 'Erreur connexion Google Drive');
    }
  };

  const addGameAlias = () => {
    if (!cfg || !aliasExe.trim() || !aliasName.trim()) return;
    setCfg({
      ...cfg,
      capture: {
        ...cfg.capture,
        game_aliases: {
          ...cfg.capture.game_aliases,
          [aliasExe.trim()]: aliasName.trim(),
        },
      },
    });
    setAliasExe('');
    setAliasName('');
  };

  const removeGameAlias = (exe: string) => {
    if (!cfg) return;
    const next = { ...cfg.capture.game_aliases };
    delete next[exe];
    setCfg({ ...cfg, capture: { ...cfg.capture, game_aliases: next } });
  };

  const recommendedBitrateKbps = (res: VideoResolution, fps: number): number => {
    const highFps = fps > 60;
    if (res === 'native' || res === 'p1440') return highFps ? 24000 : 18000;
    if (res === 'p1080') return highFps ? 16000 : 12000;
    return highFps ? 8000 : 6000;
  };

  const inputDevices = audioDevices.filter((d) => d.kind === 'input');
  const outputDevices = audioDevices.filter((d) => d.kind === 'output');

  return (
    <div className="flex-1 overflow-y-auto p-6 pb-24 max-w-3xl space-y-6">
      <div>
        <h1 className="text-base font-semibold text-zinc-100">Paramètres</h1>
        <p className="text-xs text-zinc-400 mt-0.5">
          Profil actif : <span className="text-zinc-200 font-medium">{user.display_name}</span>
        </p>
      </div>

      {/* Google Drive Cloud Storage */}
      <section className="bg-surface border border-border rounded-lg p-4 space-y-3">
        <div className="flex items-center justify-between gap-3">
          <div className="flex items-center gap-2">
            <Cloud className="w-4 h-4 text-zinc-400" />
            <h2 className="text-xs font-semibold uppercase tracking-wider text-zinc-300">
              Google Drive (Stockage 5 To)
            </h2>
          </div>
          <span
            className={`text-[11px] px-2 py-0.5 rounded border ${
              driveQuota.connected
                ? 'bg-emerald-950/40 border-emerald-900 text-emerald-400'
                : 'bg-canvas border-border text-zinc-400'
            }`}
          >
            {driveQuota.connected ? 'Connecté' : 'Non connecté'}
          </span>
        </div>

        <div className="text-xs text-zinc-400 flex flex-wrap items-center justify-between gap-2">
          <div>
            {driveQuota.account_email && (
              <p className="text-zinc-200 mb-0.5">{driveQuota.account_email}</p>
            )}
            <p className="tabular-nums">
              Utilisé : {formatBytes(driveQuota.used_bytes)} / {formatBytes(driveQuota.limit_bytes)}
            </p>
          </div>
          <button
            type="button"
            onClick={handleConnectDrive}
            className="px-3 py-1.5 rounded-md bg-chrome hover:bg-surface-hover border border-border text-xs font-medium text-zinc-200"
          >
            {driveQuota.connected ? 'Reconnecter Google Drive' : 'Connecter Google Drive'}
          </button>
        </div>
      </section>

      {/* Timezone (Web & Desktop) */}
      <section className="bg-surface border border-border rounded-lg p-4 space-y-2.5">
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Clock className="w-4 h-4 text-zinc-400" />
            <h2 className="text-xs font-semibold uppercase tracking-wider text-zinc-300">
              Fuseau horaire
            </h2>
          </div>
          <span className="text-[11px] text-zinc-400">
            Actif : {getResolvedTimeZone(timezone)}
          </span>
        </div>
        <div className="flex flex-col sm:flex-row sm:items-center gap-2.5">
          <select
            value={timezone}
            onChange={(e) => {
              const nextTz = e.target.value;
              onChangeTimezone(nextTz);
              if (cfg) {
                setCfg({
                  ...cfg,
                  system: { ...cfg.system, timezone: nextTz },
                });
              }
            }}
            className="sm:w-80 bg-canvas border border-border rounded-md px-2.5 py-1.5 text-xs text-zinc-100 focus:outline-none focus:border-zinc-500"
          >
            {COMMON_TIMEZONES.map((tz) => (
              <option key={tz.value} value={tz.value}>
                {tz.label}
              </option>
            ))}
          </select>
          <p className="text-[11px] text-zinc-500">
            Utilisé pour l&apos;affichage des dates/heures et les titres automatiques de clips.
          </p>
        </div>
      </section>

      {/* Desktop-Only Local Settings */}
      {isDesktop && cfg && (
        <form onSubmit={handleSaveDesktopConfig} className="space-y-5">
          {/* Performance Réseau & Disque (Local to this PC) */}
          <section className="bg-surface border border-border rounded-lg p-4 space-y-3.5">
            <div className="flex items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <Gauge className="w-4 h-4 text-zinc-400" />
                <h2 className="text-xs font-semibold uppercase tracking-wider text-zinc-300">
                  Performance Réseau &amp; Disque (Local à ce PC)
                </h2>
              </div>
              <span className="text-[10px] text-zinc-500">
                Changement à chaud sans annuler l&apos;upload
              </span>
            </div>

            <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
              {PERFORMANCE_PRESETS.map((preset) => {
                const active = (cfg.performance?.profile ?? 'balanced') === preset.id;
                return (
                  <button
                    key={preset.id}
                    type="button"
                    onClick={() =>
                      setCfg({
                        ...cfg,
                        performance: {
                          profile: preset.id,
                          pause_uploads_while_gaming: preset.defaultPauseInGame,
                          custom_upload_limit_mbps:
                            cfg.performance?.custom_upload_limit_mbps ?? 2,
                          pause_uploads_in_rl_match:
                            cfg.performance?.pause_uploads_in_rl_match ?? false,
                        },
                      })
                    }
                    className={`text-left p-3 rounded-lg border transition-colors space-y-1 ${
                      active
                        ? 'bg-accent-subtle border-accent text-zinc-100'
                        : 'bg-canvas border-border text-zinc-300 hover:bg-surface-hover'
                    }`}
                  >
                    <div className="flex items-center justify-between gap-1">
                      <span className="text-xs font-semibold">
                        {preset.level} — {preset.title}
                      </span>
                      {active && (
                        <span className="w-2 h-2 rounded-full bg-accent shrink-0" />
                      )}
                    </div>
                    <div className="text-[11px] font-medium text-zinc-400">
                      {preset.subtitle}
                    </div>
                    <p className="text-[11px] text-zinc-500 leading-snug pt-0.5">
                      {preset.details}
                    </p>
                  </button>
                );
              })}
            </div>

            {/* Level 4 Custom Upload Speed Input */}
            {(cfg.performance?.profile ?? 'balanced') === 'custom' && (
              <div className="bg-canvas border border-border rounded-md p-3 flex flex-wrap items-center gap-3">
                <label className="text-xs text-zinc-300 font-medium">
                  Limite d&apos;upload personnalisée (Mo/s)
                </label>
                <input
                  type="number"
                  min={0}
                  max={200}
                  step={0.1}
                  value={cfg.performance?.custom_upload_limit_mbps ?? 2}
                  onChange={(e) => {
                    const val = Math.max(0, Number(e.target.value));
                    setCfg({
                      ...cfg,
                      performance: {
                        ...cfg.performance,
                        profile: 'custom',
                        custom_upload_limit_mbps: Number.isFinite(val) ? val : 0,
                      },
                    });
                  }}
                  className="w-28 bg-surface border border-border rounded-md px-2.5 py-1 text-xs text-zinc-100 tabular-nums"
                />
                <span className="text-[11px] text-zinc-500">
                  Ex. 0.5, 2, 5 Mo/s • Mettez <strong>0</strong> pour illimité
                </span>
              </div>
            )}

            {/* Rocket League Stats API Smart Pause Toggle + Live Badge + Auto-Config */}
            <div className="pt-2 border-t border-border/80 space-y-2.5">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <label className="flex items-center gap-2 text-xs text-zinc-200 font-medium cursor-pointer">
                  <input
                    type="checkbox"
                    checked={cfg.performance?.pause_uploads_in_rl_match ?? false}
                    onChange={(e) =>
                      setCfg({
                        ...cfg,
                        performance: {
                          ...cfg.performance,
                          profile: cfg.performance?.profile ?? 'balanced',
                          pause_uploads_in_rl_match: e.target.checked,
                        },
                      })
                    }
                    className="accent-[var(--accent)]"
                  />
                  Éviter d&apos;upload pendant les games Rocket League (API RL)
                </label>

                <span
                  className={`inline-flex items-center gap-1.5 px-2 py-0.5 rounded-full border text-[11px] font-medium ${
                    rlApiState === 'in_match'
                      ? 'bg-amber-950/50 border-amber-700/70 text-amber-300'
                      : rlApiState === 'menu_or_freeplay'
                        ? 'bg-emerald-950/50 border-emerald-800/70 text-emerald-300'
                        : 'bg-canvas border-border text-zinc-400'
                  }`}
                >
                  <span
                    className={`w-1.5 h-1.5 rounded-full ${
                      rlApiState === 'in_match'
                        ? 'bg-amber-400'
                        : rlApiState === 'menu_or_freeplay'
                          ? 'bg-emerald-400'
                          : 'bg-zinc-500'
                    }`}
                  />
                  {rlApiState === 'in_match'
                    ? 'RL : En match — uploads en pause'
                    : rlApiState === 'menu_or_freeplay'
                      ? 'RL : Menu / Freeplay — uploads actifs'
                      : 'RL : API non détectée'}
                </span>
              </div>

              <div className="flex flex-wrap items-center gap-2.5">
                <button
                  type="button"
                  disabled={configuringRlApi}
                  onClick={handleConfigureRlApi}
                  className="inline-flex items-center gap-1.5 px-2.5 py-1.5 rounded-md bg-chrome hover:bg-surface-hover disabled:opacity-50 border border-border text-xs text-zinc-200"
                >
                  <Wrench className="w-3.5 h-3.5 text-accent" />
                  {configuringRlApi
                    ? 'Configuration...'
                    : "Activer / Configurer l'API Rocket League automatiquement"}
                </button>
                <span className="text-[11px] text-zinc-500">
                  Met les uploads en pause en match en ligne/privé et reprend automatiquement en Freeplay &amp; menu.
                </span>
              </div>

              {rlSetupMsg && <p className="text-[11px] text-emerald-400">{rlSetupMsg}</p>}
              {rlSetupErr && <p className="text-[11px] text-red-400">{rlSetupErr}</p>}
            </div>

            <label className="flex items-center gap-2 text-xs text-zinc-300 cursor-pointer pt-1">
              <input
                type="checkbox"
                checked={cfg.performance?.pause_uploads_while_gaming ?? false}
                onChange={(e) =>
                  setCfg({
                    ...cfg,
                    performance: {
                      ...cfg.performance,
                      profile: cfg.performance?.profile ?? 'balanced',
                      pause_uploads_while_gaming: e.target.checked,
                    },
                  })
                }
                className="accent-[var(--accent)]"
              />
              Mettre les uploads en pause pendant tout jeu (reprise automatique à la fermeture)
            </label>
          </section>

          {/* Mises à jour Desktop */}
          <section className="bg-surface border border-border rounded-lg p-4 space-y-3">
            <div className="flex items-center justify-between gap-3">
              <div className="flex items-center gap-2">
                <Download className="w-4 h-4 text-zinc-400" />
                <h2 className="text-xs font-semibold uppercase tracking-wider text-zinc-300">
                  Mises à jour de l&apos;application
                </h2>
              </div>
              {appVersion && (
                <span className="text-[11px] text-zinc-400 tabular-nums">v{appVersion}</span>
              )}
            </div>

            <div className="flex flex-wrap items-center justify-between gap-3">
              <div className="text-xs text-zinc-400 min-w-0">
                {updateCheckState.status === 'checking' && (
                  <span className="text-zinc-300">Recherche en cours…</span>
                )}
                {updateCheckState.status === 'up-to-date' && (
                  <span className="text-emerald-400">
                    {updateCheckState.message ??
                      `ClipThat est à jour${appVersion ? ` (v${appVersion})` : ''}`}
                  </span>
                )}
                {updateCheckState.status === 'available' && availableUpdate && (
                  <span className="text-accent font-medium">
                    Nouvelle version v{availableUpdate.version} disponible !
                  </span>
                )}
                {updateCheckState.status === 'error' && (
                  <span className="text-red-400">{updateCheckState.message}</span>
                )}
                {updateCheckState.status === 'idle' && (
                  <span>Vérification automatique au lancement et manuelle à la demande.</span>
                )}
              </div>

              <div className="flex items-center gap-2 shrink-0">
                {availableUpdate && (
                  <button
                    type="button"
                    disabled={updatingApp}
                    onClick={() => onInstallUpdate()}
                    className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-md bg-accent hover:bg-accent-hover disabled:opacity-60 text-xs font-semibold text-white"
                  >
                    <Download className="w-3.5 h-3.5" />
                    {updatingApp
                      ? updatePercent !== null && updatePercent < 100
                        ? `Téléchargement ${updatePercent}%...`
                        : 'Installation...'
                      : `Installer v${availableUpdate.version}`}
                  </button>
                )}
                <button
                  type="button"
                  disabled={updateCheckState.status === 'checking' || updatingApp}
                  onClick={() => onCheckForUpdate()}
                  className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-md bg-chrome hover:bg-surface-hover disabled:opacity-50 border border-border text-xs font-medium text-zinc-200"
                >
                  <RefreshCw
                    className={`w-3.5 h-3.5 ${updateCheckState.status === 'checking' ? 'animate-spin' : ''}`}
                  />
                  Rechercher des mises à jour
                </button>
              </div>
            </div>
          </section>

          {/* Server URL & System */}
          <section className="bg-surface border border-border rounded-lg p-4 space-y-3">
            <div className="flex items-center gap-2">
              <Monitor className="w-4 h-4 text-zinc-400" />
              <h2 className="text-xs font-semibold uppercase tracking-wider text-zinc-300">
                Application Desktop &amp; Serveur
              </h2>
            </div>

            <div>
              <label className="block text-xs text-zinc-400 mb-1">URL du serveur</label>
              <input
                type="url"
                value={cfg.server_url}
                onChange={(e) => setCfg({ ...cfg, server_url: e.target.value })}
                className="w-full bg-canvas border border-border rounded-md px-3 py-1.5 text-xs text-zinc-100"
              />
            </div>

            <div className="flex flex-col sm:flex-row gap-4 pt-1">
              <label className="flex items-center gap-2 text-xs text-zinc-300 cursor-pointer">
                <input
                  type="checkbox"
                  checked={cfg.system.auto_start_windows}
                  onChange={(e) =>
                    setCfg({
                      ...cfg,
                      system: { ...cfg.system, auto_start_windows: e.target.checked },
                    })
                  }
                  className="accent-[var(--accent)]"
                />
                Lancer automatiquement au démarrage de Windows
              </label>

              <label className="flex items-center gap-2 text-xs text-zinc-300 cursor-pointer">
                <input
                  type="checkbox"
                  checked={cfg.system.minimize_to_tray_on_close}
                  onChange={(e) =>
                    setCfg({
                      ...cfg,
                      system: { ...cfg.system, minimize_to_tray_on_close: e.target.checked },
                    })
                  }
                  className="accent-[var(--accent)]"
                />
                Fermer vers le System Tray (détruit WebView2 en jeu)
              </label>
            </div>
          </section>

          {/* Video Capture */}
          <section className="bg-surface border border-border rounded-lg p-4 space-y-3">
            <div className="flex items-center gap-2">
              <Cpu className="w-4 h-4 text-zinc-400" />
              <h2 className="text-xs font-semibold uppercase tracking-wider text-zinc-300">
                Capture Vidéo &amp; Encodeur GPU
              </h2>
            </div>

            <div className="grid grid-cols-2 sm:grid-cols-4 gap-3">
              <div>
                <label className="block text-xs text-zinc-400 mb-1">Résolution</label>
                <select
                  value={cfg.video.resolution}
                  onChange={(e) => {
                    const nextRes = e.target.value as VideoResolution;
                    const rec = recommendedBitrateKbps(nextRes, cfg.video.fps);
                    setCfg({
                      ...cfg,
                      video: {
                        ...cfg.video,
                        resolution: nextRes,
                        bitrate_kbps: Math.max(cfg.video.bitrate_kbps, rec),
                      },
                    });
                  }}
                  className="w-full bg-canvas border border-border rounded-md px-2 py-1.5 text-xs text-zinc-100"
                >
                  <option value="p720">720p</option>
                  <option value="p1080">1080p</option>
                  <option value="p1440">1440p</option>
                  <option value="native">Source (Native)</option>
                </select>
              </div>

              <div>
                <label className="block text-xs text-zinc-400 mb-1">FPS</label>
                <select
                  value={cfg.video.fps}
                  onChange={(e) => {
                    const nextFps = Number(e.target.value);
                    const rec = recommendedBitrateKbps(cfg.video.resolution, nextFps);
                    setCfg({
                      ...cfg,
                      video: {
                        ...cfg.video,
                        fps: nextFps,
                        bitrate_kbps: Math.max(cfg.video.bitrate_kbps, rec),
                      },
                    });
                  }}
                  className="w-full bg-canvas border border-border rounded-md px-2 py-1.5 text-xs text-zinc-100 tabular-nums"
                >
                  <option value={30}>30 FPS</option>
                  <option value={60}>60 FPS</option>
                  <option value={120}>120 FPS</option>
                </select>
              </div>

              <div>
                <label className="block text-xs text-zinc-400 mb-1">Bitrate (kbps)</label>
                <input
                  type="number"
                  min={2000}
                  max={50000}
                  step={1000}
                  value={cfg.video.bitrate_kbps}
                  onChange={(e) =>
                    setCfg({
                      ...cfg,
                      video: { ...cfg.video, bitrate_kbps: Number(e.target.value) },
                    })
                  }
                  className="w-full bg-canvas border border-border rounded-md px-2 py-1.5 text-xs text-zinc-100 tabular-nums"
                />
              </div>

              <div>
                <label className="block text-xs text-zinc-400 mb-1">Encodeur</label>
                <select
                  value={cfg.video.encoder}
                  onChange={(e) =>
                    setCfg({
                      ...cfg,
                      video: { ...cfg.video, encoder: e.target.value as VideoEncoderChoice },
                    })
                  }
                  className="w-full bg-canvas border border-border rounded-md px-2 py-1.5 text-xs text-zinc-100"
                >
                  <option value="auto">Auto (GPU)</option>
                  <option value="nvenc">NVENC (NVIDIA)</option>
                  <option value="amf">AMF (AMD)</option>
                  <option value="qsv">QuickSync (Intel)</option>
                  <option value="x264">libx264 (CPU)</option>
                </select>
              </div>
            </div>
          </section>

          {/* Audio Multi-track WASAPI */}
          <section className="bg-surface border border-border rounded-lg p-4 space-y-3">
            <div className="flex items-center gap-2">
              <Mic className="w-4 h-4 text-zinc-400" />
              <h2 className="text-xs font-semibold uppercase tracking-wider text-zinc-300">
                Audio Multi-piste WASAPI (4 pistes)
              </h2>
            </div>

            <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
              <div>
                <label className="block text-xs text-zinc-400 mb-1">Microphone (Piste 3)</label>
                <select
                  value={cfg.audio.mic_device_id ?? ''}
                  onChange={(e) =>
                    setCfg({
                      ...cfg,
                      audio: { ...cfg.audio, mic_device_id: e.target.value || null },
                    })
                  }
                  className="w-full bg-canvas border border-border rounded-md px-2 py-1.5 text-xs text-zinc-100"
                >
                  <option value="">Périphérique par défaut</option>
                  {inputDevices.map((d) => (
                    <option key={d.id} value={d.id}>
                      {d.name}
                    </option>
                  ))}
                </select>
              </div>

              <div>
                <label className="block text-xs text-zinc-400 mb-1">Sortie Jeu (Piste 2)</label>
                <select
                  value={cfg.audio.game_output_device_id ?? ''}
                  onChange={(e) =>
                    setCfg({
                      ...cfg,
                      audio: { ...cfg.audio, game_output_device_id: e.target.value || null },
                    })
                  }
                  className="w-full bg-canvas border border-border rounded-md px-2 py-1.5 text-xs text-zinc-100"
                >
                  <option value="">Process Loopback automatique</option>
                  {outputDevices.map((d) => (
                    <option key={d.id} value={d.id}>
                      {d.name}
                    </option>
                  ))}
                </select>
              </div>

              <div>
                <label className="block text-xs text-zinc-400 mb-1">
                  Processus Discord (Piste 4)
                </label>
                <input
                  type="text"
                  value={cfg.audio.discord_process_name}
                  onChange={(e) =>
                    setCfg({
                      ...cfg,
                      audio: { ...cfg.audio, discord_process_name: e.target.value },
                    })
                  }
                  className="w-full bg-canvas border border-border rounded-md px-2.5 py-1.5 text-xs text-zinc-100"
                />
              </div>
            </div>
          </section>

          {/* Hotkeys, Durations & Game Aliases */}
          <section className="bg-surface border border-border rounded-lg p-4 space-y-3">
            <div className="flex items-center gap-2">
              <Keyboard className="w-4 h-4 text-zinc-400" />
              <h2 className="text-xs font-semibold uppercase tracking-wider text-zinc-300">
                Raccourcis Globaux &amp; Durées
              </h2>
            </div>

            <div className="grid grid-cols-2 sm:grid-cols-3 gap-3">
              <div>
                <label className="block text-xs text-zinc-400 mb-1">Touche Clip court</label>
                <input
                  type="text"
                  value={cfg.capture.hotkey_short_clip}
                  onChange={(e) =>
                    setCfg({
                      ...cfg,
                      capture: { ...cfg.capture, hotkey_short_clip: e.target.value.toUpperCase() },
                    })
                  }
                  className="w-full bg-canvas border border-border rounded-md px-2.5 py-1.5 text-xs text-zinc-100"
                />
              </div>
              <div>
                <label className="block text-xs text-zinc-400 mb-1">Durée Clip court (s)</label>
                <input
                  type="number"
                  min={5}
                  max={180}
                  value={cfg.capture.short_clip_secs}
                  onChange={(e) =>
                    setCfg({
                      ...cfg,
                      capture: { ...cfg.capture, short_clip_secs: Number(e.target.value) },
                    })
                  }
                  className="w-full bg-canvas border border-border rounded-md px-2.5 py-1.5 text-xs text-zinc-100 tabular-nums"
                />
              </div>
              <div>
                <label className="block text-xs text-zinc-400 mb-1">Touche Capture écran</label>
                <input
                  type="text"
                  value={cfg.capture.hotkey_screenshot}
                  onChange={(e) =>
                    setCfg({
                      ...cfg,
                      capture: { ...cfg.capture, hotkey_screenshot: e.target.value.toUpperCase() },
                    })
                  }
                  className="w-full bg-canvas border border-border rounded-md px-2.5 py-1.5 text-xs text-zinc-100"
                />
              </div>
              <div>
                <label className="block text-xs text-zinc-400 mb-1">Touche Clip long</label>
                <input
                  type="text"
                  value={cfg.capture.hotkey_long_clip}
                  onChange={(e) =>
                    setCfg({
                      ...cfg,
                      capture: { ...cfg.capture, hotkey_long_clip: e.target.value.toUpperCase() },
                    })
                  }
                  className="w-full bg-canvas border border-border rounded-md px-2.5 py-1.5 text-xs text-zinc-100"
                />
              </div>
              <div>
                <label className="block text-xs text-zinc-400 mb-1">Durée Clip long (s)</label>
                <input
                  type="number"
                  min={10}
                  max={300}
                  value={cfg.capture.long_clip_secs}
                  onChange={(e) =>
                    setCfg({
                      ...cfg,
                      capture: { ...cfg.capture, long_clip_secs: Number(e.target.value) },
                    })
                  }
                  className="w-full bg-canvas border border-border rounded-md px-2.5 py-1.5 text-xs text-zinc-100 tabular-nums"
                />
              </div>
              <div>
                <label className="block text-xs text-zinc-400 mb-1">Format Capture</label>
                <select
                  value={cfg.capture.screenshot_format}
                  onChange={(e) =>
                    setCfg({
                      ...cfg,
                      capture: {
                        ...cfg.capture,
                        screenshot_format: e.target.value as ScreenshotFormat,
                      },
                    })
                  }
                  className="w-full bg-canvas border border-border rounded-md px-2 py-1.5 text-xs text-zinc-100"
                >
                  <option value="png">PNG (sans perte)</option>
                  <option value="webp">WebP (léger)</option>
                </select>
              </div>
            </div>

            {/* Game Aliases */}
            <div className="pt-2 border-t border-border/80 space-y-2">
              <div className="text-[11px] font-medium text-zinc-400">
                Table d&apos;alias de jeux (.exe → Nom affiché)
              </div>
              <div className="flex gap-2">
                <input
                  type="text"
                  value={aliasExe}
                  onChange={(e) => setAliasExe(e.target.value)}
                  placeholder="MonJeu.exe"
                  className="flex-1 bg-canvas border border-border rounded-md px-2.5 py-1 text-xs text-zinc-100"
                />
                <input
                  type="text"
                  value={aliasName}
                  onChange={(e) => setAliasName(e.target.value)}
                  placeholder="Nom du jeu"
                  className="flex-1 bg-canvas border border-border rounded-md px-2.5 py-1 text-xs text-zinc-100"
                />
                <button
                  type="button"
                  onClick={addGameAlias}
                  className="px-3 py-1 rounded-md bg-chrome border border-border text-xs text-zinc-200 hover:bg-surface-hover"
                >
                  Ajouter
                </button>
              </div>
              {Object.entries(cfg.capture.game_aliases).length > 0 && (
                <div className="flex flex-wrap gap-1.5">
                  {Object.entries(cfg.capture.game_aliases).map(([exe, name]) => (
                    <span
                      key={exe}
                      className="inline-flex items-center gap-1.5 px-2 py-0.5 rounded bg-canvas border border-border text-[11px] text-zinc-300"
                    >
                      <span>
                        {exe} → {name}
                      </span>
                      <button
                        type="button"
                        onClick={() => removeGameAlias(exe)}
                        className="text-zinc-500 hover:text-red-400"
                      >
                        ×
                      </button>
                    </span>
                  ))}
                </div>
              )}
            </div>
          </section>

          {/* Feedback Sounds */}
          <section className="bg-surface border border-border rounded-lg p-4 space-y-3">
            <div className="flex items-center gap-2">
              <Volume2 className="w-4 h-4 text-zinc-400" />
              <h2 className="text-xs font-semibold uppercase tracking-wider text-zinc-300">
                Sons de feedback en jeu (zéro overlay)
              </h2>
            </div>

            <div className="flex flex-wrap items-center gap-4">
              <label className="flex items-center gap-2 text-xs text-zinc-300 cursor-pointer">
                <input
                  type="checkbox"
                  checked={cfg.feedback.sounds_enabled}
                  onChange={(e) =>
                    setCfg({
                      ...cfg,
                      feedback: { ...cfg.feedback, sounds_enabled: e.target.checked },
                    })
                  }
                  className="accent-[var(--accent)]"
                />
                Activer les sons
              </label>

              <div className="flex items-center gap-2 text-xs text-zinc-400">
                <span>Volume</span>
                <input
                  type="range"
                  min={0}
                  max={1}
                  step={0.05}
                  value={cfg.feedback.sound_volume}
                  onChange={(e) =>
                    setCfg({
                      ...cfg,
                      feedback: { ...cfg.feedback, sound_volume: Number(e.target.value) },
                    })
                  }
                  className="w-28 accent-[var(--accent)]"
                />
                <span className="tabular-nums w-8">
                  {Math.round(cfg.feedback.sound_volume * 100)}%
                </span>
              </div>
            </div>

            <div className="flex flex-wrap gap-2">
              {(
                [
                  ['short', 'Tester Clip court'],
                  ['long', 'Tester Clip long'],
                  ['screenshot', 'Tester Capture'],
                  ['error', 'Tester Erreur'],
                ] as const
              ).map(([kind, label]) => (
                <button
                  key={kind}
                  type="button"
                  onClick={() => desktop.testFeedbackSound(kind)}
                  className="px-2.5 py-1 rounded-md bg-canvas border border-border text-[11px] text-zinc-300 hover:bg-surface-hover"
                >
                  {label}
                </button>
              ))}
            </div>
          </section>

          <div className="flex items-center gap-3">
            <button
              type="submit"
              disabled={savingCfg}
              className="inline-flex items-center gap-1.5 px-4 py-2 rounded-md bg-accent hover:bg-accent-hover disabled:opacity-50 text-xs font-semibold text-white"
            >
              <Save className="w-3.5 h-3.5" />
              {savingCfg ? 'Enregistrement...' : 'Enregistrer la configuration locale'}
            </button>
            {cfgSavedMsg && <span className="text-xs text-emerald-400">{cfgSavedMsg}</span>}
          </div>
        </form>
      )}

      {/* Password Security */}
      <section className="bg-surface border border-border rounded-lg p-4 space-y-3">
        <div className="flex items-center gap-2">
          <KeyRound className="w-4 h-4 text-zinc-400" />
          <h2 className="text-xs font-semibold uppercase tracking-wider text-zinc-300">
            Sécurité du compte
          </h2>
        </div>

        <form onSubmit={handleChangePassword} className="grid grid-cols-1 sm:grid-cols-3 gap-2.5">
          <input
            type="password"
            value={curPwd}
            onChange={(e) => setCurPwd(e.target.value)}
            required
            placeholder="Mot de passe actuel"
            className="bg-canvas border border-border rounded-md px-3 py-1.5 text-xs text-zinc-100"
          />
          <input
            type="password"
            value={newPwd}
            onChange={(e) => setNewPwd(e.target.value)}
            required
            minLength={8}
            placeholder="Nouveau mot de passe (8+ car.)"
            className="bg-canvas border border-border rounded-md px-3 py-1.5 text-xs text-zinc-100"
          />
          <button
            type="submit"
            className="px-3 py-1.5 rounded-md bg-chrome hover:bg-surface-hover border border-border text-xs font-medium text-zinc-100"
          >
            Changer le mot de passe
          </button>
        </form>
        {pwdMsg && <p className="text-xs text-emerald-400">{pwdMsg}</p>}
        {pwdErr && <p className="text-xs text-red-400">{pwdErr}</p>}
      </section>

      {/* Logout */}
      <section className="pt-2">
        <button
          type="button"
          onClick={onLogout}
          className="inline-flex items-center gap-2 px-3.5 py-2 rounded-md bg-surface hover:bg-red-950/50 border border-border hover:border-red-900 text-xs font-medium text-zinc-300 hover:text-red-300 transition-colors"
        >
          <LogOut className="w-3.5 h-3.5" />
          Se déconnecter ({user.display_name})
        </button>
      </section>
    </div>
  );
}
