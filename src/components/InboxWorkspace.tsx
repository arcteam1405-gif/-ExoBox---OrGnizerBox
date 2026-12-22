import { useEffect, useMemo, useState } from 'react';
import {
  AlertTriangle,
  ArrowRightLeft,
  CheckCircle2,
  FolderPlus,
  HardDrive,
  Inbox,
  Loader2,
  RefreshCw,
  ShieldCheck,
  Trash2,
  X,
} from 'lucide-react';
import type { MediaItem, StorageDrive } from '../types/media';
import type {
  InboxCandidate,
  InboxFolder,
  InboxProgressPayload,
  InboxScanReport,
  InboxTransferResult,
} from '../lib/desktop/types';
import { transferInboxItems } from '../lib/desktop/api';
import { pickDirectory } from '../lib/desktop/media';
import { isDesktop, listenDesktopEvent } from '../lib/desktop/tauri';
import { formatFileSize } from '../utils/mediaScanner';

interface InboxWorkspaceProps {
  folders: InboxFolder[];
  report: InboxScanReport | null;
  scanning: boolean;
  drives: StorageDrive[];
  onFoldersChange: (folders: InboxFolder[]) => void;
  onReportChange: (report: InboxScanReport | null) => void;
  onScan: () => void;
  onRegisterItem: (item: MediaItem) => void;
}

type ProgressMap = Record<string, InboxProgressPayload | undefined>;

function candidateMediaItem(
  candidate: InboxCandidate,
  result: InboxTransferResult,
  driveId: string | null,
  deleteSource: boolean
): MediaItem {
  const seasonPaths = new Map(
    result.seasonPaths.map((entry) => [entry.seasonNumber, entry.folderPath])
  );
  const episodesCount = candidate.seasons.reduce(
    (sum, season) => sum + season.episodes.length,
    0
  );
  const firstEpisode =
    candidate.seasons[0]?.episodes[0]?.targetName ??
    (candidate.kind === 'movie_file'
      ? candidate.sourcePath.split(/[\\/]/).pop() || candidate.title
      : undefined);
  // مسیر واقعی اولین فایل: داخل پوشه فصل، یا مستقیم در پوشه فیلم.
  const firstEpisodeFolder =
    candidate.seasons.length > 0
      ? seasonPaths.get(candidate.seasons[0].seasonNumber) ?? result.destinationPath
      : result.destinationPath;
  const firstEpisodePath = firstEpisode
    ? `${firstEpisodeFolder}${
        firstEpisodeFolder.includes('\\') ? '\\' : '/'
      }${firstEpisode}`
    : undefined;

  return {
    // شناسه پایدار از Rust می‌آید تا رکورد SQLite و UI یکی باشد.
    id: result.itemId,
    mediaType: candidate.mediaType,
    animationFormat: candidate.animationFormat,
    title: candidate.title,
    originalTitle: candidate.title,
    year: candidate.year,
    runtime: null,
    seasonsCount: candidate.seasons.length > 0 ? candidate.seasons.length : null,
    episodesCount: episodesCount > 0 ? episodesCount : null,
    seasons: candidate.seasons.map((season) => ({
      seasonNumber: season.seasonNumber,
      episodeCount: season.episodes.length,
      folderName: season.folderName,
      episodeFiles: season.episodes.map((episode) => episode.targetName),
      folderPath: seasonPaths.get(season.seasonNumber) ?? undefined,
    })),
    director: '',
    cast: [],
    genres: [],
    countries: [],
    overview: candidate.overview ?? '',
    posterUrl: candidate.posterUrl ?? '',
    trailerUrl: candidate.trailerUrl ?? '',
    rating: candidate.rating ?? 0,
    tmdbId: candidate.tmdbId ?? null,
    folderName: candidate.title,
    mediaFiles: {
      primaryFileName: firstEpisode,
      totalSizeBytes: candidate.totalSizeBytes,
      sourcePathHint: deleteSource ? undefined : candidate.sourcePath,
      primaryFilePath: firstEpisodePath,
      posterPath: result.posterPath ?? undefined,
      trailerPath: result.trailerPath ?? undefined,
      metadataPath: result.metadataPath ?? undefined,
      importedAt: Date.now(),
    },
    driveId,
    targetFolderPath: result.destinationPath,
    organizationStatus: 'moved',
    customOrder: 0,
    createdAt: Date.now(),
  };
}

