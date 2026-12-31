import type {
  MediaItem,
  TmdbDetailsResult,
  TmdbPersonResult,
  TmdbSearchResult,
} from '../../types/media';
import { invokeCommand, isDesktop, listenDesktopEvent, toDisplayError } from './tauri';
import type {
  AppBuildInfo,
  CatalogBackupResult,
  DataManagerStatus,
  CatalogMatch,
  CatalogImportResult,
  CatalogImportLink,
  DownloadQueueItem,
  SiteProxySettings,
  CatalogPeopleMerge,
  CatalogPerson,
  CatalogStatus,
  CatalogStorageReport,
  CatalogErrorsResult,
  CatalogSyncResult,
  ScraperPluginsResult,
  F2mCaptcha,
  F2mImportResult,
  F2mItem,
  F2mItemDetail,
  F2mProgress,
  F2mRunStart,
  F2mStatus,
  BridgeStatus,
  ExtensionCapture,
  ExtensionQueueItem,
  ExtractorScript,
  InboxFolder,
  InboxScanReport,
  InboxTransferRequest,
  InboxTransferResult,
  MediaEnrichment,
  OrganizerBatchFile,
  OrganizerBatchIdentifyResult,
  OrganizerCatalogInfo,
  OrganizerCatalogSearchRequest,
  OrganizerCatalogSearchResult,
  OrganizerIdentifiedTitle,
  OrganizerIdentifyRequest,
  OrganizerIdentifyResult,
  OrganizerScanProgress,
  LibraryScanRequest,
  LibraryScanRun,
  LibraryScanRoot,
  LibraryScanStatus,
  LibraryScanFile,
  LibraryHealthConfirmPathRequest,
  LibraryHealthRecord,
  LibraryHealthRecordDetail,
  LibraryHealthRun,
  LibraryHealthStartRequest,
  LibraryHealthStatus,
  TrashBulkResult,
  TrashItem,
  OrganizerScanResult,
  ParsedHtmlPayload,
  PathStatus,
  ProxySettingsView,
  ProxyStatus,
  TmdbStatus,
  TrailerResult,
  YtDlpStatus,
} from './types';

async function getJson<T>(url: string): Promise<T> {
  const response = await fetch(url);
  const data: unknown = await response.json().catch(() => ({}));
  if (!response.ok) {
    const message =
      (data as { message?: string } | null)?.message ||
      'ارتباط با سرور TMDB ناموفق بود.';
    throw new Error(message);
  }
  return data as T;
}

export async function getTmdbStatus(): Promise<TmdbStatus> {
  try {
    if (isDesktop()) {
      return await invokeCommand<TmdbStatus>('tmdb_status');
    }
    return await getJson<TmdbStatus>('/api/tmdb/status');
  } catch {
    return { configured: false };
  }
}

export async function searchTmdb(params: {
  query: string;
  type?: string;
  year?: string;
  language?: string;
}): Promise<{ results: TmdbSearchResult[] }> {
  const type = params.type || 'multi';
  const language = params.language || 'fa-IR';

  try {
    if (isDesktop()) {
      return await invokeCommand<{ results: TmdbSearchResult[] }>('tmdb_search', {
        query: params.query,
        mediaType: type,
        year: params.year ?? '',
        language,
      });
    }

    const search = new URLSearchParams({ query: params.query, type, language });
    if (params.year) search.set('year', params.year);
    return await getJson<{ results: TmdbSearchResult[] }>(
      `/api/tmdb/search?${search.toString()}`
    );
  } catch (error) {
    throw new Error(toDisplayError(error, 'خطا در جستجوی TMDB.'));
  }
}

export async function fetchTmdbDetails(
  mediaType: string,
  tmdbId: number
): Promise<TmdbDetailsResult> {
  try {
    if (isDesktop()) {
      return await invokeCommand<TmdbDetailsResult>('tmdb_details', {
        mediaType,
        tmdbId,
      });
    }
    return await getJson<TmdbDetailsResult>(
      `/api/tmdb/details/${mediaType}/${tmdbId}`
    );
  } catch (error) {
    throw new Error(toDisplayError(error, 'خطا در دریافت جزئیات از TMDB.'));
  }
}

export async function searchTmdbPerson(
  query: string
): Promise<{ results: TmdbPersonResult[] }> {
  try {
    if (isDesktop()) {
      return await invokeCommand<{ results: TmdbPersonResult[] }>(
        'tmdb_person_search',
        { query, language: 'fa-IR' }
      );
    }
    return await getJson<{ results: TmdbPersonResult[] }>(
      `/api/tmdb/person/search?query=${encodeURIComponent(query)}&language=fa-IR`
    );
  } catch (error) {
    throw new Error(toDisplayError(error, 'خطا در جستجوی بازیگر در TMDB.'));
  }
}

export async function fetchTmdbPerson(personId: number): Promise<TmdbPersonResult> {
  try {
    if (isDesktop()) {
      return await invokeCommand<TmdbPersonResult>('tmdb_person_details', {
        personId,
      });
    }
    return await getJson<TmdbPersonResult>(`/api/tmdb/person/${personId}`);
  } catch (error) {
    throw new Error(toDisplayError(error, 'خطا در دریافت اطلاعات بازیگر.'));
  }
}

export async function listInboxFolders(): Promise<InboxFolder[]> {
  if (!isDesktop()) return [];
  return invokeCommand<InboxFolder[]>('list_inbox_folders');
}

export async function setInboxFolders(paths: string[]): Promise<InboxFolder[]> {
  if (!isDesktop()) return [];
  return invokeCommand<InboxFolder[]>('set_inbox_folders', { paths });
}

