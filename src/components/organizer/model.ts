import type {
  OrganizerIdentifyResult,
  OrganizerIdentifiedTitle,
  OrganizerScannedFile,
} from '../../lib/desktop/types';
import type { MediaItem } from '../../types/media';

export type OrganizerSection = 'dashboard' | 'scan' | 'review' | 'versions' | 'preview' | 'report';

export type Classification =
  | 'identified'
  | 'multiple_matches'
  | 'needs_review'
  | 'unknown'
  | 'pending'
  | 'technical_error'
  | 'already_organized'
  | 'ignored';

export interface Decision {
  action: 'confirm' | 'reject' | 'ignore';
  title?: OrganizerIdentifiedTitle;
  at: number;
  manual?: boolean;
}

export interface OrganizerRawEntry {
  file: OrganizerScannedFile;
  result: OrganizerIdentifyResult | null;
  error: string | null;
  decision: Decision | null;
  queuedJobId: string | null;
  queueError: string | null;
}

export interface Entry extends OrganizerRawEntry {
  status: Classification;
  chosen: OrganizerIdentifiedTitle | null;
  confidence: number;
}

export type AudioKind = 'dubbed' | 'sub' | 'original';

export interface VersionItem {
  entry: Entry;
  quality: number | null;
  audio: AudioKind;
  season: number | null;
  episode: number | null;
  duplicate: boolean;
}

export interface VersionGroup {
  key: string;
  title: OrganizerIdentifiedTitle;
  season: number | null;
  episode: number | null;
  items: VersionItem[];
  qualities: number[];
  audios: AudioKind[];
  hasDuplicates: boolean;
}

export const STATUS_LABELS: Record<Classification, string> = {
  identified: 'شناسایی‌شده',
  multiple_matches: 'چند تطبیق',
  needs_review: 'نیازمند بازبینی',
  unknown: 'بدون تطبیق',
  pending: 'در انتظار شناسایی',
  technical_error: 'خطای فنی',
  already_organized: 'مرتب‌شده',
  ignored: 'نادیده‌گرفته',
};

export const STATUS_TONES: Record<Classification, string> = {
  identified: 'exo-badge-success',
  multiple_matches: 'exo-badge-warning',
  needs_review: 'exo-badge-warning',
  unknown: 'exo-badge',
  pending: 'exo-badge',
  technical_error: 'exo-badge-danger',
  already_organized: 'exo-badge-accent',
  ignored: 'exo-badge',
};

export const AUDIO_LABELS: Record<AudioKind, string> = {
  dubbed: 'دوبله / دوزبانه',
  sub: 'زیرنویس چسبیده',
  original: 'زبان اصلی / نامشخص',
};

export const MATCH_METHOD_LABELS: Record<string, string> = {
  imdb_id: 'شناسه IMDb',
  tmdb_id: 'شناسه TMDb',
  filename: 'نام فایل ریلیز',
  title_en_norm: 'عنوان انگلیسی (دقیق)',
  title_en: 'عنوان انگلیسی',
  title_fa: 'عنوان فارسی',
  aka: 'عنوان جایگزین',
  aka_compact: 'عنوان جایگزین',
  title_en_compact: 'عنوان انگلیسی',
  title_fa_compact: 'عنوان فارسی',
  fts_candidate: 'جستجوی متنی',
  manual: 'انتخاب دستی شما',
};

export const SEARCH_SECTIONS: Array<{ id: OrganizerSection; label: string }> = [
  { id: 'dashboard', label: 'داشبورد' },
  { id: 'scan', label: 'اسکن منابع' },
  { id: 'review', label: 'شناسایی و تطبیق' },
  { id: 'versions', label: 'مدیریت نسخه‌ها' },
  { id: 'preview', label: 'پیش‌نمایش' },
  { id: 'report', label: 'اجرا و گزارش' },
];

export function normalizePath(value: string): string {
  return value.replace(/\\/g, '/').replace(/\/+$/, '').toLowerCase();
}

