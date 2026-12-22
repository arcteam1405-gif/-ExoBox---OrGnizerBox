import { useEffect, useMemo, useRef, useState } from 'react';
import {
  ArrowDownUp,
  BadgeCheck,
  FolderInput,
  Globe2,
  HardDrive,
  Inbox,
  LayoutGrid,
  List,
  Menu,
  PanelLeftOpen,
  PanelRightOpen,
  Plus,
  Search,
  SlidersHorizontal,
  UploadCloud,
  Users,
  X,
} from 'lucide-react';
import { ActorsWorkspace } from './components/ActorsWorkspace';
import { DrivesWorkspace } from './components/DrivesWorkspace';
import { Film2MediaWorkspace } from './components/Film2MediaWorkspace';
import { CatalogSearchResults } from './components/CatalogSearchResults';
import { HtmlImportModal } from './components/HtmlImportModal';
import { IncompleteOrganizer } from './components/IncompleteOrganizer';
import { InboxWorkspace } from './components/InboxWorkspace';
import { MediaGrid } from './components/MediaGrid';
import { MetadataVerification } from './components/MetadataVerification';
import { MovieTheater } from './components/MovieTheater';
import { NetworkToolsModal } from './components/NetworkToolsModal';
import { PreviewInspector } from './components/PreviewInspector';
import { SettingsModal } from './components/SettingsModal';
import { Sidebar } from './components/Sidebar';
import { TmdbModal } from './components/TmdbModal';
import { TrailerModal } from './components/TrailerModal';
import { WorkspaceErrorBoundary } from './components/WorkspaceErrorBoundary';
import { STARTER_LIBRARY } from './data/starterLibrary';
import type {
  ActorProfile,
  MediaItem,
  SidebarFilter,
  SortDirection,
  SortField,
  StorageDrive,
  ViewMode,
  WorkspaceMode,
} from './types/media';
import type { SiteProfile } from './types/siteProfile';
import { buildActorsFromLibrary, loadActors, normalizeActorKey, saveActors } from './utils/actors';
import { isItemIncomplete } from './utils/completeness';
import {
  enqueueTransferJob,
  listInboxFolders,
  listTransferJobs,
  queueMediaForExtension,
  revealPath,
  scanInboxFolders,
  setInboxFolders,
  startTransferQueue,
  type TransferJobView,
} from './lib/desktop/api';
import type { F2mItem, InboxFolder, InboxScanReport } from './lib/desktop/types';
import {
  computeRoutingPlan,
  loadDrives,
  normalizeDrive,
  saveDrives,
} from './utils/driveOrganizer';
import { collectFilesFromDataTransfer } from './utils/htmlParser';
import { loadSiteProfiles, saveSiteProfiles } from './utils/siteProfiles';
import { getTmdbStatus, listF2mItems } from './lib/desktop/api';
import { resolveItemSourcePath } from './lib/desktop/media';
import {
  loadDesktopSnapshot,
  persistActors,
  persistDrives,
  persistLibrary,
  persistSiteProfiles,
} from './lib/desktop/persistence';
import { isDesktop, listenDesktopEvent } from './lib/desktop/tauri';

const STORAGE_KEY = 'cinemamac_library_v1';

function loadLibrary(): MediaItem[] {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return STARTER_LIBRARY;
    const parsed = JSON.parse(raw);
    if (Array.isArray(parsed) && parsed.length > 0) {
      const normalized = parsed.map((item: MediaItem) => {
        const starter = STARTER_LIBRARY.find((s) => s.id === item.id);
        let next = item;
        if (item.countries === undefined) {
          next = { ...next, countries: starter?.countries ? [...starter.countries] : [] };
        }
        if (item.seasons === undefined && starter?.seasons) {
          next = { ...next, seasons: starter.seasons.map((s) => ({ ...s })) };
        }
        return next;
      });
      const hasIncomplete = normalized.some((item) => isItemIncomplete(item));
      const onlyStarters = normalized.every((item) =>
        String(item.id || '').startsWith('starter-')
      );
      if (!hasIncomplete && onlyStarters) {
        const missingSamples = STARTER_LIBRARY.filter(
          (s) => !normalized.some((p) => p.id === s.id)
        );
        return [...normalized, ...missingSamples];
      }
      return normalized;
    }
    return STARTER_LIBRARY;
  } catch {
    return STARTER_LIBRARY;
  }
}

