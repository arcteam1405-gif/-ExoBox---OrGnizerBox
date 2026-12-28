import { useCallback, useEffect, useRef, useState } from 'react';
import {
  ArrowDown,
  ArrowUp,
  CheckCircle2,
  FileWarning,
  FolderOpen,
  Pause,
  Play,
  RefreshCw,
  RotateCcw,
  SkipForward,
  Trash2,
  X,
} from 'lucide-react';
import {
  cancelTransferJob,
  clearCompletedTransferJobs,
  listTransferJobs,
  openTransferDestination,
  pauseTransferJob,
  pauseTransferQueue,
  resumeTransferJob,
  retryFailedTransferFiles,
  retryTransferJob,
  setTransferJobPriority,
  skipTransferCurrentFile,
  skipTransferJob,
  startTransferQueue,
  type TransferJobView,
} from '../lib/desktop/api';
import { isDesktop, listenDesktopEvent } from '../lib/desktop/tauri';

interface TransferQueuePanelProps {
  /** با هر بار افزودن کار جدید افزایش می‌یابد تا فهرست تازه خوانده شود. */
  refreshSignal?: number;
  /** پس از تکمیل واقعی یک کار (رویداد Backend) صدا زده می‌شود. */
  onJobCompleted?: (job: TransferJobView) => void;
}

const STATE_LABELS: Record<string, string> = {
  queued: 'در انتظار شروع',
  running: 'در حال انتقال',
  finalizing: 'ثبت نهایی',
  paused: 'متوقف موقت',
  failed: 'ناموفق',
  needs_review: 'نیازمند بررسی',
  cancelled: 'لغو شده',
  skipped: 'رد شده',
  completed: 'تکمیل‌شده',
};

const MODE_LABELS: Record<string, string> = {
  move: 'انتقال (حذف مبدأ پس از تأیید)',
  copy_only: 'کپی (مبدأ محفوظ می‌ماند)',
};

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

function formatSpeed(value: number): string {
  if (!Number.isFinite(value) || value <= 0) return '—';
  return `${formatBytes(value)}/s`;
}

