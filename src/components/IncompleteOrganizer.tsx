import { useEffect, useMemo, useRef, useState } from 'react';
import {
  AlertCircle,
  ArrowDown,
  ArrowLeft,
  ArrowRight,
  ArrowUp,
  Check,
  CheckCircle2,
  ChevronDown,
  ChevronUp,
  Copy,
  FileCode2,
  FileVideo,
  Film,
  FolderInput,
  HardDrive,
  ImagePlus,
  Loader2,
  PanelLeftClose,
  PanelLeftOpen,
  Play,
  Plus,
  RefreshCw,
  Search,
  Settings,
  Shapes,
  Sparkles,
  Tv,
  UploadCloud,
  UserPlus,
  Wand2,
  X,
} from 'lucide-react';
import type {
  ActorProfile,
  AnimationFormat,
  CastMember,
  MediaItem,
  MediaType,
  StorageDrive,
  TmdbDetailsResult,
  TmdbSearchResult,
  WorkspaceMode,
} from '../types/media';
import type { SiteProfile } from '../types/siteProfile';
import { getCompletionPercent, getMissingFields, isItemIncomplete } from '../utils/completeness';
import { enqueueTransferJob, fetchTmdbDetails, searchTmdb, startTransferQueue } from '../lib/desktop/api';
import { nativeScanToScannedResult, pickAndScanMedia } from '../lib/desktop/media';
import type { MediaEnrichment } from '../lib/desktop/types';
import { isDesktop } from '../lib/desktop/tauri';
import {
  computeRoutingPlan,
  executeBrowserDriveTransfer,
  getCategoryLabelFa,
  getConnectedDriveHandle,
} from '../utils/driveOrganizer';
import {
  cleanMediaTitle,
  collectFilesFromDataTransfer,
  parseDroppedFilesList,
  type ParsedHtmlCandidate,
} from '../utils/htmlParser';
import {
  attachScanFilesToItem,
  formatFileSize,
  getItemSessionFiles,
  scanMediaFilesList,
  type ScannedVideoScanResult,
} from '../utils/mediaScanner';
import {
  getDisplayEpisodesTotal,
  getDisplaySeasonsCount,
} from '../utils/seasons';
import { parseTrailerUrl } from '../utils/trailer';
import { PosterImage } from './PosterImage';
import { yearWarning } from './organizer/model';
import { SeasonEpisodesEditor } from './SeasonEpisodesEditor';

interface IncompleteOrganizerProps {
  mode: 'incomplete' | 'add';
  library: MediaItem[];
  selectedId: string | null;
  tmdbConfigured: boolean | null;
  availableGenres: string[];
  availableCountries: string[];
  siteProfiles: SiteProfile[];
  drives: StorageDrive[];
  actors: ActorProfile[];
  onSelect: (id: string) => void;
  onUpdate: (updated: MediaItem) => void;
  onCreateNew: (item: MediaItem, keepInAddMode?: boolean) => void;
  onSwitchMode: (mode: WorkspaceMode) => void;
  onOpenSettings: () => void;
}

type BottomRightTab = 'smart' | 'media' | 'html' | 'folder';