export function humanBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '۰';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value.toFixed(value >= 100 || unit === 0 ? 0 : 1)} ${units[unit]}`;
}

export function hashPath(value: string): string {
  let hash = 2166136261;
  const normalized = normalizePath(value);
  for (let i = 0; i < normalized.length; i += 1) {
    hash ^= normalized.charCodeAt(i);
    hash = Math.imul(hash, 16777619);
  }
  return (hash >>> 0).toString(36);
}

export function mediaIdForPath(path: string): string {
  return `org-${hashPath(path)}`;
}

export function dirNameOf(path: string): string {
  const normalized = path.replace(/\\/g, '/');
  const index = normalized.lastIndexOf('/');
  return index > 0 ? normalized.slice(0, index) : normalized;
}

/** Fill fields that older persisted records may not have. */
export function normalizeTitle(title: OrganizerIdentifiedTitle): OrganizerIdentifiedTitle {
  return {
    ...title,
    aka: title.aka ?? [],
    genres: title.genres ?? [],
    countries: title.countries ?? [],
    seasons: title.seasons ?? [],
    directors: title.directors ?? [],
    cast: title.cast ?? [],
    synopsisFull: title.synopsisFull ?? '',
    bannerPath: title.bannerPath ?? null,
    versions: title.versions ?? [],
    qualities: title.qualities ?? [],
  };
}

export function parseTech(
  fileName: string,
  result: OrganizerIdentifyResult | null
): { quality: number | null; audio: AudioKind; season: number | null; episode: number | null } {
  const lower = fileName.toLowerCase();
  let quality: number | null = null;
  if (/(2160p|\b4k\b)/i.test(lower)) quality = 2160;
  else if (/1080p/i.test(lower)) quality = 1080;
  else if (/720p/i.test(lower)) quality = 720;
  else if (/480p/i.test(lower)) quality = 480;
  let audio: AudioKind = 'original';
  if (/(dubbed|dual|دوبله|dublaj)/i.test(lower)) audio = 'dubbed';
  else if (/(hardsub|zirnevis|زیرنویس|\.sub\.|\bsub\b|subbed)/i.test(lower)) audio = 'sub';
  let season = result?.parsedSeason ?? null;
  let episode = result?.parsedEpisode ?? null;
  const match = lower.match(/s(\d{1,2})e(\d{1,3})/);
  if (match) {
    if (season === null) season = Number(match[1]);
    if (episode === null) episode = Number(match[2]);
  }
  return { quality, audio, season, episode };
}

export function isAlreadyOrganized(file: OrganizerScannedFile, library: MediaItem[]): boolean {
  const target = normalizePath(file.path);
  return library.some((item) => {
    if (item.organizationStatus !== 'moved') return false;
    const candidates = [item.mediaFiles?.primaryFilePath, item.sourcePath, item.targetFolderPath];
    return candidates.some((value) => value && normalizePath(value) === target);
  });
}

export function resolveEntry(
  raw: OrganizerRawEntry,
  library: MediaItem[]
): { status: Classification; chosen: OrganizerIdentifiedTitle | null; confidence: number } {
  const decision = raw.decision;
  if (decision?.action === 'confirm' && decision.title) {
    return { status: 'identified', chosen: normalizeTitle(decision.title), confidence: 1 };
  }
  if (decision?.action === 'ignore') {
    return { status: 'ignored', chosen: null, confidence: 0 };
  }
  if (decision?.action === 'reject') {
    return { status: 'needs_review', chosen: null, confidence: raw.result?.confidence ?? 0 };
  }
  if (raw.error) return { status: 'technical_error', chosen: null, confidence: 0 };
  if (isAlreadyOrganized(raw.file, library)) {
    return { status: 'already_organized', chosen: null, confidence: 0 };
  }
  const result = raw.result;
  if (!result) return { status: 'pending', chosen: null, confidence: 0 };
  if (result.state === 'matched' && result.title) {
    return {
      status: 'identified',
      chosen: normalizeTitle(result.title),
      confidence: result.confidence,
    };
  }
  if (result.state === 'needs_review') {
    return {
      status: result.candidates.length > 1 ? 'multiple_matches' : 'needs_review',
      chosen: null,
      confidence: result.confidence,
    };
  }
  if (result.state === 'unmatched') return { status: 'unknown', chosen: null, confidence: 0 };
  return { status: 'technical_error', chosen: null, confidence: 0 };
}

export function titleIsInLibrary(title: OrganizerIdentifiedTitle | null, library: MediaItem[]): boolean {
  if (!title) return false;
  const names = [title.titleFa, title.titleEn]
    .map((value) => value.trim().toLowerCase())
    .filter(Boolean);
  return library.some((item) => {
    const itemNames = [item.title, item.originalTitle ?? '']
      .map((value) => value.trim().toLowerCase())
      .filter(Boolean);
    return itemNames.some((name) => names.includes(name));
  });
}

export function buildMediaItem(
  entry: Entry,
  driveId: string | null,
  order: number
): MediaItem | null {
  const title = entry.chosen;
  if (!title) return null;
  const isSeries = title.kind === 'series';
  return {
    id: mediaIdForPath(entry.file.path),
    mediaType: isSeries ? 'series' : 'movie',
    title: title.titleFa || title.titleEn || entry.file.fileName,
    originalTitle: title.titleEn || title.titleFa || undefined,
    year: title.year ?? null,
    rating: title.imdbRating ?? 0,
    director: (title.directors ?? []).join('، '),
    cast: (title.cast ?? []).map((name) => ({ name })),
    genres: title.genres,
    countries: title.countries,
    overview: title.synopsisShort || title.synopsisFull || '',
    posterUrl: '',
    trailerUrl: '',
    folderName: entry.file.fileName,
    mediaFiles: {
      primaryFileName: entry.file.fileName,
      totalSizeBytes: entry.file.sizeBytes,
      format: entry.file.fileName.split('.').pop()?.toLowerCase(),
      sourcePathHint: entry.file.path,
      posterPath: title.posterPath || undefined,
    },
    sourcePath: entry.file.path,
    driveId,
    organizationStatus: 'ready',
    customOrder: order,
    createdAt: Date.now(),
    runtime: null,
    seasonsCount: isSeries ? title.latestSeason ?? null : null,
    episodesCount: isSeries ? title.latestEpisode ?? null : null,
  };
}

export function analyzeVersions(entries: Entry[]): {
  groups: VersionGroup[];
  duplicateCount: number;
} {
  const map = new Map<string, VersionGroup>();
  for (const entry of entries) {
    if (!entry.chosen) continue;
    if (entry.status === 'ignored') continue;
    const tech = parseTech(entry.file.fileName, entry.result);
    const key = `${entry.chosen.id}|${tech.season ?? ''}|${tech.episode ?? ''}`;
    let group = map.get(key);
    if (!group) {
      group = {
        key,
        title: entry.chosen,
        season: tech.season,
        episode: tech.episode,
        items: [],
        qualities: [],
        audios: [],
        hasDuplicates: false,
      };
      map.set(key, group);
    }
    group.items.push({
      entry,
      quality: tech.quality,
      audio: tech.audio,
      season: tech.season,
      episode: tech.episode,
      duplicate: false,
    });
    if (tech.quality && !group.qualities.includes(tech.quality)) group.qualities.push(tech.quality);
    if (!group.audios.includes(tech.audio)) group.audios.push(tech.audio);
  }
  let duplicateCount = 0;
  const groups = Array.from(map.values());
  for (const group of groups) {
    const seen = new Map<string, number>();
    for (const item of group.items) {
      const signature = `${item.quality ?? 'unknown'}|${item.audio}`;
      const count = (seen.get(signature) ?? 0) + 1;
      seen.set(signature, count);
      if (count > 1) {
        item.duplicate = true;
        group.hasDuplicates = true;
        duplicateCount += 1;
      }
    }
    group.qualities.sort((left, right) => right - left);
    group.items.sort((left, right) => (right.quality ?? 0) - (left.quality ?? 0));
  }
  groups.sort((left, right) => {
    const leftPending = left.items.some((item) => !item.entry.queuedJobId) ? 0 : 1;
    const rightPending = right.items.some((item) => !item.entry.queuedJobId) ? 0 : 1;
    if (leftPending !== rightPending) return leftPending - rightPending;
    return (left.title.titleFa || left.title.titleEn).localeCompare(
      right.title.titleFa || right.title.titleEn,
      'fa'
    );
  });
  return { groups, duplicateCount };
}
