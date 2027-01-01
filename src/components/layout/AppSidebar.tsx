import { useEffect, useState } from 'react';
import type { ComponentType } from 'react';
import {
  BadgeCheck,
  ChevronDown,
  CircleHelp,
  Clapperboard,
  CloudDownload,
  Database,
  Film,
  FolderInput,
  HardDrive,
  History,
  Layers,
  LayoutDashboard,
  ListChecks,
  ListVideo,
  PanelRightClose,
  PanelRightOpen,
  PlayCircle,
  Plus,
  Puzzle,
  ScanSearch,
  Settings,
  ShieldCheck,
  Shapes,
  Star,
  Trash2,
  Tv,
  Users,
} from 'lucide-react';
import type { NavTarget } from './navigation';

interface AppSidebarProps {
  collapsed: boolean;
  activeKey: string;
  counts: {
    all: number;
    movie: number;
    series: number;
    animation: number;
    animationMovie: number;
    animationSeries: number;
    favorites: number;
    incomplete: number;
  };
  actorsCount: number;
  drivesCount: number;
  activeJobs: number;
  tmdbConfigured: boolean | null;
  onNavigate: (target: NavTarget) => void;
  onToggleCollapse: () => void;
  onOpenSettings: () => void;
}

interface NavItem {
  key: string;
  label: string;
  icon: ComponentType<{ className?: string }>;
  target?: NavTarget;
  count?: number;
  badge?: 'warning';
  action?: 'settings';
}

interface NavGroup {
  id: string;
  label: string;
  items: NavItem[];
}

const GROUPS: NavGroup[] = [
  {
    id: 'main',
    label: 'اصلی',
    items: [
      {
        key: 'dashboard',
        label: 'داشبورد',
        icon: LayoutDashboard,
        target: { type: 'workspace', mode: 'dashboard' },
      },
    ],
  },
  {
    id: 'library',
    label: 'کتابخانه',
    items: [
      { key: 'library:all', label: 'همه آثار', icon: Clapperboard, target: { type: 'library', section: 'all' } },
      { key: 'library:movie', label: 'فیلم‌ها', icon: Film, target: { type: 'library', section: 'movie' } },
      { key: 'library:series', label: 'سریال‌ها', icon: Tv, target: { type: 'library', section: 'series' } },
      { key: 'library:animation', label: 'انیمیشن‌ها', icon: Shapes, target: { type: 'library', section: 'animation' } },
      { key: 'library:animation_movie', label: 'انیمیشن سینمایی', icon: Shapes, target: { type: 'library', section: 'animation_movie' } },
      { key: 'library:animation_series', label: 'انیمیشن سریالی', icon: ListVideo, target: { type: 'library', section: 'animation_series' } },
      { key: 'library:favorites', label: 'علاقه‌مندی‌ها', icon: Star, target: { type: 'library', section: 'favorites' } },
      { key: 'health', label: 'سلامت کتابخانه', icon: ShieldCheck, target: { type: 'workspace', mode: 'health' } },
      { key: 'recovery', label: 'بازیابی کتابخانه', icon: FolderInput, target: { type: 'workspace', mode: 'recovery' } },
    ],
  },
  {
    id: 'organizer',
    label: 'سازمان‌دهی',
    items: [
      { key: 'organizer:dashboard', label: 'داشبورد Organizer', icon: LayoutDashboard, target: { type: 'workspace', mode: 'organizer', section: 'dashboard' } },
      { key: 'organizer:scan', label: 'اسکن منابع', icon: ScanSearch, target: { type: 'workspace', mode: 'organizer', section: 'scan' } },
      { key: 'organizer:review', label: 'شناسایی و تطبیق', icon: CircleHelp, target: { type: 'workspace', mode: 'organizer', section: 'review' } },
      { key: 'organizer:preview', label: 'پیش‌نمایش سازمان‌دهی', icon: PlayCircle, target: { type: 'workspace', mode: 'organizer', section: 'preview' } },
      { key: 'organizer:report', label: 'اجرا و گزارش', icon: ListVideo, target: { type: 'workspace', mode: 'organizer', section: 'report' } },
      { key: 'incomplete', label: 'موارد ناقص و بازبینی', icon: ListChecks, target: { type: 'workspace', mode: 'incomplete' } },
      { key: 'inbox', label: 'پوشه‌های خام', icon: FolderInput, target: { type: 'workspace', mode: 'inbox' } },
      { key: 'add', label: 'افزودن عنوان جدید', icon: Plus, target: { type: 'workspace', mode: 'add' } },
      { key: 'actors', label: 'بازیگران و ترتیب', icon: Users, target: { type: 'workspace', mode: 'actors' } },
    ],
  },
  {
    id: 'storage',
    label: 'ذخیره‌سازی',
    items: [
      { key: 'drives', label: 'هاردها', icon: HardDrive, target: { type: 'workspace', mode: 'drives' } },
      { key: 'queue', label: 'صف انتقال', icon: ListVideo, target: { type: 'workspace', mode: 'queue' } },
      { key: 'history', label: 'تاریخچه انتقال', icon: History, target: { type: 'workspace', mode: 'history' } },
      { key: 'trash', label: 'سطل بازیافت', icon: Trash2, target: { type: 'workspace', mode: 'trash' } },
    ],
  },
  {
    id: 'data',
    label: 'منابع داده',
    items: [
      { key: 'f2m', label: 'پایگاه‌داده فیلم‌ها', icon: Database, target: { type: 'workspace', mode: 'f2m' } },
      { key: 'verify', label: 'اعتبارسنجی متادیتا', icon: BadgeCheck, target: { type: 'workspace', mode: 'verify' } },
      { key: 'extensions', label: 'افزونه‌ها و شبکه', icon: Puzzle, target: { type: 'extensions' } },
    ],
  },
  {
    id: 'system',
    label: 'سامانه',
    items: [
      { key: 'settings', label: 'تنظیمات', icon: Settings, action: 'settings' },
    ],
  },
];

