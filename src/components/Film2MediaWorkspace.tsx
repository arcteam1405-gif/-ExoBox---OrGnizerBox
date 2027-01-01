import { useCallback, useEffect, useRef, useState } from 'react';
import { convertFileSrc } from '@tauri-apps/api/core';
import {
  AlertCircle,
  CheckCircle2,
  CloudDownload,
  ExternalLink,
  Film,
  FolderOpen,
  KeyRound,
  Layers,
  Link2,
  Loader2,
  Plus,
  Puzzle,
  RefreshCw,
  Search,
  Square,
  Terminal,
  Trash2,
  Users,
  Wrench,
  X,
} from 'lucide-react';
import {
  cancelF2mUpdate,
  cleanLegacyCatalogStorage,
  deleteScraperPlugin,
  fixCatalogMetadata,
  getF2mItemDetail,
  openExternalUrl,
  getCatalogErrors,
  getCatalogStatus,
  getCatalogStorageReport,
  getF2mCaptcha,
  getF2mStatus,
  getDownloadQueue,
  getSiteProxySettings,
  importCatalogUrl,
  importScraperPlugin,
  listenF2mProgress,
  listCatalogPeople,
  listF2mItems,
  listScraperPlugins,
  matchCatalogUrl,
  mergeCatalogPeople,
  pickCatalogStorageDir,
  queueCatalogDownload,
  retryCatalogErrors,
  saveSiteProxySettings,
  startCatalogRepair,
  startCatalogUpdate,
  submitF2mCaptcha,
  syncCatalog,
} from '../lib/desktop/api';
import type {
  CatalogErrorsResult,
  CatalogImportLink,
  CatalogImportResult,
  CatalogMatch,
  CatalogPerson,
  CatalogStatus,
  CatalogStorageReport,
  F2mCaptcha,
  F2mItem,
  F2mItemDetail,
  F2mStatus,
  DownloadQueueItem,
  ScraperPluginsResult,
  SiteProxySettings,
} from '../lib/desktop/types';
import { isDesktop } from '../lib/desktop/tauri';

const MAX_LOG_LINES = 300;

function formatTime(value: number | null | undefined): string {
  if (!value) return '—';
  const date = new Date(value * 1000);
  return date.toLocaleString('fa-IR');
}

function siteLabel(site: string | undefined): string {
  if (site === 'zard') return 'زردفیلم';
  if (site === 'both') return 'هر دو سایت';
  if (site === 'tmdb') return 'TMDB';
  if (site === 'zarfilm') return 'زرفیلم';
  if (site === 'hexdl') return 'هکس‌دانلود';
  if (site === 'f2m' || !site) return 'فیلم‌۲مدیا';
  return site;
}

function stageLabel(stage: string): string {
  if (stage === 'fetch') return 'دریافت صفحه';
  if (stage === 'parse') return 'پارس';
  if (stage === 'tmdb') return 'TMDB';
  if (stage === 'trailer') return 'تریلر';
  if (stage === 'image') return 'تصویر';
  return stage || 'سایر';
}

/**
 * بخش «به‌روزرسانی کاتالوگ»: ایندکس کامل و قابل‌ادامه‌ی فیلم‌۲مدیا و زردفیلم
 * در پس‌زمینه، ورود کپچا، نمایش پیشرفت زنده و فهرست آثار ثبت‌شده در SQLite.
 */