export default function App() {
  // در دسکتاپ تا خواندن SQLite نباید داده نمایشی وب نمایش داده یا ذخیره شود.
  const [library, setLibrary] = useState<MediaItem[]>(() =>
    isDesktop() ? [] : loadLibrary()
  );
  const [selectedId, setSelectedId] = useState<string | null>(() => {
    if (isDesktop()) return null;
    const initial = loadLibrary();
    return initial[0]?.id ?? null;
  });

  const [workspaceMode, setWorkspaceMode] = useState<WorkspaceMode>('library');
  const [activeFilter, setActiveFilter] = useState<SidebarFilter>('all');
  const [animationSubFilter, setAnimationSubFilter] = useState<'all' | 'movie' | 'series'>('all');
  const [selectedGenre, setSelectedGenre] = useState<string | null>(null);
  const [selectedActorFilter, setSelectedActorFilter] = useState<string | null>(null);
  const [searchQuery, setSearchQuery] = useState('');
  const [catalogSearchItems, setCatalogSearchItems] = useState<F2mItem[]>([]);
  const [catalogSearchLoading, setCatalogSearchLoading] = useState(false);
  const [catalogInitialQuery, setCatalogInitialQuery] = useState('');
  const [sortField, setSortField] = useState<SortField>('custom');
  const [sortDirection, setSortDirection] = useState<SortDirection>('asc');
  const [viewMode, setViewMode] = useState<ViewMode>('grid');

  // Collapsible desktop panels
  const [sidebarCollapsed, setSidebarCollapsed] = useState(false);
  const [previewCollapsed, setPreviewCollapsed] = useState(false);

  const [tmdbConfigured, setTmdbConfigured] = useState<boolean | null>(null);
  const [mobileSidebarOpen, setMobileSidebarOpen] = useState(false);
  const [mobilePreviewOpen, setMobilePreviewOpen] = useState(false);

  // Actors, Hard Drives, Modals & Drag-and-drop state
  const [actors, setActors] = useState<ActorProfile[]>(() =>
    loadActors(isDesktop() ? [] : loadLibrary())
  );
  const [drives, setDrives] = useState<StorageDrive[]>(loadDrives);
  const [siteProfiles, setSiteProfiles] = useState<SiteProfile[]>(loadSiteProfiles);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [htmlModalOpen, setHtmlModalOpen] = useState(false);
  const [droppedFilesQueue, setDroppedFilesQueue] = useState<File[] | null>(null);
  const [tmdbModalState, setTmdbModalState] = useState<{
    open: boolean;
    target: MediaItem | null;
  }>({ open: false, target: null });
  const [trailerModalItem, setTrailerModalItem] = useState<MediaItem | null>(null);
  const [inboxFolders, setInboxFoldersState] = useState<InboxFolder[]>([]);
  const [inboxReport, setInboxReport] = useState<InboxScanReport | null>(null);
  const [inboxScanning, setInboxScanning] = useState(false);
  const [networkToolsOpen, setNetworkToolsOpen] = useState(false);
  const [inboxNotice, setInboxNotice] = useState<string | null>(null);
  const [theaterOpenId, setTheaterOpenId] = useState<string | null>(null);
  const [theaterMode, setTheaterMode] = useState<'movie' | 'trailer'>('movie');
  const [isWindowDragging, setIsWindowDragging] = useState(false);
  const [actionNotice, setActionNotice] = useState<string | null>(null);

  // نسخه دسکتاپ: تا زمان خواندن SQLite نباید داده‌ای روی پایگاه‌داده نوشته شود.
  const desktopHydratedRef = useRef(!isDesktop());
  const desktopSyncTimerRef = useRef<number | null>(null);
  const autoOrganizeInFlightRef = useRef<Set<string>>(new Set());

  // روی دسکتاپ منبع حقیقت SQLite است؛ نوشتن در localStorage هم بی‌فایده است و هم
  // باعث می‌شود مهاجرت یک‌باره با داده‌های پیش‌فرض اشتباهاً فعال شود.
  useEffect(() => {
    if (isDesktop()) return;
    saveSiteProfiles(siteProfiles);
  }, [siteProfiles]);

  useEffect(() => {
    if (isDesktop()) return;
    saveDrives(drives);
  }, [drives]);

  useEffect(() => {
    if (isDesktop()) return;
    saveActors(actors);
  }, [actors]);

  useEffect(() => {
    setActors((prev) => buildActorsFromLibrary(prev, library));
  }, [library]);

  useEffect(() => {
    if (isDesktop()) return;
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(library));
    } catch {
      // Ignore storage quota errors
    }
  }, [library]);

  // ---- دسکتاپ: بارگذاری از SQLite و مهاجرت یک‌باره داده‌های localStorage ----
  useEffect(() => {
    if (!isDesktop()) return;
    let cancelled = false;

    (async () => {
      const snapshot = await loadDesktopSnapshot();
      if (cancelled) return;

      if (snapshot) {
        setLibrary(snapshot.library);
        if (snapshot.drives.length > 0) {
          // دادهٔ SQLite هم مثل localStorage باید نرمال‌سازی شود تا رندر نشکند.
          setDrives(snapshot.drives.map((drive, index) => normalizeDrive(drive, index)));
        }
        if (snapshot.siteProfiles.length > 0) setSiteProfiles(snapshot.siteProfiles);
        setActors(
          snapshot.actors.length > 0
            ? snapshot.actors
            : buildActorsFromLibrary([], snapshot.library)
        );
        setSelectedId(snapshot.library[0]?.id ?? null);
      }

      desktopHydratedRef.current = true;
      // اگر پایگاه‌داده هیچ هاردی ندارد، هاردهای پیش‌فرضِ نمایش‌داده‌شده را ثبت می‌کنیم
      // تا شناسه‌هایشان در SQLite هم موجود باشد و انتقال بومی به آن‌ها کار کند.
      if (snapshot && snapshot.drives.length === 0) {
        void persistDrives(drives);
      }
      // همان دلیل برای پروفایل پیش‌فرض سایت‌ها: آنچه در رابط دیده می‌شود در SQLite هم باشد.
      if (snapshot && snapshot.siteProfiles.length === 0) {
        void persistSiteProfiles(siteProfiles);
      }
    })();

    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    if (!isDesktop() || !desktopHydratedRef.current) return;
    if (desktopSyncTimerRef.current !== null) {
      window.clearTimeout(desktopSyncTimerRef.current);
    }
    desktopSyncTimerRef.current = window.setTimeout(() => {
      desktopSyncTimerRef.current = null;
      void persistLibrary(library);
    }, 350);
  }, [library]);

  useEffect(() => {
    if (!isDesktop() || !desktopHydratedRef.current) return;
    void persistDrives(drives);
  }, [drives]);

  useEffect(() => {
    if (!isDesktop() || !desktopHydratedRef.current) return;
    void persistActors(actors);
  }, [actors]);

  useEffect(() => {
    if (!isDesktop() || !desktopHydratedRef.current) return;
    void persistSiteProfiles(siteProfiles);
  }, [siteProfiles]);

  // ---- پوشه‌های خام/Inbox: اسکن خودکار هنگام باز شدن برنامه (بدون انتقال خودکار) ----
  useEffect(() => {
    if (!isDesktop()) return;
    let cancelled = false;

    (async () => {
      try {
        const folders = await listInboxFolders();
        if (cancelled) return;
        setInboxFoldersState(folders);
        if (folders.length === 0) return;

        setInboxScanning(true);
        const report = await scanInboxFolders();
        if (cancelled || !report) return;
        setInboxReport(report);
        if (report.candidates.length > 0) {
          setInboxNotice(
            `${report.candidates.length} مورد جدید در پوشه‌های خام پیدا شد؛ پیش از انتقال تأیید کنید.`
          );
        }
      } catch (error) {
        console.error('[inbox] اسکن خودکار پوشه‌های خام ناموفق بود:', error);
      } finally {
        if (!cancelled) setInboxScanning(false);
      }
    })();

    return () => {
      cancelled = true;
    };
  }, []);

  const handleInboxScan = async () => {
    setInboxScanning(true);
    setInboxNotice(null);
    try {
      const report = await scanInboxFolders();
      setInboxReport(report);
    } catch (error) {
      setInboxNotice(
        error instanceof Error ? error.message : 'اسکن پوشه‌های خام ناموفق بود.'
      );
    } finally {
      setInboxScanning(false);
    }
  };

  const handleInboxFoldersChange = (next: InboxFolder[]) => {
    setInboxFoldersState(next);
    void setInboxFolders(next.map((folder) => folder.path))
      .then((saved) => setInboxFoldersState(saved))
      .catch((error) => {
        console.error('[inbox] ذخیره پوشه‌های خام ناموفق بود:', error);
      });
  };

  useEffect(() => {
    let cancelled = false;
    getTmdbStatus()
      .then((status) => {
        if (!cancelled) setTmdbConfigured(Boolean(status.configured));
      })
      .catch(() => {
        if (!cancelled) setTmdbConfigured(false);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const counts = useMemo(() => {
    const incompleteCount = library.filter((i) => isItemIncomplete(i)).length;
    return {
      all: library.length,
      movie: library.filter((i) => i.mediaType === 'movie').length,
      series: library.filter((i) => i.mediaType === 'series').length,
      animation: library.filter((i) => i.mediaType === 'animation').length,
      incomplete: incompleteCount,
      complete: library.length - incompleteCount,
    };
  }, [library]);

  const genres = useMemo(() => {
    const map = new Map<string, number>();
    for (const item of library) {
      for (const g of item.genres) {
        const name = g.trim();
        if (!name) continue;
        map.set(name, (map.get(name) || 0) + 1);
      }
    }
    return Array.from(map.entries())
      .map(([name, count]) => ({ name, count }))
      .sort((a, b) => b.count - a.count || a.name.localeCompare(b.name, 'fa'));
  }, [library]);

  const availableCountries = useMemo(() => {
    const presets = [
      'آمریکا',
      'ایران',
      'بریتانیا',
      'فرانسه',
      'آلمان',
      'ژاپن',
      'کره جنوبی',
      'کانادا',
      'ایتالیا',
      'اسپانیا',
      'هند',
    ];
    const set = new Set<string>(presets);
    for (const item of library) {
      for (const c of item.countries || []) {
        const name = c.trim();
        if (name) set.add(name);
      }
    }
    return Array.from(set);
  }, [library]);

  // جستجوی اصلی آرشیو از کاتالوگ فیلم‌۲مدیا و زردفیلم (جدول f2m_items) هم استفاده می‌کند.
  useEffect(() => {
    const q = searchQuery.trim();
    if (workspaceMode !== 'library' || q.length < 2 || !isDesktop()) {
      setCatalogSearchItems([]);
      setCatalogSearchLoading(false);
      return;
    }
    let cancelled = false;
    setCatalogSearchLoading(true);
    const timer = window.setTimeout(() => {
      void listF2mItems(24, q, 'newest', 'all')
        .then((rows) => {
          if (!cancelled) setCatalogSearchItems(rows);
        })
        .catch(() => {
          if (!cancelled) setCatalogSearchItems([]);
        })
        .finally(() => {
          if (!cancelled) setCatalogSearchLoading(false);
        });
    }, 350);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [searchQuery, workspaceMode]);

  const filteredItems = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    const actorFilterKey = selectedActorFilter ? normalizeActorKey(selectedActorFilter) : null;

    const filtered = library.filter((item) => {
      if (actorFilterKey) {
        const hasActor = item.cast.some(
          (c) => normalizeActorKey(c.name) === actorFilterKey
        );
        if (!hasActor) return false;
      }

      if (selectedGenre && !item.genres.includes(selectedGenre)) {
        return false;
      }

      if (!selectedGenre && !actorFilterKey) {
        if (activeFilter === 'movie' && item.mediaType !== 'movie') return false;
        if (activeFilter === 'series' && item.mediaType !== 'series') return false;
        if (activeFilter === 'animation') {
          if (item.mediaType !== 'animation') return false;
          const isAnimSeries =
            item.animationFormat === 'series' ||
            (item.seasons && item.seasons.length > 0);
          if (animationSubFilter === 'movie' && isAnimSeries) return false;
          if (animationSubFilter === 'series' && !isAnimSeries) return false;
        }
        if (activeFilter === 'incomplete' && !isItemIncomplete(item)) return false;
        if (activeFilter === 'complete' && isItemIncomplete(item)) return false;
      }

      if (q) {
        const haystack = [
          item.title,
          item.originalTitle || '',
          item.director,
          item.folderName || '',
          ...item.genres,
          ...(item.countries || []),
          ...item.cast.map((c) => c.name),
        ]
          .join(' ')
          .toLowerCase();
        if (!haystack.includes(q)) return false;
      }

      return true;
    });

    const sorted = [...filtered].sort((a, b) => {
      let cmp = 0;
      if (sortField === 'custom') {
        cmp = a.customOrder - b.customOrder;
      } else if (sortField === 'title') {
        cmp = a.title.localeCompare(b.title, 'fa');
      } else if (sortField === 'director') {
        cmp = (a.director || '').localeCompare(b.director || '', 'fa');
      } else if (sortField === 'country') {
        cmp = (a.countries?.[0] || '').localeCompare(b.countries?.[0] || '', 'fa');
      } else if (sortField === 'year') {
        cmp = (a.year || 0) - (b.year || 0);
      } else if (sortField === 'rating') {
        cmp = a.rating - b.rating;
      } else if (sortField === 'createdAt') {
        cmp = a.createdAt - b.createdAt;
      }
      return sortDirection === 'asc' ? cmp : -cmp;
    });

    return sorted;
  }, [
    library,
    activeFilter,
    animationSubFilter,
    selectedGenre,
    selectedActorFilter,
    searchQuery,
    sortField,
    sortDirection,
  ]);

  const selectedItem = useMemo(
    () => library.find((item) => item.id === selectedId) ?? filteredItems[0] ?? null,
    [library, selectedId, filteredItems]
  );

  const theaterItem = useMemo(
    () => library.find((item) => item.id === theaterOpenId) ?? null,
    [library, theaterOpenId]
  );

  const handleSelect = (id: string) => {
    setSelectedId(id);
    setTheaterMode('movie');
    setTheaterOpenId(id);
    setMobilePreviewOpen(false);
  };

  /** پخش سریع تریلر از کارت پوستر، مستقیماً در نمای تمام‌صفحه و روی تب تریلر. */
  const handleQuickPlayTrailer = (item: MediaItem) => {
    setSelectedId(item.id);
    setTheaterMode('trailer');
    setTheaterOpenId(item.id);
    setMobilePreviewOpen(false);
  };

  /** پخش کامل فیلم/سریال از منوی راست‌کلیک کارت. */
  const handlePlayItem = (item: MediaItem) => {
    setSelectedId(item.id);
    setTheaterMode('movie');
    setTheaterOpenId(item.id);
    setMobilePreviewOpen(false);
  };

  /** ویرایش متادیتا در میز مرتب‌سازی. */
  const handleEditItemFromMenu = (item: MediaItem) => {
    setSelectedId(item.id);
    setWorkspaceMode('incomplete');
    setMobilePreviewOpen(false);
  };

  /** باز کردن پوشه واقعی اثر در Explorer؛ اول پوشه مقصد، بعد مسیر مبدأ. */
  const handleOpenFolder = (item: MediaItem) => {
    const path = item.targetFolderPath?.trim() || resolveItemSourcePath(item);
    if (!path) return;
    void revealPath(path).catch((error: unknown) => {
      console.error('[library] باز کردن پوشه ناموفق بود:', error);
    });
  };

  /** کپی عنوان و مسیر اثر در کلیپ‌بورد. */
  const handleCopyItem = (item: MediaItem) => {
    const path = item.targetFolderPath?.trim() || resolveItemSourcePath(item) || '';
    const text = [
      item.title,
      item.year ? `(${item.year})` : '',
      path ? `\n${path}` : '',
    ]
      .filter(Boolean)
      .join(' ');
    void navigator.clipboard
      .writeText(text.trim())
      .then(() => {
        setActionNotice(`«${item.title}» کپی شد.`);
        window.setTimeout(() => setActionNotice(null), 2400);
      })
      .catch(() => setActionNotice('کپی انجام نشد.'));
  };

  /** افزودن اثر به صف تکمیل افزونه مرورگر. */
  const handleSendToExtension = (item: MediaItem) => {
    if (!isDesktop()) {
      setActionNotice('ارسال به اکستنشن فقط در نسخه دسکتاپ در دسترس است.');
      return;
    }
    void queueMediaForExtension(item.id)
      .then(() => {
        setActionNotice(`«${item.title}» در صف افزونه قرار گرفت.`);
        window.setTimeout(() => setActionNotice(null), 3000);
      })
      .catch((error: unknown) => {
        setActionNotice(
          error instanceof Error ? error.message : 'ارسال به اکستنشن ناموفق بود.'
        );
      });
  };

  const handleUpdateItem = (updated: MediaItem) => {
    setLibrary((prev) => prev.map((item) => (item.id === updated.id ? updated : item)));
  };

  /**
   * ثبت فیلم: ابتدا مسیر/هارد را تعیین می‌کند و اگر فایل واقعی روی دیسک ثبت شده
   * باشد، انتقال بومی Rust بلافاصله اجرا می‌شود (منبع هرگز حذف نمی‌شود).
   */
  const autoOrganizeRegisteredItem = async (
    item: MediaItem,
    plan: ReturnType<typeof computeRoutingPlan>
  ) => {
    if (!isDesktop() || !plan.drive) return;
    const sourcePath = resolveItemSourcePath(item);
    if (!sourcePath || item.organizationStatus === 'moved') return;
    if (autoOrganizeInFlightRef.current.has(item.id)) return;
    if (
      item.targetFolderPath &&
      sourcePath.replace(/[\\/]+$/, '').toLowerCase() ===
        item.targetFolderPath.replace(/[\\/]+$/, '').toLowerCase()
    ) {
      return;
    }

    autoOrganizeInFlightRef.current.add(item.id);
    try {
      // نسخه دسکتاپ: کپی فقط (بدون حذف مبدأ) از طریق صف واقعی موتور انتقال
      // انجام می‌شود؛ وضعیت «منتقل‌شده» فقط پس از تکمیل واقعی کار ثبت می‌شود.
      const job = await enqueueTransferJob({
        mediaId: item.id,
        driveId: plan.drive.id,
        deleteSource: false,
        sourcePath,
        priority: 0,
      });
      await startTransferQueue();
      await new Promise<void>((resolve) => {
        let settled = false;
        let unlisten: (() => void) | null = null;
        let timer = 0;
        const finish = () => {
          if (settled) return;
          settled = true;
          window.clearTimeout(timer);
          unlisten?.();
          resolve();
        };
        const applyTerminal = (update: TransferJobView) => {
          if (!['completed', 'failed', 'cancelled', 'skipped'].includes(update.state)) {
            return;
          }
          if (update.state === 'completed') {
            const destinationPath = update.destinationRoot || plan.fullDisplayPath;
            const separator = destinationPath.includes('\\') ? '\\' : '/';
            setLibrary((prev) =>
              prev.map((existing) => {
                if (existing.id !== item.id) return existing;
                const primaryFileName = existing.mediaFiles?.primaryFileName;
                return {
                  ...existing,
                  driveId: plan.drive?.id ?? existing.driveId,
                  targetFolderPath: destinationPath,
                  organizationStatus: 'moved',
                  mediaFiles: {
                    ...existing.mediaFiles,
                    // کپی فقط: مبدأ حذف نمی‌شود و مسیر اصلی برای مرجع می‌ماند.
                    sourcePathHint: existing.mediaFiles?.sourcePathHint,
                    primaryFilePath: primaryFileName
                      ? `${destinationPath}${separator}${primaryFileName}`
                      : existing.mediaFiles?.primaryFilePath,
                  },
                };
              })
            );
          }
          finish();
        };
        // سقف انتظار: اگر کار در صف نماند، قفل درون‌حافظه‌ای باز می‌شود.
        timer = window.setTimeout(finish, 10 * 60 * 1000);
        void listenDesktopEvent<{ job: TransferJobView }>('transfer-queue', (payload) => {
          const update = payload?.job;
          if (!update || update.id !== job.id) return;
          applyTerminal(update);
        }).then((stop) => {
          unlisten = stop;
          if (settled) stop();
          else {
            // اگر کار پیش از ثبت شنونده تمام شده باشد، از فهرست واقعی خوانده می‌شود.
            void listTransferJobs()
              .then((jobs) => {
                const found = jobs.find((entry) => entry.id === job.id);
                if (found) applyTerminal(found);
              })
              .catch(() => undefined);
          }
        });
      });
    } catch {
      // ثبت کار در صف ناموفق بود؛ وضعیت اثر دست‌نخورده می‌ماند.
    } finally {
      autoOrganizeInFlightRef.current.delete(item.id);
    }
  };

  /** مسیر و هارد را برای یک عنوان تازه تعیین و در صورت امکان انتقال را شروع می‌کند. */
  const registerItem = (item: MediaItem, replaceExisting = false) => {
    const plan = computeRoutingPlan(item, drives);
    const hasMedia = Boolean(
      item.mediaFiles?.primaryFileName || item.mediaFiles?.sourcePathHint
    );
    const routed: MediaItem = {
      ...item,
      driveId: item.driveId || plan.drive?.id || null,
      targetFolderPath: item.targetFolderPath || plan.fullDisplayPath,
      organizationStatus:
        item.organizationStatus === 'moved'
          ? 'moved'
          : hasMedia && plan.drive
          ? 'ready'
          : 'unassigned',
    };
    setLibrary((prev) =>
      replaceExisting
        ? prev.map((existing) => (existing.id === routed.id ? routed : existing))
        : [routed, ...prev]
    );
    setSelectedId(routed.id);
    void autoOrganizeRegisteredItem(routed, plan);
    return routed;
  };

  const handleDeleteItem = (id: string) => {
    if (theaterOpenId === id) setTheaterOpenId(null);
    setLibrary((prev) => {
      const next = prev.filter((item) => item.id !== id);
      if (selectedId === id) {
        setSelectedId(next[0]?.id ?? null);
      }
      return next;
    });
    setMobilePreviewOpen(false);
  };

  const handleMoveItem = (id: string, direction: 'up' | 'down') => {
    const visibleIds = filteredItems.map((i) => i.id);
    const idx = visibleIds.indexOf(id);
    if (idx === -1) return;
    const swapIdx = direction === 'up' ? idx - 1 : idx + 1;
    if (swapIdx < 0 || swapIdx >= visibleIds.length) return;

    const targetId = visibleIds[swapIdx];
    setLibrary((prev) => {
      const itemA = prev.find((i) => i.id === id);
      const itemB = prev.find((i) => i.id === targetId);
      if (!itemA || !itemB) return prev;
      const orderA = itemA.customOrder;
      const orderB = itemB.customOrder;
      return prev.map((i) => {
        if (i.id === id) return { ...i, customOrder: orderB };
        if (i.id === targetId) return { ...i, customOrder: orderA };
        return i;
      });
    });
  };

  const handleImportHtmlItems = (newItems: MediaItem[]) => {
    if (newItems.length === 0) return;
    setLibrary((prev) => [
      ...newItems.map((item) => {
        const plan = computeRoutingPlan(item, drives);
        return {
          ...item,
          driveId: item.driveId || plan.drive?.id || null,
          targetFolderPath: item.targetFolderPath || plan.fullDisplayPath,
        };
      }),
      ...prev,
    ]);
    setSelectedId(newItems[0].id);
    setActiveFilter('all');
    setSelectedGenre(null);
    if (newItems.some((item) => isItemIncomplete(item))) {
      setWorkspaceMode('incomplete');
    } else {
      setWorkspaceMode('library');
    }
  };

  const handleExportLibrary = () => {
    const blob = new Blob([JSON.stringify(library, null, 2)], {
      type: 'application/json;charset=utf-8',
    });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `cinemamac-archive-${new Date().toISOString().slice(0, 10)}.json`;
    a.click();
    URL.revokeObjectURL(url);
  };

  const sectionHeading =
    workspaceMode === 'f2m'
      ? 'کاتالوگ فیلم‌۲مدیا و زردفیلم'
      : workspaceMode === 'actors'
      ? 'مدیریت و ترتیب بازیگران'
      : workspaceMode === 'drives'
      ? 'مدیریت هاردها و انتقال خودکار'
      : workspaceMode === 'verify'
      ? 'اعتبارسنجی متادیتا با TMDB'
      : workspaceMode === 'inbox'
      ? 'پوشه‌های خام و انتقال با تأیید'
      : workspaceMode === 'add'
      ? 'افزودن عنوان جدید'
      : workspaceMode === 'incomplete'
      ? 'مرتب‌سازی موارد ناقص'
      : selectedActorFilter
      ? `آثار بازیگر: ${selectedActorFilter}`
      : selectedGenre
      ? `ژانر: ${selectedGenre}`
      : activeFilter === 'all'
      ? 'آرشیو فیلم و سریال'
      : activeFilter === 'movie'
      ? 'فیلم‌ها'
      : activeFilter === 'series'
      ? 'سریال‌ها'
      : activeFilter === 'animation'
      ? 'انیمیشن‌ها'
      : activeFilter === 'complete'
      ? 'کامل‌شده‌ها'
      : 'نیازمند تکمیل';

  return (
    <div
      className="relative flex h-screen w-screen overflow-hidden bg-[#0b0c0f] text-[#f3f4f6]"
      onDragOver={(e) => {
        if (e.dataTransfer.types.includes('Files')) {
          e.preventDefault();
          setIsWindowDragging(true);
        }
      }}
      onDragLeave={(e) => {
        if (
          e.currentTarget === e.target ||
          !e.currentTarget.contains(e.relatedTarget as Node)
        ) {
          setIsWindowDragging(false);
        }
      }}
      onDrop={async (e) => {
        if (!e.dataTransfer.types.includes('Files')) return;
        e.preventDefault();
        setIsWindowDragging(false);
        const files = await collectFilesFromDataTransfer(e.dataTransfer);
        if (files.length > 0) {
          setDroppedFilesQueue(files);
          setHtmlModalOpen(true);
        }
      }}
    >
      {/* Desktop Sidebar (Collapsible) */}
      {!sidebarCollapsed ? (
        <div className="hidden md:block h-full">
          <Sidebar
            workspaceMode={workspaceMode}
            activeFilter={activeFilter}
            selectedGenre={selectedGenre}
            genres={genres}
            counts={counts}
            siteProfilesCount={siteProfiles.length}
            actorsCount={actors.length}
            drivesCount={drives.length}
            onSelectWorkspaceMode={setWorkspaceMode}
            onSelectFilter={(f) => {
              setSelectedActorFilter(null);
              setAnimationSubFilter('all');
              setActiveFilter(f);
            }}
            onSelectGenre={(g) => {
              setSelectedActorFilter(null);
              setSelectedGenre(g);
            }}
            onOpenHtmlImport={() => {
              setDroppedFilesQueue(null);
              setHtmlModalOpen(true);
            }}
            onOpenSettings={() => setSettingsOpen(true)}
            onExportLibrary={handleExportLibrary}
            onCollapse={() => setSidebarCollapsed(true)}
            tmdbConfigured={tmdbConfigured}
          />
        </div>
      ) : null}

      {/* Mobile Sidebar Drawer */}
      {mobileSidebarOpen ? (
        <div
          className="fixed inset-0 z-40 flex md:hidden bg-black/70 backdrop-blur-sm"
          onClick={() => setMobileSidebarOpen(false)}
        >
          <div className="h-full" onClick={(e) => e.stopPropagation()}>
            <Sidebar
              workspaceMode={workspaceMode}
              activeFilter={activeFilter}
              selectedGenre={selectedGenre}
              genres={genres}
              counts={counts}
              siteProfilesCount={siteProfiles.length}
              actorsCount={actors.length}
              drivesCount={drives.length}
              onSelectWorkspaceMode={(m) => {
                setWorkspaceMode(m);
                setMobileSidebarOpen(false);
              }}
              onSelectFilter={(f) => {
                setSelectedActorFilter(null);
                setAnimationSubFilter('all');
                setActiveFilter(f);
                setMobileSidebarOpen(false);
              }}
              onSelectGenre={(g) => {
                setSelectedActorFilter(null);
                setSelectedGenre(g);
                setMobileSidebarOpen(false);
              }}
              onOpenHtmlImport={() => {
                setMobileSidebarOpen(false);
                setDroppedFilesQueue(null);
                setHtmlModalOpen(true);
              }}
              onOpenSettings={() => {
                setMobileSidebarOpen(false);
                setSettingsOpen(true);
              }}
              onExportLibrary={handleExportLibrary}
              tmdbConfigured={tmdbConfigured}
            />
          </div>
        </div>
      ) : null}

      {/* Center Workspace */}
      <main className="flex flex-1 flex-col min-w-0 bg-[#0b0c0f]">
        {/* Minimal macOS Top Bar */}
        <header className="flex flex-wrap items-center justify-between gap-3 border-b border-white/[0.08] bg-[#101216]/90 backdrop-blur-xl px-5 py-3">
          <div className="flex items-center gap-2.5 min-w-0">
            <button
              type="button"
              onClick={() => setMobileSidebarOpen(true)}
              className="md:hidden rounded-lg p-1.5 text-white/70 hover:bg-white/[0.08]"
              aria-label="منو"
            >
              <Menu className="h-5 w-5" />
            </button>

            {sidebarCollapsed ? (
              <button
                type="button"
                onClick={() => setSidebarCollapsed(false)}
                title="باز کردن نوار کناری"
                className="hidden md:inline-flex rounded-lg p-1.5 text-white/60 hover:bg-white/[0.08] hover:text-white transition-colors"
              >
                <PanelRightOpen className="h-4 w-4" />
              </button>
            ) : null}

            <div className="flex items-baseline gap-2.5 min-w-0">
              <h1 className="truncate text-[15.5px] font-semibold tracking-tight text-white">
                {sectionHeading}
              </h1>
              {workspaceMode === 'library' ? (
                <span className="font-mono-num text-[12px] text-white/40 shrink-0">
                  {filteredItems.length} عنوان
                </span>
              ) : null}
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            {/* Minimal Workspace Mode Switcher */}
            <div className="flex items-center gap-0.5 rounded-lg bg-[#171920] p-0.5 border border-white/[0.08]">
              <button
                type="button"
                onClick={() => setWorkspaceMode('library')}
                className={`rounded-md px-2.5 py-1 text-[12px] font-medium transition-colors whitespace-nowrap ${
                  workspaceMode === 'library'
                    ? 'bg-[#282c36] text-white'
                    : 'text-white/55 hover:text-white'
                }`}
              >
                آرشیو
              </button>
              <button
                type="button"
                onClick={() => setWorkspaceMode('incomplete')}
                className={`inline-flex items-center gap-1.5 rounded-md px-2.5 py-1 text-[12px] font-medium transition-colors whitespace-nowrap ${
                  workspaceMode === 'incomplete'
                    ? 'bg-[#0a84ff] text-white'
                    : 'text-white/65 hover:text-white'
                }`}
              >
                <SlidersHorizontal className="h-3 w-3" />
                <span>ناقص‌ها</span>
                <span className="font-mono-num text-[11px] opacity-80">
                  ({counts.incomplete})
                </span>
              </button>
              <button
                type="button"
                onClick={() => setWorkspaceMode('add')}
                className={`inline-flex items-center gap-1 rounded-md px-2.5 py-1 text-[12px] font-medium transition-colors whitespace-nowrap ${
                  workspaceMode === 'add'
                    ? 'bg-[#0a84ff] text-white'
                    : 'text-white/65 hover:text-white'
                }`}
              >
                <Plus className="h-3.5 w-3.5" />
                <span>افزودن</span>
              </button>
              <button
                type="button"
                onClick={() => setWorkspaceMode('actors')}
                className={`inline-flex items-center gap-1 rounded-md px-2.5 py-1 text-[12px] font-medium transition-colors whitespace-nowrap ${
                  workspaceMode === 'actors'
                    ? 'bg-[#0a84ff] text-white'
                    : 'text-white/65 hover:text-white'
                }`}
              >
                <Users className="h-3.5 w-3.5" />
                <span>بازیگران</span>
              </button>
              <button
                type="button"
                onClick={() => setWorkspaceMode('drives')}
                className={`inline-flex items-center gap-1 rounded-md px-2.5 py-1 text-[12px] font-medium transition-colors whitespace-nowrap ${
                  workspaceMode === 'drives'
                    ? 'bg-[#0a84ff] text-white'
                    : 'text-white/65 hover:text-white'
                }`}
              >
                <HardDrive className="h-3.5 w-3.5" />
                <span>هاردها</span>
              </button>
              <button
                type="button"
                onClick={() => setWorkspaceMode('verify')}
                className={`inline-flex items-center gap-1 rounded-md px-2.5 py-1 text-[12px] font-medium transition-colors whitespace-nowrap ${
                  workspaceMode === 'verify'
                    ? 'bg-[#0a84ff] text-white'
                    : 'text-white/65 hover:text-white'
                }`}
              >
                <BadgeCheck className="h-3.5 w-3.5" />
                <span>اعتبارسنجی</span>
              </button>
              <button
                type="button"
                onClick={() => setNetworkToolsOpen(true)}
                className="inline-flex items-center gap-1 rounded-md px-2.5 py-1 text-[12px] font-medium text-white/65 hover:text-white whitespace-nowrap"
              >
                <Globe2 className="h-3.5 w-3.5" />
                <span>شبکه و افزونه</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  setWorkspaceMode('inbox');
                  setInboxNotice(null);
                }}
                className={`inline-flex items-center gap-1 rounded-md px-2.5 py-1 text-[12px] font-medium transition-colors whitespace-nowrap ${
                  workspaceMode === 'inbox'
                    ? 'bg-[#0a84ff] text-white'
                    : 'text-white/65 hover:text-white'
                }`}
              >
                <Inbox className="h-3.5 w-3.5" />
                <span>پوشه خام</span>
              </button>
            </div>

            {workspaceMode === 'library' ? (
              <>
                <div className="relative w-44 sm:w-56">
                  <Search className="pointer-events-none absolute right-3 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-white/40" />
                  <input
                    type="text"
                    value={searchQuery}
                    onChange={(e) => setSearchQuery(e.target.value)}
                    placeholder="جستجو..."
                    className="w-full rounded-lg border border-white/[0.09] bg-[#171920] py-1.5 pr-8 pl-7 text-[12.5px] text-white placeholder:text-white/35 focus:border-[#0a84ff] focus:outline-none"
                  />
                  {searchQuery ? (
                    <button
                      type="button"
                      onClick={() => setSearchQuery('')}
                      className="absolute left-2 top-1/2 -translate-y-1/2 text-white/40 hover:text-white"
                      aria-label="پاک کردن جستجو"
                    >
                      <X className="h-3.5 w-3.5" />
                    </button>
                  ) : null}
                </div>

                <button
                  type="button"
                  onClick={() => {
                    setDroppedFilesQueue(null);
                    setHtmlModalOpen(true);
                  }}
                  className="hidden sm:inline-flex items-center gap-1.5 rounded-lg border border-white/[0.1] bg-white/[0.05] px-3 py-1.5 text-[12px] font-medium text-white/85 hover:bg-white/[0.1] transition-colors whitespace-nowrap shrink-0"
                >
                  <FolderInput className="h-3.5 w-3.5 text-[#0a84ff]" />
                  <span>پوشه HTML</span>
                </button>

                {previewCollapsed ? (
                  <button
                    type="button"
                    onClick={() => setPreviewCollapsed(false)}
                    title="باز کردن پنل پیش‌نمایش"
                    className="hidden lg:inline-flex rounded-lg border border-white/[0.09] bg-white/[0.05] p-1.5 text-white/70 hover:bg-white/[0.1] hover:text-white transition-colors"
                  >
                    <PanelLeftOpen className="h-4 w-4" />
                  </button>
                ) : null}
              </>
            ) : null}
          </div>
        </header>

        {inboxNotice ? (
          <div className="flex flex-wrap items-center justify-between gap-2 border-b border-amber-500/25 bg-amber-500/10 px-5 py-2 text-[12px] text-amber-100">
            <span className="min-w-0 leading-relaxed">{inboxNotice}</span>
            <button
              type="button"
              onClick={() => {
                setWorkspaceMode('inbox');
                setInboxNotice(null);
              }}
              className="shrink-0 rounded-md border border-amber-400/40 bg-amber-400/15 px-2.5 py-1 text-[11.5px] font-medium text-amber-50 hover:bg-amber-400/25"
            >
              بررسی و تأیید انتقال
            </button>
          </div>
        ) : null}

        {workspaceMode === 'f2m' ? (
          <WorkspaceErrorBoundary title="کاتالوگ فیلم‌۲مدیا و زردفیلم">
            <Film2MediaWorkspace initialQuery={catalogInitialQuery} />
          </WorkspaceErrorBoundary>
        ) : workspaceMode === 'actors' ? (
          <ActorsWorkspace
            actors={actors}
            library={library}
            tmdbConfigured={tmdbConfigured}
            onSaveActors={setActors}
            onFilterLibraryByActor={(actorName) => {
              setSelectedActorFilter(actorName);
              setSelectedGenre(null);
              setActiveFilter('all');
              setWorkspaceMode('library');
            }}
            onSelectWorkInLibrary={(itemId) => {
              setSelectedId(itemId);
              setWorkspaceMode('library');
            }}
          />
        ) : workspaceMode === 'inbox' ? (
          <WorkspaceErrorBoundary title="پوشه‌های خام">
            <InboxWorkspace
              folders={inboxFolders}
              report={inboxReport}
              scanning={inboxScanning}
              drives={drives}
              onFoldersChange={handleInboxFoldersChange}
              onReportChange={setInboxReport}
              onScan={() => void handleInboxScan()}
              onRegisterItem={(item) =>
                setLibrary((prev) => [...prev, item])
              }
            />
          </WorkspaceErrorBoundary>
        ) : workspaceMode === 'verify' ? (
          <WorkspaceErrorBoundary title="اعتبارسنجی متادیتا">
            <MetadataVerification
              library={library}
              tmdbConfigured={tmdbConfigured}
              onApplyItem={handleUpdateItem}
            />
          </WorkspaceErrorBoundary>
        ) : workspaceMode === 'drives' ? (
          <WorkspaceErrorBoundary title="هاردها و انتقال خودکار">
            <DrivesWorkspace
              drives={drives}
              library={library}
              onSaveDrives={setDrives}
              onUpdateItem={handleUpdateItem}
              onBatchUpdateLibrary={setLibrary}
              onOpenInOrganizer={(itemId) => {
                setSelectedId(itemId);
                setWorkspaceMode('incomplete');
              }}
            />
          </WorkspaceErrorBoundary>
        ) : workspaceMode === 'incomplete' || workspaceMode === 'add' ? (
          <IncompleteOrganizer
            mode={workspaceMode}
            library={library}
            selectedId={selectedId}
            tmdbConfigured={tmdbConfigured}
            availableGenres={genres.map((g) => g.name)}
            availableCountries={availableCountries}
            siteProfiles={siteProfiles}
            drives={drives}
            actors={actors}
            onSelect={(id) => setSelectedId(id)}
            onUpdate={handleUpdateItem}
            onCreateNew={(item, keepInAddMode) => {
              registerItem(item);
              if (!keepInAddMode) {
                setWorkspaceMode('library');
              }
            }}
            onSwitchMode={setWorkspaceMode}
            onOpenSettings={() => setSettingsOpen(true)}
          />
        ) : (
          <>
            {/* Minimal Sorting & View Strip */}
            <div className="flex flex-wrap items-center justify-between gap-3 border-b border-white/[0.06] bg-[#0e1014] px-5 py-2">
              <div className="flex flex-wrap items-center gap-2">
                <span className="text-[11.5px] text-white/45">مرتب‌سازی:</span>
                <select
                  value={sortField}
                  onChange={(e) => {
                    const next = e.target.value as SortField;
                    setSortField(next);
                    if (next === 'rating' || next === 'year' || next === 'createdAt') {
                      setSortDirection('desc');
                    } else {
                      setSortDirection('asc');
                    }
                  }}
                  className="rounded-md border border-white/[0.08] bg-[#16181f] px-2.5 py-1 text-[12px] text-white/90 focus:border-[#0a84ff] focus:outline-none"
                >
                  <option value="custom">ترتیب دلخواه (دستی)</option>
                  <option value="rating">امتیاز</option>
                  <option value="year">سال انتشار</option>
                  <option value="title">نام اثر</option>
                  <option value="director">کارگردان</option>
                  <option value="country">کشور</option>
                  <option value="createdAt">تاریخ افزودن</option>
                </select>

                <button
                  type="button"
                  onClick={() => setSortDirection((d) => (d === 'asc' ? 'desc' : 'asc'))}
                  title={sortDirection === 'asc' ? 'صعودی' : 'نزولی'}
                  className="inline-flex items-center gap-1 rounded-md border border-white/[0.08] bg-[#16181f] px-2 py-1 text-[11.5px] text-white/70 hover:text-white transition-colors whitespace-nowrap"
                >
                  <ArrowDownUp className="h-3 w-3" />
                  <span>{sortDirection === 'asc' ? 'صعودی' : 'نزولی'}</span>
                </button>

                {activeFilter === 'animation' && !selectedGenre && !selectedActorFilter ? (
                  <div className="flex items-center gap-0.5 rounded-lg bg-[#16181f] p-0.5 border border-white/[0.07]">
                    {(
                      [
                        { id: 'all', label: 'همه انیمیشن‌ها' },
                        { id: 'movie', label: 'انیمیشن سینمایی' },
                        { id: 'series', label: 'انیمیشن سریالی' },
                      ] as const
                    ).map((sub) => (
                      <button
                        key={sub.id}
                        type="button"
                        onClick={() => setAnimationSubFilter(sub.id)}
                        className={`rounded-md px-2 py-0.5 text-[11.5px] transition-colors whitespace-nowrap ${
                          animationSubFilter === sub.id
                            ? 'bg-[#0a84ff] text-white font-medium'
                            : 'text-white/55 hover:text-white'
                        }`}
                      >
                        {sub.label}
                      </button>
                    ))}
                  </div>
                ) : null}

                {selectedActorFilter ? (
                  <div className="inline-flex items-center gap-1.5 rounded-md border border-[#0a84ff]/40 bg-[#0a84ff]/15 px-2.5 py-0.5 text-[11.5px] text-white">
                    <span>بازیگر: {selectedActorFilter}</span>
                    <button
                      type="button"
                      onClick={() => setSelectedActorFilter(null)}
                      className="text-white/70 hover:text-white"
                      aria-label="حذف فیلتر بازیگر"
                    >
                      <X className="h-3 w-3" />
                    </button>
                  </div>
                ) : null}
              </div>

              <div className="flex items-center gap-1 rounded-lg bg-[#16181f] p-0.5 border border-white/[0.07]">
                <button
                  type="button"
                  onClick={() => setViewMode('grid')}
                  className={`inline-flex items-center gap-1.5 rounded-md px-2.5 py-1 text-[11.5px] font-medium transition-colors whitespace-nowrap ${
                    viewMode === 'grid'
                      ? 'bg-[#282c36] text-white shadow-sm'
                      : 'text-white/50 hover:text-white/85'
                  }`}
                >
                  <LayoutGrid className="h-3.5 w-3.5" />
                  <span>پوستر</span>
                </button>
                <button
                  type="button"
                  onClick={() => setViewMode('list')}
                  className={`inline-flex items-center gap-1.5 rounded-md px-2.5 py-1 text-[11.5px] font-medium transition-colors whitespace-nowrap ${
                    viewMode === 'list'
                      ? 'bg-[#282c36] text-white shadow-sm'
                      : 'text-white/50 hover:text-white/85'
                  }`}
                >
                  <List className="h-3.5 w-3.5" />
                  <span>فهرست</span>
                </button>
              </div>
            </div>

            <CatalogSearchResults
              query={searchQuery}
              items={catalogSearchItems}
              loading={catalogSearchLoading}
              onOpenCatalog={(q) => {
                setCatalogInitialQuery(q);
                setWorkspaceMode('f2m');
              }}
            />

            <MediaGrid
              items={filteredItems}
              selectedId={selectedItem?.id ?? null}
              viewMode={viewMode}
              sortField={sortField}
              onSelect={handleSelect}
              onMoveItem={handleMoveItem}
              onOpenHtmlImport={() => {
                setDroppedFilesQueue(null);
                setHtmlModalOpen(true);
              }}
              onOpenTmdb={() => setTmdbModalState({ open: true, target: null })}
              onQuickPlayTrailer={handleQuickPlayTrailer}
              onPlayItem={handlePlayItem}
              onEditItem={handleEditItemFromMenu}
              onOpenFolder={handleOpenFolder}
              onCopyItem={handleCopyItem}
              onSendToExtension={handleSendToExtension}
              onDeleteItem={handleDeleteItem}
            />
          </>
        )}
      </main>

      {/* Desktop Collapsible Preview Inspector (Library mode) */}
      {workspaceMode === 'library' && !previewCollapsed ? (
        <div className="hidden lg:block h-full">
          <PreviewInspector
            item={selectedItem}
            drives={drives}
            onUpdate={handleUpdateItem}
            onDelete={handleDeleteItem}
            onSyncTmdb={(item) => setTmdbModalState({ open: true, target: item })}
            onOpenTrailerModal={(item) => setTrailerModalItem(item)}
            onFilterByGenre={(genre) => setSelectedGenre(genre)}
            onSelectActor={(actorName) => {
              setSelectedActorFilter(actorName);
              setSelectedGenre(null);
            }}
            onOpenInOrganizer={(item) => {
              setSelectedId(item.id);
              setWorkspaceMode('incomplete');
            }}
            onCollapse={() => setPreviewCollapsed(true)}
          />
        </div>
      ) : null}

      {/* Mobile Preview Sheet (Library mode) */}
      {workspaceMode === 'library' && mobilePreviewOpen && selectedItem ? (
        <div
          className="fixed inset-0 z-40 flex lg:hidden justify-end bg-black/75 backdrop-blur-sm"
          onClick={() => setMobilePreviewOpen(false)}
        >
          <div className="h-full w-full max-w-md" onClick={(e) => e.stopPropagation()}>
            <PreviewInspector
              item={selectedItem}
              drives={drives}
              onUpdate={handleUpdateItem}
              onDelete={handleDeleteItem}
              onSyncTmdb={(item) => setTmdbModalState({ open: true, target: item })}
              onOpenTrailerModal={(item) => setTrailerModalItem(item)}
              onFilterByGenre={(genre) => {
                setSelectedGenre(genre);
                setMobilePreviewOpen(false);
              }}
              onSelectActor={(actorName) => {
                setSelectedActorFilter(actorName);
                setSelectedGenre(null);
                setMobilePreviewOpen(false);
              }}
              onOpenInOrganizer={(item) => {
                setSelectedId(item.id);
                setWorkspaceMode('incomplete');
                setMobilePreviewOpen(false);
              }}
              onCloseMobile={() => setMobilePreviewOpen(false)}
            />
          </div>
        </div>
      ) : null}

      {/* Library action toast */}
      {actionNotice ? (
        <div className="pointer-events-none fixed bottom-5 left-1/2 z-50 -translate-x-1/2 rounded-xl border border-white/[0.12] bg-[#1b1e26] px-4 py-2 text-[12.5px] text-white shadow-2xl">
          {actionNotice}
        </div>
      ) : null}

      {/* Global Window Drag-and-Drop Overlay */}
      {isWindowDragging ? (
        <div className="pointer-events-none fixed inset-0 z-50 flex items-center justify-center bg-black/75 backdrop-blur-md p-6">
          <div className="flex flex-col items-center justify-center rounded-2xl border-2 border-dashed border-[#0a84ff] bg-[#13161d]/95 px-12 py-10 text-center shadow-2xl">
            <UploadCloud className="h-11 w-11 text-[#0a84ff]" />
            <p className="mt-3 text-base font-semibold text-white">
              پوشه فیلم یا فایل HTML را رها کنید
            </p>
            <p className="mt-1 text-[13px] text-white/55">
              اطلاعات صفحه به صورت خودکار خوانده و آماده مرتب‌سازی می‌شود
            </p>
          </div>
        </div>
      ) : null}

      {/* Modals */}
      <HtmlImportModal
        isOpen={htmlModalOpen}
        initialFiles={droppedFilesQueue}
        tmdbConfigured={tmdbConfigured}
        existingCount={library.length}
        siteProfiles={siteProfiles}
        onClose={() => {
          setHtmlModalOpen(false);
          setDroppedFilesQueue(null);
        }}
        onOpenSettings={() => setSettingsOpen(true)}
        onImportItems={handleImportHtmlItems}
      />

      <NetworkToolsModal
        isOpen={networkToolsOpen}
        onClose={() => setNetworkToolsOpen(false)}
        onAddItem={(item) => registerItem(item)}
      />

      <SettingsModal
        isOpen={settingsOpen}
        profiles={siteProfiles}
        onSaveProfiles={setSiteProfiles}
        tmdbConfigured={tmdbConfigured}
        onTmdbStatusChange={(configured) => setTmdbConfigured(configured)}
        onClose={() => setSettingsOpen(false)}
      />

      <TmdbModal
        isOpen={tmdbModalState.open}
        targetItem={tmdbModalState.target}
        tmdbConfigured={tmdbConfigured}
        existingCount={library.length}
        onClose={() => setTmdbModalState({ open: false, target: null })}
        onApplyItem={(applied, isNew) => {
          if (isNew) {
            registerItem(applied);
          } else {
            setLibrary((prev) =>
              prev.map((i) => (i.id === applied.id ? applied : i))
            );
            setSelectedId(applied.id);
          }
        }}
      />

      <TrailerModal
        item={trailerModalItem}
        onClose={() => setTrailerModalItem(null)}
      />

      {theaterItem ? (
        <MovieTheater
          key={theaterItem.id}
          item={theaterItem}
          initialMode={theaterMode}
          onBack={() => setTheaterOpenId(null)}
        />
      ) : null}
    </div>
  );
}