export async function scanInboxFolders(): Promise<InboxScanReport | null> {
  if (!isDesktop()) return null;
  return invokeCommand<InboxScanReport>('scan_inbox_folders');
}

export async function transferInboxItems(
  items: InboxTransferRequest[]
): Promise<InboxTransferResult[]> {
  if (!isDesktop()) {
    throw new Error('انتقال از پوشه خام فقط در نسخه دسکتاپ در دسترس است.');
  }
  return invokeCommand<InboxTransferResult[]>('transfer_inbox_items', { items });
}

export async function saveTmdbApiKey(apiKey: string): Promise<boolean> {
  if (!isDesktop()) {
    throw new Error('ذخیره کلید TMDB فقط در نسخه دسکتاپ امکان‌پذیر است.');
  }
  return invokeCommand<boolean>('set_tmdb_api_key', { apiKey });
}

/**
 * انتخاب و پارس بومی فایل HTML با Rust (بدون محدودیت sandbox مرورگر).
 * خروجی شامل همه تصاویر یافت‌شده است تا کاربر نقش پوستر/بنر را تعیین کند.
 */
export async function pickAndParseHtmlNative(
  profileId?: string
): Promise<ParsedHtmlPayload | null> {
  if (!isDesktop()) return null;
  const htmlPath = await invokeCommand<string | null>('pick_html_file');
  if (!htmlPath) return null;
  return invokeCommand<ParsedHtmlPayload>('parse_saved_html', {
    htmlPath,
    profileId: profileId && profileId !== 'auto' ? profileId : null,
  });
}

// ---------------------------------------------------------------------------
// پروکسی محلی VLESS، TMDb فوری، yt-dlp و پل افزونه مرورگر
// ---------------------------------------------------------------------------

export async function getProxySettings(): Promise<ProxySettingsView | null> {
  if (!isDesktop()) return null;
  return invokeCommand<ProxySettingsView>('get_proxy_settings');
}

export async function saveProxySettings(params: {
  vlessUri: string;
  enabled: boolean;
  httpPort: number;
  socksPort: number;
  corePath: string;
}): Promise<ProxyStatus> {
  return invokeCommand<ProxyStatus>('save_proxy_settings', params);
}

export async function getProxyStatus(): Promise<ProxyStatus | null> {
  if (!isDesktop()) return null;
  return invokeCommand<ProxyStatus>('proxy_status');
}

export async function startProxy(): Promise<ProxyStatus> {
  return invokeCommand<ProxyStatus>('proxy_start');
}

export async function stopProxy(): Promise<ProxyStatus> {
  return invokeCommand<ProxyStatus>('proxy_stop');
}

export async function downloadProxyCore(): Promise<ProxyStatus> {
  return invokeCommand<ProxyStatus>('proxy_download_core');
}

export async function getYtDlpStatus(): Promise<YtDlpStatus | null> {
  if (!isDesktop()) return null;
  return invokeCommand<YtDlpStatus>('ytdlp_status');
}

export async function downloadYtDlp(): Promise<YtDlpStatus> {
  return invokeCommand<YtDlpStatus>('ytdlp_download');
}

export async function downloadTrailerForMedia(mediaId: string): Promise<TrailerResult> {
  return invokeCommand<TrailerResult>('download_trailer_for_media', { mediaId });
}

export interface DuplicateVersionRow {
  id: string;
  title: string;
  year: number | null;
  filePath: string;
  fileName: string;
  size: number;
  keep: boolean;
}

export interface DuplicateCleanupReport {
  dryRun: boolean;
  groups: DuplicateVersionRow[];
  trashed: string[];
  failed: string[];
}

export async function cleanupDuplicateVersions(dryRun: boolean): Promise<DuplicateCleanupReport> {
  if (!isDesktop()) {
    return { dryRun, groups: [], trashed: [], failed: [] };
  }
  return invokeCommand<DuplicateCleanupReport>('cleanup_duplicate_versions', { dryRun });
}

export interface CopyMediaReport {
  folder: string | null;
  copied: string[];
  skipped: string[];
}

export async function copyMediaToFolder(
  mediaId: string,
  sourcePaths?: string[]
): Promise<CopyMediaReport> {
  if (!isDesktop()) {
    return { folder: null, copied: [], skipped: [] };
  }
  return invokeCommand<CopyMediaReport>('copy_media_to_folder', {
    mediaId,
    sourcePaths: sourcePaths && sourcePaths.length ? sourcePaths : null,
  });
}

export interface LocalTrailer {
  path: string;
  url: string;
}

export async function ensureLocalTrailer(mediaId: string): Promise<LocalTrailer | null> {
  if (!isDesktop()) return null;
  return invokeCommand<LocalTrailer | null>('ensure_local_trailer', { mediaId });
}

export async function downloadTrailerToPath(
  folderPath: string,
  trailerUrl: string
): Promise<TrailerResult> {
  return invokeCommand<TrailerResult>('download_trailer_to_path', {
    folderPath,
    trailerUrl,
  });
}

export async function enrichMediaLookup(
  query: string,
  kind: 'movie' | 'series',
  year?: number | null
): Promise<MediaEnrichment> {
  return invokeCommand<MediaEnrichment>('enrich_media_lookup', {
    query,
    kind,
    year: year ?? null,
  });
}

