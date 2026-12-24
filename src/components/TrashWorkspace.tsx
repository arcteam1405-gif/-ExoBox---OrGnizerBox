import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  AlertTriangle,
  CheckCircle2,
  Eye,
  Loader2,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
  Trash2,
  X,
} from 'lucide-react';
import {
  listTrashItems,
  purgeTrashItem,
  purgeTrashItems,
  restoreTrashItem,
} from '../lib/desktop/api';
import { isDesktop } from '../lib/desktop/tauri';
import type { TrashItem } from '../lib/desktop/types';

const STATUS_LABELS: Record<string, string> = {
  recoverable: 'قابل بازیابی',
  missing: 'فایل در سطل نیست',
  restored: 'بازیابی‌شده',
  purged: 'حذف دائمی‌شده',
};

const STATUS_TONES: Record<string, string> = {
  recoverable: 'exo-badge-success',
  missing: 'exo-badge-warning',
  restored: 'exo-badge-accent',
  purged: 'exo-badge-danger',
};

const REASON_LABELS: Record<string, string> = {
  transfer_move: 'انتقال فایل (Move) در صف انتقال',
  legacy_move: 'انتقال قدیمی (Move)',
  add_episodes_move: 'افزودن قسمت جدید (Move)',
};

function statusOf(item: TrashItem): string {
  return item.recoveryStatus || item.state || 'recoverable';
}

function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '۰ بایت';
  const units = ['بایت', 'کیلوبایت', 'مگابایت', 'گیگابایت', 'ترابایت'];
  let value = bytes;
  let index = 0;
  while (value >= 1024 && index < units.length - 1) {
    value /= 1024;
    index += 1;
  }
  return `${value.toLocaleString('fa-IR', { maximumFractionDigits: index === 0 ? 0 : 2 })} ${units[index]}`;
}

function formatDate(ms: number | null | undefined): string {
  if (!ms) return '—';
  try {
    return new Date(ms).toLocaleString('fa-IR', {
      year: 'numeric',
      month: '2-digit',
      day: '2-digit',
      hour: '2-digit',
      minute: '2-digit',
    });
  } catch {
    return '—';
  }
}

function reasonLabel(item: TrashItem): string {
  const key = item.reason.trim();
  if (!key) return '—';
  return REASON_LABELS[key] || key;
}

type FilterKey = 'all' | 'recoverable' | 'restored' | 'purged' | 'missing';

