import { useMemo, useState } from 'react';
import { Copy, Loader2, X } from 'lucide-react';
import type { MediaItem } from '../types/media';
import { copyMediaToFolder } from '../lib/desktop/api';
import { toDisplayError } from '../lib/desktop/tauri';

function isSeries(item: MediaItem): boolean {
  return (
    item.mediaType === 'series' ||
    (item.mediaType === 'animation' && item.animationFormat === 'series') ||
    (item.seasons?.length ?? 0) > 0
  );
}

function episodePaths(item: MediaItem): Array<{ seasonKey: string; seasonNumber: number; label: string; path: string }> {
  const result: Array<{ seasonKey: string; seasonNumber: number; label: string; path: string }> = [];
  for (const season of item.seasons ?? []) {
    const folderName = season.folderName || `Season ${String(season.seasonNumber).padStart(2, '0')}`;
    const base = season.folderPath || (item.targetFolderPath ? `${item.targetFolderPath}\\${folderName}` : '');
    for (const file of season.episodeFiles ?? []) {
      const path = base ? `${base}\\${file}` : file;
      result.push({
        seasonKey: `s${season.seasonNumber}`,
        seasonNumber: season.seasonNumber,
        label: file,
        path,
      });
    }
  }
  return result;
}

interface CopyMediaModalProps {
  item: MediaItem;
  onClose: () => void;
  onDone?: (copied: number, skipped: number) => void;
}

