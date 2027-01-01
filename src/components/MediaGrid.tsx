import { useEffect, useMemo, useRef, useState } from 'react';
import type { MouseEvent as ReactMouseEvent } from 'react';
import {
  ArrowDown,
  ArrowUp,
  Film,
  FolderOpen,
  Copy,
  GripVertical,
  Pencil,
  Play,
  Send,
  Shapes,
  Star,
  Trash2,
  Tv,
} from 'lucide-react';
import type { MediaItem, SortField, ViewMode } from '../types/media';
import { isItemIncomplete } from '../utils/completeness';
import { isSeriesLike } from '../lib/desktop/mediaKind';
import { PosterImage } from './PosterImage';
import {
  groupLibraryVersions,
  preferredVersion,
  uniquePhysicalVersions,
} from '../utils/libraryVersions';
import { trailerInfo } from '../utils/mediaState';

interface MediaGridProps {
  items: MediaItem[];
  selectedId: string | null;
  viewMode: ViewMode;
  sortField: SortField;
  posterSize?: 'sm' | 'md' | 'lg';
  favoriteIds?: Set<string>;
  onToggleFavorite?: (id: string) => void;
  onSelect: (id: string) => void;
  onOpenItem?: (item: MediaItem) => void;
  onMoveItem: (id: string, direction: 'up' | 'down') => void;
  onOpenHtmlImport: () => void;
  onOpenTmdb: () => void;
  onQuickPlayTrailer: (item: MediaItem) => void;
  onPlayItem: (item: MediaItem) => void;
  onEditItem: (item: MediaItem) => void;
  onOpenFolder: (item: MediaItem) => void;
  onCopyItem: (item: MediaItem) => void;
  onSendToExtension: (item: MediaItem) => void;
  onDeleteItem: (id: string) => void;
}

