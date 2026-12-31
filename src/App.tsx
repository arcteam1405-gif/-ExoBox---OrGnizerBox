import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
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
import { OrganizerWorkspace, type OrganizerSection } from './components/OrganizerWorkspace';
import { InboxWorkspace } from './components/InboxWorkspace';
import { MediaGrid } from './components/MediaGrid';
import { MetadataVerification } from './components/MetadataVerification';
import { CopyMediaModal } from './components/CopyMediaModal';
import { cleanupDuplicateVersions } from './lib/desktop/api';
import { MovieTheater } from './components/MovieTheater';
import { NetworkToolsModal } from './components/NetworkToolsModal';
import { SettingsModal } from './components/SettingsModal';
import { Dashboard } from './components/Dashboard';
import { LibraryToolbar, EMPTY_LIBRARY_FILTERS, type LibraryFilters, type PosterSize } from './components/LibraryToolbar';
import { LibraryHealthWorkspace } from './components/LibraryHealthWorkspace';
import { RecoveryCenterWorkspace } from './components/RecoveryCenterWorkspace';
import { MovieDetailsDrawer } from './components/MovieDetailsDrawer';
import { TransferHistory } from './components/TransferHistory';
import { TrashWorkspace } from './components/TrashWorkspace';
import { AppSidebar } from './components/layout/AppSidebar';
import { AppHeader } from './components/layout/AppHeader';
import { GlobalSearch } from './components/layout/GlobalSearch';
import { LIBRARY_SECTION_LABELS, WORKSPACE_LABELS, type LibrarySection, type NavTarget } from './components/layout/navigation';
import { TmdbModal } from './components/TmdbModal';
import { TrailerModal } from './components/TrailerModal';
import { WorkspaceErrorBoundary } from './components/WorkspaceErrorBoundary';
import { TransferQueuePanel } from './components/TransferQueuePanel';
import { STARTER_LIBRARY } from './data/starterLibrary';
import { useCompletion } from './components/MetadataCompletion';
import { registerBatch, registerLibraryItem } from './components/organizer/model';
import { versionsOfWork } from './utils/libraryVersions';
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
import { backdropInfo, posterInfo, trailerInfo } from './utils/mediaState';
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
import { groupSeriesRows } from './utils/seriesGrouping';
import { getTmdbStatus, listF2mItems, loadActiveLibrary, loadLibraryArchive } from './lib/desktop/api';
import { resolveItemSourcePath } from './lib/desktop/media';
import {
  loadDesktopSnapshot,
  persistActors,
  persistDrives,
  persistLibrary,
  persistSiteProfiles,
} from './lib/desktop/persistence';
import { isDesktop, listenDesktopEvent, toDisplayError } from './lib/desktop/tauri';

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
  const [library, publishLibrary] = useState<MediaItem[]>(() =>
    isDesktop() ? [] : loadLibrary()
  );
  // Serialize mutations against the most recent snapshot, including updates
  // received in the same React batch or while IPC requests are pending.
  const libraryRef = useRef(library);
  const setLibrary = useCallback((update: React.SetStateAction<MediaItem[]>) => {
    const next = typeof update === 'function' ? update(libraryRef.current) : update;
    libraryRef.current = next;
    publishLibrary(next);
  }, []);
  const [selectedId, setSelectedId] = useState<string | null>(() => {
    if (isDesktop()) return null;
    const initial = loadLibrary();
    return initial[0]?.id ?? null;
  });

  const [workspaceMode, setWorkspaceMode] = useState<WorkspaceMode>('dashboard');
  const [organizerSection, setOrganizerSection] = useState<OrganizerSection>('dashboard');
  const [activeFilter, setActiveFilter] = useState<SidebarFilter>('all');
  const [favoriteOnly, setFavoriteOnly] = useState(false);
  const [favoriteIds, setFavoriteIds] = useState<Set<string>>(() => {
    try {
      const raw = localStorage.getItem('exobox_favorites_v1');
      const parsed = raw ? JSON.parse(raw) : [];
      return new Set<string>(Array.isArray(parsed) ? parsed.filter((value) => typeof value === 'string') : []);
    } catch {
      return new Set<string>();
    }
  });
  const [libraryFilters, setLibraryFilters] = useState<LibraryFilters>(EMPTY_LIBRARY_FILTERS);
  const [posterSize, setPosterSize] = useState<PosterSize>('md');
  const [detailsOpen, setDetailsOpen] = useState(false);
  const [globalSearchOpen, setGlobalSearchOpen] = useState(false);
  const [transferJobs, setTransferJobs] = useState<TransferJobView[]>([]);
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

  // Collapsible desktop sidebar
  const [sidebarCollapsed, setSidebarCollapsed] = useState(false);

  const [tmdbConfigured, setTmdbConfigured] = useState<boolean | null>(null);
  const [mobileSidebarOpen, setMobileSidebarOpen] = useState(false);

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
  const {panel: completionPanel, schedule: queueMetadata, persisted: librarySaved} = useCompletion(libraryRef,setLibrary,tmdbConfigured);
  const desktopHydratedRef = useRef(!isDesktop());
  const desktopSyncTimerRef = useRef<number | null>(null);
  const pendingTransfers = useRef(new Set<string>());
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
    try {
      localStorage.setItem('exobox_favorites_v1', JSON.stringify(Array.from(favoriteIds)));
    } catch {
      // Ignore storage quota errors
    }
  }, [favoriteIds]);

  useEffect(() => {
    if (!isDesktop()) return;
    let cancelled = false;
    const loadJobs = () => {
      void listTransferJobs()
        .then((rows) => {
          if (!cancelled) setTransferJobs(rows);
        })
        .catch(() => undefined);
    };
    const subscription = listenDesktopEvent<{ job: TransferJobView }>('transfer-queue', ({job}) => {
      if (cancelled || !job) return;
      setTransferJobs(prev => {
        const index = prev.findIndex(row => row.id === job.id);
        if (index < 0) return [job, ...prev];
        const next = [...prev];
        next[index] = job;
        return next;
      });
    });
    void subscription.then(loadJobs, loadJobs);
    return () => {
      cancelled = true;
      void subscription.then(stop => stop()).catch(() => undefined);
    };
  }, []);

  const transferActive = transferJobs.some(job => ['queued','running','finalizing'].includes(job.state));
  useEffect(() => {
    if (!isDesktop() || !transferActive) return;
    let disposed = false;
    const timer = window.setInterval(() => {
      void listTransferJobs().then(rows => { if (!disposed) setTransferJobs(rows); }).catch(() => undefined);
    }, 5000);
    return () => { disposed = true; window.clearInterval(timer); };
  }, [transferActive]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k') {
        event.preventDefault();
        setGlobalSearchOpen(true);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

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
      void persistLibrary(library).then(ok => {
        if (!ok || libraryRef.current !== library) return;
        librarySaved(library);
        for (const id of pendingTransfers.current) {
          pendingTransfers.current.delete(id);
          const saved = library.find(item => item.id === id);
          if (saved && !saved.needsReview) {
            void autoOrganizeRegisteredItem(saved, computeRoutingPlan(saved, drives));
          }
        }
      });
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
    const cards = groupSeriesRows(library).map((group) => group.card);
    const incompleteCount = cards.filter((i) => isItemIncomplete(i)).length;
    return {
      all: cards.length,
      movie: cards.filter((i) => i.mediaType === 'movie').length,
      series: cards.filter((i) => i.mediaType === 'series').length,
      animation: cards.filter((i) => i.mediaType === 'animation').length,
      animationMovie: cards.filter(
        (i) =>
          i.mediaType === 'animation' &&
          i.animationFormat !== 'series' &&
          !(i.seasons && i.seasons.length > 0)
      ).length,
      animationSeries: cards.filter(
        (i) =>
          i.mediaType === 'animation' &&
          (i.animationFormat === 'series' || (i.seasons && i.seasons.length > 0))
      ).length,
      kids: cards.filter((i) => Boolean(i.isKids)).length,
      incomplete: incompleteCount,
      complete: cards.length - incompleteCount,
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

    const activeGenre = libraryFilters.genre || selectedGenre;
    const yearFrom = libraryFilters.yearFrom ? Number(libraryFilters.yearFrom) : null;
    const yearTo = libraryFilters.yearTo ? Number(libraryFilters.yearTo) : null;
    const minRating = libraryFilters.minRating ? Number(libraryFilters.minRating) : null;

    const filtered = library.filter((item) => {
      if (favoriteOnly && !favoriteIds.has(item.id)) return false;
      if (actorFilterKey) {
        const hasActor = item.cast.some(
          (c) => normalizeActorKey(c.name) === actorFilterKey
        );
        if (!hasActor) return false;
      }

      if (activeGenre && !item.genres.includes(activeGenre)) {
        return false;
      }
      if (libraryFilters.country && !(item.countries || []).includes(libraryFilters.country)) {
        return false;
      }
      if (yearFrom !== null && (!item.year || item.year < yearFrom)) return false;
      if (yearTo !== null && (!item.year || item.year > yearTo)) return false;
      if (minRating !== null && item.rating < minRating) return false;
      if (libraryFilters.driveId && item.driveId !== libraryFilters.driveId) return false;
      if (libraryFilters.archiveStatus === 'complete' && isItemIncomplete(item)) return false;
      if (libraryFilters.archiveStatus === 'incomplete' && !isItemIncomplete(item)) return false;
      if (libraryFilters.assetGap === 'no_poster' && posterInfo(item).usable) return false;
      if (libraryFilters.assetGap === 'no_banner' && backdropInfo(item).usable) return false;

      if (!activeGenre && !actorFilterKey) {
        if (activeFilter === 'movie' && item.mediaType !== 'movie') return false;
        if (activeFilter === 'series' && item.mediaType !== 'series') return false;
        const isAnimSeriesItem =
          item.animationFormat === 'series' ||
          (item.seasons && item.seasons.length > 0);
        if (activeFilter === 'animation') {
          if (item.mediaType !== 'animation') return false;
          if (animationSubFilter === 'movie' && isAnimSeriesItem) return false;
          if (animationSubFilter === 'series' && !isAnimSeriesItem) return false;
        }
        if (activeFilter === 'animation_movie') {
          if (item.mediaType !== 'animation' || isAnimSeriesItem) return false;
        }
        if (activeFilter === 'animation_series') {
          if (item.mediaType !== 'animation' || !isAnimSeriesItem) return false;
        }
        if (activeFilter === 'kids') {
          if (!item.isKids) return false;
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
    favoriteOnly,
    favoriteIds,
    libraryFilters,
  ]);

  const gridGroups = useMemo(() => groupSeriesRows(filteredItems), [filteredItems]);
  const gridItems = useMemo(() => gridGroups.map((group) => group.card), [gridGroups]);
  const episodeMembers = useMemo(() => {
    const map = new Map<string, MediaItem[]>();
    for (const group of gridGroups) {
      for (const episode of group.episodes) map.set(episode.id, group.episodes);
    }
    return map;
  }, [gridGroups]);

  const [copyItem, setCopyItem] = useState<MediaItem | null>(null);
  const [dedupeBusy, setDedupeBusy] = useState(false);
  const selectedItem = useMemo(
    () => library.find((item) => item.id === selectedId) ?? null,
    [library, selectedId]
  );

  const selectedVersions = useMemo(
    () => (selectedItem ? versionsOfWork(library, selectedItem) : []),
    [library, selectedItem]
  );

  const theaterItem = useMemo(
    () => library.find((item) => item.id === theaterOpenId) ?? null,
    [library, theaterOpenId]
  );

  const handleSelect = (id: string) => {
    setSelectedId(id);
    setTheaterMode('movie');
    setTheaterOpenId(null);
    setDetailsOpen(true);
  };

  const handleToggleFavorite = (id: string) => {
    setFavoriteIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const handleNavigate = (target: NavTarget) => {
    setMobileSidebarOpen(false);
    setGlobalSearchOpen(false);
    if (target.type === 'extensions') {
      setNetworkToolsOpen(true);
      return;
    }
    setDetailsOpen(false);
    if (target.type === 'library') {
      setWorkspaceMode('library');
      setSelectedActorFilter(null);
      setSelectedGenre(null);
      setLibraryFilters((prev) => ({ ...prev, genre: '' }));
      if (target.section === 'favorites') {
        setFavoriteOnly(true);
        setActiveFilter('all');
      } else {
        setFavoriteOnly(false);
        setActiveFilter(target.section === 'all' ? 'all' : target.section);
        setAnimationSubFilter('all');
      }
      return;
    }
    if (target.mode !== 'library') {
      setFavoriteOnly(false);
      setActiveFilter('all');
    }
    if (target.mode === 'organizer') {
      const allowedOrganizerSections: OrganizerSection[] = [
        'dashboard',
        'scan',
        'review',
        'preview',
        'report',
      ];
      setOrganizerSection(
        allowedOrganizerSections.includes(target.section as OrganizerSection)
          ? (target.section as OrganizerSection)
          : 'dashboard'
      );
    }
    setWorkspaceMode(target.mode);
  };

  const refreshTransferJobs = () => {
    if (!isDesktop()) return;
    void listTransferJobs()
      .then((rows) => setTransferJobs(rows))
      .catch(() => undefined);
  };

  /** پخش سریع تریلر از کارت پوستر، مستقیماً در نمای تمام‌صفحه و روی تب تریلر. */
  const handleQuickPlayTrailer = (item: MediaItem) => {
    setSelectedId(item.id);
    setTheaterMode('trailer');
    setTheaterOpenId(item.id);
    setDetailsOpen(false);
  };

  /** کلیک روی کارت: تریلر در دسترس را پخش می‌کند، وگرنه فیلم اصلی. */
  const handleOpenCard = (item: MediaItem) => {
    const hasTrailer =
      trailerInfo(item).usable ||
      Boolean(item.trailerUrl && item.trailerUrl.trim());
    if (hasTrailer) {
      handleQuickPlayTrailer(item);
    } else {
      handlePlayItem(item);
    }
  };

  /** پخش کامل فیلم/سریال از منوی راست‌کلیک کارت. */
  const handlePlayItem = (item: MediaItem) => {
    setSelectedId(item.id);
    setTheaterMode('movie');
    setTheaterOpenId(item.id);
    setDetailsOpen(false);
  };

  /** ویرایش متادیتا در میز مرتب‌سازی. */
  const handleEditItemFromMenu = (item: MediaItem) => {
    setSelectedId(item.id);
    setWorkspaceMode('incomplete');
    setDetailsOpen(false);
  };

  /** باز کردن پوشه واقعی اثر در Explorer؛ اول پوشه مقصد، بعد مسیر مبدأ. */
  const handleOpenFolder = (item: MediaItem) => {
    const path = item.targetFolderPath?.trim() || resolveItemSourcePath(item);
    if (!path) {
      setActionNotice('مسیری برای باز کردن ثبت نشده است.');
      return;
    }
    void revealPath(path).catch((error: unknown) => {
      const message = toDisplayError(error, 'باز کردن پوشه ناموفق بود.');
      console.error('[library] باز کردن پوشه ناموفق بود:', error);
      setActionNotice(message);
      window.setTimeout(() => setActionNotice(null), 6000);
    });
  };

  /** کپی عنوان و مسیر اثر در کلیپ‌بورد. */
  const handleCleanupDuplicates = async () => {
    if (!isDesktop() || dedupeBusy) return;
    setDedupeBusy(true);
    try {
      const preview = await cleanupDuplicateVersions(true);
      const redundant = preview.groups.filter((row) => !row.keep);
      if (redundant.length === 0) {
        setActionNotice('نسخهٔ تکراری با حجم و محتوای یکسان پیدا نشد.');
        window.setTimeout(() => setActionNotice(null), 3000);
        return;
      }
      const confirmed = window.confirm(
        `${redundant.length.toLocaleString('fa-IR')} فایل تکراری پیدا شد (هم‌حجم و هم‌محتوا). فایل‌های اضافی به سطل بازیافت منتقل و رکوردشان حذف می‌شود. ادامه؟`
      );
      if (!confirmed) return;
      const result = await cleanupDuplicateVersions(false);
      const removedIds = new Set(redundant.map((row) => row.id));
      setLibrary((prev) => prev.filter((item) => !removedIds.has(item.id)));
      setActionNotice(
        `${result.trashed.length.toLocaleString('fa-IR')} نسخهٔ تکراری به سطل بازیافت منتقل شد` +
          (result.failed.length ? `؛ ${result.failed.length.toLocaleString('fa-IR')} مورد ناموفق` : '')
      );
      window.setTimeout(() => setActionNotice(null), 4000);
    } catch (error) {
      setActionNotice(toDisplayError(error, 'پاک‌سازی تکراری‌ها ناموفق بود.'));
      window.setTimeout(() => setActionNotice(null), 4000);
    } finally {
      setDedupeBusy(false);
    }
  };

  const handleCopyItem = (item: MediaItem) => {
    if (!isDesktop()) {
      setActionNotice('کپی فایل فقط در نسخه دسکتاپ در دسترس است.');
      return;
    }
    setCopyItem(item);
    setDetailsOpen(false);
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
    const { item: saved, list } = registerLibraryItem(libraryRef.current, routed, replaceExisting);
    const isNew = list.length > libraryRef.current.length;
    queueMetadata([saved]);
    setLibrary(list);
    setSelectedId(saved.id);
    if (isNew && !saved.needsReview) pendingTransfers.current.add(saved.id);
    return saved;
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
    setDetailsOpen(false);
  };

  const handleMoveItem = (id: string, direction: 'up' | 'down') => {
    const visibleIds = gridItems.map((i) => i.id);
    const idx = visibleIds.indexOf(id);
    if (idx === -1) return;
    const swapIdx = direction === 'up' ? idx - 1 : idx + 1;
    if (swapIdx < 0 || swapIdx >= visibleIds.length) return;

    const targetId = visibleIds[swapIdx];
    const membersOf = (cardId: string) =>
      new Set(gridGroups.find((group) => group.card.id === cardId)?.episodes.map((e) => e.id) ?? [cardId]);
    const idsA = membersOf(id);
    const idsB = membersOf(targetId);
    setLibrary((prev) => {
      const firstOf = (ids: Set<string>) => prev.find((i) => ids.has(i.id));
      const itemA = firstOf(idsA);
      const itemB = firstOf(idsB);
      if (!itemA || !itemB) return prev;
      const orderA = itemA.customOrder;
      const orderB = itemB.customOrder;
      return prev.map((i) => {
        if (idsA.has(i.id)) return { ...i, customOrder: orderB };
        if (idsB.has(i.id)) return { ...i, customOrder: orderA };
        return i;
      });
    });
  };

  const handleImportHtmlItems = (newItems: MediaItem[]) => {
    if (newItems.length === 0) return;
    const registered = registerBatch(libraryRef.current, newItems.map((item) => {
        const plan = computeRoutingPlan(item, drives);
        return {
          ...item,
          driveId: item.driveId || plan.drive?.id || null,
          targetFolderPath: item.targetFolderPath || plan.fullDisplayPath,
        };
      }));
    queueMetadata(registered.items);
    setLibrary(registered.list);
    setSelectedId(registered.items[0].id);
    setActiveFilter('all');
    setSelectedGenre(null);
    if (newItems.some((item) => isItemIncomplete(item))) {
      setWorkspaceMode('incomplete');
    } else {
      setWorkspaceMode('library');
    }
  };

  const handleExportLibrary = async () => {
    // Export must not silently lose inactive (all-missing) records.
    let items = library;
    if (isDesktop()) {
      try {
        items = await loadLibraryArchive();
      } catch {
        items = library;
      }
    }
    const blob = new Blob([JSON.stringify(items, null, 2)], {
      type: 'application/json;charset=utf-8',
    });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `cinemamac-archive-${new Date().toISOString().slice(0, 10)}.json`;
    a.click();
    URL.revokeObjectURL(url);
  };

  // After a health scan or manual recovery the active library may change:
  // all-missing records are hidden and recovered records return with their ID.
  const refreshActiveLibrary = () => {
    if (!isDesktop()) return;
    void loadActiveLibrary()
      .then((items) => {
        setLibrary(items);
        setSelectedId((prev) =>
          prev && items.some((item) => item.id === prev) ? prev : items[0]?.id ?? null
        );
      })
      .catch(() => undefined);
  };

  const sectionHeading =
    workspaceMode === 'f2m'
      ? 'کاتالوگ فیلم‌۲مدیا و زردفیلم'
      : workspaceMode === 'actors'
      ? 'مدیریت و ترتیب بازیگران'
      : workspaceMode === 'drives'
      ? 'مدیریت هاردها و انتقال خودکار'
      : workspaceMode === 'health'
      ? 'سلامت کتابخانه'
      : workspaceMode === 'recovery'
      ? 'بازیابی کتابخانه'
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
      : activeFilter === 'animation_movie'
      ? 'انیمیشن‌های سینمایی'
      : activeFilter === 'animation_series'
      ? 'انیمیشن‌های سریالی'
      : activeFilter === 'kids'
      ? 'کودکان'
      : activeFilter === 'complete'
      ? 'کامل‌شده‌ها'
      : 'نیازمند تکمیل';

  const activeNavKey =
    workspaceMode === 'organizer'
      ? `organizer:${organizerSection}`
      : workspaceMode === 'library'
      ? favoriteOnly
        ? 'library:favorites'
        : activeFilter === 'movie'
        ? 'library:movie'
        : activeFilter === 'series'
        ? 'library:series'
        : activeFilter === 'animation'
        ? 'library:animation'
        : activeFilter === 'animation_movie'
        ? 'library:animation_movie'
        : activeFilter === 'animation_series'
        ? 'library:animation_series'
        : activeFilter === 'kids'
        ? 'library:kids'
        : 'library:all'
      : workspaceMode;

  const activeLibrarySection: LibrarySection = favoriteOnly
    ? 'favorites'
    : activeFilter === 'movie' ||
        activeFilter === 'series' ||
        activeFilter === 'animation' ||
        activeFilter === 'animation_movie' ||
        activeFilter === 'animation_series' ||
        activeFilter === 'kids'
    ? activeFilter
    : 'all';

  const breadcrumb: Array<{ label: string; onClick?: () => void }> =
    workspaceMode === 'library'
      ? [
          { label: 'کتابخانه', onClick: () => handleNavigate({ type: 'library', section: 'all' }) },
          { label: LIBRARY_SECTION_LABELS[activeLibrarySection] },
          ...(selectedActorFilter ? [{ label: `بازیگر: ${selectedActorFilter}` }] : []),
          ...(selectedGenre || libraryFilters.genre ? [{ label: `ژانر: ${selectedGenre || libraryFilters.genre}` }] : []),
        ]
      : workspaceMode === 'organizer'
      ? [
          { label: WORKSPACE_LABELS.organizer },
          {
            label:
              organizerSection === 'dashboard'
                ? 'داشبورد'
                : organizerSection === 'scan'
                ? 'اسکن منابع'
                : organizerSection === 'review'
                ? 'شناسایی و تطبیق'
                : organizerSection === 'versions'
                ? 'مدیریت نسخه‌ها'
                : organizerSection === 'preview'
                ? 'پیش‌نمایش سازمان‌دهی'
                : 'اجرا و گزارش',
          },
        ]
      : [{ label: WORKSPACE_LABELS[workspaceMode] }];

  const activeTransfers = transferJobs.filter((job) =>
    ['running', 'queued', 'paused', 'finalizing'].includes(job.state)
  ).length;

  const hasActiveLibraryFilters =
    Boolean(libraryFilters.country || libraryFilters.genre || libraryFilters.yearFrom || libraryFilters.yearTo || libraryFilters.minRating || libraryFilters.driveId) ||
    libraryFilters.archiveStatus !== 'all' ||
    libraryFilters.assetGap !== 'all' ||
    Boolean(selectedGenre || selectedActorFilter);

  return (
    <div
      className="relative flex h-screen w-screen overflow-hidden"
      style={{ background: 'var(--bg)', color: 'var(--text)' }}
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
      {/* Single RTL primary sidebar */}
      <div className="hidden h-full md:block">
        <AppSidebar
          collapsed={sidebarCollapsed}
          activeKey={activeNavKey}
          counts={{
            all: counts.all,
            movie: counts.movie,
            series: counts.series,
            animation: counts.animation,
            animationMovie: counts.animationMovie,
            animationSeries: counts.animationSeries,
            kids: counts.kids,
            favorites: favoriteIds.size,
            incomplete: counts.incomplete,
          }}
          actorsCount={actors.length}
          drivesCount={drives.length}
          activeJobs={activeTransfers}
          tmdbConfigured={tmdbConfigured}
          onNavigate={handleNavigate}
          onToggleCollapse={() => setSidebarCollapsed((value) => !value)}
          onOpenSettings={() => setSettingsOpen(true)}
        />
      </div>

      {/* Mobile sidebar drawer */}
      {mobileSidebarOpen ? (
        <div
          className="fixed inset-0 z-40 flex bg-black/70 backdrop-blur-sm md:hidden"
          onClick={() => setMobileSidebarOpen(false)}
        >
          <div className="h-full" onClick={(event) => event.stopPropagation()}>
            <AppSidebar
              collapsed={false}
              activeKey={activeNavKey}
              counts={{
                all: counts.all,
                movie: counts.movie,
                series: counts.series,
                animation: counts.animation,
                animationMovie: counts.animationMovie,
                animationSeries: counts.animationSeries,
                kids: counts.kids,
                favorites: favoriteIds.size,
                incomplete: counts.incomplete,
              }}
              actorsCount={actors.length}
              drivesCount={drives.length}
              activeJobs={activeTransfers}
              tmdbConfigured={tmdbConfigured}
              onNavigate={(target) => {
                handleNavigate(target);
                setMobileSidebarOpen(false);
              }}
              onToggleCollapse={() => setMobileSidebarOpen(false)}
              onOpenSettings={() => {
                setMobileSidebarOpen(false);
                setSettingsOpen(true);
              }}
            />
          </div>
        </div>
      ) : null}

      {/* Center Workspace */}
      {/* Center workspace */}
      <main className="flex min-w-0 flex-1 flex-col" style={{ background: 'var(--bg)' }}>
        <AppHeader
          breadcrumb={breadcrumb}
          jobs={transferJobs}
          incompleteCount={counts.incomplete}
          notice={inboxNotice}
          onOpenSidebar={() => setMobileSidebarOpen(true)}
          onOpenSearch={() => setGlobalSearchOpen(true)}
          onOpenSettings={() => setSettingsOpen(true)}
          onAddTitle={() => handleNavigate({ type: 'workspace', mode: 'add' })}
          onImportHtml={() => {
            setDroppedFilesQueue(null);
            setHtmlModalOpen(true);
          }}
          onOpenExtensions={() => setNetworkToolsOpen(true)}
          onOpenQueue={() => handleNavigate({ type: 'workspace', mode: 'queue' })}
          onOpenIncomplete={() => handleNavigate({ type: 'workspace', mode: 'incomplete' })}
        />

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

        {workspaceMode === 'dashboard' ? (
          <Dashboard
            library={library}
            drives={drives}
            actors={actors}
            jobs={transferJobs}
            notice={inboxNotice}
            onNavigate={handleNavigate}
            onSelectMedia={(item) => handleSelect(item.id)}
            onOpenHtmlImport={() => {
              setDroppedFilesQueue(null);
              setHtmlModalOpen(true);
            }}
            onRefreshJobs={refreshTransferJobs}
          />
        ) : workspaceMode === 'queue' ? (
          <div className="exo-scroll min-h-0 flex-1 overflow-y-auto" style={{ background: 'var(--bg)' }}>
            <div className="mx-auto max-w-[1300px] px-5 py-5 lg:px-7">
              <div className="mb-4">
                <h1 className="text-[19px] font-semibold">صف انتقال</h1>
                <p className="mt-1 text-[12px]" style={{ color: 'var(--text-secondary)' }}>
                  وضعیت لحظه‌ای کارهای واقعی موتور انتقال
                </p>
              </div>
              <div className="overflow-hidden rounded-lg border" style={{ background: 'var(--surface)', borderColor: 'var(--border)' }}>
                <TransferQueuePanel refreshSignal={transferJobs.length} onJobCompleted={refreshTransferJobs} />
              </div>
            </div>
          </div>
        ) : workspaceMode === 'history' ? (
          <TransferHistory />
        ) : workspaceMode === 'trash' ? (
          <WorkspaceErrorBoundary title="سطل بازیافت">
            <TrashWorkspace />
          </WorkspaceErrorBoundary>
        ) : workspaceMode === 'f2m' ? (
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
              onRegisterItem={(item) => {
                const registered=registerLibraryItem(libraryRef.current,item);
                queueMetadata([registered.item]);
                setLibrary(registered.list);
              }}
            />
          </WorkspaceErrorBoundary>
        ) : workspaceMode === 'recovery' ? (
          <WorkspaceErrorBoundary title="بازیابی کتابخانه">
            <RecoveryCenterWorkspace onLibraryChanged={refreshActiveLibrary} />
          </WorkspaceErrorBoundary>
        ) : workspaceMode === 'health' ? (
          <WorkspaceErrorBoundary title="سلامت کتابخانه">
            <LibraryHealthWorkspace drives={drives} onLibraryChanged={refreshActiveLibrary} />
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
        ) : workspaceMode === 'organizer' ? (
          <WorkspaceErrorBoundary title="سازمان‌دهنده هوشمند">
            <OrganizerWorkspace
              section={organizerSection}
              library={library}
              drives={drives}
              onSectionChange={setOrganizerSection}
              onAddLibraryItems={(items) => {
                if (items.length === 0) return;
                const registered = registerBatch(libraryRef.current, items);
                queueMetadata(registered.items);
                setLibrary(registered.list);
              }}
              onOpenQueue={() => setWorkspaceMode('queue')}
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
            {completionPanel(library,filteredItems,selectedId)}
            <LibraryToolbar
              section={activeLibrarySection}
              searchQuery={searchQuery}
              sortField={sortField}
              sortDirection={sortDirection}
              viewMode={viewMode}
              posterSize={posterSize}
              filters={libraryFilters}
              genres={genres}
              countries={availableCountries}
              drives={drives}
              resultCount={gridItems.length}
              totalCount={library.length}
              hasActiveFilters={hasActiveLibraryFilters}
              onSectionChange={(section) => handleNavigate({ type: 'library', section })}
              onSearchChange={setSearchQuery}
              onSortFieldChange={(next) => {
                setSortField(next);
                setSortDirection(next === 'rating' || next === 'year' || next === 'createdAt' ? 'desc' : 'asc');
              }}
              onToggleSortDirection={() => setSortDirection((value) => (value === 'asc' ? 'desc' : 'asc'))}
              onViewModeChange={setViewMode}
              onPosterSizeChange={setPosterSize}
              onFiltersChange={setLibraryFilters}
              onCleanupDuplicates={() => void handleCleanupDuplicates()}
              dedupeBusy={dedupeBusy}
              onClearFilters={() => {
                setLibraryFilters(EMPTY_LIBRARY_FILTERS);
                setSelectedGenre(null);
                setSelectedActorFilter(null);
              }}
            />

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
              items={gridItems}
              selectedId={selectedItem?.id ?? null}
              viewMode={viewMode}
              sortField={sortField}
              posterSize={posterSize}
              favoriteIds={favoriteIds}
              onToggleFavorite={handleToggleFavorite}
              onSelect={handleSelect}
              onOpenItem={handleOpenCard}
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

      {/* Movie details inspector opens only on selection; the library stays full width. */}
      {workspaceMode === 'library' && detailsOpen && selectedItem ? (
        <MovieDetailsDrawer
          item={selectedItem}
          drives={drives}
          onUpdate={handleUpdateItem}
          onDelete={handleDeleteItem}
          onSyncTmdb={(item) => setTmdbModalState({ open: true, target: item })}
          onOpenTrailerModal={(item) => setTrailerModalItem(item)}
          onFilterByGenre={(genre) => {
            setLibraryFilters((prev) => ({ ...prev, genre }));
            setSelectedGenre(null);
          }}
          onSelectActor={(actorName) => {
            setSelectedActorFilter(actorName);
            setSelectedGenre(null);
          }}
          onOpenInOrganizer={(item) => {
            setSelectedId(item.id);
            setWorkspaceMode('incomplete');
          }}
          versions={selectedVersions}
          onSelectVersion={(version) => setSelectedId(version.id)}
          episodes={episodeMembers.get(selectedItem.id)}
          onSelectEpisode={(episode) => setSelectedId(episode.id)}
          onClose={() => setDetailsOpen(false)}
        />
      ) : null}

      <GlobalSearch
        open={globalSearchOpen}
        library={library}
        actors={actors}
        drives={drives}
        jobs={transferJobs}
        onClose={() => setGlobalSearchOpen(false)}
        onSelectMedia={(item) => {
          setSelectedId(item.id);
          setWorkspaceMode('library');
          setDetailsOpen(true);
        }}
        onFilterActor={(name) => {
          setSelectedActorFilter(name);
          setSelectedGenre(null);
          setActiveFilter('all');
          setFavoriteOnly(false);
          setWorkspaceMode('library');
        }}
        onFilterGenre={(name) => {
          setLibraryFilters((prev) => ({ ...prev, genre: name }));
          setSelectedGenre(null);
          setWorkspaceMode('library');
        }}
        onNavigate={(target) => {
          if (target === 'incomplete') handleNavigate({ type: 'workspace', mode: 'incomplete' });
          else if (target === 'drives') handleNavigate({ type: 'workspace', mode: 'drives' });
          else if (target === 'queue') handleNavigate({ type: 'workspace', mode: 'queue' });
          else handleNavigate({ type: 'workspace', mode: 'inbox' });
        }}
      />

      {/* Library action toast */}
      {actionNotice ? (
        <div className="pointer-events-none fixed bottom-5 left-1/2 z-50 -translate-x-1/2 rounded-xl border border-white/[0.12] bg-[#202938] px-4 py-2 text-[12.5px] text-white shadow-2xl">
          {actionNotice}
        </div>
      ) : null}

      {/* Global Window Drag-and-Drop Overlay */}
      {isWindowDragging ? (
        <div className="pointer-events-none fixed inset-0 z-50 flex items-center justify-center bg-black/75 backdrop-blur-md p-6">
          <div className="flex flex-col items-center justify-center rounded-2xl border-2 border-dashed border-[#2997d5] bg-[#202938]/95 px-12 py-10 text-center shadow-2xl">
            <UploadCloud className="h-11 w-11 text-[#2997d5]" />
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

      {copyItem ? (
        <CopyMediaModal
          item={copyItem}
          onClose={() => setCopyItem(null)}
          onDone={(copied, skipped) => {
            setActionNotice(
              skipped > 0
                ? `${copied.toLocaleString('fa-IR')} فایل کپی شد؛ ${skipped.toLocaleString('fa-IR')} فایل ناموفق بود.`
                : `${copied.toLocaleString('fa-IR')} فایل با موفقیت کپی شد.`
            );
            window.setTimeout(() => setActionNotice(null), 3200);
          }}
        />
      ) : null}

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
