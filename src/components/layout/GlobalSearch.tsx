import { useEffect, useMemo, useRef, useState } from 'react';
import {
  Film,
  Folder,
  HardDrive,
  ListChecks,
  Search,
  Shapes,
  Star,
  Tv,
  UploadCloud,
  User,
  X,
} from 'lucide-react';
import type { ActorProfile, MediaItem, StorageDrive } from '../../types/media';
import type { TransferJobView } from '../../lib/desktop/api';
import { isItemIncomplete } from '../../utils/completeness';
import { isSeriesLike } from '../../lib/desktop/mediaKind';

interface GlobalSearchProps {
  open: boolean;
  library: MediaItem[];
  actors: ActorProfile[];
  drives: StorageDrive[];
  jobs: TransferJobView[];
  onClose: () => void;
  onSelectMedia: (item: MediaItem) => void;
  onFilterActor: (name: string) => void;
  onFilterGenre: (name: string) => void;
  onNavigate: (target: 'incomplete' | 'drives' | 'queue' | 'inbox') => void;
}

interface ResultItem {
  id: string;
  group: string;
  title: string;
  subtitle: string;
  icon: typeof Film;
  onPick: () => void;
}

export function GlobalSearch({
  open,
  library,
  actors,
  drives,
  jobs,
  onClose,
  onSelectMedia,
  onFilterActor,
  onFilterGenre,
  onNavigate,
}: GlobalSearchProps) {
  const [query, setQuery] = useState('');
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (open) {
      setQuery('');
      window.setTimeout(() => inputRef.current?.focus(), 30);
    }
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open, onClose]);

  const results = useMemo<ResultItem[]>(() => {
    const q = query.trim().toLowerCase();
    if (!q) return [];
    const out: ResultItem[] = [];
    const seenMedia = new Set<string>();

    for (const item of library) {
      const filePaths = [
        item.mediaFiles?.sourcePathHint || '',
        item.mediaFiles?.primaryFilePath || '',
        item.targetFolderPath || '',
        item.folderName || '',
      ]
        .filter(Boolean)
        .join(' ');
      const haystack = [
        item.title,
        item.originalTitle || '',
        ...item.genres,
        ...(item.countries || []),
        ...item.cast.map((cast) => cast.name),
        filePaths,
      ]
        .join(' ')
        .toLowerCase();
      if (!haystack.includes(q)) continue;
      seenMedia.add(item.id);
      const isFileMatch = filePaths.toLowerCase().includes(q) && !item.title.toLowerCase().includes(q);
      const seriesLike = isSeriesLike(item);
      const isAnimation = item.mediaType === 'animation';
      out.push({
        id: `media-${item.id}`,
        group: isItemIncomplete(item)
          ? 'موارد ناقص'
          : isAnimation
          ? 'انیمیشن‌ها'
          : seriesLike
          ? 'سریال‌ها'
          : 'کتابخانه',
        title: item.title,
        subtitle: [
          item.originalTitle,
          item.year,
          isAnimation
            ? seriesLike
              ? 'انیمیشن سریالی'
              : 'انیمیشن سینمایی'
            : seriesLike
            ? 'سریال'
            : 'فیلم',
        ]
          .filter(Boolean)
          .join(' · '),
        icon: isFileMatch ? Folder : isAnimation ? Shapes : seriesLike ? Tv : Film,
        onPick: () => {
          onSelectMedia(item);
          onClose();
        },
      });
    }

    for (const actor of actors) {
      if (!actor.name.toLowerCase().includes(q) && !(actor.originalName || '').toLowerCase().includes(q)) continue;
      out.push({
        id: `actor-${actor.id}`,
        group: 'بازیگران',
        title: actor.name,
        subtitle: actor.originalName || 'بازیگر',
        icon: User,
        onPick: () => {
          onFilterActor(actor.name);
          onClose();
        },
      });
    }

    const genres = new Set<string>();
    for (const item of library) for (const genre of item.genres) genres.add(genre);
    for (const genre of genres) {
      if (!genre.toLowerCase().includes(q)) continue;
      out.push({
        id: `genre-${genre}`,
        group: 'ژانرها',
        title: genre,
        subtitle: 'فیلتر کتابخانه بر اساس ژانر',
        icon: Star,
        onPick: () => {
          onFilterGenre(genre);
          onClose();
        },
      });
    }

    for (const drive of drives) {
      if (!`${drive.name} ${drive.rootLabel}`.toLowerCase().includes(q)) continue;
      out.push({
        id: `drive-${drive.id}`,
        group: 'هاردها',
        title: drive.name || drive.rootLabel,
        subtitle: drive.rootLabel,
        icon: HardDrive,
        onPick: () => {
          onNavigate('drives');
          onClose();
        },
      });
    }

    for (const job of jobs) {
      if (!`${job.id} ${job.mediaId} ${job.state} ${job.sourcePath || ''} ${job.destinationRoot || ''}`.toLowerCase().includes(q)) continue;
      out.push({
        id: `job-${job.id}`,
        group: 'عملیات انتقال',
        title: `انتقال ${job.id.slice(0, 8)}`,
        subtitle: `${job.state} · ${job.destinationRoot || '—'}`,
        icon: UploadCloud,
        onPick: () => {
          onNavigate('queue');
          onClose();
        },
      });
    }

    const incomplete = library.filter((item) => isItemIncomplete(item));
    if (incomplete.length > 0 && ('ناقص'.includes(q) || 'incomplete'.includes(q) || 'بازبینی'.includes(q))) {
      out.push({
        id: 'incomplete-group',
        group: 'موارد ناقص',
        title: `${incomplete.length} مورد نیازمند بازبینی`,
        subtitle: 'رفتن به صفحه موارد ناقص',
        icon: ListChecks,
        onPick: () => {
          onNavigate('incomplete');
          onClose();
        },
      });
    }

    // Prioritize media title matches and keep the list compact.
    out.sort((a, b) => {
      const aTitle = a.title.toLowerCase().startsWith(q) ? 0 : 1;
      const bTitle = b.title.toLowerCase().startsWith(q) ? 0 : 1;
      return aTitle - bTitle;
    });
    return out.slice(0, 40);
  }, [query, library, actors, drives, jobs, onSelectMedia, onFilterActor, onFilterGenre, onNavigate, onClose]);

  const grouped = useMemo(() => {
    const map = new Map<string, ResultItem[]>();
    for (const item of results) {
      const list = map.get(item.group) || [];
      list.push(item);
      map.set(item.group, list);
    }
    return Array.from(map.entries());
  }, [results]);

  if (!open) return null;

  return (
    <div
      className="fixed inset-0 z-[70] flex items-start justify-center bg-black/60 px-4 pt-[10vh] backdrop-blur-sm"
      onClick={onClose}
      role="dialog"
      aria-modal="true"
      aria-label="جست‌وجوی سراسری"
    >
      <div
        className="w-full max-w-2xl overflow-hidden rounded-xl border"
        style={{ background: 'var(--surface)', borderColor: 'var(--border-strong)', boxShadow: 'var(--shadow-popover)' }}
        onClick={(event) => event.stopPropagation()}
      >
        <div className="flex items-center gap-2.5 border-b px-4" style={{ borderColor: 'var(--border)' }}>
          <Search className="h-4 w-4 shrink-0" style={{ color: 'var(--text-muted)' }} />
          <input
            ref={inputRef}
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder="جست‌وجوی فیلم، بازیگر، ژانر، پوشه، هارد، انتقال یا موارد ناقص..."
            className="h-13 flex-1 bg-transparent py-3.5 text-[13.5px] outline-none"
            style={{ color: 'var(--text)' }}
          />
          <button
            type="button"
            onClick={onClose}
            className="rounded-md p-1.5 hover:bg-white/[0.06]"
            style={{ color: 'var(--text-muted)' }}
            aria-label="بستن جست‌وجو"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="exo-scroll max-h-[62vh] overflow-y-auto p-2">
          {!query.trim() ? (
            <div className="px-3 py-8 text-center text-[12.5px]" style={{ color: 'var(--text-muted)' }}>
              برای شروع تایپ کنید. جست‌وجو فقط از داده‌های واقعی کتابخانه، هاردها، بازیگران و صف انتقال استفاده می‌کند.
            </div>
          ) : grouped.length === 0 ? (
            <div className="px-3 py-8 text-center text-[12.5px]" style={{ color: 'var(--text-muted)' }}>
              نتیجه‌ای پیدا نشد.
            </div>
          ) : (
            grouped.map(([group, items]) => (
              <div key={group} className="mb-2 last:mb-0">
                <p className="px-2.5 py-1.5 text-[10.5px] font-medium" style={{ color: 'var(--text-muted)' }}>
                  {group}
                </p>
                {items.map((item) => {
                  const Icon = item.icon;
                  return (
                    <button
                      key={item.id}
                      type="button"
                      onClick={item.onPick}
                      className="flex w-full items-center gap-3 rounded-lg px-2.5 py-2 text-right transition-colors hover:bg-white/[0.05]"
                    >
                      <span
                        className="flex h-8 w-8 shrink-0 items-center justify-center rounded-md"
                        style={{ background: 'var(--elevated)', color: 'var(--text-secondary)' }}
                      >
                        <Icon className="h-4 w-4" />
                      </span>
                      <span className="min-w-0 flex-1">
                        <span className="block truncate text-[12.5px] font-medium" style={{ color: 'var(--text)' }}>
                          {item.title}
                        </span>
                        <span className="block truncate text-[11px]" style={{ color: 'var(--text-muted)' }}>
                          {item.subtitle}
                        </span>
                      </span>
                    </button>
                  );
                })}
              </div>
            ))
          )}
        </div>
        <div
          className="flex items-center justify-between border-t px-4 py-2 text-[10.5px]"
          style={{ borderColor: 'var(--border)', color: 'var(--text-muted)' }}
        >
          <span>Esc برای بستن</span>
          <span className="font-mono-num">Ctrl + K</span>
        </div>
      </div>
    </div>
  );
}
