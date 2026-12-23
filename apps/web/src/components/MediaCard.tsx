import React, { useEffect, useRef, useState } from 'react';
import {
  Camera,
  Check,
  Cloud,
  FolderPlus,
  Gamepad2,
  Hash,
  Link2,
  MessageSquare,
  Play,
  SlidersHorizontal,
  Star,
  Trash2,
} from 'lucide-react';
import { resolveMediaUrl } from '../lib/api';
import { formatBytes, formatDurationMs, formatShortDate } from '../lib/format';
import type { Album, KeywordTag, MediaItem } from '../types/api';
import { KeywordTitlePopover } from './KeywordTitlePopover';

interface MediaCardProps {
  item: MediaItem;
  isOwner: boolean;
  isDesktop: boolean;
  keywords: KeywordTag[];
  myAlbums: Album[];
  selected: boolean;
  selectionMode: boolean;
  onToggleSelect: (id: string) => void;
  onOpen: (item: MediaItem, openEditor?: boolean) => void;
  onRename: (id: string, title: string) => Promise<void>;
  onToggleFavorite: (id: string) => Promise<void>;
  onQuickDelete: (item: MediaItem) => void;
  onAssignAlbums: (mediaId: string, albumIds: string[]) => Promise<void>;
  onCopyShareLink: (item: MediaItem) => Promise<void>;
  onCreateKeyword: (label: string) => Promise<void>;
  onRenameKeyword: (id: string, label: string) => Promise<void>;
  onDeleteKeyword: (id: string) => Promise<void>;
}

