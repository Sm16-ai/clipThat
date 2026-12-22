import {
  CloudUpload,
  Crop,
  Gauge,
  Scissors,
  Share2,
  Trash2,
  Volume2,
  VolumeX,
  Zap,
} from 'lucide-react';
import { formatSeconds } from '../lib/format';
import type {
  AudioMixConfig,
  CropRect,
  EditProgressEvent,
  TimeRange,
} from '../types/api';

interface EditorPanelProps {
  duration: number;
  videoWidth: number;
  videoHeight: number;
  trimStart: number;
  trimEnd: number;
  removedSegments: TimeRange[];
  globalSpeed: number;
  preservePitch: boolean;
  muteAudio: boolean;
  crop: CropRect | null;
  audioMix: AudioMixConfig;
  hasMultitrack: boolean;
  copyDiscordToClipboard: boolean;
  preparing: boolean;
  progress: EditProgressEvent | null;
  statusMessage: string | null;
  errorMessage: string | null;
  onChangeTrim: (start: number, end: number) => void;
  onRemoveCut: (index: number) => void;
  onChangeSpeed: (speed: number) => void;
  onChangePreservePitch: (val: boolean) => void;
  onChangeMuteAudio: (val: boolean) => void;
  onSelectCropPreset: (ratio: 'none' | 'free' | '16:9' | '9:16' | '1:1') => void;
  onChangeAudioMix: (next: AudioMixConfig) => void;
  onChangeCopyClipboard: (val: boolean) => void;
  onExportDiscord: () => Promise<void>;
  onSaveDrive: (replaceExisting: boolean) => Promise<void>;
}

const SPEED_PRESETS = [0.25, 0.5, 0.75, 1, 1.5, 2, 4] as const;

