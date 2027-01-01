import type {
  ActorProfile,
  AnimationFormat,
  MediaItem,
  MediaType,
  SeasonInfo,
  StorageDrive,
} from '../../types/media';
import type { SiteProfile } from '../../types/siteProfile';

export interface NativeScannedFile {
  relativePath: string;
  fileName: string;
  sizeBytes: number;
}

export interface MediaEnrichment {
  tmdbId: number | null;
  mediaType: string | null;
  matchedTitle: string;
  year: number | null;
  posterUrl: string | null;
  posterRemoteUrl: string | null;
  posterCachePath: string | null;
  backdropUrl: string | null;
  trailerUrl: string | null;
  overview: string;
  rating: number | null;
  genres: string[];
  countries: string[];
  director: string;
  runtime: number | null;
  seasonsCount: number | null;
  episodesCount: number | null;
  error: string | null;
}

export interface NativeScanResult {
  kind: 'movie_file' | 'series_folder';
  suggestedMediaType: MediaType;
  suggestedAnimationFormat?: AnimationFormat;
  title: string;
  year: number | null;
  rootFolderName: string;
  sourcePath: string;
  primaryFileName: string;
  totalSizeBytes: number;
  format: string;
  filesCount: number;
  seasons: SeasonInfo[];
  seasonsCount: number | null;
  episodesCount: number | null;
  files: NativeScannedFile[];
  /** جستجوی فوری TMDb هنگام شناسایی: پوستر data URL و لینک تریلر. */
  enrichment?: MediaEnrichment | null;
}

export interface ExtensionQueueItem {
  mediaId: string;
  title: string;
  mediaType: MediaType;
  year: number | null;
  seasonNumber: number | null;
  recordedEpisodes: number;
  expectedEpisodes: number | null;
  status: string;
  addedAt: number;
}

export interface DesktopSnapshot {
  library: MediaItem[];
  drives: StorageDrive[];
  actors: ActorProfile[];
  siteProfiles: SiteProfile[];
}

export interface TransferProgressPayload {
  mediaId: string;
  driveId: string;
  fileName: string;
  copiedBytes: number;
  totalBytes: number;
  percent: number;
  phase: 'preparing' | 'copying' | 'verifying' | 'finalizing' | 'done' | 'error' | string;
  filesDone: number;
  filesTotal: number;
  message: string;
}

export interface NativeMoveResult {
  ok: boolean;
  movedFiles: number;
  destinationPath: string;
  posterPath?: string | null;
  trailerPath?: string | null;
  metadataPath?: string | null;
  seasonFolderPaths?: Array<{ seasonNumber: number; folderPath: string | null }>;
  warnings?: string[];
  message: string;
}

export interface NativeAssetResult {
  ok: boolean;
  folderPath: string;
  posterPath?: string | null;
  trailerPath?: string | null;
  metadataPath?: string | null;
  warnings: string[];
  message: string;
}

export interface SystemDriveInfo {
  name: string;
  mountPoint: string;
  totalBytes: number;
  freeBytes: number;
  isRemovable: boolean;
  fileSystem: string;
  kind: string;
}

export interface AppPaths {
  appDir: string;
  databasePath: string;
  settingsPath: string;
}

export interface ParsedHtmlPayload {
  folderName: string;
  sourceHtmlName: string;
  matchedProfileName?: string | null;
  mediaType: MediaType;
  title: string;
  originalTitle: string;
  year: number | null;
  rating: number;
  runtime: number | null;
  director: string;
  cast: Array<{ name: string; character?: string | null }>;
  genres: string[];
  countries: string[];
  overview: string;
  posterUrl: string;
  images: string[];
  backdropUrl: string;
  trailerUrl: string;
}

export interface TmdbStatus {
  configured: boolean;
}

export interface InboxFolder {
  path: string;
  name: string;
}

export interface InboxEpisode {
  sourcePath: string;
  sourceName: string;
  sizeBytes: number;
  episodeNumber: number;
  targetName: string;
}