export function MediaCard({
  item,
  isOwner,
  isDesktop,
  keywords,
  myAlbums,
  selected,
  selectionMode,
  onToggleSelect,
  onOpen,
  onRename,
  onToggleFavorite,
  onQuickDelete,
  onAssignAlbums,
  onCopyShareLink,
  onCreateKeyword,
  onRenameKeyword,
  onDeleteKeyword,
}: MediaCardProps) {
  const [titlePopoverOpen, setTitlePopoverOpen] = useState(false);
  const [albumPopoverOpen, setAlbumPopoverOpen] = useState(false);
  const [thumbFailed, setThumbFailed] = useState(false);

  // Hover Scrub preview state (clips only)
  const [hoverActive, setHoverActive] = useState(false);
  const [videoReady, setVideoReady] = useState(false);
  const [scrubRatio, setScrubRatio] = useState<number | null>(null);
  const hoverTimerRef = useRef<number | null>(null);
  const rafRef = useRef<number | null>(null);
  const videoRef = useRef<HTMLVideoElement | null>(null);

  const thumbSrc = resolveMediaUrl(item.thumbnail_url);
  const streamSrc = resolveMediaUrl(item.stream_url);
  const visibleReactions = item.reactions.filter((r) => r.count > 0);

  useEffect(() => {
    setThumbFailed(false);
  }, [thumbSrc]);

  const stopHoverPreview = () => {
    if (hoverTimerRef.current !== null) {
      window.clearTimeout(hoverTimerRef.current);
      hoverTimerRef.current = null;
    }
    if (rafRef.current !== null) {
      window.cancelAnimationFrame(rafRef.current);
      rafRef.current = null;
    }
    const v = videoRef.current;
    if (v) {
      v.pause();
      v.removeAttribute('src');
      v.load();
    }
    setHoverActive(false);
    setVideoReady(false);
    setScrubRatio(null);
  };

  useEffect(() => {
    return () => {
      if (hoverTimerRef.current !== null) window.clearTimeout(hoverTimerRef.current);
      if (rafRef.current !== null) window.cancelAnimationFrame(rafRef.current);
    };
  }, []);

  const handleThumbMouseEnter = () => {
    if (item.media_type !== 'clip') return;
    if (hoverTimerRef.current !== null) window.clearTimeout(hoverTimerRef.current);
    hoverTimerRef.current = window.setTimeout(() => {
      setHoverActive(true);
    }, 180);
  };

  const handleThumbMouseMove = (e: React.MouseEvent<HTMLDivElement>) => {
    if (item.media_type !== 'clip' || !hoverActive) return;
    const rect = e.currentTarget.getBoundingClientRect();
    if (rect.width <= 0) return;
    const ratio = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
    setScrubRatio(ratio);

    if (rafRef.current !== null) window.cancelAnimationFrame(rafRef.current);
    rafRef.current = window.requestAnimationFrame(() => {
      const v = videoRef.current;
      if (v && v.readyState >= 1 && Number.isFinite(v.duration) && v.duration > 0) {
        try {
          v.currentTime = ratio * v.duration;
        } catch {
          // ignore transient seek errors while buffering
        }
      }
    });
  };

  const handleCardPrimaryClick = (e: React.MouseEvent) => {
    if (isOwner && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      e.stopPropagation();
      onToggleSelect(item.id);
      return;
    }
    onOpen(item, false);
  };

  const toggleAlbum = async (albumId: string) => {
    const exists = item.album_ids.includes(albumId);
    const next = exists
      ? item.album_ids.filter((id) => id !== albumId)
      : [...item.album_ids, albumId];
    await onAssignAlbums(item.id, next);
  };

  return (
    <article
      className={`group/card relative bg-surface hover:bg-surface-hover border rounded-lg transition-all flex flex-col ${
        selected
          ? 'border-accent ring-2 ring-accent/60'
          : 'border-border'
      }`}
    >
      {/* 16:9 Thumbnail + Hover Scrub + Quick Action Overlays */}
      <div
        role="button"
        tabIndex={0}
        onClick={handleCardPrimaryClick}
        onKeyDown={(e) => {
          if (e.key === 'Enter' || e.key === ' ') {
            e.preventDefault();
            onOpen(item, false);
          }
        }}
        onMouseEnter={handleThumbMouseEnter}
        onMouseMove={handleThumbMouseMove}
        onMouseLeave={stopHoverPreview}
        className="relative aspect-video w-full bg-canvas rounded-t-lg overflow-hidden text-left block cursor-pointer select-none"
      >
        {!thumbFailed ? (
          <img
            src={thumbSrc}
            alt={item.title}
            loading="lazy"
            onError={() => setThumbFailed(true)}
            className="w-full h-full object-cover"
          />
        ) : (
          <div className="w-full h-full bg-chrome flex flex-col items-center justify-center gap-1.5 text-zinc-400">
            {item.media_type === 'clip' ? (
              <Play className="w-7 h-7" />
            ) : (
              <Camera className="w-7 h-7" />
            )}
            <span className="text-[10px] text-zinc-500">Aperçu indisponible</span>
          </div>
        )}

        {/* Lazy-loaded Hover Scrub Video Preview (clips only) */}
        {hoverActive && item.media_type === 'clip' && (
          <video
            ref={videoRef}
            src={streamSrc}
            muted
            playsInline
            loop
            preload="metadata"
            onLoadedData={(e) => {
              setVideoReady(true);
              const v = e.currentTarget;
              if (scrubRatio !== null && Number.isFinite(v.duration) && v.duration > 0) {
                try {
                  v.currentTime = scrubRatio * v.duration;
                } catch {
                  // ignore
                }
              }
              v.play().catch(() => {});
            }}
            className={`absolute inset-0 w-full h-full object-cover pointer-events-none transition-opacity duration-150 ${
              videoReady ? 'opacity-100' : 'opacity-0'
            }`}
          />
        )}

        {/* Top-left: Discreet Multi-Select Checkbox (Owner only) */}
        {isOwner && (
          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              onToggleSelect(item.id);
            }}
            title={selected ? 'Désélectionner (Ctrl+Clic)' : 'Sélectionner (Ctrl+Clic)'}
            className={`absolute top-2 left-2 z-20 w-5 h-5 rounded border flex items-center justify-center transition-opacity ${
              selected
                ? 'bg-accent border-accent text-white opacity-100'
                : selectionMode
                  ? 'bg-black/70 border-zinc-400 text-transparent hover:border-white opacity-100'
                  : 'bg-black/70 border-zinc-400/80 text-transparent hover:border-white opacity-0 group-hover/card:opacity-100'
            }`}
          >
            <Check className="w-3.5 h-3.5 stroke-[3]" />
          </button>
        )}

        {/* Top-right: Quick Favorite & Quick Delete (Owner) */}
        <div
          onClick={(e) => e.stopPropagation()}
          className="absolute top-2 right-2 z-20 flex items-center gap-1"
        >
          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              onToggleFavorite(item.id);
            }}
            title={item.is_favorite ? 'Retirer des favoris' : 'Ajouter aux favoris'}
            className={`p-1.5 rounded-md bg-black/75 hover:bg-black/90 border border-white/10 transition-all ${
              item.is_favorite
                ? 'text-amber-400 opacity-100'
                : 'text-zinc-200 hover:text-amber-300 opacity-0 group-hover/card:opacity-100'
            }`}
          >
            <Star className={`w-3.5 h-3.5 ${item.is_favorite ? 'fill-amber-400' : ''}`} />
          </button>

          {isOwner && (
            <button
              type="button"
              disabled={item.is_favorite}
              onClick={(e) => {
                e.stopPropagation();
                if (item.is_favorite) return;
                onQuickDelete(item);
              }}
              title={
                item.is_favorite
                  ? 'Favori verrouillé : retirez des favoris pour supprimer'
                  : 'Supprimer rapidement (annulable 5 s)'
              }
              className={`p-1.5 rounded-md bg-black/75 border border-white/10 transition-all opacity-0 group-hover/card:opacity-100 ${
                item.is_favorite
                  ? 'text-zinc-500 opacity-45 cursor-not-allowed'
                  : 'text-zinc-200 hover:text-red-400 hover:bg-black/90'
              }`}
            >
              <Trash2 className="w-3.5 h-3.5" />
            </button>
          )}
        </div>

        {/* Bottom-left: Discreet Game Badge */}
        {item.game_name && (
          <span className="absolute bottom-2 left-2 z-10 inline-flex items-center gap-1 max-w-[65%] px-1.5 py-0.5 rounded bg-black/75 text-[10px] font-medium text-zinc-200 pointer-events-none">
            <Gamepad2 className="w-2.5 h-2.5 text-zinc-400 shrink-0" />
            <span className="truncate">{item.game_name}</span>
          </span>
        )}

        {/* Bottom-right: Duration badge (clips) or screenshot badge */}
        {item.media_type === 'clip' ? (
          <span className="absolute bottom-2 right-2 z-10 px-1.5 py-0.5 rounded bg-black/85 text-[11px] font-medium text-zinc-100 tabular-nums pointer-events-none">
            {formatDurationMs(item.duration_ms)}
          </span>
        ) : (
          <span className="absolute bottom-2 right-2 z-10 px-1.5 py-0.5 rounded bg-black/85 text-[10px] font-medium text-zinc-200 uppercase pointer-events-none">
            Capture
          </span>
        )}

        {/* Hover Scrub Progress Bar */}
        {hoverActive && item.media_type === 'clip' && (
          <div className="absolute bottom-0 left-0 right-0 h-1 bg-white/20 z-20 pointer-events-none">
            <div
              className="h-full bg-accent transition-[width] duration-75"
              style={{ width: `${Math.round((scrubRatio ?? 0) * 100)}%` }}
            />
          </div>
        )}
      </div>

      {/* Card Body */}
      <div className="p-2.5 flex-1 flex flex-col justify-between gap-2 relative">
        <div>
          <div className="flex items-start justify-between gap-1.5">
            <button
              type="button"
              onClick={(e) => {
                if (isOwner && (e.ctrlKey || e.metaKey)) {
                  e.preventDefault();
                  onToggleSelect(item.id);
                  return;
                }
                if (isOwner) {
                  setTitlePopoverOpen((v) => !v);
                  setAlbumPopoverOpen(false);
                } else {
                  onOpen(item, false);
                }
              }}
              title={isOwner ? 'Cliquer pour renommer avec les mots-clés rapides' : item.title}
              className="text-left text-xs font-medium text-zinc-100 hover:text-white line-clamp-1 flex-1"
            >
              {item.title}
            </button>

            {isOwner && (
              <button
                type="button"
                onClick={() => {
                  setTitlePopoverOpen((v) => !v);
                  setAlbumPopoverOpen(false);
                }}
                className="p-1 -m-0.5 rounded text-zinc-500 hover:text-zinc-200 hover:bg-chrome shrink-0"
                title="Mots-clés rapides"
              >
                <Hash className="w-3.5 h-3.5" />
              </button>
            )}
          </div>

          {/* Compact Metadata Line */}
          <div className="mt-1 flex items-center flex-wrap gap-x-1.5 gap-y-0.5 text-[11px] text-zinc-400">
            <span className="inline-flex items-center gap-1 truncate max-w-[120px]">
              <Gamepad2 className="w-3 h-3 text-zinc-500 shrink-0" />
              <span className="truncate">{item.game_name || 'Jeu'}</span>
            </span>
            <span className="text-zinc-600">•</span>
            <Cloud className="w-3 h-3 text-zinc-500 shrink-0" />
            <span className="text-zinc-600">•</span>
            <span className="tabular-nums">{formatBytes(item.file_size_bytes)}</span>
            <span className="text-zinc-600">•</span>
            <span className="tabular-nums">{formatShortDate(item.created_at)}</span>
          </div>
        </div>

        {/* Subtle Footer */}
        <div className="pt-1.5 border-t border-border/80 flex items-center justify-between gap-2">
          <div className="flex items-center flex-wrap gap-1.5 text-[11px] text-zinc-400 tabular-nums min-w-0">
            {visibleReactions.map((r) => (
              <span
                key={r.emoji}
                className={`inline-flex items-center gap-0.5 px-1.5 py-0.5 rounded border text-[11px] leading-none ${
                  r.reacted_by_me
                    ? 'bg-accent-subtle border-accent/60 text-zinc-100'
                    : 'bg-chrome/80 border-border/70 text-zinc-300'
                }`}
                title={`${r.count} réaction${r.count > 1 ? 's' : ''} ${r.emoji}`}
              >
                <span>{r.emoji}</span>
                <span>{r.count}</span>
              </span>
            ))}
            <button
              type="button"
              onClick={() => onOpen(item, false)}
              className="inline-flex items-center gap-1 hover:text-zinc-200"
              title="Commentaires"
            >
              <MessageSquare className="w-3 h-3" />
              <span>{item.comment_count}</span>
            </button>
          </div>

          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={(e) => {
                e.stopPropagation();
                onToggleFavorite(item.id);
              }}
              className={`p-1 rounded hover:bg-chrome transition-colors ${
                item.is_favorite ? 'text-amber-400' : 'text-zinc-500 hover:text-zinc-200'
              }`}
              title={item.is_favorite ? 'Retirer des favoris' : 'Ajouter aux favoris'}
            >
              <Star className={`w-3.5 h-3.5 ${item.is_favorite ? 'fill-amber-400' : ''}`} />
            </button>

            {isOwner && (
              <>
                <button
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation();
                    setAlbumPopoverOpen((v) => !v);
                    setTitlePopoverOpen(false);
                  }}
                  className="p-1 rounded text-zinc-500 hover:text-zinc-200 hover:bg-chrome"
                  title="Assigner à un album"
                >
                  <FolderPlus className="w-3.5 h-3.5" />
                </button>

                <button
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation();
                    onCopyShareLink(item);
                  }}
                  className={`p-1 rounded hover:bg-chrome ${
                    item.share_token ? 'text-accent' : 'text-zinc-500 hover:text-zinc-200'
                  }`}
                  title="Partager / Copier le lien public"
                >
                  <Link2 className="w-3.5 h-3.5" />
                </button>

                {isDesktop && item.media_type === 'clip' && (
                  <button
                    type="button"
                    onClick={(e) => {
                      e.stopPropagation();
                      onOpen(item, true);
                    }}
                    className="p-1 rounded text-zinc-500 hover:text-zinc-100 hover:bg-chrome"
                    title="Ouvrir l'éditeur"
                  >
                    <SlidersHorizontal className="w-3.5 h-3.5" />
                  </button>
                )}
              </>
            )}
          </div>
        </div>

        {/* Quick Cumulative Keyword Title Popover */}
        {titlePopoverOpen && isOwner && (
          <KeywordTitlePopover
            initialTitle={item.title}
            gameName={item.game_name}
            keywords={keywords}
            onSave={(newTitle) => onRename(item.id, newTitle)}
            onCreateKeyword={onCreateKeyword}
            onRenameKeyword={onRenameKeyword}
            onDeleteKeyword={onDeleteKeyword}
            onClose={() => setTitlePopoverOpen(false)}
          />
        )}

        {/* Quick Album Assignment Popover */}
        {albumPopoverOpen && isOwner && (
          <div
            onClick={(e) => e.stopPropagation()}
            className="absolute right-2 bottom-10 z-30 w-52 bg-chrome border border-border rounded-lg p-2.5 shadow-lg"
          >
            <div className="text-[11px] font-medium text-zinc-400 mb-2">Albums</div>
            {myAlbums.length === 0 ? (
              <p className="text-[11px] text-zinc-500">Créez un album dans la sidebar.</p>
            ) : (
              <div className="space-y-1 max-h-40 overflow-y-auto">
                {myAlbums.map((alb) => {
                  const checked = item.album_ids.includes(alb.id);
                  return (
                    <button
                      key={alb.id}
                      type="button"
                      onClick={() => toggleAlbum(alb.id)}
                      className="w-full flex items-center justify-between px-2 py-1 rounded text-xs text-zinc-200 hover:bg-surface-hover"
                    >
                      <span className="truncate">{alb.name}</span>
                      {checked && <Check className="w-3.5 h-3.5 text-accent shrink-0" />}
                    </button>
                  );
                })}
              </div>
            )}
          </div>
        )}
      </div>
    </article>
  );
}
