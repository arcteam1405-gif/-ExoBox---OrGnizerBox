import { useEffect, useMemo, useRef, useState } from 'react';
import {
  Check,
  ChevronDown,
  ChevronUp,
  Code2,
  Crosshair,
  FileCode2,
  FolderInput,
  Keyboard,
  KeyRound,
  Maximize2,
  Minimize2,
  PanelLeftClose,
  PanelLeftOpen,
  PanelRightClose,
  PanelRightOpen,
  Plus,
  Power,
  RotateCcw,
  Settings,
  Trash2,
  UploadCloud,
  X,
} from 'lucide-react';
import {
  DEFAULT_TYPE_KEYWORDS,
  EMPTY_SELECTORS,
  type SiteProfile,
  type TrainableFieldKey,
} from '../types/siteProfile';
import { collectFilesFromDataTransfer, fileToDataUrl } from '../utils/htmlParser';
import { extractFieldsUsingSiteProfile } from '../utils/htmlParser';
import {
  buildSanitizedPreviewHtml,
  detectSiteSignatureFromDoc,
  generateSmartCssSelector,
} from '../utils/siteProfiles';
import { getTmdbStatus, saveTmdbApiKey } from '../lib/desktop/api';
import {
  getAutostartEnabled,
  isBackgroundModeSupported,
  setAutostartEnabled,
} from '../lib/desktop/system';

interface SettingsModalProps {
  isOpen: boolean;
  profiles: SiteProfile[];
  onSaveProfiles: (profiles: SiteProfile[]) => void;
  tmdbConfigured?: boolean | null;
  onTmdbStatusChange?: (configured: boolean) => void;
  onClose: () => void;
}

const TRAINABLE_FIELDS: Array<{
  key: TrainableFieldKey;
  label: string;
  hint: string;
}> = [
  { key: 'title', label: 'اسم فیلم / سریال', hint: 'روی تیتر اصلی صفحه کلیک کنید' },
  { key: 'originalTitle', label: 'نام انگلیسی', hint: 'روی نام لاتین اثر کلیک کنید' },
  {
    key: 'mediaType',
    label: 'نوع (سینمایی / سریال / انیمیشن)',
    hint: 'روی بخش نوع اثر یا دسته‌بندی کلیک کنید',
  },
  {
    key: 'posterSelector',
    label: 'پوستر / بنر',
    hint: 'روی تصویر پوستر یا بنر فیلم کلیک کنید',
  },
  { key: 'cast', label: 'بازیگران', hint: 'روی یکی از بازیگران یا لیست بازیگران کلیک کنید' },
  { key: 'director', label: 'کارگردان', hint: 'روی نام کارگردان کلیک کنید' },
  { key: 'genres', label: 'ژانرها', hint: 'روی یکی از ژانرها کلیک کنید' },
  {
    key: 'countries',
    label: 'کشور (ها)',
    hint: 'روی نام کشور یا بخش محصول کشور کلیک کنید',
  },
  { key: 'year', label: 'سال ساخت', hint: 'روی سال انتشار کلیک کنید' },
  { key: 'rating', label: 'امتیاز', hint: 'روی عدد امتیاز (IMDb یا سایت) کلیک کنید' },
  { key: 'overview', label: 'خلاصه داستان', hint: 'روی متن خلاصه داستان کلیک کنید' },
  { key: 'trailerSelector', label: 'تریلر', hint: 'روی ویدیو یا دکمه/لینک تریلر کلیک کنید' },
];

