import { useDeferredValue, useEffect, useMemo, useRef, useState } from 'react';
import {
  Check,
  CheckCircle2,
  Copy,
  Download,
  Edit3,
  FileVideo,
  FolderCheck,
  FolderOpen,
  HardDrive,
  Loader2,
  Play,
  Plus,
  SlidersHorizontal,
  Terminal,
  Trash2,
  Wand2,
  X,
} from 'lucide-react';
import type {
  DriveCategoryKey,
  MediaItem,
  OrganizationStatus,
  StorageDrive,
} from '../types/media';
import { isSeriesLike } from '../lib/desktop/mediaKind';
import {
  computeRoutingPlan,
  executeBrowserDriveTransfer,
  generateMoveScripts,
  getCategoryLabelFa,
  getConnectedDriveHandle,
  isDirectoryPickerSupported,
  planBulkRouting,
  setConnectedDriveHandle,
} from '../utils/driveOrganizer';
import {
  attachScanFilesToItem,
  formatFileSize,
  getItemSessionFiles,
  scanMediaFilesList,
} from '../utils/mediaScanner';
import {
  addNewEpisodesNative,
  detectSystemDrives,
  itemSourceCandidates,
  moveMediaToDriveNative,
  nativeScanToScannedResult,
  pickAndScanFile,
  pickAndScanMedia,
  pickDirectory,
} from '../lib/desktop/media';
import {
  enqueueTransferJob,
  getStorageOverview,
  inspectPaths,
  revealPath,
  startTransferQueue,
} from '../lib/desktop/api';
import type { StorageOverview } from '../lib/desktop/api';
import { isDesktop } from '../lib/desktop/tauri';
import type { NativeScanResult, PathStatus, SystemDriveInfo } from '../lib/desktop/types';
import { TransferQueuePanel } from './TransferQueuePanel';

interface DrivesWorkspaceProps {
  drives: StorageDrive[];
  library: MediaItem[];
  onSaveDrives: (next: StorageDrive[]) => void;
  onUpdateItem: (updated: MediaItem) => void;
  onBatchUpdateLibrary: (updater: (prev: MediaItem[]) => MediaItem[]) => void;
  onOpenInOrganizer: (itemId: string) => void;
}

type QueueFilter = 'all' | 'ready' | 'moved' | 'needs_file' | 'needs_review' | 'no_trailer' | 'low_space' | 'offline' | 'queued';

const CATEGORY_OPTIONS: Array<{ key: DriveCategoryKey; label: string }> = [
  { key: 'movie', label: 'فیلم سینمایی' },
  { key: 'series', label: 'سریال' },
  { key: 'animation_movie', label: 'انیمیشن سینمایی' },
  { key: 'animation_series', label: 'انیمیشن سریالی' },
];

const TEMPLATE_PRESETS: Array<{ value: string; label: string }> = [
  { value: '{type}/{subtype}/{country}/{title}', label: 'نوع / زیرنوع انیمیشن / کشور / نام اثر' },
  { value: '{type}/{country}/{title}', label: 'نوع / کشور / نام اثر' },
  { value: '{country}/{type}/{title}', label: 'کشور / نوع / نام اثر' },
  { value: '{type}/{title}', label: 'نوع / نام اثر' },
];

