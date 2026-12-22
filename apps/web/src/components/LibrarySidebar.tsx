import React, { useState } from 'react';
import {
  Camera,
  Film,
  Folder,
  Gamepad2,
  Hash,
  HardDrive,
  Plus,
  Star,
  Trash2,
  Pencil,
  Check,
  X,
} from 'lucide-react';
import { formatBytes } from '../lib/format';
import type { Album, DriveQuota, LibraryCounts } from '../types/api';

export type SidebarView =
  | { kind: 'clips' }
  | { kind: 'screenshots' }
  | { kind: 'favorites' }
  | { kind: 'games' }
  | { kind: 'keywords' }
  | { kind: 'album'; albumId: string };

interface LibrarySidebarProps {
  title: string;
  isReadOnly: boolean;
  counts: LibraryCounts;
  albums: Album[];
  activeView: SidebarView;
  driveQuota: DriveQuota;
  onSelectView: (view: SidebarView) => void;
  onCreateAlbum: (name: string) => Promise<void>;
  onRenameAlbum: (id: string, name: string) => Promise<void>;
  onDeleteAlbum: (id: string) => Promise<void>;
}

export function LibrarySidebar({
  title,
  isReadOnly,
  counts,
  albums,
  activeView,
  driveQuota,
  onSelectView,
  onCreateAlbum,
  onRenameAlbum,
  onDeleteAlbum,
}: LibrarySidebarProps) {
  const [creatingAlbum, setCreatingAlbum] = useState(false);
  const [newAlbumName, setNewAlbumName] = useState('');
  const [editingAlbumId, setEditingAlbumId] = useState<string | null>(null);
  const [editingAlbumName, setEditingAlbumName] = useState('');

  const submitCreateAlbum = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = newAlbumName.trim();
    if (!trimmed) return;
    await onCreateAlbum(trimmed);
    setNewAlbumName('');
    setCreatingAlbum(false);
  };

  const submitRenameAlbum = async (id: string) => {
    const trimmed = editingAlbumName.trim();
    if (trimmed) {
      await onRenameAlbum(id, trimmed);
    }
    setEditingAlbumId(null);
  };

  const itemCls = (active: boolean) =>
    `w-full flex items-center justify-between gap-2 px-2.5 py-1.5 rounded-md text-xs transition-colors ${
      active
        ? 'bg-accent-subtle text-zinc-100 font-medium'
        : 'text-zinc-400 hover:text-zinc-100 hover:bg-surface-hover'
    }`;

  const usedPct =
    driveQuota.limit_bytes > 0
      ? Math.min(100, (driveQuota.used_bytes / driveQuota.limit_bytes) * 100)
      : 0;

  return (
    <aside className="w-[224px] h-full bg-chrome border-r border-border flex flex-col justify-between shrink-0 overflow-hidden">
      <div className="p-3 overflow-y-auto space-y-5">
        <div>
          <div className="px-2.5 mb-2 flex items-center justify-between">
            <span className="text-[11px] font-semibold uppercase tracking-wider text-zinc-500">
              {title}
            </span>
            {isReadOnly && (
              <span className="text-[10px] px-1.5 py-0.5 rounded bg-surface border border-border text-zinc-400">
                Lecture
              </span>
            )}
          </div>
          <nav className="space-y-0.5">
            <button
              type="button"
              onClick={() => onSelectView({ kind: 'clips' })}
              className={itemCls(activeView.kind === 'clips')}
            >
              <span className="flex items-center gap-2">
                <Film className="w-3.5 h-3.5" />
                Clips
              </span>
              <span className="text-[11px] text-zinc-500 tabular-nums">{counts.clips}</span>
            </button>

            <button
              type="button"
              onClick={() => onSelectView({ kind: 'screenshots' })}
              className={itemCls(activeView.kind === 'screenshots')}
            >
              <span className="flex items-center gap-2">
                <Camera className="w-3.5 h-3.5" />
                Captures d&apos;écran
              </span>
              <span className="text-[11px] text-zinc-500 tabular-nums">
                {counts.screenshots}
              </span>
            </button>
          </nav>
        </div>

        <div>
          <div className="px-2.5 mb-2 text-[11px] font-semibold uppercase tracking-wider text-zinc-500">
            COLLECTIONS
          </div>
          <nav className="space-y-0.5">
            <button
              type="button"
              onClick={() => onSelectView({ kind: 'favorites' })}
              className={itemCls(activeView.kind === 'favorites')}
            >
              <span className="flex items-center gap-2">
                <Star className="w-3.5 h-3.5" />
                Favoris
              </span>
              <span className="text-[11px] text-zinc-500 tabular-nums">
                {counts.favorites}
              </span>
            </button>

            <button
              type="button"
              onClick={() => onSelectView({ kind: 'games' })}
              className={itemCls(activeView.kind === 'games')}
            >
              <span className="flex items-center gap-2">
                <Gamepad2 className="w-3.5 h-3.5" />
                Jeux
              </span>
            </button>

            {!isReadOnly && (
              <button
                type="button"
                onClick={() => onSelectView({ kind: 'keywords' })}
                className={itemCls(activeView.kind === 'keywords')}
              >
                <span className="flex items-center gap-2">
                  <Hash className="w-3.5 h-3.5" />
                  Mots-clés
                </span>
              </button>
            )}
          </nav>
        </div>

        <div>
          <div className="px-2.5 mb-2 flex items-center justify-between">
            <span className="text-[11px] font-semibold uppercase tracking-wider text-zinc-500">
              ALBUMS
            </span>
            {!isReadOnly && (
              <button
                type="button"
                onClick={() => setCreatingAlbum((v) => !v)}
                className="p-0.5 rounded text-zinc-400 hover:text-zinc-100 hover:bg-surface-hover"
                title="Nouvel album"
              >
                <Plus className="w-3.5 h-3.5" />
              </button>
            )}
          </div>

          {creatingAlbum && !isReadOnly && (
            <form onSubmit={submitCreateAlbum} className="mb-2 px-1 flex items-center gap-1">
              <input
                type="text"
                value={newAlbumName}
                onChange={(e) => setNewAlbumName(e.target.value)}
                placeholder="Nom de l'album..."
                autoFocus
                className="flex-1 min-w-0 bg-canvas border border-border rounded-md px-2 py-1 text-xs text-zinc-100 focus:outline-none focus:border-zinc-500"
              />
              <button
                type="submit"
                className="p-1 rounded bg-accent text-white hover:bg-accent-hover"
                title="Créer"
              >
                <Check className="w-3 h-3" />
              </button>
            </form>
          )}

          <div className="space-y-0.5">
            {albums.length === 0 && (
              <p className="px-2.5 text-[11px] text-zinc-500">Aucun album</p>
            )}
            {albums.map((alb) => {
              const active = activeView.kind === 'album' && activeView.albumId === alb.id;
              if (editingAlbumId === alb.id) {
                return (
                  <div key={alb.id} className="px-1 flex items-center gap-1">
                    <input
                      type="text"
                      value={editingAlbumName}
                      onChange={(e) => setEditingAlbumName(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === 'Enter') submitRenameAlbum(alb.id);
                        if (e.key === 'Escape') setEditingAlbumId(null);
                      }}
                      autoFocus
                      className="flex-1 min-w-0 bg-canvas border border-border rounded-md px-2 py-1 text-xs text-zinc-100"
                    />
                    <button
                      type="button"
                      onClick={() => submitRenameAlbum(alb.id)}
                      className="p-1 text-zinc-300 hover:text-white"
                    >
                      <Check className="w-3 h-3" />
                    </button>
                    <button
                      type="button"
                      onClick={() => setEditingAlbumId(null)}
                      className="p-1 text-zinc-500 hover:text-zinc-200"
                    >
                      <X className="w-3 h-3" />
                    </button>
                  </div>
                );
              }
              return (
                <div key={alb.id} className="group flex items-center gap-1">
                  <button
                    type="button"
                    onClick={() => onSelectView({ kind: 'album', albumId: alb.id })}
                    className={`${itemCls(active)} flex-1 min-w-0`}
                  >
                    <span className="flex items-center gap-2 truncate">
                      <Folder className="w-3.5 h-3.5 shrink-0" />
                      <span className="truncate">{alb.name}</span>
                    </span>
                    <span className="text-[11px] text-zinc-500 tabular-nums shrink-0">
                      {alb.item_count}
                    </span>
                  </button>
                  {!isReadOnly && (
                    <div className="hidden group-hover:flex items-center gap-0.5 pr-1">
                      <button
                        type="button"
                        onClick={() => {
                          setEditingAlbumId(alb.id);
                          setEditingAlbumName(alb.name);
                        }}
                        className="p-1 text-zinc-500 hover:text-zinc-200"
                        title="Renommer"
                      >
                        <Pencil className="w-3 h-3" />
                      </button>
                      <button
                        type="button"
                        onClick={() => onDeleteAlbum(alb.id)}
                        className="p-1 text-zinc-500 hover:text-red-400"
                        title="Supprimer"
                      >
                        <Trash2 className="w-3 h-3" />
                      </button>
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        </div>
      </div>

      {/* Bottom Drive Storage Gauge */}
      <div className="p-3 border-t border-border bg-chrome">
        <div className="flex items-center justify-between text-[10px] font-semibold uppercase tracking-wider text-zinc-500 mb-1.5">
          <span className="flex items-center gap-1.5">
            <HardDrive className="w-3 h-3" />
            STOCKAGE DRIVE
          </span>
          <span className="tabular-nums text-zinc-400">{usedPct.toFixed(1)}%</span>
        </div>
        <div className="h-1.5 w-full bg-surface rounded overflow-hidden mb-1.5">
          <div
            className="h-full bg-accent transition-all"
            style={{ width: `${Math.max(usedPct, driveQuota.used_bytes > 0 ? 2 : 0)}%` }}
          />
        </div>
        <div className="text-[11px] text-zinc-400 tabular-nums">
          {formatBytes(driveQuota.used_bytes)} / {formatBytes(driveQuota.limit_bytes)}
        </div>
      </div>
    </aside>
  );
}
