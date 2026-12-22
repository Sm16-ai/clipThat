import { useEffect, useState } from 'react';
import {
  Camera,
  Cloud,
  FolderPlus,
  Gamepad2,
  Hash,
  Link2,
  MessageSquare,
  Play,
  SlidersHorizontal,
  Star,
  Check,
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
  onOpen: (item: MediaItem, openEditor?: boolean) => void;
  onRename: (id: string, title: string) => Promise<void>;
  onToggleFavorite: (id: string) => Promise<void>;
  onAssignAlbums: (mediaId: string, albumIds: string[]) => Promise<void>;
  onCopyShareLink: (item: MediaItem) => Promise<void>;
}

export function MediaCard({
  item,
  isOwner,
  isDesktop,
  keywords,
  myAlbums,
  onOpen,
  onRename,
  onToggleFavorite,
  onAssignAlbums,
  onCopyShareLink,
}: MediaCardProps) {
  const [titlePopoverOpen, setTitlePopoverOpen] = useState(false);
  const [albumPopoverOpen, setAlbumPopoverOpen] = useState(false);
  const [thumbFailed, setThumbFailed] = useState(false);

  const thumbSrc = resolveMediaUrl(item.thumbnail_url);
  const totalReactions = item.reactions.reduce((acc, r) => acc + r.count, 0);

  useEffect(() => {
    setThumbFailed(false);
  }, [thumbSrc]);

  const toggleAlbum = async (albumId: string) => {
    const exists = item.album_ids.includes(albumId);
    const next = exists
      ? item.album_ids.filter((id) => id !== albumId)
      : [...item.album_ids, albumId];
    await onAssignAlbums(item.id, next);
  };

  return (
    <article className="relative bg-surface hover:bg-surface-hover border border-border rounded-lg transition-colors flex flex-col">
      {/* 16:9 Thumbnail */}
      <button
        type="button"
        onClick={() => onOpen(item, false)}
        className="relative aspect-video w-full bg-canvas rounded-t-lg overflow-hidden group text-left block"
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

        {/* Duration badge (clips) or screenshot badge */}
        {item.media_type === 'clip' ? (
          <span className="absolute bottom-2 right-2 px-1.5 py-0.5 rounded bg-black/85 text-[11px] font-medium text-zinc-100 tabular-nums">
            {formatDurationMs(item.duration_ms)}
          </span>
        ) : (
          <span className="absolute bottom-2 right-2 px-1.5 py-0.5 rounded bg-black/85 text-[10px] font-medium text-zinc-200 uppercase">
            Capture
          </span>
        )}
      </button>

      {/* Card Body */}
      <div className="p-2.5 flex-1 flex flex-col justify-between gap-2 relative">
        <div>
          <div className="flex items-start justify-between gap-1.5">
            <button
              type="button"
              onClick={() => {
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
          <div className="flex items-center gap-2 text-[11px] text-zinc-400 tabular-nums">
            {totalReactions > 0 && (
              <span className="inline-flex items-center gap-1 text-zinc-300">
                <span>{item.reactions[0]?.emoji}</span>
                <span>{totalReactions}</span>
              </span>
            )}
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
              onClick={() => onToggleFavorite(item.id)}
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
                  onClick={() => {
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
                  onClick={() => onCopyShareLink(item)}
                  className={`p-1 rounded hover:bg-chrome ${
                    item.share_token ? 'text-accent' : 'text-zinc-500 hover:text-zinc-200'
                  }`}
                  title="Copier le lien de partage"
                >
                  <Link2 className="w-3.5 h-3.5" />
                </button>

                {isDesktop && item.media_type === 'clip' && (
                  <button
                    type="button"
                    onClick={() => onOpen(item, true)}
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
            keywords={keywords}
            onSave={(newTitle) => onRename(item.id, newTitle)}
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
