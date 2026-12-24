import { useState } from 'react';
import { convertFileSrc } from '@tauri-apps/api/core';
import { Film, Tv } from 'lucide-react';
import { isDesktop } from '../../lib/desktop/tauri';

interface CatalogPosterProps {
  path?: string | null;
  title: string;
  kind?: string;
  className?: string;
}

/** Real catalog poster from local disk (`catalog/media/posters`), with a safe fallback. */
export function CatalogPoster({ path, title, kind, className = '' }: CatalogPosterProps) {
  const [failed, setFailed] = useState<string | null>(null);
  const trimmed = path?.trim() || '';
  const src = trimmed && isDesktop() ? convertFileSrc(trimmed) : '';
  const showFallback = !src || failed === src;
  if (showFallback) {
    return (
      <div
        className={`flex items-center justify-center overflow-hidden bg-gradient-to-br from-[#1d2028] via-[#14161c] to-[#0d0e12] text-white/25 ${className}`}
        title={title}
      >
        {kind === 'series' ? <Tv className="h-4 w-4" /> : <Film className="h-4 w-4" />}
      </div>
    );
  }
  return (
    <img
      src={src}
      alt={title}
      loading="lazy"
      onError={() => setFailed(src)}
      className={`object-cover ${className}`}
    />
  );
}