export function AppSidebar({
  collapsed,
  activeKey,
  counts,
  actorsCount,
  drivesCount,
  activeJobs,
  tmdbConfigured,
  onNavigate,
  onToggleCollapse,
  onOpenSettings,
}: AppSidebarProps) {
  const activeGroup = GROUPS.find((group) => group.items.some((item) => item.key === activeKey))?.id ?? 'main';
  const [openGroups, setOpenGroups] = useState<Record<string, boolean>>({
    main: true,
    library: true,
    organizer: true,
    storage: true,
    data: false,
    system: true,
  });

  useEffect(() => {
    if (!collapsed) {
      setOpenGroups((prev) => (prev[activeGroup] ? prev : { ...prev, [activeGroup]: true }));
    }
  }, [activeGroup, collapsed]);

  const toggleGroup = (id: string) => {
    setOpenGroups((prev) => ({ ...prev, [id]: !prev[id] }));
  };

  const countFor = (item: NavItem): number | undefined => {
    if (item.key === 'library:all') return counts.all;
    if (item.key === 'library:movie') return counts.movie;
    if (item.key === 'library:series') return counts.series;
    if (item.key === 'library:animation') return counts.animation;
    if (item.key === 'library:animation_movie') return counts.animationMovie;
    if (item.key === 'library:animation_series') return counts.animationSeries;
    if (item.key === 'library:favorites') return counts.favorites;
    if (item.key === 'incomplete') return counts.incomplete;
    if (item.key === 'actors') return actorsCount;
    if (item.key === 'drives') return drivesCount;
    if (item.key === 'queue') return activeJobs;
    return undefined;
  };

  const handleItem = (item: NavItem) => {
    if (item.action === 'settings') {
      onOpenSettings();
      return;
    }
    if (item.target) onNavigate(item.target);
  };

  return (
    <aside
      className="flex h-full shrink-0 flex-col border-l select-none transition-[width] duration-150"
      style={{
        width: collapsed ? 'var(--sidebar-collapsed)' : 'var(--sidebar-width)',
        background: 'var(--surface)',
        borderColor: 'var(--border)',
      }}
    >
      <div
        className="flex h-14 shrink-0 items-center justify-between border-b px-3"
        style={{ borderColor: 'var(--border)' }}
      >
        <div className={`flex min-w-0 items-center gap-2.5 ${collapsed ? 'mx-auto' : ''}`}>
          <div
            className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg"
            style={{ background: 'var(--accent-soft)', color: 'var(--accent)' }}
          >
            <Clapperboard className="h-4 w-4" />
          </div>
          {!collapsed ? (
            <div className="min-w-0">
              <p className="truncate text-[14px] font-semibold tracking-tight" style={{ color: 'var(--text)' }}>
                EXOBOX
              </p>
              <p className="truncate text-[10px] leading-tight" style={{ color: 'var(--text-muted)' }}>
                سینماتک مک
              </p>
            </div>
          ) : null}
        </div>
        {!collapsed ? (
          <button
            type="button"
            onClick={onToggleCollapse}
            title="جمع کردن نوار کناری"
            className="rounded-md p-1.5 transition-colors hover:bg-white/[0.06]"
            style={{ color: 'var(--text-muted)' }}
          >
            <PanelRightClose className="h-4 w-4" />
          </button>
        ) : null}
      </div>

      {collapsed ? (
        <div className="flex justify-center py-2">
          <button
            type="button"
            onClick={onToggleCollapse}
            title="باز کردن نوار کناری"
            className="rounded-md p-1.5 transition-colors hover:bg-white/[0.06]"
            style={{ color: 'var(--text-muted)' }}
          >
            <PanelRightOpen className="h-4 w-4" />
          </button>
        </div>
      ) : null}

      <nav className="exo-scroll flex-1 overflow-y-auto px-2 py-3">
        {GROUPS.map((group) => {
          const isOpen = collapsed || openGroups[group.id];
          return (
            <div key={group.id} className="mb-3 last:mb-0">
              {!collapsed ? (
                <button
                  type="button"
                  onClick={() => toggleGroup(group.id)}
                  className="flex w-full items-center justify-between px-2 py-1.5 text-right"
                >
                  <span className="exo-section-label">{group.label}</span>
                  <ChevronDown
                    className={`h-3 w-3 transition-transform ${isOpen ? '' : '-rotate-90'}`}
                    style={{ color: 'var(--text-muted)' }}
                  />
                </button>
              ) : (
                <div className="mx-auto my-2 h-px w-6" style={{ background: 'var(--border)' }} />
              )}
              {isOpen ? (
                <div className="space-y-0.5">
                  {group.items.map((item) => {
                    const Icon = item.icon;
                    const isActive = activeKey === item.key;
                    const count = countFor(item);
                    return (
                      <button
                        key={item.key}
                        type="button"
                        title={collapsed ? item.label : undefined}
                        onClick={() => handleItem(item)}
                        className={`flex w-full items-center rounded-md text-[12.5px] transition-colors focus-visible:outline-none focus-visible:ring-2 ${
                          collapsed ? 'justify-center px-0 py-2' : 'justify-between px-2.5 py-2'
                        }`}
                        style={
                          isActive
                            ? { background: 'var(--accent-soft)', color: 'var(--text)', fontWeight: 500 }
                            : { color: 'var(--text-secondary)' }
                        }
                        onMouseEnter={(event) => {
                          if (!isActive) event.currentTarget.style.background = 'rgba(255,255,255,0.04)';
                        }}
                        onMouseLeave={(event) => {
                          if (!isActive) event.currentTarget.style.background = 'transparent';
                        }}
                      >
                        <span className={`flex min-w-0 items-center ${collapsed ? '' : 'gap-2.5'}`}>
                          <Icon
                            className="h-4 w-4 shrink-0"
                            {...(isActive ? { style: { color: 'var(--accent)' } } : {})}
                          />
                          {!collapsed ? <span className="truncate">{item.label}</span> : null}
                        </span>
                        {!collapsed && count !== undefined ? (
                          <span
                            className="font-mono-num text-[10.5px]"
                            style={{ color: item.key === 'incomplete' && count > 0 ? 'var(--warning)' : 'var(--text-muted)' }}
                          >
                            {count}
                          </span>
                        ) : null}
                      </button>
                    );
                  })}
                </div>
              ) : null}
            </div>
          );
        })}
        {!collapsed ? (
          <button
            type="button"
            onClick={() => onNavigate({ type: 'extensions' })}
            className="mt-2 flex w-full items-center gap-2 rounded-md border px-2.5 py-2 text-[11.5px]"
            style={{ borderColor: 'var(--border)', color: 'var(--text-secondary)' }}
          >
            <FolderInput className="h-3.5 w-3.5 shrink-0" />
            <span>افزودن پوشه HTML</span>
          </button>
        ) : null}
      </nav>

      {!collapsed ? (
        <div className="shrink-0 border-t px-3 py-2.5" style={{ borderColor: 'var(--border)' }}>
          <div className="flex items-center gap-2 text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
            <CloudDownload className="h-3.5 w-3.5" />
            <span className="truncate">
              {tmdbConfigured === null
                ? 'وضعیت سرویس‌ها در حال بررسی'
                : tmdbConfigured
                ? 'TMDB متصل است'
                : 'TMDB بدون کلید محیطی'}
            </span>
          </div>
        </div>
      ) : null}
    </aside>
  );
}
