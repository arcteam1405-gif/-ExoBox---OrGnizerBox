import { useMemo, useRef, useState } from 'react';
import {
  AlertTriangle,
  BadgeCheck,
  CheckCircle2,
  CircleDashed,
  Loader2,
  RefreshCw,
  SearchX,
  ShieldCheck,
  Square,
  Wand2,
} from 'lucide-react';
import type { MediaItem, TmdbDetailsResult, TmdbSearchResult } from '../types/media';
import { fetchTmdbDetails, searchTmdb } from '../lib/desktop/api';

interface MetadataVerificationProps {
  library: MediaItem[];
  tmdbConfigured: boolean | null;
  onApplyItem: (item: MediaItem) => void;
}

type CheckLevel = 'ok' | 'mismatch' | 'missing' | 'review';

interface FieldCheck {
  key: string;
  label: string;
  current: string;
  tmdb: string;
  level: CheckLevel;
}

type VerifyStatus = 'verified' | 'issues' | 'review' | 'not_found' | 'error';

interface VerifyResult {
  status: VerifyStatus;
  tmdbId?: number;
  details?: TmdbDetailsResult;
  checks: FieldCheck[];
  score: number;
  message?: string;
}

type ResultMap = Record<string, VerifyResult | undefined>;

const FILTERS: Array<{ id: 'all' | VerifyStatus | 'unchecked'; label: string }> = [
  { id: 'all', label: 'همه' },
  { id: 'issues', label: 'دارای اختلاف' },
  { id: 'review', label: 'نیازمند بررسی' },
  { id: 'not_found', label: 'یافت نشد' },
  { id: 'verified', label: 'تأییدشده' },
  { id: 'unchecked', label: 'بررسی‌نشده' },
];

/** نرمال‌سازی عنوان/نام برای مقایسه فارسی و انگلیسی (حذف نیم‌فاصله، اعراب و نشانه‌ها). */
function normalizeText(value?: string | null): string {
  return (value || '')
    .toLowerCase()
    .replace(/[يى]/g, 'ی')
    .replace(/ك/g, 'ک')
    .replace(/[\u064B-\u0652\u200c\u200f\u200e]/g, ' ')
    .replace(/[^a-z0-9\u0600-\u06ff]+/g, ' ')
    .trim();
}

function overlapRatio(left: string[], right: string[]): number {
  const a = new Set(left.map(normalizeText).filter(Boolean));
  const b = new Set(right.map(normalizeText).filter(Boolean));
  if (a.size === 0 || b.size === 0) return 0;
  let shared = 0;
  for (const value of a) if (b.has(value)) shared += 1;
  return shared / Math.min(a.size, b.size);
}

function isSeriesLike(item: MediaItem): boolean {
  return (
    item.mediaType === 'series' ||
    (item.mediaType === 'animation' && item.animationFormat === 'series')
  );
}

