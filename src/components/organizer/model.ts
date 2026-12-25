import type {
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
  let match = compact.match(/^s(\d{1,2})$/);
  if (match) return Number(match[1]);
  match = compact.match(/^(?:season|series)\s+(.+)$/);
  if (match) return numberValue(match[1]);
  match = compact.match(/^فصل\s*(.+)$/);
  if (match) return numberValue(match[1]);
  match = compact.match(/^فصل(.+)$/);
  if (match) return numberValue(match[1]);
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
  if (/s\d{1,2}[ ._-]*e\d{1,3}/i.test(cleaned)) return null;
  let match = cleaned.match(/^(.+?)[ ._-]+s(\d{1,2})$/i);
  if (!match) {
    match = cleaned.match(/^(.+?)[ ._-]+(?:season|series)[ ._-]+(\d{1,2})$/i);
  }
  if (!match) return null;
  const value = Number(match[2]);
  return Number.isInteger(value) && value >= 1 && value <= 99 ? value : null;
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
  if (decision?.season !== undefined && decision.season !== null) season = decision.season;
  if (decision?.episode !== undefined && decision.episode !== null) episode = decision.episode;
  let mediaRole = decision?.mediaRole || result?.mediaRole || 'unknown';
  if (folder.extra && !decision?.mediaRole) mediaRole = 'extra';
  if (episode !== null && mediaRole === 'unknown') mediaRole = 'episode';
  return { quality, audio, season, episode, mediaRole };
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

/**
 * An entry is still "remaining" when it has no final title decision: unmatched,
 * suspected/multiple matches, pending, technical error, or rejected. Manual
 * confirmations and ignored files are never remaining; suspected matches stay in
 * this list until the user confirms them (never auto-confirmed).
 */
export function isRemainingEntry(entry: Entry): boolean {
  const decision = entry.decision;
  if (decision?.action === 'confirm' || decision?.action === 'ignore') return false;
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
  const tech = parseTech(
    entry.file.fileName,
    entry.result,
    entry.file.relativePath || entry.file.path,
    entry.decision
  );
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
    seriesId: isSeries ? title.id : null,
    seasonNumber: isSeries ? tech.season : null,
    episodeNumber: isSeries ? tech.episode : null,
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
  const title = (item.originalTitle || item.title || '').trim().toLowerCase();
  return `title:${title}`;
}

export function isSeriesMediaItem(item: MediaItem): boolean {
  return (
    item.mediaType === 'series' ||
    (item.mediaType === 'animation' && item.animationFormat === 'series')
  );
}

export function aggregateSeries(items: MediaItem[]): SeriesTree[] {
  const trees = new Map<string, SeriesTree>();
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
    let seasonNode = tree.seasons.find((node) => node.key === seasonKey);
    if (!seasonNode) {
      seasonNode = { key: seasonKey, season, episodes: [] };
      tree.seasons.push(seasonNode);
    }
    // Known episode numbers group versions of the same episode together.
    // Unknown episode numbers stay separate files instead of a fake episode.
    const episodeKey =
      episode === null
        ? `${seriesId}|${seasonKey}|unknown:${item.id}`
        : `${seriesId}|${seasonKey}|episode:${episode}`;
    let episodeNode = seasonNode.episodes.find((node) => node.key === episodeKey);
    if (!episodeNode) {
      episodeNode = { key: episodeKey, seriesId, season, episode, files: [] };
      seasonNode.episodes.push(episodeNode);
      tree.episodesCount += 1;
    }
    episodeNode.files.push(file);
  }
  const treesList = Array.from(trees.values());
  for (const tree of treesList) {
    for (const seasonNode of tree.seasons) {
      seasonNode.episodes.sort((left, right) => {
        if (left.episode === null && right.episode === null) return 0;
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
  if (tech.season !== null && tech.season < 1) {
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
    // Episode identity is series + season + episode. Series files with an
    // unknown episode number must not collapse into one "unknown" episode;
    // each keeps its own group. Extra/trailer files never join an episode group.
    const isSeries = entry.chosen.kind === 'series';
    let key = `${entry.chosen.id}|${tech.season ?? ''}|${tech.episode ?? ''}|${tech.mediaRole}`;
    if (tech.mediaRole !== 'episode' || (isSeries && tech.episode === null)) {
      key = `${key}|file:${hashPath(entry.file.path)}`;
    }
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
