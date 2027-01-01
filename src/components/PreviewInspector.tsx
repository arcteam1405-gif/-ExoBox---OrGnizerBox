import { useEffect, useRef, useState } from 'react';
import {
  ArrowDown,
  ArrowUp,
  Check,
  CheckCircle2,
  Copy,
  Edit3,
  ExternalLink,
  FileVideo,
  Folder,
  HardDrive,
  ImagePlus,
  Maximize2,
  PanelLeftClose,
  Play,
  Plus,
  RefreshCw,
  Save,
  SlidersHorizontal,
  Trash2,
  UserPlus,
  X,
} from 'lucide-react';
import type {
  AnimationFormat,
  CastMember,
  MediaItem,
  MediaType,
  StorageDrive,
} from '../types/media';
import { getCompletionPercent, getMissingFields } from '../utils/completeness';
import { isSeriesLike } from '../lib/desktop/mediaKind';
import { computeRoutingPlan } from '../utils/driveOrganizer';
import { formatFileSize } from '../utils/mediaScanner';
import {
  getDisplayEpisodesTotal,
  getDisplaySeasonsCount,
} from '../utils/seasons';
import { parseTrailerUrl } from '../utils/trailer';
import { posterInfo, stateLabel, trailerInfo } from '../utils/mediaState';
import { localVideoSource } from '../utils/imageResolver';
import { downloadTrailerForMedia } from '../lib/desktop/api';
import { PosterImage } from './PosterImage';
import { yearWarning } from './organizer/model';
import { SeasonEpisodesEditor } from './SeasonEpisodesEditor';
import { downloadMediaAssets } from '../lib/desktop/media';
import { isDesktop } from '../lib/desktop/tauri';

interface PreviewInspectorProps {
  item: MediaItem | null;
  drives?: StorageDrive[];
  onUpdate: (updated: MediaItem) => void;
  onDelete: (id: string) => void;
  onSyncTmdb: (item: MediaItem) => void;
  onOpenTrailerModal: (item: MediaItem) => void;
  onFilterByGenre: (genre: string) => void;
  onSelectActor?: (actorName: string) => void;
  onOpenInOrganizer?: (item: MediaItem) => void;
  onCollapse?: () => void;
  onCloseMobile?: () => void;
}

