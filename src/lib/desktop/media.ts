import type { MediaItem, RoutingPlan, StorageDrive } from '../../types/media';
import type { ScannedVideoScanResult } from '../../utils/mediaScanner';
import {
  invokeCommand,
  isDesktop,
  listenDesktopEvent,
  toDisplayError,
} from './tauri';
import type {
  NativeAssetResult,
  NativeMoveResult,
  NativeScanResult,
  SystemDriveInfo,
  TransferProgressPayload,
} from './types';

export interface NativeTransferResult {
  ok: boolean;
  movedCount: number;
  message: string;
  destinationPath?: string;
  posterPath?: string | null;
  trailerPath?: string | null;
  metadataPath?: string | null;
  seasonFolderPaths?: Array<{ seasonNumber: number; folderPath: string | null }>;
  warnings?: string[];
}

/** باز کردن دیالوگ سیستم ویندوز و اسکن فایل/پوشه انتخاب‌شده با Rust. */
export async function pickAndScanMedia(): Promise<NativeScanResult | null> {
  if (!isDesktop()) return null;
  try {
    return await invokeCommand<NativeScanResult | null>('pick_media_folder');
  } catch (error) {
    throw new Error(toDisplayError(error, 'اسکن مسیر انتخاب‌شده ناموفق بود.'));
  }
}

export async function pickAndScanFile(): Promise<NativeScanResult | null> {
  if (!isDesktop()) return null;
  try {
    return await invokeCommand<NativeScanResult | null>('pick_media_file');
  } catch (error) {
    throw new Error(toDisplayError(error, 'اسکن فایل انتخاب‌شده ناموفق بود.'));
  }
}

export async function scanMediaPath(path: string): Promise<NativeScanResult> {
  return invokeCommand<NativeScanResult>('scan_media_path', { path });
}

export async function pickDirectory(title?: string): Promise<string | null> {
  if (!isDesktop()) return null;
  return invokeCommand<string | null>('pick_directory', { title: title ?? null });
}

export interface NativeNewEpisodesResult {
  ok: boolean;
  addedFiles: string[];
  skippedExisting: number;
  conflicts: string[];
  destinationPath: string;
  seasonFolderPaths: Array<{ seasonNumber: number; folderPath: string | null }>;
  warnings: string[];
  message: string;
}

/** افزودن فقط قسمت‌های تازه به سریال منتقل‌شده (با انتقال واقعی در Rust). */
export async function addNewEpisodesNative(params: {
  mediaId: string;
  driveId: string;
  sourceFolder: string;
  deleteSource?: boolean;
  onProgress?: (percent: number, message: string) => void;
}): Promise<NativeNewEpisodesResult> {
  const { mediaId, driveId, sourceFolder, deleteSource = true, onProgress } = params;
  if (!isDesktop()) {
    return {
      ok: false,
      addedFiles: [],
      skippedExisting: 0,
      conflicts: [],
      destinationPath: '',
      seasonFolderPaths: [],
      warnings: [],
      message: 'افزودن قسمت جدید فقط در نسخه دسکتاپ در دسترس است.',
    };
  }
  const unlisten = onProgress
    ? await listenDesktopEvent<TransferProgressPayload>('transfer-progress', (payload) => {
        if (payload.mediaId !== mediaId) return;
        onProgress(
          Math.round(payload.percent),
          payload.message || payload.fileName || 'در حال انتقال قسمت تازه...'
        );
      })
    : () => undefined;
  try {
    const result = await invokeCommand<NativeNewEpisodesResult>('add_new_episodes', {
      mediaId,
      driveId,
      sourceFolder,
      deleteSource,
      verifyHash: false,
    });
    return result;
  } finally {
    unlisten();
  }
}

export async function detectSystemDrives(): Promise<SystemDriveInfo[]> {
  if (!isDesktop()) return [];
  return invokeCommand<SystemDriveInfo[]>('detect_system_drives');
}