function buildChecks(item: MediaItem, details: TmdbDetailsResult): FieldCheck[] {
  const checks: FieldCheck[] = [];

  const itemTitles = [item.title, item.originalTitle].map(normalizeText).filter(Boolean);
  const tmdbTitles = [details.title, details.originalTitle]
    .map(normalizeText)
    .filter(Boolean);
  const titleMatches = itemTitles.some((title) => tmdbTitles.includes(title));
  checks.push({
    key: 'title',
    label: 'عنوان',
    current: item.title,
    tmdb: details.title,
    level: titleMatches ? 'ok' : 'mismatch',
  });

  checks.push({
    key: 'year',
    label: 'سال انتشار',
    current: item.year ? String(item.year) : '—',
    tmdb: details.year ? String(details.year) : '—',
    level: !item.year
      ? 'missing'
      : details.year && item.year === details.year
      ? 'ok'
      : 'mismatch',
  });

  checks.push({
    key: 'runtime',
    label: 'مدت (دقیقه)',
    current: item.runtime ? String(item.runtime) : '—',
    tmdb: details.runtime ? String(details.runtime) : '—',
    level:
      !item.runtime || !details.runtime
        ? 'ok'
        : Math.abs(item.runtime - details.runtime) <= 3
        ? 'ok'
        : 'mismatch',
  });

  if (isSeriesLike(item)) {
    checks.push({
      key: 'seasons',
      label: 'تعداد فصل',
      current: item.seasonsCount ? String(item.seasonsCount) : '—',
      tmdb: details.seasonsCount ? String(details.seasonsCount) : '—',
      level:
        !item.seasonsCount || !details.seasonsCount
          ? 'missing'
          : item.seasonsCount === details.seasonsCount
          ? 'ok'
          : 'mismatch',
    });
    checks.push({
      key: 'episodes',
      label: 'تعداد قسمت',
      current: item.episodesCount ? String(item.episodesCount) : '—',
      tmdb: details.episodesCount ? String(details.episodesCount) : '—',
      level:
        !item.episodesCount || !details.episodesCount
          ? 'ok'
          : item.episodesCount === details.episodesCount
          ? 'ok'
          : 'mismatch',
    });
  }

  const directorMatches =
    normalizeText(item.director) === normalizeText(details.director);
  checks.push({
    key: 'director',
    label: 'کارگردان',
    current: item.director || '—',
    tmdb: details.director || '—',
    level: !item.director.trim()
      ? 'missing'
      : !details.director || directorMatches
      ? 'ok'
      : 'review',
  });

  checks.push({
    key: 'genres',
    label: 'ژانرها',
    current: item.genres.join('، ') || '—',
    tmdb: details.genres.join('، ') || '—',
    level:
      item.genres.length === 0
        ? 'missing'
        : overlapRatio(item.genres, details.genres) >= 0.5
        ? 'ok'
        : 'review',
  });

  checks.push({
    key: 'countries',
    label: 'کشورها',
    current: (item.countries || []).join('، ') || '—',
    tmdb: (details.countries || []).join('، ') || '—',
    level:
      !item.countries || item.countries.length === 0
        ? 'missing'
        : overlapRatio(item.countries, details.countries || []) > 0
        ? 'ok'
        : 'review',
  });

  const itemCast = item.cast.map((member) => member.name);
  const tmdbCast = details.cast.map((member) => member.name);
  checks.push({
    key: 'cast',
    label: 'بازیگران',
    current: itemCast.slice(0, 4).join('، ') || '—',
    tmdb: tmdbCast.slice(0, 4).join('، ') || '—',
    level:
      itemCast.length === 0
        ? 'missing'
        : overlapRatio(itemCast, tmdbCast) >= 0.5
        ? 'ok'
        : 'review',
  });

  checks.push({
    key: 'poster',
    label: 'پوستر',
    current: item.posterUrl.trim() ? 'دارد' : 'ندارد',
    tmdb: details.posterUrl ? 'دارد' : 'ندارد',
    level: item.posterUrl.trim() ? 'ok' : 'missing',
  });

  checks.push({
    key: 'trailer',
    label: 'تریلر',
    current: item.trailerUrl.trim() ? 'دارد' : 'ندارد',
    tmdb: details.trailerUrl ? 'دارد' : 'ندارد',
    level: item.trailerUrl.trim() ? 'ok' : 'missing',
  });

  checks.push({
    key: 'overview',
    label: 'خلاصه داستان',
    current: item.overview.trim() ? 'دارد' : 'ندارد',
    tmdb: details.overview ? 'دارد' : 'ندارد',
    level: item.overview.trim() ? 'ok' : 'missing',
  });

  return checks;
}

function pickBestCandidate(
  item: MediaItem,
  results: TmdbSearchResult[]
): TmdbSearchResult | null {
  const wanted = [item.title, item.originalTitle].map(normalizeText).filter(Boolean);
  const matches = results.filter((r) => {
    if ((r.mediaType === 'series') !== isSeriesLike(item)) return false;
    if (item.tmdbId && item.tmdbId !== r.tmdbId) return false;
    if (!isSeriesLike(item) && item.year && item.year !== r.year) return false;
    return [r.title, r.originalTitle].map(normalizeText).some((t) => wanted.includes(t));
  });
  return matches.length === 1 && (item.tmdbId || item.year) ? matches[0] : null;
}

