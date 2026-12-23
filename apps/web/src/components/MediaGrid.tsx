import { useMemo, useState } from 'react';
import { CheckSquare, Eye, Gamepad2, Hash, Search, Star, Trash2, X } from 'lucide-react';
import { formatDateSeparatorLabel, getDateGroupKey } from '../lib/format';
import type { Album, KeywordTag, MediaItem } from '../types/api';
import { MediaCard } from './MediaCard';

export interface GridFilters {
  game: string;
  keyword: string;
  albumId: string;
  favoritesOnly: boolean;
  search: string;
  sort: 'newest' | 'oldest' | 'largest';
}

interface MediaGridProps {
  items: MediaItem[];
  loading: boolean;
  isOwner: boolean;
  otherDisplayName: string;
  isDesktop: boolean;
  games: string[];
  keywords: KeywordTag[];
  albums: Album[];
  myAlbums: Album[];
  filters: GridFilters;
  groupBy?: 'date' | 'game';
  selectedIds: Set<string>;
  onChangeFilters: (next: GridFilters) => void;
  onToggleSelect: (id: string) => void;
  onSelectAllVisible: (ids: string[]) => void;
  onClearSelection: () => void;
  onBulkApplyKeyword: (ids: string[], label: string) => Promise<void>;
  onBulkDeleteSelected: (deletable: MediaItem[], protectedFavCount: number) => void;
  onOpenItem: (item: MediaItem, openEditor?: boolean) => void;
  onRename: (id: string, title: string) => Promise<void>;
  onToggleFavorite: (id: string) => Promise<void>;
  onQuickDelete: (item: MediaItem) => void;
  onAssignAlbums: (mediaId: string, albumIds: string[]) => Promise<void>;
  onCopyShareLink: (item: MediaItem) => Promise<void>;
  onCreateKeyword: (label: string) => Promise<void>;
  onRenameKeyword: (id: string, label: string) => Promise<void>;
  onDeleteKeyword: (id: string) => Promise<void>;
}

