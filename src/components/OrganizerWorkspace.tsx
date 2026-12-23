import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  AlertTriangle,
  CheckCircle2,
  CircleHelp,
  Copy,
  FolderOpen,
  FolderPlus,
  Loader2,
  PlayCircle,
  RefreshCw,
  ScanSearch,
  Search,
  ShieldAlert,
  Trash2,
  X,
} from 'lucide-react';
import {
  enqueueTransferJob,
  getStorageOverview,
  identifyMediaInCatalog,
  identifyOrganizerBatch,
  inspectPaths,
  revealPath,
  scanOrganizerSources,
  startTransferQueue,
  upsertLibraryItem,
  type StorageOverview,
} from '../lib/desktop/api';
import { pickDirectory } from '../lib/desktop/media';
import { toDisplayError } from '../lib/desktop/tauri';
import type {
  OrganizerIdentifyCandidate,
  OrganizerIdentifyResult,
  OrganizerIdentifiedTitle,
  OrganizerScanResult,
  OrganizerScannedFile,
} from '../lib/desktop/types';
import type { MediaItem, RoutingPlan, StorageDrive } from '../types/media';
import { computeRoutingPlan } from '../utils/driveOrganizer';

export type OrganizerSection = 'scan' | 'review' | 'preview';

interface OrganizerWorkspaceProps {
  section: OrganizerSection;
  library: MediaItem[];
  drives: StorageDrive[];
  onSectionChange: (section: OrganizerSection) => void;
  onAddLibraryItems: (items: MediaItem[]) => void;
  onOpenQueue: () => void;
}

type Classification =
  | 'identified'
  | 'multiple_matches'
  | 'unknown'
  | 'needs_review'
  | 'technical_error'
  | 'already_organized';

interface Decision {
  action: 'confirm' | 'reject' | 'ignore';
  title?: OrganizerIdentifiedTitle;
  at: number;
}

interface Entry {
  file: OrganizerScannedFile;
  status: Classification;
  result: OrganizerIdentifyResult | null;
  error: string | null;
  decision: Decision | null;
  chosen: OrganizerIdentifiedTitle | null;
  queuedJobId: string | null;
  queueError: string | null;
}

const SOURCES_KEY = 'exobox_organizer_sources_v1';
const DECISIONS_KEY = 'exobox_organizer_decisions_v1';
const CHUNK_SIZE = 40;
const STATUS_LABELS: Record<Classification, string> = {
  identified: 'شناسایی‌شده',
  multiple_matches: 'چند تطبیق',
  unknown: 'نامشخص',
  needs_review: 'نیازمند بازبینی',
  technical_error: 'خطای فنی',
  already_organized: 'مرتب‌شده',
};
const STATUS_TONES: Record<Classification, string> = {
  identified: 'exo-badge-success',
  multiple_matches: 'exo-badge-warning',
  unknown: 'exo-badge',
  needs_review: 'exo-badge-warning',
  technical_error: 'exo-badge-danger',
  already_organized: 'exo-badge-accent',
};

function normalizePath(value: string): string {
  return value.replace(/\\/g, '/').replace(/\/+$/, '').toLowerCase();
}

function humanBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '۰';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value.toFixed(value >= 100 || unit === 0 ? 0 : 1)} ${units[unit]}`;
}

function hashPath(value: string): string {
  let hash = 2166136261;
  const normalized = normalizePath(value);
  for (let i = 0; i < normalized.length; i += 1) {
    hash ^= normalized.charCodeAt(i);
    hash = Math.imul(hash, 16777619);
  }
  return (hash >>> 0).toString(36);
}

function loadSources(): { roots: string[]; excludes: string[] } {
  try {
    const raw = localStorage.getItem(SOURCES_KEY);
    const parsed = raw ? JSON.parse(raw) : null;
    const roots = Array.isArray(parsed?.roots)
      ? parsed.roots.filter((value: unknown): value is string => typeof value === 'string')
      : [];
    const excludes = Array.isArray(parsed?.excludes)
      ? parsed.excludes.filter((value: unknown): value is string => typeof value === 'string')
      : [];
    return { roots, excludes };
  } catch {
    return { roots: [], excludes: [] };
  }
}

function loadDecisions(): Record<string, Decision> {
  try {
    const raw = localStorage.getItem(DECISIONS_KEY);
    const parsed = raw ? JSON.parse(raw) : null;
    if (parsed && typeof parsed === 'object') return parsed as Record<string, Decision>;
  } catch {
    // ignore broken storage
  }
  return {};
}

function saveDecisions(decisions: Record<string, Decision>): void {
  try {
    localStorage.setItem(DECISIONS_KEY, JSON.stringify(decisions));
  } catch {
    // ignore quota errors
  }
}

function isAlreadyOrganized(file: OrganizerScannedFile, library: MediaItem[]): boolean {
  const target = normalizePath(file.path);
  return library.some((item) => {
    if (item.organizationStatus !== 'moved') return false;
    const candidates = [item.mediaFiles?.primaryFilePath, item.sourcePath, item.targetFolderPath];
    return candidates.some((value) => value && normalizePath(value) === target);
  });
}

function resolveEntry(
  file: OrganizerScannedFile,
  result: OrganizerIdentifyResult | null,
  error: string | null,
  decision: Decision | null,
  library: MediaItem[]
): { status: Classification; chosen: OrganizerIdentifiedTitle | null } {
  if (decision?.action === 'confirm' && decision.title) {
    return { status: 'identified', chosen: decision.title };
  }
  if (error) return { status: 'technical_error', chosen: null };
  if (isAlreadyOrganized(file, library)) return { status: 'already_organized', chosen: null };
  if (!result) return { status: 'technical_error', chosen: null };
  if (result.state === 'matched' && result.title) {
    return { status: 'identified', chosen: result.title };
  }
  if (result.state === 'needs_review') {
    return {
      status: result.candidates.length > 1 ? 'multiple_matches' : 'needs_review',
      chosen: null,
    };
  }
  if (result.state === 'unmatched') return { status: 'unknown', chosen: null };
  return { status: 'technical_error', chosen: null };
}

function candidateTitle(candidate: OrganizerIdentifyCandidate): OrganizerIdentifiedTitle {
  return {
    id: candidate.titleId,
    kind: candidate.kind,
    titleFa: candidate.titleFa,
    titleEn: candidate.titleEn,
    aka: [],
    year: candidate.year,
    imdbId: null,
    tmdbId: null,
    genres: [],
    countries: [],
    imdbRating: null,
    synopsisShort: '',
    posterPath: null,
    hasDub: false,
    hasHardsub: false,
    hasSub: false,
    latestSeason: null,
    latestEpisode: null,
    seasons: [],
  };
}

function buildMediaItem(entry: Entry, driveId: string | null, order: number): MediaItem | null {
  const title = entry.chosen;
  if (!title) return null;
  const isSeries = title.kind === 'series';
  return {
    id: `org-${hashPath(entry.file.path)}`,
    mediaType: isSeries ? 'series' : 'movie',
    title: title.titleFa || title.titleEn || entry.file.fileName,
    originalTitle: title.titleEn || title.titleFa || undefined,
    year: title.year ?? null,
    rating: title.imdbRating ?? 0,
    director: '',
    cast: [],
    genres: title.genres,
    countries: title.countries,
    overview: title.synopsisShort || '',
    posterUrl: '',
    trailerUrl: '',
    folderName: entry.file.fileName,
    mediaFiles: {
      primaryFileName: entry.file.fileName,
      totalSizeBytes: entry.file.sizeBytes,
      format: entry.file.fileName.split('.').pop()?.toLowerCase(),
      sourcePathHint: entry.file.path,
      posterPath: title.posterPath || undefined,
    },
    sourcePath: entry.file.path,
    driveId,
    organizationStatus: 'ready',
    customOrder: order,
    createdAt: Date.now(),
  };
}

function dirNameOf(path: string): string {
  const normalized = path.replace(/\\/g, '/');
  const index = normalized.lastIndexOf('/');
  return index > 0 ? normalized.slice(0, index) : normalized;
}

export function OrganizerWorkspace({
  section,
  library,
  drives,
  onSectionChange,
  onAddLibraryItems,
  onOpenQueue,
}: OrganizerWorkspaceProps) {
  const initialSources = useMemo(loadSources, []);
  const [roots, setRoots] = useState<string[]>(initialSources.roots);
  const [excludes, setExcludes] = useState<string[]>(initialSources.excludes);
  const [entries, setEntries] = useState<Entry[]>([]);
  const [scanning, setScanning] = useState(false);
  const [progress, setProgress] = useState({ done: 0, total: 0 });
  const [scanInfo, setScanInfo] = useState<OrganizerScanResult | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [query, setQuery] = useState('');
  const [statusFilter, setStatusFilter] = useState<'all' | Classification>('all');
  const [manualQueries, setManualQueries] = useState<Record<string, string>>({});
  const [busyPath, setBusyPath] = useState<string | null>(null);
  const [expandedPath, setExpandedPath] = useState<string | null>(null);
  const [selectedDriveId, setSelectedDriveId] = useState('');
  const [deleteSource, setDeleteSource] = useState(false);
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [executing, setExecuting] = useState(false);
  const [execResult, setExecResult] = useState<{ ok: number; failed: number } | null>(null);
  const [overview, setOverview] = useState<StorageOverview | null>(null);
  const [destStatus, setDestStatus] = useState<Record<string, boolean>>({});
  const [checkingDest, setCheckingDest] = useState(false);

  const cancelRef = useRef(false);
  const decisionsRef = useRef<Record<string, Decision>>(loadDecisions());
  const libraryRef = useRef(library);
  libraryRef.current = library;

  useEffect(() => {
    try {
      localStorage.setItem(SOURCES_KEY, JSON.stringify({ roots, excludes }));
    } catch {
      // ignore quota errors
    }
  }, [roots, excludes]);

  const refreshOverview = useCallback(() => {
    void getStorageOverview()
      .then((value) => setOverview(value))
      .catch(() => setOverview(null));
  }, []);

  useEffect(() => {
    if (section === 'preview') refreshOverview();
  }, [section, refreshOverview]);

  const updateDecision = (entryPath: string, decision: Decision) => {
    decisionsRef.current[normalizePath(entryPath)] = decision;
    saveDecisions(decisionsRef.current);
    setEntries((prev) =>
      prev.map((entry) =>
        entry.file.path === entryPath
          ? {
              ...entry,
              decision,
              ...resolveEntry(entry.file, entry.result, entry.error, decision, libraryRef.current),
            }
          : entry
      )
    );
  };

  const clearDecision = (entryPath: string) => {
    delete decisionsRef.current[normalizePath(entryPath)];
    saveDecisions(decisionsRef.current);
    setEntries((prev) =>
      prev.map((entry) =>
        entry.file.path === entryPath
          ? {
              ...entry,
              decision: null,
              ...resolveEntry(entry.file, entry.result, entry.error, null, libraryRef.current),
            }
          : entry
      )
    );
  };

  const addRoot = async () => {
    const picked = await pickDirectory('انتخاب پوشه منبع برای اسکن');
    if (!picked) return;
    setRoots((prev) => (prev.some((p) => normalizePath(p) === normalizePath(picked)) ? prev : [...prev, picked]));
  };

  const addExclude = async () => {
    const picked = await pickDirectory('انتخاب پوشه استثنا');
    if (!picked) return;
    setExcludes((prev) => (prev.some((p) => normalizePath(p) === normalizePath(picked)) ? prev : [...prev, picked]));
  };

  const handleScan = async () => {
    if (roots.length === 0) {
      setNotice('ابتدا دست‌کم یک پوشه منبع انتخاب کنید.');
      return;
    }
    setScanning(true);
    cancelRef.current = false;
    setNotice(null);
    setExecResult(null);
    setEntries([]);
    setScanInfo(null);
    setProgress({ done: 0, total: 0 });
    try {
      const scan = await scanOrganizerSources(roots, excludes);
      setScanInfo(scan);
      const base: Entry[] = scan.files.map((file) => ({
        file,
        status: 'technical_error',
        result: null,
        error: null,
        decision: decisionsRef.current[normalizePath(file.path)] ?? null,
        chosen: null,
        queuedJobId: null,
        queueError: null,
      }));
      setEntries(base);
      setProgress({ done: 0, total: base.length });
      if (base.length === 0) {
        setNotice(scan.errors[0] || 'فایل ویدیویی در مسیرهای انتخاب‌شده پیدا نشد.');
        return;
      }
      let catalogMessage = '';
      for (let offset = 0; offset < scan.files.length; offset += CHUNK_SIZE) {
        if (cancelRef.current) break;
        const chunk = scan.files.slice(offset, offset + CHUNK_SIZE);
        const outcome = await identifyOrganizerBatch(
          chunk.map((file) => ({ path: file.path, fileName: file.fileName }))
        );
        catalogMessage = outcome.catalogAvailable ? '' : outcome.message;
        const byPath = new Map(outcome.items.map((item) => [item.path, item]));
        setEntries((prev) =>
          prev.map((entry) => {
            const found = byPath.get(entry.file.path);
            if (!found) return entry;
            return {
              ...entry,
              result: found.result,
              error: found.error,
              ...resolveEntry(
                entry.file,
                found.result,
                found.error,
                entry.decision,
                libraryRef.current
              ),
            };
          })
        );
        setProgress({ done: Math.min(offset + CHUNK_SIZE, scan.files.length), total: scan.files.length });
      }
      if (catalogMessage) setNotice(catalogMessage);
      if (cancelRef.current) setNotice('شناسایی متوقف شد؛ موارد انجام‌شده حفظ شدند.');
    } catch (error) {
      setNotice(toDisplayError(error, 'اسکن پوشه‌ها ناموفق بود.'));
    } finally {
      setScanning(false);
    }
  };

  const confirmCandidate = async (entryPath: string, candidate: OrganizerIdentifyCandidate) => {
    setBusyPath(entryPath);
    let title = candidateTitle(candidate);
    try {
      const full = await identifyMediaInCatalog({
        title: candidate.titleEn || candidate.titleFa,
        year: candidate.year,
        kind: candidate.kind,
      });
      if (full?.title && full.title.id === candidate.titleId) title = full.title;
    } catch {
      // keep candidate fallback
    } finally {
      setBusyPath(null);
    }
    updateDecision(entryPath, { action: 'confirm', title, at: Date.now() });
  };

  const retryEntry = async (entry: Entry) => {
    setBusyPath(entry.file.path);
    try {
      const outcome = await identifyOrganizerBatch([
        { path: entry.file.path, fileName: entry.file.fileName },
      ]);
      const found = outcome.items[0];
      setEntries((prev) =>
        prev.map((item) => {
          if (item.file.path !== entry.file.path) return item;
          const result = found?.result ?? item.result;
          const error = found?.error ?? (found?.result ? null : item.error);
          return {
            ...item,
            result,
            error,
            ...resolveEntry(item.file, result, error, item.decision, libraryRef.current),
          };
        })
      );
      if (!outcome.catalogAvailable && outcome.message) setNotice(outcome.message);
    } catch (error) {
      setNotice(toDisplayError(error, 'شناسایی مجدد ناموفق بود.'));
    } finally {
      setBusyPath(null);
    }
  };

  const manualSearch = async (entry: Entry) => {
    const text = (manualQueries[entry.file.path] || '').trim();
    if (!text) return;
    setBusyPath(entry.file.path);
    try {
      const result = await identifyMediaInCatalog({ rawName: entry.file.fileName, title: text });
      if (!result) return;
      setEntries((prev) =>
        prev.map((item) => {
          if (item.file.path !== entry.file.path) return item;
          const decision = item.decision?.action === 'confirm' ? null : item.decision;
          if (item.decision?.action === 'confirm') {
            delete decisionsRef.current[normalizePath(item.file.path)];
            saveDecisions(decisionsRef.current);
          }
          return {
            ...item,
            result,
            error: null,
            decision,
            ...resolveEntry(item.file, result, null, decision, libraryRef.current),
          };
        })
      );
    } catch (error) {
      setNotice(toDisplayError(error, 'جستجوی دستی ناموفق بود.'));
    } finally {
      setBusyPath(null);
    }
  };

  const counts = useMemo(() => {
    const base: Record<Classification, number> = {
      identified: 0,
      multiple_matches: 0,
      unknown: 0,
      needs_review: 0,
      technical_error: 0,
      already_organized: 0,
    };
    for (const entry of entries) base[entry.status] += 1;
    return base;
  }, [entries]);

  const filteredEntries = useMemo(() => {
    const q = query.trim().toLowerCase();
    return entries.filter((entry) => {
      if (statusFilter !== 'all' && entry.status !== statusFilter) return false;
      if (q && !entry.file.fileName.toLowerCase().includes(q) && !entry.file.path.toLowerCase().includes(q)) {
        return false;
      }
      return true;
    });
  }, [entries, query, statusFilter]);

  const reviewEntries = useMemo(
    () =>
      entries.filter(
        (entry) =>
          entry.decision?.action !== 'ignore' &&
          entry.decision?.action !== 'confirm' &&
          ['multiple_matches', 'needs_review', 'unknown', 'technical_error'].includes(entry.status)
      ),
    [entries]
  );

  const identifiedEntries = useMemo(
    () => entries.filter((entry) => entry.status === 'identified' && entry.chosen),
    [entries]
  );

  const previewRows = useMemo(() => {
    return identifiedEntries
      .map((entry, index) => {
        const item = buildMediaItem(entry, selectedDriveId || null, index);
        if (!item) return null;
        const plan = computeRoutingPlan(item, drives);
        const separator = plan.fullDisplayPath.includes('\\') ? '\\' : '/';
        const destinationFolder = plan.fullDisplayPath;
        const destinationFile = destinationFolder ? `${destinationFolder.replace(/[\\/]+$/, '')}${separator}${entry.file.fileName}` : '';
        return { entry, item, plan, destinationFile };
      })
      .filter((row): row is NonNullable<typeof row> => row !== null);
  }, [identifiedEntries, drives, selectedDriveId]);

  const pendingRows = previewRows.filter((row) => !row.entry.queuedJobId);
  const totalPendingBytes = pendingRows.reduce((sum, row) => sum + row.entry.file.sizeBytes, 0);
  const reviewCount = entries.filter(
    (entry) =>
      ['multiple_matches', 'needs_review', 'technical_error'].includes(entry.status) &&
      entry.decision?.action !== 'ignore' &&
      entry.decision?.action !== 'confirm'
  ).length;

  const checkDestinations = async () => {
    if (previewRows.length === 0) return;
    setCheckingDest(true);
    try {
      const folders = Array.from(new Set(previewRows.map((row) => row.plan.fullDisplayPath).filter(Boolean)));
      const statuses = await inspectPaths(folders);
      const next: Record<string, boolean> = {};
      for (const status of statuses) next[status.path] = Boolean(status.exists);
      setDestStatus(next);
    } catch (error) {
      setNotice(toDisplayError(error, 'بررسی مقصد ناموفق بود.'));
    } finally {
      setCheckingDest(false);
    }
  };

  const warningsFor = (row: { plan: RoutingPlan; entry: Entry; item: MediaItem }): string[] => {
    const warnings: string[] = [];
    const driveId = row.plan.drive?.id;
    if (!driveId) {
      warnings.push(row.plan.reason || 'هارد مقصد مشخص نیست.');
    } else if (overview) {
      const drive = overview.drives.find((item) => item.driveId === driveId);
      if (drive) {
        if (!drive.online) warnings.push('هارد مقصد در دسترس نیست (آفلاین).');
        if (drive.allocatableBytes > 0 && drive.allocatableBytes < row.entry.file.sizeBytes) {
          warnings.push('فضای قابل تخصیص هارد برای این فایل کافی نیست.');
        }
      }
    }
    if (destStatus[row.plan.fullDisplayPath]) {
      warnings.push('پوشه مقصد از قبل وجود دارد؛ فایل‌ها با تأیید موتور انتقال در آن قرار می‌گیرند.');
    }
    return warnings;
  };

  const handleExecute = async () => {
    if (pendingRows.length === 0) return;
    setExecuting(true);
    setConfirmOpen(false);
    setExecResult(null);
    let ok = 0;
    let failed = 0;
    const addedItems: MediaItem[] = [];
    try {
      for (const row of pendingRows) {
        const drive = row.plan.drive;
        if (!drive) {
          setEntries((prev) =>
            prev.map((entry) =>
              entry.file.path === row.entry.file.path
                ? { ...entry, queueError: row.plan.reason || 'هارد مقصد مشخص نیست.' }
                : entry
            )
          );
          failed += 1;
          continue;
        }
        try {
          const item: MediaItem = {
            ...row.item,
            driveId: drive.id,
            targetFolderPath: row.plan.fullDisplayPath,
            organizationStatus: 'ready',
          };
          await upsertLibraryItem(item);
          const job = await enqueueTransferJob({
            mediaId: item.id,
            driveId: drive.id,
            deleteSource,
            sourcePath: row.entry.file.path,
            priority: 0,
          });
          setEntries((prev) =>
            prev.map((entry) =>
              entry.file.path === row.entry.file.path
                ? { ...entry, queuedJobId: job.id, queueError: null }
                : entry
            )
          );
          addedItems.push(item);
          ok += 1;
        } catch (error) {
          const message = toDisplayError(error, 'افزودن به صف انتقال ناموفق بود.');
          setEntries((prev) =>
            prev.map((entry) =>
              entry.file.path === row.entry.file.path
                ? { ...entry, queueError: message }
                : entry
            )
          );
          failed += 1;
        }
      }
      if (ok > 0) {
        await startTransferQueue();
        onAddLibraryItems(addedItems);
      }
    } catch (error) {
      setNotice(toDisplayError(error, 'اجرای سازمان‌دهی ناموفق بود.'));
    } finally {
      setExecuting(false);
      setExecResult({ ok, failed });
    }
  };

  const sections: Array<{ id: OrganizerSection; label: string; count: number; icon: typeof ScanSearch }> = [
    { id: 'scan', label: 'اسکن و شناسایی', count: entries.length, icon: ScanSearch },
    { id: 'review', label: 'بازبینی تطبیق‌ها', count: reviewCount, icon: CircleHelp },
    { id: 'preview', label: 'پیش‌نمایش و اجرا', count: pendingRows.length, icon: PlayCircle },
  ];

  return (
    <div className="exo-scroll min-h-0 flex-1 overflow-y-auto" style={{ background: 'var(--bg)' }}>
      <div className="mx-auto max-w-[1300px] px-5 py-5 lg:px-7">
        <div className="mb-4 flex flex-wrap items-end justify-between gap-3">
          <div>
            <h1 className="text-[19px] font-semibold">سازمان‌دهنده هوشمند</h1>
            <p className="mt-1 text-[12px]" style={{ color: 'var(--text-secondary)' }}>
              اسکن فقط‌خواندنی، شناسایی از کاتالوگ آفلاین، بازبینی دستی و اجرای امن با موتور انتقال
            </p>
          </div>
          <div className="flex flex-wrap items-center gap-1.5">
            {sections.map((tab) => {
              const Icon = tab.icon;
              const active = section === tab.id;
              return (
                <button
                  key={tab.id}
                  type="button"
                  onClick={() => onSectionChange(tab.id)}
                  className="exo-btn"
                  style={
                    active
                      ? { background: 'var(--accent-soft)', color: 'var(--text)', borderColor: 'rgba(41,151,213,0.32)' }
                      : undefined
                  }
                >
                  <Icon className="h-3.5 w-3.5" />
                  {tab.label}
                  <span className="font-mono-num text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
                    {tab.count}
                  </span>
                </button>
              );
            })}
          </div>
        </div>

        {notice ? (
          <div className="mb-3 flex items-start justify-between gap-3 rounded-lg border border-amber-500/25 bg-amber-500/10 px-3 py-2 text-[12px] text-amber-100">
            <span className="min-w-0 leading-relaxed">{notice}</span>
            <button type="button" onClick={() => setNotice(null)} className="shrink-0 rounded p-0.5 hover:bg-white/10">
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
        ) : null}

        {section === 'scan' ? (
          <div className="space-y-4">
            <div className="exo-surface p-4">
              <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
                <div>
                  <h2 className="text-[13.5px] font-semibold">۱. انتخاب منابع</h2>
                  <p className="mt-0.5 text-[11.5px]" style={{ color: 'var(--text-muted)' }}>
                    اسکن هیچ فایلی را تغییر، جابه‌جا یا حذف نمی‌کند.
                  </p>
                </div>
                <div className="flex flex-wrap gap-1.5">
                  <button type="button" className="exo-btn" onClick={() => void addRoot()}>
                    <FolderPlus className="h-3.5 w-3.5" />
                    افزودن پوشه منبع
                  </button>
                  <button type="button" className="exo-btn" onClick={() => void addExclude()}>
                    <FolderOpen className="h-3.5 w-3.5" />
                    افزودن پوشه استثنا
                  </button>
                </div>
              </div>

              <div className="grid gap-3 md:grid-cols-2">
                <div>
                  <p className="exo-section-label mb-1.5">پوشه‌های منبع ({roots.length})</p>
                  {roots.length === 0 ? (
                    <p className="rounded-md border border-dashed px-3 py-3 text-[11.5px]" style={{ borderColor: 'var(--border)', color: 'var(--text-muted)' }}>
                      هنوز پوشه‌ای انتخاب نشده است.
                    </p>
                  ) : (
                    <ul className="space-y-1">
                      {roots.map((root) => (
                        <li key={root} className="flex items-center justify-between gap-2 rounded-md px-2.5 py-1.5 text-[11.5px]" style={{ background: 'var(--elevated)' }}>
                          <span className="min-w-0 break-all" dir="ltr">{root}</span>
                          <button type="button" onClick={() => setRoots((prev) => prev.filter((item) => item !== root))} className="shrink-0 rounded p-1 hover:bg-white/10" title="حذف">
                            <Trash2 className="h-3.5 w-3.5" />
                          </button>
                        </li>
                      ))}
                    </ul>
                  )}
                </div>
                <div>
                  <p className="exo-section-label mb-1.5">پوشه‌های استثنا ({excludes.length})</p>
                  {excludes.length === 0 ? (
                    <p className="rounded-md border border-dashed px-3 py-3 text-[11.5px]" style={{ borderColor: 'var(--border)', color: 'var(--text-muted)' }}>
                      پوشه‌ای مستثنا نشده است.
                    </p>
                  ) : (
                    <ul className="space-y-1">
                      {excludes.map((item) => (
                        <li key={item} className="flex items-center justify-between gap-2 rounded-md px-2.5 py-1.5 text-[11.5px]" style={{ background: 'var(--elevated)' }}>
                          <span className="min-w-0 break-all" dir="ltr">{item}</span>
                          <button type="button" onClick={() => setExcludes((prev) => prev.filter((value) => value !== item))} className="shrink-0 rounded p-1 hover:bg-white/10" title="حذف">
                            <Trash2 className="h-3.5 w-3.5" />
                          </button>
                        </li>
                      ))}
                    </ul>
                  )}
                </div>
              </div>

              <div className="mt-3 flex flex-wrap items-center gap-2">
                <button
                  type="button"
                  className="exo-btn exo-btn-primary"
                  onClick={() => void handleScan()}
                  disabled={scanning || roots.length === 0}
                >
                  {scanning ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <ScanSearch className="h-3.5 w-3.5" />}
                  {scanning ? 'در حال اسکن و شناسایی...' : 'شروع اسکن و شناسایی'}
                </button>
                {scanning ? (
                  <button
                    type="button"
                    className="exo-btn"
                    onClick={() => {
                      cancelRef.current = true;
                    }}
                  >
                    توقف
                  </button>
                ) : null}
                {progress.total > 0 ? (
                  <span className="font-mono-num text-[11.5px]" style={{ color: 'var(--text-secondary)' }}>
                    {progress.done.toLocaleString('fa-IR')} از {progress.total.toLocaleString('fa-IR')} فایل
                  </span>
                ) : null}
              </div>
              {progress.total > 0 ? (
                <div className="mt-2 h-1.5 overflow-hidden rounded-full" style={{ background: 'var(--border)' }}>
                  <div
                    className="h-full rounded-full transition-[width]"
                    style={{ width: `${Math.round((progress.done / Math.max(1, progress.total)) * 100)}%`, background: 'var(--accent)' }}
                  />
                </div>
              ) : null}
              {scanInfo ? (
                <div className="mt-3 flex flex-wrap gap-x-4 gap-y-1 text-[11.5px]" style={{ color: 'var(--text-muted)' }}>
                  <span>فایل ویدیویی: {scanInfo.files.length.toLocaleString('fa-IR')}</span>
                  <span>نادیده (تریلر/نمونه/غیرویدیو): {scanInfo.skippedOther.toLocaleString('fa-IR')}</span>
                  <span>مستثنا: {scanInfo.skippedExcluded.toLocaleString('fa-IR')}</span>
                  {scanInfo.truncated ? <span style={{ color: 'var(--warning)' }}>سقف ۲۰٬۰۰۰ فایل رسید؛ اسکن متوقف شد.</span> : null}
                  {scanInfo.errors.map((error) => (
                    <span key={error} style={{ color: 'var(--danger)' }}>{error}</span>
                  ))}
                </div>
              ) : null}
            </div>

            {entries.length > 0 ? (
              <div className="exo-surface overflow-hidden">
                <div className="flex flex-wrap items-center justify-between gap-2 border-b p-3" style={{ borderColor: 'var(--border)' }}>
                  <div className="flex flex-wrap items-center gap-1.5">
                    <button
                      type="button"
                      className="exo-btn"
                      style={statusFilter === 'all' ? { background: 'var(--accent-soft)', color: 'var(--text)' } : undefined}
                      onClick={() => setStatusFilter('all')}
                    >
                      همه <span className="font-mono-num">{entries.length}</span>
                    </button>
                    {(Object.keys(STATUS_LABELS) as Classification[]).map((status) =>
                      counts[status] > 0 ? (
                        <button
                          key={status}
                          type="button"
                          className="exo-btn"
                          style={statusFilter === status ? { background: 'var(--accent-soft)', color: 'var(--text)' } : undefined}
                          onClick={() => setStatusFilter(status)}
                        >
                          {STATUS_LABELS[status]} <span className="font-mono-num">{counts[status]}</span>
                        </button>
                      ) : null
                    )}
                  </div>
                  <div className="exo-input flex h-8 w-[240px] items-center gap-2 px-2.5">
                    <Search className="h-3.5 w-3.5 shrink-0" style={{ color: 'var(--text-muted)' }} />
                    <input
                      value={query}
                      onChange={(event) => setQuery(event.target.value)}
                      placeholder="جستجو در نام یا مسیر فایل..."
                      className="w-full bg-transparent text-[12px] outline-none"
                      style={{ color: 'var(--text)' }}
                    />
                  </div>
                </div>
                <div className="max-h-[56vh] overflow-y-auto exo-scroll">
                  {filteredEntries.slice(0, 600).map((entry) => (
                    <button
                      key={entry.file.path}
                      type="button"
                      onClick={() => {
                        if (['multiple_matches', 'needs_review', 'unknown', 'technical_error'].includes(entry.status)) {
                          setExpandedPath(entry.file.path);
                          onSectionChange('review');
                        }
                      }}
                      className="flex w-full items-center gap-3 border-b px-3 py-2 text-right transition-colors hover:bg-white/[0.03]"
                      style={{ borderColor: 'var(--border)' }}
                    >
                      <span className="min-w-0 flex-1">
                        <span className="block truncate text-[12.5px] font-medium" dir="ltr">{entry.file.fileName}</span>
                        <span className="block truncate text-[10.5px]" style={{ color: 'var(--text-muted)' }} dir="ltr">
                          {dirNameOf(entry.file.path)}
                        </span>
                      </span>
                      {entry.chosen ? (
                        <span className="hidden max-w-[260px] truncate text-[11.5px] sm:block" style={{ color: 'var(--text-secondary)' }}>
                          {entry.chosen.titleFa || entry.chosen.titleEn}
                          {entry.chosen.year ? ` (${entry.chosen.year})` : ''}
                        </span>
                      ) : null}
                      <span className="font-mono-num hidden w-[74px] shrink-0 text-left text-[10.5px] md:block" style={{ color: 'var(--text-muted)' }}>
                        {humanBytes(entry.file.sizeBytes)}
                      </span>
                      <span className={`exo-badge shrink-0 ${STATUS_TONES[entry.status]}`}>{STATUS_LABELS[entry.status]}</span>
                    </button>
                  ))}
                  {filteredEntries.length > 600 ? (
                    <p className="px-3 py-2 text-[11px]" style={{ color: 'var(--text-muted)' }}>
                      نمایش ۶۰۰ مورد از {filteredEntries.length.toLocaleString('fa-IR')} مورد؛ از جستجو یا فیلتر وضعیت استفاده کنید.
                    </p>
                  ) : null}
                </div>
              </div>
            ) : (
              <div className="exo-surface p-6 text-center text-[12.5px]" style={{ color: 'var(--text-secondary)' }}>
                برای شروع، یک پوشه منبع انتخاب کنید و «شروع اسکن و شناسایی» را بزنید.
              </div>
            )}
          </div>
        ) : null}

        {section === 'review' ? (
          <div className="space-y-3">
            <div className="exo-surface p-3 text-[12px]" style={{ color: 'var(--text-secondary)' }}>
              مواردی که شناسایی قطعی نیستند در این بخش می‌آیند. هیچ عنوانی بدون تأیید شما ثبت نمی‌شود.
              {' '}موارد باز ({reviewEntries.length.toLocaleString('fa-IR')})
            </div>
            {reviewEntries.length === 0 ? (
              <div className="exo-surface p-6 text-center text-[12.5px]" style={{ color: 'var(--text-secondary)' }}>
                موردی برای بازبینی نیست.
              </div>
            ) : (
              reviewEntries.map((entry) => {
                const open = expandedPath === entry.file.path;
                const busy = busyPath === entry.file.path;
                const candidates = entry.result?.candidates ?? [];
                const confidence = entry.result?.confidence ?? 0;
                return (
                  <div key={entry.file.path} className="exo-surface p-3">
                    <button
                      type="button"
                      onClick={() => setExpandedPath(open ? null : entry.file.path)}
                      className="flex w-full items-center gap-3 text-right"
                    >
                      <span className="min-w-0 flex-1">
                        <span className="block truncate text-[12.5px] font-medium" dir="ltr">{entry.file.fileName}</span>
                        <span className="block truncate text-[10.5px]" style={{ color: 'var(--text-muted)' }} dir="ltr">
                          {entry.file.path}
                        </span>
                      </span>
                      <span className={`exo-badge shrink-0 ${STATUS_TONES[entry.status]}`}>{STATUS_LABELS[entry.status]}</span>
                    </button>

                    <div className="mt-2 flex flex-wrap items-center gap-2 text-[11px]" style={{ color: 'var(--text-muted)' }}>
                      {entry.error ? <span style={{ color: 'var(--danger)' }}>{entry.error}</span> : null}
                      {entry.result?.reason ? <span>{entry.result.reason}</span> : null}
                      {entry.result ? <span className="font-mono-num">اطمینان: {confidence.toFixed(2)}</span> : null}
                      {entry.result?.parsedTitle ? <span dir="ltr">عنوان استخراج‌شده: {entry.result.parsedTitle}</span> : null}
                      {entry.result?.parsedYear ? <span className="font-mono-num">{entry.result.parsedYear}</span> : null}
                      {entry.decision?.action === 'reject' ? <span style={{ color: 'var(--warning)' }}>ردشده توسط شما</span> : null}
                    </div>

                    {open ? (
                      <div className="mt-3 space-y-3">
                        {candidates.length > 0 ? (
                          <div className="space-y-1.5">
                            {candidates.map((candidate) => (
                              <div
                                key={candidate.titleId}
                                className="flex flex-wrap items-center justify-between gap-2 rounded-md px-2.5 py-2"
                                style={{ background: 'var(--elevated)' }}
                              >
                                <div className="min-w-0">
                                  <p className="truncate text-[12px] font-medium">
                                    {candidate.titleFa || candidate.titleEn}
                                    {candidate.titleEn && candidate.titleFa ? (
                                      <span className="font-latin" style={{ color: 'var(--text-secondary)' }}> — {candidate.titleEn}</span>
                                    ) : null}
                                  </p>
                                  <p className="mt-0.5 flex flex-wrap gap-x-3 text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
                                    <span>{candidate.kind === 'series' ? 'سریال' : 'فیلم'}</span>
                                    {candidate.year ? <span className="font-mono-num">{candidate.year}</span> : null}
                                    <span className="font-mono-num">امتیاز تطبیق: {candidate.score.toFixed(2)}</span>
                                    <span>روش: {candidate.matchedBy}</span>
                                    <span className="font-mono-num" dir="ltr">{candidate.titleId}</span>
                                  </p>
                                </div>
                                <div className="flex items-center gap-1.5">
                                  <button
                                    type="button"
                                    className="exo-btn exo-btn-primary"
                                    disabled={busy}
                                    onClick={() => void confirmCandidate(entry.file.path, candidate)}
                                  >
                                    <CheckCircle2 className="h-3.5 w-3.5" />
                                    تأیید این عنوان
                                  </button>
                                  <button
                                    type="button"
                                    className="exo-btn"
                                    disabled={busy}
                                    onClick={() => updateDecision(entry.file.path, { action: 'reject', at: Date.now() })}
                                  >
                                    رد
                                  </button>
                                </div>
                              </div>
                            ))}
                          </div>
                        ) : (
                          <p className="text-[11.5px]" style={{ color: 'var(--text-muted)' }}>
                            هیچ کاندیدی از کاتالوگ برنگشت. می‌توانید عنوان را دستی جستجو کنید یا این فایل را تلاش دوباره کنید.
                          </p>
                        )}

                        <div className="flex flex-wrap items-center gap-1.5">
                          <input
                            value={manualQueries[entry.file.path] || ''}
                            onChange={(event) =>
                              setManualQueries((prev) => ({ ...prev, [entry.file.path]: event.target.value }))
                            }
                            onKeyDown={(event) => {
                              if (event.key === 'Enter') void manualSearch(entry);
                            }}
                            placeholder="جستجوی دستی عنوان (فارسی یا انگلیسی)..."
                            className="exo-input h-8 min-w-[220px] flex-1 px-2.5 text-[12px]"
                          />
                          <button type="button" className="exo-btn" disabled={busy} onClick={() => void manualSearch(entry)}>
                            <Search className="h-3.5 w-3.5" />
                            جستجوی دستی
                          </button>
                          <button type="button" className="exo-btn" disabled={busy} onClick={() => void retryEntry(entry)}>
                            <RefreshCw className={`h-3.5 w-3.5 ${busy ? 'animate-spin' : ''}`} />
                            تلاش دوباره
                          </button>
                          <button
                            type="button"
                            className="exo-btn"
                            onClick={() => updateDecision(entry.file.path, { action: 'ignore', at: Date.now() })}
                          >
                            نادیده گرفتن
                          </button>
                          <button
                            type="button"
                            className="exo-btn"
                            onClick={() => void revealPath(dirNameOf(entry.file.path)).catch(() => undefined)}
                          >
                            <FolderOpen className="h-3.5 w-3.5" />
                            باز کردن پوشه
                          </button>
                        </div>
                        {entry.decision ? (
                          <button type="button" className="exo-btn" onClick={() => clearDecision(entry.file.path)}>
                            پاک کردن تصمیم قبلی
                          </button>
                        ) : null}
                      </div>
                    ) : null}
                  </div>
                );
              })
            )}
          </div>
        ) : null}

        {section === 'preview' ? (
          <div className="space-y-4">
            <div className="exo-surface p-4">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div>
                  <h2 className="text-[13.5px] font-semibold">۳. پیش‌نمایش سازمان‌دهی</h2>
                  <p className="mt-0.5 text-[11.5px]" style={{ color: 'var(--text-muted)' }}>
                    فقط موارد شناسایی‌شده یا تأییدشده وارد صف انتقال می‌شوند؛ انتقال واقعی با موتور انتقال انجام می‌شود.
                  </p>
                </div>
                <div className="flex flex-wrap items-center gap-1.5">
                  <select
                    value={selectedDriveId}
                    onChange={(event) => setSelectedDriveId(event.target.value)}
                    className="exo-input h-8 px-2 text-[12px]"
                  >
                    <option value="">هارد مقصد: خودکار</option>
                    {drives.map((drive) => (
                      <option key={drive.id} value={drive.id}>
                        {drive.name} ({drive.rootLabel})
                      </option>
                    ))}
                  </select>
                  <button type="button" className="exo-btn" onClick={refreshOverview}>
                    <RefreshCw className="h-3.5 w-3.5" />
                    بررسی فضای واقعی
                  </button>
                  <button type="button" className="exo-btn" disabled={checkingDest || previewRows.length === 0} onClick={() => void checkDestinations()}>
                    {checkingDest ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <ShieldAlert className="h-3.5 w-3.5" />}
                    بررسی مقصد
                  </button>
                </div>
              </div>

              <div className="mt-3 flex flex-wrap items-center gap-x-5 gap-y-2 text-[11.5px]" style={{ color: 'var(--text-secondary)' }}>
                <span>آماده اجرا: <span className="font-mono-num">{pendingRows.length.toLocaleString('fa-IR')}</span></span>
                <span>حجم کل: <span className="font-mono-num">{humanBytes(totalPendingBytes)}</span></span>
                <label className="flex items-center gap-2">
                  <input
                    type="checkbox"
                    checked={deleteSource}
                    onChange={(event) => setDeleteSource(event.target.checked)}
                  />
                  حذف فایل مبدأ فقط پس از تأیید موفق انتقال (حالت انتقال)
                </label>
              </div>
              {overview ? (
                <div className="mt-2 flex flex-wrap gap-x-4 gap-y-1 text-[11px]" style={{ color: 'var(--text-muted)' }}>
                  {overview.drives.map((drive) => (
                    <span key={drive.driveId} className={drive.online ? '' : 'text-red-300'}>
                      {drive.name}: آزاد {humanBytes(drive.freeBytes)}، قابل تخصیص {humanBytes(drive.allocatableBytes)}
                      {drive.online ? '' : ' (آفلاین)'}
                    </span>
                  ))}
                </div>
              ) : null}
            </div>

            {previewRows.length === 0 ? (
              <div className="exo-surface p-6 text-center text-[12.5px]" style={{ color: 'var(--text-secondary)' }}>
                هنوز موردی آماده اجرا نیست. ابتدا در بخش «اسکن و شناسایی» فایل‌ها را شناسایی کنید یا در «بازبینی تطبیق‌ها» عنوان را تأیید کنید.
              </div>
            ) : (
              <div className="exo-surface overflow-hidden">
                <div className="max-h-[52vh] overflow-y-auto exo-scroll">
                  {previewRows.map((row) => {
                    const warnings = warningsFor(row);
                    const done = Boolean(row.entry.queuedJobId);
                    return (
                      <div key={row.entry.file.path} className="border-b px-3 py-2.5" style={{ borderColor: 'var(--border)' }}>
                        <div className="flex flex-wrap items-start justify-between gap-2">
                          <div className="min-w-0 flex-1">
                            <p className="truncate text-[12.5px] font-medium" dir="ltr">{row.entry.file.fileName}</p>
                            <p className="truncate text-[10.5px]" style={{ color: 'var(--text-muted)' }} dir="ltr">
                              {dirNameOf(row.entry.file.path)}
                            </p>
                            <p className="mt-1 flex flex-wrap items-center gap-1 text-[11px]" style={{ color: 'var(--text-secondary)' }}>
                              <span>مقصد:</span>
                              <span className="break-all" dir="ltr">{row.plan.fullDisplayPath || '—'}</span>
                            </p>
                            <p className="mt-0.5 flex flex-wrap items-center gap-x-3 text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
                              <span>هارد: {row.plan.drive?.name || 'نامشخص'}</span>
                              <span className="font-mono-num">{humanBytes(row.entry.file.sizeBytes)}</span>
                              {row.entry.chosen ? (
                                <span>
                                  عنوان: {row.entry.chosen.titleFa || row.entry.chosen.titleEn}
                                  {row.entry.chosen.year ? ` (${row.entry.chosen.year})` : ''}
                                </span>
                              ) : null}
                            </p>
                          </div>
                          <div className="flex shrink-0 flex-col items-end gap-1">
                            {done ? (
                              <span className="exo-badge exo-badge-accent">
                                <CheckCircle2 className="h-3 w-3" />
                                در صف انتقال
                              </span>
                            ) : row.entry.queueError ? (
                              <span className="exo-badge exo-badge-danger">خطا در صف</span>
                            ) : warnings.length > 0 ? (
                              <span className="exo-badge exo-badge-warning">هشدار</span>
                            ) : (
                              <span className="exo-badge exo-badge-success">آماده</span>
                            )}
                          </div>
                        </div>
                        {row.entry.queueError ? (
                          <p className="mt-1.5 text-[11px]" style={{ color: 'var(--danger)' }}>{row.entry.queueError}</p>
                        ) : null}
                        {warnings.map((warning) => (
                          <p key={warning} className="mt-1 flex items-center gap-1.5 text-[11px]" style={{ color: 'var(--warning)' }}>
                            <AlertTriangle className="h-3 w-3 shrink-0" />
                            {warning}
                          </p>
                        ))}
                      </div>
                    );
                  })}
                </div>
                <div className="flex flex-wrap items-center justify-between gap-2 border-t p-3" style={{ borderColor: 'var(--border)' }}>
                  <div className="text-[11.5px]" style={{ color: 'var(--text-secondary)' }}>
                    {executing
                      ? 'در حال ثبت کارها در صف انتقال...'
                      : execResult
                      ? `${execResult.ok.toLocaleString('fa-IR')} کار در صف ثبت شد، ${execResult.failed.toLocaleString('fa-IR')} مورد ناموفق.`
                      : 'پس از تأیید، فایل‌ها با موتور انتقال (رزرو فضا، SHA-256، بازیابی) کپی یا منتقل می‌شوند.'}
                  </div>
                  <div className="flex items-center gap-1.5">
                    {execResult && execResult.ok > 0 ? (
                      <button type="button" className="exo-btn" onClick={onOpenQueue}>
                        مشاهده صف انتقال
                      </button>
                    ) : null}
                    <button
                      type="button"
                      className="exo-btn exo-btn-primary"
                      disabled={executing || pendingRows.length === 0}
                      onClick={() => setConfirmOpen(true)}
                    >
                      {executing ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <PlayCircle className="h-3.5 w-3.5" />}
                      سازمان‌دهی {pendingRows.length.toLocaleString('fa-IR')} مورد
                    </button>
                  </div>
                </div>
              </div>
            )}
          </div>
        ) : null}
      </div>

      {confirmOpen ? (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4 backdrop-blur-sm" onClick={() => setConfirmOpen(false)}>
          <div
            className="exo-surface w-full max-w-[520px] p-4"
            onClick={(event) => event.stopPropagation()}
          >
            <h3 className="text-[14px] font-semibold">تأیید سازمان‌دهی</h3>
            <p className="mt-2 text-[12px] leading-relaxed" style={{ color: 'var(--text-secondary)' }}>
              {pendingRows.length.toLocaleString('fa-IR')} فایل با حجم {humanBytes(totalPendingBytes)} به صف انتقال اضافه می‌شود.
              {' '}حالت فعلی: {deleteSource ? 'انتقال (حذف مبدأ فقط پس از تأیید موفق انتقال)' : 'کپی (مبدأ دست‌نخورده می‌ماند)'}.
            </p>
            <ul className="mt-3 max-h-40 space-y-1 overflow-y-auto exo-scroll text-[11.5px]" style={{ color: 'var(--text-secondary)' }}>
              {pendingRows.slice(0, 30).map((row) => (
                <li key={row.entry.file.path} className="flex items-center gap-1.5">
                  <Copy className="h-3 w-3 shrink-0" />
                  <span className="truncate" dir="ltr">{row.entry.file.fileName}</span>
                  <span className="shrink-0" style={{ color: 'var(--text-muted)' }}>←</span>
                  <span className="truncate" dir="ltr">{row.plan.fullDisplayPath || '—'}</span>
                </li>
              ))}
            </ul>
            <div className="mt-4 flex items-center justify-end gap-2">
              <button type="button" className="exo-btn" onClick={() => setConfirmOpen(false)}>
                انصراف
              </button>
              <button type="button" className="exo-btn exo-btn-primary" onClick={() => void handleExecute()}>
                تأیید نهایی و افزودن به صف
              </button>
            </div>
          </div>
        </div>
      ) : null}
    </div>
  );
}
