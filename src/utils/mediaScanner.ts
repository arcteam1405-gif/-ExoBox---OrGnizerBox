import type { AnimationFormat, MediaFileMeta, MediaType, SeasonInfo } from '../types/media';
import { cleanMediaTitle } from './htmlParser';
import { syncSeriesSeasons } from './seasons';
import { isAnimationName } from '../lib/desktop/mediaKind';

const VIDEO_EXTENSIONS = new Set([
  'mp4',
  'mkv',
  'avi',
  'mov',
  'webm',
  'm4v',
  'ts',
  'wmv',
  'flv',
  'mpg',
  'mpeg',
]);

export interface ScannedVideoScanResult {
  scanId: string;
  kind: 'movie_file' | 'series_folder';
  /** مسیر واقعی روی دیسک؛ فقط در نسخه دسکتاپ (اسکن با Rust) پر می‌شود. */
  sourcePath?: string;
  suggestedMediaType: MediaType;
  suggestedAnimationFormat?: AnimationFormat;
  title: string;
  year: number | null;
  rootFolderName: string;
  mediaFiles: MediaFileMeta;
  seasons: SeasonInfo[];
  seasonsCount: number | null;
  episodesCount: number | null;
  filesCount: number;
}

// Keep raw File references in session memory (never inside localStorage) for direct Browser FS moves
const sessionFilesByScanId = new Map<string, File[]>();
const sessionFilesByItemId = new Map<string, File[]>();

export function registerItemSessionFiles(itemId: string, files: File[]): void {
  if (files.length > 0) {
    sessionFilesByItemId.set(itemId, files);
  }
}

export function getItemSessionFiles(itemId: string): File[] {
  return sessionFilesByItemId.get(itemId) || [];
}

export function attachScanFilesToItem(scanId: string, itemId: string): void {
  const files = sessionFilesByScanId.get(scanId);
  if (files && files.length > 0) {
    sessionFilesByItemId.set(itemId, files);
  }
}

export function isVideoFileName(fileName: string): boolean {
  const ext = fileName.split('.').pop()?.toLowerCase() || '';
  return VIDEO_EXTENSIONS.has(ext);
}

export function formatFileSize(bytes?: number): string {
  if (!bytes || bytes <= 0) return '—';
  const gb = bytes / (1024 * 1024 * 1024);
  if (gb >= 1) return `${gb.toFixed(2)} GB`;
  const mb = bytes / (1024 * 1024);
  if (mb >= 1) return `${mb.toFixed(0)} MB`;
  const kb = bytes / 1024;
  return `${kb.toFixed(0)} KB`;
}

function toLatinDigits(str: string): string {
  return str
    .replace(/[۰-۹]/g, (d) => String(d.charCodeAt(0) - 1776))
    .replace(/[٠-٩]/g, (d) => String(d.charCodeAt(0) - 1632));
}

function parseSeasonNumberFromFolder(folderName: string, fallbackIndex: number): number {
  const normalized = toLatinDigits(folderName);
  const sMatch =
    normalized.match(/(?:season|series|فصل|s)\s*[-_.]?\s*(\d{1,2})\b/i) ||
    normalized.match(/\b(\d{1,2})\b/);
  if (sMatch) {
    const n = Number(sMatch[1]);
    if (Number.isFinite(n) && n >= 1 && n <= 99) return n;
  }
  return fallbackIndex;
}

