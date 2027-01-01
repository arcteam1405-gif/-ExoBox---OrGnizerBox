import { useState } from 'react';
import {
  ArrowDownUp,
  LayoutGrid,
  List,
  RotateCcw,
  Search,
  SlidersHorizontal,
  Star,
  X,
} from 'lucide-react';
import type { MediaType, SortDirection, SortField, StorageDrive, ViewMode } from '../types/media';
import type { LibrarySection } from './layout/navigation';

export interface LibraryFilters {
  country: string;
  yearFrom: string;
  yearTo: string;
  minRating: string;
  driveId: string;
  genre: string;
  archiveStatus: 'all' | 'complete' | 'incomplete';
  assetGap: 'all' | 'no_poster' | 'no_banner';
}

export const EMPTY_LIBRARY_FILTERS: LibraryFilters = {
  country: '',
  yearFrom: '',
  yearTo: '',
  minRating: '',
  driveId: '',
  genre: '',
  archiveStatus: 'all',
  assetGap: 'all',
};

export type PosterSize = 'sm' | 'md' | 'lg';

interface LibraryToolbarProps {
  section: LibrarySection;
  animationSubFilter: 'all' | 'movie' | 'series';
  onAnimationSubFilterChange: (value: 'all' | 'movie' | 'series') => void;
  searchQuery: string;
  sortField: SortField;
  sortDirection: SortDirection;
  viewMode: ViewMode;
  posterSize: PosterSize;
  filters: LibraryFilters;
  genres: Array<{ name: string; count: number }>;
  countries: string[];
  drives: StorageDrive[];
  resultCount: number;
  totalCount: number;
  hasActiveFilters: boolean;
  onSectionChange: (section: LibrarySection) => void;
  onSearchChange: (query: string) => void;
  onSortFieldChange: (field: SortField) => void;
  onToggleSortDirection: () => void;
  onViewModeChange: (mode: ViewMode) => void;
  onPosterSizeChange: (size: PosterSize) => void;
  onFiltersChange: (filters: LibraryFilters) => void;
  onClearFilters: () => void;
}

const SECTIONS: Array<{ id: LibrarySection; label: string }> = [
  { id: 'all', label: 'همه' },
  { id: 'movie', label: 'فیلم‌ها' },
  { id: 'series', label: 'سریال‌ها' },
  { id: 'animation', label: 'انیمیشن‌ها' },
  { id: 'animation_movie', label: 'انیمیشن سینمایی' },
  { id: 'animation_series', label: 'انیمیشن سریالی' },
  { id: 'favorites', label: 'علاقه‌مندی‌ها' },
];

const ANIMATION_SUB_FILTERS: Array<{ id: 'all' | 'movie' | 'series'; label: string }> = [
  { id: 'all', label: 'همه' },
  { id: 'movie', label: 'سینمایی' },
  { id: 'series', label: 'سریالی' },
];

