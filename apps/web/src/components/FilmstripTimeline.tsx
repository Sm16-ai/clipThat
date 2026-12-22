import React, { useRef, useState } from 'react';
import { RotateCcw, RotateCw, Scissors, ZoomIn } from 'lucide-react';
import { formatSeconds } from '../lib/format';
import type { TimeRange } from '../types/api';

interface FilmstripTimelineProps {
  duration: number;
  currentTime: number;
  filmstripUrls: string[];
  canEdit: boolean;
  trimStart: number;
  trimEnd: number;
  removedSegments: TimeRange[];
  onSeek: (timeSec: number) => void;
  onChangeTrim: (start: number, end: number) => void;
  onAddCutAtPlayhead: () => void;
}

export function FilmstripTimeline({
  duration,
  currentTime,
  filmstripUrls,
  canEdit,
  trimStart,
  trimEnd,
  removedSegments,
  onSeek,
  onChangeTrim,
  onAddCutAtPlayhead,
}: FilmstripTimelineProps) {
  const [zoom, setZoom] = useState(1);
  const trackRef = useRef<HTMLDivElement>(null);

  const safeDur = Math.max(0.1, duration);
  const pct = (t: number) => Math.max(0, Math.min(100, (t / safeDur) * 100));

  const timeFromClientX = (clientX: number): number => {
    const rect = trackRef.current?.getBoundingClientRect();
    if (!rect || rect.width <= 0) return 0;
    const ratio = Math.max(0, Math.min(1, (clientX - rect.left) / rect.width));
    return ratio * safeDur;
  };

  const handleTrackMouseDown = (e: React.MouseEvent) => {
    onSeek(timeFromClientX(e.clientX));
    const onMove = (ev: MouseEvent) => onSeek(timeFromClientX(ev.clientX));
    const onUp = () => {
      window.removeEventListener('mousemove', onMove);
      window.removeEventListener('mouseup', onUp);
    };
    window.addEventListener('mousemove', onMove);
    window.addEventListener('mouseup', onUp);
  };

  const startTrimDrag = (edge: 'start' | 'end', e: React.MouseEvent) => {
    e.stopPropagation();
    e.preventDefault();
    const onMove = (ev: MouseEvent) => {
      const t = timeFromClientX(ev.clientX);
      if (edge === 'start') {
        onChangeTrim(Math.min(t, trimEnd - 0.5), trimEnd);
      } else {
        onChangeTrim(trimStart, Math.max(t, trimStart + 0.5));
      }
    };
    const onUp = () => {
      window.removeEventListener('mousemove', onMove);
      window.removeEventListener('mouseup', onUp);
    };
    window.addEventListener('mousemove', onMove);
    window.addEventListener('mouseup', onUp);
  };

  return (
    <div className="bg-chrome border-t border-border px-4 py-2.5 space-y-2 select-none shrink-0">
      {/* Controls row: -5s / +5s, time readout, cut button, zoom slider */}
      <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={() => onSeek(Math.max(0, currentTime - 5))}
            className="inline-flex items-center gap-1 px-2 py-1 rounded-md bg-surface hover:bg-surface-hover border border-border text-zinc-300 tabular-nums"
          >
            <RotateCcw className="w-3 h-3" />
            -5s
          </button>
          <button
            type="button"
            onClick={() => onSeek(Math.min(safeDur, currentTime + 5))}
            className="inline-flex items-center gap-1 px-2 py-1 rounded-md bg-surface hover:bg-surface-hover border border-border text-zinc-300 tabular-nums"
          >
            +5s
            <RotateCw className="w-3 h-3" />
          </button>

          <span className="ml-2 text-zinc-200 tabular-nums font-medium">
            {formatSeconds(currentTime)}
            <span className="text-zinc-500"> / {formatSeconds(safeDur)}</span>
          </span>

          {canEdit && (
            <button
              type="button"
              onClick={onAddCutAtPlayhead}
              className="ml-2 inline-flex items-center gap-1 px-2 py-1 rounded-md bg-surface hover:bg-surface-hover border border-border text-zinc-300"
              title="Couper un segment de 2s autour du curseur"
            >
              <Scissors className="w-3 h-3" />
              Couper ici
            </button>
          )}
        </div>

        <div className="flex items-center gap-2 text-zinc-400">
          <ZoomIn className="w-3.5 h-3.5" />
          <input
            type="range"
            min={1}
            max={6}
            step={0.5}
            value={zoom}
            onChange={(e) => setZoom(Number(e.target.value))}
            className="w-24 accent-[var(--accent)]"
          />
          <span className="text-[11px] tabular-nums w-7">{zoom.toFixed(1)}x</span>
        </div>
      </div>

      {/* Scrollable Filmstrip Track */}
      <div className="overflow-x-auto pb-1">
        <div
          ref={trackRef}
          onMouseDown={handleTrackMouseDown}
          style={{ width: `${zoom * 100}%` }}
          className="relative h-14 bg-canvas border border-border rounded-md overflow-hidden cursor-pointer"
        >
          {/* Filmstrip Thumbnails */}
          {filmstripUrls.length > 0 ? (
            <div className="absolute inset-0 flex">
              {filmstripUrls.map((url, idx) => (
                <img
                  key={idx}
                  src={url}
                  alt=""
                  draggable={false}
                  className="h-full flex-1 object-cover border-r border-black/30 opacity-85"
                />
              ))}
            </div>
          ) : (
            <div className="absolute inset-0 flex items-center justify-center text-[11px] text-zinc-600">
              Timeline ({formatSeconds(safeDur)})
            </div>
          )}

          {/* Dimmed out-of-trim regions */}
          {canEdit && (
            <>
              <div
                style={{ width: `${pct(trimStart)}%` }}
                className="absolute left-0 top-0 bottom-0 bg-black/70 pointer-events-none"
              />
              <div
                style={{ left: `${pct(trimEnd)}%`, right: 0 }}
                className="absolute top-0 bottom-0 bg-black/70 pointer-events-none"
              />

              {/* Removed Cut/Split segments */}
              {removedSegments.map((seg, i) => (
                <div
                  key={i}
                  style={{
                    left: `${pct(seg.start_sec)}%`,
                    width: `${Math.max(0.5, pct(seg.end_sec) - pct(seg.start_sec))}%`,
                  }}
                  className="absolute top-0 bottom-0 bg-red-600/45 border-x border-red-400 pointer-events-none"
                />
              ))}

              {/* Active Trim border + Handles */}
              <div
                style={{ left: `${pct(trimStart)}%` }}
                onMouseDown={(e) => startTrimDrag('start', e)}
                className="absolute top-0 bottom-0 w-2.5 -ml-1 bg-accent cursor-ew-resize z-10 flex items-center justify-center"
                title={`Début : ${formatSeconds(trimStart)}`}
              >
                <span className="w-0.5 h-5 bg-white/80 rounded" />
              </div>
              <div
                style={{ left: `${pct(trimEnd)}%` }}
                onMouseDown={(e) => startTrimDrag('end', e)}
                className="absolute top-0 bottom-0 w-2.5 -ml-1.5 bg-accent cursor-ew-resize z-10 flex items-center justify-center"
                title={`Fin : ${formatSeconds(trimEnd)}`}
              >
                <span className="w-0.5 h-5 bg-white/80 rounded" />
              </div>
            </>
          )}

          {/* Playhead */}
          <div
            style={{ left: `${pct(currentTime)}%` }}
            className="absolute top-0 bottom-0 w-0.5 bg-white z-20 pointer-events-none"
          />
        </div>
      </div>
    </div>
  );
}
