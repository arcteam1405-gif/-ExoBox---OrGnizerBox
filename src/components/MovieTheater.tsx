import { useEffect, useMemo, useState, type ReactNode } from 'react';
import {
  AlertTriangle,
  ArrowRight,
  Clapperboard,
  ExternalLink,
  Film,
  FolderOpen,
  Loader2,
  Play,
  RotateCcw,
  Star,
} from 'lucide-react';
import type { MediaItem } from '../types/media';
import {
  resolvePlaybackSources,
  type PlaybackSources,
} from '../lib/desktop/playback';
import { ensureLocalTrailer } from '../lib/desktop/api';
import { isSeriesLike } from '../lib/desktop/mediaKind';
import { parseTrailerUrl } from '../utils/trailer';
import { artworkSource, PosterImage } from './PosterImage';

type PlaybackMode = 'movie' | 'trailer';

interface MovieTheaterProps {
  item: MediaItem;
  initialMode?: PlaybackMode;
  onBack: () => void;
}

function formatRuntime(minutes: number | null | undefined): string | null {
  if (!minutes || minutes <= 0) return null;
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  if (hours <= 0) return `${rest} دقیقه`;
  return rest > 0 ? `${hours} ساعت و ${rest} دقیقه` : `${hours} ساعت`;
}

function mediaTypeLabel(item: MediaItem): string {
  if (item.mediaType === 'series') return 'سریال';
  if (item.mediaType === 'animation') {
    return isSeriesLike(item) ? 'انیمیشن سریالی' : 'انیمیشن سینمایی';
  }
  return 'فیلم';
}

function EmptyState({
  icon,
  title,
  description,
  path,
  action,
}: {
  icon: ReactNode;
  title: string;
  description: string;
  path?: string | null;
  action?: ReactNode;
}) {
  return (
    <div className="flex max-w-md flex-col items-center justify-center gap-3 px-6 py-10 text-center">
      <div className="flex h-14 w-14 items-center justify-center rounded-2xl border border-white/[0.08] bg-[#191f2a] text-white/40">
        {icon}
      </div>
      <div>
        <h3 className="text-[14px] font-semibold text-white">{title}</h3>
        <p className="mt-1.5 text-[12.5px] leading-relaxed text-white/50">{description}</p>
      </div>
      {path ? (
        <p
          className="font-latin w-full break-all rounded-lg border border-white/[0.07] bg-[#191f2a] px-3 py-2 text-[11px] text-white/45"
          dir="ltr"
        >
          {path}
        </p>
      ) : null}
      {action}
    </div>
  );
}

