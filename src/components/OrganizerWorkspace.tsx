import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  AlertTriangle,
  CheckCircle2,
  CircleHelp,
  Copy,
  Database,
  FolderOpen,
  FolderPlus,
  LayoutDashboard,
  Layers,
  ListVideo,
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
  backupCatalogDatabase,
  bindCatalogVolume,
  cancelOrganizerScan,
  checkCatalogIntegrity,
  enqueueTransferJob,
  getDataManagerStatus,
  getOrganizerCatalogInfo,
  pickCatalogDataDir,
  getStorageOverview,
  identifyOrganizerBatch,
  inspectPaths,
  listTransferJobs,
  listenOrganizerScanProgress,
  loadOrganizerState,
  revealPath,
  saveOrganizerState,
  scanOrganizerSources,
  startTransferQueue,
  upsertLibraryItem,
  type StorageOverview,
  type TransferJobView,
} from '../lib/desktop/api';
import { pickDirectory } from '../lib/desktop/media';
import { listenDesktopEvent, toDisplayError } from '../lib/desktop/tauri';
import type {
  DataManagerStatus,
  OrganizerCatalogInfo,
  OrganizerScanResult,
  PathStatus,
} from '../lib/desktop/types';
import type { MediaItem, RoutingPlan, StorageDrive } from '../types/media';
import { computeRoutingPlan, destinationFileFor } from '../utils/driveOrganizer';
import { CatalogPoster } from './organizer/CatalogPoster';
import { CatalogDetailPanel } from './organizer/CatalogDetailPanel';
import {
  ReadOnlyPreviewPanel,
  SeriesOrganizationPanel,
} from './organizer/SeriesOrganizationPanel';
import {
  AUDIO_LABELS,
  MATCH_METHOD_LABELS,
  PATH_STATE_LABELS,
  PATH_STATE_TONES,
  SEARCH_SECTIONS,
  STATUS_LABELS,
  STATUS_TONES,
  analyzeVersions,
  buildMediaItem,
  buildReadOnlyPreview,
  evaluateTransferGate,
  fileStateFromStatus,
  humanBytes,
  isRemainingEntry,
  legacyFolderGroups,
  mediaIdForPath,
  normalizePath,
  organizedPaths,
  recognitionBand,
  parseTech,
  resolveEntry,
  seriesTransferBlockReason,
  seriesTreesFromEntries,
  shouldDisplayLegacyGroup,
  titleIsInLibrary,
  type Classification,
  type Decision,
  type Entry,
  type ManualGroupMap,
  type ManualGroupOverride,
  type OrganizerRawEntry,
  type OrganizerSection,
} from './organizer/model';

export type { OrganizerSection } from './organizer/model';

interface OrganizerWorkspaceProps {
  section: OrganizerSection;
  library: MediaItem[];
  drives: StorageDrive[];
  onSectionChange: (section: OrganizerSection) => void;
  onAddLibraryItems: (items: MediaItem[]) => void;
  onOpenQueue: () => void;
}

const LOCAL_STATE_KEY = 'exobox_organizer_state_v1';
const CHUNK_SIZE = 40;
/** In-flight scan progress survives switching tabs/workspaces. */
const scanRuntime = { running: false, scanned: 0, done: 0, total: 0, cancel: false };

const JOB_STATE_LABELS: Record<string, string> = {
  queued: 'منتظر',
  delayed: 'منتظر',
  running: 'در حال اجرا',
  finalizing: 'در حال نهایی‌سازی',
  paused: 'متوقف',
  completed: 'موفق',
  failed: 'ناموفق',
  cancelled: 'لغوشده',
  skipped: 'نادیده‌گرفته',
  interrupted: 'نیازمند بررسی',
  recovered: 'نیازمند بررسی',
};

const JOB_STATE_TONES: Record<string, string> = {
  queued: 'exo-badge',
  delayed: 'exo-badge',
  running: 'exo-badge-accent',
  finalizing: 'exo-badge-accent',
  paused: 'exo-badge-warning',
  completed: 'exo-badge-success',
  failed: 'exo-badge-danger',
  cancelled: 'exo-badge',
  skipped: 'exo-badge',
  interrupted: 'exo-badge-warning',
  recovered: 'exo-badge-warning',
};

function strList(value: unknown): string[] {
  return Array.isArray(value)
    ? value.filter((item): item is string => typeof item === 'string')
    : [];
}

function readLocalState(): Record<string, unknown> | null {
  try {
    const raw = localStorage.getItem(LOCAL_STATE_KEY);
    const parsed = raw ? JSON.parse(raw) : null;
    return parsed && typeof parsed === 'object' ? (parsed as Record<string, unknown>) : null;
  } catch {
    return null;
  }
}

function sectionIcon(id: OrganizerSection) {
  switch (id) {
    case 'dashboard':
      return LayoutDashboard;
    case 'scan':
      return ScanSearch;
    case 'review':
      return CircleHelp;
    case 'versions':
      return Layers;
    case 'preview':
      return PlayCircle;
    default:
      return ListVideo;
  }
}

