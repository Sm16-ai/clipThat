import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Camera, Download, Film, RefreshCw, RotateCcw, Settings, Users, X } from 'lucide-react';
import type { Update } from '@tauri-apps/plugin-updater';
import {
  api,
  DEFAULT_SERVER_URL,
  formatError,
  isLocalServerUrl,
  normalizeReleaseServerUrl,
  setDesktopConnection,
} from './lib/api';
import { appendKeywordToTitle } from './lib/keywords';
import { getStoredTimeZone, setStoredTimeZone } from './lib/format';
import { desktop, isTauri } from './lib/platform';
import type {
  AppBootstrapResponse,
  CaptureStatus,
  LocalConfig,
  MediaItem,
  UploadQueueStatus,
} from './types/api';
import { IconRail, type MainSection } from './components/IconRail';
import { KeywordsManager } from './components/KeywordsManager';
import { LibrarySidebar, type SidebarView } from './components/LibrarySidebar';
import { LoginScreen } from './components/LoginScreen';
import { MediaGrid, type GridFilters } from './components/MediaGrid';
import { MediaModal } from './components/MediaModal';
import { SettingsPage, type UpdateCheckState } from './components/SettingsPage';
import { TopBar } from './components/TopBar';
import { UploadProgressBar } from './components/UploadProgressBar';

interface NavSnapshot {
  section: MainSection;
  view: SidebarView;
}

const DEFAULT_FILTERS: GridFilters = {
  game: '',
  keyword: '',
  albumId: '',
  favoritesOnly: false,
  search: '',
  sort: 'newest',
};

interface PendingDeleteBatch {
  batchId: string;
  mediaIds: string[];
  label: string;
  timerId: number;
}