export interface InboxSeason {
  seasonNumber: number;
  folderName: string;
  episodes: InboxEpisode[];
}

export interface InboxCandidate {
  id: string;
  kind: 'movie_file' | 'series_folder';
  title: string;
  year: number | null;
  mediaType: MediaType;
  animationFormat?: AnimationFormat;
  sourcePath: string;
  totalSizeBytes: number;
  filesCount: number;
  seasons: InboxSeason[];
  proposedDriveId: string | null;
  proposedDriveName: string | null;
  proposedRelativePath: string;
  proposedFullPath: string;
  proposedReason: string;
  posterUrl?: string | null;
  posterCachePath?: string | null;
  trailerUrl?: string | null;
  overview?: string | null;
  rating?: number | null;
  tmdbId?: number | null;
  enrichmentError?: string | null;
}

export interface InboxScanError {
  path: string;
  message: string;
}

export interface InboxScanReport {
  folders: InboxFolder[];
  candidates: InboxCandidate[];
  errors: InboxScanError[];
  scannedAt: number;
}

export interface InboxTransferRequest {
  id: string;
  sourcePath: string;
  driveId?: string | null;
  deleteSource: boolean;
}

export interface InboxTransferResult {
  itemId: string;
  ok: boolean;
  title: string;
  destinationPath: string;
  movedFiles: number;
  posterPath?: string | null;
  trailerPath?: string | null;
  metadataPath?: string | null;
  warnings: string[];
  seasonPaths: Array<{ seasonNumber: number; folderPath: string | null }>;
  message: string;
}

export interface ProxySettingsView {
  vlessUri: string;
  enabled: boolean;
  httpPort: number;
  socksPort: number;
  corePath: string;
}

export interface ProxyStatus {
  running: boolean;
  uriConfigured: boolean;
  httpPort: number;
  socksPort: number;
  coreAvailable: boolean;
  corePath: string | null;
  startedAt: number | null;
  lastError: string | null;
  enabled: boolean;
  message: string;
}

export interface YtDlpStatus {
  available: boolean;
  path: string | null;
  version: string | null;
  proxyRunning: boolean;
  httpProxy: string | null;
  message: string;
}

export interface TrailerResult {
  ok: boolean;
  folderPath: string;
  trailerPath: string | null;
  proxyUsed: boolean;
  message: string;
}

export interface TrailerProgressPayload {
  folderPath: string;
  mediaId: string | null;
  percent: number;
  message: string;
}

export interface BridgeStatus {
  running: boolean;
  port: number;
  endpoint: string;
  token: string;
  scriptsCount: number;
  capturesCount: number;
  message: string;
}

export interface ExtractorScript {
  id: string;
  name: string;
  urlPattern: string;
  version: string;
  script: unknown;
  updatedAt: number;
}

export interface ExtensionCapture {
  id: string;
  pageUrl: string;
  title: string;
  payload: Record<string, unknown>;
  receivedAt: number;
  consumed: boolean;
}

export interface F2mRun {
  startedAt: number;
  finishedAt?: number | null;
  status: string;
  newItems: number;
  found: number;
  processed: number;
  skipped: number;
  failed: number;
  message: string;
}

export interface F2mStatus {
  available: boolean;
  running: boolean;
  scraperDir: string | null;
  python: string | null;
  outputDir: string;
  libraryPath: string;
  items: number;
  assets: number;
  lastRun: F2mRun | null;
  message: string;
}

export interface F2mItem {
  id: string;
  title: string;
  originalTitle?: string | null;
  kind?: string | null;
  year?: number | null;
  imdbRating?: number | null;
  status: string;
  overview: string;
  genres: string[];
  countries: string[];
  isAnimation?: boolean;
  posterPath?: string | null;
  posterUrl?: string | null;
  backdropPath?: string | null;
  trailerPath?: string | null;
  sourceUrl: string;
  site?: string;
  linksCount?: number;
  updatedAt?: string | null;
}