export function TrashWorkspace() {
  const [items, setItems] = useState<TrashItem[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<{ tone: 'ok' | 'error'; text: string } | null>(null);
  const [filter, setFilter] = useState<FilterKey>('all');
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  const [busyId, setBusyId] = useState<string | null>(null);
  const [detailItem, setDetailItem] = useState<TrashItem | null>(null);
  const [purgeItem, setPurgeItem] = useState<TrashItem | null>(null);
  const [purgeConfirm, setPurgeConfirm] = useState(false);
  const [bulkPurgeOpen, setBulkPurgeOpen] = useState(false);
  const [bulkConfirm, setBulkConfirm] = useState(false);
  const [bulkBusy, setBulkBusy] = useState(false);

  const load = useCallback(() => {
    if (!isDesktop()) return;
    setLoading(true);
    setError(null);
    void listTrashItems()
      .then((rows) => {
        setItems(rows);
        setSelectedIds((prev) => {
          const valid = new Set(rows.filter((row) => ['recoverable', 'missing'].includes(statusOf(row))).map((row) => row.id));
          return new Set([...prev].filter((id) => valid.has(id)));
        });
      })
      .catch((err: unknown) => {
        setError(err instanceof Error ? err.message : 'خواندن سطل بازیافت ناموفق بود.');
      })
      .finally(() => setLoading(false));
  }, []);

  useEffect(() => {
    load();
  }, [load]);

  const stats = useMemo(() => {
    const recoverable = items.filter((item) => statusOf(item) === 'recoverable');
    return {
      total: items.length,
      recoverable: recoverable.length,
      recoverableBytes: recoverable.reduce((sum, item) => sum + (item.sizeBytes || 0), 0),
      restored: items.filter((item) => statusOf(item) === 'restored').length,
      purged: items.filter((item) => statusOf(item) === 'purged').length,
      missing: items.filter((item) => statusOf(item) === 'missing').length,
    };
  }, [items]);

  const filtered = useMemo(() => {
    if (filter === 'all') return items;
    return items.filter((item) => statusOf(item) === filter);
  }, [items, filter]);

  const selectable = useMemo(
    () => items.filter((item) => ['recoverable', 'missing'].includes(statusOf(item))),
    [items]
  );

  const toggleSelected = (id: string) => {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const handleRestore = async (item: TrashItem) => {
    setBusyId(item.id);
    setNotice(null);
    try {
      const restored = await restoreTrashItem(item.id);
      setNotice({
        tone: 'ok',
        text: `«${restored.fileName}» با موفقیت به مسیر اصلی بازگردانده شد.`,
      });
      load();
    } catch (err: unknown) {
      setNotice({
        tone: 'error',
        text: err instanceof Error ? err.message : 'بازیابی ناموفق بود؛ مورد در سطل بازیافت حفظ شد.',
      });
      load();
    } finally {
      setBusyId(null);
    }
  };

  const handlePurge = async () => {
    if (!purgeItem || !purgeConfirm) return;
    setBusyId(purgeItem.id);
    setNotice(null);
    try {
      await purgeTrashItem(purgeItem.id, true);
      setNotice({ tone: 'ok', text: `«${purgeItem.fileName}» به‌صورت دائمی حذف شد.` });
      setPurgeItem(null);
      setPurgeConfirm(false);
      load();
    } catch (err: unknown) {
      setNotice({
        tone: 'error',
        text: err instanceof Error ? err.message : 'حذف دائمی ناموفق بود؛ رکورد و فایل حفظ شد.',
      });
      load();
    } finally {
      setBusyId(null);
    }
  };

  const handleBulkPurge = async () => {
    if (!bulkConfirm || selectedIds.size === 0) return;
    setBulkBusy(true);
    setNotice(null);
    try {
      const result = await purgeTrashItems([...selectedIds], true);
      const failedText = result.failed.length
        ? ` ${result.failed.length} مورد ناموفق بود و حفظ شد.`
        : '';
      setNotice({
        tone: result.failed.length ? 'error' : 'ok',
        text: `${result.purged.length} مورد به‌صورت دائمی حذف شد.${failedText}`,
      });
      if (result.failed.length) {
        setError(
          result.failed
            .map((failure) => `${failure.id}: ${failure.error}`)
            .join(' | ')
        );
      }
      setBulkPurgeOpen(false);
      setBulkConfirm(false);
      setSelectedIds(new Set());
      load();
    } catch (err: unknown) {
      setNotice({
        tone: 'error',
        text: err instanceof Error ? err.message : 'حذف دائمی گروهی ناموفق بود.',
      });
    } finally {
      setBulkBusy(false);
    }
  };

  if (!isDesktop()) {
    return (
      <div className="exo-scroll min-h-0 flex-1 overflow-y-auto" style={{ background: 'var(--bg)' }}>
        <div className="mx-auto max-w-[1300px] px-5 py-5 lg:px-7">
          <h1 className="text-[19px] font-semibold">سطل بازیافت</h1>
          <div
            className="mt-4 rounded-lg border p-8 text-center text-[12px]"
            style={{ background: 'var(--surface)', borderColor: 'var(--border)', color: 'var(--text-muted)' }}
          >
            سطل بازیافت فقط در نسخه دسکتاپ در دسترس است.
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="exo-scroll min-h-0 flex-1 overflow-y-auto" style={{ background: 'var(--bg)' }}>
      <div className="mx-auto max-w-[1300px] px-5 py-5 lg:px-7">
        <div className="mb-4 flex flex-wrap items-end justify-between gap-3">
          <div>
            <h1 className="text-[19px] font-semibold">سطل بازیافت</h1>
            <p className="mt-1 text-[12px]" style={{ color: 'var(--text-secondary)' }}>
              فایل‌های حذف‌شده از عملیات انتقال تا تأیید صریح شما حفظ می‌شوند؛ حذف خودکار یا انقضای خودکار وجود ندارد.
            </p>
          </div>
          <button type="button" className="exo-btn" onClick={load} disabled={loading}>
            {loading ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <RefreshCw className="h-3.5 w-3.5" />}
            به‌روزرسانی
          </button>
        </div>

        <div className="mb-4 grid grid-cols-2 gap-3 md:grid-cols-4">
          <div className="exo-surface rounded-lg border p-4" style={{ borderColor: 'var(--border)' }}>
            <div className="flex items-center gap-2 text-[11px]" style={{ color: 'var(--text-muted)' }}>
              <ShieldCheck className="h-4 w-4" style={{ color: 'var(--accent)' }} />
              قابل بازیابی
            </div>
            <p className="mt-1 text-[20px] font-semibold">{stats.recoverable.toLocaleString('fa-IR')}</p>
            <p className="mt-1 text-[11px]" style={{ color: 'var(--text-secondary)' }}>
              {formatBytes(stats.recoverableBytes)}
            </p>
          </div>
          <div className="exo-surface rounded-lg border p-4" style={{ borderColor: 'var(--border)' }}>
            <div className="text-[11px]" style={{ color: 'var(--text-muted)' }}>بازیابی‌شده</div>
            <p className="mt-1 text-[20px] font-semibold">{stats.restored.toLocaleString('fa-IR')}</p>
            <p className="mt-1 text-[11px]" style={{ color: 'var(--text-secondary)' }}>در مسیر اصلی</p>
          </div>
          <div className="exo-surface rounded-lg border p-4" style={{ borderColor: 'var(--border)' }}>
            <div className="text-[11px]" style={{ color: 'var(--text-muted)' }}>حذف دائمی‌شده</div>
            <p className="mt-1 text-[20px] font-semibold">{stats.purged.toLocaleString('fa-IR')}</p>
            <p className="mt-1 text-[11px]" style={{ color: 'var(--text-secondary)' }}>فقط با تأیید صریح</p>
          </div>
          <div className="exo-surface rounded-lg border p-4" style={{ borderColor: 'var(--border)' }}>
            <div className="text-[11px]" style={{ color: 'var(--text-muted)' }}>فایل گمشده در سطل</div>
            <p className="mt-1 text-[20px] font-semibold">{stats.missing.toLocaleString('fa-IR')}</p>
            <p className="mt-1 text-[11px]" style={{ color: 'var(--text-secondary)' }}>نیازمند بررسی دستی</p>
          </div>
        </div>

        {notice ? (
          <div
            className={`mb-4 flex items-start justify-between gap-3 rounded-lg border px-3 py-2 text-[12px] ${
              notice.tone === 'ok'
                ? 'border-emerald-400/40 bg-emerald-400/10 text-emerald-100'
                : 'border-rose-400/40 bg-rose-400/10 text-rose-100'
            }`}
          >
            <span className="flex items-start gap-2">
              {notice.tone === 'ok' ? (
                <CheckCircle2 className="mt-0.5 h-4 w-4 shrink-0" />
              ) : (
                <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" />
              )}
              {notice.text}
            </span>
            <button type="button" onClick={() => setNotice(null)} title="بستن">
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
        ) : null}

        {error ? (
          <div className="mb-4 rounded-lg border border-rose-400/40 bg-rose-400/10 px-3 py-2 text-[12px] text-rose-100">
            {error}
          </div>
        ) : null}

        <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
          <div className="flex flex-wrap items-center gap-1.5">
            {(
              [
                ['all', `همه (${stats.total})`],
                ['recoverable', `قابل بازیابی (${stats.recoverable})`],
                ['restored', `بازیابی‌شده (${stats.restored})`],
                ['purged', `حذف دائمی (${stats.purged})`],
                ['missing', `گمشده (${stats.missing})`],
              ] as Array<[FilterKey, string]>
            ).map(([key, label]) => (
              <button
                key={key}
                type="button"
                onClick={() => setFilter(key)}
                className={`rounded-md border px-2.5 py-1 text-[11.5px] transition-colors ${
                  filter === key ? 'border-sky-400/50 bg-sky-400/15 text-sky-100' : 'hover:bg-white/[0.05]'
                }`}
                style={filter === key ? undefined : { borderColor: 'var(--border)', color: 'var(--text-secondary)' }}
              >
                {label}
              </button>
            ))}
          </div>
          {selectedIds.size > 0 ? (
            <div className="flex items-center gap-2">
              <span className="text-[11.5px]" style={{ color: 'var(--text-secondary)' }}>
                {selectedIds.size.toLocaleString('fa-IR')} مورد انتخاب شده
              </span>
              <button
                type="button"
                className="rounded-md border border-rose-400/40 bg-rose-400/10 px-2.5 py-1 text-[11.5px] text-rose-100 hover:bg-rose-400/20"
                onClick={() => {
                  setBulkConfirm(false);
                  setBulkPurgeOpen(true);
                }}
              >
                <Trash2 className="me-1 inline h-3.5 w-3.5" />
                حذف دائمی انتخاب‌شده‌ها
              </button>
              <button
                type="button"
                className="rounded-md px-2 py-1 text-[11.5px] hover:bg-white/[0.06]"
                style={{ color: 'var(--text-secondary)' }}
                onClick={() => setSelectedIds(new Set())}
              >
                لغو انتخاب
              </button>
            </div>
          ) : null}
        </div>

        {loading && items.length === 0 ? (
          <div
            className="rounded-lg border p-8 text-center text-[12px]"
            style={{ background: 'var(--surface)', borderColor: 'var(--border)', color: 'var(--text-muted)' }}
          >
            در حال خواندن سطل بازیافت...
          </div>
        ) : filtered.length === 0 ? (
          <div
            className="flex flex-col items-center rounded-lg border p-10 text-center"
            style={{ background: 'var(--surface)', borderColor: 'var(--border)' }}
          >
            <ShieldCheck className="h-6 w-6" style={{ color: 'var(--text-muted)' }} />
            <p className="mt-2 text-[12px]" style={{ color: 'var(--text-muted)' }}>
              {items.length === 0
                ? 'سطل بازیافت خالی است. فایل‌هایی که EXOBOX در حالت انتقال جابه‌جا کند، ابتدا اینجا نگه داشته می‌شوند.'
                : 'موردی با این فیلتر وجود ندارد.'}
            </p>
          </div>
        ) : (
          <div
            className="overflow-hidden rounded-lg border"
            style={{ background: 'var(--surface)', borderColor: 'var(--border)' }}
          >
            <div className="overflow-x-auto">
              <table className="w-full text-right text-[12px]">
                <thead>
                  <tr
                    className="border-b text-[11px]"
                    style={{ borderColor: 'var(--border)', color: 'var(--text-muted)' }}
                  >
                    <th className="w-9 px-3 py-2.5 font-medium">
                      <input
                        type="checkbox"
                        aria-label="انتخاب همه"
                        checked={
                          selectable.length > 0 &&
                          selectable.every((item) => selectedIds.has(item.id))
                        }
                        onChange={(event) => {
                          if (event.target.checked) {
                            setSelectedIds(new Set(selectable.map((item) => item.id)));
                          } else {
                            setSelectedIds(new Set());
                          }
                        }}
                      />
                    </th>
                    <th className="px-3 py-2.5 font-medium">نام فایل</th>
                    <th className="hidden px-3 py-2.5 font-medium lg:table-cell">مسیر اصلی</th>
                    <th className="hidden px-3 py-2.5 font-medium md:table-cell">هارد اصلی</th>
                    <th className="px-3 py-2.5 font-medium">حجم</th>
                    <th className="hidden px-3 py-2.5 font-medium xl:table-cell">تاریخ حذف</th>
                    <th className="hidden px-3 py-2.5 font-medium lg:table-cell">عملیات</th>
                    <th className="px-3 py-2.5 font-medium">وضعیت</th>
                    <th className="px-3 py-2.5 font-medium">اقدام</th>
                  </tr>
                </thead>
                <tbody>
                  {filtered.map((item) => {
                    const status = statusOf(item);
                    const canSelect = ['recoverable', 'missing'].includes(status);
                    const canRestore = status === 'recoverable';
                    const canPurge = canSelect;
                    return (
                      <tr
                        key={item.id}
                        className="border-b last:border-0"
                        style={{ borderColor: 'var(--border)' }}
                      >
                        <td className="px-3 py-3 align-top">
                          <input
                            type="checkbox"
                            aria-label={`انتخاب ${item.fileName}`}
                            disabled={!canSelect}
                            checked={selectedIds.has(item.id)}
                            onChange={() => toggleSelected(item.id)}
                          />
                        </td>
                        <td className="max-w-[220px] px-3 py-3 align-top">
                          <p className="truncate font-medium" title={item.fileName}>
                            {item.fileName}
                          </p>
                          {item.lastError ? (
                            <p className="mt-1 max-w-[240px] truncate text-[10.5px] text-amber-200" title={item.lastError}>
                              {item.lastError}
                            </p>
                          ) : null}
                        </td>
                        <td
                          className="font-latin hidden max-w-[300px] truncate px-3 py-3 align-top text-[11px] lg:table-cell"
                          style={{ color: 'var(--text-secondary)' }}
                          title={item.originalPath}
                        >
                          {item.originalPath}
                        </td>
                        <td
                          className="font-latin hidden max-w-[160px] truncate px-3 py-3 align-top text-[11px] md:table-cell"
                          style={{ color: 'var(--text-secondary)' }}
                          title={item.originalVolumeId || item.originalDrive}
                        >
                          {item.originalDrive || '—'}
                          {item.originalVolumeId ? (
                            <span className="mt-0.5 block truncate text-[10px]" style={{ color: 'var(--text-muted)' }}>
                              {item.originalVolumeId}
                            </span>
                          ) : null}
                        </td>
                        <td className="font-mono-num whitespace-nowrap px-3 py-3 align-top text-[11px]">
                          {formatBytes(item.sizeBytes)}
                        </td>
                        <td
                          className="font-mono-num hidden whitespace-nowrap px-3 py-3 align-top text-[11px] xl:table-cell"
                          style={{ color: 'var(--text-secondary)' }}
                        >
                          {formatDate(item.deletedAt)}
                        </td>
                        <td className="hidden max-w-[180px] px-3 py-3 align-top text-[11px] lg:table-cell">
                          <span className="block truncate" title={reasonLabel(item)}>
                            {reasonLabel(item)}
                          </span>
                          {item.jobId ? (
                            <span
                              className="font-latin mt-0.5 block truncate text-[10px]"
                              style={{ color: 'var(--text-muted)' }}
                              title={item.jobId}
                            >
                              {item.jobId}
                            </span>
                          ) : null}
                        </td>
                        <td className="whitespace-nowrap px-3 py-3 align-top">
                          <span className={`exo-badge ${STATUS_TONES[status] || 'exo-badge'}`}>
                            {STATUS_LABELS[status] || status}
                          </span>
                        </td>
                        <td className="whitespace-nowrap px-3 py-3 align-top">
                          <div className="flex items-center gap-1">
                            <button
                              type="button"
                              className="rounded p-1.5 hover:bg-white/[0.08]"
                              title="جزئیات"
                              onClick={() => setDetailItem(item)}
                            >
                              <Eye className="h-3.5 w-3.5" />
                            </button>
                            {canRestore ? (
                              <button
                                type="button"
                                className="rounded p-1.5 text-emerald-200 hover:bg-emerald-400/15 disabled:opacity-50"
                                title="بازیابی به مسیر اصلی"
                                disabled={busyId === item.id}
                                onClick={() => void handleRestore(item)}
                              >
                                {busyId === item.id ? (
                                  <Loader2 className="h-3.5 w-3.5 animate-spin" />
                                ) : (
                                  <RotateCcw className="h-3.5 w-3.5" />
                                )}
                              </button>
                            ) : null}
                            {canPurge ? (
                              <button
                                type="button"
                                className="rounded p-1.5 text-rose-200 hover:bg-rose-400/15 disabled:opacity-50"
                                title="حذف دائمی (نیازمند تأیید)"
                                disabled={busyId === item.id}
                                onClick={() => {
                                  setPurgeItem(item);
                                  setPurgeConfirm(false);
                                }}
                              >
                                <Trash2 className="h-3.5 w-3.5" />
                              </button>
                            ) : null}
                          </div>
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          </div>
        )}
      </div>

      {detailItem ? (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4" role="dialog" aria-modal="true">
          <div
            className="exo-scroll max-h-[88vh] w-full max-w-[720px] overflow-y-auto rounded-xl border p-5"
            style={{ background: 'var(--surface)', borderColor: 'var(--border)' }}
          >
            <div className="mb-4 flex items-start justify-between gap-3">
              <div className="min-w-0">
                <h2 className="truncate text-[15px] font-semibold">جزئیات سطل بازیافت</h2>
                <p className="mt-0.5 truncate text-[11.5px]" style={{ color: 'var(--text-secondary)' }}>
                  {detailItem.fileName}
                </p>
              </div>
              <button
                type="button"
                className="rounded-md p-1.5 hover:bg-white/[0.08]"
                title="بستن"
                onClick={() => setDetailItem(null)}
              >
                <X className="h-4 w-4" />
              </button>
            </div>
            <dl className="grid grid-cols-1 gap-x-5 gap-y-2 text-[12px] md:grid-cols-2">
              {(
                [
                  ['نام فایل', detailItem.fileName],
                  ['وضعیت بازیابی', STATUS_LABELS[statusOf(detailItem)] || statusOf(detailItem)],
                  ['مسیر اصلی', detailItem.originalPath],
                  ['هارد اصلی', detailItem.originalDrive || '—'],
                  ['شناسه Volume اصلی', detailItem.originalVolumeId || 'ثبت نشده'],
                  ['مسیر فعلی در سطل', detailItem.trashedPath],
                  ['حجم', formatBytes(detailItem.sizeBytes)],
                  ['SHA-256', detailItem.sha256 || 'ثبت نشده'],
                  ['تاریخ حذف', formatDate(detailItem.deletedAt)],
                  ['تاریخ بازیابی', formatDate(detailItem.restoredAt)],
                  ['تاریخ حذف دائمی', formatDate(detailItem.purgedAt)],
                  ['دلیل حذف', reasonLabel(detailItem)],
                  ['عملیات', detailItem.operation || '—'],
                  ['شناسه کار (Job)', detailItem.jobId || '—'],
                  ['شناسه اثر (Media)', detailItem.mediaId || '—'],
                  ['رکورد ساخته‌شده', formatDate(detailItem.createdAt)],
                  ['فایل اکنون در سطل موجود است', detailItem.filePresent ? 'بله' : 'خیر'],
                  ['آخرین خطا', detailItem.lastError || '—'],
                ] as Array<[string, string]>
              ).map(([label, value]) => (
                <div key={label} className="min-w-0 rounded-md border p-2.5" style={{ borderColor: 'var(--border)' }}>
                  <dt className="text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
                    {label}
                  </dt>
                  <dd className="font-latin mt-1 break-words text-[11.5px]">{value}</dd>
                </div>
              ))}
            </dl>
            <div className="mt-4 flex flex-wrap items-center justify-end gap-2">
              {statusOf(detailItem) === 'recoverable' ? (
                <button
                  type="button"
                  className="exo-btn exo-btn-primary"
                  disabled={busyId === detailItem.id}
                  onClick={() => {
                    const target = detailItem;
                    setDetailItem(null);
                    void handleRestore(target);
                  }}
                >
                  <RotateCcw className="h-3.5 w-3.5" />
                  بازیابی به مسیر اصلی
                </button>
              ) : null}
              <button type="button" className="exo-btn" onClick={() => setDetailItem(null)}>
                بستن
              </button>
            </div>
          </div>
        </div>
      ) : null}

      {purgeItem ? (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4" role="dialog" aria-modal="true">
          <div
            className="w-full max-w-[480px] rounded-xl border p-5"
            style={{ background: 'var(--surface)', borderColor: 'var(--border)' }}
          >
            <div className="flex items-start gap-3">
              <AlertTriangle className="mt-0.5 h-5 w-5 shrink-0 text-rose-300" />
              <div className="min-w-0">
                <h2 className="text-[15px] font-semibold">حذف دائمی</h2>
                <p className="mt-2 text-[12px]" style={{ color: 'var(--text-secondary)' }}>
                  فایل «{purgeItem.fileName}» برای همیشه از سطل بازیافت و دیسک حذف می‌شود. این عمل قابل بازگشت نیست.
                </p>
                <p className="font-latin mt-1 break-words text-[11px]" style={{ color: 'var(--text-muted)' }}>
                  {purgeItem.trashedPath}
                </p>
              </div>
            </div>
            <label className="mt-4 flex items-start gap-2 text-[12px]">
              <input
                type="checkbox"
                checked={purgeConfirm}
                onChange={(event) => setPurgeConfirm(event.target.checked)}
                className="mt-0.5"
              />
              <span>می‌دانم این حذف دائمی است و نمی‌توان آن را بازیابی کرد.</span>
            </label>
            <div className="mt-4 flex items-center justify-end gap-2">
              <button
                type="button"
                className="exo-btn"
                onClick={() => {
                  setPurgeItem(null);
                  setPurgeConfirm(false);
                }}
                disabled={busyId === purgeItem.id}
              >
                انصراف
              </button>
              <button
                type="button"
                className="rounded-md border border-rose-400/50 bg-rose-500/20 px-3 py-1.5 text-[12px] font-medium text-rose-50 hover:bg-rose-500/30 disabled:cursor-not-allowed disabled:opacity-40"
                disabled={!purgeConfirm || busyId === purgeItem.id}
                onClick={() => void handlePurge()}
              >
                {busyId === purgeItem.id ? (
                  <Loader2 className="me-1 inline h-3.5 w-3.5 animate-spin" />
                ) : (
                  <Trash2 className="me-1 inline h-3.5 w-3.5" />
                )}
                حذف دائمی قطعی
              </button>
            </div>
          </div>
        </div>
      ) : null}

      {bulkPurgeOpen ? (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4" role="dialog" aria-modal="true">
          <div
            className="w-full max-w-[500px] rounded-xl border p-5"
            style={{ background: 'var(--surface)', borderColor: 'var(--border)' }}
          >
            <div className="flex items-start gap-3">
              <AlertTriangle className="mt-0.5 h-5 w-5 shrink-0 text-rose-300" />
              <div>
                <h2 className="text-[15px] font-semibold">حذف دائمی گروهی</h2>
                <p className="mt-2 text-[12px]" style={{ color: 'var(--text-secondary)' }}>
                  {selectedIds.size.toLocaleString('fa-IR')} مورد انتخاب‌شده برای همیشه حذف می‌شوند. این عمل قابل بازگشت نیست.
                </p>
              </div>
            </div>
            <label className="mt-4 flex items-start gap-2 text-[12px]">
              <input
                type="checkbox"
                checked={bulkConfirm}
                onChange={(event) => setBulkConfirm(event.target.checked)}
                className="mt-0.5"
              />
              <span>حذف دائمی همه موارد انتخاب‌شده را تأیید می‌کنم.</span>
            </label>
            <div className="mt-4 flex items-center justify-end gap-2">
              <button
                type="button"
                className="exo-btn"
                onClick={() => {
                  setBulkPurgeOpen(false);
                  setBulkConfirm(false);
                }}
                disabled={bulkBusy}
              >
                انصراف
              </button>
              <button
                type="button"
                className="rounded-md border border-rose-400/50 bg-rose-500/20 px-3 py-1.5 text-[12px] font-medium text-rose-50 hover:bg-rose-500/30 disabled:cursor-not-allowed disabled:opacity-40"
                disabled={!bulkConfirm || bulkBusy}
                onClick={() => void handleBulkPurge()}
              >
                {bulkBusy ? (
                  <Loader2 className="me-1 inline h-3.5 w-3.5 animate-spin" />
                ) : (
                  <Trash2 className="me-1 inline h-3.5 w-3.5" />
                )}
                حذف دائمی گروهی
              </button>
            </div>
          </div>
        </div>
      ) : null}
    </div>
  );
}