// ---------------------------------------------------------------------------
// اسکرپر فیلم‌۲مدیا و پایگاه‌داده آن
// ---------------------------------------------------------------------------
export async function getF2mStatus(): Promise<F2mStatus | null> {
  if (!isDesktop()) return null;
  try {
    return await invokeCommand<F2mStatus>('f2m_status');
  } catch {
    return null;
  }
}

export async function startF2mUpdate(params: {
  maxPages?: number;
  force?: boolean;
}): Promise<F2mRunStart> {
  return invokeCommand<F2mRunStart>('f2m_run_update', {
    maxPages: params.maxPages ?? 5,
    force: params.force ?? false,
  });
}

export async function cancelF2mUpdate(): Promise<boolean> {
  return invokeCommand<boolean>('f2m_cancel');
}

export async function importF2mLibrary(): Promise<F2mImportResult> {
  return invokeCommand<F2mImportResult>('f2m_import');
}

export async function listF2mItems(
  limit = 120,
  query = '',
  sort = 'newest',
  site = 'all',
  kind = 'all'
): Promise<F2mItem[]> {
  if (!isDesktop()) return [];
  return invokeCommand<F2mItem[]>('f2m_list_items', {
    limit,
    query: query || null,
    sort,
    site,
    kind,
  });
}

/** جزئیات کامل یک اثر کاتالوگ برای پنجره اطلاعات بیشتر. */
export async function getF2mItemDetail(id: string): Promise<F2mItemDetail> {
  return invokeCommand<F2mItemDetail>('f2m_item_detail', { id });
}

/** باز کردن نشانی وب در مرورگر پیش‌فرض سیستم. */
export async function openExternalUrl(url: string): Promise<void> {
  if (!isDesktop()) return;
  await invokeCommand<void>('open_external_url', { url });
}

/** وضعیت موتور ایندکس کامل کاتالوگ (فیلم‌۲مدیا + زردفیلم). */
export async function getCatalogStatus(): Promise<CatalogStatus | null> {
  if (!isDesktop()) return null;
  try {
    return await invokeCommand<CatalogStatus>('catalog_status');
  } catch {
    return null;
  }
}

/** شروع/ادامه‌ی ایندکس کامل هر دو سایت در پس‌زمینه. */
export async function startCatalogUpdate(): Promise<F2mRunStart> {
  return invokeCommand<F2mRunStart>('catalog_run');
}

/** همگام‌سازی خروجی موتور کاتالوگ در پایگاه‌داده‌ی برنامه. */
export async function syncCatalog(): Promise<CatalogSyncResult> {
  return invokeCommand<CatalogSyncResult>('catalog_sync');
}

/** فهرست افزونه‌های اسکرپر نصب‌شده در پوشه scraper‌ها. */
export async function listScraperPlugins(): Promise<ScraperPluginsResult> {
  return invokeCommand<ScraperPluginsResult>('scraper_plugins_list');
}

/** انتخاب و افزودن دستی یک فایل افزونه (.py/.yaml/.yml/.json). */
export async function importScraperPlugin(): Promise<ScraperPluginsResult | null> {
  return invokeCommand<ScraperPluginsResult | null>('scraper_plugin_import');
}

/** حذف یک افزونه اسکرپر. */
export async function deleteScraperPlugin(file: string): Promise<ScraperPluginsResult> {
  return invokeCommand<ScraperPluginsResult>('scraper_plugin_delete', { file });
}

/** گزارش مسیر ذخیره‌سازی و سلامت فایل‌های رسانه. */
export async function getCatalogStorageReport(): Promise<CatalogStorageReport | null> {
  if (!isDesktop()) return null;
  try {
    return await invokeCommand<CatalogStorageReport>('catalog_storage_report');
  } catch {
    return null;
  }
}

/** تغییر دستی پوشه‌ی ریشه‌ی داده‌های کاتالوگ. */
export async function setCatalogStorageDir(dir: string): Promise<CatalogStorageReport> {
  return invokeCommand<CatalogStorageReport>('catalog_set_storage_dir', { dir });
}

/** انتخاب پوشه‌ی جدید برای ذخیره‌سازی کاتالوگ از طریق دیالوگ. */
export async function pickCatalogStorageDir(): Promise<CatalogStorageReport | null> {
  return invokeCommand<CatalogStorageReport | null>('catalog_pick_storage_dir');
}

/** پاک کردن کپی قدیمی کاتالوگ در پوشه پیش‌فرض برنامه (درایو C). */
export async function cleanLegacyCatalogStorage(): Promise<CatalogStorageReport> {
  return invokeCommand<CatalogStorageReport>('catalog_clean_legacy_storage');
}

/** ترمیم آرشیو: فیلدهای جدید، تریلر/پوستر جاافتاده (اولویت ایرانی) و ادغام افراد. */
export async function startCatalogRepair(): Promise<F2mRunStart> {
  return invokeCommand<F2mRunStart>('catalog_repair_run');
}

/** اصلاح خودکار ژانرها و برچسب‌های انیمه/انیمیشن اشتباه (بدون اینترنت). */
export async function fixCatalogMetadata(): Promise<{
  ok: boolean;
  updated: number;
  total: number;
  message: string;
}> {
  return invokeCommand('catalog_fix_metadata');
}

/** لیست خطاهای ثبت‌شده‌ی موتور کاتالوگ (پارس/TMDB/پوستر/بنر/تریلر). */
export async function getCatalogErrors(filters?: {
  status?: string;
  stage?: string;
  kind?: string;
  limit?: number;
}): Promise<CatalogErrorsResult> {
  if (!isDesktop()) {
    return { items: [], open: 0, temporary: 0, permanent: 0, resolved: 0, byStage: {} };
  }
  return invokeCommand<CatalogErrorsResult>('catalog_errors', {
    status: filters?.status ?? null,
    stage: filters?.stage ?? null,
    kind: filters?.kind ?? null,
    limit: filters?.limit ?? 300,
  });
}

