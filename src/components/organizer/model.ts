import type {
  OrganizerFolderGroup,
  OrganizerIdentifyResult,
  OrganizerIdentifiedTitle,
  OrganizerScannedFile,
  PathStatus,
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
  season?: number | null;
  episode?: number | null;
  mediaRole?: string;
  /** Legacy group manual membership: move a file to another group. */
  groupKey?: string | null;
  groupTitle?: string | null;
  /** Remove a file from its folder group (kept in the review list). */
  removedFromGroup?: boolean;
  /** Keep the file without an episode number (never fabricated). */
  keepUnnumbered?: boolean;
}

/** Persistent manual override for a folder/series group (organizer_state.json). */
export interface ManualGroupOverride {
  title?: string;
  jalaliYear?: number | null;
  confirmed?: boolean;
  ignored?: boolean;
  updatedAt: number;
}

export type ManualGroupMap = Record<string, ManualGroupOverride>;

/** Merge a new manual decision over the existing one without losing fields. */
export function mergeDecision(current: Decision | null, patch: Partial<Decision>): Decision {
  return {
    action: current?.action ?? 'confirm',
    ...(current ?? {}),
    ...patch,
    at: patch.at ?? Date.now(),
    manual: patch.manual ?? current?.manual ?? true,
  };
}

/** Validate manual season/episode inputs; empty means unknown (null). */
export function validateSeasonEpisode(
  seasonText: string,
  episodeText: string
): { ok: boolean; season: number | null; episode: number | null; error: string | null } {
  const seasonClean = latinDigits(seasonText).trim();
  const episodeClean = latinDigits(episodeText).trim();
  if (seasonClean && !/^\d{1,2}$/.test(seasonClean)) {
    return { ok: false, season: null, episode: null, error: 'شماره فصل باید عددی بین ۱ تا ۹۹ باشد.' };
  }
  if (episodeClean && !/^\d{1,3}$/.test(episodeClean)) {
    return { ok: false, season: null, episode: null, error: 'شماره قسمت باید عددی بین ۱ تا ۹۹۹ باشد.' };
  }
  const season = seasonClean ? Number(seasonClean) : null;
  const episode = episodeClean ? Number(episodeClean) : null;
  if (episode !== null && episode < 1) {
    return { ok: false, season: null, episode: null, error: 'شماره قسمت باید بزرگ‌تر از صفر باشد.' };
  }
  return { ok: true, season, episode, error: null };
}

export interface OrganizerRawEntry {
  file: OrganizerScannedFile;
  result: OrganizerIdentifyResult | null;
  error: string | null;
  decision: Decision | null;
  queuedJobId: string | null;
  queueError: string | null;
}

export type PathFileState =
  | 'available'
  | 'missing'
  | 'offline'
  | 'permission_denied'
  | 'unknown';

export const PATH_STATE_LABELS: Record<PathFileState, string> = {
  available: 'مسیر در دسترس',
  missing: 'فایل پیدا نشد',
  offline: 'درایو آفلاین',
  permission_denied: 'بدون دسترسی',
  unknown: 'وضعیت نامشخص',
};

export const PATH_STATE_TONES: Record<PathFileState, string> = {
  available: 'exo-badge-success',
  missing: 'exo-badge-warning',
  offline: 'exo-badge-warning',
  permission_denied: 'exo-badge-danger',
  unknown: 'exo-badge',
};

export const PATH_STATE_HINTS: Record<PathFileState, string> = {
  available: 'فایل روی دیسک موجود است.',
  missing: 'فایل یا پوشه والد روی دیسک پیدا نشد.',
  offline: 'درایو یا هارد در دسترس نیست (آفلاین یا جدا شده).',
  permission_denied: 'دسترسی به فایل یا پوشه مجاز نیست.',
  unknown: 'وضعیت واقعی مسیر هنوز بررسی نشده یا قابل تشخیص نیست.',
};

/** Convert the backend PathStatus into the stable file availability state. */
export function fileStateFromStatus(status: PathStatus | null | undefined): PathFileState {
  if (!status) return 'unknown';
  if (status.exists || status.state === 'available' || status.state === 'ok') return 'available';
  switch (status.state) {
    case 'offline':
      return 'offline';
    case 'missing':
      return 'missing';
    case 'permission_denied':
      return 'permission_denied';
    default:
      return 'unknown';
  }
}

export interface TransferGateRow {
  path: string;
  expectedSize: number;
}

export interface TransferGateIssue {
  path: string;
  state: PathFileState;
  message: string;
}

export interface TransferGateResult {
  ok: boolean;
  issues: TransferGateIssue[];
  statusMap: Record<string, PathStatus>;
}

/**
 * Group transfer guard: every source file must exist with the expected size.
 * If even one row fails, the whole group must stop before any queue write.
 */
export function evaluateTransferGate(
  rows: TransferGateRow[],
  statuses: PathStatus[]
): TransferGateResult {
  const statusMap: Record<string, PathStatus> = {};
  for (const status of statuses) statusMap[normalizePath(status.path)] = status;
  const issues: TransferGateIssue[] = [];
  for (const row of rows) {
    const status = statusMap[normalizePath(row.path)];
    const state = fileStateFromStatus(status);
    if (!status || state !== 'available') {
      issues.push({
        path: row.path,
        state,
        message: status?.message || PATH_STATE_HINTS[state],
      });
      continue;
    }
    if (!status.isFile) {
      issues.push({
        path: row.path,
        state,
        message: 'مسیر ثبت‌شده یک فایل نیست.',
      });
      continue;
    }
    if (
      row.expectedSize > 0 &&
      typeof status.sizeBytes === 'number' &&
      status.sizeBytes !== row.expectedSize
    ) {
      issues.push({
        path: row.path,
        state,
        message: `حجم فایل با زمان اسکن فرق دارد (ثبت‌شده: ${row.expectedSize}، فعلی: ${status.sizeBytes}).`,
      });
    }
  }
  return { ok: issues.length === 0, issues, statusMap };
}

