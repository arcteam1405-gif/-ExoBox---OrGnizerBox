import type {
  LibraryHealthFile,
  LibraryHealthRecord,
  LibraryHealthRun,
  LibraryHealthSummary,
} from '../../lib/desktop/types';
import { isSeriesLike } from '../../lib/desktop/mediaKind';

export type HealthFilterKey =
  | 'all'
  | 'issues'
  | 'healthy'
  | 'missing'
  | 'offline'
  | 'permission_denied'
  | 'path_changed'
  | 'corrupt'
  | 'unknown'
  | 'pending_verification';

export const HEALTH_STATUSES = [
  'healthy',
  'missing',
  'offline',
  'permission_denied',
  'path_changed',
  'corrupt',
  'unknown',
  'pending_verification',
] as const;

export const HEALTH_STATUS_LABELS: Record<string, string> = {
  healthy: 'سالم',
  missing: 'مفقود',
  offline: 'آفلاین',
  permission_denied: 'بدون دسترسی',
  path_changed: 'مسیر تغییرکرده',
  corrupt: 'ناسالم',
  unknown: 'نامشخص',
  pending_verification: 'بررسی‌نشده',
};

export const HEALTH_STATUS_TONES: Record<string, string> = {
  healthy: 'exo-badge-success',
  missing: 'exo-badge-danger',
  offline: 'exo-badge-warning',
  permission_denied: 'exo-badge-warning',
  path_changed: 'exo-badge-accent',
  corrupt: 'exo-badge-danger',
  unknown: 'exo-badge-neutral',
  pending_verification: 'exo-badge-neutral',
};

export const RUN_STATUS_LABELS: Record<string, string> = {
  running: 'در حال اجرا',
  completed: 'کامل‌شده',
  cancelled: 'متوقف‌شده',
  interrupted: 'قطع‌شده',
  failed: 'ناموفق',
};

export const RECOVERY_STATE_LABELS: Record<string, string> = {
  none: '—',
  reconnected: 'اتصال مجدد خودکار',
  needs_review: 'نیاز به بازبینی دستی',
  restored: 'بازگشته در همان مسیر',
  manual_confirmed: 'تأیید دستی مسیر',
};

export const CONTAINER_SIGNATURE_LABELS: Record<string, string> = {
  matroska: 'Matroska / WebM',
  mp4: 'MP4 / MOV',
  avi: 'AVI',
  flv: 'FLV',
  asf: 'ASF / WMV',
  mpeg_ts: 'MPEG-TS',
  mpeg_ps: 'MPEG-PS',
  directory: 'پوشه',
  empty: 'خالی',
  unreadable: 'خوانده نشد',
  unknown: 'نامشخص (سرآیند شناخته نشد)',
};

export function containerSignatureLabel(signature: string): string {
  return CONTAINER_SIGNATURE_LABELS[signature] || signature || '—';
}

export function sizeMatchLabel(matches: boolean | null | undefined): string {
  if (matches === null || matches === undefined) return 'نامشخص';
  return matches ? 'یکسان' : 'متفاوت';
}

export function streamDecodableLabel(value: string): string {
  if (value === 'not_checked' || !value) return 'بررسی‌نشده (خارج از محدوده Phase 1)';
  if (value === 'not_applicable') return 'موضوعیت ندارد (پوشه)';
  return value;
}

export const HEALTH_FILTER_LABELS: Record<HealthFilterKey, string> = {
  all: 'همه',
  issues: 'دارای مشکل',
  healthy: 'سالم',
  missing: 'مفقود',
  offline: 'آفلاین',
  permission_denied: 'بدون دسترسی',
  path_changed: 'مسیر تغییرکرده',
  corrupt: 'ناسالم',
  unknown: 'نامشخص',
  pending_verification: 'بررسی‌نشده',
};

export function healthStatusLabel(status: string): string {
  return HEALTH_STATUS_LABELS[status] || status || 'نامشخص';
}

export function healthStatusTone(status: string): string {
  return HEALTH_STATUS_TONES[status] || 'exo-badge-neutral';
}

export function runStatusLabel(status: string): string {
  return RUN_STATUS_LABELS[status] || status || '—';
}

export function recoveryStateLabel(state: string): string {
  return RECOVERY_STATE_LABELS[state] || state || '—';
}

export function formatHealthBytes(bytes: number | null | undefined): string {
  if (bytes === null || bytes === undefined || !Number.isFinite(bytes) || bytes < 0) return '—';
  if (bytes === 0) return '۰ بایت';
  const units = ['بایت', 'کیلوبایت', 'مگابایت', 'گیگابایت', 'ترابایت'];
  let value = bytes;
  let index = 0;
  while (value >= 1024 && index < units.length - 1) {
    value /= 1024;
    index += 1;
  }
  return `${value.toLocaleString('fa-IR', { maximumFractionDigits: index === 0 ? 0 : 2 })} ${units[index]}`;
}

export function formatHealthTime(ms: number | null | undefined): string {
  if (!ms) return '—';
  try {
    return new Date(ms).toLocaleString('fa-IR', {
      year: 'numeric',
      month: '2-digit',
      day: '2-digit',
      hour: '2-digit',
      minute: '2-digit',
    });
  } catch {
    return '—';
  }
}

export function healthErrorText(error: unknown, fallback: string): string {
  if (error instanceof Error && error.message.trim()) return error.message;
  if (typeof error === 'string' && error.trim()) return error;
  return fallback;
}

