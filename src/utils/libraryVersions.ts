/**
 * Read-only grouping of library cards by work identity.
 *
 * Movie: tmdb id else normalized title + year. Series: shared episode identity
 * from `mediaIdentityKeys` (seriesId / tmdb tv → season → episode), so two
 * qualities of one movie or one episode become ONE card, while a movie and a
 * series with the same numeric id never group. No database change.
 */
import type { MediaItem } from '../types/media';
import { isSeriesMediaItem, mediaIdentityKeys } from '../components/organizer/model';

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

export function workIdentityKey(item: MediaItem): string {
  if (isSeriesMediaItem(item)) {
    const identity = mediaIdentityKeys(item);
    return `series:${identity.episodeKey}`;
  }
  if (item.tmdbId && item.tmdbId > 0) {
    return `movie:tmdb:${item.tmdbId}`;
  }
  const title = normalizeWorkTitle(item.originalTitle || item.title || '');
  if (!title || !item.year) return `movie:file:${item.id}`;
  return `movie:title:${title}|${item.year ?? ''}`;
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

/** All physical versions of the work that `item` belongs to. */
export function versionsOfWork(library: MediaItem[], item: MediaItem): MediaItem[] {
  const key = workIdentityKey(item);
  return library.filter((candidate) => workIdentityKey(candidate) === key);
}