export default function App() {
  const isDesktop = isTauri();
  const [initializing, setInitializing] = useState(true);
  const [bootstrap, setBootstrap] = useState<AppBootstrapResponse | null>(null);
  const [localConfig, setLocalConfig] = useState<LocalConfig | null>(null);
  const [captureStatus, setCaptureStatus] = useState<CaptureStatus | null>(null);
  const [uploadQueueStatus, setUploadQueueStatus] = useState<UploadQueueStatus | null>(null);
  const [appVersion, setAppVersion] = useState('');
  const [timezone, setTimezone] = useState<string>(() => getStoredTimeZone());

  // Navigation & history
  const [history, setHistory] = useState<NavSnapshot[]>([
    { section: 'my-library', view: { kind: 'clips' } },
  ]);
  const [historyIdx, setHistoryIdx] = useState(0);
  const currentNav = history[historyIdx];

  const [filters, setFilters] = useState<GridFilters>(DEFAULT_FILTERS);
  const [items, setItems] = useState<MediaItem[]>([]);
  const [loadingItems, setLoadingItems] = useState(false);
  const [mobileMenuOpen, setMobileMenuOpen] = useState(false);
  const [toast, setToast] = useState<string | null>(null);
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  const [pendingDeletes, setPendingDeletes] = useState<PendingDeleteBatch[]>([]);
  const pendingDeletesRef = useRef<PendingDeleteBatch[]>([]);
  const [openModal, setOpenModal] = useState<{
    mediaId: string;
    initialTab: 'details' | 'editor';
  } | null>(null);

  // Silent + on-demand Tauri updater state
  const [availableUpdate, setAvailableUpdate] = useState<Update | null>(null);
  const [updateDismissed, setUpdateDismissed] = useState(false);
  const [updatingApp, setUpdatingApp] = useState(false);
  const [updatePercent, setUpdatePercent] = useState<number | null>(null);
  const [updateError, setUpdateError] = useState<string | null>(null);
  const [updateCheckState, setUpdateCheckState] = useState<UpdateCheckState>({ status: 'idle' });

  const showNotice = useCallback((msg: string) => {
    setToast(msg);
    setTimeout(() => setToast((cur) => (cur === msg ? null : cur)), 3200);
  }, []);

  const navigate = useCallback(
    (section: MainSection, view: SidebarView) => {
      setHistory((prev) => {
        const sliced = prev.slice(0, historyIdx + 1);
        return [...sliced, { section, view }];
      });
      setHistoryIdx((idx) => idx + 1);
      setMobileMenuOpen(false);
    },
    [historyIdx],
  );

  const loadBootstrap = useCallback(async () => {
    const data = await api.bootstrap();
    setBootstrap(data);
    document.documentElement.setAttribute('data-theme', data.user.accent_theme);
    document.title = data.user.app_title;
    if (isDesktop) {
      await desktop.setProfileBranding(data.user.app_title);
    }
    return data;
  }, [isDesktop]);

  // Initial session & Desktop config restore (plus release localhost -> https://sm16.fun migration)
  useEffect(() => {
    let active = true;
    (async () => {
      try {
        if (!import.meta.env.DEV) {
          try {
            for (let i = 0; i < window.localStorage.length; i += 1) {
              const key = window.localStorage.key(i);
              if (!key) continue;
              if (key.toLowerCase().includes('server') || key.toLowerCase().includes('clipthat')) {
                const val = window.localStorage.getItem(key);
                if (val && isLocalServerUrl(val)) {
                  window.localStorage.setItem(key, DEFAULT_SERVER_URL);
                }
              }
            }
          } catch {
            // ignore storage errors
          }
        }

        if (isDesktop) {
          const [rawCfg, token] = await Promise.all([
            desktop.getLocalConfig(),
            desktop.getSessionToken(),
          ]);
          let cfg = rawCfg;
          if (cfg && !import.meta.env.DEV && isLocalServerUrl(cfg.server_url)) {
            cfg = { ...cfg, server_url: DEFAULT_SERVER_URL };
            desktop.saveLocalConfig(cfg).catch(() => {});
          }
          if (active && cfg) {
            setLocalConfig(cfg);
            if (cfg.system?.timezone) {
              setStoredTimeZone(cfg.system.timezone);
              setTimezone(cfg.system.timezone);
            }
          }
          setDesktopConnection(normalizeReleaseServerUrl(cfg?.server_url), token);
          if (!token) {
            setInitializing(false);
            return;
          }
        }
        await loadBootstrap();
      } catch {
        if (active) setBootstrap(null);
      } finally {
        if (active) setInitializing(false);
      }
    })();
    return () => {
      active = false;
    };
  }, [isDesktop, loadBootstrap]);

  // Load current Desktop app version + silent background update check on launch
  useEffect(() => {
    if (!isDesktop) return;
    let active = true;
    desktop.getAppVersion().then((v) => {
      if (active && v) setAppVersion(v);
    });
    if (!import.meta.env.DEV) {
      desktop
        .checkForUpdate()
        .then((upd) => {
          if (active && upd) {
            setAvailableUpdate(upd);
            setUpdateCheckState({ status: 'available' });
          }
        })
        .catch(() => {});
    }
    return () => {
      active = false;
    };
  }, [isDesktop]);

  const handleManualCheckForUpdate = useCallback(async () => {
    if (!isDesktop) return;
    setUpdateCheckState({ status: 'checking' });
    setUpdateError(null);
    try {
      const upd = await desktop.checkForUpdateManual();
      if (upd) {
        setAvailableUpdate(upd);
        setUpdateDismissed(false);
        setUpdateCheckState({ status: 'available' });
        showNotice(`Nouvelle version v${upd.version} disponible !`);
      } else {
        const ver = appVersion || (await desktop.getAppVersion());
        const msg = ver ? `ClipThat est à jour (v${ver})` : 'ClipThat est à jour';
        setUpdateCheckState({ status: 'up-to-date', message: msg });
        showNotice(msg);
      }
    } catch (err) {
      const msg = formatError(err, 'Impossible de vérifier les mises à jour');
      setUpdateCheckState({ status: 'error', message: msg });
      showNotice(msg);
    }
  }, [isDesktop, appVersion, showNotice]);

  // Listen to System Tray "Rechercher des mises à jour" (both live event & recreated-window flag)
  useEffect(() => {
    if (!isDesktop) return;
    let unlisten: (() => void) | null = null;
    desktop.onTrayCheckUpdate(() => {
      handleManualCheckForUpdate();
    }).then((fn) => {
      unlisten = fn;
    });
    desktop.consumePendingUpdateCheck().then((pending) => {
      if (pending) {
        handleManualCheckForUpdate();
      }
    }).catch(() => {});
    return () => {
      if (unlisten) unlisten();
    };
  }, [isDesktop, handleManualCheckForUpdate]);

  const handleInstallUpdate = async () => {
    if (!availableUpdate || updatingApp) return;
    setUpdatingApp(true);
    setUpdateError(null);
    setUpdatePercent(0);
    let downloaded = 0;
    let total = 0;
    try {
      await desktop.prepareAppRestart();
      await availableUpdate.downloadAndInstall((event) => {
        if (event.event === 'Started') {
          total = event.data.contentLength ?? 0;
        } else if (event.event === 'Progress') {
          downloaded += event.data.chunkLength;
          if (total > 0) {
            setUpdatePercent(Math.min(100, Math.round((downloaded / total) * 100)));
          }
        } else if (event.event === 'Finished') {
          setUpdatePercent(100);
        }
      });
      await desktop.relaunchApp();
    } catch (err) {
      await desktop.cancelAppRestart().catch(() => {});
      setUpdateError(formatError(err, 'Échec de la mise à jour'));
      setUpdatingApp(false);
    }
  };

  // Poll Desktop capture & upload queue status every 2s + subscribe to live upload-progress events
  useEffect(() => {
    if (!isDesktop || !bootstrap) return;
    let unlistenUpload: (() => void) | null = null;
    desktop.onUploadProgress((st) => setUploadQueueStatus(st)).then((fn) => {
      unlistenUpload = fn;
    });
    const tick = () => {
      desktop.getCaptureStatus().then(setCaptureStatus).catch(() => {});
      desktop.getUploadQueueStatus().then(setUploadQueueStatus).catch(() => {});
    };
    tick();
    const id = window.setInterval(tick, 2000);
    return () => {
      window.clearInterval(id);
      if (unlistenUpload) unlistenUpload();
    };
  }, [isDesktop, bootstrap]);

  const handleForceUploadNow = useCallback(async () => {
    await desktop.forceUploadQueueNow();
    desktop.getUploadQueueStatus().then(setUploadQueueStatus).catch(() => {});
    showNotice('Envoi immédiat de la file d’attente lancé.');
  }, [showNotice]);

  // Fetch media list whenever section/view/filters change
  const refreshMedia = useCallback(async () => {
    if (!bootstrap || currentNav.section === 'settings') return;
    if (currentNav.view.kind === 'keywords') return;

    setLoadingItems(true);
    try {
      const owner = currentNav.section === 'other-library' ? 'other' : 'me';
      const mediaType =
        currentNav.view.kind === 'clips'
          ? 'clip'
          : currentNav.view.kind === 'screenshots'
            ? 'screenshot'
            : undefined;
      const favoritesOnly = currentNav.view.kind === 'favorites' || filters.favoritesOnly;
      const albumId =
        currentNav.view.kind === 'album'
          ? currentNav.view.albumId
          : filters.albumId || undefined;

      const res = await api.listMedia({
        owner,
        media_type: mediaType,
        game: filters.game || undefined,
        keyword: filters.keyword || undefined,
        album_id: albumId,
        favorites_only: favoritesOnly || undefined,
        search: filters.search || undefined,
        sort: filters.sort,
      });
      setItems(res.items);
    } finally {
      setLoadingItems(false);
    }
  }, [bootstrap, currentNav, filters]);

  useEffect(() => {
    refreshMedia();
  }, [refreshMedia]);

  // Clear multi-selection when switching library section or sidebar view
  useEffect(() => {
    setSelectedIds(new Set());
  }, [currentNav.section, currentNav.view]);

  // Flush any pending 5s undo-deletes if user closes/leaves the page before timer fires
  useEffect(() => {
    const flushPendingOnUnload = () => {
      for (const batch of pendingDeletesRef.current) {
        window.clearTimeout(batch.timerId);
        for (const id of batch.mediaIds) {
          api.deleteMediaKeepalive(id);
        }
      }
      pendingDeletesRef.current = [];
    };
    window.addEventListener('beforeunload', flushPendingOnUnload);
    return () => {
      window.removeEventListener('beforeunload', flushPendingOnUnload);
    };
  }, []);

  const pendingDeleteIdSet = useMemo(() => {
    const s = new Set<string>();
    for (const batch of pendingDeletes) {
      for (const id of batch.mediaIds) s.add(id);
    }
    return s;
  }, [pendingDeletes]);

  const visibleItems = useMemo(
    () => items.filter((it) => !pendingDeleteIdSet.has(it.id)),
    [items, pendingDeleteIdSet],
  );

  const handleLogin = async (username: string, password: string, serverUrl: string) => {
    const cleanUrl = serverUrl.trim();
    if (isDesktop && cleanUrl) {
      setDesktopConnection(cleanUrl, null);
      if (localConfig && localConfig.server_url !== cleanUrl) {
        const updated = { ...localConfig, server_url: cleanUrl };
        try {
          await desktop.saveLocalConfig(updated);
          setLocalConfig(updated);
        } catch {
          // Do not block login attempt if persisting local config fails
        }
      }
    }
    try {
      await api.login(username, password);
      await loadBootstrap();
    } catch (err) {
      if (isDesktop) {
        setDesktopConnection(cleanUrl || localConfig?.server_url || DEFAULT_SERVER_URL, null);
      }
      throw err;
    }
  };

  const handleLogout = async () => {
    await api.logout();
    setBootstrap(null);
    setItems([]);
  };

  const handleRename = async (id: string, title: string) => {
    const updated = await api.updateMedia(id, { title });
    setItems((prev) => prev.map((it) => (it.id === id ? updated : it)));
    showNotice('Titre enregistré.');
  };

  const handleToggleFavorite = async (id: string) => {
    const isFav = await api.toggleFavorite(id);
    setItems((prev) => prev.map((it) => (it.id === id ? { ...it, is_favorite: isFav } : it)));
    await loadBootstrap();
  };

  const handleAssignAlbums = async (mediaId: string, albumIds: string[]) => {
    await api.assignAlbums(mediaId, albumIds);
    setItems((prev) => prev.map((it) => (it.id === mediaId ? { ...it, album_ids: albumIds } : it)));
    await loadBootstrap();
  };

  const handleCopyShareLink = async (item: MediaItem) => {
    const link = await api.createShareLink(item.id);
    if (link) {
      await navigator.clipboard.writeText(link.public_url).catch(() => {});
      setItems((prev) =>
        prev.map((it) => (it.id === item.id ? { ...it, share_token: link.token } : it)),
      );
      showNotice(`Lien copié : ${link.public_url}`);
    }
  };

  const scheduleUndoableDelete = useCallback(
    (targets: MediaItem[], protectedFavCount = 0) => {
      const deletable = targets.filter((t) => !t.is_favorite);
      if (deletable.length === 0) {
        showNotice('Clip favori verrouillé : retirez des favoris pour supprimer.');
        return;
      }

      const mediaIds = deletable.map((d) => d.id);
      const batchId = `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
      const baseLabel =
        mediaIds.length === 1 ? 'Clip supprimé' : `${mediaIds.length} clips supprimés`;
      const label =
        protectedFavCount > 0
          ? `${baseLabel} (${protectedFavCount} favori${protectedFavCount > 1 ? 's' : ''} protégé${protectedFavCount > 1 ? 's' : ''})`
          : baseLabel;

      setOpenModal((cur) => (cur && mediaIds.includes(cur.mediaId) ? null : cur));
      setSelectedIds((prev) => {
        const next = new Set(prev);
        for (const id of mediaIds) next.delete(id);
        return next;
      });

      const timerId = window.setTimeout(async () => {
        pendingDeletesRef.current = pendingDeletesRef.current.filter((b) => b.batchId !== batchId);
        setPendingDeletes((prev) => prev.filter((b) => b.batchId !== batchId));

        const results = await Promise.allSettled(mediaIds.map((id) => api.deleteMedia(id)));
        const succeededIds = new Set<string>();
        results.forEach((res, idx) => {
          if (res.status === 'fulfilled') succeededIds.add(mediaIds[idx]);
        });
        if (succeededIds.size > 0) {
          setItems((prev) => prev.filter((it) => !succeededIds.has(it.id)));
          loadBootstrap().catch(() => {});
        }
        if (succeededIds.size < mediaIds.length) {
          showNotice('Certains éléments n’ont pas pu être supprimés.');
        }
      }, 5000);

      const batch: PendingDeleteBatch = { batchId, mediaIds, label, timerId };
      pendingDeletesRef.current = [...pendingDeletesRef.current, batch];
      setPendingDeletes((prev) => [...prev, batch]);
    },
    [loadBootstrap, showNotice],
  );

  const handleUndoDelete = (batchId: string) => {
    const found = pendingDeletesRef.current.find((b) => b.batchId === batchId);
    if (!found) return;
    window.clearTimeout(found.timerId);
    pendingDeletesRef.current = pendingDeletesRef.current.filter((b) => b.batchId !== batchId);
    setPendingDeletes((prev) => prev.filter((b) => b.batchId !== batchId));
    showNotice('Suppression annulée.');
  };

  const handleToggleSelect = (id: string) => {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const handleBulkApplyKeyword = async (ids: string[], label: string) => {
    const targets = items.filter((it) => ids.includes(it.id));
    let updatedCount = 0;
    const updatedMap = new Map<string, MediaItem>();
    await Promise.all(
      targets.map(async (it) => {
        const nextTitle = appendKeywordToTitle(it.title, label, it.game_name);
        if (nextTitle === it.title) return;
        const updated = await api.updateMedia(it.id, { title: nextTitle });
        updatedMap.set(it.id, updated);
        updatedCount += 1;
      }),
    );
    if (updatedMap.size > 0) {
      setItems((prev) => prev.map((it) => updatedMap.get(it.id) ?? it));
    }
    showNotice(
      updatedCount > 0
        ? `Mot-clé « ${label} » appliqué à ${updatedCount} élément${updatedCount > 1 ? 's' : ''}.`
        : `Mot-clé « ${label} » déjà présent sur la sélection.`,
    );
  };

  const handleCreateAlbum = async (name: string) => {
    await api.createAlbum(name);
    await loadBootstrap();
  };

  const handleRenameAlbum = async (id: string, name: string) => {
    await api.renameAlbum(id, name);
    await loadBootstrap();
  };

  const handleDeleteAlbum = async (id: string) => {
    await api.deleteAlbum(id);
    if (currentNav.view.kind === 'album' && currentNav.view.albumId === id) {
      navigate(currentNav.section, { kind: 'clips' });
    }
    await loadBootstrap();
  };

  const handleCreateKeyword = async (label: string) => {
    await api.createKeyword(label);
    await loadBootstrap();
  };

  const handleRenameKeyword = async (id: string, label: string) => {
    await api.renameKeyword(id, label);
    await loadBootstrap();
  };

  const handleDeleteKeyword = async (id: string) => {
    await api.deleteKeyword(id);
    await loadBootstrap();
  };

  const handleChangeTimezone = useCallback(
    (nextTz: string) => {
      setStoredTimeZone(nextTz);
      setTimezone(nextTz);
      if (isDesktop && localConfig) {
        const updated: LocalConfig = {
          ...localConfig,
          system: { ...localConfig.system, timezone: nextTz },
        };
        setLocalConfig(updated);
        desktop.saveLocalConfig(updated).catch(() => {});
      }
    },
    [isDesktop, localConfig],
  );

  const handleSaveLocalConfig = async (cfg: LocalConfig) => {
    await desktop.saveLocalConfig(cfg);
    setLocalConfig(cfg);
    if (cfg.system?.timezone) {
      setStoredTimeZone(cfg.system.timezone);
      setTimezone(cfg.system.timezone);
    }
    desktop.getUploadQueueStatus().then(setUploadQueueStatus).catch(() => {});
  };

  const updateBanner =
    availableUpdate && !updateDismissed ? (
      <div className="bg-surface border-b border-accent/50 px-3 py-1.5 flex items-center justify-between gap-3 text-xs shrink-0">
        <div className="flex items-center gap-2 min-w-0">
          <Download className="w-3.5 h-3.5 text-accent shrink-0" />
          <span className="text-zinc-200 truncate">
            Nouvelle version <strong className="font-semibold">v{availableUpdate.version}</strong>{' '}
            disponible
          </span>
          {updateError && <span className="text-red-400 text-[11px] truncate">• {updateError}</span>}
        </div>
        <div className="flex items-center gap-2 shrink-0">
          <button
            type="button"
            disabled={updatingApp}
            onClick={handleInstallUpdate}
            className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded bg-accent hover:bg-accent-hover disabled:opacity-60 text-[11px] font-semibold text-white transition-colors"
          >
            <RefreshCw className={`w-3 h-3 ${updatingApp ? 'animate-spin' : ''}`} />
            {updatingApp
              ? updatePercent !== null && updatePercent < 100
                ? `Téléchargement ${updatePercent}%...`
                : 'Installation...'
              : 'Mettre à jour et relancer'}
          </button>
          {!updatingApp && (
            <button
              type="button"
              onClick={() => setUpdateDismissed(true)}
              className="p-1 rounded text-zinc-400 hover:text-zinc-100 hover:bg-surface-hover"
              title="Masquer"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          )}
        </div>
      </div>
    ) : null;

  if (initializing) {
    return (
      <div className="min-h-screen bg-canvas flex items-center justify-center text-xs text-zinc-400">
        Chargement...
      </div>
    );
  }

  if (!bootstrap) {
    return (
      <div className="min-h-screen bg-canvas flex flex-col">
        {updateBanner}
        <div className="flex-1 flex flex-col">
          <LoginScreen
            initialServerUrl={normalizeReleaseServerUrl(localConfig?.server_url)}
            onLogin={handleLogin}
          />
        </div>
      </div>
    );
  }

  const isOther = currentNav.section === 'other-library';
  const activeCounts = isOther ? bootstrap.other_counts : bootstrap.my_counts;
  const activeAlbums = isOther ? bootstrap.other_albums : bootstrap.my_albums;

  return (
    <div className="h-screen w-screen bg-canvas text-zinc-100 flex flex-col overflow-hidden">
      <TopBar
        user={bootstrap.user}
        captureStatus={captureStatus}
        uploadQueueStatus={uploadQueueStatus}
        localConfig={localConfig}
        driveQuota={bootstrap.drive_quota}
        canGoBack={historyIdx > 0}
        canGoForward={historyIdx < history.length - 1}
        onBack={() => setHistoryIdx((i) => Math.max(0, i - 1))}
        onForward={() => setHistoryIdx((i) => Math.min(history.length - 1, i + 1))}
        onToggleMobileMenu={() => setMobileMenuOpen((v) => !v)}
        onForceUploadNow={handleForceUploadNow}
      />
      {updateBanner}

      <div className="flex-1 flex min-h-0 overflow-hidden relative">
        <IconRail
          user={bootstrap.user}
          activeSection={currentNav.section}
          onSelectSection={(sec) => {
            setFilters(DEFAULT_FILTERS);
            navigate(sec, { kind: 'clips' });
          }}
        />

        {/* Desktop Sidebar */}
        {currentNav.section !== 'settings' && (
          <div className="hidden md:block h-full">
            <LibrarySidebar
              title={isOther ? bootstrap.user.other_display_name : 'MA BIBLIOTHÈQUE'}
              isReadOnly={isOther}
              counts={activeCounts}
              albums={activeAlbums}
              activeView={currentNav.view}
              driveQuota={bootstrap.drive_quota}
              onSelectView={(v) => navigate(currentNav.section, v)}
              onCreateAlbum={handleCreateAlbum}
              onRenameAlbum={handleRenameAlbum}
              onDeleteAlbum={handleDeleteAlbum}
            />
          </div>
        )}

        {/* Mobile Drawer Sidebar */}
        {mobileMenuOpen && currentNav.section !== 'settings' && (
          <div className="fixed inset-0 z-40 md:hidden flex">
            <div className="relative z-10 h-full">
              <LibrarySidebar
                title={isOther ? bootstrap.user.other_display_name : 'MA BIBLIOTHÈQUE'}
                isReadOnly={isOther}
                counts={activeCounts}
                albums={activeAlbums}
                activeView={currentNav.view}
                driveQuota={bootstrap.drive_quota}
                onSelectView={(v) => navigate(currentNav.section, v)}
                onCreateAlbum={handleCreateAlbum}
                onRenameAlbum={handleRenameAlbum}
                onDeleteAlbum={handleDeleteAlbum}
              />
              <button
                type="button"
                onClick={() => setMobileMenuOpen(false)}
                className="absolute top-2 right-2 p-1 rounded bg-surface border border-border text-zinc-300"
              >
                <X className="w-4 h-4" />
              </button>
            </div>
            <div
              className="flex-1 bg-black/60"
              onClick={() => setMobileMenuOpen(false)}
            />
          </div>
        )}

        {/* Main Content Area */}
        {currentNav.section === 'settings' ? (
          <SettingsPage
            user={bootstrap.user}
            driveQuota={bootstrap.drive_quota}
            localConfig={localConfig}
            rlApiState={uploadQueueStatus?.rl_api_state ?? 'not_detected'}
            timezone={timezone}
            appVersion={appVersion}
            updateCheckState={updateCheckState}
            availableUpdate={availableUpdate}
            updatingApp={updatingApp}
            updatePercent={updatePercent}
            onChangeTimezone={handleChangeTimezone}
            onCheckForUpdate={handleManualCheckForUpdate}
            onInstallUpdate={handleInstallUpdate}
            onSaveLocalConfig={handleSaveLocalConfig}
            onLogout={handleLogout}
          />
        ) : currentNav.view.kind === 'keywords' && !isOther ? (
          <KeywordsManager
            keywords={bootstrap.my_keywords}
            onCreate={handleCreateKeyword}
            onRename={handleRenameKeyword}
            onDelete={handleDeleteKeyword}
          />
        ) : (
          <MediaGrid
            key={timezone}
            items={visibleItems}
            loading={loadingItems}
            isOwner={!isOther}
            otherDisplayName={bootstrap.user.other_display_name}
            isDesktop={isDesktop}
            games={bootstrap.games}
            keywords={bootstrap.my_keywords}
            albums={activeAlbums}
            myAlbums={bootstrap.my_albums}
            filters={filters}
            groupBy={currentNav.view.kind === 'games' ? 'game' : 'date'}
            selectedIds={selectedIds}
            onChangeFilters={setFilters}
            onToggleSelect={handleToggleSelect}
            onSelectAllVisible={(ids) => setSelectedIds(new Set(ids))}
            onClearSelection={() => setSelectedIds(new Set())}
            onBulkApplyKeyword={handleBulkApplyKeyword}
            onBulkDeleteSelected={(deletable, protectedFavCount) =>
              scheduleUndoableDelete(deletable, protectedFavCount)
            }
            onOpenItem={(item, openEditor) => {
              setOpenModal({
                mediaId: item.id,
                initialTab: openEditor ? 'editor' : 'details',
              });
            }}
            onRename={handleRename}
            onToggleFavorite={handleToggleFavorite}
            onQuickDelete={(item) => scheduleUndoableDelete([item], 0)}
            onAssignAlbums={handleAssignAlbums}
            onCopyShareLink={handleCopyShareLink}
            onCreateKeyword={handleCreateKeyword}
            onRenameKeyword={handleRenameKeyword}
            onDeleteKeyword={handleDeleteKeyword}
          />
        )}
      </div>

      {/* Bottom Real-Time Upload Progress Bar (Desktop) */}
      {isDesktop && uploadQueueStatus && uploadQueueStatus.pending_count > 0 && (
        <UploadProgressBar
          status={uploadQueueStatus}
          onForceUploadNow={handleForceUploadNow}
        />
      )}

      {/* Mobile Bottom Navigation */}
      <nav className="md:hidden fixed bottom-0 left-0 right-0 h-14 bg-chrome border-t border-border grid grid-cols-4 z-30">
        <button
          type="button"
          onClick={() => navigate('my-library', { kind: 'clips' })}
          className={`flex flex-col items-center justify-center gap-0.5 text-[10px] ${
            currentNav.section === 'my-library' && currentNav.view.kind === 'clips'
              ? 'text-accent font-medium'
              : 'text-zinc-400'
          }`}
        >
          <Film className="w-4 h-4" />
          Clips
        </button>
        <button
          type="button"
          onClick={() => navigate('my-library', { kind: 'screenshots' })}
          className={`flex flex-col items-center justify-center gap-0.5 text-[10px] ${
            currentNav.section === 'my-library' && currentNav.view.kind === 'screenshots'
              ? 'text-accent font-medium'
              : 'text-zinc-400'
          }`}
        >
          <Camera className="w-4 h-4" />
          Captures
        </button>
        <button
          type="button"
          onClick={() => navigate('other-library', { kind: 'clips' })}
          className={`flex flex-col items-center justify-center gap-0.5 text-[10px] ${
            currentNav.section === 'other-library' ? 'text-accent font-medium' : 'text-zinc-400'
          }`}
        >
          <Users className="w-4 h-4" />
          {bootstrap.user.other_display_name}
        </button>
        <button
          type="button"
          onClick={() => navigate('settings', { kind: 'clips' })}
          className={`flex flex-col items-center justify-center gap-0.5 text-[10px] ${
            currentNav.section === 'settings' ? 'text-accent font-medium' : 'text-zinc-400'
          }`}
        >
          <Settings className="w-4 h-4" />
          Paramètres
        </button>
      </nav>

      {/* Status notices & Undo Delete Toasts (5 s) */}
      {(toast || pendingDeletes.length > 0) && (
        <div className="fixed bottom-16 md:bottom-4 right-4 z-50 flex flex-col items-end gap-2 max-w-[92vw]">
          {pendingDeletes.map((batch) => (
            <div
              key={batch.batchId}
              className="bg-chrome border border-border rounded-lg px-3.5 py-2.5 shadow-xl flex items-center gap-3 text-xs text-zinc-100"
            >
              <span>{batch.label}</span>
              <button
                type="button"
                onClick={() => handleUndoDelete(batch.batchId)}
                className="inline-flex items-center gap-1 px-2.5 py-1 rounded-md bg-accent hover:bg-accent-hover text-white font-semibold transition-colors"
              >
                <RotateCcw className="w-3 h-3" />
                Annuler
              </button>
            </div>
          ))}
          {toast && (
            <div className="bg-chrome border border-border rounded-md px-3 py-2 text-xs text-zinc-200 shadow-lg">
              {toast}
            </div>
          )}
        </div>
      )}

      {/* Full-Frame Medal-Style Media Modal & Visual Editor */}
      {openModal &&
        (() => {
          const idx = visibleItems.findIndex((i) => i.id === openModal.mediaId);
          const activeItem = idx >= 0 ? visibleItems[idx] : null;
          if (!activeItem) return null;
          return (
            <MediaModal
              item={activeItem}
              user={bootstrap.user}
              isOwner={!isOther}
              isDesktop={isDesktop}
              initialTab={openModal.initialTab}
              hasPrev={idx > 0}
              hasNext={idx < visibleItems.length - 1}
              keywords={bootstrap.my_keywords}
              myAlbums={bootstrap.my_albums}
              onClose={() => setOpenModal(null)}
              onPrev={() => {
                if (idx > 0) {
                  setOpenModal({ mediaId: visibleItems[idx - 1].id, initialTab: 'details' });
                }
              }}
              onNext={() => {
                if (idx < visibleItems.length - 1) {
                  setOpenModal({ mediaId: visibleItems[idx + 1].id, initialTab: 'details' });
                }
              }}
              onItemUpdated={(updated) => {
                setItems((prev) => prev.map((it) => (it.id === updated.id ? updated : it)));
              }}
              onItemDeleted={(deletedId) => {
                setItems((prev) => prev.filter((it) => it.id !== deletedId));
                loadBootstrap().catch(() => {});
                showNotice('Média supprimé.');
              }}
              onCreateKeyword={handleCreateKeyword}
              onRenameKeyword={handleRenameKeyword}
              onDeleteKeyword={handleDeleteKeyword}
            />
          );
        })()}
    </div>
  );
}
