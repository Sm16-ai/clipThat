import type {
  Album,
  AppBootstrapResponse,
  Comment,
  DriveQuota,
  KeywordTag,
  LoginResponse,
  MediaDetailResponse,
  MediaItem,
  MediaListResponse,
  ReactionSummary,
  ShareLink,
  UserProfile,
} from '../types/api';
import { desktop, isTauri } from './platform';

export const DEFAULT_SERVER_URL = import.meta.env.DEV
  ? 'http://localhost:3080'
  : 'https://sm16.fun';

export function isLocalServerUrl(url: string | null | undefined): boolean {
  if (!url) return false;
  const lower = url.trim().toLowerCase();
  return (
    lower.includes('://localhost') ||
    lower.includes('://127.0.0.1') ||
    lower.startsWith('localhost') ||
    lower.startsWith('127.0.0.1')
  );
}

export function normalizeReleaseServerUrl(url: string | null | undefined): string {
  const trimmed = url?.trim() ?? '';
  if (!trimmed) return DEFAULT_SERVER_URL;
  if (!import.meta.env.DEV && isLocalServerUrl(trimmed)) {
    return DEFAULT_SERVER_URL;
  }
  return trimmed;
}

let desktopBaseUrl = DEFAULT_SERVER_URL;
let desktopToken: string | null = null;

export function setDesktopConnection(serverUrl: string, token: string | null) {
  desktopBaseUrl = serverUrl.trim().replace(/\/+$/, '');
  desktopToken = token;
}

export function getApiBaseUrl(): string {
  return isTauri() ? desktopBaseUrl : '';
}

export function resolveMediaUrl(path: string): string {
  if (!path) return '';
  if (path.startsWith('http://') || path.startsWith('https://')) return path;
  const base = getApiBaseUrl();
  return `${base}${path}`;
}

export function formatError(err: unknown, fallback = 'Une erreur est survenue'): string {
  if (err instanceof Error) {
    if (err.name === 'AbortError') {
      return "Délai d'attente dépassé : serveur injoignable";
    }
    return err.message || fallback;
  }
  if (typeof err === 'string' && err.trim().length > 0) {
    return err;
  }
  return fallback;
}

async function request<T>(
  path: string,
  init: RequestInit = {},
  timeoutMs = 20_000,
): Promise<T> {
  const headers = new Headers(init.headers);
  if (init.body && !headers.has('Content-Type')) {
    headers.set('Content-Type', 'application/json');
  }
  if (isTauri() && desktopToken) {
    headers.set('Authorization', `Bearer ${desktopToken}`);
  }

  const controller = new AbortController();
  const timer = window.setTimeout(() => controller.abort(), timeoutMs);

  let res: Response;
  try {
    res = await fetch(`${getApiBaseUrl()}${path}`, {
      ...init,
      headers,
      credentials: isTauri() ? 'omit' : 'include',
      signal: controller.signal,
    });
  } catch (err) {
    if (err instanceof Error && err.name === 'AbortError') {
      throw new Error("Délai d'attente dépassé : serveur injoignable");
    }
    throw new Error(
      err instanceof Error && err.message
        ? `Serveur injoignable (${err.message})`
        : 'Impossible de joindre le serveur',
    );
  } finally {
    window.clearTimeout(timer);
  }

  if (!res.ok) {
    let msg = `Erreur HTTP ${res.status}`;
    try {
      const data = (await res.json()) as { error?: string };
      if (data.error) msg = data.error;
    } catch {
      // ignore non-json error body
    }
    throw new Error(msg);
  }

  return (await res.json()) as T;
}

