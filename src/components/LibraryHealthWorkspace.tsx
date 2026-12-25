import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  AlertTriangle,
  CheckCircle2,
  FolderOpen,
  HardDrive,
  Loader2,
  Play,
  RefreshCw,
  Search,
  ShieldCheck,
  Square,
  X,
} from 'lucide-react';
import {
  cancelLibraryHealth,
  getLibraryHealthHistory,
  getLibraryHealthRecordDetail,
  getLibraryHealthRecords,
  getLibraryHealthStatus,
  listenLibraryHealthProgress,
  startLibraryHealth,
} from '../lib/desktop/api';
import { pickDirectory } from '../lib/desktop/media';
import type {
  LibraryHealthRecord,
  LibraryHealthRecordDetail,
  LibraryHealthRun,
  LibraryHealthStartRequest,
  LibraryHealthStatus,
} from '../lib/desktop/types';
import type { StorageDrive } from '../types/media';
import {
  computeRunProgress,
  containerSignatureLabel,
  countRecordsByFilter,
  fileDisplayPath,
  filterHealthRecords,
  formatHealthBytes,
  formatHealthTime,
  healthErrorText,
  healthStatusLabel,
  healthStatusTone,
  isActiveRun,
  isTerminalRun,
  recordTypeLabel,
  recoveryStateLabel,
  runStatusLabel,
  sizeMatchLabel,
  streamDecodableLabel,
  summaryCards,
  HEALTH_FILTER_LABELS,
  type HealthFilterKey,
} from './libraryHealth/model';

const EMPTY_STATUS: LibraryHealthStatus = {
  active: false,
  run: null,
  summary: {
    recordsTotal: 0,
    recordsVerified: 0,
    recordsWithIssues: 0,
    filesTotal: 0,
    healthyFiles: 0,
    missingFiles: 0,
    offlineFiles: 0,
    permissionDeniedFiles: 0,
    pathChangedFiles: 0,
    corruptFiles: 0,
    unknownFiles: 0,
    pendingFiles: 0,
    lastVerifiedAt: null,
  },
};

const FILTER_ORDER: HealthFilterKey[] = [
  'all',
  'issues',
  'healthy',
  'missing',
  'offline',
  'permission_denied',
  'path_changed',
  'corrupt',
  'unknown',
  'pending_verification',
];

function isRunPayload(value: unknown): value is LibraryHealthRun {
  if (!value || typeof value !== 'object') return false;
  const candidate = value as Partial<LibraryHealthRun>;
  return typeof candidate.status === 'string' && typeof candidate.recordsTotal === 'number';
}