export function InboxWorkspace({
  folders,
  report,
  scanning,
  drives,
  onFoldersChange,
  onReportChange,
  onScan,
  onRegisterItem,
}: InboxWorkspaceProps) {
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [driveOverride, setDriveOverride] = useState<string>('');
  const [deleteSource, setDeleteSource] = useState(true);
  const [transferring, setTransferring] = useState(false);
  const [progress, setProgress] = useState<ProgressMap>({});
  const [messages, setMessages] = useState<string[]>([]);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [addingFolder, setAddingFolder] = useState(false);

  const candidates = report?.candidates ?? [];

  useEffect(() => {
    if (!isDesktop()) return;
    let unlisten: (() => void) | undefined;
    void listenDesktopEvent<InboxProgressPayload>('inbox-progress', (payload) => {
      setProgress((prev) => ({ ...prev, [payload.itemId]: payload }));
    }).then((stop) => {
      unlisten = stop;
    });
    return () => {
      unlisten?.();
    };
  }, []);

  const selectedCandidates = useMemo(
    () => candidates.filter((candidate) => selected.has(candidate.id)),
    [candidates, selected]
  );

  const toggle = (id: string) => {
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const selectAll = () => setSelected(new Set(candidates.map((c) => c.id)));
  const clearSelection = () => setSelected(new Set());

  const handleAddFolder = async () => {
    setAddingFolder(true);
    setErrorMsg(null);
    try {
      const picked = await pickDirectory('انتخاب پوشه دانلود خام / Inbox');
      if (!picked) return;
      if (folders.some((folder) => folder.path.toLowerCase() === picked.toLowerCase())) {
        setErrorMsg('این پوشه قبلاً اضافه شده است.');
        return;
      }
      onFoldersChange([
        ...folders,
        {
          path: picked,
          name: picked.split(/[\\/]/).filter(Boolean).pop() || picked,
        },
      ]);
    } catch (error) {
      setErrorMsg(error instanceof Error ? error.message : 'افزودن پوشه ناموفق بود.');
    } finally {
      setAddingFolder(false);
    }
  };

  const handleConfirmTransfer = async () => {
    if (selectedCandidates.length === 0 || transferring) return;
    setTransferring(true);
    setErrorMsg(null);
    setMessages([]);
    setProgress({});

    try {
      const results = await transferInboxItems(
        selectedCandidates.map((candidate) => ({
          id: candidate.id,
          sourcePath: candidate.sourcePath,
          driveId: driveOverride || null,
          deleteSource,
        }))
      );

      const succeeded = new Set<string>();
      const notes: string[] = [];

      for (const result of results) {
        if (result.ok) {
          succeeded.add(result.itemId);
          const candidate = selectedCandidates.find((entry) => entry.id === result.itemId);
          if (candidate) {
            onRegisterItem(
              candidateMediaItem(
                candidate,
                result,
                driveOverride || candidate.proposedDriveId,
                deleteSource
              )
            );
          }
          notes.push(`${result.title || 'مورد'}: ${result.message}`);
          result.warnings.forEach((warning) => notes.push(`هشدار: ${warning}`));
        } else {
          notes.push(`ناموفق: ${result.message}`);
        }
      }

      setMessages(notes);
      if (report && succeeded.size > 0) {
        onReportChange({
          ...report,
          candidates: report.candidates.filter((entry) => !succeeded.has(entry.id)),
        });
        setSelected(new Set());
      }
    } catch (error) {
      setErrorMsg(
        error instanceof Error ? error.message : 'انتقال موارد انتخاب‌شده ناموفق بود.'
      );
    } finally {
      setTransferring(false);
      setProgress({});
    }
  };

  if (!isDesktop()) {
    return (
      <div className="flex flex-1 items-center justify-center bg-[#0b0c0f] p-8 text-center">
        <div>
          <Inbox className="mx-auto mb-3 h-10 w-10 text-white/25" />
          <p className="text-[14px] font-semibold text-white">
            پوشه‌های خام فقط در نسخه دسکتاپ در دسترس هستند
          </p>
          <p className="mt-1 text-[12.5px] text-white/45">
            اسکن و انتقال بومی فایل‌ها با Rust انجام می‌شود.
          </p>
        </div>
      </div>
    );
  }

  return (
    <div className="flex flex-1 min-h-0 flex-col bg-[#0b0c0f]">
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-white/[0.07] bg-[#151820] px-4 py-3">
        <div className="min-w-0">
          <div className="flex items-center gap-2">
            <Inbox className="h-4 w-4 text-[#0a84ff] shrink-0" />
            <h2 className="text-[13.5px] font-semibold text-white truncate">
              پوشه‌های خام و انتقال با تأیید
            </h2>
          </div>
          <p className="mt-0.5 text-[11.5px] text-white/45">
            هنگام باز شدن برنامه اسکن می‌شود؛ هیچ فایلی بدون تأیید نهایی شما منتقل
            نمی‌شود.
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => void handleAddFolder()}
            disabled={addingFolder}
            className="inline-flex items-center gap-1.5 rounded-lg border border-white/[0.1] bg-white/[0.05] px-3 py-1.5 text-[12px] text-white/85 hover:bg-white/[0.1] disabled:opacity-50"
          >
            <FolderPlus className="h-3.5 w-3.5 text-[#0a84ff]" />
            <span>افزودن پوشه</span>
          </button>
          <button
            type="button"
            onClick={onScan}
            disabled={scanning || folders.length === 0}
            className="inline-flex items-center gap-1.5 rounded-lg bg-[#0a84ff] px-3 py-1.5 text-[12px] font-medium text-white hover:bg-[#2492ff] disabled:opacity-45"
          >
            {scanning ? (
              <Loader2 className="h-3.5 w-3.5 animate-spin" />
            ) : (
              <RefreshCw className="h-3.5 w-3.5" />
            )}
            <span>اسکن پوشه‌ها</span>
          </button>
        </div>
      </div>

      {folders.length > 0 ? (
        <div className="flex flex-wrap items-center gap-1.5 border-b border-white/[0.06] bg-[#101217] px-4 py-2">
          {folders.map((folder) => (
            <span
              key={folder.path}
              className="inline-flex max-w-full items-center gap-1.5 rounded-lg border border-white/[0.09] bg-white/[0.04] px-2 py-1 text-[11.5px] text-white/80"
            >
              <HardDrive className="h-3 w-3 shrink-0 text-white/40" />
              <span dir="ltr" className="font-latin truncate">
                {folder.path}
              </span>
              <button
                type="button"
                onClick={() =>
                  onFoldersChange(folders.filter((entry) => entry.path !== folder.path))
                }
                className="text-white/35 hover:text-rose-300 shrink-0"
                aria-label="حذف پوشه"
              >
                <Trash2 className="h-3 w-3" />
              </button>
            </span>
          ))}
        </div>
      ) : null}

      {errorMsg ? (
        <div className="flex items-start justify-between gap-2 border-b border-rose-500/25 bg-rose-500/10 px-4 py-2.5 text-[11.5px] text-rose-100">
          <p className="leading-relaxed">{errorMsg}</p>
          <button
            type="button"
            onClick={() => setErrorMsg(null)}
            className="text-rose-200/70 hover:text-white shrink-0"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      ) : null}

      {report && report.errors.length > 0 ? (
        <div className="border-b border-amber-500/20 bg-amber-500/[0.07] px-4 py-2 text-[11px] text-amber-100/90">
          {report.errors.slice(0, 3).map((issue) => (
            <p key={issue.path} className="truncate">
              <span dir="ltr" className="font-latin">
                {issue.path}
              </span>
              {' — '}
              {issue.message}
            </p>
          ))}
          {report.errors.length > 3 ? (
            <p className="text-amber-100/60">
              {report.errors.length - 3} مورد دیگر قابل خواندن نبود.
            </p>
          ) : null}
        </div>
      ) : null}

      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-white/[0.06] bg-[#101217] px-4 py-2">
        <div className="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            onClick={selectAll}
            disabled={candidates.length === 0}
            className="rounded-md border border-white/[0.09] bg-white/[0.04] px-2 py-1 text-[11px] text-white/75 hover:bg-white/[0.09] disabled:opacity-40"
          >
            انتخاب همه
          </button>
          <button
            type="button"
            onClick={clearSelection}
            disabled={selected.size === 0}
            className="rounded-md border border-white/[0.09] bg-white/[0.04] px-2 py-1 text-[11px] text-white/75 hover:bg-white/[0.09] disabled:opacity-40"
          >
            پاک کردن انتخاب
          </button>
          <span className="text-[11px] text-white/40">
            {candidates.length} مورد یافت‌شده · {selected.size} انتخاب‌شده
          </span>
        </div>

        <select
          value={driveOverride}
          onChange={(event) => setDriveOverride(event.target.value)}
          className="rounded-lg border border-white/[0.1] bg-[#171920] px-2.5 py-1 text-[11.5px] text-white focus:border-[#0a84ff] focus:outline-none"
        >
          <option value="">هارد مقصد: خودکار</option>
          {drives.map((drive) => (
            <option key={drive.id} value={drive.id}>
              {drive.name}
            </option>
          ))}
        </select>
      </div>

      <div className="flex-1 overflow-y-auto divide-y divide-white/[0.06]">
        {candidates.length === 0 ? (
          <div className="flex flex-col items-center justify-center p-10 text-center">
            <ShieldCheck className="h-9 w-9 text-white/20 mb-2" />
            <p className="text-[13px] font-medium text-white/75">
              مورد جدیدی در پوشه‌های خام پیدا نشد
            </p>
            <p className="mt-1 text-[11.5px] text-white/40">
              فایل یا پوشه فیلم/سریال را داخل پوشه خام بریزید و دوباره اسکن کنید.
            </p>
          </div>
        ) : (
          candidates.map((candidate) => {
            const isSelected = selected.has(candidate.id);
            const itemProgress = progress[candidate.id];
            const seasonSummary =
              candidate.seasons.length > 0
                ? candidate.seasons
                    .map(
                      (season) =>
                        `${season.folderName} (${season.episodes.length} قسمت)`
                    )
                    .join(' · ')
                : `فیلم · ${candidate.filesCount} فایل`;

            return (
              <label
                key={candidate.id}
                className={`flex cursor-pointer items-start gap-3 p-4 transition-colors ${
                  isSelected ? 'bg-[#0a84ff]/[0.06]' : 'hover:bg-white/[0.02]'
                }`}
              >
                <input
                  type="checkbox"
                  checked={isSelected}
                  onChange={() => toggle(candidate.id)}
                  className="mt-0.5 accent-[#0a84ff]"
                />
                {candidate.posterUrl ? (
                  <img
                    src={candidate.posterUrl}
                    alt={candidate.title}
                    loading="lazy"
                    className="h-[74px] w-[50px] shrink-0 rounded-md object-cover ring-1 ring-white/10"
                  />
                ) : (
                  <div className="flex h-[74px] w-[50px] shrink-0 items-center justify-center rounded-md bg-white/[0.05] ring-1 ring-white/[0.08]">
                    <Inbox className="h-4 w-4 text-white/25" />
                  </div>
                )}
                <div className="min-w-0 flex-1 space-y-1.5">
                  <div className="flex flex-wrap items-center gap-2">
                    <h3 className="truncate text-[13.5px] font-semibold text-white">
                      {candidate.title}
                    </h3>
                    {candidate.year ? (
                      <span className="font-mono-num text-[11px] text-white/40">
                        {candidate.year}
                      </span>
                    ) : null}
                    <span className="rounded bg-white/[0.06] px-1.5 py-0.5 text-[10.5px] text-white/60">
                      {candidate.kind === 'series_folder' ? 'سریال' : 'فیلم'}
                    </span>
                    <span className="font-mono-num text-[11px] text-white/40">
                      {formatFileSize(candidate.totalSizeBytes)}
                    </span>
                    {candidate.trailerUrl ? (
                      <span className="rounded bg-rose-500/15 px-1.5 py-0.5 text-[10.5px] text-rose-200">
                        تریلر یوتیوب یافت شد
                      </span>
                    ) : null}
                    {candidate.tmdbId ? (
                      <span className="font-mono-num text-[10.5px] text-white/30">
                        TMDB {candidate.tmdbId}
                      </span>
                    ) : null}
                  </div>

                  <p className="truncate text-[11.5px] text-white/50">{seasonSummary}</p>

                  <p
                    dir="ltr"
                    className="font-latin truncate text-[11.5px] text-white/70"
                  >
                    {candidate.proposedFullPath || 'هارد مقصد تعریف نشده است'}
                  </p>
                  <p className="truncate text-[11px] text-white/35">
                    {candidate.proposedReason}
                  </p>
                  {candidate.overview ? (
                    <p className="line-clamp-2 text-[11px] leading-relaxed text-white/40">
                      {candidate.overview}
                    </p>
                  ) : null}
                  {candidate.enrichmentError ? (
                    <p className="truncate text-[10.5px] text-amber-300/70">
                      TMDb: {candidate.enrichmentError}
                    </p>
                  ) : null}

                  {itemProgress ? (
                    <div className="space-y-1 pt-1">
                      <div className="flex items-center justify-between text-[11px] text-white/60">
                        <span className="truncate">
                          {itemProgress.fileName || itemProgress.message}
                        </span>
                        <span className="font-mono-num">{itemProgress.percent}%</span>
                      </div>
                      <div className="h-1.5 w-full overflow-hidden rounded-full bg-white/[0.08]">
                        <div
                          className="h-full bg-[#0a84ff] transition-all"
                          style={{ width: `${itemProgress.percent}%` }}
                        />
                      </div>
                    </div>
                  ) : null}
                </div>
              </label>
            );
          })
        )}
      </div>

      <div className="border-t border-white/[0.08] bg-[#151820] px-4 py-3 space-y-2">
        {messages.length > 0 ? (
          <div className="max-h-28 overflow-y-auto rounded-lg border border-white/[0.07] bg-[#101217] p-2.5 text-[11.5px] text-white/70 space-y-0.5">
            {messages.map((message, index) => (
              <p key={`${index}-${message.slice(0, 20)}`} className="leading-relaxed">
                {message}
              </p>
            ))}
          </div>
        ) : null}

        <div className="flex flex-wrap items-center justify-between gap-2">
          <label className="inline-flex items-center gap-2 text-[11.5px] text-white/65">
            <input
              type="checkbox"
              checked={deleteSource}
              onChange={(event) => setDeleteSource(event.target.checked)}
              className="accent-[#0a84ff]"
            />
            حذف فایل‌های مبدأ فقط پس از انتقال موفق
          </label>

          <button
            type="button"
            onClick={() => void handleConfirmTransfer()}
            disabled={
              transferring || selectedCandidates.length === 0 || !isDesktop()
            }
            className="inline-flex items-center gap-2 rounded-lg bg-emerald-600 px-4 py-2 text-[12.5px] font-semibold text-white hover:bg-emerald-500 disabled:opacity-45"
          >
            {transferring ? (
              <Loader2 className="h-4 w-4 animate-spin" />
            ) : (
              <ArrowRightLeft className="h-4 w-4" />
            )}
            <span>
              تأیید و انتقال {selectedCandidates.length > 0 ? `(${selectedCandidates.length})` : ''}
            </span>
          </button>
        </div>

        {transferring ? (
          <p className="flex items-center gap-1.5 text-[11px] text-amber-200/80">
            <AlertTriangle className="h-3.5 w-3.5" />
            انتقال در حال انجام است؛ فایل‌های مبدأ تا پایان موفق دست‌نخورده می‌مانند.
          </p>
        ) : (
          <p className="flex items-center gap-1.5 text-[11px] text-white/35">
            <CheckCircle2 className="h-3.5 w-3.5 text-emerald-400/70" />
            انتقال فقط با زدن این دکمه اجرا می‌شود؛ اسکن خودکار هنگام باز شدن برنامه هیچ
            فایلی را جابجا نمی‌کند.
          </p>
        )}
      </div>
    </div>
  );
}
