/**
 * Read-only grouping of library cards by work identity.
 *
 * Movie: tmdb id else normalized title + year. Series: shared episode identity
 * from `mediaIdentityKeys` (seriesId / tmdb tv → season → episode), so two
 * qualities of one movie or one episode become ONE card, while a movie and a
 * series with the same numeric id never group. No database change.
 *
 * Duplicate database rows that point at the SAME physical file are shown as one
 * version; they are never merged or deleted here.
 */
import type { MediaItem } from '../types/media';
import { isSeriesMediaItem, mediaIdentityKeys } from '../components/organizer/model';
import { posterInfo, trailerInfo } from './mediaState';

export interface LibraryVersionGroup {
  key: string;
  primary: MediaItem;
  items: MediaItem[];
}

function normalizeWorkTitle(value: string): string {
  return value
    .normalize('NFC')
    .replace(/[يى]/g, 'ی')
    .replace(/ك/g, 'ک')
    .replace(/[._\s\u200c-]+/g, ' ')
    .trim()
    .toLowerCase();
}

function normalizePhysicalPath(value: string): string {
  return value.trim().replace(/\//g, '\\').replace(/\\+$/, '').toLowerCase();
}

export function physicalPathKey(item: MediaItem): string {
  const raw =
    item.mediaFiles?.primaryFilePath ||
    item.sourcePath ||
    item.mediaFiles?.sourcePathHint ||
    '';
  return raw ? normalizePhysicalPath(raw) : '';
}

export function versionPathLabel(item: MediaItem): string {
  return (
    item.mediaFiles?.primaryFilePath ||
    item.sourcePath ||
    item.mediaFiles?.sourcePathHint ||
    item.targetFolderPath ||
    item.folderName ||
    item.title
  );
}

export function versionDisplayName(item: MediaItem): string {
  const file = item.mediaFiles?.primaryFileName || item.folderName || item.title;
  const path = versionPathLabel(item).replace(/\//g, '\\');
  const parts = path.split('\\').filter(Boolean);
  // Include the parent folder when the file name alone cannot identify the copy.
  const parent = parts.length >= 2 ? parts[parts.length - 2] : '';
  const format = item.mediaFiles?.format?.toUpperCase();
  return [file, parent && parent !== file ? `— ${parent}` : '', format ? `(${format})` : '']
    .filter(Boolean)
    .join(' ');
}

export function workIdentityKey(item: MediaItem): string {
  if (isSeriesMediaItem(item)) {
    const identity = mediaIdentityKeys(item);
    return `series:${identity.episodeKey}`;
  }
  // Group by title+year first: legacy duplicates sometimes carry a tmdb id on
  // one row and none on another; they must still become one card.
  const title = normalizeWorkTitle(item.originalTitle || item.title || '');
  if (title && item.year) {
    return `movie:title:${title}|${item.year}`;
  }
  if (item.tmdbId && item.tmdbId > 0) {
    return `movie:tmdb:${item.tmdbId}`;
  }
  return `movie:file:${item.id}`;
}

export function groupLibraryVersions(items: MediaItem[]): LibraryVersionGroup[] {
  const groups = new Map<string, LibraryVersionGroup>();
  for (const item of items) {
    const key = workIdentityKey(item);
    const existing = groups.get(key);
    if (existing) {
      existing.items.push(item);
    } else {
      groups.set(key, { key, primary: item, items: [item] });
    }
  }
  return Array.from(groups.values());
}

function richnessScore(item: MediaItem): number {
  let score = 0;
  if (item.notes?.trim()) score += 16;
  if (trailerInfo(item).usable) score += 8;
  if (posterInfo(item).usable) score += 4;
  if (item.tmdbId && item.tmdbId > 0) score += 2;
  if (item.originalTitle?.trim()) score += 1;
  return score;
}

/** Collapse database rows that point to the same physical file. */
export function uniquePhysicalVersions(items: MediaItem[]): MediaItem[] {
  const order: string[] = [];
  const best = new Map<string, MediaItem>();
  items.forEach((item, index) => {
    const key = physicalPathKey(item) || `row:${item.id || index}`;
    const current = best.get(key);
    if (!current) {
      order.push(key);
      best.set(key, item);
      return;
    }
    if (richnessScore(item) > richnessScore(current)) {
      best.set(key, item);
    }
  });
  return order.map((key) => best.get(key)!);
}

/** Version used for card artwork, trailer button and selection. */
export function preferredVersion(items: MediaItem[]): MediaItem {
  const unique = uniquePhysicalVersions(items);
  let chosen = unique[0] ?? items[0];
  let best = richnessScore(chosen ?? { id: '' } as MediaItem);
  for (const item of unique) {
    const score = richnessScore(item);
    if (score > best) {
      best = score;
      chosen = item;
    }
  }
  return chosen;
}

/** Local poster from the first version that has one, then a remote fallback. */
export function artworkForVersions(items: MediaItem[]): {
  localPath?: string;
  posterUrl?: string;
} {
  const versions = uniquePhysicalVersions(items);
  const local = versions.find((item) => posterInfo(item).state === 'local_available');
  const remote = versions.find((item) => posterInfo(item).remoteUrl);
  const localPath = local?.mediaFiles?.posterPath;
  const posterUrl = remote?.posterUrl?.trim() || local?.posterUrl?.trim() || undefined;
  return { localPath, posterUrl };
}

/** All physical versions of the work that `item` belongs to. */
export function versionsOfWork(library: MediaItem[], item: MediaItem): MediaItem[] {
  const key = workIdentityKey(item);
  return library.filter((candidate) => workIdentityKey(candidate) === key);
}