export interface F2mItemDetail {
  id: string;
  title: string;
  originalTitle?: string | null;
  kind?: string | null;
  mediaType?: string | null;
  year?: number | null;
  imdbRating?: number | null;
  status: string;
  overview: string;
  synopsis: string;
  genres: string[];
  countries: string[];
  directors: string[];
  writers: string[];
  cast: string[];
  languages: string[];
  audioLangs: string[];
  subtitleLangs: string[];
  hasDub: boolean;
  hasSub: boolean;
  hasHardsub: boolean;
  isIranian: boolean;
  isAnime: boolean;
  isAnimation: boolean;
  animationType?: string | null;
  posterPath?: string | null;
  backdropPath?: string | null;
  trailerPath?: string | null;
  posterUrl?: string | null;
  sourceUrl: string;
  site?: string;
  linksCount: number;
  updatedAt?: string | null;
}

export interface CatalogSiteStatus {
  key: string;
  label: string;
  active: boolean;
  proxyConfigured: boolean;
  proxyMode: string;
  loginRequired: boolean;
  loginOptional: boolean;
  loginConfigured: boolean;
  cookieFile: string;
  sessionValid: boolean;
  captchaPending: boolean;
  discovered: number;
  parsed: number;
  failed: number;
  duplicate: number;
  titles: number;
  posters: number;
  banners: number;
  trailers: number;
  links: number;
  errors: number;
}

export interface CatalogStatus {
  available: boolean;
  running: boolean;
  state: string;
  site: string;
  message: string;
  catalogDir: string;
  totalTitles: number;
  f2mTitles: number;
  zardTitles: number;
  bothTitles: number;
  links: number;
  people: number;
  f2mDiscovered: number;
  f2mParsed: number;
  f2mFailed: number;
  f2mDuplicate: number;
  zardDiscovered: number;
  zardParsed: number;
  zardFailed: number;
  zardDuplicate: number;
  progressProcessed: number;
  progressFailed: number;
  progressDeduped: number;
  completeTitles: number;
  errorsOpen: number;
  f2mComplete: number;
  tmdbComplete: number;
  tmdbIncomplete: number;
  f2mIncomplete: number;
  zardComplete: number;
  zardIncomplete: number;
  f2mErrors: number;
  zardErrors: number;
  tmdbErrors: number;
  updatedAt: string;
  siteStatuses: CatalogSiteStatus[];
}

export interface CatalogImportLink {
  quality: number;
  url: string;
  host: string;
  ext: string;
  season?: number | null;
  episode?: number | null;
  audio: string;
  label: string;
  status: string;
}

export interface CatalogImportMedia {
  kind: string;
  filePath: string;
  sourceUrl: string;
  status: string;
}

export interface CatalogImportResult {
  ok: boolean;
  error: string;
  message: string;
  site: string;
  siteLabel: string;
  url: string;
  titleId: string;
  merged: boolean;
  titleFa: string;
  titleEn: string;
  kind: string;
  year?: number | null;
  links: CatalogImportLink[];
  assets: CatalogImportMedia[];
  trailers: CatalogImportMedia[];
}

export interface DownloadQueueItem {
  id: string;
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
  status: string;
  createdAt: number;
}

export interface SiteProxySettings {
  zarfilmEnabled: boolean;
  siteProxies: Record<string, string>;
  localProxyPort?: number | null;
}

export interface CatalogSyncResult {
  ok: boolean;
  items: number;
  f2m: number;
  zard: number;
  both: number;
  newItems: number;
  message: string;
}

export interface ScraperPluginInfo {
  file: string;
  key: string;
  label: string;
  format: string;
  ok: boolean;
  error: string;
}

export interface ScraperPluginsResult {
  plugins: ScraperPluginInfo[];
  dir: string;
  message: string;
}