export function scanMediaFilesList(rawFiles: File[]): ScannedVideoScanResult | null {
  const videoFiles = rawFiles.filter((f) => isVideoFileName(f.name));
  if (videoFiles.length === 0) return null;

  const scanId = `scan-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
  sessionFilesByScanId.set(scanId, videoFiles);

  // Extract relative segments for each video file
  const entries = videoFiles.map((file) => {
    const rel =
      (file as File & { relativeFolderPath?: string }).relativeFolderPath ||
      file.webkitRelativePath ||
      file.name;
    const segments = rel.split('/').filter(Boolean);
    return { file, rel, segments };
  });

  // Detect subfolders inside a series root folder (segments length >= 3: root/seasonFolder/ep.mkv
  // or rootFolder/ep.mkv where multiple folders exist)
  const subfolderMap = new Map<string, Array<{ file: File; name: string }>>();
  let rootName = '';

  const hasNestedSeasonFolders = entries.some((e) => e.segments.length >= 3);

  if (hasNestedSeasonFolders) {
    rootName = entries.find((e) => e.segments.length >= 3)?.segments[0] || '';
    for (const entry of entries) {
      if (entry.segments.length >= 3) {
        const seasonFolder = entry.segments[1];
        const arr = subfolderMap.get(seasonFolder) || [];
        arr.push({ file: entry.file, name: entry.file.name });
        subfolderMap.set(seasonFolder, arr);
      } else if (entry.segments.length === 2) {
        // Direct file under root when mixed
        const arr = subfolderMap.get('فصل ۱') || [];
        arr.push({ file: entry.file, name: entry.file.name });
        subfolderMap.set('فصل ۱', arr);
      }
    }
  } else {
    // Check if user dropped multiple season folders directly (segments.length === 2 with >1 distinct folders)
    const topFolders = new Set(
      entries.filter((e) => e.segments.length === 2).map((e) => e.segments[0])
    );
    const allLookLikeSeasons =
      topFolders.size >= 2 &&
      Array.from(topFolders).some((name) =>
        /(?:season|فصل|\bs\d{1,2}\b)/i.test(toLatinDigits(name))
      );

    if (allLookLikeSeasons) {
      for (const entry of entries) {
        const folder = entry.segments[0];
        const arr = subfolderMap.get(folder) || [];
        arr.push({ file: entry.file, name: entry.file.name });
        subfolderMap.set(folder, arr);
      }
    }
  }

  const totalSizeBytes = videoFiles.reduce((sum, f) => sum + (f.size || 0), 0);

  if (subfolderMap.size > 0) {
    // Series folder detected: each subfolder = 1 season, videos inside = episodes
    const folderNames = Array.from(subfolderMap.keys()).sort((a, b) =>
      a.localeCompare(b, undefined, { numeric: true, sensitivity: 'base' })
    );

    const rawSeasons: SeasonInfo[] = folderNames.map((folderName, idx) => {
      const filesInSeason = (subfolderMap.get(folderName) || []).sort((a, b) =>
        a.name.localeCompare(b.name, undefined, { numeric: true, sensitivity: 'base' })
      );
      return {
        seasonNumber: parseSeasonNumberFromFolder(folderName, idx + 1),
        episodeCount: filesInSeason.length,
        folderName,
        episodeFiles: filesInSeason.map((f) => f.name),
      };
    });

    rawSeasons.sort((a, b) => a.seasonNumber - b.seasonNumber);
    const synced = syncSeriesSeasons(rawSeasons);
    const fallbackTitleSource = rootName || folderNames[0] || 'سریال جدید';
    const cleaned = cleanMediaTitle(fallbackTitleSource);
    const isAnimation = isAnimationName(fallbackTitleSource);

    const primaryExt = videoFiles[0].name.split('.').pop()?.toUpperCase() || 'VIDEO';

    return {
      scanId,
      kind: 'series_folder',
      suggestedMediaType: isAnimation ? 'animation' : 'series',
      suggestedAnimationFormat: isAnimation ? 'series' : undefined,
      title: cleaned.title,
      year: cleaned.year,
      rootFolderName: rootName || cleaned.title,
      mediaFiles: {
        primaryFileName: `${videoFiles.length} فایل ویدیویی در ${synced.seasons.length} پوشه فصل`,
        totalSizeBytes,
        format: primaryExt,
        seasonFoldersCount: synced.seasons.length,
        importedAt: Date.now(),
      },
      seasons: synced.seasons,
      seasonsCount: synced.seasonsCount,
      episodesCount: synced.episodesCount,
      filesCount: videoFiles.length,
    };
  }

  // Single Movie File (or single folder containing 1 main movie file)
  const primaryEntry = entries
    .slice()
    .sort((a, b) => (b.file.size || 0) - (a.file.size || 0))[0];
  const primaryFile = primaryEntry.file;
  const folderOrFileName =
    primaryEntry.segments.length >= 2 ? primaryEntry.segments[0] : primaryFile.name;
  const cleaned = cleanMediaTitle(folderOrFileName);
  const ext = primaryFile.name.split('.').pop()?.toUpperCase() || 'VIDEO';
  const isAnimation = isAnimationName(folderOrFileName);

  // If user selected a folder of 1 movie that clearly has multiple episode files (e.g., S01E01, E02...)
  const looksEpisodicFlat =
    videoFiles.length >= 2 &&
    videoFiles.some((f) => /S\d{1,2}E\d{1,2}|\bE\d{2}\b|قسمت/i.test(f.name));

  if (looksEpisodicFlat) {
    const epNames = videoFiles
      .map((f) => f.name)
      .sort((a, b) => a.localeCompare(b, undefined, { numeric: true, sensitivity: 'base' }));
    const synced = syncSeriesSeasons([
      {
        seasonNumber: 1,
        episodeCount: epNames.length,
        folderName: folderOrFileName,
        episodeFiles: epNames,
      },
    ]);
    return {
      scanId,
      kind: 'series_folder',
      suggestedMediaType: isAnimation ? 'animation' : 'series',
      suggestedAnimationFormat: isAnimation ? 'series' : undefined,
      title: cleaned.title,
      year: cleaned.year,
      rootFolderName: folderOrFileName,
      mediaFiles: {
        primaryFileName: `${videoFiles.length} فایل قسمت`,
        totalSizeBytes,
        format: ext,
        seasonFoldersCount: 1,
        importedAt: Date.now(),
      },
      seasons: synced.seasons,
      seasonsCount: synced.seasonsCount,
      episodesCount: synced.episodesCount,
      filesCount: videoFiles.length,
    };
  }

  return {
    scanId,
    kind: 'movie_file',
    suggestedMediaType: isAnimation ? 'animation' : 'movie',
    suggestedAnimationFormat: isAnimation ? 'movie' : undefined,
    title: cleaned.title,
    year: cleaned.year,
    rootFolderName: folderOrFileName,
    mediaFiles: {
      primaryFileName: primaryFile.name,
      totalSizeBytes,
      format: ext,
      importedAt: Date.now(),
    },
    seasons: [],
    seasonsCount: null,
    episodesCount: null,
    filesCount: videoFiles.length,
  };
}
