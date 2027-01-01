import { useEffect, useMemo, useRef, useState } from 'react';
import {
  ArrowDown,
  ArrowUp,
  Check,
  ExternalLink,
  Film,
  Filter,
  ImagePlus,
  Loader2,
  Plus,
  Search,
  Sparkles,
  Trash2,
  User,
  Users,
  X,
} from 'lucide-react';
import type { ActorProfile, MediaItem, TmdbPersonResult } from '../types/media';
import { getWorksForActor, normalizeActorKey } from '../utils/actors';
import { fetchTmdbPerson, searchTmdbPerson } from '../lib/desktop/api';
import { isSeriesLike } from '../lib/desktop/mediaKind';
import { PosterImage } from './PosterImage';

interface ActorsWorkspaceProps {
  actors: ActorProfile[];
  library: MediaItem[];
  tmdbConfigured: boolean | null;
  onSaveActors: (next: ActorProfile[]) => void;
  onFilterLibraryByActor: (actorName: string) => void;
  onSelectWorkInLibrary: (itemId: string) => void;
}

type ActorSort = 'custom' | 'name' | 'works';

function getInitials(name: string): string {
  const parts = name.trim().split(/\s+/).filter(Boolean);
  if (parts.length === 0) return 'ب';
  if (parts.length === 1) return parts[0].slice(0, 2).toUpperCase();
  return `${parts[0][0]}${parts[parts.length - 1][0]}`.toUpperCase();
}

function normalizeNameKey(name: string): string {
  return name
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9\u0600-\u06FF]+/gi, ' ')
    .trim();
}

function isLatinText(value: string): boolean {
  return /[A-Za-z]/.test(value) && !/[\u0600-\u06FF]/.test(value);
}

