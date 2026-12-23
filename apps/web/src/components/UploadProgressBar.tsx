import { PauseCircle, Send, UploadCloud } from 'lucide-react';
import { formatBytes, formatSpeedBps } from '../lib/format';
import type { UploadQueueStatus } from '../types/api';

interface UploadProgressBarProps {
  status: UploadQueueStatus;
  onForceUploadNow: () => Promise<void>;
}

export function UploadProgressBar({ status, onForceUploadNow }: UploadProgressBarProps) {
  if (status.pending_count <= 0) return null;

  const pct = Math.max(0, Math.min(100, status.active_progress_percent ?? 0));
  const paused = status.paused_for_game;
  const title = status.active_upload_title || 'Clip en attente d’envoi';
  const queueLabel =
    status.queue_total > 1
      ? `${status.queue_index}/${status.queue_total}`
      : `1/1`;

  return (
    <div className="bg-chrome border-t border-border px-4 py-2 shrink-0 flex flex-col sm:flex-row sm:items-center gap-2 sm:gap-4 text-xs z-20">
      {/* Left: Icon + Title + Queue counter */}
      <div className="flex items-center gap-2 min-w-0 sm:w-64 shrink-0">
        {paused ? (
          <PauseCircle className="w-4 h-4 text-amber-400 shrink-0" />
        ) : (
          <UploadCloud className="w-4 h-4 text-accent shrink-0" />
        )}
        <span className="text-zinc-200 font-medium truncate" title={title}>
          {title}
        </span>
        <span className="px-1.5 py-0.5 rounded bg-surface border border-border text-[10px] text-zinc-400 tabular-nums shrink-0">
          {queueLabel}
        </span>
      </div>

      {/* Center: Smooth progress bar + exact percentage */}
      <div className="flex-1 flex items-center gap-2.5 min-w-0">
        <div className="flex-1 h-1.5 bg-surface rounded-full overflow-hidden border border-border/60">
          <div
            className={`h-full transition-[width] duration-200 ${
              paused ? 'bg-amber-400/80' : 'bg-accent'
            }`}
            style={{ width: `${Math.max(pct, pct > 0 ? 2 : 0)}%` }}
          />
        </div>
        <span className="text-[11px] font-semibold text-zinc-200 tabular-nums w-9 text-right shrink-0">
          {pct}%
        </span>
      </div>

      {/* Right: Live speed or pause reason + force button */}
      <div className="flex items-center justify-between sm:justify-end gap-2.5 shrink-0 text-[11px]">
        {paused ? (
          <>
            <span className="text-amber-300 truncate max-w-[240px]">
              En pause — {status.pause_reason ?? 'En jeu'}
            </span>
            <button
              type="button"
              onClick={() => onForceUploadNow()}
              className="inline-flex items-center gap-1 px-2 py-1 rounded bg-amber-500/20 hover:bg-amber-500/35 border border-amber-500/40 text-[11px] font-medium text-amber-100 transition-colors shrink-0"
              title="Forcer l'envoi immédiat"
            >
              <Send className="w-3 h-3" />
              Envoyer maintenant
            </button>
          </>
        ) : (
          <div className="flex items-center gap-2 text-zinc-400 tabular-nums">
            {status.total_bytes > 0 && (
              <span className="hidden md:inline">
                {formatBytes(status.bytes_sent)} / {formatBytes(status.total_bytes)}
              </span>
            )}
            <span className="text-zinc-200 font-medium">
              {status.current_speed_bps > 0
                ? formatSpeedBps(status.current_speed_bps)
                : 'Préparation…'}
            </span>
            {status.last_error && (
              <span className="text-red-400 truncate max-w-[160px]" title={status.last_error}>
                • {status.last_error}
              </span>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
