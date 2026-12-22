import React, { useRef } from 'react';
import type { CropRect } from '../types/api';

interface CropOverlayProps {
  videoWidth: number;
  videoHeight: number;
  crop: CropRect;
  onChange: (next: CropRect) => void;
}

export function CropOverlay({ videoWidth, videoHeight, crop, onChange }: CropOverlayProps) {
  const containerRef = useRef<HTMLDivElement>(null);

  const vw = Math.max(1, videoWidth);
  const vh = Math.max(1, videoHeight);

  const leftPct = (crop.x / vw) * 100;
  const topPct = (crop.y / vh) * 100;
  const widthPct = (crop.width / vw) * 100;
  const heightPct = (crop.height / vh) * 100;

  const startDrag = (mode: 'move' | 'se', e: React.MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
    const box = containerRef.current?.getBoundingClientRect();
    if (!box) return;

    const startX = e.clientX;
    const startY = e.clientY;
    const init = { ...crop };

    const onMove = (ev: MouseEvent) => {
      const dx = Math.round(((ev.clientX - startX) / box.width) * vw);
      const dy = Math.round(((ev.clientY - startY) / box.height) * vh);

      if (mode === 'move') {
        const nx = Math.max(0, Math.min(vw - init.width, init.x + dx));
        const ny = Math.max(0, Math.min(vh - init.height, init.y + dy));
        onChange({ ...init, x: nx, y: ny });
      } else {
        let nw = Math.max(120, Math.min(vw - init.x, init.width + dx));
        let nh = Math.max(120, Math.min(vh - init.y, init.height + dy));

        if (init.aspect_ratio === '16:9') {
          nh = Math.round((nw * 9) / 16);
        } else if (init.aspect_ratio === '9:16') {
          nw = Math.round((nh * 9) / 16);
        } else if (init.aspect_ratio === '1:1') {
          const s = Math.min(nw, nh);
          nw = s;
          nh = s;
        }

        // Keep even dimensions for H.264 encoders
        nw = Math.max(64, Math.min(vw - init.x, nw - (nw % 2)));
        nh = Math.max(64, Math.min(vh - init.y, nh - (nh % 2)));
        onChange({ ...init, width: nw, height: nh });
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
    <div ref={containerRef} className="absolute inset-0 pointer-events-none select-none z-10">
      <div
        onMouseDown={(e) => startDrag('move', e)}
        style={{
          left: `${leftPct}%`,
          top: `${topPct}%`,
          width: `${widthPct}%`,
          height: `${heightPct}%`,
        }}
        className="absolute pointer-events-auto border-2 border-accent bg-accent/10 cursor-move"
      >
        <div className="absolute top-1 left-1 px-1.5 py-0.5 rounded bg-black/80 text-[10px] text-zinc-200 tabular-nums">
          {crop.width}×{crop.height}
          {crop.aspect_ratio ? ` (${crop.aspect_ratio})` : ''}
        </div>
        <div
          onMouseDown={(e) => startDrag('se', e)}
          className="absolute -right-1.5 -bottom-1.5 w-3.5 h-3.5 bg-accent border border-white rounded-sm cursor-nwse-resize"
          title="Redimensionner le recadrage"
        />
      </div>
    </div>
  );
}