export function EditorPanel({
  duration,
  trimStart,
  trimEnd,
  removedSegments,
  globalSpeed,
  preservePitch,
  muteAudio,
  crop,
  audioMix,
  hasMultitrack,
  copyDiscordToClipboard,
  preparing,
  progress,
  statusMessage,
  errorMessage,
  onChangeTrim,
  onRemoveCut,
  onChangeSpeed,
  onChangePreservePitch,
  onChangeMuteAudio,
  onSelectCropPreset,
  onChangeAudioMix,
  onChangeCopyClipboard,
  onExportDiscord,
  onSaveDrive,
}: EditorPanelProps) {
  const isDefaultMix =
    !audioMix.game_muted &&
    !audioMix.mic_muted &&
    !audioMix.discord_muted &&
    Math.abs(audioMix.game_volume - 1) < 0.01 &&
    Math.abs(audioMix.mic_volume - 1) < 0.01 &&
    Math.abs(audioMix.discord_volume - 1) < 0.01;

  const isLosslessTrim =
    removedSegments.length === 0 &&
    Math.abs(globalSpeed - 1) < 0.001 &&
    !muteAudio &&
    crop === null &&
    isDefaultMix;

  const busy = preparing || (progress !== null && !progress.done);

  const renderTrackSlider = (
    label: string,
    vol: number,
    muted: boolean,
    onVol: (v: number) => void,
    onMute: () => void,
  ) => (
    <div className="space-y-1">
      <div className="flex items-center justify-between text-[11px]">
        <span className="text-zinc-300">{label}</span>
        <div className="flex items-center gap-2">
          <span className="tabular-nums text-zinc-400">
            {muted ? 'Muet' : `${Math.round(vol * 100)}%`}
          </span>
          <button
            type="button"
            onClick={onMute}
            className={`p-1 rounded border ${
              muted
                ? 'bg-red-950/40 border-red-900 text-red-400'
                : 'bg-canvas border-border text-zinc-400 hover:text-zinc-100'
            }`}
            title={muted ? 'Réactiver' : 'Couper le son'}
          >
            {muted ? <VolumeX className="w-3 h-3" /> : <Volume2 className="w-3 h-3" />}
          </button>
        </div>
      </div>
      <input
        type="range"
        min={0}
        max={2}
        step={0.05}
        value={muted ? 0 : vol}
        onChange={(e) => onVol(Number(e.target.value))}
        className="w-full accent-[var(--accent)]"
      />
    </div>
  );

  return (
    <div className="flex-1 overflow-y-auto p-4 space-y-5 text-xs">
      {preparing && (
        <div className="bg-canvas border border-border rounded-md p-3 text-zinc-300">
          Préparation du clip (téléchargement, filmstrip et démuxage pistes audio)...
        </div>
      )}

      {/* Trim section */}
      <section className="space-y-2">
        <div className="flex items-center justify-between">
          <span className="text-[11px] font-semibold uppercase tracking-wider text-zinc-500">
            Trim (Début / Fin)
          </span>
          {isLosslessTrim && (
            <span className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded bg-emerald-950/40 border border-emerald-900 text-[10px] text-emerald-400">
              <Zap className="w-2.5 h-2.5" />
              Copie sans perte (-c copy)
            </span>
          )}
        </div>
        <div className="grid grid-cols-2 gap-2">
          <div>
            <label className="block text-[11px] text-zinc-400 mb-1">Début (s)</label>
            <input
              type="number"
              min={0}
              max={Math.max(0, trimEnd - 0.5)}
              step={0.5}
              value={Number(trimStart.toFixed(1))}
              onChange={(e) => onChangeTrim(Number(e.target.value), trimEnd)}
              className="w-full bg-canvas border border-border rounded-md px-2 py-1 text-xs text-zinc-100 tabular-nums"
            />
          </div>
          <div>
            <label className="block text-[11px] text-zinc-400 mb-1">Fin (s)</label>
            <input
              type="number"
              min={Math.min(duration, trimStart + 0.5)}
              max={duration}
              step={0.5}
              value={Number(trimEnd.toFixed(1))}
              onChange={(e) => onChangeTrim(trimStart, Number(e.target.value))}
              className="w-full bg-canvas border border-border rounded-md px-2 py-1 text-xs text-zinc-100 tabular-nums"
            />
          </div>
        </div>
      </section>

      {/* Cut / Split removed segments */}
      <section className="space-y-2">
        <div className="flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-zinc-500">
          <Scissors className="w-3 h-3" />
          Segments coupés ({removedSegments.length})
        </div>
        {removedSegments.length === 0 ? (
          <p className="text-[11px] text-zinc-500">
            Utilisez « Couper ici » sur la timeline pour supprimer une portion au milieu.
          </p>
        ) : (
          <div className="space-y-1">
            {removedSegments.map((seg, idx) => (
              <div
                key={idx}
                className="flex items-center justify-between px-2.5 py-1.5 rounded bg-canvas border border-border text-[11px] tabular-nums"
              >
                <span className="text-zinc-300">
                  {formatSeconds(seg.start_sec)} → {formatSeconds(seg.end_sec)}
                </span>
                <button
                  type="button"
                  onClick={() => onRemoveCut(idx)}
                  className="text-zinc-500 hover:text-red-400"
                >
                  <Trash2 className="w-3 h-3" />
                </button>
              </div>
            ))}
          </div>
        )}
      </section>

      {/* Speed / Slow-mo */}
      <section className="space-y-2">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-zinc-500">
            <Gauge className="w-3 h-3" />
            Vitesse / Ralenti
          </div>
          <span className="text-[10px] text-zinc-400 tabular-nums">
            Durée finale ~
            {formatSeconds(
              Math.max(
                0.2,
                (Math.max(0.2, trimEnd - trimStart) -
                  removedSegments.reduce(
                    (acc, s) => acc + Math.max(0, Math.min(s.end_sec, trimEnd) - Math.max(s.start_sec, trimStart)),
                    0,
                  )) /
                  Math.max(0.25, globalSpeed),
              ),
            )}
          </span>
        </div>
        <div className="grid grid-cols-7 gap-1">
          {SPEED_PRESETS.map((sp) => (
            <button
              key={sp}
              type="button"
              onClick={() => onChangeSpeed(sp)}
              className={`py-1 rounded border text-[11px] tabular-nums ${
                Math.abs(globalSpeed - sp) < 0.01
                  ? 'bg-accent-subtle border-accent text-zinc-100 font-medium'
                  : 'bg-canvas border-border text-zinc-400 hover:text-zinc-100'
              }`}
            >
              {sp}x
            </button>
          ))}
        </div>
        <div className="flex items-center gap-4 pt-1 text-[11px] text-zinc-300">
          <label className="flex items-center gap-1.5 cursor-pointer">
            <input
              type="checkbox"
              checked={preservePitch}
              onChange={(e) => onChangePreservePitch(e.target.checked)}
              className="accent-[var(--accent)]"
            />
            Audio pitch-corrigé (atempo)
          </label>
          <label className="flex items-center gap-1.5 cursor-pointer">
            <input
              type="checkbox"
              checked={muteAudio}
              onChange={(e) => onChangeMuteAudio(e.target.checked)}
              className="accent-[var(--accent)]"
            />
            Muet
          </label>
        </div>
      </section>

      {/* Crop presets */}
      <section className="space-y-2">
        <div className="flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-zinc-500">
          <Crop className="w-3 h-3" />
          Recadrage (Crop)
        </div>
        <div className="grid grid-cols-5 gap-1">
          {(
            [
              ['none', 'Aucun'],
              ['free', 'Libre'],
              ['16:9', '16:9'],
              ['9:16', '9:16'],
              ['1:1', '1:1'],
            ] as const
          ).map(([preset, label]) => {
            const active =
              (preset === 'none' && crop === null) ||
              (preset === 'free' && crop !== null && crop.aspect_ratio === null) ||
              (crop !== null && crop.aspect_ratio === preset);
            return (
              <button
                key={preset}
                type="button"
                onClick={() => onSelectCropPreset(preset)}
                className={`py-1 rounded border text-[11px] ${
                  active
                    ? 'bg-accent-subtle border-accent text-zinc-100 font-medium'
                    : 'bg-canvas border-border text-zinc-400 hover:text-zinc-100'
                }`}
              >
                {label}
              </button>
            );
          })}
        </div>
      </section>

      {/* Multi-track Audio Mixer (Live Web Audio API Preview) */}
      <section className="space-y-2.5">
        <div className="flex items-center justify-between">
          <span className="text-[11px] font-semibold uppercase tracking-wider text-zinc-500">
            Mixeur Audio Multi-pistes
          </span>
          {hasMultitrack && (
            <span className="text-[10px] text-zinc-400">Pré-écoute temps réel</span>
          )}
        </div>
        <div className="bg-canvas border border-border rounded-md p-3 space-y-3">
          {renderTrackSlider(
            'Jeu (Piste 2)',
            audioMix.game_volume,
            audioMix.game_muted,
            (v) => onChangeAudioMix({ ...audioMix, game_volume: v, game_muted: false }),
            () => onChangeAudioMix({ ...audioMix, game_muted: !audioMix.game_muted }),
          )}
          {renderTrackSlider(
            'Micro (Piste 3)',
            audioMix.mic_volume,
            audioMix.mic_muted,
            (v) => onChangeAudioMix({ ...audioMix, mic_volume: v, mic_muted: false }),
            () => onChangeAudioMix({ ...audioMix, mic_muted: !audioMix.mic_muted }),
          )}
          {renderTrackSlider(
            'Discord (Piste 4)',
            audioMix.discord_volume,
            audioMix.discord_muted,
            (v) => onChangeAudioMix({ ...audioMix, discord_volume: v, discord_muted: false }),
            () => onChangeAudioMix({ ...audioMix, discord_muted: !audioMix.discord_muted }),
          )}
        </div>
      </section>

      {/* Progress & Status */}
      {progress && (
        <div className="bg-canvas border border-border rounded-md p-2.5 space-y-1.5">
          <div className="flex items-center justify-between text-[11px]">
            <span className="text-zinc-300">{progress.stage}</span>
            <span className="tabular-nums text-zinc-400">{Math.round(progress.percent)}%</span>
          </div>
          <div className="h-1.5 bg-surface rounded overflow-hidden">
            <div
              className="h-full bg-accent transition-all"
              style={{ width: `${Math.min(100, progress.percent)}%` }}
            />
          </div>
          {progress.error && <p className="text-[11px] text-red-400">{progress.error}</p>}
        </div>
      )}
      {statusMessage && <p className="text-[11px] text-emerald-400">{statusMessage}</p>}
      {errorMessage && (
        <div
          role="alert"
          className="text-[11px] text-red-400 bg-red-950/40 border border-red-900/60 rounded-md px-2.5 py-2"
        >
          {errorMessage}
        </div>
      )}

      {/* Discord Export (< 10 Mo) */}
      <section className="pt-2 border-t border-border space-y-2">
        <label className="flex items-center gap-2 text-[11px] text-zinc-300 cursor-pointer">
          <input
            type="checkbox"
            checked={copyDiscordToClipboard}
            onChange={(e) => onChangeCopyClipboard(e.target.checked)}
            className="accent-[var(--accent)]"
          />
          Copier le fichier dans le presse-papiers Windows
        </label>

        <button
          type="button"
          disabled={busy}
          onClick={onExportDiscord}
          className="w-full inline-flex items-center justify-center gap-1.5 py-2 px-3 rounded-md bg-canvas hover:bg-surface-hover disabled:opacity-40 border border-border text-xs font-medium text-zinc-100"
        >
          <Share2 className="w-3.5 h-3.5" />
          Export rapide Discord (&lt; 10 Mo)
        </button>
      </section>

      {/* Save to Google Drive */}
      <section className="space-y-2">
        <button
          type="button"
          disabled={busy}
          onClick={() => onSaveDrive(true)}
          className="w-full inline-flex items-center justify-center gap-1.5 py-2 px-3 rounded-md bg-accent hover:bg-accent-hover disabled:opacity-40 text-xs font-semibold text-white"
        >
          <CloudUpload className="w-3.5 h-3.5" />
          Remplacer le clip sur Drive
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={() => onSaveDrive(false)}
          className="w-full inline-flex items-center justify-center gap-1.5 py-2 px-3 rounded-md bg-canvas hover:bg-surface-hover disabled:opacity-40 border border-border text-xs font-medium text-zinc-200"
        >
          <CloudUpload className="w-3.5 h-3.5" />
          Enregistrer comme nouveau clip
        </button>
      </section>
    </div>
  );
}
