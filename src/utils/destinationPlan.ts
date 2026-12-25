/**
 * Pure destination-path planning and comparison rules.
 *
 * Kept free of Tauri imports so the same deterministic rules can be unit
 * tested and mirrored by the Rust backend (`commands/drives.rs`,
 * `commands/organizer/series.rs`, `fsutil::sanitize_path_part`).
 */
import type { DriveCategoryKey, MediaItem, RoutingPlan, StorageDrive } from '../types/media';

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

/**
 * Mirror of Rust `fsutil::sanitize_path_part` so the preview path and the
 * destination the backend computes are identical: invalid/control characters
 * become spaces, whitespace collapses, trailing dots are removed and the
 * segment is capped at 100 characters (Windows safety).
 */
export function sanitizePathPart(raw: string): string {
  const replaced = raw.replace(/[<>:"/\\|?*\x00-\x1f\x7f]/g, ' ');
  const trimmed = replaced.replace(/\s+/g, ' ').trim().replace(/\.+$/, '').trim();
  const limited = Array.from(trimmed).slice(0, 100).join('');
  return limited.trim().replace(/\.+$/, '').trim();
}

/** Case/slash-insensitive destination comparison (same rules as the backend). */
export function normalizeDestinationText(value: string): string {
  return value
    .trim()
    .replace(/\\/g, '/')
    .replace(/\/{2,}/g, '/')
    .replace(/\/+$/, '')
    .toLowerCase();
}

export function sameDestinationPath(left: string, right: string): boolean {
  return left.trim().length > 0 && normalizeDestinationText(left) === normalizeDestinationText(right);
}

/** Final file path = previewed destination folder + original file name. */
export function destinationFileFor(plan: RoutingPlan, fileName: string): string {
  const folder = plan.fullDisplayPath || '';
  if (!folder) return '';
  const separator = folder.includes('\\') ? '\\' : '/';
  return `${folder.replace(/[\\/]+$/, '')}${separator}${fileName}`;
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

  const baseTypeFolder =
    item.mediaType === 'animation'
      ? 'انیمیشن'
      : item.mediaType === 'series'
      ? 'سریال'
      : 'فیلم سینمایی';
  // Mirror Rust `item_is_children` / `resolve_kids`.
  const rating = (item.ageRating || '').trim().toLowerCase();
  const kidRatings = [
    'g', 'u', 'tv-g', 'tv-y', 'tv-y7', 'y7', 'y', 'pg', 'همه سنین', 'کودکان', 'کودک',
    'خردسال', 'بدون محدودیت', '6+', '7+',
  ];
  const ratingSaysKids =
    Boolean(rating) && !['unknown', 'unrated', 'not rated'].includes(rating) && kidRatings.includes(rating);
  const isKids = rating ? ratingSaysKids : Boolean(item.isKids);
  const typeFolder = isKids ? `کودکان/${baseTypeFolder}` : baseTypeFolder;

  const subtypeFolder =
    item.mediaType === 'animation'
      ? item.animationFormat === 'series'
        ? 'انیمیشن سریالی'
        : 'انیمیشن سینمایی'
      : '';

  const baseTitle = sanitizePathPart(item.originalTitle || item.title || 'Untitled');
  const titleFolder =
    typeof item.year === 'number' && item.year > 0 ? `${baseTitle} (${item.year})` : baseTitle;

  const template = drive?.pathTemplate || '{type}/{subtype}/{country}/{title}';
  const seriesLike =
    item.mediaType === 'series' ||
    (item.mediaType === 'animation' && item.animationFormat === 'series');
  const seasonFolder =
    seriesLike && typeof item.seasonNumber === 'number' && item.seasonNumber > 0
      ? `Season ${String(item.seasonNumber).padStart(2, '0')}`
      : '';
  const hasSeasonToken = template.includes('{season}');
  const builtSegments = template
    .replace(/\{type\}/g, typeFolder)
    .replace(/\{subtype\}/g, subtypeFolder)
    .replace(/\{country\}/g, primaryCountry)
    .replace(/\{title\}/g, titleFolder)
    .replace(/\{season\}/g, seasonFolder)
    .split(/[\\/]/)
    .map((seg) => sanitizePathPart(seg))
    .filter(Boolean);
  // Never invent a season folder when the season is unknown.
  if (!hasSeasonToken && seasonFolder) builtSegments.push(sanitizePathPart(seasonFolder));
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