export interface CatalogStorageReport {
  storageDir: string;
  defaultDir: string;
  isDefault: boolean;
  legacyDir: string;
  legacyExists: boolean;
  dbPath: string;
  dbExists: boolean;
  titles: number;
  movies: number;
  series: number;
  iranianTitles: number;
  postersOk: number;
  postersOnDisk: number;
  postersPending: number;
  postersFailed: number;
  trailersOk: number;
  trailersOnDisk: number;
  trailersPending: number;
  trailersFailed: number;
  missingFiles: number;
  needingRepair: number;
  titlesComplete: number;
  errorsOpen: number;
  errorsTemporary: number;
  errorsPermanent: number;
  movedFiles: number;
  movedBytes: number;
  message: string;
}

export interface CatalogErrorItem {
  id: string;
  titleId: string;
  titleName: string;
  stage: string;
  site: string;
  url: string;
  message: string;
  attempts: number;
  kind: 'temporary' | 'permanent' | string;
  status: 'open' | 'resolved' | string;
  createdAt: string;
  updatedAt: string;
}

export interface CatalogErrorsResult {
  items: CatalogErrorItem[];
  open: number;
  temporary: number;
  permanent: number;
  resolved: number;
  byStage: Record<string, number>;
}

export interface CatalogMatch {
  matched: boolean;
  matchedBy: string;
  id: string;
  title: string;
  titleFa: string;
  titleEn: string;
  year?: number | null;
  kind: string;
  site: string;
  sourceUrl: string;
  overview: string;
  genres: string[];
  countries: string[];
  directors: string[];
  writers: string[];
  cast: string[];
  posterPath?: string | null;
  posterUrl?: string | null;
  trailerPath?: string | null;
  hasDub: boolean;
  hasSub: boolean;
  isIranian: boolean;
}

export interface CatalogPerson {
  id: string;
  nameEn: string;
  nameFa: string;
  aliases: string[];
  titlesCount: number;
}

export interface CatalogPeopleMerge {
  ok: boolean;
  movedLinks: number;
  message: string;
}

export interface F2mImportResult {
  ok: boolean;
  items: number;
  assets: number;
  newItems: number;
  message: string;
}

export interface F2mCaptcha {
  imagePath: string;
  /** تصویر کپچا به‌صورت data URL برای نمایش مستقیم در رابط کاربری. */
  imageData: string;
  attempt: number;
  at: number;
}

export interface F2mProgress {
  line: string;
  state: string;
  running: boolean;
}

export interface F2mRunStart {
  started: boolean;
  message: string;
}

export type PathAvailability = 'available' | 'missing' | 'offline' | 'permission_denied' | 'unknown';

export interface PathStatus {
  path: string;
  exists: boolean;
  isDirectory: boolean;
  isFile: boolean;
  /** available | missing | offline | permission_denied | unknown (older builds: ok | not_a_media_path) */
  state: PathAvailability | string;
  message: string;
  sizeBytes?: number | null;
  modifiedMs?: number | null;
}

export interface AppBuildInfo {
  version: string;
  buildNumber: string;
  commitSha: string;
  channel: string;
  target: string;
  profile: string;
}

export interface OrganizerCatalogInfo {
  dbPath: string;
  exists: boolean;
  schemaVersion: string;
  titles: number;
  movies: number;
  series: number;
  links: number;
  people: number;
  sources: number;
  ftsAvailable: boolean;
  posters: number;
  banners: number;
  versions: number;
  titlesWithPoster: number;
  titlesWithFa: number;
  titlesWithEn: number;
  titlesWithGenres: number;
  catalogDir: string;
  fields: string[];
  missingFields: string[];
  indexes: string[];
  message: string;
}

export interface OrganizerIdentifyRequest {
  rawName?: string | null;
  title?: string | null;
  year?: number | null;
  season?: number | null;
  episode?: number | null;
  imdbId?: string | null;
  tmdbId?: string | null;
  kind?: string | null;
  path?: string | null;
  root?: string | null;
  relativePath?: string | null;
}