export function isTerminalRun(run: LibraryHealthRun | null | undefined): boolean {
  if (!run) return false;
  return ['completed', 'cancelled', 'interrupted', 'failed'].includes(run.status);
}

export function isActiveRun(run: LibraryHealthRun | null | undefined): boolean {
  return !!run && run.status === 'running';
}

export function computeRunProgress(run: LibraryHealthRun | null | undefined): {
  percent: number;
  checked: number;
  total: number;
  label: string;
} {
  if (!run) return { percent: 0, checked: 0, total: 0, label: '' };
  const total = Math.max(0, run.recordsTotal);
  const checked = Math.max(0, Math.min(run.recordsChecked, total || run.recordsChecked));
  const percent =
    total > 0 ? Math.max(0, Math.min(100, Math.round((checked / total) * 100))) : run.status === 'completed' ? 100 : 0;
  return {
    percent,
    checked,
    total,
    label: `${checked.toLocaleString('fa-IR')} از ${total.toLocaleString('fa-IR')} رکورد`,
  };
}

export function isIssueStatus(status: string): boolean {
  return status !== 'healthy' && status !== 'pending_verification';
}

export function countRecordsByFilter(records: LibraryHealthRecord[]): Record<HealthFilterKey, number> {
  const counts: Record<HealthFilterKey, number> = {
    all: records.length,
    issues: 0,
    healthy: 0,
    missing: 0,
    offline: 0,
    permission_denied: 0,
    path_changed: 0,
    corrupt: 0,
    unknown: 0,
    pending_verification: 0,
  };
  for (const record of records) {
    if (isIssueStatus(record.status)) counts.issues += 1;
    const key = record.status as HealthFilterKey;
    if (key in counts) counts[key] += 1;
  }
  return counts;
}

export function filterHealthRecords(
  records: LibraryHealthRecord[],
  filter: HealthFilterKey,
  search: string
): LibraryHealthRecord[] {
  const query = search.trim().toLowerCase();
  return records.filter((record) => {
    if (filter === 'issues' && !isIssueStatus(record.status)) return false;
    if (filter !== 'all' && filter !== 'issues' && record.status !== filter) return false;
    if (!query) return true;
    if (record.title.toLowerCase().includes(query)) return true;
    if (record.mediaId.toLowerCase().includes(query)) return true;
    return record.files.some(
      (file) =>
        file.expectedPath.toLowerCase().includes(query) ||
        (file.resolvedPath || '').toLowerCase().includes(query) ||
        file.fileName.toLowerCase().includes(query)
    );
  });
}

export function countRecordFileStatuses(record: LibraryHealthRecord): Record<string, number> {
  const counts: Record<string, number> = {
    healthy: record.filesHealthy,
    missing: record.filesMissing,
    offline: record.filesOffline,
    permission_denied: record.filesPermissionDenied,
    path_changed: record.filesPathChanged,
    corrupt: record.filesCorrupt,
    unknown: record.filesUnknown,
    pending_verification: record.filesPending,
  };
  return Object.fromEntries(Object.entries(counts).filter(([, value]) => value > 0));
}

export function summaryCards(summary: LibraryHealthSummary): Array<{
  key: string;
  label: string;
  value: number;
  tone: string;
}> {
  return [
    { key: 'records', label: 'رکوردهای کتابخانه', value: summary.recordsTotal, tone: 'exo-badge-neutral' },
    { key: 'healthy', label: 'فایل سالم', value: summary.healthyFiles, tone: 'exo-badge-success' },
    { key: 'missing', label: 'مفقود', value: summary.missingFiles, tone: 'exo-badge-danger' },
    { key: 'offline', label: 'آفلاین', value: summary.offlineFiles, tone: 'exo-badge-warning' },
    { key: 'permission', label: 'بدون دسترسی', value: summary.permissionDeniedFiles, tone: 'exo-badge-warning' },
    { key: 'changed', label: 'مسیر تغییرکرده', value: summary.pathChangedFiles, tone: 'exo-badge-accent' },
    { key: 'unknown', label: 'نامشخص', value: summary.unknownFiles, tone: 'exo-badge-neutral' },
    { key: 'corrupt', label: 'ناسالم', value: summary.corruptFiles, tone: 'exo-badge-danger' },
    { key: 'pending', label: 'بررسی‌نشده', value: summary.pendingFiles, tone: 'exo-badge-neutral' },
  ];
}

export function fileDisplayPath(file: LibraryHealthFile): string {
  return file.resolvedPath && file.resolvedPath !== file.expectedPath
    ? `${file.expectedPath} ← ${file.resolvedPath}`
    : file.expectedPath;
}

export function recordTypeLabel(record: LibraryHealthRecord): string {
  if (record.mediaRole === 'episode' || isSeriesLike(record)) {
    if (record.seasonNumber !== null || record.episodeNumber !== null) {
      const season = record.seasonNumber !== null ? `S${String(record.seasonNumber).padStart(2, '0')}` : '';
      const episode = record.episodeNumber !== null ? `E${String(record.episodeNumber).padStart(2, '0')}` : '';
      return `سریال ${season}${episode}`.trim();
    }
    return 'سریال';
  }
  if (record.mediaType === 'animation') return 'انیمیشن';
  return 'فیلم';
}
