import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  AlertTriangle,
  CheckCircle2,
  FolderOpen,
  Loader2,
  RefreshCw,
  Search,
  ShieldCheck,
  X,
} from 'lucide-react';
import {
  confirmLibraryHealthPath,
  getLibraryHealthRecordDetail,
  getLibraryHealthRecords,
} from '../lib/desktop/api';
import type {
  LibraryHealthRecord,
  LibraryHealthRecordDetail,
} from '../lib/desktop/types';
import {
  containerSignatureLabel,
  fileDisplayPath,
  formatHealthBytes,
  formatHealthTime,
  healthErrorText,
  healthStatusLabel,
  healthStatusTone,
  recordTypeLabel,
  recoveryStateLabel,
  sizeMatchLabel,
  streamDecodableLabel,
} from './libraryHealth/model';

function needsManualReview(record: LibraryHealthRecord): boolean {
  return record.files.some((file) => file.recoveryState === 'needs_review');
}

export function RecoveryCenterWorkspace({
  onLibraryChanged,
}: {
  onLibraryChanged?: () => void;
} = {}) {
  const [records, setRecords] = useState<LibraryHealthRecord[]>([]);
  const [detail, setDetail] = useState<LibraryHealthRecordDetail | null>(null);
  const [search, setSearch] = useState('');
  const [paths, setPaths] = useState<Record<string, string>>({});
  const [loading, setLoading] = useState(false);
  const [detailLoading, setDetailLoading] = useState(false);
  const [confirmingId, setConfirmingId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<{ tone: 'ok' | 'error'; text: string } | null>(null);
  const mountedRef = useRef(true);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  const loadRecords = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const next = await getLibraryHealthRecords({ limit: 500 });
      if (mountedRef.current) setRecords(next);
    } catch (err: unknown) {
      if (mountedRef.current) {
        setError(healthErrorText(err, 'خواندن رکوردهای بازیابی ناموفق بود.'));
      }
    } finally {
      if (mountedRef.current) setLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadRecords();
  }, [loadRecords]);

  const recoveryRecords = useMemo(() => {
    const query = search.trim().toLowerCase();
    return records.filter((record) => {
      if (record.activeInLibrary && !needsManualReview(record)) return false;
      if (!query) return true;
      if (record.title.toLowerCase().includes(query)) return true;
      if (record.mediaId.toLowerCase().includes(query)) return true;
      return record.files.some(
        (file) =>
          file.expectedPath.toLowerCase().includes(query) ||
          (file.resolvedPath || '').toLowerCase().includes(query) ||
          file.fileName.toLowerCase().includes(query)
      );
    });
  }, [records, search]);

  const openDetail = async (mediaId: string) => {
    setDetailLoading(true);
    try {
      const next = await getLibraryHealthRecordDetail(mediaId);
      if (mountedRef.current) setDetail(next);
    } catch (err: unknown) {
      setNotice({ tone: 'error', text: healthErrorText(err, 'خواندن جزئیات بازیابی ناموفق بود.') });
    } finally {
      if (mountedRef.current) setDetailLoading(false);
    }
  };

  const confirmPath = async (mediaId: string, fileId: string, newPath: string) => {
    const trimmed = newPath.trim();
    if (!trimmed) {
      setNotice({ tone: 'error', text: 'مسیر تأییدشده را وارد کنید.' });
      return;
    }
    setConfirmingId(fileId);
    setNotice(null);
    try {
      const next = await confirmLibraryHealthPath({ mediaId, fileId, newPath: trimmed });
      if (!mountedRef.current) return;
      setDetail(next);
      setNotice({
        tone: 'ok',
        text: 'مسیر با تأیید دستی ثبت شد. رکورد با همان شناسه به کتابخانه برمی‌گردد؛ هیچ رکورد تکراری ساخته نشد.',
      });
      await loadRecords();
      onLibraryChanged?.();
    } catch (err: unknown) {
      if (mountedRef.current) {
        setNotice({ tone: 'error', text: healthErrorText(err, 'تأیید مسیر ناموفق بود.') });
      }
    } finally {
      if (mountedRef.current) setConfirmingId(null);
    }
  };

  return (
    <div className="exo-scroll min-h-0 flex-1 overflow-y-auto" style={{ background: 'var(--bg)' }}>
      <div className="mx-auto max-w-[1300px] px-5 py-5 lg:px-7">
        <div className="mb-4 flex flex-wrap items-start justify-between gap-3">
          <div>
            <h1 className="flex items-center gap-2 text-[19px] font-semibold">
              <ShieldCheck className="h-5 w-5" style={{ color: 'var(--accent)' }} />
              بازیابی کتابخانه
            </h1>
            <p className="mt-1 text-[12px]" style={{ color: 'var(--text-secondary)' }}>
              رکوردهایی که همه فایل‌هایشان مفقود تأیید شده از کتابخانه فعال پنهان می‌شوند اما حذف نمی‌شوند. اینجا وضعیت آن‌ها را ببینید و مسیر درست را دستی تأیید کنید. تأیید مسیر فقط رکورد موجود را به‌روزرسانی می‌کند؛ هیچ فایلی جابه‌جا یا حذف نمی‌شود و رکورد تکراری ساخته نمی‌شود.
            </p>
          </div>
          <button
            type="button"
            onClick={() => void loadRecords()}
            disabled={loading}
            className="flex items-center gap-1.5 rounded-md border px-2.5 py-1.5 text-[11.5px] disabled:opacity-50"
            style={{ borderColor: 'var(--border)', color: 'var(--text-secondary)' }}
          >
            {loading ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <RefreshCw className="h-3.5 w-3.5" />}
            به‌روزرسانی
          </button>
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

        <div className="grid gap-4 lg:grid-cols-[minmax(0,1fr)_400px]">
          <section
            className="overflow-hidden rounded-lg border"
            style={{ background: 'var(--surface)', borderColor: 'var(--border)' }}
          >
            <div className="flex flex-wrap items-center gap-2 border-b px-3 py-2.5" style={{ borderColor: 'var(--border)' }}>
              <span className="text-[12px] font-medium">
                رکوردهای خارج از کتابخانه فعال یا نیازمند بازبینی دستی
              </span>
              <div className="relative mr-auto min-w-[190px]">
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

            {recoveryRecords.length === 0 ? (
              <div className="px-4 py-10 text-center text-[12px]" style={{ color: 'var(--text-muted)' }}>
                {loading
                  ? 'در حال خواندن رکوردها…'
                  : records.length === 0
                  ? 'هنوز نتیجه بررسی سلامتی ثبت نشده است. ابتدا از صفحه «سلامت کتابخانه» بررسی را اجرا کنید.'
                  : 'رکوردی برای بازیابی پیدا نشد. همه رکوردهای بررسی‌شده در کتابخانه فعال هستند.'}
              </div>
            ) : (
              <div className="exo-scroll max-h-[620px] overflow-y-auto">
                <table className="w-full text-right text-[11.5px]">
                  <thead>
                    <tr style={{ color: 'var(--text-muted)' }}>
                      <th className="px-3 py-2 font-medium">عنوان</th>
                      <th className="px-3 py-2 font-medium">نوع</th>
                      <th className="px-3 py-2 font-medium">وضعیت</th>
                      <th className="px-3 py-2 font-medium">کتابخانه فعال</th>
                      <th className="px-3 py-2 font-medium">فایل‌ها</th>
                    </tr>
                  </thead>
                  <tbody>
                    {recoveryRecords.map((record) => (
                      <tr
                        key={record.mediaId}
                        onClick={() => void openDetail(record.mediaId)}
                        className="cursor-pointer border-t"
                        style={{
                          borderColor: 'var(--border)',
                          background:
                            detail?.record.mediaId === record.mediaId ? 'rgba(255,255,255,0.04)' : 'transparent',
                        }}
                      >
                        <td className="px-3 py-2">
                          <div className="font-medium">{record.title || record.mediaId}</div>
                          <div className="break-all font-mono-num text-[10px]" style={{ color: 'var(--text-muted)' }}>
                            {record.mediaId}
                          </div>
                        </td>
                        <td className="px-3 py-2" style={{ color: 'var(--text-secondary)' }}>
                          {recordTypeLabel(record)}
                        </td>
                        <td className="px-3 py-2">
                          <span className={`exo-badge ${healthStatusTone(record.status)}`}>
                            {healthStatusLabel(record.status)}
                          </span>
                        </td>
                        <td className="px-3 py-2" style={{ color: record.activeInLibrary ? 'var(--text-secondary)' : '#fca5a5' }}>
                          {record.activeInLibrary ? 'بله (نیاز به بازبینی)' : 'خیر'}
                        </td>
                        <td className="font-mono-num px-3 py-2" style={{ color: 'var(--text-secondary)' }}>
                          {record.filesHealthy.toLocaleString('fa-IR')} سالم / {record.filesTotal.toLocaleString('fa-IR')} کل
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
                    <h2 className="break-words text-[13.5px] font-semibold">
                      {detail.record.title || detail.record.mediaId}
                    </h2>
                    <p className="break-all font-mono-num text-[10px]" style={{ color: 'var(--text-muted)' }}>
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

                <h3 className="exo-section-label mb-1.5">فایل‌ها و تأیید مسیر</h3>
                <div className="mb-3 space-y-2">
                  {detail.record.files.length === 0 ? (
                    <p className="text-[11.5px]" style={{ color: 'var(--text-muted)' }}>
                      فایلی برای این رکورد ثبت نشده است.
                    </p>
                  ) : null}
                  {detail.record.files.map((file) => {
                    const current =
                      paths[file.id] ?? file.resolvedPath ?? file.expectedPath;
                    const busy = confirmingId === file.id;
                    return (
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
                            <span>کاندیدهای پیشنهادی اسکنر (تأیید خودکار نمی‌شوند):</span>
                            <ul className="mt-0.5 space-y-1">
                              {file.candidates.map((candidate) => (
                                <li key={candidate}>
                                  <button
                                    type="button"
                                    onClick={() =>
                                      setPaths((prev) => ({ ...prev, [file.id]: candidate }))
                                    }
                                    className="break-all text-right font-mono-num underline decoration-dotted"
                                    dir="ltr"
                                    style={{ color: 'var(--accent)' }}
                                  >
                                    {candidate}
                                  </button>
                                </li>
                              ))}
                            </ul>
                          </div>
                        ) : null}
                        <div className="mt-2 flex flex-col gap-1.5">
                          <label className="text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
                            مسیر تأییدشده (فایل یا پوشه موجود؛ فقط‌خواندنی)
                          </label>
                          <input
                            value={current}
                            onChange={(event) =>
                              setPaths((prev) => ({ ...prev, [file.id]: event.target.value }))
                            }
                            dir="ltr"
                            placeholder="مسیر کامل فایل یا پوشه…"
                            className="w-full rounded-md border px-2 py-1.5 text-[11px]"
                            style={{
                              borderColor: 'var(--border)',
                              background: 'transparent',
                              color: 'var(--text)',
                            }}
                          />
                          <button
                            type="button"
                            disabled={busy || !current.trim()}
                            onClick={() => void confirmPath(detail.record.mediaId, file.id, current)}
                            className="flex items-center justify-center gap-1.5 rounded-md px-2.5 py-1.5 text-[11.5px] font-medium disabled:opacity-50"
                            style={{ background: 'var(--accent)', color: '#fff' }}
                          >
                            {busy ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <FolderOpen className="h-3.5 w-3.5" />}
                            تأیید مسیر
                          </button>
                        </div>
                      </div>
                    );
                  })}
                </div>

                <h3 className="exo-section-label mb-1.5">تاریخچه بازیابی و وضعیت</h3>
                {detail.events.length === 0 ? (
                  <p className="text-[11.5px]" style={{ color: 'var(--text-muted)' }}>
                    تغییری ثبت نشده است.
                  </p>
                ) : (
                  <ul className="space-y-1.5">
                    {detail.events.slice(0, 15).map((event) => (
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
                        {event.message ? (
                          <p className="mt-0.5 leading-relaxed" style={{ color: 'var(--text-secondary)' }}>
                            {event.message}
                          </p>
                        ) : null}
                      </li>
                    ))}
                  </ul>
                )}
                {detail.record.status === 'healthy' ? (
                  <p className="mt-2 flex items-center gap-1.5 text-[11px]" style={{ color: 'var(--text-secondary)' }}>
                    <CheckCircle2 className="h-3.5 w-3.5 text-emerald-400" />
                    این رکورد سالم است و در کتابخانه فعال نمایش داده می‌شود.
                  </p>
                ) : null}
              </div>
            ) : (
              <div className="py-8 text-center text-[12px]" style={{ color: 'var(--text-muted)' }}>
                برای دیدن فایل‌ها، کاندیدها و تأیید دستی مسیر، یک رکورد را انتخاب کنید.
              </div>
            )}
          </aside>
        </div>
      </div>
    </div>
  );
}
