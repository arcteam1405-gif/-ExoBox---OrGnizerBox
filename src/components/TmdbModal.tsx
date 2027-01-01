import { useEffect, useState } from 'react';
import { AlertCircle, Film, Loader2, Search, Shapes, Sparkles, Tv, X } from 'lucide-react';
import type { MediaItem, MediaType, TmdbDetailsResult, TmdbSearchResult } from '../types/media';
import { fetchTmdbDetails, searchTmdb } from '../lib/desktop/api';
import { hasAnimationGenre, isSeriesLike } from '../lib/desktop/mediaKind';
import { PosterImage } from './PosterImage';

interface TmdbModalProps {
  isOpen: boolean;
  targetItem: MediaItem | null; // null = create new, non-null = sync/enrich existing item
  tmdbConfigured: boolean | null;
  existingCount: number;
  onClose: () => void;
  onApplyItem: (item: MediaItem, isNew: boolean) => void;
}

export function TmdbModal({
  isOpen,
  targetItem,
  tmdbConfigured,
  existingCount,
  onClose,
  onApplyItem,
}: TmdbModalProps) {
  const [query, setQuery] = useState('');
  const [searchType, setSearchType] = useState<'multi' | 'movie' | 'tv'>('multi');
  const [year, setYear] = useState('');
  const [results, setResults] = useState<TmdbSearchResult[]>([]);
  const [isSearching, setIsSearching] = useState(false);
  const [importingId, setImportingId] = useState<number | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  useEffect(() => {
    if (isOpen) {
      setResults([]);
      setErrorMsg(null);
      if (targetItem) {
        setQuery(targetItem.originalTitle || targetItem.title);
        setSearchType(isSeriesLike(targetItem) ? 'tv' : 'movie');
        setYear(targetItem.year ? String(targetItem.year) : '');
      } else {
        setQuery('');
        setSearchType('multi');
        setYear('');
      }
    }
  }, [isOpen, targetItem]);

  const handleSearch = async (e?: React.FormEvent) => {
    if (e) e.preventDefault();
    const cleaned = query.trim();
    if (!cleaned) return;

    setIsSearching(true);
    setErrorMsg(null);
    try {
      const params = new URLSearchParams({
        query: cleaned,
        type: searchType,
        language: 'fa-IR',
      });
      if (year.trim()) params.set('year', year.trim());

      const data = await searchTmdb({
        query: cleaned,
        type: searchType,
        language: 'fa-IR',
        year: year.trim() || undefined,
      });
      setResults(Array.isArray(data.results) ? data.results : []);
      if (!data.results || data.results.length === 0) {
        setErrorMsg('موردی با این عنوان در TMDB یافت نشد. نام انگلیسی فیلم یا سریال را نیز امتحان کنید.');
      }
    } catch (err) {
      setErrorMsg(
        err instanceof Error ? err.message : 'خطا در ارتباط با سرور TMDB.'
      );
    } finally {
      setIsSearching(false);
    }
  };

  useEffect(() => {
    if (isOpen && targetItem && tmdbConfigured && (targetItem.originalTitle || targetItem.title)) {
      handleSearch();
    }
  }, [isOpen, targetItem?.id]);

  if (!isOpen) return null;

  const handleSelectResult = async (result: TmdbSearchResult) => {
    setImportingId(result.tmdbId);
    setErrorMsg(null);
    try {
      const details: TmdbDetailsResult = await fetchTmdbDetails(
        result.mediaType,
        result.tmdbId
      );

      const isAnimation = hasAnimationGenre(details.genres);
      const resolvedMediaType: MediaType = isAnimation ? 'animation' : details.mediaType;
      const resolvedAnimationFormat =
        resolvedMediaType === 'animation'
          ? details.mediaType === 'series'
            ? 'series'
            : 'movie'
          : undefined;

      if (targetItem) {
        const merged: MediaItem = {
          ...targetItem,
          mediaType: targetItem.classificationOverride ? targetItem.mediaType : resolvedMediaType,
          animationFormat: targetItem.classificationOverride
            ? targetItem.animationFormat
            : resolvedAnimationFormat,
          title: details.title || targetItem.title,
          originalTitle: details.originalTitle || targetItem.originalTitle,
          year: details.year ?? targetItem.year,
          rating: details.rating || targetItem.rating,
          runtime: details.runtime ?? targetItem.runtime,
          seasonsCount: details.seasonsCount ?? targetItem.seasonsCount,
          episodesCount: details.episodesCount ?? targetItem.episodesCount,
          seasons:
            details.seasons && details.seasons.length > 0
              ? details.seasons
              : targetItem.seasons,
          director: details.director || targetItem.director,
          cast: details.cast.length > 0 ? details.cast : targetItem.cast,
          genres: details.genres.length > 0 ? details.genres : targetItem.genres,
          countries:
            details.countries && details.countries.length > 0
              ? details.countries
              : targetItem.countries || [],
          overview: details.overview || targetItem.overview,
          posterUrl: details.posterUrl || targetItem.posterUrl,
          backdropUrl: details.backdropUrl || targetItem.backdropUrl,
          trailerUrl: details.trailerUrl || targetItem.trailerUrl,
          tmdbId: details.tmdbId,
        };
        onApplyItem(merged, false);
      } else {
        const created: MediaItem = {
          id: `media-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
          mediaType: resolvedMediaType,
          animationFormat: resolvedAnimationFormat,
          title: details.title,
          originalTitle: details.originalTitle,
          year: details.year,
          rating: details.rating,
          runtime: details.runtime,
          seasonsCount: details.seasonsCount,
          episodesCount: details.episodesCount,
          seasons: details.seasons || [],
          director: details.director,
          cast: details.cast,
          genres: details.genres,
          countries: details.countries || [],
          overview: details.overview,
          posterUrl: details.posterUrl,
          backdropUrl: details.backdropUrl,
          trailerUrl: details.trailerUrl,
          tmdbId: details.tmdbId,
          customOrder: existingCount + 1,
          createdAt: Date.now(),
        };
        onApplyItem(created, true);
      }
      onClose();
    } catch (err) {
      setErrorMsg(
        err instanceof Error ? err.message : 'خطا در دریافت جزئیات از TMDB.'
      );
    } finally {
      setImportingId(null);
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/80 backdrop-blur-md p-4"
      onClick={onClose}
    >
      <div
        className="flex max-h-[86vh] w-full max-w-2xl flex-col overflow-hidden rounded-2xl border border-white/[0.12] bg-[#13151b] shadow-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="flex items-center justify-between border-b border-white/[0.08] px-6 py-4">
          <div className="flex items-center gap-3">
            <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-[#2997d5]/18 text-[#2997d5]">
              <Sparkles className="h-4.5 w-4.5" />
            </div>
            <div>
              <h2 className="text-[15.5px] font-semibold text-white">
                {targetItem
                  ? `تکمیل اطلاعات «${targetItem.title}» از TMDB`
                  : 'جستجو و افزودن از TMDB'}
              </h2>
              <p className="text-[12px] text-white/45">
                دریافت خودکار پوستر، کارگردان، بازیگران، ژانرها و تریلر یوتیوب
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg p-1.5 text-white/55 hover:bg-white/[0.08] hover:text-white"
            aria-label="بستن"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        {/* Body */}
        <div className="flex-1 overflow-y-auto p-6 space-y-5">
          {tmdbConfigured === false ? (
            <div className="flex items-start gap-3 rounded-xl border border-amber-500/30 bg-amber-500/10 p-4 text-[13px] leading-relaxed text-amber-100">
              <AlertCircle className="h-5 w-5 shrink-0 text-amber-400 mt-0.5" />
              <div className="space-y-1">
                <p className="font-semibold">کلید API سایت TMDB روی سرور تنظیم نشده است</p>
                <p className="text-amber-200/80 text-[12.5px]">
                  برای فعال‌سازی جستجوی زنده TMDB، متغیر محیطی{' '}
                  <code className="font-latin rounded bg-black/30 px-1.5 py-0.5 text-[11.5px]">
                    TMDB_API_KEY
                  </code>{' '}
                  را در بخش Secrets تنظیم کنید. در این فاصله، وارد کردن پوشه HTML و ویرایش دستی تمام بخش‌ها بدون محدودیت فعال است.
                </p>
              </div>
            </div>
          ) : null}

          <form onSubmit={handleSearch} className="flex flex-wrap items-center gap-2.5">
            <div className="relative flex-1 min-w-[200px]">
              <Search className="pointer-events-none absolute right-3 top-1/2 h-4 w-4 -translate-y-1/2 text-white/40" />
              <input
                type="text"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="نام فیلم یا سریال (فارسی یا انگلیسی)..."
                className="w-full rounded-xl border border-white/[0.1] bg-[#181a20] py-2.5 pr-9 pl-3 text-[13px] text-white placeholder:text-white/35 focus:border-[#2997d5] focus:outline-none"
              />
            </div>

            <select
              value={searchType}
              onChange={(e) => setSearchType(e.target.value as 'multi' | 'movie' | 'tv')}
              className="rounded-xl border border-white/[0.1] bg-[#181a20] px-3 py-2.5 text-[12.5px] text-white focus:border-[#2997d5] focus:outline-none"
            >
              <option value="multi">همه</option>
              <option value="movie">فیلم</option>
              <option value="tv">سریال</option>
            </select>

            <input
              type="text"
              dir="ltr"
              value={year}
              onChange={(e) => setYear(e.target.value)}
              placeholder="سال"
              className="font-mono-num w-20 rounded-xl border border-white/[0.1] bg-[#181a20] px-3 py-2.5 text-center text-[12.5px] text-white placeholder:text-white/35 focus:border-[#2997d5] focus:outline-none"
            />

            <button
              type="submit"
              disabled={isSearching || !query.trim()}
              className="inline-flex items-center gap-2 rounded-xl bg-[#2997d5] px-4 py-2.5 text-[13px] font-medium text-white hover:bg-[#3aa8e4] disabled:opacity-45 transition-colors whitespace-nowrap"
            >
              {isSearching ? (
                <Loader2 className="h-4 w-4 animate-spin" />
              ) : (
                <Search className="h-4 w-4" />
              )}
              <span>جستجو</span>
            </button>
          </form>

          {errorMsg ? (
            <div className="rounded-xl border border-white/[0.08] bg-[#181a21] px-4 py-3 text-[12.5px] text-white/75">
              {errorMsg}
            </div>
          ) : null}

          {results.length > 0 ? (
            <div className="divide-y divide-white/[0.07] rounded-xl border border-white/[0.08] bg-[#191f2a]">
              {results.map((res) => {
                const isImporting = importingId === res.tmdbId;
                return (
                  <div
                    key={`${res.mediaType}-${res.tmdbId}`}
                    className="flex items-start gap-3.5 p-3.5 hover:bg-white/[0.03] transition-colors"
                  >
                    <div className="h-22 w-15 shrink-0 overflow-hidden rounded-lg border border-white/[0.08] bg-[#1d2028]">
                      <PosterImage
                        src={res.posterUrl}
                        title={res.title}
                        originalTitle={res.originalTitle}
                        year={res.year}
                        mediaType={res.mediaType}
                        className="h-full w-full"
                      />
                    </div>

                    <div className="flex-1 min-w-0">
                      <div className="flex items-center gap-2">
                        <h4 className="truncate text-[14px] font-semibold text-white">
                          {res.title}
                        </h4>
                        <span className="inline-flex items-center gap-1 text-[11px] text-white/45 shrink-0">
                          {res.mediaType === 'series' ? (
                            <Tv className="h-3 w-3" />
                          ) : res.mediaType === 'animation' ? (
                            <Shapes className="h-3 w-3" />
                          ) : (
                            <Film className="h-3 w-3" />
                          )}
                          {res.mediaType === 'series'
                            ? 'سریال'
                            : res.mediaType === 'animation'
                            ? 'انیمیشن'
                            : 'فیلم'}
                        </span>
                      </div>

                      <div className="mt-0.5 flex items-center gap-2 text-[12px] text-white/45">
                        {res.originalTitle && res.originalTitle !== res.title ? (
                          <span className="font-latin truncate" dir="ltr">
                            {res.originalTitle}
                          </span>
                        ) : null}
                        {res.year ? (
                          <>
                            <span>·</span>
                            <span className="font-mono-num">{res.year}</span>
                          </>
                        ) : null}
                        {res.rating > 0 ? (
                          <>
                            <span>·</span>
                            <span className="font-mono-num text-amber-300">
                              {res.rating.toFixed(1)}
                            </span>
                          </>
                        ) : null}
                      </div>

                      {res.overview ? (
                        <p className="mt-1.5 line-clamp-2 text-[12px] leading-relaxed text-white/55">
                          {res.overview}
                        </p>
                      ) : null}
                    </div>

                    <button
                      type="button"
                      disabled={isImporting}
                      onClick={() => handleSelectResult(res)}
                      className="shrink-0 rounded-lg bg-[#2997d5] px-3.5 py-2 text-[12px] font-medium text-white hover:bg-[#3aa8e4] disabled:opacity-50 transition-colors whitespace-nowrap"
                    >
                      {isImporting ? (
                        <Loader2 className="h-4 w-4 animate-spin" />
                      ) : targetItem ? (
                        'اعمال اطلاعات'
                      ) : (
                        'افزودن'
                      )}
                    </button>
                  </div>
                );
              })}
            </div>
          ) : null}
        </div>
      </div>
    </div>
  );
}