export function MovieTheater({ item, initialMode = 'movie', onBack }: MovieTheaterProps) {
  const [mode, setMode] = useState<PlaybackMode>(initialMode);
  const [sources, setSources] = useState<PlaybackSources | null>(null);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [mediaError, setMediaError] = useState<string | null>(null);
  const [reloadKey, setReloadKey] = useState(0);
  const [preparingTrailer, setPreparingTrailer] = useState(false);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setLoadError(null);
    setMediaError(null);
    setSources(null);
    setMode(initialMode);

    resolvePlaybackSources(item)
      .then((next) => {
        if (cancelled) return;
        setSources(next);
        if (!next.movieUrl && (next.trailerUrl || next.remoteTrailerUrl)) {
          setMode('trailer');
        }
      })
      .catch((error: unknown) => {
        if (!cancelled) {
          setLoadError(error instanceof Error ? error.message : String(error));
        }
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });

    return () => {
      cancelled = true;
    };
  }, [item.id, initialMode]);

  useEffect(() => {
    const previousOverflow = document.body.style.overflow;
    document.body.style.overflow = 'hidden';
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') onBack();
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => {
      document.body.style.overflow = previousOverflow;
      window.removeEventListener('keydown', handleKeyDown);
    };
  }, [onBack]);

  useEffect(() => {
    setMediaError(null);
  }, [mode]);

  // وقتی تریلر محلی نیست ولی لینک یوتیوب/آپارات داریم، آن را بی‌صدا در
  // داده‌ی برنامه ذخیره می‌کنیم تا پخش دفعات بعد بدون اینترنت و آنی باشد.
  useEffect(() => {
    const remote = sources?.remoteTrailerUrl?.trim();
    if (!sources || sources.trailerUrl || !remote) return;
    if (!/youtube\.com|youtu\.be|aparat\.com/i.test(remote)) return;
    let cancelled = false;
    setPreparingTrailer(true);
    ensureLocalTrailer(item.id)
      .then((local) => {
        if (cancelled || !local) return;
        setSources((prev) =>
          prev ? { ...prev, trailerUrl: local.url, trailerPath: local.path } : prev
        );
      })
      .catch(() => {
        // در نبود yt-dlp یا شبکه، همان مسیر قبلی (امبد/لینک خارجی) استفاده می‌شود.
      })
      .finally(() => {
        if (!cancelled) setPreparingTrailer(false);
      });
    return () => {
      cancelled = true;
    };
  }, [item.id, sources]);

  const remoteTrailer = useMemo(
    () => (sources?.remoteTrailerUrl ? parseTrailerUrl(sources.remoteTrailerUrl) : null),
    [sources?.remoteTrailerUrl]
  );

  const runtimeLabel = formatRuntime(item.runtime);
  const movieUrl = sources?.movieUrl ?? null;
  const localTrailerUrl = sources?.trailerUrl ?? null;
  const remoteDirectUrl =
    remoteTrailer?.kind === 'video' ? remoteTrailer.embedUrl : null;
  const activeUrl =
    mode === 'movie' ? movieUrl : localTrailerUrl ?? remoteDirectUrl;
  const hasMovie = Boolean(movieUrl);
  const hasTrailer = Boolean(localTrailerUrl || remoteTrailer);

  const retryPlayback = () => {
    setMediaError(null);
    setReloadKey((value) => value + 1);
  };

  const videoPlayer = activeUrl ? (
    <video
      key={`${mode}-${reloadKey}`}
      src={activeUrl}
      controls
      playsInline
      preload="metadata"
      poster={artworkSource(item.backdropUrl) || artworkSource(item.mediaFiles?.posterPath) || item.posterUrl || undefined}
      className="h-full w-full bg-black object-contain"
      onError={() =>
        setMediaError(
          'پخش این فایل در پنجره برنامه ممکن نشد. مسیر فایل را بررسی کنید یا فایل را با یک پخش‌کننده دیگر باز کنید.'
        )
      }
    >
      مرورگر شما از پخش ویدیو پشتیبانی نمی‌کند.
    </video>
  ) : null;

  const moviePane = movieUrl ? (
    mediaError ? (
      <EmptyState
        icon={<AlertTriangle className="h-6 w-6 text-amber-300/80" />}
        title="پخش فیلم انجام نشد"
        description={mediaError}
        path={sources?.moviePath}
        action={
          <button
            type="button"
            onClick={retryPlayback}
            className="inline-flex items-center gap-1.5 rounded-lg border border-white/[0.1] bg-white/[0.05] px-3 py-1.5 text-[12px] text-white/85 hover:bg-white/[0.09]"
          >
            <RotateCcw className="h-3.5 w-3.5" />
            تلاش دوباره
          </button>
        }
      />
    ) : (
      videoPlayer
    )
  ) : (
    <EmptyState
      icon={<Film className="h-6 w-6" />}
      title="فایل فیلم پیدا نشد"
      description={
        sources?.folderPath
          ? 'فایل ویدیویی در پوشه این اثر پیدا نشد. اگر فیلم هنوز منتقل نشده، از بخش «ناقص‌ها» آن را به هارد مقصد منتقل کنید.'
          : 'این اثر هنوز پوشه یا مسیر فایل روی دیسک ندارد. ابتدا آن را در بخش «ناقص‌ها» به هارد مقصد منتقل کنید.'
      }
      path={sources?.folderPath}
    />
  );

  const trailerPane = localTrailerUrl || remoteDirectUrl ? (
    mediaError ? (
      <EmptyState
        icon={<AlertTriangle className="h-6 w-6 text-amber-300/80" />}
        title="پخش تریلر انجام نشد"
        description={mediaError}
        path={sources?.trailerPath}
        action={
          <button
            type="button"
            onClick={retryPlayback}
            className="inline-flex items-center gap-1.5 rounded-lg border border-white/[0.1] bg-white/[0.05] px-3 py-1.5 text-[12px] text-white/85 hover:bg-white/[0.09]"
          >
            <RotateCcw className="h-3.5 w-3.5" />
            تلاش دوباره
          </button>
        }
      />
    ) : (
      videoPlayer
    )
  ) : remoteTrailer && remoteTrailer.kind !== 'external' ? (
    <iframe
      src={remoteTrailer.embedUrl}
      title={`تریلر ${item.title}`}
      allow="accelerometer; autoplay; clipboard-write; encrypted-media; gyroscope; picture-in-picture"
      allowFullScreen
      className="h-full w-full border-0"
    />
  ) : remoteTrailer?.kind === 'external' ? (
    <EmptyState
      icon={<ExternalLink className="h-6 w-6" />}
      title="تریلر درون‌برنامه‌ای پخش نمی‌شود"
      description="این لینک قابل جاسازی نیست. تریلر را در پنجره جدید باز کنید."
      action={
        <a
          href={remoteTrailer.originalUrl}
          target="_blank"
          rel="noreferrer"
          className="inline-flex items-center gap-1.5 rounded-lg bg-[#2997d5] px-3 py-1.5 text-[12px] font-medium text-white hover:bg-[#3aa8e4]"
        >
          <ExternalLink className="h-3.5 w-3.5" />
          باز کردن تریلر
        </a>
      }
    />
  ) : (
    <EmptyState
      icon={<Clapperboard className="h-6 w-6" />}
      title={sources?.trailerBlocked ? 'تریلر نیازمند بررسی است' : 'تریلر پیدا نشد'}
      description={
        sources?.trailerBlocked
          ? `${sources.trailerBlockReason ?? 'ارجاع تریلر معتبر نیست.'} — پخش قسمت اصلی به‌جای تریلر مسدود شد.`
          : 'تریلر موجود نیست؛ تریلر معتبر برای این اثر ثبت نشده است.'
      }
      path={sources?.folderPath}
    />
  );

  return (
    <div
      className="fixed inset-0 z-[60] flex flex-col bg-[#0b0c10]"
      role="dialog"
      aria-modal="true"
      aria-label={`نمایش تمام‌صفحه ${item.title}`}
    >
      <header className="flex shrink-0 flex-wrap items-center gap-3 border-b border-white/[0.08] bg-[#11151e]/95 px-4 py-3 backdrop-blur-md sm:px-5">
        <button
          type="button"
          onClick={onBack}
          autoFocus
          className="inline-flex shrink-0 items-center gap-1.5 rounded-lg border border-white/[0.1] bg-white/[0.05] px-2.5 py-1.5 text-[12px] font-medium text-white/85 transition-colors hover:bg-white/[0.09] hover:text-white focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[#2997d5]/50"
        >
          <ArrowRight className="h-3.5 w-3.5" />
          <span>بازگشت</span>
        </button>

        <div className="min-w-0 flex-1">
          <h1 className="truncate text-[15px] font-semibold text-white">{item.title}</h1>
          <div className="mt-0.5 flex flex-wrap items-center gap-x-2 gap-y-0.5 text-[11.5px] text-white/45">
            {item.originalTitle && item.originalTitle !== item.title ? (
              <span className="font-latin max-w-[240px] truncate" dir="ltr">
                {item.originalTitle}
              </span>
            ) : null}
            <span>{mediaTypeLabel(item)}</span>
            {item.year ? <span className="font-mono-num">{item.year}</span> : null}
            {runtimeLabel ? <span className="font-mono-num">{runtimeLabel}</span> : null}
            {item.rating > 0 ? (
              <span className="inline-flex items-center gap-1 font-mono-num text-amber-300/90">
                <Star className="h-3 w-3 fill-current" />
                {item.rating.toFixed(1)}
              </span>
            ) : null}
          </div>
        </div>

        {preparingTrailer ? (
          <span className="inline-flex shrink-0 items-center gap-1.5 rounded-lg border border-white/[0.08] bg-[#191f2a] px-2.5 py-1.5 text-[11px] text-white/60">
            <Loader2 className="h-3 w-3 animate-spin text-[#2997d5]" />
            آماده‌سازی تریلر محلی…
          </span>
        ) : null}

        <div
          role="tablist"
          aria-label="انتخاب منبع پخش"
          className="flex shrink-0 items-center gap-1 rounded-lg border border-white/[0.08] bg-[#191f2a] p-0.5"
        >
          <button
            type="button"
            role="tab"
            aria-selected={mode === 'movie'}
            onClick={() => setMode('movie')}
            className={`inline-flex items-center gap-1.5 rounded-md px-3 py-1.5 text-[12px] font-medium transition-colors ${
              mode === 'movie'
                ? 'bg-[#263144] text-white shadow-sm'
                : 'text-white/50 hover:text-white/85'
            }`}
          >
            <Film className="h-3.5 w-3.5" />
            <span>فیلم کامل</span>
            <span
              className={`h-1.5 w-1.5 rounded-full ${
                hasMovie ? 'bg-emerald-400/80' : 'bg-white/20'
              }`}
              aria-hidden="true"
            />
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={mode === 'trailer'}
            onClick={() => setMode('trailer')}
            className={`inline-flex items-center gap-1.5 rounded-md px-3 py-1.5 text-[12px] font-medium transition-colors ${
              mode === 'trailer'
                ? 'bg-[#263144] text-white shadow-sm'
                : 'text-white/50 hover:text-white/85'
            }`}
          >
            <Clapperboard className="h-3.5 w-3.5" />
            <span>تریلر</span>
            <span
              className={`h-1.5 w-1.5 rounded-full ${
                hasTrailer ? 'bg-emerald-400/80' : 'bg-white/20'
              }`}
              aria-hidden="true"
            />
          </button>
        </div>
      </header>

      <div className="flex min-h-0 flex-1 flex-col xl:flex-row">
        <section className="flex min-h-0 flex-1 flex-col bg-black">
          {sources && sources.warnings.length > 0 ? (
            <div className="flex shrink-0 items-start gap-1.5 border-b border-amber-400/15 bg-amber-400/[0.06] px-4 py-2 text-[11.5px] leading-relaxed text-amber-200/80">
              <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
              <span>{sources.warnings.join(' ')}</span>
            </div>
          ) : null}

          <div
            className="relative flex min-h-0 flex-1 items-center justify-center overflow-hidden"
            aria-busy={loading}
          >
            {loading ? (
              <div className="flex flex-col items-center gap-2 text-white/45">
                <Loader2 className="h-6 w-6 animate-spin text-[#2997d5]" />
                <p className="text-[12.5px]">در حال بررسی فایل‌های فیلم...</p>
              </div>
            ) : loadError ? (
              <EmptyState
                icon={<AlertTriangle className="h-6 w-6 text-amber-300/80" />}
                title="دسترسی به فایل‌ها ممکن نشد"
                description={loadError}
              />
            ) : mode === 'movie' ? (
              moviePane
            ) : (
              trailerPane
            )}
          </div>

          <footer className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-t border-white/[0.06] bg-[#11151e] px-4 py-2 text-[11px] text-white/35">
            <span className="inline-flex items-center gap-1.5">
              <ArrowRight className="h-3 w-3 rotate-180" />
              <span>Esc برای بازگشت</span>
            </span>
            {sources?.folderPath ? (
              <span className="font-latin max-w-[60%] truncate" dir="ltr">
                {sources.folderPath}
              </span>
            ) : null}
          </footer>
        </section>

        <aside className="hidden w-[300px] shrink-0 overflow-y-auto border-r border-white/[0.08] bg-[#0f1116] p-5 xl:block">
          <div className="mx-auto aspect-[3/4] w-[168px] overflow-hidden rounded-xl border border-white/[0.08] bg-[#191f2a]">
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

          {item.overview ? (
            <section className="mt-4">
              <h2 className="text-[12px] font-medium text-white/45">خلاصه داستان</h2>
              <p className="mt-1.5 text-[12.5px] leading-relaxed text-white/70">
                {item.overview}
              </p>
            </section>
          ) : null}

          <section className="mt-4 space-y-2 border-t border-white/[0.07] pt-4 text-[12px]">
            {item.director ? (
              <div className="flex items-start justify-between gap-3">
                <span className="shrink-0 text-white/40">کارگردان</span>
                <span className="text-left text-white/75">{item.director}</span>
              </div>
            ) : null}
            {item.genres.length > 0 ? (
              <div className="flex items-start justify-between gap-3">
                <span className="shrink-0 text-white/40">ژانر</span>
                <span className="text-left text-white/75">{item.genres.join(' · ')}</span>
              </div>
            ) : null}
            {item.countries && item.countries.length > 0 ? (
              <div className="flex items-start justify-between gap-3">
                <span className="shrink-0 text-white/40">کشور</span>
                <span className="text-left text-white/75">{item.countries.join(' · ')}</span>
              </div>
            ) : null}
            {sources?.movieFileName ? (
              <div className="flex items-start justify-between gap-3">
                <span className="shrink-0 text-white/40">فایل</span>
                <span className="font-latin break-all text-left text-white/60" dir="ltr">
                  {sources.movieFileName}
                </span>
              </div>
            ) : null}
          </section>

          {item.cast.length > 0 ? (
            <section className="mt-4 border-t border-white/[0.07] pt-4">
              <h2 className="text-[12px] font-medium text-white/45">بازیگران</h2>
              <ul className="mt-2 space-y-1.5">
                {item.cast.slice(0, 8).map((member) => (
                  <li
                    key={`${member.name}-${member.character ?? ''}`}
                    className="flex items-baseline justify-between gap-3 text-[12px]"
                  >
                    <span className="truncate text-white/75">{member.name}</span>
                    {member.character ? (
                      <span className="shrink-0 text-[11px] text-white/35">
                        {member.character}
                      </span>
                    ) : null}
                  </li>
                ))}
              </ul>
            </section>
          ) : null}

          <div className="mt-4 flex items-center justify-between border-t border-white/[0.07] pt-4 text-[11px] text-white/35">
            <span className="inline-flex items-center gap-1">
              <FolderOpen className="h-3.5 w-3.5" />
              <span>مسیر کتابخانه</span>
            </span>
            <Play className="h-3 w-3" />
          </div>
          {sources?.folderPath ? (
            <p
              className="font-latin mt-1.5 break-all rounded-lg border border-white/[0.06] bg-[#191f2a] px-2.5 py-2 text-[10.5px] text-white/40"
              dir="ltr"
            >
              {sources.folderPath}
            </p>
          ) : null}
        </aside>
      </div>
    </div>
  );
}
