import { moveMediaToDriveNative } from '../lib/desktop/media';
import { isDesktop } from '../lib/desktop/tauri';
import type {
  DriveCategoryKey,
  MediaItem,
  RoutingPlan,
  StorageDrive,
} from '../types/media';

const DRIVES_STORAGE_KEY = 'cinemamac_drives_v1';

export const DEFAULT_DRIVES: StorageDrive[] = [
  {
    id: 'drive-movies-main',
    name: 'هارد ۱ · فیلم‌های سینمایی',
    rootLabel: 'D:\\CinemaArchive',
    capacityGB: 2000,
    usedGB: 840,
    allowedCategories: ['movie'],
    preferredCountries: [],
    pathTemplate: '{type}/{country}/{title}',
    isDefault: true,
    createdAt: 1730000000000,
  },
  {
    id: 'drive-series-anim',
    name: 'هارد ۲ · سریال و انیمیشن',
    rootLabel: 'E:\\SeriesAndAnimation',
    capacityGB: 4000,
    usedGB: 1420,
    allowedCategories: ['series', 'animation_movie', 'animation_series'],
    preferredCountries: [],
    pathTemplate: '{type}/{subtype}/{country}/{title}',
    isDefault: false,
    createdAt: 1730000100000,
  },
];

// Session-only FileSystemDirectoryHandle bindings for real browser copy/move
const connectedDriveHandles = new Map<string, FileSystemDirectoryHandle>();
const connectedSourceHandles = new Map<string, FileSystemDirectoryHandle>();

export function setConnectedDriveHandle(driveId: string, handle: FileSystemDirectoryHandle): void {
  connectedDriveHandles.set(driveId, handle);
}

export function getConnectedDriveHandle(driveId: string): FileSystemDirectoryHandle | undefined {
  return connectedDriveHandles.get(driveId);
}

export function setConnectedSourceHandle(itemId: string, handle: FileSystemDirectoryHandle): void {
  connectedSourceHandles.set(itemId, handle);
}

export function getConnectedSourceHandle(itemId: string): FileSystemDirectoryHandle | undefined {
  return connectedSourceHandles.get(itemId);
}

export function isDirectoryPickerSupported(): boolean {
  return typeof window !== 'undefined' && 'showDirectoryPicker' in window;
}

export function loadDrives(): StorageDrive[] {
  try {
    const raw = localStorage.getItem(DRIVES_STORAGE_KEY);
    if (!raw) {
      localStorage.setItem(DRIVES_STORAGE_KEY, JSON.stringify(DEFAULT_DRIVES));
      return DEFAULT_DRIVES;
    }
    const parsed = JSON.parse(raw);
    if (Array.isArray(parsed) && parsed.length > 0) {
      // داده‌های قدیمی/خراب localStorage باعث خطای رندر و صفحه سیاه می‌شدند.
      return parsed
        .filter((entry) => entry && typeof entry === 'object')
        .map((entry, index) => normalizeDrive(entry as Partial<StorageDrive>, index));
    }
    return DEFAULT_DRIVES;
  } catch {
    return DEFAULT_DRIVES;
  }
}

const ALL_CATEGORIES: DriveCategoryKey[] = [
  'movie',
  'series',
  'animation_movie',
  'animation_series',
];

/** هر رکورد هارد را به شکل کامل و امن تبدیل می‌کند تا رندر هرگز با خطا متوقف نشود. */
export function normalizeDrive(
  raw: Partial<StorageDrive> | null | undefined,
  index = 0
): StorageDrive {
  const capacity = Number(raw?.capacityGB);
  const used = Number(raw?.usedGB);
  const categories = Array.isArray(raw?.allowedCategories)
    ? raw!.allowedCategories.filter((key): key is DriveCategoryKey =>
        ALL_CATEGORIES.includes(key as DriveCategoryKey)
      )
    : ALL_CATEGORIES;
  return {
    id: String(raw?.id || `drive-${index + 1}`),
    name: String(raw?.name || `هارد ${index + 1}`),
    rootLabel: String(raw?.rootLabel || 'Archive'),
    capacityGB: Number.isFinite(capacity) ? Math.max(0, capacity) : 2000,
    usedGB: Number.isFinite(used) ? Math.max(0, used) : 0,
    allowedCategories: categories,
    preferredCountries: Array.isArray(raw?.preferredCountries)
      ? raw!.preferredCountries.filter((country) => typeof country === 'string')
      : [],
    pathTemplate:
      typeof raw?.pathTemplate === 'string' && raw.pathTemplate.trim()
        ? raw.pathTemplate
        : '{type}/{subtype}/{country}/{title}',
    isDefault: Boolean(raw?.isDefault),
    createdAt: Number.isFinite(Number(raw?.createdAt))
      ? Number(raw?.createdAt)
      : Date.now(),
  };
}