export function ActorsWorkspace({
  actors,
  library,
  tmdbConfigured,
  onSaveActors,
  onFilterLibraryByActor,
  onSelectWorkInLibrary,
}: ActorsWorkspaceProps) {
  const [selectedActorId, setSelectedActorId] = useState<string | null>(
    () => actors[0]?.id ?? null
  );
  const [searchQuery, setSearchQuery] = useState('');
  const [sortBy, setSortBy] = useState<ActorSort>('custom');
  const [addingNew, setAddingNew] = useState(false);
  const [newName, setNewName] = useState('');
  const [newOriginalName, setNewOriginalName] = useState('');
  const [newNationality, setNewNationality] = useState('');

  const [tmdbSearching, setTmdbSearching] = useState(false);
  const [tmdbResults, setTmdbResults] = useState<TmdbPersonResult[]>([]);
  const [tmdbApplyingId, setTmdbApplyingId] = useState<number | null>(null);
  const [tmdbError, setTmdbError] = useState<string | null>(null);
  const [photoLoadError, setPhotoLoadError] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [autoPhotoRunning, setAutoPhotoRunning] = useState(false);
  const [autoPhotoProgress, setAutoPhotoProgress] = useState<{
    done: number;
    total: number;
    updated: number;
    skipped: number;
  } | null>(null);
  const [autoPhotoNote, setAutoPhotoNote] = useState<string | null>(null);
  const autoPhotoStopRef = useRef(false);

  const photoInputRef = useRef<HTMLInputElement>(null);

  // Build filmography counts once per actors/library update
  const worksByActorId = useMemo(() => {
    const map = new Map<string, MediaItem[]>();
    for (const actor of actors) {
      map.set(actor.id, getWorksForActor(actor, library));
    }
    return map;
  }, [actors, library]);

  const filteredActors = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    const filtered = actors.filter((a) => {
      if (!q) return true;
      return (
        a.name.toLowerCase().includes(q) ||
        (a.originalName || '').toLowerCase().includes(q) ||
        (a.nationality || '').toLowerCase().includes(q)
      );
    });

    return [...filtered].sort((a, b) => {
      if (sortBy === 'name') {
        return a.name.localeCompare(b.name, 'fa');
      }
      if (sortBy === 'works') {
        const countDiff =
          (worksByActorId.get(b.id)?.length || 0) - (worksByActorId.get(a.id)?.length || 0);
        return countDiff !== 0 ? countDiff : a.customOrder - b.customOrder;
      }
      return a.customOrder - b.customOrder;
    });
  }, [actors, searchQuery, sortBy, worksByActorId]);

  const selectedActor = useMemo(() => {
    const direct = actors.find((a) => a.id === selectedActorId);
    if (direct) return direct;
    return filteredActors[0] ?? actors[0] ?? null;
  }, [actors, filteredActors, selectedActorId]);

  useEffect(() => {
    setPhotoLoadError(false);
    setConfirmDelete(false);
    setTmdbResults([]);
    setTmdbError(null);
  }, [selectedActor?.id]);

  const updateSelectedActor = (patch: Partial<ActorProfile>) => {
    if (!selectedActor) return;
    onSaveActors(
      actors.map((a) => (a.id === selectedActor.id ? { ...a, ...patch } : a))
    );
  };

  const handleMoveActor = (actorId: string, dir: 'up' | 'down') => {
    const ordered = [...actors].sort((a, b) => a.customOrder - b.customOrder);
    const idx = ordered.findIndex((a) => a.id === actorId);
    if (idx === -1) return;
    const targetIdx = dir === 'up' ? idx - 1 : idx + 1;
    if (targetIdx < 0 || targetIdx >= ordered.length) return;

    const swapped = [...ordered];
    const [moved] = swapped.splice(idx, 1);
    swapped.splice(targetIdx, 0, moved);

    onSaveActors(
      swapped.map((a, index) => ({
        ...a,
        customOrder: index + 1,
      }))
    );
  };

  const handleCreateActor = (e: React.FormEvent) => {
    e.preventDefault();
    const clean = newName.trim();
    if (!clean) return;
    const duplicate = actors.find(
      (a) => normalizeActorKey(a.name) === normalizeActorKey(clean)
    );
    if (duplicate) {
      setSelectedActorId(duplicate.id);
      setAddingNew(false);
      setNewName('');
      setNewOriginalName('');
      setNewNationality('');
      return;
    }

    const nextOrder = actors.reduce((m, a) => Math.max(m, a.customOrder || 0), 0) + 1;
    const created: ActorProfile = {
      id: `actor-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
      name: clean,
      originalName: newOriginalName.trim(),
      photoUrl: '',
      bio: '',
      nationality: newNationality.trim(),
      tmdbPersonId: null,
      customOrder: nextOrder,
      createdAt: Date.now(),
    };
    onSaveActors([...actors, created]);
    setSelectedActorId(created.id);
    setAddingNew(false);
    setNewName('');
    setNewOriginalName('');
    setNewNationality('');
  };

  const handleDeleteActor = (id: string) => {
    const remaining = actors.filter((a) => a.id !== id);
    onSaveActors(remaining);
    if (selectedActorId === id) {
      setSelectedActorId(remaining[0]?.id ?? null);
    }
    setConfirmDelete(false);
  };

  const handlePhotoUpload = (file: File | undefined) => {
    if (!file || !selectedActor) return;
    const reader = new FileReader();
    reader.onload = () => {
      setPhotoLoadError(false);
      updateSelectedActor({ photoUrl: String(reader.result || '') });
    };
    reader.readAsDataURL(file);
  };

  const handleSearchTmdbPerson = async () => {
    if (!selectedActor) return;
    const q = (selectedActor.originalName || selectedActor.name).trim();
    if (!q) return;

    setTmdbSearching(true);
    setTmdbError(null);
    setTmdbResults([]);
    try {
      const data = await searchTmdbPerson(q);
      const list: TmdbPersonResult[] = Array.isArray(data.results) ? data.results : [];
      if (list.length === 0) {
        setTmdbError('نتیجه‌ای در TMDB یافت نشد. نام انگلیسی بازیگر را بررسی کنید.');
      } else if (list.length === 1) {
        await handleApplyTmdbPerson(list[0].tmdbPersonId);
      } else {
        setTmdbResults(list);
      }
    } catch (err) {
      setTmdbError(err instanceof Error ? err.message : 'خطا در ارتباط با TMDB');
    } finally {
      setTmdbSearching(false);
    }
  };

  const handleApplyTmdbPerson = async (personId: number) => {
    if (!selectedActor) return;
    setTmdbApplyingId(personId);
    setTmdbError(null);
    try {
      const details: TmdbPersonResult & { message?: string } =
        await fetchTmdbPerson(personId);
      setPhotoLoadError(false);
      updateSelectedActor({
        originalName: details.originalName || selectedActor.originalName,
        photoUrl: details.photoUrl || selectedActor.photoUrl,
        bio: details.bio || selectedActor.bio,
        nationality: details.nationality || selectedActor.nationality,
        tmdbPersonId: details.tmdbPersonId,
      });
      setTmdbResults([]);
    } catch (err) {
      setTmdbError(err instanceof Error ? err.message : 'خطا در اعمال اطلاعات بازیگر');
    } finally {
      setTmdbApplyingId(null);
    }
  };

  const handleAutoFetchPhotos = async () => {
    if (autoPhotoRunning || tmdbConfigured === false) return;
    const targets = actors.filter((a) => !a.photoUrl.trim());
    if (targets.length === 0) {
      setAutoPhotoNote('همه بازیگران عکس دارند.');
      return;
    }
    setAutoPhotoRunning(true);
    setAutoPhotoNote(null);
    setTmdbError(null);
    autoPhotoStopRef.current = false;
    let working = actors.map((a) => ({ ...a }));
    let updated = 0;
    let skipped = 0;
    const total = targets.length;
    setAutoPhotoProgress({ done: 0, total, updated, skipped });
    try {
      for (const target of targets) {
        if (autoPhotoStopRef.current) break;
        try {
          let personId = target.tmdbPersonId ?? null;
          let photoUrl = '';
          if (!personId) {
            const query = (target.originalName || target.name).trim();
            if (!query) {
              skipped++;
              continue;
            }
            const data = await searchTmdbPerson(query);
            const list = Array.isArray(data.results) ? data.results : [];
            const qKey = normalizeNameKey(query);
            const exact = list.find(
              (p) =>
                normalizeNameKey(p.name) === qKey ||
                normalizeNameKey(p.originalName || '') === qKey
            );
            const chosen = exact || (isLatinText(query) ? list[0] : undefined);
            if (!chosen) {
              skipped++;
              continue;
            }
            personId = chosen.tmdbPersonId;
            photoUrl = chosen.photoUrl || '';
          }
          let details: TmdbPersonResult | null = null;
          if (personId && !photoUrl) {
            try {
              details = await fetchTmdbPerson(personId);
              photoUrl = details.photoUrl || '';
            } catch {
              details = null;
            }
          }
          if (!photoUrl || !personId) {
            skipped++;
            continue;
          }
          working = working.map((a) =>
            a.id === target.id
              ? {
                  ...a,
                  photoUrl: a.photoUrl || photoUrl,
                  tmdbPersonId: a.tmdbPersonId ?? personId,
                  originalName: a.originalName || details?.originalName || '',
                  bio: a.bio || details?.bio || '',
                  nationality: a.nationality || details?.nationality || '',
                }
              : a
          );
          updated++;
          onSaveActors(working);
          if (selectedActor?.id === target.id) setPhotoLoadError(false);
        } catch {
          skipped++;
        } finally {
          setAutoPhotoProgress({ done: updated + skipped, total, updated, skipped });
          await new Promise((resolve) => window.setTimeout(resolve, 180));
        }
      }
    } finally {
      const stopped = autoPhotoStopRef.current;
      setAutoPhotoRunning(false);
      autoPhotoStopRef.current = false;
      setAutoPhotoNote(
        stopped
          ? `متوقف شد: ${updated} عکس جدید ثبت شد.`
          : `دریافت عکس تمام شد: ${updated} عکس جدید، ${skipped} بازیگر پیدا نشد یا عکس نداشت.`
      );
    }
  };

  const selectedWorks = selectedActor ? worksByActorId.get(selectedActor.id) || [] : [];

  return (
    <div className="grid flex-1 min-h-0 grid-cols-1 lg:grid-cols-12 gap-4 p-4 overflow-y-auto lg:overflow-hidden bg-[#11151e]">
      {/* RIGHT PANE: Actors Directory & Custom Sorting */}
      <section className="lg:col-span-5 flex flex-col min-h-[340px] lg:min-h-0 overflow-hidden rounded-2xl border border-white/[0.08] bg-[#12141a]">
        <div className="flex items-center justify-between gap-2 border-b border-white/[0.07] px-4 py-3 bg-[#151820]">
          <div className="flex items-center gap-2 min-w-0">
            <Users className="h-4 w-4 text-[#2997d5] shrink-0" />
            <h2 className="text-[13.5px] font-semibold text-white truncate">فهرست بازیگران</h2>
            <span className="font-mono-num text-[11.5px] text-white/40">
              ({actors.length})
            </span>
          </div>

          <button
            type="button"
            onClick={() => setAddingNew((v) => !v)}
            className="inline-flex items-center gap-1 rounded-lg bg-[#2997d5] px-2.5 py-1.5 text-[12px] font-medium text-white hover:bg-[#3aa8e4] transition-colors whitespace-nowrap shrink-0"
          >
            <Plus className="h-3.5 w-3.5" />
            <span>افزودن بازیگر</span>
          </button>
        </div>

        {/* Add Actor Inline Form */}
        {addingNew ? (
          <form
            onSubmit={handleCreateActor}
            className="border-b border-white/[0.07] bg-[#161922] p-3.5 space-y-2.5"
          >
            <div className="flex items-center justify-between">
              <span className="text-[12px] font-medium text-white">ثبت بازیگر جدید</span>
              <button
                type="button"
                onClick={() => setAddingNew(false)}
                className="text-white/40 hover:text-white"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            </div>
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
              <input
                type="text"
                required
                value={newName}
                onChange={(e) => setNewName(e.target.value)}
                placeholder="نام فارسی (مثلاً: نوید محمدزاده)"
                className="rounded-lg border border-white/[0.1] bg-[#191f2a] px-3 py-1.5 text-[12.5px] text-white focus:border-[#2997d5] focus:outline-none"
              />
              <input
                type="text"
                dir="ltr"
                value={newOriginalName}
                onChange={(e) => setNewOriginalName(e.target.value)}
                placeholder="English Name"
                className="font-latin rounded-lg border border-white/[0.1] bg-[#191f2a] px-3 py-1.5 text-[12.5px] text-white focus:border-[#2997d5] focus:outline-none"
              />
            </div>
            <div className="flex items-center gap-2">
              <input
                type="text"
                value={newNationality}
                onChange={(e) => setNewNationality(e.target.value)}
                placeholder="ملیت / کشور (اختیاری)"
                className="flex-1 rounded-lg border border-white/[0.1] bg-[#191f2a] px-3 py-1.5 text-[12.5px] text-white focus:border-[#2997d5] focus:outline-none"
              />
              <button
                type="submit"
                className="inline-flex items-center gap-1 rounded-lg bg-[#2997d5] px-3.5 py-1.5 text-[12px] font-medium text-white hover:bg-[#3aa8e4] whitespace-nowrap"
              >
                <Check className="h-3.5 w-3.5" />
                <span>ثبت</span>
              </button>
            </div>
          </form>
        ) : null}

        {/* Search & Sort Controls */}
        <div className="flex flex-wrap items-center gap-2 border-b border-white/[0.06] px-3.5 py-2.5 bg-[#101217]">
          <div className="relative flex-1 min-w-[150px]">
            <Search className="pointer-events-none absolute right-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-white/35" />
            <input
              type="text"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              placeholder="جستجوی بازیگر یا ملیت..."
              className="w-full rounded-lg border border-white/[0.09] bg-[#191f2a] py-1.5 pr-8 pl-7 text-[12px] text-white placeholder:text-white/35 focus:border-[#2997d5] focus:outline-none"
            />
            {searchQuery ? (
              <button
                type="button"
                onClick={() => setSearchQuery('')}
                className="absolute left-2 top-1/2 -translate-y-1/2 text-white/40 hover:text-white"
              >
                <X className="h-3 w-3" />
              </button>
            ) : null}
          </div>

          <select
            value={sortBy}
            onChange={(e) => setSortBy(e.target.value as ActorSort)}
            className="rounded-lg border border-white/[0.09] bg-[#191f2a] px-2.5 py-1.5 text-[12px] text-white/85 focus:border-[#2997d5] focus:outline-none"
          >
            <option value="custom">ترتیب دلخواه</option>
            <option value="works">بیشترین آثار</option>
            <option value="name">نام بازیگر</option>
          </select>

          <button
            type="button"
            onClick={() => void handleAutoFetchPhotos()}
            disabled={autoPhotoRunning || tmdbConfigured === false}
            title={
              tmdbConfigured === false
                ? 'کلید TMDB_API_KEY تنظیم نشده است'
                : 'جستجوی خودکار همه بازیگران بدون عکس در TMDB و گذاشتن عکس روی پروفایل'
            }
            className="inline-flex items-center gap-1.5 rounded-lg border border-[#2997d5]/40 bg-[#2997d5]/15 px-2.5 py-1.5 text-[12px] font-medium text-[#8fc4ff] hover:bg-[#2997d5]/25 disabled:opacity-40 whitespace-nowrap"
          >
            {autoPhotoRunning ? (
              <Loader2 className="h-3.5 w-3.5 animate-spin" />
            ) : (
              <ImagePlus className="h-3.5 w-3.5" />
            )}
            <span>
              {autoPhotoRunning
                ? autoPhotoProgress
                  ? `در حال دریافت ${autoPhotoProgress.done}/${autoPhotoProgress.total}`
                  : 'در حال دریافت عکس...'
                : 'دریافت خودکار عکس از TMDB'}
            </span>
          </button>
          {autoPhotoRunning ? (
            <button
              type="button"
              onClick={() => {
                autoPhotoStopRef.current = true;
              }}
              className="rounded-lg border border-white/[0.1] bg-white/[0.05] px-2.5 py-1.5 text-[12px] text-white/75 hover:bg-white/[0.1]"
            >
              توقف
            </button>
          ) : null}
          {autoPhotoNote ? (
            <span className="w-full text-[11.5px] text-white/50">{autoPhotoNote}</span>
          ) : null}
        </div>

        {/* Actors List */}
        <div className="flex-1 overflow-y-auto divide-y divide-white/[0.06]">
          {filteredActors.length === 0 ? (
            <div className="flex flex-col items-center justify-center p-10 text-center">
              <User className="h-8 w-8 text-white/25 mb-2" />
              <p className="text-[13px] font-medium text-white/75">بازیگری یافت نشد</p>
              <p className="mt-1 text-[12px] text-white/40">
                از دکمه «افزودن بازیگر» استفاده کنید یا نام بازیگران را در فیلم‌ها ثبت نمایید.
              </p>
            </div>
          ) : (
            filteredActors.map((actor, idx) => {
              const isSelected = selectedActor?.id === actor.id;
              const worksCount = worksByActorId.get(actor.id)?.length || 0;
              return (
                <div
                  key={actor.id}
                  onClick={() => setSelectedActorId(actor.id)}
                  role="button"
                  tabIndex={0}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter' || e.key === ' ') {
                      e.preventDefault();
                      setSelectedActorId(actor.id);
                    }
                  }}
                  className={`flex items-center justify-between gap-3 px-4 py-2.5 cursor-pointer transition-colors ${
                    isSelected ? 'bg-[#2997d5]/16' : 'hover:bg-white/[0.04]'
                  }`}
                >
                  <div className="flex items-center gap-3 min-w-0">
                    <div className="flex h-10 w-10 shrink-0 items-center justify-center overflow-hidden rounded-xl border border-white/[0.1] bg-[#1a1d25] text-[12px] font-semibold text-white/70">
                      {actor.photoUrl ? (
                        <img
                          src={actor.photoUrl}
                          alt={actor.name}
                          className="h-full w-full object-cover"
                        />
                      ) : (
                        <span>{getInitials(actor.originalName || actor.name)}</span>
                      )}
                    </div>
                    <div className="min-w-0">
                      <p className="truncate text-[13px] font-medium text-white">
                        {actor.name}
                      </p>
                      <p className="truncate text-[11.5px] text-white/45">
                        <span className="font-mono-num">{worksCount} اثر</span>
                        {actor.nationality ? ` · ${actor.nationality}` : ''}
                        {actor.originalName ? (
                          <span className="font-latin"> · {actor.originalName}</span>
                        ) : null}
                      </p>
                    </div>
                  </div>

                  {sortBy === 'custom' && !searchQuery.trim() ? (
                    <div
                      className="flex items-center gap-0.5 shrink-0"
                      onClick={(e) => e.stopPropagation()}
                    >
                      <button
                        type="button"
                        disabled={idx === 0}
                        onClick={() => handleMoveActor(actor.id, 'up')}
                        title="انتقال به بالا"
                        className="rounded p-1 text-white/40 hover:bg-white/[0.08] hover:text-white disabled:opacity-20"
                      >
                        <ArrowUp className="h-3.5 w-3.5" />
                      </button>
                      <button
                        type="button"
                        disabled={idx === filteredActors.length - 1}
                        onClick={() => handleMoveActor(actor.id, 'down')}
                        title="انتقال به پایین"
                        className="rounded p-1 text-white/40 hover:bg-white/[0.08] hover:text-white disabled:opacity-20"
                      >
                        <ArrowDown className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  ) : null}
                </div>
              );
            })
          )}
        </div>
      </section>

      {/* LEFT PANE: Selected Actor Profile, TMDB Sync & Filmography */}
      <section className="lg:col-span-7 flex flex-col min-h-0 overflow-hidden rounded-2xl border border-white/[0.08] bg-[#12141a]">
        {!selectedActor ? (
          <div className="flex flex-1 flex-col items-center justify-center p-10 text-center">
            <Users className="h-9 w-9 text-white/30 mb-3" />
            <p className="text-sm font-semibold text-white">یک بازیگر را انتخاب کنید</p>
            <p className="mt-1 text-[12.5px] text-white/45">
              برای ویرایش عکس، بیوگرافی و فیلتر آثار، بازیگری را از فهرست سمت راست برگزینید.
            </p>
          </div>
        ) : (
          <>
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-white/[0.07] px-5 py-3 bg-[#151820]">
              <div className="min-w-0">
                <h2 className="truncate text-[14.5px] font-semibold text-white">
                  {selectedActor.name}
                </h2>
                <p className="text-[11.5px] text-white/45">
                  <span className="font-mono-num">{selectedWorks.length}</span> اثر ثبت‌شده در آرشیو
                  {selectedActor.nationality ? ` · ${selectedActor.nationality}` : ''}
                </p>
              </div>

              <div className="flex flex-wrap items-center gap-2 shrink-0">
                <button
                  type="button"
                  onClick={handleSearchTmdbPerson}
                  disabled={tmdbSearching || tmdbConfigured === false}
                  title={
                    tmdbConfigured === false
                      ? 'کلید TMDB_API_KEY در سرور تنظیم نشده است'
                      : 'دریافت عکس و بیوگرافی از TMDB'
                  }
                  className="inline-flex items-center gap-1.5 rounded-lg border border-white/[0.1] bg-white/[0.05] px-3 py-1.5 text-[12px] font-medium text-white/85 hover:bg-white/[0.1] disabled:opacity-40 whitespace-nowrap"
                >
                  {tmdbSearching ? (
                    <Loader2 className="h-3.5 w-3.5 animate-spin text-[#2997d5]" />
                  ) : (
                    <Sparkles className="h-3.5 w-3.5 text-[#2997d5]" />
                  )}
                  <span>تکمیل از TMDB</span>
                </button>

                <button
                  type="button"
                  onClick={() => onFilterLibraryByActor(selectedActor.name)}
                  className="inline-flex items-center gap-1.5 rounded-lg bg-[#2997d5] px-3 py-1.5 text-[12px] font-medium text-white hover:bg-[#3aa8e4] whitespace-nowrap"
                >
                  <Filter className="h-3.5 w-3.5" />
                  <span>فیلتر آثار در آرشیو</span>
                </button>
              </div>
            </div>

            <div className="flex-1 overflow-y-auto p-5 space-y-5">
              {/* TMDB Search Picker if multiple results */}
              {tmdbError ? (
                <p className="text-[12px] text-amber-300/90">{tmdbError}</p>
              ) : null}

              {tmdbResults.length > 0 ? (
                <div className="rounded-xl border border-white/[0.08] bg-[#191f2a] divide-y divide-white/[0.06]">
                  <div className="flex items-center justify-between px-3.5 py-2">
                    <span className="text-[12px] font-medium text-white/80">
                      انتخاب شخص از TMDB:
                    </span>
                    <button
                      type="button"
                      onClick={() => setTmdbResults([])}
                      className="text-white/40 hover:text-white"
                    >
                      <X className="h-3.5 w-3.5" />
                    </button>
                  </div>
                  {tmdbResults.map((p) => (
                    <div
                      key={p.tmdbPersonId}
                      className="flex items-center justify-between gap-3 px-3.5 py-2.5"
                    >
                      <div className="flex items-center gap-2.5 min-w-0">
                        <div className="h-10 w-10 shrink-0 overflow-hidden rounded-lg border border-white/[0.08] bg-[#1d2028] flex items-center justify-center text-[11px] text-white/60">
                          {p.photoUrl ? (
                            <img
                              src={p.photoUrl}
                              alt={p.name}
                              className="h-full w-full object-cover"
                            />
                          ) : (
                            getInitials(p.originalName || p.name)
                          )}
                        </div>
                        <div className="min-w-0">
                          <p className="truncate text-[12.5px] font-medium text-white">
                            {p.name}
                          </p>
                          <p className="font-latin truncate text-[11px] text-white/45" dir="ltr">
                            {p.originalName}
                            {p.knownForDepartment ? ` · ${p.knownForDepartment}` : ''}
                          </p>
                        </div>
                      </div>
                      <button
                        type="button"
                        disabled={tmdbApplyingId === p.tmdbPersonId}
                        onClick={() => handleApplyTmdbPerson(p.tmdbPersonId)}
                        className="shrink-0 rounded-lg bg-[#2997d5] px-2.5 py-1 text-[11.5px] font-medium text-white hover:bg-[#3aa8e4]"
                      >
                        {tmdbApplyingId === p.tmdbPersonId ? (
                          <Loader2 className="h-3.5 w-3.5 animate-spin" />
                        ) : (
                          'اعمال'
                        )}
                      </button>
                    </div>
                  ))}
                </div>
              ) : null}

              {/* Photo & Core Profile Fields */}
              <div className="flex flex-col sm:flex-row gap-5">
                <div className="flex flex-col items-center sm:items-start gap-2 shrink-0">
                  <div className="relative h-32 w-28 overflow-hidden rounded-xl border border-white/[0.1] bg-[#181b22] flex items-center justify-center">
                    {selectedActor.photoUrl && !photoLoadError ? (
                      <img
                        src={selectedActor.photoUrl}
                        alt={selectedActor.name}
                        onError={() => setPhotoLoadError(true)}
                        className="h-full w-full object-cover"
                      />
                    ) : (
                      <span className="text-xl font-bold tracking-wider text-white/45">
                        {getInitials(selectedActor.originalName || selectedActor.name)}
                      </span>
                    )}
                    <button
                      type="button"
                      onClick={() => photoInputRef.current?.click()}
                      className="absolute inset-0 flex flex-col items-center justify-center gap-1 bg-black/65 opacity-0 hover:opacity-100 transition-opacity text-[11px] text-white"
                    >
                      <ImagePlus className="h-4 w-4" />
                      <span>انتخاب عکس</span>
                    </button>
                  </div>
                  <button
                    type="button"
                    onClick={() => photoInputRef.current?.click()}
                    className="inline-flex items-center gap-1 text-[11.5px] text-[#2997d5] hover:underline"
                  >
                    <ImagePlus className="h-3 w-3" />
                    <span>آپلود تصویر</span>
                  </button>
                </div>

                <div className="flex-1 grid grid-cols-1 sm:grid-cols-2 gap-3 min-w-0">
                  <div>
                    <label className="block text-[11.5px] text-white/50 mb-1">نام فارسی</label>
                    <input
                      type="text"
                      value={selectedActor.name}
                      onChange={(e) => updateSelectedActor({ name: e.target.value })}
                      className="w-full rounded-lg border border-white/[0.1] bg-[#181a21] px-3 py-1.5 text-[12.5px] text-white focus:border-[#2997d5] focus:outline-none"
                    />
                  </div>
                  <div>
                    <label className="block text-[11.5px] text-white/50 mb-1">نام انگلیسی</label>
                    <input
                      type="text"
                      dir="ltr"
                      value={selectedActor.originalName || ''}
                      onChange={(e) => updateSelectedActor({ originalName: e.target.value })}
                      placeholder="Actor Name"
                      className="font-latin w-full rounded-lg border border-white/[0.1] bg-[#181a21] px-3 py-1.5 text-[12.5px] text-white focus:border-[#2997d5] focus:outline-none"
                    />
                  </div>
                  <div>
                    <label className="block text-[11.5px] text-white/50 mb-1">ملیت / کشور</label>
                    <input
                      type="text"
                      value={selectedActor.nationality || ''}
                      onChange={(e) => updateSelectedActor({ nationality: e.target.value })}
                      placeholder="مثلاً: آمریکا، ایران..."
                      className="w-full rounded-lg border border-white/[0.1] bg-[#181a21] px-3 py-1.5 text-[12.5px] text-white focus:border-[#2997d5] focus:outline-none"
                    />
                  </div>
                  <div>
                    <label className="block text-[11.5px] text-white/50 mb-1">لینک عکس پروفایل</label>
                    <input
                      type="text"
                      dir="ltr"
                      value={selectedActor.photoUrl}
                      onChange={(e) => {
                        setPhotoLoadError(false);
                        updateSelectedActor({ photoUrl: e.target.value });
                      }}
                      placeholder="https://..."
                      className="font-latin w-full rounded-lg border border-white/[0.1] bg-[#181a21] px-3 py-1.5 text-[12px] text-white focus:border-[#2997d5] focus:outline-none"
                    />
                  </div>
                </div>
              </div>

              {/* Biography */}
              <div>
                <label className="block text-[11.5px] text-white/50 mb-1">بیوگرافی و یادداشت</label>
                <textarea
                  rows={3}
                  value={selectedActor.bio}
                  onChange={(e) => updateSelectedActor({ bio: e.target.value })}
                  placeholder="بیوگرافی کوتاه یا نکات مرتب‌سازی درباره این بازیگر..."
                  className="w-full rounded-lg border border-white/[0.1] bg-[#181a21] px-3 py-2 text-[12.5px] leading-relaxed text-white focus:border-[#2997d5] focus:outline-none"
                />
              </div>

              {/* Filmography in Library */}
              <div className="border-t border-white/[0.07] pt-4 space-y-3">
                <div className="flex items-center justify-between">
                  <h3 className="text-[12.5px] font-semibold text-white">
                    آثار مرتبط در آرشیو شما (<span className="font-mono-num">{selectedWorks.length}</span>)
                  </h3>
                  {selectedWorks.length > 0 ? (
                    <button
                      type="button"
                      onClick={() => onFilterLibraryByActor(selectedActor.name)}
                      className="text-[11.5px] text-[#2997d5] hover:underline"
                    >
                      نمایش همه در گرید اصلی
                    </button>
                  ) : null}
                </div>

                {selectedWorks.length === 0 ? (
                  <p className="text-[12px] text-white/45">
                    هیچ فیلم یا سریالی در آرشیو فعلی به نام «{selectedActor.name}» ثبت نشده است.
                  </p>
                ) : (
                  <div className="divide-y divide-white/[0.06] rounded-xl border border-white/[0.08] bg-[#15171d]">
                    {selectedWorks.map((work) => {
                      const roleObj = work.cast.find(
                        (c) =>
                          normalizeActorKey(c.name) === normalizeActorKey(selectedActor.name) ||
                          (selectedActor.originalName &&
                            normalizeActorKey(c.name) ===
                              normalizeActorKey(selectedActor.originalName))
                      );
                      const typeLabel =
                        work.mediaType === 'animation'
                          ? isSeriesLike(work)
                            ? 'انیمیشن سریالی'
                            : 'انیمیشن سینمایی'
                          : work.mediaType === 'series'
                          ? 'سریال'
                          : 'فیلم سینمایی';

                      return (
                        <button
                          key={work.id}
                          type="button"
                          onClick={() => onSelectWorkInLibrary(work.id)}
                          className="flex w-full items-center justify-between gap-3 px-3.5 py-2.5 text-right hover:bg-white/[0.04] transition-colors"
                        >
                          <div className="flex items-center gap-3 min-w-0">
                            <div className="h-12 w-9 shrink-0 overflow-hidden rounded-md border border-white/[0.08] bg-[#1c1f27]">
                              <PosterImage
                                src={work.posterUrl}
                                title={work.title}
                                originalTitle={work.originalTitle}
                                year={work.year}
                                mediaType={work.mediaType}
                                className="h-full w-full"
                              />
                            </div>
                            <div className="min-w-0">
                              <p className="truncate text-[13px] font-medium text-white">
                                {work.title}
                              </p>
                              <p className="truncate text-[11.5px] text-white/45">
                                {typeLabel}
                                {work.year ? ` · ${work.year}` : ''}
                                {roleObj?.character ? ` · نقش: ${roleObj.character}` : ''}
                              </p>
                            </div>
                          </div>
                          <span className="inline-flex items-center gap-1 text-[11.5px] text-[#2997d5] shrink-0">
                            <Film className="h-3.5 w-3.5" />
                            <ExternalLink className="h-3 w-3" />
                          </span>
                        </button>
                      );
                    })}
                  </div>
                )}
              </div>

              {/* Delete Actor */}
              <div className="border-t border-white/[0.07] pt-4 flex items-center justify-between">
                {confirmDelete ? (
                  <div className="flex w-full items-center justify-between gap-2 rounded-lg border border-rose-500/30 bg-rose-500/10 px-3 py-2">
                    <span className="text-[12px] text-rose-200">
                      پروفایل این بازیگر حذف شود؟
                    </span>
                    <div className="flex items-center gap-2">
                      <button
                        type="button"
                        onClick={() => setConfirmDelete(false)}
                        className="text-[12px] text-white/65 hover:text-white"
                      >
                        خیر
                      </button>
                      <button
                        type="button"
                        onClick={() => handleDeleteActor(selectedActor.id)}
                        className="rounded-md bg-rose-600 px-2.5 py-1 text-[11.5px] font-medium text-white hover:bg-rose-500"
                      >
                        حذف قطعی
                      </button>
                    </div>
                  </div>
                ) : (
                  <button
                    type="button"
                    onClick={() => setConfirmDelete(true)}
                    className="inline-flex items-center gap-1.5 text-[12px] text-white/40 hover:text-rose-400 transition-colors"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                    <span>حذف پروفایل بازیگر</span>
                  </button>
                )}
              </div>
            </div>
          </>
        )}

        <input
          ref={photoInputRef}
          type="file"
          accept="image/*"
          className="hidden"
          onChange={(e) => {
            handlePhotoUpload(e.target.files?.[0]);
            e.target.value = '';
          }}
        />
      </section>
    </div>
  );
}
