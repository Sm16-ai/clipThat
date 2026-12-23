import { getVersion } from '@tauri-apps/api/app';
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { relaunch } from '@tauri-apps/plugin-process';
import { check, type Update } from '@tauri-apps/plugin-updater';
import type {
  AudioDeviceInfo,
  CaptureStatus,
  DemuxedTracksInfo,
  EditJobSpec,
  EditProgressEvent,
  LocalConfig,
  RlApiConnectionState,
  RlApiSetupResult,
  UploadQueueStatus,
} from '../types/api';

export function isTauri(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

export const desktop = {
  async saveSessionToken(token: string): Promise<void> {
    if (!isTauri()) return;
    await invoke('save_session_token', { token });
  },

  async getSessionToken(): Promise<string | null> {
    if (!isTauri()) return null;
    return await invoke<string | null>('get_session_token');
  },

  async clearSessionToken(): Promise<void> {
    if (!isTauri()) return;
    await invoke('clear_session_token');
  },

  async setProfileBranding(appTitle: string): Promise<void> {
    if (!isTauri()) return;
    await invoke('set_profile_branding', { appTitle });
  },

  async getLocalConfig(): Promise<LocalConfig | null> {
    if (!isTauri()) return null;
    return await invoke<LocalConfig>('get_local_config');
  },

  async saveLocalConfig(config: LocalConfig): Promise<void> {
    if (!isTauri()) return;
    await invoke('save_local_config', { config });
  },

  async listAudioDevices(): Promise<AudioDeviceInfo[]> {
    if (!isTauri()) return [];
    return await invoke<AudioDeviceInfo[]>('list_audio_devices');
  },

  async getCaptureStatus(): Promise<CaptureStatus | null> {
    if (!isTauri()) return null;
    return await invoke<CaptureStatus>('get_capture_status');
  },

  async getUploadQueueStatus(): Promise<UploadQueueStatus | null> {
    if (!isTauri()) return null;
    return await invoke<UploadQueueStatus>('get_upload_queue_status');
  },

  async forceUploadQueueNow(): Promise<void> {
    if (!isTauri()) return;
    await invoke('force_upload_queue_now');
  },

  async configureRlStatsApi(): Promise<RlApiSetupResult> {
    return await invoke<RlApiSetupResult>('configure_rl_stats_api');
  },

  async getRlApiState(): Promise<RlApiConnectionState> {
    if (!isTauri()) return 'not_detected';
    return await invoke<RlApiConnectionState>('get_rl_api_state');
  },

  async onUploadProgress(cb: (st: UploadQueueStatus) => void): Promise<UnlistenFn> {
    if (!isTauri()) return () => {};
    return await listen<UploadQueueStatus>('upload-progress', (event) => cb(event.payload));
  },

  async consumePendingUpdateCheck(): Promise<boolean> {
    if (!isTauri()) return false;
    return await invoke<boolean>('consume_pending_update_check');
  },

  async getAppVersion(): Promise<string> {
    if (!isTauri()) return '';
    try {
      return await getVersion();
    } catch {
      return '';
    }
  },

  async onTrayCheckUpdate(cb: () => void): Promise<UnlistenFn> {
    if (!isTauri()) return () => {};
    return await listen('tray-check-updates', () => cb());
  },

  async testFeedbackSound(kind: 'short' | 'long' | 'screenshot' | 'error'): Promise<void> {
    if (!isTauri()) return;
    await invoke('test_feedback_sound', { kind });
  },

  async minimizeWindow(): Promise<void> {
    if (!isTauri()) return;
    await invoke('window_minimize');
  },

  async toggleMaximizeWindow(): Promise<void> {
    if (!isTauri()) return;
    await invoke('window_toggle_maximize');
  },

  async closeToTray(): Promise<void> {
    if (!isTauri()) return;
    await invoke('window_close_to_tray');
  },

  async prepareClipForEditor(mediaId: string, streamUrl: string): Promise<DemuxedTracksInfo> {
    return await invoke<DemuxedTracksInfo>('prepare_clip_for_editor', {
      mediaId,
      streamUrl,
    });
  },

  async saveEditedClipToDrive(req: {
    spec: EditJobSpec;
    title: string;
    game_name: string;
    replace_existing: boolean;
  }): Promise<string> {
    return await invoke<string>('save_edited_clip_to_drive', { req });
  },

  async exportDiscordClip(req: {
    spec: EditJobSpec;
    title: string;
    copy_to_clipboard: boolean;
  }): Promise<string> {
    return await invoke<string>('export_discord_clip', { req });
  },

  async cleanupEditorTemp(mediaId: string): Promise<void> {
    if (!isTauri()) return;
    await invoke('cleanup_editor_temp', { mediaId });
  },

  async onEditorProgress(cb: (ev: EditProgressEvent) => void): Promise<UnlistenFn> {
    if (!isTauri()) return () => {};
    return await listen<EditProgressEvent>('editor-progress', (event) => cb(event.payload));
  },

  async prepareAppRestart(): Promise<void> {
    if (!isTauri()) return;
    await invoke('prepare_app_restart');
  },

  async cancelAppRestart(): Promise<void> {
    if (!isTauri()) return;
    await invoke('cancel_app_restart');
  },

  async checkForUpdate(): Promise<Update | null> {
    if (!isTauri() || import.meta.env.DEV) return null;
    try {
      return await check();
    } catch {
      return null;
    }
  },

  async checkForUpdateManual(): Promise<Update | null> {
    if (!isTauri()) return null;
    if (import.meta.env.DEV) {
      throw new Error('Mode développement : vérification disponible uniquement sur une version installée.');
    }
    return await check();
  },

  async relaunchApp(): Promise<void> {
    if (!isTauri()) return;
    await relaunch();
  },
};