export interface OrganizerCatalogSeason {
  season: number;
  episodes: number[];
  qualities: number[];
}

export interface OrganizerIdentifiedTitle {
  id: string;
  kind: string;
  /** Catalog animation flag (when the catalog exposes it). */
  isAnimation?: boolean;
  animationType?: string | null;
  titleFa: string;
  titleEn: string;
  aka: string[];
  year: number | null;
  imdbId: string | null;
  tmdbId: string | null;
  genres: string[];
  countries: string[];
  imdbRating: number | null;
  synopsisShort: string;
  posterPath: string | null;
  hasDub: boolean;
  hasHardsub: boolean;
  hasSub: boolean;
  latestSeason: number | null;
  latestEpisode: number | null;
  seasons: OrganizerCatalogSeason[];
  directors: string[];
  cast: string[];
  synopsisFull: string;
  bannerPath: string | null;
  /** Validated catalog trailer asset path, when one is linked to this title. */
  trailerPath?: string | null;
  versions: OrganizerCatalogVersion[];
  qualities: number[];
}

export interface OrganizerCatalogVersion {
  audio: string;
  labelFa: string;
  season: number | null;
  episodesCount: number | null;
  quality: string;
  encoder: string;
  avgSize: string;
}

export interface OrganizerCatalogSearchRequest {
  query: string;
  kind?: string | null;
  year?: number | null;
  page?: number;
  pageSize?: number;
}

export interface OrganizerCatalogSearchItem {
  id: string;
  kind: string;
  titleFa: string;
  titleEn: string;
  aka: string[];
  year: number | null;
  genres: string[];
  countries: string[];
  imdbRating: number | null;
  imdbId: string | null;
  tmdbId: string | null;
  synopsisShort: string;
  posterPath: string | null;
  hasDub: boolean;
  hasHardsub: boolean;
  hasSub: boolean;
}

export interface OrganizerCatalogSearchResult {
  available: boolean;
  items: OrganizerCatalogSearchItem[];
  total: number;
  page: number;
  pageSize: number;
  query: string;
  tookMs: number;
  message: string;
}

export interface DataManagerStatus {
  state: string;
  message: string;
  configured: boolean;
  source: string;
  storageSetting: string | null;
  catalogDir: string;
  catalogDbPath: string;
  catalogExists: boolean;
  catalogSizeBytes: number;
  isSqlite: boolean;
  integrityChecked: boolean;
  integrityOk: boolean | null;
  schemaVersion: string;
  titles: number;
  volumeId: string | null;
  savedVolumeId: string | null;
  volumeMatches: boolean | null;
  volumeConnected: boolean;
  volumeRoot: string;
  freeBytes: number;
  libraryDbPath: string;
  organizerStatePath: string;
  backupsDir: string;
  logsDir: string;
}

export interface CatalogBackupResult {
  path: string;
  backupDir: string;
  sizeBytes: number;
  sha256: string;
  titles: number;
  integrityOk: boolean;
  message: string;
}

export interface OrganizerScanProgress {
  scanned: number;
  path?: string;
  done?: boolean;
}

export interface OrganizerIdentifyCandidate {
  titleId: string;
  kind: string;
  titleFa: string;
  titleEn: string;
  year: number | null;
  score: number;
  matchedBy: string;
  yearDelta: number | null;
}

export interface OrganizerIdentifyResult {
  state: 'matched' | 'needs_review' | 'unmatched' | 'unavailable';
  confidence: number;
  reason: string;
  matchedBy: string;
  title: OrganizerIdentifiedTitle | null;
  candidates: OrganizerIdentifyCandidate[];
  parsedTitle: string;
  parsedYear: number | null;
  parsedSeason: number | null;
  parsedEpisode: number | null;
  episodeKnown: boolean | null;
  source: string;
  titleSource?: string | null;
  seasonSource?: string | null;
  episodeSource?: string | null;
  explanation: string;
  warnings: string[];
  conflicts: string[];
  mediaRole: string;
  release?: OrganizerReleaseMetadata;
  sidecar?: OrganizerSidecarEvidence;
  seasonAgreement?: boolean;
  jalaliYear?: number | null;
  folderGroup?: OrganizerFolderGroup | null;
}