function createEmptyDrive(): StorageDrive {
  return {
    id: `drive-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
    name: '',
    rootLabel: 'F:\\CinemaArchive',
    capacityGB: 2000,
    usedGB: 0,
    allowedCategories: ['movie', 'series', 'animation_movie', 'animation_series'],
    preferredCountries: [],
    pathTemplate: '{type}/{subtype}/{country}/{title}',
    isDefault: false,
    createdAt: Date.now(),
  };
}

export function DrivesWorkspace({
  drives,
  library,
  onSaveDrives,
  onUpdateItem,
  onBatchUpdateLibrary,
  onOpenInOrganizer,
}: DrivesWorkspaceProps) {
  const [editingDrive, setEditingDrive] = useState<StorageDrive | null>(null);
  const [countriesDraft, setCountriesDraft] = useState('');
  const [driveConnectTick, setDriveConnectTick] = useState(0);
  const [pickerNotice, setPickerNotice] = useState<string | null>(null);

  const refreshOverview = () => {
    if (!isDesktop()) return;
    void getStorageOverview()
      .then((next) => setStorageOverview(next))
      .catch(() => undefined);
  };

  const [queueFilter, setQueueFilter] = useState<QueueFilter>('all');
  const [storageOverview, setStorageOverview] = useState<StorageOverview | null>(null);
  const [routeSort, setRouteSort] = useState<'default' | 'country' | 'title'>('default');
  const [queueLimit, setQueueLimit] = useState(120);
  const [transferringId, setTransferringId] = useState<string | null>(null);
  const [addingEpisodesId, setAddingEpisodesId] = useState<string | null>(null);
  const [transferProgress, setTransferProgress] = useState<{
    pct: number;
    file: string;
  } | null>(null);
  const [transferFeedback, setTransferFeedback] = useState<string | null>(null);
  const [queueRefreshTick, setQueueRefreshTick] = useState(0);
  const [sourceStatus, setSourceStatus] = useState<Record<string, PathStatus>>({});

  const [showScriptPanel, setShowScriptPanel] = useState(false);
  const [scriptFormat, setScriptFormat] = useState<'powershell' | 'bash'>('powershell');
  const [copiedScript, setCopiedScript] = useState(false);

  // وجود واقعی مسیرهای مبدأ یک‌بار برای کل کتابخانه بررسی می‌شود تا «مسیر در
  // دسترس نیست» دقیقاً از «هارد جدا شده» تفکیک شود و انتقال‌های خاموش نمانند.
  useEffect(() => {
    if (!isDesktop()) return;
    const paths = Array.from(
      new Set(
        // آیتم‌های منتقل‌شده به مسیر مبدأ نیاز ندارند؛ پوشه مقصد مرجع آن‌هاست.
        // برای بقیه، همه مسیرهای ممکن (SQLite، هینت اسکن، فایل اصلی، پوشه فصل)
        // بررسی می‌شوند تا یک مسیر قدیمی هشدار اشتباه نسازد.
        library
          .filter((item) => item.organizationStatus !== 'moved')
          .flatMap((item) => itemSourceCandidates(item))
      )
    );
    if (paths.length === 0) {
      setSourceStatus({});
      return;
    }
    let cancelled = false;
    void inspectPaths(paths)
      .then((results) => {
        if (cancelled) return;
        const next: Record<string, PathStatus> = {};
        for (const status of results) next[status.path] = status;
        setSourceStatus(next);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [library]);

  const attachTargetItemIdRef = useRef<string | null>(null);
  const [detectedDrives, setDetectedDrives] = useState<SystemDriveInfo[]>([]);

  useEffect(() => {
    refreshOverview();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [drives.length, driveConnectTick]);
  const singleFileAttachRef = useRef<HTMLInputElement>(null);
  const folderAttachRef = useRef<HTMLInputElement>(null);

  const totalCapacity = useMemo(
    () => drives.reduce((s, d) => s + (d.capacityGB || 0), 0),
    [drives]
  );
  const totalUsed = useMemo(
    () => drives.reduce((s, d) => s + (d.usedGB || 0), 0),
    [drives]
  );

  // کتابخانه 큰 случая رندر را قفل نکند؛ محاسبه مسیرها با تأخیر انجام می‌شود.
  const deferredLibrary = useDeferredValue(library);

  const plannedItems = useMemo(() => {
    return deferredLibrary.map((item) => {
      const plan = computeRoutingPlan(item, drives);
      const sessionFiles = getItemSessionFiles(item.id);
      const hasMediaMeta =
        Boolean(item.mediaFiles?.primaryFileName) || sessionFiles.length > 0;
      const status: OrganizationStatus =
        item.organizationStatus === 'moved'
          ? 'moved'
          : hasMediaMeta && plan.drive
          ? 'ready'
          : item.organizationStatus || 'unassigned';

      return { item, plan, sessionFiles, hasMediaMeta, status };
    });
  }, [deferredLibrary, drives, driveConnectTick]);

  const filteredQueue = useMemo(() => {
    const filtered = plannedItems.filter((entry) => {
      if (queueFilter === 'ready') return entry.status === 'ready';
      if (queueFilter === 'moved') return entry.status === 'moved';
      if (queueFilter === 'needs_file') return !entry.hasMediaMeta;
      if (queueFilter === 'needs_review') {
        return Boolean(entry.item.needsReview) || (!entry.plan.drive && entry.hasMediaMeta);
      }
      if (queueFilter === 'no_trailer') {
        return (
          !entry.item.trailerUrl?.trim() &&
          !entry.item.mediaFiles?.trailerPath?.trim() &&
          !entry.item.mediaFiles?.primaryFilePath?.toLowerCase().includes('trailer')
        );
      }
      if (queueFilter === 'low_space') {
        return entry.status === 'ready' && !entry.plan.drive;
      }
      if (queueFilter === 'offline') {
        return Boolean(
          entry.item.driveId &&
            storageOverview?.drives.some(
              (view) => view.driveId === entry.item.driveId && !view.online
            )
        );
      }
      if (queueFilter === 'queued') return entry.status === 'ready' && Boolean(entry.plan.drive);
      return true;
    });
    if (routeSort === 'country') {
      return [...filtered].sort((a, b) =>
        (a.item.countries?.[0] || '').localeCompare(b.item.countries?.[0] || '', 'fa')
      );
    }
    if (routeSort === 'title') {
      return [...filtered].sort((a, b) => a.item.title.localeCompare(b.item.title, 'fa'));
    }
    return filtered;
  }, [plannedItems, queueFilter, routeSort, storageOverview]);

  const scriptText = useMemo(
    () =>
      showScriptPanel
        ? generateMoveScripts(
            filteredQueue.map((q) => ({ item: q.item, plan: q.plan })),
            scriptFormat
          )
        : '',
    [filteredQueue, scriptFormat, showScriptPanel]
  );

  // شمارش وضعیت‌ها یک‌بار انجام می‌شود، نه چند بار در هر رندر.
  const statusCounts = useMemo(() => {
    let ready = 0;
    let moved = 0;
    let needsFile = 0;
    for (const entry of plannedItems) {
      if (entry.status === 'ready') ready += 1;
      if (entry.status === 'moved') moved += 1;
      if (!entry.hasMediaMeta) needsFile += 1;
    }
    return { ready, moved, needsFile };
  }, [plannedItems]);

  const assignedCountByDrive = useMemo(() => {
    const counts = new Map<string, number>();
    for (const entry of plannedItems) {
      const driveId = entry.plan.drive?.id;
      if (driveId) counts.set(driveId, (counts.get(driveId) ?? 0) + 1);
    }
    return counts;
  }, [plannedItems]);

  // با کتابخانه‌های بزرگ، رندر همه ردیف‌ها رابط را قفل می‌کند؛ صفحه‌بندی ساده.
  const visibleQueue = useMemo(
    () => filteredQueue.slice(0, queueLimit),
    [filteredQueue, queueLimit]
  );

  const handleOpenDriveEditor = (drive?: StorageDrive) => {
    const target = drive
      ? {
          ...drive,
          allowedCategories: [...drive.allowedCategories],
          preferredCountries: [...drive.preferredCountries],
        }
      : createEmptyDrive();
    setEditingDrive(target);
    setCountriesDraft(target.preferredCountries.join('، '));
  };

  const handleSaveDriveEditor = (e: React.FormEvent) => {
    e.preventDefault();
    if (!editingDrive) return;
    const cleanName = editingDrive.name.trim() || 'هارد جدید';
    const parsedCountries = countriesDraft
      .split(/[,،/|]/)
      .map((c) => c.trim())
      .filter(Boolean);

    const normalized: StorageDrive = {
      ...editingDrive,
      name: cleanName,
      rootLabel: editingDrive.rootLabel.trim() || 'Archive',
      preferredCountries: parsedCountries,
    };

    const exists = drives.some((d) => d.id === normalized.id);
    const next = exists
      ? drives.map((d) => (d.id === normalized.id ? normalized : d))
      : [...drives, normalized];

    onSaveDrives(next);
    setEditingDrive(null);
  };

  const handleDeleteDrive = (id: string) => {
    onSaveDrives(drives.filter((d) => d.id !== id));
    if (editingDrive?.id === id) setEditingDrive(null);
  };

  const handleConnectDriveFolder = async (drive: StorageDrive) => {
    setPickerNotice(null);
    if (!isDirectoryPickerSupported()) {
      setPickerNotice(
        'مرورگر فعلی از اتصال مستقیم پوشه سیستم پشتیبانی نمی‌کند. می‌توانید از خروجی اسکریپت انتقال (PowerShell / Bash) استفاده کنید.'
      );
      return;
    }

    try {
      const picker = (
        window as unknown as {
          showDirectoryPicker?: (opts?: { mode?: string }) => Promise<FileSystemDirectoryHandle>;
        }
      ).showDirectoryPicker;
      if (!picker) return;
      const handle = await picker({ mode: 'readwrite' });
      setConnectedDriveHandle(drive.id, handle);
      setDriveConnectTick((t) => t + 1);
      setPickerNotice(`پوشه واقعی «${handle.name}» برای «${drive.name}» متصل شد.`);
    } catch (err) {
      if (err instanceof DOMException && err.name === 'AbortError') return;
      setPickerNotice(
        'دسترسی مستقیم به پوشه در پیش‌نمایش محدود مرورگر مسدود است؛ مسیرها به‌صورت خودکار محاسبه شدند و می‌توانید اسکریپت انتقال مستقیم را دریافت کنید.'
      );
    }
  };

  const handleAutoOrganizeAllDrives = () => {
    onBatchUpdateLibrary((prev) => {
      // فضای مجازی هر هارد در طول چیدمان کم می‌شود تا فیلم‌ها متوازن پخش شوند.
      const bulkPlans = planBulkRouting(
        prev.map((item) => ({ ...item, driveId: null })),
        drives
      );
      return prev.map((item, index) => {
        const plan =
          bulkPlans[index]?.plan ||
          computeRoutingPlan({ ...item, driveId: null }, drives);
        const hasFiles =
          Boolean(item.mediaFiles?.primaryFileName) ||
          getItemSessionFiles(item.id).length > 0;
        return {
          ...item,
          driveId: plan.drive?.id ?? item.driveId ?? null,
          targetFolderPath: plan.fullDisplayPath,
          organizationStatus:
            item.organizationStatus === 'moved'
              ? 'moved'
              : hasFiles && plan.drive
              ? 'ready'
              : 'unassigned',
        };
      });
    });
    setTransferFeedback(
      'مرتب‌سازی خودکار هاردها بر اساس نوع اثر، زیرنوع انیمیشن، کشور و توزیع متوازن فضای آزاد اعمال شد.'
    );
  };

  /** پس از انتخاب/ورود مسیر ریشه، ظرفیت و فضای آزاد واقعی همان هارد را پر می‌کند. */
  const refreshDriveSpace = async (rootLabel: string) => {
    if (!isDesktop() || !rootLabel.trim()) return;
    try {
      const disks = await detectSystemDrives();
      const normalized = rootLabel.replace(/[\\/]+$/, '').toLowerCase();
      const match = disks
        .filter((disk) => {
          const mount = disk.mountPoint.replace(/[\\/]+$/, '').toLowerCase();
          return (
            normalized === mount ||
            normalized.startsWith(`${mount}\\`) ||
            normalized.startsWith(`${mount}/`)
          );
        })
        .sort((a, b) => b.mountPoint.length - a.mountPoint.length)[0];
      if (!match) return;
      setEditingDrive((current) =>
        current
          ? {
              ...current,
              capacityGB: Math.max(1, Math.round(match.totalBytes / 1073741824)),
              usedGB: Math.max(
                0,
                Math.round((match.totalBytes - match.freeBytes) / 1073741824)
              ),
            }
          : current
      );
    } catch {
      // اگر شمارش هاردها ممکن نبود، مقادیر دستی کاربر حفظ می‌شوند.
    }
  };

  const handleAttachFilesToItem = (files: File[]) => {
    const targetId = attachTargetItemIdRef.current;
    if (!targetId || files.length === 0) return;
    const item = library.find((i) => i.id === targetId);
    if (!item) return;

    const scanned = scanMediaFilesList(files);
    if (!scanned) {
      setTransferFeedback('هیچ فایل ویدیویی معتبری در انتخاب شما یافت نشد.');
      return;
    }

    attachScanFilesToItem(scanned.scanId, item.id);
    const updated: MediaItem = {
      ...item,
      mediaFiles: scanned.mediaFiles,
      folderName: item.folderName || scanned.rootFolderName,
      seasons: scanned.seasons.length > 0 ? scanned.seasons : item.seasons,
      seasonsCount:
        scanned.seasonsCount !== null ? scanned.seasonsCount : item.seasonsCount,
      episodesCount:
        scanned.episodesCount !== null ? scanned.episodesCount : item.episodesCount,
      organizationStatus: 'ready',
    };
    const plan = computeRoutingPlan(updated, drives);
    onUpdateItem({
      ...updated,
      driveId: updated.driveId || plan.drive?.id || null,
      targetFolderPath: plan.fullDisplayPath,
    });
    setTransferFeedback(
      `فایل/پوشه «${scanned.mediaFiles.primaryFileName}» برای «${item.title}» متصل شد.`
    );
  };

  /** اعمال نتیجه اسکن بومی + متادیتای فوری TMDb روی آیتم. */
  const applyNativeScan = (item: MediaItem, scan: NativeScanResult) => {
    const scanned = nativeScanToScannedResult(scan);
    const enrichment = scan.enrichment;
    const updated: MediaItem = {
      ...item,
      mediaFiles: scanned.mediaFiles,
      folderName: item.folderName || scanned.rootFolderName,
      seasons: scanned.seasons.length > 0 ? scanned.seasons : item.seasons,
      seasonsCount:
        scanned.seasonsCount !== null ? scanned.seasonsCount : item.seasonsCount,
      episodesCount:
        scanned.episodesCount !== null ? scanned.episodesCount : item.episodesCount,
      posterUrl: enrichment?.posterUrl || item.posterUrl,
      trailerUrl: enrichment?.trailerUrl || item.trailerUrl,
      overview: enrichment?.overview || item.overview,
      rating: enrichment?.rating ?? item.rating,
      year: enrichment?.year ?? item.year,
      tmdbId: enrichment?.tmdbId ?? item.tmdbId,
      organizationStatus: 'ready',
    };
    const plan = computeRoutingPlan(updated, drives);
    onUpdateItem({
      ...updated,
      driveId: updated.driveId || plan.drive?.id || null,
      targetFolderPath: plan.fullDisplayPath,
    });
    setTransferFeedback(
      `فایل/پوشه «${scanned.mediaFiles.primaryFileName}» برای «${item.title}» متصل شد.${
        enrichment?.posterUrl ? ' پوستر TMDb هم فوراً دریافت شد.' : ''
      }`
    );
  };

  /** انتخاب فایل/پوشه با دیالوگ بومی ویندوز و ثبت مسیر مطلق برای انتقال اتمیک. */
  const handleAttachNativeScan = async (mode: 'file' | 'folder' = 'folder') => {
    const targetId = attachTargetItemIdRef.current;
    if (!targetId) return;
    const item = library.find((i) => i.id === targetId);
    if (!item) return;

    try {
      const scan = mode === 'file' ? await pickAndScanFile() : await pickAndScanMedia();
      if (!scan) return;
      applyNativeScan(item, scan);
    } catch (error) {
      setTransferFeedback(
        error instanceof Error ? error.message : 'اسکن مسیر انتخاب‌شده ناموفق بود.'
      );
    }
  };

  const handleExecuteRealTransfer = async (
    item: MediaItem,
    deleteFromSource: boolean
  ) => {
    const plan = computeRoutingPlan(item, drives);
    const files = getItemSessionFiles(item.id);
    setTransferringId(item.id);
    setTransferProgress({ pct: 0, file: 'آماده‌سازی...' });
    setTransferFeedback(null);

    // نسخه دسکتاپ: کار واقعی در صف پایدار Rust/SQLite ثبت و شروع می‌شود؛
    // وضعیت «منتقل شد» را فقط ثبت نهایی موفق Backend تغییر می‌دهد.
    if (isDesktop() && plan.drive) {
      try {
        const job = await enqueueTransferJob({
          mediaId: item.id,
          driveId: plan.drive.id,
          deleteSource: deleteFromSource,
          sourcePath: item.sourcePath ?? null,
          priority: 0,
        });
        await startTransferQueue();
        setQueueRefreshTick((tick) => tick + 1);
        setTransferFeedback(
          `«${item.title}» به صف انتقال واقعی اضافه شد (${job.filesTotal} فایل، ${formatFileSize(
            job.totalBytes
          )}). پیشرفت و کنترل‌ها در «صف واقعی انتقال» است.`
        );
      } catch (error) {
        setTransferFeedback(
          error instanceof Error ? error.message : 'افزودن کار به صف انتقال ناموفق بود.'
        );
      } finally {
        setTransferringId(null);
        setTransferProgress(null);
      }
      return;
    }

    const res = await executeBrowserDriveTransfer({
      item,
      plan,
      files,
      deleteFromSource,
      onProgress: (pct, file) => setTransferProgress({ pct, file }),
    });

    setTransferringId(null);
    setTransferProgress(null);
    setTransferFeedback(res.message);

    const destinationPath = res.destinationPath || plan.fullDisplayPath;
    if (res.ok) {
      const addedGB =
        (item.mediaFiles?.totalSizeBytes || 0) / (1024 * 1024 * 1024);
      if (plan.drive && addedGB > 0) {
        onSaveDrives(
          drives.map((d) =>
            d.id === plan.drive!.id
              ? { ...d, usedGB: Number((d.usedGB + addedGB).toFixed(2)) }
              : d
          )
        );
      }
      onUpdateItem({
        ...item,
        driveId: plan.drive?.id ?? item.driveId,
        targetFolderPath: destinationPath,
        organizationStatus: 'moved',
        seasons: item.seasons?.map((season) => {
          const moved = res.seasonFolderPaths?.find(
            (entry) => entry.seasonNumber === season.seasonNumber
          );
          return moved?.folderPath ? { ...season, folderPath: moved.folderPath } : season;
        }),
        mediaFiles: {
          ...item.mediaFiles,
          // اگر مبدأ حذف شد، مسیر مرده نگه داشته نمی‌شود.
          sourcePathHint: deleteFromSource
            ? undefined
            : item.mediaFiles?.sourcePathHint,
          primaryFilePath:
            item.mediaFiles?.primaryFileName
              ? `${destinationPath}${
                  destinationPath.includes('\\') ? '\\' : '/'
                }${item.mediaFiles.primaryFileName}`
              : item.mediaFiles?.primaryFilePath,
          posterPath: res.posterPath ?? item.mediaFiles?.posterPath,
          trailerPath: res.trailerPath ?? item.mediaFiles?.trailerPath,
          metadataPath: res.metadataPath ?? item.mediaFiles?.metadataPath,
        },
      });
    }
  };

  const handleCopyScript = async () => {
    try {
      await navigator.clipboard.writeText(scriptText);
      setCopiedScript(true);
      setTimeout(() => setCopiedScript(false), 1800);
    } catch {
      // Clipboard fallback ignored
    }
  };

  const handleDownloadScript = () => {
    const ext = scriptFormat === 'powershell' ? 'ps1' : 'sh';
    const blob = new Blob([scriptText], { type: 'text/plain;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `cinemamac-move.${ext}`;
    a.click();
    URL.revokeObjectURL(url);
  };

  return (
    <div className="grid flex-1 min-h-0 grid-cols-1 lg:grid-cols-12 gap-4 p-4 overflow-y-auto lg:overflow-hidden bg-[#11151e]">
      {/* RIGHT PANE: Hard Drives Management */}
      <section className="lg:col-span-5 flex flex-col min-h-[340px] lg:min-h-0 overflow-hidden rounded-2xl border border-white/[0.08] bg-[#12141a]">
        <div className="flex items-center justify-between gap-2 border-b border-white/[0.07] px-4 py-3 bg-[#151820]">
          <div className="min-w-0">
            <div className="flex items-center gap-2">
              <HardDrive className="h-4 w-4 text-[#2997d5] shrink-0" />
              <h2 className="text-[13.5px] font-semibold text-white truncate">
                هاردها و فضای ذخیره‌سازی
              </h2>
            </div>
            <p className="mt-0.5 font-mono-num text-[11px] text-white/45">
              {drives.length} هارد ·{' '}
              {storageOverview
                ? `${Math.round(
                    (storageOverview.totalCapacityOnlineBytes -
                      storageOverview.totalFreeOnlineBytes) /
                      1073741824
                  ).toLocaleString('en-US')} / ${Math.round(
                    storageOverview.totalCapacityOnlineBytes / 1073741824
                  ).toLocaleString('en-US')} GB (Volumeهای آنلاین یکتا)`
                : `${totalUsed.toLocaleString('en-US')} / ${totalCapacity.toLocaleString('en-US')} GB`}
            </p>
          </div>

          <button
            type="button"
            onClick={() => handleOpenDriveEditor()}
            className="inline-flex items-center gap-1 rounded-lg bg-[#2997d5] px-2.5 py-1.5 text-[12px] font-medium text-white hover:bg-[#3aa8e4] transition-colors whitespace-nowrap shrink-0"
          >
            <Plus className="h-3.5 w-3.5" />
            <span>افزودن هارد</span>
          </button>
        </div>

        {pickerNotice ? (
          <div className="flex items-start justify-between gap-2 border-b border-white/[0.07] bg-[#161a24] px-4 py-2.5 text-[11.5px] text-white/80">
            <p className="leading-relaxed">{pickerNotice}</p>
            <button
              type="button"
              onClick={() => setPickerNotice(null)}
              className="text-white/40 hover:text-white shrink-0"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
        ) : null}

        <div className="flex-1 overflow-y-auto divide-y divide-white/[0.06]">
          {/* Inline Drive Add/Edit Form */}
          {editingDrive ? (
            <form onSubmit={handleSaveDriveEditor} className="p-4 space-y-3 bg-[#161922]">
              <div className="flex items-center justify-between">
                <span className="text-[12.5px] font-semibold text-white">
                  {drives.some((d) => d.id === editingDrive.id)
                    ? 'ویرایش هارد'
                    : 'افزودن هارد جدید'}
                </span>
                <button
                  type="button"
                  onClick={() => setEditingDrive(null)}
                  className="text-white/45 hover:text-white"
                >
                  <X className="h-4 w-4" />
                </button>
              </div>

              <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
                <div>
                  <label className="block text-[11px] text-white/50 mb-1">نام هارد</label>
                  <input
                    type="text"
                    required
                    value={editingDrive.name}
                    onChange={(e) =>
                      setEditingDrive({ ...editingDrive, name: e.target.value })
                    }
                    placeholder="مثلاً: هارد ۳ · آرشیو انیمه"
                    className="w-full rounded-lg border border-white/[0.1] bg-[#191f2a] px-3 py-1.5 text-[12.5px] text-white focus:border-[#2997d5] focus:outline-none"
                  />
                </div>
                <div>
                  <label className="block text-[11px] text-white/50 mb-1">
                    مسیر ریشه (Root Path)
                  </label>
                  <input
                    type="text"
                    dir="ltr"
                    required
                    value={editingDrive.rootLabel}
                    onChange={(e) =>
                      setEditingDrive({ ...editingDrive, rootLabel: e.target.value })
                    }
                    onBlur={(e) => void refreshDriveSpace(e.target.value)}
                    placeholder="D:\CinemaArchive"
                    className="font-latin w-full rounded-lg border border-white/[0.1] bg-[#191f2a] px-3 py-1.5 text-[12.5px] text-white focus:border-[#2997d5] focus:outline-none"
                  />
                  {isDesktop() ? (
                  <div className="mt-1.5 flex flex-wrap items-center gap-1.5">
                    <button
                      type="button"
                      onClick={async () => {
                        try {
                          setDetectedDrives(await detectSystemDrives());
                        } catch {
                          setDetectedDrives([]);
                        }
                      }}
                      className="rounded-md border border-white/[0.1] bg-white/[0.05] px-2 py-1 text-[11px] text-white/80 hover:bg-white/[0.1]"
                    >
                      شناسایی هاردهای سیستم
                    </button>
                    <button
                      type="button"
                      onClick={async () => {
                        try {
                          const picked = await pickDirectory('انتخاب پوشه ریشه هارد');
                          if (picked) {
                            setEditingDrive({ ...editingDrive, rootLabel: picked });
                          }
                        } catch {
                          // انصراف کاربر یا عدم دسترسی
                        }
                      }}
                      className="rounded-md border border-white/[0.1] bg-white/[0.05] px-2 py-1 text-[11px] text-white/80 hover:bg-white/[0.1]"
                    >
                      انتخاب پوشه
                    </button>
                  </div>
                  ) : null}
                  {detectedDrives.length > 0 ? (
                    <div className="mt-1.5 space-y-1">
                      {detectedDrives.map((disk) => (
                        <button
                          key={disk.mountPoint}
                          type="button"
                          onClick={() =>
                            setEditingDrive({
                              ...editingDrive,
                              rootLabel: disk.mountPoint,
                              capacityGB: Math.max(
                                1,
                                Math.round(disk.totalBytes / 1073741824)
                              ),
                              usedGB: Math.max(
                                0,
                                Math.round(
                                  (disk.totalBytes - disk.freeBytes) / 1073741824
                                )
                              ),
                            })
                          }
                          className="flex w-full items-center justify-between gap-2 rounded-md border border-white/[0.08] bg-[#191f2a] px-2 py-1 text-[11px] text-white/75 hover:border-[#2997d5]/50"
                        >
                          <span dir="ltr" className="font-latin truncate">
                            {disk.mountPoint || disk.name}
                          </span>
                          <span className="font-mono-num text-emerald-400 shrink-0">
                            {Math.round(disk.freeBytes / 1073741824)} GB آزاد
                          </span>
                        </button>
                      ))}
                    </div>
                  ) : null}
                </div>
                <div>
                  <label className="block text-[11px] text-white/50 mb-1">ظرفیت کل (GB)</label>
                  <input
                    type="number"
                    dir="ltr"
                    min={10}
                    value={editingDrive.capacityGB}
                    onChange={(e) =>
                      setEditingDrive({
                        ...editingDrive,
                        capacityGB: Number(e.target.value) || 0,
                      })
                    }
                    className="font-mono-num w-full rounded-lg border border-white/[0.1] bg-[#191f2a] px-3 py-1.5 text-[12.5px] text-white focus:border-[#2997d5] focus:outline-none"
                  />
                </div>
                <div>
                  <label className="block text-[11px] text-white/50 mb-1">فضای اشغال‌شده (GB)</label>
                  <input
                    type="number"
                    dir="ltr"
                    min={0}
                    value={editingDrive.usedGB}
                    onChange={(e) =>
                      setEditingDrive({
                        ...editingDrive,
                        usedGB: Number(e.target.value) || 0,
                      })
                    }
                    className="font-mono-num w-full rounded-lg border border-white/[0.1] bg-[#191f2a] px-3 py-1.5 text-[12.5px] text-white focus:border-[#2997d5] focus:outline-none"
                  />
                </div>
              </div>

              <div>
                <label className="block text-[11px] text-white/50 mb-1.5">
                  دسته‌های مجاز در این هارد
                </label>
                <div className="grid grid-cols-2 gap-1.5">
                  {CATEGORY_OPTIONS.map((opt) => {
                    const checked = editingDrive.allowedCategories.includes(opt.key);
                    return (
                      <label
                        key={opt.key}
                        className="flex items-center gap-2 rounded-lg border border-white/[0.08] bg-[#191f2a] px-2.5 py-1.5 text-[11.5px] text-white/85 cursor-pointer"
                      >
                        <input
                          type="checkbox"
                          checked={checked}
                          onChange={(e) => {
                            const next = e.target.checked
                              ? [...editingDrive.allowedCategories, opt.key]
                              : editingDrive.allowedCategories.filter((k) => k !== opt.key);
                            setEditingDrive({ ...editingDrive, allowedCategories: next });
                          }}
                          className="accent-[#2997d5]"
                        />
                        <span>{opt.label}</span>
                      </label>
                    );
                  })}
                </div>
              </div>

              <div>
                <label className="block text-[11px] text-white/50 mb-1">
                  کشورهای اولویت‌دار (با ویرگول «،» جدا کنید — اختیاری)
                </label>
                <input
                  type="text"
                  value={countriesDraft}
                  onChange={(e) => setCountriesDraft(e.target.value)}
                  placeholder="مثلاً: ژاپن، کره جنوبی، ایران"
                  className="w-full rounded-lg border border-white/[0.1] bg-[#191f2a] px-3 py-1.5 text-[12px] text-white focus:border-[#2997d5] focus:outline-none"
                />
              </div>

              <div>
                <label className="block text-[11px] text-white/50 mb-1">
                  ساختار پوشه‌بندی خودکار
                </label>
                <select
                  value={editingDrive.pathTemplate}
                  onChange={(e) =>
                    setEditingDrive({ ...editingDrive, pathTemplate: e.target.value })
                  }
                  className="w-full rounded-lg border border-white/[0.1] bg-[#191f2a] px-3 py-1.5 text-[12px] text-white focus:border-[#2997d5] focus:outline-none"
                >
                  {TEMPLATE_PRESETS.map((p) => (
                    <option key={p.value} value={p.value}>
                      {p.label}
                    </option>
                  ))}
                </select>
              </div>

              <div className="flex items-center justify-end gap-2 pt-1">
                <button
                  type="button"
                  onClick={() => setEditingDrive(null)}
                  className="rounded-lg px-3 py-1.5 text-[12px] text-white/60 hover:bg-white/[0.06]"
                >
                  انصراف
                </button>
                <button
                  type="submit"
                  className="inline-flex items-center gap-1.5 rounded-lg bg-[#2997d5] px-3.5 py-1.5 text-[12px] font-medium text-white hover:bg-[#3aa8e4]"
                >
                  <Check className="h-3.5 w-3.5" />
                  <span>ذخیره هارد</span>
                </button>
              </div>
            </form>
          ) : null}

          {drives.map((drive) => {
            // دادهٔ قدیمی یا ناسازگار نباید کل صفحه را از کار بیندازد.
            const capacityGB = Number(drive.capacityGB) || 0;
            const usedGB = Number(drive.usedGB) || 0;
            const overviewDrive = storageOverview?.drives.find((view) => view.driveId === drive.id);
            const capacityBytes = overviewDrive?.capacityBytes ?? capacityGB * 1073741824;
            const freeBytes = overviewDrive?.freeBytes ?? Math.max(0, capacityGB - usedGB) * 1073741824;
            const reservedBytes = overviewDrive?.reservedBytes ?? 0;
            const allocatableBytes = overviewDrive?.allocatableBytes ?? freeBytes;
            const pct = overviewDrive
              ? Math.min(100, Math.round(overviewDrive.fillPercent))
              : capacityGB > 0
              ? Math.min(100, Math.round((usedGB / capacityGB) * 100))
              : 0;
            const freeGB = Math.round(freeBytes / 1073741824);
            const isConnected = Boolean(getConnectedDriveHandle(drive.id));
            const assignedCount = assignedCountByDrive.get(drive.id) ?? 0;

            return (
              <div key={drive.id} className="p-4 space-y-2.5">
                <div className="flex items-start justify-between gap-2">
                  <div className="min-w-0">
                    <div className="flex items-center gap-2">
                      <h3 className="truncate text-[13.5px] font-semibold text-white">
                        {drive.name}
                      </h3>
                      {isConnected ? (
                        <span className="inline-flex items-center gap-1 text-[11px] text-emerald-400 shrink-0">
                          <FolderCheck className="h-3.5 w-3.5" />
                          <span>متصل</span>
                        </span>
                      ) : null}
                    </div>
                    <p className="font-latin text-[11.5px] text-white/45 truncate" dir="ltr">
                      {drive.rootLabel}
                    </p>
                  </div>

                  <div className="flex items-center gap-1 shrink-0">
                    <button
                      type="button"
                      onClick={() => handleOpenDriveEditor(drive)}
                      title="ویرایش تنظیمات هارد"
                      className="rounded-md p-1.5 text-white/45 hover:bg-white/[0.08] hover:text-white"
                    >
                      <Edit3 className="h-3.5 w-3.5" />
                    </button>
                    {drives.length > 1 ? (
                      <button
                        type="button"
                        onClick={() => handleDeleteDrive(drive.id)}
                        title="حذف هارد"
                        className="rounded-md p-1.5 text-white/40 hover:bg-white/[0.08] hover:text-rose-400"
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </button>
                    ) : null}
                  </div>
                </div>

                {/* Capacity Bar */}
                <div className="space-y-1">
                  <div className="h-1.5 w-full overflow-hidden rounded-full bg-white/[0.08]">
                    <div
                      className={`h-full rounded-full transition-all ${
                        pct > 90 ? 'bg-rose-500' : 'bg-[#2997d5]'
                      }`}
                      style={{ width: `${pct}%` }}
                    />
                  </div>
                  <div className="flex items-center justify-between text-[11px] text-white/50 font-mono-num">
                    <span>
                      {freeGB.toLocaleString('en-US')} GB آزاد از{' '}
                      {capacityGB.toLocaleString('en-US')} GB
                    </span>
                    <span>{overviewDrive ? overviewDrive.titleCount : assignedCount} عنوان یکتا</span>
                  </div>
                  {overviewDrive ? (
                    <div className="space-y-0.5 text-[11px] text-white/55">
                      <div className="flex items-center justify-between gap-2 font-mono-num">
                        <span>رزرو: {Math.round(reservedBytes / 1073741824)} GB</span>
                        <span>قابل تخصیص: {Math.round(allocatableBytes / 1073741824)} GB</span>
                        <span>پُری: {overviewDrive.fillPercent.toFixed(1)}٪</span>
                      </div>
                      {!overviewDrive.online ? (
                        <div className="flex items-center justify-between gap-2 rounded-md border border-rose-500/30 bg-rose-500/[0.08] px-2 py-1 text-[11px] text-rose-100">
                          <span>هارد آفلاین است؛ آخرین مقدار شناخته‌شده نمایش داده می‌شود.</span>
                          <button
                            type="button"
                            onClick={() => setPickerNotice(overviewDrive.reason)}
                            className="shrink-0 rounded border border-rose-400/40 px-2 py-0.5 text-[10.5px] hover:bg-rose-400/20"
                          >
                            مشاهده دلیل
                          </button>
                        </div>
                      ) : null}
                    </div>
                  ) : null}
                </div>

                {/* Unboxed Categories & Countries Summary */}
                <p className="text-[11.5px] text-white/60 leading-relaxed">
                  <span className="text-white/40">دسته‌ها: </span>
                  {drive.allowedCategories.length > 0
                    ? drive.allowedCategories.map(getCategoryLabelFa).join(' · ')
                    : 'همه دسته‌ها'}
                  {drive.preferredCountries.length > 0 ? (
                    <>
                      {' · '}
                      <span className="text-white/40">کشورها: </span>
                      {drive.preferredCountries.join('، ')}
                    </>
                  ) : null}
                </p>

                <div className="flex items-center justify-between gap-2 pt-0.5">
                  <span className="font-latin text-[11px] text-white/35 truncate" dir="ltr">
                    {drive.pathTemplate}
                  </span>
                  <button
                    type="button"
                    onClick={() => handleConnectDriveFolder(drive)}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-white/[0.1] bg-white/[0.05] px-2.5 py-1 text-[11.5px] text-white/85 hover:bg-white/[0.1] whitespace-nowrap shrink-0"
                  >
                    <FolderOpen className="h-3.5 w-3.5 text-[#2997d5]" />
                    <span>{isConnected ? 'تغییر پوشه هارد' : 'اتصال پوشه هارد'}</span>
                  </button>
                </div>
              </div>
            );
          })}
        </div>
      </section>

      {/* LEFT PANE: Categorized Routing Queue & Real Transfer */}
      <section className="lg:col-span-7 flex flex-col min-h-0 overflow-hidden rounded-2xl border border-white/[0.08] bg-[#12141a]">
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-white/[0.07] px-4 py-3 bg-[#151820]">
          <div className="flex items-center gap-2 min-w-0">
            <Wand2 className="h-4 w-4 text-[#2997d5] shrink-0" />
            <h2 className="text-[13.5px] font-semibold text-white truncate">
              مسیریابی و انتقال خودکار روی هاردها
            </h2>
          </div>

          <div className="flex flex-wrap items-center gap-2 shrink-0">
            <button
              type="button"
              onClick={() => setShowScriptPanel((v) => !v)}
              className="inline-flex items-center gap-1.5 rounded-lg border border-white/[0.1] bg-white/[0.05] px-2.5 py-1.5 text-[12px] text-white/85 hover:bg-white/[0.1] whitespace-nowrap"
            >
              <Terminal className="h-3.5 w-3.5 text-[#2997d5]" />
              <span>اسکریپت انتقال</span>
            </button>

            <button
              type="button"
              onClick={handleAutoOrganizeAllDrives}
              className="inline-flex items-center gap-1.5 rounded-lg bg-[#2997d5] px-3 py-1.5 text-[12px] font-medium text-white hover:bg-[#3aa8e4] whitespace-nowrap"
            >
              <Wand2 className="h-3.5 w-3.5" />
              <span>مرتب‌سازی خودکار همه هاردها</span>
            </button>
          </div>
        </div>

        {/* Real Persistent Transfer Queue (Rust/SQLite) */}
        <TransferQueuePanel
          refreshSignal={queueRefreshTick}
          onJobCompleted={(job) => {
            if (job.state !== 'completed') return;
            onBatchUpdateLibrary((prev) =>
              prev.map((existing) => {
                if (existing.id !== job.mediaId) return existing;
                const separator = job.destinationRoot.includes('\\') ? '\\' : '/';
                const primaryName = existing.mediaFiles?.primaryFileName;
                return {
                  ...existing,
                  driveId: job.driveId,
                  targetFolderPath: job.destinationRoot,
                  organizationStatus: 'moved',
                  sourcePath: job.mode === 'move' ? null : existing.sourcePath,
                  mediaFiles: {
                    ...existing.mediaFiles,
                    sourcePathHint:
                      job.mode === 'move'
                        ? undefined
                        : existing.mediaFiles?.sourcePathHint,
                    primaryFilePath: primaryName
                      ? `${job.destinationRoot}${separator}${primaryName}`
                      : existing.mediaFiles?.primaryFilePath,
                  },
                };
              })
            );
            setTransferFeedback(
              `«${job.title || job.mediaId}» با تأیید کامل در «${job.destinationRoot}» ثبت شد.`
            );
          }}
        />

        {/* Filter Bar */}
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-white/[0.06] px-4 py-2 bg-[#101217]">
          <div className="flex items-center gap-1 rounded-lg bg-[#191f2a] p-0.5 border border-white/[0.07]">
            {(
              [
                { id: 'all', label: `همه (${plannedItems.length})` },
                {
                  id: 'ready',
                  label: `آماده انتقال (${statusCounts.ready})`,
                },
                {
                  id: 'moved',
                  label: `منتقل‌شده (${statusCounts.moved})`,
                },
                {
                  id: 'needs_file',
                  label: `بدون فایل (${statusCounts.needsFile})`,
                },
                {
                  id: 'needs_review',
                  label: `نیازمند بررسی (${
                    deferredLibrary.filter((item) => Boolean(item.needsReview)).length
                  })`,
                },
                {
                  id: 'no_trailer',
                  label: `بدون تریلر (${
                    deferredLibrary.filter(
                      (item) => !item.trailerUrl?.trim() && !item.mediaFiles?.trailerPath?.trim()
                    ).length
                  })`,
                },
                {
                  id: 'low_space',
                  label: `کمبود فضا (${
                    plannedItems.filter((entry) => entry.status === 'ready' && !entry.plan.drive)
                      .length
                  })`,
                },
                {
                  id: 'offline',
                  label: `آفلاین (${
                    plannedItems.filter(
                      (entry) =>
                        entry.item.driveId &&
                        storageOverview?.drives.some(
                          (view) => view.driveId === entry.item.driveId && !view.online
                        )
                    ).length
                  })`,
                },
                {
                  id: 'queued',
                  label: `در صف (${
                    plannedItems.filter(
                      (entry) => entry.status === 'ready' && Boolean(entry.plan.drive)
                    ).length
                  })`,
                },
              ] as Array<{ id: QueueFilter; label: string }>
            ).map((tab) => (
              <button
                key={tab.id}
                type="button"
                onClick={() => setQueueFilter(tab.id)}
                className={`rounded-md px-2.5 py-1 text-[11.5px] font-medium transition-colors whitespace-nowrap ${
                  queueFilter === tab.id
                    ? 'bg-[#263144] text-white'
                    : 'text-white/50 hover:text-white/85'
                }`}
              >
                {tab.label}
              </button>
            ))}
          </div>

          <select
            value={routeSort}
            onChange={(event) =>
              setRouteSort(event.target.value as 'default' | 'country' | 'title')
            }
            title="مرتب‌سازی صف مسیریابی"
            className="rounded-lg border border-white/[0.08] bg-[#191f2a] px-2 py-1 text-[11.5px] text-white/85 focus:border-[#2997d5] focus:outline-none"
          >
            <option value="default">ترتیب پیش‌فرض</option>
            <option value="country">کشور</option>
            <option value="title">نام اثر</option>
          </select>

          {transferFeedback ? (
            <span className="text-[11.5px] text-emerald-400 truncate max-w-md">
              {transferFeedback}
            </span>
          ) : null}
        </div>

        {/* Optional PowerShell / Bash Move Script Drawer */}
        {showScriptPanel ? (
          <div className="border-b border-white/[0.08] bg-[#0e1015] p-4 space-y-2.5">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  onClick={() => setScriptFormat('powershell')}
                  className={`rounded-md px-2.5 py-1 text-[11.5px] font-medium ${
                    scriptFormat === 'powershell'
                      ? 'bg-[#2997d5] text-white'
                      : 'bg-white/[0.05] text-white/60 hover:text-white'
                  }`}
                >
                  Windows PowerShell
                </button>
                <button
                  type="button"
                  onClick={() => setScriptFormat('bash')}
                  className={`rounded-md px-2.5 py-1 text-[11.5px] font-medium ${
                    scriptFormat === 'bash'
                      ? 'bg-[#2997d5] text-white'
                      : 'bg-white/[0.05] text-white/60 hover:text-white'
                  }`}
                >
                  macOS / Linux Bash
                </button>
              </div>

              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={handleCopyScript}
                  className="inline-flex items-center gap-1 rounded-md border border-white/[0.1] bg-white/[0.05] px-2.5 py-1 text-[11.5px] text-white/85 hover:bg-white/[0.1]"
                >
                  {copiedScript ? (
                    <Check className="h-3.5 w-3.5 text-emerald-400" />
                  ) : (
                    <Copy className="h-3.5 w-3.5" />
                  )}
                  <span>کپی</span>
                </button>
                <button
                  type="button"
                  onClick={handleDownloadScript}
                  className="inline-flex items-center gap-1 rounded-md bg-white/[0.08] px-2.5 py-1 text-[11.5px] text-white hover:bg-white/[0.14]"
                >
                  <Download className="h-3.5 w-3.5" />
                  <span>دانلود</span>
                </button>
              </div>
            </div>

            <pre
              dir="ltr"
              className="font-latin max-h-40 overflow-auto rounded-lg border border-white/[0.07] bg-[#090a0d] p-3 text-[11px] leading-relaxed text-white/75"
            >
              {scriptText}
            </pre>
          </div>
        ) : null}

        {/* Queue Rows */}
        <div className="flex-1 overflow-y-auto divide-y divide-white/[0.06]">
          {filteredQueue.length === 0 ? (
            <div className="flex flex-col items-center justify-center p-10 text-center">
              <HardDrive className="h-8 w-8 text-white/25 mb-2" />
              <p className="text-[13px] font-medium text-white/75">
                موردی در این فیلتر وجود ندارد
              </p>
            </div>
          ) : (
            visibleQueue.map(({ item, plan, sessionFiles, hasMediaMeta, status }) => {
              const catLabel = getCategoryLabelFa(plan.categoryKey);
              const isBusy = transferringId === item.id;
              const driveConnected = plan.drive
                ? Boolean(getConnectedDriveHandle(plan.drive.id))
                : false;
              const sourceCandidates = itemSourceCandidates(item);
              const resolvedSource =
                sourceCandidates.find((path) => sourceStatus[path]?.exists) ??
                sourceCandidates[0] ??
                '';
              const pathStatus = resolvedSource
                ? sourceStatus[resolvedSource]
                : undefined;
              // هشدار فقط وقتی نمایش داده می‌شود که هیچ‌کدام از مسیرهای ثبت‌شده
              // روی دیسک نباشد؛ نه فقط مسیر قدیمی هینت.
              const sourceMissing =
                status !== 'moved' &&
                sourceCandidates.length > 0 &&
                !sourceCandidates.some((path) => sourceStatus[path]?.exists);

              return (
                <div key={item.id} className="p-4 space-y-2.5 hover:bg-white/[0.02]">
                  <div className="flex flex-wrap items-start justify-between gap-3">
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-2">
                        <h3 className="truncate text-[13.5px] font-semibold text-white">
                          {item.title}
                        </h3>
                        {status === 'moved' ? (
                          <span className="inline-flex items-center gap-1 text-[11px] text-emerald-400 shrink-0">
                            <CheckCircle2 className="h-3.5 w-3.5" />
                            <span>منتقل‌شده</span>
                          </span>
                        ) : status === 'ready' ? (
                          <span className="text-[11px] text-[#60b0ff] shrink-0">آماده انتقال</span>
                        ) : (
                          <span className="text-[11px] text-amber-300/80 shrink-0">
                            نیازمند فایل
                          </span>
                        )}
                      </div>

                      <p className="mt-0.5 text-[11.5px] text-white/50 truncate">
                        {catLabel}
                        {item.countries && item.countries.length > 0
                          ? ` · ${item.countries.join('، ')}`
                          : ' · بدون کشور'}
                        {item.year ? ` · ${item.year}` : ''}
                        {item.mediaFiles?.totalSizeBytes
                          ? ` · ${formatFileSize(item.mediaFiles.totalSizeBytes)}`
                          : ''}
                      </p>
                    </div>

                    {/* Drive Manual Override Selector */}
                    <div className="flex items-center gap-1.5 shrink-0">
                      <select
                        value={item.driveId || ''}
                        onChange={(e) => {
                          const nextDriveId = e.target.value || null;
                          const nextPlan = computeRoutingPlan(
                            { ...item, driveId: nextDriveId },
                            drives
                          );
                          onUpdateItem({
                            ...item,
                            driveId: nextDriveId,
                            targetFolderPath: nextPlan.fullDisplayPath,
                          });
                        }}
                        className="rounded-lg border border-white/[0.1] bg-[#191f2a] px-2.5 py-1 text-[11.5px] text-white focus:border-[#2997d5] focus:outline-none"
                      >
                        <option value="">هارد خودکار ({plan.drive?.name || 'نامشخص'})</option>
                        {drives.map((d) => (
                          <option key={d.id} value={d.id}>
                            {d.name}
                          </option>
                        ))}
                      </select>

                      <button
                        type="button"
                        onClick={() => onOpenInOrganizer(item.id)}
                        title="باز کردن در میز مرتب‌سازی"
                        className="rounded-lg border border-white/[0.09] bg-white/[0.04] p-1.5 text-white/65 hover:text-white hover:bg-white/[0.09]"
                      >
                        <SlidersHorizontal className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  </div>

                  {sourceMissing ? (
                    <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-amber-500/25 bg-amber-500/[0.08] px-3 py-2 text-[11px] text-amber-100/90">
                      <span className="min-w-0 leading-relaxed">
                        {pathStatus?.message || 'مسیر مبدأ در دسترس نیست.'}
                        {pathStatus?.path ? (
                          <span dir="ltr" className="font-latin mr-1 block truncate text-amber-100/50">
                            {pathStatus.path}
                          </span>
                        ) : null}
                      </span>
                      <button
                        type="button"
                        onClick={() => {
                          attachTargetItemIdRef.current = item.id;
                          void handleAttachNativeScan('folder');
                        }}
                        className="shrink-0 rounded-md border border-amber-400/40 bg-amber-400/15 px-2.5 py-1 text-[11px] text-amber-50 hover:bg-amber-400/25"
                      >
                        انتخاب مسیر جدید
                      </button>
                    </div>
                  ) : null}

                  {/* Destination Path & Reason */}
                  <div className="rounded-lg border border-white/[0.06] bg-[#191f2a] px-3 py-2 space-y-1">
                    <div className="flex items-center justify-between gap-2 text-[11px] text-white/45">
                      <span>مسیر مقصد محاسبه‌شده:</span>
                      <span className="truncate">{plan.reason}</span>
                    </div>
                    <p className="font-latin text-[12px] text-white/90 truncate" dir="ltr">
                      {plan.fullDisplayPath}
                    </p>
                  </div>

                  {/* Progress if transferring */}
                  {isBusy && transferProgress ? (
                    <div className="space-y-1">
                      <div className="flex items-center justify-between text-[11px] text-white/70">
                        <span className="truncate">{transferProgress.file}</span>
                        <span className="font-mono-num">{transferProgress.pct}%</span>
                      </div>
                      <div className="h-1.5 w-full overflow-hidden rounded-full bg-white/[0.08]">
                        <div
                          className="h-full bg-[#2997d5] transition-all"
                          style={{ width: `${transferProgress.pct}%` }}
                        />
                      </div>
                    </div>
                  ) : null}

                  {/* File Attachment & Action Controls */}
                  <div className="flex flex-wrap items-center justify-between gap-2 text-[11.5px]">
                    <div className="flex flex-wrap items-center gap-2 text-white/55">
                      {hasMediaMeta ? (
                        <span className="inline-flex items-center gap-1.5 text-white/75">
                          <FileVideo className="h-3.5 w-3.5 text-[#2997d5]" />
                          <span className="truncate max-w-[230px]">
                            {item.mediaFiles?.primaryFileName || `${sessionFiles.length} فایل`}
                          </span>
                          {sessionFiles.length > 0 ? (
                            <span className="text-emerald-400">
                              (آماده کپی/انتقال در نشست)
                            </span>
                          ) : null}
                        </span>
                      ) : (
                        <span className="text-white/40">فایل ویدیو یا پوشه فصل‌ها متصل نشده</span>
                      )}
                    </div>

                    <div className="flex flex-wrap items-center gap-1.5">
                      {isDesktop() ? (
                        <>
                          <button
                            type="button"
                            onClick={() => {
                              attachTargetItemIdRef.current = item.id;
                              void handleAttachNativeScan('file');
                            }}
                            className="rounded-md border border-white/[0.09] bg-white/[0.04] px-2 py-1 text-[11px] text-white/80 hover:bg-white/[0.09]"
                          >
                            انتخاب فایل فیلم
                          </button>
                          <button
                            type="button"
                            onClick={() => {
                              attachTargetItemIdRef.current = item.id;
                              void handleAttachNativeScan('folder');
                            }}
                            className="rounded-md border border-[#2997d5]/40 bg-[#2997d5]/15 px-2 py-1 text-[11px] text-white hover:bg-[#2997d5]/25"
                          >
                            انتخاب پوشه سریال
                          </button>
                        </>
                      ) : (
                        <>
                          <button
                            type="button"
                            onClick={() => {
                              attachTargetItemIdRef.current = item.id;
                              singleFileAttachRef.current?.click();
                            }}
                            className="rounded-md border border-white/[0.09] bg-white/[0.04] px-2 py-1 text-[11px] text-white/80 hover:bg-white/[0.09]"
                          >
                            انتخاب فایل فیلم
                          </button>
                          <button
                            type="button"
                            onClick={() => {
                              attachTargetItemIdRef.current = item.id;
                              folderAttachRef.current?.click();
                            }}
                            className="rounded-md border border-white/[0.09] bg-white/[0.04] px-2 py-1 text-[11px] text-white/80 hover:bg-white/[0.09]"
                          >
                            انتخاب پوشه سریال
                          </button>
                        </>
                      )}

                      {(sessionFiles.length > 0 || sourceCandidates.length > 0) &&
                      (driveConnected || isDesktop()) ? (
                        <button
                          type="button"
                          disabled={isBusy || sourceMissing}
                          title={
                            sourceMissing
                              ? pathStatus?.message || 'مسیر مبدأ در دسترس نیست.'
                              : 'انتقال واقعی با کپی/راستی‌آزمایی و حذف مبدأ پس از موفقیت'
                          }
                          onClick={() =>
                            handleExecuteRealTransfer(
                              resolvedSource ? { ...item, sourcePath: resolvedSource } : item,
                              true
                            )
                          }
                          className="inline-flex items-center gap-1 rounded-md bg-[#2997d5] px-2.5 py-1 text-[11px] font-medium text-white hover:bg-[#3aa8e4] disabled:opacity-40"
                        >
                          {isBusy ? (
                            <Loader2 className="h-3 w-3 animate-spin" />
                          ) : (
                            <Play className="h-3 w-3 fill-current" />
                          )}
                          <span>انتقال به هارد</span>
                        </button>
                      ) : null}

                      {status === 'moved' ? (
                        <>
                        <button
                          type="button"
                          onClick={() => {
                            const target =
                              item.targetFolderPath || item.mediaFiles?.sourcePathHint;
                            if (target) {
                              void revealPath(target).catch((error: unknown) =>
                                setTransferFeedback(
                                  error instanceof Error ? error.message : String(error)
                                )
                              );
                            }
                          }}
                          className="rounded-md border border-emerald-500/35 bg-emerald-500/10 px-2.5 py-1 text-[11px] text-emerald-300 hover:bg-emerald-500/20"
                          title="وضعیت فقط پس از انتقال واقعی توسط Rust ثبت می‌شود"
                        >
                          منتقل شد ✓ — باز کردن پوشه
                        </button>
                        {isDesktop() &&
                        isSeriesLike(item) ? (
                          <button
                            type="button"
                            disabled={addingEpisodesId === item.id}
                            onClick={async () => {
                              const driveId = item.driveId || plan.drive?.id;
                              if (!driveId) {
                                setTransferFeedback('هارد سریال مشخص نیست.');
                                return;
                              }
                              const folder = await pickDirectory('انتخاب پوشه قسمت‌های جدید');
                              if (!folder) return;
                              setAddingEpisodesId(item.id);
                              setTransferProgress({ pct: 0, file: 'بررسی قسمت‌های تازه...' });
                              setTransferFeedback(null);
                              try {
                                const res = await addNewEpisodesNative({
                                  mediaId: item.id,
                                  driveId,
                                  sourceFolder: folder,
                                  deleteSource: true,
                                  onProgress: (pct, file) =>
                                    setTransferProgress({ pct, file }),
                                });
                                setTransferFeedback(res.message);
                                if (res.ok && res.addedFiles.length > 0) {
                                  const addedNames = res.addedFiles;
                                  onUpdateItem({
                                    ...item,
                                    seasons: (item.seasons || []).map((season) => {
                                      const folderName = season.folderName;
                                      const moved = res.seasonFolderPaths.find(
                                        (entry) => entry.seasonNumber === season.seasonNumber
                                      );
                                      const names = addedNames
                                        .filter((rel) => rel.includes('/'))
                                        .map((rel) => rel.split('/'))
                                        .filter((parts) =>
                                          folderName
                                            ? parts[0] === folderName
                                            : parts[0] ===
                                              `Season ${String(season.seasonNumber).padStart(2, '0')}`
                                        )
                                        .map((parts) => parts[1]);
                                      if (names.length === 0) return season;
                                      const files = Array.from(
                                        new Set([...(season.episodeFiles || []), ...names])
                                      );
                                      return {
                                        ...season,
                                        folderPath: moved?.folderPath || season.folderPath,
                                        episodeFiles: files,
                                        episodeCount: files.length,
                                      };
                                    }),
                                  });
                                }
                              } catch (error) {
                                setTransferFeedback(
                                  error instanceof Error ? error.message : String(error)
                                );
                              } finally {
                                setAddingEpisodesId(null);
                                setTransferProgress(null);
                              }
                            }}
                            className="rounded-md border border-[#2997d5]/35 bg-[#2997d5]/10 px-2.5 py-1 text-[11px] text-[#60b0ff] hover:bg-[#2997d5]/20 disabled:opacity-40"
                            title="فقط قسمت‌های تازه را به همان پوشه فصل در هارد اضافه می‌کند"
                          >
                            {addingEpisodesId === item.id ? 'در حال افزودن...' : 'افزودن قسمت جدید'}
                          </button>
                        ) : null}
                        </>
                      ) : (
                        <span className="rounded-md border border-white/[0.08] px-2.5 py-1 text-[11px] text-white/40">
                          در انتظار انتقال
                        </span>
                      )}
                    </div>
                  </div>
                </div>
              );
            })
          )}
          {filteredQueue.length > visibleQueue.length ? (
            <div className="p-3 text-center">
              <button
                type="button"
                onClick={() => setQueueLimit((limit) => limit + 120)}
                className="rounded-lg border border-white/[0.1] bg-white/[0.05] px-3 py-1.5 text-[12px] text-white/80 hover:bg-white/[0.1]"
              >
                نمایش ۱۲۰ عنوان بعدی ({visibleQueue.length.toLocaleString('en-US')} از{' '}
                {filteredQueue.length.toLocaleString('en-US')})
              </button>
            </div>
          ) : null}
        </div>

        <input
          ref={singleFileAttachRef}
          type="file"
          accept="video/*,.mkv,.mp4,.avi,.mov,.webm,.m4v,.ts"
          className="hidden"
          onChange={(e) => {
            handleAttachFilesToItem(Array.from(e.target.files || []));
            e.target.value = '';
          }}
        />
        <input
          ref={folderAttachRef}
          type="file"
          webkitdirectory=""
          multiple
          className="hidden"
          onChange={(e) => {
            handleAttachFilesToItem(Array.from(e.target.files || []));
            e.target.value = '';
          }}
        />
      </section>
    </div>
  );
}