export function MediaGrid({
  items,
  loading,
  isOwner,
  otherDisplayName,
  isDesktop,
  games,
  keywords,
  albums,
  myAlbums,
  filters,
  groupBy = 'date',
  selectedIds,
  onChangeFilters,
  onToggleSelect,
  onSelectAllVisible,
  onClearSelection,
  onBulkApplyKeyword,
  onBulkDeleteSelected,
  onOpenItem,
  onRename,
  onToggleFavorite,
  onQuickDelete,
  onAssignAlbums,
  onCopyShareLink,
  onCreateKeyword,
  onRenameKeyword,
  onDeleteKeyword,
}: MediaGridProps) {
  const [bulkKwOpen, setBulkKwOpen] = useState(false);
  const [bulkBusy, setBulkBusy] = useState(false);

  const groups = useMemo(() => {
    if (groupBy === 'game') {
      const UNKNOWN_GAME = 'Autre / Non détecté';
      const map = new Map<
        string,
        { label: string; game: string; latestTs: number; isUnknown: boolean; items: MediaItem[] }
      >();
      for (const item of items) {
        const raw = item.game_name?.trim() ?? '';
        const isUnknown = !raw || raw.toLowerCase() === 'jeu inconnu';
        const displayName = isUnknown ? UNKNOWN_GAME : raw;
        const key = isUnknown ? '__unknown__' : displayName.toLowerCase();
        const ts = Date.parse(item.created_at) || 0;
        let grp = map.get(key);
        if (!grp) {
          grp = {
            label: displayName,
            game: '',
            latestTs: ts,
            isUnknown,
            items: [],
          };
          map.set(key, grp);
        } else if (ts > grp.latestTs) {
          grp.latestTs = ts;
        }
        grp.items.push(item);
      }
      return Array.from(map.entries()).sort((a, b) => {
        if (a[1].isUnknown !== b[1].isUnknown) return a[1].isUnknown ? 1 : -1;
        if (b[1].latestTs !== a[1].latestTs) return b[1].latestTs - a[1].latestTs;
        return a[1].label.localeCompare(b[1].label, 'fr');
      });
    }

    const map = new Map<
      string,
      { label: string; game: string; latestTs: number; isUnknown: boolean; items: MediaItem[] }
    >();
    for (const item of items) {
      const key = getDateGroupKey(item.created_at);
      let grp = map.get(key);
      if (!grp) {
        grp = {
          label: formatDateSeparatorLabel(item.created_at),
          game: item.game_name,
          latestTs: 0,
          isUnknown: false,
          items: [],
        };
        map.set(key, grp);
      }
      grp.items.push(item);
    }
    return Array.from(map.entries());
  }, [items, groupBy]);

  const selectedItems = useMemo(
    () => items.filter((it) => selectedIds.has(it.id)),
    [items, selectedIds],
  );
  const deletableSelected = useMemo(
    () => selectedItems.filter((it) => !it.is_favorite),
    [selectedItems],
  );
  const protectedFavCount = selectedItems.length - deletableSelected.length;

  const handleBulkKwClick = async (label: string) => {
    if (selectedItems.length === 0 || bulkBusy) return;
    setBulkBusy(true);
    try {
      await onBulkApplyKeyword(
        selectedItems.map((i) => i.id),
        label,
      );
      setBulkKwOpen(false);
    } finally {
      setBulkBusy(false);
    }
  };

  return (
    <div className="flex-1 flex flex-col min-w-0 overflow-hidden relative">
      {/* Compact Filter Bar */}
      <div className="px-4 py-2.5 bg-canvas border-b border-border flex flex-wrap items-center justify-between gap-2 shrink-0">
        <div className="flex flex-wrap items-center gap-2">
          {!isOwner && (
            <span className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-md bg-surface border border-border text-xs text-zinc-300">
              <Eye className="w-3.5 h-3.5 text-zinc-400" />
              Bibliothèque de {otherDisplayName} • Lecture seule
            </span>
          )}

          <button
            type="button"
            onClick={() =>
              onChangeFilters({ ...filters, favoritesOnly: !filters.favoritesOnly })
            }
            className={`inline-flex items-center gap-1.5 px-2.5 py-1 rounded-md border text-xs transition-colors ${
              filters.favoritesOnly
                ? 'bg-amber-950/40 border-amber-600/70 text-amber-300 font-medium'
                : 'bg-surface border-border text-zinc-300 hover:bg-surface-hover'
            }`}
            title="Afficher uniquement les favoris"
          >
            <Star
              className={`w-3.5 h-3.5 ${filters.favoritesOnly ? 'fill-amber-400 text-amber-400' : ''}`}
            />
            Favoris
          </button>

          <select
            value={filters.game}
            onChange={(e) => onChangeFilters({ ...filters, game: e.target.value })}
            className="bg-surface border border-border rounded-md px-2.5 py-1 text-xs text-zinc-200 focus:outline-none focus:border-zinc-500"
          >
            <option value="">Tous les jeux</option>
            {games.map((g) => (
              <option key={g} value={g}>
                {g}
              </option>
            ))}
          </select>

          <select
            value={filters.keyword}
            onChange={(e) => onChangeFilters({ ...filters, keyword: e.target.value })}
            className="bg-surface border border-border rounded-md px-2.5 py-1 text-xs text-zinc-200 focus:outline-none focus:border-zinc-500"
          >
            <option value="">Mot-clé #</option>
            {keywords.map((kw) => (
              <option key={kw.id} value={kw.label}>
                #{kw.label}
              </option>
            ))}
          </select>

          <select
            value={filters.albumId}
            onChange={(e) => onChangeFilters({ ...filters, albumId: e.target.value })}
            className="bg-surface border border-border rounded-md px-2.5 py-1 text-xs text-zinc-200 focus:outline-none focus:border-zinc-500"
          >
            <option value="">Tous les albums</option>
            {albums.map((a) => (
              <option key={a.id} value={a.id}>
                {a.name}
              </option>
            ))}
          </select>

          <select
            value={filters.sort}
            onChange={(e) =>
              onChangeFilters({
                ...filters,
                sort: e.target.value as GridFilters['sort'],
              })
            }
            className="bg-surface border border-border rounded-md px-2.5 py-1 text-xs text-zinc-200 focus:outline-none focus:border-zinc-500"
          >
            <option value="newest">Plus récents</option>
            <option value="oldest">Plus anciens</option>
            <option value="largest">Plus lourds</option>
          </select>

          <span className="text-xs text-zinc-500 tabular-nums pl-1">
            {items.length} élément{items.length > 1 ? 's' : ''}
          </span>
        </div>

        {/* Right-aligned instant search */}
        <div className="relative w-full sm:w-56">
          <Search className="w-3.5 h-3.5 text-zinc-500 absolute left-2.5 top-1/2 -translate-y-1/2" />
          <input
            type="search"
            value={filters.search}
            onChange={(e) => onChangeFilters({ ...filters, search: e.target.value })}
            placeholder="Rechercher..."
            className="w-full bg-surface border border-border rounded-md pl-8 pr-3 py-1 text-xs text-zinc-100 placeholder:text-zinc-500 focus:outline-none focus:border-zinc-500"
          />
        </div>
      </div>

      {/* Main Chronological Grid with Horizontal Date Separators */}
      <div className="flex-1 overflow-y-auto p-4 pb-24 space-y-6">
        {loading ? (
          <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4 gap-3.5">
            {Array.from({ length: 8 }).map((_, idx) => (
              <div
                key={idx}
                className="bg-surface border border-border rounded-lg overflow-hidden animate-pulse"
              >
                <div className="aspect-video bg-chrome" />
                <div className="p-2.5 space-y-2">
                  <div className="h-3 bg-chrome rounded w-3/4" />
                  <div className="h-2.5 bg-chrome rounded w-1/2" />
                </div>
              </div>
            ))}
          </div>
        ) : items.length === 0 ? (
          <div className="h-64 flex flex-col items-center justify-center text-center border border-dashed border-border rounded-lg bg-surface/40 p-6">
            <p className="text-sm font-medium text-zinc-300">Aucun média trouvé</p>
            <p className="text-xs text-zinc-500 mt-1 max-w-sm">
              {isOwner
                ? 'Appuyez sur F8 (clip 30s), F9 (clip long) ou F7 (capture) en jeu pour synchroniser automatiquement sur Google Drive.'
                : `Aucun élément ne correspond aux filtres dans la bibliothèque de ${otherDisplayName}.`}
            </p>
          </div>
        ) : (
          groups.map(([key, grp], groupIdx) => (
            <section key={key} className="space-y-3">
              {/* Horizontal Section Header (by Game or by Date) */}
              {groupBy === 'game' ? (
                <div className="flex items-center justify-between gap-3 pt-1">
                  <div className="flex items-center gap-2 min-w-0">
                    <Gamepad2 className="w-4 h-4 text-accent shrink-0" />
                    <h2 className="text-sm font-semibold text-zinc-100 truncate">{grp.label}</h2>
                    <span className="px-2 py-0.5 rounded-full bg-surface border border-border text-[11px] text-zinc-400 tabular-nums shrink-0">
                      {grp.items.length} clip{grp.items.length > 1 ? 's' : ''}
                    </span>
                  </div>
                </div>
              ) : (
                <div className="flex items-center gap-3">
                  <div className="flex items-center gap-2 shrink-0">
                    <h2 className="text-xs font-semibold text-zinc-200">{grp.label}</h2>
                    {grp.game && (
                      <span className="text-[11px] text-zinc-500">• {grp.game}</span>
                    )}
                  </div>
                  <div className="h-px flex-1 bg-border" />
                  <span className="text-[11px] text-zinc-500 tabular-nums shrink-0">
                    {grp.items.length}
                  </span>
                </div>
              )}

              <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4 gap-3.5">
                {grp.items.map((item) => (
                  <MediaCard
                    key={item.id}
                    item={item}
                    isOwner={isOwner}
                    isDesktop={isDesktop}
                    keywords={keywords}
                    myAlbums={myAlbums}
                    selected={selectedIds.has(item.id)}
                    selectionMode={selectedIds.size > 0}
                    onToggleSelect={onToggleSelect}
                    onOpen={onOpenItem}
                    onRename={onRename}
                    onToggleFavorite={onToggleFavorite}
                    onQuickDelete={onQuickDelete}
                    onAssignAlbums={onAssignAlbums}
                    onCopyShareLink={onCopyShareLink}
                    onCreateKeyword={onCreateKeyword}
                    onRenameKeyword={onRenameKeyword}
                    onDeleteKeyword={onDeleteKeyword}
                  />
                ))}
              </div>

              {groupBy === 'game' && groupIdx < groups.length - 1 && (
                <hr className="border-0 border-t border-border/90 pt-2" />
              )}
            </section>
          ))
        )}
      </div>

      {/* Floating Multi-Selection Action Bar */}
      {isOwner && selectedItems.length > 0 && (
        <div className="fixed bottom-16 md:bottom-5 left-1/2 -translate-x-1/2 z-40 max-w-[95vw]">
          <div className="relative bg-chrome/95 backdrop-blur-md border border-border rounded-xl px-3.5 py-2 shadow-2xl flex items-center gap-2.5 text-xs">
            <span className="font-semibold text-zinc-100 tabular-nums whitespace-nowrap">
              {selectedItems.length} sélectionné{selectedItems.length > 1 ? 's' : ''}
            </span>

            <div className="h-4 w-px bg-border" />

            <button
              type="button"
              onClick={() => onSelectAllVisible(items.map((i) => i.id))}
              className="inline-flex items-center gap-1 px-2 py-1 rounded-md text-zinc-300 hover:text-white hover:bg-surface-hover whitespace-nowrap"
              title="Sélectionner tous les éléments visibles"
            >
              <CheckSquare className="w-3.5 h-3.5" />
              Tout
            </button>

            <div className="relative">
              <button
                type="button"
                disabled={bulkBusy}
                onClick={() => setBulkKwOpen((v) => !v)}
                className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-md bg-surface hover:bg-surface-hover border border-border text-zinc-200 whitespace-nowrap"
              >
                <Hash className="w-3.5 h-3.5 text-accent" />
                Mots-clés
              </button>

              {bulkKwOpen && (
                <div className="absolute bottom-full left-0 mb-2 w-64 bg-chrome border border-border rounded-lg p-2.5 shadow-xl space-y-2">
                  <div className="text-[11px] font-medium text-zinc-400">
                    Ajouter un mot-clé aux {selectedItems.length} clips
                  </div>
                  {keywords.length === 0 ? (
                    <p className="text-[11px] text-zinc-500">Aucun mot-clé configuré.</p>
                  ) : (
                    <div className="flex flex-wrap gap-1 max-h-40 overflow-y-auto">
                      {keywords.map((kw) => (
                        <button
                          key={kw.id}
                          type="button"
                          disabled={bulkBusy}
                          onClick={() => handleBulkKwClick(kw.label)}
                          className="px-2 py-1 rounded bg-surface hover:bg-accent-subtle border border-border hover:border-accent text-[11px] text-zinc-200"
                        >
                          + {kw.label}
                        </button>
                      ))}
                    </div>
                  )}
                </div>
              )}
            </div>

            <button
              type="button"
              disabled={deletableSelected.length === 0}
              onClick={() => {
                setBulkKwOpen(false);
                onBulkDeleteSelected(deletableSelected, protectedFavCount);
              }}
              title={
                deletableSelected.length === 0
                  ? 'Tous les éléments sélectionnés sont en favori (verrouillés)'
                  : protectedFavCount > 0
                    ? `Supprimer ${deletableSelected.length} élément(s) (${protectedFavCount} favori(s) protégé(s))`
                    : `Supprimer ${deletableSelected.length} élément(s)`
              }
              className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-md bg-red-950/60 hover:bg-red-900/70 disabled:opacity-40 disabled:cursor-not-allowed border border-red-800/70 text-red-200 whitespace-nowrap"
            >
              <Trash2 className="w-3.5 h-3.5" />
              Supprimer ({deletableSelected.length})
              {protectedFavCount > 0 && (
                <span className="text-[10px] text-amber-300">
                  • {protectedFavCount}★ protégé{protectedFavCount > 1 ? 's' : ''}
                </span>
              )}
            </button>

            <button
              type="button"
              onClick={() => {
                setBulkKwOpen(false);
                onClearSelection();
              }}
              className="p-1 rounded-md text-zinc-400 hover:text-white hover:bg-surface-hover"
              title="Annuler la sélection"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