export function Film2MediaWorkspace({ initialQuery = '' }: { initialQuery?: string } = {}) {
  const [status, setStatus] = useState<F2mStatus | null>(null);
  const [catalog, setCatalog] = useState<CatalogStatus | null>(null);
  const [items, setItems] = useState<F2mItem[]>([]);
  const [log, setLog] = useState<string[]>([]);
  const [captcha, setCaptcha] = useState<F2mCaptcha | null>(null);
  const [captchaCode, setCaptchaCode] = useState('');
  const [running, setRunning] = useState(false);
  const [busy, setBusy] = useState(false);
  const [fixing, setFixing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [query, setQuery] = useState('');
  const [sort, setSort] = useState<'newest' | 'year' | 'rating' | 'title'>('newest');
  const [siteFilter, setSiteFilter] = useState<'all' | 'f2m' | 'zard' | 'zarfilm' | 'hexdl'>('all');
  const [kindFilter, setKindFilter] = useState<'all' | 'movie' | 'series'>('all');
  const [browseLimit, setBrowseLimit] = useState(60);
  const [browseLoading, setBrowseLoading] = useState(false);
  const [browseError, setBrowseError] = useState<string | null>(null);
  const [browseNonce, setBrowseNonce] = useState(0);
  const [detail, setDetail] = useState<F2mItemDetail | null>(null);
  const [detailLoading, setDetailLoading] = useState(false);
  const [detailError, setDetailError] = useState<string | null>(null);
  const [legacyBusy, setLegacyBusy] = useState(false);
  const [plugins, setPlugins] = useState<ScraperPluginsResult | null>(null);
  const [pluginBusy, setPluginBusy] = useState(false);
  const [pluginError, setPluginError] = useState<string | null>(null);
  const [storage, setStorage] = useState<CatalogStorageReport | null>(null);
  const [storageBusy, setStorageBusy] = useState(false);
  const [lookupUrl, setLookupUrl] = useState('');
  const [lookupResult, setLookupResult] = useState<CatalogMatch | null>(null);
  const [lookupSearched, setLookupSearched] = useState(false);
  const [importUrl, setImportUrl] = useState('');
  const [importBusy, setImportBusy] = useState(false);
  const [importResult, setImportResult] = useState<CatalogImportResult | null>(null);
  const [selectedLinkKey, setSelectedLinkKey] = useState('');
  const [downloadQueue, setDownloadQueue] = useState<DownloadQueueItem[]>([]);
  const [siteProxy, setSiteProxy] = useState<SiteProxySettings | null>(null);
  const [zarfilmProxyEnabled, setZarfilmProxyEnabled] = useState(true);
  const [zarfilmProxyUrl, setZarfilmProxyUrl] = useState('');
  const [proxyBusy, setProxyBusy] = useState(false);
  const [tab, setTab] = useState<'browse' | 'catalog' | 'errors'>('browse');
  const [errorsState, setErrorsState] = useState<CatalogErrorsResult | null>(null);
  const [errorStage, setErrorStage] = useState('');
  const [errorKind, setErrorKind] = useState('');
  const [errorLoading, setErrorLoading] = useState(false);
  const [retrying, setRetrying] = useState(false);
  const [peopleQuery, setPeopleQuery] = useState('');
  const [people, setPeople] = useState<CatalogPerson[]>([]);
  const [keepPersonId, setKeepPersonId] = useState('');
  const [mergePersonId, setMergePersonId] = useState('');
  const [peopleBusy, setPeopleBusy] = useState(false);
  const logRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (initialQuery) {
      setQuery(initialQuery);
      setBrowseLimit(60);
      setTab('browse');
    }
  }, [initialQuery]);

  const refresh = useCallback(async () => {
    setErrorLoading(true);
    try {
      // هر فراخوانی جداگانه مدیریت می‌شود؛ خطای یک بخش (مثلاً فهرست خطاها یا
      // گزارش ذخیره‌سازی) نباید کل وضعیت کاتالوگ و مسیر ذخیره‌سازی را خالی کند.
      const [statusResult, catalogResult, storageResult, errorsResult] = await Promise.allSettled([
        getF2mStatus(),
        getCatalogStatus(),
        getCatalogStorageReport(),
        getCatalogErrors({
          status: 'open',
          stage: errorStage || undefined,
          kind: errorKind || undefined,
          limit: 200,
        }),
      ]);
      if (statusResult.status === 'fulfilled') setStatus(statusResult.value);
      if (catalogResult.status === 'fulfilled') setCatalog(catalogResult.value);
      if (storageResult.status === 'fulfilled') setStorage(storageResult.value);
      if (errorsResult.status === 'fulfilled') setErrorsState(errorsResult.value);
      const results = [statusResult, catalogResult, storageResult, errorsResult];
      const firstRejected = results.find(
        (result): result is PromiseRejectedResult => result.status === 'rejected'
      );
      if (firstRejected) {
        const reason = firstRejected.reason;
        setError(reason instanceof Error ? reason.message : String(reason));
      }
      return statusResult.status === 'fulfilled' ? statusResult.value : null;
    } finally {
      setErrorLoading(false);
    }
  }, [errorStage, errorKind]);

  // جستجو و مرور آثار کاتالوگ (f2m_items) با تأخیر کوتاه تا تایپ روان باشد.
  useEffect(() => {
    if (!isDesktop()) return;
    let cancelled = false;
    setBrowseLoading(true);
    setBrowseError(null);
    const timer = window.setTimeout(() => {
      void listF2mItems(browseLimit, query.trim(), sort, siteFilter, kindFilter)
        .then((rows) => {
          if (!cancelled) setItems(rows);
        })
        .catch((cause) => {
          if (!cancelled) {
            setBrowseError(cause instanceof Error ? cause.message : String(cause));
          }
        })
        .finally(() => {
          if (!cancelled) setBrowseLoading(false);
        });
    }, 250);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [query, sort, siteFilter, kindFilter, browseLimit, browseNonce]);

  const openDetail = async (id: string) => {
    setDetail(null);
    setDetailError(null);
    setDetailLoading(true);
    try {
      setDetail(await getF2mItemDetail(id));
    } catch (cause) {
      setDetailError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setDetailLoading(false);
    }
  };

  const closeDetail = () => {
    setDetail(null);
    setDetailError(null);
    setDetailLoading(false);
  };

  const handleCleanLegacy = async () => {
    setError(null);
    setNotice(null);
    setLegacyBusy(true);
    try {
      const next = await cleanLegacyCatalogStorage();
      setStorage(next);
      setNotice(next.message);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setLegacyBusy(false);
    }
  };

  const loadPeople = useCallback(async (search: string) => {
    try {
      setPeople(await listCatalogPeople(search));
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    }
  }, []);

  const handleChangeStorage = async () => {
    setError(null);
    setNotice(null);
    setStorageBusy(true);
    try {
      const next = await pickCatalogStorageDir();
      if (!next) return;
      setStorage(next);
      setNotice(
        next.message ||
          `مسیر ذخیره‌سازی تغییر کرد: ${next.storageDir} (${next.movedFiles} فایل کپی شد)`
      );
      await refresh();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setStorageBusy(false);
    }
  };

  const handleRepair = async () => {
    setError(null);
    setNotice(null);
    setLog([]);
    setBusy(true);
    try {
      const result = await startCatalogRepair();
      setRunning(true);
      setNotice(result.message);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setBusy(false);
    }
  };

  const handleFixMetadata = async () => {
    setError(null);
    setNotice(null);
    setFixing(true);
    try {
      const result = await fixCatalogMetadata();
      setNotice(result.message);
      setBrowseNonce((value) => value + 1);
      await refresh();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setFixing(false);
    }
  };

  const handleRetryErrors = async () => {
    setError(null);
    setNotice(null);
    setRetrying(true);
    try {
      const next = await retryCatalogErrors();
      setErrorsState(next);
      setNotice(`تلاش دوباره فعال شد. ${next.open} خطای باز در صف است.`);
      await refresh();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setRetrying(false);
    }
  };

  const handleLookup = async () => {
    setError(null);
    setLookupSearched(true);
    try {
      setLookupResult(await matchCatalogUrl(lookupUrl));
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    }
  };

  const loadDownloadState = useCallback(async () => {
    try {
      const [queue, proxy] = await Promise.all([getDownloadQueue(), getSiteProxySettings()]);
      setDownloadQueue(queue);
      if (proxy) {
        setSiteProxy(proxy);
        setZarfilmProxyEnabled(proxy.zarfilmEnabled);
        setZarfilmProxyUrl(proxy.siteProxies?.zarfilm ?? '');
      }
    } catch {
      // وضعیت صف/پراکسی نباید صفحه را خراب کند.
    }
  }, []);

  const handleImportUrl = async () => {
    const target = (importUrl || lookupUrl).trim();
    if (!target) {
      setError('لینک صفحه اثر زرفیلم، هکس‌دانلود یا سایت‌های کاتالوگ را وارد کنید.');
      return;
    }
    setError(null);
    setNotice(null);
    setImportResult(null);
    setSelectedLinkKey('');
    setImportBusy(true);
    try {
      const result = await importCatalogUrl(target);
      setImportResult(result);
      if (result.ok) {
        setNotice(result.message || 'اطلاعات اثر از لینک استخراج و ذخیره شد.');
        const first = result.links[0];
        if (first) setSelectedLinkKey(`${first.quality}|${first.url}`);
        setBrowseNonce((value) => value + 1);
        await refresh();
        await loadDownloadState();
      } else {
        setError(result.error || 'استخراج اطلاعات از لینک ناموفق بود.');
      }
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setImportBusy(false);
    }
  };

  const handleQueueDownload = async (link: CatalogImportLink) => {
    if (!importResult?.titleId) {
      setError('اول اطلاعات اثر را از لینک استخراج کنید.');
      return;
    }
    setError(null);
    try {
      const queue = await queueCatalogDownload({
        titleId: importResult.titleId,
        title: importResult.titleFa || importResult.titleEn,
        site: importResult.site,
        quality: link.quality,
        version: link.label || link.audio,
        url: link.url,
        host: link.host,
        ext: link.ext,
        season: link.season,
        episode: link.episode,
      });
      setDownloadQueue(queue);
      setNotice('لینک انتخاب‌شده به صف دانلود اضافه شد (دانلود کامل فقط با تایید کاربر انجام می‌شود).');
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    }
  };

  const handleSaveZarfilmProxy = async () => {
    setProxyBusy(true);
    setError(null);
    try {
      const next = await saveSiteProxySettings({
        zarfilmEnabled: zarfilmProxyEnabled,
        siteProxies: zarfilmProxyUrl.trim() ? { zarfilm: zarfilmProxyUrl.trim() } : {},
      });
      setSiteProxy(next);
      setNotice('تنظیم پراکسی اختصاصی زرفیلم ذخیره شد.');
      await refresh();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setProxyBusy(false);
    }
  };

  const selectedImportLink = importResult?.links.find(
    (link) => `${link.quality}|${link.url}` === selectedLinkKey
  );

  const handleMergePeople = async () => {
    if (!keepPersonId || !mergePersonId || keepPersonId === mergePersonId) {
      setError('دو شخص متفاوت را برای ادغام انتخاب کنید.');
      return;
    }
    setError(null);
    setNotice(null);
    setPeopleBusy(true);
    try {
      const result = await mergeCatalogPeople(keepPersonId, mergePersonId);
      setNotice(result.message);
      setMergePersonId('');
      await loadPeople(peopleQuery);
      await refresh();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setPeopleBusy(false);
    }
  };

  useEffect(() => {
    if (!isDesktop()) return;
    void refresh();
  }, [refresh]);

  const loadPlugins = useCallback(async () => {
    try {
      setPluginError(null);
      setPlugins(await listScraperPlugins());
    } catch (cause) {
      setPluginError(cause instanceof Error ? cause.message : String(cause));
    }
  }, []);

  useEffect(() => {
    if (!isDesktop()) return;
    void loadPlugins();
    void loadDownloadState();
  }, [loadPlugins, loadDownloadState]);

  useEffect(() => {
    if (!isDesktop()) return;
    const timer = window.setTimeout(() => {
      void loadPeople(peopleQuery);
    }, 250);
    return () => window.clearTimeout(timer);
  }, [loadPeople, peopleQuery]);

  useEffect(() => {
    if (!isDesktop()) return;
    let dispose: (() => void) | undefined;
    void listenF2mProgress((payload) => {
      setLog((previous) => {
        const next = [...previous, payload.line];
        return next.length > MAX_LOG_LINES ? next.slice(-MAX_LOG_LINES) : next;
      });
      setRunning(payload.running);
      if (!payload.running) {
        setCaptcha(null);
        void refresh();
      }
    }).then((unlisten) => {
      dispose = unlisten;
    });
    return () => dispose?.();
  }, [refresh]);

  // هنگام اجرا یا انتظار کپچای ورود لینک، تصویر کپچا و وضعیت را دوره‌ای بخوان.
  useEffect(() => {
    if (!running && !importBusy) return;
    const timer = window.setInterval(() => {
      void getF2mCaptcha().then((next) => {
        if (!next) return;
        setCaptcha((previous) =>
          previous &&
          previous.imagePath === next.imagePath &&
          previous.at === next.at &&
          previous.attempt === next.attempt
            ? previous
            : next
        );
      });
      void getCatalogStatus().then((next) => {
        if (next) setCatalog(next);
      });
    }, 2500);
    return () => window.clearInterval(timer);
  }, [running, importBusy]);

  useEffect(() => {
    if (logRef.current) {
      logRef.current.scrollTop = logRef.current.scrollHeight;
    }
  }, [log]);

  const handleUpdate = async () => {
    setError(null);
    setNotice(null);
    setLog([]);
    setCaptcha(null);
    setBusy(true);
    try {
      const result = await startCatalogUpdate();
      setRunning(true);
      setNotice(result.message);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setBusy(false);
    }
  };

  const handleCancel = async () => {
    try {
      const stopped = await cancelF2mUpdate();
      setRunning(false);
      setCaptcha(null);
      setCatalog((previous) => (previous ? { ...previous, running: false } : previous));
      setNotice(
        stopped
          ? 'عملیات متوقف شد. صف ذخیره است و اجرای بعدی ادامه می‌دهد.'
          : 'عملیات در حال اجرایی نیست.'
      );
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    }
  };

  const handleSync = async () => {
    setError(null);
    setBusy(true);
    try {
      const result = await syncCatalog();
      setNotice(result.message);
      await refresh();
      setBrowseNonce((value) => value + 1);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setBusy(false);
    }
  };

  const handleImportPlugin = async () => {
    setPluginError(null);
    setNotice(null);
    setPluginBusy(true);
    try {
      const result = await importScraperPlugin();
      if (!result) return;
      setPlugins(result);
      setNotice(result.message);
    } catch (cause) {
      setPluginError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setPluginBusy(false);
    }
  };

  const handleDeletePlugin = async (file: string) => {
    setPluginError(null);
    setPluginBusy(true);
    try {
      const result = await deleteScraperPlugin(file);
      setPlugins(result);
      setNotice('افزونه حذف شد.');
    } catch (cause) {
      setPluginError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setPluginBusy(false);
    }
  };

  const handleCaptcha = async () => {
    setError(null);
    try {
      await submitF2mCaptcha(captchaCode);
      setCaptchaCode('');
      setNotice('کد کپچا برای موتور کاتالوگ فرستاده شد.');
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    }
  };

  if (!isDesktop()) {
    return (
      <div className="flex h-full items-center justify-center p-8 text-[13px] text-white/60">
        این بخش فقط در نسخه دسکتاپ در دسترس است.
      </div>
    );
  }

  const f2mPending = (catalog?.f2mDiscovered ?? 0) + (catalog?.f2mFailed ?? 0);
  const zardPending = (catalog?.zardDiscovered ?? 0) + (catalog?.zardFailed ?? 0);
  const totalPending = f2mPending + zardPending;

  return (
    <div className="flex h-full flex-col gap-4 overflow-y-auto p-4">
      {/* تب‌ها */}
      <div className="flex items-center gap-1.5">
        <button
          type="button"
          onClick={() => setTab('browse')}
          className={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-[12.5px] font-medium ${
            tab === 'browse'
              ? 'bg-[#2997d5] text-white'
              : 'border border-white/[0.1] bg-white/[0.04] text-white/70 hover:bg-white/[0.08]'
          }`}
        >
          <Search className="h-3.5 w-3.5" />
          جستجوی فیلم‌ها
        </button>
        <button
          type="button"
          onClick={() => setTab('catalog')}
          className={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-[12.5px] font-medium ${
            tab === 'catalog'
              ? 'bg-[#2997d5] text-white'
              : 'border border-white/[0.1] bg-white/[0.04] text-white/70 hover:bg-white/[0.08]'
          }`}
        >
          <CloudDownload className="h-3.5 w-3.5" />
          کاتالوگ و تنظیمات
        </button>
        <button
          type="button"
          onClick={() => setTab('errors')}
          className={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-[12.5px] font-medium ${
            tab === 'errors'
              ? 'bg-rose-400/85 text-white'
              : 'border border-white/[0.1] bg-white/[0.04] text-white/70 hover:bg-white/[0.08]'
          }`}
        >
          <AlertCircle className="h-3.5 w-3.5" />
          خطاها
          {errorsState && errorsState.open > 0 ? (
            <span className="rounded bg-black/30 px-1.5 text-[10.5px]">{errorsState.open}</span>
          ) : null}
        </button>
      </div>

      {tab === 'browse' ? (
        <section className="rounded-xl border border-white/[0.08] bg-[#191f2a] p-4">
          <div className="min-w-0">
            <h2 className="flex items-center gap-2 text-[14px] font-semibold text-white">
              <Search className="h-4 w-4 text-[#2997d5]" />
              جستجو و مرور کاتالوگ فیلم‌۲مدیا و زردفیلم
            </h2>
            <p className="mt-1 text-[11.5px] leading-6 text-white/55">
              نام فیلم یا سریال، بازیگر، کارگردان، ژانر یا کشور را بنویسید. نتیجه‌ها با پوستر
              و اطلاعات کامل فیلم نمایش داده می‌شوند.
            </p>
          </div>

          <div className="mt-3 flex flex-wrap items-center gap-2">
            <div className="relative min-w-56 flex-1">
              <Search className="pointer-events-none absolute right-3 top-1/2 h-4 w-4 -translate-y-1/2 text-white/40" />
              <input
                value={query}
                onChange={(event) => {
                  setQuery(event.target.value);
                  setBrowseLimit(60);
                }}
                autoFocus
                placeholder="نام فیلم یا سریال، بازیگر، ژانر..."
                className="w-full rounded-lg border border-white/[0.1] bg-[#191f2a] py-2 pr-9 pl-3 text-[13px] text-white placeholder:text-white/35 focus:border-[#2997d5] focus:outline-none"
              />
            </div>
            <select
              value={siteFilter}
              onChange={(event) => {
                setSiteFilter(event.target.value as 'all' | 'f2m' | 'zard' | 'zarfilm' | 'hexdl');
                setBrowseLimit(60);
              }}
              className="rounded-lg border border-white/[0.09] bg-[#191f2a] px-2 py-2 text-[12px] text-white focus:border-[#2997d5] focus:outline-none"
            >
              <option value="all">همه سایت‌ها</option>
              <option value="f2m">فیلم‌۲مدیا</option>
              <option value="zard">زردفیلم</option>
              <option value="zarfilm">زرفیلم</option>
              <option value="hexdl">هکس‌دانلود</option>
            </select>
            <select
              value={kindFilter}
              onChange={(event) => {
                setKindFilter(event.target.value as 'all' | 'movie' | 'series');
                setBrowseLimit(60);
              }}
              className="rounded-lg border border-white/[0.09] bg-[#191f2a] px-2 py-2 text-[12px] text-white focus:border-[#2997d5] focus:outline-none"
            >
              <option value="all">همه انواع</option>
              <option value="movie">فیلم</option>
              <option value="series">سریال</option>
            </select>
            <select
              value={sort}
              onChange={(event) => {
                setSort(event.target.value as 'newest' | 'year' | 'rating' | 'title');
                setBrowseLimit(60);
              }}
              className="rounded-lg border border-white/[0.09] bg-[#191f2a] px-2 py-2 text-[12px] text-white focus:border-[#2997d5] focus:outline-none"
            >
              <option value="newest">جدیدترین</option>
              <option value="year">سال (نزولی)</option>
              <option value="rating">امتیاز IMDb</option>
              <option value="title">نام (الفبا)</option>
            </select>
          </div>

          <div className="mt-3 flex items-center gap-2 text-[11.5px] text-white/50">
            {browseLoading ? (
              <Loader2 className="h-3.5 w-3.5 animate-spin text-[#2997d5]" />
            ) : null}
            <span>
              {query.trim() ? `نتیجه‌های «${query.trim()}»` : 'تازه‌ترین آثار کاتالوگ'}:{' '}
              <b className="font-mono-num text-white/85">{items.length}</b>
              {items.length >= browseLimit ? '+' : ''}
            </span>
            <button
              type="button"
              onClick={() => void handleFixMetadata()}
              disabled={busy || fixing || running}
              title="ژانرها و برچسب انیمه/انیمیشن همه آثار را از داده‌های خود کاتالوگ دوباره می‌سازد (بدون اینترنت)"
              className="ms-auto inline-flex items-center gap-1.5 rounded-lg border border-emerald-400/30 bg-emerald-400/10 px-2.5 py-1 text-[11.5px] text-emerald-100 hover:bg-emerald-400/20 disabled:opacity-50"
            >
              {fixing ? (
                <Loader2 className="h-3.5 w-3.5 animate-spin" />
              ) : (
                <CheckCircle2 className="h-3.5 w-3.5" />
              )}
              اصلاح ژانرها و برچسب‌های اشتباه
            </button>
          </div>

          {notice ? (
            <p className="mt-3 flex items-start gap-1.5 rounded-lg border border-emerald-400/30 bg-emerald-400/10 px-3 py-2 text-[12px] text-emerald-100">
              <CheckCircle2 className="mt-0.5 h-3.5 w-3.5 shrink-0" />
              {notice}
            </p>
          ) : null}
          {error ? (
            <p className="mt-3 flex items-start gap-1.5 rounded-lg border border-rose-400/30 bg-rose-400/10 px-3 py-2 text-[12px] text-rose-100">
              <AlertCircle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
              {error}
            </p>
          ) : null}

          {browseError ? (
            <p className="mt-3 flex items-start gap-1.5 rounded-lg border border-rose-400/30 bg-rose-400/10 px-3 py-2 text-[12px] text-rose-100">
              <AlertCircle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
              {browseError}
            </p>
          ) : null}

          {!browseLoading && items.length === 0 ? (
            <p className="mt-4 rounded-lg border border-dashed border-white/[0.1] px-3 py-6 text-center text-[12px] text-white/40">
              {query.trim()
                ? 'برای این عبارت در کاتالوگ نتیجه‌ای پیدا نشد.'
                : 'هنوز اثری در کاتالوگ ثبت نشده است. دکمه «ایندکس کامل» را بزنید.'}
            </p>
          ) : (
            <div className="mt-3 grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-4 xl:grid-cols-5">
              {items.map((item) => (
                <article
                  key={item.id}
                  role="button"
                  tabIndex={0}
                  onClick={() => void openDetail(item.id)}
                  onKeyDown={(event) => {
                    if (event.key === 'Enter' || event.key === ' ') {
                      event.preventDefault();
                      void openDetail(item.id);
                    }
                  }}
                  title="باز کردن اطلاعات کامل"
                  className="cursor-pointer overflow-hidden rounded-lg border border-white/[0.07] bg-[#191f2a] transition hover:border-[#2997d5]/60 hover:bg-[#1b1e27]"
                >
                  <div className="relative aspect-[2/3] w-full bg-black/40">
                    <CatalogImage path={item.posterPath} url={item.posterUrl} alt={item.title} />
                    <span className="absolute top-1.5 right-1.5 rounded bg-black/70 px-1.5 py-0.5 text-[10px] text-white/80">
                      {siteLabel(item.site)}
                    </span>
                    {item.trailerPath ? (
                      <span className="absolute top-1.5 left-1.5 rounded bg-[#2997d5]/80 px-1.5 py-0.5 text-[10px] text-white">
                        تریلر
                      </span>
                    ) : null}
                  </div>
                  <div className="space-y-1 p-2">
                    <p className="truncate text-[12px] font-medium text-white" title={item.title}>
                      {item.title || 'بدون عنوان'}
                    </p>
                    {item.originalTitle && item.originalTitle !== item.title ? (
                      <p
                        dir="ltr"
                        className="truncate text-left text-[10.5px] text-white/45"
                        title={item.originalTitle}
                      >
                        {item.originalTitle}
                      </p>
                    ) : null}
                    <p className="truncate text-[11px] text-white/55">
                      {[
                        item.year,
                        item.kind === 'series'
                          ? 'سریال'
                          : item.kind === 'movie'
                            ? 'فیلم'
                            : item.kind,
                        item.imdbRating ? `⭐ ${item.imdbRating}` : null,
                        item.linksCount ? `${item.linksCount} لینک` : null,
                      ]
                        .filter(Boolean)
                        .join(' • ') || '—'}
                    </p>
                    {item.genres && item.genres.length > 0 ? (
                      <p className="truncate text-[10.5px] text-[#8ec5ff]/80">
                        {item.genres.slice(0, 3).join('، ')}
                      </p>
                    ) : null}
                    {item.overview ? (
                      <p className="line-clamp-2 text-[10.5px] leading-4 text-white/40">
                        {item.overview}
                      </p>
                    ) : null}
                    <p className="pt-0.5 text-[10.5px] text-[#8ec5ff]/70">باز کردن اطلاعات کامل</p>
                  </div>
                </article>
              ))}
            </div>
          )}

          {items.length >= browseLimit && browseLimit < 2000 ? (
            <div className="mt-4 flex justify-center">
              <button
                type="button"
                onClick={() => setBrowseLimit((value) => Math.min(2000, value + 60))}
                disabled={browseLoading}
                className="inline-flex items-center gap-1.5 rounded-lg border border-white/[0.1] bg-white/[0.05] px-4 py-2 text-[12px] text-white/85 hover:bg-white/[0.09] disabled:opacity-50"
              >
                {browseLoading ? (
                  <Loader2 className="h-3.5 w-3.5 animate-spin" />
                ) : (
                  <Film className="h-3.5 w-3.5" />
                )}
                نمایش نتایج بیشتر
              </button>
            </div>
          ) : null}
        </section>
      ) : null}

      {tab === 'catalog' ? (
        <>
      {/* کارت وضعیت */}
      <section className="rounded-xl border border-white/[0.08] bg-[#191f2a] p-4">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div className="min-w-0">
            <h2 className="flex items-center gap-2 text-[14px] font-semibold text-white">
              <CloudDownload className="h-4 w-4 text-[#2997d5]" />
              ایندکس کامل کاتالوگ فیلم‌۲مدیا و زردفیلم
            </h2>
            <p className="mt-1 text-[12px] leading-6 text-white/55">
              همه‌ی آثار هر دو سایت از فهرست کامل آن‌ها خوانده و در پایگاه‌داده SQLite
              ذخیره می‌شوند. اگر اثری قبلاً از یک سایت ثبت شده باشد، از سایت دیگر دوباره
              گرفته نمی‌شود. اجرای بعدی از همان‌جا که متوقف شده ادامه می‌دهد.
            </p>
          </div>
          <div className="flex items-center gap-2">
            {running ? (
              <button
                type="button"
                onClick={() => void handleCancel()}
                className="inline-flex items-center gap-1.5 rounded-lg border border-rose-400/40 bg-rose-400/15 px-3 py-1.5 text-[12.5px] font-medium text-rose-100 hover:bg-rose-400/25"
              >
                <Square className="h-3.5 w-3.5" />
                توقف
              </button>
            ) : (
              <button
                type="button"
                onClick={() => void handleUpdate()}
                disabled={busy || status?.available === false || catalog?.available === false}
                className="inline-flex items-center gap-1.5 rounded-lg bg-[#2997d5] px-3.5 py-2 text-[12.5px] font-medium text-white hover:bg-[#2997d5]/85 disabled:cursor-not-allowed disabled:opacity-50"
              >
                {busy || running ? (
                  <Loader2 className="h-3.5 w-3.5 animate-spin" />
                ) : (
                  <RefreshCw className="h-3.5 w-3.5" />
                )}
                {totalPending > 0 && (catalog?.totalTitles ?? 0) > 0 ? 'ادامه ایندکس' : 'ایندکس کامل'}
              </button>
            )}
            <button
              type="button"
              onClick={() => void handleSync()}
              disabled={busy}
              className="inline-flex items-center gap-1.5 rounded-lg border border-white/[0.1] bg-white/[0.05] px-3 py-1.5 text-[12.5px] text-white/80 hover:bg-white/[0.09] disabled:opacity-50"
            >
              همگام‌سازی پایگاه‌داده
            </button>
            <button
              type="button"
              onClick={() => void handleFixMetadata()}
              disabled={busy || fixing || running}
              title="ژانرها و برچسب انیمه/انیمیشن همه آثار را از داده‌های خود کاتالوگ دوباره می‌سازد (بدون اینترنت)"
              className="inline-flex items-center gap-1.5 rounded-lg border border-emerald-400/30 bg-emerald-400/10 px-3 py-1.5 text-[12.5px] text-emerald-100 hover:bg-emerald-400/20 disabled:opacity-50"
            >
              {fixing ? (
                <Loader2 className="h-3.5 w-3.5 animate-spin" />
              ) : (
                <CheckCircle2 className="h-3.5 w-3.5" />
              )}
              اصلاح ژانرها و برچسب‌های اشتباه
            </button>
          </div>
        </div>

        <div className="mt-4 grid grid-cols-2 gap-2 sm:grid-cols-4">
          <Stat label="کل آثار کاتالوگ" value={String(catalog?.totalTitles ?? status?.items ?? 0)} />
          <Stat label="فیلم‌۲مدیا" value={String(catalog?.f2mTitles ?? 0)} />
          <Stat label="زردفیلم" value={String(catalog?.zardTitles ?? 0)} />
          <Stat label="مشترک هر دو سایت" value={String(catalog?.bothTitles ?? 0)} />
        </div>

        {/* شمارنده‌های کامل/ناقص/خطا برای هر منبع */}
        <div className="mt-3 grid gap-2 sm:grid-cols-3">
          <SourceStatus
            title="فیلم‌۲مدیا"
            complete={catalog?.f2mComplete ?? 0}
            incomplete={catalog?.f2mIncomplete ?? 0}
            errors={catalog?.f2mErrors ?? 0}
          />
          <SourceStatus
            title="زردفیلم"
            complete={catalog?.zardComplete ?? 0}
            incomplete={catalog?.zardIncomplete ?? 0}
            errors={catalog?.zardErrors ?? 0}
          />
          <SourceStatus
            title="TMDB"
            complete={catalog?.tmdbComplete ?? 0}
            incomplete={catalog?.tmdbIncomplete ?? 0}
            errors={catalog?.tmdbErrors ?? 0}
          />
        </div>

        {/* صف هر سایت */}
        <div className="mt-3 grid gap-2 sm:grid-cols-2">
          <QueueCard
            title="فیلم‌۲مدیا"
            parsed={catalog?.f2mParsed ?? 0}
            pending={f2mPending}
            duplicate={catalog?.f2mDuplicate ?? 0}
            failed={catalog?.f2mFailed ?? 0}
            active={catalog?.running && catalog?.site === 'f2m'}
          />
          <QueueCard
            title="زردفیلم"
            parsed={catalog?.zardParsed ?? 0}
            pending={zardPending}
            duplicate={catalog?.zardDuplicate ?? 0}
            failed={catalog?.zardFailed ?? 0}
            active={catalog?.running && catalog?.site === 'zard'}
          />
        </div>

        {/* وضعیت منابع افزونه‌ای: زرفیلم و هکس‌دانلود */}
        {catalog?.siteStatuses && catalog.siteStatuses.length > 0 ? (
          <div className="mt-3 grid gap-2 sm:grid-cols-2">
            {catalog.siteStatuses
              .filter((item) => item.key === 'zarfilm' || item.key === 'hexdl')
              .map((item) => (
                <div
                  key={item.key}
                  className={`rounded-lg border px-3 py-2 text-[11.5px] ${
                    item.active
                      ? 'border-[#2997d5]/50 bg-[#2997d5]/[0.08]'
                      : 'border-white/[0.07] bg-[#191f2a]'
                  }`}
                >
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <span className="font-medium text-white/90">{item.label}</span>
                    <span className="flex flex-wrap gap-1 text-[10.5px]">
                      <span className={item.proxyConfigured ? 'text-emerald-300/90' : 'text-white/40'}>
                        پراکسی: {item.proxyConfigured ? 'فعال' : 'غیرفعال'}
                      </span>
                      <span className={item.sessionValid ? 'text-emerald-300/90' : 'text-amber-300/90'}>
                        کوکی: {item.sessionValid ? 'معتبر' : 'ندارد'}
                      </span>
                      {item.captchaPending ? (
                        <span className="text-amber-300">در انتظار کپچا</span>
                      ) : null}
                    </span>
                  </div>
                  <div className="mt-1.5 grid grid-cols-3 gap-x-3 gap-y-0.5 text-[10.5px] text-white/55">
                    <span>کشف: <b className="font-mono-num text-white/85">{item.discovered}</b></span>
                    <span>پردازش: <b className="font-mono-num text-white/85">{item.parsed}</b></span>
                    <span>تکراری: <b className="font-mono-num text-white/85">{item.duplicate}</b></span>
                    <span>خطا: <b className="font-mono-num text-white/85">{item.errors}</b></span>
                    <span>پوستر: <b className="font-mono-num text-white/85">{item.posters}</b></span>
                    <span>بنر: <b className="font-mono-num text-white/85">{item.banners}</b></span>
                    <span>تریلر: <b className="font-mono-num text-white/85">{item.trailers}</b></span>
                    <span>لینک: <b className="font-mono-num text-white/85">{item.links}</b></span>
                    <span>آثار: <b className="font-mono-num text-white/85">{item.titles}</b></span>
                  </div>
                </div>
              ))}
          </div>
        ) : null}

        {/* پراکسی اختصاصی زرفیلم */}
        <div className="mt-3 flex flex-wrap items-center gap-2 rounded-lg border border-white/[0.07] bg-[#191f2a] px-3 py-2 text-[11.5px] text-white/65">
          <span className="font-medium text-white/85">پراکسی اختصاصی زرفیلم</span>
          <label className="inline-flex items-center gap-1.5">
            <input
              type="checkbox"
              checked={zarfilmProxyEnabled}
              onChange={(event) => setZarfilmProxyEnabled(event.target.checked)}
              className="accent-[#2997d5]"
            />
            فعال با پروکسی داخلی برنامه
          </label>
          <input
            dir="ltr"
            value={zarfilmProxyUrl}
            onChange={(event) => setZarfilmProxyUrl(event.target.value)}
            placeholder="http://127.0.0.1:port (اختیاری)"
            className="min-w-44 flex-1 rounded border border-white/[0.09] bg-[#11151e] px-2 py-1 font-mono text-[10.5px] text-white placeholder:text-white/30"
          />
          <button
            type="button"
            onClick={() => void handleSaveZarfilmProxy()}
            disabled={proxyBusy}
            className="rounded-lg border border-white/[0.12] bg-white/[0.05] px-2.5 py-1 text-[11.5px] text-white/85 hover:bg-white/[0.09] disabled:opacity-50"
          >
            {proxyBusy ? 'در حال ذخیره...' : 'ذخیره پراکسی'}
          </button>
          {siteProxy?.localProxyPort ? (
            <span className="text-[10.5px] text-white/40">پورت محلی: {siteProxy.localProxyPort}</span>
          ) : null}
        </div>

        {catalog?.running ? (
          <div className="mt-3 flex flex-wrap items-center gap-x-4 gap-y-1 rounded-lg border border-[#2997d5]/25 bg-[#2997d5]/[0.07] px-3 py-2 text-[11.5px] text-white/65">
            <span className="inline-flex items-center gap-1 text-[#8ec5ff]">
              <Loader2 className="h-3 w-3 animate-spin" /> در حال ایندکس
            </span>
            <span>پردازش‌شده این اجرا: <b className="font-mono-num text-white/90">{catalog.progressProcessed}</b></span>
            <span>تکراری ردشده: <b className="font-mono-num text-white/90">{catalog.progressDeduped}</b></span>
            <span>خطا: <b className="font-mono-num text-white/90">{catalog.progressFailed}</b></span>
            <span>باقی‌مانده کل: <b className="font-mono-num text-white/90">{totalPending}</b></span>
          </div>
        ) : null}

        {status?.lastRun ? (
          <div className="mt-3 flex flex-wrap items-center gap-x-4 gap-y-1 rounded-lg border border-white/[0.07] bg-[#191f2a] px-3 py-2 text-[11.5px] text-white/55">
            <span>آخرین اجرا: <b className="font-mono-num text-white/85">{formatTime(status.lastRun.startedAt)}</b></span>
            <span>پردازش‌شده: <b className="font-mono-num text-white/85">{status.lastRun.processed}</b></span>
            <span>تکراری ردشده: <b className="font-mono-num text-white/85">{status.lastRun.skipped}</b></span>
            <span>ناموفق: <b className="font-mono-num text-white/85">{status.lastRun.failed}</b></span>
            <span>آثار جدید: <b className="font-mono-num text-emerald-300/90">{status.lastRun.newItems}</b></span>
          </div>
        ) : null}

        <div className="mt-2 flex flex-wrap items-center gap-2 text-[11.5px] text-white/45">
          {catalog?.message ? (
            <span className={catalog.available ? 'text-emerald-300/80' : 'text-amber-300/90'}>
              {catalog.message}
            </span>
          ) : status ? (
            <span className={status.available ? 'text-emerald-300/80' : 'text-amber-300/90'}>
              {status.message}
            </span>
          ) : null}
          {status?.lastRun?.message ? (
            <span className="text-white/40">— {status.lastRun.message}</span>
          ) : null}
        </div>

        {error ? (
          <p className="mt-3 flex items-start gap-1.5 rounded-lg border border-rose-400/30 bg-rose-400/10 px-3 py-2 text-[12px] text-rose-100">
            <AlertCircle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
            {error}
          </p>
        ) : null}
        {notice ? (
          <p className="mt-3 flex items-start gap-1.5 rounded-lg border border-emerald-400/30 bg-emerald-400/10 px-3 py-2 text-[12px] text-emerald-100">
            <CheckCircle2 className="mt-0.5 h-3.5 w-3.5 shrink-0" />
            {notice}
          </p>
        ) : null}
      </section>

      {/* ذخیره‌سازی و ترمیم آرشیو */}
      <section className="rounded-xl border border-white/[0.08] bg-[#191f2a] p-4">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div className="min-w-0">
            <h3 className="flex items-center gap-2 text-[13px] font-semibold text-white">
              <FolderOpen className="h-4 w-4 text-[#2997d5]" />
              مسیر ذخیره‌سازی و سلامت آرشیو (قابل جابه‌جایی)
            </h3>
            <p className="mt-1 text-[11.5px] leading-6 text-white/55">
              دیتابیس، پوستر، بنر و تریلر همه در این یک پوشه ذخیره می‌شوند و مسیرهای داخل
              دیتابیس نسبی هستند. یک پوشهٔ خالی انتخاب کنید. پس از کپی، برنامه از مسیر جدید
              استفاده می‌کند و نسخهٔ قبلی را برای بازیابی نگه می‌دارد.
            </p>
            {storage ? (
              <p dir="ltr" className="mt-1 truncate font-mono text-[10.5px] text-emerald-300/75">
                {storage.storageDir}
              </p>
            ) : null}
          </div>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => void handleChangeStorage()}
              disabled={storageBusy || running}
              className="inline-flex items-center gap-1.5 rounded-lg border border-white/[0.1] bg-white/[0.05] px-3 py-1.5 text-[12px] text-white/85 hover:bg-white/[0.09] disabled:opacity-50"
            >
              <FolderOpen className="h-3.5 w-3.5" />
              تغییر مسیر ذخیره‌سازی
            </button>
            <button
              type="button"
              onClick={() => void handleRepair()}
              disabled={busy || running || storage?.dbExists === false}
              className="inline-flex items-center gap-1.5 rounded-lg bg-amber-400/90 px-3 py-1.5 text-[12px] font-medium text-amber-950 hover:bg-amber-300 disabled:cursor-not-allowed disabled:opacity-50"
            >
              <Wrench className="h-3.5 w-3.5" />
              ترمیم و دانلود موارد جاافتاده
            </button>
          </div>
        </div>

        {storage ? (
          <>
            <div className="mt-4 grid grid-cols-2 gap-2 sm:grid-cols-4">
              <Stat label="کل آثار" value={String(storage.titles)} />
              <Stat label="آثار کامل با رسانهٔ روی دیسک" value={`${storage.titlesComplete} / ${storage.titles}`} />
              <Stat label="آثار ایرانی" value={String(storage.iranianTitles)} />
              <Stat label="خطاهای باز" value={String(storage.errorsOpen)} />
              <Stat label="رکورد پوستر روی دیسک" value={String(storage.postersOnDisk)} />
              <Stat label="رکورد تریلر روی دیسک" value={String(storage.trailersOnDisk)} />
              <Stat label="پوستر در انتظار/خطا" value={String(storage.postersPending + storage.postersFailed)} />
              <Stat label="تریلر در انتظار/خطا" value={String(storage.trailersPending + storage.trailersFailed)} />
            </div>
            <p className={`mt-2 text-[11.5px] ${storage.needingRepair > 0 || storage.missingFiles > 0 ? 'text-amber-300/90' : 'text-emerald-300/85'}`}>
              {storage.message}
              {storage.missingFiles > 0 ? ` — ${storage.missingFiles} فایل ثبت‌شده روی دیسک نیست.` : ''}
            </p>
            {storage.legacyExists ? (
              <div className="mt-3 flex flex-wrap items-center justify-between gap-2 rounded-lg border border-amber-400/30 bg-amber-400/10 px-3 py-2 text-[11.5px] text-amber-100">
                <span>
                  نسخهٔ قبلی در پوشهٔ پیش‌فرض باقی مانده است. بایگانی فضای دیسک را آزاد نمی‌کند:{' '}
                  <span dir="ltr" className="font-mono text-[10.5px]">{storage.legacyDir}</span>
                </span>
                <button
                  type="button"
                  onClick={() => void handleCleanLegacy()}
                  disabled={legacyBusy || running || busy}
                  className="inline-flex items-center gap-1.5 rounded-lg border border-rose-400/40 bg-rose-500/15 px-2.5 py-1 text-[11.5px] text-rose-100 hover:bg-rose-500/25 disabled:opacity-50"
                >
                  {legacyBusy ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Trash2 className="h-3.5 w-3.5" />}
                  بایگانی نسخهٔ قبلی
                </button>
              </div>
            ) : null}
          </>
        ) : (
          <p className="mt-3 text-[11.5px] text-white/40">گزارش ذخیره‌سازی در دسترس نیست.</p>
        )}
      </section>

      {/* تطبیق سریع لینک */}
      <section className="rounded-xl border border-white/[0.08] bg-[#191f2a] p-4">
        <h3 className="flex items-center gap-2 text-[13px] font-semibold text-white">
          <Link2 className="h-4 w-4 text-[#2997d5]" />
          پیدا کردن آنی اثر از روی لینک یا نام فایل
        </h3>
        <p className="mt-1 text-[11.5px] leading-6 text-white/55">
          لینک صفحه‌ی فیلم/سریال یا نام فایل دانلود را وارد کنید؛ دامنه، پروتکل و پارامترهای
          اضافی نادیده گرفته می‌شوند و اثر متناظر با پوستر و متادیتا پیدا می‌شود.
        </p>
        <div className="mt-2 flex flex-wrap items-center gap-2">
          <input
            value={lookupUrl}
            onChange={(event) => setLookupUrl(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === 'Enter') void handleLookup();
            }}
            dir="ltr"
            placeholder="https://... یا Movie.Name.720p.Farsi.Dubbed.mkv"
            className="min-w-0 flex-1 rounded-lg border border-white/[0.09] bg-[#191f2a] px-3 py-2 font-mono text-[11.5px] text-white placeholder:text-white/30 focus:border-[#2997d5] focus:outline-none"
          />
          <button
            type="button"
            onClick={() => void handleLookup()}
            className="inline-flex items-center gap-1.5 rounded-lg border border-white/[0.1] bg-white/[0.05] px-3 py-2 text-[12px] text-white/85 hover:bg-white/[0.09]"
          >
            <Search className="h-3.5 w-3.5" />
            پیدا کن
          </button>
          <button
            type="button"
            onClick={() => void handleImportUrl()}
            disabled={importBusy || (!importUrl.trim() && !lookupUrl.trim())}
            className="inline-flex items-center gap-1.5 rounded-lg bg-[#2997d5] px-3 py-2 text-[12px] font-medium text-white hover:bg-[#2997d5]/85 disabled:opacity-50"
          >
            {importBusy ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Link2 className="h-3.5 w-3.5" />}
            استخراج از لینک
          </button>
        </div>
        <div className="mt-2 flex flex-wrap items-center gap-2">
          <input
            value={importUrl}
            onChange={(event) => setImportUrl(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === 'Enter') void handleImportUrl();
            }}
            dir="ltr"
            placeholder="لینک صفحه زرفیلم / هکس‌دانلود برای استخراج و ذخیره در کاتالوگ"
            className="min-w-0 flex-1 rounded-lg border border-white/[0.09] bg-[#191f2a] px-3 py-2 font-mono text-[11.5px] text-white placeholder:text-white/30 focus:border-[#2997d5] focus:outline-none"
          />
        </div>
        {importBusy ? (
          <p className="mt-2 flex items-center gap-2 text-[11.5px] text-[#8ec5ff]">
            <Loader2 className="h-3.5 w-3.5 animate-spin" />
            در حال خواندن صفحه؛ اگر کپچا لازم باشد تصویر آن پایین همین صفحه نمایش داده می‌شود.
          </p>
        ) : null}
        {importResult?.ok ? (
          <div className="mt-3 rounded-lg border border-emerald-400/25 bg-emerald-400/[0.06] p-3">
            <div className="flex flex-wrap items-start justify-between gap-2">
              <div className="min-w-0">
                <p className="text-[12.5px] font-medium text-white">
                  {importResult.titleFa || importResult.titleEn}
                  {importResult.year ? ` (${importResult.year})` : ''}
                </p>
                <p dir="ltr" className="truncate text-[11px] text-white/50">{importResult.titleEn}</p>
              </div>
              <span className="rounded bg-white/[0.08] px-2 py-0.5 text-[10.5px] text-white/70">
                {importResult.siteLabel || siteLabel(importResult.site)}
                {importResult.merged ? ' • ادغام با اثر موجود' : ' • ذخیره جدید'}
              </span>
            </div>
            {importResult.links.length > 0 ? (
              <div className="mt-2 space-y-1.5">
                <p className="text-[11px] text-white/60">لینک‌های دانلود استخراج‌شده ({importResult.links.length})؛ کیفیت/نسخه را انتخاب کنید:</p>
                {importResult.links.map((link) => {
                  const key = `${link.quality}|${link.url}`;
                  return (
                    <label
                      key={key}
                      className={`flex cursor-pointer flex-wrap items-center gap-2 rounded border px-2 py-1.5 text-[11px] ${
                        selectedLinkKey === key
                          ? 'border-[#2997d5]/60 bg-[#2997d5]/10'
                          : 'border-white/[0.07] bg-[#191f2a]'
                      }`}
                    >
                      <input
                        type="radio"
                        name="import-link"
                        checked={selectedLinkKey === key}
                        onChange={() => setSelectedLinkKey(key)}
                        className="accent-[#2997d5]"
                      />
                      <span className="font-mono-num text-white/90">{link.quality}p</span>
                      <span>{link.label || link.audio || 'نسخه'}</span>
                      {link.season ? <span>فصل {link.season}</span> : null}
                      {link.episode ? <span>قسمت {link.episode}</span> : null}
                      <span dir="ltr" className="truncate text-white/40">{link.host}</span>
                    </label>
                  );
                })}
                <button
                  type="button"
                  onClick={() => selectedImportLink && void handleQueueDownload(selectedImportLink)}
                  disabled={!selectedImportLink}
                  className="inline-flex items-center gap-1.5 rounded-lg bg-emerald-500/90 px-3 py-1.5 text-[12px] font-medium text-emerald-950 hover:bg-emerald-400 disabled:opacity-50"
                >
                  <CloudDownload className="h-3.5 w-3.5" />
                  دانلود کیفیت انتخاب‌شده
                </button>
              </div>
            ) : (
              <p className="mt-2 text-[11px] text-white/50">
                لینک دانلود ۴۸۰p/۷۲۰p در این صفحه پیدا نشد.
              </p>
            )}
            {importResult.assets.length > 0 || importResult.trailers.length > 0 ? (
              <p className="mt-2 text-[10.5px] text-white/45">
                رسانه ثبت‌شده: پوستر/بنر {importResult.assets.length} • تریلر {importResult.trailers.length}
              </p>
            ) : null}
          </div>
        ) : null}
        {downloadQueue.length > 0 ? (
          <div className="mt-3 rounded-lg border border-white/[0.07] bg-[#191f2a] px-3 py-2 text-[11px] text-white/60">
            <p className="font-medium text-white/80">صف دانلود ({downloadQueue.length}) — دانلود کامل فقط با اقدام کاربر</p>
            <ul className="mt-1 space-y-0.5">
              {downloadQueue.slice(-5).reverse().map((item) => (
                <li key={item.id} className="truncate">
                  {item.title || item.titleId} • {item.quality}p {item.version} • {item.status}
                </li>
              ))}
            </ul>
          </div>
        ) : null}
        {lookupSearched ? (
          lookupResult ? (
            <div className="mt-3 flex items-center gap-3 rounded-lg border border-emerald-400/25 bg-emerald-400/[0.06] p-3">
              {lookupResult.posterPath ? (
                <img
                  src={convertFileSrc(lookupResult.posterPath)}
                  alt={lookupResult.title}
                  className="h-20 w-14 rounded object-cover"
                  onError={(event) => {
                    event.currentTarget.style.display = 'none';
                  }}
                />
              ) : null}
              <div className="min-w-0">
                <p className="text-[12.5px] font-medium text-white">
                  {lookupResult.titleFa || lookupResult.titleEn}
                  {lookupResult.year ? ` (${lookupResult.year})` : ''}
                </p>
                <p dir="ltr" className="truncate text-[11px] text-white/50">{lookupResult.titleEn}</p>
                <p className="mt-1 flex flex-wrap gap-1.5 text-[10.5px] text-white/55">
                  {lookupResult.kind === 'series' ? 'سریال' : 'فیلم'}
                  {lookupResult.isIranian ? ' • ایرانی' : ''}
                  {lookupResult.hasDub ? ' • دوبله فارسی' : ''}
                  {lookupResult.hasSub ? ' • زیرنویس فارسی' : ''}
                  {lookupResult.genres.length ? ` • ${lookupResult.genres.slice(0, 4).join('، ')}` : ''}
                </p>
              </div>
            </div>
          ) : (
            <p className="mt-2 rounded-lg border border-amber-400/25 bg-amber-400/[0.07] px-3 py-2 text-[11.5px] text-amber-100/85">
              اثری با این لینک یا نام فایل در کاتالوگ پیدا نشد.
            </p>
          )
        ) : null}
      </section>

      {/* بازیگران و عوامل */}
      <section className="rounded-xl border border-white/[0.08] bg-[#191f2a] p-4">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div className="min-w-0">
            <h3 className="flex items-center gap-2 text-[13px] font-semibold text-white">
              <Users className="h-4 w-4 text-[#2997d5]" />
              ادغام دستی بازیگران و عوامل تکرارشده
            </h3>
            <p className="mt-1 text-[11.5px] leading-6 text-white/55">
              یک شخص با نام فارسی و انگلیسی تو ثبت می‌شود. برای ادغام، رکورد اصلی (نگه‌داشته‌شده)
              و رکورد تکراری را انتخاب کنید؛ همه فیلم‌ها زیر پروفایل اصلی تجمیع می‌شوند.
            </p>
          </div>
        </div>
        <div className="mt-2 flex flex-wrap items-center gap-2">
          <input
            value={peopleQuery}
            onChange={(event) => setPeopleQuery(event.target.value)}
            placeholder="جستجوی نام بازیگر/کارگردان..."
            className="w-56 rounded-lg border border-white/[0.09] bg-[#191f2a] px-3 py-1.5 text-[12px] text-white placeholder:text-white/35 focus:border-[#2997d5] focus:outline-none"
          />
          <select
            value={keepPersonId}
            onChange={(event) => setKeepPersonId(event.target.value)}
            className="max-w-56 rounded-lg border border-white/[0.09] bg-[#191f2a] px-2 py-1.5 text-[12px] text-white focus:border-[#2997d5] focus:outline-none"
          >
            <option value="">رکورد اصلی (نگه داشته می‌شود)</option>
            {people.map((person) => (
              <option key={person.id} value={person.id}>
                {person.nameFa || person.nameEn || person.id} ({person.titlesCount})
              </option>
            ))}
          </select>
          <select
            value={mergePersonId}
            onChange={(event) => setMergePersonId(event.target.value)}
            className="max-w-56 rounded-lg border border-white/[0.09] bg-[#191f2a] px-2 py-1.5 text-[12px] text-white focus:border-[#2997d5] focus:outline-none"
          >
            <option value="">رکورد تکراری (ادغام می‌شود)</option>
            {people.map((person) => (
              <option key={person.id} value={person.id}>
                {person.nameFa || person.nameEn || person.id} ({person.titlesCount})
              </option>
            ))}
          </select>
          <button
            type="button"
            onClick={() => void handleMergePeople()}
            disabled={peopleBusy || !keepPersonId || !mergePersonId}
            className="inline-flex items-center gap-1.5 rounded-lg border border-white/[0.1] bg-white/[0.05] px-3 py-1.5 text-[12px] text-white/85 hover:bg-white/[0.09] disabled:opacity-50"
          >
            {peopleBusy ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Users className="h-3.5 w-3.5" />}
            ادغام
          </button>
        </div>
        {people.length > 0 ? (
          <p className="mt-2 text-[10.5px] text-white/35">
            {people.length} نتیجه — نام انگلیسی/فارسی و تعداد آثار در فهرست کنار نام دیده می‌شود.
          </p>
        ) : null}
      </section>

      {/* افزونه‌های اسکرپر */}
      <section className="rounded-xl border border-white/[0.08] bg-[#191f2a] p-4">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div className="min-w-0">
            <h3 className="flex items-center gap-2 text-[13px] font-semibold text-white">
              <Puzzle className="h-4 w-4 text-[#2997d5]" />
              افزونه‌های اسکرپر (افزودن دستی سایت جدید)
            </h3>
            <p className="mt-1 text-[11.5px] leading-6 text-white/55">
              اسکرپر هر وب‌سایت را به‌صورت یک فایل .py یا .yaml/.json اضافه کنید. ساختار فایل و
              همه فیلدها در راهنمای{' '}
              <span dir="ltr" className="font-mono text-white/75">
                catalog_scraper/SCRAPER_PLUGIN_GUIDE.md
              </span>{' '}
              توضیح داده شده است. افزونه‌های معتبر در ایندکس کامل بعدی، سایت آن‌ها را هم می‌خوانند.
            </p>
            {plugins?.dir ? (
              <p dir="ltr" className="mt-1 truncate font-mono text-[10.5px] text-white/35">
                {plugins.dir}
              </p>
            ) : null}
          </div>
          <button
            type="button"
            onClick={() => void handleImportPlugin()}
            disabled={pluginBusy}
            className="inline-flex items-center gap-1.5 rounded-lg border border-white/[0.1] bg-white/[0.05] px-3 py-1.5 text-[12.5px] text-white/85 hover:bg-white/[0.09] disabled:opacity-50"
          >
            {pluginBusy ? (
              <Loader2 className="h-3.5 w-3.5 animate-spin" />
            ) : (
              <Plus className="h-3.5 w-3.5" />
            )}
            افزودن افزونه
          </button>
        </div>

        {pluginError ? (
          <p className="mt-3 flex items-start gap-1.5 rounded-lg border border-rose-400/30 bg-rose-400/10 px-3 py-2 text-[12px] text-rose-100">
            <AlertCircle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
            {pluginError}
          </p>
        ) : null}

        {!plugins || plugins.plugins.length === 0 ? (
          <p className="mt-3 rounded-lg border border-dashed border-white/[0.1] px-3 py-4 text-center text-[12px] text-white/40">
            هنوز افزونه‌ای نصب نشده است.
          </p>
        ) : (
          <div className="mt-3 space-y-2">
            {plugins.plugins.map((plugin) => (
              <div
                key={plugin.file}
                className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-white/[0.07] bg-[#191f2a] px-3 py-2"
              >
                <div className="min-w-0">
                  <p className="flex flex-wrap items-center gap-2 text-[12px] font-medium text-white/90">
                    <span>{plugin.label || plugin.key || plugin.file}</span>
                    {plugin.key && (
                      <span dir="ltr" className="rounded bg-white/[0.06] px-1.5 py-0.5 font-mono text-[10.5px] text-white/55">
                        {plugin.key}
                      </span>
                    )}
                    <span
                      className={`rounded px-1.5 py-0.5 text-[10.5px] ${
                        plugin.ok
                          ? 'bg-emerald-400/10 text-emerald-300/90'
                          : 'bg-rose-400/10 text-rose-200'
                      }`}
                    >
                      {plugin.ok ? 'معتبر' : 'نامعتبر'}
                    </span>
                  </p>
                  <p dir="ltr" className="mt-0.5 truncate font-mono text-[10.5px] text-white/40">
                    {plugin.file}
                  </p>
                  {!plugin.ok && plugin.error ? (
                    <p className="mt-0.5 text-[11px] text-rose-200/90">{plugin.error}</p>
                  ) : null}
                </div>
                <button
                  type="button"
                  onClick={() => void handleDeletePlugin(plugin.file)}
                  disabled={pluginBusy}
                  title="حذف افزونه"
                  className="inline-flex items-center gap-1.5 rounded-lg border border-white/[0.08] px-2.5 py-1.5 text-[11.5px] text-white/60 hover:border-rose-400/40 hover:bg-rose-400/10 hover:text-rose-100 disabled:opacity-50"
                >
                  <Trash2 className="h-3.5 w-3.5" />
                  حذف
                </button>
              </div>
            ))}
          </div>
        )}
      </section>

      {/* کپچا */}
      {captcha ? (
        <section className="rounded-xl border border-amber-400/30 bg-amber-400/[0.06] p-4">
          <h3 className="flex items-center gap-2 text-[13px] font-semibold text-amber-100">
            <KeyRound className="h-4 w-4" />
            کد امنیتی ورود (تلاش {captcha.attempt})
          </h3>
          <p className="mt-1 text-[11.5px] leading-5 text-amber-100/70">
            موتور کاتالوگ منتظر ورود کد است. عددهای داخل تصویر را بخوانید و در کادر زیر بنویسید و «ارسال کد» را بزنید.
          </p>
          <div className="mt-2 flex flex-wrap items-center gap-3">
            {captcha.imageData ? (
              <img
                src={captcha.imageData}
                alt="تصویر کد امنیتی"
                className="h-20 rounded-md border border-white/15 bg-white object-contain px-2"
              />
            ) : (
              <span className="rounded-md border border-white/10 bg-white/5 px-3 py-4 text-[11.5px] text-white/50">
                تصویر کد امنیتی هنوز آماده نیست...
              </span>
            )}
            <input
              value={captchaCode}
              onChange={(event) =>
                setCaptchaCode(event.target.value.replace(/\D/g, '').slice(0, 6))
              }
              onKeyDown={(event) => {
                if (event.key === 'Enter') void handleCaptcha();
              }}
              inputMode="numeric"
              dir="ltr"
              autoFocus
              placeholder="کد ۵ رقمی"
              className="w-32 rounded-lg border border-white/[0.12] bg-[#191f2a] px-3 py-2 text-center font-mono-num text-[14px] tracking-widest text-white placeholder:text-[11px] placeholder:text-white/35 focus:border-[#2997d5] focus:outline-none"
            />
            <button
              type="button"
              onClick={() => void handleCaptcha()}
              disabled={captchaCode.length < 4}
              className="rounded-lg bg-amber-400/90 px-3 py-2 text-[12.5px] font-medium text-amber-950 hover:bg-amber-300 disabled:cursor-not-allowed disabled:opacity-50"
            >
              ارسال کد
            </button>
          </div>
        </section>
      ) : null}

      {/* گزارش زنده */}
      <section className="rounded-xl border border-white/[0.08] bg-[#191f2a]">
        <header className="flex items-center justify-between border-b border-white/[0.06] px-4 py-2.5">
          <h3 className="flex items-center gap-2 text-[12.5px] font-medium text-white/80">
            <Terminal className="h-3.5 w-3.5 text-[#2997d5]" />
            گزارش اجرا
            {running ? (
              <span className="inline-flex items-center gap-1 text-[11px] text-emerald-300">
                <Loader2 className="h-3 w-3 animate-spin" /> در حال اجرا
              </span>
            ) : null}
          </h3>
          <span className="text-[11px] text-white/35">{log.length} خط</span>
        </header>
        <div
          ref={logRef}
          dir="ltr"
          className="h-48 overflow-y-auto bg-black/40 px-3 py-2 font-mono text-[11.5px] leading-5 text-white/70"
        >
          {log.length === 0 ? (
            <p className="text-white/30">هنوز خروجی‌ای نیست.</p>
          ) : (
            log.map((line, index) => (
              <p key={`${index}-${line.slice(0, 12)}`} className="whitespace-pre-wrap break-all">
                {line}
              </p>
            ))
          )}
        </div>
      </section>
        </>
      ) : (
        <section className="rounded-xl border border-white/[0.08] bg-[#191f2a] p-4">
          <div className="flex flex-wrap items-start justify-between gap-3">
            <div className="min-w-0">
              <h3 className="flex items-center gap-2 text-[13px] font-semibold text-white">
                <AlertCircle className="h-4 w-4 text-rose-300" />
                خطاهای کاتالوگ
              </h3>
              <p className="mt-1 text-[11.5px] leading-6 text-white/55">
                خطاهای دریافت، پارس، TMDB، تصویر و تریلر اینجا ثبت می‌شوند. خطای موقت خودکار
                تکرار می‌شود؛ خطای دائمی تا زدن «تلاش دوباره» تکرار نمی‌شود.
              </p>
            </div>
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() => void refresh()}
                disabled={errorLoading}
                className="inline-flex items-center gap-1.5 rounded-lg border border-white/[0.1] bg-white/[0.05] px-3 py-1.5 text-[12px] text-white/85 hover:bg-white/[0.09] disabled:opacity-50"
              >
                {errorLoading ? (
                  <Loader2 className="h-3.5 w-3.5 animate-spin" />
                ) : (
                  <RefreshCw className="h-3.5 w-3.5" />
                )}
                به‌روزرسانی
              </button>
              <button
                type="button"
                onClick={() => void handleRetryErrors()}
                disabled={retrying}
                className="inline-flex items-center gap-1.5 rounded-lg bg-amber-400/90 px-3 py-1.5 text-[12px] font-medium text-amber-950 hover:bg-amber-300 disabled:opacity-50"
              >
                {retrying ? (
                  <Loader2 className="h-3.5 w-3.5 animate-spin" />
                ) : (
                  <RefreshCw className="h-3.5 w-3.5" />
                )}
                تلاش دوباره
              </button>
            </div>
          </div>

          {errorsState ? (
            <div className="mt-4 grid grid-cols-2 gap-2 sm:grid-cols-4">
              <Stat label="خطاهای باز" value={String(errorsState.open)} />
              <Stat label="موقت" value={String(errorsState.temporary)} />
              <Stat label="دائمی" value={String(errorsState.permanent)} />
              <Stat label="حل‌شده" value={String(errorsState.resolved)} />
            </div>
          ) : null}

          <div className="mt-3 flex flex-wrap items-center gap-2">
            <select
              value={errorStage}
              onChange={(event) => setErrorStage(event.target.value)}
              className="rounded-lg border border-white/[0.09] bg-[#191f2a] px-2 py-1.5 text-[12px] text-white focus:border-[#2997d5] focus:outline-none"
            >
              <option value="">همه مراحل</option>
              <option value="fetch">دریافت صفحه</option>
              <option value="parse">پارس</option>
              <option value="tmdb">TMDB</option>
              <option value="trailer">تریلر</option>
              <option value="image">تصویر</option>
            </select>
            <select
              value={errorKind}
              onChange={(event) => setErrorKind(event.target.value)}
              className="rounded-lg border border-white/[0.09] bg-[#191f2a] px-2 py-1.5 text-[12px] text-white focus:border-[#2997d5] focus:outline-none"
            >
              <option value="">همه انواع</option>
              <option value="temporary">موقت</option>
              <option value="permanent">دائمی</option>
            </select>
            {errorsState && Object.keys(errorsState.byStage || {}).length > 0 ? (
              <span className="text-[11px] text-white/40">
                {Object.entries(errorsState.byStage)
                  .map(([stage, count]) => `${stageLabel(stage)}: ${count}`)
                  .join(' • ')}
              </span>
            ) : null}
          </div>

          {error ? (
            <p className="mt-3 flex items-start gap-1.5 rounded-lg border border-rose-400/30 bg-rose-400/10 px-3 py-2 text-[12px] text-rose-100">
              <AlertCircle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
              {error}
            </p>
          ) : null}
          {notice ? (
            <p className="mt-3 flex items-start gap-1.5 rounded-lg border border-emerald-400/30 bg-emerald-400/10 px-3 py-2 text-[12px] text-emerald-100">
              <CheckCircle2 className="mt-0.5 h-3.5 w-3.5 shrink-0" />
              {notice}
            </p>
          ) : null}

          {!errorsState || errorsState.items.length === 0 ? (
            <p className="mt-4 rounded-lg border border-dashed border-white/[0.1] px-3 py-6 text-center text-[12px] text-white/40">
              {errorLoading ? 'در حال خواندن خطاها...' : 'خطای بازی ثبت نشده است.'}
            </p>
          ) : (
            <div className="mt-3 space-y-2">
              {errorsState.items.map((item) => (
                <article
                  key={item.id}
                  className="rounded-lg border border-white/[0.07] bg-[#191f2a] px-3 py-2"
                >
                  <div className="flex flex-wrap items-center gap-2 text-[11.5px]">
                    <span
                      className={`rounded px-1.5 py-0.5 text-[10.5px] ${
                        item.kind === 'permanent'
                          ? 'bg-rose-400/15 text-rose-200'
                          : 'bg-amber-400/15 text-amber-100'
                      }`}
                    >
                      {item.kind === 'permanent' ? 'دائمی' : 'موقت'}
                    </span>
                    <span className="rounded bg-white/[0.06] px-1.5 py-0.5 text-[10.5px] text-white/60">
                      {stageLabel(item.stage)}
                    </span>
                    {item.site ? (
                      <span className="text-white/45">{siteLabel(item.site)}</span>
                    ) : null}
                    {item.titleName ? (
                      <span className="font-medium text-white/85">{item.titleName}</span>
                    ) : null}
                    <span className="text-white/35">تلاش {item.attempts}</span>
                  </div>
                  <p className="mt-1 break-all text-[11.5px] text-white/65">{item.message}</p>
                  {item.url ? (
                    <p dir="ltr" className="mt-1 truncate font-mono text-[10.5px] text-white/35">
                      {item.url}
                    </p>
                  ) : null}
                </article>
              ))}
            </div>
          )}
        </section>
      )}

      {detailLoading || detail || detailError ? (
        <CatalogDetailModal
          detail={detail}
          loading={detailLoading}
          error={detailError}
          onClose={closeDetail}
        />
      ) : null}
    </div>
  );
}

function CatalogDetailModal({
  detail,
  loading,
  error,
  onClose,
}: {
  detail: F2mItemDetail | null;
  loading: boolean;
  error: string | null;
  onClose: () => void;
}) {
  useEffect(() => {
    const handler = (event: KeyboardEvent) => {
      if (event.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', handler);
    return () => window.removeEventListener('keydown', handler);
  }, [onClose]);

  const backdrop =
    (detail?.backdropPath ? convertFileSrc(detail.backdropPath) : '') ||
    (detail?.posterPath ? convertFileSrc(detail.posterPath) : '') ||
    detail?.posterUrl ||
    '';
  const trailer =
    detail?.trailerPath && detail.trailerPath.trim() ? convertFileSrc(detail.trailerPath) : '';

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-3 backdrop-blur-sm"
      onClick={onClose}
    >
      <div
        onClick={(event) => event.stopPropagation()}
        className="flex max-h-[92vh] w-full max-w-4xl flex-col overflow-hidden rounded-2xl border border-white/[0.12] bg-[#191f2a] shadow-2xl"
      >
        <div className="flex items-center justify-between border-b border-white/[0.08] px-4 py-2.5">
          <p className="text-[13px] font-semibold text-white">
            {detail?.title || (loading ? 'در حال خواندن اطلاعات...' : 'اطلاعات اثر')}
          </p>
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg border border-white/[0.1] bg-white/[0.05] p-1.5 text-white/70 hover:bg-white/[0.1] hover:text-white"
            title="بستن"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="overflow-y-auto">
          {loading ? (
            <div className="flex items-center justify-center gap-2 px-4 py-16 text-[13px] text-white/60">
              <Loader2 className="h-4 w-4 animate-spin text-[#2997d5]" /> در حال خواندن اطلاعات اثر...
            </div>
          ) : error ? (
            <p className="m-4 flex items-start gap-1.5 rounded-lg border border-rose-400/30 bg-rose-400/10 px-3 py-2 text-[12px] text-rose-100">
              <AlertCircle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
              {error}
            </p>
          ) : detail ? (
            <div>
              <div className="relative h-44 w-full overflow-hidden bg-black/50 sm:h-56">
                {backdrop ? (
                  <img src={backdrop} alt={detail.title} className="h-full w-full object-cover opacity-70" />
                ) : null}
                <div className="absolute inset-0 bg-gradient-to-t from-[#191f2a] via-[#191f2a]/50 to-transparent" />
                <div className="absolute right-4 bottom-3 left-4 flex items-end gap-3">
                  <div className="hidden w-24 shrink-0 overflow-hidden rounded-lg border border-white/15 bg-black/40 shadow-lg sm:block">
                    <div className="aspect-[2/3] w-full">
                      <CatalogImage path={detail.posterPath} url={detail.posterUrl} alt={detail.title} />
                    </div>
                  </div>
                  <div className="min-w-0 flex-1">
                    <p className="truncate text-[16px] font-bold text-white">{detail.title || 'بدون عنوان'}</p>
                    {detail.originalTitle && detail.originalTitle !== detail.title ? (
                      <p dir="ltr" className="truncate text-left text-[12px] text-white/60">
                        {detail.originalTitle}
                      </p>
                    ) : null}
                    <div className="mt-1.5 flex flex-wrap items-center gap-1.5 text-[10.5px]">
                      <span className="rounded bg-[#2997d5]/80 px-1.5 py-0.5 text-white">
                        {siteLabel(detail.site)}
                      </span>
                      {detail.year ? (
                        <span className="rounded bg-black/55 px-1.5 py-0.5 text-white/85">{detail.year}</span>
                      ) : null}
                      <span className="rounded bg-black/55 px-1.5 py-0.5 text-white/85">
                        {detail.kind === 'series' ? 'سریال' : 'فیلم'}
                      </span>
                      {detail.imdbRating ? (
                        <span className="rounded bg-black/55 px-1.5 py-0.5 text-amber-300">
                          ⭐ {detail.imdbRating}
                        </span>
                      ) : null}
                      {detail.isAnime ? (
                        <span className="rounded bg-fuchsia-500/25 px-1.5 py-0.5 text-fuchsia-100">انیمه</span>
                      ) : detail.isAnimation ? (
                        <span className="rounded bg-sky-500/25 px-1.5 py-0.5 text-sky-100">انیمیشن</span>
                      ) : null}
                      {detail.hasDub ? (
                        <span className="rounded bg-emerald-500/25 px-1.5 py-0.5 text-emerald-100">دوبله فارسی</span>
                      ) : null}
                      {detail.hasSub ? (
                        <span className="rounded bg-amber-500/25 px-1.5 py-0.5 text-amber-100">زیرنویس فارسی</span>
                      ) : null}
                    </div>
                  </div>
                </div>
              </div>

              <div className="space-y-3 p-4">
                {trailer ? (
                  <div className="overflow-hidden rounded-xl border border-white/[0.08] bg-black/60">
                    <video
                      key={trailer}
                      src={trailer}
                      controls
                      preload="metadata"
                      poster={detail.posterPath ? convertFileSrc(detail.posterPath) : undefined}
                      className="max-h-72 w-full bg-black"
                    />
                  </div>
                ) : null}

                {detail.synopsis ? (
                  <div>
                    <p className="mb-1 text-[12px] font-semibold text-white/85">خلاصه داستان</p>
                    <p className="text-[12px] leading-6 text-white/65">{detail.synopsis}</p>
                  </div>
                ) : null}

                <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                  <DetailRow label="ژانرها" values={detail.genres} />
                  <DetailRow label="کشور سازنده" values={detail.countries} />
                  <DetailRow label="کارگردان" values={detail.directors} />
                  <DetailRow label="نویسنده" values={detail.writers} />
                  <DetailRow label="زبان" values={[...detail.languages, ...detail.audioLangs]} />
                  <DetailRow label="زیرنویس" values={detail.subtitleLangs} />
                  <DetailRow label="بازیگران" values={detail.cast} wide />
                </div>

                <div className="flex flex-wrap items-center justify-between gap-2 border-t border-white/[0.08] pt-3 text-[11.5px] text-white/45">
                  <span>
                    {detail.linksCount ? `${detail.linksCount} لینک دانلود ثبت شده` : 'لینک دانلود ثبت نشده'}
                  </span>
                  <div className="flex items-center gap-2">
                    {detail.sourceUrl ? (
                      <button
                        type="button"
                        onClick={() => void openExternalUrl(detail.sourceUrl)}
                        className="inline-flex items-center gap-1.5 rounded-lg border border-[#2997d5]/40 bg-[#2997d5]/15 px-3 py-1.5 text-[11.5px] text-[#a8d4ff] hover:bg-[#2997d5]/25"
                      >
                        <ExternalLink className="h-3.5 w-3.5" />
                        باز کردن صفحه منبع در مرورگر
                      </button>
                    ) : null}
                    <button
                      type="button"
                      onClick={onClose}
                      className="rounded-lg border border-white/[0.1] bg-white/[0.05] px-3 py-1.5 text-[11.5px] text-white/80 hover:bg-white/[0.1]"
                    >
                      بستن
                    </button>
                  </div>
                </div>
              </div>
            </div>
          ) : null}
        </div>
      </div>
    </div>
  );
}

function DetailRow({
  label,
  values,
  wide = false,
}: {
  label: string;
  values: string[];
  wide?: boolean;
}) {
  const clean = Array.from(new Set(values.map((value) => value.trim()).filter(Boolean)));
  if (clean.length === 0) return null;
  return (
    <div className={`rounded-lg border border-white/[0.07] bg-[#191f2a] px-3 py-2 ${wide ? 'sm:col-span-2' : ''}`}>
      <p className="text-[11px] text-white/40">{label}</p>
      <p className="mt-0.5 text-[12px] leading-6 text-white/80">{clean.join('، ')}</p>
    </div>
  );
}

function CatalogImage({
  path,
  url,
  alt,
}: {
  path?: string | null;
  url?: string | null;
  alt: string;
}) {
  const [stage, setStage] = useState<'primary' | 'fallback' | 'failed'>('primary');
  const primary = path ? convertFileSrc(path) : '';
  const source = stage === 'primary' ? primary : stage === 'fallback' && url ? url : '';
  if (!source) {
    return (
      <div className="flex h-full w-full items-center justify-center text-white/25">
        <Film className="h-7 w-7" />
      </div>
    );
  }
  return (
    <img
      src={source}
      alt={alt}
      loading="lazy"
      className="h-full w-full object-cover"
      onError={() => {
        if (stage === 'primary' && url && url !== primary) setStage('fallback');
        else setStage('failed');
      }}
    />
  );
}

function SourceStatus({
  title,
  complete,
  incomplete,
  errors,
}: {
  title: string;
  complete: number;
  incomplete: number;
  errors: number;
}) {
  return (
    <div className="rounded-lg border border-white/[0.07] bg-[#191f2a] px-3 py-2">
      <p className="text-[11.5px] font-medium text-white/80">{title}</p>
      <p className="mt-1 flex flex-wrap gap-x-3 gap-y-0.5 text-[11px] text-white/50">
        <span>کامل: <b className="font-mono-num text-emerald-300/90">{complete}</b></span>
        <span>ناقص: <b className="font-mono-num text-amber-300/90">{incomplete}</b></span>
        <span>خطا: <b className="font-mono-num text-rose-300/90">{errors}</b></span>
      </p>
    </div>
  );
}

function Stat({ label, value }: { label: string; value: string }) {
  return (
    <div className="rounded-lg border border-white/[0.07] bg-[#191f2a] px-3 py-2">
      <p className="text-[11px] text-white/40">{label}</p>
      <p className="font-mono-num mt-0.5 text-[13px] text-white">{value}</p>
    </div>
  );
}

function QueueCard({
  title,
  parsed,
  pending,
  duplicate,
  failed,
  active,
}: {
  title: string;
  parsed: number;
  pending: number;
  duplicate: number;
  failed: number;
  active?: boolean;
}) {
  return (
    <div
      className={`rounded-lg border px-3 py-2 ${
        active ? 'border-[#2997d5]/50 bg-[#2997d5]/[0.08]' : 'border-white/[0.07] bg-[#191f2a]'
      }`}
    >
      <p className="flex items-center gap-1.5 text-[12px] font-medium text-white/85">
        <Layers className="h-3.5 w-3.5 text-[#2997d5]" />
        {title}
        {active ? <span className="text-[10.5px] text-[#8ec5ff]">در حال پردازش</span> : null}
      </p>
      <p className="mt-1 flex flex-wrap gap-x-3 gap-y-0.5 text-[11px] text-white/50">
        <span>ثبت‌شده: <b className="font-mono-num text-white/85">{parsed}</b></span>
        <span>در صف: <b className="font-mono-num text-white/85">{pending}</b></span>
        <span>تکراری: <b className="font-mono-num text-white/85">{duplicate}</b></span>
        <span>خطا: <b className="font-mono-num text-white/85">{failed}</b></span>
      </p>
    </div>
  );
}
