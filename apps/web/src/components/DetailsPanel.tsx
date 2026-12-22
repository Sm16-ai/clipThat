import React, { useState } from 'react';
import {
  Check,
  Copy,
  Download,
  Gamepad2,
  Hash,
  Link2,
  Link2Off,
  Send,
  Star,
  Trash2,
} from 'lucide-react';
import { resolveMediaUrl } from '../lib/api';
import { formatBytes, formatShortDate, formatTimestamp } from '../lib/format';
import {
  ALLOWED_REACTIONS,
  type Album,
  type Comment,
  type KeywordTag,
  type MediaItem,
  type UserProfile,
} from '../types/api';

interface DetailsPanelProps {
  item: MediaItem;
  comments: Comment[];
  user: UserProfile;
  isOwner: boolean;
  keywords: KeywordTag[];
  myAlbums: Album[];
  onRename: (id: string, title: string) => Promise<void>;
  onToggleFavorite: (id: string) => Promise<void>;
  onAssignAlbums: (mediaId: string, albumIds: string[]) => Promise<void>;
  onToggleReaction: (mediaId: string, emoji: string) => Promise<void>;
  onAddComment: (mediaId: string, body: string) => Promise<void>;
  onDeleteComment: (commentId: string) => Promise<void>;
  onCreateShare: (mediaId: string) => Promise<string | null>;
  onRevokeShare: (mediaId: string) => Promise<void>;
  onDeleteMedia: (mediaId: string) => Promise<void>;
}