async function verifyItem(item: MediaItem): Promise<VerifyResult> {
  const query = (item.originalTitle || item.title || '').trim();
  if (!query) {
    return { status: 'error', checks: [], score: 0, message: 'عنوان این مورد خالی است.' };
  }

  const search = await searchTmdb({
    query,
    type: isSeriesLike(item) ? 'tv' : 'movie',
    year: item.year ? String(item.year) : undefined,
    language: 'fa-IR',
  });

  const candidates = (search.results || []).filter((result) => result.tmdbId > 0);
  if (candidates.length === 0) {
    return {
      status: 'not_found',
      checks: [],
      score: 0,
      message: 'موردی با این عنوان در TMDB پیدا نشد.',
    };
  }

  const best = pickBestCandidate(item, candidates);
  if (!best) return { status: 'not_found', checks: [], score: 0, message: 'تطبیق یکتا و مطمئن نیست. بررسی دستی لازم است.' };
  const details = await fetchTmdbDetails(
    best.mediaType === 'series' ? 'series' : 'movie',
    best.tmdbId
  );

  const checks = buildChecks(item, details);
  const okCount = checks.filter((check) => check.level === 'ok').length;
  const score = checks.length > 0 ? Math.round((okCount / checks.length) * 100) : 0;

  const hasMismatch = checks.some(
    (check) => check.level === 'mismatch' || check.level === 'missing'
  );
  const hasReview = checks.some((check) => check.level === 'review');

  return {
    status: hasMismatch ? 'issues' : hasReview ? 'review' : 'verified',
    tmdbId: best.tmdbId,
    details,
    checks,
    score,
  };
}

function mergeDetails(item: MediaItem, details: TmdbDetailsResult): MediaItem {
  return {
    ...item,
    title: details.title || item.title,
    originalTitle: details.originalTitle || item.originalTitle,
    year: details.year ?? item.year,
    rating: details.rating || item.rating,
    runtime: details.runtime ?? item.runtime,
    seasonsCount: details.seasonsCount ?? item.seasonsCount,
    episodesCount: details.episodesCount ?? item.episodesCount,
    seasons:
      details.seasons && details.seasons.length > 0 ? details.seasons : item.seasons,
    director: details.director || item.director,
    cast: details.cast.length > 0 ? details.cast : item.cast,
    genres: details.genres.length > 0 ? details.genres : item.genres,
    countries:
      details.countries && details.countries.length > 0
        ? details.countries
        : item.countries,
    overview: details.overview || item.overview,
    posterUrl: details.posterUrl || item.posterUrl,
    backdropUrl: details.backdropUrl || item.backdropUrl,
    trailerUrl: details.trailerUrl || item.trailerUrl,
    tmdbId: details.tmdbId,
  };
}

const LEVEL_LABEL: Record<CheckLevel, string> = {
  ok: 'منطبق',
  mismatch: 'اختلاف',
  missing: 'ناقص',
  review: 'بررسی دستی',
};

const LEVEL_CLASS: Record<CheckLevel, string> = {
  ok: 'text-emerald-400',
  mismatch: 'text-rose-400',
  missing: 'text-amber-300',
  review: 'text-sky-300',
};

const STATUS_META: Record<
  VerifyStatus,
  { label: string; className: string; icon: typeof CheckCircle2 }
> = {
  verified: { label: 'تأیید شد', className: 'text-emerald-400', icon: CheckCircle2 },
  issues: { label: 'دارای اختلاف', className: 'text-rose-400', icon: AlertTriangle },
  review: { label: 'نیازمند بررسی', className: 'text-sky-300', icon: ShieldCheck },
  not_found: { label: 'یافت نشد', className: 'text-white/50', icon: SearchX },
  error: { label: 'خطا', className: 'text-rose-400', icon: AlertTriangle },
};

const DELAY_BETWEEN_REQUESTS_MS = 260;

