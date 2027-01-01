import { convertFileSrc } from '@tauri-apps/api/core';
import { Film, Loader2, Search } from 'lucide-react';
import type { F2mItem } from '../lib/desktop/types';
import { hasAnimationGenre } from '../lib/desktop/mediaKind';

interface CatalogSearchResultsProps {
  query: string;
  items: F2mItem[];
  loading: boolean;
  onOpenCatalog: (query: string) => void;
}

function siteLabel(site: string | undefined): string {
  if (site === 'zard') return 'زردفیلم';
  if (site === 'both') return 'هر دو سایت';
  return 'فیلم‌۲مدیا';
}

/**
 * نتایج جستجوی کاتالوگ فیلم‌۲مدیا و زردفیلم در کنار جستجوی آرشیو.
 * از جدول f2m_items (همگام‌شده از catalog.sqlite3) خوانده می‌شود.
 */
export function CatalogSearchResults({
  query,
  items,
  loading,
  onOpenCatalog,
}: CatalogSearchResultsProps) {
  if (!query.trim()) return null;

  return (
    <section className="border-b border-white/[0.06] bg-[#11151e] px-5 py-3">
      <div className="mb-2 flex items-center justify-between gap-2">
        <div className="flex items-center gap-2 text-[12px] text-white/70">
          <Search className="h-3.5 w-3.5 text-[#2997d5]" />
          <span>
            کاتالوگ فیلم‌۲مدیا و زردفیلم برای «{query.trim()}»
          </span>
          {loading ? (
            <Loader2 className="h-3.5 w-3.5 animate-spin text-[#2997d5]" />
          ) : (
            <span className="font-mono-num text-white/40">({items.length} نتیجه)</span>
          )}
        </div>
        <button
          type="button"
          onClick={() => onOpenCatalog(query.trim())}
          className="rounded-md border border-white/[0.1] bg-white/[0.05] px-2.5 py-1 text-[11.5px] text-white/80 hover:bg-white/[0.1] whitespace-nowrap"
        >
          نمایش در بخش کاتالوگ
        </button>
      </div>

      {!loading && items.length === 0 ? (
        <p className="text-[11.5px] text-white/40">در کاتالوگ نتیجه‌ای پیدا نشد.</p>
      ) : null}

      {items.length > 0 ? (
        <div className="flex gap-2.5 overflow-x-auto pb-1">
          {items.map((item) => (
            <div
              key={item.id}
              title={item.overview || item.title}
              className="w-28 shrink-0 overflow-hidden rounded-lg border border-white/[0.07] bg-[#191f2a]"
            >
              <div className="relative aspect-[2/3] w-full bg-black/40">
                {item.posterPath ? (
                  <img
                    src={convertFileSrc(item.posterPath)}
                    alt={item.title}
                    loading="lazy"
                    className="h-full w-full object-cover"
                  />
                ) : item.posterUrl ? (
                  <img
                    src={item.posterUrl}
                    alt={item.title}
                    loading="lazy"
                    className="h-full w-full object-cover"
                  />
                ) : (
                  <div className="flex h-full items-center justify-center text-white/25">
                    <Film className="h-6 w-6" />
                  </div>
                )}
                <span className="absolute top-1 right-1 rounded bg-black/70 px-1 py-0.5 text-[9.5px] text-white/80">
                  {siteLabel(item.site)}
                </span>
                {item.isAnimation || hasAnimationGenre(item.genres) ? (
                  <span className="absolute top-1 left-1 rounded bg-fuchsia-500/80 px-1 py-0.5 text-[9.5px] text-white">
                    انیمیشن
                  </span>
                ) : null}
              </div>
              <div className="space-y-0.5 p-1.5">
                <p className="truncate text-[11.5px] font-medium text-white" title={item.title}>
                  {item.title || 'بدون عنوان'}
                </p>
                <p className="truncate text-[10.5px] text-white/40">
                  {[
                    item.year,
                    item.imdbRating ? `⭐ ${item.imdbRating}` : null,
                    item.linksCount ? `${item.linksCount} لینک` : null,
                  ]
                    .filter(Boolean)
                    .join(' • ') || '—'}
                </p>
              </div>
            </div>
          ))}
        </div>
      ) : null}
    </section>
  );
}
