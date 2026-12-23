import { useEffect, useRef, useState } from 'react';
import {
  Check,
  FileCode2,
  FolderInput,
  Loader2,
  RefreshCw,
  Settings,
  Trash2,
  UploadCloud,
  X,
} from 'lucide-react';
import type { MediaItem, MediaType, TmdbDetailsResult } from '../types/media';
import type { SiteProfile } from '../types/siteProfile';
import {
  candidateToMediaItem,
  collectFilesFromDataTransfer,
  parseDroppedFilesList,
  type ParsedHtmlCandidate,
} from '../utils/htmlParser';
import { fetchTmdbDetails, pickAndParseHtmlNative, searchTmdb } from '../lib/desktop/api';
import { isDesktop } from '../lib/desktop/tauri';
import { PosterImage } from './PosterImage';

interface HtmlImportModalProps {
  isOpen: boolean;
  initialFiles?: File[] | null;
  tmdbConfigured: boolean | null;
  existingCount: number;
  siteProfiles: SiteProfile[];
  onClose: () => void;
  onOpenSettings: () => void;
  onImportItems: (items: MediaItem[]) => void;
}

export function HtmlImportModal({
  isOpen,
  initialFiles,
  tmdbConfigured,
  existingCount,
  siteProfiles,
  onClose,
  onOpenSettings,
  onImportItems,
}: HtmlImportModalProps) {
  const [candidates, setCandidates] = useState<ParsedHtmlCandidate[]>([]);
  const [selectedProfileId, setSelectedProfileId] = useState<string>('auto');
  const [lastFilesBatch, setLastFilesBatch] = useState<File[]>([]);
  const [isParsing, setIsParsing] = useState(false);
  const [isDragging, setIsDragging] = useState(false);
  const [enrichingIds, setEnrichingIds] = useState<Record<string, boolean>>({});
  const [statusMessage, setStatusMessage] = useState<string | null>(null);

  const folderInputRef = useRef<HTMLInputElement>(null);
  const filesInputRef = useRef<HTMLInputElement>(null);

  const processFiles = async (
    files: File[],
    overrideProfileId?: string,
    replaceExisting = false
  ) => {
    if (files.length === 0) return;
    setIsParsing(true);
    setStatusMessage(null);
    const activeProfile = overrideProfileId ?? selectedProfileId;
    try {
      const parsed = await parseDroppedFilesList(files, {
        profiles: siteProfiles,
        forcedProfileId: activeProfile === 'auto' ? null : activeProfile,
      });
      setLastFilesBatch(files);
      if (parsed.length === 0) {
        setStatusMessage('هیچ فایل HTML یا پوشه فیلم معتبری در انتخاب شما یافت نشد.');
      } else {
        setCandidates((prev) => (replaceExisting ? parsed : [...prev, ...parsed]));
      }
    } catch {
      setStatusMessage('خطا در خواندن فایل‌های پوشه. لطفاً دوباره امتحان کنید.');
    } finally {
      setIsParsing(false);
    }
  };

  useEffect(() => {
    if (isOpen && initialFiles && initialFiles.length > 0) {
      processFiles(initialFiles);
    }
  }, [isOpen, initialFiles]);

  useEffect(() => {
    if (!isOpen) {
      setCandidates([]);
      setLastFilesBatch([]);
      setStatusMessage(null);
      setEnrichingIds({});
    }
  }, [isOpen]);

  const handleNativeHtmlPick = async () => {
    setIsParsing(true);
    setStatusMessage(null);
    try {
      const payload = await pickAndParseHtmlNative(selectedProfileId);
      if (!payload) return;
      const candidate: ParsedHtmlCandidate = {
        tempId: `${Date.now()}-${Math.random().toString(36).slice(2, 8)}`,
        folderName: payload.folderName,
        sourceHtmlName: payload.sourceHtmlName,
        matchedProfileName: payload.matchedProfileName || undefined,
        mediaType: payload.mediaType,
        title: payload.title,
        originalTitle: payload.originalTitle || payload.title,
        year: payload.year,
        rating: payload.rating,
        runtime: payload.runtime,
        seasonsCount: null,
        episodesCount: null,
        seasons: [],
        director: payload.director,
        cast: payload.cast.map((member) => ({
          name: member.name,
          character: member.character ?? undefined,
        })),
        genres: payload.genres,
        countries: payload.countries,
        overview: payload.overview,
        posterUrl: payload.posterUrl,
        images: payload.images || [],
        backdropUrl: payload.backdropUrl || '',
        trailerUrl: payload.trailerUrl,
        rawSearchQuery: payload.originalTitle || payload.title,
      };
      setCandidates((prev) => [candidate, ...prev]);
    } catch (error) {
      setStatusMessage(
        error instanceof Error ? error.message : 'خواندن فایل HTML با موتور بومی ناموفق بود.'
      );
    } finally {
      setIsParsing(false);
    }
  };

  const assignCandidateImage = (
    tempId: string,
    image: string,
    role: 'poster' | 'backdrop'
  ) => {
    setCandidates((prev) =>
      prev.map((candidate) =>
        candidate.tempId === tempId
          ? role === 'poster'
            ? { ...candidate, posterUrl: image }
            : { ...candidate, backdropUrl: image }
          : candidate
      )
    );
  };

  if (!isOpen) return null;

  const handleEnrichWithTmdb = async (candidate: ParsedHtmlCandidate) => {
    if (!tmdbConfigured) {
      setStatusMessage('برای تطبیق خودکار، کلید TMDB_API_KEY را در تنظیمات محیطی سرور (Secrets) قرار دهید.');
      return;
    }

    setEnrichingIds((prev) => ({ ...prev, [candidate.tempId]: true }));
    setStatusMessage(null);
    try {
      const params = new URLSearchParams({
        query: candidate.rawSearchQuery || candidate.title,
        type: candidate.mediaType === 'series' ? 'tv' : 'movie',
        language: 'fa-IR',
      });
      if (candidate.year) params.set('year', String(candidate.year));

      const searchData = await searchTmdb({
        query: params.get('query') || candidate.rawSearchQuery || candidate.title,
        type: params.get('type') || (candidate.mediaType === 'series' ? 'tv' : 'movie'),
        language: 'fa-IR',
        year: params.get('year') || undefined,
      });

      const firstMatch = Array.isArray(searchData.results) ? searchData.results[0] : null;
      if (!firstMatch) {
        setStatusMessage(`نتیجه‌ای در TMDB برای «${candidate.title}» پیدا نشد.`);
        return;
      }

      const details: TmdbDetailsResult = await fetchTmdbDetails(
        firstMatch.mediaType,
        firstMatch.tmdbId
      );

      setCandidates((prev) =>
        prev.map((c) => {
          if (c.tempId !== candidate.tempId) return c;
          return {
            ...c,
            mediaType: details.mediaType,
            title: details.title || c.title,
            originalTitle: details.originalTitle || c.originalTitle,
            year: details.year ?? c.year,
            rating: details.rating || c.rating,
            runtime: details.runtime ?? c.runtime,
            seasonsCount: details.seasonsCount ?? c.seasonsCount,
            episodesCount: details.episodesCount ?? c.episodesCount,
            seasons:
              details.seasons && details.seasons.length > 0 ? details.seasons : c.seasons,
            director: details.director || c.director,
            cast: details.cast.length > 0 ? details.cast : c.cast,
            genres: details.genres.length > 0 ? details.genres : c.genres,
            countries:
              details.countries && details.countries.length > 0
                ? details.countries
                : c.countries,
            overview: details.overview || c.overview,
            posterUrl: details.posterUrl || c.posterUrl,
            trailerUrl: details.trailerUrl || c.trailerUrl,
          };
        })
      );
    } catch (err) {
      setStatusMessage(
        err instanceof Error ? err.message : 'خطا در تکمیل اطلاعات از TMDB.'
      );
    } finally {
      setEnrichingIds((prev) => ({ ...prev, [candidate.tempId]: false }));
    }
  };

  const handleEnrichAll = async () => {
    for (const candidate of candidates) {
      await handleEnrichWithTmdb(candidate);
    }
  };

  const handleConfirmImport = () => {
    if (candidates.length === 0) return;
    const newItems = candidates.map((c, idx) =>
      candidateToMediaItem(c, existingCount + idx + 1)
    );
    onImportItems(newItems);
    onClose();
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/80 backdrop-blur-md p-4"
      onClick={onClose}
    >
      <div
        className="flex max-h-[88vh] w-full max-w-3xl flex-col overflow-hidden rounded-2xl border border-white/[0.12] bg-[#13151b] shadow-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="flex items-center justify-between border-b border-white/[0.08] px-6 py-4">
          <div className="flex items-center gap-3">
            <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-[#2997d5]/18 text-[#2997d5]">
              <FolderInput className="h-4.5 w-4.5" />
            </div>
            <div>
              <h2 className="text-[15.5px] font-semibold text-white">
                وارد کردن پوشه دانلودشده و صفحات HTML
              </h2>
              <p className="text-[12px] text-white/45">
                استخراج خودکار عنوان، بازیگران، کارگردان، ژانر، تریلر و پوستر از صفحات ذخیره‌شده
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg p-1.5 text-white/55 hover:bg-white/[0.08] hover:text-white"
            aria-label="بستن"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        {/* Body */}
        <div className="flex-1 overflow-y-auto p-6 space-y-5">
          {/* Learned Site Profile Selector Bar */}
          <div className="flex flex-wrap items-center justify-between gap-2.5 rounded-xl border border-white/[0.08] bg-[#191f2a] px-3.5 py-2.5">
            <div className="flex items-center gap-2.5 min-w-0 flex-1">
              <span className="text-[12px] text-white/55 whitespace-nowrap">الگوی استخراج سایت:</span>
              <select
                value={selectedProfileId}
                onChange={(e) => {
                  const nextId = e.target.value;
                  setSelectedProfileId(nextId);
                  if (lastFilesBatch.length > 0) {
                    processFiles(lastFilesBatch, nextId, true);
                  }
                }}
                className="min-w-[180px] flex-1 max-w-xs rounded-lg border border-white/[0.1] bg-[#191f2a] px-2.5 py-1.5 text-[12px] text-white focus:border-[#2997d5] focus:outline-none"
              >
                <option value="auto">
                  تشخیص خودکار ({siteProfiles.length} الگوی ذخیره‌شده)
                </option>
                {siteProfiles.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.name}
                  </option>
                ))}
              </select>
            </div>
            <button
              type="button"
              onClick={() => {
                onClose();
                onOpenSettings();
              }}
              className="inline-flex items-center gap-1.5 rounded-lg border border-white/[0.1] bg-white/[0.05] px-3 py-1.5 text-[12px] text-white/85 hover:bg-white/[0.1] whitespace-nowrap"
            >
              <Settings className="h-3.5 w-3.5 text-[#2997d5]" />
              <span>آموزش سایت جدید</span>
            </button>
          </div>

          {/* Dropzone */}
          <div
            onDragOver={(e) => {
              e.preventDefault();
              setIsDragging(true);
            }}
            onDragLeave={() => setIsDragging(false)}
            onDrop={async (e) => {
              e.preventDefault();
              setIsDragging(false);
              const files = await collectFilesFromDataTransfer(e.dataTransfer);
              await processFiles(files);
            }}
            className={`flex flex-col items-center justify-center rounded-xl border border-dashed px-6 py-8 text-center transition-colors ${
              isDragging
                ? 'border-[#2997d5] bg-[#2997d5]/10'
                : 'border-white/[0.14] bg-[#181a21] hover:border-white/[0.25]'
            }`}
          >
            {isParsing ? (
              <Loader2 className="h-7 w-7 animate-spin text-[#2997d5]" />
            ) : (
              <UploadCloud className="h-7 w-7 text-[#2997d5]" />
            )}
            <p className="mt-3 text-[13.5px] font-medium text-white">
              پوشه فیلم/سریال یا فایل‌های HTML را اینجا بکشید و رها کنید
            </p>
            <p className="mt-1 text-[12px] text-white/45">
              پشتیبانی از صفحات ذخیره‌شده IMDb، TMDB، سایت‌های فیلم، JSON-LD و تصاویر محلی داخل پوشه
            </p>

            <div className="mt-4 flex flex-wrap items-center justify-center gap-2.5">
              <button
                type="button"
                onClick={() => folderInputRef.current?.click()}
                className="flex items-center gap-2 rounded-lg bg-[#2997d5] px-4 py-2 text-[12.5px] font-medium text-white hover:bg-[#3aa8e4] transition-colors whitespace-nowrap"
              >
                <FolderInput className="h-4 w-4" />
                <span>انتخاب پوشه از سیستم</span>
              </button>
              <button
                type="button"
                onClick={() => filesInputRef.current?.click()}
                className="flex items-center gap-2 rounded-lg border border-white/[0.1] bg-white/[0.05] px-4 py-2 text-[12.5px] font-medium text-white/85 hover:bg-white/[0.1] transition-colors whitespace-nowrap"
              >
                <FileCode2 className="h-4 w-4" />
                <span>انتخاب فایل‌های HTML</span>
              </button>
              {isDesktop() ? (
                <button
                  type="button"
                  onClick={() => void handleNativeHtmlPick()}
                  className="flex items-center gap-2 rounded-lg border border-[#2997d5]/40 bg-[#2997d5]/15 px-4 py-2 text-[12.5px] font-medium text-white hover:bg-[#2997d5]/25 transition-colors whitespace-nowrap"
                >
                  <FolderInput className="h-4 w-4 text-[#60b0ff]" />
                  <span>انتخاب HTML با دیالوگ ویندوز</span>
                </button>
              ) : null}
            </div>

            <input
              ref={folderInputRef}
              type="file"
              webkitdirectory=""
              multiple
              className="hidden"
              onChange={(e) => {
                processFiles(Array.from(e.target.files || []));
                e.target.value = '';
              }}
            />
            <input
              ref={filesInputRef}
              type="file"
              accept=".html,.htm"
              multiple
              className="hidden"
              onChange={(e) => {
                processFiles(Array.from(e.target.files || []));
                e.target.value = '';
              }}
            />
          </div>

          {statusMessage ? (
            <div className="rounded-lg border border-amber-500/30 bg-amber-500/10 px-4 py-2.5 text-[12.5px] text-amber-200">
              {statusMessage}
            </div>
          ) : null}

          {/* Extracted Candidates List */}
          {candidates.length > 0 ? (
            <div className="space-y-3">
              <div className="flex items-center justify-between">
                <span className="text-[12.5px] font-medium text-white/70">
                  موارد استخراج‌شده ({candidates.length})
                </span>
                {tmdbConfigured ? (
                  <button
                    type="button"
                    onClick={handleEnrichAll}
                    className="inline-flex items-center gap-1.5 text-[12px] font-medium text-[#2997d5] hover:underline"
                  >
                    <RefreshCw className="h-3.5 w-3.5" />
                    <span>تطبیق همه با TMDB</span>
                  </button>
                ) : null}
              </div>

              <div className="divide-y divide-white/[0.07] rounded-xl border border-white/[0.08] bg-[#191f2a]">
                {candidates.map((cand) => {
                  const isBusy = Boolean(enrichingIds[cand.tempId]);
                  return (
                    <div key={cand.tempId} className="flex items-start gap-3.5 p-3.5">
                      <div className="h-20 w-14 shrink-0 overflow-hidden rounded-lg border border-white/[0.08] bg-[#1d2029]">
                        <PosterImage
                          src={cand.posterUrl}
                          title={cand.title}
                          originalTitle={cand.originalTitle}
                          year={cand.year}
                          mediaType={cand.mediaType}
                          className="h-full w-full"
                        />
                      </div>

                      <div className="flex-1 min-w-0 space-y-1.5">
                        <div className="flex flex-wrap items-center gap-2">
                          <input
                            type="text"
                            value={cand.title}
                            onChange={(e) =>
                              setCandidates((prev) =>
                                prev.map((item) =>
                                  item.tempId === cand.tempId
                                    ? { ...item, title: e.target.value }
                                    : item
                                )
                              )
                            }
                            className="flex-1 min-w-[160px] rounded-md border border-white/[0.08] bg-[#191f2a] px-2.5 py-1 text-[13px] font-medium text-white focus:border-[#2997d5] focus:outline-none"
                          />
                          <select
                            value={cand.mediaType}
                            onChange={(e) =>
                              setCandidates((prev) =>
                                prev.map((item) =>
                                  item.tempId === cand.tempId
                                    ? {
                                        ...item,
                                        mediaType: e.target.value as MediaType,
                                      }
                                    : item
                                )
                              )
                            }
                            className="rounded-md border border-white/[0.08] bg-[#191f2a] px-2 py-1 text-[12px] text-white/85 focus:border-[#2997d5] focus:outline-none"
                          >
                            <option value="movie">فیلم</option>
                            <option value="series">سریال</option>
                            <option value="animation">انیمیشن</option>
                          </select>
                        </div>

                        <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-[11.5px] text-white/50">
                          {cand.matchedProfileName ? (
                            <span className="text-[#2997d5]">الگو: {cand.matchedProfileName}</span>
                          ) : null}
                          {cand.year ? (
                            <>
                              {cand.matchedProfileName ? <span>·</span> : null}
                              <span className="font-mono-num">{cand.year}</span>
                            </>
                          ) : null}
                          {cand.director ? (
                            <>
                              {cand.year || cand.matchedProfileName ? <span>·</span> : null}
                              <span>کارگردان: {cand.director}</span>
                            </>
                          ) : null}
                          {cand.cast.length > 0 ? (
                            <>
                              <span>·</span>
                              <span className="font-mono-num">{cand.cast.length} بازیگر</span>
                            </>
                          ) : null}
                          {cand.genres.length > 0 ? (
                            <>
                              <span>·</span>
                              <span>{cand.genres.slice(0, 3).join('، ')}</span>
                            </>
                          ) : null}
                          {cand.countries.length > 0 ? (
                            <>
                              <span>·</span>
                              <span>{cand.countries.join('، ')}</span>
                            </>
                          ) : null}
                        </div>

                        {cand.sourceHtmlName ? (
                          <p className="font-latin truncate text-[11px] text-white/35" dir="ltr">
                            {cand.folderName} / {cand.sourceHtmlName}
                          </p>
                        ) : null}

                        {cand.images.length > 0 ? (
                          <div className="mt-1.5 rounded-lg border border-white/[0.07] bg-[#12141a] p-2">
                            <p className="mb-1.5 text-[10.5px] text-white/45">
                              {cand.images.length} تصویر یافت شد؛ نقش هر تصویر را انتخاب کنید (پوستر / بنر)
                            </p>
                            <div className="flex gap-2 overflow-x-auto pb-1">
                              {cand.images.slice(0, 12).map((image) => {
                                const isPoster = cand.posterUrl === image;
                                const isBackdrop = cand.backdropUrl === image;
                                return (
                                  <div key={image} className="w-[86px] shrink-0 space-y-1">
                                    <div
                                      className={`relative h-[116px] w-[86px] overflow-hidden rounded-md border bg-[#1d2029] ${
                                        isPoster
                                          ? 'border-[#2997d5]'
                                          : isBackdrop
                                          ? 'border-purple-400/70'
                                          : 'border-white/[0.08]'
                                      }`}
                                    >
                                      <img
                                        src={image}
                                        alt="تصویر یافت‌شده"
                                        loading="lazy"
                                        className="h-full w-full object-cover"
                                      />
                                      {isPoster || isBackdrop ? (
                                        <span className="absolute bottom-1 right-1 rounded bg-black/75 px-1 py-0.5 text-[9.5px] text-white">
                                          {isPoster ? 'پوستر' : 'بنر'}
                                        </span>
                                      ) : null}
                                    </div>
                                    <div className="flex gap-1">
                                      <button
                                        type="button"
                                        onClick={() =>
                                          assignCandidateImage(cand.tempId, image, 'poster')
                                        }
                                        className={`flex-1 rounded px-1 py-0.5 text-[10px] ${
                                          isPoster
                                            ? 'bg-[#2997d5] text-white'
                                            : 'bg-white/[0.06] text-white/70 hover:bg-white/[0.12]'
                                        }`}
                                      >
                                        پوستر
                                      </button>
                                      <button
                                        type="button"
                                        onClick={() =>
                                          assignCandidateImage(cand.tempId, image, 'backdrop')
                                        }
                                        className={`flex-1 rounded px-1 py-0.5 text-[10px] ${
                                          isBackdrop
                                            ? 'bg-purple-500 text-white'
                                            : 'bg-white/[0.06] text-white/70 hover:bg-white/[0.12]'
                                        }`}
                                      >
                                        بنر
                                      </button>
                                    </div>
                                  </div>
                                );
                              })}
                            </div>
                          </div>
                        ) : null}
                      </div>

                      <div className="flex items-center gap-1.5 shrink-0">
                        <button
                          type="button"
                          disabled={isBusy}
                          onClick={() => handleEnrichWithTmdb(cand)}
                          title="جستجو و تکمیل متادیتا از TMDB"
                          className="flex items-center gap-1 rounded-lg border border-white/[0.1] bg-white/[0.05] px-2.5 py-1.5 text-[11.5px] text-white/85 hover:bg-white/[0.1] disabled:opacity-50"
                        >
                          {isBusy ? (
                            <Loader2 className="h-3.5 w-3.5 animate-spin text-[#2997d5]" />
                          ) : (
                            <RefreshCw className="h-3.5 w-3.5 text-[#2997d5]" />
                          )}
                          <span>TMDB</span>
                        </button>
                        <button
                          type="button"
                          onClick={() =>
                            setCandidates((prev) =>
                              prev.filter((item) => item.tempId !== cand.tempId)
                            )
                          }
                          className="rounded-lg p-1.5 text-white/40 hover:bg-white/[0.07] hover:text-rose-400"
                          title="حذف از صف ورود"
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </button>
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>
          ) : null}
        </div>

        {/* Footer */}
        <div className="flex items-center justify-between border-t border-white/[0.08] px-6 py-3.5 bg-[#191f2a]">
          <span className="text-[12px] text-white/45">
            {candidates.length > 0
              ? `${candidates.length} مورد آماده افزودن به کتابخانه`
              : 'یک پوشه یا فایل HTML انتخاب کنید'}
          </span>
          <div className="flex items-center gap-2.5">
            <button
              type="button"
              onClick={onClose}
              className="rounded-lg px-4 py-2 text-[12.5px] text-white/65 hover:bg-white/[0.06]"
            >
              بستن
            </button>
            <button
              type="button"
              disabled={candidates.length === 0}
              onClick={handleConfirmImport}
              className="inline-flex items-center gap-1.5 rounded-lg bg-[#2997d5] px-4 py-2 text-[12.5px] font-medium text-white hover:bg-[#3aa8e4] disabled:opacity-40 transition-colors"
            >
              <Check className="h-4 w-4" />
              <span>افزودن به کتابخانه</span>
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
