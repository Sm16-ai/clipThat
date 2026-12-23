const TIMEZONE_STORAGE_KEY = 'clipthat_timezone';

export const COMMON_TIMEZONES: Array<{ value: string; label: string }> = [
  { value: 'auto', label: 'Automatique (système / navigateur)' },
  { value: 'Europe/Zurich', label: 'Europe/Zurich (Suisse)' },
  { value: 'Europe/Paris', label: 'Europe/Paris (France)' },
  { value: 'Europe/Brussels', label: 'Europe/Brussels (Belgique)' },
  { value: 'Europe/London', label: 'Europe/London (UK)' },
  { value: 'UTC', label: 'UTC' },
  { value: 'America/New_York', label: 'America/New_York (EST/EDT)' },
  { value: 'America/Toronto', label: 'America/Toronto (Canada Est)' },
  { value: 'America/Los_Angeles', label: 'America/Los_Angeles (PST/PDT)' },
  { value: 'Asia/Tokyo', label: 'Asia/Tokyo (Japon)' },
];

let activeTimeZoneSetting: string = (() => {
  try {
    return window.localStorage.getItem(TIMEZONE_STORAGE_KEY) || 'auto';
  } catch {
    return 'auto';
  }
})();

export function getStoredTimeZone(): string {
  return activeTimeZoneSetting || 'auto';
}

export function setStoredTimeZone(tz: string): void {
  const clean = tz?.trim() || 'auto';
  activeTimeZoneSetting = clean;
  try {
    window.localStorage.setItem(TIMEZONE_STORAGE_KEY, clean);
  } catch {
    // ignore storage errors
  }
}

export function getResolvedTimeZone(tz?: string): string {
  const raw = (tz ?? activeTimeZoneSetting ?? 'auto').trim();
  if (!raw || raw.toLowerCase() === 'auto') {
    try {
      return Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC';
    } catch {
      return 'UTC';
    }
  }
  return raw;
}

/**
 * Parses an ISO-8601 timestamp from SQLite/API strictly as UTC.
 * Legacy rows stored without a `Z` or `±HH:MM` offset are treated as UTC automatically.
 */
export function parseUtcDate(iso: string): Date {
  if (!iso) return new Date(NaN);
  const trimmed = iso.trim();
  if (!trimmed) return new Date(NaN);

  const hasZone = /([zZ]|[+-]\d{2}:?\d{2})$/.test(trimmed);
  const normalized = hasZone
    ? trimmed
    : `${trimmed.replace(' ', 'T')}Z`;
  return new Date(normalized);
}

export function formatDurationMs(ms: number | null): string {
  if (ms === null || ms < 0) return '0:00';
  const totalSec = Math.round(ms / 1000);
  const mins = Math.floor(totalSec / 60);
  const secs = totalSec % 60;
  return `${mins}:${secs.toString().padStart(2, '0')}`;
}

export function formatSeconds(sec: number): string {
  const s = Math.max(0, Math.floor(sec));
  const mins = Math.floor(s / 60);
  const rem = s % 60;
  return `${mins}:${rem.toString().padStart(2, '0')}`;
}

export function formatBytes(bytes: number): string {
  if (bytes <= 0) return '0 Mo';
  const tb = 1024 ** 4;
  const gb = 1024 ** 3;
  const mb = 1024 ** 2;
  if (bytes >= tb) return `${(bytes / tb).toFixed(2)} To`;
  if (bytes >= gb) return `${(bytes / gb).toFixed(1)} Go`;
  return `${(bytes / mb).toFixed(1)} Mo`;
}

export function formatSpeedBps(bps: number): string {
  if (!Number.isFinite(bps) || bps <= 0) return '0 Ko/s';
  const mib = 1024 * 1024;
  if (bps >= mib) {
    return `${(bps / mib).toFixed(2)} Mo/s`;
  }
  return `${Math.max(1, Math.round(bps / 1024))} Ko/s`;
}

export function formatShortDate(iso: string, tz?: string): string {
  const d = parseUtcDate(iso);
  if (Number.isNaN(d.getTime())) return '';
  try {
    return d.toLocaleDateString('fr-FR', {
      timeZone: getResolvedTimeZone(tz),
      day: 'numeric',
      month: 'short',
      year: 'numeric',
    });
  } catch {
    return d.toLocaleDateString('fr-FR', {
      day: 'numeric',
      month: 'short',
      year: 'numeric',
    });
  }
}

export function formatTimestamp(iso: string, tz?: string): string {
  const d = parseUtcDate(iso);
  if (Number.isNaN(d.getTime())) return '';
  try {
    return d.toLocaleString('fr-FR', {
      timeZone: getResolvedTimeZone(tz),
      day: 'numeric',
      month: 'short',
      hour: '2-digit',
      minute: '2-digit',
    });
  } catch {
    return d.toLocaleString('fr-FR', {
      day: 'numeric',
      month: 'short',
      hour: '2-digit',
      minute: '2-digit',
    });
  }
}

function getYmdInTimeZone(date: Date, timeZone: string): { year: number; month: number; day: number } {
  try {
    const parts = new Intl.DateTimeFormat('en-CA', {
      timeZone,
      year: 'numeric',
      month: '2-digit',
      day: '2-digit',
    }).formatToParts(date);
    const year = Number(parts.find((p) => p.type === 'year')?.value ?? date.getFullYear());
    const month = Number(parts.find((p) => p.type === 'month')?.value ?? date.getMonth() + 1);
    const day = Number(parts.find((p) => p.type === 'day')?.value ?? date.getDate());
    return { year, month, day };
  } catch {
    return { year: date.getFullYear(), month: date.getMonth() + 1, day: date.getDate() };
  }
}

export function getDateGroupKey(iso: string, tz?: string): string {
  const d = parseUtcDate(iso);
  if (Number.isNaN(d.getTime())) return 'unknown';
  const { year, month, day } = getYmdInTimeZone(d, getResolvedTimeZone(tz));
  return `${year}-${String(month).padStart(2, '0')}-${String(day).padStart(2, '0')}`;
}

export function formatDateSeparatorLabel(iso: string, tz?: string): string {
  const d = parseUtcDate(iso);
  if (Number.isNaN(d.getTime())) return 'Date inconnue';

  const resolvedTz = getResolvedTimeZone(tz);
  const nowYmd = getYmdInTimeZone(new Date(), resolvedTz);
  const targetYmd = getYmdInTimeZone(d, resolvedTz);

  const todayUtc = Date.UTC(nowYmd.year, nowYmd.month - 1, nowYmd.day);
  const targetUtc = Date.UTC(targetYmd.year, targetYmd.month - 1, targetYmd.day);
  const diffDays = Math.round((todayUtc - targetUtc) / 86_400_000);

  if (diffDays === 0) return "Aujourd'hui";
  if (diffDays === 1) return 'Hier';
  try {
    return d.toLocaleDateString('fr-FR', {
      timeZone: resolvedTz,
      day: 'numeric',
      month: 'long',
      year: 'numeric',
    });
  } catch {
    return d.toLocaleDateString('fr-FR', {
      day: 'numeric',
      month: 'long',
      year: 'numeric',
    });
  }
}
