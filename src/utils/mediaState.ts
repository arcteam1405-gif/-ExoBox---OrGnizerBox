/**
 * One shared media-file state contract for artwork and trailers (1.2.1).
 *
 * The Rust backend annotates local paths with a file state measured on disk
 * (`posterState` / `trailerState`). The UI never treats a path string as proof
 * that a file exists when a backend state is present. Older payloads and web
 * tests without a state fall back to the path string only.
 */
import type { MediaItem } from '../types/media';

export type MediaFileState =
  | 'local_available'
  | 'remote_available'
  | 'missing'
  | 'offline_volume'
  | 'invalid_file'
  | 'permission_denied'
  | 'invalid_path'
  | 'unknown';

export interface MediaAssetInfo {
  state: MediaFileState;
  usable: boolean;
  localPath?: string;
  remoteUrl?: string;
}

const BAD_STATES: ReadonlySet<string> = new Set([
  'missing',
  'offline_volume',
  'invalid_file',
  'permission_denied',
  'invalid_path',
]);

function cleanPath(value?: string | null): string | undefined {
  const trimmed = value?.trim();
  return trimmed ? trimmed : undefined;
}

function isRemoteUrl(value?: string | null): boolean {
  const raw = value?.trim() ?? '';
  return /^(?:https?:\/\/|data:)/i.test(raw);
}

function localUsable(localPath?: string, backendState?: string | null): boolean {
  if (!localPath) return false;
  if (!backendState) return true;
  return backendState === 'local_available';
}

function localFailureState(
  localPath?: string,
  backendState?: string | null
): MediaFileState {
  if (!localPath) return 'missing';
  if (backendState && BAD_STATES.has(backendState)) {
    return backendState as MediaFileState;
  }
  if (backendState === 'unknown') return 'unknown';
  return 'local_available';
}

export function posterInfo(item: Pick<MediaItem, 'posterUrl' | 'mediaFiles'>): MediaAssetInfo {
  const localPath = cleanPath(item.mediaFiles?.posterPath);
  const remoteUrl = isRemoteUrl(item.posterUrl) ? item.posterUrl.trim() : undefined;
  if (localUsable(localPath, item.mediaFiles?.posterState)) {
    return { state: 'local_available', usable: true, localPath, remoteUrl };
  }
  if (remoteUrl) {
    return { state: 'remote_available', usable: true, localPath, remoteUrl };
  }
  return {
    state: localFailureState(localPath, item.mediaFiles?.posterState),
    usable: false,
    localPath,
    remoteUrl,
  };
}

export function backdropInfo(item: Pick<MediaItem, 'backdropUrl'>): MediaAssetInfo {
  const raw = item.backdropUrl?.trim();
  if (!raw) return { state: 'missing', usable: false };
  const local = !isRemoteUrl(raw) && /^(?:[a-z]:[\\/]|\\\\)/i.test(raw);
  return {
    state: local ? 'local_available' : 'remote_available',
    usable: true,
    localPath: local ? raw : undefined,
    remoteUrl: local ? undefined : raw,
  };
}

export function trailerInfo(item: Pick<MediaItem, 'trailerUrl' | 'mediaFiles'>): MediaAssetInfo {
  const localPath = cleanPath(item.mediaFiles?.trailerPath);
  const remoteUrl = isRemoteUrl(item.trailerUrl) ? item.trailerUrl.trim() : undefined;
  if (localUsable(localPath, item.mediaFiles?.trailerState)) {
    return { state: 'local_available', usable: true, localPath, remoteUrl };
  }
  if (remoteUrl) {
    return { state: 'remote_available', usable: true, localPath, remoteUrl };
  }
  return {
    state: localFailureState(localPath, item.mediaFiles?.trailerState),
    usable: false,
    localPath,
    remoteUrl,
  };
}

export function stateLabel(state: MediaFileState): string {
  switch (state) {
    case 'local_available':
      return 'فایل محلی سالم';
    case 'remote_available':
      return 'فقط لینک اینترنتی';
    case 'missing':
      return 'فایل پیدا نشد';
    case 'offline_volume':
      return 'هارد آفلاین است';
    case 'invalid_file':
      return 'فایل خراب یا خالی';
    case 'permission_denied':
      return 'دسترسی به فایل رد شد';
    case 'invalid_path':
      return 'مسیر نامعتبر';
    default:
      return 'وضعیت نامشخص';
  }
}
