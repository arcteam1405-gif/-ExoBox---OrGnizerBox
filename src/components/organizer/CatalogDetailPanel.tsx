import { useEffect, useState } from 'react';
import {
  CheckCircle2,
  FolderOpen,
  Loader2,
  RefreshCw,
  Search,
  XCircle,
} from 'lucide-react';
import {
  getOrganizerCatalogTitle,
  searchOrganizerCatalog,
} from '../../lib/desktop/api';
import { toDisplayError } from '../../lib/desktop/tauri';
import type {
  OrganizerCatalogSearchItem,
  OrganizerCatalogSearchResult,
  OrganizerIdentifiedTitle,
  OrganizerIdentifyCandidate,
  PathStatus,
} from '../../lib/desktop/types';
import type { MediaItem } from '../../types/media';
import { CatalogPoster } from './CatalogPoster';
import {
  MATCH_METHOD_LABELS,
  PATH_STATE_HINTS,
  PATH_STATE_LABELS,
  PATH_STATE_TONES,
  STATUS_LABELS,
  STATUS_TONES,
  fileStateFromStatus,
  humanBytes,
  normalizeTitle,
  titleIsInLibrary,
  type Decision,
  type Entry,
} from './model';

interface CatalogDetailPanelProps {
  entry: Entry | null;
  library: MediaItem[];
  catalogAvailable: boolean;
  busy: boolean;
  onDecision: (entryPath: string, decision: Decision | null) => void;
  onRetry: (entry: Entry) => void;
  onReveal: (path: string) => void;
  pathStatus: PathStatus | null;
}

function candidateToTitle(candidate: OrganizerIdentifyCandidate): OrganizerIdentifiedTitle {
  return {
    id: candidate.titleId,
    kind: candidate.kind,
    titleFa: candidate.titleFa,
    titleEn: candidate.titleEn,
    aka: [],
    year: candidate.year,
    imdbId: null,
    tmdbId: null,
    genres: [],
    countries: [],
    imdbRating: null,
    synopsisShort: '',
    posterPath: null,
    hasDub: false,
    hasHardsub: false,
    hasSub: false,
    latestSeason: null,
    latestEpisode: null,
    seasons: [],
    directors: [],
    cast: [],
    synopsisFull: '',
    bannerPath: null,
    versions: [],
    qualities: [],
  };
}

function methodLabel(method: string): string {
  if (!method) return '—';
  return MATCH_METHOD_LABELS[method] ?? method;
}