export function CopyMediaModal({ item, onClose, onDone }: CopyMediaModalProps) {
  const series = isSeries(item);
  const episodes = useMemo(() => (series ? episodePaths(item) : []), [series, item]);
  const seasonNumbers = useMemo(
    () => Array.from(new Set(episodes.map((entry) => entry.seasonNumber))).sort((a, b) => a - b),
    [episodes]
  );
  const [selected, setSelected] = useState<Set<string>>(() => new Set(episodes.map((entry) => entry.path)));
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const toggle = (path: string) => {
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(path)) next.delete(path);
      else next.add(path);
      return next;
    });
  };
  const toggleSeason = (seasonNumber: number) => {
    const paths = episodes.filter((entry) => entry.seasonNumber === seasonNumber).map((entry) => entry.path);
    const allSelected = paths.every((path) => selected.has(path));
    setSelected((prev) => {
      const next = new Set(prev);
      for (const path of paths) {
        if (allSelected) next.delete(path);
        else next.add(path);
      }
      return next;
    });
  };
  const toggleAll = () => {
    setSelected((prev) =>
      prev.size === episodes.length ? new Set<string>() : new Set(episodes.map((entry) => entry.path))
    );
  };

  const runCopy = async () => {
    setBusy(true);
    setError(null);
    try {
      const paths = series && episodes.length > 0 ? Array.from(selected) : undefined;
      if (series && episodes.length > 0 && (!paths || paths.length === 0)) return;
      const report = await copyMediaToFolder(item.id, paths);
      if (report.folder) {
        onDone?.(report.copied.length, report.skipped.length);
        onClose();
      }
    } catch (err) {
      setError(toDisplayError(err, 'کپی فایل ناموفق بود.'));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div
      dir="rtl"
      className="fixed inset-0 z-[80] flex items-center justify-center bg-black/70 p-4 backdrop-blur-sm"
      onClick={() => { if (!busy) onClose(); }}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-label="کپی فیلم"
        className="flex max-h-[85vh] w-full max-w-lg flex-col overflow-hidden rounded-2xl border border-white/10 bg-[#12141a] text-slate-200 shadow-2xl"
        onClick={(event) => event.stopPropagation()}
      >
        <div className="flex shrink-0 items-center justify-between gap-2 border-b border-white/[0.08] px-5 py-3.5">
          <div>
            <h3 className="flex items-center gap-2 text-[14px] font-semibold text-white">
              <Copy className="h-4 w-4" />
              کپی {series ? 'قسمت‌های سریال' : 'فیلم'}
            </h3>
            <p className="mt-0.5 text-[11px]" style={{ color: 'var(--text-muted)' }}>{item.title}</p>
          </div>
          <button type="button" className="exo-btn h-8 py-0 text-[11.5px]" disabled={busy} onClick={onClose}>بستن</button>
        </div>

        <div className="min-h-0 flex-1 overflow-y-auto px-5 py-4 exo-scroll">
          {series ? (
            episodes.length > 0 ? (
              <div className="space-y-2">
                <div className="flex items-center justify-between text-[11.5px]" style={{ color: 'var(--text-secondary)' }}>
                  <span>قسمت‌ها / فصل‌های موردنظر را انتخاب کنید</span>
                  <button type="button" className="exo-btn h-7 py-0 text-[11px]" onClick={toggleAll} disabled={busy}>
                    {selected.size === episodes.length ? 'همه را بردار' : 'همه را انتخاب کن'}
                  </button>
                </div>
                {seasonNumbers.map((seasonNumber) => {
                  const list = episodes.filter((entry) => entry.seasonNumber === seasonNumber);
                  const allSelected = list.every((entry) => selected.has(entry.path));
                  return (
                    <div key={seasonNumber} className="rounded-lg border p-2" style={{ borderColor: 'var(--border)' }}>
                      <label className="flex cursor-pointer items-center gap-2 text-[12px] font-medium">
                        <input
                          type="checkbox"
                          checked={allSelected}
                          onChange={() => toggleSeason(seasonNumber)}
                          disabled={busy}
                        />
                        فصل {seasonNumber.toLocaleString('fa-IR')}
                        <span className="text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
                          ({list.length.toLocaleString('fa-IR')} قسمت)
                        </span>
                      </label>
                      <div className="mt-1 max-h-36 space-y-1 overflow-y-auto ps-6 exo-scroll">
                        {list.map((entry) => (
                          <label key={entry.path} className="flex cursor-pointer items-center gap-2 text-[11.5px]" style={{ color: 'var(--text-secondary)' }}>
                            <input
                              type="checkbox"
                              checked={selected.has(entry.path)}
                              onChange={() => toggle(entry.path)}
                              disabled={busy}
                            />
                            <span className="truncate font-latin" dir="ltr">{entry.label}</span>
                          </label>
                        ))}
                      </div>
                    </div>
                  );
                })}
              </div>
            ) : (
              <p className="text-[12px]" style={{ color: 'var(--text-secondary)' }}>
                فهرست قسمت‌ها برای این سریال ثبت نشده است؛ با تأیید، کل فایل‌های پوشه سریال کپی می‌شوند.
              </p>
            )
          ) : (
            <p className="text-[12px]" style={{ color: 'var(--text-secondary)' }}>
              فایل اصلی این فیلم به پوشه‌ای که انتخاب می‌کنید کپی می‌شود؛ فایل موجود در مقصد بازنویسی نمی‌شود.
            </p>
          )}
          {error ? <p className="mt-3 text-[11.5px] text-rose-300">{error}</p> : null}
        </div>

        <div className="flex shrink-0 items-center justify-between gap-2 border-t border-white/[0.08] px-5 py-3">
          <span className="text-[11px]" style={{ color: 'var(--text-muted)' }}>
            {series && episodes.length > 0
              ? `${selected.size.toLocaleString('fa-IR')} قسمت انتخاب شده`
              : 'پس از تأیید، پوشهٔ مقصد انتخاب می‌شود'}
          </span>
          <button
            type="button"
            className="exo-btn exo-btn-primary h-8 py-0 text-[12px]"
            disabled={busy || (series && episodes.length > 0 && selected.size === 0)}
            onClick={() => void runCopy()}
          >
            {busy ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Copy className="h-3.5 w-3.5" />}
            کپی فایل‌ها
          </button>
        </div>
      </div>
    </div>
  );
}