/** تلاش دوباره برای همه خطاها: خطاها موقت و صف‌ها دوباره فعال می‌شوند. */
export async function retryCatalogErrors(): Promise<CatalogErrorsResult> {
  return invokeCommand<CatalogErrorsResult>('catalog_errors_retry');
}

/** پیدا کردن آنی اثر از روی لینک صفحه/دانلود یا نام فایل. */
export async function matchCatalogUrl(url: string): Promise<CatalogMatch | null> {
  if (!isDesktop() || !url.trim()) return null;
  return invokeCommand<CatalogMatch | null>('catalog_match_url', { url });
}

/** شناسه ساخت و نسخه برنامه (نسخه، شماره ساخت، Commit، کانال). */
export async function getAppBuildInfo(): Promise<AppBuildInfo | null> {
  if (!isDesktop()) return null;
  try {
    return await invokeCommand<AppBuildInfo>('app_build_info');
  } catch {
    return null;
  }
}

/** وضعیت پایگاه‌داده آفلاین کاتالوگ برای Organizer (فقط‌خواندنی). */
export async function getOrganizerCatalogInfo(): Promise<OrganizerCatalogInfo | null> {
  if (!isDesktop()) return null;
  try {
    return await invokeCommand<OrganizerCatalogInfo>('organizer_catalog_info');
  } catch {
    return null;
  }
}

/** شناسایی یک نام فایل/عنوان از روی کاتالوگ آفلاین؛ هیچ چیزی ذخیره نمی‌کند. */
export async function identifyMediaInCatalog(
  request: OrganizerIdentifyRequest
): Promise<OrganizerIdentifyResult | null> {
  if (!isDesktop()) return null;
  return invokeCommand<OrganizerIdentifyResult>('organizer_identify_media', { request });
}

/** اسکن فقط‌خواندنی پوشه‌های منبع برای فایل‌های ویدیویی (بدون تغییر فایل). */
export async function scanOrganizerSources(
  roots: string[],
  excludes: string[]
): Promise<OrganizerScanResult> {
  if (!isDesktop()) {
    return { files: [], skippedExcluded: 0, skippedOther: 0, errors: [], truncated: false, cancelled: false };
  }
  return invokeCommand<OrganizerScanResult>('organizer_scan_sources', {
    request: { roots, excludes },
  });
}

/** توقف اسکن فقط‌خواندنی در حال اجرا. */
export async function cancelOrganizerScan(): Promise<void> {
  if (!isDesktop()) return;
  await invokeCommand<void>('organizer_scan_cancel');
}

/** پیشرفت لحظه‌ای اسکن منابع. */
export function listenOrganizerScanProgress(
  handler: (progress: OrganizerScanProgress) => void
): Promise<() => void> {
  return listenDesktopEvent<OrganizerScanProgress>('organizer-scan-progress', handler);
}

/** جستجوی آفلاین در کاتالوگ محلی (فارسی، انگلیسی، عنوان اصلی، سال) با صفحه‌بندی. */
export async function searchOrganizerCatalog(
  request: OrganizerCatalogSearchRequest
): Promise<OrganizerCatalogSearchResult> {
  if (!isDesktop()) {
    return {
      available: false,
      items: [],
      total: 0,
      page: 1,
      pageSize: 24,
      query: request.query,
      tookMs: 0,
      message: 'فقط در نسخه دسکتاپ در دسترس است.',
    };
  }
  return invokeCommand<OrganizerCatalogSearchResult>('organizer_catalog_search', { request });
}

/** جزئیات کامل یک عنوان کاتالوگ با شناسه داخلی (فقط‌خواندنی). */
export async function getOrganizerCatalogTitle(
  titleId: string
): Promise<OrganizerIdentifiedTitle | null> {
  if (!isDesktop() || !titleId) return null;
  return invokeCommand<OrganizerIdentifiedTitle | null>('organizer_catalog_title', { titleId });
}

/** خواندن وضعیت ذخیره‌شده Organizer (تصمیم‌ها و Manual Override). */
export async function loadOrganizerState(): Promise<string | null> {
  if (!isDesktop()) return null;
  try {
    return await invokeCommand<string>('organizer_load_state');
  } catch {
    return null;
  }
}

/** ذخیره وضعیت Organizer در فایل جدا از دیتابیس کاتالوگ. */
export async function saveOrganizerState(data: string): Promise<void> {
  if (!isDesktop()) return;
  await invokeCommand<void>('organizer_save_state', { data });
}

/** وضعیت مدیر داده مرکزی: مسیر معتبر کاتالوگ، درایو و هویت پایدار آن. */
export async function getDataManagerStatus(): Promise<DataManagerStatus | null> {
  if (!isDesktop()) return null;
  try {
    return await invokeCommand<DataManagerStatus>('data_manager_status');
  } catch {
    return null;
  }
}

/** بررسی یکپارچگی کاتالوگ (فقط‌خواندنی، بدون تغییر فایل). */
export async function checkCatalogIntegrity(): Promise<DataManagerStatus> {
  if (!isDesktop()) throw new Error('فقط در نسخه دسکتاپ در دسترس است.');
  return invokeCommand<DataManagerStatus>('data_manager_check_integrity');
}