export function MetadataVerification({
  library,
  tmdbConfigured,
  onApplyItem,
}: MetadataVerificationProps) {
  const [results, setResults] = useState<ResultMap>({});
  const [checkingId, setCheckingId] = useState<string | null>(null);
  const [batch, setBatch] = useState<{ done: number; total: number } | null>(null);
  const [filter, setFilter] = useState<'all' | VerifyStatus | 'unchecked'>('all');
  const [banner, setBanner] = useState<string | null>(null);
  const cancelRef = useRef(false);

  const counts = useMemo(() => {
    let verified = 0;
    let issues = 0;
    let review = 0;
    let notFound = 0;
    let unchecked = 0;
    for (const item of library) {
      const result = results[item.id];
      if (!result) unchecked += 1;
      else if (result.status === 'verified') verified += 1;
      else if (result.status === 'issues' || result.status === 'error') issues += 1;
      else if (result.status === 'review') review += 1;
      else notFound += 1;
    }
    return { verified, issues, review, notFound, unchecked };
  }, [library, results]);

  const filtered = useMemo(() => {
    if (filter === 'all') return library;
    if (filter === 'unchecked') return library.filter((item) => !results[item.id]);
    return library.filter((item) => results[item.id]?.status === filter);
  }, [library, results, filter]);

  const setResult = (itemId: string, result: VerifyResult) => {
    setResults((prev) => ({ ...prev, [itemId]: result }));
  };

  const runSingle = async (item: MediaItem, fromBatch = false) => {
    if (!fromBatch) setCheckingId(item.id);
    try {
      const result = await verifyItem(item);
      setResult(item.id, result);
    } catch (error) {
      const message =
        error instanceof Error ? error.message : 'اعتبارسنجی این عنوان ناموفق بود.';
      setResult(item.id, { status: 'error', checks: [], score: 0, message });
      setBanner(message);
    } finally {
      if (!fromBatch) setCheckingId(null);
    }
  };

  const runAll = async () => {
    if (batch) return;
    cancelRef.current = false;
    setBanner(null);
    setBatch({ done: 0, total: library.length });
    for (let index = 0; index < library.length; index += 1) {
      if (cancelRef.current) break;
      await runSingle(library[index], true);
      setBatch({ done: index + 1, total: library.length });
      if (index < library.length - 1) {
        await new Promise((resolve) => setTimeout(resolve, DELAY_BETWEEN_REQUESTS_MS));
      }
    }
    setBatch(null);
  };

  const stopAll = () => {
    cancelRef.current = true;
  };

  const handleApply = async (item: MediaItem) => {
    const result = results[item.id];
    if (!result?.details || !result.tmdbId) return;
    onApplyItem(mergeDetails(item, result.details));
  };

  const progressPercent = batch
    ? Math.round((batch.done / Math.max(1, batch.total)) * 100)
    : 0;

  return (
    <div className="flex flex-1 min-h-0 flex-col bg-[#11151e]">
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-white/[0.07] bg-[#151820] px-4 py-3">
        <div className="min-w-0">
          <div className="flex items-center gap-2">
            <BadgeCheck className="h-4 w-4 text-[#2997d5] shrink-0" />
            <h2 className="text-[13.5px] font-semibold text-white truncate">
              اعتبارسنجی متادیتا با TMDB
            </h2>
          </div>
          <p className="mt-0.5 text-[11.5px] text-white/45">
            هر عنوان با TMDB تطبیق داده می‌شود و اختلاف عنوان، سال، عوامل، فصل‌ها و
            پوستر/تریلر گزارش می‌شود.
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          {batch ? (
            <button
              type="button"
              onClick={stopAll}
              className="inline-flex items-center gap-1.5 rounded-lg border border-rose-500/40 bg-rose-500/15 px-3 py-1.5 text-[12px] text-rose-200 hover:bg-rose-500/25"
            >
              <Square className="h-3.5 w-3.5" />
              <span>توقف</span>
            </button>
          ) : (
            <button
              type="button"
              onClick={() => void runAll()}
              disabled={library.length === 0 || tmdbConfigured === false}
              className="inline-flex items-center gap-1.5 rounded-lg bg-[#2997d5] px-3 py-1.5 text-[12px] font-medium text-white hover:bg-[#3aa8e4] disabled:opacity-45"
            >
              <Wand2 className="h-3.5 w-3.5" />
              <span>اعتبارسنجی همه ({library.length})</span>
            </button>
          )}
        </div>
      </div>

      {batch ? (
        <div className="border-b border-white/[0.06] bg-[#101217] px-4 py-2">
          <div className="flex items-center justify-between text-[11.5px] text-white/60">
            <span>
              در حال بررسی {batch.done + (batch.done < batch.total ? 1 : 0)} از{' '}
              {batch.total}
            </span>
            <span className="font-mono-num">{progressPercent}%</span>
          </div>
          <div className="mt-1 h-1.5 w-full overflow-hidden rounded-full bg-white/[0.08]">
            <div
              className="h-full bg-[#2997d5] transition-all"
              style={{ width: `${progressPercent}%` }}
            />
          </div>
        </div>
      ) : null}

      {tmdbConfigured === false ? (
        <div className="flex items-start gap-2.5 border-b border-amber-500/25 bg-amber-500/10 px-4 py-3 text-[12.5px] leading-relaxed text-amber-100">
          <AlertTriangle className="h-4 w-4 shrink-0 text-amber-400 mt-0.5" />
          <p>
            کلید TMDB تنظیم نشده است. کلید را در فایل تنظیمات برنامه
            (<code className="font-latin rounded bg-black/30 px-1">settings.json</code>)
            یا متغیر محیطی <code className="font-latin rounded bg-black/30 px-1">TMDB_API_KEY</code>{' '}
            قرار دهید و برنامه را دوباره اجرا کنید.
          </p>
        </div>
      ) : null}

      {banner ? (
        <div className="flex items-start justify-between gap-2 border-b border-white/[0.07] bg-[#161a24] px-4 py-2.5 text-[11.5px] text-white/80">
          <p className="leading-relaxed">{banner}</p>
          <button
            type="button"
            onClick={() => setBanner(null)}
            className="text-white/40 hover:text-white shrink-0"
          >
            ×
          </button>
        </div>
      ) : null}

      <div className="flex flex-wrap items-center gap-2 border-b border-white/[0.06] bg-[#101217] px-4 py-2">
        {FILTERS.map((entry) => {
          const badge =
            entry.id === 'all'
              ? library.length
              : entry.id === 'unchecked'
              ? counts.unchecked
              : entry.id === 'issues'
              ? counts.issues
              : entry.id === 'review'
              ? counts.review
              : entry.id === 'not_found'
              ? counts.notFound
              : counts.verified;
          return (
            <button
              key={entry.id}
              type="button"
              onClick={() => setFilter(entry.id)}
              className={`rounded-lg px-2.5 py-1 text-[11.5px] font-medium transition-colors ${
                filter === entry.id
                  ? 'bg-[#263144] text-white'
                  : 'text-white/55 hover:text-white'
              }`}
            >
              {entry.label} ({badge})
            </button>
          );
        })}
        <span className="ms-auto text-[11px] text-white/35">
          نتیجه‌ها تا پایان همین نشست نگه داشته می‌شوند.
        </span>
      </div>

      <div className="flex-1 overflow-y-auto divide-y divide-white/[0.06]">
        {filtered.length === 0 ? (
          <div className="flex flex-col items-center justify-center p-10 text-center">
            <CircleDashed className="h-8 w-8 text-white/25 mb-2" />
            <p className="text-[13px] font-medium text-white/75">
              موردی در این فیلتر وجود ندارد
            </p>
          </div>
        ) : (
          filtered.map((item) => {
            const result = results[item.id];
            const isChecking = checkingId === item.id;
            const meta = result ? STATUS_META[result.status] : null;
            const StatusIcon = meta?.icon ?? CircleDashed;
            const issues = result?.checks.filter((check) => check.level !== 'ok') ?? [];

            return (
              <div key={item.id} className="p-4 space-y-2.5 hover:bg-white/[0.02]">
                <div className="flex flex-wrap items-start justify-between gap-3">
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <h3 className="truncate text-[13.5px] font-semibold text-white">
                        {item.title}
                      </h3>
                      {item.year ? (
                        <span className="font-mono-num text-[11px] text-white/40">
                          {item.year}
                        </span>
                      ) : null}
                      <span
                        className={`inline-flex items-center gap-1 text-[11px] shrink-0 ${
                          meta?.className ?? 'text-white/40'
                        }`}
                      >
                        <StatusIcon className="h-3.5 w-3.5" />
                        <span>{meta?.label ?? 'بررسی‌نشده'}</span>
                      </span>
                      {typeof result?.score === 'number' ? (
                        <span className="font-mono-num text-[11px] text-white/45">
                          {result.score}% تطابق
                        </span>
                      ) : null}
                    </div>
                    <p className="mt-0.5 truncate text-[11.5px] text-white/45">
                      {item.originalTitle || '—'}
                      {result?.tmdbId ? ` · TMDB #${result.tmdbId}` : ''}
                      {issues.length > 0
                        ? ` · ${issues.length} مورد نیازمند اقدام`
                        : ''}
                    </p>
                  </div>

                  <div className="flex flex-wrap items-center gap-1.5 shrink-0">
                    {result && result.status !== 'not_found' && result.status !== 'error' ? (
                      <button
                        type="button"
                        onClick={() => void handleApply(item)}
                        className="inline-flex items-center gap-1 rounded-md bg-[#2997d5] px-2.5 py-1 text-[11px] font-medium text-white hover:bg-[#3aa8e4]"
                      >
                        <CheckCircle2 className="h-3 w-3" />
                        <span>اعمال اطلاعات TMDB</span>
                      </button>
                    ) : null}
                    <button
                      type="button"
                      onClick={() => void runSingle(item)}
                      disabled={isChecking || Boolean(batch)}
                      className="inline-flex items-center gap-1 rounded-md border border-white/[0.1] bg-white/[0.05] px-2.5 py-1 text-[11px] text-white/85 hover:bg-white/[0.1] disabled:opacity-50"
                    >
                      {isChecking ? (
                        <Loader2 className="h-3 w-3 animate-spin" />
                      ) : (
                        <RefreshCw className="h-3 w-3" />
                      )}
                      <span>{result ? 'بررسی دوباره' : 'اعتبارسنجی'}</span>
                    </button>
                  </div>
                </div>

                {result?.message && result.checks.length === 0 ? (
                  <p className="rounded-lg border border-white/[0.06] bg-[#191f2a] px-3 py-2 text-[11.5px] text-white/65">
                    {result.message}
                  </p>
                ) : null}

                {result && issues.length > 0 ? (
                  <div className="overflow-hidden rounded-lg border border-white/[0.06]">
                    <table className="w-full text-[11.5px]">
                      <thead className="bg-[#191f2a] text-white/45">
                        <tr>
                          <th className="px-3 py-1.5 text-right font-medium">فیلد</th>
                          <th className="px-3 py-1.5 text-right font-medium">
                            مقدار فعلی
                          </th>
                          <th className="px-3 py-1.5 text-right font-medium">TMDB</th>
                          <th className="px-3 py-1.5 text-right font-medium">وضعیت</th>
                        </tr>
                      </thead>
                      <tbody className="divide-y divide-white/[0.05]">
                        {issues.map((check) => (
                          <tr key={check.key} className="bg-[#12141a]">
                            <td className="px-3 py-1.5 text-white/70">{check.label}</td>
                            <td className="px-3 py-1.5 text-white/85">{check.current}</td>
                            <td className="px-3 py-1.5 text-white/85">{check.tmdb}</td>
                            <td
                              className={`px-3 py-1.5 ${LEVEL_CLASS[check.level]}`}
                            >
                              {LEVEL_LABEL[check.level]}
                            </td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                ) : null}
              </div>
            );
          })
        )}
      </div>
    </div>
  );
}
