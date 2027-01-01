/**
 * Shared media-kind predicates mirrored from the Rust backend.
 *
 * `isSeriesLike` is the canonical rule (`media.rs::is_series_like`,
 * `backfill.rs::series_like`):
 *   media_type === 'series' ||
 *   (media_type === 'animation' && animation_format === 'series')
 * Seasons alone are never a series substitute; they may only be a display
 * hint where the backend derives a missing animation_format.
 */
export interface MediaKindLike {
  mediaType?: string | null;
  animationFormat?: string | null;
}

export function isSeriesLike(item: MediaKindLike | null | undefined): boolean {
  if (!item) return false;
  return (
    item.mediaType === 'series' ||
    (item.mediaType === 'animation' && item.animationFormat === 'series')
  );
}

/** Genre terms accepted by the backend classifier (`media.rs::animation_format_from_genres`). */
const ANIMATION_GENRE_PATTERN = /انیمیشن|انیمه|animation|anime/i;

/** Folder/file name terms accepted by the Rust scanner (`scanner.rs::is_animation_name`). */
const ANIMATION_NAME_PATTERN = /anime|animation|انیمیشن|انیمه|کارتون/i;

export function hasAnimationGenre(genres: readonly string[] | null | undefined): boolean {
  return (genres ?? []).some((genre) => ANIMATION_GENRE_PATTERN.test(genre));
}

export function isAnimationName(value: string | null | undefined): boolean {
  return ANIMATION_NAME_PATTERN.test(value ?? '');
}
