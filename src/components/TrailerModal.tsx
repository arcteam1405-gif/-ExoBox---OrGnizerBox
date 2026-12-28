import { ExternalLink, X } from 'lucide-react';
import type { MediaItem } from '../types/media';
import { parseTrailerUrl } from '../utils/trailer';
import { trailerInfo } from '../utils/mediaState';
import { localVideoSource } from '../utils/imageResolver';

interface TrailerModalProps {
  item: MediaItem | null;
  onClose: () => void;
}

export function TrailerModal({ item, onClose }: TrailerModalProps) {
  if (!item) return null;
  const trailer = trailerInfo(item);
  const localSrc =
    trailer.state === 'local_available'
      ? localVideoSource(trailer.localPath, item.mediaFiles?.trailerState)
      : undefined;
  const parsed = typeSafeParse(item.trailerUrl);
  if (!localSrc && !parsed) return null;

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/85 backdrop-blur-lg p-4 sm:p-8"
      onClick={onClose}
    >
      <div
        className="w-full max-w-4xl overflow-hidden rounded-2xl border border-white/[0.12] bg-[#12141a] shadow-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-white/[0.08] px-5 py-3.5">
          <div className="min-w-0">
            <h3 className="truncate text-sm font-semibold text-white">
              تریلر {item.title}
            </h3>
            {item.originalTitle && item.originalTitle !== item.title ? (
              <p className="font-latin truncate text-[12px] text-white/45" dir="ltr">
                {item.originalTitle}
              </p>
            ) : null}
          </div>
          <div className="flex items-center gap-2">
            {parsed ? (
              <a
                href={parsed.originalUrl}
                target="_blank"
                rel="noreferrer"
                className="inline-flex items-center gap-1 rounded-lg border border-white/[0.1] bg-white/[0.05] px-2.5 py-1.5 text-[12px] text-white/80 hover:bg-white/[0.1]"
              >
                <ExternalLink className="h-3.5 w-3.5" />
                <span>لینک اصلی</span>
              </a>
            ) : null}
            <button
              type="button"
              onClick={onClose}
              className="rounded-lg p-1.5 text-white/60 hover:bg-white/[0.08] hover:text-white"
              aria-label="بستن"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>

        <div className="aspect-video w-full bg-black">
          {localSrc ? (
            <video
              src={localSrc}
              controls
              autoPlay
              playsInline
              className="h-full w-full object-contain"
            />
          ) : parsed && parsed.kind === 'video' ? (
            <video src={parsed.embedUrl} controls autoPlay className="h-full w-full" />
          ) : parsed && parsed.kind === 'external' ? (
            <div className="flex h-full flex-col items-center justify-center gap-3 p-6 text-center">
              <p className="text-sm text-white/70">
                امکان پخش درون‌برنامه‌ای این آدرس وجود ندارد. از دکمه زیر استفاده کنید:
              </p>
              <a
                href={parsed.originalUrl}
                target="_blank"
                rel="noreferrer"
                className="inline-flex items-center gap-2 rounded-lg bg-[#2997d5] px-4 py-2 text-sm font-medium text-white"
              >
                <ExternalLink className="h-4 w-4" />
                <span>مشاهده تریلر در پنجره جدید</span>
              </a>
            </div>
          ) : parsed ? (
            <div className="flex h-full flex-col">
              <div className="min-h-0 flex-1">
                <iframe
                  src={parsed.embedUrl}
                  title={`تریلر ${item.title}`}
                  allow="accelerometer; autoplay; clipboard-write; encrypted-media; gyroscope; picture-in-picture"
                  allowFullScreen
                  className="h-full w-full border-0"
                />
              </div>
              {/* Embeds (YouTube/Aparat) can be unreachable on restricted networks;
                  keep a visible external fallback row next to the iframe. */}
              <div
                dir="rtl"
                className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-t border-white/[0.08] bg-[#12141a] px-4 py-2 text-[12px] text-white/70"
              >
                <span>اگر تریلر درون برنامه پخش نشد، آن را در پنجره بیرونی باز کنید.</span>
                <a
                  href={parsed.originalUrl}
                  target="_blank"
                  rel="noreferrer"
                  className="inline-flex items-center gap-1.5 rounded-lg bg-[#2997d5] px-3 py-1.5 text-[12px] font-medium text-white"
                >
                  <ExternalLink className="h-3.5 w-3.5" />
                  <span>باز کردن تریلر در پنجره جدید</span>
                </a>
              </div>
            </div>
          ) : null}
        </div>
      </div>
    </div>
  );
}

function typeSafeParse(raw: string) {
  return raw.trim() ? parseTrailerUrl(raw) : null;
}
