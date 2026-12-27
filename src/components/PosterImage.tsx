import { useState } from 'react';
import { convertFileSrc } from '@tauri-apps/api/core';
import { isDesktop } from '../lib/desktop/tauri';

export function artworkSource(path?: string | null) {
  if (!path) return undefined;
  if (/^(?:[a-z]:[\\/]|\\\\)/i.test(path)) return isDesktop() ? convertFileSrc(path) : undefined;
  return path;
}
import { Film, Shapes, Tv } from 'lucide-react';
import type { MediaType } from '../types/media';

interface PosterImageProps {
  src?: string;
  localPath?: string;
  title: string;
  originalTitle?: string;
  year?: number | null;
  mediaType: MediaType;
  className?: string;
}

export function PosterImage({
  src: remote,
  localPath,
  title,
  originalTitle,
  year,
  mediaType,
  className = '',
}: PosterImageProps) {
  const [failed, setFailed] = useState<Set<string>>(() => new Set());
  const src = [remote?.startsWith('data:') ? remote : undefined, artworkSource(localPath), artworkSource(remote)]
    .find(url => url && !failed.has(url));
  const showFallback = !src;

  if (showFallback) {
    return (
      <div
        className={`relative flex flex-col justify-between overflow-hidden bg-gradient-to-br from-[#1d2028] via-[#14161c] to-[#0d0e12] p-4 text-right select-none ${className}`}
      >
        <div className="flex items-center justify-between text-white/30">
          {mediaType === 'series' ? (
            <Tv className="h-4 w-4 shrink-0" />
          ) : mediaType === 'animation' ? (
            <Shapes className="h-4 w-4 shrink-0" />
          ) : (
            <Film className="h-4 w-4 shrink-0" />
          )}
          {year ? <span className="font-mono-num text-[11px]">{year}</span> : null}
        </div>
        <div className="space-y-1">
          <p className="line-clamp-3 text-sm font-semibold leading-snug text-white/85">
            {title}
          </p>
          {originalTitle && originalTitle !== title ? (
            <p className="font-latin line-clamp-2 text-[11px] text-white/40" dir="ltr">
              {originalTitle}
            </p>
          ) : null}
        </div>
      </div>
    );
  }

  return (
    <img
      src={src}
      alt={title}
      referrerPolicy="no-referrer"
      loading="lazy"
      onError={() => src && setFailed(previous => new Set(previous).add(src))}
      className={`object-cover ${className}`}
    />
  );
}
