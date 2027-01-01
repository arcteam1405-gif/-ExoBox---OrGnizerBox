export type MediaType = 'movie' | 'series' | 'animation';
export type AnimationFormat = 'movie' | 'series';

export interface CastMember {
  name: string;
  character?: string;
}

export interface ActorProfile {
  id: string;
  name: string;
  originalName?: string;
  photoUrl: string;
  bio: string;
  nationality?: string;
  tmdbPersonId?: number | null;
  customOrder: number;
  createdAt: number;
}

export interface SeasonInfo {
  seasonNumber: number;
  episodeCount: number;
  folderName?: string;
  episodeFiles?: string[];
  /** مسیر مطلق پوشه فصل روی دیسک پس از مرتب‌سازی. */
  folderPath?: string;
}

export interface MediaFileMeta {
  primaryFileName?: string;
  totalSizeBytes?: number;
  format?: string;
  sourcePathHint?: string;
  seasonFoldersCount?: number;
  importedAt?: number;
  /** مسیر مطلق فایل ویدیویی اصلی پس از انتقال. */
  primaryFilePath?: string;
  posterPath?: string;
  /** Backend file state measured on disk for the local poster path. */
  posterState?: string;
  trailerPath?: string;
  /** Backend file state measured on disk for the local trailer path. */
  trailerState?: string;
  metadataPath?: string;
}

export type OrganizationStatus = 'unassigned' | 'ready' | 'moved';

export type DriveCategoryKey = 'movie' | 'series' | 'animation_movie' | 'animation_series';

export interface StorageDrive {
  id: string;
  name: string;
  rootLabel: string;
  capacityGB: number;
  usedGB: number;
  allowedCategories: DriveCategoryKey[];
  preferredCountries: string[];
  pathTemplate: string;
  isDefault?: boolean;
  createdAt: number;
}

export interface RoutingPlan {
  drive: StorageDrive | null;
  categoryKey: DriveCategoryKey;
  relativeFolderPath: string;
  fullDisplayPath: string;
  reason: string;
}

export interface MediaItem {
  id: string;
  mediaType: MediaType;
  animationFormat?: AnimationFormat;
  title: string;
  originalTitle?: string;
  year: number | null;
  rating: number;
  /** رده سنی محتوا (مثل PG، TV-Y7 یا «همه سنین»). */
  ageRating?: string | null;
  /** محتوای مناسب کودکان؛ مسیر و هارد آن جدا می‌شود. */
  isKids?: boolean;
  /** تعداد قسمت‌های ثبت‌شده کمتر از تعداد اعلام‌شده است. */
  needsReview?: boolean;
  runtime?: number | null;
  seasonsCount?: number | null;
  episodesCount?: number | null;
  seasons?: SeasonInfo[];
  director: string;
  cast: CastMember[];
  genres: string[];
  countries?: string[];
  overview: string;
  posterUrl: string;
  backdropUrl?: string;
  trailerUrl: string;
  folderName?: string;
  sourceHtmlName?: string;
  mediaFiles?: MediaFileMeta;
  /** مسیر واقعی فایل یا پوشه روی دیسک (منبع حقیقت بک‌اند). */
  sourcePath?: string | null;
  driveId?: string | null;
  targetFolderPath?: string;
  organizationStatus?: OrganizationStatus;
  tmdbId?: number | null;
  customOrder: number;
  notes?: string;
  /** Series identity extension (nullable for existing movie records). */
  seriesId?: string | null;
  seasonNumber?: number | null;
  episodeNumber?: number | null;
  episodeNumbers?: number[] | null;
  episodeDate?: string | null;
  episodeTitle?: string | null;
  mediaRole?: string | null;
  /** کاربر نوع اثر را دستی تعیین کرده؛ بازبینی خودکار نباید آن را بازنویسی کند. */
  classificationOverride?: boolean;
  createdAt: number;
}

export type SortField =
  | 'custom'
  | 'title'
  | 'year'
  | 'rating'
  | 'director'
  | 'country'
  | 'createdAt';
export type SortDirection = 'asc' | 'desc';
export type ViewMode = 'grid' | 'list';
export type WorkspaceMode =
  | 'dashboard'
  | 'library'
  | 'organizer'
  | 'incomplete'
  | 'add'
  | 'actors'
  | 'drives'
  | 'queue'
  | 'history'
  | 'trash'
  | 'verify'
  | 'inbox'
  | 'health'
  | 'recovery'
  | 'f2m';
export type SidebarFilter = 'all' | 'movie' | 'series' | 'animation' | 'animation_movie' | 'animation_series' | 'incomplete' | 'complete';

export interface TmdbSearchResult {
  tmdbId: number;
  mediaType: MediaType;
  title: string;
  originalTitle: string;
  year: number | null;
  posterUrl: string;
  backdropUrl: string;
  overview: string;
  rating: number;
}

export interface TmdbDetailsResult extends TmdbSearchResult {
  runtime: number | null;
  seasonsCount: number | null;
  episodesCount: number | null;
  seasons?: SeasonInfo[];
  genres: string[];
  countries?: string[];
  director: string;
  cast: CastMember[];
  trailerUrl: string;
}

export interface TmdbPersonResult {
  tmdbPersonId: number;
  name: string;
  originalName: string;
  photoUrl: string;
  bio: string;
  nationality: string;
  knownForDepartment?: string;
}
