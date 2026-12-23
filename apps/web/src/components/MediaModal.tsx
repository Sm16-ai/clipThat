import { useEffect, useRef, useState } from 'react';
import {
  ChevronLeft,
  ChevronRight,
  Maximize2,
  Pause,
  Play,
  SlidersHorizontal,
  Volume2,
  VolumeX,
  X,
  Info,
  ZoomIn,
} from 'lucide-react';
import { api, formatError, resolveMediaUrl } from '../lib/api';
import { AudioMixerPreview } from '../lib/audioMixerPreview';
import { formatSeconds } from '../lib/format';
import { desktop } from '../lib/platform';
import type {
  Album,
  AudioMixConfig,
  Comment,
  CropRect,
  DemuxedTracksInfo,
  EditJobSpec,
  EditProgressEvent,
  KeywordTag,
  MediaItem,
  TimeRange,
  UserProfile,
} from '../types/api';
import { CropOverlay } from './CropOverlay';
import { DetailsPanel } from './DetailsPanel';
import { EditorPanel } from './EditorPanel';
import { FilmstripTimeline } from './FilmstripTimeline';

interface MediaModalProps {
  item: MediaItem;
  user: UserProfile;
  isOwner: boolean;
  isDesktop: boolean;
  initialTab: 'details' | 'editor';
  hasPrev: boolean;
  hasNext: boolean;
  keywords: KeywordTag[];
  myAlbums: Album[];
  onClose: () => void;
  onPrev: () => void;
  onNext: () => void;
  onItemUpdated: (updated: MediaItem) => void;
  onItemDeleted: (mediaId: string) => void;
  onCreateKeyword: (label: string) => Promise<void>;
  onRenameKeyword: (id: string, label: string) => Promise<void>;
  onDeleteKeyword: (id: string) => Promise<void>;
}

const DEFAULT_AUDIO_MIX: AudioMixConfig = {
  game_volume: 1,
  game_muted: false,
  mic_volume: 1,
  mic_muted: false,
  discord_volume: 1,
  discord_muted: false,
};