export interface Entry extends OrganizerRawEntry {
  status: Classification;
  chosen: OrganizerIdentifiedTitle | null;
  confidence: number;
  /** Real file availability; computed separately from title identification. */
  fileState: PathFileState;
  fileMessage: string;
  pathStatus: PathStatus | null;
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

const PERSIAN_NUMBERS: Record<string, number> = {
  اول: 1,
  نخست: 1,
  دوم: 2,
  سوم: 3,
  چهارم: 4,
  پنجم: 5,
  ششم: 6,
  هفتم: 7,
  هشتم: 8,
  نهم: 9,
  دهم: 10,
  یازدهم: 11,
  دوازدهم: 12,
  سیزدهم: 13,
  چهاردهم: 14,
  پانزدهم: 15,
  شانزدهم: 16,
  هفدهم: 17,
  هجدهم: 18,
  نوزدهم: 19,
  بیستم: 20,
  one: 1,
  first: 1,
  two: 2,
  second: 2,
  three: 3,
  third: 3,
  four: 4,
  fourth: 4,
  five: 5,
  fifth: 5,
  six: 6,
  sixth: 6,
  seven: 7,
  seventh: 7,
  eight: 8,
  eighth: 8,
  nine: 9,
  ninth: 9,
  ten: 10,
  tenth: 10,
  eleven: 11,
  eleventh: 11,
  twelve: 12,
  twelfth: 12,
  thirteen: 13,
  thirteenth: 13,
  fourteen: 14,
  fourteenth: 14,
  fifteen: 15,
  fifteenth: 15,
  sixteen: 16,
  sixteenth: 16,
  seventeen: 17,
  seventeenth: 17,
  eighteen: 18,
  eighteenth: 18,
  nineteen: 19,
  nineteenth: 19,
  twenty: 20,
  twentieth: 20,
};

function latinDigits(value: string): string {
  return value
    .replace(/[۰-۹]/g, (ch) => String(ch.charCodeAt(0) - 0x06f0))
    .replace(/[٠-٩]/g, (ch) => String(ch.charCodeAt(0) - 0x0660));
}

function numberValue(token: string): number | null {
  const normalized = latinDigits(token).trim().toLowerCase();
  if (/^\d{1,3}$/.test(normalized)) return Number(normalized);
  return PERSIAN_NUMBERS[normalized] ?? null;
}

export function seasonFromFolderName(folder: string): number | null {
  const cleaned = latinDigits(folder).trim().toLowerCase().replace(/[_\-.]/g, ' ');
  const compact = cleaned.replace(/\s+/g, ' ');
  if (/^(?:specials?|ویژه|s\s*0{1,2}|season\s*0{1,2})$/.test(compact)) return 0;
  let match = compact.match(/^s(\d{1,3})$/);
  if (match) {
    const value = Number(match[1]);
    return value >= 1 && value <= 99 ? value : null;
  }
  match = compact.match(/^(?:season|series)\s+(.+)$/);
  if (match) {
    const value = numberValue(match[1]);
    return value !== null && value >= 1 && value <= 99 ? value : null;
  }
  match = compact.match(/^فصل\s*(.+)$/);
  if (match) {
    const value = numberValue(match[1]);
    return value !== null && value >= 1 && value <= 99 ? value : null;
  }
  match = compact.match(/^فصل(.+)$/);
  if (match) {
    const value = numberValue(match[1]);
    return value !== null && value >= 1 && value <= 99 ? value : null;
  }
  return null;
}

function isExtrasFolder(folder: string): boolean {
  return /^(extras?|bonus|behind[ ._-]*the[ ._-]*scenes|interviews?|deleted[ ._-]*scenes?|featurettes?|samples?|trailers?|artwork|posters?|subtitles?|metadata|downloads?|temporary|temp)$/i.test(
    latinDigits(folder).trim()
  ) || /اضافه|اضافات|پشت[\s_\-‌]*صحنه|مصاحبه|نمونه|تریلر/.test(folder);
}

/**
 * Folder names such as `Dark.S01`, `Dark Season 2` or `My.Show.S03` carry both
 * a title and an explicit season number (mirrors backend build_folder_context).
 * The folder must end with the season marker and must not carry an episode
 * marker, so `Show.S01E01` is never treated as a season folder.
 */
export function embeddedSeasonFromFolderName(folder: string): number | null {
  const cleaned = latinDigits(folder).trim();
  if (/s\d{1,3}[ ._-]*e\d{1,3}/i.test(cleaned)) return null;
  let match = cleaned.match(/^(.+?)[ ._-]+s(\d{1,3})$/i);
  if (!match) {
    match = cleaned.match(/^(.+?)[ ._-]+(?:season|series)[ ._-]+(.+)$/i);
  }
  if (!match) return null;
  const value = numberValue(match[2]);
  return value !== null && value >= 1 && value <= 99 ? value : null;
}

export function folderContextForPath(path: string): {
  season: number | null;
  extra: boolean;
} {
  const parts = path.replace(/\\/g, '/').split('/').filter(Boolean);
  parts.pop();
  let season: number | null = null;
  let extra = false;
  for (let index = parts.length - 1; index >= 0; index -= 1) {
    const part = parts[index];
    if (isExtrasFolder(part)) extra = true;
    if (season === null) {
      const parsed = seasonFromFolderName(part) ?? embeddedSeasonFromFolderName(part);
      if (parsed !== null && parsed >= 1 && parsed <= 99) season = parsed;
    }
  }
  return { season, extra };
}

export function parseTech(
  fileName: string,
  result: OrganizerIdentifyResult | null,
  path = '',
  decision?: Decision | null
): {
  quality: number | null;
  audio: AudioKind;
  season: number | null;
  episode: number | null;
  mediaRole: string;
} {
  const lower = latinDigits(fileName).toLowerCase();
  const folder = folderContextForPath(path);
  let quality: number | null = result?.release?.quality ?? null;
  if (quality === null) {
    if (/(2160p|\b4k\b)/i.test(lower)) quality = 2160;
    else if (/(1080p|\b1080\b)/i.test(lower)) quality = 1080;
    else if (/(720p|\b720\b)/i.test(lower)) quality = 720;
    else if (/(540p|\b540\b)/i.test(lower)) quality = 540;
    else if (/(480p|\b480\b)/i.test(lower)) quality = 480;
  }
  let audio: AudioKind = 'original';
  if (/(dubbed|dual|دوبله|dublaj)/i.test(lower)) audio = 'dubbed';
  else if (/(hardsub|zirnevis|زیرنویس|\.sub\.|\bsub\b|subbed)/i.test(lower)) audio = 'sub';
  let season = result?.parsedSeason ?? null;
  let episode = result?.parsedEpisode ?? null;
  const match = lower.match(/s(\d{1,2})[ ._-]*e(\d{1,3})/);
  if (match) {
    if (season === null) season = Number(match[1]);
    if (episode === null) episode = Number(match[2]);
  }
  if (season === null && folder.season !== null) season = folder.season;
  if (episode === null) {
    const bare = lower.replace(/\.[a-z0-9]{2,4}$/, '').trim();
    if (/^\d{1,2}$/.test(bare) && season !== null) episode = Number(bare);
  }
  // Explicit manual null clears a parsed value; a missing field keeps it.
  if (decision && decision.season !== undefined) season = decision.season;
  if (decision && decision.episode !== undefined) episode = decision.episode;
  let mediaRole = decision?.mediaRole || result?.mediaRole || 'unknown';
  if (decision?.keepUnnumbered) {
    season = decision.season ?? null;
    episode = decision.episode ?? null;
    mediaRole = decision.mediaRole || 'unknown';
  }
  if (folder.extra && !decision?.mediaRole) mediaRole = 'extra';
  if (!decision?.keepUnnumbered && episode !== null && mediaRole === 'unknown') mediaRole = 'episode';
  return { quality, audio, season, episode, mediaRole };
}

export function organizedPaths(library: MediaItem[]): Set<string> {
  const paths = new Set<string>();
  for (const item of library) {
    if (item.organizationStatus !== 'moved') continue;
    for (const path of [item.sourcePath, item.mediaFiles?.primaryFilePath, item.targetFolderPath]) {
      if (path) paths.add(normalizePath(path));
    }
  }
  return paths;
}

export function isAlreadyOrganized(file: OrganizerScannedFile, library: MediaItem[] | Set<string>): boolean {
  const target = normalizePath(file.path);
  if (library instanceof Set) return library.has(target);
  return library.some((item) => {
    if (item.organizationStatus !== 'moved') return false;
    const candidates = [item.mediaFiles?.primaryFilePath, item.sourcePath, item.targetFolderPath];
    return candidates.some((value) => value && normalizePath(value) === target);
  });
}

export function resolveEntry(
  raw: OrganizerRawEntry,
  library: MediaItem[] | Set<string>
): { status: Classification; chosen: OrganizerIdentifiedTitle | null; confidence: number } {
  const decision = raw.decision;
  if (decision?.action === 'confirm' && decision.title) {
    return { status: 'identified', chosen: normalizeTitle(decision.title), confidence: 1 };
  }
  // A manual season/episode/group decision without a catalog title is not a
  // final identification; keep the original identification state.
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

/**
 * An entry is still "remaining" when it has no final title decision: unmatched,
 * suspected/multiple matches, pending, technical error, or rejected. Manual
 * confirmations and ignored files are never remaining; suspected matches stay in
 * this list until the user confirms them (never auto-confirmed).
 */
export function isRemainingEntry(entry: Entry): boolean {
  const decision = entry.decision;
  if ((decision?.action === 'confirm' && decision.title) || decision?.action === 'ignore') return false;
  if (entry.status === 'already_organized' || entry.status === 'ignored') return false;
  if (entry.status === 'identified' && entry.chosen) return false;
  return true;
}

export function titleIsInLibrary(title: OrganizerIdentifiedTitle | null, library: MediaItem[]): boolean {
  if (!title) return false;
  const names = [title.titleFa, title.titleEn]
    .map((value) => value.trim().toLowerCase())
    .filter(Boolean);
  return library.some((item) => {
    if (isSeriesMediaItem(item) !== (title.kind === 'series')) return false;
    if (item.seriesId && title.kind === 'series') return item.seriesId === title.id;
    if (item.tmdbId && title.tmdbId) return String(item.tmdbId) === title.tmdbId;
    if (!title.year || title.year !== item.year) return false;
    const itemNames = [item.title, item.originalTitle ?? '']
      .map((value) => value.trim().toLowerCase())
      .filter(Boolean);
    return itemNames.some((name) => names.includes(name));
  });
}

export function recognitionBand(entry: Entry) {
  const result = entry.result;
  if (entry.decision?.action === 'confirm' && entry.decision.title) return 'تأیید کاربر';
  if (result?.conflicts?.length || result?.reason === 'conflicting identity evidence') return 'شواهد متناقض';
  if (entry.status === 'multiple_matches') return 'چند گزینه';
  if (entry.status === 'identified' && entry.chosen) return 'اطمینان بالا';
  if (entry.status === 'needs_review' && result?.candidates?.length === 1) return 'احتمالی';
  return 'نامشخص';
}

const ANIMATION_GENRE_PATTERN = /انیمیشن|انیمه|animation|anime/i;

/** True when the catalog (or already-persisted genres) marks this title as animation. */
export function isAnimationTitle(
  title: Pick<OrganizerIdentifiedTitle, 'isAnimation' | 'animationType' | 'genres'> | null | undefined
): boolean {
  if (!title) return false;
  if (title.isAnimation === true) return true;
  const animationType = (title.animationType ?? '').trim().toLowerCase();
  if (animationType === 'animation_movie' || animationType === 'animation_series' || animationType === 'animation') {
    return true;
  }
  return (title.genres ?? []).some((genre) => ANIMATION_GENRE_PATTERN.test(genre));
}

/**
 * Non-destructive warning for implausible release years in manual entry.
 * The value is never rewritten; the form only shows the warning.
 */
export function yearWarning(
  year: number | null | undefined,
  currentYear = new Date().getFullYear()
): string | null {
  if (year === null || year === undefined || !Number.isFinite(year)) return null;
  if (year > currentYear + 5) {
    return `سال انتشار ${year} نامتعارف است (بیشتر از ${currentYear + 5})؛ مقدار حفظ می‌شود ولی لطفاً بررسی کنید.`;
  }
  if (year < 1888) {
    return `سال انتشار ${year} نامتعارف است (پیش از آغاز سینما)؛ مقدار حفظ می‌شود ولی لطفاً بررسی کنید.`;
  }
  return null;
}

/**
 * Add or update one library record without creating duplicate rows for the
 * same physical file. Re-registering an already known file keeps its original
 * id, position and createdAt. Different physical files (for example two
 * qualities of one movie) keep their own records. Existing duplicate rows are
 * never merged here; use scripts/library-duplicates-report.ts to review them.
 */
export function registerLibraryItem(
  list: MediaItem[],
  incoming: MediaItem,
  replaceExisting = false
): { list: MediaItem[]; item: MediaItem } {
  const path = (v: MediaItem) => normalizePath(
    v.sourcePath || v.mediaFiles?.primaryFilePath || v.mediaFiles?.sourcePathHint || ''
  );
  const source = path(incoming);
  let matchIndex = list.findIndex((v) => v.id === incoming.id);
  if (matchIndex < 0 && source) matchIndex = list.findIndex((v) => path(v) === source);
  if (matchIndex === -1) {
    return { list: [incoming, ...list], item: incoming };
  }
  const existing = list[matchIndex];
  // A rescan only fills blanks. Manual replacement can change metadata
  // but cannot reset transfer state or clear notes by omission.
  const missing = (v: unknown) => v == null || (typeof v === 'string' && !v.trim())
    || (Array.isArray(v) && !v.length);
  const combine = <T extends object>(old: T, fresh: T): T => {
    const result = { ...old };
    for (const key of Object.keys(fresh) as Array<keyof T>) {
      if (!missing(fresh[key]) && (replaceExisting || missing(old[key]))) result[key] = fresh[key];
    }
    return result;
  };
  const item: MediaItem = {
    ...combine(existing, incoming),
    mediaFiles: combine(existing.mediaFiles ?? {}, incoming.mediaFiles ?? {}),
    notes: replaceExisting && incoming.notes !== undefined ? incoming.notes : existing.notes ?? incoming.notes,
    rating: incoming.rating > 0 && (replaceExisting || !existing.rating) ? incoming.rating : existing.rating,
    organizationStatus: existing.organizationStatus ?? incoming.organizationStatus,
    driveId: existing.driveId ?? incoming.driveId,
    targetFolderPath: existing.targetFolderPath || incoming.targetFolderPath,
    id: existing.id,
    customOrder: existing.customOrder,
    createdAt: existing.createdAt,
  };
  const next = list.slice();
  next[matchIndex] = item;
  return { list: next, item };
}

/** Resolve an import batch in linear time, keeping incoming order for new rows. */
export function registerBatch(library: MediaItem[], incoming: MediaItem[]) {
  const list = library.slice();
  const byId = new Map<string, number>();
  const bySource = new Map<string, number>();
  const source = (v: MediaItem) => normalizePath(
    v.sourcePath || v.mediaFiles?.primaryFilePath || v.mediaFiles?.sourcePathHint || ''
  );
  function index(item: MediaItem, i: number) {
    byId.set(item.id, i);
    const path = source(item);
    if (path && !bySource.has(path)) bySource.set(path, i);
  }
  list.forEach(index);
  const touched = new Set<number>();
  for (const item of incoming) {
    const position = byId.get(item.id) ?? bySource.get(source(item)) ?? list.length;
    const existing = list[position];
    list[position] = existing ? registerLibraryItem([existing], item).item : item;
    index(list[position], position);
    touched.add(position);
  }
  return {
    items: Array.from(touched, i => list[i]),
    list: [...list.slice(library.length), ...list.slice(0, library.length)],
  };
}

function inferIranCountry(
  countries: string[] | undefined,
  titleFa: string | null | undefined,
  titleEn: string | null | undefined
): string[] {
  if (countries && countries.length > 0) return countries;
  const fa = (titleFa ?? '').trim();
  const en = (titleEn ?? '').trim();
  const persian = (value: string) => /[؀-ۿ]/.test(value);
  const normalize = (value: string) => value.replace(/[\s‌]+/g, ' ').trim();
  if (persian(fa) && persian(en) && normalize(fa) === normalize(en)) return ['ایران'];
  return [];
}

export function buildMediaItem(
  entry: Entry,
  driveId: string | null,
  order: number
): MediaItem | null {
  const title = entry.chosen;
  if (!title) return null;
  // Structural evidence from the folder/file name confirms a series even when
  // the catalog entry is missing or typed as a movie (common for animation).
  const technical = parseTech(
    entry.file.fileName,
    entry.result,
    entry.file.relativePath || entry.file.path,
    entry.decision
  );
  const seasonEvidence =
    /(?:^|[\/])season[ ._-]*\d+/i.test(entry.file.relativePath || entry.file.path) ||
    entry.result?.parsedSeason != null ||
    entry.result?.parsedEpisode != null;
  // The catalog kind is authoritative: a movie entry with a Season-like path
  // or filename stays a movie. Structural evidence only fills in when the
  // catalog kind is missing or unknown.
  const kindKnown = title.kind === 'movie' || title.kind === 'series';
  const isSeries =
    title.kind === 'series' ||
    (!kindKnown && seasonEvidence && technical.mediaRole !== 'extra');
  const animation = isAnimationTitle(title);
  const mediaType: MediaItem['mediaType'] = animation ? 'animation' : isSeries ? 'series' : 'movie';
  const tech = parseTech(
    entry.file.fileName,
    entry.result,
    entry.file.relativePath || entry.file.path,
    entry.decision
  );
  return {
    id: mediaIdForPath(entry.file.path),
    mediaType,
    animationFormat: animation ? (isSeries ? 'series' : 'movie') : undefined,
    title: title.titleFa || title.titleEn || entry.file.fileName,
    originalTitle: title.titleEn || undefined,
    year: title.year ?? null,
    rating: title.imdbRating ?? 0,
    director: (title.directors ?? []).join('، '),
    cast: (title.cast ?? []).map((name) => ({ name })),
    genres: title.genres,
    countries: inferIranCountry(title.countries, title.titleFa, title.titleEn),
    overview: title.synopsisShort || title.synopsisFull || '',
    posterUrl: '',
    backdropUrl: title.bannerPath || undefined,
    tmdbId: title.tmdbId && /^\d+$/.test(title.tmdbId) && Number.isSafeInteger(Number(title.tmdbId))
      ? Number(title.tmdbId) : null,
    trailerUrl: '',
    folderName: entry.file.fileName,
    mediaFiles: {
      primaryFileName: entry.file.fileName,
      totalSizeBytes: entry.file.sizeBytes,
      format: entry.file.fileName.split('.').pop()?.toLowerCase(),
      sourcePathHint: entry.file.path,
      posterPath: title.posterPath || undefined,
      trailerPath: title.trailerPath || undefined,
    },
    sourcePath: entry.file.path,
    driveId,
    organizationStatus: 'ready',
    customOrder: order,
    createdAt: Date.now(),
    runtime: null,
    seasonsCount: isSeries ? title.latestSeason ?? null : null,
    episodesCount: isSeries ? title.latestEpisode ?? null : null,
    seriesId: isSeries ? title.id : null,
    seasonNumber: isSeries ? tech.season : null,
    episodeNumber: isSeries ? tech.episode : null,
    episodeNumbers: isSeries && entry.decision?.episode === undefined && !entry.decision?.keepUnnumbered
      ? entry.result?.release?.episodes : isSeries && tech.episode !== null ? [tech.episode] : [],
    episodeDate: isSeries && !entry.decision?.keepUnnumbered ? entry.result?.release?.episodeDate : null,
    episodeTitle: null,
    mediaRole: tech.mediaRole,
    seasons:
      isSeries && tech.season !== null
        ? [
            {
              seasonNumber: tech.season,
              episodeCount: 1,
              folderName: `Season ${String(tech.season).padStart(2, '0')}`,
              episodeFiles: [entry.file.fileName],
            },
          ]
        : undefined,
  };
}

/**
 * Logical Series → Season → Episode → File tree built on top of the per-file
 * MediaItem records. Stored ids never change; this is an additive read model.
 * An unknown season is kept in its own bucket and never becomes Season 01.
 */
export interface SeriesTreeFile {
  itemId: string;
  fileName: string;
  sourcePath: string;
  quality: number | null;
  audio: AudioKind;
}

export interface SeriesTreeEpisode {
  key: string;
  seriesId: string;
  season: number | null;
  episode: number | null;
  files: SeriesTreeFile[];
}

export interface SeriesTreeSeason {
  key: string;
  season: number | null;
  episodes: SeriesTreeEpisode[];
}

export interface SeriesTree {
  seriesId: string;
  title: string;
  originalTitle: string;
  seasons: SeriesTreeSeason[];
  extras: SeriesTreeFile[];
  filesCount: number;
  episodesCount: number;
}

export function seriesIdentityOf(item: MediaItem): string {
  const explicit = item.seriesId?.trim();
  if (explicit) return explicit;
  if (item.tmdbId && item.tmdbId > 0) return `tmdb:tv:${item.tmdbId}`;
  const title = latinDigits(item.originalTitle || item.title || '').normalize('NFC')
    .replace(/[يى]/g, 'ی').replace(/ك/g, 'ک').replace(/[._\s\u200c-]+/g, ' ').trim().toLowerCase();
  if (!title) return `unknown:${item.id}`;
  // The year keeps two different shows with the same title apart when the
  // catalog id is missing; it is never used to merge two records.
  return `title:${title}|${item.year ?? ''}`;
}

/**
 * Identity keys for one physical file record.
 *
 * Series → Season → Episode → Physical file are independent layers:
 * - `seriesKey` comes from the catalog id (or title + year fallback).
 * - `seasonKey` is series + season; unknown is explicit, never Season 01.
 * - `episodeKey` is shared only by real versions of one numbered episode.
 *   Files without an episode number or extras keep a per-file episode key,
 *   so they never collapse into one episode or one version group.
 * - `fileKey` is unique for each physical source path.
 */
export interface MediaIdentityKeys {
  seriesKey: string | null;
  seasonKey: string | null;
  episodeKey: string;
  fileKey: string;
}

export function fileIdentityOfItem(item: MediaItem): string {
  const path =
    item.sourcePath ||
    item.mediaFiles?.primaryFilePath ||
    item.mediaFiles?.sourcePathHint ||
    item.id;
  return hashPath(normalizePath(path));
}

export function mediaIdentityKeys(item: MediaItem): MediaIdentityKeys {
  const fileKey = fileIdentityOfItem(item);
  if (!isSeriesMediaItem(item)) {
    return { seriesKey: null, seasonKey: null, episodeKey: `file:${fileKey}`, fileKey };
  }
  const seriesKey = seriesIdentityOf(item);
  const seasonKey = `${seriesKey}|season:${item.seasonNumber ?? 'unknown'}`;
  const role = (item.mediaRole || '').trim();
  const episode = item.episodeNumber ?? null;
  const numbered = role === 'episode' && episode !== null && episode > 0;
  const coverage = [...new Set([...(item.episodeNumbers ?? []), episode]
    .filter((n): n is number => n !== null && Number.isInteger(n) && n > 0))].sort((a,b) => a-b);
  const date = item.episodeDate?.trim();
  const episodeKey = numbered || (role === 'episode' && date)
    ? `${seasonKey}|episode:${coverage.join(',')}${date ? '|date:' + date : ''}`
    : `${seasonKey}|file:${fileKey}`;
  return { seriesKey, seasonKey, episodeKey, fileKey };
}

export function isSeriesMediaItem(item: MediaItem): boolean {
  return (
    item.mediaType === 'series' ||
    (item.mediaType === 'animation' && item.animationFormat === 'series')
  );
}

export function aggregateSeries(items: MediaItem[]): SeriesTree[] {
  const trees = new Map<string, SeriesTree>();
  const seasons = new Map<string, SeriesTreeSeason>();
  const episodes = new Map<string, SeriesTreeEpisode>();
  for (const item of items) {
    if (!isSeriesMediaItem(item)) continue;
    const seriesId = seriesIdentityOf(item);
    let tree = trees.get(seriesId);
    if (!tree) {
      tree = {
        seriesId,
        title: item.title,
        originalTitle: item.originalTitle || '',
        seasons: [],
        extras: [],
        filesCount: 0,
        episodesCount: 0,
      };
      trees.set(seriesId, tree);
    }
    const fileName = item.mediaFiles?.primaryFileName || item.folderName || '';
    const tech = parseTech(fileName, null, item.sourcePath || '', null);
    const file: SeriesTreeFile = {
      itemId: item.id,
      fileName,
      sourcePath: item.sourcePath || '',
      quality: tech.quality,
      audio: tech.audio,
    };
    tree.filesCount += 1;
    if (item.mediaRole === 'extra' || tech.mediaRole === 'extra') {
      tree.extras.push(file);
      continue;
    }
    const season = item.seasonNumber ?? null;
    const episode = item.episodeNumber ?? null;
    const seasonKey = season === null ? 'season:unknown' : `season:${season}`;
    const bucket = `${seriesId}|${seasonKey}`;
    let seasonNode = seasons.get(bucket);
    if (!seasonNode) {
      seasonNode = { key: seasonKey, season, episodes: [] };
      tree.seasons.push(seasonNode);
      seasons.set(bucket, seasonNode);
    }
    // Known episode numbers group versions of the same episode together.
    // Unknown episode numbers and extras keep a per-file key and never form
    // a fake episode or a shared version group.
    const identity = mediaIdentityKeys(item);
    const numbers = item.mediaRole === 'episode' && episode !== null && item.episodeNumbers?.[0] === episode
      ? new Set(item.episodeNumbers.filter(n => Number.isInteger(n) && n > 0)) : [episode];
    for (const number of numbers) {
      const episodeKey = number === episode ? identity.episodeKey : `${bucket}|episode:${number}`;
      let node = episodes.get(episodeKey);
      if (!node) {
        node = { key: episodeKey, seriesId, season, episode: number, files: [] };
        episodes.set(episodeKey, node);
        seasonNode.episodes.push(node);
        tree.episodesCount += 1;
      }
      node.files.push(file);
    }
  }
  const treesList = Array.from(trees.values());
  for (const tree of treesList) {
    for (const seasonNode of tree.seasons) {
      seasonNode.episodes.sort((left, right) => {
        if (left.episode === null && right.episode === null) {
          return naturalCompare(
            left.files[0]?.fileName ?? '',
            right.files[0]?.fileName ?? ''
          );
        }
        if (left.episode === null) return 1;
        if (right.episode === null) return -1;
        return left.episode - right.episode;
      });
    }
    tree.seasons.sort((left, right) => {
      if (left.season === null && right.season === null) return 0;
      if (left.season === null) return 1;
      if (right.season === null) return -1;
      return left.season - right.season;
    });
  }
  treesList.sort((left, right) =>
    (left.originalTitle || left.title).localeCompare(right.originalTitle || right.title)
  );
  return treesList;
}

function naturalTokens(value: string): Array<string | number> {
  const text = latinDigits(value).toLowerCase();
  const tokens: Array<string | number> = [];
  let buffer = '';
  let isNumber: boolean | null = null;
  const flush = () => {
    if (buffer === '') return;
    tokens.push(isNumber ? Number(buffer) : buffer);
    buffer = '';
  };
  for (const ch of text) {
    const digit = ch >= '0' && ch <= '9';
    if (isNumber === null) {
      isNumber = digit;
      buffer = ch;
      continue;
    }
    if (isNumber === digit) {
      buffer += ch;
      continue;
    }
    flush();
    isNumber = digit;
    buffer = ch;
  }
  flush();
  return tokens;
}

/**
 * Natural sort for display order: 1, 2, 3, 10, 11 and Persian/Arabic digits
 * compared as numbers. The original names are never changed.
 */
export function naturalCompare(left: string, right: string): number {
  const a = naturalTokens(left);
  const b = naturalTokens(right);
  const count = Math.min(a.length, b.length);
  for (let index = 0; index < count; index += 1) {
    const l = a[index];
    const r = b[index];
    if (typeof l === 'number' && typeof r === 'number') {
      if (l !== r) return l < r ? -1 : 1;
    } else if (typeof l === 'string' && typeof r === 'string') {
      if (l !== r) return l < r ? -1 : 1;
    } else {
      return typeof l === 'number' ? -1 : 1;
    }
  }
  return a.length - b.length;
}

export interface LegacyFolderFile {
  name: string;
  path: string;
  originalNumber: number | null;
  proposedEpisode: number | null;
}

export interface LegacyFolderGroup {
  folderKey: string;
  folderTitle: string;
  originalFolderName: string;
  files: LegacyFolderFile[];
  entries: Entry[];
  extensions: string[];
  mixedExtensions: boolean;
  pattern: 'numbered' | 'unnumbered' | 'explicit' | 'mixed';
  season: number | null;
  jalaliYear: number | null;
  seriesLikely: boolean;
  manualTitle: string | null;
  confirmed: boolean;
  ignored: boolean;
  confidence: number;
  needsReview: boolean;
  totalBytes: number;
  qualities: number[];
  audios: AudioKind[];
  seasonCount: number;
  numberedEpisodeCount: number;
  unnumberedEpisodeCount: number;
  missingNumbers: number[];
  sourcePaths: string[];
  manualMembership: boolean;
  titleSource: 'manual' | 'parent_folder' | 'folder' | 'filename';
  reason: string;
}

/** Only real multi-file/legacy/manual groups belong in the Organizer group UI. */
export function shouldDisplayLegacyGroup(group: LegacyFolderGroup): boolean {
  if (group.manualMembership || group.manualTitle || group.confirmed || group.jalaliYear !== null) {
    return true;
  }
  // A catalog-identified series folder without legacy evidence is shown in
  // the series tree, not duplicated as a folder group.
  if (group.entries.every((entry) => entry.status === 'identified' && entry.chosen?.kind === 'series')) {
    return false;
  }
  return group.files.length >= 2 || group.seriesLikely || group.pattern === 'explicit';
}

export const TITLE_SOURCE_LABELS: Record<string, string> = {
  manual: 'تصمیم دستی کاربر',
  parent_folder: 'نام پوشه / پوشه مادر',
  folder: 'نام پوشه',
  filename: 'نام فایل',
  filename_number: 'شماره در نام فایل',
  metadata: 'متادیتای جانبی',
};

export function titleSourceLabel(source: string | null | undefined): string {
  if (!source) return 'نامشخص';
  if (source.startsWith('parent_folder:')) return 'پوشه فصل';
  return TITLE_SOURCE_LABELS[source] ?? source;
}

export function missingOriginalNumbers(numbers: Array<number | null>): number[] {
  const present = numbers.filter((value): value is number => value !== null);
  if (present.length < 2) return [];
  const min = Math.min(...present);
  const max = Math.max(...present);
  const missing: number[] = [];
  for (let value = min; value <= max; value += 1) {
    if (!present.includes(value)) missing.push(value);
  }
  return missing;
}

/** Maximum parent folders inspected for title context (mirrors backend). */
const MAX_PARENT_FOLDERS = 4;

const TECHNICAL_FOLDER_WORDS = new Set([
  '480p', '720p', '1080p', '2160p', '4k', '8k', 'uhd', 'hdr', 'hdr10', 'webdl',
  'webrip', 'bluray', 'brrip', 'bdrip', 'hdrip', 'dvdrip', 'remux', 'x264', 'x265',
  'hevc', 'aac', 'ac3', 'dts', 'dubbed', 'dub', 'dual', 'sub', 'subbed', 'hardsub',
  'softsub', 'farsi', 'persian', 'quality', 'version', 'دوبله', 'دوزبانه', 'زیرنویس',
  'کیفیت', 'نسخه',
]);

// Mirrors backend `is_generic_folder_name`: `Movie` stays a valid folder title
// (for example `Movie.2024`), while `Folder`, `Series` and `Collection` do not.
const GENERIC_TITLE_WORDS = new Set([
  'episode', 'ep', 'video', 'clip', 'part', 'sample', 'unknown',
  'vid', 'file', 'folder', 'folders', 'collection', 'collections', 'series', 'serial',
  'tv', 'tvshow', 'tvshows', 'download', 'downloads', 'misc', 'other', 'media', 'temp',
  'temporary', 'stuff', 'new', 'قسمت', 'ویدیو', 'پارت', 'پوشه', 'مجموعه',
  'سریال', 'دانلود', 'جدید',
]);

/** Technical quality/codec folder names are never series titles. */
function isTechnicalFolderName(name: string): boolean {
  const digits = latinDigits(name).trim();
  const compact = digits.toLowerCase().replace(/[^\p{L}\p{N}]/gu, '');
  if (!compact || /^\d+$/.test(compact)) return true;
  if (TECHNICAL_FOLDER_WORDS.has(compact)) return true;
  if (/^(?:\d{3,4}p|web[ ._-]*dl|blu-?ray|hdr\d*)$/i.test(digits)) return true;
  const tokens = digits.toLowerCase().split(/[^\p{L}\p{N}]+/u).filter(Boolean);
  return tokens.length > 0 && tokens.every((token) => TECHNICAL_FOLDER_WORDS.has(token));
}

/** Generic folder/file names (`Folder`, `Series`, `episode1`) carry no identity. */
function isGenericFolderTitle(title: string): boolean {
  const tokens = latinDigits(title).toLowerCase().split(/[^\p{L}\p{N}]+/u).filter(Boolean);
  if (tokens.length === 0) return true;
  return tokens.every((token) => {
    const stem = token.replace(/\d+$/, '');
    return stem.length === 0 || GENERIC_TITLE_WORDS.has(stem);
  });
}

function parseFolderDisplay(folder: string): {
  title: string;
  display: string;
  jalaliYear: number | null;
  year: number | null;
} {
  const spaced = latinDigits(folder).replace(/[._-]+/g, ' ').replace(/\s+/g, ' ').trim();
  const jalali = splitJalaliYear(spaced);
  let year: number | null = null;
  const kept: string[] = [];
  for (const token of jalali.title.split(/\s+/).filter(Boolean)) {
    if (year === null && /^\d{4}$/.test(token)) {
      const value = Number(token);
      if (value >= 1800 && value <= 2099) {
        year = value;
        continue;
      }
    }
    kept.push(token);
  }
  const title = kept.join(' ').trim();
  const display = year !== null && title ? `${title} (${year})` : title;
  return { title, display, jalaliYear: jalali.year, year };
}

function embeddedSeasonFolderTitle(folder: string): string | null {
  if (embeddedSeasonFromFolderName(folder) === null) return null;
  const cleaned = latinDigits(folder).trim();
  const match = cleaned.match(/^(.+?)[ ._-]+(?:s\d{1,3}|(?:season|series)[ ._-]+.+)$/i);
  const raw = match ? match[1] : cleaned;
  const parsed = parseFolderDisplay(raw);
  if (!parsed.title || isGenericFolderTitle(parsed.title) || isTechnicalFolderName(parsed.title)) {
    return null;
  }
  return parsed.display;
}

/**
 * Resolve the series title folder from up to four parent folders. Season
 * folders, technical folders, extras folders and generic folders such as
 * `Series` or `Folder` are skipped, so `Season 01` is never used as a series
 * title. If no valid identity exists the original parent name is kept.
 */
function resolveTitleFolder(parents: string[]): {
  title: string | null;
  jalaliYear: number | null;
  sourceName: string;
} {
  const scope = parents.slice(-MAX_PARENT_FOLDERS);
  const immediate = parents[parents.length - 1] ?? '';
  for (let index = scope.length - 1; index >= 0; index -= 1) {
    const folder = scope[index];
    if (!folder || /^[a-z]:$/i.test(folder.trim())) continue;
    if (isExtrasFolder(folder)) continue;
    if (seasonFromFolderName(folder) !== null) continue;
    if (isTechnicalFolderName(folder)) continue;
    const embedded = embeddedSeasonFolderTitle(folder);
    if (embedded) return { title: embedded, jalaliYear: null, sourceName: folder };
    const parsed = parseFolderDisplay(folder);
    if (!parsed.title || isGenericFolderTitle(parsed.title)) continue;
    return { title: parsed.display, jalaliYear: parsed.jalaliYear, sourceName: folder };
  }
  return { title: null, jalaliYear: null, sourceName: immediate };
}

function parentFolderOfEntry(entry: Entry): {
  key: string;
  name: string;
  baseKey: string;
  title: string | null;
  titleFolderName: string;
  jalaliYear: number | null;
} | null {
  const normalized = (entry.file.relativePath || entry.file.path).replace(/\\/g, '/');
  const parts = normalized.split('/').filter((part) => part.length > 0 && part !== '.');
  if (parts.length <= 1) return null;
  const parents = parts.slice(0, -1);
  const root = normalizePath(entry.file.root || '');
  const relativeKey = parents.join('/').toLowerCase();
  const baseKey = root ? `${root}::${relativeKey}` : relativeKey;
  const resolved = resolveTitleFolder(parents);
  return {
    key: baseKey,
    name: parents[parents.length - 1],
    baseKey,
    title: resolved.title,
    titleFolderName: resolved.sourceName,
    jalaliYear: resolved.jalaliYear,
  };
}

function hasExplicitEpisodeMarker(fileName: string): boolean {
  const lower = latinDigits(fileName).toLowerCase();
  return /(?:^|[^a-z0-9])s\d{1,2}[ ._-]*e\d{1,3}(?:[^a-z0-9]|$)/i.test(lower)
    || /(?:^|[^a-z0-9])\d{1,2}x\d{1,3}(?:[^a-z0-9]|$)/i.test(lower);
}

export function effectiveGroupKeyOfEntry(entry: Entry): string | null {
  const parent = parentFolderOfEntry(entry);
  const manualKey = entry.decision?.groupKey?.trim();
  if (manualKey) return `manual:${normalizePath(manualKey)}`;
  return parent?.key ?? null;
}

function splitJalaliYear(text: string): { title: string; year: number | null } {
  const tokens = latinDigits(text).trim().split(/\s+/).filter(Boolean);
  let year: number | null = null;
  const kept: string[] = [];
  for (const token of tokens) {
    if (year === null && /^\d{4}$/.test(token)) {
      const value = Number(token);
      if (value >= 1300 && value <= 1499) {
        year = value;
        continue;
      }
    }
    kept.push(token);
  }
  if (year === null) return { title: text.trim(), year: null };
  return { title: kept.join(' '), year };
}

function originalNumberOfFile(fileName: string): number | null {
  const lower = latinDigits(fileName).trim().toLowerCase();
  const stem = lower.replace(/\.[a-z0-9]{2,5}$/, '');
  if (!/^\d{1,3}$/.test(stem)) return null;
  const value = Number(stem);
  return value >= 1 && value <= 999 ? value : null;
}

function extensionOf(fileName: string): string | null {
  const match = fileName.toLowerCase().match(/\.([a-z0-9]{2,5})$/);
  return match ? match[1] : null;
}

/**
 * Group folder entries as legacy/unnumbered series evidence. Mixed extensions
 * stay in one group; original names and numbers are preserved; no season or
 * episode number is invented. Natural order is display order only. Manual
 * group membership and group overrides are applied before grouping so the
 * same folder/root pair never merges with another root and manual moves stay
 * stable across rescans.
 */
export function legacyFolderGroups(
  entries: Entry[],
  manualGroups: ManualGroupMap = {}
): LegacyFolderGroup[] {
  const buckets = new Map<
    string,
    {
      name: string;
      originalName: string;
      title: string | null;
      jalaliYear: number | null;
      entries: Entry[];
      backend: OrganizerFolderGroup | null;
      baseKey: string;
      manualMembership: boolean;
    }
  >();
  // Pre-pass: real folder groups and their keys/names, so a manual move to an
  // existing group name merges into that real folder group instead of making a
  // second group with the same title.
  const baseGroups = new Map<
    string,
    {
      key: string;
      name: string;
      baseKey: string;
      title: string | null;
      originalName: string;
      jalaliYear: number | null;
    }
  >();
  for (const entry of entries) {
    if (entry.status === 'ignored' || entry.decision?.removedFromGroup) continue;
    if (entry.decision?.groupKey?.trim()) continue;
    const parent = parentFolderOfEntry(entry);
    if (!parent) continue;
    const current = baseGroups.get(parent.key);
    if (!current) {
      baseGroups.set(parent.key, {
        key: parent.key,
        name: parent.name,
        baseKey: parent.baseKey,
        title: parent.title,
        originalName: parent.titleFolderName,
        jalaliYear: parent.jalaliYear,
      });
    }
  }
  const detachedNames = new Set<string>();
  for (const entry of entries) {
    if (entry.decision?.removedFromGroup || entry.decision?.groupKey?.trim()) {
      detachedNames.add((entry.file.fileName || '').toLowerCase());
    }
  }
  for (const entry of entries) {
    if (entry.status === 'ignored') continue;
    if (entry.decision?.removedFromGroup) continue;
    const parent = parentFolderOfEntry(entry);
    const manualKey = entry.decision?.groupKey?.trim();
    if (!parent && !manualKey) continue;
    let key = parent!.key;
    let display = parent!.name;
    let originalName = parent!.titleFolderName;
    let displayTitle: string | null = parent!.title;
    let groupJalaliYear: number | null = parent!.jalaliYear;
    let baseKey = parent!.baseKey;
    let manualMembership = false;
    if (manualKey) {
      manualMembership = true;
      const normalizedManual = normalizePath(manualKey);
      const namedTarget = Array.from(baseGroups.values()).find(
        (candidate) =>
          normalizePath(candidate.key) === normalizedManual ||
          candidate.name.trim().toLowerCase() === manualKey.toLowerCase()
      );
      if (namedTarget) {
        key = namedTarget.key;
        display = namedTarget.name;
        originalName = namedTarget.originalName;
        displayTitle = namedTarget.title;
        groupJalaliYear = namedTarget.jalaliYear;
        baseKey = namedTarget.baseKey;
      } else {
        key = `manual:${normalizedManual}`;
        display =
          entry.decision?.groupTitle?.trim() ||
          manualKey.replace(/\\/g, '/').split('/').filter(Boolean).pop() ||
          manualKey;
        originalName = display;
        displayTitle = display;
        groupJalaliYear = null;
        baseKey = key;
      }
    }
    let bucket = buckets.get(key);
    if (!bucket) {
      bucket = {
        name: display,
        originalName,
        title: displayTitle,
        jalaliYear: groupJalaliYear,
        entries: [],
        backend: null,
        baseKey,
        manualMembership,
      };
      buckets.set(key, bucket);
    } else if (manualMembership) {
      bucket.manualMembership = true;
    }
    bucket.entries.push(entry);
    if (!bucket.backend && !manualKey && !entry.decision?.groupKey && entry.result?.folderGroup) {
      bucket.backend = entry.result.folderGroup;
    }
  }
  const groups: LegacyFolderGroup[] = [];
  for (const [folderKey, bucket] of buckets) {
    const backend = bucket.backend;
    const override = manualGroups[folderKey] ?? manualGroups[bucket.baseKey];
    const parsedFolder = splitJalaliYear(bucket.name);
    const manualTitle = override?.title?.trim() || null;
    const backendTitle = backend?.folderTitle?.trim() || null;
    const folderTitle =
      manualTitle || backendTitle || bucket.title || parsedFolder.title || bucket.name;
    const jalaliYear =
      override?.jalaliYear ?? backend?.jalaliYear ?? bucket.jalaliYear ?? parsedFolder.year;
    const titleUnresolved = !manualTitle && !backendTitle && !bucket.title;
    const titleIsGeneric = isGenericFolderTitle(folderTitle) || isTechnicalFolderName(folderTitle);

    const entryByName = new Map<string, Entry>();
    for (const entry of bucket.entries) {
      entryByName.set((entry.file.fileName || '').toLowerCase(), entry);
    }
    const orderedNames: string[] = [];
    const numberByLower = new Map<string, number | null>();
    if (!bucket.manualMembership && backend?.naturalOrder && backend.naturalOrder.length > 0) {
      backend.naturalOrder.forEach((name, index) => {
        const lower = name.toLowerCase();
        if (!numberByLower.has(lower)) {
          numberByLower.set(lower, backend.originalNumbers?.[index] ?? null);
        }
        const matched = entryByName.get(lower);
        if (matched && !orderedNames.includes(matched.file.fileName)) {
          orderedNames.push(matched.file.fileName);
        } else if (!detachedNames.has(lower) && !orderedNames.includes(name)) {
          // Batch evidence can be attached to one file row while the other
          // files of the same batch are not present in this slice.
          orderedNames.push(name);
        }
      });
    }
    const remaining = bucket.entries
      .map((entry) => entry.file.fileName)
      .filter((name) => !orderedNames.includes(name))
      .sort(naturalCompare);
    orderedNames.push(...remaining);
    const files: LegacyFolderFile[] = orderedNames.map((name) => {
      const matchedEntry = entryByName.get(name.toLowerCase());
      const lower = name.toLowerCase();
      return {
        name,
        path: matchedEntry?.file.path || '',
        originalNumber: numberByLower.has(lower)
          ? numberByLower.get(lower) ?? null
          : originalNumberOfFile(name),
        proposedEpisode: null,
      };
    });

    const extensions = Array.from(
      new Set(
        files
          .map((file) => extensionOf(file.name))
          .filter((extension): extension is string => extension !== null)
      )
    ).sort();
    const mixedExtensions = extensions.length > 1;
    const numberedCount = files.filter((file) => file.originalNumber !== null).length;
    const explicitCount = files.filter((file) => hasExplicitEpisodeMarker(file.name)).length;
    const computedPattern: LegacyFolderGroup['pattern'] =
      files.length === 0
        ? 'unnumbered'
        : explicitCount > 0 || (backend?.pattern === 'explicit' && !bucket.manualMembership)
          ? 'explicit'
          : numberedCount === files.length
            ? 'numbered'
            : numberedCount === 0
              ? 'unnumbered'
              : 'mixed';
    const pattern = computedPattern;
    const seasonValues = Array.from(
      new Set(
        bucket.entries
          .map((entry) =>
            parseTech(
              entry.file.fileName,
              entry.result,
              entry.file.relativePath || entry.file.path,
              entry.decision
            ).season
          )
          .filter((value): value is number => value !== null)
      )
    ).sort((left, right) => left - right);
    const season = backend?.season ?? (seasonValues.length === 1 ? seasonValues[0] : null);
    // Mirrors backend analyze_legacy_folder: bare numbers need a real
    // (non-generic) folder identity; unnumbered files need a series title
    // hint; explicit S01E01 markers are strong evidence on their own.
    const titleIdentity = !titleUnresolved && !titleIsGeneric;
    const seriesHint =
      /series|serial|سریال/i.test(folderTitle) || /series|serial|سریال/i.test(bucket.name);
    const seriesLikely =
      backend?.seriesLikely ??
      (files.length >= 2 &&
        (pattern === 'explicit' ||
          (pattern === 'numbered' && titleIdentity) ||
          (pattern === 'unnumbered' && seriesHint)));
    let numberedEpisodeCount = 0;
    const qualities = new Set<number>();
    const audios = new Set<AudioKind>();
    for (const entry of bucket.entries) {
      const tech = parseTech(
        entry.file.fileName,
        entry.result,
        entry.file.relativePath || entry.file.path,
        entry.decision
      );
      if (tech.episode !== null) numberedEpisodeCount += 1;
      if (tech.quality !== null) qualities.add(tech.quality);
      audios.add(tech.audio);
    }
    const confidence = Math.max(0, ...bucket.entries.map((entry) => entry.confidence || 0));
    const confirmed = Boolean(override?.confirmed);
    const ignored = Boolean(override?.ignored);
    const needsReview =
      !confirmed &&
      !ignored &&
      (confidence < 0.85 || !seriesLikely || titleUnresolved || titleIsGeneric);
    const titleSource: LegacyFolderGroup['titleSource'] = manualTitle
      ? 'manual'
      : 'parent_folder';
    const reason =
      backend?.reason ||
      (bucket.entries.find((entry) => entry.result?.reason)?.result?.reason ?? '');
    groups.push({
      folderKey,
      folderTitle,
      originalFolderName: bucket.originalName,
      files,
      entries: bucket.entries,
      extensions,
      mixedExtensions,
      pattern,
      season,
      jalaliYear,
      seriesLikely,
      manualTitle,
      confirmed,
      ignored,
      confidence,
      needsReview,
      totalBytes: bucket.entries.reduce((sum, entry) => sum + entry.file.sizeBytes, 0),
      qualities: Array.from(qualities).sort((left, right) => right - left),
      audios: Array.from(audios),
      seasonCount: seasonValues.length,
      numberedEpisodeCount,
      unnumberedEpisodeCount: bucket.entries.length - numberedEpisodeCount,
      missingNumbers: missingOriginalNumbers(files.map((file) => file.originalNumber)),
      sourcePaths: Array.from(new Set(bucket.entries.map((entry) => entry.file.path))),
      manualMembership: bucket.manualMembership,
      titleSource,
      reason,
    });
  }
  groups.sort((left, right) => naturalCompare(left.folderTitle, right.folderTitle));
  return groups;
}

/** Series tree built from real identified/confirmed series entries only. */
export function seriesTreesFromEntries(entries: Entry[]): SeriesTree[] {
  const items = entries
    .filter((entry) => entry.status === 'identified' && entry.chosen?.kind === 'series')
    .map((entry, index) => buildMediaItem(entry, null, index))
    .filter((item): item is MediaItem => item !== null);
  return aggregateSeries(items);
}

export interface ReadOnlyPreviewSummary {
  filesFound: number;
  identified: number;
  grouped: number;
  unassigned: number;
  versionGroups: number;
  needsReview: number;
  folderDerived: number;
  seriesTrees: SeriesTree[];
  legacyGroups: LegacyFolderGroup[];
  removedFromGroup: Entry[];
}

/** Read-only preview summary: never writes files or database rows. */
export function buildReadOnlyPreview(
  entries: Entry[],
  manualGroups: ManualGroupMap = {}
): ReadOnlyPreviewSummary {
  const visible = entries.filter((entry) => entry.status !== 'ignored');
  const legacyGroups = legacyFolderGroups(entries, manualGroups).filter(
    (group) => !group.ignored && shouldDisplayLegacyGroup(group)
  );
  const seriesTrees = seriesTreesFromEntries(visible);
  const versionData = analyzeVersions(entries);
  const groupedPaths = new Set(legacyGroups.flatMap((group) => group.sourcePaths.map(normalizePath)));
  return {
    filesFound: visible.length,
    identified: visible.filter((entry) => entry.status === 'identified').length,
    grouped: legacyGroups.length + seriesTrees.length,
    unassigned: visible.filter((entry) =>
      ['unknown', 'needs_review', 'multiple_matches', 'pending', 'technical_error'].includes(
        entry.status
      )
    ).length,
    versionGroups: versionData.groups.filter((group) => group.items.length > 1).length,
    needsReview:
      visible.filter((entry) =>
        ['needs_review', 'multiple_matches', 'technical_error'].includes(entry.status)
      ).length + legacyGroups.filter((group) => group.needsReview).length,
    folderDerived: visible.filter(
      (entry) => entry.result?.titleSource === 'parent_folder'
    ).length +
      legacyGroups.filter((group) => group.titleSource === 'parent_folder').length,
    seriesTrees,
    legacyGroups,
    removedFromGroup: visible.filter((entry) => entry.decision?.removedFromGroup),
  };
}

/**
 * Organizer series guard mirrored by the backend enqueue gate. Returns a
 * Persian reason when automatic transfer must stop, or null when it is safe.
 * A missing season number is allowed and never turned into Season 01.
 */
export function seriesTransferBlockReason(
  item: MediaItem,
  tech: { season: number | null; episode: number | null; mediaRole: string }
): string | null {
  if (!isSeriesMediaItem(item)) return null;
  const seriesId = item.seriesId?.trim() || '';
  if (!seriesId) {
    return 'هویت سریال از کاتالوگ مشخص نیست؛ انتقال خودکار متوقف شد و نیاز به تأیید دستی دارد.';
  }
  if (tech.mediaRole !== 'episode') {
    return `نقش فایل برای سریال «${tech.mediaRole || 'نامشخص'}» است و به‌عنوان قسمت عادی منتقل نمی‌شود؛ بررسی دستی لازم است.`;
  }
  if (tech.episode === null) {
    return 'شماره قسمت مشخص نیست؛ انتقال خودکار سریال بدون شماره قسمت انجام نمی‌شود.';
  }
  if (tech.season !== null && (tech.season < 0 || tech.season > 99)) {
    return `شماره فصل نامعتبر است (${tech.season})؛ انتقال خودکار متوقف شد.`;
  }
  return null;
}

export function analyzeVersions(entries: Entry[]): {
  groups: VersionGroup[];
  duplicateCount: number;
} {
  const map = new Map<string, VersionGroup>();
  for (const entry of entries) {
    if (!entry.chosen) continue;
    if (entry.status === 'ignored') continue;
    const tech = parseTech(
      entry.file.fileName,
      entry.result,
      entry.file.relativePath || entry.file.path,
      entry.decision
    );
    // Episode identity is shared with the series tree (mediaIdentityKeys):
    // real versions of one numbered episode collapse into one group; unknown
    // episode numbers, extras and trailers keep their own per-file group.
    const identityItem = buildMediaItem(entry, null, 0);
    const key = entry.chosen.kind === 'movie' && entry.chosen.id && tech.mediaRole !== 'extra'
      ? `movie:${entry.chosen.id}` : identityItem
      ? mediaIdentityKeys(identityItem).episodeKey
      : `${entry.chosen.id}|${tech.season ?? ''}|${tech.episode ?? ''}|${tech.mediaRole}|file:${hashPath(entry.file.path)}`;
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
      const signature = normalizePath(item.entry.file.path);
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