export function saveDrives(drives: StorageDrive[]): void {
  try {
    localStorage.setItem(DRIVES_STORAGE_KEY, JSON.stringify(drives));
  } catch {
    // Ignore quota issues
  }
}

export function getDriveCategoryKey(item: Pick<MediaItem, 'mediaType' | 'animationFormat'>): DriveCategoryKey {
  if (item.mediaType === 'animation') {
    return item.animationFormat === 'series' ? 'animation_series' : 'animation_movie';
  }
  return item.mediaType;
}

export function getCategoryLabelFa(key: DriveCategoryKey): string {
  switch (key) {
    case 'movie':
      return 'فیلم سینمایی';
    case 'series':
      return 'سریال';
    case 'animation_movie':
      return 'انیمیشن سینمایی';
    case 'animation_series':
      return 'انیمیشن سریالی';
  }
}

export function sanitizePathPart(raw: string): string {
  return raw
    .replace(/[<>:"/\\|?*\x00-\x1f]/g, '')
    .replace(/\s+/g, ' ')
    .trim();
}

export function computeRoutingPlan(item: MediaItem, drives: StorageDrive[]): RoutingPlan {
  const safeDrives = drives.map((drive, index) => normalizeDrive(drive, index));
  const categoryKey = getDriveCategoryKey(item);
  let chosenDrive: StorageDrive | null = null;
  let reason = '';

  if (item.driveId) {
    const manual = safeDrives.find((d) => d.id === item.driveId);
    if (manual) {
      chosenDrive = manual;
      reason = 'انتخاب دستی هارد';
    }
  }

  if (!chosenDrive && safeDrives.length > 0) {
    let bestScore = -1;
    for (const d of safeDrives) {
      let score = 0;
      const matchesCat =
        d.allowedCategories.length === 0 || d.allowedCategories.includes(categoryKey);
      if (matchesCat) score += 100;

      const matchesCountry =
        d.preferredCountries.length > 0 &&
        (item.countries || []).some((c) =>
          d.preferredCountries.some((pc) => pc.trim().toLowerCase() === c.trim().toLowerCase())
        );
      if (matchesCountry) score += 60;

      const freeGB = Math.max(0, d.capacityGB - d.usedGB);
      const freeRatio = d.capacityGB > 0 ? freeGB / d.capacityGB : 0;
      // توزیع متوازن بر اساس نسبت فضای آزاد، نه فقط ظرفیت خام.
      score += freeRatio * 40;
      if (freeRatio < 0.1) score -= 25;
      if (d.isDefault) score += 5;

      if (score > bestScore) {
        bestScore = score;
        chosenDrive = d;
      }
    }

    if (chosenDrive) {
      const hasCountryRule =
        chosenDrive.preferredCountries.length > 0 &&
        (item.countries || []).some((c) =>
          chosenDrive!.preferredCountries.some(
            (pc) => pc.trim().toLowerCase() === c.trim().toLowerCase()
          )
        );
      reason = hasCountryRule
        ? `تطابق نوع (${getCategoryLabelFa(categoryKey)}) و کشور و توزیع متوازن فضای آزاد`
        : `تطابق خودکار با دسته «${getCategoryLabelFa(categoryKey)}» و فضای آزاد`;
    }
  }

  return buildPlanForDrive(item, chosenDrive, reason, categoryKey);
}

/** ساخت مسیر پوشه برای هارد انتخاب‌شده (مشترک بین تک‌اثر و چیدمان گروهی). */
export function buildPlanForDrive(
  item: MediaItem,
  drive: StorageDrive | null,
  reason?: string,
  categoryKey = getDriveCategoryKey(item)
): RoutingPlan {
  const primaryCountry =
    item.countries && item.countries.length > 0
      ? sanitizePathPart(item.countries[0])
      : 'سایر کشورها';

  const typeFolder =
    item.mediaType === 'animation'
      ? 'انیمیشن'
      : item.mediaType === 'series'
      ? 'سریال'
      : 'فیلم سینمایی';

  const subtypeFolder =
    item.mediaType === 'animation'
      ? item.animationFormat === 'series'
        ? 'انیمیشن سریالی'
        : 'انیمیشن سینمایی'
      : '';

  const baseTitle = sanitizePathPart(item.originalTitle || item.title || 'Untitled');
  const titleFolder = item.year ? `${baseTitle} (${item.year})` : baseTitle;

  const template = drive?.pathTemplate || '{type}/{subtype}/{country}/{title}';
  const seriesLike =
    item.mediaType === 'series' ||
    (item.mediaType === 'animation' && item.animationFormat === 'series');
  const seasonFolder =
    seriesLike && item.seasonNumber && item.seasonNumber > 0
      ? `Season ${String(item.seasonNumber).padStart(2, '0')}`
      : '';
  const hasSeasonToken = template.includes('{season}');
  const builtSegments = template
    .replace(/\{type\}/g, typeFolder)
    .replace(/\{subtype\}/g, subtypeFolder)
    .replace(/\{country\}/g, primaryCountry)
    .replace(/\{title\}/g, titleFolder)
    .replace(/\{season\}/g, seasonFolder)
    .split('/')
    .map((seg) => sanitizePathPart(seg))
    .filter(Boolean);
  // Never invent a season folder when the season is unknown.
  if (!hasSeasonToken && seasonFolder) builtSegments.push(seasonFolder);
  const built = builtSegments.join('/');

  const root = drive?.rootLabel?.replace(/[\\/]+$/, '') || 'Archive';
  const separator = root.includes('\\') ? '\\' : '/';
  const fullDisplayPath = `${root}${separator}${built.split('/').join(separator)}`;

  return {
    drive: drive,
    categoryKey,
    relativeFolderPath: built,
    fullDisplayPath,
    reason: reason || 'هیچ هاردی تعریف نشده است',
  };
}

/**
 * چیدمان گروهی: فضای آزاد هر هارد را در طول تخصیص کاهش می‌دهد تا فیلم‌ها
 * به‌جای ریختن روی یک هارد، به‌صورت متوازن توزیع شوند.
 */
export function planBulkRouting(
  items: MediaItem[],
  drives: StorageDrive[]
): Array<{ item: MediaItem; plan: RoutingPlan }> {
  const safeDrives = drives.map((drive, index) => normalizeDrive(drive, index));
  if (safeDrives.length === 0) {
    return items.map((item) => ({ item, plan: buildPlanForDrive(item, null) }));
  }

  const virtualFreeGB = new Map<string, number>();
  for (const drive of safeDrives) {
    virtualFreeGB.set(drive.id, Math.max(0, drive.capacityGB - drive.usedGB));
  }

  const results: Array<{ item: MediaItem; plan: RoutingPlan }> = [];

  for (const item of items) {
    const category = getDriveCategoryKey(item);
    const sizeGB = Math.max(0, item.mediaFiles?.totalSizeBytes || 0) / 1073741824;
    const manual = item.driveId
      ? safeDrives.find((drive) => drive.id === item.driveId)
      : undefined;
    const candidates = manual ? [manual] : safeDrives;

    let best: { drive: StorageDrive; score: number } | null = null;
    for (const drive of candidates) {
      const categories = drive.allowedCategories;
      if (categories.length > 0 && !categories.includes(category) && !manual) continue;
      const free = virtualFreeGB.get(drive.id) ?? 0;
      if (!manual && sizeGB > 0 && free < sizeGB + 5) continue;

      let score = categories.includes(category) ? 100 : 0;
      if (
        drive.preferredCountries.length > 0 &&
        (item.countries || []).some((country) =>
          drive.preferredCountries.some(
            (preferred) => preferred.trim().toLowerCase() === country.trim().toLowerCase()
          )
        )
      ) {
        score += 60;
      }
      if (drive.isDefault) score += 5;
      const ratio = drive.capacityGB > 0 ? free / drive.capacityGB : 0;
      score += ratio * 40;
      if (ratio < 0.1) score -= 25;
      score += Math.min(20, Math.max(0, free - sizeGB) / 10);

      if (
        !best ||
        score > best.score ||
        (score === best.score &&
          free > (virtualFreeGB.get(best.drive.id) ?? 0))
      ) {
        best = { drive, score };
      }
    }

    if (!best) {
      results.push({ item, plan: buildPlanForDrive(item, null) });
      continue;
    }
    virtualFreeGB.set(
      best.drive.id,
      Math.max(0, (virtualFreeGB.get(best.drive.id) ?? 0) - sizeGB)
    );
    results.push({
      item,
      plan: buildPlanForDrive(
        item,
        best.drive,
        manual ? 'انتخاب دستی هارد' : 'توزیع متوازن بر اساس نوع و فضای آزاد'
      ),
    });
  }

  return results;
}

async function ensureNestedDirectory(
  rootHandle: FileSystemDirectoryHandle,
  segments: string[]
): Promise<FileSystemDirectoryHandle> {
  let curr = rootHandle;
  for (const seg of segments) {
    const clean = sanitizePathPart(seg);
    if (!clean) continue;
    curr = await curr.getDirectoryHandle(clean, { create: true });
  }
  return curr;
}

export async function executeBrowserDriveTransfer(params: {
  item: MediaItem;
  plan: RoutingPlan;
  files: File[];
  deleteFromSource: boolean;
  onProgress?: (pct: number, currentFile: string) => void;
}): Promise<{
  ok: boolean;
  movedCount: number;
  message: string;
  destinationPath?: string;
  posterPath?: string | null;
  trailerPath?: string | null;
  metadataPath?: string | null;
  seasonFolderPaths?: Array<{ seasonNumber: number; folderPath: string | null }>;
  warnings?: string[];
}> {
  const { item, plan, files, deleteFromSource, onProgress } = params;
  if (!plan.drive) {
    return { ok: false, movedCount: 0, message: 'ابتدا یک هارد مقصد تعریف یا انتخاب کنید.' };
  }

  // نسخه دسکتاپ: انتقال واقعی و اتمیک با Rust (fایل‌های حجیم و بین هاردها)
  if (isDesktop()) {
    return moveMediaToDriveNative({
      item,
      plan,
      deleteSource: deleteFromSource,
      onProgress,
    });
  }

  const destHandle = getConnectedDriveHandle(plan.drive.id);
  if (!destHandle) {
    return {
      ok: false,
      movedCount: 0,
      message: `پوشه واقعی هارد «${plan.drive.name}» به مرورگر متصل نشده است. از دکمه اتصال پوشه یا اسکریپت انتقال استفاده کنید.`,
    };
  }

  if (files.length === 0) {
    return {
      ok: false,
      movedCount: 0,
      message: 'فایل ویدیویی این عنوان در نشست فعلی انتخاب نشده است.',
    };
  }

  try {
    const baseSegments = plan.relativeFolderPath.split('/').filter(Boolean);
    const targetRootDir = await ensureNestedDirectory(destHandle, baseSegments);

    // Also write clean metadata.json alongside media
    try {
      const metaHandle = await targetRootDir.getFileHandle('metadata.json', { create: true });
      const writable = await metaHandle.createWritable();
      await writable.write(
        JSON.stringify(
          {
            title: item.title,
            originalTitle: item.originalTitle,
            year: item.year,
            mediaType: item.mediaType,
            animationFormat: item.animationFormat,
            countries: item.countries,
            genres: item.genres,
            director: item.director,
            cast: item.cast,
            seasons: item.seasons,
            rating: item.rating,
          },
          null,
          2
        )
      );
      await writable.close();
    } catch {
      // Optional sidecar failure should not abort media transfer
    }

    let movedCount = 0;
    const isSeriesLike =
      item.mediaType === 'series' ||
      (item.mediaType === 'animation' && item.animationFormat === 'series');

    for (let idx = 0; idx < files.length; idx++) {
      const file = files[idx];
      onProgress?.(Math.round((idx / files.length) * 100), file.name);

      let writeDir = targetRootDir;
      if (isSeriesLike) {
        const rel =
          (file as File & { relativeFolderPath?: string }).relativeFolderPath ||
          file.webkitRelativePath ||
          '';
        const segs = rel.split('/').filter(Boolean);
        let seasonSubfolder = '';
        if (segs.length >= 3) {
          seasonSubfolder = segs[1];
        } else if (item.seasons && item.seasons.length > 0) {
          const matchedSeason = item.seasons.find((s) =>
            s.episodeFiles?.includes(file.name)
          );
          if (matchedSeason) {
            seasonSubfolder = `Season ${String(matchedSeason.seasonNumber).padStart(2, '0')}`;
          }
        }
        if (seasonSubfolder) {
          writeDir = await ensureNestedDirectory(targetRootDir, [seasonSubfolder]);
        }
      }

      const fileHandle = await writeDir.getFileHandle(file.name, { create: true });
      const writable = await fileHandle.createWritable();
      await writable.write(file);
      await writable.close();
      movedCount += 1;
    }

    if (deleteFromSource) {
      const srcHandle = getConnectedSourceHandle(item.id);
      if (srcHandle) {
        for (const file of files) {
          try {
            await srcHandle.removeEntry(file.name);
          } catch {
            // Nested or permission-protected source entries may remain safely
          }
        }
      }
    }

    onProgress?.(100, 'تکمیل شد');
    return {
      ok: true,
      movedCount,
      message: `${movedCount} فایل با موفقیت به مسیر «${plan.fullDisplayPath}» منتقل شد.`,
    };
  } catch (err) {
    return {
      ok: false,
      movedCount: 0,
      message:
        err instanceof Error
          ? `خطا در انتقال فایل: ${err.message}`
          : 'انتقال فایل در مرورگر انجام نشد.',
    };
  }
}

export function generateMoveScripts(
  items: Array<{ item: MediaItem; plan: RoutingPlan }>,
  format: 'powershell' | 'bash'
): string {
  if (format === 'powershell') {
    const lines = [
      '# اسکریپت انتقال خودکار فایل‌ها به پوشه استاندارد سینماتک مک (Windows PowerShell)',
      '$ErrorActionPreference = "Stop"',
      '',
    ];
    for (const { item, plan } of items) {
      const srcName = item.mediaFiles?.primaryFileName || item.folderName || `${item.title}.mkv`;
      const dest = plan.fullDisplayPath.replace(/\//g, '\\');
      lines.push(`# ${item.title} (${plan.reason})`);
      lines.push(`$dest = "${dest}"`);
      lines.push(`New-Item -ItemType Directory -Force -Path $dest | Out-Null`);
      lines.push(`# مسیر فایل مبدأ خود را در خط زیر جایگزین و اجرا کنید:`);
      lines.push(`# Move-Item -LiteralPath ".\\${srcName}" -Destination $dest -Force`);
      lines.push('');
    }
    return lines.join('\n');
  }

  const lines = [
    '#!/usr/bin/env bash',
    '# اسکریپت انتقال خودکار فایل‌ها به پوشه استاندارد سینماتک مک (macOS / Linux)',
    'set -e',
    '',
  ];
  for (const { item, plan } of items) {
    const srcName = item.mediaFiles?.primaryFileName || item.folderName || `${item.title}.mkv`;
    const dest = plan.fullDisplayPath.replace(/\\/g, '/');
    lines.push(`# ${item.title} (${plan.reason})`);
    lines.push(`DEST="${dest}"`);
    lines.push(`mkdir -p "$DEST"`);
    lines.push(`# mv "./${srcName}" "$DEST/"`);
    lines.push('');
  }
  return lines.join('\n');
}
