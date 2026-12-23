import {
  AlertCircle,
  BadgeCheck,
  CheckCircle2,
  Clapperboard,
  CloudDownload,
  Download,
  Film,
  FolderInput,
  HardDrive,
  Inbox,
  Layers,
  PanelRightClose,
  Plus,
  Settings,
  Shapes,
  SlidersHorizontal,
  Tv,
  Users,
} from 'lucide-react';
import type { SidebarFilter, WorkspaceMode } from '../types/media';

interface SidebarProps {
  workspaceMode: WorkspaceMode;
  activeFilter: SidebarFilter;
  selectedGenre: string | null;
  genres: Array<{ name: string; count: number }>;
  counts: {
    all: number;
    movie: number;
    series: number;
    animation: number;
    incomplete: number;
    complete: number;
  };
  siteProfilesCount: number;
  actorsCount: number;
  drivesCount: number;
  onSelectWorkspaceMode: (mode: WorkspaceMode) => void;
  onSelectFilter: (filter: SidebarFilter) => void;
  onSelectGenre: (genre: string | null) => void;
  onOpenHtmlImport: () => void;
  onOpenSettings: () => void;
  onExportLibrary: () => void;
  onCollapse?: () => void;
  tmdbConfigured: boolean | null;
}

export function Sidebar({
  workspaceMode,
  activeFilter,
  selectedGenre,
  genres,
  counts,
  siteProfilesCount,
  actorsCount,
  drivesCount,
  onSelectWorkspaceMode,
  onSelectFilter,
  onSelectGenre,
  onOpenHtmlImport,
  onOpenSettings,
  onExportLibrary,
  onCollapse,
  tmdbConfigured,
}: SidebarProps) {
  const libraryNav: Array<{
    id: SidebarFilter;
    label: string;
    count: number;
    icon: typeof Layers;
  }> = [
    { id: 'all', label: 'همه موارد', count: counts.all, icon: Layers },
    { id: 'movie', label: 'فیلم‌ها', count: counts.movie, icon: Film },
    { id: 'series', label: 'سریال‌ها', count: counts.series, icon: Tv },
    { id: 'animation', label: 'انیمیشن‌ها', count: counts.animation, icon: Shapes },
    { id: 'complete', label: 'کامل‌شده‌ها', count: counts.complete, icon: CheckCircle2 },
    { id: 'incomplete', label: 'نیازمند تکمیل', count: counts.incomplete, icon: AlertCircle },
  ];

  return (
    <aside className="flex h-full w-60 shrink-0 flex-col border-l border-white/[0.08] bg-[#191f2a]/90 backdrop-blur-xl select-none">
      {/* Brand Header */}
      <div className="flex items-center justify-between px-4 py-3.5 border-b border-white/[0.06]">
        <div className="flex items-center gap-2.5 min-w-0">
          <div className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg bg-white/[0.07] border border-white/[0.08] text-[#2997d5]">
            <Clapperboard className="h-3.5 w-3.5" />
          </div>
          <span className="text-[14.5px] font-semibold tracking-tight text-white whitespace-nowrap truncate">
            سینماتک مک
          </span>
        </div>

        {onCollapse ? (
          <button
            type="button"
            onClick={onCollapse}
            title="جمع کردن نوار کناری"
            className="rounded-lg p-1.5 text-white/45 hover:bg-white/[0.07] hover:text-white transition-colors"
          >
            <PanelRightClose className="h-4 w-4" />
          </button>
        ) : null}
      </div>

      {/* Scrollable Navigation */}
      <div className="flex-1 overflow-y-auto px-3 py-4 space-y-6">
        <div className="space-y-1">
          <p className="px-2.5 pb-1.5 text-[11px] font-medium text-white/40">فضای مرتب‌سازی</p>
          <button
            type="button"
            onClick={() => onSelectWorkspaceMode('incomplete')}
            className={`flex w-full items-center justify-between rounded-lg px-2.5 py-2 text-[13px] transition-colors mac-ease focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[#2997d5] ${
              workspaceMode === 'incomplete'
                ? 'bg-[#2997d5]/18 text-white font-medium'
                : 'text-white/75 hover:bg-white/[0.05] hover:text-white'
            }`}
          >
            <span className="flex items-center gap-2.5 min-w-0">
              <SlidersHorizontal
                className={`h-4 w-4 shrink-0 ${
                  workspaceMode === 'incomplete' ? 'text-[#2997d5]' : 'text-amber-300/80'
                }`}
              />
              <span className="truncate">مرتب‌سازی ناقص‌ها</span>
            </span>
            <span className="font-mono-num text-[11px] text-amber-300/90">
              {counts.incomplete}
            </span>
          </button>

          <button
            type="button"
            onClick={() => onSelectWorkspaceMode('add')}
            className={`flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-[13px] transition-colors mac-ease focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[#2997d5] ${
              workspaceMode === 'add'
                ? 'bg-[#2997d5]/18 text-white font-medium'
                : 'text-white/75 hover:bg-white/[0.05] hover:text-white'
            }`}
          >
            <Plus
              className={`h-4 w-4 shrink-0 ${
                workspaceMode === 'add' ? 'text-[#2997d5]' : 'text-white/50'
              }`}
            />
            <span className="truncate">افزودن عنوان جدید</span>
          </button>

          <button
            type="button"
            onClick={() => onSelectWorkspaceMode('actors')}
            className={`flex w-full items-center justify-between rounded-lg px-2.5 py-2 text-[13px] transition-colors mac-ease focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[#2997d5] ${
              workspaceMode === 'actors'
                ? 'bg-[#2997d5]/18 text-white font-medium'
                : 'text-white/75 hover:bg-white/[0.05] hover:text-white'
            }`}
          >
            <span className="flex items-center gap-2.5 min-w-0">
              <Users
                className={`h-4 w-4 shrink-0 ${
                  workspaceMode === 'actors' ? 'text-[#2997d5]' : 'text-white/50'
                }`}
              />
              <span className="truncate">بازیگران و ترتیب</span>
            </span>
            <span className="font-mono-num text-[11px] text-white/40">{actorsCount}</span>
          </button>

          <button
            type="button"
            onClick={() => onSelectWorkspaceMode('drives')}
            className={`flex w-full items-center justify-between rounded-lg px-2.5 py-2 text-[13px] transition-colors mac-ease focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[#2997d5] ${
              workspaceMode === 'drives'
                ? 'bg-[#2997d5]/18 text-white font-medium'
                : 'text-white/75 hover:bg-white/[0.05] hover:text-white'
            }`}
          >
            <span className="flex items-center gap-2.5 min-w-0">
              <HardDrive
                className={`h-4 w-4 shrink-0 ${
                  workspaceMode === 'drives' ? 'text-[#2997d5]' : 'text-white/50'
                }`}
              />
              <span className="truncate">هاردها و انتقال</span>
            </span>
            <span className="font-mono-num text-[11px] text-white/40">{drivesCount}</span>
          </button>

          <button
            type="button"
            onClick={() => onSelectWorkspaceMode('verify')}
            className={`flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-[13px] transition-colors mac-ease focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[#2997d5] ${
              workspaceMode === 'verify'
                ? 'bg-[#2997d5]/18 text-white font-medium'
                : 'text-white/75 hover:bg-white/[0.05] hover:text-white'
            }`}
          >
            <BadgeCheck
              className={`h-4 w-4 shrink-0 ${
                workspaceMode === 'verify' ? 'text-[#2997d5]' : 'text-white/50'
              }`}
            />
            <span className="truncate">اعتبارسنجی متادیتا</span>
          </button>

          <button
            type="button"
            onClick={() => onSelectWorkspaceMode('inbox')}
            className={`flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-[13px] transition-colors mac-ease focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[#2997d5] ${
              workspaceMode === 'inbox'
                ? 'bg-[#2997d5]/18 text-white font-medium'
                : 'text-white/75 hover:bg-white/[0.05] hover:text-white'
            }`}
          >
                        <Inbox
                className={`h-4 w-4 shrink-0 ${
                  workspaceMode === 'inbox' ? 'text-[#2997d5]' : 'text-white/50'
                }`}
              />
              <span className="truncate">پوشه‌های خام</span>
          </button>

          <button
            type="button"
            onClick={() => onSelectWorkspaceMode('f2m')}
            className={`flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-[13px] transition-colors mac-ease focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[#2997d5] ${
              workspaceMode === 'f2m'
                ? 'bg-[#2997d5]/18 text-white font-medium'
                : 'text-white/75 hover:bg-white/[0.05] hover:text-white'
            }`}
          >
            <CloudDownload
              className={`h-4 w-4 shrink-0 ${
                workspaceMode === 'f2m' ? 'text-[#2997d5]' : 'text-white/50'
              }`}
            />
            <span className="truncate">کاتالوگ فیلم‌۲مدیا و زردفیلم</span>
          </button>
        </div>

        <div>
          <p className="px-2.5 pb-1.5 text-[11px] font-medium text-white/40">آرشیو</p>
          <nav className="space-y-0.5">
            {libraryNav.map((item) => {
              const Icon = item.icon;
              const isActive =
                workspaceMode === 'library' && activeFilter === item.id && !selectedGenre;
              return (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => {
                    onSelectWorkspaceMode('library');
                    onSelectGenre(null);
                    onSelectFilter(item.id);
                  }}
                  className={`flex w-full items-center justify-between rounded-lg px-2.5 py-2 text-[13px] transition-colors mac-ease focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[#2997d5] ${
                    isActive
                      ? 'bg-[#2997d5]/18 text-white font-medium'
                      : 'text-white/70 hover:bg-white/[0.05] hover:text-white'
                  }`}
                >
                  <span className="flex items-center gap-2.5 min-w-0">
                    <Icon
                      className={`h-4 w-4 shrink-0 ${
                        isActive ? 'text-[#2997d5]' : 'text-white/45'
                      }`}
                    />
                    <span className="truncate">{item.label}</span>
                  </span>
                  <span className="font-mono-num text-[11px] text-white/40">{item.count}</span>
                </button>
              );
            })}
          </nav>
        </div>

        {genres.length > 0 ? (
          <div>
            <div className="flex items-center justify-between px-2.5 pb-1.5">
              <p className="text-[11px] font-medium text-white/40">ژانرها</p>
              {selectedGenre ? (
                <button
                  type="button"
                  onClick={() => onSelectGenre(null)}
                  className="text-[11px] text-[#2997d5] hover:underline"
                >
                  پاک کردن
                </button>
              ) : null}
            </div>
            <div className="space-y-0.5">
              {genres.map((genre) => {
                const isActive =
                  workspaceMode === 'library' && selectedGenre === genre.name;
                return (
                  <button
                    key={genre.name}
                    type="button"
                    onClick={() => {
                      onSelectWorkspaceMode('library');
                      onSelectGenre(isActive ? null : genre.name);
                    }}
                    className={`flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 text-[12.5px] transition-colors mac-ease focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[#2997d5] ${
                      isActive
                        ? 'bg-[#2997d5]/18 text-white font-medium'
                        : 'text-white/65 hover:bg-white/[0.05] hover:text-white'
                    }`}
                  >
                    <span className="truncate">{genre.name}</span>
                    <span className="font-mono-num text-[11px] text-white/35">
                      {genre.count}
                    </span>
                  </button>
                );
              })}
            </div>
          </div>
        ) : null}
      </div>

      {/* Bottom Workspace Actions */}
      <div className="border-t border-white/[0.07] p-3 space-y-2">
        <button
          type="button"
          onClick={onOpenHtmlImport}
          className="flex w-full items-center justify-center gap-2 rounded-lg bg-white/[0.07] border border-white/[0.08] px-3 py-2 text-[12.5px] font-medium text-white/90 hover:bg-white/[0.11] transition-colors whitespace-nowrap"
        >
          <FolderInput className="h-4 w-4 text-[#2997d5] shrink-0" />
          <span>ورود پوشه HTML</span>
        </button>

        <button
          type="button"
          onClick={onOpenSettings}
          className="flex w-full items-center justify-between rounded-lg border border-white/[0.08] bg-white/[0.04] px-3 py-2 text-[12.5px] text-white/85 hover:bg-white/[0.09] transition-colors whitespace-nowrap"
        >
          <span className="flex items-center gap-2 min-w-0">
            <Settings className="h-3.5 w-3.5 text-[#2997d5] shrink-0" />
            <span className="truncate">تنظیمات و آموزش سایت‌ها</span>
          </span>
          {siteProfilesCount > 0 ? (
            <span className="font-mono-num text-[11px] text-white/45 shrink-0">
              {siteProfilesCount}
            </span>
          ) : null}
        </button>

        <button
          type="button"
          onClick={onExportLibrary}
          className="flex w-full items-center justify-center gap-2 rounded-lg px-3 py-1.5 text-[12px] text-white/55 hover:bg-white/[0.04] hover:text-white/85 transition-colors whitespace-nowrap"
        >
          <Download className="h-3.5 w-3.5 shrink-0" />
          <span>خروجی فهرست JSON</span>
        </button>

        {tmdbConfigured !== null ? (
          <p className="pt-1 text-center text-[11px] text-white/35">
            {tmdbConfigured ? 'اتصال TMDB آماده است' : 'TMDB: نیازمند کلید محیطی'}
          </p>
        ) : null}
      </div>
    </aside>
  );
}
