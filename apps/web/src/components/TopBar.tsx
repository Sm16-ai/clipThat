import {
  ChevronLeft,
  ChevronRight,
  Cloud,
  CloudOff,
  Film,
  Menu,
  Minus,
  PauseCircle,
  Send,
  Square,
  X,
  UploadCloud,
} from 'lucide-react';
import { desktop, isTauri } from '../lib/platform';
import type {
  CaptureStatus,
  DriveQuota,
  LocalConfig,
  UploadQueueStatus,
  UserProfile,
} from '../types/api';

interface TopBarProps {
  user: UserProfile;
  captureStatus: CaptureStatus | null;
  uploadQueueStatus: UploadQueueStatus | null;
  localConfig: LocalConfig | null;
  driveQuota: DriveQuota;
  canGoBack: boolean;
  canGoForward: boolean;
  onBack: () => void;
  onForward: () => void;
  onToggleMobileMenu: () => void;
  onForceUploadNow: () => Promise<void>;
}

export function TopBar({
  user,
  captureStatus,
  uploadQueueStatus,
  localConfig,
  driveQuota,
  canGoBack,
  canGoForward,
  onBack,
  onForward,
  onToggleMobileMenu,
  onForceUploadNow,
}: TopBarProps) {
  const isDesktop = isTauri();
  const shortKey = localConfig?.capture.hotkey_short_clip ?? 'F8';
  const shortSecs = localConfig?.capture.short_clip_secs ?? 30;
  const longKey = localConfig?.capture.hotkey_long_clip ?? 'F9';
  const longSecs = localConfig?.capture.long_clip_secs ?? 60;
  const shotKey = localConfig?.capture.hotkey_screenshot ?? 'F7';
  const longLabel = longSecs % 60 === 0 ? `${longSecs / 60}m` : `${longSecs}s`;

  return (
    <header
      data-tauri-drag-region={isDesktop ? true : undefined}
      className="h-12 bg-chrome border-b border-border px-3 flex items-center justify-between gap-3 select-none shrink-0"
    >
      {/* Left: Mobile drawer button + Dynamic brand + Nav arrows */}
      <div className="flex items-center gap-2.5 min-w-0">
        <button
          type="button"
          onClick={onToggleMobileMenu}
          className="md:hidden p-1.5 rounded-md text-zinc-400 hover:text-zinc-100 hover:bg-surface-hover"
          aria-label="Ouvrir le menu"
        >
          <Menu className="w-4 h-4" />
        </button>

        <div className="flex items-center gap-2 pr-1">
          <div className="w-6 h-6 rounded-md bg-accent flex items-center justify-center text-white shrink-0">
            <Film className="w-3.5 h-3.5" />
          </div>
          <span className="text-xs font-semibold tracking-tight text-zinc-100 whitespace-nowrap">
            {user.app_title}
          </span>
        </div>

        <div className="hidden sm:flex items-center gap-0.5 ml-1">
          <button
            type="button"
            disabled={!canGoBack}
            onClick={onBack}
            className="p-1 rounded-md text-zinc-400 hover:text-zinc-100 hover:bg-surface-hover disabled:opacity-30"
            title="Précédent"
          >
            <ChevronLeft className="w-4 h-4" />
          </button>
          <button
            type="button"
            disabled={!canGoForward}
            onClick={onForward}
            className="p-1 rounded-md text-zinc-400 hover:text-zinc-100 hover:bg-surface-hover disabled:opacity-30"
            title="Suivant"
          >
            <ChevronRight className="w-4 h-4" />
          </button>
        </div>
      </div>

      {/* Center (Desktop): Live game status + realistic keycaps */}
      {isDesktop && (
        <div className="hidden lg:flex items-center gap-3 min-w-0">
          <div className="flex items-center gap-2 px-2.5 py-1 rounded-md bg-surface border border-border text-xs">
            <span
              className={`w-2 h-2 rounded-full shrink-0 ${
                captureStatus?.state === 'recording'
                  ? 'bg-emerald-500'
                  : captureStatus?.state === 'saving'
                    ? 'bg-amber-400'
                    : captureStatus?.state === 'error'
                      ? 'bg-red-500'
                      : 'bg-zinc-600'
              }`}
            />
            <span className="text-zinc-300 truncate max-w-[180px]">
              {captureStatus?.active_game
                ? captureStatus.active_game
                : "En attente d'un jeu"}
            </span>
          </div>

          <div className="flex items-center gap-2.5 text-[11px] text-zinc-400">
            <span className="flex items-center gap-1.5">
              <kbd className="keycap">{shortKey}</kbd>
              <span className="tabular-nums">Clip {shortSecs}s</span>
            </span>
            <span className="flex items-center gap-1.5">
              <kbd className="keycap">{longKey}</kbd>
              <span className="tabular-nums">Clip Long {longLabel}</span>
            </span>
            <span className="flex items-center gap-1.5">
              <kbd className="keycap">{shotKey}</kbd>
              <span>Capture</span>
            </span>
          </div>
        </div>
      )}

      {/* Right: Drive sync status + Active profile pill + Window controls */}
      <div className="flex items-center gap-2.5 shrink-0">
        {isDesktop &&
        ((uploadQueueStatus && uploadQueueStatus.pending_count > 0) ||
          (captureStatus && captureStatus.pending_uploads > 0)) ? (
          (() => {
            const count =
              uploadQueueStatus?.pending_count ?? captureStatus?.pending_uploads ?? 0;
            const paused = uploadQueueStatus?.paused_for_game ?? false;
            const pct = uploadQueueStatus?.active_progress_percent;
            const rateLabel =
              uploadQueueStatus?.rate_limit_kbps === 250
                ? '250 Ko/s max'
                : uploadQueueStatus?.rate_limit_kbps === 1024
                  ? '1 Mo/s max'
                  : 'Débit illimité';
            const tooltip = paused
              ? `${count} clip${count > 1 ? 's' : ''} sauvegardé${count > 1 ? 's' : ''} localement — envoi en pause pendant ${uploadQueueStatus?.active_game_name ?? 'le jeu'}`
              : [
                  uploadQueueStatus?.active_upload_title
                    ? `Envoi : ${uploadQueueStatus.active_upload_title}`
                    : `${count} fichier${count > 1 ? 's' : ''} en attente`,
                  rateLabel,
                  uploadQueueStatus?.last_error ? `Erreur : ${uploadQueueStatus.last_error}` : null,
                ]
                  .filter(Boolean)
                  .join(' • ');

            if (paused) {
              return (
                <div
                  className="hidden sm:flex items-center gap-1.5 px-2 py-1 rounded-md bg-amber-950/40 border border-amber-700/60 text-[11px] text-amber-200 tabular-nums"
                  title={tooltip}
                >
                  <PauseCircle className="w-3.5 h-3.5 text-amber-400 shrink-0" />
                  <span>
                    {count} clip{count > 1 ? 's' : ''} en attente — jeu en cours
                  </span>
                  <button
                    type="button"
                    onClick={() => onForceUploadNow()}
                    className="ml-1 inline-flex items-center gap-1 px-1.5 py-0.5 rounded bg-amber-500/20 hover:bg-amber-500/35 border border-amber-500/40 text-[10px] font-medium text-amber-100 transition-colors"
                    title="Forcer l'envoi immédiat de la file d'attente"
                  >
                    <Send className="w-2.5 h-2.5" />
                    Envoyer maintenant
                  </button>
                </div>
              );
            }

            return (
              <div
                className="hidden sm:flex items-center gap-1.5 px-2 py-1 rounded-md bg-surface border border-border text-[11px] text-zinc-300 tabular-nums"
                title={tooltip}
              >
                <UploadCloud className="w-3.5 h-3.5 text-accent shrink-0" />
                <span>
                  {pct !== null && pct !== undefined
                    ? `Envoi ${pct}%${count > 1 ? ` (${count})` : ''}`
                    : `Sync ${count}`}
                </span>
              </div>
            );
          })()
        ) : (
          <div
            className="hidden sm:flex items-center gap-1.5 px-2 py-1 rounded-md bg-surface border border-border text-[11px] text-zinc-400"
            title={
              driveQuota.connected
                ? `Google Drive connecté (${driveQuota.account_email ?? '5 To'})`
                : 'Google Drive non connecté'
            }
          >
            {driveQuota.connected ? (
              <>
                <Cloud className="w-3.5 h-3.5 text-emerald-500" />
                <span>Drive prêt</span>
              </>
            ) : (
              <>
                <CloudOff className="w-3.5 h-3.5 text-zinc-500" />
                <span>Drive hors ligne</span>
              </>
            )}
          </div>
        )}

        <div className="flex items-center gap-1.5 px-2 py-1 rounded-md bg-accent-subtle border border-accent/40 text-xs font-medium text-zinc-100">
          <span className="w-2 h-2 rounded-full bg-accent" />
          <span>{user.display_name}</span>
        </div>

        {isDesktop && (
          <div className="flex items-center ml-1 border-l border-border pl-2 gap-0.5">
            <button
              type="button"
              onClick={() => desktop.minimizeWindow()}
              className="p-1.5 rounded-md text-zinc-400 hover:text-zinc-100 hover:bg-surface-hover"
              title="Réduire"
            >
              <Minus className="w-3.5 h-3.5" />
            </button>
            <button
              type="button"
              onClick={() => desktop.toggleMaximizeWindow()}
              className="p-1.5 rounded-md text-zinc-400 hover:text-zinc-100 hover:bg-surface-hover"
              title="Agrandir / Restaurer"
            >
              <Square className="w-3 h-3" />
            </button>
            <button
              type="button"
              onClick={() => desktop.closeToTray()}
              className="p-1.5 rounded-md text-zinc-400 hover:text-white hover:bg-red-700/80"
              title="Fermer dans le System Tray (zéro WebView en jeu)"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          </div>
        )}
      </div>
    </header>
  );
}