export interface OrganizerFolderGroup {
  folder: string;
  folderTitle?: string | null;
  videoCount?: number;
  extensions?: string[];
  mixedExtensions?: boolean;
  pattern?: string;
  naturalOrder?: string[];
  originalNumbers?: Array<number | null>;
  proposedEpisodes?: Array<number | null>;
  season?: number | null;
  jalaliYear?: number | null;
  largeFileHint?: boolean;
  seriesLikely?: boolean;
  reason?: string;
}

export interface OrganizerReleaseMetadata {
  tags?: string[];
  episodes?: number[];
  episodeDate?: string | null;
  quality?: number | null;
  source?: string | null;
  audio?: string | null;
  subtitle?: string | null;
  language?: string | null;
  releaseGroup?: string | null;
  container?: string | null;
  edition?: string | null;
}

export interface OrganizerSidecarEvidence {
  sources?: string[];
  foundFiles?: string[];
  title?: string | null;
  originalTitle?: string | null;
  year?: number | null;
  imdbId?: string | null;
  tmdbId?: string | null;
  mediaType?: string | null;
  warnings?: string[];
}

export interface OrganizerScanRequest {
  roots: string[];
  excludes: string[];
}

export interface OrganizerScannedFile {
  subtitles?: string[];
  path: string;
  fileName: string;
  root: string;
  relativePath: string;
  sizeBytes: number;
  modifiedMs: number | null;
}

export interface OrganizerScanResult {
  files: OrganizerScannedFile[];
  skippedExcluded: number;
  skippedOther: number;
  errors: string[];
  truncated: boolean;
  cancelled: boolean;
}

export interface OrganizerBatchFile {
  path: string;
  fileName: string;
  root?: string;
  relativePath?: string;
}

export interface OrganizerBatchIdentifyItem {
  path: string;
  fileName: string;
  result: OrganizerIdentifyResult | null;
  error: string | null;
}

export interface OrganizerBatchIdentifyResult {
  catalogAvailable: boolean;
  items: OrganizerBatchIdentifyItem[];
  message: string;
}

export interface InboxProgressPayload {
  itemId: string;
  title: string;
  fileName: string;
  copiedBytes: number;
  totalBytes: number;
  percent: number;
  phase: string;
  filesDone: number;
  filesTotal: number;
  message: string;
}

// Phase 2 — incremental library scanner
export interface LibraryScanRequest {
  roots: string[];
  excludes?: string[];
}

export interface LibraryScanRun {
  id: number;
  rootPath: string;
  volumeId: string;
  status: string;
  startedAt: number;
  finishedAt: number | null;
  discovered: number;
  processed: number;
  remaining: number;
  unchanged: number;
  added: number;
  modified: number;
  removed: number;
  skipped: number;
  errors: number;
  filesPerSecond: number;
  currentDir: string;
  lastProgressPath: string;
  message: string;
}

export interface LibraryScanRoot {
  path: string;
  normalizedPath: string;
  volumeId: string;
  status: string;
  lastRunId: number | null;
  lastScanAt: number | null;
  lastError: string;
  presentFiles: number;
  removedFiles: number;
}

export interface LibraryScanStatus {
  active: boolean;
  run: LibraryScanRun | null;
  roots: LibraryScanRoot[];
}

export interface LibraryScanFile {
  path: string;
  rootPath: string;
  relativePath: string;
  volumeId: string;
  fileName: string;
  sizeBytes: number;
  modifiedMs: number | null;
  role: string;
  status: string;
  firstSeenAt: number;
  lastSeenAt: number;
  removedAt: number | null;
}

