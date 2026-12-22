import type { MediaItem } from '../types/media';

export interface MissingFieldInfo {
  key: 'poster' | 'director' | 'cast' | 'genres' | 'countries' | 'trailer' | 'overview' | 'year';
  label: string;
}

export function getMissingFields(item: MediaItem): MissingFieldInfo[] {
  const missing: MissingFieldInfo[] = [];
  if (!item.posterUrl.trim()) {
    missing.push({ key: 'poster', label: 'پوستر' });
  }
  if (!item.director.trim()) {
    missing.push({ key: 'director', label: 'کارگردان' });
  }
  if (item.cast.length === 0) {
    missing.push({ key: 'cast', label: 'بازیگران' });
  }
  if (item.genres.length === 0) {
    missing.push({ key: 'genres', label: 'ژانر' });
  }
  if (!item.countries || item.countries.length === 0) {
    missing.push({ key: 'countries', label: 'کشور' });
  }
  if (!item.trailerUrl.trim()) {
    missing.push({ key: 'trailer', label: 'تریلر' });
  }
  if (!item.overview.trim()) {
    missing.push({ key: 'overview', label: 'خلاصه' });
  }
  if (!item.year) {
    missing.push({ key: 'year', label: 'سال' });
  }
  return missing;
}

export function isItemIncomplete(item: MediaItem): boolean {
  if (item.needsReview) return true;
  return getMissingFields(item).length > 0;
}

export function getCompletionPercent(item: MediaItem): number {
  const total = 8;
  const missingCount = getMissingFields(item).length;
  return Math.round(((total - missingCount) / total) * 100);
}