export function LibraryToolbar({
  section,
  animationSubFilter,
  onAnimationSubFilterChange,
  searchQuery,
  sortField,
  sortDirection,
  viewMode,
  posterSize,
  filters,
  genres,
  countries,
  drives,
  resultCount,
  totalCount,
  hasActiveFilters,
  onSectionChange,
  onSearchChange,
  onSortFieldChange,
  onToggleSortDirection,
  onViewModeChange,
  onPosterSizeChange,
  onFiltersChange,
  onClearFilters,
}: LibraryToolbarProps) {
  const [advancedOpen, setAdvancedOpen] = useState(false);

  const updateFilter = <K extends keyof LibraryFilters>(key: K, value: LibraryFilters[K]) => {
    onFiltersChange({ ...filters, [key]: value });
  };

  const advancedCount = [
    filters.country,
    filters.yearFrom,
    filters.yearTo,
    filters.minRating,
    filters.driveId,
    filters.genre,
    filters.archiveStatus !== 'all' ? filters.archiveStatus : '',
    filters.assetGap !== 'all' ? filters.assetGap : '',
  ].filter(Boolean).length;

  return (
    <div className="shrink-0 border-b" style={{ borderColor: 'var(--border)', background: 'var(--surface)' }}>
      <div className="mx-auto max-w-[1700px] px-4 pb-2 pt-2 lg:px-6">
        <div className="flex flex-wrap items-center gap-2">
          <div className="flex flex-wrap items-center gap-0.5">
            {SECTIONS.map((entry) => {
              const active = section === entry.id;
              return (
                <button
                  key={entry.id}
                  type="button"
                  onClick={() => onSectionChange(entry.id)}
                  className="rounded-md px-2 py-1 text-[11.5px] font-medium transition-colors"
                  style={
                    active
                      ? { background: 'var(--accent-soft)', color: '#8fd0f4' }
                      : { color: 'var(--text-secondary)' }
                  }
                >
                  {entry.label}
                </button>
              );
            })}
          </div>
          {section === 'animation' ? (
            <div
              className="flex items-center gap-0.5 rounded-md border p-0.5"
              style={{ borderColor: 'var(--border)' }}
              role="group"
              aria-label="نوع انیمیشن"
            >
              {ANIMATION_SUB_FILTERS.map((entry) => {
                const active = animationSubFilter === entry.id;
                return (
                  <button
                    key={entry.id}
                    type="button"
                    onClick={() => onAnimationSubFilterChange(entry.id)}
                    className="rounded px-2 py-0.5 text-[11px] font-medium transition-colors"
                    style={
                      active
                        ? { background: 'var(--accent-soft)', color: '#8fd0f4' }
                        : { color: 'var(--text-secondary)' }
                    }
                  >
                    {entry.label}
                  </button>
                );
              })}
            </div>
          ) : null}
          <span className="font-mono-num text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
            {resultCount.toLocaleString('fa-IR')} از {totalCount.toLocaleString('fa-IR')}
          </span>

          <div className="ms-auto flex flex-wrap items-center gap-1.5">
            <div className="relative w-40 sm:w-52">
              <Search className="pointer-events-none absolute right-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2" style={{ color: 'var(--text-muted)' }} />
              <input
                value={searchQuery}
                onChange={(event) => onSearchChange(event.target.value)}
                placeholder="جست‌وجو..."
                className="exo-input h-8 w-full pr-8 pl-6 text-[11.5px]"
                aria-label="جست‌وجو در کتابخانه"
              />
              {searchQuery ? (
                <button
                  type="button"
                  onClick={() => onSearchChange('')}
                  className="absolute left-2 top-1/2 -translate-y-1/2"
                  style={{ color: 'var(--text-muted)' }}
                  aria-label="پاک کردن جست‌وجو"
                >
                  <X className="h-3.5 w-3.5" />
                </button>
              ) : null}
            </div>
            <button
              type="button"
              onClick={() => setAdvancedOpen((value) => !value)}
              className="exo-btn h-8 px-2.5 py-0 text-[11px]"
              style={advancedOpen || advancedCount > 0 ? { borderColor: 'var(--accent)', color: 'var(--accent)' } : undefined}
            >
              <SlidersHorizontal className="h-3.5 w-3.5" />
              فیلترها
              {advancedCount > 0 ? (
                <span className="font-mono-num rounded px-1 text-[10px]" style={{ background: 'var(--accent-soft)' }}>
                  {advancedCount}
                </span>
              ) : null}
            </button>
            <select
              value={sortField}
              onChange={(event) => onSortFieldChange(event.target.value as SortField)}
              className="exo-input h-8 px-2 text-[11px]"
              aria-label="مرتب‌سازی"
            >
              <option value="custom">ترتیب دلخواه</option>
              <option value="title">نام اثر</option>
              <option value="year">سال انتشار</option>
              <option value="rating">امتیاز</option>
              <option value="createdAt">تاریخ افزودن</option>
              <option value="director">کارگردان</option>
              <option value="country">کشور</option>
            </select>
            <button type="button" onClick={onToggleSortDirection} className="exo-btn h-8 px-2 py-0 text-[11px]" title={sortDirection === 'asc' ? 'صعودی' : 'نزولی'}>
              <ArrowDownUp className="h-3.5 w-3.5" />
              {sortDirection === 'asc' ? 'صعودی' : 'نزولی'}
            </button>
            <div className="flex h-8 items-center rounded-md border p-0.5" style={{ borderColor: 'var(--border)', background: 'var(--surface)' }}>
              <button
                type="button"
                onClick={() => onViewModeChange('grid')}
                className="flex h-7 items-center gap-1 rounded px-1.5 text-[11px]"
                style={viewMode === 'grid' ? { background: 'var(--elevated)', color: 'var(--text)' } : { color: 'var(--text-muted)' }}
                title="نمای شبکه‌ای"
              >
                <LayoutGrid className="h-3.5 w-3.5" />
              </button>
              <button
                type="button"
                onClick={() => onViewModeChange('list')}
                className="flex h-7 items-center gap-1 rounded px-1.5 text-[11px]"
                style={viewMode === 'list' ? { background: 'var(--elevated)', color: 'var(--text)' } : { color: 'var(--text-muted)' }}
                title="نمای فهرستی"
              >
                <List className="h-3.5 w-3.5" />
              </button>
            </div>
            {viewMode === 'grid' ? (
              <div className="flex h-8 items-center gap-1 rounded-md border px-1.5" style={{ borderColor: 'var(--border)' }}>
                {(['sm', 'md', 'lg'] as const).map((size) => (
                  <button
                    key={size}
                    type="button"
                    onClick={() => onPosterSizeChange(size)}
                    className="h-2.5 w-2.5 rounded-full border"
                    title={size === 'sm' ? 'کوچک' : size === 'md' ? 'متوسط' : 'بزرگ'}
                    style={{
                      borderColor: posterSize === size ? 'var(--accent)' : 'var(--border-strong)',
                      background: posterSize === size ? 'var(--accent)' : 'transparent',
                    }}
                    aria-label={`اندازه پوستر ${size}`}
                  />
                ))}
              </div>
            ) : null}
          </div>
        </div>

        {advancedOpen ? (
          <div className="mt-3 grid grid-cols-2 gap-2.5 rounded-lg border p-3 md:grid-cols-3 xl:grid-cols-6" style={{ borderColor: 'var(--border)', background: 'var(--bg)' }}>
            <label className="flex flex-col gap-1 text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
              کشور
              <select value={filters.country} onChange={(event) => updateFilter('country', event.target.value)} className="exo-input h-8 px-2 text-[11.5px]">
                <option value="">همه کشورها</option>
                {countries.map((country) => (
                  <option key={country} value={country}>{country}</option>
                ))}
              </select>
            </label>
            <label className="flex flex-col gap-1 text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
              ژانر
              <select
                value={filters.genre}
                onChange={(event) => updateFilter('genre', event.target.value)}
                className="exo-input h-8 px-2 text-[11.5px]"
              >
                <option value="">همه ژانرها</option>
                {genres.map((genre) => (
                  <option key={genre.name} value={genre.name}>{genre.name}</option>
                ))}
              </select>
            </label>
            <label className="flex flex-col gap-1 text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
              سال از
              <input
                inputMode="numeric"
                value={filters.yearFrom}
                onChange={(event) => updateFilter('yearFrom', event.target.value.replace(/[^0-9]/g, '').slice(0, 4))}
                placeholder="مثلاً 2000"
                className="exo-input font-latin h-8 px-2 text-[11.5px]"
              />
            </label>
            <label className="flex flex-col gap-1 text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
              سال تا
              <input
                inputMode="numeric"
                value={filters.yearTo}
                onChange={(event) => updateFilter('yearTo', event.target.value.replace(/[^0-9]/g, '').slice(0, 4))}
                placeholder="مثلاً 2026"
                className="exo-input font-latin h-8 px-2 text-[11.5px]"
              />
            </label>
            <label className="flex flex-col gap-1 text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
              حداقل امتیاز
              <input
                inputMode="decimal"
                value={filters.minRating}
                onChange={(event) => updateFilter('minRating', event.target.value.replace(/[^0-9.]/g, '').slice(0, 4))}
                placeholder="مثلاً 7"
                className="exo-input font-latin h-8 px-2 text-[11.5px]"
              />
            </label>
            <label className="flex flex-col gap-1 text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
              هارد
              <select value={filters.driveId} onChange={(event) => updateFilter('driveId', event.target.value)} className="exo-input h-8 px-2 text-[11.5px]">
                <option value="">همه هاردها</option>
                {drives.map((drive) => (
                  <option key={drive.id} value={drive.id}>{drive.name || drive.rootLabel}</option>
                ))}
              </select>
            </label>
            <label className="flex flex-col gap-1 text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
              وضعیت آرشیو
              <select
                value={filters.archiveStatus}
                onChange={(event) => updateFilter('archiveStatus', event.target.value as LibraryFilters['archiveStatus'])}
                className="exo-input h-8 px-2 text-[11.5px]"
              >
                <option value="all">همه</option>
                <option value="complete">کامل</option>
                <option value="incomplete">ناقص / نیازمند بازبینی</option>
              </select>
            </label>
            <label className="flex flex-col gap-1 text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
              رسانه‌های جانبی
              <select
                value={filters.assetGap}
                onChange={(event) => updateFilter('assetGap', event.target.value as LibraryFilters['assetGap'])}
                className="exo-input h-8 px-2 text-[11.5px]"
              >
                <option value="all">همه</option>
                <option value="no_poster">بدون پوستر</option>
                <option value="no_banner">بدون بنر</option>
              </select>
            </label>
            <div className="col-span-2 flex items-center justify-end md:col-span-3 xl:col-span-6">
              <button type="button" onClick={onClearFilters} className="exo-btn h-8 py-0 text-[11px]">
                <RotateCcw className="h-3 w-3" />
                پاک کردن فیلترها
              </button>
            </div>
          </div>
        ) : null}

        {hasActiveFilters ? (
          <div className="flex flex-wrap items-center gap-1.5 pt-2">
            <span className="text-[10.5px]" style={{ color: 'var(--text-muted)' }}>فیلترهای فعال:</span>
            {filters.country ? (
              <button type="button" onClick={() => updateFilter('country', '')} className="exo-badge">
                کشور: {filters.country} <X className="h-3 w-3" />
              </button>
            ) : null}
            {filters.yearFrom || filters.yearTo ? (
              <button type="button" onClick={() => onFiltersChange({ ...filters, yearFrom: '', yearTo: '' })} className="exo-badge">
                سال: {filters.yearFrom || '...'} تا {filters.yearTo || '...'} <X className="h-3 w-3" />
              </button>
            ) : null}
            {filters.minRating ? (
              <button type="button" onClick={() => updateFilter('minRating', '')} className="exo-badge">
                <Star className="h-3 w-3" /> امتیاز ≥ {filters.minRating} <X className="h-3 w-3" />
              </button>
            ) : null}
            {filters.genre ? (
              <button type="button" onClick={() => updateFilter('genre', '')} className="exo-badge">
                ژانر: {filters.genre} <X className="h-3 w-3" />
              </button>
            ) : null}
            {filters.driveId ? (
              <button type="button" onClick={() => updateFilter('driveId', '')} className="exo-badge">
                هارد انتخاب‌شده <X className="h-3 w-3" />
              </button>
            ) : null}
            {filters.archiveStatus !== 'all' ? (
              <button type="button" onClick={() => updateFilter('archiveStatus', 'all')} className="exo-badge">
                {filters.archiveStatus === 'complete' ? 'کامل' : 'ناقص'} <X className="h-3 w-3" />
              </button>
            ) : null}
            {filters.assetGap !== 'all' ? (
              <button type="button" onClick={() => updateFilter('assetGap', 'all')} className="exo-badge">
                {filters.assetGap === 'no_poster' ? 'بدون پوستر' : 'بدون بنر'} <X className="h-3 w-3" />
              </button>
            ) : null}
          </div>
        ) : null}
      </div>
    </div>
  );
}