/** ثبت مسیر داده کاتالوگ؛ فقط مسیری که catalog.sqlite3 معتبر دارد پذیرفته می‌شود. */
export async function selectCatalogDataDir(dir: string): Promise<DataManagerStatus> {
  if (!isDesktop()) throw new Error('فقط در نسخه دسکتاپ در دسترس است.');
  return invokeCommand<DataManagerStatus>('data_manager_select_catalog_dir', { dir });
}

/** انتخاب پوشه داده کاتالوگ با دیالوگ ویندوز. */
export async function pickCatalogDataDir(): Promise<DataManagerStatus | null> {
  if (!isDesktop()) return null;
  return invokeCommand<DataManagerStatus | null>('data_manager_pick_catalog_dir');
}

/** ثبت هویت پایدار (Volume GUID/Serial) درایو فعلی کاتالوگ. */
export async function bindCatalogVolume(): Promise<DataManagerStatus> {
  if (!isDesktop()) throw new Error('فقط در نسخه دسکتاپ در دسترس است.');
  return invokeCommand<DataManagerStatus>('data_manager_bind_volume');
}

/** ساخت پشتیبان سالم و تأییدشده از کاتالوگ (بدون تغییر کاتالوگ اصلی). */
export async function backupCatalogDatabase(): Promise<CatalogBackupResult> {
  if (!isDesktop()) throw new Error('فقط در نسخه دسکتاپ در دسترس است.');
  return invokeCommand<CatalogBackupResult>('data_manager_backup_catalog');
}

/** شناسایی دسته‌ای نام فایل‌ها با کاتالوگ آفلاین (فقط‌خواندنی). */
export async function identifyOrganizerBatch(
  files: OrganizerBatchFile[]
): Promise<OrganizerBatchIdentifyResult> {
  if (!isDesktop()) {
    return { catalogAvailable: false, items: [], message: 'فقط در نسخه دسکتاپ در دسترس است.' };
  }
  return invokeCommand<OrganizerBatchIdentifyResult>('organizer_identify_batch', {
    request: { files },
  });
}

/** ثبت/به‌روزرسانی یک اثر در کتابخانه (SQLite). */
export async function upsertLibraryItem(item: MediaItem): Promise<string> {
  requireDesktopTransfer();
  return invokeCommand<string>('upsert_media_item', { item });
}

/** اندیس کردن لینک دستی زرفیلم/هکس‌دانلود/سایر سایت‌ها با همان موتور مادر. */
export async function importCatalogUrl(url: string): Promise<CatalogImportResult> {
  return invokeCommand<CatalogImportResult>('catalog_import_url', { url });
}

/** لینک‌های دانلود ذخیره‌شده برای یک اثر. */
export async function getCatalogTitleLinks(titleId: string): Promise<CatalogImportLink[]> {
  if (!isDesktop() || !titleId) return [];
  return invokeCommand<CatalogImportLink[]>('catalog_title_links', { titleId });
}

/** افزودن لینک انتخاب‌شده به صف دانلود (فقط با اقدام صریح کاربر). */
export async function queueCatalogDownload(params: {
  titleId: string;
  title: string;
  site: string;
  quality: number;
  version: string;
  url: string;
  host: string;
  ext: string;
  season?: number | null;
  episode?: number | null;
}): Promise<DownloadQueueItem[]> {
  return invokeCommand<DownloadQueueItem[]>('catalog_queue_download', {
    titleId: params.titleId,
    title: params.title,
    site: params.site,
    quality: params.quality,
    version: params.version ?? '',
    url: params.url,
    host: params.host ?? '',
    ext: params.ext ?? '',
    season: params.season ?? null,
    episode: params.episode ?? null,
  });
}

export async function getDownloadQueue(): Promise<DownloadQueueItem[]> {
  if (!isDesktop()) return [];
  return invokeCommand<DownloadQueueItem[]>('catalog_download_queue_list');
}

export async function getSiteProxySettings(): Promise<SiteProxySettings | null> {
  if (!isDesktop()) return null;
  return invokeCommand<SiteProxySettings>('get_site_proxy_settings');
}

export async function saveSiteProxySettings(params: {
  zarfilmEnabled: boolean;
  siteProxies?: Record<string, string>;
}): Promise<SiteProxySettings> {
  return invokeCommand<SiteProxySettings>('save_site_proxy_settings', {
    zarfilmEnabled: params.zarfilmEnabled,
    siteProxies: params.siteProxies ?? {},
  });
}

/** فهرست بازیگران/عوامل برای ادغام دستی. */
export async function listCatalogPeople(
  query: string,
  limit = 80
): Promise<CatalogPerson[]> {
  if (!isDesktop()) return [];
  return invokeCommand<CatalogPerson[]>('catalog_people_list', { query, limit });
}

/** ادغام یک شخص تکراری در رکورد اصلی. */
export async function mergeCatalogPeople(
  keepId: string,
  mergeId: string
): Promise<CatalogPeopleMerge> {
  return invokeCommand<CatalogPeopleMerge>('catalog_people_merge', { keepId, mergeId });
}

export async function getF2mCaptcha(): Promise<F2mCaptcha | null> {
  if (!isDesktop()) return null;
  return invokeCommand<F2mCaptcha | null>('f2m_latest_captcha');
}

export async function submitF2mCaptcha(code: string): Promise<boolean> {
  return invokeCommand<boolean>('f2m_submit_captcha', { code });
}

export function listenF2mProgress(
  handler: (payload: F2mProgress) => void
): Promise<() => void> {
  return listenDesktopEvent<F2mProgress>('f2m-progress', handler);
}

