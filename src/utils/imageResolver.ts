/**
 * One shared artwork resolver for posters and banners.
 *
 * Order: validated local catalog file (convertFileSrc on desktop) → remote/
 * posterUrl → placeholder (no URL). The backend already validates that a local
 * catalog asset stays inside the selected catalog folder; this module only
 * turns a path into a URL suitable for rendering. No file I/O happens here.
 */
import { convertFileSrc } from '@tauri-apps/api/core';
import { isDesktop } from '../lib/desktop/tauri';

export interface ArtworkResolveOptions {
  /** Override desktop detection (tests / SSR). */
  desktop?: boolean;
  /** Override convertFileSrc (tests). */
  convert?: (path: string) => string;
}

const ABSOLUTE_LOCAL_PATH = /^(?:[a-z]:[\\/]|\\\\)/i;

export function isLocalArtworkPath(path: string): boolean {
  const trimmed = path.trim();
  if (!trimmed) return false;
  if (trimmed.startsWith('data:') || trimmed.startsWith('http://') || trimmed.startsWith('https://')) {
    return false;
  }
  return ABSOLUTE_LOCAL_PATH.test(trimmed);
}

/**
 * Convert a local path to a renderable URL. On web builds a Windows/UNC
 * absolute path cannot be loaded, so it is skipped instead of requested.
 */
export function localArtworkSource(
  path?: string | null,
  options: ArtworkResolveOptions = {}
): string | undefined {
  const trimmed = path?.trim();
  if (!trimmed) return undefined;
  if (!isLocalArtworkPath(trimmed)) return trimmed;
  const desktop = options.desktop ?? isDesktop();
  if (!desktop) return undefined;
  const convert = options.convert ?? convertFileSrc;
  return convert(trimmed);
}

/** Ordered, de-duplicated candidate URLs for one artwork slot. */
export function resolveArtworkChain(
  localPath?: string | null,
  remoteUrl?: string | null,
  options: ArtworkResolveOptions = {}
): string[] {
  const chain: string[] = [];
  const push = (url?: string) => {
    const value = url?.trim();
    if (value && !chain.includes(value)) chain.push(value);
  };
  push(localArtworkSource(localPath, options));
  push(remoteUrl?.trim() || undefined);
  return chain;
}

/** First candidate that has not already failed to load, or undefined (placeholder). */
export function resolveArtworkSource(
  localPath?: string | null,
  remoteUrl?: string | null,
  failed?: ReadonlySet<string>,
  options: ArtworkResolveOptions = {}
): string | undefined {
  return resolveArtworkChain(localPath, remoteUrl, options).find((url) => !failed?.has(url));
}

/** Back-compat helper for existing call sites. */
export function artworkSource(path?: string | null): string | undefined {
  return localArtworkSource(path);
}

/** Renderable URL for a validated local video/trailer path. */
export function localVideoSource(
  path?: string | null,
  state?: string | null,
  options: ArtworkResolveOptions = {}
): string | undefined {
  const trimmed = path?.trim();
  if (!trimmed) return undefined;
  if (state && state !== 'local_available') return undefined;
  if (isLocalArtworkPath(trimmed)) {
    const desktop = options.desktop ?? isDesktop();
    if (!desktop) return undefined;
    const convert = options.convert ?? convertFileSrc;
    return convert(trimmed);
  }
  if (/^https?:\/\//i.test(trimmed)) return trimmed;
  return undefined;
}