function createEmptyProfile(): SiteProfile {
  return {
    id: `site-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
    name: 'سایت جدید',
    urlSignature: '',
    selectors: { ...EMPTY_SELECTORS },
    posterFilePattern: 'poster, cover, banner',
    typeKeywords: { ...DEFAULT_TYPE_KEYWORDS },
    updatedAt: Date.now(),
  };
}

export function SettingsModal({
  isOpen,
  profiles,
  onSaveProfiles,
  tmdbConfigured = null,
  onTmdbStatusChange,
  onClose,
}: SettingsModalProps) {
  const [selectedProfileId, setSelectedProfileId] = useState<string | null>(
    () => profiles[0]?.id ?? null
  );
  const [draftProfile, setDraftProfile] = useState<SiteProfile>(() =>
    profiles[0] ? { ...profiles[0] } : createEmptyProfile()
  );
  const [activeField, setActiveField] = useState<TrainableFieldKey>('title');
  const [showAdvancedSelectors, setShowAdvancedSelectors] = useState(false);
  const [savedNotice, setSavedNotice] = useState<string | null>(null);

  // کلید TMDB فقط در Rust/دیسک ذخیره می‌شود؛ مقدار کلید هرگز برنمی‌گردد.
  const [tmdbKeyInput, setTmdbKeyInput] = useState('');
  const [tmdbHasKey, setTmdbHasKey] = useState(Boolean(tmdbConfigured));
  const [tmdbSaving, setTmdbSaving] = useState(false);
  const [tmdbNotice, setTmdbNotice] = useState<string | null>(null);

  // اجرای پس‌زمینه/استارت‌آپ: وضعیت واقعی از Registry ویندوز خوانده می‌شود.
  const [autostartOn, setAutostartOn] = useState(false);
  const [autostartBusy, setAutostartBusy] = useState(false);
  const [autostartNotice, setAutostartNotice] = useState<string | null>(null);
  const [autostartError, setAutostartError] = useState<string | null>(null);

  // Sample HTML Trainer state
  const [sampleHtmlText, setSampleHtmlText] = useState<string>('');
  const [sampleHtmlName, setSampleHtmlName] = useState<string>('');
  const [sampleImageNames, setSampleImageNames] = useState<string[]>([]);
  const [sanitizedSrcDoc, setSanitizedSrcDoc] = useState<string>('');
  const [isDraggingSample, setIsDraggingSample] = useState(false);

  // Spacious preview & collapsible panels state
  const [profilesSidebarCollapsed, setProfilesSidebarCollapsed] = useState(false);
  const [siteInfoCollapsed, setSiteInfoCollapsed] = useState(false);
  const [outputPanelCollapsed, setOutputPanelCollapsed] = useState(false);
  const [previewExpanded, setPreviewExpanded] = useState(false);

  const iframeRef = useRef<HTMLIFrameElement>(null);
  const sampleFolderRef = useRef<HTMLInputElement>(null);
  const sampleFileRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!isOpen) return;
    setTmdbKeyInput('');
    setTmdbNotice(null);
    setTmdbHasKey(Boolean(tmdbConfigured));
    void getTmdbStatus()
      .then((status) => {
        setTmdbHasKey(Boolean(status.configured));
      })
      .catch(() => undefined);
    setAutostartNotice(null);
    setAutostartError(null);
    setAutostartBusy(false);
    if (isBackgroundModeSupported()) {
      void getAutostartEnabled()
        .then((enabled) => setAutostartOn(enabled))
        .catch((error: unknown) =>
          setAutostartError(error instanceof Error ? error.message : String(error))
        );
    } else {
      setAutostartOn(false);
    }
    if (profiles.length > 0) {
      const found = profiles.find((p) => p.id === selectedProfileId) || profiles[0];
      setSelectedProfileId(found.id);
      setDraftProfile({
        ...found,
        selectors: { ...found.selectors },
        typeKeywords: { ...found.typeKeywords },
      });
    } else {
      const fresh = createEmptyProfile();
      setSelectedProfileId(fresh.id);
      setDraftProfile(fresh);
    }
    setSavedNotice(null);
  }, [isOpen]);

  const handleSaveTmdbKey = async () => {
    setTmdbSaving(true);
    setTmdbNotice(null);
    try {
      const configured = await saveTmdbApiKey(tmdbKeyInput.trim());
      setTmdbHasKey(configured);
      onTmdbStatusChange?.(configured);
      setTmdbKeyInput('');
      setTmdbNotice(
        configured
          ? 'کلید TMDB به‌صورت محلی ذخیره شد و از این پس برای جستجو و تکمیل خودکار استفاده می‌شود.'
          : 'کلید TMDB از تنظیمات محلی حذف شد.'
      );
    } catch (error) {
      setTmdbNotice(
        error instanceof Error ? error.message : 'ذخیره کلید TMDB ناموفق بود.'
      );
    } finally {
      setTmdbSaving(false);
    }
  };

  const handleToggleAutostart = async () => {
    if (!isBackgroundModeSupported() || autostartBusy) return;
    setAutostartBusy(true);
    setAutostartNotice(null);
    setAutostartError(null);
    try {
      const enabled = await setAutostartEnabled(!autostartOn);
      setAutostartOn(enabled);
      setAutostartNotice(
        enabled
          ? 'برنامه در استارت‌آپ ویندوز ثبت شد و دفعه بعد مخفی در سینی بالا می‌آید.'
          : 'اجرای خودکار با ویندوز غیرفعال شد.'
      );
    } catch (error) {
      setAutostartError(error instanceof Error ? error.message : String(error));
    } finally {
      setAutostartBusy(false);
    }
  };

  const parsedSampleDoc = useMemo(() => {
    if (!sampleHtmlText) return null;
    return new DOMParser().parseFromString(sampleHtmlText, 'text/html');
  }, [sampleHtmlText]);

  const liveExtractedPreview = useMemo(() => {
    if (!parsedSampleDoc) return null;
    return extractFieldsUsingSiteProfile(parsedSampleDoc, draftProfile);
  }, [parsedSampleDoc, draftProfile]);

  const handleLoadSampleFiles = async (files: File[]) => {
    if (files.length === 0) return;
    const htmlFiles = files.filter((f) => /\.html?$/i.test(f.name));
    if (htmlFiles.length === 0) return;

    const primaryHtml =
      htmlFiles.find(
        (f) =>
          !(
            (f as File & { relativeFolderPath?: string }).relativeFolderPath ||
            f.webkitRelativePath ||
            ''
          ).includes('_files/')
      ) || htmlFiles[0];

    const text = await primaryHtml.text();
    const doc = new DOMParser().parseFromString(text, 'text/html');

    // Auto-detect site name & signature if currently blank or default
    const detected = detectSiteSignatureFromDoc(doc, text);
    setDraftProfile((prev) => ({
      ...prev,
      name:
        prev.name === 'سایت جدید' && detected.name ? detected.name : prev.name,
      urlSignature:
        !prev.urlSignature.trim() && detected.signature
          ? detected.signature
          : prev.urlSignature,
    }));

    const imageFiles = files.filter((f) => /\.(jpe?g|png|webp|avif)$/i.test(f.name));
    const imageMap = new Map<string, string>();
    const imgNames: string[] = [];

    for (const imgFile of imageFiles.slice(0, 35)) {
      imgNames.push(imgFile.name);
      try {
        const dataUrl = await fileToDataUrl(imgFile);
        imageMap.set(imgFile.name.toLowerCase(), dataUrl);
      } catch {
        // Ignore single image read error
      }
    }

    setSampleImageNames(imgNames);
    setSampleHtmlName(primaryHtml.name);
    setSampleHtmlText(text);
    setSanitizedSrcDoc(buildSanitizedPreviewHtml(text, imageMap));
    setSiteInfoCollapsed(true);
  };

  // Wire Point-and-Click inside the sandboxed preview iframe
  const attachIframeListeners = () => {
    const iframe = iframeRef.current;
    const doc = iframe?.contentDocument;
    if (!doc) return;

    let lastHovered: Element | null = null;

    const handleMouseOver = (e: MouseEvent) => {
      const target = e.target as Element | null;
      if (!target || target === doc.body || target === doc.documentElement) return;
      if (lastHovered && lastHovered !== target) {
        lastHovered.classList.remove('__trainer-hover');
      }
      target.classList.add('__trainer-hover');
      lastHovered = target;
    };

    const handleMouseOut = (e: MouseEvent) => {
      const target = e.target as Element | null;
      target?.classList.remove('__trainer-hover');
    };

    const handleClick = (e: MouseEvent) => {
      e.preventDefault();
      e.stopPropagation();
      const target = e.target as Element | null;
      if (!target || target === doc.body || target === doc.documentElement) return;

      doc
        .querySelectorAll('.__trainer-selected, .__trainer-hover')
        .forEach((n) => n.classList.remove('__trainer-selected', '__trainer-hover'));

      const selector = generateSmartCssSelector(target, activeField);
      target.classList.add('__trainer-selected');

      // If poster clicked, also capture its filename so user sees/learns the poster filename pattern!
      let posterFilePatternUpdate: string | null = null;
      if (activeField === 'posterSelector') {
        const imgEl =
          target.tagName.toLowerCase() === 'img'
            ? target
            : target.querySelector('img');
        const altOrName = imgEl?.getAttribute('alt') || '';
        const src =
          imgEl?.getAttribute('data-src') ||
          imgEl?.getAttribute('src') ||
          '';
        if (src && !src.startsWith('data:')) {
          const fname = src.split('/').pop()?.split('?')[0]?.split('.')[0] || '';
          if (fname && fname.length >= 3 && !/^\d+$/.test(fname)) {
            posterFilePatternUpdate = fname;
          }
        } else if (altOrName && sampleImageNames.length > 0) {
          // Keep existing pattern if image was inlined
          posterFilePatternUpdate = null;
        }
      }

      setDraftProfile((prev) => ({
        ...prev,
        selectors: {
          ...prev.selectors,
          [activeField]: selector,
        },
        posterFilePattern:
          posterFilePatternUpdate && !prev.posterFilePattern.includes(posterFilePatternUpdate)
            ? prev.posterFilePattern
              ? `${prev.posterFilePattern}, ${posterFilePatternUpdate}`
              : posterFilePatternUpdate
            : prev.posterFilePattern,
      }));

      // Automatically advance to the next untaught field for smooth rapid training!
      const currentIdx = TRAINABLE_FIELDS.findIndex((f) => f.key === activeField);
      if (currentIdx !== -1 && currentIdx < TRAINABLE_FIELDS.length - 1) {
        setActiveField(TRAINABLE_FIELDS[currentIdx + 1].key);
      }
    };

    doc.addEventListener('mouseover', handleMouseOver);
    doc.addEventListener('mouseout', handleMouseOut);
    doc.addEventListener('click', handleClick, true);
  };

  useEffect(() => {
    if (sanitizedSrcDoc) {
      const timer = setTimeout(attachIframeListeners, 100);
      return () => clearTimeout(timer);
    }
  }, [sanitizedSrcDoc, activeField]);

  if (!isOpen) return null;

  const handleSelectProfile = (p: SiteProfile) => {
    setSelectedProfileId(p.id);
    setDraftProfile({
      ...p,
      selectors: { ...p.selectors },
      typeKeywords: { ...p.typeKeywords },
    });
    setSavedNotice(null);
  };

  const handleAddNewProfile = () => {
    const fresh = createEmptyProfile();
    setSelectedProfileId(fresh.id);
    setDraftProfile(fresh);
    setSampleHtmlText('');
    setSanitizedSrcDoc('');
    setSampleImageNames([]);
    setSavedNotice(null);
  };

  const handleSaveCurrentProfile = () => {
    const toSave: SiteProfile = {
      ...draftProfile,
      name: draftProfile.name.trim() || 'وب‌سایت بدون نام',
      urlSignature: draftProfile.urlSignature.trim(),
      updatedAt: Date.now(),
    };
    const exists = profiles.some((p) => p.id === toSave.id);
    const next = exists
      ? profiles.map((p) => (p.id === toSave.id ? toSave : p))
      : [toSave, ...profiles];
    onSaveProfiles(next);
    setSelectedProfileId(toSave.id);
    setSavedNotice('الگوی این وب‌سایت در حافظه ذخیره شد و برای پوشه‌های بعدی خودکار اعمال می‌شود.');
    setTimeout(() => setSavedNotice(null), 3500);
  };

  const handleDeleteProfile = (id: string) => {
    const next = profiles.filter((p) => p.id !== id);
    onSaveProfiles(next);
    if (next.length > 0) {
      handleSelectProfile(next[0]);
    } else {
      handleAddNewProfile();
    }
  };

  const taughtCount = Object.values(draftProfile.selectors).filter((v) => v.trim()).length;

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/80 backdrop-blur-md p-2 sm:p-3"
      onClick={onClose}
    >
      <div
        className="flex h-[95vh] w-[96vw] max-w-[1600px] flex-col overflow-hidden rounded-2xl border border-white/[0.12] bg-[#12141a] shadow-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Top Modal Header */}
        <div className="flex items-center justify-between border-b border-white/[0.08] px-5 py-3 bg-[#151820]">
          <div className="flex items-center gap-3 min-w-0">
            {profilesSidebarCollapsed && !previewExpanded ? (
              <button
                type="button"
                onClick={() => setProfilesSidebarCollapsed(false)}
                title="نمایش لیست سایت‌های ذخیره‌شده"
                className="hidden md:inline-flex rounded-lg border border-white/[0.09] bg-white/[0.05] p-1.5 text-white/65 hover:bg-white/[0.1] hover:text-white"
              >
                <PanelRightOpen className="h-4 w-4" />
              </button>
            ) : null}
            <div className="flex h-8 w-8 shrink-0 items-center justify-center rounded-xl bg-[#2997d5]/18 text-[#2997d5]">
              <Settings className="h-4 w-4" />
            </div>
            <div className="min-w-0">
              <h2 className="text-[15px] font-semibold text-white truncate">
                تنظیمات و آموزش ساختار وب‌سایت‌ها
              </h2>
              <p className="text-[11.5px] text-white/45 truncate">
                یکبار جای نام فیلم، نوع (سینمایی/سریال/انیمیشن)، پوستر و بازیگران را روی صفحه سایت یاد بدهید تا برای همیشه در حافظه بماند
              </p>
            </div>
          </div>

          <button
            type="button"
            onClick={onClose}
            className="rounded-lg p-1.5 text-white/55 hover:bg-white/[0.08] hover:text-white shrink-0"
            aria-label="بستن"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        {/* Main Split: Left Profile List (Right in RTL) + Trainer Area */}
        <div className="flex flex-1 min-h-0 flex-col md:flex-row">
          {/* Saved Website Profiles Sidebar (Hidden when previewExpanded or collapsed) */}
          {!previewExpanded && !profilesSidebarCollapsed ? (
            <aside className="w-full md:w-56 shrink-0 border-b md:border-b-0 md:border-l border-white/[0.08] bg-[#101217] p-3 flex flex-col gap-3">
              <div className="flex items-center justify-between gap-1 px-1">
                <span className="text-[12px] font-medium text-white/50 truncate">
                  سایت‌ها ({profiles.length})
                </span>
                <div className="flex items-center gap-1 shrink-0">
                  <button
                    type="button"
                    onClick={handleAddNewProfile}
                    className="inline-flex items-center gap-1 rounded-lg bg-[#2997d5]/20 px-2 py-1 text-[11px] font-medium text-[#60b0ff] hover:bg-[#2997d5] hover:text-white transition-colors"
                  >
                    <Plus className="h-3 w-3" />
                    <span>جدید</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => setProfilesSidebarCollapsed(true)}
                    title="جمع کردن لیست سایت‌ها"
                    className="hidden md:inline-flex rounded-lg p-1 text-white/40 hover:bg-white/[0.08] hover:text-white"
                  >
                    <PanelRightClose className="h-3.5 w-3.5" />
                  </button>
                </div>
              </div>

            <div className="flex-1 overflow-y-auto space-y-1 max-h-40 md:max-h-none">
              {profiles.length === 0 ? (
                <p className="px-2 py-4 text-[12px] text-white/35 leading-relaxed">
                  هنوز الگوی وب‌سایتی ذخیره نشده است. سایت اول را در سمت چپ بسازید و ذخیره کنید.
                </p>
              ) : (
                profiles.map((p) => {
                  const isActive = draftProfile.id === p.id;
                  const count = Object.values(p.selectors).filter((v) => v.trim()).length;
                  return (
                    <div
                      key={p.id}
                      onClick={() => handleSelectProfile(p)}
                      role="button"
                      tabIndex={0}
                      onKeyDown={(e) => {
                        if (e.key === 'Enter') handleSelectProfile(p);
                      }}
                      className={`group flex items-center justify-between rounded-xl px-3 py-2.5 cursor-pointer transition-colors border ${
                        isActive
                          ? 'border-[#2997d5]/50 bg-[#2997d5]/15 text-white'
                          : 'border-transparent hover:bg-white/[0.04] text-white/75'
                      }`}
                    >
                      <div className="min-w-0">
                        <p className="truncate text-[13px] font-medium">{p.name}</p>
                        <p className="font-latin truncate text-[11px] text-white/40" dir="ltr">
                          {p.urlSignature || `${count} فیلد آموزش‌دیده`}
                        </p>
                      </div>
                      <button
                        type="button"
                        onClick={(e) => {
                          e.stopPropagation();
                          handleDeleteProfile(p.id);
                        }}
                        title="حذف الگو"
                        className="opacity-0 group-hover:opacity-100 p-1 text-white/40 hover:text-rose-400 transition-opacity"
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  );
                })
              )}
            </div>
          </aside>
          ) : null}

          {/* Main Trainer Content */}
          <div className="flex-1 flex flex-col min-h-0 overflow-y-auto p-3.5 sm:p-4 gap-3.5">
            {/* TMDb API Key */}
            <div className="rounded-xl border border-white/[0.08] bg-[#151820] p-4 shrink-0">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <span className="flex h-7 w-7 items-center justify-center rounded-lg bg-[#2997d5]/18 text-[#2997d5]">
                    <KeyRound className="h-3.5 w-3.5" />
                  </span>
                  <div>
                    <h3 className="text-[12.5px] font-semibold text-white">کلید TMDB API</h3>
                    <p className="text-[11px] text-white/45">
                      برای جستجوی خودکار عنوان، پوستر و تریلر؛ فقط در فایل تنظیمات محلی نگهداری می‌شود.
                    </p>
                  </div>
                </div>
                <span
                  className={`inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[10.5px] ${
                    tmdbHasKey
                      ? 'bg-emerald-500/12 text-emerald-300'
                      : 'bg-amber-500/12 text-amber-300'
                  }`}
                >
                  <span
                    className={`h-1.5 w-1.5 rounded-full ${
                      tmdbHasKey ? 'bg-emerald-400' : 'bg-amber-400'
                    }`}
                  />
                  {tmdbHasKey ? 'کلید ذخیره شده است' : 'کلید تنظیم نشده'}
                </span>
              </div>

              <div className="mt-3 flex flex-wrap items-center gap-2">
                <input
                  type="password"
                  dir="ltr"
                  autoComplete="off"
                  value={tmdbKeyInput}
                  onChange={(e) => setTmdbKeyInput(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter') {
                      e.preventDefault();
                      void handleSaveTmdbKey();
                    }
                  }}
                  placeholder={tmdbHasKey ? 'کلید جدید را وارد کنید...' : 'TMDB API Key (v3)'}
                  className="font-latin min-w-[220px] flex-1 rounded-lg border border-white/[0.1] bg-[#101217] px-3 py-1.5 text-[12.5px] text-white placeholder:text-white/30 focus:border-[#2997d5] focus:outline-none"
                />
                <button
                  type="button"
                  disabled={tmdbSaving || !tmdbKeyInput.trim()}
                  onClick={() => void handleSaveTmdbKey()}
                  className="inline-flex items-center gap-1.5 rounded-lg bg-[#2997d5] px-3 py-1.5 text-[12px] font-medium text-white hover:bg-[#3aa8e4] disabled:opacity-40"
                >
                  {tmdbSaving ? 'در حال ذخیره...' : 'ذخیره کلید'}
                </button>
                {tmdbHasKey ? (
                  <button
                    type="button"
                    disabled={tmdbSaving}
                    onClick={() => {
                      setTmdbKeyInput('');
                      void handleSaveTmdbKey();
                    }}
                    className="rounded-lg border border-white/[0.1] bg-white/[0.04] px-3 py-1.5 text-[12px] text-white/70 hover:bg-white/[0.1] hover:text-white disabled:opacity-40"
                  >
                    حذف کلید
                  </button>
                ) : null}
              </div>

              {tmdbNotice ? (
                <p className="mt-2 text-[11.5px] text-[#60b0ff]">{tmdbNotice}</p>
              ) : null}
            </div>

            {/* Background / System Tray + Windows startup */}
            <div className="rounded-xl border border-white/[0.08] bg-[#151820] p-4 shrink-0">
              <div className="flex items-center gap-2">
                <span className="flex h-7 w-7 items-center justify-center rounded-lg bg-emerald-500/15 text-emerald-300">
                  <Power className="h-3.5 w-3.5" />
                </span>
                <div>
                  <h3 className="text-[12.5px] font-semibold text-white">
                    اجرای پس‌زمینه و استارت‌آپ
                  </h3>
                  <p className="text-[11px] text-white/45">
                    برنامه در سینی سیستم زنده می‌ماند؛ بستن پنجره سرویس را متوقف نمی‌کند.
                  </p>
                </div>
              </div>

              <div className="mt-3 flex flex-wrap items-center justify-between gap-3 rounded-lg border border-white/[0.07] bg-[#101217] px-3 py-2.5">
                <div className="min-w-0">
                  <p className="text-[12px] text-white/85">
                    اجرای خودکار هنگام روشن شدن ویندوز
                  </p>
                  <p className="mt-0.5 text-[11px] text-white/40">
                    {isBackgroundModeSupported()
                      ? 'در استارت‌آپ ویندوز ثبت می‌شود و مخفی در سینی بالا می‌آید.'
                      : 'این گزینه فقط در نسخه دسکتاپ در دسترس است.'}
                  </p>
                </div>
                <button
                  type="button"
                  role="switch"
                  aria-checked={autostartOn}
                  aria-label="اجرای خودکار با ویندوز"
                  disabled={!isBackgroundModeSupported() || autostartBusy}
                  onClick={() => void handleToggleAutostart()}
                  className={`relative h-5 w-9 shrink-0 rounded-full transition-colors disabled:opacity-40 ${
                    autostartOn ? 'bg-[#2997d5]' : 'bg-white/15'
                  }`}
                >
                  <span
                    className={`absolute top-0.5 h-4 w-4 rounded-full bg-white shadow transition-all ${
                      autostartOn ? 'left-0.5' : 'right-0.5'
                    }`}
                  />
                </button>
              </div>

              <div className="mt-2 flex flex-wrap items-center justify-between gap-2 rounded-lg border border-white/[0.07] bg-[#101217] px-3 py-2.5">
                <div className="flex min-w-0 items-center gap-2">
                  <Keyboard className="h-3.5 w-3.5 text-white/40" />
                  <span className="text-[12px] text-white/75">
                    میانبر سراسری نمایش/مخفی کردن پنجره
                  </span>
                </div>
                <kbd
                  dir="ltr"
                  className="font-latin rounded-md border border-white/[0.12] bg-[#181b22] px-2 py-0.5 text-[11px] text-white/70"
                >
                  Ctrl + `
                </kbd>
              </div>

              <p className="mt-2 text-[11px] leading-relaxed text-white/35">
                برای بستن کامل برنامه از منوی آیکن سینی «خروج کامل» را انتخاب کنید.
              </p>

              {autostartNotice ? (
                <p className="mt-2 text-[11.5px] text-emerald-300/90">{autostartNotice}</p>
              ) : null}
              {autostartError ? (
                <p className="mt-2 text-[11.5px] text-rose-300/90">{autostartError}</p>
              ) : null}
            </div>

            {/* Site Identity + Poster File Pattern (Collapsible when HTML loaded) */}
            {!previewExpanded ? (
              <div className="rounded-xl border border-white/[0.08] bg-[#151820] shrink-0">
                <button
                  type="button"
                  onClick={() => setSiteInfoCollapsed((c) => !c)}
                  className="flex w-full items-center justify-between px-4 py-2.5 text-[12px] text-white/80 hover:bg-white/[0.02]"
                >
                  <div className="flex flex-wrap items-center gap-2 min-w-0">
                    <span className="font-semibold text-white">
                      {draftProfile.name || 'سایت جدید'}
                    </span>
                    {draftProfile.urlSignature ? (
                      <span className="font-latin text-[11px] text-white/45" dir="ltr">
                        · {draftProfile.urlSignature}
                      </span>
                    ) : null}
                    {draftProfile.posterFilePattern ? (
                      <span className="font-latin text-[11px] text-white/40 hidden sm:inline" dir="ltr">
                        · پوستر: {draftProfile.posterFilePattern}
                      </span>
                    ) : null}
                  </div>
                  <span className="inline-flex items-center gap-1 text-[11px] text-[#2997d5] shrink-0">
                    <span>{siteInfoCollapsed ? 'ویرایش مشخصات سایت' : 'جمع کردن'}</span>
                    {siteInfoCollapsed ? (
                      <ChevronDown className="h-3.5 w-3.5" />
                    ) : (
                      <ChevronUp className="h-3.5 w-3.5" />
                    )}
                  </span>
                </button>

                {!siteInfoCollapsed ? (
                  <div className="grid grid-cols-1 sm:grid-cols-3 gap-3 border-t border-white/[0.06] p-3.5">
                    <div>
                      <label className="block text-[11.5px] text-white/50 mb-1">نام وب‌سایت</label>
                      <input
                        type="text"
                        value={draftProfile.name}
                        onChange={(e) =>
                          setDraftProfile({ ...draftProfile, name: e.target.value })
                        }
                        placeholder="مثلاً: ZarFilm یا Film2Movie"
                        className="w-full rounded-lg border border-white/[0.1] bg-[#101217] px-3 py-1.5 text-[13px] text-white focus:border-[#2997d5] focus:outline-none"
                      />
                    </div>

                    <div>
                      <label className="block text-[11.5px] text-white/50 mb-1">
                        امضا / دامنه برای تشخیص خودکار
                      </label>
                      <input
                        type="text"
                        dir="ltr"
                        value={draftProfile.urlSignature}
                        onChange={(e) =>
                          setDraftProfile({ ...draftProfile, urlSignature: e.target.value })
                        }
                        placeholder="zarfilm.com, zarfilm"
                        className="font-latin w-full rounded-lg border border-white/[0.1] bg-[#101217] px-3 py-1.5 text-[12.5px] text-white focus:border-[#2997d5] focus:outline-none"
                      />
                    </div>

                    <div>
                      <label className="block text-[11.5px] text-white/50 mb-1">
                        اسم/الگوی فایل پوستر یا بنر در پوشه
                      </label>
                      <input
                        type="text"
                        dir="ltr"
                        value={draftProfile.posterFilePattern}
                        onChange={(e) =>
                          setDraftProfile({
                            ...draftProfile,
                            posterFilePattern: e.target.value,
                          })
                        }
                        placeholder="poster, cover, banner"
                        className="font-latin w-full rounded-lg border border-white/[0.1] bg-[#101217] px-3 py-1.5 text-[12.5px] text-white focus:border-[#2997d5] focus:outline-none"
                      />
                    </div>
                  </div>
                ) : null}
              </div>
            ) : null}

            {/* Visual Trainer Section */}
            {!sanitizedSrcDoc ? (
              <div
                onDragOver={(e) => {
                  e.preventDefault();
                  setIsDraggingSample(true);
                }}
                onDragLeave={() => setIsDraggingSample(false)}
                onDrop={async (e) => {
                  e.preventDefault();
                  setIsDraggingSample(false);
                  const files = await collectFilesFromDataTransfer(e.dataTransfer);
                  await handleLoadSampleFiles(files);
                }}
                className={`flex flex-col items-center justify-center rounded-2xl border border-dashed px-6 py-10 text-center transition-colors ${
                  isDraggingSample
                    ? 'border-[#2997d5] bg-[#2997d5]/10'
                    : 'border-white/[0.15] bg-[#151820]'
                }`}
              >
                <UploadCloud className="h-9 w-9 text-[#2997d5]" />
                <h3 className="mt-3 text-[14px] font-semibold text-white">
                  یک پوشه یا فایل HTML نمونه از این سایت را اینجا رها کنید
                </h3>
                <p className="mt-1 max-w-lg text-[12.5px] text-white/50 leading-relaxed">
                  صفحه ذخیره شده به صورت بصری باز می‌شود تا فقط با کلیک روی نام فیلم، نوع (سینمایی/سریال/انیمیشن)، پوستر و بازیگران، ساختار این سایت را به نرم‌افزار یاد بدهید.
                </p>

                <div className="mt-4 flex flex-wrap justify-center gap-2.5">
                  <button
                    type="button"
                    onClick={() => sampleFolderRef.current?.click()}
                    className="inline-flex items-center gap-2 rounded-lg bg-[#2997d5] px-4 py-2 text-[12.5px] font-medium text-white hover:bg-[#3aa8e4]"
                  >
                    <FolderInput className="h-4 w-4" />
                    <span>انتخاب پوشه نمونه سایت</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => sampleFileRef.current?.click()}
                    className="inline-flex items-center gap-2 rounded-lg border border-white/[0.1] bg-white/[0.05] px-4 py-2 text-[12.5px] text-white/85 hover:bg-white/[0.1]"
                  >
                    <FileCode2 className="h-4 w-4" />
                    <span>انتخاب فایل HTML</span>
                  </button>
                </div>
              </div>
            ) : (
              <div className="flex flex-1 min-h-0 flex-col gap-3">
                {/* Teaching Field Selector Bar */}
                <div className="rounded-xl border border-white/[0.08] bg-[#151820] px-3.5 py-2.5 space-y-2 shrink-0">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="flex items-center gap-2 text-[12px] text-white">
                      <Crosshair className="h-3.5 w-3.5 text-[#2997d5]" />
                      <span>
                        فیلد فعال:{' '}
                        <strong className="text-[#60b0ff]">
                          {TRAINABLE_FIELDS.find((f) => f.key === activeField)?.label}
                        </strong>
                      </span>
                      <span className="hidden sm:inline text-[11px] text-white/45">
                        ({TRAINABLE_FIELDS.find((f) => f.key === activeField)?.hint})
                      </span>
                    </div>

                    <button
                      type="button"
                      onClick={() => {
                        setSampleHtmlText('');
                        setSanitizedSrcDoc('');
                        setPreviewExpanded(false);
                        setSiteInfoCollapsed(false);
                      }}
                      className="inline-flex items-center gap-1 text-[11px] text-white/55 hover:text-white"
                    >
                      <RotateCcw className="h-3 w-3" />
                      <span>تغییر فایل نمونه ({sampleHtmlName})</span>
                    </button>
                  </div>

                  <div className="flex flex-wrap gap-1.5">
                    {TRAINABLE_FIELDS.map((f) => {
                      const isCurr = activeField === f.key;
                      const hasVal = Boolean(draftProfile.selectors[f.key]?.trim());
                      return (
                        <button
                          key={f.key}
                          type="button"
                          onClick={() => setActiveField(f.key)}
                          className={`inline-flex items-center gap-1 rounded-lg px-2.5 py-1 text-[11px] font-medium transition-colors border ${
                            isCurr
                              ? 'border-[#2997d5] bg-[#2997d5] text-white'
                              : hasVal
                              ? 'border-emerald-500/40 bg-emerald-500/12 text-emerald-200 hover:bg-emerald-500/20'
                              : 'border-white/[0.09] bg-[#101217] text-white/70 hover:text-white'
                          }`}
                        >
                          {hasVal && !isCurr ? <Check className="h-3 w-3" /> : null}
                          <span>{f.label}</span>
                        </button>
                      );
                    })}
                  </div>
                </div>

                {/* Split: Interactive Page Frame (Spacious!) + Collapsible Live Extraction Test Result */}
                <div className="grid flex-1 min-h-[480px] grid-cols-1 lg:grid-cols-12 gap-3.5">
                  <div
                    className={`${
                      outputPanelCollapsed ? 'lg:col-span-12' : 'lg:col-span-9'
                    } flex flex-col min-h-[480px] overflow-hidden rounded-xl border border-white/[0.1] bg-white`}
                  >
                    <div className="flex items-center justify-between gap-2 border-b border-black/10 bg-[#161922] px-3.5 py-2 text-[11.5px] text-white/75 shrink-0">
                      <span className="truncate">
                        روی بخش مورد نظر در صفحه کلیک کنید تا انتخاب شود
                      </span>
                      <div className="flex items-center gap-2 shrink-0">
                        {sampleImageNames.length > 0 ? (
                          <span className="font-mono-num text-white/45 hidden sm:inline">
                            {sampleImageNames.length} تصویر در پوشه
                          </span>
                        ) : null}

                        <button
                          type="button"
                          onClick={() => setOutputPanelCollapsed((c) => !c)}
                          title={
                            outputPanelCollapsed
                              ? 'نمایش پنل خروجی استخراج'
                              : 'بستن پنل خروجی برای عرض بیشتر'
                          }
                          className="inline-flex items-center gap-1 rounded-md border border-white/[0.1] bg-white/[0.05] px-2 py-1 text-[11px] text-white/80 hover:bg-white/[0.12] whitespace-nowrap"
                        >
                          {outputPanelCollapsed ? (
                            <>
                              <PanelLeftOpen className="h-3.5 w-3.5 text-[#2997d5]" />
                              <span>خروجی الگو</span>
                            </>
                          ) : (
                            <>
                              <PanelLeftClose className="h-3.5 w-3.5" />
                              <span>عرض بیشتر</span>
                            </>
                          )}
                        </button>

                        <button
                          type="button"
                          onClick={() => setPreviewExpanded((e) => !e)}
                          title={previewExpanded ? 'بازگشت به نمای عادی' : 'بزرگ‌نمایی حداکثری پیش‌نمایش'}
                          className={`inline-flex items-center gap-1 rounded-md px-2 py-1 text-[11px] font-medium transition-colors whitespace-nowrap ${
                            previewExpanded
                              ? 'bg-[#2997d5] text-white'
                              : 'border border-white/[0.1] bg-white/[0.05] text-white/85 hover:bg-white/[0.12]'
                          }`}
                        >
                          {previewExpanded ? (
                            <>
                              <Minimize2 className="h-3.5 w-3.5" />
                              <span>نمای عادی</span>
                            </>
                          ) : (
                            <>
                              <Maximize2 className="h-3.5 w-3.5 text-[#2997d5]" />
                              <span>نمای بزرگ</span>
                            </>
                          )}
                        </button>
                      </div>
                    </div>
                    <iframe
                      ref={iframeRef}
                      srcDoc={sanitizedSrcDoc}
                      sandbox="allow-same-origin"
                      title="پیش‌نمایش آموزشی صفحه سایت"
                      className="flex-1 min-h-[440px] h-full w-full border-0 bg-white"
                      onLoad={attachIframeListeners}
                    />
                  </div>

                  {/* Live Extraction Output */}
                  {!outputPanelCollapsed ? (
                    <div className="lg:col-span-3 flex flex-col min-h-[260px] overflow-hidden rounded-xl border border-white/[0.08] bg-[#151820]">
                      <div className="flex items-center justify-between border-b border-white/[0.07] px-3.5 py-2 text-[12px] font-semibold text-white shrink-0">
                        <span>خروجی استخراج‌شده</span>
                        <button
                          type="button"
                          onClick={() => setOutputPanelCollapsed(true)}
                          title="جمع کردن پنل خروجی"
                          className="rounded p-1 text-white/40 hover:bg-white/[0.08] hover:text-white"
                        >
                          <PanelLeftClose className="h-3.5 w-3.5" />
                        </button>
                      </div>
                      <div className="flex-1 overflow-y-auto p-3.5 space-y-2.5 text-[12px]">
                      {liveExtractedPreview ? (
                        <>
                          <div>
                            <span className="text-white/40">عنوان: </span>
                            <span className="text-white">
                              {liveExtractedPreview.title || '—'}
                            </span>
                          </div>
                          <div>
                            <span className="text-white/40">نام انگلیسی: </span>
                            <span className="font-latin text-white/85" dir="ltr">
                              {liveExtractedPreview.originalTitle || '—'}
                            </span>
                          </div>
                          <div>
                            <span className="text-white/40">نوع تشخیص‌داده‌شده: </span>
                            <span className="text-[#60b0ff]">
                              {liveExtractedPreview.mediaType === 'animation'
                                ? 'انیمیشن'
                                : liveExtractedPreview.mediaType === 'series'
                                ? 'سریال'
                                : liveExtractedPreview.mediaType === 'movie'
                                ? 'فیلم سینمایی'
                                : 'نامشخص'}
                            </span>
                          </div>
                          <div>
                            <span className="text-white/40">سال / امتیاز: </span>
                            <span className="font-mono-num text-white/85">
                              {liveExtractedPreview.year ?? '—'} ·{' '}
                              {liveExtractedPreview.rating > 0
                                ? liveExtractedPreview.rating
                                : '—'}
                            </span>
                          </div>
                          <div>
                            <span className="text-white/40">کارگردان: </span>
                            <span className="text-white/85">
                              {liveExtractedPreview.director || '—'}
                            </span>
                          </div>
                          <div>
                            <span className="text-white/40">ژانرها: </span>
                            <span className="text-white/85">
                              {liveExtractedPreview.genres.length > 0
                                ? liveExtractedPreview.genres.join(' · ')
                                : '—'}
                            </span>
                          </div>
                          <div>
                            <span className="text-white/40">کشور (ها): </span>
                            <span className="text-white/85">
                              {liveExtractedPreview.countries.length > 0
                                ? liveExtractedPreview.countries.join(' · ')
                                : '—'}
                            </span>
                          </div>
                          <div>
                            <span className="text-white/40">بازیگران: </span>
                            <span className="text-white/80">
                              {liveExtractedPreview.cast.length > 0
                                ? liveExtractedPreview.cast
                                    .slice(0, 5)
                                    .map((c) => c.name)
                                    .join('، ')
                                : '—'}
                            </span>
                          </div>
                          <div>
                            <span className="text-white/40">پوستر / بنر: </span>
                            <span className="font-latin text-[11px] text-white/60 break-all" dir="ltr">
                              {liveExtractedPreview.posterUrl ? 'شناسایی شد ✓' : '—'}
                            </span>
                          </div>
                          <div>
                            <span className="text-white/40">تریلر: </span>
                            <span className="font-latin text-[11px] text-white/60 break-all" dir="ltr">
                              {liveExtractedPreview.trailerUrl || '—'}
                            </span>
                          </div>
                        </>
                      ) : null}
                    </div>
                  </div>
                  ) : null}
                </div>
              </div>
            )}

            {/* Advanced Selector & Keyword Rules Toggle */}
            {!previewExpanded ? (
            <div className="rounded-xl border border-white/[0.08] bg-[#151820] shrink-0">
              <button
                type="button"
                onClick={() => setShowAdvancedSelectors((v) => !v)}
                className="flex w-full items-center justify-between px-4 py-3 text-[12.5px] font-medium text-white/85 hover:bg-white/[0.03]"
              >
                <span className="inline-flex items-center gap-2">
                  <Code2 className="h-4 w-4 text-[#2997d5]" />
                  <span>
                    مشاهده و ویرایش دستی سلکتورها و کلمات تشخیص نوع اثر ({taughtCount} فیلد تنظیم‌شده)
                  </span>
                </span>
                <span className="text-[11.5px] text-[#2997d5]">
                  {showAdvancedSelectors ? 'بستن' : 'نمایش'}
                </span>
              </button>

              {showAdvancedSelectors ? (
                <div className="border-t border-white/[0.07] p-4 space-y-4">
                  <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3">
                    {TRAINABLE_FIELDS.map((f) => (
                      <div key={f.key}>
                        <label className="block text-[11px] text-white/50 mb-1">
                          {f.label}
                        </label>
                        <input
                          type="text"
                          dir="ltr"
                          value={draftProfile.selectors[f.key]}
                          onChange={(e) =>
                            setDraftProfile({
                              ...draftProfile,
                              selectors: {
                                ...draftProfile.selectors,
                                [f.key]: e.target.value,
                              },
                            })
                          }
                          placeholder="CSS selector..."
                          className="font-latin w-full rounded-lg border border-white/[0.09] bg-[#101217] px-2.5 py-1.5 text-[11.5px] text-white focus:border-[#2997d5] focus:outline-none"
                        />
                      </div>
                    ))}
                  </div>

                  <div className="border-t border-white/[0.06] pt-3 grid grid-cols-1 sm:grid-cols-3 gap-3">
                    <div>
                      <label className="block text-[11px] text-white/50 mb-1">
                        کلمات کلیدی «فیلم سینمایی»
                      </label>
                      <input
                        type="text"
                        value={draftProfile.typeKeywords.movie}
                        onChange={(e) =>
                          setDraftProfile({
                            ...draftProfile,
                            typeKeywords: {
                              ...draftProfile.typeKeywords,
                              movie: e.target.value,
                            },
                          })
                        }
                        className="w-full rounded-lg border border-white/[0.09] bg-[#101217] px-2.5 py-1.5 text-[12px] text-white focus:border-[#2997d5] focus:outline-none"
                      />
                    </div>
                    <div>
                      <label className="block text-[11px] text-white/50 mb-1">
                        کلمات کلیدی «سریال»
                      </label>
                      <input
                        type="text"
                        value={draftProfile.typeKeywords.series}
                        onChange={(e) =>
                          setDraftProfile({
                            ...draftProfile,
                            typeKeywords: {
                              ...draftProfile.typeKeywords,
                              series: e.target.value,
                            },
                          })
                        }
                        className="w-full rounded-lg border border-white/[0.09] bg-[#101217] px-2.5 py-1.5 text-[12px] text-white focus:border-[#2997d5] focus:outline-none"
                      />
                    </div>
                    <div>
                      <label className="block text-[11px] text-white/50 mb-1">
                        کلمات کلیدی «انیمیشن»
                      </label>
                      <input
                        type="text"
                        value={draftProfile.typeKeywords.animation}
                        onChange={(e) =>
                          setDraftProfile({
                            ...draftProfile,
                            typeKeywords: {
                              ...draftProfile.typeKeywords,
                              animation: e.target.value,
                            },
                          })
                        }
                        className="w-full rounded-lg border border-white/[0.09] bg-[#101217] px-2.5 py-1.5 text-[12px] text-white focus:border-[#2997d5] focus:outline-none"
                      />
                    </div>
                  </div>
                </div>
              ) : null}
            </div>
            ) : null}
          </div>
        </div>

        {/* Footer */}
        <div className="flex flex-wrap items-center justify-between gap-3 border-t border-white/[0.08] px-6 py-3.5 bg-[#101217]">
          <div className="text-[12px]">
            {savedNotice ? (
              <span className="text-emerald-400">{savedNotice}</span>
            ) : (
              <span className="text-white/45">
                الگوهای ذخیره‌شده به صورت خودکار هنگام آپلود پوشه‌های HTML اعمال می‌شوند.
              </span>
            )}
          </div>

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
              onClick={handleSaveCurrentProfile}
              className="inline-flex items-center gap-1.5 rounded-lg bg-[#2997d5] px-4 py-2 text-[12.5px] font-medium text-white hover:bg-[#3aa8e4] transition-colors"
            >
              <Check className="h-4 w-4" />
              <span>ذخیره الگوی این وب‌سایت</span>
            </button>
          </div>
        </div>

        <input
          ref={sampleFolderRef}
          type="file"
          webkitdirectory=""
          multiple
          className="hidden"
          onChange={(e) => {
            handleLoadSampleFiles(Array.from(e.target.files || []));
            e.target.value = '';
          }}
        />
        <input
          ref={sampleFileRef}
          type="file"
          accept=".html,.htm"
          className="hidden"
          onChange={(e) => {
            handleLoadSampleFiles(Array.from(e.target.files || []));
            e.target.value = '';
          }}
        />
      </div>
    </div>
  );
}