export async function inspectPaths(paths: string[]): Promise<PathStatus[]> {
  if (!isDesktop()) return [];
  return invokeCommand<PathStatus[]>('inspect_paths', { paths });
}

export async function revealPath(path: string): Promise<void> {
  if (!isDesktop()) return;
  await invokeCommand<void>('reveal_path', { path });
}

export async function getExtensionBridgeStatus(): Promise<BridgeStatus | null> {
  if (!isDesktop()) return null;
  return invokeCommand<BridgeStatus>('extension_bridge_status');
}

export async function restartExtensionBridge(): Promise<BridgeStatus> {
  return invokeCommand<BridgeStatus>('extension_bridge_restart');
}

export async function saveExtensionPort(port: number): Promise<BridgeStatus> {
  return invokeCommand<BridgeStatus>('save_extension_port', { port });
}

export async function listExtractorScripts(): Promise<ExtractorScript[]> {
  if (!isDesktop()) return [];
  return invokeCommand<ExtractorScript[]>('list_extractor_scripts');
}

export async function saveExtractorScript(
  script: Record<string, unknown>
): Promise<ExtractorScript> {
  return invokeCommand<ExtractorScript>('save_extractor_script', { script });
}

export async function deleteExtractorScript(scriptId: string): Promise<void> {
  await invokeCommand<void>('delete_extractor_script', { scriptId });
}

export async function listExtensionCaptures(
  limit = 50
): Promise<ExtensionCapture[]> {
  if (!isDesktop()) return [];
  return invokeCommand<ExtensionCapture[]>('list_extension_captures', { limit });
}

export async function listExtensionQueue(): Promise<ExtensionQueueItem[]> {
  if (!isDesktop()) return [];
  return invokeCommand<ExtensionQueueItem[]>('list_extension_queue');
}

/** اثر را به صف تکمیل افزونه مرورگر می‌فرستد. */
export async function queueMediaForExtension(
  mediaId: string,
  seasonNumber?: number | null
): Promise<ExtensionQueueItem> {
  return invokeCommand<ExtensionQueueItem>('queue_media_for_extension', {
    mediaId,
    seasonNumber: seasonNumber ?? null,
  });
}

export async function removeExtensionQueue(mediaId: string): Promise<void> {
  await invokeCommand<void>('remove_extension_queue', { mediaId });
}

export async function deleteExtensionCapture(captureId: string): Promise<void> {
  await invokeCommand<void>('delete_extension_capture', { captureId });
}

export async function markExtensionCaptureConsumed(captureId: string): Promise<void> {
  await invokeCommand<void>('mark_extension_capture_consumed', { captureId });
}


export interface StorageDriveOverview {
  driveId: string;
  name: string;
  rootLabel: string;
  volumeKey: string;
  online: boolean;
  capacityBytes: number;
  freeBytes: number;
  reservedBytes: number;
  allocatableBytes: number;
  fillPercent: number;
  titleCount: number;
  allowedCategories: string[];
  reason: string;
}

export interface StorageOverview {
  drives: StorageDriveOverview[];
  totalCapacityOnlineBytes: number;
  totalFreeOnlineBytes: number;
}

/** نمای ظرفیت واقعی هاردها؛ فقط Volumeهای آنلاین یکتا در جمع کل حساب می‌شوند. */
export async function getStorageOverview(): Promise<StorageOverview> {
  if (!isDesktop()) {
    return { drives: [], totalCapacityOnlineBytes: 0, totalFreeOnlineBytes: 0 };
  }
  try {
    return await invokeCommand<StorageOverview>('get_storage_overview');
  } catch (error) {
    throw new Error(toDisplayError(error, 'دریافت وضعیت هاردها ناموفق بود.'));
  }
}

export interface StorageDestinationEvaluation {
  driveId: string;
  name: string;
  rootLabel: string;
  volumeKey: string;
  online: boolean;
  eligible: boolean;
  reason: string;
  capacityBytes: number;
  freeBytes: number;
  availableBytes: number;
  reservedBytes: number;
  requiredBytes: number;
  safetyMarginBytes: number;
  allocatableBytes: number;
  fillPercentBefore: number;
  fillPercentAfter: number;
  countryPreferred: boolean;
  isDefault: boolean;
  selected: boolean;
}

export interface StoragePlanResult {
  mediaId: string;
  mode: string;
  selectedDriveId: string | null;
  selectedReason: string;
  destinations: StorageDestinationEvaluation[];
}

export interface TransferJobView {
  id: string;
  mediaId: string;
  title: string;
  driveId: string;
  mode: string;
  priority: number;
  state: string;
  message: string;
  error: string;
  sourcePath: string;
  destinationRoot: string;
  diskKey: string;
  currentFile: string;
  totalBytes: number;
  copiedBytes: number;
  remainingBytes: number;
  percent: number;
  speedBps: number;
  etaSeconds: number;
  filesTotal: number;
  filesDone: number;
  filesFailed: number;
  filesSkipped: number;
  attempts: number;
  finalized: boolean;
  createdAt: number;
  updatedAt: number;
  startedAt: number | null;
  finishedAt: number | null;
}

function requireDesktopTransfer(): void {
  if (!isDesktop()) {
    throw new Error('صف انتقال فقط در نسخه دسکتاپ در دسترس است.');
  }
}

