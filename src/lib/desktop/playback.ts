import { convertFileSrc } from '@tauri-apps/api/core';
import type { MediaItem } from '../../types/media';
import { invokeCommand, isDesktop, toDisplayError } from './tauri';

interface NativePlaybackSources {
  folderPath: string | null;
  moviePath: string | null;
  movieFileName: string | null;
  trailerPath: string | null;
  remoteTrailerUrl: string | null;
  /** ارجاع تریلر به فایل اصلی/قسمت مسدود شد */
  trailerBlocked?: boolean;
  trailerBlockReason?: string | null;
  warnings: string[];
}

export interface PlaybackSources extends NativePlaybackSources {
  /** آدرس آماده پخش فیلم کامل از طریق پروتکل asset در Tauri. */
  movieUrl: string | null;
  /** آدرس آماده پخش فایل محلی trailer.mp4. */
  trailerUrl: string | null;
}

/**
 * نتیجه resolve برای همان آیتم و همان مسیرها کوتاه‌مدت نگه داشته می‌شود تا
 * بستن و باز کردن دوباره پنجره پخش، همان انتظار طولانی resolve را تکرار نکند.
 */
const CACHE_TTL_MS = 60_000;

interface CachedSources {
  mediaId: string;
  sources: PlaybackSources;
  expiresAt: number;
}

const cache = new Map<string, CachedSources>();
const inFlight = new Map<string, Promise<PlaybackSources>>();

function cacheKey(item: MediaItem): string {
  return [
    item.id,
    item.sourcePath ?? '',
    item.targetFolderPath ?? '',
    item.mediaFiles?.primaryFilePath ?? '',
    item.mediaFiles?.trailerPath ?? '',
    item.trailerUrl?.trim() ?? '',
  ].join('|');
}

/** پاک کردن نتیجه‌های نگهداری‌شده؛ برای یک آیتم یا همه. */
export function invalidatePlaybackSources(mediaId?: string): void {
  if (!mediaId) {
    cache.clear();
    inFlight.clear();
    return;
  }
  for (const [key, entry] of cache) {
    if (entry.mediaId === mediaId) cache.delete(key);
  }
}

/**
 * مسیر واقعی فیلم و تریلر را از Rust می‌گیرد و به URL قابل پخش تبدیل می‌کند.
 * در نسخه وب فقط تریلر اینترنتی در دسترس است.
 */
export async function resolvePlaybackSources(
  item: MediaItem,
  options?: { fresh?: boolean }
): Promise<PlaybackSources> {
  if (!isDesktop()) {
    const remote = item.trailerUrl?.trim() ?? '';
    return {
      folderPath: item.targetFolderPath ?? null,
      moviePath: null,
      movieFileName: item.mediaFiles?.primaryFileName ?? null,
      trailerPath: null,
      remoteTrailerUrl: remote.startsWith('http') ? remote : null,
      warnings: ['پخش فایل محلی فقط در نسخه دسکتاپ در دسترس است.'],
      movieUrl: null,
      trailerUrl: null,
    };
  }

  const key = cacheKey(item);
  if (!options?.fresh) {
    const hit = cache.get(key);
    if (hit && hit.expiresAt > Date.now()) {
      return hit.sources;
    }
    const pending = inFlight.get(key);
    if (pending) {
      return pending;
    }
  }

  const request = fetchPlaybackSources(item).then(
    (sources) => {
      inFlight.delete(key);
      cache.set(key, { mediaId: item.id, sources, expiresAt: Date.now() + CACHE_TTL_MS });
      return sources;
    },
    (error: unknown) => {
      inFlight.delete(key);
      throw error;
    }
  );
  inFlight.set(key, request);
  return request;
}

async function fetchPlaybackSources(item: MediaItem): Promise<PlaybackSources> {
  try {
    const native = await invokeCommand<NativePlaybackSources>('resolve_playback_sources', {
      mediaId: item.id,
    });
    return {
      ...native,
      movieUrl: native.moviePath ? convertFileSrc(native.moviePath) : null,
      trailerUrl: native.trailerPath ? convertFileSrc(native.trailerPath) : null,
    };
  } catch (error) {
    throw new Error(toDisplayError(error, 'مسیر فایل‌های قابل پخش پیدا نشد.'));
  }
}
