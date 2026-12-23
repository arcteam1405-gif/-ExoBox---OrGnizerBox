import { useEffect, useMemo, useState } from 'react';
import { History, RefreshCw } from 'lucide-react';
import { listTransferJobs, type TransferJobView } from '../lib/desktop/api';
import { isDesktop } from '../lib/desktop/tauri';

export function TransferHistory() {
  const [jobs, setJobs] = useState<TransferJobView[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const load = () => {
    if (!isDesktop()) return;
    setLoading(true);
    void listTransferJobs()
      .then((rows) => {
        setJobs(rows);
        setError(null);
      })
      .catch((err: unknown) => setError(err instanceof Error ? err.message : 'خواندن تاریخچه ناموفق بود.'))
      .finally(() => setLoading(false));
  };

  useEffect(() => {
    load();
  }, []);

  const history = useMemo(
    () =>
      jobs
        .filter((job) => ['completed', 'failed', 'cancelled', 'skipped'].includes(job.state))
        .sort((a, b) => (b.finishedAt || b.updatedAt) - (a.finishedAt || a.updatedAt)),
    [jobs]
  );

  return (
    <div className="exo-scroll min-h-0 flex-1 overflow-y-auto" style={{ background: 'var(--bg)' }}>
      <div className="mx-auto max-w-[1300px] px-5 py-5 lg:px-7">
        <div className="mb-4 flex items-end justify-between gap-3">
          <div>
            <h1 className="text-[19px] font-semibold">تاریخچه انتقال</h1>
            <p className="mt-1 text-[12px]" style={{ color: 'var(--text-secondary)' }}>
              کارهای پایان‌یافته صف انتقال از موتور واقعی Backend
            </p>
          </div>
          <button type="button" className="exo-btn" onClick={load}>
            <RefreshCw className="h-3.5 w-3.5" />
            به‌روزرسانی
          </button>
        </div>

        {error ? (
          <div className="exo-badge exo-badge-danger mb-3 p-2">{error}</div>
        ) : null}
        {!isDesktop() ? (
          <div className="rounded-lg border p-8 text-center text-[12px]" style={{ background: 'var(--surface)', borderColor: 'var(--border)', color: 'var(--text-muted)' }}>
            تاریخچه انتقال فقط در نسخه دسکتاپ در دسترس است.
          </div>
        ) : loading && history.length === 0 ? (
          <div className="rounded-lg border p-8 text-center text-[12px]" style={{ background: 'var(--surface)', borderColor: 'var(--border)', color: 'var(--text-muted)' }}>
            در حال خواندن تاریخچه...
          </div>
        ) : history.length === 0 ? (
          <div className="flex flex-col items-center rounded-lg border p-10 text-center" style={{ background: 'var(--surface)', borderColor: 'var(--border)' }}>
            <History className="h-6 w-6" style={{ color: 'var(--text-muted)' }} />
            <p className="mt-2 text-[12px]" style={{ color: 'var(--text-muted)' }}>
              هنوز کار انتقال پایان‌یافته‌ای ثبت نشده است.
            </p>
          </div>
        ) : (
          <div className="overflow-hidden rounded-lg border" style={{ background: 'var(--surface)', borderColor: 'var(--border)' }}>
            <table className="w-full text-right text-[12px]">
              <thead>
                <tr className="border-b text-[11px]" style={{ borderColor: 'var(--border)', color: 'var(--text-muted)' }}>
                  <th className="px-4 py-2.5 font-medium">عنوان</th>
                  <th className="px-4 py-2.5 font-medium">وضعیت</th>
                  <th className="hidden px-4 py-2.5 font-medium md:table-cell">مقصد</th>
                  <th className="px-4 py-2.5 text-left font-medium">حجم</th>
                  <th className="px-4 py-2.5 text-left font-medium">تاریخ پایان</th>
                </tr>
              </thead>
              <tbody>
                {history.map((job) => (
                  <tr key={job.id} className="border-b last:border-0" style={{ borderColor: 'var(--border)' }}>
                    <td className="max-w-[240px] truncate px-4 py-3">{job.title || job.mediaId}</td>
                    <td className="px-4 py-3">
                      <span className={`exo-badge ${job.state === 'completed' ? 'exo-badge-success' : job.state === 'failed' ? 'exo-badge-danger' : ''}`}>
                        {job.state}
                      </span>
                    </td>
                    <td className="font-latin hidden max-w-[300px] truncate px-4 py-3 text-[11px] md:table-cell" style={{ color: 'var(--text-secondary)' }}>
                      {job.destinationRoot || '—'}
                    </td>
                    <td className="font-mono-num px-4 py-3 text-left text-[11px]" style={{ color: 'var(--text-secondary)' }}>
                      {job.filesDone}/{job.filesTotal}
                    </td>
                    <td className="font-mono-num px-4 py-3 text-left text-[11px]" style={{ color: 'var(--text-secondary)' }}>
                      {job.finishedAt ? new Date(job.finishedAt).toLocaleDateString('fa-IR') : '—'}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </div>
    </div>
  );
}