export function OrganizerWorkspace({
  section,
  library,
  drives,
  onSectionChange,
  onAddLibraryItems,
  onOpenQueue,
}: OrganizerWorkspaceProps) {
  const [hydrated, setHydrated] = useState(false);
  const [roots, setRoots] = useState<string[]>([]);
  const [excludes, setExcludes] = useState<string[]>([]);
  const [rawEntries, setRawEntries] = useState<OrganizerRawEntry[]>([]);
  const [scanning, setScanning] = useState(false);
  const [scanProgress, setScanProgress] = useState(0);
  const [identifyProgress, setIdentifyProgress] = useState({ done: 0, total: 0 });
  const [scanInfo, setScanInfo] = useState<OrganizerScanResult | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [catalogInfo, setCatalogInfo] = useState<OrganizerCatalogInfo | null>(null);
  const [query, setQuery] = useState('');
  const [statusFilter, setStatusFilter] = useState<'all' | Classification>('all');
  const [selectedPath, setSelectedPath] = useState<string | null>(null);
  const [busyPath, setBusyPath] = useState<string | null>(null);
  const [selectedDriveId, setSelectedDriveId] = useState('');
  const [deleteSource, setDeleteSource] = useState(true);
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [executing, setExecuting] = useState(false);
  const [execResult, setExecResult] = useState<{ ok: number; failed: number } | null>(null);
  const [overview, setOverview] = useState<StorageOverview | null>(null);
  const [destStatus, setDestStatus] = useState<Record<string, PathStatus>>({});
  const [checkingDest, setCheckingDest] = useState(false);
  const [jobs, setJobs] = useState<TransferJobView[]>([]);
  const [dataStatus, setDataStatus] = useState<DataManagerStatus | null>(null);
  const [dataBusy, setDataBusy] = useState<string | null>(null);
  const [pathStatuses, setPathStatuses] = useState<Record<string, PathStatus>>({});
  const [checkingPaths, setCheckingPaths] = useState(false);
  const [onlyInvalid, setOnlyInvalid] = useState(false);
  const [onlyRemaining, setOnlyRemaining] = useState(false);
  const [manualGroups, setManualGroups] = useState<ManualGroupMap>({});

  const cancelRef = useRef(false);
  const decisionsRef = useRef<Record<string, Decision>>({});
  const libraryRef = useRef(library);
  libraryRef.current = library;
  const refreshedCatalogRef = useRef(false);

  useEffect(() => {
    if (!scanRuntime.running) return;
    setScanning(true);
    setScanProgress(scanRuntime.scanned);
    setIdentifyProgress({ done: scanRuntime.done, total: scanRuntime.total });
  }, []);

  // Load saved decisions / manual overrides / last scan from the backend file.
  useEffect(() => {
    let alive = true;
    void (async () => {
      let parsed: Record<string, unknown> | null = null;
      try {
        const raw = await loadOrganizerState();
        if (raw && raw.trim() !== '{}' && raw.trim() !== '') {
          const value = JSON.parse(raw);
          if (value && typeof value === 'object') parsed = value as Record<string, unknown>;
        }
      } catch {
        parsed = null;
      }
      if (!parsed) parsed = readLocalState();
      if (!alive) return;
      if (parsed) {
        if (Array.isArray(parsed.roots)) setRoots(strList(parsed.roots));
        if (Array.isArray(parsed.excludes)) setExcludes(strList(parsed.excludes));
        if (parsed.decisions && typeof parsed.decisions === 'object') {
          decisionsRef.current = parsed.decisions as Record<string, Decision>;
        }
        if (parsed.manualGroups && typeof parsed.manualGroups === 'object') {
          setManualGroups(parsed.manualGroups as ManualGroupMap);
        }
        if (Array.isArray(parsed.entries)) {
          const restored: OrganizerRawEntry[] = [];
          for (const item of parsed.entries as Array<Record<string, unknown>>) {
            const file = item?.file as OrganizerRawEntry['file'] | undefined;
            if (!file || typeof file.path !== 'string' || typeof file.fileName !== 'string') continue;
            restored.push({
              file: {
                path: file.path,
                fileName: file.fileName,
                subtitles: Array.isArray(file.subtitles) ? strList(file.subtitles) : undefined,
                root: typeof file.root === 'string' ? file.root : '',
                relativePath: typeof file.relativePath === 'string' ? file.relativePath : '',
                sizeBytes: typeof file.sizeBytes === 'number' ? file.sizeBytes : 0,
                modifiedMs: typeof file.modifiedMs === 'number' ? file.modifiedMs : null,
              },
              result: (item.result as OrganizerRawEntry['result']) ?? null,
              error: typeof item.error === 'string' ? item.error : null,
              decision: decisionsRef.current[normalizePath(file.path)] ?? null,
              queuedJobId: typeof item.queuedJobId === 'string' ? item.queuedJobId : null,
              queueError: typeof item.queueError === 'string' ? item.queueError : null,
            });
          }
          setRawEntries(restored);
          setScanProgress(restored.length);
        }
      }
      setHydrated(true);
    })();
    return () => {
      alive = false;
    };
  }, []);

  // Persist state (decisions stay across restarts and are never overwritten by a new scan).
  const pendingSave = useRef<(() => void) | null>(null);
  useEffect(() => () => { pendingSave.current?.(); }, []);
  useEffect(() => {
    if (!hydrated) return;
    const snapshot = {
      version: 1,
      roots,
      excludes,
      decisions: decisionsRef.current,
      manualGroups,
      entries: rawEntries.map((entry) => ({
        file: entry.file,
        result: entry.result,
        error: entry.error,
        queuedJobId: entry.queuedJobId,
        queueError: entry.queueError,
      })),
    };
    const persist = () => {
      if (pendingSave.current !== persist) return;
      pendingSave.current = null;
      const full = JSON.stringify(snapshot);
      // Protect manual decisions even when a large catalog response exceeds
      // the backend's snapshot size. Only cached lookup results are expendable.
      const compact = () => JSON.stringify({ ...snapshot, entries: [] });
      const payload = new Blob([full]).size <= 32 * 1024 * 1024 ? full : compact();
      try {
        localStorage.setItem(LOCAL_STATE_KEY, payload);
      } catch {
        try { localStorage.setItem(LOCAL_STATE_KEY, compact()); } catch { /* desktop file below */ }
      }
      void saveOrganizerState(payload).catch(() => setNotice('ذخیرهٔ تصمیم‌های سازمان‌دهنده روی دیسک ناموفق بود.'));
    };
    pendingSave.current = persist;
    const timer = window.setTimeout(persist, 500);
    window.addEventListener('pagehide', persist);
    return () => {
      window.clearTimeout(timer);
      window.removeEventListener('pagehide', persist);
    };
  }, [hydrated, roots, excludes, rawEntries, manualGroups]);

  const refreshDataStatus = useCallback(() => {
    void getDataManagerStatus()
      .then((status) => setDataStatus(status))
      .catch(() => undefined);
  }, []);

  const refreshCatalogInfo = useCallback(() => {
    void getOrganizerCatalogInfo()
      .then((info) => setCatalogInfo(info))
      .catch(() => undefined);
  }, []);

  useEffect(() => {
    refreshDataStatus();
    refreshCatalogInfo();
  }, [refreshDataStatus, refreshCatalogInfo]);

  const runDataAction = async (kind: 'pick' | 'integrity' | 'backup' | 'bind') => {
    setDataBusy(kind);
    try {
      if (kind === 'pick') {
        const next = await pickCatalogDataDir();
        if (next) {
          setDataStatus(next);
          refreshCatalogInfo();
          setNotice('مسیر داده کاتالوگ ثبت شد.');
        }
      } else if (kind === 'integrity') {
        const next = await checkCatalogIntegrity();
        setDataStatus(next);
        refreshCatalogInfo();
      } else if (kind === 'backup') {
        const result = await backupCatalogDatabase();
        refreshDataStatus();
        setNotice(`${result.message} مسیر: ${result.path}`);
      } else {
        const next = await bindCatalogVolume();
        setDataStatus(next);
        setNotice('هویت پایدار درایو داده ثبت شد.');
      }
    } catch (error) {
      setNotice(toDisplayError(error, 'عملیات مدیریت داده ناموفق بود.'));
    } finally {
      setDataBusy(null);
    }
  };

  useEffect(() => {
    if (section === 'dashboard' && !refreshedCatalogRef.current) {
      refreshedCatalogRef.current = true;
      refreshCatalogInfo();
    }
  }, [section, refreshCatalogInfo]);

  const refreshOverview = useCallback(() => {
    void getStorageOverview()
      .then((value) => setOverview(value))
      .catch(() => setOverview(null));
  }, []);

  const refreshJobs = useCallback(() => {
    void listTransferJobs()
      .then((rows) => setJobs(rows))
      .catch(() => undefined);
  }, []);

  useEffect(() => {
    if (section === 'preview' || section === 'report') refreshOverview();
    if (section === 'report') refreshJobs();
  }, [section, refreshOverview, refreshJobs]);

  // Real scan progress from Rust.
  useEffect(() => {
    let disposed = false;
    let stop: (() => void) | null = null;
    void listenOrganizerScanProgress((progress) => {
      if (typeof progress.scanned === 'number') {
        scanRuntime.scanned = progress.scanned;
        setScanProgress(progress.scanned);
      }
    })
      .then((unlisten) => {
        if (disposed) unlisten();
        else stop = unlisten;
      })
      .catch(() => undefined);
    return () => { disposed = true; stop?.(); };
  }, []);

  // Live transfer queue updates for the report page.
  useEffect(() => {
    let disposed = false;
    let stop: (() => void) | null = null;
    void listenDesktopEvent<{ job: TransferJobView }>('transfer-queue', (payload) => {
      const job = payload?.job;
      if (!job) return;
      setJobs((prev) => {
        const index = prev.findIndex((item) => item.id === job.id);
        if (index === -1) return [job, ...prev];
        const next = [...prev];
        next[index] = job;
        return next;
      });
    })
      .then((unlisten) => {
        if (disposed) unlisten();
        else stop = unlisten;
      })
      .catch(() => undefined);
    return () => { disposed = true; stop?.(); };
  }, []);

  const organized = useMemo(() => organizedPaths(library), [library]);
  const entries = useMemo<Entry[]>(
    () =>
      rawEntries.map((raw) => {
        const resolved = resolveEntry(raw, organized);
        const status = pathStatuses[normalizePath(raw.file.path)] ?? null;
        return {
          ...raw,
          ...resolved,
          fileState: fileStateFromStatus(status),
          fileMessage: status?.message ?? 'وضعیت مسیر هنوز بررسی نشده است.',
          pathStatus: status,
        };
      }),
    [rawEntries, organized, pathStatuses]
  );

  const revalidatePaths = useCallback(async (paths: string[]) => {
    const unique = Array.from(new Set(paths.map((value) => value.trim()).filter(Boolean)));
    if (unique.length === 0) {
      setPathStatuses({});
      return;
    }
    setCheckingPaths(true);
    const next: Record<string, PathStatus> = {};
    try {
      for (let offset = 0; offset < unique.length; offset += 400) {
        const chunk = unique.slice(offset, offset + 400);
        const statuses = await inspectPaths(chunk);
        for (const status of statuses) next[normalizePath(status.path)] = status;
      }
      setPathStatuses((prev) => ({ ...prev, ...next }));
      setRawEntries((prev) =>
        prev.some((entry) => entry.queueError?.startsWith('انتقال انجام نشد'))
          ? prev.map((entry) =>
              entry.queueError?.startsWith('انتقال انجام نشد')
                ? { ...entry, queueError: null }
                : entry
            )
          : prev
      );
    } catch (error) {
      setNotice(toDisplayError(error, 'بررسی وضعیت واقعی مسیر فایل‌ها ناموفق بود.'));
    } finally {
      setCheckingPaths(false);
    }
  }, []);

  const pathSignature = useMemo(
    () => rawEntries.map((entry) => entry.file.path).join('\u0000'),
    [rawEntries]
  );

  // Validate real file presence on load (restart recovery) and after each scan.
  useEffect(() => {
    if (!hydrated || rawEntries.length === 0) return;
    void revalidatePaths(rawEntries.map((entry) => entry.file.path));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [hydrated, pathSignature, revalidatePaths]);

  const handleReveal = useCallback(async (path: string) => {
    try {
      await revealPath(path);
      setNotice(null);
    } catch (error) {
      setNotice(toDisplayError(error, 'باز کردن پوشه در Windows Explorer ناموفق بود.'));
    }
  }, []);

  const selectedEntry = useMemo(
    () => entries.find((entry) => entry.file.path === selectedPath) ?? null,
    [entries, selectedPath]
  );

  const updateDecision = useCallback((entryPath: string, decision: Decision | null) => {
    const key = normalizePath(entryPath);
    if (decision) decisionsRef.current[key] = decision;
    else delete decisionsRef.current[key];
    setRawEntries((prev) =>
      prev.map((entry) => (entry.file.path === entryPath ? { ...entry, decision } : entry))
    );
  }, []);

  const updateManualGroup = useCallback(
    (key: string, patch: Partial<ManualGroupOverride> | null) => {
      setManualGroups((prev) => {
        const next = { ...prev };
        if (patch === null) {
          delete next[key];
        } else {
          next[key] = {
            ...(next[key] ?? { updatedAt: Date.now() }),
            ...patch,
            updatedAt: patch.updatedAt ?? Date.now(),
          };
        }
        return next;
      });
    },
    []
  );

  const addRoot = async () => {
    const picked = await pickDirectory('انتخاب پوشه منبع برای اسکن');
    if (!picked) return;
    setRoots((prev) =>
      prev.some((p) => normalizePath(p) === normalizePath(picked)) ? prev : [...prev, picked]
    );
  };

  const addExclude = async () => {
    const picked = await pickDirectory('انتخاب پوشه استثنا');
    if (!picked) return;
    setExcludes((prev) =>
      prev.some((p) => normalizePath(p) === normalizePath(picked)) ? prev : [...prev, picked]
    );
  };

  const handleScan = async () => {
    if (roots.length === 0) {
      setNotice('ابتدا دست‌کم یک پوشه منبع انتخاب کنید.');
      return;
    }
    setScanning(true);
    cancelRef.current = false;
    scanRuntime.running = true;
    scanRuntime.cancel = false;
    scanRuntime.scanned = 0;
    scanRuntime.done = 0;
    scanRuntime.total = 0;
    setNotice(null);
    setExecResult(null);
    setScanInfo(null);
    setScanProgress(0);
    setIdentifyProgress({ done: 0, total: 0 });
    try {
      const scan = await scanOrganizerSources(roots, excludes);
      setScanInfo(scan);
      setScanProgress(scan.files.length);
      const base: OrganizerRawEntry[] = scan.files.map((file) => ({
        file,
        result: null,
        error: null,
        decision: decisionsRef.current[normalizePath(file.path)] ?? null,
        queuedJobId: null,
        queueError: null,
      }));
      setRawEntries(base);
      setIdentifyProgress({ done: 0, total: base.length });
      if (base.length === 0) {
        setNotice(
          scan.errors[0] ||
            (scan.cancelled ? 'اسکن متوقف شد؛ هیچ فایلی ثبت نشد.' : 'فایل ویدیویی در مسیرهای انتخاب‌شده پیدا نشد.')
        );
        return;
      }
      let catalogMessage = '';
      for (let offset = 0; offset < scan.files.length; offset += CHUNK_SIZE) {
        if (cancelRef.current || scanRuntime.cancel || scan.cancelled) break;
        const chunk = scan.files.slice(offset, offset + CHUNK_SIZE);
        const outcome = await identifyOrganizerBatch(
          chunk.map((file) => ({
            path: file.path,
            fileName: file.fileName,
            root: file.root,
            relativePath: file.relativePath,
          }))
        );
        catalogMessage = outcome.catalogAvailable ? '' : outcome.message;
        const byPath = new Map(outcome.items.map((item) => [item.path, item]));
        setRawEntries((prev) =>
          prev.map((entry) => {
            const found = byPath.get(entry.file.path);
            if (!found) return entry;
            return { ...entry, result: found.result, error: found.error };
          })
        );
        scanRuntime.done = Math.min(offset + CHUNK_SIZE, scan.files.length);
        scanRuntime.total = scan.files.length;
        setIdentifyProgress({ done: scanRuntime.done, total: scanRuntime.total });
      }
      if (catalogMessage) setNotice(catalogMessage);
      if (cancelRef.current || scanRuntime.cancel || scan.cancelled) {
        setNotice('شناسایی متوقف شد؛ موارد انجام‌شده حفظ شدند. برای ادامه همان پوشه‌ها را دوباره اسکن کنید.');
      }
    } catch (error) {
      setNotice(toDisplayError(error, 'اسکن پوشه‌ها ناموفق بود.'));
    } finally {
      scanRuntime.running = false;
      setScanning(false);
    }
  };

  const handleCancelScan = () => {
    scanRuntime.cancel = true;
    cancelRef.current = true;
    void cancelOrganizerScan().catch(() => undefined);
  };

  const retryEntry = async (entry: Entry) => {
    setBusyPath(entry.file.path);
    try {
      const outcome = await identifyOrganizerBatch([
        {
          path: entry.file.path,
          fileName: entry.file.fileName,
          root: entry.file.root,
          relativePath: entry.file.relativePath,
        },
      ]);
      const found = outcome.items[0];
      setRawEntries((prev) =>
        prev.map((item) => {
          if (item.file.path !== entry.file.path) return item;
          const result = found?.result ?? item.result;
          const error = found?.error ?? (found?.result ? null : item.error);
          return { ...item, result, error };
        })
      );
      if (!outcome.catalogAvailable && outcome.message) setNotice(outcome.message);
    } catch (error) {
      setNotice(toDisplayError(error, 'شناسایی مجدد ناموفق بود.'));
    } finally {
      setBusyPath(null);
    }
  };

  const counts = useMemo(() => {
    const base: Record<Classification, number> = {
      identified: 0,
      multiple_matches: 0,
      needs_review: 0,
      unknown: 0,
      pending: 0,
      technical_error: 0,
      already_organized: 0,
      ignored: 0,
    };
    for (const entry of entries) base[entry.status] += 1;
    return base;
  }, [entries]);

  const identifiedEntries = useMemo(
    () => entries.filter((entry) => entry.status === 'identified' && entry.chosen),
    [entries]
  );

  const stats = useMemo(() => {
    const movieIds = new Set<string>();
    const seriesIds = new Set<string>();
    let episodes = 0;
    for (const entry of identifiedEntries) {
      const chosen = entry.chosen;
      if (!chosen) continue;
      if (chosen.kind === 'series') {
        seriesIds.add(chosen.id);
        const tech = parseTech(
          entry.file.fileName,
          entry.result,
          entry.file.relativePath || entry.file.path,
          entry.decision
        );
        if (tech.episode !== null) episodes += 1;
      } else {
        movieIds.add(chosen.id);
      }
    }
    return {
      scanned: entries.length,
      movies: movieIds.size,
      series: seriesIds.size,
      episodes,
      unmatched: counts.unknown,
      needsReview: counts.needs_review + counts.multiple_matches + counts.technical_error,
      ready: identifiedEntries.filter((entry) => entry.fileState === 'available' && !entry.queuedJobId).length,
      duplicateCount: analyzeVersions(entries).duplicateCount,
      invalidPaths: entries.filter((entry) => entry.status !== 'ignored' && entry.fileState !== 'available').length,
      remaining: entries.filter((entry) => isRemainingEntry(entry)).length,
    };
  }, [entries, identifiedEntries, counts]);

  const versionData = useMemo(() => analyzeVersions(entries), [entries]);
  const seriesTrees = useMemo(() => seriesTreesFromEntries(entries), [entries]);
  const legacyGroups = useMemo(
    () => legacyFolderGroups(entries, manualGroups).filter(shouldDisplayLegacyGroup),
    [entries, manualGroups]
  );
  const previewSummary = useMemo(() => buildReadOnlyPreview(entries, manualGroups), [entries, manualGroups]);

  const openReview = (filter: 'all' | Classification) => {
    setStatusFilter(filter);
    setOnlyInvalid(false);
    setOnlyRemaining(false);
    onSectionChange('review');
  };

  const openRemaining = () => {
    setStatusFilter('all');
    setOnlyInvalid(false);
    setOnlyRemaining(true);
    onSectionChange('review');
  };

  const listEntries = useMemo(() => {
    const q = query.trim().toLowerCase();
    return entries.filter((entry) => {
      if (statusFilter !== 'all' && entry.status !== statusFilter) return false;
      if (statusFilter === 'all' && entry.status === 'ignored') return false;
      if (onlyInvalid && entry.fileState === 'available') return false;
      if (onlyRemaining && !isRemainingEntry(entry)) return false;
      if (!q) return true;
      const haystack = [
        entry.file.fileName,
        entry.file.path,
        entry.chosen?.titleFa ?? '',
        entry.chosen?.titleEn ?? '',
        entry.result?.parsedTitle ?? '',
      ]
        .join(' ')
        .toLowerCase();
      return haystack.includes(q);
    });
  }, [entries, query, statusFilter, onlyInvalid, onlyRemaining]);

  const previewRows = useMemo(() => {
    return identifiedEntries
      .map((entry, index) => {
        const item = buildMediaItem(entry, selectedDriveId || null, index);
        if (!item) return null;
        const plan = computeRoutingPlan(item, drives);
        const destinationFile = destinationFileFor(plan, entry.file.fileName);
        const tech = parseTech(
          entry.file.fileName,
          entry.result,
          entry.file.relativePath || entry.file.path,
          entry.decision
        );
        // Uncertain series identity/episode stops automatic transfer; the
        // backend enqueue gate enforces the same rule again.
        const blockedReason = seriesTransferBlockReason(item, tech);
        return { entry, item, plan, destinationFile, blockedReason };
      })
      .filter((row): row is NonNullable<typeof row> => row !== null);
  }, [identifiedEntries, drives, selectedDriveId]);

  const rawPendingRows = previewRows.filter((row) => !row.entry.queuedJobId);
  // A source that is gone but already present at the destination is an
  // already-finished move, not an invalid file blocking the whole batch.
  const destFile = (path: string) => {
    const status = destStatus[path];
    return status?.exists && status.isFile ? status : null;
  };
  // A source that is gone (or an identical-size duplicate already sitting at
  // the destination) is an already-finished transfer, not an invalid file or
  // a destination conflict that blocks the whole batch.
  const subtitleFilesPresent = (
    row: (typeof rawPendingRows)[number],
    map: Record<string, PathStatus>
  ) => {
    const subtitles = row.entry.file.subtitles ?? [];
    return subtitles.every((name) => {
      const status = map[destinationFileFor(row.plan, name)];
      return Boolean(status?.exists && status.isFile);
    });
  };
  const alreadyAtDestination = (row: (typeof rawPendingRows)[number]) => {
    const destination = destFile(row.destinationFile);
    if (!destination) return false;
    if (!subtitleFilesPresent(row, destStatus)) return false;
    if (row.entry.fileState !== 'available') return true;
    const sourceSize = row.entry.file.sizeBytes;
    const destinationSize = destination.sizeBytes ?? null;
    return sourceSize > 0 && destinationSize !== null && sourceSize === destinationSize;
  };
  const pendingRows = rawPendingRows.filter((row) => !alreadyAtDestination(row));
  const doneAtDestinationCount = rawPendingRows.length - pendingRows.length;
  const invalidPendingRows = pendingRows.filter((row) => row.entry.fileState !== 'available');
  const totalPendingBytes = pendingRows.reduce((sum, row) => sum + row.entry.file.sizeBytes, 0);
  const missingDestinationKey = rawPendingRows
    .filter((row) => row.entry.fileState !== 'available')
    .map((row) => row.destinationFile)
    .join('|');

  const checkDestinations = async () => {
    if (previewRows.length === 0) return;
    setCheckingDest(true);
    try {
      const paths = Array.from(
        new Set(
          previewRows
            .flatMap((row) => [
              row.plan.fullDisplayPath,
              row.destinationFile,
              ...(row.entry.file.subtitles ?? []).map((name) =>
                destinationFileFor(row.plan, name)
              ),
            ])
            .filter(Boolean)
        )
      );
      const statuses = await inspectPaths(paths);
      const next: Record<string, PathStatus> = {};
      for (const status of statuses) next[status.path] = status;
      setDestStatus(next);
    } catch (error) {
      setNotice(toDisplayError(error, 'بررسی مقصد ناموفق بود.'));
    } finally {
      setCheckingDest(false);
    }
  };

  useEffect(() => {
    if (!missingDestinationKey) return;
    void checkDestinations();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [missingDestinationKey]);

  const warningsFor = (row: {
    plan: RoutingPlan;
    entry: Entry;
    item: MediaItem;
    blockedReason: string | null;
    destinationFile: string;
  }): string[] => {
    const warnings: string[] = [];
    if (row.blockedReason) {
      warnings.push(row.blockedReason);
    }
    if (row.entry.fileState !== 'available') {
      warnings.push(
        `مسیر فایل نامعتبر است (${PATH_STATE_LABELS[row.entry.fileState]}): ${row.entry.fileMessage}`
      );
    }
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
    if (destStatus[row.plan.fullDisplayPath]?.exists) {
      warnings.push('پوشه مقصد از قبل وجود دارد؛ فایل‌ها با تأیید موتور انتقال در آن قرار می‌گیرند.');
    }
    const destinationFile = destinationFileFor(row.plan, row.entry.file.fileName);
    const existingDestination = destFile(destinationFile);
    if (existingDestination && !alreadyAtDestination(row)) {
      warnings.push('فایل مقصد از قبل وجود دارد؛ هیچ فایلی بازنویسی نمی‌شود و انتقال باید متوقف یا به مقصد دیگر هدایت شود.');
    }
    const normalizedFile = destinationFile.toLowerCase();
    const sameDestination = previewRows.filter((candidate) => {
      const candidateFolder = candidate.plan.fullDisplayPath.replace(/[\\/]+$/, '');
      const separator = candidate.plan.fullDisplayPath.includes('\\') ? '\\' : '/';
      return `${candidateFolder}${separator}${candidate.entry.file.fileName}`.toLowerCase() === normalizedFile;
    }).length;
    if (sameDestination > 1) {
      warnings.push('چند فایل همین مسیر مقصد را دارند؛ ابتدا نام یا فصل را اصلاح کنید.');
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
      // Re-check the real destination right before queueing: if the same file
      // (same size) is already at the destination it is an already-finished
      // transfer and must not block or error the whole batch.
      const destinationMap: Record<string, PathStatus> = { ...destStatus };
      const destinationPaths = Array.from(
        new Set(
          pendingRows.flatMap((row) => [
            row.destinationFile,
            ...(row.entry.file.subtitles ?? []).map((name) =>
              destinationFileFor(row.plan, name)
            ),
          ])
        )
      );
      for (let offset = 0; offset < destinationPaths.length; offset += 400) {
        const chunk = destinationPaths.slice(offset, offset + 400);
        const statuses = await inspectPaths(chunk);
        for (const status of statuses) destinationMap[status.path] = status;
      }
      setDestStatus(destinationMap);
      const stillPending = pendingRows.filter((row) => {
        const destination = destinationMap[row.destinationFile];
        if (!destination?.exists || !destination.isFile) return true;
        if (!subtitleFilesPresent(row, destinationMap)) return true;
        if (row.entry.fileState !== 'available') return false;
        const destinationSize = destination.sizeBytes ?? null;
        return !(
          row.entry.file.sizeBytes > 0 &&
          destinationSize !== null &&
          destinationSize === row.entry.file.sizeBytes
        );
      });
      if (stillPending.length === 0) {
        setNotice(
          `همه ${pendingRows.length.toLocaleString('fa-IR')} مورد در پوشه مقصد موجود است؛ انتقال جدیدی لازم نیست.`
        );
        setExecResult({ ok: 0, failed: 0 });
        return;
      }
      // Re-check real source files right before any queue write. If one file is
      // invalid, the whole group stops and no transfer is registered.
      let freshStatuses: PathStatus[] = [];
      for (let offset = 0; offset < stillPending.length; offset += 400) {
        const chunk = stillPending.slice(offset, offset + 400);
        freshStatuses = freshStatuses.concat(
          await inspectPaths(chunk.map((row) => row.entry.file.path))
        );
      }
      const gate = evaluateTransferGate(
        stillPending.map((row) => ({
          path: row.entry.file.path,
          expectedSize: row.entry.file.sizeBytes,
        })),
        freshStatuses
      );
      setPathStatuses((prev) => ({ ...prev, ...gate.statusMap }));
      if (!gate.ok) {
        const issueByPath = new Map(
          gate.issues.map((issue) => [normalizePath(issue.path), issue])
        );
        setRawEntries((prev) =>
          prev.map((entry) => {
            const issue = issueByPath.get(normalizePath(entry.file.path));
            if (!issue) return entry;
            return {
              ...entry,
              queueError: `انتقال انجام نشد — ${PATH_STATE_LABELS[issue.state]}: ${issue.message}`,
            };
          })
        );
        setNotice(
          `هیچ فایلی وارد صف انتقال نشد. ${gate.issues.length.toLocaleString('fa-IR')} فایل نامعتبر است: ${gate.issues[0]?.message ?? ''}`
        );
        setExecResult({ ok: 0, failed: gate.issues.length });
        return;
      }
      for (const row of stillPending) {
        const drive = row.plan.drive;
        if (!drive) {
          setRawEntries((prev) =>
            prev.map((entry) =>
              entry.file.path === row.entry.file.path
                ? { ...entry, queueError: row.plan.reason || 'هارد مقصد مشخص نیست.' }
                : entry
            )
          );
          failed += 1;
          continue;
        }
        if (row.blockedReason) {
          setRawEntries((prev) =>
            prev.map((entry) =>
              entry.file.path === row.entry.file.path
                ? { ...entry, queueError: row.blockedReason }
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
          const storedId = await upsertLibraryItem(item);
          // The record must keep its own identity; merging into another record
          // would send the file to a destination the user did not preview.
          if (!storedId || storedId !== item.id) {
            throw new Error(
              'رکورد کتابخانه با شناسه دیگری ادغام شد؛ انتقال متوقف شد و نیاز به بررسی دوباره پیش‌نمایش است.'
            );
          }
          const job = await enqueueTransferJob({
            mediaId: item.id,
            driveId: drive.id,
            deleteSource,
            sourcePath: row.entry.file.path,
            priority: 0,
            // Backend recomputes the destination and stops if it differs from
            // this previewed folder (no silent destination change).
            expectedDestination: row.plan.fullDisplayPath,
            expectedSubtitles: row.entry.file.subtitles,
          });
          setRawEntries((prev) =>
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
          setRawEntries((prev) =>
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
        refreshJobs();
      }
    } catch (error) {
      setNotice(toDisplayError(error, 'اجرای سازمان‌دهی ناموفق بود.'));
    } finally {
      setExecuting(false);
      setExecResult({ ok, failed });
    }
  };

  const reportRows = useMemo(() => {
    const byMedia = new Map(jobs.map((job) => [job.mediaId, job]));
    const rows: Array<{
      key: string;
      fileName: string;
      title: string;
      job: TransferJobView | null;
      entry: Entry | null;
    }> = [];
    const seen = new Set<string>();
    for (const entry of entries) {
      if (!entry.queuedJobId) continue;
      const mediaId = mediaIdForPath(entry.file.path);
      const job = byMedia.get(mediaId) ?? null;
      seen.add(mediaId);
      rows.push({
        key: entry.file.path,
        fileName: entry.file.fileName,
        title: entry.chosen?.titleFa || entry.chosen?.titleEn || job?.title || entry.file.fileName,
        job,
        entry,
      });
    }
    for (const job of jobs) {
      if (!job.mediaId.startsWith('org-') || seen.has(job.mediaId)) continue;
      rows.push({
        key: job.id,
        fileName: job.sourcePath
          ? job.sourcePath.split(/[\\/]/).pop() || job.sourcePath
          : '—',
        title: job.title,
        job,
        entry: null,
      });
    }
    return rows;
  }, [jobs, entries]);

  const reportSummary = useMemo(() => {
    const summary = { queued: 0, running: 0, paused: 0, success: 0, failed: 0, review: 0 };
    for (const row of reportRows) {
      const state = row.job?.state ?? 'queued';
      if (state === 'queued' || state === 'delayed') summary.queued += 1;
      else if (state === 'running' || state === 'finalizing') summary.running += 1;
      else if (state === 'paused') summary.paused += 1;
      else if (state === 'completed') summary.success += 1;
      else if (state === 'failed' || state === 'cancelled') summary.failed += 1;
      else summary.review += 1;
    }
    return summary;
  }, [reportRows]);

  const tabCounts: Record<OrganizerSection, number> = {
    dashboard: stats.ready,
    scan: entries.length,
    review: stats.needsReview + stats.unmatched,
    versions: versionData.groups.length,
    preview: pendingRows.length,
    report: reportRows.length,
  };

  const catalogReady = Boolean(catalogInfo?.exists && catalogInfo.titles > 0);

  // -------------------------------------------------------------------------
  // Sections
  // -------------------------------------------------------------------------

  const renderDashboard = () => {
    const cards: Array<{
      label: string;
      value: number;
      hint: string;
      icon: typeof ScanSearch;
      onClick: () => void;
      tone?: string;
    }> = [
      {
        label: 'فایل‌های اسکن‌شده',
        value: stats.scanned,
        hint: 'ویدیوهای قابل بررسی در آخرین اسکن',
        icon: ScanSearch,
        onClick: () => onSectionChange('scan'),
      },
      {
        label: 'فیلم‌های شناسایی‌شده',
        value: stats.movies,
        hint: 'عنوان فیلم یکتا از کاتالوگ',
        icon: Database,
        onClick: () => openReview('identified'),
      },
      {
        label: 'سریال‌های شناسایی‌شده',
        value: stats.series,
        hint: 'عنوان سریال یکتا از کاتالوگ',
        icon: Layers,
        onClick: () => openReview('identified'),
      },
      {
        label: 'قسمت‌های شناسایی‌شده',
        value: stats.episodes,
        hint: 'قسمت‌های سریال دارای فصل و شماره قسمت',
        icon: ListVideo,
        onClick: () => openReview('identified'),
      },
      {
        label: 'بدون تطبیق',
        value: stats.unmatched,
        hint: 'در کاتالوگ آفلاین پیدا نشد',
        icon: CircleHelp,
        onClick: () => openReview('unknown'),
      },
      {
        label: 'مسیرهای نامعتبر',
        value: stats.invalidPaths,
        hint: 'فایل مفقود، درایو آفلاین یا بدون دسترسی؛ انتقال آن‌ها مسدود است',
        icon: ShieldAlert,
        onClick: () => {
          setStatusFilter('all');
          setOnlyRemaining(false);
          setOnlyInvalid(true);
          onSectionChange('review');
        },
        tone: stats.invalidPaths > 0 ? 'var(--warning)' : undefined,
      },
      {
        label: 'تطبیق فایل‌های باقی‌مانده',
        value: stats.remaining,
        hint: 'بدون عنوان قطعی یا نیازمند بازبینی؛ فقط با انتخاب دستی تأیید می‌شوند',
        icon: CircleHelp,
        onClick: openRemaining,
        tone: stats.remaining > 0 ? 'var(--warning)' : undefined,
      },
      {
        label: 'نیازمند بررسی',
        value: stats.needsReview,
        hint: 'تطبیق قطعی نیست یا خطای فنی دارد',
        icon: AlertTriangle,
        onClick: () => openReview('needs_review'),
        tone: stats.needsReview > 0 ? 'var(--warning)' : undefined,
      },
      {
        label: 'آماده سازمان‌دهی',
        value: stats.ready,
        hint: 'شناسایی‌شده و هنوز به صف نرفته',
        icon: PlayCircle,
        onClick: () => onSectionChange('preview'),
        tone: stats.ready > 0 ? 'var(--accent)' : undefined,
      },
    ];

    return (
      <div className="space-y-4">
        <div className="exo-surface p-3.5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <Database className="h-4 w-4" style={{ color: 'var(--accent)' }} />
              <h2 className="text-[13.5px] font-semibold">کاتالوگ محلی آفلاین</h2>
              {catalogReady ? (
                <span className="exo-badge exo-badge-success">متصل</span>
              ) : (
                <span className="exo-badge exo-badge-warning">در دسترس نیست</span>
              )}
            </div>
            <button type="button" className="exo-btn" onClick={refreshCatalogInfo}>
              <RefreshCw className="h-3.5 w-3.5" />
              بررسی دوباره
            </button>
          </div>
          {catalogInfo ? (
            <>
              <div className="mt-2.5 flex flex-wrap gap-x-5 gap-y-1.5 text-[12px]" style={{ color: 'var(--text-secondary)' }}>
                <span>عنوان: <strong className="font-mono-num">{catalogInfo.titles.toLocaleString('fa-IR')}</strong></span>
                <span>فیلم: <strong className="font-mono-num">{catalogInfo.movies.toLocaleString('fa-IR')}</strong></span>
                <span>سریال: <strong className="font-mono-num">{catalogInfo.series.toLocaleString('fa-IR')}</strong></span>
                <span>پوستر: <strong className="font-mono-num">{catalogInfo.posters.toLocaleString('fa-IR')}</strong></span>
                <span>عنوان با پوستر: <strong className="font-mono-num">{catalogInfo.titlesWithPoster.toLocaleString('fa-IR')}</strong></span>
                <span>لینک فصل/قسمت: <strong className="font-mono-num">{catalogInfo.links.toLocaleString('fa-IR')}</strong></span>
                <span>نسخه ثبت‌شده: <strong className="font-mono-num">{catalogInfo.versions.toLocaleString('fa-IR')}</strong></span>
                <span>جستجوی متنی FTS: {catalogInfo.ftsAvailable ? 'فعال' : 'غیرفعال'}</span>
              </div>
              <p className="mt-2 text-[11px]" style={{ color: 'var(--text-muted)' }}>
                {catalogInfo.message} · فقط‌خواندنی؛ هیچ تغییری در کاتالوگ یا کتابخانه ثبت نمی‌شود.
              </p>
              <p className="font-mono-num mt-1 break-all text-[10.5px]" dir="ltr" style={{ color: 'var(--text-muted)' }}>
                {catalogInfo.dbPath}
              </p>
            </>
          ) : (
            <p className="mt-2 text-[11.5px]" style={{ color: 'var(--text-muted)' }}>
              اطلاعات کاتالوگ هنوز خوانده نشده است.
            </p>
          )}
        </div>

        <div className="exo-surface p-3.5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <Database className="h-4 w-4" style={{ color: 'var(--accent)' }} />
              <h2 className="text-[13.5px] font-semibold">مدیریت داده مرکزی</h2>
              {dataStatus ? (
                <span
                  className={`exo-badge ${dataStatus.state === 'ok' ? 'exo-badge-success' : ['offline', 'volume_mismatch', 'volume_unverified'].includes(dataStatus.state) ? 'exo-badge-warning' : 'exo-badge-danger'}`}
                >
                  {dataStatus.state === 'ok'
                    ? 'متصل'
                    : dataStatus.state === 'offline'
                      ? 'درایو آفلاین'
                      : dataStatus.state === 'volume_mismatch'
                        ? 'درایو اشتباه'
                        : dataStatus.state === 'volume_unverified'
                          ? 'هویت درایو تأییدنشده'
                          : dataStatus.state === 'missing'
                            ? 'پیدا نشد'
                            : dataStatus.state === 'invalid'
                              ? 'نامعتبر'
                              : dataStatus.state}
                </span>
              ) : null}
            </div>
            <div className="flex flex-wrap gap-1.5">
              <button
                type="button"
                className="exo-btn"
                onClick={() => void runDataAction('pick')}
                disabled={Boolean(dataBusy)}
              >
                <FolderOpen className="h-3.5 w-3.5" />
                انتخاب پوشه داده
              </button>
              <button
                type="button"
                className="exo-btn"
                onClick={() => void runDataAction('integrity')}
                disabled={Boolean(dataBusy)}
              >
                {dataBusy === 'integrity' ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <ShieldAlert className="h-3.5 w-3.5" />}
                بررسی یکپارچگی
              </button>
              <button
                type="button"
                className="exo-btn"
                onClick={() => void runDataAction('backup')}
                disabled={Boolean(dataBusy)}
              >
                {dataBusy === 'backup' ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Copy className="h-3.5 w-3.5" />}
                پشتیبان‌گیری کاتالوگ
              </button>
              {dataStatus && !dataStatus.savedVolumeId ? (
                <button
                  type="button"
                  className="exo-btn"
                  onClick={() => void runDataAction('bind')}
                  disabled={Boolean(dataBusy)}
                >
                  ثبت هویت درایو
                </button>
              ) : null}
            </div>
          </div>
          {dataStatus ? (
            <div className="mt-2.5 space-y-1.5">
              <p
                className="text-[12px]"
                style={{ color: dataStatus.state === 'ok' ? 'var(--text-secondary)' : 'var(--warning)' }}
              >
                {dataStatus.message}
              </p>
              <div className="flex flex-wrap gap-x-5 gap-y-1.5 text-[11.5px]" style={{ color: 'var(--text-secondary)' }}>
                <span>
                  وضعیت: <strong>{dataStatus.state === 'ok' ? 'سالم' : 'نیازمند توجه'}</strong>
                </span>
                <span>
                  منبع: <strong>{dataStatus.source === 'configured' ? 'مسیر تنظیم‌شده' : dataStatus.source === 'configured-remapped' ? 'حرف جدید همان درایو' : dataStatus.source === 'app-default' ? 'پوشه برنامه' : 'کشف‌شده'}</strong>
                </span>
                <span>
                  عنوان‌ها: <strong className="font-mono-num">{dataStatus.titles.toLocaleString('fa-IR')}</strong>
                </span>
                {dataStatus.schemaVersion ? (
                  <span>
                    نسخه اسکیما: <strong className="font-mono-num">{dataStatus.schemaVersion}</strong>
                  </span>
                ) : null}
                <span>
                  یکپارچگی:{' '}
                  <strong>
                    {dataStatus.integrityChecked
                      ? dataStatus.integrityOk
                        ? 'سالم'
                        : 'ناموفق'
                      : 'بررسی نشده'}
                  </strong>
                </span>
                <span>
                  درایو: <strong>{dataStatus.volumeConnected ? 'متصل' : 'آفلاین'}</strong>
                  {dataStatus.volumeId ? ` (${dataStatus.volumeId})` : ''}
                </span>
                {dataStatus.savedVolumeId ? (
                  <span>
                    هویت ثبت‌شده: <strong dir="ltr" className="font-mono-num text-[10.5px]">{dataStatus.savedVolumeId}</strong>
                  </span>
                ) : (
                  <span style={{ color: 'var(--warning)' }}>هویت درایو هنوز ثبت نشده است.</span>
                )}
                {dataStatus.freeBytes > 0 ? (
                  <span>
                    فضای آزاد: <strong className="font-mono-num">{humanBytes(dataStatus.freeBytes)}</strong>
                  </span>
                ) : null}
              </div>
              <p className="font-mono-num break-all text-[10.5px]" dir="ltr" style={{ color: 'var(--text-muted)' }}>
                {dataStatus.catalogDbPath}
              </p>
              <p className="font-mono-num break-all text-[10.5px]" dir="ltr" style={{ color: 'var(--text-muted)' }}>
                پشتیبان‌ها: {dataStatus.backupsDir} · کتابخانه: {dataStatus.libraryDbPath}
              </p>
            </div>
          ) : (
            <p className="mt-2 text-[11.5px]" style={{ color: 'var(--text-muted)' }}>
              وضعیت مدیر داده هنوز خوانده نشده است.
            </p>
          )}
        </div>

        <div className="grid gap-2.5 sm:grid-cols-2 lg:grid-cols-4">
          {cards.map((card) => {
            const Icon = card.icon;
            return (
              <button
                key={card.label}
                type="button"
                onClick={card.onClick}
                className="exo-surface p-3.5 text-right transition-colors hover:bg-white/[0.03]"
              >
                <div className="flex items-center justify-between gap-2">
                  <span className="text-[12px] font-medium" style={{ color: 'var(--text-secondary)' }}>
                    {card.label}
                  </span>
                  <Icon className="h-4 w-4" style={{ color: card.tone || 'var(--text-muted)' }} />
                </div>
                <p className="font-mono-num mt-1 text-[24px] font-semibold" style={{ color: card.tone || 'var(--text)' }}>
                  {card.value.toLocaleString('fa-IR')}
                </p>
                <p className="mt-0.5 text-[10.5px] leading-relaxed" style={{ color: 'var(--text-muted)' }}>
                  {card.hint}
                </p>
              </button>
            );
          })}
        </div>

        <div className="exo-surface flex flex-wrap items-center justify-between gap-2 p-3.5">
          <p className="text-[11.5px]" style={{ color: 'var(--text-secondary)' }}>
            مسیر پیشنهادی: اسکن منابع ← شناسایی و تطبیق ← پیش‌نمایش ← اجرا و گزارش.
            {' '}هیچ عملیاتی بدون تأیید شما اجرا نمی‌شود.
          </p>
          <div className="flex gap-1.5">
            <button type="button" className="exo-btn" onClick={() => onSectionChange('scan')}>
              <ScanSearch className="h-3.5 w-3.5" />
              اسکن منابع
            </button>
            <button type="button" className="exo-btn exo-btn-primary" onClick={() => onSectionChange('review')}>
              شناسایی و تطبیق
            </button>
          </div>
        </div>
      </div>
    );
  };

  const renderScan = () => (
    <div className="space-y-4">
      <div className="exo-surface p-4">
        <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 className="text-[13.5px] font-semibold">اسکن منابع (فقط‌خواندنی)</h2>
            <p className="mt-0.5 text-[11.5px]" style={{ color: 'var(--text-muted)' }}>
              اسکن هیچ فایلی را تغییر، جابه‌جا یا حذف نمی‌کند. می‌توانید چند پوشه یا هارد را هم‌زمان اضافه کنید.
            </p>
          </div>
          <div className="flex flex-wrap gap-1.5">
            <button type="button" className="exo-btn" onClick={() => void addRoot()}>
              <FolderPlus className="h-3.5 w-3.5" />
              افزودن پوشه یا هارد
            </button>
            <button type="button" className="exo-btn" onClick={() => void addExclude()}>
              <FolderOpen className="h-3.5 w-3.5" />
              افزودن مسیر مستثنا
            </button>
          </div>
        </div>

        <div className="grid gap-3 md:grid-cols-2">
          <div>
            <p className="exo-section-label mb-1.5">مسیرهای منبع ({roots.length})</p>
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
            <p className="exo-section-label mb-1.5">مسیرهای مستثنا ({excludes.length})</p>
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
            {scanning ? 'در حال اسکن و شناسایی...' : stats.scanned > 0 ? 'شروع دوباره اسکن' : 'شروع اسکن و شناسایی'}
          </button>
          {scanning ? (
            <button type="button" className="exo-btn" onClick={handleCancelScan}>
              توقف اسکن
            </button>
          ) : null}
          {scanning ? (
            <span className="font-mono-num text-[11.5px]" style={{ color: 'var(--text-secondary)' }}>
              {scanProgress.toLocaleString('fa-IR')} فایل اسکن شد
              {identifyProgress.total > 0
                ? ` · شناسایی ${identifyProgress.done.toLocaleString('fa-IR')} از ${identifyProgress.total.toLocaleString('fa-IR')}`
                : ''}
            </span>
          ) : null}
        </div>

        {scanning && identifyProgress.total > 0 ? (
          <div className="mt-2 h-1.5 overflow-hidden rounded-full" style={{ background: 'var(--border)' }}>
            <div
              className="h-full rounded-full transition-[width]"
              style={{
                width: `${Math.round((identifyProgress.done / Math.max(1, identifyProgress.total)) * 100)}%`,
                background: 'var(--accent)',
              }}
            />
          </div>
        ) : null}

        {scanInfo ? (
          <div className="mt-3 flex flex-wrap gap-x-4 gap-y-1 text-[11.5px]" style={{ color: 'var(--text-muted)' }}>
            <span>فایل ویدیویی: {scanInfo.files.length.toLocaleString('fa-IR')}</span>
            <span>نادیده (تریلر/نمونه/غیرویدیو): {scanInfo.skippedOther.toLocaleString('fa-IR')}</span>
            <span>مستثنا: {scanInfo.skippedExcluded.toLocaleString('fa-IR')}</span>
            {scanInfo.truncated ? <span style={{ color: 'var(--warning)' }}>سقف ۲۰٬۰۰۰ فایل رسید؛ اسکن متوقف شد.</span> : null}
            {scanInfo.cancelled ? <span style={{ color: 'var(--warning)' }}>اسکن به درخواست شما متوقف شد.</span> : null}
            {scanInfo.errors.map((error) => (
              <span key={error} style={{ color: 'var(--danger)' }}>{error}</span>
            ))}
          </div>
        ) : null}
        {!scanning && stats.scanned > 0 ? (
          <div className="mt-3 flex items-center justify-between gap-2 rounded-md px-3 py-2 text-[11.5px]" style={{ background: 'var(--elevated)', color: 'var(--text-secondary)' }}>
            <span>
              نتیجه: {stats.scanned.toLocaleString('fa-IR')} فایل اسکن‌شده، {counts.identified.toLocaleString('fa-IR')} شناسایی‌شده، {stats.needsReview.toLocaleString('fa-IR')} نیازمند بررسی، {stats.unmatched.toLocaleString('fa-IR')} بدون تطبیق.
            </span>
            <button type="button" className="exo-btn" onClick={() => onSectionChange('review')}>
              مشاهده شناسایی و تطبیق
            </button>
          </div>
        ) : null}
        {!scanning && stats.scanned === 0 ? (
          <p className="mt-3 rounded-md border border-dashed px-3 py-3 text-[11.5px]" style={{ borderColor: 'var(--border)', color: 'var(--text-muted)' }}>
            برای شروع، یک پوشه منبع انتخاب کنید و «شروع اسکن و شناسایی» را بزنید. تصمیم‌ها و نتایج اسکن قبلی ذخیره می‌مانند و با شروع اسکن جدید جایگزین می‌شوند.
          </p>
        ) : null}
      </div>
    </div>
  );

  const renderReview = () => (
    <div className="space-y-3">
      <SeriesOrganizationPanel
        entries={entries}
        seriesTrees={seriesTrees}
        legacyGroups={legacyGroups}
        manualGroups={manualGroups}
        onDecision={updateDecision}
        onManualGroup={updateManualGroup}
        onSelectEntry={(path) => {
          setStatusFilter('all');
          setOnlyInvalid(false);
          setOnlyRemaining(false);
          setSelectedPath(path);
        }}
      />
      <div className="grid gap-3 lg:grid-cols-[minmax(0,1fr)_420px]">
      <div className="min-w-0 space-y-2">
        <div className="exo-surface p-2.5">
          <div className="flex flex-wrap items-center gap-1.5">
            <button
              type="button"
              className="exo-btn"
              style={statusFilter === 'all' && !onlyInvalid && !onlyRemaining ? { background: 'var(--accent-soft)', color: 'var(--text)' } : undefined}
              onClick={() => {
                setStatusFilter('all');
                setOnlyInvalid(false);
                setOnlyRemaining(false);
              }}
            >
              همه <span className="font-mono-num">{entries.length}</span>
            </button>
            <button
              type="button"
              className="exo-btn"
              style={onlyRemaining ? { background: 'var(--accent-soft)', color: 'var(--accent)' } : undefined}
              title="فقط فایل‌های بدون تطبیق قطعی یا نیازمند بازبینی؛ تطبیق مشکوک خودکار تأیید نمی‌شود و تصمیم دستی حفظ می‌ماند"
              onClick={() => {
                setStatusFilter('all');
                setOnlyInvalid(false);
                setOnlyRemaining((value) => !value);
              }}
            >
              تطبیق فایل‌های باقی‌مانده <span className="font-mono-num">{stats.remaining}</span>
            </button>
            <button
              type="button"
              className="exo-btn"
              style={onlyInvalid ? { background: 'var(--accent-soft)', color: 'var(--warning)' } : undefined}
              onClick={() => {
                setStatusFilter('all');
                setOnlyRemaining(false);
                setOnlyInvalid((value) => !value);
              }}
            >
              مسیر نامعتبر <span className="font-mono-num">{stats.invalidPaths}</span>
            </button>
            {(Object.keys(STATUS_LABELS) as Classification[]).map((status) =>
              counts[status] > 0 ? (
                <button
                  key={status}
                  type="button"
                  className="exo-btn"
                  style={statusFilter === status && !onlyInvalid && !onlyRemaining ? { background: 'var(--accent-soft)', color: 'var(--text)' } : undefined}
                  onClick={() => {
                    setStatusFilter(status);
                    setOnlyInvalid(false);
                    setOnlyRemaining(false);
                  }}
                >
                  {STATUS_LABELS[status]} <span className="font-mono-num">{counts[status]}</span>
                </button>
              ) : null
            )}
          </div>
          <div className="exo-input mt-2 flex h-8 items-center gap-2 px-2.5">
            <Search className="h-3.5 w-3.5 shrink-0" style={{ color: 'var(--text-muted)' }} />
            <input
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              placeholder="جستجو در نام فایل، مسیر یا عنوان..."
              className="w-full bg-transparent text-[12px] outline-none"
              style={{ color: 'var(--text)' }}
            />
          </div>
          <div className="mt-2 flex flex-wrap items-center justify-between gap-2">
            <button
              type="button"
              className="exo-btn"
              disabled={checkingPaths}
              onClick={() => void revalidatePaths(rawEntries.map((entry) => entry.file.path))}
            >
              {checkingPaths ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <RefreshCw className="h-3.5 w-3.5" />}
              بررسی مجدد مسیرها
            </button>
            <span className="text-[11px]" style={{ color: stats.invalidPaths > 0 ? 'var(--warning)' : 'var(--text-muted)' }}>
              {stats.invalidPaths > 0
                ? `${stats.invalidPaths.toLocaleString('fa-IR')} مسیر نامعتبر؛ اطلاعات شناسایی و تصمیم‌های دستی حفظ شده‌اند.`
                : 'همه مسیرها در دسترس‌اند.'}
            </span>
          </div>
        </div>

        {entries.length === 0 ? (
          <div className="exo-surface p-6 text-center text-[12.5px]" style={{ color: 'var(--text-secondary)' }}>
            هنوز فایلی اسکن نشده است. از بخش «اسکن منابع» شروع کنید.
          </div>
        ) : listEntries.length === 0 ? (
          <div className="exo-surface p-6 text-center text-[12.5px]" style={{ color: 'var(--text-secondary)' }}>
            موردی با این فیلتر پیدا نشد.
          </div>
        ) : (
          <div className="max-h-[66vh] space-y-1.5 overflow-y-auto exo-scroll">
            {listEntries.slice(0, 400).map((entry) => {
              const selected = selectedPath === entry.file.path;
              const chosen = entry.chosen;
              const tech = parseTech(
                entry.file.fileName,
                entry.result,
                entry.file.relativePath || entry.file.path,
                entry.decision
              );
              const inLib = titleIsInLibrary(chosen, library);
              return (
                <button
                  key={entry.file.path}
                  type="button"
                  onClick={() => setSelectedPath(entry.file.path)}
                  className="flex w-full items-start gap-2.5 border px-2.5 py-2 text-right transition-colors hover:bg-white/[0.04]"
                  style={{
                    borderColor: selected ? 'rgba(41,151,213,0.55)' : 'var(--border)',
                    background: selected ? 'var(--accent-soft)' : 'var(--surface, var(--elevated))',
                    borderRadius: 8,
                  }}
                >
                  <CatalogPoster
                    path={chosen?.posterPath}
                    title={chosen?.titleFa || chosen?.titleEn || entry.file.fileName}
                    kind={chosen?.kind}
                    className="h-[62px] w-[42px] shrink-0 rounded object-cover"
                  />
                  <span className="min-w-0 flex-1">
                    <span className="flex flex-wrap items-center gap-1.5">
                      <span className="text-[12.5px] font-medium">
                        {chosen ? chosen.titleFa || chosen.titleEn : entry.result?.parsedTitle || 'بدون عنوان'}
                      </span>
                      {chosen?.titleEn && chosen.titleEn !== chosen.titleFa ? (
                        <span className="font-latin text-[11px]" style={{ color: 'var(--text-secondary)' }}>
                          {chosen.titleEn}
                        </span>
                      ) : null}
                      {chosen?.year ? <span className="font-mono-num text-[11px]" style={{ color: 'var(--text-secondary)' }}>{chosen.year}</span> : null}
                      {chosen ? (
                        <span className="exo-badge">{chosen.kind === 'series' ? 'سریال' : 'فیلم'}</span>
                      ) : null}
                    </span>
                    <span className="mt-0.5 block truncate font-latin text-[10.5px]" dir="ltr" style={{ color: 'var(--text-muted)' }}>
                      {entry.file.fileName}
                    </span>
                    {entry.fileState !== 'available' ? (
                      <span className="mt-0.5 block truncate text-[10.5px]" style={{ color: 'var(--warning)' }}>
                        {PATH_STATE_LABELS[entry.fileState]}: {entry.fileMessage}
                      </span>
                    ) : null}
                    {chosen ? (
                      <span className="mt-0.5 block truncate text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
                        {chosen.genres.slice(0, 3).join('، ')}
                        {chosen.countries.length ? ` · ${chosen.countries.slice(0, 2).join('، ')}` : ''}
                        {tech.quality ? ` · ${tech.quality}p` : ''}
                        {tech.season !== null ? ` · S${String(tech.season).padStart(2, '0')}` : ''}
                        {tech.episode !== null ? ` E${String(tech.episode).padStart(2, '0')}` : ''}
                        {entry.result?.release?.episodeDate ? ` · ${entry.result.release.episodeDate}` : ''}
                        {entry.result?.release?.edition ? ` · ${entry.result.release.edition}` : ''}
                        {entry.result?.release?.tags?.length ? ` · ${entry.result.release.tags.join(' · ')}` : ''}
                      </span>
                    ) : entry.result?.reason ? (
                      <span className="mt-0.5 block truncate text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
                        {entry.result.reason}
                      </span>
                    ) : null}
                    {entry.result || entry.decision ? (
                      <span className="mt-0.5 flex flex-wrap gap-x-2.5 text-[10px]">
                        <span>{recognitionBand(entry)}</span>
                        {entry.result && entry.result.confidence > 0 ? (
                          <span className="font-mono-num" style={{ color: 'var(--text-secondary)' }}>
                            اطمینان {Math.round(entry.confidence * 100)}٪
                          </span>
                        ) : null}
                        {entry.result?.matchedBy ? (
                          <span style={{ color: 'var(--text-muted)' }}>
                            {MATCH_METHOD_LABELS[entry.result.matchedBy] ?? entry.result.matchedBy}
                          </span>
                        ) : null}
                        {chosen ? (
                          inLib ? (
                            <span style={{ color: 'var(--success, #4ade80)' }}>در کتابخانه</span>
                          ) : (
                            <span style={{ color: 'var(--text-muted)' }}>در کتابخانه نیست</span>
                          )
                        ) : null}
                      </span>
                    ) : null}
                  </span>
                  <span className="flex shrink-0 flex-col items-end gap-1">
                    <span className={`exo-badge ${STATUS_TONES[entry.status]}`}>{STATUS_LABELS[entry.status]}</span>
                    {entry.fileState !== 'available' ? (
                      <span className={`exo-badge ${PATH_STATE_TONES[entry.fileState]}`}>{PATH_STATE_LABELS[entry.fileState]}</span>
                    ) : null}
                    <span className="font-mono-num text-[10px]" style={{ color: 'var(--text-muted)' }}>
                      {humanBytes(entry.file.sizeBytes)}
                    </span>
                  </span>
                </button>
              );
            })}
            {listEntries.length > 400 ? (
              <p className="px-2 py-1.5 text-[11px]" style={{ color: 'var(--text-muted)' }}>
                نمایش ۴۰۰ مورد از {listEntries.length.toLocaleString('fa-IR')} مورد؛ از جستجو یا فیلتر وضعیت استفاده کنید.
              </p>
            ) : null}
          </div>
        )}
      </div>

      <div className="min-w-0 lg:sticky lg:top-0 lg:self-start">
        <CatalogDetailPanel
          entry={selectedEntry}
          library={library}
          catalogAvailable={catalogReady}
          busy={Boolean(selectedEntry && busyPath === selectedEntry.file.path)}
          onDecision={updateDecision}
          onRetry={(entry) => void retryEntry(entry)}
          onReveal={(path) => void handleReveal(path)}
          pathStatus={selectedEntry?.pathStatus ?? null}
        />
      </div>
      </div>
    </div>
  );

  const renderVersions = () => (
    <div className="space-y-3">
      <div className="exo-surface p-3.5 text-[12px]" style={{ color: 'var(--text-secondary)' }}>
        نسخه‌های مختلف یک فیلم یا قسمت کنار هم نمایش داده می‌شوند. هیچ نسخه‌ای فقط به دلیل شباهت عنوان حذف نمی‌شود؛
        موارد تکراری واقعی (کیفیت و زبان یکسان برای یک قسمت) فقط علامت‌گذاری می‌شوند.
        {' '}گروه‌ها: <span className="font-mono-num">{versionData.groups.length.toLocaleString('fa-IR')}</span>
        {' '}· نسخه‌های اضافی تکراری: <span className="font-mono-num">{versionData.duplicateCount.toLocaleString('fa-IR')}</span>
      </div>
      {versionData.groups.length === 0 ? (
        <div className="exo-surface p-6 text-center text-[12.5px]" style={{ color: 'var(--text-secondary)' }}>
          هنوز اثر شناسایی‌شده‌ای برای مقایسه نسخه‌ها نیست.
        </div>
      ) : (
        versionData.groups.map((group) => (
          <div key={group.key} className="exo-surface overflow-hidden">
            <div className="flex flex-wrap items-center gap-3 border-b p-3" style={{ borderColor: 'var(--border)' }}>
              <CatalogPoster
                path={group.title.posterPath}
                title={group.title.titleFa || group.title.titleEn}
                kind={group.title.kind}
                className="h-[68px] w-[46px] shrink-0 rounded object-cover"
              />
              <div className="min-w-0 flex-1">
                <p className="flex flex-wrap items-center gap-1.5 text-[13px] font-semibold">
                  {group.title.titleFa || group.title.titleEn}
                  {group.title.year ? <span className="font-mono-num text-[11.5px]" style={{ color: 'var(--text-secondary)' }}>{group.title.year}</span> : null}
                  <span className="exo-badge">{group.title.kind === 'series' ? 'سریال' : 'فیلم'}</span>
                  {group.season !== null ? (
                    <span className="font-mono-num exo-badge exo-badge-accent">
                      فصل {group.season}{group.episode !== null ? ` · قسمت ${group.episode}` : ''}
                    </span>
                  ) : null}
                  {group.hasDuplicates ? (
                    <span className="exo-badge exo-badge-warning">نسخه تکراری دارد</span>
                  ) : group.qualities.length > 1 || group.audios.length > 1 ? (
                    <span className="exo-badge exo-badge-success">چند نسخه متفاوت</span>
                  ) : null}
                </p>
                <p className="mt-0.5 text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
                  کیفیت‌های موجود در فایل‌ها: {group.qualities.length ? group.qualities.map((q) => `${q}p`).join('، ') : 'نامشخص'}
                  {' · '}زبان‌ها: {group.audios.map((audio) => AUDIO_LABELS[audio]).join('، ')}
                  {group.title.qualities.length ? ` · کیفیت کاتالوگ: ${group.title.qualities.map((q) => `${q}p`).join('، ')}` : ''}
                </p>
              </div>
            </div>
            <div className="divide-y" style={{ borderColor: 'var(--border)' }}>
              {group.items.map((item) => (
                <div key={item.entry.file.path} className="flex flex-wrap items-center justify-between gap-2 px-3 py-2">
                  <div className="min-w-0 flex-1">
                    <p className="truncate text-[12px] font-medium" dir="ltr">{item.entry.file.fileName}</p>
                    <p className="mt-0.5 flex flex-wrap gap-x-2.5 text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
                      <span>{item.quality ? `${item.quality}p` : 'کیفیت نامشخص'}</span>
                      <span>{AUDIO_LABELS[item.audio]}</span>
                      <span className="font-mono-num">{humanBytes(item.entry.file.sizeBytes)}</span>
                      <span className={`exo-badge ${STATUS_TONES[item.entry.status]}`}>{STATUS_LABELS[item.entry.status]}</span>
                      {item.entry.fileState !== 'available' ? (
                        <span className={`exo-badge ${PATH_STATE_TONES[item.entry.fileState]}`}>{PATH_STATE_LABELS[item.entry.fileState]}</span>
                      ) : null}
                      {item.entry.queuedJobId ? <span className="exo-badge exo-badge-accent">در صف انتقال</span> : null}
                      {item.duplicate ? <span className="exo-badge exo-badge-warning">کیفیت/زبان یکسان (نیازمند بررسی هش)</span> : null}
                    </p>
                  </div>
                  <div className="flex shrink-0 items-center gap-1">
                    <button
                      type="button"
                      className="exo-btn"
                      onClick={() => {
                        setStatusFilter('all');
                        setOnlyInvalid(false);
                        setOnlyRemaining(false);
                        setSelectedPath(item.entry.file.path);
                        onSectionChange('review');
                      }}
                    >
                      بررسی تطبیق
                    </button>
                    {!item.entry.decision || item.entry.decision.action !== 'ignore' ? (
                      <button
                        type="button"
                        className="exo-btn"
                        onClick={() => updateDecision(item.entry.file.path, { action: 'ignore', at: Date.now() })}
                      >
                        نادیده گرفتن
                      </button>
                    ) : (
                      <button
                        type="button"
                        className="exo-btn"
                        onClick={() => updateDecision(item.entry.file.path, null)}
                      >
                        بازگردانی
                      </button>
                    )}
                  </div>
                </div>
              ))}
            </div>
          </div>
        ))
      )}
    </div>
  );

  const renderPreview = () => (
    <div className="space-y-4">
      <ReadOnlyPreviewPanel summary={previewSummary} entries={entries} />
      <div className="exo-surface p-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h2 className="text-[13.5px] font-semibold">پیش‌نمایش سازمان‌دهی</h2>
            <p className="mt-0.5 text-[11.5px]" style={{ color: 'var(--text-muted)' }}>
              فقط موارد شناسایی‌شده یا تأییدشده وارد صف انتقال می‌شوند؛ انتقال واقعی با همان موتور انتقال موجود انجام می‌شود.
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
            <button
              type="button"
              className="exo-btn"
              disabled={checkingPaths}
              onClick={() => void revalidatePaths(rawEntries.map((entry) => entry.file.path))}
            >
              {checkingPaths ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <RefreshCw className="h-3.5 w-3.5" />}
              بررسی مجدد مسیرها
            </button>
          </div>
        </div>

        <div className="mt-4 grid gap-2 sm:grid-cols-3">
          <div className="rounded-lg px-3 py-2" style={{ background: 'var(--elevated)', border: '1px solid var(--border)' }}>
            <p className="text-[10.5px]" style={{ color: 'var(--text-muted)' }}>آماده اجرا</p>
            <p className="font-mono-num mt-1 text-[18px] font-semibold leading-none">
              {pendingRows.length.toLocaleString('fa-IR')}
            </p>
          </div>
          <div className="rounded-lg px-3 py-2" style={{ background: 'var(--elevated)', border: '1px solid var(--border)' }}>
            <p className="text-[10.5px]" style={{ color: 'var(--text-muted)' }}>حجم کل</p>
            <p className="font-mono-num mt-1 text-[18px] font-semibold leading-none">
              {humanBytes(totalPendingBytes)}
            </p>
          </div>
          <div className="flex items-center justify-between gap-2 rounded-lg px-3 py-2" style={{ background: 'var(--elevated)', border: '1px solid var(--border)' }}>
            <div>
              <p className="text-[10.5px]" style={{ color: 'var(--text-muted)' }}>نوع عملیات</p>
              <p className="mt-1 text-[12.5px] font-medium">
                {deleteSource ? 'انتقال' : 'کپی'}
              </p>
            </div>
            <div role="group" aria-label="نوع عملیات انتقال" className="flex items-center gap-0.5 rounded-lg border border-white/[0.08] bg-[#191f2a] p-0.5">
              <button
                type="button"
                aria-pressed={deleteSource}
                onClick={() => setDeleteSource(true)}
                className={`rounded-md px-2.5 py-1 text-[11px] font-medium transition-colors ${
                  deleteSource ? 'bg-[#263144] text-white shadow-sm' : 'text-white/55 hover:text-white/85'
                }`}
              >
                انتقال
              </button>
              <button
                type="button"
                aria-pressed={!deleteSource}
                onClick={() => setDeleteSource(false)}
                className={`rounded-md px-2.5 py-1 text-[11px] font-medium transition-colors ${
                  !deleteSource ? 'bg-[#263144] text-white shadow-sm' : 'text-white/55 hover:text-white/85'
                }`}
              >
                کپی
              </button>
            </div>
          </div>
        </div>
        <p className="mt-1.5 text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
          {deleteSource
            ? 'در همان هارد جابه‌جایی آنی (rename) انجام می‌شود؛ در هارد دیگر کپی، تأیید هش و سپس حذف مبدأ.'
            : 'مبدأ دست‌نخورده می‌ماند؛ فایل‌ها فقط کپی می‌شوند.'}
        </p>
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
        {invalidPendingRows.length > 0 ? (
          <div
            className="mt-3 rounded-md border px-3 py-2 text-[11.5px]"
            style={{ borderColor: 'var(--warning)', color: 'var(--warning)' }}
          >
            <p className="flex items-center gap-1.5 font-medium">
              <AlertTriangle className="h-3.5 w-3.5 shrink-0" />
              انتقال غیرفعال است: {invalidPendingRows.length.toLocaleString('fa-IR')} فایل نامعتبر است.
            </p>
            <ul className="mt-1 space-y-0.5">
              {invalidPendingRows.slice(0, 5).map((row) => (
                <li key={row.entry.file.path} className="truncate">
                  <span dir="ltr">{row.entry.file.path}</span> — {PATH_STATE_LABELS[row.entry.fileState]}: {row.entry.fileMessage}
                </li>
              ))}
            </ul>
            {invalidPendingRows.length > 5 ? (
              <p className="mt-1">
                و {(invalidPendingRows.length - 5).toLocaleString('fa-IR')} مورد دیگر. پس از اتصال مجدد هارد یا اصلاح مسیر، «بررسی مجدد مسیرها» را بزنید.
              </p>
            ) : (
              <p className="mt-1">پس از اتصال مجدد هارد یا اصلاح مسیر، «بررسی مجدد مسیرها» را بزنید.</p>
            )}
          </div>
        ) : null}
        {doneAtDestinationCount > 0 ? (
          <p className="mt-2 text-[11.5px]" style={{ color: 'var(--text-secondary)' }}>
            {doneAtDestinationCount.toLocaleString('fa-IR')} مورد در پوشه مقصد موجود است (قبلاً منتقل شده یا نسخه تکراری با همان حجم)؛ از صف انتقال کنار گذاشته شد.
          </p>
        ) : null}
      </div>

      {previewRows.length === 0 ? (
        <div className="exo-surface p-6 text-center text-[12.5px]" style={{ color: 'var(--text-secondary)' }}>
          هنوز موردی آماده اجرا نیست. ابتدا در بخش «شناسایی و تطبیق» فایل‌ها را بررسی و تأیید کنید.
        </div>
      ) : (
        <div className="exo-surface overflow-hidden">
          <div className="max-h-[54vh] overflow-y-auto exo-scroll">
            {previewRows.map((row) => {
              const warnings = warningsFor(row);
              const done = Boolean(row.entry.queuedJobId);
              const tech = parseTech(
                row.entry.file.fileName,
                row.entry.result,
                row.entry.file.relativePath || row.entry.file.path,
                row.entry.decision
              );
              return (
                <div key={row.entry.file.path} className="border-b px-3 py-2.5" style={{ borderColor: 'var(--border)' }}>
                  <div className="flex flex-wrap items-start justify-between gap-2">
                    <div className="flex min-w-0 flex-1 items-start gap-2.5">
                      <CatalogPoster
                        path={row.entry.chosen?.posterPath}
                        title={row.entry.chosen?.titleFa || row.entry.file.fileName}
                        kind={row.entry.chosen?.kind}
                        className="h-[58px] w-[40px] shrink-0 rounded object-cover"
                      />
                      <div className="min-w-0 flex-1">
                        <p className="truncate text-[12.5px] font-medium">
                          {row.entry.chosen?.titleFa || row.entry.chosen?.titleEn}
                          {row.entry.chosen?.year ? ` (${row.entry.chosen.year})` : ''}
                          {tech.quality ? ` · ${tech.quality}p` : ''}
                        </p>
                        <p className="truncate font-latin text-[10.5px]" dir="ltr" style={{ color: 'var(--text-muted)' }}>
                          {row.entry.file.path}
                        </p>
                        <p className="mt-1 flex flex-wrap items-center gap-1 text-[11px]" style={{ color: 'var(--text-secondary)' }}>
                          <span>مسیر پیشنهادی:</span>
                          <span className="break-all" dir="ltr">{row.plan.fullDisplayPath || '—'}</span>
                          {row.entry.file.subtitles?.map(name =>
                            <span className="block break-all text-xs" key={name}>زیرنویس همراه <bdi>{name}</bdi></span>
                          )}
                        </p>
                        <p className="mt-0.5 flex flex-wrap items-center gap-x-3 text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
                          <span>هارد: {row.plan.drive?.name || 'نامشخص'}</span>
                          <span className="font-mono-num">{humanBytes(row.entry.file.sizeBytes)}</span>
                          <span>
                            تطبیق: {row.entry.decision?.manual ? 'دستی' : MATCH_METHOD_LABELS[row.entry.result?.matchedBy ?? ''] ?? 'خودکار'}
                            {` (${Math.round((row.entry.confidence || 0) * 100)}٪)`}
                          </span>
                          <span>نوع: {deleteSource ? 'انتقال' : 'کپی'}</span>
                          <span>فضای آزاد مقصد: {row.plan.drive ? humanBytes(overview?.drives.find((d) => d.driveId === row.plan.drive?.id)?.allocatableBytes ?? 0) : '—'}</span>
                        </p>
                      </div>
                    </div>
                    <div className="flex shrink-0 flex-col items-end gap-1">
                      {done ? (
                        <span className="exo-badge exo-badge-accent">
                          <CheckCircle2 className="h-3 w-3" />
                          در صف انتقال
                        </span>
                      ) : row.entry.fileState !== 'available' ? (
                        <span
                          className={`exo-badge ${PATH_STATE_TONES[row.entry.fileState]}`}
                          title={row.entry.fileMessage}
                        >
                          {PATH_STATE_LABELS[row.entry.fileState]}
                        </span>
                      ) : row.entry.queueError ? (
                        <span className="exo-badge exo-badge-danger">خطا در صف</span>
                      ) : warnings.length > 0 ? (
                        <span className="exo-badge exo-badge-warning">هشدار</span>
                      ) : (
                        <span className="exo-badge exo-badge-success">آماده</span>
                      )}
                      {!done ? (
                        <div className="flex gap-1">
                          <button
                            type="button"
                            className="exo-btn"
                            onClick={() => {
                              setSelectedPath(row.entry.file.path);
                              onSectionChange('review');
                            }}
                          >
                            اصلاح / تغییر
                          </button>
                          <button
                            type="button"
                            className="exo-btn"
                            onClick={() => updateDecision(row.entry.file.path, { action: 'reject', at: Date.now() })}
                          >
                            رد
                          </button>
                        </div>
                      ) : null}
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
                ? 'در حال بررسی مجدد مسیرها و ثبت کارها در صف انتقال...'
                : invalidPendingRows.length > 0
                ? 'انتقال غیرفعال است تا همه مسیرهای نامعتبر در دسترس شوند؛ هیچ فایلی وارد صف نمی‌شود.'
                : execResult
                ? `${execResult.ok.toLocaleString('fa-IR')} کار در صف ثبت شد، ${execResult.failed.toLocaleString('fa-IR')} مورد ناموفق.`
                : 'پس از تأیید، فایل‌ها با موتور انتقال (رزرو فضا، SHA-256، بازیابی) کپی یا منتقل می‌شوند.'}
            </div>
            <div className="flex items-center gap-1.5">
              {execResult && execResult.ok > 0 ? (
                <>
                  <button type="button" className="exo-btn" onClick={() => onSectionChange('report')}>
                    مشاهده گزارش اجرا
                  </button>
                  <button type="button" className="exo-btn" onClick={onOpenQueue}>
                    صف انتقال
                  </button>
                </>
              ) : null}
              <button
                type="button"
                className="exo-btn exo-btn-primary"
                disabled={executing || pendingRows.length === 0 || invalidPendingRows.length > 0 || checkingPaths}
                title={
                  invalidPendingRows.length > 0
                    ? 'ابتدا مسیرهای نامعتبر را بررسی و رفع کنید.'
                    : undefined
                }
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
  );

  const renderReport = () => (
    <div className="space-y-3">
      <div className="exo-surface p-3.5">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 className="text-[13.5px] font-semibold">اجرای عملیات و گزارش</h2>
            <p className="mt-0.5 text-[11.5px]" style={{ color: 'var(--text-muted)' }}>
              وضعیت واقعی کارهای Organizer در موتور انتقال؛ پیشرفت بر اساس بایت واقعی است.
            </p>
          </div>
          <div className="flex gap-1.5">
            <button type="button" className="exo-btn" onClick={refreshJobs}>
              <RefreshCw className="h-3.5 w-3.5" />
              به‌روزرسانی
            </button>
            <button type="button" className="exo-btn" onClick={onOpenQueue}>
              <ListVideo className="h-3.5 w-3.5" />
              صف کامل انتقال
            </button>
          </div>
        </div>
        <div className="mt-3 flex flex-wrap gap-2 text-[11.5px]">
          <span className="exo-badge">منتظر: <span className="font-mono-num">{reportSummary.queued}</span></span>
          <span className="exo-badge exo-badge-accent">در حال اجرا: <span className="font-mono-num">{reportSummary.running}</span></span>
          <span className="exo-badge exo-badge-warning">متوقف: <span className="font-mono-num">{reportSummary.paused}</span></span>
          <span className="exo-badge exo-badge-success">موفق: <span className="font-mono-num">{reportSummary.success}</span></span>
          <span className="exo-badge exo-badge-danger">ناموفق: <span className="font-mono-num">{reportSummary.failed}</span></span>
          <span className="exo-badge">نیازمند بررسی: <span className="font-mono-num">{reportSummary.review}</span></span>
        </div>
      </div>

      {reportRows.length === 0 ? (
        <div className="exo-surface p-6 text-center text-[12.5px]" style={{ color: 'var(--text-secondary)' }}>
          هنوز عملیاتی از Organizer اجرا نشده است. پس از تأیید در «پیش‌نمایش»، کارها اینجا نمایش داده می‌شوند.
        </div>
      ) : (
        reportRows.map((row) => {
          const job = row.job;
          const state = job?.state ?? 'queued';
          const percent = Math.max(0, Math.min(100, Math.round(job?.percent ?? 0)));
          const tone = JOB_STATE_TONES[state] ?? 'exo-badge';
          return (
            <div key={row.key} className="exo-surface p-3">
              <div className="flex flex-wrap items-start justify-between gap-2">
                <div className="min-w-0 flex-1">
                  <p className="truncate text-[12.5px] font-medium">{row.title}</p>
                  <p className="truncate font-latin text-[10.5px]" dir="ltr" style={{ color: 'var(--text-muted)' }}>
                    {row.fileName}
                  </p>
                  {job?.destinationRoot ? (
                    <p className="mt-0.5 truncate text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
                      مقصد: <span dir="ltr">{job.destinationRoot}</span>
                    </p>
                  ) : null}
                </div>
                <span className={`exo-badge shrink-0 ${tone}`}>
                  {JOB_STATE_LABELS[state] ?? state}
                </span>
              </div>
              {job ? (
                <>
                  <div className="mt-2 h-1.5 overflow-hidden rounded-full" style={{ background: 'var(--border)' }}>
                    <div
                      className="h-full rounded-full transition-[width]"
                      style={{
                        width: `${percent}%`,
                        background: state === 'failed' ? 'var(--danger)' : state === 'completed' ? 'var(--success, #4ade80)' : 'var(--accent)',
                      }}
                    />
                  </div>
                  <div className="mt-1 flex flex-wrap gap-x-4 gap-y-1 text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
                    <span className="font-mono-num">
                      {humanBytes(job.copiedBytes)} از {humanBytes(job.totalBytes)} ({percent}٪)
                    </span>
                    <span className="font-mono-num">
                      فایل {job.filesDone}/{job.filesTotal}
                    </span>
                    {job.speedBps > 0 && (state === 'running' || state === 'finalizing') ? (
                      <span className="font-mono-num">{humanBytes(job.speedBps)}/ثانیه</span>
                    ) : null}
                    {job.etaSeconds > 0 && (state === 'running' || state === 'finalizing') ? (
                      <span className="font-mono-num">زمان تقریبی: {job.etaSeconds} ثانیه</span>
                    ) : null}
                    {job.message ? <span>{job.message}</span> : null}
                  </div>
                  {job.error ? (
                    <p className="mt-1 text-[11px]" style={{ color: 'var(--danger)' }}>{job.error}</p>
                  ) : null}
                </>
              ) : (
                <p className="mt-1.5 text-[11px]" style={{ color: 'var(--text-muted)' }}>
                  کار در صف ثبت شده؛ جزئیات پیشرفت پس از شروع موتور انتقال نمایش داده می‌شود.
                </p>
              )}
            </div>
          );
        })
      )}
    </div>
  );

  const sectionBody =
    section === 'dashboard'
      ? renderDashboard()
      : section === 'scan'
      ? renderScan()
      : section === 'review'
      ? renderReview()
      : section === 'preview'
      ? renderPreview()
      : renderReport();

  const scanStatusVisible = scanning || scanInfo !== null || stats.scanned > 0;
  const identifyPercent =
    identifyProgress.total > 0
      ? Math.max(0, Math.min(100, Math.round((identifyProgress.done / identifyProgress.total) * 100)))
      : 0;
  const scanStatusBar = scanStatusVisible ? (
    <div
      className="exo-surface mb-3 px-3.5 py-2.5"
      role="status"
      aria-live="polite"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex min-w-0 flex-1 items-start gap-2.5">
          {scanning ? (
            <Loader2 className="mt-0.5 h-4 w-4 shrink-0 animate-spin" style={{ color: 'var(--accent)' }} />
          ) : (
            <CheckCircle2 className="mt-0.5 h-4 w-4 shrink-0" style={{ color: 'var(--success, #4ade80)' }} />
          )}
          <div className="min-w-0 flex-1">
            <p className="text-[12px] font-medium">
              {scanning ? 'اسکن و شناسایی در حال اجرا است' : 'وضعیت آخرین اسکن'}
            </p>
            <p className="mt-0.5 font-mono-num text-[11px]" style={{ color: 'var(--text-secondary)' }}>
              {scanProgress.toLocaleString('fa-IR')} فایل اسکن شد
              {identifyProgress.total > 0
                ? ` · شناسایی ${identifyProgress.done.toLocaleString('fa-IR')} از ${identifyProgress.total.toLocaleString('fa-IR')}`
                : ''}
            </p>
            {scanning && identifyProgress.total > 0 ? (
              <div className="mt-1.5 h-1.5 overflow-hidden rounded-full" style={{ background: 'var(--border)' }}>
                <div
                  className="h-full rounded-full transition-[width]"
                  style={{ width: `${identifyPercent}%`, background: 'var(--accent)' }}
                />
              </div>
            ) : null}
          </div>
        </div>
        <div className="flex shrink-0 items-center gap-1.5">
          {scanning ? (
            <button type="button" className="exo-btn" onClick={handleCancelScan}>
              توقف اسکن
            </button>
          ) : section !== 'scan' ? (
            <button type="button" className="exo-btn" onClick={() => onSectionChange('scan')}>
              مشاهده اسکن
            </button>
          ) : null}
        </div>
      </div>
    </div>
  ) : null;

  return (
    <div className="exo-scroll min-h-0 flex-1 overflow-y-auto" style={{ background: 'var(--bg)' }}>
      <div className="mx-auto max-w-[1400px] px-5 py-5 lg:px-7">
        <div className="mb-4 flex flex-wrap items-end justify-between gap-3">
          <div>
            <h1 className="text-[19px] font-semibold">سازمان‌دهنده هوشمند</h1>
            <p className="mt-1 text-[12px]" style={{ color: 'var(--text-secondary)' }}>
              اتصال واقعی به کاتالوگ آفلاین: شناسایی، بازبینی دستی، پیش‌نمایش و اجرای امن با موتور انتقال
            </p>
          </div>
          <nav className="flex flex-wrap items-center gap-1.5">
            {SEARCH_SECTIONS.map((item) => {
              const Icon = sectionIcon(item.id);
              const active = section === item.id;
              return (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => onSectionChange(item.id)}
                  className="exo-btn"
                  style={
                    active
                      ? { background: 'var(--accent-soft)', color: 'var(--text)', borderColor: 'rgba(41,151,213,0.32)' }
                      : undefined
                  }
                >
                  <Icon className="h-3.5 w-3.5" />
                  {item.label}
                  {tabCounts[item.id] > 0 ? (
                    <span className="font-mono-num text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
                      {tabCounts[item.id].toLocaleString('fa-IR')}
                    </span>
                  ) : null}
                </button>
              );
            })}
          </nav>
        </div>

        {scanStatusBar}

        {notice ? (
          <div className="mb-3 flex items-start justify-between gap-3 rounded-lg border border-amber-500/25 bg-amber-500/10 px-3 py-2 text-[12px] text-amber-100">
            <span className="min-w-0 leading-relaxed">{notice}</span>
            <button type="button" onClick={() => setNotice(null)} className="shrink-0 rounded p-0.5 hover:bg-white/10">
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
        ) : null}

        {sectionBody}
      </div>

      {confirmOpen ? (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4 backdrop-blur-sm" onClick={() => setConfirmOpen(false)}>
          <div className="exo-surface w-full max-w-[520px] p-4" onClick={(event) => event.stopPropagation()}>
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
