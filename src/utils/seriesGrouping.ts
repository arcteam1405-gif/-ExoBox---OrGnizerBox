import type { MediaItem, SeasonInfo } from '../types/media';

export interface SeriesCardGroup {
  card: MediaItem;
  episodes: MediaItem[];
}

function isSeriesRow(item: MediaItem): boolean {
  return (
    item.mediaType === 'series' ||
    (item.mediaType === 'animation' &&
      (item.animationFormat === 'series' || (item.seasons?.length ?? 0) > 0))
  );
}

function seriesKey(item: MediaItem): string {
  const explicit = item.seriesId?.trim();
  if (explicit) return `id:${explicit}`;
  const title = (item.originalTitle || item.title || '')
    .trim()
    .toLowerCase()
    .replace(/[يى]/g, 'ی')
    .replace(/ك/g, 'ک')
    .replace(/[._\s-]+/g, ' ');
  return `title:${title}|${item.year ?? ''}`;
}

function buildSeasons(episodes: MediaItem[]): SeasonInfo[] {
  const bySeason = new Map<number, MediaItem[]>();
  for (const episode of episodes) {
    if (episode.seasonNumber == null && episode.episodeNumber == null) continue;
    const season = episode.seasonNumber ?? 0;
    const list = bySeason.get(season);
    if (list) list.push(episode);
    else bySeason.set(season, [episode]);
  }
  return Array.from(bySeason.entries())
    .sort((a, b) => a[0] - b[0])
    .map(([seasonNumber, list]) => ({
      seasonNumber,
      episodeCount: list.length,
      episodeFiles: list
        .map((episode) => episode.mediaFiles?.primaryFileName || episode.folderName || '')
        .filter(Boolean),
    }));
}

const episodeOrder = (a: MediaItem, b: MediaItem) =>
  (a.seasonNumber ?? 0) - (b.seasonNumber ?? 0) ||
  (a.episodeNumber ?? 0) - (b.episodeNumber ?? 0);

/**
 * Collapse one record per episode into one card per series (by `seriesId`, or
 * by normalized title + year when no catalog id exists). Movies pass through
 * untouched. The card keeps the first episode's identity so selection, details
 * and actions keep working; the member list carries every episode.
 */
export function groupSeriesRows(items: MediaItem[]): SeriesCardGroup[] {
  const buckets = new Map<string, MediaItem[]>();
  for (const item of items) {
    if (!isSeriesRow(item)) continue;
    const key = seriesKey(item);
    const list = buckets.get(key);
    if (list) list.push(item);
    else buckets.set(key, [item]);
  }
  const emitted = new Set<string>();
  const groups: SeriesCardGroup[] = [];
  for (const item of items) {
    if (!isSeriesRow(item)) {
      groups.push({ card: item, episodes: [item] });
      continue;
    }
    const key = seriesKey(item);
    if (emitted.has(key)) continue;
    emitted.add(key);
    const episodes = [...(buckets.get(key) ?? [item])].sort(episodeOrder);
    const seasons = buildSeasons(episodes);
    const card: MediaItem = {
      ...item,
      episodesCount: Math.max(seasons.reduce((sum, s) => sum + s.episodeCount, 0), episodes.length, item.episodesCount ?? 0),
      seasonsCount: seasons.length || item.seasonsCount,
      seasons: seasons.length ? seasons : item.seasons,
    };
    groups.push({ card, episodes });
  }
  return groups;
}

export function uniqueSeriesCount(items: MediaItem[]): number {
  return groupSeriesRows(items).filter((group) => isSeriesRow(group.card)).length;
}