function formatEta(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds <= 0) return '—';
  const s = Math.round(seconds);
  if (s < 60) return `${s} ثانیه`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m} دقیقه و ${s % 60} ثانیه`;
  const h = Math.floor(m / 60);
  return `${h} ساعت و ${m % 60} دقیقه`;
}

function stateClass(state: string): string {
  switch (state) {
    case 'running':
    case 'finalizing':
      return 'text-[#60b0ff]';
    case 'completed':
      return 'text-emerald-400';
    case 'failed':
      return 'text-rose-400';
    case 'paused':
      return 'text-amber-300';
    default:
      return 'text-white/55';
  }
}

/**
 * پنل صف واقعی انتقال: همه داده‌ها از موتور Rust/SQLite می‌آید و همه دکمه‌ها
 * فرمان واقعی Backend را صدا می‌زنند.
 */
export function TransferQueuePanel({ refreshSignal, onJobCompleted }: TransferQueuePanelProps) {
  const [jobs, setJobs] = useState<TransferJobView[]>([]);
  const completedSeenRef = useRef<Set<string>>(new Set());
  const onCompletedRef = useRef(onJobCompleted);
  onCompletedRef.current = onJobCompleted;
  const [queuePaused, setQueuePaused] = useState(false);
  const [busyJob, setBusyJob] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const mountedRef = useRef(true);

  const load = useCallback(async () => {
    if (!isDesktop()) return;
    try {
      const next = await listTransferJobs();
      if (mountedRef.current) {
        setJobs(next);
        setError(null);
      }
    } catch (err) {
      if (mountedRef.current) {
        setError(err instanceof Error ? err.message : 'خواندن صف انتقال ناموفق بود.');
      }
    }
  }, []);

  useEffect(() => {
    mountedRef.current = true;
    if (!isDesktop()) return () => undefined;
    void load();
    const unlistenPromise = listenDesktopEvent<{ job: TransferJobView }>(
      'transfer-queue',
      (payload) => {
        if (!payload?.job) return;
        if (payload.job.state === 'completed' && !completedSeenRef.current.has(payload.job.id)) {
          completedSeenRef.current.add(payload.job.id);
          onCompletedRef.current?.(payload.job);
        }
        setJobs((prev) => {
          const exists = prev.some((job) => job.id === payload.job.id);
          return exists
            ? prev.map((job) => (job.id === payload.job.id ? payload.job : job))
            : [payload.job, ...prev];
        });
      }
    );
    return () => {
      mountedRef.current = false;
      void unlistenPromise.then((unlisten) => unlisten()).catch(() => undefined);
    };
  }, [load]);

  useEffect(() => {
    if (!isDesktop()) return;
    void load();
  }, [refreshSignal, load]);

  // تا زمانی که کاری فعال است، هر ثانیه فهرست تازه خوانده می‌شود.
  const hasActive = jobs.some((job) =>
    ['running', 'finalizing', 'queued'].includes(job.state)
  );
  useEffect(() => {
    if (!isDesktop() || !hasActive) return;
    const timer = window.setInterval(() => void load(), 1000);
    return () => window.clearInterval(timer);
  }, [hasActive, load]);

  const runAction = async (
    jobId: string | null,
    action: () => Promise<unknown>,
    successMessage?: string
  ) => {
    setBusyJob(jobId);
    setError(null);
    setNotice(null);
    try {
      const result = await action();
      if (successMessage) {
        setNotice(
          typeof result === 'number' ? `${successMessage} (${result})` : successMessage
        );
      }
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      if (mountedRef.current) setBusyJob(null);
    }
  };

  if (!isDesktop()) return null;

  return (
    <div className="border-b border-white/[0.08] bg-[#0e1015]">
      <div className="flex flex-wrap items-center justify-between gap-2 px-4 py-2.5 bg-[#202938]">
        <div className="flex items-center gap-2 min-w-0">
          <RefreshCw className="h-4 w-4 text-[#2997d5] shrink-0" />
          <h3 className="text-[12.5px] font-semibold text-white truncate">
            صف واقعی انتقال ({jobs.length})
          </h3>
          {queuePaused ? (
            <span className="text-[11px] text-amber-300">صف متوقف است</span>
          ) : null}
        </div>
        <div className="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            onClick={() =>
              runAction(null, async () => {
                setQueuePaused(false);
                await startTransferQueue();
              })
            }
            className="inline-flex items-center gap-1 rounded-md bg-[#2997d5] px-2.5 py-1 text-[11px] font-medium text-white hover:bg-[#3aa8e4]"
            title="شروع/ادامه صف"
          >
            <Play className="h-3 w-3 fill-current" />
            <span>شروع صف</span>
          </button>
          <button
            type="button"
            onClick={() =>
              runAction(null, async () => {
                setQueuePaused(true);
                await pauseTransferQueue();
              })
            }
            className="inline-flex items-center gap-1 rounded-md border border-white/[0.1] bg-white/[0.05] px-2.5 py-1 text-[11px] text-white/85 hover:bg-white/[0.1]"
            title="توقف همه کارهای در حال اجرا"
          >
            <Pause className="h-3 w-3" />
            <span>توقف صف</span>
          </button>
          <button
            type="button"
            onClick={() =>
              runAction(null, async () => {
                const removed = await clearCompletedTransferJobs();
                return removed;
              }, 'کار تکمیل‌شده پاک شد')
            }
            className="inline-flex items-center gap-1 rounded-md border border-white/[0.1] bg-white/[0.05] px-2.5 py-1 text-[11px] text-white/85 hover:bg-white/[0.1]"
            title="پاک کردن کارهای تکمیل‌شده"
          >
            <Trash2 className="h-3 w-3" />
            <span>Clear Completed</span>
          </button>
        </div>
      </div>

      {notice ? (
        <div className="px-4 py-1.5 text-[11px] text-emerald-400">{notice}</div>
      ) : null}
      {error ? (
        <div className="px-4 py-1.5 text-[11px] text-rose-400">{error}</div>
      ) : null}

      <div className="max-h-72 overflow-y-auto divide-y divide-white/[0.06]">
        {jobs.length === 0 ? (
          <div className="px-4 py-4 text-[11.5px] text-white/45">
            هیچ کار انتقالی در صف نیست. با دکمه «انتقال به هارد» یک کار واقعی بسازید.
          </div>
        ) : (
          jobs.map((job) => {
            const isBusy = busyJob === job.id;
            const active = ['running', 'finalizing'].includes(job.state);
            return (
              <div key={job.id} className="px-4 py-3 space-y-1.5">
                <div className="flex flex-wrap items-start justify-between gap-2">
                  <div className="min-w-0">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="text-[12.5px] font-semibold text-white truncate">
                        {job.title || job.mediaId}
                      </span>
                      <span className={`text-[11px] font-medium ${stateClass(job.state)}`}>
                        {STATE_LABELS[job.state] || job.state}
                      </span>
                      <span className="text-[10.5px] text-white/45">
                        {MODE_LABELS[job.mode] || job.mode} · اولویت {job.priority}
                      </span>
                    </div>
                    <p className="text-[11px] text-white/55 truncate">
                      فایل: {job.currentFile || (job.filesTotal > 0 ? '—' : '—')} ·{' '}
                      {job.filesDone}/{job.filesTotal} تأیید
                      {job.filesFailed > 0 ? ` · ${job.filesFailed} ناموفق` : ''}
                      {job.filesSkipped > 0 ? ` · ${job.filesSkipped} ردشده` : ''}
                    </p>
                  </div>
                  <div className="flex flex-wrap items-center gap-1">
                    {job.state === 'queued' ? (
                      <>
                        <button
                          type="button" disabled={isBusy}
                          onClick={() => runAction(job.id, () => pauseTransferJob(job.id), 'کار متوقف شد')}
                          className="inline-flex items-center gap-1 rounded-md border border-white/[0.1] bg-white/[0.05] px-2 py-0.5 text-[10.5px] text-white/85 hover:bg-white/[0.1] disabled:opacity-40"
                        ><Pause className="h-3 w-3" />Pause</button>
                        <button
                          type="button" disabled={isBusy}
                          onClick={() => runAction(job.id, () => setTransferJobPriority(job.id, job.priority + 10), 'اولویت افزایش یافت')}
                          className="inline-flex items-center gap-1 rounded-md border border-white/[0.1] bg-white/[0.05] px-2 py-0.5 text-[10.5px] text-white/85 hover:bg-white/[0.1] disabled:opacity-40"
                          title="افزایش اولویت"
                        ><ArrowUp className="h-3 w-3" /></button>
                        <button
                          type="button" disabled={isBusy}
                          onClick={() => runAction(job.id, () => setTransferJobPriority(job.id, job.priority - 10), 'اولویت کاهش یافت')}
                          className="inline-flex items-center gap-1 rounded-md border border-white/[0.1] bg-white/[0.05] px-2 py-0.5 text-[10.5px] text-white/85 hover:bg-white/[0.1] disabled:opacity-40"
                          title="کاهش اولویت"
                        ><ArrowDown className="h-3 w-3" /></button>
                      </>
                    ) : null}
                    {job.state === 'paused' ? (
                      <button
                        type="button" disabled={isBusy}
                        onClick={() => runAction(job.id, () => resumeTransferJob(job.id), 'ادامه کار در صف قرار گرفت')}
                        className="inline-flex items-center gap-1 rounded-md bg-[#2997d5] px-2 py-0.5 text-[10.5px] text-white hover:bg-[#3aa8e4] disabled:opacity-40"
                      ><Play className="h-3 w-3" />Resume</button>
                    ) : null}
                    {active ? (
                      <>
                        <button
                          type="button" disabled={isBusy}
                          onClick={() => runAction(job.id, () => pauseTransferJob(job.id), 'در حال توقف موقت...')}
                          className="inline-flex items-center gap-1 rounded-md border border-white/[0.1] bg-white/[0.05] px-2 py-0.5 text-[10.5px] text-white/85 hover:bg-white/[0.1] disabled:opacity-40"
                        ><Pause className="h-3 w-3" />Pause</button>
                        <button
                          type="button" disabled={isBusy}
                          onClick={() => runAction(job.id, () => skipTransferCurrentFile(job.id), 'درخواست رد فایل فعلی ثبت شد')}
                          className="inline-flex items-center gap-1 rounded-md border border-amber-400/35 bg-amber-400/10 px-2 py-0.5 text-[10.5px] text-amber-200 hover:bg-amber-400/20 disabled:opacity-40"
                        ><SkipForward className="h-3 w-3" />Skip File</button>
                      </>
                    ) : null}
                    {['queued', 'running', 'finalizing', 'paused'].includes(job.state) ? (
                      <>
                        <button
                          type="button" disabled={isBusy}
                          onClick={() => runAction(job.id, () => skipTransferJob(job.id), 'کار رد شد')}
                          className="inline-flex items-center gap-1 rounded-md border border-white/[0.1] bg-white/[0.05] px-2 py-0.5 text-[10.5px] text-white/85 hover:bg-white/[0.1] disabled:opacity-40"
                        ><SkipForward className="h-3 w-3" />Skip Job</button>
                        <button
                          type="button" disabled={isBusy}
                          onClick={() => runAction(job.id, () => cancelTransferJob(job.id), 'کار لغو شد')}
                          className="inline-flex items-center gap-1 rounded-md border border-rose-500/35 bg-rose-500/10 px-2 py-0.5 text-[10.5px] text-rose-300 hover:bg-rose-500/20 disabled:opacity-40"
                        ><X className="h-3 w-3" />Cancel</button>
                      </>
                    ) : null}
                    {['failed', 'cancelled', 'skipped', 'needs_review'].includes(job.state) ? (
                      <>
                        <button
                          type="button" disabled={isBusy}
                          onClick={() => runAction(job.id, () => retryTransferJob(job.id), 'تلاش مجدد در صف قرار گرفت')}
                          className="inline-flex items-center gap-1 rounded-md bg-[#2997d5] px-2 py-0.5 text-[10.5px] text-white hover:bg-[#3aa8e4] disabled:opacity-40"
                        ><RotateCcw className="h-3 w-3" />Retry</button>
                        {job.filesFailed > 0 ? (
                          <button
                            type="button" disabled={isBusy}
                            onClick={() => runAction(job.id, () => retryFailedTransferFiles(job.id), 'فایل ناموفق به صف برگشت')}
                            className="inline-flex items-center gap-1 rounded-md border border-white/[0.1] bg-white/[0.05] px-2 py-0.5 text-[10.5px] text-white/85 hover:bg-white/[0.1] disabled:opacity-40"
                          ><RotateCcw className="h-3 w-3" />Retry Failed Files</button>
                        ) : null}
                      </>
                    ) : null}
                    {job.state === 'completed' ? (
                      <span className="inline-flex items-center gap-1 text-[10.5px] text-emerald-400">
                        <CheckCircle2 className="h-3 w-3" />تأییدشده
                      </span>
                    ) : null}
                    <button
                      type="button"
                      disabled={isBusy}
                      onClick={() =>
                        runAction(
                          job.id,
                          () => openTransferDestination(job.id),
                          'پوشه مقصد باز شد'
                        )
                      }
                      className="inline-flex items-center gap-1 rounded-md border border-white/[0.1] bg-white/[0.05] px-2 py-0.5 text-[10.5px] text-white/85 hover:bg-white/[0.1] disabled:opacity-40"
                      title="باز کردن پوشه مقصد در فایل‌منیجر"
                    ><FolderOpen className="h-3 w-3" />Open Destination</button>
                  </div>
                </div>

                <div className="h-1.5 w-full overflow-hidden rounded-full bg-white/[0.08]">
                  <div
                    className={`h-full transition-all ${job.state === 'failed' ? 'bg-rose-500' : 'bg-[#2997d5]'}`}
                    style={{ width: `${Math.max(0, Math.min(100, job.percent))}%` }}
                  />
                </div>

                <div className="flex flex-wrap items-center gap-x-3 gap-y-0.5 text-[10.5px] text-white/60 font-mono-num">
                  <span>{job.percent.toFixed(1)}%</span>
                  <span>سرعت: {formatSpeed(job.speedBps)}</span>
                  <span>منتقل‌شده: {formatBytes(job.copiedBytes)}</span>
                  <span>باقی‌مانده: {formatBytes(job.remainingBytes)}</span>
                  <span>زمان تخمینی: {formatEta(job.etaSeconds)}</span>
                  <span>تلاش: {job.attempts}</span>
                </div>

                <div className="grid grid-cols-1 gap-0.5 text-[10.5px] text-white/45 font-latin" dir="ltr">
                  <span className="truncate">SRC: {job.sourcePath}</span>
                  <span className="truncate">DST: {job.destinationRoot}</span>
                </div>

                {job.error ? (
                  <div className="flex items-start gap-1.5 rounded-md border border-rose-500/25 bg-rose-500/[0.08] px-2 py-1.5 text-[11px] text-rose-200">
                    <FileWarning className="h-3.5 w-3.5 shrink-0 mt-0.5" />
                    <span className="leading-relaxed break-words">علت خطا: {job.error}</span>
                  </div>
                ) : job.message ? (
                  <div className="text-[11px] text-white/55">{job.message}</div>
                ) : null}
              </div>
            );
          })
        )}
      </div>
    </div>
  );
}