/** افزودن کار انتقال واقعی به صف (اعتبارسنجی مسیر/مقصد/فضا در Backend). */
export async function enqueueTransferJob(params: {
  mediaId: string;
  driveId: string;
  deleteSource: boolean;
  sourcePath?: string | null;
  priority?: number;
  /** Destination folder shown in the preview; the backend stops if it differs. */
  expectedDestination?: string | null;
  expectedSubtitles?: string[];
}): Promise<TransferJobView> {
  requireDesktopTransfer();
  return invokeCommand<TransferJobView>('enqueue_transfer_job', {
    mediaId: params.mediaId,
    driveId: params.driveId,
    deleteSource: params.deleteSource,
    sourcePath: params.sourcePath ?? null,
    priority: params.priority ?? 0,
    expectedDestination: params.expectedDestination ?? null,
    expectedSubtitles: params.expectedSubtitles ?? null,
  });
}

export async function listTransferJobs(): Promise<TransferJobView[]> {
  if (!isDesktop()) return [];
  return invokeCommand<TransferJobView[]>('list_transfer_jobs');
}

export async function startTransferQueue(): Promise<void> {
  requireDesktopTransfer();
  await invokeCommand<void>('start_transfer_queue');
}

export async function pauseTransferQueue(): Promise<void> {
  requireDesktopTransfer();
  await invokeCommand<void>('pause_transfer_queue');
}

export async function pauseTransferJob(jobId: string): Promise<void> {
  requireDesktopTransfer();
  await invokeCommand<void>('pause_transfer_job', { jobId });
}

export async function resumeTransferJob(jobId: string): Promise<void> {
  requireDesktopTransfer();
  await invokeCommand<void>('resume_transfer_job', { jobId });
}

export async function skipTransferCurrentFile(jobId: string): Promise<void> {
  requireDesktopTransfer();
  await invokeCommand<void>('skip_transfer_current_file', { jobId });
}

export async function skipTransferJob(jobId: string): Promise<void> {
  requireDesktopTransfer();
  await invokeCommand<void>('skip_transfer_job', { jobId });
}

export async function cancelTransferJob(jobId: string): Promise<void> {
  requireDesktopTransfer();
  await invokeCommand<void>('cancel_transfer_job', { jobId });
}

export async function retryTransferJob(jobId: string): Promise<void> {
  requireDesktopTransfer();
  await invokeCommand<void>('retry_transfer_job', { jobId });
}

export async function retryFailedTransferFiles(jobId: string): Promise<number> {
  requireDesktopTransfer();
  return invokeCommand<number>('retry_failed_transfer_files', { jobId });
}

export async function clearCompletedTransferJobs(): Promise<number> {
  requireDesktopTransfer();
  return invokeCommand<number>('clear_completed_transfer_jobs');
}

export async function openTransferDestination(jobId: string): Promise<void> {
  requireDesktopTransfer();
  await invokeCommand<void>('open_transfer_destination', { jobId });
}

export async function setTransferJobPriority(
  jobId: string,
  priority: number
): Promise<void> {
  requireDesktopTransfer();
  await invokeCommand<void>('set_transfer_job_priority', { jobId, priority });
}

/** پیش‌نمایش انتخاب مقصد (فقط خواندنی؛ رزرو یا انتقالی ایجاد نمی‌کند). */
export async function computeStoragePlan(
  mediaId: string,
  options?: { sizeBytes?: number; manualDriveId?: string }
): Promise<StoragePlanResult> {
  if (!isDesktop()) {
    throw new Error('پیش‌نمایش مقصد فقط در نسخه دسکتاپ در دسترس است.');
  }
  return await invokeCommand<StoragePlanResult>('compute_storage_plan', {
    mediaId,
    sizeBytes: options?.sizeBytes ?? null,
    manualDriveId: options?.manualDriveId ?? null,
  });
}

/** شروع اسکن افزایشی کتابخانه (فقط‌خواندنی؛ فایل منبع هرگز تغییر نمی‌کند). */
export async function startLibraryScan(request: LibraryScanRequest): Promise<LibraryScanStatus> {
  if (!isDesktop()) {
    throw new Error('اسکن کتابخانه فقط در نسخه دسکتاپ در دسترس است.');
  }
  return invokeCommand<LibraryScanStatus>('library_scan_start', { request });
}

/** توقف امن اسکن کتابخانه؛ اسکن بعدی افزایشی ادامه می‌دهد. */
export async function cancelLibraryScan(): Promise<boolean> {
  if (!isDesktop()) return false;
  return invokeCommand<boolean>('library_scan_cancel');
}

export async function getLibraryScanStatus(runId?: number | null): Promise<LibraryScanStatus> {
  if (!isDesktop()) {
    return { active: false, run: null, roots: [] };
  }
  return invokeCommand<LibraryScanStatus>('library_scan_status', { runId: runId ?? null });
}

export async function getLibraryScanHistory(limit?: number): Promise<LibraryScanRun[]> {
  if (!isDesktop()) return [];
  return invokeCommand<LibraryScanRun[]>('library_scan_history', { limit: limit ?? null });
}

export async function getLibraryScanFiles(options?: {
  rootPath?: string;
  status?: string;
  limit?: number;
}): Promise<LibraryScanFile[]> {
  if (!isDesktop()) return [];
  return invokeCommand<LibraryScanFile[]>('library_scan_files', {
    rootPath: options?.rootPath ?? null,
    status: options?.status ?? null,
    limit: options?.limit ?? null,
  });
}

export function listenLibraryScanProgress(
  handler: (progress: LibraryScanRun) => void
): Promise<() => void> {
  return listenDesktopEvent<LibraryScanRun>('library-scan-progress', handler);
}

