import { useMemo } from 'react';
import { Eye, Search } from 'lucide-react';
import { formatDateSeparatorLabel, getDateGroupKey } from '../lib/format';
import type { Album, KeywordTag, MediaItem } from '../types/api';
import { MediaCard } from './MediaCard';

export interface GridFilters {
  game: string;
  keyword: string;
  albumId: string;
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
  onChangeFilters: (next: GridFilters) => void;
  onOpenItem: (item: MediaItem, openEditor?: boolean) => void;
  onRename: (id: string, title: string) => Promise<void>;
  onToggleFavorite: (id: string) => Promise<void>;
  onAssignAlbums: (mediaId: string, albumIds: string[]) => Promise<void>;
  onCopyShareLink: (item: MediaItem) => Promise<void>;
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
  onChangeFilters,
  onOpenItem,
  onRename,
  onToggleFavorite,
  onAssignAlbums,
  onCopyShareLink,
}: MediaGridProps) {
  const groups = useMemo(() => {
    const map = new Map<string, { label: string; game: string; items: MediaItem[] }>();
    for (const item of items) {
      const key = getDateGroupKey(item.created_at);
      let grp = map.get(key);
      if (!grp) {
        grp = {
          label: formatDateSeparatorLabel(item.created_at),
          game: item.game_name,
          items: [],
        };
        map.set(key, grp);
      }
      grp.items.push(item);
    }
    return Array.from(map.entries());
  }, [items]);

  return (
    <div className="flex-1 flex flex-col min-w-0 overflow-hidden">
      {/* Compact Filter Bar */}
      <div className="px-4 py-2.5 bg-canvas border-b border-border flex flex-wrap items-center justify-between gap-2 shrink-0">
        <div className="flex flex-wrap items-center gap-2">
          {!isOwner && (
            <span className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-md bg-surface border border-border text-xs text-zinc-300">
              <Eye className="w-3.5 h-3.5 text-zinc-400" />
              Bibliothèque de {otherDisplayName} • Lecture seule
            </span>
          )}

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
      <div className="flex-1 overflow-y-auto p-4 pb-20 md:pb-6 space-y-6">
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
          groups.map(([key, grp]) => (
            <section key={key} className="space-y-3">
              {/* Horizontal Date Divider Line */}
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

              <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4 gap-3.5">
                {grp.items.map((item) => (
                  <MediaCard
                    key={item.id}
                    item={item}
                    isOwner={isOwner}
                    isDesktop={isDesktop}
                    keywords={keywords}
                    myAlbums={myAlbums}
                    onOpen={onOpenItem}
                    onRename={onRename}
                    onToggleFavorite={onToggleFavorite}
                    onAssignAlbums={onAssignAlbums}
                    onCopyShareLink={onCopyShareLink}
                  />
                ))}
              </div>
            </section>
          ))
        )}
      </div>
    </div>
  );
}