export function MediaModal({
  item,
  user,
  isOwner,
  isDesktop,
  initialTab,
  hasPrev,
  hasNext,
  keywords,
  myAlbums,
  onClose,
  onPrev,
  onNext,
  onItemUpdated,
  onItemDeleted,
  onCreateKeyword,
  onRenameKeyword,
  onDeleteKeyword,
}: MediaModalProps) {
  const canEdit = isOwner && isDesktop && item.media_type === 'clip';
  const [tab, setTab] = useState<'details' | 'editor'>(
    initialTab === 'editor' && canEdit ? 'editor' : 'details',
  );
  const [comments, setComments] = useState<Comment[]>([]);
  const [zoomedShot, setZoomedShot] = useState(false);

  // Video playback state
  const videoRef = useRef<HTMLVideoElement>(null);
  const mixerRef = useRef<AudioMixerPreview>(new AudioMixerPreview());
  const [playing, setPlaying] = useState(false);
  const [currentTime, setCurrentTime] = useState(0);
  const [duration, setDuration] = useState(
    item.duration_ms ? item.duration_ms / 1000 : 30,
  );
  const [volume, setVolume] = useState(1);
  const [playerMuted, setPlayerMuted] = useState(false);

  // Editor state
  const [demuxInfo, setDemuxInfo] = useState<DemuxedTracksInfo | null>(null);
  const [preparingEditor, setPreparingEditor] = useState(false);
  const [trimStart, setTrimStart] = useState(0);
  const [trimEnd, setTrimEnd] = useState(item.duration_ms ? item.duration_ms / 1000 : 30);
  const [removedSegments, setRemovedSegments] = useState<TimeRange[]>([]);
  const [globalSpeed, setGlobalSpeed] = useState(1);
  const [preservePitch, setPreservePitch] = useState(true);
  const [muteAudio, setMuteAudio] = useState(false);
  const [crop, setCrop] = useState<CropRect | null>(null);
  const [audioMix, setAudioMix] = useState<AudioMixConfig>(DEFAULT_AUDIO_MIX);
  const [copyDiscordClipboard, setCopyDiscordClipboard] = useState(true);
  const [progress, setProgress] = useState<EditProgressEvent | null>(null);
  const [editorMsg, setEditorMsg] = useState<string | null>(null);
  const [editorError, setEditorError] = useState<string | null>(null);

  const hasDemuxedTracks = Boolean(
    demuxInfo &&
      (demuxInfo.game_track_url || demuxInfo.mic_track_url || demuxInfo.discord_track_url),
  );
  const useLiveMultitrack = tab === 'editor' && hasDemuxedTracks;

  const videoSrc =
    tab === 'editor' && demuxInfo
      ? demuxInfo.local_video_url
      : resolveMediaUrl(item.stream_url);

  const applyVideoPlaybackSettings = (v: HTMLVideoElement | null) => {
    if (!v) return;
    v.playbackRate = globalSpeed;
    const pitchEl = v as HTMLVideoElement & {
      preservesPitch?: boolean;
      webkitPreservesPitch?: boolean;
    };
    if ('preservesPitch' in pitchEl) pitchEl.preservesPitch = preservePitch;
    if ('webkitPreservesPitch' in pitchEl) pitchEl.webkitPreservesPitch = preservePitch;
  };

  // Load full detail + comments on item change
  useEffect(() => {
    let active = true;
    setZoomedShot(false);
    setPlaying(false);
    setCurrentTime(0);
    setDemuxInfo(null);
    setRemovedSegments([]);
    setGlobalSpeed(1);
    setMuteAudio(false);
    setCrop(null);
    setAudioMix(DEFAULT_AUDIO_MIX);
    setProgress(null);
    setEditorMsg(null);
    setEditorError(null);
    const dur = item.duration_ms ? item.duration_ms / 1000 : 30;
    setDuration(dur);
    setTrimStart(0);
    setTrimEnd(dur);

    if (!canEdit) {
      setTab('details');
    }

    api
      .getMediaDetail(item.id)
      .then((res) => {
        if (!active) return;
        setComments(res.comments);
        onItemUpdated(res.item);
      })
      .catch(() => {});

    return () => {
      active = false;
      mixerRef.current.dispose();
    };
  }, [item.id]);

  // Keyboard navigation
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      if (target && (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA')) return;
      if (e.key === 'Escape') onClose();
      if (e.key === 'ArrowLeft' && hasPrev) onPrev();
      if (e.key === 'ArrowRight' && hasNext) onNext();
      if (e.key === ' ' && item.media_type === 'clip') {
        e.preventDefault();
        togglePlay();
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  // Listen to FFmpeg progress events from Tauri
  useEffect(() => {
    if (!isDesktop) return;
    let unlisten: (() => void) | null = null;
    desktop.onEditorProgress((ev) => setProgress(ev)).then((fn) => {
      unlisten = fn;
    });
    return () => {
      if (unlisten) unlisten();
    };
  }, [isDesktop]);

  // Prepare clip (download + filmstrip + demux Tracks 2/3/4) when entering Édition tab on Desktop
  useEffect(() => {
    if (tab !== 'editor' || !canEdit || demuxInfo) return;
    let active = true;
    setPreparingEditor(true);
    setEditorError(null);
    desktop
      .prepareClipForEditor(item.id, resolveMediaUrl(item.stream_url))
      .then((info) => {
        if (!active) return;
        mixerRef.current.load({
          game: info.game_track_url,
          mic: info.mic_track_url,
          discord: info.discord_track_url,
        });
        mixerRef.current.applyMix(audioMix, muteAudio);
        mixerRef.current.setPlaybackRate(globalSpeed);
        mixerRef.current.setPreservesPitch(preservePitch);
        setDemuxInfo(info);
        setDuration(info.duration_sec);
        setTrimStart(0);
        setTrimEnd(info.duration_sec);
      })
      .catch((err) => {
        if (active) setEditorError(formatError(err, 'Erreur préparation éditeur'));
      })
      .finally(() => {
        if (active) setPreparingEditor(false);
      });
    return () => {
      active = false;
    };
  }, [tab, canEdit, demuxInfo, item.id, item.stream_url]);

  // Pause cleanly when switching tabs so multitrack audio never keeps playing in background
  useEffect(() => {
    if (videoRef.current && !videoRef.current.paused) {
      videoRef.current.pause();
    }
    mixerRef.current.pause();
    setPlaying(false);
  }, [tab]);

  // Keep Web Audio mixer live gain & speed synced
  useEffect(() => {
    mixerRef.current.applyMix(audioMix, muteAudio);
  }, [audioMix, muteAudio]);

  useEffect(() => {
    applyVideoPlaybackSettings(videoRef.current);
    mixerRef.current.setPlaybackRate(globalSpeed);
    mixerRef.current.setPreservesPitch(preservePitch);
  }, [globalSpeed, preservePitch, videoSrc]);

  // Cleanup temp editor files on modal unmount
  useEffect(() => {
    return () => {
      mixerRef.current.dispose();
      if (isDesktop) {
        desktop.cleanupEditorTemp(item.id).catch(() => {});
      }
    };
  }, [isDesktop, item.id]);

  const togglePlay = () => {
    const v = videoRef.current;
    if (!v) return;
    if (v.paused) {
      if (tab === 'editor' && (v.currentTime < trimStart || v.currentTime >= trimEnd - 0.05)) {
        v.currentTime = trimStart;
        setCurrentTime(trimStart);
      }
      applyVideoPlaybackSettings(v);
      mixerRef.current.setPlaybackRate(globalSpeed);
      mixerRef.current.setPreservesPitch(preservePitch);
      v.play().catch(() => {});
      if (useLiveMultitrack) {
        mixerRef.current.play(v.currentTime);
      }
      setPlaying(true);
    } else {
      v.pause();
      mixerRef.current.pause();
      setPlaying(false);
    }
  };

  const handleSeek = (t: number) => {
    const clamped = Math.max(0, Math.min(duration, t));
    const v = videoRef.current;
    if (v) {
      v.currentTime = clamped;
    }
    setCurrentTime(clamped);
    if (useLiveMultitrack) {
      mixerRef.current.seek(clamped);
    }
  };

  const handleSelectCropPreset = (preset: 'none' | 'free' | '16:9' | '9:16' | '1:1') => {
    if (preset === 'none') {
      setCrop(null);
      return;
    }
    const vw = demuxInfo?.width || item.width || 1920;
    const vh = demuxInfo?.height || item.height || 1080;
    let cw = vw;
    let ch = vh;
    if (preset === '9:16') {
      ch = vh;
      cw = Math.min(vw, Math.round((vh * 9) / 16));
    } else if (preset === '1:1') {
      const s = Math.min(vw, vh);
      cw = s;
      ch = s;
    } else if (preset === 'free') {
      cw = Math.round(vw * 0.8);
      ch = Math.round(vh * 0.8);
    }
    cw -= cw % 2;
    ch -= ch % 2;
    const x = Math.max(0, Math.round((vw - cw) / 2));
    const y = Math.max(0, Math.round((vh - ch) / 2));
    setCrop({
      x,
      y,
      width: cw,
      height: ch,
      aspect_ratio: preset === 'free' ? null : preset,
    });
  };

  const buildEditSpec = (discordExport: boolean): EditJobSpec => ({
    media_id: item.id,
    input_path: demuxInfo?.local_video_path ?? '',
    output_path: '',
    trim_start_sec: trimStart,
    trim_end_sec: trimEnd,
    removed_segments: removedSegments,
    speed_segments: [],
    global_speed: globalSpeed,
    preserve_pitch: preservePitch,
    mute_audio: muteAudio,
    crop,
    audio_mix: audioMix,
    discord_export: discordExport,
    encoder: 'auto',
  });

  const handleExportDiscord = async () => {
    if (!demuxInfo) return;
    setEditorMsg(null);
    setEditorError(null);
    try {
      const savedPath = await desktop.exportDiscordClip({
        spec: buildEditSpec(true),
        title: item.title,
        copy_to_clipboard: copyDiscordClipboard,
      });
      setEditorMsg(
        copyDiscordClipboard
          ? `Export Discord (< 10 Mo) enregistré et copié dans le presse-papiers : ${savedPath}`
          : `Export Discord enregistré : ${savedPath}`,
      );
    } catch (err) {
      setProgress(null);
      setEditorError(formatError(err, 'Échec de l’export Discord'));
    }
  };

  const handleSaveDrive = async (replaceExisting: boolean) => {
    if (!demuxInfo) return;
    setEditorMsg(null);
    setEditorError(null);
    try {
      await desktop.saveEditedClipToDrive({
        spec: buildEditSpec(false),
        title: replaceExisting ? item.title : `${item.title} (Édité)`,
        game_name: item.game_name,
        replace_existing: replaceExisting,
      });
      setEditorMsg(
        replaceExisting
          ? 'Rendu terminé : remplacement en cours sur Google Drive.'
          : 'Rendu terminé : upload du nouveau clip en cours sur Google Drive.',
      );
    } catch (err) {
      setProgress(null);
      setEditorError(formatError(err, 'Échec du rendu ou de la sauvegarde Drive'));
    }
  };

  return (
    <div className="fixed inset-0 z-50 bg-black/90 flex flex-col">
      {/* Top Modal Header */}
      <div className="h-12 bg-chrome border-b border-border px-4 flex items-center justify-between gap-3 shrink-0">
        <div className="flex items-center gap-2 min-w-0">
          <span className="text-xs font-semibold text-zinc-100 truncate">{item.title}</span>
          <span className="text-xs text-zinc-500 shrink-0">• {item.game_name}</span>
          {!isOwner && (
            <span className="text-[11px] px-2 py-0.5 rounded bg-surface border border-border text-zinc-400">
              Lecture seule
            </span>
          )}
        </div>
        <button
          type="button"
          onClick={onClose}
          className="p-1.5 rounded-md text-zinc-400 hover:text-white hover:bg-surface-hover"
          title="Fermer (Échap)"
        >
          <X className="w-4 h-4" />
        </button>
      </div>

      {/* Center Content + Right Sidebar */}
      <div className="flex-1 flex flex-col lg:flex-row min-h-0 overflow-hidden">
        {/* Left: Player / Lightbox + Prev/Next Arrows + Timeline */}
        <div className="flex-1 flex flex-col min-w-0 min-h-0 bg-canvas">
          <div className="flex-1 relative flex items-center justify-center p-4 min-h-0 overflow-hidden">
            {hasPrev && (
              <button
                type="button"
                onClick={onPrev}
                className="absolute left-3 top-1/2 -translate-y-1/2 z-20 w-9 h-9 rounded-md bg-chrome/90 hover:bg-surface-hover border border-border flex items-center justify-center text-zinc-200"
                title="Précédent (←)"
              >
                <ChevronLeft className="w-5 h-5" />
              </button>
            )}

            {item.media_type === 'clip' ? (
              <div className="relative max-w-full max-h-full aspect-video bg-black rounded-md overflow-hidden border border-border">
                <video
                  ref={videoRef}
                  src={videoSrc}
                  playsInline
                  muted={useLiveMultitrack || playerMuted || muteAudio}
                  onClick={togglePlay}
                  onLoadedMetadata={(e) => {
                    const d = e.currentTarget.duration;
                    if (Number.isFinite(d) && d > 0) {
                      setDuration(d);
                      if (trimEnd === 30 && d !== 30) setTrimEnd(d);
                    }
                    applyVideoPlaybackSettings(e.currentTarget);
                  }}
                  onPlay={(e) => {
                    applyVideoPlaybackSettings(e.currentTarget);
                  }}
                  onWaiting={() => {
                    if (useLiveMultitrack) mixerRef.current.pause();
                  }}
                  onPlaying={(e) => {
                    applyVideoPlaybackSettings(e.currentTarget);
                    if (useLiveMultitrack && !e.currentTarget.paused) {
                      mixerRef.current.play(e.currentTarget.currentTime);
                    }
                  }}
                  onTimeUpdate={(e) => {
                    const v = e.currentTarget;
                    const t = v.currentTime;
                    if (tab === 'editor' && !v.paused) {
                      const hitCut = removedSegments.find(
                        (seg) => t >= seg.start_sec && t < seg.end_sec - 0.05,
                      );
                      if (hitCut) {
                        const jumpTo = Math.min(trimEnd, hitCut.end_sec);
                        v.currentTime = jumpTo;
                        setCurrentTime(jumpTo);
                        if (useLiveMultitrack) mixerRef.current.seek(jumpTo);
                        return;
                      }
                      if (useLiveMultitrack) {
                        mixerRef.current.syncIfDrifted(t);
                      }
                    }
                    setCurrentTime(t);
                    if (tab === 'editor' && t >= trimEnd) {
                      v.pause();
                      mixerRef.current.pause();
                      setPlaying(false);
                    }
                  }}
                  onEnded={() => {
                    setPlaying(false);
                    mixerRef.current.pause();
                  }}
                  className="w-full h-full object-contain cursor-pointer"
                />

                {tab === 'editor' && crop && (
                  <CropOverlay
                    videoWidth={demuxInfo?.width || item.width || 1920}
                    videoHeight={demuxInfo?.height || item.height || 1080}
                    crop={crop}
                    onChange={setCrop}
                  />
                )}

                {/* Minimal Player Controls Bar */}
                <div className="absolute bottom-0 left-0 right-0 bg-black/80 border-t border-white/10 px-3 py-1.5 flex items-center justify-between gap-3 text-xs">
                  <div className="flex items-center gap-2.5">
                    <button
                      type="button"
                      onClick={togglePlay}
                      className="text-zinc-100 hover:text-white"
                      title={playing ? 'Pause' : 'Lecture'}
                    >
                      {playing ? <Pause className="w-4 h-4" /> : <Play className="w-4 h-4" />}
                    </button>
                    <span className="text-[11px] text-zinc-300 tabular-nums">
                      {formatSeconds(currentTime)} / {formatSeconds(duration)}
                    </span>
                  </div>

                  <div className="flex items-center gap-2.5">
                    {!useLiveMultitrack && (
                      <div className="flex items-center gap-1.5">
                        <button
                          type="button"
                          onClick={() => setPlayerMuted((m) => !m)}
                          className="text-zinc-300 hover:text-white"
                        >
                          {playerMuted ? (
                            <VolumeX className="w-3.5 h-3.5" />
                          ) : (
                            <Volume2 className="w-3.5 h-3.5" />
                          )}
                        </button>
                        <input
                          type="range"
                          min={0}
                          max={1}
                          step={0.05}
                          value={playerMuted ? 0 : volume}
                          onChange={(e) => {
                            const val = Number(e.target.value);
                            setVolume(val);
                            setPlayerMuted(val === 0);
                            if (videoRef.current) videoRef.current.volume = val;
                          }}
                          className="w-16 accent-[var(--accent)]"
                        />
                      </div>
                    )}
                    <button
                      type="button"
                      onClick={() => videoRef.current?.requestFullscreen?.().catch(() => {})}
                      className="text-zinc-300 hover:text-white"
                      title="Plein écran"
                    >
                      <Maximize2 className="w-3.5 h-3.5" />
                    </button>
                  </div>
                </div>
              </div>
            ) : (
              <div className="relative max-w-full max-h-full flex items-center justify-center">
                <img
                  src={resolveMediaUrl(item.stream_url)}
                  alt={item.title}
                  onClick={() => setZoomedShot((z) => !z)}
                  className={`rounded-md border border-border object-contain cursor-zoom-in transition-transform ${
                    zoomedShot ? 'scale-125 cursor-zoom-out' : 'max-h-[75vh] max-w-full'
                  }`}
                />
                <button
                  type="button"
                  onClick={() => setZoomedShot((z) => !z)}
                  className="absolute bottom-3 right-3 px-2 py-1 rounded bg-black/80 border border-border text-[11px] text-zinc-200 inline-flex items-center gap-1"
                >
                  <ZoomIn className="w-3 h-3" />
                  {zoomedShot ? '100%' : 'Zoom'}
                </button>
              </div>
            )}

            {hasNext && (
              <button
                type="button"
                onClick={onNext}
                className="absolute right-3 top-1/2 -translate-y-1/2 z-20 w-9 h-9 rounded-md bg-chrome/90 hover:bg-surface-hover border border-border flex items-center justify-center text-zinc-200"
                title="Suivant (→)"
              >
                <ChevronRight className="w-5 h-5" />
              </button>
            )}
          </div>

          {/* Bottom Filmstrip Timeline (Clips only) */}
          {item.media_type === 'clip' && (
            <FilmstripTimeline
              duration={duration}
              currentTime={currentTime}
              filmstripUrls={demuxInfo?.filmstrip_urls ?? []}
              canEdit={tab === 'editor' && canEdit}
              trimStart={trimStart}
              trimEnd={trimEnd}
              removedSegments={removedSegments}
              onSeek={handleSeek}
              onChangeTrim={(s, e) => {
                setTrimStart(s);
                setTrimEnd(e);
              }}
              onAddCutAtPlayhead={() => {
                const start = Math.max(trimStart, currentTime - 1);
                const end = Math.min(trimEnd, currentTime + 1);
                if (end > start + 0.2) {
                  setRemovedSegments((prev) => [...prev, { start_sec: start, end_sec: end }]);
                }
              }}
            />
          )}
        </div>

        {/* Right Side Panel (Détails | Édition) */}
        <aside className="w-full lg:w-[340px] h-[42vh] lg:h-full bg-surface border-t lg:border-t-0 lg:border-l border-border flex flex-col shrink-0">
          <div className="h-10 border-b border-border grid grid-cols-2 shrink-0">
            <button
              type="button"
              onClick={() => setTab('details')}
              className={`flex items-center justify-center gap-1.5 text-xs font-medium border-b-2 transition-colors ${
                tab === 'details'
                  ? 'border-accent text-zinc-100 bg-chrome'
                  : 'border-transparent text-zinc-400 hover:text-zinc-200'
              } ${!canEdit ? 'col-span-2' : ''}`}
            >
              <Info className="w-3.5 h-3.5" />
              Détails
            </button>
            {canEdit && (
              <button
                type="button"
                onClick={() => setTab('editor')}
                className={`flex items-center justify-center gap-1.5 text-xs font-medium border-b-2 transition-colors ${
                  tab === 'editor'
                    ? 'border-accent text-zinc-100 bg-chrome'
                    : 'border-transparent text-zinc-400 hover:text-zinc-200'
                }`}
              >
                <SlidersHorizontal className="w-3.5 h-3.5" />
                Édition
              </button>
            )}
          </div>

          {tab === 'details' ? (
            <DetailsPanel
              item={item}
              comments={comments}
              user={user}
              isOwner={isOwner}
              keywords={keywords}
              myAlbums={myAlbums}
              onRename={async (id, newTitle) => {
                const updated = await api.updateMedia(id, { title: newTitle });
                onItemUpdated(updated);
              }}
              onToggleFavorite={async (id) => {
                const fav = await api.toggleFavorite(id);
                onItemUpdated({ ...item, is_favorite: fav });
              }}
              onAssignAlbums={async (mid, albumIds) => {
                await api.assignAlbums(mid, albumIds);
                onItemUpdated({ ...item, album_ids: albumIds });
              }}
              onToggleReaction={async (mid, emoji) => {
                const reactions = await api.toggleReaction(mid, emoji);
                onItemUpdated({ ...item, reactions });
              }}
              onAddComment={async (mid, body) => {
                const created = await api.addComment(mid, body);
                setComments((prev) => [...prev, created]);
                onItemUpdated({ ...item, comment_count: item.comment_count + 1 });
              }}
              onDeleteComment={async (cid) => {
                await api.deleteComment(cid);
                setComments((prev) => prev.filter((c) => c.id !== cid));
                onItemUpdated({
                  ...item,
                  comment_count: Math.max(0, item.comment_count - 1),
                });
              }}
              onCreateShare={async (mid) => {
                const link = await api.createShareLink(mid);
                if (link) {
                  onItemUpdated({ ...item, share_token: link.token });
                  return link.public_url;
                }
                return null;
              }}
              onRevokeShare={async (mid) => {
                await api.revokeShareLink(mid);
                onItemUpdated({ ...item, share_token: null });
              }}
              onDeleteMedia={async (mid) => {
                await api.deleteMedia(mid);
                onItemDeleted(mid);
                onClose();
              }}
              onCreateKeyword={onCreateKeyword}
              onRenameKeyword={onRenameKeyword}
              onDeleteKeyword={onDeleteKeyword}
            />
          ) : (
            <EditorPanel
              duration={duration}
              videoWidth={demuxInfo?.width || item.width || 1920}
              videoHeight={demuxInfo?.height || item.height || 1080}
              trimStart={trimStart}
              trimEnd={trimEnd}
              removedSegments={removedSegments}
              globalSpeed={globalSpeed}
              preservePitch={preservePitch}
              muteAudio={muteAudio}
              crop={crop}
              audioMix={audioMix}
              hasMultitrack={hasDemuxedTracks}
              copyDiscordToClipboard={copyDiscordClipboard}
              preparing={preparingEditor}
              progress={progress}
              statusMessage={editorMsg}
              errorMessage={editorError}
              onChangeTrim={(s, e) => {
                setTrimStart(s);
                setTrimEnd(e);
              }}
              onRemoveCut={(idx) =>
                setRemovedSegments((prev) => prev.filter((_, i) => i !== idx))
              }
              onChangeSpeed={setGlobalSpeed}
              onChangePreservePitch={setPreservePitch}
              onChangeMuteAudio={setMuteAudio}
              onSelectCropPreset={handleSelectCropPreset}
              onChangeAudioMix={setAudioMix}
              onChangeCopyClipboard={setCopyDiscordClipboard}
              onExportDiscord={handleExportDiscord}
              onSaveDrive={handleSaveDrive}
            />
          )}
        </aside>
      </div>
    </div>
  );
}
