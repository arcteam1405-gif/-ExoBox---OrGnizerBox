import type { SeasonInfo } from '../types/media';

export function syncSeriesSeasons(rawSeasons: SeasonInfo[]): {
  seasons: SeasonInfo[];
  seasonsCount: number | null;
  episodesCount: number | null;
} {
  if (!rawSeasons || rawSeasons.length === 0) {
    return {
      seasons: [],
      seasonsCount: null,
      episodesCount: null,
    };
  }

  const normalized = rawSeasons.map((s, index) => ({
    seasonNumber: Number.isFinite(s.seasonNumber) && s.seasonNumber > 0 ? Math.floor(s.seasonNumber) : index + 1,
    episodeCount: Number.isFinite(s.episodeCount) && s.episodeCount >= 0 ? Math.floor(s.episodeCount) : 0,
    ...(s.folderName ? { folderName: s.folderName } : {}),
    ...(Array.isArray(s.episodeFiles) && s.episodeFiles.length > 0
      ? { episodeFiles: s.episodeFiles }
      : {}),
  }));

  const totalEpisodes = normalized.reduce((sum, s) => sum + s.episodeCount, 0);

  return {
    seasons: normalized,
    seasonsCount: normalized.length,
    episodesCount: totalEpisodes > 0 ? totalEpisodes : null,
  };
}

export function deriveInitialSeasons(
  seasons?: SeasonInfo[] | null,
  seasonsCount?: number | null,
  episodesCount?: number | null
): SeasonInfo[] {
  if (Array.isArray(seasons) && seasons.length > 0) {
    return seasons.map((s, idx) => ({
      seasonNumber: s.seasonNumber > 0 ? s.seasonNumber : idx + 1,
      episodeCount: s.episodeCount >= 0 ? s.episodeCount : 0,
      ...(s.folderName ? { folderName: s.folderName } : {}),
      ...(Array.isArray(s.episodeFiles) && s.episodeFiles.length > 0
        ? { episodeFiles: s.episodeFiles }
        : {}),
    }));
  }

  const count = seasonsCount && seasonsCount > 0 ? Math.min(50, Math.floor(seasonsCount)) : 0;
  if (count === 0) return [];

  if (count === 1) {
    return [{ seasonNumber: 1, episodeCount: episodesCount && episodesCount > 0 ? Math.floor(episodesCount) : 0 }];
  }

  // If legacy total episodes was set without per-season data, distribute cleanly as editable starting point
  const total = episodesCount && episodesCount > 0 ? Math.floor(episodesCount) : 0;
  const base = total > 0 ? Math.floor(total / count) : 0;
  let remainder = total > 0 ? total % count : 0;

  return Array.from({ length: count }, (_, idx) => {
    const extra = remainder > 0 ? 1 : 0;
    if (remainder > 0) remainder -= 1;
    return {
      seasonNumber: idx + 1,
      episodeCount: base + extra,
    };
  });
}

export function resizeSeasonsList(current: SeasonInfo[], targetCount: number): SeasonInfo[] {
  const clamped = Math.max(0, Math.min(50, Math.floor(targetCount)));
  if (clamped === 0) return [];
  if (clamped <= current.length) {
    return current.slice(0, clamped).map((s, idx) => ({
      seasonNumber: s.seasonNumber > 0 ? s.seasonNumber : idx + 1,
      episodeCount: s.episodeCount >= 0 ? s.episodeCount : 0,
      ...(s.folderName ? { folderName: s.folderName } : {}),
      ...(Array.isArray(s.episodeFiles) && s.episodeFiles.length > 0
        ? { episodeFiles: s.episodeFiles }
        : {}),
    }));
  }

  const next = current.map((s, idx) => ({
    seasonNumber: s.seasonNumber > 0 ? s.seasonNumber : idx + 1,
    episodeCount: s.episodeCount >= 0 ? s.episodeCount : 0,
    ...(s.folderName ? { folderName: s.folderName } : {}),
    ...(Array.isArray(s.episodeFiles) && s.episodeFiles.length > 0
      ? { episodeFiles: s.episodeFiles }
      : {}),
  }));

  while (next.length < clamped) {
    const prevMax = next.length > 0 ? next[next.length - 1].seasonNumber : 0;
    next.push({
      seasonNumber: prevMax + 1,
      episodeCount: 0,
    });
  }

  return next;
}

export function getDisplayEpisodesTotal(
  seasons?: SeasonInfo[] | null,
  episodesCount?: number | null
): number | null {
  if (Array.isArray(seasons) && seasons.length > 0) {
    const sum = seasons.reduce((acc, s) => acc + (s.episodeCount || 0), 0);
    return sum > 0 ? sum : episodesCount ?? null;
  }
  return episodesCount ?? null;
}

export function getDisplaySeasonsCount(
  seasons?: SeasonInfo[] | null,
  seasonsCount?: number | null
): number | null {
  if (Array.isArray(seasons) && seasons.length > 0) {
    return seasons.length;
  }
  return seasonsCount ?? null;
}