export function PreviewInspector({
  item,
  drives = [],
  onUpdate,
  onDelete,
  onSyncTmdb,
  onOpenTrailerModal,
  onFilterByGenre,
  onSelectActor,
  onOpenInOrganizer,
  onCollapse,
  onCloseMobile,
}: PreviewInspectorProps) {
  const [isEditing, setIsEditing] = useState(false);
  const [draft, setDraft] = useState<MediaItem | null>(null);
  const [genresText, setGenresText] = useState('');
  const [countriesText, setCountriesText] = useState('');
  const [newActorName, setNewActorName] = useState('');
  const [newActorRole, setNewActorRole] = useState('');
  const [quickTrailerInput, setQuickTrailerInput] = useState('');
  const [showInlineTrailer, setShowInlineTrailer] = useState(false);
  const [copiedFolder, setCopiedFolder] = useState(false);
  const [posterLightbox, setPosterLightbox] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [assetSaving, setAssetSaving] = useState(false);
  const [assetNotice, setAssetNotice] = useState<string | null>(null);
  const [trailerDownloading, setTrailerDownloading] = useState(false);
  const [trailerNotice, setTrailerNotice] = useState<string | null>(null);
  const posterInputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    setIsEditing(false);
    setConfirmDelete(false);
    setShowInlineTrailer(false);
    setCopiedFolder(false);
    setAssetNotice(null);
    setTrailerNotice(null);
    if (item) {
      setDraft({
        ...item,
        cast: [...item.cast],
        genres: [...item.genres],
        countries: [...(item.countries || [])],
        seasons: item.seasons ? item.seasons.map((s) => ({ ...s })) : [],
      });
      setGenresText(item.genres.join('، '));
      setCountriesText((item.countries || []).join('، '));
      setQuickTrailerInput(item.trailerUrl || '');
    } else {
      setDraft(null);
      setGenresText('');
      setCountriesText('');
      setQuickTrailerInput('');
    }
  }, [item?.id]);

  useEffect(() => {
    if (item && !isEditing) {
      setQuickTrailerInput(item.trailerUrl || '');
    }
  }, [item?.trailerUrl, isEditing]);

  if (!item || !draft) {
    return (
      <aside className="hidden lg:flex h-full w-[400px] shrink-0 flex-col border-r border-white/[0.08] bg-[#191f2a]/90">
        <div className="flex items-center justify-between border-b border-white/[0.07] px-4 py-3">
          <span className="text-[12.5px] font-medium text-white/55">پیش‌نمایش</span>
          {onCollapse ? (
            <button
              type="button"
              onClick={onCollapse}
              title="جمع کردن پنل پیش‌نمایش"
              className="rounded-lg p-1.5 text-white/45 hover:bg-white/[0.07] hover:text-white"
            >
              <PanelLeftClose className="h-4 w-4" />
            </button>
          ) : null}
        </div>
        <div className="flex flex-1 flex-col items-center justify-center px-8 text-center">
          <p className="text-sm font-medium text-white/75">پیش‌نمایش مرتب‌سازی</p>
          <p className="mt-1.5 text-[12.5px] leading-relaxed text-white/40">
            یک عنوان را انتخاب کنید تا پوستر، بازیگران، کارگردان، ژانرها، پیش‌نمایش تریلر و نام استاندارد پوشه نمایش داده شود.
          </p>
        </div>
      </aside>
    );
  }

  const parsedTrailer = parseTrailerUrl(item.trailerUrl);
  const trailer = trailerInfo(item);
  const localTrailerSrc =
    trailer.state === 'local_available'
      ? localVideoSource(trailer.localPath, item.mediaFiles?.trailerState)
      : undefined;
  const hasTrailerPlayback = Boolean(localTrailerSrc || parsedTrailer);
  const missingFields = getMissingFields(item);
  const completionPct = getCompletionPercent(item);
  const poster = posterInfo(item);

  const handleDownloadTrailer = async () => {
    if (!isDesktop() || trailerDownloading) return;
    setTrailerDownloading(true);
    setTrailerNotice(null);
    try {
      const result = await downloadTrailerForMedia(item.id);
      setTrailerNotice(result.message || 'تریلر دانلود شد.');
      if (result.trailerPath) {
        onUpdate({
          ...item,
          mediaFiles: {
            ...item.mediaFiles,
            trailerPath: result.trailerPath,
            trailerState: 'local_available',
          },
        });
      }
    } catch (error) {
      setTrailerNotice(
        error instanceof Error ? error.message : 'دانلود تریلر ناموفق بود.'
      );
    } finally {
      setTrailerDownloading(false);
    }
  };

  const suggestedFolderName = [
    item.originalTitle || item.title,
    item.year ? `(${item.year})` : '',
    item.rating > 0 ? `[${item.rating.toFixed(1)}]` : '',
  ]
    .filter(Boolean)
    .join(' ');

  const handleCopySuggestedFolder = async () => {
    try {
      await navigator.clipboard.writeText(suggestedFolderName);
      setCopiedFolder(true);
      setTimeout(() => setCopiedFolder(false), 1800);
    } catch {
      // Clipboard fallback ignored
    }
  };

  const handleSaveMovieAssets = async () => {
    setAssetSaving(true);
    setAssetNotice(null);
    try {
      const result = await downloadMediaAssets(item.id);
      setAssetNotice(result.message);
      onUpdate({
        ...item,
        targetFolderPath: result.folderPath || item.targetFolderPath,
        mediaFiles: {
          ...item.mediaFiles,
          posterPath: result.posterPath ?? item.mediaFiles?.posterPath,
          trailerPath: result.trailerPath ?? item.mediaFiles?.trailerPath,
          metadataPath: result.metadataPath ?? item.mediaFiles?.metadataPath,
        },
      });
    } catch (error) {
      setAssetNotice(
        error instanceof Error ? error.message : 'ذخیره پوستر و تریلر در پوشه فیلم ناموفق بود.'
      );
    } finally {
      setAssetSaving(false);
    }
  };

  const handleSaveEdit = () => {
    const parsedGenres = genresText
      .split(/[,،/|]/)
      .map((g) => g.trim())
      .filter(Boolean);

    const parsedCountries = Array.from(
      new Set(
        countriesText
          .split(/[,،/|]/)
          .map((c) => c.trim())
          .filter(Boolean)
      )
    );

    onUpdate({
      ...draft,
      genres: parsedGenres,
      countries: parsedCountries,
    });
    setIsEditing(false);
  };

  const handleQuickTrailerSave = () => {
    const cleaned = quickTrailerInput.trim();
    onUpdate({
      ...item,
      trailerUrl: cleaned,
    });
    if (cleaned) {
      setShowInlineTrailer(true);
    }
  };

  const handlePosterFileUpload = (file: File | undefined) => {
    if (!file) return;
    const reader = new FileReader();
    reader.onload = () => {
      const dataUrl = String(reader.result || '');
      if (isEditing) {
        setDraft((prev) => (prev ? { ...prev, posterUrl: dataUrl } : prev));
      } else {
        onUpdate({ ...item, posterUrl: dataUrl });
      }
    };
    reader.readAsDataURL(file);
  };

  const handleAddCastMember = () => {
    const name = newActorName.trim();
    if (!name) return;
    const member: CastMember = {
      name,
      character: newActorRole.trim() || undefined,
    };
    setDraft((prev) => (prev ? { ...prev, cast: [...prev.cast, member] } : prev));
    setNewActorName('');
    setNewActorRole('');
  };

  const handleRemoveCastMember = (index: number) => {
    setDraft((prev) =>
      prev ? { ...prev, cast: prev.cast.filter((_, i) => i !== index) } : prev
    );
  };

  const handleMoveCastMember = (index: number, dir: 'up' | 'down') => {
    setDraft((prev) => {
      if (!prev) return prev;
      const targetIdx = dir === 'up' ? index - 1 : index + 1;
      if (targetIdx < 0 || targetIdx >= prev.cast.length) return prev;
      const next = [...prev.cast];
      const [moved] = next.splice(index, 1);
      next.splice(targetIdx, 0, moved);
      return { ...prev, cast: next };
    });
  };

  return (
    <>
      <aside className="flex h-full w-full shrink-0 flex-col border-r border-white/[0.08] bg-[#191f2a]">
        {/* Inspector Top Bar */}
        <div className="flex items-center justify-between gap-2 border-b border-white/[0.07] px-4 py-3">
          <div className="flex items-center gap-1.5">
            {onCloseMobile ? (
              <button
                type="button"
                onClick={onCloseMobile}
                className="rounded-lg p-1.5 text-white/60 hover:bg-white/[0.08] hover:text-white"
                aria-label="بستن پیش‌نمایش"
              >
                <X className="h-4 w-4" />
              </button>
            ) : null}
            {onCollapse ? (
              <button
                type="button"
                onClick={onCollapse}
                title="جمع کردن پنل پیش‌نمایش"
                className="hidden lg:inline-flex rounded-lg p-1.5 text-white/45 hover:bg-white/[0.08] hover:text-white transition-colors"
              >
                <PanelLeftClose className="h-4 w-4" />
              </button>
            ) : null}
            <span className="text-[12.5px] font-medium text-white/55">پیش‌نمایش</span>
          </div>

          <div className="flex items-center gap-1.5">
            {onOpenInOrganizer ? (
              <button
                type="button"
                onClick={() => onOpenInOrganizer(item)}
                title="باز کردن در میز مرتب‌سازی ۳ بخشی"
                className="flex items-center gap-1 rounded-lg border border-white/[0.09] bg-white/[0.05] px-2.5 py-1.5 text-[12px] text-white/85 hover:bg-white/[0.1] transition-colors whitespace-nowrap"
              >
                <SlidersHorizontal className="h-3.5 w-3.5 text-[#2997d5]" />
                <span>مرتب‌سازی</span>
              </button>
            ) : null}

            <button
              type="button"
              onClick={() => onSyncTmdb(item)}
              title="جستجو و تکمیل اطلاعات از TMDB"
              className="flex items-center gap-1.5 rounded-lg border border-white/[0.09] bg-white/[0.05] px-2.5 py-1.5 text-[12px] font-medium text-white/85 hover:bg-white/[0.1] transition-colors whitespace-nowrap"
            >
              <RefreshCw className="h-3.5 w-3.5 text-[#2997d5]" />
              <span>TMDB</span>
            </button>

            {isEditing ? (
              <button
                type="button"
                onClick={handleSaveEdit}
                className="flex items-center gap-1.5 rounded-lg bg-[#2997d5] px-3 py-1.5 text-[12px] font-medium text-white hover:bg-[#3aa8e4] transition-colors whitespace-nowrap"
              >
                <Save className="h-3.5 w-3.5" />
                <span>ذخیره</span>
              </button>
            ) : (
              <button
                type="button"
                onClick={() => {
                  setDraft({
                    ...item,
                    cast: [...item.cast],
                    genres: [...item.genres],
                    countries: [...(item.countries || [])],
                  });
                  setGenresText(item.genres.join('، '));
                  setCountriesText((item.countries || []).join('، '));
                  setIsEditing(true);
                }}
                className="flex items-center gap-1.5 rounded-lg border border-white/[0.09] bg-white/[0.05] px-2.5 py-1.5 text-[12px] font-medium text-white/85 hover:bg-white/[0.1] transition-colors whitespace-nowrap"
              >
                <Edit3 className="h-3.5 w-3.5" />
                <span>ویرایش</span>
              </button>
            )}
          </div>
        </div>

        {/* Scrollable Content */}
        <div className="flex-1 overflow-y-auto px-5 py-5 space-y-6">
          {isEditing ? (
            /* Edit Mode */
            <div className="space-y-4">
              <div className="flex items-start gap-4">
                <div className="relative h-32 w-24 shrink-0 overflow-hidden rounded-lg border border-white/[0.1] bg-[#181b22]">
                  <PosterImage
                    src={draft.posterUrl}
                    localPath={draft.mediaFiles?.posterPath}
                    title={draft.title}
                    originalTitle={draft.originalTitle}
                    year={draft.year}
                    mediaType={draft.mediaType}
                    className="h-full w-full"
                  />
                  <button
                    type="button"
                    onClick={() => posterInputRef.current?.click()}
                    className="absolute inset-0 flex flex-col items-center justify-center gap-1 bg-black/65 opacity-0 hover:opacity-100 transition-opacity text-[11px] text-white"
                  >
                    <ImagePlus className="h-4 w-4" />
                    <span>تغییر پوستر</span>
                  </button>
                </div>

                <div className="flex-1 space-y-2.5">
                  <div>
                    <label className="block text-[11.5px] text-white/50 mb-1">آدرس تصویر پوستر</label>
                    <input
                      type="text"
                      value={draft.posterUrl}
                      onChange={(e) => setDraft({ ...draft, posterUrl: e.target.value })}
                      placeholder="https://... یا آپلود فایل"
                      dir="ltr"
                      className="w-full rounded-lg border border-white/[0.1] bg-[#181a20] px-3 py-1.5 text-[12.5px] text-white placeholder:text-white/30 focus:border-[#2997d5] focus:outline-none"
                    />
                  </div>
                  <button
                    type="button"
                    onClick={() => posterInputRef.current?.click()}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-white/[0.1] bg-white/[0.04] px-3 py-1.5 text-[12px] text-white/80 hover:bg-white/[0.08]"
                  >
                    <ImagePlus className="h-3.5 w-3.5 text-[#2997d5]" />
                    <span>انتخاب فایل پوستر از سیستم</span>
                  </button>
                </div>
              </div>

              <div className="grid grid-cols-2 gap-3">
                <div className="col-span-2">
                  <label className="block text-[11.5px] text-white/50 mb-1">عنوان فارسی</label>
                  <input
                    type="text"
                    value={draft.title}
                    onChange={(e) => setDraft({ ...draft, title: e.target.value })}
                    className="w-full rounded-lg border border-white/[0.1] bg-[#181a20] px-3 py-2 text-[13px] text-white focus:border-[#2997d5] focus:outline-none"
                  />
                </div>
                <div className="col-span-2">
                  <label className="block text-[11.5px] text-white/50 mb-1">عنوان اصلی (انگلیسی)</label>
                  <input
                    type="text"
                    dir="ltr"
                    value={draft.originalTitle || ''}
                    onChange={(e) => setDraft({ ...draft, originalTitle: e.target.value })}
                    className="font-latin w-full rounded-lg border border-white/[0.1] bg-[#181a20] px-3 py-2 text-[13px] text-white focus:border-[#2997d5] focus:outline-none"
                  />
                </div>
                <div>
                  <label className="block text-[11.5px] text-white/50 mb-1">نوع اثر</label>
                  <select
                    value={draft.mediaType}
                    onChange={(e) => {
                      const nextType = e.target.value as MediaType;
                      setDraft({
                        ...draft,
                        mediaType: nextType,
                        animationFormat:
                          nextType === 'animation'
                            ? draft.animationFormat || 'movie'
                            : undefined,
                        classificationOverride: true,
                      });
                    }}
                    className="w-full rounded-lg border border-white/[0.1] bg-[#181a20] px-3 py-2 text-[13px] text-white focus:border-[#2997d5] focus:outline-none"
                  >
                    <option value="movie">فیلم</option>
                    <option value="series">سریال</option>
                    <option value="animation">انیمیشن</option>
                  </select>
                  {draft.classificationOverride ? (
                    <p className="mt-1 text-[10.5px] text-white/40">
                      نوع اثر دستی انتخاب شده است.
                    </p>
                  ) : null}
                </div>
                {draft.mediaType === 'animation' ? (
                  <div>
                    <label className="block text-[11.5px] text-white/50 mb-1">نوع انیمیشن</label>
                    <select
                      value={draft.animationFormat || (draft.seasons && draft.seasons.length > 0 ? 'series' : 'movie')}
                      onChange={(e) => {
                        const fmt = e.target.value as AnimationFormat;
                        setDraft({
                          ...draft,
                          animationFormat: fmt,
                          classificationOverride: true,
                          seasons:
                            fmt === 'series'
                              ? draft.seasons && draft.seasons.length > 0
                                ? draft.seasons
                                : [{ seasonNumber: 1, episodeCount: 0 }]
                              : [],
                          seasonsCount: fmt === 'series' ? draft.seasonsCount || 1 : null,
                          episodesCount: fmt === 'series' ? draft.episodesCount ?? null : null,
                        });
                      }}
                      className="w-full rounded-lg border border-white/[0.1] bg-[#181a20] px-3 py-2 text-[13px] text-white focus:border-[#2997d5] focus:outline-none"
                    >
                      <option value="movie">انیمیشن سینمایی</option>
                      <option value="series">انیمیشن سریالی</option>
                    </select>
                  </div>
                ) : null}
                <div>
                  <label className="block text-[11.5px] text-white/50 mb-1">سال انتشار</label>
                  <input
                    type="number"
                    dir="ltr"
                    value={draft.year ?? ''}
                    onChange={(e) =>
                      setDraft({
                        ...draft,
                        year: e.target.value ? Number(e.target.value) : null,
                      })
                    }
                    className="font-mono-num w-full rounded-lg border border-white/[0.1] bg-[#181a20] px-3 py-2 text-[13px] text-white focus:border-[#2997d5] focus:outline-none"
                  />
                  {yearWarning(draft.year) ? (
                    <p className="mt-1 text-[11px] leading-relaxed text-amber-300/85">
                      {yearWarning(draft.year)}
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
                    value={draft.rating}
                    onChange={(e) =>
                      setDraft({ ...draft, rating: Number(e.target.value) || 0 })
                    }
                    className="font-mono-num w-full rounded-lg border border-white/[0.1] bg-[#181a20] px-3 py-2 text-[13px] text-white focus:border-[#2997d5] focus:outline-none"
                  />
                </div>
                <div>
                  <label className="block text-[11.5px] text-white/50 mb-1">مدت زمان (دقیقه)</label>
                  <input
                    type="number"
                    dir="ltr"
                    value={draft.runtime ?? ''}
                    onChange={(e) =>
                      setDraft({
                        ...draft,
                        runtime: e.target.value ? Number(e.target.value) : null,
                      })
                    }
                    className="font-mono-num w-full rounded-lg border border-white/[0.1] bg-[#181a20] px-3 py-2 text-[13px] text-white focus:border-[#2997d5] focus:outline-none"
                  />
                </div>
              </div>

              {isSeriesLike(draft) ? (
                <SeasonEpisodesEditor
                  seasons={draft.seasons}
                  seasonsCount={draft.seasonsCount}
                  episodesCount={draft.episodesCount}
                  onChange={({ seasons, seasonsCount, episodesCount }) =>
                    setDraft({
                      ...draft,
                      animationFormat:
                        draft.mediaType === 'animation' ? 'series' : draft.animationFormat,
                      seasons,
                      seasonsCount,
                      episodesCount,
                    })
                  }
                />
              ) : null}

              <div>
                <label className="block text-[11.5px] text-white/50 mb-1">کارگردان / خالق</label>
                <input
                  type="text"
                  value={draft.director}
                  onChange={(e) => setDraft({ ...draft, director: e.target.value })}
                  placeholder="مثلاً: کریستوفر نولان"
                  className="w-full rounded-lg border border-white/[0.1] bg-[#181a20] px-3 py-2 text-[13px] text-white focus:border-[#2997d5] focus:outline-none"
                />
              </div>

              <div>
                <label className="block text-[11.5px] text-white/50 mb-1">
                  ژانرها (با ویرگول «،» جدا کنید)
                </label>
                <input
                  type="text"
                  value={genresText}
                  onChange={(e) => setGenresText(e.target.value)}
                  placeholder="درام، علمی-تخیلی، معمایی"
                  className="w-full rounded-lg border border-white/[0.1] bg-[#181a20] px-3 py-2 text-[13px] text-white focus:border-[#2997d5] focus:outline-none"
                />
              </div>

              <div>
                <label className="block text-[11.5px] text-white/50 mb-1">
                  کشورها (چند کشور را با ویرگول «،» جدا کنید)
                </label>
                <input
                  type="text"
                  value={countriesText}
                  onChange={(e) => setCountriesText(e.target.value)}
                  placeholder="آمریکا، بریتانیا، فرانسه"
                  className="w-full rounded-lg border border-white/[0.1] bg-[#181a20] px-3 py-2 text-[13px] text-white focus:border-[#2997d5] focus:outline-none"
                />
              </div>

              <div>
                <label className="block text-[11.5px] text-white/50 mb-1">
                  لینک تریلر (YouTube، آپارات، Vimeo یا فایل ویدیو)
                </label>
                <input
                  type="text"
                  dir="ltr"
                  value={draft.trailerUrl}
                  onChange={(e) => setDraft({ ...draft, trailerUrl: e.target.value })}
                  placeholder="https://www.youtube.com/watch?v=..."
                  className="font-latin w-full rounded-lg border border-white/[0.1] bg-[#181a20] px-3 py-2 text-[12.5px] text-white focus:border-[#2997d5] focus:outline-none"
                />
              </div>

              {/* Cast Editor */}
              <div className="space-y-2 pt-1">
                <label className="block text-[11.5px] text-white/50">بازیگران</label>
                <div className="flex gap-2">
                  <input
                    type="text"
                    value={newActorName}
                    onChange={(e) => setNewActorName(e.target.value)}
                    placeholder="نام بازیگر"
                    className="flex-1 rounded-lg border border-white/[0.1] bg-[#181a20] px-2.5 py-1.5 text-[12.5px] text-white focus:border-[#2997d5] focus:outline-none"
                  />
                  <input
                    type="text"
                    value={newActorRole}
                    onChange={(e) => setNewActorRole(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') {
                        e.preventDefault();
                        handleAddCastMember();
                      }
                    }}
                    placeholder="نقش (اختیاری)"
                    className="w-28 rounded-lg border border-white/[0.1] bg-[#181a20] px-2.5 py-1.5 text-[12.5px] text-white focus:border-[#2997d5] focus:outline-none"
                  />
                  <button
                    type="button"
                    onClick={handleAddCastMember}
                    className="rounded-lg bg-white/[0.08] px-2.5 py-1.5 text-white hover:bg-white/[0.14]"
                    title="افزودن بازیگر"
                  >
                    <UserPlus className="h-4 w-4" />
                  </button>
                </div>

                {draft.cast.length > 0 ? (
                  <div className="divide-y divide-white/[0.06] rounded-lg border border-white/[0.08] bg-[#191f2a]">
                    {draft.cast.map((actor, idx) => (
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
                            disabled={idx === draft.cast.length - 1}
                            onClick={() => handleMoveCastMember(idx, 'down')}
                            title="انتقال به پایین"
                            className="p-1 text-white/35 hover:text-white disabled:opacity-20"
                          >
                            <ArrowDown className="h-3.5 w-3.5" />
                          </button>
                          <button
                            type="button"
                            onClick={() => handleRemoveCastMember(idx)}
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

              <div>
                <label className="block text-[11.5px] text-white/50 mb-1">خلاصه داستان</label>
                <textarea
                  rows={3}
                  value={draft.overview}
                  onChange={(e) => setDraft({ ...draft, overview: e.target.value })}
                  className="w-full rounded-lg border border-white/[0.1] bg-[#181a20] px-3 py-2 text-[12.5px] leading-relaxed text-white focus:border-[#2997d5] focus:outline-none"
                />
              </div>

              <div>
                <label className="block text-[11.5px] text-white/50 mb-1">نام پوشه روی سیستم</label>
                <input
                  type="text"
                  dir="ltr"
                  value={draft.folderName || ''}
                  onChange={(e) => setDraft({ ...draft, folderName: e.target.value })}
                  className="font-latin w-full rounded-lg border border-white/[0.1] bg-[#181a20] px-3 py-2 text-[12.5px] text-white focus:border-[#2997d5] focus:outline-none"
                />
              </div>

              <div>
                <label className="block text-[11.5px] text-white/50 mb-1">یادداشت مرتب‌سازی</label>
                <input
                  type="text"
                  value={draft.notes || ''}
                  onChange={(e) => setDraft({ ...draft, notes: e.target.value })}
                  placeholder="مثلاً: زیرنویس فارسی هماهنگ شده"
                  className="w-full rounded-lg border border-white/[0.1] bg-[#181a20] px-3 py-2 text-[12.5px] text-white focus:border-[#2997d5] focus:outline-none"
                />
              </div>

              <div className="flex items-center justify-end gap-2 pt-2">
                <button
                  type="button"
                  onClick={() => setIsEditing(false)}
                  className="rounded-lg px-3.5 py-2 text-[12.5px] text-white/65 hover:bg-white/[0.06]"
                >
                  انصراف
                </button>
                <button
                  type="button"
                  onClick={handleSaveEdit}
                  className="rounded-lg bg-[#2997d5] px-4 py-2 text-[12.5px] font-medium text-white hover:bg-[#3aa8e4]"
                >
                  ذخیره تغییرات
                </button>
              </div>
            </div>
          ) : (
            /* Live Preview Mode (Purely Organization & Metadata) */
            <>
              {/* Hero Poster & Core Title */}
              <div className="flex gap-4">
                <button
                  type="button"
                  onClick={() => setPosterLightbox(true)}
                  className="group relative aspect-[3/4] w-32 shrink-0 overflow-hidden rounded-xl border border-white/[0.1] bg-[#181a20] shadow-lg shadow-black/40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[#2997d5]"
                  title="بزرگ‌نمایی پوستر"
                >
                  <PosterImage
                    src={item.posterUrl}
                    localPath={item.mediaFiles?.posterPath}
                    title={item.title}
                    originalTitle={item.originalTitle}
                    year={item.year}
                    mediaType={item.mediaType}
                    className="h-full w-full transition-transform duration-300 group-hover:scale-[1.03]"
                  />
                  <span className="absolute bottom-1.5 left-1.5 rounded-md bg-black/70 p-1 text-white/80 opacity-0 transition-opacity group-hover:opacity-100">
                    <Maximize2 className="h-3 w-3" />
                  </span>
                </button>

                <div className="flex flex-1 flex-col justify-between min-w-0 py-0.5">
                  <div>
                    <h2 className="text-[19px] font-bold leading-snug text-white text-balance">
                      {item.title}
                    </h2>
                    {item.originalTitle && item.originalTitle !== item.title ? (
                      <p className="font-latin mt-0.5 text-[13px] text-white/50 truncate" dir="ltr">
                        {item.originalTitle}
                      </p>
                    ) : null}

                    {/* Clean Unboxed Metadata Line */}
                    <div className="mt-2.5 flex flex-wrap items-center gap-x-2 gap-y-1 text-[12.5px] text-white/65">
                      <span>
                        {item.mediaType === 'series'
                          ? 'سریال'
                          : item.mediaType === 'animation'
                          ? isSeriesLike(item)
                            ? 'انیمیشن سریالی'
                            : 'انیمیشن سینمایی'
                          : 'فیلم'}
                      </span>
                      {item.year ? (
                        <>
                          <span aria-hidden="true">·</span>
                          <span className="font-mono-num">{item.year}</span>
                        </>
                      ) : null}
                      {item.runtime ? (
                        <>
                          <span aria-hidden="true">·</span>
                          <span className="font-mono-num">{item.runtime} دقیقه</span>
                        </>
                      ) : null}
                      {getDisplaySeasonsCount(item.seasons, item.seasonsCount) ? (
                        <>
                          <span aria-hidden="true">·</span>
                          <span className="font-mono-num">
                            {getDisplaySeasonsCount(item.seasons, item.seasonsCount)} فصل
                          </span>
                        </>
                      ) : null}
                      {getDisplayEpisodesTotal(item.seasons, item.episodesCount) ? (
                        <>
                          <span aria-hidden="true">·</span>
                          <span className="font-mono-num">
                            {getDisplayEpisodesTotal(item.seasons, item.episodesCount)} قسمت
                          </span>
                        </>
                      ) : null}
                      {item.rating > 0 ? (
                        <>
                          <span aria-hidden="true">·</span>
                          <span className="font-mono-num font-semibold text-amber-300">
                            {item.rating.toFixed(1)} / 10
                          </span>
                        </>
                      ) : null}
                    </div>

                    {item.seasons && item.seasons.length > 0 ? (
                      <div className="mt-2 flex flex-wrap gap-1.5 text-[11px] text-white/60">
                        {item.seasons.map((s) => (
                          <span
                            key={s.seasonNumber}
                            className="rounded-md border border-white/[0.08] bg-white/[0.04] px-2 py-0.5 font-mono-num"
                          >
                            فصل {s.seasonNumber}: {s.episodeCount} قسمت
                          </span>
                        ))}
                      </div>
                    ) : null}
                  </div>

                  {/* Organization Completeness & Quick Poster Upload */}
                  <div className="mt-3 space-y-2">
                    <div className="flex items-center justify-between text-[11.5px]">
                      {missingFields.length === 0 ? (
                        <span className="inline-flex items-center gap-1.5 text-emerald-400">
                          <CheckCircle2 className="h-3.5 w-3.5" />
                          <span>اطلاعات کامل (۱۰۰٪)</span>
                        </span>
                      ) : (
                        <span className="text-amber-300/90">
                          ناقص (<span className="font-mono-num">{completionPct}%</span>) ·{' '}
                          {missingFields
                            .slice(0, 3)
                            .map((m) => m.label)
                            .join('، ')}
                        </span>
                      )}
                    </div>

                    <button
                      type="button"
                      onClick={() => posterInputRef.current?.click()}
                      className="inline-flex items-center gap-1.5 text-[11.5px] text-white/50 hover:text-[#2997d5] transition-colors"
                    >
                      <ImagePlus className="h-3.5 w-3.5" />
                      <span>تغییر سریع پوستر از فایل</span>
                    </button>
                  </div>
                </div>
              </div>

              {/* Genres & Director (Unboxed Typographic Sections) */}
              <div className="space-y-3 border-t border-white/[0.07] pt-4 text-[13px]">
                <div className="flex items-baseline justify-between gap-4">
                  <span className="shrink-0 text-[12px] text-white/45">کارگردان</span>
                  <span className="text-left font-medium text-white/90">
                    {item.director || 'ثبت نشده'}
                  </span>
                </div>

                <div className="flex items-baseline justify-between gap-4">
                  <span className="shrink-0 text-[12px] text-white/45">ژانرها</span>
                  <div className="flex flex-wrap justify-end gap-x-1.5 gap-y-1 text-left">
                    {item.genres.length > 0 ? (
                      item.genres.map((genre, idx) => (
                        <span key={genre} className="inline-flex items-center gap-1.5">
                          {idx > 0 ? <span className="text-white/25">·</span> : null}
                          <button
                            type="button"
                            onClick={() => onFilterByGenre(genre)}
                            className="text-white/85 hover:text-[#2997d5] transition-colors"
                          >
                            {genre}
                          </button>
                        </span>
                      ))
                    ) : (
                      <span className="text-white/40">ثبت نشده</span>
                    )}
                  </div>
                </div>

                <div className="flex items-baseline justify-between gap-4">
                  <span className="shrink-0 text-[12px] text-white/45">کشور</span>
                  <span className="text-left font-medium text-white/85">
                    {item.countries && item.countries.length > 0
                      ? item.countries.join(' · ')
                      : 'ثبت نشده'}
                  </span>
                </div>
              </div>

              {/* Synopsis */}
              {item.overview ? (
                <div className="border-t border-white/[0.07] pt-4">
                  <h3 className="text-[12px] font-medium text-white/45 mb-1.5">خلاصه داستان</h3>
                  <p className="text-[13px] leading-relaxed text-white/80">{item.overview}</p>
                </div>
              ) : null}

              {/* Cast List */}
              <div className="border-t border-white/[0.07] pt-4">
                <div className="flex items-center justify-between mb-2">
                  <h3 className="text-[12px] font-medium text-white/45">بازیگران</h3>
                  <button
                    type="button"
                    onClick={() => {
                      setDraft({
                        ...item,
                        cast: [...item.cast],
                        genres: [...item.genres],
                        countries: [...(item.countries || [])],
                      });
                      setGenresText(item.genres.join('، '));
                      setCountriesText((item.countries || []).join('، '));
                      setIsEditing(true);
                    }}
                    className="inline-flex items-center gap-1 text-[11.5px] text-[#2997d5] hover:underline"
                  >
                    <Plus className="h-3 w-3" />
                    <span>ویرایش بازیگران</span>
                  </button>
                </div>

                {item.cast.length > 0 ? (
                  <div className="grid grid-cols-2 gap-x-4 gap-y-2">
                    {item.cast.slice(0, 10).map((actor, idx) => (
                      <div key={`${actor.name}-${idx}`} className="min-w-0">
                        {onSelectActor ? (
                          <button
                            type="button"
                            onClick={() => onSelectActor(actor.name)}
                            className="block max-w-full truncate text-right text-[12.5px] font-medium text-white/90 hover:text-[#2997d5] transition-colors"
                          >
                            {actor.name}
                          </button>
                        ) : (
                          <p className="truncate text-[12.5px] font-medium text-white/90">
                            {actor.name}
                          </p>
                        )}
                        {actor.character ? (
                          <p className="font-latin truncate text-[11px] text-white/40" dir="ltr">
                            {actor.character}
                          </p>
                        ) : null}
                      </div>
                    ))}
                  </div>
                ) : (
                  <p className="text-[12.5px] text-white/40">هنوز بازیگری ثبت نشده است.</p>
                )}
              </div>

              {/* Trailer Preview & Manual URL Entry */}
              <div className="border-t border-white/[0.07] pt-4 space-y-3">
                <div className="flex items-center justify-between">
                  <div className="min-w-0">
                    <h3 className="text-[12px] font-medium text-white/45">تریلر</h3>
                    <p className="mt-0.5 text-[10.5px] text-white/35">
                      {trailer.state === 'local_available'
                        ? 'تریلر محلی آماده پخش است (بدون اینترنت)'
                        : trailer.state === 'remote_available'
                        ? 'فقط لینک آنلاین ثبت شده و تریلر دانلود نشده است'
                        : stateLabel(trailer.state)}
                    </p>
                  </div>
                  {hasTrailerPlayback ? (
                    <div className="flex items-center gap-2">
                      <button
                        type="button"
                        onClick={() => setShowInlineTrailer((v) => !v)}
                        className="inline-flex items-center gap-1 text-[11.5px] font-medium text-[#2997d5] hover:underline"
                      >
                        <Play className="h-3 w-3 fill-current" />
                        <span>{showInlineTrailer ? 'بستن پیش‌نمایش' : 'پخش پیش‌نمایش'}</span>
                      </button>
                      <button
                        type="button"
                        onClick={() => onOpenTrailerModal(item)}
                        className="inline-flex items-center gap-1 text-[11.5px] text-white/60 hover:text-white"
                        title="بزرگ‌نمایی"
                      >
                        <Maximize2 className="h-3 w-3" />
                      </button>
                    </div>
                  ) : null}
                </div>

                <div className="flex items-center gap-2">
                  <input
                    type="text"
                    dir="ltr"
                    value={quickTrailerInput}
                    onChange={(e) => setQuickTrailerInput(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') {
                        e.preventDefault();
                        handleQuickTrailerSave();
                      }
                    }}
                    placeholder="لینک یوتیوب یا آدرس تریلر..."
                    className="font-latin flex-1 rounded-lg border border-white/[0.09] bg-[#181a20] px-3 py-1.5 text-[12px] text-white placeholder:text-white/30 focus:border-[#2997d5] focus:outline-none"
                  />
                  <button
                    type="button"
                    onClick={handleQuickTrailerSave}
                    className="rounded-lg border border-white/[0.1] bg-white/[0.06] px-3 py-1.5 text-[12px] font-medium text-white/85 hover:bg-white/[0.12] transition-colors whitespace-nowrap"
                  >
                    ثبت
                  </button>
                </div>

                {hasTrailerPlayback && showInlineTrailer ? (
                  <div className="overflow-hidden rounded-xl border border-white/[0.1] bg-black aspect-video">
                    {localTrailerSrc ? (
                      <video
                        src={localTrailerSrc}
                        controls
                        playsInline
                        className="h-full w-full object-contain"
                      />
                    ) : parsedTrailer && parsedTrailer.kind === 'video' ? (
                      <video
                        src={parsedTrailer.embedUrl}
                        controls
                        className="h-full w-full object-contain"
                      />
                    ) : parsedTrailer && parsedTrailer.kind === 'external' ? (
                      <div className="flex h-full flex-col items-center justify-center gap-2 p-4 text-center">
                        <p className="text-[12px] text-white/65">
                          این لینک در پنجره جدید باز می‌شود.
                        </p>
                        <a
                          href={parsedTrailer.originalUrl}
                          target="_blank"
                          rel="noreferrer"
                          className="inline-flex items-center gap-1.5 rounded-lg bg-[#2997d5] px-3 py-1.5 text-[12px] font-medium text-white"
                        >
                          <ExternalLink className="h-3.5 w-3.5" />
                          <span>باز کردن تریلر</span>
                        </a>
                      </div>
                    ) : parsedTrailer ? (
                      <iframe
                        src={parsedTrailer.embedUrl}
                        title={`تریلر ${item.title}`}
                        allow="accelerometer; autoplay; clipboard-write; encrypted-media; gyroscope; picture-in-picture"
                        allowFullScreen
                        className="h-full w-full border-0"
                      />
                    ) : null}
                  </div>
                ) : hasTrailerPlayback ? (
                  <button
                    type="button"
                    onClick={() => setShowInlineTrailer(true)}
                    className="flex w-full items-center justify-between rounded-xl border border-white/[0.08] bg-[#191f2a] px-3.5 py-2.5 text-right hover:border-white/[0.16] hover:bg-[#202938] transition-colors"
                  >
                    <div className="flex items-center gap-2.5 min-w-0">
                      <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-[#2997d5]/18 text-[#2997d5]">
                        <Play className="h-4 w-4 fill-current" />
                      </span>
                      <div className="min-w-0">
                        <p className="text-[12.5px] font-medium text-white">
                          {localTrailerSrc ? 'تریلر محلی' : 'پیش‌نمایش آنلاین تریلر'}
                        </p>
                        <p className="font-latin truncate text-[11px] text-white/40" dir="ltr">
                          {localTrailerSrc || parsedTrailer?.originalUrl || item.trailerUrl}
                        </p>
                      </div>
                    </div>
                  </button>
                ) : (
                  <div className="space-y-2">
                    {trailer.state !== 'missing' && item.mediaFiles?.trailerPath ? (
                      <p className="text-[11.5px] leading-relaxed text-amber-300/85">
                        {stateLabel(trailer.state)}: مسیر ثبت‌شده تریلر معتبر نیست و پخش نمی‌شود.
                      </p>
                    ) : null}
                    {item.trailerUrl.trim() ? (
                      <button
                        type="button"
                        disabled={!isDesktop() || trailerDownloading}
                        onClick={() => void handleDownloadTrailer()}
                        className="inline-flex items-center gap-1.5 rounded-lg border border-[#2997d5]/40 bg-[#2997d5]/15 px-3 py-1.5 text-[11.5px] font-medium text-white hover:bg-[#2997d5]/25 disabled:opacity-50"
                      >
                        <RefreshCw className="h-3.5 w-3.5" />
                        <span>{trailerDownloading ? 'در حال دانلود تریلر...' : 'دانلود تریلر با yt-dlp'}</span>
                      </button>
                    ) : (
                      <button
                        type="button"
                        onClick={() => onSyncTmdb(item)}
                        className="inline-flex items-center gap-1.5 rounded-lg border border-white/[0.1] bg-white/[0.05] px-3 py-1.5 text-[11.5px] font-medium text-white/85 hover:bg-white/[0.1]"
                      >
                        <RefreshCw className="h-3.5 w-3.5" />
                        <span>جستجوی تریلر در TMDb</span>
                      </button>
                    )}
                    {trailerNotice ? (
                      <p className="text-[11.5px] text-[#60b0ff]">{trailerNotice}</p>
                    ) : null}
                  </div>
                )}
                {poster.state !== 'local_available' && poster.state !== 'remote_available' && item.mediaFiles?.posterPath ? (
                  <p className="text-[11px] text-amber-300/80">
                    پوستر: {stateLabel(poster.state)}
                  </p>
                ) : null}
              </div>

              {isDesktop() ? (
                <div className="border-t border-white/[0.07] pt-4 space-y-1.5">
                  <button
                    type="button"
                    disabled={assetSaving}
                    onClick={() => void handleSaveMovieAssets()}
                    className="w-full rounded-lg border border-[#2997d5]/40 bg-[#2997d5]/15 px-3 py-2 text-[12px] font-medium text-white hover:bg-[#2997d5]/25 disabled:opacity-50"
                  >
                    {assetSaving
                      ? 'در حال ذخیره پوستر و تریلر...'
                      : 'ذخیره پوستر، تریلر و metadata.json در پوشه فیلم'}
                  </button>
                  <p className="text-[11px] leading-relaxed text-white/40">
                    تریلر مستقیم با نام trailer.mp4 کنار فایل ویدیو ذخیره می‌شود؛ لینک‌های<br />
                    یوتیوب/آپارات باید ابتدا به لینک مستقیم mp4 تبدیل شوند.
                  </p>
                  {assetNotice ? (
                    <p className="text-[11.5px] text-[#60b0ff]">{assetNotice}</p>
                  ) : null}
                </div>
              ) : null}

              {/* Folder Organization Helper */}
              <div className="border-t border-white/[0.07] pt-4 space-y-2.5">
                <div className="flex items-center justify-between">
                  <span className="inline-flex items-center gap-1.5 text-[12px] font-medium text-white/45">
                    <Folder className="h-3.5 w-3.5" />
                    <span>نام‌گذاری و پوشه</span>
                  </span>
                  {item.sourceHtmlName ? (
                    <span
                      className="font-latin text-[11px] text-white/40 truncate max-w-[180px]"
                      dir="ltr"
                    >
                      {item.sourceHtmlName}
                    </span>
                  ) : null}
                </div>

                {item.folderName ? (
                  <div className="rounded-lg border border-white/[0.06] bg-[#191f2a] px-3 py-2">
                    <p className="text-[10.5px] text-white/40 mb-0.5">پوشه فعلی</p>
                    <p className="font-latin text-[12px] text-white/75 truncate" dir="ltr">
                      {item.folderName}
                    </p>
                  </div>
                ) : null}

                <div className="flex items-center justify-between gap-2 rounded-lg border border-white/[0.06] bg-[#191f2a] px-3 py-2">
                  <div className="min-w-0">
                    <p className="text-[10.5px] text-white/40 mb-0.5">نام استاندارد پیشنهادی پوشه</p>
                    <p className="font-latin text-[12px] text-white/85 truncate" dir="ltr">
                      {suggestedFolderName}
                    </p>
                  </div>
                  <button
                    type="button"
                    onClick={handleCopySuggestedFolder}
                    className="shrink-0 rounded-md p-1.5 text-white/55 hover:bg-white/[0.08] hover:text-white transition-colors"
                    title="کپی نام پوشه"
                  >
                    {copiedFolder ? (
                      <Check className="h-3.5 w-3.5 text-emerald-400" />
                    ) : (
                      <Copy className="h-3.5 w-3.5" />
                    )}
                  </button>
                </div>

                {item.mediaFiles?.primaryFileName ? (
                  <div className="rounded-lg border border-white/[0.06] bg-[#191f2a] px-3 py-2 flex items-center justify-between gap-2">
                    <div className="flex items-center gap-2 min-w-0">
                      <FileVideo className="h-3.5 w-3.5 text-[#2997d5] shrink-0" />
                      <span className="truncate text-[12px] text-white/80">
                        {item.mediaFiles.primaryFileName}
                      </span>
                    </div>
                    {item.mediaFiles.totalSizeBytes ? (
                      <span className="font-mono-num text-[11px] text-white/45 shrink-0">
                        {formatFileSize(item.mediaFiles.totalSizeBytes)}
                      </span>
                    ) : null}
                  </div>
                ) : null}

                {drives.length > 0 ? (
                  (() => {
                    const routing = computeRoutingPlan(item, drives);
                    return (
                      <div className="rounded-lg border border-white/[0.06] bg-[#191f2a] px-3 py-2 space-y-1">
                        <div className="flex items-center justify-between gap-2 text-[10.5px] text-white/45">
                          <span className="inline-flex items-center gap-1">
                            <HardDrive className="h-3 w-3 text-[#2997d5]" />
                            <span>{routing.drive?.name || 'مسیر هارد'}</span>
                          </span>
                          <span>
                            {item.organizationStatus === 'moved' ? 'منتقل‌شده' : 'مسیر پیشنهادی'}
                          </span>
                        </div>
                        <p className="font-latin text-[11.5px] text-white/80 truncate" dir="ltr">
                          {routing.fullDisplayPath}
                        </p>
                      </div>
                    );
                  })()
                ) : null}

                {item.notes ? (
                  <p className="text-[12px] text-white/55">یادداشت: {item.notes}</p>
                ) : null}
              </div>

              {/* Delete Control */}
              <div className="border-t border-white/[0.07] pt-4 flex items-center justify-between">
                {confirmDelete ? (
                  <div className="flex w-full items-center justify-between gap-2 rounded-lg border border-rose-500/30 bg-rose-500/10 px-3 py-2">
                    <span className="text-[12px] text-rose-200">این مورد حذف شود؟</span>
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
                        onClick={() => onDelete(item.id)}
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
                    <span>حذف از آرشیو</span>
                  </button>
                )}
              </div>
            </>
          )}
        </div>

        <input
          ref={posterInputRef}
          type="file"
          accept="image/*"
          className="hidden"
          onChange={(e) => {
            handlePosterFileUpload(e.target.files?.[0]);
            e.target.value = '';
          }}
        />
      </aside>

      {/* Poster Quick Look Lightbox */}
      {posterLightbox ? (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/85 backdrop-blur-md p-6"
          onClick={() => setPosterLightbox(false)}
        >
          <div
            className="relative max-h-[88vh] max-w-md w-full overflow-hidden rounded-2xl border border-white/15 bg-[#12141a] shadow-2xl"
            onClick={(e) => e.stopPropagation()}
          >
            <button
              type="button"
              onClick={() => setPosterLightbox(false)}
              className="absolute top-3 left-3 z-10 rounded-full bg-black/70 p-2 text-white/80 hover:bg-black hover:text-white"
              aria-label="بستن"
            >
              <X className="h-4 w-4" />
            </button>
            <PosterImage
              src={item.posterUrl}
              localPath={item.mediaFiles?.posterPath}
              title={item.title}
              originalTitle={item.originalTitle}
              year={item.year}
              mediaType={item.mediaType}
              className="aspect-[3/4] w-full"
            />
          </div>
        </div>
      ) : null}
    </>
  );
}