export function DetailsPanel({
  item,
  comments,
  user,
  isOwner,
  keywords,
  myAlbums,
  onRename,
  onToggleFavorite,
  onAssignAlbums,
  onToggleReaction,
  onAddComment,
  onDeleteComment,
  onCreateShare,
  onRevokeShare,
  onDeleteMedia,
}: DetailsPanelProps) {
  const [title, setTitle] = useState(item.title);
  const [commentBody, setCommentBody] = useState('');
  const [copiedMsg, setCopiedMsg] = useState(false);
  const [savingTitle, setSavingTitle] = useState(false);

  React.useEffect(() => {
    setTitle(item.title);
  }, [item.id, item.title]);

  const appendKeyword = (label: string) => {
    setTitle((prev) => {
      const trimmed = prev.trim();
      if (!trimmed) return label;
      const parts = trimmed.split(/\s+/);
      if (parts.some((p) => p.toLowerCase() === label.toLowerCase())) return trimmed;
      return `${trimmed} ${label}`;
    });
  };

  const handleSaveTitle = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!isOwner || !title.trim()) return;
    setSavingTitle(true);
    try {
      await onRename(item.id, title.trim());
    } finally {
      setSavingTitle(false);
    }
  };

  const handleToggleAlbum = async (albumId: string) => {
    if (!isOwner) return;
    const exists = item.album_ids.includes(albumId);
    const next = exists
      ? item.album_ids.filter((id) => id !== albumId)
      : [...item.album_ids, albumId];
    await onAssignAlbums(item.id, next);
  };

  const handlePostComment = async (e: React.FormEvent) => {
    e.preventDefault();
    const body = commentBody.trim();
    if (!body) return;
    await onAddComment(item.id, body);
    setCommentBody('');
  };

  const handleShareCopy = async () => {
    const url = await onCreateShare(item.id);
    if (url) {
      await navigator.clipboard.writeText(url).catch(() => {});
      setCopiedMsg(true);
      setTimeout(() => setCopiedMsg(false), 2000);
    }
  };

  return (
    <div className="flex-1 overflow-y-auto p-4 space-y-5 text-xs">
      {/* Title & Cumulative Keyword Builder */}
      <div className="space-y-2">
        <label className="block text-[11px] font-semibold uppercase tracking-wider text-zinc-500">
          Titre
        </label>
        {isOwner ? (
          <form onSubmit={handleSaveTitle} className="space-y-2">
            <div className="flex gap-1.5">
              <input
                type="text"
                value={title}
                onChange={(e) => setTitle(e.target.value)}
                className="flex-1 min-w-0 bg-canvas border border-border rounded-md px-2.5 py-1.5 text-xs text-zinc-100 focus:outline-none focus:border-zinc-500"
              />
              <button
                type="submit"
                disabled={savingTitle || title.trim() === item.title}
                className="px-2.5 py-1.5 rounded-md bg-accent hover:bg-accent-hover disabled:opacity-40 text-white"
                title="Enregistrer le titre"
              >
                <Check className="w-3.5 h-3.5" />
              </button>
            </div>
            {keywords.length > 0 && (
              <div className="flex flex-wrap gap-1">
                {keywords.map((kw) => (
                  <button
                    key={kw.id}
                    type="button"
                    onClick={() => appendKeyword(kw.label)}
                    className="inline-flex items-center gap-0.5 px-2 py-0.5 rounded bg-canvas hover:bg-surface-hover border border-border text-[11px] text-zinc-300"
                  >
                    <Hash className="w-2.5 h-2.5 text-zinc-500" />
                    {kw.label}
                  </button>
                ))}
              </div>
            )}
          </form>
        ) : (
          <p className="text-sm font-medium text-zinc-100">{item.title}</p>
        )}
      </div>

      {/* Metadata & Primary Actions */}
      <div className="bg-canvas border border-border rounded-md p-3 space-y-1.5 text-[11px] text-zinc-400">
        <div className="flex items-center justify-between">
          <span className="inline-flex items-center gap-1.5 text-zinc-300">
            <Gamepad2 className="w-3.5 h-3.5 text-zinc-500" />
            {item.game_name}
          </span>
          <span className="tabular-nums">{formatBytes(item.file_size_bytes)}</span>
        </div>
        <div className="flex items-center justify-between">
          <span>Par {item.owner_display_name}</span>
          <span className="tabular-nums">{formatShortDate(item.created_at)}</span>
        </div>
      </div>

      <div className="flex flex-wrap gap-2">
        <button
          type="button"
          onClick={() => onToggleFavorite(item.id)}
          className={`inline-flex items-center gap-1.5 px-2.5 py-1.5 rounded-md border text-xs ${
            item.is_favorite
              ? 'bg-amber-950/30 border-amber-700/60 text-amber-300'
              : 'bg-canvas border-border text-zinc-300 hover:bg-surface-hover'
          }`}
        >
          <Star className={`w-3.5 h-3.5 ${item.is_favorite ? 'fill-amber-400' : ''}`} />
          Favori
        </button>

        <a
          href={resolveMediaUrl(item.download_url)}
          download
          className="inline-flex items-center gap-1.5 px-2.5 py-1.5 rounded-md bg-canvas hover:bg-surface-hover border border-border text-xs text-zinc-200"
        >
          <Download className="w-3.5 h-3.5" />
          Télécharger
        </a>

        {isOwner && (
          <>
            <button
              type="button"
              onClick={handleShareCopy}
              className="inline-flex items-center gap-1.5 px-2.5 py-1.5 rounded-md bg-canvas hover:bg-surface-hover border border-border text-xs text-zinc-200"
            >
              {copiedMsg ? (
                <>
                  <Copy className="w-3.5 h-3.5 text-emerald-400" />
                  Lien copié
                </>
              ) : (
                <>
                  <Link2 className="w-3.5 h-3.5" />
                  {item.share_token ? 'Copier lien' : 'Partager'}
                </>
              )}
            </button>

            {item.share_token && (
              <button
                type="button"
                onClick={() => onRevokeShare(item.id)}
                className="inline-flex items-center gap-1.5 px-2.5 py-1.5 rounded-md bg-canvas hover:bg-red-950/40 border border-border text-xs text-zinc-400 hover:text-red-300"
                title="Révoquer le lien public"
              >
                <Link2Off className="w-3.5 h-3.5" />
                Révoquer
              </button>
            )}
          </>
        )}
      </div>

      {/* Albums (Owner only) */}
      {isOwner && myAlbums.length > 0 && (
        <div className="space-y-1.5">
          <div className="text-[11px] font-semibold uppercase tracking-wider text-zinc-500">
            Albums
          </div>
          <div className="flex flex-wrap gap-1.5">
            {myAlbums.map((alb) => {
              const active = item.album_ids.includes(alb.id);
              return (
                <button
                  key={alb.id}
                  type="button"
                  onClick={() => handleToggleAlbum(alb.id)}
                  className={`px-2 py-1 rounded-md border text-[11px] transition-colors ${
                    active
                      ? 'bg-accent-subtle border-accent text-zinc-100'
                      : 'bg-canvas border-border text-zinc-400 hover:text-zinc-200'
                  }`}
                >
                  {alb.name}
                </button>
              );
            })}
          </div>
        </div>
      )}

      {/* Quick Reactions Bar (ONLY place emojis are allowed!) */}
      <div className="space-y-1.5">
        <div className="text-[11px] font-semibold uppercase tracking-wider text-zinc-500">
          Réactions
        </div>
        <div className="flex items-center gap-1.5 flex-wrap">
          {ALLOWED_REACTIONS.map((emoji) => {
            const summary = item.reactions.find((r) => r.emoji === emoji);
            const active = summary?.reacted_by_me ?? false;
            const count = summary?.count ?? 0;
            return (
              <button
                key={emoji}
                type="button"
                onClick={() => onToggleReaction(item.id, emoji)}
                className={`inline-flex items-center gap-1 px-2 py-1 rounded-md border text-xs transition-colors ${
                  active
                    ? 'bg-accent-subtle border-accent text-zinc-100'
                    : 'bg-canvas border-border text-zinc-300 hover:bg-surface-hover'
                }`}
              >
                <span>{emoji}</span>
                {count > 0 && <span className="text-[11px] tabular-nums">{count}</span>}
              </button>
            );
          })}
        </div>
      </div>

      {/* Comments Thread */}
      <div className="space-y-2.5">
        <div className="text-[11px] font-semibold uppercase tracking-wider text-zinc-500">
          Commentaires ({comments.length})
        </div>

        <form onSubmit={handlePostComment} className="flex gap-1.5">
          <input
            type="text"
            value={commentBody}
            onChange={(e) => setCommentBody(e.target.value)}
            placeholder="Ajouter un commentaire..."
            maxLength={1000}
            className="flex-1 min-w-0 bg-canvas border border-border rounded-md px-2.5 py-1.5 text-xs text-zinc-100 focus:outline-none focus:border-zinc-500"
          />
          <button
            type="submit"
            disabled={!commentBody.trim()}
            className="px-2.5 py-1.5 rounded-md bg-accent hover:bg-accent-hover disabled:opacity-40 text-white"
            title="Envoyer"
          >
            <Send className="w-3.5 h-3.5" />
          </button>
        </form>

        <div className="space-y-2">
          {comments.length === 0 ? (
            <p className="text-[11px] text-zinc-500">Aucun commentaire pour le moment.</p>
          ) : (
            comments.map((c) => (
              <div
                key={c.id}
                className="bg-canvas border border-border rounded-md p-2.5 space-y-1"
              >
                <div className="flex items-center justify-between gap-2">
                  <div className="flex items-center gap-1.5">
                    <span className="font-medium text-zinc-200">{c.author_display_name}</span>
                    <span className="text-[10px] text-zinc-500 tabular-nums">
                      {formatTimestamp(c.created_at)}
                    </span>
                  </div>
                  {c.author_id === user.id && (
                    <button
                      type="button"
                      onClick={() => onDeleteComment(c.id)}
                      className="text-zinc-500 hover:text-red-400 p-0.5"
                      title="Supprimer mon commentaire"
                    >
                      <Trash2 className="w-3 h-3" />
                    </button>
                  )}
                </div>
                <p className="text-zinc-300 break-words">{c.body}</p>
              </div>
            ))
          )}
        </div>
      </div>

      {/* Delete Media (Owner only) */}
      {isOwner && (
        <div className="pt-3 border-t border-border">
          <button
            type="button"
            onClick={() => {
              if (window.confirm(`Supprimer définitivement « ${item.title} » de Google Drive ?`)) {
                onDeleteMedia(item.id);
              }
            }}
            className="w-full inline-flex items-center justify-center gap-1.5 px-3 py-1.5 rounded-md bg-canvas hover:bg-red-950/50 border border-border hover:border-red-900 text-xs text-zinc-400 hover:text-red-300"
          >
            <Trash2 className="w-3.5 h-3.5" />
            Supprimer définitivement
          </button>
        </div>
      )}
    </div>
  );
}
