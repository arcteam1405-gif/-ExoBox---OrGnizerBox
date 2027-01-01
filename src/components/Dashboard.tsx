import { useEffect, useMemo, useState } from 'react';
import {
  AlertCircle,
  Clapperboard,
  Clock3,
  FolderOpen,
  HardDrive,
  History,
  ListVideo,
  PlayCircle,
  Plus,
  RefreshCw,
  Shapes,
  Tv,
  UploadCloud,
} from 'lucide-react';
import type { ActorProfile, MediaItem, StorageDrive } from '../types/media';
import { getStorageOverview, listTransferJobs, type StorageOverview, type TransferJobView } from '../lib/desktop/api';
import { isDesktop } from '../lib/desktop/tauri';
import { isSeriesLike } from '../lib/desktop/mediaKind';
import { isItemIncomplete } from '../utils/completeness';
import type { NavTarget } from './layout/navigation';
import { PosterImage } from './PosterImage';

interface DashboardProps {
  library: MediaItem[];
  drives: StorageDrive[];
  actors: ActorProfile[];
  jobs: TransferJobView[];
  notice: string | null;
  onNavigate: (target: NavTarget) => void;
  onSelectMedia: (item: MediaItem) => void;
  onOpenHtmlImport: () => void;
  onRefreshJobs: () => void;
}

function formatBytes(value: number): string {
  if (!Number.isFinite(value) || value <= 0) return '0 B';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let size = value;
  let unit = 0;
  while (size >= 1024 && unit < units.length - 1) {
    size /= 1024;
    unit += 1;
  }
  return `${size.toFixed(unit === 0 ? 0 : 1)} ${units[unit]}`;
}