// Library Health Phase 1 — read-only media verification
export interface LibraryHealthStartRequest {
  scope: 'all' | 'drive' | 'folder';
  driveId?: string | null;
  folderPath?: string | null;
  incremental?: boolean | null;
}

export interface LibraryHealthRun {
  id: number;
  scope: string;
  target: string;
  status: string;
  incremental: boolean;
  startedAt: number;
  finishedAt: number | null;
  recordsTotal: number;
  recordsChecked: number;
  recordsUnchanged: number;
  filesTotal: number;
  healthy: number;
  missing: number;
  offline: number;
  permissionDenied: number;
  pathChanged: number;
  corrupt: number;
  unknown: number;
  pending: number;
  recovered: number;
  currentPath: string;
  message: string;
}

export interface LibraryHealthSummary {
  recordsTotal: number;
  recordsVerified: number;
  recordsWithIssues: number;
  filesTotal: number;
  healthyFiles: number;
  missingFiles: number;
  offlineFiles: number;
  permissionDeniedFiles: number;
  pathChangedFiles: number;
  corruptFiles: number;
  unknownFiles: number;
  pendingFiles: number;
  lastVerifiedAt: number | null;
}

export interface LibraryHealthStatus {
  active: boolean;
  run: LibraryHealthRun | null;
  summary: LibraryHealthSummary;
}

export interface LibraryHealthFile {
  id: string;
  mediaId: string;
  expectedPath: string;
  resolvedPath: string | null;
  fileName: string;
  volumeId: string;
  volumeRoot: string;
  expectedSizeBytes: number | null;
  actualSizeBytes: number | null;
  modifiedMs: number | null;
  status: string;
  message: string;
  readable: boolean;
  sizeMatches: boolean | null;
  containerSignature: string;
  streamDecodable: string;
  recoveryState: string;
  recoveredFrom: string;
  candidates: string[];
  lastRunId: number | null;
  firstSeenAt: number;
  lastVerifiedAt: number;
}

export interface LibraryHealthConfirmPathRequest {
  mediaId: string;
  fileId: string;
  newPath: string;
}

export interface LibraryHealthRecord {
  mediaId: string;
  title: string;
  mediaType: string;
  animationFormat?: string | null;
  mediaRole: string | null;
  seriesId: string | null;
  seasonNumber: number | null;
  episodeNumber: number | null;
  status: string;
  filesTotal: number;
  filesHealthy: number;
  filesMissing: number;
  filesOffline: number;
  filesPermissionDenied: number;
  filesPathChanged: number;
  filesCorrupt: number;
  filesUnknown: number;
  filesPending: number;
  activeInLibrary: boolean;
  message: string;
  lastRunId: number | null;
  firstVerifiedAt: number | null;
  lastVerifiedAt: number | null;
  files: LibraryHealthFile[];
}

export interface LibraryHealthEvent {
  id: number;
  mediaId: string;
  fileId: string;
  runId: number | null;
  fromStatus: string;
  toStatus: string;
  path: string;
  message: string;
  createdAt: number;
}

export interface LibraryHealthRecordDetail {
  record: LibraryHealthRecord;
  events: LibraryHealthEvent[];
}

// Internal Trash / Recovery
export interface TrashItem {
  id: string;
  fileName: string;
  originalPath: string;
  originalVolumeId: string;
  originalDrive: string;
  trashedPath: string;
  sizeBytes: number;
  sha256: string;
  deletedAt: number;
  reason: string;
  jobId: string;
  mediaId: string;
  operation: string;
  /** `recoverable` | `restored` | `purged` */
  state: string;
  restoredAt: number | null;
  purgedAt: number | null;
  lastError: string;
  createdAt: number;
  filePresent: boolean;
  /** `recoverable` | `missing` | `restored` | `purged` */
  recoveryStatus: string;
}

export interface TrashBulkFailure {
  id: string;
  error: string;
}

export interface TrashBulkResult {
  purged: string[];
  failed: TrashBulkFailure[];
}