export const api = {
  async login(username: string, password: string): Promise<LoginResponse> {
    try {
      const resp = await request<LoginResponse>(
        '/api/auth/login',
        {
          method: 'POST',
          body: JSON.stringify({
            username,
            password,
            client_type: isTauri() ? 'desktop' : 'web',
          }),
        },
        12_000,
      );
      if (isTauri() && resp.token) {
        desktopToken = resp.token;
        await desktop.saveSessionToken(resp.token);
      }
      return resp;
    } catch (err) {
      desktopToken = null;
      throw err;
    }
  },

  async logout(): Promise<void> {
    try {
      await request('/api/auth/logout', { method: 'POST' });
    } finally {
      desktopToken = null;
      if (isTauri()) {
        await desktop.clearSessionToken();
      }
    }
  },

  async me(): Promise<UserProfile> {
    return await request<UserProfile>('/api/auth/me');
  },

  async changePassword(currentPassword: string, newPassword: string): Promise<void> {
    await request('/api/auth/change-password', {
      method: 'POST',
      body: JSON.stringify({
        current_password: currentPassword,
        new_password: newPassword,
      }),
    });
  },

  async bootstrap(): Promise<AppBootstrapResponse> {
    return await request<AppBootstrapResponse>('/api/bootstrap');
  },

  async getDriveQuota(): Promise<DriveQuota> {
    return await request<DriveQuota>('/api/drive/quota');
  },

  async getDriveConnectUrl(): Promise<string> {
    const res = await request<{ authorize_url: string }>('/api/admin/drive/connect');
    return res.authorize_url;
  },

  async listMedia(params: {
    owner: 'me' | 'other';
    media_type?: 'clip' | 'screenshot';
    game?: string;
    keyword?: string;
    album_id?: string;
    favorites_only?: boolean;
    search?: string;
    sort?: 'newest' | 'oldest' | 'largest';
  }): Promise<MediaListResponse> {
    const qs = new URLSearchParams();
    qs.set('owner', params.owner);
    if (params.media_type) qs.set('media_type', params.media_type);
    if (params.game) qs.set('game', params.game);
    if (params.keyword) qs.set('keyword', params.keyword);
    if (params.album_id) qs.set('album_id', params.album_id);
    if (params.favorites_only) qs.set('favorites_only', 'true');
    if (params.search) qs.set('search', params.search);
    if (params.sort) qs.set('sort', params.sort);
    return await request<MediaListResponse>(`/api/media?${qs.toString()}`);
  },

  async getMediaDetail(id: string): Promise<MediaDetailResponse> {
    return await request<MediaDetailResponse>(`/api/media/${id}`);
  },

  async updateMedia(
    id: string,
    payload: { title?: string; game_name?: string },
  ): Promise<MediaItem> {
    return await request<MediaItem>(`/api/media/${id}`, {
      method: 'PATCH',
      body: JSON.stringify(payload),
    });
  },

  async deleteMedia(id: string): Promise<void> {
    await request(`/api/media/${id}`, { method: 'DELETE' });
  },

  deleteMediaKeepalive(id: string): void {
    const headers = new Headers();
    if (isTauri() && desktopToken) {
      headers.set('Authorization', `Bearer ${desktopToken}`);
    }
    fetch(`${getApiBaseUrl()}/api/media/${id}`, {
      method: 'DELETE',
      headers,
      credentials: isTauri() ? 'omit' : 'include',
      keepalive: true,
    }).catch(() => {});
  },

  async toggleFavorite(id: string): Promise<boolean> {
    const res = await request<{ is_favorite: boolean }>(`/api/media/${id}/favorite`, {
      method: 'POST',
    });
    return res.is_favorite;
  },

  async assignAlbums(mediaId: string, albumIds: string[]): Promise<void> {
    await request(`/api/media/${mediaId}/albums`, {
      method: 'PUT',
      body: JSON.stringify({ album_ids: albumIds }),
    });
  },

  async toggleReaction(mediaId: string, emoji: string): Promise<ReactionSummary[]> {
    const res = await request<{ reactions: ReactionSummary[] }>(`/api/media/${mediaId}/reactions`, {
      method: 'POST',
      body: JSON.stringify({ emoji }),
    });
    return res.reactions;
  },

  async addComment(mediaId: string, body: string): Promise<Comment> {
    return await request<Comment>(`/api/media/${mediaId}/comments`, {
      method: 'POST',
      body: JSON.stringify({ body }),
    });
  },

  async deleteComment(commentId: string): Promise<void> {
    await request(`/api/comments/${commentId}`, { method: 'DELETE' });
  },

  async createShareLink(mediaId: string): Promise<ShareLink | null> {
    const res = await request<{ share: ShareLink | null }>(`/api/media/${mediaId}/share`, {
      method: 'POST',
    });
    return res.share;
  },

  async revokeShareLink(mediaId: string): Promise<void> {
    await request(`/api/media/${mediaId}/share`, { method: 'DELETE' });
  },

  async createAlbum(name: string): Promise<Album> {
    return await request<Album>('/api/albums', {
      method: 'POST',
      body: JSON.stringify({ name }),
    });
  },

  async renameAlbum(id: string, name: string): Promise<void> {
    await request(`/api/albums/${id}`, {
      method: 'PATCH',
      body: JSON.stringify({ name }),
    });
  },

  async deleteAlbum(id: string): Promise<void> {
    await request(`/api/albums/${id}`, { method: 'DELETE' });
  },

  async createKeyword(label: string): Promise<KeywordTag> {
    return await request<KeywordTag>('/api/keywords', {
      method: 'POST',
      body: JSON.stringify({ label }),
    });
  },

  async renameKeyword(id: string, label: string): Promise<KeywordTag> {
    return await request<KeywordTag>(`/api/keywords/${id}`, {
      method: 'PATCH',
      body: JSON.stringify({ label }),
    });
  },

  async deleteKeyword(id: string): Promise<void> {
    await request(`/api/keywords/${id}`, { method: 'DELETE' });
  },
};