function createBlankDraft(orderIndex: number): MediaItem {
  return {
    id: `media-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
    mediaType: 'movie',
    title: '',
    originalTitle: '',
    year: null,
    rating: 0,
    runtime: null,
    seasonsCount: null,
    episodesCount: null,
    seasons: [],
    director: '',
    cast: [],
    genres: [],
    countries: [],
    overview: '',
    posterUrl: '',
    trailerUrl: '',
    folderName: '',
    notes: '',
    customOrder: orderIndex,
    createdAt: Date.now(),
  };
}

export function IncompleteOrganizer({
  mode,
  library,
  selectedId,
  tmdbConfigured,
  availableGenres,
  availableCountries,
  siteProfiles,
  drives,
  actors,
  onSelect,
  onUpdate,
  onCreateNew,
  onSwitchMode,
  onOpenSettings,
}: IncompleteOrganizerProps) {
  const [queueFilter, setQueueFilter] = useState<'incomplete' | 'all'>('incomplete');
  const [bottomTab, setBottomTab] = useState<BottomRightTab>('smart');
  const [previewTrailerActive, setPreviewTrailerActive] = useState(false);
  const [copiedFolder, setCopiedFolder] = useState(false);

  // Collapsible pane states
  const [topRightCollapsed, setTopRightCollapsed] = useState(false);
  const [bottomRightCollapsed, setBottomRightCollapsed] = useState(false);
  const [leftPaneCollapsed, setLeftPaneCollapsed] = useState(false);

  // Add-mode draft
  const [addDraft, setAddDraft] = useState<MediaItem>(() =>
    createBlankDraft(library.length + 1)
  );
  // ویرایش‌های کاربر تا فشردن «ثبت» فقط پیش‌نویس می‌مانند.
  const [draft, setDraft] = useState<MediaItem | null>(null);
  // انتخاب صریح فصل برای اعمال قسمت‌های اسکن‌شده.
  const [seasonChoice, setSeasonChoice] = useState<number | 'all'>('all');
  const [justAddedBanner, setJustAddedBanner] = useState<string | null>(null);

  // Left-pane form auxiliary inputs
  const [genresInput, setGenresInput] = useState('');
  const [countriesInput, setCountriesInput] = useState('');
  const [newActorName, setNewActorName] = useState('');
  const [newActorRole, setNewActorRole] = useState('');
  const [bulkCastInput, setBulkCastInput] = useState('');
  const [showBulkCast, setShowBulkCast] = useState(false);
  const posterFileRef = useRef<HTMLInputElement>(null);

  // Bottom-right Smart TMDB Finder state
  const [tmdbQuery, setTmdbQuery] = useState('');
  const [tmdbType, setTmdbType] = useState<'multi' | 'movie' | 'tv'>('multi');
  const [tmdbFillOnlyMissing, setTmdbFillOnlyMissing] = useState(true);
  const [tmdbResults, setTmdbResults] = useState<TmdbSearchResult[]>([]);
  const [tmdbLoading, setTmdbLoading] = useState(false);
  const [tmdbApplyingId, setTmdbApplyingId] = useState<number | null>(null);
  const [tmdbError, setTmdbError] = useState<string | null>(null);

  // Bottom-right HTML Upload state
  const [htmlDragging, setHtmlDragging] = useState(false);
  const [htmlParsing, setHtmlParsing] = useState(false);
  const [parsedCandidate, setParsedCandidate] = useState<ParsedHtmlCandidate | null>(null);
  const [selectedHtmlProfileId, setSelectedHtmlProfileId] = useState<string>('auto');
  const [lastHtmlFiles, setLastHtmlFiles] = useState<File[]>([]);
  const [htmlError, setHtmlError] = useState<string | null>(null);
  const htmlFolderRef = useRef<HTMLInputElement>(null);
  const htmlFileRef = useRef<HTMLInputElement>(null);

  // Folder cleaner state
  const [rawFolderInput, setRawFolderInput] = useState('');

  // Bottom-right Video File & Series Folder scanner state
  const [mediaDragging, setMediaDragging] = useState(false);
  const [scannedVideo, setScannedVideo] = useState<ScannedVideoScanResult | null>(null);
  // متادیتای فوری TMDb که همراه همان اسکن برمی‌گردد (پوستر/تریلر).
  const [scannedEnrichment, setScannedEnrichment] = useState<MediaEnrichment | null>(null);
  const [mediaScanError, setMediaScanError] = useState<string | null>(null);
  const [driveMoveStatus, setDriveMoveStatus] = useState<string | null>(null);
  const [driveMoving, setDriveMoving] = useState(false);
  const videoFileRef = useRef<HTMLInputElement>(null);
  const videoFolderRef = useRef<HTMLInputElement>(null);

  const incompleteItems = useMemo(() => library.filter(isItemIncomplete), [library]);

  const queueItems = useMemo(
    () => (queueFilter === 'incomplete' ? incompleteItems : library),
    [queueFilter, incompleteItems, library]
  );

  const selectedLibraryItem = useMemo(() => {
    const inQueue = queueItems.find((i) => i.id === selectedId);
    if (inQueue) return inQueue;
    // اثر انتخاب‌شده حتی با کامل شدن نباید خودکار عوض شود؛ فقط «ثبت» جلو می‌برد.
    const inAll = library.find((i) => i.id === selectedId);
    if (inAll) return inAll;
    return queueItems[0] ?? library[0] ?? null;
  }, [queueItems, library, selectedId, queueFilter]);

  const activeItem = mode === 'add' ? addDraft : draft ?? selectedLibraryItem;

  /** فصل‌های قابل انتخاب برای اعمال قسمت‌ها (صریح، نه خودکار). */
  const seasonOptions = useMemo(() => {
    const numbers = new Set<number>();
    for (const season of activeItem?.seasons ?? []) numbers.add(season.seasonNumber);
    const total = activeItem?.seasonsCount ?? 0;
    for (let index = 1; index <= total; index += 1) numbers.add(index);
    return Array.from(numbers).sort((a, b) => a - b);
  }, [activeItem?.seasons, activeItem?.seasonsCount]);

  // Reset form state when switching between Add mode and Incomplete items
  useEffect(() => {
    if (mode === 'add') {
      const fresh = createBlankDraft(library.length + 1);
      setAddDraft(fresh);
      setGenresInput('');
      setCountriesInput('');
      setPreviewTrailerActive(false);
      setParsedCandidate(null);
      setHtmlError(null);
      setTmdbResults([]);
      setTmdbError(null);
      setTmdbQuery('');
      setTmdbType('multi');
      setRawFolderInput('');
      setScannedVideo(null);
      setMediaScanError(null);
      setDriveMoveStatus(null);
      setTmdbFillOnlyMissing(false);
      setJustAddedBanner(null);
    } else {
      setTmdbFillOnlyMissing(true);
    }
  }, [mode]);

  // Sync auxiliary inputs when active item changes in incomplete mode
  useEffect(() => {
    if (mode !== 'incomplete' || !selectedLibraryItem) return;
    setDraft(null);
    setSeasonChoice('all');
    setGenresInput(selectedLibraryItem.genres.join('، '));
    setCountriesInput((selectedLibraryItem.countries || []).join('، '));
    setPreviewTrailerActive(false);
    setParsedCandidate(null);
    setHtmlError(null);
    setScannedVideo(null);
    setMediaScanError(null);
    setDriveMoveStatus(null);
    setTmdbResults([]);
    setTmdbError(null);

    const baseName =
      selectedLibraryItem.originalTitle ||
      selectedLibraryItem.title ||
      selectedLibraryItem.folderName ||
      '';
    const cleaned = cleanMediaTitle(baseName);
    setTmdbQuery(cleaned.title);
    setTmdbType(
      selectedLibraryItem.mediaType === 'series' ||
        (selectedLibraryItem.mediaType === 'animation' &&
          selectedLibraryItem.animationFormat === 'series')
        ? 'tv'
        : 'movie'
    );
    setRawFolderInput(
      selectedLibraryItem.folderName ||
        selectedLibraryItem.originalTitle ||
        selectedLibraryItem.title
    );
  }, [mode, selectedLibraryItem?.id]);

  const commitItem = (updated: MediaItem) => {
    if (mode === 'add') {
      setAddDraft(updated);
    } else {
      // تا «ثبت» هیچ تغییری به آرشیو/دیسک فرستاده نمی‌شود.
      setDraft(updated);
    }
  };

  const draftDirty = mode === 'incomplete' && draft !== null;

  /** ثبت صریح پیش‌نویس و سپس رفتن به مورد ناقص بعدی. */
  const handleCommitDraft = () => {
    if (mode !== 'incomplete' || !draft) return;
    const base = selectedLibraryItem;
    const merged: MediaItem = {
      ...draft,
      // مسیرهای واقعی و وضعیت دیسک همیشه از رکورد پایگاه‌داده می‌آیند.
      mediaFiles: base?.mediaFiles ?? draft.mediaFiles,
      sourcePath: base?.sourcePath ?? draft.sourcePath,
      targetFolderPath: base?.targetFolderPath ?? draft.targetFolderPath,
      organizationStatus: base?.organizationStatus ?? draft.organizationStatus,
      driveId: base?.driveId ?? draft.driveId,
      seasons: draft.seasons?.map((season) => {
        const stored = base?.seasons?.find(
          (candidate) => candidate.seasonNumber === season.seasonNumber
        );
        return stored?.folderPath
          ? { ...season, folderPath: stored.folderPath }
          : season;
      }),
    };
    onUpdate(merged);
    setDraft(null);
    const next = queueItems.find((item) => item.id !== merged.id);
    if (next) onSelect(next.id);
  };

  const handlePatch = (patch: Partial<MediaItem>) => {
    if (!activeItem) return;
    commitItem({
      ...activeItem,
      ...patch,
    });
  };

  const handleGenresTextChange = (value: string) => {
    setGenresInput(value);
    const parsed = value
      .split(/[,،/|]/)
      .map((g) => g.trim())
      .filter(Boolean);
    handlePatch({ genres: parsed });
  };

  const handleToggleQuickGenre = (genre: string) => {
    if (!activeItem) return;
    const exists = activeItem.genres.includes(genre);
    const next = exists
      ? activeItem.genres.filter((g) => g !== genre)
      : [...activeItem.genres, genre];
    setGenresInput(next.join('، '));
    handlePatch({ genres: next });
  };

  const handleCountriesTextChange = (value: string) => {
    setCountriesInput(value);
    const parsed = Array.from(
      new Set(
        value
          .split(/[,،/|]/)
          .map((c) => c.trim())
          .filter(Boolean)
      )
    );
    handlePatch({ countries: parsed });
  };

  const handleToggleQuickCountry = (country: string) => {
    if (!activeItem) return;
    const current = activeItem.countries || [];
    const exists = current.includes(country);
    const next = exists ? current.filter((c) => c !== country) : [...current, country];
    setCountriesInput(next.join('، '));
    handlePatch({ countries: next });
  };

  const handleAddActor = () => {
    if (!activeItem) return;
    const name = newActorName.trim();
    if (!name) return;
    const nextCast: CastMember[] = [
      ...activeItem.cast,
      { name, character: newActorRole.trim() || undefined },
    ];
    handlePatch({ cast: nextCast });
    setNewActorName('');
    setNewActorRole('');
  };

  const handleApplyBulkCast = () => {
    if (!activeItem) return;
    const names = bulkCastInput
      .split(/[,،\n]/)
      .map((s) => s.trim())
      .filter(Boolean);
    if (names.length === 0) return;
    const existingNames = new Set(activeItem.cast.map((c) => c.name.toLowerCase()));
    const added: CastMember[] = names
      .filter((n) => !existingNames.has(n.toLowerCase()))
      .map((name) => ({ name }));
    handlePatch({ cast: [...activeItem.cast, ...added] });
    setBulkCastInput('');
    setShowBulkCast(false);
  };

  const handleMoveCastMember = (index: number, dir: 'up' | 'down') => {
    if (!activeItem) return;
    const targetIdx = dir === 'up' ? index - 1 : index + 1;
    if (targetIdx < 0 || targetIdx >= activeItem.cast.length) return;
    const next = [...activeItem.cast];
    const [moved] = next.splice(index, 1);
    next.splice(targetIdx, 0, moved);
    handlePatch({ cast: next });
  };

  const handleScanMediaFiles = (files: File[]) => {
    setMediaScanError(null);
    const scanned = scanMediaFilesList(files);
    if (!scanned) {
      setMediaScanError(
        'فایل ویدیویی معتبری (.mkv, .mp4, .avi, .mov...) در این انتخاب یافت نشد.'
      );
      return;
    }
    setScannedVideo(scanned);
  };

  /** اسکن واقعی با دیالوگ سیستم و ثبت مسیر مطلق برای انتقال اتمیک. */
  const handleNativeScan = async () => {
    setMediaScanError(null);
    try {
      const scan = await pickAndScanMedia();
      if (!scan) return;
      setScannedVideo(nativeScanToScannedResult(scan));
      setScannedEnrichment(scan.enrichment ?? null);
    } catch (error) {
      setMediaScanError(
        error instanceof Error ? error.message : 'اسکن مسیر انتخاب‌شده ناموفق بود.'
      );
    }
  };

  const handleApplyScannedMedia = () => {
    if (!activeItem || !scannedVideo) return;
    attachScanFilesToItem(scannedVideo.scanId, activeItem.id);

    const isSeriesFolder = scannedVideo.kind === 'series_folder';
    const nextMediaType: MediaType =
      activeItem.mediaType === 'animation'
        ? 'animation'
        : isSeriesFolder
        ? 'series'
        : scannedVideo.suggestedMediaType;

    const nextAnimationFormat: AnimationFormat | undefined =
      nextMediaType === 'animation'
        ? isSeriesFolder
          ? 'series'
          : activeItem.animationFormat || scannedVideo.suggestedAnimationFormat || 'movie'
        : undefined;

    // انتخاب صریح فصل: فقط همان فصل به‌روز می‌شود و بقیه دست نمی‌خورند.
    const scannedSeasons = scannedVideo.seasons ?? [];
    let nextSeasons = activeItem.seasons ?? [];
    if (seasonChoice !== 'all') {
      const chosen = scannedSeasons.find(
        (season) => season.seasonNumber === seasonChoice
      );
      if (chosen) {
        nextSeasons = nextSeasons
          .filter((season) => season.seasonNumber !== seasonChoice)
          .concat(chosen)
          .sort((a, b) => a.seasonNumber - b.seasonNumber);
      }
    } else if (scannedSeasons.length > 0) {
      nextSeasons = scannedSeasons;
    }
    const episodesTotal = nextSeasons.reduce(
      (sum, season) => sum + season.episodeCount,
      0
    );

    const updated: MediaItem = {
      ...activeItem,
      mediaType: nextMediaType,
      animationFormat: nextAnimationFormat,
      title: activeItem.title.trim() ? activeItem.title : scannedVideo.title,
      originalTitle: activeItem.originalTitle?.trim()
        ? activeItem.originalTitle
        : scannedVideo.title,
      year: activeItem.year ?? scannedVideo.year,
      folderName: activeItem.folderName || scannedVideo.rootFolderName,
      seasons: nextSeasons,
      seasonsCount:
        nextSeasons.length > 0 ? nextSeasons.length : activeItem.seasonsCount,
      episodesCount:
        episodesTotal > 0 ? episodesTotal : activeItem.episodesCount,
      posterUrl: activeItem.posterUrl || scannedEnrichment?.posterUrl || '',
      trailerUrl:
        activeItem.trailerUrl || scannedEnrichment?.trailerUrl || '',
      overview: activeItem.overview || scannedEnrichment?.overview || '',
      rating: activeItem.rating || scannedEnrichment?.rating || 0,
      tmdbId: activeItem.tmdbId ?? scannedEnrichment?.tmdbId ?? null,
      mediaFiles: {
        ...scannedVideo.mediaFiles,
        sourcePathHint:
          scannedVideo.sourcePath || scannedVideo.mediaFiles.sourcePathHint,
      },
      organizationStatus:
        activeItem.organizationStatus === 'moved' ? 'moved' : 'ready',
    };

    const plan = computeRoutingPlan(updated, drives);
    commitItem({
      ...updated,
      driveId: updated.driveId || plan.drive?.id || null,
      targetFolderPath: plan.fullDisplayPath,
    });
    if (!tmdbQuery.trim()) {
      setTmdbQuery(scannedVideo.title);
    }
  };

  const handlePosterUpload = (file: File | undefined) => {
    if (!file || !activeItem) return;
    const reader = new FileReader();
    reader.onload = () => {
      handlePatch({ posterUrl: String(reader.result || '') });
    };
    reader.readAsDataURL(file);
  };

  const handleSmartSearch = async (e?: React.FormEvent) => {
    if (e) e.preventDefault();
    const q = tmdbQuery.trim();
    if (!q) return;
    setTmdbLoading(true);
    setTmdbError(null);
    try {
      const data = await searchTmdb({
        query: q,
        type: tmdbType,
        language: 'fa-IR',
        year: activeItem?.year ? String(activeItem.year) : undefined,
      });
      const list: TmdbSearchResult[] = Array.isArray(data.results) ? data.results : [];
      setTmdbResults(list);
      if (list.length === 0) {
        setTmdbError('نتیجه‌ای یافت نشد. نام انگلیسی یا بدون پسوند را امتحان کنید.');
      }
    } catch (err) {
      setTmdbError(err instanceof Error ? err.message : 'خطا در اتصال به TMDB');
    } finally {
      setTmdbLoading(false);
    }
  };

  const handleApplyTmdbResult = async (resItem: TmdbSearchResult) => {
    if (!activeItem) return;
    setTmdbApplyingId(resItem.tmdbId);
    setTmdbError(null);
    try {
      const details: TmdbDetailsResult = await fetchTmdbDetails(
        resItem.mediaType,
        resItem.tmdbId
      );

      const mergeField = <T,>(current: T, incoming: T, isEmpty: (v: T) => boolean) => {
        if (!tmdbFillOnlyMissing) return isEmpty(incoming) ? current : incoming;
        return isEmpty(current) ? incoming : current;
      };

      const nextGenres = mergeField(
        activeItem.genres,
        details.genres,
        (g) => g.length === 0
      );

      const nextCountries = mergeField(
        activeItem.countries || [],
        details.countries || [],
        (c) => c.length === 0
      );

      const nextItem: MediaItem = {
        ...activeItem,
        mediaType: details.mediaType,
        title: mergeField(activeItem.title, details.title, (v) => !v.trim()),
        originalTitle: mergeField(
          activeItem.originalTitle || '',
          details.originalTitle,
          (v) => !v.trim()
        ),
        year: mergeField(activeItem.year, details.year, (v) => !v),
        rating: mergeField(activeItem.rating, details.rating, (v) => !v || v <= 0),
        runtime: mergeField(activeItem.runtime ?? null, details.runtime, (v) => !v),
        seasonsCount: mergeField(
          activeItem.seasonsCount ?? null,
          details.seasonsCount,
          (v) => !v
        ),
        episodesCount: mergeField(
          activeItem.episodesCount ?? null,
          details.episodesCount,
          (v) => !v
        ),
        seasons: mergeField(
          activeItem.seasons || [],
          details.seasons || [],
          (s) => s.length === 0
        ),
        director: mergeField(activeItem.director, details.director, (v) => !v.trim()),
        cast: mergeField(activeItem.cast, details.cast, (c) => c.length === 0),
        genres: nextGenres,
        countries: nextCountries,
        overview: mergeField(activeItem.overview, details.overview, (v) => !v.trim()),
        posterUrl: mergeField(activeItem.posterUrl, details.posterUrl, (v) => !v.trim()),
        backdropUrl: details.backdropUrl || activeItem.backdropUrl,
        trailerUrl: mergeField(activeItem.trailerUrl, details.trailerUrl, (v) => !v.trim()),
        tmdbId: details.tmdbId,
      };

      setGenresInput(nextItem.genres.join('، '));
      setCountriesInput((nextItem.countries || []).join('، '));
      commitItem(nextItem);
    } catch (err) {
      setTmdbError(err instanceof Error ? err.message : 'خطا در اعمال اطلاعات TMDB');
    } finally {
      setTmdbApplyingId(null);
    }
  };

  const handleParseLocalHtml = async (files: File[], overrideProfileId?: string) => {
    if (files.length === 0) return;
    setHtmlParsing(true);
    setHtmlError(null);
    const activeProfile = overrideProfileId ?? selectedHtmlProfileId;
    try {
      const parsed = await parseDroppedFilesList(files, {
        profiles: siteProfiles,
        forcedProfileId: activeProfile === 'auto' ? null : activeProfile,
      });
      setLastHtmlFiles(files);
      if (parsed.length === 0) {
        setHtmlError('فایل HTML یا اطلاعات معتبری در این فایل/پوشه پیدا نشد.');
      } else {
        setParsedCandidate(parsed[0]);
      }
    } catch {
      setHtmlError('خطا در خواندن فایل HTML.');
    } finally {
      setHtmlParsing(false);
    }
  };

  const handleApplyParsedHtml = (onlyMissing: boolean) => {
    if (!activeItem || !parsedCandidate) return;

    const pick = <T,>(curr: T, inc: T, empty: (v: T) => boolean) => {
      if (!onlyMissing) return empty(inc) ? curr : inc;
      return empty(curr) ? inc : curr;
    };

    const nextGenres = pick(activeItem.genres, parsedCandidate.genres, (g) => g.length === 0);
    const nextCountries = pick(
      activeItem.countries || [],
      parsedCandidate.countries || [],
      (c) => c.length === 0
    );

    const updated: MediaItem = {
      ...activeItem,
      mediaType: parsedCandidate.mediaType,
      title: pick(activeItem.title, parsedCandidate.title, (v) => !v.trim()),
      originalTitle: pick(
        activeItem.originalTitle || '',
        parsedCandidate.originalTitle,
        (v) => !v.trim()
      ),
      year: pick(activeItem.year, parsedCandidate.year, (v) => !v),
      rating: pick(activeItem.rating, parsedCandidate.rating, (v) => !v || v <= 0),
      runtime: pick(activeItem.runtime ?? null, parsedCandidate.runtime, (v) => !v),
      seasonsCount: pick(
        activeItem.seasonsCount ?? null,
        parsedCandidate.seasonsCount,
        (v) => !v
      ),
      episodesCount: pick(
        activeItem.episodesCount ?? null,
        parsedCandidate.episodesCount,
        (v) => !v
      ),
      seasons: pick(
        activeItem.seasons || [],
        parsedCandidate.seasons || [],
        (s) => s.length === 0
      ),
      director: pick(activeItem.director, parsedCandidate.director, (v) => !v.trim()),
      cast: pick(activeItem.cast, parsedCandidate.cast, (c) => c.length === 0),
      genres: nextGenres,
      countries: nextCountries,
      overview: pick(activeItem.overview, parsedCandidate.overview, (v) => !v.trim()),
      posterUrl: pick(activeItem.posterUrl, parsedCandidate.posterUrl, (v) => !v.trim()),
      trailerUrl: pick(activeItem.trailerUrl, parsedCandidate.trailerUrl, (v) => !v.trim()),
      folderName: parsedCandidate.folderName || activeItem.folderName,
      sourceHtmlName: parsedCandidate.sourceHtmlName || activeItem.sourceHtmlName,
    };

    setGenresInput(updated.genres.join('، '));
    setCountriesInput((updated.countries || []).join('، '));
    commitItem(updated);
  };

  const handleSaveNewItem = (addAnother: boolean) => {
    if (mode !== 'add') return;
    const finalTitle = addDraft.title.trim() || addDraft.originalTitle?.trim() || 'عنوان بدون نام';
    const plan = computeRoutingPlan(addDraft, drives);
    const hasMedia = Boolean(
      addDraft.mediaFiles?.primaryFileName || addDraft.mediaFiles?.sourcePathHint
    );
    const organizationStatus: MediaItem['organizationStatus'] =
      addDraft.organizationStatus === 'moved'
        ? 'moved'
        : hasMedia && plan.drive
        ? 'ready'
        : addDraft.organizationStatus || 'unassigned';
    const itemToSave: MediaItem = {
      ...addDraft,
      title: finalTitle,
      originalTitle: addDraft.originalTitle?.trim() || finalTitle,
      driveId: addDraft.driveId || plan.drive?.id || null,
      targetFolderPath: addDraft.targetFolderPath || plan.fullDisplayPath,
      organizationStatus,
      createdAt: Date.now(),
    };
    onCreateNew(itemToSave, addAnother);
    if (addAnother) {
      const fresh = createBlankDraft(library.length + 2);
      setAddDraft(fresh);
      setGenresInput('');
      setCountriesInput('');
      setPreviewTrailerActive(false);
      setParsedCandidate(null);
      setTmdbResults([]);
      setTmdbQuery('');
      setRawFolderInput('');
      setJustAddedBanner(`«${finalTitle}» به آرشیو اضافه شد.`);
      setTimeout(() => setJustAddedBanner(null), 2600);
    }
  };

  const activeIndex =
    mode === 'incomplete' && activeItem
      ? queueItems.findIndex((i) => i.id === activeItem.id)
      : -1;

  const handleStepQueue = (dir: 'prev' | 'next') => {
    if (queueItems.length === 0) return;
    if (activeIndex === -1) {
      onSelect(queueItems[0].id);
      return;
    }
    const nextIdx =
      dir === 'next'
        ? (activeIndex + 1) % queueItems.length
        : (activeIndex - 1 + queueItems.length) % queueItems.length;
    onSelect(queueItems[nextIdx].id);
  };

  const missingFields = activeItem ? getMissingFields(activeItem) : [];
  const completionPct = activeItem ? getCompletionPercent(activeItem) : 100;
  const parsedTrailer = activeItem ? parseTrailerUrl(activeItem.trailerUrl) : null;

  const standardizedFolderName = activeItem
    ? [
        activeItem.originalTitle || activeItem.title || 'Movie Title',
        activeItem.year ? `(${activeItem.year})` : '',
        activeItem.rating > 0 ? `[${activeItem.rating.toFixed(1)}]` : '',
      ]
        .filter(Boolean)
        .join(' ')
    : '';

  const cleanedFolderPreview = cleanMediaTitle(rawFolderInput);

  // Determine grid layout cleanly when left pane is collapsed
  const rightColSpan = leftPaneCollapsed ? 'lg:col-span-11' : 'lg:col-span-6';
  const leftColSpan = leftPaneCollapsed ? 'lg:col-span-1' : 'lg:col-span-6';

  return (
    <div className="flex flex-1 flex-col min-h-0 bg-[#11151e]">
      {/* Queue Strip Header (in Incomplete mode) OR Add Mode Strip */}
      {mode === 'incomplete' ? (
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-white/[0.07] bg-[#11151e] px-5 py-2.5">
          <div className="flex items-center gap-3 min-w-0">
            <div className="flex items-center gap-1 rounded-lg bg-[#191f2a] p-0.5 border border-white/[0.07] shrink-0">
              <button
                type="button"
                onClick={() => setQueueFilter('incomplete')}
                className={`rounded-md px-2.5 py-1 text-[12px] font-medium transition-colors whitespace-nowrap ${
                  queueFilter === 'incomplete'
                    ? 'bg-[#263144] text-white'
                    : 'text-white/50 hover:text-white/85'
                }`}
              >
                ناقص‌ها (<span className="font-mono-num">{incompleteItems.length}</span>)
              </button>
              <button
                type="button"
                onClick={() => setQueueFilter('all')}
                className={`rounded-md px-2.5 py-1 text-[12px] font-medium transition-colors whitespace-nowrap ${
                  queueFilter === 'all'
                    ? 'bg-[#263144] text-white'
                    : 'text-white/50 hover:text-white/85'
                }`}
              >
                همه (<span className="font-mono-num">{library.length}</span>)
              </button>
            </div>

            <div className="hidden md:flex items-center gap-1.5 overflow-x-auto max-w-xl py-0.5">
              {queueItems.map((qItem) => {
                const isCurr = activeItem?.id === qItem.id;
                const pct = getCompletionPercent(qItem);
                return (
                  <button
                    key={qItem.id}
                    type="button"
                    onClick={() => onSelect(qItem.id)}
                    className={`inline-flex items-center gap-2 rounded-lg px-2.5 py-1 text-[12px] transition-colors whitespace-nowrap shrink-0 border ${
                      isCurr
                        ? 'border-[#2997d5]/70 bg-[#2997d5]/18 text-white font-medium'
                        : 'border-white/[0.07] bg-[#15171d] text-white/60 hover:text-white hover:border-white/[0.15]'
                    }`}
                  >
                    <span className="max-w-[130px] truncate">{qItem.title}</span>
                    <span
                      className={`font-mono-num text-[10.5px] ${
                        pct === 100 ? 'text-emerald-400' : 'text-amber-300/85'
                      }`}
                    >
                      {pct}%
                    </span>
                  </button>
                );
              })}
            </div>
          </div>

          <div className="flex items-center gap-2 shrink-0">
            <button
              type="button"
              onClick={() => onSwitchMode('add')}
              className="inline-flex items-center gap-1.5 rounded-lg border border-white/[0.1] bg-white/[0.05] px-2.5 py-1 text-[12px] text-white/85 hover:bg-white/[0.1] whitespace-nowrap"
            >
              <Plus className="h-3.5 w-3.5 text-[#2997d5]" />
              <span>عنوان جدید</span>
            </button>

            {seasonOptions.length > 0 ? (
              <select
                value={seasonChoice === 'all' ? 'all' : String(seasonChoice)}
                onChange={(event) =>
                  setSeasonChoice(
                    event.target.value === 'all' ? 'all' : Number(event.target.value)
                  )
                }
                title="فصل هدف برای اعمال قسمت‌های اسکن‌شده"
                className="rounded-lg border border-white/[0.1] bg-[#191f2a] px-2 py-1 text-[11.5px] text-white/85 focus:border-[#2997d5] focus:outline-none"
              >
                <option value="all">همه فصل‌ها</option>
                {seasonOptions.map((number) => (
                  <option key={number} value={number}>
                    فصل {number}
                  </option>
                ))}
              </select>
            ) : null}

            <button
              type="button"
              onClick={handleCommitDraft}
              disabled={!draftDirty}
              title={
                draftDirty
                  ? 'ثبت تغییرات و رفتن به مورد بعدی'
                  : 'تغییری برای ثبت وجود ندارد'
              }
              className="inline-flex items-center gap-1.5 rounded-lg bg-[#2997d5] px-3 py-1 text-[12px] font-medium text-white hover:bg-[#3aa8e4] disabled:opacity-40 whitespace-nowrap"
            >
              <Check className="h-3.5 w-3.5" />
              <span>ثبت{draftDirty ? ' تغییرات' : ''}</span>
            </button>

            {queueItems.length > 1 ? (
              <div className="flex items-center gap-1">
                <button
                  type="button"
                  onClick={() => handleStepQueue('prev')}
                  title="مورد قبلی"
                  className="rounded-lg border border-white/[0.09] bg-[#191f2a] p-1.5 text-white/70 hover:text-white hover:bg-white/[0.08]"
                >
                  <ArrowRight className="h-3.5 w-3.5" />
                </button>
                <button
                  type="button"
                  onClick={() => handleStepQueue('next')}
                  title="مورد بعدی"
                  className="rounded-lg border border-white/[0.09] bg-[#191f2a] px-2.5 py-1 text-[12px] text-white/85 hover:bg-white/[0.08] inline-flex items-center gap-1 whitespace-nowrap"
                >
                  <span>بعدی</span>
                  <ArrowLeft className="h-3.5 w-3.5" />
                </button>
              </div>
            ) : null}
          </div>
        </div>
      ) : (
        /* Add Mode Action Strip */
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-white/[0.07] bg-[#11151e] px-5 py-2.5">
          <div className="flex items-center gap-3">
            <span className="text-[12.5px] text-white/65">
              اطلاعات را دستی وارد کنید یا از جستجوی هوشمند و آپلود HTML در سمت راست پایین کمک بگیرید.
            </span>
            {justAddedBanner ? (
              <span className="inline-flex items-center gap-1.5 text-[12px] text-emerald-400">
                <CheckCircle2 className="h-3.5 w-3.5" />
                {justAddedBanner}
              </span>
            ) : null}
          </div>

          <div className="flex items-center gap-2 shrink-0">
            <button
              type="button"
              onClick={() => handleSaveNewItem(true)}
              className="inline-flex items-center gap-1.5 rounded-lg border border-white/[0.1] bg-white/[0.05] px-3 py-1.5 text-[12px] font-medium text-white/85 hover:bg-white/[0.1] whitespace-nowrap"
            >
              <Plus className="h-3.5 w-3.5 text-[#2997d5]" />
              <span>ثبت و افزودن بعدی</span>
            </button>
            <button
              type="button"
              onClick={() => handleSaveNewItem(false)}
              className="inline-flex items-center gap-1.5 rounded-lg bg-[#2997d5] px-3.5 py-1.5 text-[12px] font-medium text-white hover:bg-[#3aa8e4] whitespace-nowrap"
            >
              <Check className="h-3.5 w-3.5" />
              <span>ثبت در آرشیو</span>
            </button>
          </div>
        </div>
      )}

      {!activeItem ? (
        <div className="flex flex-1 flex-col items-center justify-center p-8 text-center">
          <CheckCircle2 className="h-10 w-10 text-emerald-400 mb-3" />
          <h3 className="text-base font-semibold text-white">تمام فیلم‌ها و سریال‌ها کامل هستند</h3>
          <p className="mt-1.5 max-w-md text-[13px] text-white/50">
            هیچ مورد ناقصی در صف وجود ندارد. می‌توانید عنوان جدیدی اضافه کنید یا کل آرشیو را بررسی کنید.
          </p>
          <div className="mt-5 flex gap-3">
            <button
              type="button"
              onClick={() => onSwitchMode('add')}
              className="rounded-lg bg-[#2997d5] px-4 py-2 text-[12.5px] font-medium text-white hover:bg-[#3aa8e4]"
            >
              افزودن عنوان جدید
            </button>
            <button
              type="button"
              onClick={() => setQueueFilter('all')}
              className="rounded-lg border border-white/[0.1] bg-white/[0.05] px-4 py-2 text-[12.5px] text-white/85 hover:bg-white/[0.1]"
            >
              نمایش همه موارد
            </button>
          </div>
        </div>
      ) : (
        /* THE 3-PANE COLLAPSIBLE SPLIT */
        <div className="grid flex-1 min-h-0 grid-cols-1 lg:grid-cols-12 gap-4 p-4 overflow-y-auto lg:overflow-hidden">
          {/* RIGHT SIDE (First in RTL grid): Top Preview + Bottom Tools */}
          <div className={`${rightColSpan} flex flex-col gap-4 min-h-0 transition-all duration-200 mac-ease`}>
            {/* TOP-RIGHT: Live Real-Time Preview (Collapsible) */}
            <section
              className={`flex flex-col overflow-hidden rounded-2xl border border-white/[0.08] bg-[#12141a] transition-all duration-200 mac-ease ${
                topRightCollapsed ? 'shrink-0' : 'flex-1 min-h-[260px]'
              }`}
            >
              <div className="flex items-center justify-between border-b border-white/[0.07] px-4 py-2.5 bg-[#151820]">
                <div className="flex items-center gap-2.5 min-w-0">
                  <button
                    type="button"
                    onClick={() => setTopRightCollapsed((c) => !c)}
                    title={topRightCollapsed ? 'باز کردن پیش‌نمایش' : 'جمع کردن پیش‌نمایش'}
                    className="rounded-md p-1 text-white/50 hover:bg-white/[0.08] hover:text-white transition-colors"
                  >
                    {topRightCollapsed ? (
                      <ChevronDown className="h-4 w-4" />
                    ) : (
                      <ChevronUp className="h-4 w-4" />
                    )}
                  </button>
                  <span className="text-[12.5px] font-semibold text-white whitespace-nowrap">
                    پیش‌نمایش در لحظه
                  </span>
                  <span className="text-white/25">·</span>
                  <span
                    className={`font-mono-num text-[11.5px] whitespace-nowrap ${
                      completionPct === 100 ? 'text-emerald-400' : 'text-amber-300'
                    }`}
                  >
                    {completionPct}%
                  </span>
                </div>

                {!topRightCollapsed && parsedTrailer ? (
                  <button
                    type="button"
                    onClick={() => setPreviewTrailerActive((v) => !v)}
                    className={`inline-flex items-center gap-1.5 rounded-lg px-2.5 py-1 text-[11.5px] font-medium transition-colors whitespace-nowrap ${
                      previewTrailerActive
                        ? 'bg-[#2997d5] text-white'
                        : 'border border-white/[0.1] bg-white/[0.05] text-white/85 hover:bg-white/[0.1]'
                    }`}
                  >
                    <Play className="h-3 w-3 fill-current" />
                    <span>{previewTrailerActive ? 'نمای کارت' : 'پخش تریلر'}</span>
                  </button>
                ) : null}
              </div>

              {!topRightCollapsed ? (
                <div className="flex-1 overflow-y-auto p-4">
                  {previewTrailerActive && parsedTrailer ? (
                    <div className="h-full flex flex-col gap-2">
                      <div className="flex-1 min-h-[190px] overflow-hidden rounded-xl border border-white/[0.1] bg-black">
                        {parsedTrailer.kind === 'video' ? (
                          <video
                            src={parsedTrailer.embedUrl}
                            controls
                            autoPlay
                            className="h-full w-full object-contain"
                          />
                        ) : (
                          <iframe
                            src={parsedTrailer.embedUrl}
                            title={`تریلر ${activeItem.title || 'پیش‌نمایش'}`}
                            allow="accelerometer; autoplay; clipboard-write; encrypted-media; gyroscope; picture-in-picture"
                            allowFullScreen
                            className="h-full w-full border-0"
                          />
                        )}
                      </div>
                      <p className="font-latin text-[11px] text-white/40 truncate text-center" dir="ltr">
                        {parsedTrailer.originalUrl}
                      </p>
                    </div>
                  ) : (
                    <div className="flex flex-col sm:flex-row gap-4">
                      <div className="aspect-[3/4] w-32 sm:w-36 shrink-0 overflow-hidden rounded-xl border border-white/[0.1] bg-[#181b22] shadow-lg shadow-black/40 mx-auto sm:mx-0">
                        <PosterImage
                          src={activeItem.posterUrl}
                          localPath={activeItem.mediaFiles?.posterPath}
                          title={activeItem.title || 'عنوان اثر'}
                          originalTitle={activeItem.originalTitle}
                          year={activeItem.year}
                          mediaType={activeItem.mediaType}
                          className="h-full w-full"
                        />
                      </div>

                      <div className="flex-1 min-w-0 space-y-2.5">
                        <div>
                          <h2 className="text-[18px] font-bold leading-snug text-white truncate">
                            {activeItem.title || 'عنوان فیلم یا سریال'}
                          </h2>
                          {activeItem.originalTitle ? (
                            <p className="font-latin text-[12.5px] text-white/45 truncate" dir="ltr">
                              {activeItem.originalTitle}
                            </p>
                          ) : null}
                        </div>

                        <div className="flex flex-wrap items-center gap-x-2 gap-y-1 text-[12px] text-white/65">
                          <span className="inline-flex items-center gap-1">
                            {activeItem.mediaType === 'series' ? (
                              <Tv className="h-3.5 w-3.5 text-white/40" />
                            ) : activeItem.mediaType === 'animation' ? (
                              <Shapes className="h-3.5 w-3.5 text-white/40" />
                            ) : (
                              <Film className="h-3.5 w-3.5 text-white/40" />
                            )}
                            {activeItem.mediaType === 'series'
                              ? 'سریال'
                              : activeItem.mediaType === 'animation'
                              ? activeItem.animationFormat === 'series'
                                ? 'انیمیشن سریالی'
                                : 'انیمیشن سینمایی'
                              : 'فیلم'}
                          </span>
                          {activeItem.year ? (
                            <>
                              <span>·</span>
                              <span className="font-mono-num">{activeItem.year}</span>
                            </>
                          ) : null}
                          {activeItem.runtime ? (
                            <>
                              <span>·</span>
                              <span className="font-mono-num">{activeItem.runtime} دقیقه</span>
                            </>
                          ) : null}
                          {getDisplaySeasonsCount(activeItem.seasons, activeItem.seasonsCount) ? (
                            <>
                              <span>·</span>
                              <span className="font-mono-num">
                                {getDisplaySeasonsCount(
                                  activeItem.seasons,
                                  activeItem.seasonsCount
                                )}{' '}
                                فصل
                              </span>
                            </>
                          ) : null}
                          {getDisplayEpisodesTotal(
                            activeItem.seasons,
                            activeItem.episodesCount
                          ) ? (
                            <>
                              <span>·</span>
                              <span className="font-mono-num">
                                {getDisplayEpisodesTotal(
                                  activeItem.seasons,
                                  activeItem.episodesCount
                                )}{' '}
                                قسمت
                              </span>
                            </>
                          ) : null}
                          {activeItem.rating > 0 ? (
                            <>
                              <span>·</span>
                              <span className="font-mono-num text-amber-300 font-semibold">
                                {activeItem.rating.toFixed(1)}
                              </span>
                            </>
                          ) : null}
                        </div>

                        {activeItem.seasons && activeItem.seasons.length > 0 ? (
                          <div className="flex flex-wrap items-center gap-1.5 text-[11px] text-white/60">
                            {activeItem.seasons.map((s) => (
                              <span
                                key={s.seasonNumber}
                                className="rounded-md border border-white/[0.08] bg-white/[0.04] px-2 py-0.5 font-mono-num"
                              >
                                فصل {s.seasonNumber}: {s.episodeCount} قسمت
                              </span>
                            ))}
                          </div>
                        ) : null}

                        <div className="space-y-1.5 border-t border-white/[0.07] pt-2 text-[12.5px]">
                          <p className="text-white/80 truncate">
                            <span className="text-white/40">کارگردان: </span>
                            {activeItem.director || '—'}
                          </p>
                          <p className="text-white/80 truncate">
                            <span className="text-white/40">ژانر: </span>
                            {activeItem.genres.length > 0 ? activeItem.genres.join(' · ') : '—'}
                          </p>
                          <p className="text-white/80 truncate">
                            <span className="text-white/40">کشور: </span>
                            {activeItem.countries && activeItem.countries.length > 0
                              ? activeItem.countries.join(' · ')
                              : '—'}
                          </p>
                          <p className="text-white/75 line-clamp-2">
                            <span className="text-white/40">بازیگران: </span>
                            {activeItem.cast.length > 0
                              ? activeItem.cast
                                  .slice(0, 6)
                                  .map((c) => c.name)
                                  .join('، ')
                              : '—'}
                          </p>
                        </div>

                        {activeItem.overview ? (
                          <p className="line-clamp-2 text-[12px] leading-relaxed text-white/55">
                            {activeItem.overview}
                          </p>
                        ) : null}

                        {missingFields.length > 0 ? (
                          <p className="text-[11.5px] text-amber-300/85 pt-0.5">
                            موارد ناقص: {missingFields.map((m) => m.label).join(' · ')}
                          </p>
                        ) : (
                          <p className="text-[11.5px] text-emerald-400 pt-0.5">
                            اطلاعات این عنوان کامل است
                          </p>
                        )}

                        {activeItem.mediaFiles?.primaryFileName ? (
                          <p className="text-[11.5px] text-white/55 truncate">
                            فایل متصل: {activeItem.mediaFiles.primaryFileName}
                            {activeItem.mediaFiles.totalSizeBytes
                              ? ` · ${formatFileSize(activeItem.mediaFiles.totalSizeBytes)}`
                              : ''}
                          </p>
                        ) : null}
                      </div>
                    </div>
                  )}
                </div>
              ) : null}
            </section>

            {/* BOTTOM-RIGHT: Smart Finder + Upload HTML Page + Folder Cleaner (Collapsible) */}
            <section
              className={`flex flex-col overflow-hidden rounded-2xl border border-white/[0.08] bg-[#12141a] transition-all duration-200 mac-ease ${
                bottomRightCollapsed
                  ? 'shrink-0'
                  : topRightCollapsed
                  ? 'flex-1 min-h-[260px]'
                  : 'h-[310px] lg:h-[46%] shrink-0'
              }`}
            >
              {/* Sub-toolbar */}
              <div className="flex items-center justify-between gap-2 border-b border-white/[0.07] px-3.5 py-2 bg-[#151820]">
                <div className="flex items-center gap-2 min-w-0">
                  <button
                    type="button"
                    onClick={() => setBottomRightCollapsed((c) => !c)}
                    title={bottomRightCollapsed ? 'باز کردن ابزارهای هوشمند' : 'جمع کردن ابزارهای هوشمند'}
                    className="rounded-md p-1 text-white/50 hover:bg-white/[0.08] hover:text-white transition-colors shrink-0"
                  >
                    {bottomRightCollapsed ? (
                      <ChevronUp className="h-4 w-4" />
                    ) : (
                      <ChevronDown className="h-4 w-4" />
                    )}
                  </button>

                  <div className="flex items-center gap-1 rounded-lg bg-[#0f1116] p-0.5 border border-white/[0.06] overflow-x-auto">
                    <button
                      type="button"
                      onClick={() => {
                        setBottomRightCollapsed(false);
                        setBottomTab('smart');
                      }}
                      className={`inline-flex items-center gap-1.5 rounded-md px-2.5 py-1 text-[11.5px] font-medium transition-colors whitespace-nowrap ${
                        bottomTab === 'smart'
                          ? 'bg-[#263144] text-white'
                          : 'text-white/50 hover:text-white/85'
                      }`}
                    >
                      <Sparkles className="h-3.5 w-3.5 text-[#2997d5]" />
                      <span>پیدا کردن هوشمند</span>
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        setBottomRightCollapsed(false);
                        setBottomTab('media');
                      }}
                      className={`inline-flex items-center gap-1.5 rounded-md px-2.5 py-1 text-[11.5px] font-medium transition-colors whitespace-nowrap ${
                        bottomTab === 'media'
                          ? 'bg-[#263144] text-white'
                          : 'text-white/50 hover:text-white/85'
                      }`}
                    >
                      <FileVideo className="h-3.5 w-3.5 text-[#2997d5]" />
                      <span>فایل و پوشه ویدیو</span>
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        setBottomRightCollapsed(false);
                        setBottomTab('html');
                      }}
                      className={`inline-flex items-center gap-1.5 rounded-md px-2.5 py-1 text-[11.5px] font-medium transition-colors whitespace-nowrap ${
                        bottomTab === 'html'
                          ? 'bg-[#263144] text-white'
                          : 'text-white/50 hover:text-white/85'
                      }`}
                    >
                      <FileCode2 className="h-3.5 w-3.5 text-[#2997d5]" />
                      <span>آپلود HTML صفحه</span>
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        setBottomRightCollapsed(false);
                        setBottomTab('folder');
                      }}
                      className={`inline-flex items-center gap-1.5 rounded-md px-2.5 py-1 text-[11.5px] font-medium transition-colors whitespace-nowrap ${
                        bottomTab === 'folder'
                          ? 'bg-[#263144] text-white'
                          : 'text-white/50 hover:text-white/85'
                      }`}
                    >
                      <Wand2 className="h-3.5 w-3.5 text-[#2997d5]" />
                      <span>نام پوشه</span>
                    </button>
                  </div>
                </div>

                {!bottomRightCollapsed && bottomTab === 'smart' ? (
                  <label className="hidden sm:inline-flex items-center gap-1.5 text-[11px] text-white/55 cursor-pointer select-none shrink-0">
                    <input
                      type="checkbox"
                      checked={tmdbFillOnlyMissing}
                      onChange={(e) => setTmdbFillOnlyMissing(e.target.checked)}
                      className="rounded border-white/20 bg-transparent accent-[#2997d5]"
                    />
                    <span>فقط موارد خالی</span>
                  </label>
                ) : null}
              </div>

              {!bottomRightCollapsed ? (
                <div className="flex-1 overflow-y-auto p-3.5">
                  {bottomTab === 'smart' ? (
                    <div className="space-y-3">
                      {tmdbConfigured === false ? (
                        <div className="flex items-start gap-2.5 rounded-xl border border-amber-500/30 bg-amber-500/10 p-3 text-[12px] text-amber-100">
                          <AlertCircle className="h-4 w-4 shrink-0 text-amber-400 mt-0.5" />
                          <p className="leading-relaxed">
                            کلید <code className="font-latin bg-black/30 px-1 rounded">TMDB_API_KEY</code> در تنظیمات محیطی سرور تعریف نشده است. می‌توانید از تب <strong>آپلود HTML صفحه</strong> یا فرم دستی سمت چپ استفاده کنید.
                          </p>
                        </div>
                      ) : null}

                      <form onSubmit={handleSmartSearch} className="flex items-center gap-2">
                        <div className="relative flex-1">
                          <Search className="pointer-events-none absolute right-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-white/40" />
                          <input
                            type="text"
                            value={tmdbQuery}
                            onChange={(e) => setTmdbQuery(e.target.value)}
                            placeholder="نام فیلم یا سریال برای پیدا کردن هوشمند..."
                            className="w-full rounded-lg border border-white/[0.1] bg-[#181a21] py-1.5 pr-8 pl-2.5 text-[12.5px] text-white focus:border-[#2997d5] focus:outline-none"
                          />
                        </div>
                        <select
                          value={tmdbType}
                          onChange={(e) =>
                            setTmdbType(e.target.value as 'multi' | 'movie' | 'tv')
                          }
                          className="rounded-lg border border-white/[0.1] bg-[#181a21] px-2.5 py-1.5 text-[12px] text-white focus:border-[#2997d5] focus:outline-none"
                        >
                          <option value="multi">همه</option>
                          <option value="movie">فیلم</option>
                          <option value="tv">سریال</option>
                        </select>
                        <button
                          type="submit"
                          disabled={tmdbLoading || !tmdbQuery.trim()}
                          className="inline-flex items-center gap-1.5 rounded-lg bg-[#2997d5] px-3 py-1.5 text-[12px] font-medium text-white hover:bg-[#3aa8e4] disabled:opacity-45 whitespace-nowrap"
                        >
                          {tmdbLoading ? (
                            <Loader2 className="h-3.5 w-3.5 animate-spin" />
                          ) : (
                            <Sparkles className="h-3.5 w-3.5" />
                          )}
                          <span>جستجو</span>
                        </button>
                      </form>

                      {tmdbError ? (
                        <p className="text-[12px] text-amber-200/85 px-1">{tmdbError}</p>
                      ) : null}

                      {tmdbResults.length > 0 ? (
                        <div className="divide-y divide-white/[0.06] rounded-xl border border-white/[0.08] bg-[#191f2a]">
                          {tmdbResults.slice(0, 8).map((res) => {
                            const busy = tmdbApplyingId === res.tmdbId;
                            return (
                              <div
                                key={`${res.mediaType}-${res.tmdbId}`}
                                className="flex items-center justify-between gap-3 p-2.5 hover:bg-white/[0.03]"
                              >
                                <div className="flex items-center gap-2.5 min-w-0">
                                  <div className="h-12 w-9 shrink-0 overflow-hidden rounded border border-white/[0.08] bg-[#1c1f27]">
                                    <PosterImage
                                      src={res.posterUrl}
                                      title={res.title}
                                      originalTitle={res.originalTitle}
                                      year={res.year}
                                      mediaType={res.mediaType}
                                      className="h-full w-full"
                                    />
                                  </div>
                                  <div className="min-w-0">
                                    <p className="truncate text-[12.5px] font-medium text-white">
                                      {res.title}
                                    </p>
                                    <p className="text-[11px] text-white/45 truncate">
                                      {res.mediaType === 'series' ? 'سریال' : 'فیلم'}
                                      {res.year ? ` · ${res.year}` : ''}
                                      {res.rating > 0 ? ` · ${res.rating.toFixed(1)}` : ''}
                                    </p>
                                  </div>
                                </div>

                                <button
                                  type="button"
                                  disabled={busy}
                                  onClick={() => handleApplyTmdbResult(res)}
                                  className="shrink-0 rounded-lg bg-[#2997d5]/20 border border-[#2997d5]/40 px-2.5 py-1 text-[11.5px] font-medium text-[#60b0ff] hover:bg-[#2997d5] hover:text-white transition-colors whitespace-nowrap"
                                >
                                  {busy ? (
                                    <Loader2 className="h-3.5 w-3.5 animate-spin" />
                                  ) : (
                                    'تکمیل از این'
                                  )}
                                </button>
                              </div>
                            );
                          })}
                        </div>
                      ) : !tmdbLoading && !tmdbError ? (
                        <p className="text-[12px] text-white/40 leading-relaxed">
                          نام فیلم یا سریال را جستجو کنید تا پوستر، بازیگران، کارگردان، ژانرها و تریلر به صورت هوشمند جایگذاری شود.
                        </p>
                      ) : null}
                    </div>
                  ) : bottomTab === 'media' ? (
                    <div className="space-y-3">
                      {!scannedVideo ? (
                        <div
                          onDragOver={(e) => {
                            e.preventDefault();
                            setMediaDragging(true);
                          }}
                          onDragLeave={() => setMediaDragging(false)}
                          onDrop={async (e) => {
                            e.preventDefault();
                            setMediaDragging(false);
                            const files = await collectFilesFromDataTransfer(e.dataTransfer);
                            handleScanMediaFiles(files);
                          }}
                          className={`flex flex-col items-center justify-center rounded-xl border border-dashed p-5 text-center transition-colors ${
                            mediaDragging
                              ? 'border-[#2997d5] bg-[#2997d5]/10'
                              : 'border-white/[0.14] bg-[#191f2a]'
                          }`}
                        >
                          <FileVideo className="h-6 w-6 text-[#2997d5]" />
                          <p className="mt-2 text-[12.5px] font-medium text-white">
                            فایل ویدیوی فیلم یا پوشه اصلی سریال را انتخاب یا رها کنید
                          </p>
                          <p className="mt-1 text-[11.5px] text-white/45">
                            در پوشه سریال، هر زیرپوشه به‌عنوان یک فصل و ویدیوهای داخل آن به‌عنوان قسمت‌های همان فصل خوانده می‌شوند.
                          </p>
                          <div className="mt-3 flex flex-wrap justify-center gap-2">
                            <button
                              type="button"
                              onClick={() => videoFileRef.current?.click()}
                              className="inline-flex items-center gap-1.5 rounded-lg bg-[#2997d5] px-3 py-1.5 text-[12px] font-medium text-white hover:bg-[#3aa8e4]"
                            >
                              <FileVideo className="h-3.5 w-3.5" />
                              <span>انتخاب فایل فیلم</span>
                            </button>
                            <button
                              type="button"
                              onClick={() => videoFolderRef.current?.click()}
                              className="inline-flex items-center gap-1.5 rounded-lg border border-white/[0.1] bg-white/[0.05] px-3 py-1.5 text-[12px] text-white/85 hover:bg-white/[0.1]"
                            >
                              <FolderInput className="h-3.5 w-3.5 text-[#2997d5]" />
                              <span>انتخاب پوشه سریال (زیرپوشه = فصل)</span>
                            </button>
                          </div>
                        </div>
                      ) : (
                        <div className="rounded-xl border border-white/[0.1] bg-[#191f2a] p-3.5 space-y-2.5">
                          <div className="flex items-start justify-between gap-2">
                            <div className="min-w-0">
                              <p className="truncate text-[13px] font-semibold text-white">
                                {scannedVideo.title}
                                {scannedVideo.year ? ` (${scannedVideo.year})` : ''}
                              </p>
                              <p className="mt-0.5 text-[11.5px] text-white/55">
                                {scannedVideo.kind === 'series_folder'
                                  ? `پوشه سریال · ${scannedVideo.seasons.length} فصل · ${scannedVideo.episodesCount || 0} قسمت`
                                  : `فایل سینمایی · ${scannedVideo.mediaFiles.format || 'VIDEO'}`}
                                {' · '}
                                <span className="font-mono-num">
                                  {formatFileSize(scannedVideo.mediaFiles.totalSizeBytes)}
                                </span>
                              </p>
                            </div>
                            <button
                              type="button"
                              onClick={() => setScannedVideo(null)}
                              className="text-white/40 hover:text-white"
                            >
                              <X className="h-3.5 w-3.5" />
                            </button>
                          </div>

                          {scannedVideo.seasons.length > 0 ? (
                            <div className="flex flex-wrap gap-1.5 text-[11px] text-white/70">
                              {scannedVideo.seasons.map((s) => (
                                <span
                                  key={s.seasonNumber}
                                  className="rounded-md border border-white/[0.08] bg-[#191f2a] px-2 py-0.5 font-mono-num"
                                >
                                  {s.folderName ? `${s.folderName} -> ` : ''}فصل {s.seasonNumber}:{' '}
                                  {s.episodeCount} قسمت
                                </span>
                              ))}
                            </div>
                          ) : null}

                          <div className="flex flex-wrap items-center gap-2 pt-1">
                            <button
                              type="button"
                              onClick={handleApplyScannedMedia}
                              className="inline-flex items-center gap-1.5 rounded-lg bg-[#2997d5] px-3 py-1.5 text-[12px] font-medium text-white hover:bg-[#3aa8e4]"
                            >
                              <Check className="h-3.5 w-3.5" />
                              <span>اعمال فایل / فصل‌ها روی این عنوان</span>
                            </button>
                            {isDesktop() ? (
                              <button
                                type="button"
                                onClick={() => void handleNativeScan()}
                                className="inline-flex items-center gap-1.5 rounded-lg border border-[#2997d5]/40 bg-[#2997d5]/15 px-3 py-1.5 text-[12px] font-medium text-white hover:bg-[#2997d5]/25"
                              >
                                <FolderInput className="h-3.5 w-3.5 text-[#2997d5]" />
                                <span>انتخاب با دیالوگ ویندوز</span>
                              </button>
                            ) : null}
                          </div>
                        </div>
                      )}

                      {mediaScanError ? (
                        <p className="text-[12px] text-rose-300">{mediaScanError}</p>
                      ) : null}

                      <input
                        ref={videoFileRef}
                        type="file"
                        accept="video/*,.mkv,.mp4,.avi,.mov,.webm,.m4v,.ts"
                        className="hidden"
                        onChange={(e) => {
                          handleScanMediaFiles(Array.from(e.target.files || []));
                          e.target.value = '';
                        }}
                      />
                      <input
                        ref={videoFolderRef}
                        type="file"
                        webkitdirectory=""
                        multiple
                        className="hidden"
                        onChange={(e) => {
                          handleScanMediaFiles(Array.from(e.target.files || []));
                          e.target.value = '';
                        }}
                      />
                    </div>
                  ) : bottomTab === 'html' ? (
                    <div className="space-y-3">
                      <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-white/[0.08] bg-[#191f2a] px-3 py-2">
                        <select
                          value={selectedHtmlProfileId}
                          onChange={(e) => {
                            const nextId = e.target.value;
                            setSelectedHtmlProfileId(nextId);
                            if (lastHtmlFiles.length > 0) {
                              handleParseLocalHtml(lastHtmlFiles, nextId);
                            }
                          }}
                          className="flex-1 min-w-[160px] rounded-md border border-white/[0.09] bg-[#191f2a] px-2.5 py-1 text-[11.5px] text-white focus:border-[#2997d5] focus:outline-none"
                        >
                          <option value="auto">
                            تشخیص خودکار سایت ({siteProfiles.length} الگو)
                          </option>
                          {siteProfiles.map((p) => (
                            <option key={p.id} value={p.id}>
                              {p.name}
                            </option>
                          ))}
                        </select>
                        <button
                          type="button"
                          onClick={onOpenSettings}
                          className="inline-flex items-center gap-1 rounded-md border border-white/[0.1] bg-white/[0.05] px-2.5 py-1 text-[11.5px] text-white/80 hover:bg-white/[0.1] whitespace-nowrap"
                        >
                          <Settings className="h-3 w-3 text-[#2997d5]" />
                          <span>آموزش سایت</span>
                        </button>
                      </div>

                      {!parsedCandidate ? (
                        <div
                          onDragOver={(e) => {
                            e.preventDefault();
                            setHtmlDragging(true);
                          }}
                          onDragLeave={() => setHtmlDragging(false)}
                          onDrop={async (e) => {
                            e.preventDefault();
                            setHtmlDragging(false);
                            const files = await collectFilesFromDataTransfer(e.dataTransfer);
                            await handleParseLocalHtml(files);
                          }}
                          className={`flex flex-col items-center justify-center rounded-xl border border-dashed p-5 text-center transition-colors ${
                            htmlDragging
                              ? 'border-[#2997d5] bg-[#2997d5]/10'
                              : 'border-white/[0.14] bg-[#191f2a]'
                          }`}
                        >
                          {htmlParsing ? (
                            <Loader2 className="h-6 w-6 animate-spin text-[#2997d5]" />
                          ) : (
                            <UploadCloud className="h-6 w-6 text-[#2997d5]" />
                          )}
                          <p className="mt-2 text-[12.5px] font-medium text-white">
                            فایل HTML یا پوشه دانلودشده صفحه همین فیلم را اینجا رها کنید
                          </p>
                          <div className="mt-3 flex flex-wrap justify-center gap-2">
                            <button
                              type="button"
                              onClick={() => htmlFileRef.current?.click()}
                              className="inline-flex items-center gap-1.5 rounded-lg bg-[#2997d5] px-3 py-1.5 text-[12px] font-medium text-white hover:bg-[#3aa8e4]"
                            >
                              <FileCode2 className="h-3.5 w-3.5" />
                              <span>انتخاب فایل HTML</span>
                            </button>
                            <button
                              type="button"
                              onClick={() => htmlFolderRef.current?.click()}
                              className="inline-flex items-center gap-1.5 rounded-lg border border-white/[0.1] bg-white/[0.05] px-3 py-1.5 text-[12px] text-white/85 hover:bg-white/[0.1]"
                            >
                              <FolderInput className="h-3.5 w-3.5" />
                              <span>انتخاب پوشه</span>
                            </button>
                          </div>
                        </div>
                      ) : (
                        <div className="rounded-xl border border-white/[0.1] bg-[#191f2a] p-3.5 space-y-3">
                          <div className="flex items-start gap-3">
                            <div className="h-16 w-12 shrink-0 overflow-hidden rounded-md border border-white/[0.08]">
                              <PosterImage
                                src={parsedCandidate.posterUrl}
                                title={parsedCandidate.title}
                                originalTitle={parsedCandidate.originalTitle}
                                year={parsedCandidate.year}
                                mediaType={parsedCandidate.mediaType}
                                className="h-full w-full"
                              />
                            </div>
                            <div className="flex-1 min-w-0">
                              <div className="flex items-center justify-between gap-2">
                                <p className="truncate text-[13px] font-semibold text-white">
                                  {parsedCandidate.title}
                                </p>
                                <button
                                  type="button"
                                  onClick={() => {
                                    setParsedCandidate(null);
                                    setLastHtmlFiles([]);
                                  }}
                                  className="text-white/40 hover:text-white"
                                >
                                  <X className="h-3.5 w-3.5" />
                                </button>
                              </div>
                              <p className="mt-0.5 text-[11.5px] text-white/55 truncate">
                                {parsedCandidate.matchedProfileName ? (
                                  <span className="text-[#2997d5]">
                                    {parsedCandidate.matchedProfileName} ·{' '}
                                  </span>
                                ) : null}
                                {parsedCandidate.mediaType === 'series'
                                  ? 'سریال'
                                  : parsedCandidate.mediaType === 'animation'
                                  ? 'انیمیشن'
                                  : 'فیلم'}
                                {parsedCandidate.director
                                  ? ` · کارگردان: ${parsedCandidate.director}`
                                  : ''}
                                {' · '}
                                {parsedCandidate.cast.length} بازیگر
                                {parsedCandidate.genres.length > 0
                                  ? ` · ${parsedCandidate.genres.slice(0, 3).join('، ')}`
                                  : ''}
                                {parsedCandidate.countries.length > 0
                                  ? ` · ${parsedCandidate.countries.join('، ')}`
                                  : ''}
                                {parsedCandidate.seasons.length > 0
                                  ? ` · ${parsedCandidate.seasons
                                      .map((s) => `فصل ${s.seasonNumber}: ${s.episodeCount} قسمت`)
                                      .join('، ')}`
                                  : ''}
                              </p>
                              {parsedCandidate.sourceHtmlName ? (
                                <p className="font-latin mt-0.5 text-[11px] text-white/35 truncate" dir="ltr">
                                  {parsedCandidate.sourceHtmlName}
                                </p>
                              ) : null}
                            </div>
                          </div>

                          <div className="flex flex-wrap items-center gap-2">
                            <button
                              type="button"
                              onClick={() => handleApplyParsedHtml(true)}
                              className="inline-flex items-center gap-1.5 rounded-lg bg-[#2997d5] px-3 py-1.5 text-[12px] font-medium text-white hover:bg-[#3aa8e4]"
                            >
                              <Check className="h-3.5 w-3.5" />
                              <span>تکمیل موارد خالی از HTML</span>
                            </button>
                            <button
                              type="button"
                              onClick={() => handleApplyParsedHtml(false)}
                              className="inline-flex items-center gap-1.5 rounded-lg border border-white/[0.1] bg-white/[0.05] px-3 py-1.5 text-[12px] text-white/85 hover:bg-white/[0.1]"
                            >
                              <RefreshCw className="h-3.5 w-3.5" />
                              <span>جایگزینی کامل از HTML</span>
                            </button>
                          </div>
                        </div>
                      )}

                      {htmlError ? <p className="text-[12px] text-rose-300">{htmlError}</p> : null}

                      <input
                        ref={htmlFileRef}
                        type="file"
                        accept=".html,.htm"
                        className="hidden"
                        onChange={(e) => {
                          handleParseLocalHtml(Array.from(e.target.files || []));
                          e.target.value = '';
                        }}
                      />
                      <input
                        ref={htmlFolderRef}
                        type="file"
                        webkitdirectory=""
                        multiple
                        className="hidden"
                        onChange={(e) => {
                          handleParseLocalHtml(Array.from(e.target.files || []));
                          e.target.value = '';
                        }}
                      />
                    </div>
                  ) : (
                    <div className="space-y-3">
                      <div>
                        <label className="block text-[11.5px] text-white/50 mb-1">
                          نام پوشه یا فایل دانلودی خام
                        </label>
                        <input
                          type="text"
                          dir="ltr"
                          value={rawFolderInput}
                          onChange={(e) => setRawFolderInput(e.target.value)}
                          placeholder="Dune.Part.Two.2024.1080p.WEB-DL.x264"
                          className="font-latin w-full rounded-lg border border-white/[0.1] bg-[#181a21] px-3 py-1.5 text-[12px] text-white focus:border-[#2997d5] focus:outline-none"
                        />
                      </div>

                      <div className="flex items-center justify-between gap-2 rounded-lg border border-white/[0.07] bg-[#191f2a] px-3 py-2">
                        <div className="min-w-0">
                          <p className="text-[11px] text-white/40">تشخیص هوشمند عنوان و سال:</p>
                          <p className="font-latin text-[12.5px] font-medium text-white truncate" dir="ltr">
                            {cleanedFolderPreview.title}
                            {cleanedFolderPreview.year ? ` (${cleanedFolderPreview.year})` : ''}
                          </p>
                        </div>
                        <button
                          type="button"
                          onClick={() => {
                            handlePatch({
                              originalTitle: cleanedFolderPreview.title,
                              title: !activeItem.title.trim()
                                ? cleanedFolderPreview.title
                                : activeItem.title,
                              year: cleanedFolderPreview.year ?? activeItem.year,
                              folderName: rawFolderInput.trim(),
                            });
                            setTmdbQuery(cleanedFolderPreview.title);
                          }}
                          className="shrink-0 rounded-lg bg-[#2997d5] px-3 py-1.5 text-[11.5px] font-medium text-white hover:bg-[#3aa8e4]"
                        >
                          اعمال نام و سال
                        </button>
                      </div>

                      <div className="flex items-center justify-between gap-2 rounded-lg border border-white/[0.07] bg-[#191f2a] px-3 py-2">
                        <div className="min-w-0">
                          <p className="text-[11px] text-white/40">نام استاندارد برای پوشه نهایی:</p>
                          <p className="font-latin text-[12px] text-white/85 truncate" dir="ltr">
                            {standardizedFolderName}
                          </p>
                        </div>
                        <button
                          type="button"
                          onClick={async () => {
                            try {
                              await navigator.clipboard.writeText(standardizedFolderName);
                              setCopiedFolder(true);
                              setTimeout(() => setCopiedFolder(false), 1600);
                            } catch {
                              // Ignore clipboard error
                            }
                          }}
                          className="shrink-0 rounded-lg border border-white/[0.1] bg-white/[0.05] px-2.5 py-1 text-[11.5px] text-white/80 hover:bg-white/[0.1] inline-flex items-center gap-1"
                        >
                          {copiedFolder ? (
                            <Check className="h-3.5 w-3.5 text-emerald-400" />
                          ) : (
                            <Copy className="h-3.5 w-3.5" />
                          )}
                          <span>کپی</span>
                        </button>
                      </div>
                    </div>
                  )}
                </div>
              ) : null}
            </section>
          </div>

          {/* LEFT SIDE (Second in RTL grid): Collapsible Manual Data Entry Form */}
          <section
            className={`${leftColSpan} flex flex-col min-h-0 overflow-hidden rounded-2xl border border-white/[0.08] bg-[#12141a] transition-all duration-200 mac-ease`}
          >
            {leftPaneCollapsed ? (
              <div className="flex h-full flex-row lg:flex-col items-center justify-between p-3 bg-[#151820]">
                <button
                  type="button"
                  onClick={() => setLeftPaneCollapsed(false)}
                  title="باز کردن پنل ورود دستی"
                  className="rounded-lg p-2 text-white/70 hover:bg-white/[0.08] hover:text-white"
                >
                  <PanelLeftOpen className="h-4 w-4" />
                </button>
                <span className="text-[12px] font-medium text-white/55 lg:[writing-mode:vertical-rl] lg:rotate-180 select-none">
                  دیتاهای فیلم و ورود دستی
                </span>
                <span className="w-4" />
              </div>
            ) : (
              <>
                <div className="flex items-center justify-between border-b border-white/[0.07] px-5 py-2.5 bg-[#151820]">
                  <div className="flex items-center gap-2.5 min-w-0">
                    <button
                      type="button"
                      onClick={() => setLeftPaneCollapsed(true)}
                      title="جمع کردن پنل ورود دستی"
                      className="rounded-md p-1 text-white/50 hover:bg-white/[0.08] hover:text-white transition-colors"
                    >
                      <PanelLeftClose className="h-4 w-4" />
                    </button>
                    <div className="min-w-0">
                      <h2 className="text-[13.5px] font-semibold text-white truncate">
                        دیتاهای فیلم و ورود دستی
                      </h2>
                    </div>
                  </div>

                  {mode === 'incomplete' && queueItems.length > 1 ? (
                    <button
                      type="button"
                      onClick={() => handleStepQueue('next')}
                      className="inline-flex items-center gap-1.5 rounded-lg bg-[#2997d5] px-3 py-1.5 text-[12px] font-medium text-white hover:bg-[#3aa8e4] whitespace-nowrap"
                    >
                      <span>مورد بعدی</span>
                      <ArrowLeft className="h-3.5 w-3.5" />
                    </button>
                  ) : mode === 'add' ? (
                    <button
                      type="button"
                      onClick={() => handleSaveNewItem(false)}
                      className="inline-flex items-center gap-1.5 rounded-lg bg-[#2997d5] px-3 py-1.5 text-[12px] font-medium text-white hover:bg-[#3aa8e4] whitespace-nowrap"
                    >
                      <Check className="h-3.5 w-3.5" />
                      <span>ثبت در آرشیو</span>
                    </button>
                  ) : null}
                </div>

                <div className="flex-1 overflow-y-auto p-5 space-y-4">
                  {/* Type + Notes & Per-Season Episode Editor */}
                  <div className="space-y-3">
                    <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                      <div>
                        <label className="block text-[11.5px] text-white/50 mb-1">نوع اثر</label>
                        <div className="grid grid-cols-3 gap-1 rounded-lg bg-[#181a21] p-1 border border-white/[0.07]">
                          {(['movie', 'series', 'animation'] as MediaType[]).map((t) => (
                            <button
                              key={t}
                              type="button"
                              onClick={() =>
                                handlePatch({
                                  mediaType: t,
                                  animationFormat:
                                    t === 'animation'
                                      ? activeItem.animationFormat || 'movie'
                                      : undefined,
                                })
                              }
                              className={`rounded-md py-1.5 text-[12px] font-medium transition-colors whitespace-nowrap ${
                                activeItem.mediaType === t
                                  ? 'bg-[#2a2e39] text-white'
                                  : 'text-white/50 hover:text-white/85'
                              }`}
                            >
                              {t === 'movie' ? 'فیلم' : t === 'series' ? 'سریال' : 'انیمیشن'}
                            </button>
                          ))}
                        </div>
                      </div>

                      <div>
                        <label className="block text-[11.5px] text-white/50 mb-1">یادداشت مرتب‌سازی</label>
                        <input
                          type="text"
                          value={activeItem.notes || ''}
                          onChange={(e) => handlePatch({ notes: e.target.value })}
                          placeholder="کیفیت فایل، زیرنویس..."
                          className="w-full rounded-lg border border-white/[0.1] bg-[#181a21] px-3 py-1.5 text-[12.5px] text-white focus:border-[#2997d5] focus:outline-none"
                        />
                      </div>
                    </div>

                    {activeItem.mediaType === 'animation' ? (
                      <div>
                        <label className="block text-[11.5px] text-white/50 mb-1">
                          ساختار انیمیشن (سینمایی یا سریالی)
                        </label>
                        <div className="grid grid-cols-2 gap-1 rounded-lg bg-[#181a21] p-1 border border-white/[0.07]">
                          {(
                            [
                              { id: 'movie', label: 'انیمیشن سینمایی' },
                              { id: 'series', label: 'انیمیشن سریالی' },
                            ] as Array<{ id: AnimationFormat; label: string }>
                          ).map((opt) => {
                            const currentFmt: AnimationFormat =
                              activeItem.animationFormat ||
                              (activeItem.seasons && activeItem.seasons.length > 0
                                ? 'series'
                                : 'movie');
                            return (
                              <button
                                key={opt.id}
                                type="button"
                                onClick={() =>
                                  handlePatch({
                                    animationFormat: opt.id,
                                    seasons:
                                      opt.id === 'series'
                                        ? activeItem.seasons && activeItem.seasons.length > 0
                                          ? activeItem.seasons
                                          : [{ seasonNumber: 1, episodeCount: 0 }]
                                        : [],
                                    seasonsCount:
                                      opt.id === 'series' ? activeItem.seasonsCount || 1 : null,
                                    episodesCount:
                                      opt.id === 'series'
                                        ? activeItem.episodesCount ?? null
                                        : null,
                                  })
                                }
                                className={`rounded-md py-1.5 text-[12px] font-medium transition-colors whitespace-nowrap ${
                                  currentFmt === opt.id
                                    ? 'bg-[#2997d5] text-white'
                                    : 'text-white/55 hover:text-white'
                                }`}
                              >
                                {opt.label}
                              </button>
                            );
                          })}
                        </div>
                      </div>
                    ) : null}

                    {activeItem.mediaType === 'series' ||
                    (activeItem.mediaType === 'animation' &&
                      (activeItem.animationFormat === 'series' ||
                        (activeItem.seasons && activeItem.seasons.length > 0) ||
                        Boolean(activeItem.seasonsCount))) ? (
                      <SeasonEpisodesEditor
                        seasons={activeItem.seasons}
                        seasonsCount={activeItem.seasonsCount}
                        episodesCount={activeItem.episodesCount}
                        onChange={({ seasons, seasonsCount, episodesCount }) =>
                          handlePatch({
                            animationFormat:
                              activeItem.mediaType === 'animation'
                                ? 'series'
                                : activeItem.animationFormat,
                            seasons,
                            seasonsCount,
                            episodesCount,
                          })
                        }
                      />
                    ) : null}
                  </div>

                  {/* Titles */}
                  <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                    <div>
                      <label className="block text-[11.5px] text-white/50 mb-1">عنوان فارسی</label>
                      <input
                        type="text"
                        value={activeItem.title}
                        onChange={(e) => handlePatch({ title: e.target.value })}
                        placeholder="نام فیلم یا سریال..."
                        className="w-full rounded-lg border border-white/[0.1] bg-[#181a21] px-3 py-2 text-[13px] text-white focus:border-[#2997d5] focus:outline-none"
                      />
                    </div>
                    <div>
                      <label className="block text-[11.5px] text-white/50 mb-1">نام انگلیسی (Original)</label>
                      <input
                        type="text"
                        dir="ltr"
                        value={activeItem.originalTitle || ''}
                        onChange={(e) => handlePatch({ originalTitle: e.target.value })}
                        placeholder="Original Title"
                        className="font-latin w-full rounded-lg border border-white/[0.1] bg-[#181a21] px-3 py-2 text-[13px] text-white focus:border-[#2997d5] focus:outline-none"
                      />
                    </div>
                  </div>

                  {/* Numeric Metadata */}
                  <div className="grid grid-cols-3 gap-3">
                    <div>
                      <label className="block text-[11.5px] text-white/50 mb-1">سال انتشار</label>
                      <input
                        type="number"
                        dir="ltr"
                        value={activeItem.year ?? ''}
                        onChange={(e) =>
                          handlePatch({
                            year: e.target.value ? Number(e.target.value) : null,
                          })
                        }
                        placeholder="2024"
                        className="font-mono-num w-full rounded-lg border border-white/[0.1] bg-[#181a21] px-3 py-2 text-[13px] text-white focus:border-[#2997d5] focus:outline-none"
                      />
                      {yearWarning(activeItem.year) ? (
                        <p className="mt-1 text-[11px] leading-relaxed text-amber-300/85">
                          {yearWarning(activeItem.year)}
                        </p>
                      ) : null}
                    </div>
                    <div>
                      <label className="block text-[11.5px] text-white/50 mb-1">امتیاز (از ۱۰)</label>
                      <input
                        type="number"
                        step="0.1"
                        min="0"
                        max="10"
                        dir="ltr"
                        value={activeItem.rating || ''}
                        onChange={(e) =>
                          handlePatch({ rating: Number(e.target.value) || 0 })
                        }
                        placeholder="8.5"
                        className="font-mono-num w-full rounded-lg border border-white/[0.1] bg-[#181a21] px-3 py-2 text-[13px] text-white focus:border-[#2997d5] focus:outline-none"
                      />
                    </div>
                    <div>
                      <label className="block text-[11.5px] text-white/50 mb-1">مدت (دقیقه)</label>
                      <input
                        type="number"
                        dir="ltr"
                        value={activeItem.runtime ?? ''}
                        onChange={(e) =>
                          handlePatch({
                            runtime: e.target.value ? Number(e.target.value) : null,
                          })
                        }
                        placeholder="120"
                        className="font-mono-num w-full rounded-lg border border-white/[0.1] bg-[#181a21] px-3 py-2 text-[13px] text-white focus:border-[#2997d5] focus:outline-none"
                      />
                    </div>
                  </div>

                  {/* Director & Poster */}
                  <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                    <div>
                      <label className="block text-[11.5px] text-white/50 mb-1">کارگردان / خالق</label>
                      <input
                        type="text"
                        value={activeItem.director}
                        onChange={(e) => handlePatch({ director: e.target.value })}
                        placeholder="نام کارگردان..."
                        className="w-full rounded-lg border border-white/[0.1] bg-[#181a21] px-3 py-2 text-[13px] text-white focus:border-[#2997d5] focus:outline-none"
                      />
                    </div>

                    <div>
                      <label className="block text-[11.5px] text-white/50 mb-1">پوستر (لینک یا آپلود فایل)</label>
                      <div className="flex items-center gap-2">
                        <input
                          type="text"
                          dir="ltr"
                          value={activeItem.posterUrl}
                          onChange={(e) => handlePatch({ posterUrl: e.target.value })}
                          placeholder="https://..."
                          className="font-latin flex-1 rounded-lg border border-white/[0.1] bg-[#181a21] px-3 py-2 text-[12.5px] text-white focus:border-[#2997d5] focus:outline-none"
                        />
                        <button
                          type="button"
                          onClick={() => posterFileRef.current?.click()}
                          title="آپلود تصویر پوستر از سیستم"
                          className="shrink-0 rounded-lg border border-white/[0.1] bg-white/[0.06] p-2 text-white/85 hover:bg-white/[0.12]"
                        >
                          <ImagePlus className="h-4 w-4 text-[#2997d5]" />
                        </button>
                      </div>
                    </div>
                  </div>

                  {/* Trailer URL */}
                  <div>
                    <div className="flex items-center justify-between mb-1">
                      <label className="text-[11.5px] text-white/50">
                        لینک تریلر (یوتیوب، آپارات، Vimeo یا فایل ویدیو)
                      </label>
                      {parsedTrailer ? (
                        <button
                          type="button"
                          onClick={() => {
                            setTopRightCollapsed(false);
                            setPreviewTrailerActive(true);
                          }}
                          className="text-[11.5px] text-[#2997d5] hover:underline"
                        >
                          پخش در پیش‌نمایش
                        </button>
                      ) : null}
                    </div>
                    <input
                      type="text"
                      dir="ltr"
                      value={activeItem.trailerUrl}
                      onChange={(e) => handlePatch({ trailerUrl: e.target.value })}
                      placeholder="https://www.youtube.com/watch?v=..."
                      className="font-latin w-full rounded-lg border border-white/[0.1] bg-[#181a21] px-3 py-2 text-[12.5px] text-white focus:border-[#2997d5] focus:outline-none"
                    />
                  </div>

                  {/* Genres */}
                  <div className="space-y-2">
                    <label className="block text-[11.5px] text-white/50">
                      ژانرها (با ویرگول «،» جدا کنید یا از گزینه‌های زیر انتخاب کنید)
                    </label>
                    <input
                      type="text"
                      value={genresInput}
                      onChange={(e) => handleGenresTextChange(e.target.value)}
                      placeholder="درام، علمی-تخیلی، معمایی"
                      className="w-full rounded-lg border border-white/[0.1] bg-[#181a21] px-3 py-2 text-[13px] text-white focus:border-[#2997d5] focus:outline-none"
                    />
                    {availableGenres.length > 0 ? (
                      <div className="flex flex-wrap gap-1.5">
                        {availableGenres.slice(0, 10).map((g) => {
                          const active = activeItem.genres.includes(g);
                          return (
                            <button
                              key={g}
                              type="button"
                              onClick={() => handleToggleQuickGenre(g)}
                              className={`rounded-md px-2 py-0.5 text-[11.5px] transition-colors border ${
                                active
                                  ? 'border-[#2997d5]/60 bg-[#2997d5]/20 text-white'
                                  : 'border-white/[0.08] bg-[#191f2a] text-white/55 hover:text-white'
                              }`}
                            >
                              {g}
                            </button>
                          );
                        })}
                      </div>
                    ) : null}
                  </div>

                  {/* Countries (Multi-Country Support) */}
                  <div className="space-y-2">
                    <label className="block text-[11.5px] text-white/50">
                      کشورها (چند کشور را با ویرگول «،» جدا کنید یا از گزینه‌ها انتخاب کنید)
                    </label>
                    <input
                      type="text"
                      value={countriesInput}
                      onChange={(e) => handleCountriesTextChange(e.target.value)}
                      placeholder="آمریکا، بریتانیا، فرانسه"
                      className="w-full rounded-lg border border-white/[0.1] bg-[#181a21] px-3 py-2 text-[13px] text-white focus:border-[#2997d5] focus:outline-none"
                    />
                    {availableCountries.length > 0 ? (
                      <div className="flex flex-wrap gap-1.5">
                        {availableCountries.slice(0, 12).map((country) => {
                          const active = (activeItem.countries || []).includes(country);
                          return (
                            <button
                              key={country}
                              type="button"
                              onClick={() => handleToggleQuickCountry(country)}
                              className={`rounded-md px-2 py-0.5 text-[11.5px] transition-colors border ${
                                active
                                  ? 'border-[#2997d5]/60 bg-[#2997d5]/20 text-white'
                                  : 'border-white/[0.08] bg-[#191f2a] text-white/55 hover:text-white'
                              }`}
                            >
                              {country}
                            </button>
                          );
                        })}
                      </div>
                    ) : null}
                  </div>

                  {/* Cast Editor */}
                  <div className="space-y-2">
                    <div className="flex items-center justify-between">
                      <label className="text-[11.5px] text-white/50">
                        بازیگران (<span className="font-mono-num">{activeItem.cast.length}</span>)
                      </label>
                      <button
                        type="button"
                        onClick={() => setShowBulkCast((v) => !v)}
                        className="text-[11.5px] text-[#2997d5] hover:underline"
                      >
                        {showBulkCast ? 'بستن ورود گروهی' : 'ورود گروهی با ویرگول'}
                      </button>
                    </div>

                    {showBulkCast ? (
                      <div className="flex gap-2">
                        <input
                          type="text"
                          value={bulkCastInput}
                          onChange={(e) => setBulkCastInput(e.target.value)}
                          placeholder="نام بازیگران را با ویرگول جدا کنید..."
                          className="flex-1 rounded-lg border border-white/[0.1] bg-[#181a21] px-3 py-1.5 text-[12.5px] text-white focus:border-[#2997d5] focus:outline-none"
                        />
                        <button
                          type="button"
                          onClick={handleApplyBulkCast}
                          className="rounded-lg bg-[#2997d5] px-3 py-1.5 text-[12px] font-medium text-white"
                        >
                          افزودن
                        </button>
                      </div>
                    ) : (
                      <div className="flex gap-2">
                        <input
                          type="text"
                          list="known-actors-datalist"
                          value={newActorName}
                          onChange={(e) => setNewActorName(e.target.value)}
                          onKeyDown={(e) => {
                            if (e.key === 'Enter') {
                              e.preventDefault();
                              handleAddActor();
                            }
                          }}
                          placeholder="نام بازیگر"
                          className="flex-1 rounded-lg border border-white/[0.1] bg-[#181a21] px-3 py-1.5 text-[12.5px] text-white focus:border-[#2997d5] focus:outline-none"
                        />
                        <datalist id="known-actors-datalist">
                          {actors.map((a) => (
                            <option key={a.id} value={a.name} />
                          ))}
                        </datalist>
                        <input
                          type="text"
                          value={newActorRole}
                          onChange={(e) => setNewActorRole(e.target.value)}
                          onKeyDown={(e) => {
                            if (e.key === 'Enter') {
                              e.preventDefault();
                              handleAddActor();
                            }
                          }}
                          placeholder="نقش (اختیاری)"
                          className="w-32 rounded-lg border border-white/[0.1] bg-[#181a21] px-3 py-1.5 text-[12.5px] text-white focus:border-[#2997d5] focus:outline-none"
                        />
                        <button
                          type="button"
                          onClick={handleAddActor}
                          className="rounded-lg border border-white/[0.1] bg-white/[0.06] px-3 py-1.5 text-white hover:bg-white/[0.12]"
                          title="افزودن بازیگر"
                        >
                          <UserPlus className="h-4 w-4" />
                        </button>
                      </div>
                    )}

                    {activeItem.cast.length > 0 ? (
                      <div className="max-h-40 overflow-y-auto divide-y divide-white/[0.06] rounded-lg border border-white/[0.08] bg-[#191f2a]">
                        {activeItem.cast.map((actor, idx) => (
                          <div
                            key={`${actor.name}-${idx}`}
                            className="flex items-center justify-between gap-2 px-3 py-1.5 text-[12.5px]"
                          >
                            <div className="min-w-0 truncate">
                              <span className="text-white/90">{actor.name}</span>
                              {actor.character ? (
                                <span className="text-white/40"> · {actor.character}</span>
                              ) : null}
                            </div>
                            <div className="flex items-center gap-0.5 shrink-0">
                              <button
                                type="button"
                                disabled={idx === 0}
                                onClick={() => handleMoveCastMember(idx, 'up')}
                                title="انتقال به بالا"
                                className="p-1 text-white/35 hover:text-white disabled:opacity-20"
                              >
                                <ArrowUp className="h-3.5 w-3.5" />
                              </button>
                              <button
                                type="button"
                                disabled={idx === activeItem.cast.length - 1}
                                onClick={() => handleMoveCastMember(idx, 'down')}
                                title="انتقال به پایین"
                                className="p-1 text-white/35 hover:text-white disabled:opacity-20"
                              >
                                <ArrowDown className="h-3.5 w-3.5" />
                              </button>
                              <button
                                type="button"
                                onClick={() =>
                                  handlePatch({
                                    cast: activeItem.cast.filter((_, i) => i !== idx),
                                  })
                                }
                                className="p-1 text-white/40 hover:text-rose-400"
                              >
                                <X className="h-3.5 w-3.5" />
                              </button>
                            </div>
                          </div>
                        ))}
                      </div>
                    ) : null}
                  </div>

                  {/* Overview & Folder Name */}
                  <div>
                    <label className="block text-[11.5px] text-white/50 mb-1">خلاصه داستان</label>
                    <textarea
                      rows={3}
                      value={activeItem.overview}
                      onChange={(e) => handlePatch({ overview: e.target.value })}
                      placeholder="خلاصه داستان فیلم یا سریال..."
                      className="w-full rounded-lg border border-white/[0.1] bg-[#181a21] px-3 py-2 text-[12.5px] leading-relaxed text-white focus:border-[#2997d5] focus:outline-none"
                    />
                  </div>

                  <div>
                    <label className="block text-[11.5px] text-white/50 mb-1">نام پوشه روی سیستم</label>
                    <input
                      type="text"
                      dir="ltr"
                      value={activeItem.folderName || ''}
                      onChange={(e) => handlePatch({ folderName: e.target.value })}
                      placeholder="Movie.Name.2024.1080p"
                      className="font-latin w-full rounded-lg border border-white/[0.1] bg-[#181a21] px-3 py-2 text-[12.5px] text-white focus:border-[#2997d5] focus:outline-none"
                    />
                  </div>

                  {/* Smart Drive Routing & Physical Move Card */}
                  {drives.length > 0 ? (
                    (() => {
                      const plan = computeRoutingPlan(activeItem, drives);
                      const sessionFiles = getItemSessionFiles(activeItem.id);
                      const driveConnected = plan.drive
                        ? Boolean(getConnectedDriveHandle(plan.drive.id))
                        : false;

                      return (
                        <div className="rounded-xl border border-white/[0.08] bg-[#191f2a] p-3.5 space-y-2.5">
                          <div className="flex flex-wrap items-center justify-between gap-2">
                            <div className="flex items-center gap-2">
                              <HardDrive className="h-4 w-4 text-[#2997d5]" />
                              <span className="text-[12px] font-semibold text-white">
                                مسیریابی هوشمند روی هاردها
                              </span>
                            </div>
                            <span className="text-[11px] text-white/50">
                              دسته: {getCategoryLabelFa(plan.categoryKey)}
                            </span>
                          </div>

                          <div className="flex flex-wrap items-center gap-2">
                            <select
                              value={activeItem.driveId || ''}
                              onChange={(e) => {
                                const nextDriveId = e.target.value || null;
                                const nextPlan = computeRoutingPlan(
                                  { ...activeItem, driveId: nextDriveId },
                                  drives
                                );
                                handlePatch({
                                  driveId: nextDriveId,
                                  targetFolderPath: nextPlan.fullDisplayPath,
                                });
                              }}
                              className="flex-1 min-w-[180px] rounded-lg border border-white/[0.1] bg-[#191f2a] px-2.5 py-1.5 text-[12px] text-white focus:border-[#2997d5] focus:outline-none"
                            >
                              <option value="">
                                انتخاب خودکار ({plan.drive?.name || 'پیش‌فرض'})
                              </option>
                              {drives.map((d) => (
                                <option key={d.id} value={d.id}>
                                  {d.name}
                                </option>
                              ))}
                            </select>

                            <button
                              type="button"
                              onClick={() => onSwitchMode('drives')}
                              className="rounded-lg border border-white/[0.1] bg-white/[0.05] px-2.5 py-1.5 text-[11.5px] text-white/80 hover:bg-white/[0.1] whitespace-nowrap"
                            >
                              مدیریت هاردها
                            </button>
                          </div>

                          <div className="rounded-lg border border-white/[0.06] bg-[#191f2a] px-3 py-2 space-y-0.5">
                            <p className="text-[10.5px] text-white/40">{plan.reason}</p>
                            <p className="font-latin text-[11.5px] text-white/85 truncate" dir="ltr">
                              {plan.fullDisplayPath}
                            </p>
                          </div>

                          <div className="flex flex-wrap items-center justify-between gap-2">
                            <span className="text-[11px] text-white/50">
                              {activeItem.mediaFiles?.primaryFileName
                                ? `${activeItem.mediaFiles.primaryFileName} (${formatFileSize(
                                    activeItem.mediaFiles.totalSizeBytes
                                  )})`
                                : 'فایل ویدیویی از تب «فایل و پوشه ویدیو» انتخاب نشده'}
                            </span>

                            <div className="flex items-center gap-1.5">
                              {(sessionFiles.length > 0 ||
                                (isDesktop() && Boolean(activeItem.mediaFiles?.sourcePathHint))) &&
                              (driveConnected || isDesktop()) ? (
                                <button
                                  type="button"
                                  disabled={driveMoving}
                                  onClick={async () => {
                                    setDriveMoving(true);
                                    // نسخه دسکتاپ: انتقال واقعی از صف پایدار موتور انتقال
                                    // انجام می‌شود؛ وضعیت «منتقل‌شده» فقط پس از ثبت نهایی
                                    // موفق Backend تغییر می‌کند.
                                    if (isDesktop() && plan.drive) {
                                      try {
                                        const job = await enqueueTransferJob({
                                          mediaId: activeItem.id,
                                          driveId: plan.drive.id,
                                          deleteSource: true,
                                          sourcePath:
                                            activeItem.sourcePath ??
                                            activeItem.mediaFiles?.sourcePathHint ??
                                            null,
                                          priority: 0,
                                        });
                                        await startTransferQueue();
                                        setDriveMoveStatus(
                                          `این اثر برای انتقال واقعی به صف ثبت شد (${job.filesTotal} فایل، ${formatFileSize(
                                            job.totalBytes
                                          )}). پیشرفت و کنترل‌ها در «صف واقعی انتقال» است؛ حذف مبدأ فقط پس از تأیید کامل انجام می‌شود.`
                                        );
                                      } catch (error) {
                                        setDriveMoveStatus(
                                          error instanceof Error
                                            ? error.message
                                            : 'افزودن کار به صف انتقال ناموفق بود.'
                                        );
                                      } finally {
                                        setDriveMoving(false);
                                      }
                                      return;
                                    }
                                    const res = await executeBrowserDriveTransfer({
                                      item: activeItem,
                                      plan,
                                      files: sessionFiles,
                                      deleteFromSource: true,
                                    });
                                    setDriveMoving(false);
                                    setDriveMoveStatus(res.message);
                                    if (res.ok) {
                                      const destinationPath =
                                        res.destinationPath || plan.fullDisplayPath;
                                      handlePatch({
                                        driveId: plan.drive?.id ?? activeItem.driveId,
                                        targetFolderPath: destinationPath,
                                        organizationStatus: 'moved',
                                        seasons: activeItem.seasons?.map((season) => {
                                          const moved = res.seasonFolderPaths?.find(
                                            (entry) =>
                                              entry.seasonNumber === season.seasonNumber
                                          );
                                          return moved?.folderPath
                                            ? { ...season, folderPath: moved.folderPath }
                                            : season;
                                        }),
                                        mediaFiles: {
                                          ...activeItem.mediaFiles,
                                          sourcePathHint: undefined,
                                          primaryFilePath: activeItem.mediaFiles?.primaryFileName
                                            ? `${destinationPath}${
                                                destinationPath.includes('\\') ? '\\' : '/'
                                              }${activeItem.mediaFiles.primaryFileName}`
                                            : activeItem.mediaFiles?.primaryFilePath,
                                          posterPath:
                                            res.posterPath ?? activeItem.mediaFiles?.posterPath,
                                          trailerPath:
                                            res.trailerPath ?? activeItem.mediaFiles?.trailerPath,
                                          metadataPath:
                                            res.metadataPath ??
                                            activeItem.mediaFiles?.metadataPath,
                                        },
                                      });
                                    }
                                  }}
                                  className="inline-flex items-center gap-1 rounded-lg bg-[#2997d5] px-2.5 py-1 text-[11.5px] font-medium text-white hover:bg-[#3aa8e4] disabled:opacity-50"
                                >
                                  {driveMoving ? (
                                    <Loader2 className="h-3 w-3 animate-spin" />
                                  ) : (
                                    <Play className="h-3 w-3 fill-current" />
                                  )}
                                  <span>انتقال به هارد</span>
                                </button>
                              ) : (
                                <button
                                  type="button"
                                  onClick={() => {
                                    setBottomRightCollapsed(false);
                                    setBottomTab('media');
                                  }}
                                  className="rounded-lg border border-white/[0.1] bg-white/[0.05] px-2.5 py-1 text-[11px] text-white/80 hover:bg-white/[0.1]"
                                >
                                  انتخاب فایل ویدیو
                                </button>
                              )}
                            </div>
                          </div>

                          {driveMoveStatus ? (
                            <p className="text-[11.5px] text-emerald-400">{driveMoveStatus}</p>
                          ) : null}
                        </div>
                      );
                    })()
                  ) : null}
                </div>
              </>
            )}

            <input
              ref={posterFileRef}
              type="file"
              accept="image/*"
              className="hidden"
              onChange={(e) => {
                handlePosterUpload(e.target.files?.[0]);
                e.target.value = '';
              }}
            />
          </section>
        </div>
      )}
    </div>
  );
}