export function MediaGrid({
  items,
  selectedId,
  viewMode,
  sortField,
  posterSize = 'md',
  favoriteIds,
  onToggleFavorite,
  onSelect,
  onOpenItem,
  onMoveItem,
  onOpenHtmlImport,
  onOpenTmdb,
  onQuickPlayTrailer,
  onPlayItem,
  onEditItem,
  onOpenFolder,
  onCopyItem,
  onSendToExtension,
  onDeleteItem,
}: MediaGridProps) {
  const [menu, setMenu] = useState<{ item: MediaItem; x: number; y: number } | null>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  // One card per work; physical versions are listed in the details drawer.
  const groupedItems = useMemo(() => groupLibraryVersions(items), [items]);

  useEffect(() => {
    if (!menu) return;
    const closeOnOutside = (event: Event) => {
      if (
        menuRef.current &&
        event.target instanceof Node &&
        menuRef.current.contains(event.target)
      ) {
        return;
      }
      setMenu(null);
    };
    const closeOnEscape = (event: KeyboardEvent) => {
      if (event.key === 'Escape') setMenu(null);
    };
    window.addEventListener('pointerdown', closeOnOutside);
    window.addEventListener('scroll', closeOnOutside, true);
    window.addEventListener('keydown', closeOnEscape);
    return () => {
      window.removeEventListener('pointerdown', closeOnOutside);
      window.removeEventListener('scroll', closeOnOutside, true);
      window.removeEventListener('keydown', closeOnEscape);
    };
  }, [menu]);

  const openContextMenu = (item: MediaItem, event: ReactMouseEvent) => {
    event.preventDefault();
    event.stopPropagation();
    setMenu({
      item,
      x: Math.max(8, Math.min(event.clientX, window.innerWidth - 210)),
      y: Math.max(8, Math.min(event.clientY, window.innerHeight - 230)),
    });
  };

  const contextMenu = menu ? (
    <div
      ref={menuRef}
      dir="rtl"
      style={{ top: menu.y, left: menu.x }}
      className="fixed z-50 w-48 overflow-hidden rounded-xl border border-white/[0.12] bg-[#202938] py-1 shadow-2xl shadow-black/60"
      role="menu"
    >
      <p className="truncate px-3 py-1.5 text-[11px] text-white/40">{menu.item.title}</p>
      <button
        type="button"
        role="menuitem"
        onClick={() => {
          onPlayItem(menu.item);
          setMenu(null);
        }}
        className="flex w-full items-center gap-2 px-3 py-1.5 text-[12px] text-white/85 hover:bg-white/[0.08]"
      >
        <Play className="h-3.5 w-3.5" />
        <span>باز کردن / پخش</span>
      </button>
      {trailerInfo(menu.item).usable ? (
        <button
          type="button"
          role="menuitem"
          onClick={() => {
            onQuickPlayTrailer(menu.item);
            setMenu(null);
          }}
          className="flex w-full items-center gap-2 px-3 py-1.5 text-[12px] text-white/85 hover:bg-white/[0.08]"
        >
          <Film className="h-3.5 w-3.5" />
          <span>تماشای تریلر</span>
        </button>
      ) : null}
      <button
        type="button"
        role="menuitem"
        onClick={() => {
          onEditItem(menu.item);
          setMenu(null);
        }}
        className="flex w-full items-center gap-2 px-3 py-1.5 text-[12px] text-white/85 hover:bg-white/[0.08]"
      >
        <Pencil className="h-3.5 w-3.5" />
        <span>ویرایش</span>
      </button>
      <button
        type="button"
        role="menuitem"
        onClick={() => {
          onOpenFolder(menu.item);
          setMenu(null);
        }}
        className="flex w-full items-center gap-2 px-3 py-1.5 text-[12px] text-white/85 hover:bg-white/[0.08]"
      >
        <FolderOpen className="h-3.5 w-3.5" />
        <span>باز کردن پوشه</span>
      </button>
      <button
        type="button"
        role="menuitem"
        onClick={() => {
          onCopyItem(menu.item);
          setMenu(null);
        }}
        className="flex w-full items-center gap-2 px-3 py-1.5 text-[12px] text-white/85 hover:bg-white/[0.08]"
      >
        <Copy className="h-3.5 w-3.5" />
        <span>کپی</span>
      </button>
      <button
        type="button"
        role="menuitem"
        onClick={() => {
          onSendToExtension(menu.item);
          setMenu(null);
        }}
        className="flex w-full items-center gap-2 px-3 py-1.5 text-[12px] text-white/85 hover:bg-white/[0.08]"
      >
        <Send className="h-3.5 w-3.5" />
        <span>ارسال به اکستنشن</span>
      </button>
      <div className="my-1 border-t border-white/[0.08]" />
      <button
        type="button"
        role="menuitem"
        onClick={() => {
          onDeleteItem(menu.item.id);
          setMenu(null);
        }}
        className="flex w-full items-center gap-2 px-3 py-1.5 text-[12px] text-rose-300 hover:bg-rose-500/[0.12]"
      >
        <Trash2 className="h-3.5 w-3.5" />
        <span>پاک کردن</span>
      </button>
    </div>
  ) : null;

  if (items.length === 0) {
    return (
      <div className="flex flex-1 flex-col items-center justify-center px-6 py-16 text-center">
        <div className="mb-4 flex h-12 w-12 items-center justify-center rounded-lg border" style={{ borderColor: 'var(--border)', background: 'var(--surface)', color: 'var(--text-muted)' }}>
          <FolderOpen className="h-5 w-5" />
        </div>
        <h3 className="text-[14px] font-semibold" style={{ color: 'var(--text)' }}>موردی در این بخش پیدا نشد</h3>
        <p className="mt-1.5 max-w-sm text-[12px] leading-relaxed" style={{ color: 'var(--text-secondary)' }}>
          می‌توانید پوشه دانلودشده HTML فیلم یا سریال را مستقیماً اینجا بکشید و رها کنید، فیلترها را تغییر دهید، یا از طریق TMDB عنوان جدید بیفزایید.
        </p>
        <div className="mt-5 flex flex-wrap items-center justify-center gap-2">
          <button type="button" onClick={onOpenHtmlImport} className="exo-btn exo-btn-primary">
            وارد کردن پوشه HTML
          </button>
          <button type="button" onClick={onOpenTmdb} className="exo-btn">
            جستجو در TMDB
          </button>
        </div>
      </div>
    );
  }

  if (viewMode === 'list') {
    const canReorder = sortField === 'custom';
    return (
      <>
      <div className="flex-1 overflow-y-auto px-5 py-4">
        <div className="overflow-hidden rounded-xl border border-white/[0.08] bg-[#191f2a]">
          <table className="w-full text-right border-collapse">
            <thead>
              <tr className="border-b border-white/[0.07] text-[11.5px] font-medium text-white/45">
                {canReorder ? <th className="w-16 px-3 py-2.5 text-center">ترتیب</th> : null}
                <th className="px-4 py-2.5">عنوان</th>
                <th className="hidden md:table-cell px-3 py-2.5">کارگردان</th>
                <th className="hidden lg:table-cell px-3 py-2.5">ژانر</th>
                <th className="hidden xl:table-cell px-3 py-2.5">کشور</th>
                <th className="px-3 py-2.5 text-left font-mono-num">سال</th>
                <th className="px-4 py-2.5 text-left font-mono-num">امتیاز</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-white/[0.05]">
              {items.map((item, idx) => {
                const isSelected = item.id === selectedId;
                return (
                  <tr
                    key={item.id}
                    onClick={() => onSelect(item.id)}
                    onContextMenu={(event) => openContextMenu(item, event)}
                    className={`group cursor-pointer transition-colors duration-150 ${
                      isSelected ? 'bg-[#2997d5]/16' : 'hover:bg-white/[0.04]'
                    }`}
                  >
                    {canReorder ? (
                      <td
                        className="px-2 py-2 text-center"
                        onClick={(e) => e.stopPropagation()}
                      >
                        <div className="inline-flex items-center gap-0.5 text-white/40">
                          <GripVertical className="h-3.5 w-3.5 text-white/25" />
                          <button
                            type="button"
                            disabled={idx === 0}
                            onClick={() => onMoveItem(item.id, 'up')}
                            title="انتقال به بالا"
                            className="rounded p-1 hover:bg-white/[0.08] hover:text-white disabled:opacity-25"
                          >
                            <ArrowUp className="h-3.5 w-3.5" />
                          </button>
                          <button
                            type="button"
                            disabled={idx === items.length - 1}
                            onClick={() => onMoveItem(item.id, 'down')}
                            title="انتقال به پایین"
                            className="rounded p-1 hover:bg-white/[0.08] hover:text-white disabled:opacity-25"
                          >
                            <ArrowDown className="h-3.5 w-3.5" />
                          </button>
                        </div>
                      </td>
                    ) : null}
                    <td className="px-4 py-2">
                      <div className="flex items-center gap-3 min-w-0">
                        <div className="h-11 w-8 shrink-0 overflow-hidden rounded-md border border-white/[0.08] bg-[#202938]">
                          <PosterImage
                            src={item.posterUrl}
                            localPath={item.mediaFiles?.posterPath}
                            title={item.title}
                            originalTitle={item.originalTitle}
                            year={item.year}
                            mediaType={item.mediaType}
                            className="h-full w-full"
                          />
                        </div>
                        <div className="min-w-0">
                          <div className="flex items-center gap-2">
                            <span className="truncate text-[13.5px] font-medium text-white">
                              {item.title}
                            </span>
                            {isItemIncomplete(item) ? (
                              <span className="text-[11px] text-amber-300/85 shrink-0">ناقص</span>
                            ) : null}
                          </div>
                          <p className="truncate text-[11.5px] text-white/45">
                            {item.mediaType === 'series'
                              ? 'سریال'
                              : item.mediaType === 'animation'
                              ? isSeriesLike(item)
                                ? 'انیمیشن سریالی'
                                : 'انیمیشن سینمایی'
                              : 'فیلم'}
                            {item.originalTitle && item.originalTitle !== item.title ? (
                              <>
                                {' · '}
                                <span className="font-latin">{item.originalTitle}</span>
                              </>
                            ) : null}
                          </p>
                        </div>
                      </div>
                    </td>
                    <td className="hidden md:table-cell px-3 py-2 text-[12.5px] text-white/65 truncate max-w-[160px]">
                      {item.director || '—'}
                    </td>
                    <td className="hidden lg:table-cell px-3 py-2 text-[12px] text-white/50 truncate max-w-[180px]">
                      {item.genres.length > 0 ? item.genres.slice(0, 3).join(' · ') : '—'}
                    </td>
                    <td className="hidden xl:table-cell px-3 py-2 text-[12px] text-white/50 truncate max-w-[150px]">
                      {item.countries && item.countries.length > 0
                        ? item.countries.join(' · ')
                        : '—'}
                    </td>
                    <td className="px-3 py-2 text-left font-mono-num text-[12.5px] text-white/65">
                      {item.year ?? '—'}
                    </td>
                    <td className="px-4 py-2 text-left font-mono-num text-[12.5px] font-medium text-amber-300/90">
                      {item.rating > 0 ? item.rating.toFixed(1) : '—'}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      </div>
      {contextMenu}
      </>
    );
  }

  return (
    <>
    <div className="exo-scroll flex-1 overflow-y-auto px-5 py-5 lg:px-7">
      <div
        className={`grid gap-4 ${
          posterSize === 'sm'
            ? 'grid-cols-3 sm:grid-cols-4 md:grid-cols-5 xl:grid-cols-6 2xl:grid-cols-7'
            : posterSize === 'lg'
            ? 'grid-cols-2 md:grid-cols-3 xl:grid-cols-4'
            : 'grid-cols-2 sm:grid-cols-3 md:grid-cols-4 xl:grid-cols-5 2xl:grid-cols-6'
        }`}
      >
        {groupedItems.map((group, idx) => {
          const item = preferredVersion(group.items);
          const versionCount = uniquePhysicalVersions(group.items).length;
          const isSelected = group.items.some((entry) => entry.id === selectedId);
          const isFavorite = favoriteIds?.has(item.id) ?? false;
          return (
            <div
              key={group.key}
              onClick={() => {
                onSelect(item.id);
                onOpenItem?.(item);
              }}
              onContextMenu={(event) => openContextMenu(item, event)}
              role="button"
              tabIndex={0}
              onKeyDown={(e) => {
                if (e.key === 'Enter' || e.key === ' ') {
                  e.preventDefault();
                  onSelect(item.id);
                }
              }}
              className="group relative flex cursor-pointer flex-col text-right focus-visible:outline-none"
            >
              {/* Poster Frame — fixed aspect ratio for every card */}
              <div
                className="relative aspect-[2/3] w-full overflow-hidden rounded-md border transition-colors duration-150"
                style={{
                  background: 'var(--surface)',
                  borderColor: isSelected ? 'var(--accent)' : 'var(--border)',
                  boxShadow: isSelected ? '0 0 0 1px var(--accent)' : undefined,
                }}
              >
                <PosterImage
                  src={item.posterUrl}
                  localPath={item.mediaFiles?.posterPath}
                  title={item.title}
                  originalTitle={item.originalTitle}
                  year={item.year}
                  mediaType={item.mediaType}
                  className="h-full w-full transition-transform duration-300 mac-ease group-hover:scale-[1.03]"
                />

                {versionCount > 1 ? (
                  <span
                    className="absolute left-2 top-2 rounded-md bg-[#2997d5]/90 px-1.5 py-0.5 text-[10.5px] font-semibold text-white shadow"
                    title={`${versionCount} نسخه فیزیکی از این اثر`}
                  >
                    {versionCount} نسخه
                  </span>
                ) : null}

                {/* Subtle bottom scrim only for quick trailer hover affordance */}
                <div className="pointer-events-none absolute inset-0 bg-gradient-to-t from-black/70 via-transparent to-transparent opacity-0 transition-opacity duration-150 group-hover:opacity-100" />

                {onToggleFavorite ? (
                  <button
                    type="button"
                    onClick={(event) => {
                      event.stopPropagation();
                      onToggleFavorite(item.id);
                    }}
                    title={isFavorite ? 'حذف از علاقه‌مندی‌ها' : 'افزودن به علاقه‌مندی‌ها'}
                    aria-label={isFavorite ? 'حذف از علاقه‌مندی‌ها' : 'افزودن به علاقه‌مندی‌ها'}
                    className={`absolute right-2 top-2 rounded-md p-1.5 backdrop-blur-sm transition-opacity ${
                      isFavorite ? 'bg-black/70 opacity-100' : 'bg-black/55 opacity-0 group-hover:opacity-100'
                    }`}
                  >
                    <Star className="h-3.5 w-3.5" style={{ color: isFavorite ? 'var(--warning)' : '#fff', fill: isFavorite ? 'var(--warning)' : 'transparent' }} />
                  </button>
                ) : null}

                {/* Hover Quick Actions */}
                <div className="absolute inset-x-2 bottom-2 flex items-center justify-between opacity-0 transition-opacity duration-150 group-hover:opacity-100">
                  {trailerInfo(item).usable ? (
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        onQuickPlayTrailer(item);
                      }}
                      className="flex items-center gap-1.5 rounded-md bg-black/75 px-2 py-1 text-[10.5px] font-medium text-white backdrop-blur-md hover:bg-[#2997d5]"
                    >
                      <Play className="h-3 w-3 fill-current" />
                      <span>تریلر</span>
                    </button>
                  ) : (
                    <span />
                  )}

                  <button
                    type="button"
                    onClick={(e) => {
                      e.stopPropagation();
                      onCopyItem(item);
                    }}
                    title="کپی اطلاعات فیلم"
                    aria-label="کپی اطلاعات فیلم"
                    className="ml-auto flex items-center gap-1 rounded-md bg-black/75 px-2 py-1 text-[10.5px] font-medium text-white backdrop-blur-md hover:bg-[#2997d5]"
                  >
                    <Copy className="h-3 w-3" />
                    <span>کپی</span>
                  </button>

                  {sortField === 'custom' ? (
                    <div
                      className="flex items-center gap-0.5 rounded-md border border-white/15 bg-black/75 p-0.5 backdrop-blur-md"
                      onClick={(e) => e.stopPropagation()}
                    >
                      <button
                        type="button"
                        disabled={idx === 0}
                        onClick={() => onMoveItem(item.id, 'up')}
                        title="جلوتر"
                        className="rounded p-1 text-white/80 hover:bg-white/15 disabled:opacity-30"
                      >
                        <ArrowUp className="h-3 w-3" />
                      </button>
                      <button
                        type="button"
                        disabled={idx === items.length - 1}
                        onClick={() => onMoveItem(item.id, 'down')}
                        title="عقب‌تر"
                        className="rounded p-1 text-white/80 hover:bg-white/15 disabled:opacity-30"
                      >
                        <ArrowDown className="h-3 w-3" />
                      </button>
                    </div>
                  ) : null}
                </div>
              </div>

              {/* Calm metadata under the poster: title, year, rating, type and genre */}
              <div className="mt-2 space-y-0.5 px-0.5">
                <div className="flex items-center justify-between gap-2">
                  <h3 className="truncate text-[12.5px] font-medium" style={{ color: 'var(--text)' }} title={item.title}>
                    {item.title}
                  </h3>
                  {isItemIncomplete(item) ? (
                    <span className="shrink-0 text-[10px] font-medium" style={{ color: 'var(--warning)' }}>
                      ناقص
                    </span>
                  ) : null}
                </div>

                <div className="flex items-center gap-1.5 truncate text-[11px]" style={{ color: 'var(--text-secondary)' }}>
                  <span className="inline-flex shrink-0 items-center gap-1">
                    {item.mediaType === 'series' ? (
                      <Tv className="h-3 w-3" style={{ color: 'var(--text-muted)' }} />
                    ) : item.mediaType === 'animation' ? (
                      <Shapes className="h-3 w-3" style={{ color: 'var(--text-muted)' }} />
                    ) : (
                      <Film className="h-3 w-3" style={{ color: 'var(--text-muted)' }} />
                    )}
                    {item.mediaType === 'series'
                      ? 'سریال'
                      : item.mediaType === 'animation'
                      ? isSeriesLike(item)
                        ? 'انیمیشن سریالی'
                        : 'انیمیشن سینمایی'
                      : 'فیلم'}
                  </span>
                  {item.year ? (
                    <>
                      <span aria-hidden="true">·</span>
                      <span className="font-mono-num">{item.year}</span>
                    </>
                  ) : null}
                  {item.rating > 0 ? (
                    <>
                      <span aria-hidden="true">·</span>
                      <span className="font-mono-num" style={{ color: 'var(--warning)' }}>
                        {item.rating.toFixed(1)}
                      </span>
                    </>
                  ) : null}
                </div>

                {item.genres.length > 0 ? (
                  <p className="truncate text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
                    {item.genres.slice(0, 2).join(' · ')}
                  </p>
                ) : null}
              </div>
            </div>
          );
        })}
      </div>
    </div>
    {contextMenu}
    </>
  );
}