export function LibraryHealthWorkspace({
  drives = [],
  onLibraryChanged,
}: {
  drives?: StorageDrive[];
  onLibraryChanged?: () => void;
}) {
  const [status, setStatus] = useState<LibraryHealthStatus>(EMPTY_STATUS);
  const [records, setRecords] = useState<LibraryHealthRecord[]>([]);
  const [history, setHistory] = useState<LibraryHealthRun[]>([]);
  const [filter, setFilter] = useState<HealthFilterKey>('all');
  const [search, setSearch] = useState('');
  const [scope, setScope] = useState<'all' | 'drive' | 'folder'>('all');
  const [driveId, setDriveId] = useState('');
  const [folderPath, setFolderPath] = useState('');
  const [detail, setDetail] = useState<LibraryHealthRecordDetail | null>(null);
  const [detailLoading, setDetailLoading] = useState(false);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<{ tone: 'ok' | 'error'; text: string } | null>(null);
  const mountedRef = useRef(true);
  const onLibraryChangedRef = useRef(onLibraryChanged);

  useEffect(() => {
    onLibraryChangedRef.current = onLibraryChanged;
  }, [onLibraryChanged]);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  const loadAll = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [nextStatus, nextRecords, nextHistory] = await Promise.all([
        getLibraryHealthStatus(),
        getLibraryHealthRecords({ limit: 300 }),
        getLibraryHealthHistory(15),
      ]);
      if (!mountedRef.current) return;
      setStatus(nextStatus);
      setRecords(nextRecords);
      setHistory(nextHistory);
    } catch (err: unknown) {
      if (!mountedRef.current) return;
      setError(healthErrorText(err, 'خواندن وضعیت سلامت کتابخانه ناموفق بود.'));
    } finally {
      if (mountedRef.current) setLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadAll();
  }, [loadAll]);

  useEffect(() => {
    let dispose: (() => void) | null = null;
    let cancelled = false;
    void listenLibraryHealthProgress((payload) => {
      if (!mountedRef.current) return;
      if (isRunPayload(payload)) {
        setStatus((prev) => ({ ...prev, active: payload.status === 'running', run: payload }));
        if (isTerminalRun(payload)) {
          void loadAll();
          // Active library changed: hidden/restored records must refresh now.
          onLibraryChangedRef.current?.();
        }
      } else {
        const failed = payload as unknown as { status?: string; message?: string };
        if (failed && failed.status === 'failed') {
          setNotice({ tone: 'error', text: failed.message || 'بررسی سلامت ناموفق بود.' });
          setStatus((prev) => ({ ...prev, active: false }));
          void loadAll();
        }
      }
    })
      .then((stop) => {
        if (cancelled) stop();
        else dispose = stop;
      })
      .catch(() => {
        // Event bridge is only available in the desktop shell.
      });
    return () => {
      cancelled = true;
      if (dispose) dispose();
    };
  }, [loadAll]);

  const run = status.run;
  const active = status.active || isActiveRun(run);
  const progress = useMemo(() => computeRunProgress(run), [run]);
  const filterCounts = useMemo(() => countRecordsByFilter(records), [records]);
  const visibleRecords = useMemo(
    () => filterHealthRecords(records, filter, search),
    [records, filter, search]
  );
  const cards = useMemo(() => summaryCards(status.summary), [status.summary]);

  const handleStart = async () => {
    const request: LibraryHealthStartRequest = { scope, incremental: true };
    if (scope === 'drive') {
      if (!driveId) {
        setNotice({ tone: 'error', text: 'برای بررسی محدوده هارد، یک هارد انتخاب کنید.' });
        return;
      }
      request.driveId = driveId;
    }
    if (scope === 'folder') {
      if (!folderPath.trim()) {
        setNotice({ tone: 'error', text: 'برای بررسی محدوده پوشه، یک پوشه انتخاب کنید.' });
        return;
      }
      request.folderPath = folderPath.trim();
    }
    setBusy(true);
    setNotice(null);
    try {
      const started = await startLibraryHealth(request);
      if (!mountedRef.current) return;
      setStatus(started);
      setNotice({
        tone: 'ok',
        text: 'بررسی سلامت شروع شد. این بررسی فقط‌خواندنی است و هیچ فایلی جابه‌جا یا حذف نمی‌شود.',
      });
    } catch (err: unknown) {
      if (!mountedRef.current) return;
      setNotice({ tone: 'error', text: healthErrorText(err, 'شروع بررسی سلامت ناموفق بود.') });
    } finally {
      if (mountedRef.current) setBusy(false);
    }
  };

  const handleCancel = async () => {
    try {
      await cancelLibraryHealth();
      setNotice({
        tone: 'ok',
        text: 'درخواست توقف ثبت شد؛ وضعیت رکوردهای بررسی‌نشده حفظ می‌شود.',
      });
    } catch (err: unknown) {
      setNotice({ tone: 'error', text: healthErrorText(err, 'توقف بررسی ناموفق بود.') });
    }
  };

  const handlePickFolder = async () => {
    try {
      const picked = await pickDirectory('انتخاب پوشه برای بررسی سلامت');
      if (picked) setFolderPath(picked);
    } catch (err: unknown) {
      setNotice({ tone: 'error', text: healthErrorText(err, 'انتخاب پوشه ناموفق بود.') });
    }
  };

  const handleOpenDetail = async (mediaId: string) => {
    setDetailLoading(true);
    try {
      const next = await getLibraryHealthRecordDetail(mediaId);
      if (mountedRef.current) setDetail(next);
    } catch (err: unknown) {
      setNotice({ tone: 'error', text: healthErrorText(err, 'خواندن جزئیات سلامت ناموفق بود.') });
    } finally {
      if (mountedRef.current) setDetailLoading(false);
    }
  };

  return (
    <div className="exo-scroll min-h-0 flex-1 overflow-y-auto" style={{ background: 'var(--bg)' }}>
      <div className="mx-auto max-w-[1300px] px-5 py-5 lg:px-7">
        <div className="mb-4 flex flex-wrap items-start justify-between gap-3">
          <div>
            <h1 className="flex items-center gap-2 text-[19px] font-semibold">
              <ShieldCheck className="h-5 w-5" style={{ color: 'var(--accent)' }} />
              سلامت کتابخانه
            </h1>
            <p className="mt-1 text-[12px]" style={{ color: 'var(--text-secondary)' }}>
              بررسی فقط‌خواندنی فایل‌های کتابخانه: وجود فایل، خوانا بودن، تطابق اندازه و بررسی محدود سرآیند محفظه (فقط چند بایت اول) کنترل می‌شود. پخش‌پذیری کامل جریان ویدئو در این فاز بررسی نمی‌شود. هیچ فایلی جابه‌جا، تغییرنام یا حذف نمی‌شود و هیچ رکورد کتابخانه‌ای حذف نمی‌شود.
            </p>
          </div>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => void loadAll()}
              disabled={loading}
              className="flex items-center gap-1.5 rounded-md border px-2.5 py-1.5 text-[11.5px] disabled:opacity-50"
              style={{ borderColor: 'var(--border)', color: 'var(--text-secondary)' }}
            >
              {loading ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <RefreshCw className="h-3.5 w-3.5" />}
              به‌روزرسانی
            </button>
          </div>
        </div>

        {error ? (
          <div className="mb-3 rounded-md border border-red-400/40 bg-red-500/10 px-3 py-2 text-[12px] text-red-100">
            {error}
          </div>
        ) : null}

        {notice ? (
          <div
            className={`mb-3 flex items-center gap-2 rounded-md border px-3 py-2 text-[12px] ${
              notice.tone === 'ok'
                ? 'border-emerald-400/40 bg-emerald-500/10 text-emerald-50'
                : 'border-red-400/40 bg-red-500/10 text-red-100'
            }`}
          >
            <span className="min-w-0 flex-1">{notice.text}</span>
            <button type="button" onClick={() => setNotice(null)} aria-label="بستن پیام">
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
        ) : null}

        <section
          className="mb-4 rounded-lg border p-3.5"
          style={{ background: 'var(--surface)', borderColor: 'var(--border)' }}
        >
          <div className="flex flex-wrap items-end gap-2.5">
            <div>
              <label className="mb-1 block text-[11px]" style={{ color: 'var(--text-muted)' }}>
                محدوده بررسی
              </label>
              <select
                value={scope}
                onChange={(event) => setScope(event.target.value as 'all' | 'drive' | 'folder')}
                disabled={active}
                className="rounded-md border px-2 py-1.5 text-[12px] disabled:opacity-50"
                style={{ borderColor: 'var(--border)', background: 'var(--surface-2, transparent)', color: 'var(--text)' }}
              >
                <option value="all">کل کتابخانه</option>
                <option value="drive">هارد انتخاب‌شده</option>
                <option value="folder">پوشه انتخاب‌شده</option>
              </select>
            </div>

            {scope === 'drive' ? (
              <div>
                <label className="mb-1 block text-[11px]" style={{ color: 'var(--text-muted)' }}>
                  هارد
                </label>
                <select
                  value={driveId}
                  onChange={(event) => setDriveId(event.target.value)}
                  disabled={active}
                  className="min-w-[190px] rounded-md border px-2 py-1.5 text-[12px] disabled:opacity-50"
                  style={{ borderColor: 'var(--border)', background: 'var(--surface-2, transparent)', color: 'var(--text)' }}
                >
                  <option value="">انتخاب هارد…</option>
                  {drives.map((drive) => (
                    <option key={drive.id} value={drive.id}>
                      {drive.name}
                    </option>
                  ))}
                </select>
              </div>
            ) : null}

            {scope === 'folder' ? (
              <div className="min-w-[260px] flex-1">
                <label className="mb-1 block text-[11px]" style={{ color: 'var(--text-muted)' }}>
                  مسیر پوشه
                </label>
                <div className="flex items-center gap-1.5">
                  <input
                    value={folderPath}
                    onChange={(event) => setFolderPath(event.target.value)}
                    disabled={active}
                    dir="ltr"
                    placeholder="C:\\Movies\\..."
                    className="min-w-0 flex-1 rounded-md border px-2 py-1.5 text-[12px] disabled:opacity-50"
                    style={{ borderColor: 'var(--border)', background: 'var(--surface-2, transparent)', color: 'var(--text)' }}
                  />
                  <button
                    type="button"
                    onClick={() => void handlePickFolder()}
                    disabled={active}
                    className="flex items-center gap-1 rounded-md border px-2 py-1.5 text-[11.5px] disabled:opacity-50"
                    style={{ borderColor: 'var(--border)', color: 'var(--text-secondary)' }}
                  >
                    <FolderOpen className="h-3.5 w-3.5" />
                    انتخاب
                  </button>
                </div>
              </div>
            ) : null}

            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() => void handleStart()}
                disabled={active || busy}
                className="flex items-center gap-1.5 rounded-md px-3 py-1.5 text-[12px] font-medium disabled:opacity-50"
                style={{ background: 'var(--accent)', color: '#fff' }}
              >
                {busy ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Play className="h-3.5 w-3.5" />}
                شروع بررسی سلامت
              </button>
              {active ? (
                <button
                  type="button"
                  onClick={() => void handleCancel()}
                  className="flex items-center gap-1.5 rounded-md border border-amber-400/50 bg-amber-400/10 px-3 py-1.5 text-[12px] text-amber-100"
                >
                  <Square className="h-3.5 w-3.5" />
                  توقف امن
                </button>
              ) : null}
            </div>
          </div>

          <div className="mt-3 flex flex-wrap items-center gap-x-4 gap-y-1 text-[11.5px]" style={{ color: 'var(--text-secondary)' }}>
            <span className="flex items-center gap-1.5">
              <HardDrive className="h-3.5 w-3.5" />
              آخرین بررسی: {formatHealthTime(status.summary.lastVerifiedAt)}
            </span>
            <span>
              بررسی‌شده: {status.summary.recordsVerified.toLocaleString('fa-IR')} از {status.summary.recordsTotal.toLocaleString('fa-IR')} رکورد
            </span>
            <span>رکوردهای دارای مشکل: {status.summary.recordsWithIssues.toLocaleString('fa-IR')}</span>
            {run ? (
              <span>
                آخرین اجرا: {runStatusLabel(run.status)}
                {run.status === 'running' ? ` — ${progress.label}` : ''}
              </span>
            ) : (
              <span>هنوز بررسی‌ای اجرا نشده است.</span>
            )}
          </div>

          {run && (run.status === 'running' || run.status === 'cancelled' || run.status === 'interrupted') ? (
            <div className="mt-2.5">
              <div className="h-1.5 w-full overflow-hidden rounded-full" style={{ background: 'rgba(255,255,255,0.08)' }}>
                <div
                  className="h-full rounded-full transition-[width] duration-200"
                  style={{ width: `${progress.percent}%`, background: 'var(--accent)' }}
                />
              </div>
              <div className="mt-1 flex flex-wrap justify-between gap-2 text-[11px]" style={{ color: 'var(--text-muted)' }}>
                <span>{progress.label}</span>
                <span>{progress.percent.toLocaleString('fa-IR')}٪</span>
              </div>
            </div>
          ) : null}

          {run && run.message ? (
            <p className="mt-2 text-[11.5px] leading-relaxed" style={{ color: 'var(--text-secondary)' }}>
              {run.message}
            </p>
          ) : null}
        </section>

        <section className="mb-4 grid grid-cols-2 gap-2 sm:grid-cols-3 lg:grid-cols-9">
          {cards.map((card) => (
            <div
              key={card.key}
              className="rounded-lg border px-3 py-2.5"
              style={{ background: 'var(--surface)', borderColor: 'var(--border)' }}
            >
              <p className="text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
                {card.label}
              </p>
              <p className="font-mono-num mt-1 text-[17px] font-semibold">
                {card.value.toLocaleString('fa-IR')}
              </p>
            </div>
          ))}
        </section>

        <div className="grid gap-4 lg:grid-cols-[minmax(0,1fr)_360px]">
          <section
            className="overflow-hidden rounded-lg border"
            style={{ background: 'var(--surface)', borderColor: 'var(--border)' }}
          >
            <div className="flex flex-wrap items-center gap-2 border-b px-3 py-2.5" style={{ borderColor: 'var(--border)' }}>
              <div className="flex flex-wrap gap-1">
                {FILTER_ORDER.map((key) => {
                  const count = filterCounts[key];
                  return (
                    <button
                      key={key}
                      type="button"
                      onClick={() => setFilter(key)}
                      className={`rounded-md px-2 py-1 text-[11px] transition-colors ${
                        filter === key ? 'font-medium' : ''
                      }`}
                      style={
                        filter === key
                          ? { background: 'var(--accent-soft)', color: 'var(--text)' }
                          : { color: 'var(--text-secondary)' }
                      }
                    >
                      {HEALTH_FILTER_LABELS[key]}
                      <span className="font-mono-num mr-1" style={{ color: 'var(--text-muted)' }}>
                        {count.toLocaleString('fa-IR')}
                      </span>
                    </button>
                  );
                })}
              </div>
              <div className="relative mr-auto min-w-[180px]">
                <Search
                  className="pointer-events-none absolute right-2 top-1/2 h-3.5 w-3.5 -translate-y-1/2"
                  style={{ color: 'var(--text-muted)' }}
                />
                <input
                  value={search}
                  onChange={(event) => setSearch(event.target.value)}
                  placeholder="جست‌وجوی عنوان یا مسیر…"
                  className="w-full rounded-md border py-1.5 pr-7 pl-2 text-[11.5px]"
                  style={{ borderColor: 'var(--border)', background: 'transparent', color: 'var(--text)' }}
                />
              </div>
            </div>

            {visibleRecords.length === 0 ? (
              <div className="px-4 py-10 text-center text-[12px]" style={{ color: 'var(--text-muted)' }}>
                {records.length === 0
                  ? 'هنوز نتیجه‌ای ثبت نشده است. «شروع بررسی سلامت» را بزنید.'
                  : 'رکوردی با این فیلتر پیدا نشد.'}
              </div>
            ) : (
              <div className="exo-scroll max-h-[560px] overflow-y-auto">
                <table className="w-full text-right text-[11.5px]">
                  <thead>
                    <tr style={{ color: 'var(--text-muted)' }}>
                      <th className="px-3 py-2 font-medium">عنوان</th>
                      <th className="px-3 py-2 font-medium">نوع</th>
                      <th className="px-3 py-2 font-medium">وضعیت</th>
                      <th className="px-3 py-2 font-medium">فایل‌ها</th>
                      <th className="px-3 py-2 font-medium">آخرین بررسی</th>
                    </tr>
                  </thead>
                  <tbody>
                    {visibleRecords.map((record) => (
                      <tr
                        key={record.mediaId}
                        onClick={() => void handleOpenDetail(record.mediaId)}
                        className="cursor-pointer border-t"
                        style={{
                          borderColor: 'var(--border)',
                          background:
                            detail?.record.mediaId === record.mediaId ? 'rgba(255,255,255,0.04)' : 'transparent',
                        }}
                      >
                        <td className="px-3 py-2">
                          <div className="font-medium">{record.title || record.mediaId}</div>
                          <div className="font-mono-num text-[10px]" style={{ color: 'var(--text-muted)' }}>
                            {record.mediaId}
                          </div>
                          {!record.activeInLibrary ? (
                            <div className="mt-0.5 text-[10px] text-red-300">در کتابخانه فعال نیست (همه فایل‌ها مفقود)</div>
                          ) : null}
                        </td>
                        <td className="px-3 py-2" style={{ color: 'var(--text-secondary)' }}>
                          {recordTypeLabel(record)}
                        </td>
                        <td className="px-3 py-2">
                          <span className={`exo-badge ${healthStatusTone(record.status)}`}>
                            {healthStatusLabel(record.status)}
                          </span>
                        </td>
                        <td className="font-mono-num px-3 py-2" style={{ color: 'var(--text-secondary)' }}>
                          {record.filesHealthy.toLocaleString('fa-IR')} سالم / {record.filesTotal.toLocaleString('fa-IR')} کل
                        </td>
                        <td className="px-3 py-2" style={{ color: 'var(--text-secondary)' }}>
                          {formatHealthTime(record.lastVerifiedAt)}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </section>

          <aside
            className="rounded-lg border p-3.5"
            style={{ background: 'var(--surface)', borderColor: 'var(--border)' }}
          >
            {detailLoading ? (
              <div className="flex items-center gap-2 py-6 text-[12px]" style={{ color: 'var(--text-muted)' }}>
                <Loader2 className="h-4 w-4 animate-spin" />
                در حال خواندن جزئیات…
              </div>
            ) : detail ? (
              <div>
                <div className="mb-2 flex items-start justify-between gap-2">
                  <div>
                    <h2 className="text-[13.5px] font-semibold">{detail.record.title || detail.record.mediaId}</h2>
                    <p className="font-mono-num text-[10px]" style={{ color: 'var(--text-muted)' }}>
                      {detail.record.mediaId}
                    </p>
                  </div>
                  <button
                    type="button"
                    onClick={() => setDetail(null)}
                    className="rounded p-1"
                    style={{ color: 'var(--text-muted)' }}
                    aria-label="بستن جزئیات"
                  >
                    <X className="h-4 w-4" />
                  </button>
                </div>

                <div className="mb-2 flex flex-wrap items-center gap-2 text-[11px]">
                  <span className={`exo-badge ${healthStatusTone(detail.record.status)}`}>
                    {healthStatusLabel(detail.record.status)}
                  </span>
                  <span style={{ color: 'var(--text-secondary)' }}>{recordTypeLabel(detail.record)}</span>
                  <span style={{ color: 'var(--text-muted)' }}>
                    {detail.record.activeInLibrary ? 'در کتابخانه فعال' : 'خارج از کتابخانه فعال'}
                  </span>
                </div>
                {detail.record.message ? (
                  <p className="mb-2 flex items-start gap-1.5 text-[11.5px] leading-relaxed" style={{ color: 'var(--text-secondary)' }}>
                    <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                    {detail.record.message}
                  </p>
                ) : null}

                <h3 className="exo-section-label mb-1.5">فایل‌های مرتبط</h3>
                <div className="mb-3 space-y-2">
                  {detail.record.files.length === 0 ? (
                    <p className="text-[11.5px]" style={{ color: 'var(--text-muted)' }}>
                      فایلی برای این رکورد ثبت نشده است.
                    </p>
                  ) : null}
                  {detail.record.files.map((file) => (
                    <div
                      key={file.id}
                      className="rounded-md border p-2"
                      style={{ borderColor: 'var(--border)' }}
                    >
                      <div className="flex items-center justify-between gap-2">
                        <span className="min-w-0 break-all text-[11.5px] font-medium" dir="ltr">
                          {file.fileName}
                        </span>
                        <span className={`exo-badge ${healthStatusTone(file.status)} shrink-0`}>
                          {healthStatusLabel(file.status)}
                        </span>
                      </div>
                      <p className="mt-1 break-all font-mono-num text-[10px] leading-relaxed" dir="ltr" style={{ color: 'var(--text-secondary)' }}>
                        {fileDisplayPath(file)}
                      </p>
                      <div className="mt-1 grid grid-cols-2 gap-1 text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
                        <span>حجم انتظار: {formatHealthBytes(file.expectedSizeBytes)}</span>
                        <span>حجم واقعی: {formatHealthBytes(file.actualSizeBytes)}</span>
                        <span dir="ltr">Volume: {file.volumeId || '—'}</span>
                        <span dir="ltr">Root: {file.volumeRoot || '—'}</span>
                      </div>
                      <div className="mt-1 grid grid-cols-2 gap-1 text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
                        <span>خوانا: {file.readable ? 'بله' : 'خیر'}</span>
                        <span>تطابق اندازه: {sizeMatchLabel(file.sizeMatches)}</span>
                        <span>سرآیند محفظه: {containerSignatureLabel(file.containerSignature)}</span>
                        <span>ساختار کامل محفظه: فقط سرآیند بررسی شد (اعتبارسنجی کامل انجام نشد)</span>
                        <span>پخش‌پذیری جریان: {streamDecodableLabel(file.streamDecodable)}</span>
                      </div>
                      {file.recoveryState && file.recoveryState !== 'none' ? (
                        <p className="mt-1 text-[10.5px]" style={{ color: 'var(--text-secondary)' }}>
                          بازیابی: {recoveryStateLabel(file.recoveryState)}
                        </p>
                      ) : null}
                      {file.message ? (
                        <p className="mt-1 text-[10.5px] leading-relaxed" style={{ color: 'var(--text-secondary)' }}>
                          {file.message}
                        </p>
                      ) : null}
                      {file.candidates && file.candidates.length > 0 ? (
                        <div className="mt-1 text-[10px]" style={{ color: 'var(--text-muted)' }}>
                          <span>کاندیدهای بازبینی دستی:</span>
                          <ul className="mt-0.5 list-disc pr-4" dir="ltr">
                            {file.candidates.map((candidate) => (
                              <li key={candidate} className="break-all font-mono-num">
                                {candidate}
                              </li>
                            ))}
                          </ul>
                        </div>
                      ) : null}
                    </div>
                  ))}
                </div>

                <h3 className="exo-section-label mb-1.5">تاریخچه وضعیت</h3>
                {detail.events.length === 0 ? (
                  <p className="text-[11.5px]" style={{ color: 'var(--text-muted)' }}>
                    تغییری ثبت نشده است.
                  </p>
                ) : (
                  <ul className="space-y-1.5">
                    {detail.events.slice(0, 12).map((event) => (
                      <li key={event.id} className="rounded-md border px-2 py-1.5 text-[10.5px]" style={{ borderColor: 'var(--border)' }}>
                        <div className="flex items-center justify-between gap-2">
                          <span>
                            {healthStatusLabel(event.fromStatus)} ← {healthStatusLabel(event.toStatus)}
                          </span>
                          <span style={{ color: 'var(--text-muted)' }}>{formatHealthTime(event.createdAt)}</span>
                        </div>
                        {event.path ? (
                          <p className="mt-0.5 break-all font-mono-num" dir="ltr" style={{ color: 'var(--text-muted)' }}>
                            {event.path}
                          </p>
                        ) : null}
                      </li>
                    ))}
                  </ul>
                )}
              </div>
            ) : (
              <div className="py-8 text-center text-[12px]" style={{ color: 'var(--text-muted)' }}>
                برای دیدن فایل‌ها، Volume و تاریخچه، یک رکورد را انتخاب کنید.
              </div>
            )}

            {history.length > 0 ? (
              <div className="mt-4 border-t pt-3" style={{ borderColor: 'var(--border)' }}>
                <h3 className="exo-section-label mb-1.5">اجراهای اخیر</h3>
                <ul className="space-y-1">
                  {history.slice(0, 6).map((item) => (
                    <li key={item.id} className="flex items-center justify-between gap-2 text-[10.5px]">
                      <span style={{ color: item.status === 'completed' ? 'var(--text-secondary)' : 'var(--warning, #fbbf24)' }}>
                        {runStatusLabel(item.status)}
                        {item.status === 'completed' ? (
                          <CheckCircle2 className="mr-1 inline h-3 w-3 text-emerald-400" />
                        ) : null}
                      </span>
                      <span style={{ color: 'var(--text-muted)' }}>{formatHealthTime(item.startedAt)}</span>
                    </li>
                  ))}
                </ul>
              </div>
            ) : null}
          </aside>
        </div>
      </div>
    </div>
  );
}
