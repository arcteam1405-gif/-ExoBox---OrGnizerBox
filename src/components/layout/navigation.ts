import type { WorkspaceMode } from '../../types/media';

export type LibrarySection = 'all' | 'movie' | 'series' | 'animation' | 'animation_movie' | 'animation_series' | 'kids' | 'favorites';

export type NavTarget =
  | { type: 'workspace'; mode: WorkspaceMode; section?: string }
  | { type: 'library'; section: LibrarySection }
  | { type: 'extensions' };

export const LIBRARY_SECTION_LABELS: Record<LibrarySection, string> = {
  all: 'همه آثار',
  movie: 'فیلم‌ها',
  series: 'سریال‌ها',
  animation: 'انیمیشن',
  animation_movie: 'انیمیشن سینمایی',
  animation_series: 'انیمیشن سریالی',
  kids: 'کودکان',
  favorites: 'علاقه‌مندی‌ها',
};

export const WORKSPACE_LABELS: Record<WorkspaceMode, string> = {
  dashboard: 'داشبورد',
  library: 'کتابخانه',
  organizer: 'سازمان‌دهنده هوشمند',
  incomplete: 'سازمان‌دهی و بازبینی',
  add: 'افزودن عنوان جدید',
  actors: 'بازیگران و ترتیب',
  drives: 'هاردها',
  queue: 'صف انتقال',
  history: 'تاریخچه انتقال',
  trash: 'سطل بازیافت',
  verify: 'اعتبارسنجی متادیتا',
  inbox: 'اسکن و شناسایی',
  health: 'سلامت کتابخانه',
  recovery: 'بازیابی کتابخانه',
  f2m: 'پایگاه‌داده فیلم‌ها و اسکرپر',
};