export function CatalogDetailPanel({
  entry,
  library,
  catalogAvailable,
  busy,
  onDecision,
  onRetry,
  onReveal,
  pathStatus,
}: CatalogDetailPanelProps) {
  const [tab, setTab] = useState<'info' | 'search'>('info');
  const [detailId, setDetailId] = useState<string | null>(null);
  const [detail, setDetail] = useState<OrganizerIdentifiedTitle | null>(null);
  const [detailLoading, setDetailLoading] = useState(false);
  const [detailSource, setDetailSource] = useState<'entry' | 'candidate' | 'search'>('entry');

  const [searchQuery, setSearchQuery] = useState('');
  const [searchKind, setSearchKind] = useState<'all' | 'movie' | 'series'>('all');
  const [searchYear, setSearchYear] = useState('');
  const [searchPage, setSearchPage] = useState(1);
  const [searchResult, setSearchResult] = useState<OrganizerCatalogSearchResult | null>(null);
  const [searching, setSearching] = useState(false);
  const [searchError, setSearchError] = useState<string | null>(null);
  const [seasonInput, setSeasonInput] = useState('');
  const [episodeInput, setEpisodeInput] = useState('');

  const entryPath = entry?.file.path ?? '';

  // Reset the panel when the selected file changes.
  useEffect(() => {
    if (!entry) {
      setDetailId(null);
      setDetail(null);
      return;
    }
    setTab('info');
    setDetailSource('entry');
    const initial = entry.chosen;
    setDetailId(initial?.id ?? null);
    setDetail(initial ? normalizeTitle(initial) : null);
    setSeasonInput(
      entry.result?.parsedSeason != null
        ? String(entry.result.parsedSeason)
        : entry.decision?.season != null
          ? String(entry.decision.season)
          : ''
    );
    setEpisodeInput(
      entry.result?.parsedEpisode != null
        ? String(entry.result.parsedEpisode)
        : entry.decision?.episode != null
          ? String(entry.decision.episode)
          : ''
    );
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [entryPath]);

  // Load full details from the real catalog database whenever the id changes.
  useEffect(() => {
    if (!detailId) {
      setDetail((current) => (detailSource === 'entry' && entry?.chosen ? current : null));
      return;
    }
    let alive = true;
    setDetailLoading(true);
    void getOrganizerCatalogTitle(detailId)
      .then((fresh) => {
        if (!alive || !fresh) return;
        setDetail(normalizeTitle(fresh));
      })
      .catch(() => undefined)
      .finally(() => {
        if (alive) setDetailLoading(false);
      });
    return () => {
      alive = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [detailId]);

  // Live catalog search with debounce + real pagination.
  useEffect(() => {
    if (tab !== 'search' || !catalogAvailable) return;
    let alive = true;
    const timer = window.setTimeout(() => {
      setSearching(true);
      setSearchError(null);
      const yearNumber = /^\d{4}$/.test(searchYear.trim()) ? Number(searchYear.trim()) : null;
      void searchOrganizerCatalog({
        query: searchQuery,
        kind: searchKind === 'all' ? null : searchKind,
        year: yearNumber,
        page: searchPage,
        pageSize: 12,
      })
        .then((result) => {
          if (alive) setSearchResult(result);
        })
        .catch((error: unknown) => {
          if (alive) setSearchError(toDisplayError(error, 'جستجوی کاتالوگ ناموفق بود.'));
        })
        .finally(() => {
          if (alive) setSearching(false);
        });
    }, 280);
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, [tab, searchQuery, searchKind, searchYear, searchPage, catalogAvailable]);

  const confirmWithDetail = () => {
    if (!entry || !detail) return;
    const seasonNumber = /^\d{1,2}$/.test(seasonInput.trim()) ? Number(seasonInput.trim()) : null;
    const episodeNumber = /^\d{1,3}$/.test(episodeInput.trim()) ? Number(episodeInput.trim()) : null;
    onDecision(entry.file.path, {
      action: 'confirm',
      title: normalizeTitle(detail),
      at: Date.now(),
      manual: true,
      season: seasonNumber,
      episode: episodeNumber,
      mediaRole: episodeNumber !== null ? 'episode' : 'movie',
    });
  };

  const pickCandidate = async (candidate: OrganizerIdentifyCandidate) => {
    if (!entry) return;
    setDetailSource('candidate');
    setDetailId(candidate.titleId);
    try {
      const fresh = await getOrganizerCatalogTitle(candidate.titleId);
      if (fresh) setDetail(normalizeTitle(fresh));
    } catch {
      setDetail(normalizeTitle(candidateToTitle(candidate)));
    }
  };

  const pickSearchItem = async (item: OrganizerCatalogSearchItem) => {
    setDetailSource('search');
    setTab('info');
    setDetailId(item.id);
    try {
      const fresh = await getOrganizerCatalogTitle(item.id);
      if (fresh) {
        setDetail(normalizeTitle(fresh));
        return;
      }
    } catch {
      // fall through to search snapshot
    }
    setDetail({
      ...candidateToTitle({
        titleId: item.id,
        kind: item.kind,
        titleFa: item.titleFa,
        titleEn: item.titleEn,
        year: item.year,
        score: 0,
        matchedBy: 'manual',
        yearDelta: null,
      }),
      aka: item.aka,
      genres: item.genres,
      countries: item.countries,
      imdbId: item.imdbId,
      tmdbId: item.tmdbId,
      imdbRating: item.imdbRating,
      synopsisShort: item.synopsisShort,
      posterPath: item.posterPath,
      hasDub: item.hasDub,
      hasHardsub: item.hasHardsub,
      hasSub: item.hasSub,
    });
  };

  if (!entry) {
    return (
      <div className="exo-surface p-5 text-center text-[12px]" style={{ color: 'var(--text-secondary)' }}>
        یک ردیف را انتخاب کنید تا اطلاعات کامل کاتالوگ، دلایل تطبیق و جستجوی دستی اینجا نمایش داده شود.
      </div>
    );
  }

  const candidates = entry.result?.candidates ?? [];
  const confidence = Math.round((entry.confidence || 0) * 100);
  const fileState = fileStateFromStatus(pathStatus);
  const fileMessage = pathStatus?.message || PATH_STATE_HINTS[fileState];
  const inLibrary = titleIsInLibrary(detail ?? entry.chosen, library);
  const manualLocked = entry.decision?.action === 'confirm' && Boolean(entry.decision.manual);

  return (
    <div className="exo-surface overflow-hidden">
      <div className="flex items-center justify-between gap-2 border-b px-3 py-2" style={{ borderColor: 'var(--border)' }}>
        <div className="flex gap-1">
          <button
            type="button"
            className="exo-btn"
            style={tab === 'info' ? { background: 'var(--accent-soft)', color: 'var(--text)' } : undefined}
            onClick={() => setTab('info')}
          >
            اطلاعات و تطبیق
          </button>
          <button
            type="button"
            className="exo-btn"
            style={tab === 'search' ? { background: 'var(--accent-soft)', color: 'var(--text)' } : undefined}
            onClick={() => setTab('search')}
          >
            <Search className="h-3.5 w-3.5" />
            جستجوی دستی کاتالوگ
          </button>
        </div>
        <span className={`exo-badge shrink-0 ${STATUS_TONES[entry.status]}`}>
          {STATUS_LABELS[entry.status]}
        </span>
      </div>

      {tab === 'search' ? (
        <div className="space-y-3 p-3">
          <div className="flex flex-wrap items-center gap-1.5">
            <div className="exo-input flex h-8 min-w-[180px] flex-1 items-center gap-2 px-2.5">
              <Search className="h-3.5 w-3.5 shrink-0" style={{ color: 'var(--text-muted)' }} />
              <input
                value={searchQuery}
                onChange={(event) => {
                  setSearchQuery(event.target.value);
                  setSearchPage(1);
                }}
                placeholder="عنوان فارسی، انگلیسی، عنوان اصلی یا سال..."
                className="w-full bg-transparent text-[12px] outline-none"
                style={{ color: 'var(--text)' }}
              />
            </div>
            <select
              value={searchKind}
              onChange={(event) => {
                setSearchKind(event.target.value as 'all' | 'movie' | 'series');
                setSearchPage(1);
              }}
              className="exo-input h-8 px-2 text-[12px]"
            >
              <option value="all">همه</option>
              <option value="movie">فیلم</option>
              <option value="series">سریال</option>
            </select>
            <input
              value={searchYear}
              onChange={(event) => {
                setSearchYear(event.target.value.replace(/[^0-9]/g, '').slice(0, 4));
                setSearchPage(1);
              }}
              placeholder="سال"
              className="exo-input font-mono-num h-8 w-[74px] px-2 text-[12px]"
            />
          </div>

          {!catalogAvailable ? (
            <p className="text-[11.5px]" style={{ color: 'var(--warning)' }}>
              پایگاه‌داده کاتالوگ در دسترس نیست.
            </p>
          ) : null}
          {searchError ? (
            <p className="text-[11.5px]" style={{ color: 'var(--danger)' }}>{searchError}</p>
          ) : null}
          {searching ? (
            <p className="flex items-center gap-1.5 text-[11.5px]" style={{ color: 'var(--text-muted)' }}>
              <Loader2 className="h-3.5 w-3.5 animate-spin" />
              در حال جستجو در کاتالوگ آفلاین...
            </p>
          ) : null}

          {searchResult ? (
            <div className="flex flex-wrap items-center justify-between gap-2 text-[11px]" style={{ color: 'var(--text-muted)' }}>
              <span>{searchResult.message}</span>
              <span className="font-mono-num">
                {searchResult.tookMs} میلی‌ثانیه · صفحه {searchResult.page}
              </span>
            </div>
          ) : null}

          <div className="max-h-[46vh] space-y-1.5 overflow-y-auto pr-0.5 exo-scroll">
            {(searchResult?.items ?? []).map((item) => (
              <button
                key={item.id}
                type="button"
                onClick={() => void pickSearchItem(item)}
                className="flex w-full items-start gap-2.5 rounded-md p-2 text-right transition-colors hover:bg-white/[0.05]"
                style={{ background: 'var(--elevated)' }}
              >
                <CatalogPoster
                  path={item.posterPath}
                  title={item.titleFa || item.titleEn}
                  kind={item.kind}
                  className="h-[72px] w-[48px] shrink-0 rounded object-cover"
                />
                <span className="min-w-0 flex-1">
                  <span className="flex flex-wrap items-center gap-1.5">
                    <span className="text-[12.5px] font-medium">{item.titleFa || item.titleEn}</span>
                    {item.year ? <span className="font-mono-num text-[11px]" style={{ color: 'var(--text-secondary)' }}>{item.year}</span> : null}
                    <span className="exo-badge">{item.kind === 'series' ? 'سریال' : 'فیلم'}</span>
                    {item.imdbRating ? <span className="font-mono-num text-[11px]" style={{ color: 'var(--warning)' }}>★ {item.imdbRating}</span> : null}
                  </span>
                  {item.titleEn && item.titleEn !== item.titleFa ? (
                    <span className="mt-0.5 block truncate font-latin text-[11px]" dir="ltr" style={{ color: 'var(--text-secondary)' }}>
                      {item.titleEn}
                    </span>
                  ) : null}
                  <span className="mt-0.5 block truncate text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
                    {[...item.genres.slice(0, 3)].join('، ')}
                    {item.countries.length ? ` · ${item.countries.slice(0, 2).join('، ')}` : ''}
                    {item.imdbId ? ` · ${item.imdbId}` : item.tmdbId ? ` · TMDB ${item.tmdbId}` : ''}
                  </span>
                  {item.synopsisShort ? (
                    <span className="mt-1 line-clamp-2 block text-[10.5px] leading-relaxed" style={{ color: 'var(--text-secondary)' }}>
                      {item.synopsisShort}
                    </span>
                  ) : null}
                </span>
              </button>
            ))}
          </div>

          {searchResult && searchResult.total > searchResult.pageSize ? (
            <div className="flex items-center justify-between gap-2 text-[11.5px]">
              <button
                type="button"
                className="exo-btn"
                disabled={searchPage <= 1}
                onClick={() => setSearchPage((value) => Math.max(1, value - 1))}
              >
                صفحه قبل
              </button>
              <span className="font-mono-num" style={{ color: 'var(--text-muted)' }}>
                {searchPage} از {Math.max(1, Math.ceil(searchResult.total / searchResult.pageSize))}
              </span>
              <button
                type="button"
                className="exo-btn"
                disabled={searchPage >= Math.ceil(searchResult.total / searchResult.pageSize)}
                onClick={() => setSearchPage((value) => value + 1)}
              >
                صفحه بعد
              </button>
            </div>
          ) : null}
        </div>
      ) : (
        <div className="space-y-3 p-3">
          <div className="rounded-md p-2.5" style={{ background: 'var(--elevated)' }}>
            <div className="flex flex-wrap items-center justify-between gap-2">
              <p className="min-w-0 truncate text-[12px] font-medium" dir="ltr">{entry.file.fileName}</p>
              <span className={`exo-badge shrink-0 ${PATH_STATE_TONES[fileState]}`}>
                {PATH_STATE_LABELS[fileState]}
              </span>
            </div>
            <p className="mt-0.5 truncate text-[10.5px]" dir="ltr" style={{ color: 'var(--text-muted)' }}>
              {entry.file.path}
            </p>
            {fileState !== 'available' ? (
              <p className="mt-1 text-[10.5px]" style={{ color: 'var(--warning)' }}>
                {fileMessage}
              </p>
            ) : null}
            <div className="mt-1.5 flex flex-wrap items-center gap-x-3 gap-y-1 text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
              <span className="font-mono-num">{humanBytes(entry.file.sizeBytes)}</span>
              {entry.result?.parsedTitle ? <span dir="ltr">عنوان استخراج‌شده: {entry.result.parsedTitle}</span> : null}
              {entry.result?.parsedYear ? <span className="font-mono-num">{entry.result.parsedYear}</span> : null}
              {entry.result?.parsedSeason ? (
                <span className="font-mono-num">S{String(entry.result.parsedSeason).padStart(2, '0')}{entry.result.parsedEpisode ? `E${String(entry.result.parsedEpisode).padStart(2, '0')}` : ''}</span>
              ) : null}
              {entry.result?.episodeKnown === false ? (
                <span style={{ color: 'var(--warning)' }}>این قسمت در کاتالوگ موجود نیست</span>
              ) : null}
              {entry.result?.seasonSource ? (
                <span>منبع فصل: {entry.result.seasonSource.startsWith('parent_folder') ? 'پوشه فصل' : entry.result.seasonSource === 'manual' ? 'دستی' : 'نام فایل'}</span>
              ) : null}
              {entry.result?.episodeSource ? (
                <span>منبع قسمت: {entry.result.episodeSource === 'filename_number' ? 'شماره فایل' : entry.result.episodeSource === 'manual' ? 'دستی' : 'نام فایل'}</span>
              ) : null}
              {entry.result?.mediaRole === 'extra' ? (
                <span className="exo-badge exo-badge-warning">محتوای اضافی</span>
              ) : null}
            </div>
            {entry.result?.explanation ? (
              <p className="mt-1.5 text-[10.5px] leading-relaxed" style={{ color: 'var(--text-secondary)' }}>
                {entry.result.explanation}
              </p>
            ) : null}
            {entry.result?.release && (entry.result.release.audio || entry.result.release.subtitle || entry.result.release.edition || entry.result.release.releaseGroup) ? (
              <p className="mt-1 font-mono-num text-[10.5px]" dir="ltr" style={{ color: 'var(--text-muted)' }}>
                {[
                  entry.result.release.quality ? `${entry.result.release.quality}p` : null,
                  entry.result.release.source,
                  entry.result.release.audio,
                  entry.result.release.subtitle,
                  entry.result.release.language,
                  entry.result.release.edition,
                  entry.result.release.releaseGroup,
                  entry.result.release.container,
                ].filter(Boolean).join(' · ')}
              </p>
            ) : null}
            {entry.result?.sidecar && ((entry.result.sidecar.sources?.length ?? 0) > 0 || (entry.result.sidecar.foundFiles?.length ?? 0) > 0) ? (
              <p className="mt-1 text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
                فایل‌های جانبی: {(entry.result.sidecar.foundFiles ?? []).join(', ') || '—'}
                {(entry.result.sidecar.sources?.length ?? 0) > 0 ? ` · منبع: ${(entry.result.sidecar.sources ?? []).join(', ')}` : ''}
              </p>
            ) : null}
            {entry.result?.conflicts?.map((conflict) => (
              <p key={conflict} className="mt-1 text-[10.5px]" style={{ color: 'var(--danger)' }}>
                تضاد: {conflict}
              </p>
            ))}
            {entry.result?.warnings?.map((warning) => (
              <p key={warning} className="mt-1 text-[10.5px]" style={{ color: 'var(--warning)' }}>
                هشدار: {warning}
              </p>
            ))}
            {entry.result ? (
              <div className="mt-1.5 flex flex-wrap items-center gap-x-3 gap-y-1 text-[10.5px]">
                <span className="font-mono-num" style={{ color: 'var(--text-secondary)' }}>
                  اطمینان تطبیق: {confidence}٪
                </span>
                {entry.result.matchedBy ? (
                  <span style={{ color: 'var(--text-secondary)' }}>
                    روش: {methodLabel(entry.result.matchedBy)}
                  </span>
                ) : null}
                {entry.result.reason ? (
                  <span style={{ color: 'var(--text-muted)' }}>
                    دلیل: {entry.result.reason}
                  </span>
                ) : null}
              </div>
            ) : null}
            {entry.error ? <p className="mt-1 text-[11px]" style={{ color: 'var(--danger)' }}>{entry.error}</p> : null}
            {entry.decision ? (
              <p className="mt-1 text-[10.5px]" style={{ color: 'var(--text-secondary)' }}>
                تصمیم ذخیره‌شده شما: {entry.decision.action === 'confirm' ? (entry.decision.manual ? 'تأیید دستی (Manual Override)' : 'تأیید') : entry.decision.action === 'reject' ? 'رد عنوان پیشنهادی' : 'نادیده گرفتن'}
              </p>
            ) : null}
          </div>

          {detailLoading ? (
            <p className="flex items-center gap-1.5 text-[11.5px]" style={{ color: 'var(--text-muted)' }}>
              <Loader2 className="h-3.5 w-3.5 animate-spin" />
              خواندن اطلاعات کامل از کاتالوگ...
            </p>
          ) : null}

          {detail ? (
            <div className="space-y-2.5">
              <div className="flex items-start gap-3">
                <CatalogPoster
                  path={detail.posterPath}
                  title={detail.titleFa || detail.titleEn}
                  kind={detail.kind}
                  className="h-[150px] w-[100px] shrink-0 rounded-md object-cover"
                />
                <div className="min-w-0 flex-1">
                  <p className="text-[14px] font-semibold">{detail.titleFa || detail.titleEn}</p>
                  {detail.titleEn && detail.titleEn !== detail.titleFa ? (
                    <p className="font-latin mt-0.5 text-[11.5px]" dir="ltr" style={{ color: 'var(--text-secondary)' }}>
                      {detail.titleEn}
                    </p>
                  ) : null}
                  {detail.aka.length > 0 ? (
                    <p className="font-latin mt-0.5 text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
                      aka: {detail.aka.join(', ')}
                    </p>
                  ) : null}
                  <div className="mt-1.5 flex flex-wrap items-center gap-1.5 text-[11px]">
                    <span className="exo-badge">{detail.kind === 'series' ? 'سریال' : 'فیلم'}</span>
                    {detail.year ? <span className="font-mono-num exo-badge">{detail.year}</span> : null}
                    {detail.imdbRating ? <span className="font-mono-num exo-badge exo-badge-warning">★ {detail.imdbRating}</span> : null}
                    {detail.hasDub ? <span className="exo-badge exo-badge-accent">دوبله</span> : null}
                    {detail.hasHardsub ? <span className="exo-badge">زیرنویس چسبیده</span> : null}
                    {inLibrary ? (
                      <span className="exo-badge exo-badge-success">در کتابخانه</span>
                    ) : (
                      <span className="exo-badge">در کتابخانه نیست</span>
                    )}
                  </div>
                  <div className="mt-1.5 flex flex-wrap gap-1">
                    {detail.genres.map((genre) => (
                      <span key={genre} className="rounded px-1.5 py-0.5 text-[10.5px]" style={{ background: 'var(--elevated)', color: 'var(--text-secondary)' }}>
                        {genre}
                      </span>
                    ))}
                  </div>
                  <p className="mt-1.5 text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
                    کشور: {detail.countries.join('، ') || '—'}
                    {detail.directors.length ? ` · کارگردان: ${detail.directors.join('، ')}` : ''}
                  </p>
                  {detail.imdbId || detail.tmdbId ? (
                    <p className="font-mono-num mt-0.5 text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
                      شناسه خارجی: {[detail.imdbId, detail.tmdbId ? `TMDb ${detail.tmdbId}` : null].filter(Boolean).join(' · ')}
                    </p>
                  ) : null}
                  <p className="font-mono-num mt-0.5 text-[10px]" dir="ltr" style={{ color: 'var(--text-muted)' }}>
                    {detail.id}
                  </p>
                </div>
              </div>

              {detail.cast.length > 0 ? (
                <p className="text-[11px] leading-relaxed" style={{ color: 'var(--text-secondary)' }}>
                  بازیگران: {detail.cast.join('، ')}
                </p>
              ) : null}
              {detail.synopsisFull || detail.synopsisShort ? (
                <p className="text-[11.5px] leading-relaxed" style={{ color: 'var(--text-secondary)' }}>
                  {detail.synopsisFull || detail.synopsisShort}
                </p>
              ) : null}
              {detail.qualities.length > 0 ? (
                <p className="text-[11px]" style={{ color: 'var(--text-muted)' }}>
                  کیفیت‌های موجود در کاتالوگ: {detail.qualities.map((q) => `${q}p`).join('، ')}
                </p>
              ) : null}
              {detail.versions.length > 0 ? (
                <div>
                  <p className="exo-section-label mb-1">نسخه‌های ثبت‌شده در کاتالوگ</p>
                  <ul className="space-y-1">
                    {detail.versions.map((version, index) => (
                      <li key={`${version.audio}-${version.season ?? 0}-${index}`} className="flex flex-wrap gap-x-3 rounded px-2 py-1 text-[10.5px]" style={{ background: 'var(--elevated)', color: 'var(--text-secondary)' }}>
                        <span>{version.audio === 'dubbed_dual' ? 'دوبله/دوزبانه' : 'زیرنویس چسبیده'}{version.labelFa ? ` — ${version.labelFa}` : ''}</span>
                        {version.season ? <span className="font-mono-num">فصل {version.season}</span> : null}
                        {version.episodesCount ? <span className="font-mono-num">{version.episodesCount} قسمت</span> : null}
                        {version.quality ? <span>{version.quality}</span> : null}
                        {version.avgSize ? <span>{version.avgSize}</span> : null}
                      </li>
                    ))}
                  </ul>
                </div>
              ) : null}
              {detail.seasons.length > 0 ? (
                <div>
                  <p className="exo-section-label mb-1">فصل‌ها و قسمت‌ها در کاتالوگ</p>
                  <div className="flex flex-wrap gap-1.5">
                    {detail.seasons.map((season) => (
                      <span key={season.season} className="font-mono-num rounded px-2 py-0.5 text-[10.5px]" style={{ background: 'var(--elevated)', color: 'var(--text-secondary)' }}>
                        فصل {season.season}: {season.episodes.length} قسمت
                      </span>
                    ))}
                  </div>
                </div>
              ) : null}

              <div className="grid grid-cols-2 gap-2">
                <label className="text-[10.5px]" style={{ color: 'var(--text-secondary)' }}>
                  فصل (اختیاری)
                  <input
                    value={seasonInput}
                    onChange={(event) => setSeasonInput(event.target.value.replace(/[^0-9]/g, ''))}
                    inputMode="numeric"
                    className="exo-input mt-1 h-8 w-full px-2 text-[12px]"
                    placeholder="مثلاً 2"
                  />
                </label>
                <label className="text-[10.5px]" style={{ color: 'var(--text-secondary)' }}>
                  قسمت (اختیاری)
                  <input
                    value={episodeInput}
                    onChange={(event) => setEpisodeInput(event.target.value.replace(/[^0-9]/g, ''))}
                    inputMode="numeric"
                    className="exo-input mt-1 h-8 w-full px-2 text-[12px]"
                    placeholder="مثلاً 5"
                  />
                </label>
              </div>
              <p className="text-[10px]" style={{ color: 'var(--text-muted)' }}>
                این مقادیر با تصمیم دستی شما ذخیره می‌شوند و در پیش‌نمایش مقصد استفاده خواهند شد.
              </p>
              <div className="flex flex-wrap items-center gap-1.5">
                <button
                  type="button"
                  className="exo-btn exo-btn-primary"
                  disabled={busy || detailLoading}
                  onClick={confirmWithDetail}
                >
                  <CheckCircle2 className="h-3.5 w-3.5" />
                  {detailSource === 'entry' && entry.status === 'identified'
                    ? 'تأیید و قفل به‌عنوان تصمیم دستی'
                    : 'انتخاب این عنوان برای این فایل'}
                </button>
                {manualLocked ? (
                  <button
                    type="button"
                    className="exo-btn"
                    onClick={() => onDecision(entry.file.path, null)}
                  >
                    <XCircle className="h-3.5 w-3.5" />
                    حذف تصمیم دستی
                  </button>
                ) : null}
              </div>
              {manualLocked ? (
                <p className="text-[10.5px]" style={{ color: 'var(--text-success, var(--accent))' }}>
                  این تصمیم دستی ذخیره شده است و اسکن بعدی آن را بازنویسی نمی‌کند.
                </p>
              ) : null}
            </div>
          ) : (
            <p className="text-[11.5px]" style={{ color: 'var(--text-muted)' }}>
              هنوز عنوانی از کاتالوگ برای این فایل انتخاب نشده است. از کاندیداها یا جستجوی دستی استفاده کنید.
            </p>
          )}

          {candidates.length > 0 ? (
            <div>
              <p className="exo-section-label mb-1">کاندیداهای خودکار ({candidates.length})</p>
              <div className="space-y-1.5">
                {candidates.map((candidate) => (
                  <div
                    key={candidate.titleId}
                    className="flex flex-wrap items-center justify-between gap-2 rounded-md px-2.5 py-2"
                    style={{ background: 'var(--elevated)' }}
                  >
                    <div className="min-w-0">
                      <p className="truncate text-[12px] font-medium">
                        {candidate.titleFa || candidate.titleEn}
                        {candidate.titleEn && candidate.titleFa ? (
                          <span className="font-latin" style={{ color: 'var(--text-secondary)' }}> — {candidate.titleEn}</span>
                        ) : null}
                      </p>
                      <p className="mt-0.5 flex flex-wrap gap-x-3 text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
                        <span>{candidate.kind === 'series' ? 'سریال' : 'فیلم'}</span>
                        {candidate.year ? <span className="font-mono-num">{candidate.year}</span> : null}
                        <span className="font-mono-num">امتیاز: {candidate.score.toFixed(2)}</span>
                        <span>روش: {methodLabel(candidate.matchedBy)}</span>
                      </p>
                    </div>
                    <div className="flex items-center gap-1">
                      <button
                        type="button"
                        className="exo-btn"
                        onClick={() => void pickCandidate(candidate)}
                      >
                        جزئیات
                      </button>
                      <button
                        type="button"
                        className="exo-btn exo-btn-primary"
                        disabled={busy}
                        onClick={() => void pickCandidate(candidate)}
                      >
                        <CheckCircle2 className="h-3.5 w-3.5" />
                        انتخاب
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            </div>
          ) : null}

          <div className="flex flex-wrap items-center gap-1.5">
            <button
              type="button"
              className="exo-btn"
              disabled={busy}
              onClick={() => onDecision(entry.file.path, { action: 'reject', at: Date.now() })}
            >
              رد عنوان پیشنهادی
            </button>
            <button
              type="button"
              className="exo-btn"
              onClick={() => onDecision(entry.file.path, { action: 'ignore', at: Date.now() })}
            >
              نادیده گرفتن فایل
            </button>
            <button
              type="button"
              className="exo-btn"
              disabled={busy}
              onClick={() => onRetry(entry)}
            >
              <RefreshCw className={`h-3.5 w-3.5 ${busy ? 'animate-spin' : ''}`} />
              تلاش دوباره
            </button>
            <button
              type="button"
              className="exo-btn"
              onClick={() => onReveal(entry.file.path)}
            >
              <FolderOpen className="h-3.5 w-3.5" />
              باز کردن پوشه
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