// Library Health Phase 1 — read-only verification
export async function startLibraryHealth(
  request: LibraryHealthStartRequest
): Promise<LibraryHealthStatus> {
  if (!isDesktop()) {
    throw new Error('بررسی سلامت کتابخانه فقط در نسخه دسکتاپ در دسترس است.');
  }
  return invokeCommand<LibraryHealthStatus>('library_health_start', { request });
}

export async function cancelLibraryHealth(): Promise<boolean> {
  if (!isDesktop()) return false;
  return invokeCommand<boolean>('library_health_cancel');
}

export async function getLibraryHealthStatus(
  runId?: number | null
): Promise<LibraryHealthStatus> {
  if (!isDesktop()) {
    return {
      active: false,
      run: null,
      summary: {
        recordsTotal: 0,
        recordsVerified: 0,
        recordsWithIssues: 0,
        filesTotal: 0,
        healthyFiles: 0,
        missingFiles: 0,
        offlineFiles: 0,
        permissionDeniedFiles: 0,
        pathChangedFiles: 0,
        corruptFiles: 0,
        unknownFiles: 0,
        pendingFiles: 0,
        lastVerifiedAt: null,
      },
    };
  }
  return invokeCommand<LibraryHealthStatus>('library_health_status', {
    runId: runId ?? null,
  });
}

export async function getLibraryHealthHistory(limit?: number): Promise<LibraryHealthRun[]> {
  if (!isDesktop()) return [];
  return invokeCommand<LibraryHealthRun[]>('library_health_history', {
    limit: limit ?? null,
  });
}

export async function getLibraryHealthRecords(options?: {
  status?: string;
  search?: string;
  limit?: number;
}): Promise<LibraryHealthRecord[]> {
  if (!isDesktop()) return [];
  return invokeCommand<LibraryHealthRecord[]>('library_health_records', {
    status: options?.status ?? null,
    search: options?.search ?? null,
    limit: options?.limit ?? null,
  });
}

export async function getLibraryHealthRecordDetail(
  mediaId: string
): Promise<LibraryHealthRecordDetail> {
  if (!isDesktop()) {
    throw new Error('جزئیات سلامت فقط در نسخه دسکتاپ در دسترس است.');
  }
  return invokeCommand<LibraryHealthRecordDetail>('library_health_record_detail', {
    mediaId,
  });
}

export function listenLibraryHealthProgress(
  handler: (progress: LibraryHealthRun) => void
): Promise<() => void> {
  return listenDesktopEvent<LibraryHealthRun>('library-health-progress', handler);
}

export async function confirmLibraryHealthPath(
  request: LibraryHealthConfirmPathRequest
): Promise<LibraryHealthRecordDetail> {
  if (!isDesktop()) {
    throw new Error('تأیید دستی مسیر فقط در نسخه دسکتاپ در دسترس است.');
  }
  return invokeCommand<LibraryHealthRecordDetail>('library_health_confirm_path', {
    request,
  });
}

/** Active library view (records with all files missing are excluded by the backend). */
export async function loadActiveLibrary(): Promise<MediaItem[]> {
  if (!isDesktop()) return [];
  return invokeCommand<MediaItem[]>('load_library');
}

export interface BackfillField {
  field: string;
  from: string | null;
  to: string;
}

export interface BackfillChange {
  mediaId: string;
  title: string;
  catalogId: string;
  matchedBy: string;
  fields: BackfillField[];
}

export interface BackfillPlan {
  dryRun: boolean;
  scanned: number;
  matchedById: number;
  matchedByTitle: number;
  changedRows: number;
  backupPath: string | null;
  changes: BackfillChange[];
}

/**
 * Fill empty artwork/trailer fields of existing library rows from the catalog.
 * Run with dryRun=true first and review the plan; dryRun=false backs up the DB
 * file and applies only empty fields in one transaction. Never merges rows.
 */
export async function backfillLibraryFromCatalog(dryRun: boolean): Promise<BackfillPlan> {
  if (!isDesktop()) {
    throw new Error('پرکردن اطلاعات کتابخانه از کاتالوگ فقط در نسخه دسکتاپ در دسترس است.');
  }
  return invokeCommand<BackfillPlan>('backfill_library_from_catalog', { dryRun });
}

/** Full archive for export: includes inactive records hidden from the active library. */
export async function loadLibraryArchive(): Promise<MediaItem[]> {
  if (!isDesktop()) return [];
  return invokeCommand<MediaItem[]>('load_library_archive');
}

// Internal Trash / Recovery
export async function listTrashItems(): Promise<TrashItem[]> {
  if (!isDesktop()) return [];
  return invokeCommand<TrashItem[]>('trash_list_items');
}

export async function restoreTrashItem(itemId: string): Promise<TrashItem> {
  if (!isDesktop()) {
    throw new Error('سطل بازیافت فقط در نسخه دسکتاپ در دسترس است.');
  }
  return invokeCommand<TrashItem>('trash_restore_item', { itemId });
}

export async function purgeTrashItem(itemId: string, confirm: boolean): Promise<TrashItem> {
  if (!isDesktop()) {
    throw new Error('سطل بازیافت فقط در نسخه دسکتاپ در دسترس است.');
  }
  return invokeCommand<TrashItem>('trash_purge_item', { itemId, confirm });
}

export async function purgeTrashItems(itemIds: string[], confirm: boolean): Promise<TrashBulkResult> {
  if (!isDesktop()) {
    throw new Error('سطل بازیافت فقط در نسخه دسکتاپ در دسترس است.');
  }
  return invokeCommand<TrashBulkResult>('trash_purge_items', { itemIds, confirm });
}
