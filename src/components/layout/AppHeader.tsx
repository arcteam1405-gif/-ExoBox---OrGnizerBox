import { useEffect, useRef, useState } from 'react';
import {
  Bell,
  Menu,
  ChevronLeft,
  HardDrive,
  ListVideo,
  MoreHorizontal,
  Plus,
  Puzzle,
  Search,
  Settings,
  UploadCloud,
  UserCircle2,
} from 'lucide-react';
import type { TransferJobView } from '../../lib/desktop/api';

interface AppHeaderProps {
  breadcrumb: Array<{ label: string; onClick?: () => void }>;
  jobs: TransferJobView[];
  incompleteCount: number;
  notice: string | null;
  onOpenSidebar: () => void;
  onOpenSearch: () => void;
  onOpenSettings: () => void;
  onAddTitle: () => void;
  onImportHtml: () => void;
  onOpenExtensions: () => void;
  onOpenQueue: () => void;
  onOpenIncomplete: () => void;
}

export function AppHeader({
  breadcrumb,
  jobs,
  incompleteCount,
  notice,
  onOpenSidebar,
  onOpenSearch,
  onOpenSettings,
  onAddTitle,
  onImportHtml,
  onOpenExtensions,
  onOpenQueue,
  onOpenIncomplete,
}: AppHeaderProps) {
  const [open, setOpen] = useState<'none' | 'notifications' | 'operations' | 'actions'>('none');
  const wrapRef = useRef<HTMLDivElement>(null);
  const activeJobs = jobs.filter((job) => ['running', 'finalizing', 'queued', 'paused'].includes(job.state));

  useEffect(() => {
    if (open === 'none') return;
    const onDown = (event: PointerEvent) => {
      if (wrapRef.current && event.target instanceof Node && wrapRef.current.contains(event.target)) return;
      setOpen('none');
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') setOpen('none');
    };
    window.addEventListener('pointerdown', onDown);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('pointerdown', onDown);
      window.removeEventListener('keydown', onKey);
    };
  }, [open]);

  return (
    <header
      className="flex h-14 shrink-0 items-center justify-between gap-3 border-b px-4"
      style={{ borderColor: 'var(--border)', background: 'var(--surface)' }}
    >
      <div className="flex min-w-0 items-center gap-2">
      <button
        type="button"
        onClick={onOpenSidebar}
        className="rounded-md p-2 transition-colors hover:bg-white/[0.06] md:hidden"
        style={{ color: 'var(--text-secondary)' }}
        aria-label="باز کردن منو"
      >
        <Menu className="h-4 w-4" />
      </button>
      <nav className="flex min-w-0 items-center gap-1.5" aria-label="مسیر صفحه">
        {breadcrumb.map((crumb, index) => (
          <span key={`${crumb.label}-${index}`} className="flex min-w-0 items-center gap-1.5">
            {index > 0 ? <ChevronLeft className="h-3.5 w-3.5 shrink-0" style={{ color: 'var(--text-muted)' }} /> : null}
            {crumb.onClick ? (
              <button
                type="button"
                onClick={crumb.onClick}
                className="truncate text-[12px] transition-colors hover:text-white"
                style={{ color: 'var(--text-secondary)' }}
              >
                {crumb.label}
              </button>
            ) : (
              <span className="truncate text-[12.5px] font-medium" style={{ color: 'var(--text)' }}>
                {crumb.label}
              </span>
            )}
          </span>
        ))}
      </nav>
      </div>

      <div ref={wrapRef} className="flex shrink-0 items-center gap-1.5">
        <button
          type="button"
          onClick={onOpenSearch}
          className="exo-input hidden h-9 w-[230px] items-center justify-between gap-2 px-3 md:flex xl:w-[320px]"
          style={{ color: 'var(--text-muted)' }}
        >
          <span className="flex items-center gap-2 text-[12px]">
            <Search className="h-3.5 w-3.5" />
            جست‌وجوی سراسری...
          </span>
          <kbd className="font-mono-num rounded border px-1.5 py-0.5 text-[10px]" style={{ borderColor: 'var(--border)' }}>
            Ctrl K
          </kbd>
        </button>
        <button
          type="button"
          onClick={onOpenSearch}
          className="rounded-md p-2 transition-colors hover:bg-white/[0.06] md:hidden"
          style={{ color: 'var(--text-secondary)' }}
          aria-label="جست‌وجوی سراسری"
        >
          <Search className="h-4 w-4" />
        </button>

        <div className="relative">
          <button
            type="button"
            onClick={() => setOpen(open === 'operations' ? 'none' : 'operations')}
            className="relative rounded-md p-2 transition-colors hover:bg-white/[0.06]"
            style={{ color: open === 'operations' ? 'var(--text)' : 'var(--text-secondary)' }}
            title="عملیات فعال"
            aria-label="عملیات فعال"
          >
            <UploadCloud className="h-4 w-4" />
            {activeJobs.length > 0 ? (
              <span
                className="absolute -left-0.5 -top-0.5 flex h-4 min-w-4 items-center justify-center rounded-full px-1 text-[9px] font-semibold text-white"
                style={{ background: 'var(--accent)' }}
              >
                {activeJobs.length}
              </span>
            ) : null}
          </button>
          {open === 'operations' ? (
            <div
              className="absolute left-0 top-11 z-50 w-80 overflow-hidden rounded-lg border"
              style={{ background: 'var(--elevated)', borderColor: 'var(--border-strong)', boxShadow: 'var(--shadow-popover)' }}
            >
              <div className="flex items-center justify-between border-b px-3 py-2.5" style={{ borderColor: 'var(--border)' }}>
                <span className="text-[12px] font-semibold">عملیات فعال</span>
                <span className="font-mono-num text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
                  {activeJobs.length}
                </span>
              </div>
              <div className="max-h-64 overflow-y-auto p-1.5">
                {activeJobs.length === 0 ? (
                  <p className="px-2 py-5 text-center text-[11.5px]" style={{ color: 'var(--text-muted)' }}>
                    عملیات انتقال فعالی وجود ندارد.
                  </p>
                ) : (
                  activeJobs.slice(0, 6).map((job) => (
                    <div key={job.id} className="rounded-md px-2 py-2 hover:bg-white/[0.04]">
                      <div className="flex items-center justify-between gap-2">
                        <span className="truncate text-[11.5px] font-medium">{job.title || job.currentFile || job.mediaId}</span>
                        <span className="font-mono-num text-[10.5px]" style={{ color: 'var(--accent)' }}>
                          {Math.round(job.percent)}%
                        </span>
                      </div>
                      <div className="mt-1.5 h-1 overflow-hidden rounded-full" style={{ background: 'rgba(255,255,255,0.07)' }}>
                        <div className="h-full rounded-full" style={{ width: `${Math.max(0, Math.min(100, job.percent))}%`, background: 'var(--accent)' }} />
                      </div>
                    </div>
                  ))
                )}
              </div>
              <button
                type="button"
                onClick={() => {
                  setOpen('none');
                  onOpenQueue();
                }}
                className="flex w-full items-center justify-center gap-1.5 border-t px-3 py-2 text-[11.5px] font-medium"
                style={{ borderColor: 'var(--border)', color: 'var(--accent)' }}
              >
                <ListVideo className="h-3.5 w-3.5" />
                مشاهده صف انتقال
              </button>
            </div>
          ) : null}
        </div>

        <div className="relative">
          <button
            type="button"
            onClick={() => setOpen(open === 'notifications' ? 'none' : 'notifications')}
            className="relative rounded-md p-2 transition-colors hover:bg-white/[0.06]"
            style={{ color: open === 'notifications' ? 'var(--text)' : 'var(--text-secondary)' }}
            title="اعلان‌ها"
            aria-label="اعلان‌ها"
          >
            <Bell className="h-4 w-4" />
            {incompleteCount > 0 || notice ? (
              <span className="absolute right-1.5 top-1.5 h-1.5 w-1.5 rounded-full" style={{ background: 'var(--warning)' }} />
            ) : null}
          </button>
          {open === 'notifications' ? (
            <div
              className="absolute left-0 top-11 z-50 w-80 overflow-hidden rounded-lg border"
              style={{ background: 'var(--elevated)', borderColor: 'var(--border-strong)', boxShadow: 'var(--shadow-popover)' }}
            >
              <p className="border-b px-3 py-2.5 text-[12px] font-semibold" style={{ borderColor: 'var(--border)' }}>
                اعلان‌ها
              </p>
              <div className="space-y-1 p-1.5">
                {notice ? (
                  <div className="rounded-md px-2 py-2 text-[11.5px]" style={{ background: 'rgba(226,180,87,0.08)', color: '#ecc77c' }}>
                    {notice}
                  </div>
                ) : null}
                {incompleteCount > 0 ? (
                  <button
                    type="button"
                    onClick={() => {
                      setOpen('none');
                      onOpenIncomplete();
                    }}
                    className="flex w-full items-center justify-between rounded-md px-2 py-2 text-right text-[11.5px] hover:bg-white/[0.05]"
                  >
                    <span>{incompleteCount} مورد نیازمند بررسی است</span>
                    <span style={{ color: 'var(--warning)' }}>بررسی</span>
                  </button>
                ) : null}
                {!notice && incompleteCount === 0 ? (
                  <p className="px-2 py-5 text-center text-[11.5px]" style={{ color: 'var(--text-muted)' }}>
                    اعلان جدیدی وجود ندارد.
                  </p>
                ) : null}
              </div>
            </div>
          ) : null}
        </div>

        <div className="relative">
          <button
            type="button"
            onClick={() => setOpen(open === 'actions' ? 'none' : 'actions')}
            className="rounded-md p-2 transition-colors hover:bg-white/[0.06]"
            style={{ color: open === 'actions' ? 'var(--text)' : 'var(--text-secondary)' }}
            title="اقدام‌های سریع"
            aria-label="اقدام‌های سریع"
          >
            <MoreHorizontal className="h-4 w-4" />
          </button>
          {open === 'actions' ? (
            <div
              className="absolute left-0 top-11 z-50 w-52 overflow-hidden rounded-lg border p-1.5"
              style={{ background: 'var(--elevated)', borderColor: 'var(--border-strong)', boxShadow: 'var(--shadow-popover)' }}
            >
              {[
                { label: 'افزودن عنوان جدید', icon: Plus, action: onAddTitle },
                { label: 'ورود پوشه HTML', icon: UploadCloud, action: onImportHtml },
                { label: 'هاردها', icon: HardDrive, action: onOpenQueue },
                { label: 'افزونه‌ها و شبکه', icon: Puzzle, action: onOpenExtensions },
              ].map((entry) => {
                const Icon = entry.icon;
                return (
                  <button
                    key={entry.label}
                    type="button"
                    onClick={() => {
                      setOpen('none');
                      entry.action();
                    }}
                    className="flex w-full items-center gap-2 rounded-md px-2.5 py-2 text-right text-[11.5px] hover:bg-white/[0.05]"
                  >
                    <Icon className="h-3.5 w-3.5" style={{ color: 'var(--text-muted)' }} />
                    {entry.label}
                  </button>
                );
              })}
            </div>
          ) : null}
        </div>

        <button
          type="button"
          onClick={onOpenSettings}
          className="flex items-center gap-2 rounded-md p-1.5 transition-colors hover:bg-white/[0.06]"
          title="تنظیمات"
          aria-label="تنظیمات و حساب"
        >
          <UserCircle2 className="h-5 w-5" style={{ color: 'var(--text-secondary)' }} />
          <Settings className="h-3.5 w-3.5" style={{ color: 'var(--text-muted)' }} />
        </button>
      </div>
    </header>
  );
}