export function Dashboard({
  library,
  drives,
  actors,
  jobs,
  notice,
  onNavigate,
  onSelectMedia,
  onOpenHtmlImport,
  onRefreshJobs,
}: DashboardProps) {
  const [overview, setOverview] = useState<StorageOverview | null>(null);
  const [overviewError, setOverviewError] = useState(false);

  useEffect(() => {
    let cancelled = false;
    if (!isDesktop()) {
      setOverview(null);
      return;
    }
    void getStorageOverview()
      .then((next) => {
        if (!cancelled) {
          setOverview(next);
          setOverviewError(false);
        }
      })
      .catch(() => {
        if (!cancelled) setOverviewError(true);
      });
    return () => {
      cancelled = true;
    };
  }, [jobs.length]);

  const stats = useMemo(() => {
    const movies = library.filter((item) => item.mediaType === 'movie').length;
    const series = library.filter((item) => item.mediaType === 'series').length;
    const animationMovies = library.filter(
      (item) => item.mediaType === 'animation' && !isSeriesLike(item)
    ).length;
    const animationSeries = library.filter(
      (item) => item.mediaType === 'animation' && isSeriesLike(item)
    ).length;
    const files = library.reduce((total, item) => {
      const episodes = (item.seasons || []).reduce((sum, season) => sum + (season.episodeFiles?.length || season.episodeCount || 0), 0);
      return total + Math.max(episodes, item.mediaFiles?.primaryFileName ? 1 : 0);
    }, 0);
    const incomplete = library.filter((item) => isItemIncomplete(item));
    const recent = [...library].sort((a, b) => b.createdAt - a.createdAt).slice(0, 6);
    const activeJobs = jobs.filter((job) => ['running', 'queued', 'paused', 'finalizing'].includes(job.state));
    const offlineDrives = overview ? overview.drives.filter((drive) => !drive.online).length : 0;
    return { movies, series, animationMovies, animationSeries, files, incomplete, recent, activeJobs, offlineDrives };
  }, [library, jobs, overview]);

  const totalStorage = overview?.totalCapacityOnlineBytes ?? 0;
  const freeStorage = overview?.totalFreeOnlineBytes ?? 0;
  const onlineDrives = overview?.drives ?? [];

  const statCards = [
    {
      label: 'فیلم‌ها',
      value: stats.movies.toLocaleString('fa-IR'),
      hint: 'در کتابخانه',
      icon: Clapperboard,
      onClick: () => onNavigate({ type: 'library', section: 'movie' }),
    },
    {
      label: 'سریال‌ها',
      value: stats.series.toLocaleString('fa-IR'),
      hint: 'در کتابخانه',
      icon: Tv,
      onClick: () => onNavigate({ type: 'library', section: 'series' }),
    },
    {
      label: 'انیمیشن',
      value: (stats.animationMovies + stats.animationSeries).toLocaleString('fa-IR'),
      hint: `${stats.animationMovies.toLocaleString('fa-IR')} سینمایی · ${stats.animationSeries.toLocaleString('fa-IR')} سریالی`,
      icon: Shapes,
      onClick: () => onNavigate({ type: 'library', section: 'animation' }),
    },
    {
      label: 'کل فایل‌ها',
      value: stats.files.toLocaleString('fa-IR'),
      hint: 'فایل و قسمت ثبت‌شده',
      icon: FolderOpen,
      onClick: () => onNavigate({ type: 'library', section: 'all' }),
    },
    {
      label: 'موارد ناقص',
      value: stats.incomplete.length.toLocaleString('fa-IR'),
      hint: 'نیازمند بازبینی',
      icon: AlertCircle,
      onClick: () => onNavigate({ type: 'workspace', mode: 'incomplete' }),
      tone: stats.incomplete.length > 0 ? 'var(--warning)' : undefined,
    },
    {
      label: 'ظرفیت کل هاردها',
      value: totalStorage > 0 ? formatBytes(totalStorage) : '—',
      hint: isDesktop() ? (overviewError ? 'خواندن وضعیت ناموفق' : `${onlineDrives.length} هارد آنلاین`) : 'فقط دسکتاپ',
      icon: HardDrive,
      onClick: () => onNavigate({ type: 'workspace', mode: 'drives' }),
    },
    {
      label: 'فضای آزاد',
      value: freeStorage > 0 ? formatBytes(freeStorage) : '—',
      hint: totalStorage > 0 ? `${Math.round((freeStorage / totalStorage) * 100)}٪ از ظرفیت` : 'ظرفیت واقعی هاردها',
      icon: History,
      onClick: () => onNavigate({ type: 'workspace', mode: 'drives' }),
    },
  ];

  return (
    <div className="exo-scroll min-h-0 flex-1 overflow-y-auto" style={{ background: 'var(--bg)' }}>
      <div className="mx-auto max-w-[1500px] px-5 py-5 lg:px-7">
        <div className="mb-5 flex flex-wrap items-end justify-between gap-3">
          <div>
            <h1 className="text-[20px] font-semibold tracking-tight" style={{ color: 'var(--text)' }}>
              داشبورد
            </h1>
            <p className="mt-1 text-[12px]" style={{ color: 'var(--text-secondary)' }}>
              خلاصه‌ای از کتابخانه، هاردها و عملیات واقعی EXOBOX
            </p>
          </div>
          <div className="flex items-center gap-2">
            <button type="button" className="exo-btn" onClick={onOpenHtmlImport}>
              <UploadCloud className="h-3.5 w-3.5" />
              ورود پوشه HTML
            </button>
            <button type="button" className="exo-btn exo-btn-primary" onClick={() => onNavigate({ type: 'workspace', mode: 'add' })}>
              <Plus className="h-3.5 w-3.5" />
              افزودن عنوان
            </button>
          </div>
        </div>

        {notice ? (
          <button
            type="button"
            onClick={() => onNavigate({ type: 'workspace', mode: 'inbox' })}
            className="mb-4 flex w-full items-center justify-between gap-2 rounded-lg border px-3 py-2 text-[12px]"
            style={{ borderColor: 'rgba(226,180,87,0.28)', background: 'rgba(226,180,87,0.07)', color: '#ecc77c' }}
          >
            <span>{notice}</span>
            <span className="shrink-0 font-medium">بررسی</span>
          </button>
        ) : null}

        <div className="grid grid-cols-2 gap-3 md:grid-cols-3 xl:grid-cols-6">
          {statCards.map((card) => {
            const Icon = card.icon;
            return (
              <button
                key={card.label}
                type="button"
                onClick={card.onClick}
                className="group rounded-lg border p-3.5 text-right transition-colors hover:border-white/[0.16]"
                style={{ background: 'var(--surface)', borderColor: 'var(--border)' }}
              >
                <div className="flex items-start justify-between gap-2">
                  <span className="text-[11px]" style={{ color: 'var(--text-secondary)' }}>
                    {card.label}
                  </span>
                  <Icon className="h-4 w-4" style={{ color: card.tone || 'var(--text-muted)' }} />
                </div>
                <p className="font-mono-num mt-2 text-[22px] font-semibold leading-none" style={{ color: card.tone || 'var(--text)' }}>
                  {card.value}
                </p>
                <p className="mt-1.5 truncate text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
                  {card.hint}
                </p>
              </button>
            );
          })}
        </div>

        <div className="mt-4 grid grid-cols-1 gap-4 xl:grid-cols-3">
          <section className="rounded-lg border p-4 xl:col-span-2" style={{ background: 'var(--surface)', borderColor: 'var(--border)' }}>
            <div className="mb-3 flex items-center justify-between gap-2">
              <h2 className="text-[13px] font-semibold">افزوده‌های اخیر</h2>
              <button
                type="button"
                onClick={() => onNavigate({ type: 'library', section: 'all' })}
                className="text-[11px]"
                style={{ color: 'var(--accent)' }}
              >
                مشاهده همه
              </button>
            </div>
            {stats.recent.length === 0 ? (
              <p className="py-8 text-center text-[12px]" style={{ color: 'var(--text-muted)' }}>
                هنوز عنوانی در کتابخانه ثبت نشده است.
              </p>
            ) : (
              <div className="grid grid-cols-2 gap-3 sm:grid-cols-3 md:grid-cols-6">
                {stats.recent.map((item) => (
                  <button key={item.id} type="button" onClick={() => onSelectMedia(item)} className="group text-right">
                    <div className="aspect-[2/3] w-full overflow-hidden rounded-md border" style={{ borderColor: 'var(--border)', background: 'var(--elevated)' }}>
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
                    <p className="mt-1.5 truncate text-[11.5px] font-medium group-hover:text-white" style={{ color: 'var(--text)' }}>
                      {item.title}
                    </p>
                    <p className="font-mono-num text-[10px]" style={{ color: 'var(--text-muted)' }}>
                      {item.year || '—'}
                    </p>
                  </button>
                ))}
              </div>
            )}
          </section>

          <section className="rounded-lg border p-4" style={{ background: 'var(--surface)', borderColor: 'var(--border)' }}>
            <div className="mb-3 flex items-center justify-between gap-2">
              <h2 className="text-[13px] font-semibold">عملیات انتقال فعال</h2>
              <button
                type="button"
                onClick={() => onNavigate({ type: 'workspace', mode: 'queue' })}
                className="text-[11px]"
                style={{ color: 'var(--accent)' }}
              >
                صف انتقال
              </button>
            </div>
            {stats.activeJobs.length === 0 ? (
              <div className="flex flex-col items-center py-7 text-center">
                <ListVideo className="h-6 w-6" style={{ color: 'var(--text-muted)' }} />
                <p className="mt-2 text-[11.5px]" style={{ color: 'var(--text-muted)' }}>
                  عملیات انتقال فعالی وجود ندارد.
                </p>
              </div>
            ) : (
              <div className="space-y-2.5">
                {stats.activeJobs.slice(0, 4).map((job) => (
                  <button
                    key={job.id}
                    type="button"
                    onClick={() => onNavigate({ type: 'workspace', mode: 'queue' })}
                    className="block w-full rounded-md border p-2.5 text-right hover:border-white/[0.16]"
                    style={{ borderColor: 'var(--border)' }}
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="truncate text-[11.5px] font-medium">{job.title || job.currentFile || job.mediaId}</span>
                      <span className="font-mono-num text-[10.5px]" style={{ color: 'var(--accent)' }}>
                        {Math.round(job.percent)}%
                      </span>
                    </div>
                    <div className="mt-1.5 h-1 overflow-hidden rounded-full" style={{ background: 'rgba(255,255,255,0.07)' }}>
                      <div className="h-full rounded-full" style={{ width: `${Math.max(0, Math.min(100, job.percent))}%`, background: 'var(--accent)' }} />
                    </div>
                  </button>
                ))}
              </div>
            )}
            <button type="button" onClick={onRefreshJobs} className="exo-btn mt-3 w-full py-1.5 text-[11px]">
              <RefreshCw className="h-3 w-3" />
              به‌روزرسانی وضعیت
            </button>
          </section>
        </div>

        <div className="mt-4 grid grid-cols-1 gap-4 lg:grid-cols-2">
          <section className="rounded-lg border p-4" style={{ background: 'var(--surface)', borderColor: 'var(--border)' }}>
            <div className="mb-3 flex items-center justify-between gap-2">
              <h2 className="text-[13px] font-semibold">هاردهای متصل</h2>
              <button
                type="button"
                onClick={() => onNavigate({ type: 'workspace', mode: 'drives' })}
                className="text-[11px]"
                style={{ color: 'var(--accent)' }}
              >
                مدیریت هاردها
              </button>
            </div>
            {onlineDrives.length === 0 ? (
              <div className="flex flex-col items-center py-5 text-center">
                <HardDrive className="h-5 w-5" style={{ color: 'var(--text-muted)' }} />
                <p className="mt-2 text-[11.5px]" style={{ color: 'var(--text-muted)' }}>
                  {drives.length > 0
                    ? `${drives.length} هارد در تنظیمات ثبت شده؛ وضعیت آنلاین فقط در نسخه دسکتاپ خوانده می‌شود.`
                    : 'هاردی ثبت نشده است.'}
                </p>
              </div>
            ) : (
              <div className="space-y-2">
                {onlineDrives.slice(0, 5).map((drive) => (
                  <button
                    key={drive.driveId}
                    type="button"
                    onClick={() => onNavigate({ type: 'workspace', mode: 'drives' })}
                    className="flex w-full items-center justify-between gap-3 rounded-md border px-3 py-2.5 text-right hover:border-white/[0.16]"
                    style={{ borderColor: 'var(--border)' }}
                  >
                    <span className="flex min-w-0 items-center gap-2.5">
                      <HardDrive className="h-4 w-4 shrink-0" style={{ color: drive.online ? 'var(--accent)' : 'var(--text-muted)' }} />
                      <span className="min-w-0">
                        <span className="block truncate text-[11.5px] font-medium">{drive.name || drive.rootLabel}</span>
                        <span className="font-latin block truncate text-[10px]" style={{ color: 'var(--text-muted)' }}>
                          {drive.rootLabel}
                        </span>
                      </span>
                    </span>
                    <span className="shrink-0 text-left">
                      <span className="font-mono-num block text-[10.5px]" style={{ color: 'var(--text-secondary)' }}>
                        {formatBytes(drive.freeBytes)} آزاد
                      </span>
                      <span className="exo-badge mt-1" style={{ color: drive.online ? '#86d6a8' : 'var(--text-muted)' }}>
                        {drive.online ? 'متصل' : 'آفلاین'}
                      </span>
                    </span>
                  </button>
                ))}
              </div>
            )}
          </section>

          <section className="rounded-lg border p-4" style={{ background: 'var(--surface)', borderColor: 'var(--border)' }}>
            <div className="mb-3 flex items-center justify-between gap-2">
              <h2 className="text-[13px] font-semibold">موارد ناقص و بازبینی</h2>
              <button
                type="button"
                onClick={() => onNavigate({ type: 'workspace', mode: 'incomplete' })}
                className="text-[11px]"
                style={{ color: 'var(--accent)' }}
              >
                بازبینی
              </button>
            </div>
            {stats.incomplete.length === 0 ? (
              <div className="flex flex-col items-center py-7 text-center">
                <Clock3 className="h-5 w-5" style={{ color: 'var(--text-muted)' }} />
                <p className="mt-2 text-[11.5px]" style={{ color: 'var(--text-muted)' }}>
                  مورد ناقصی برای بازبینی وجود ندارد.
                </p>
              </div>
            ) : (
              <div className="space-y-2">
                {stats.incomplete.slice(0, 4).map((item) => (
                  <button
                    key={item.id}
                    type="button"
                    onClick={() => onSelectMedia(item)}
                    className="flex w-full items-center gap-3 rounded-md border px-3 py-2 text-right hover:border-white/[0.16]"
                    style={{ borderColor: 'var(--border)' }}
                  >
                    <PlayCircle className="h-4 w-4 shrink-0" style={{ color: 'var(--warning)' }} />
                    <span className="min-w-0 flex-1">
                      <span className="block truncate text-[11.5px] font-medium">{item.title}</span>
                      <span className="font-mono-num block text-[10px]" style={{ color: 'var(--text-muted)' }}>
                        {item.year || 'سال نامشخص'} · نیازمند تکمیل
                      </span>
                    </span>
                  </button>
                ))}
              </div>
            )}
          </section>
        </div>
      </div>
    </div>
  );
}
