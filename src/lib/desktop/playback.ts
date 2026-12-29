import { convertFileSrc } from '@tauri-apps/api/core';
import type { MediaItem } from '../../types/media';
import { invokeCommand, isDesktop, toDisplayError } from './tauri';

interface NativePlaybackSources {
  folderPath: string | null;
  moviePath: string | null;
  movieFileName: string | null;
  trailerPath: string | null;
  /** آدرس loopback با Range برای پخش سریع (در صورت نبود: asset protocol). */
  movieStreamUrl?: string | null;
  trailerStreamUrl?: string | null;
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
 * مسیر واقعی فیلم و تریلر را از Rust می‌گیرد و به URL قابل پخش تبدیل می‌کند.
 * در نسخه وب فقط تریلر اینترنتی در دسترس است.
 */
export async function resolvePlaybackSources(item: MediaItem): Promise<PlaybackSources> {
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

  try {
    const native = await invokeCommand<NativePlaybackSources>('resolve_playback_sources', {
      mediaId: item.id,
    });
    return {
      ...native,
      movieUrl: native.movieStreamUrl || (native.moviePath ? convertFileSrc(native.moviePath) : null),
      trailerUrl: native.trailerStreamUrl || (native.trailerPath ? convertFileSrc(native.trailerPath) : null),
    };
  } catch (error) {
    throw new Error(toDisplayError(error, 'مسیر فایل‌های قابل پخش پیدا نشد.'));
  }
}
