import { useEffect, useRef, useState } from 'react';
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
  Trash2,
  Tv,
} from 'lucide-react';
import type { MediaItem, SortField, ViewMode } from '../types/media';
import { isItemIncomplete } from '../utils/completeness';
import { PosterImage } from './PosterImage';

interface MediaGridProps {
  items: MediaItem[];
  selectedId: string | null;
  viewMode: ViewMode;
  sortField: SortField;
  onSelect: (id: string) => void;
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
  onSelect,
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
      className="fixed z-50 w-48 overflow-hidden rounded-xl border border-white/[0.12] bg-[#1a1d24] py-1 shadow-2xl shadow-black/60"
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
      {menu.item.trailerUrl ? (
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
        <div className="mb-4 flex h-14 w-14 items-center justify-center rounded-2xl border border-white/[0.08] bg-[#15171c] text-white/40">
          <FolderOpen className="h-6 w-6" />
        </div>
        <h3 className="text-base font-semibold text-white">موردی در این بخش پیدا نشد</h3>
        <p className="mt-1.5 max-w-sm text-[13px] leading-relaxed text-white/50">
          می‌توانید پوشه دانلودشده HTML فیلم یا سریال را مستقیماً اینجا بکشید و رها کنید، یا از طریق TMDB عنوان جدید بیفزایید.
        </p>
        <div className="mt-6 flex flex-wrap items-center justify-center gap-3">
          <button
            type="button"
            onClick={onOpenHtmlImport}
            className="rounded-lg bg-[#0a84ff] px-4 py-2 text-[13px] font-medium text-white hover:bg-[#2492ff] transition-colors whitespace-nowrap"
          >
            وارد کردن پوشه HTML
          </button>
          <button
            type="button"
            onClick={onOpenTmdb}
            className="rounded-lg border border-white/[0.1] bg-white/[0.05] px-4 py-2 text-[13px] font-medium text-white/85 hover:bg-white/[0.09] transition-colors whitespace-nowrap"
          >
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
        <div className="overflow-hidden rounded-xl border border-white/[0.08] bg-[#13151a]">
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
                      isSelected ? 'bg-[#0a84ff]/16' : 'hover:bg-white/[0.04]'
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
                        <div className="h-11 w-8 shrink-0 overflow-hidden rounded-md border border-white/[0.08] bg-[#1a1d24]">
                          <PosterImage
                            src={item.posterUrl}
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
                              ? item.animationFormat === 'series'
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
    <div className="flex-1 overflow-y-auto px-5 py-5">
      <div className="grid grid-cols-2 gap-5 sm:grid-cols-3 lg:grid-cols-3 xl:grid-cols-4 2xl:grid-cols-5">
        {items.map((item, idx) => {
          const isSelected = item.id === selectedId;
          return (
            <div
              key={item.id}
              onClick={() => onSelect(item.id)}
              onContextMenu={(event) => openContextMenu(item, event)}
              role="button"
              tabIndex={0}
              onKeyDown={(e) => {
                if (e.key === 'Enter' || e.key === ' ') {
                  e.preventDefault();
                  onSelect(item.id);
                }
              }}
              className={`group relative flex flex-col text-right transition-transform duration-200 mac-ease focus-visible:outline-none ${
                isSelected ? 'scale-[1.01]' : ''
              }`}
            >
              {/* Poster Frame */}
              <div
                className={`relative aspect-[3/4] w-full overflow-hidden rounded-xl border transition-all duration-200 mac-ease bg-[#15171c] ${
                  isSelected
                    ? 'border-[#0a84ff] ring-2 ring-[#0a84ff]/35 shadow-lg shadow-black/40'
                    : 'border-white/[0.08] group-hover:border-white/[0.18]'
                }`}
              >
                <PosterImage
                  src={item.posterUrl}
                  title={item.title}
                  originalTitle={item.originalTitle}
                  year={item.year}
                  mediaType={item.mediaType}
                  className="h-full w-full transition-transform duration-300 mac-ease group-hover:scale-[1.03]"
                />

                {/* Subtle bottom scrim only for quick trailer hover affordance */}
                <div className="pointer-events-none absolute inset-0 bg-gradient-to-t from-black/75 via-transparent to-transparent opacity-0 transition-opacity duration-200 group-hover:opacity-100" />

                {/* Full-screen playback affordance (click passes through to the card) */}
                <div className="pointer-events-none absolute inset-0 flex items-center justify-center opacity-0 transition-opacity duration-200 group-hover:opacity-100">
                  <span className="flex h-11 w-11 items-center justify-center rounded-full border border-white/20 bg-black/60 text-white shadow-lg backdrop-blur-md">
                    <Play className="h-5 w-5 fill-current" />
                  </span>
                </div>

                {/* Hover Quick Actions */}
                <div className="absolute inset-x-2.5 bottom-2.5 flex items-center justify-between opacity-0 transition-opacity duration-200 group-hover:opacity-100">
                  {item.trailerUrl ? (
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        onQuickPlayTrailer(item);
                      }}
                      className="flex items-center gap-1.5 rounded-lg bg-black/75 backdrop-blur-md border border-white/15 px-2.5 py-1.5 text-[11.5px] font-medium text-white hover:bg-[#0a84ff] hover:border-[#0a84ff] transition-colors"
                    >
                      <Play className="h-3 w-3 fill-current" />
                      <span>تریلر</span>
                    </button>
                  ) : (
                    <span />
                  )}

                  {sortField === 'custom' ? (
                    <div
                      className="flex items-center gap-1 rounded-lg bg-black/75 backdrop-blur-md border border-white/15 p-0.5"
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

              {/* Clean Unboxed Metadata Beneath Poster (Zero-Pill Discipline) */}
              <div className="mt-2.5 space-y-0.5 px-0.5">
                <div className="flex items-center justify-between gap-2">
                  <h3 className="truncate text-[13.5px] font-semibold text-white/95 group-hover:text-white">
                    {item.title}
                  </h3>
                  {isItemIncomplete(item) ? (
                    <span className="text-[11px] font-medium text-amber-300/85 shrink-0">
                      ناقص
                    </span>
                  ) : null}
                </div>

                <div className="flex items-center gap-1.5 text-[12px] text-white/50 truncate">
                  <span className="inline-flex items-center gap-1 shrink-0">
                    {item.mediaType === 'series' ? (
                      <Tv className="h-3 w-3 text-white/40" />
                    ) : item.mediaType === 'animation' ? (
                      <Shapes className="h-3 w-3 text-white/40" />
                    ) : (
                      <Film className="h-3 w-3 text-white/40" />
                    )}
                    {item.mediaType === 'series'
                      ? 'سریال'
                      : item.mediaType === 'animation'
                      ? item.animationFormat === 'series'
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
                      <span className="font-mono-num text-amber-300/85">
                        {item.rating.toFixed(1)}
                      </span>
                    </>
                  ) : null}
                </div>

                {item.genres.length > 0 ? (
                  <p className="truncate text-[11.5px] text-white/38">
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