/** نتیجه اسکن بومی را به ساختار آشنای رابط کاربری تبدیل می‌کند. */
export function nativeScanToScannedResult(
  scan: NativeScanResult
): ScannedVideoScanResult {
  return {
    scanId: `native-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
    kind: scan.kind,
    suggestedMediaType: scan.suggestedMediaType,
    suggestedAnimationFormat: scan.suggestedAnimationFormat,
    title: scan.title,
    year: scan.year,
    rootFolderName: scan.rootFolderName,
    mediaFiles: {
      primaryFileName: scan.primaryFileName,
      totalSizeBytes: scan.totalSizeBytes,
      format: scan.format,
      sourcePathHint: scan.sourcePath,
      seasonFoldersCount: scan.seasonsCount ?? undefined,
      importedAt: Date.now(),
    },
    seasons: scan.seasons,
    seasonsCount: scan.seasonsCount,
    episodesCount: scan.episodesCount,
    filesCount: scan.filesCount,
    sourcePath: scan.sourcePath,
  };
}

/**
 * همه مسیرهای ممکن مبدأ یک اثر: مسیر ثبت‌شده در SQLite، متادیتای اسکن و
 * مسیر فایل اصلی. برای سریال، مسیر پوشه فصل هم مرجع است.
 */
export function itemSourceCandidates(item: MediaItem): string[] {
  const raw = [
    item.sourcePath,
    item.mediaFiles?.sourcePathHint,
    item.mediaFiles?.primaryFilePath,
    ...(item.seasons ?? []).map((season) => season.folderPath),
  ];
  const seen = new Set<string>();
  const result: string[] = [];
  for (const value of raw) {
    const trimmed = value?.trim();
    if (!trimmed) continue;
    const key = trimmed.replace(/[\\/]+$/, '').toLowerCase();
    if (seen.has(key)) continue;
    seen.add(key);
    result.push(trimmed);
  }
  return result;
}

/** بهترین مسیر مبدأ موجود این اثر (یا null). */
export function resolveItemSourcePath(item: MediaItem): string | null {
  const candidates = itemSourceCandidates(item);
  return candidates[0] ?? null;
}

/**
 * انتقال واقعی فایل روی دیسک از طریق Rust و گوش دادن به رویداد پیشرفت.
 */
export async function moveMediaToDriveNative(params: {
  item: MediaItem;
  plan: RoutingPlan;
  deleteSource: boolean;
  onProgress?: (percent: number, message: string) => void;
}): Promise<NativeTransferResult> {
  const { item, plan, deleteSource, onProgress } = params;

  if (!isDesktop()) {
    return {
      ok: false,
      movedCount: 0,
      message: 'انتقال مستقیم فایل فقط در نسخه دسکتاپ در دسترس است.',
    };
  }
  if (!plan.drive) {
    return {
      ok: false,
      movedCount: 0,
      message: 'ابتدا یک هارد مقصد تعریف یا انتخاب کنید.',
    };
  }
  // مسیر مطلق در فیلد موجود mediaFiles.sourcePathHint نگهداری می‌شود.
  // مسیر مطلق ممکن است در sourcePath، sourcePathHint یا مسیر فایل اصلی باشد.
  const sourcePath = resolveItemSourcePath(item) ?? '';
  if (!sourcePath) {
    return {
      ok: false,
      movedCount: 0,
      message:
        'مسیر واقعی فایل/پوشه این اثر ثبت نشده است. از دکمه «انتخاب با دیالوگ ویندوز» استفاده کنید.',
    };
  }
  if (item.organizationStatus === 'moved') {
    return {
      ok: false,
      movedCount: 0,
      message: item.targetFolderPath
        ? `این اثر قبلاً به «${item.targetFolderPath}» منتقل شده است و انتقال دوباره لازم نیست.`
        : 'این اثر قبلاً منتقل شده است؛ برای انتقال دوباره ابتدا مسیر پوشه مقصد را بررسی کنید.',
    };
  }

  const unlisten = onProgress
    ? await listenDesktopEvent<TransferProgressPayload>(
        'transfer-progress',
        (payload) => {
          if (payload.mediaId !== item.id) return;
          onProgress(
            Math.round(payload.percent),
            payload.message || payload.fileName || 'در حال انتقال...'
          );
        }
      )
    : () => undefined;

  try {
    // اگر آیتم تازه اضافه شده و هنوز در SQLite نیست، پیش از انتقال ثبت می‌شود
    // تا فرمان بومی بتواند آن را بخواند (وگرنه «مسیر مبدأ» پیدا نمی‌شد).
    await invokeCommand<void>('upsert_media_item', { item }).catch(() => undefined);
    const result = await invokeCommand<NativeMoveResult>('move_media_to_drive', {
      mediaId: item.id,
      driveId: plan.drive.id,
      deleteSource,
      sourcePath,
      verifyHash: false,
    });
    return {
      ok: result.ok,
      movedCount: result.movedFiles,
      message:
        result.warnings && result.warnings.length > 0
          ? `${result.message} هشدار: ${result.warnings.join(' | ')}`
          : result.message,
      destinationPath: result.destinationPath,
      posterPath: result.posterPath ?? null,
      trailerPath: result.trailerPath ?? null,
      metadataPath: result.metadataPath ?? null,
      seasonFolderPaths: result.seasonFolderPaths ?? [],
      warnings: result.warnings ?? [],
    };
  } catch (error) {
    return {
      ok: false,
      movedCount: 0,
      message: toDisplayError(error, 'انتقال فایل انجام نشد.'),
    };
  } finally {
    unlisten();
  }
}

/**
 * ذخیره دوباره پوستر، تریلر و metadata.json در پوشه اختصاصی فیلم.
 * فقط در نسخه دسکتاپ کار می‌کند و خطای شبکه باعث از دست رفتن ویدیو نمی‌شود.
 */
export async function downloadMediaAssets(mediaId: string): Promise<NativeAssetResult> {
  return invokeCommand<NativeAssetResult>('download_media_assets', { mediaId });
}

/** یافتن هارد ثبت‌شده متناظر با یک درایو سیستم (برای ساخت خودکار تنظیمات). */
export function findDriveByPath(
  drives: StorageDrive[],
  path: string
): StorageDrive | undefined {
  const normalized = path.replace(/[\\/]+$/, '').toLowerCase();
  return drives.find((drive) => {
    const root = drive.rootLabel.replace(/[\\/]+$/, '').toLowerCase();
    return root === normalized;
  });
}
