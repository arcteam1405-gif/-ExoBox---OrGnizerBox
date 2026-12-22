import { useEffect, useState } from 'react';
import {
  CheckCircle2,
  ClipboardCopy,
  Download,
  ExternalLink,
  Globe2,
  Loader2,
  Play,
  Puzzle,
  RefreshCw,
  ShieldCheck,
  Square,
  Trash2,
  Upload,
  X,
  XCircle,
  Youtube,
} from 'lucide-react';
import type { MediaItem } from '../types/media';
import type {
  BridgeStatus,
  ExtensionCapture,
  ExtractorScript,
  ProxySettingsView,
  ProxyStatus,
  YtDlpStatus,
} from '../lib/desktop/types';
import {
  deleteExtensionCapture,
  deleteExtractorScript,
  downloadProxyCore,
  downloadYtDlp,
  getExtensionBridgeStatus,
  getProxySettings,
  getProxyStatus,
  getYtDlpStatus,
  listExtensionCaptures,
  listExtractorScripts,
  markExtensionCaptureConsumed,
  restartExtensionBridge,
  saveExtensionPort,
  saveExtractorScript,
  saveProxySettings,
  startProxy,
  stopProxy,
} from '../lib/desktop/api';
import { isDesktop, listenDesktopEvent } from '../lib/desktop/tauri';

interface NetworkToolsModalProps {
  isOpen: boolean;
  onClose: () => void;
  onAddItem: (item: MediaItem) => void;
}

type TabKey = 'proxy' | 'extension';

const SAMPLE_SCRIPT = `{
  "name": "نمونه سایت",
  "urlPattern": "example.com/movie/",
  "version": "1",
  "fields": {
    "title": { "selector": "h1.movie-title", "attr": "text" },
    "year": { "selector": ".year", "attr": "text" },
    "poster": { "selector": "img.poster", "attr": "src" },
    "overview": { "selector": ".storyline", "attr": "text" }
  },
  "downloads": [
    { "selector": "a.download-link", "attr": "href", "labelAttr": "text" }
  ]
}`;

function asString(value: unknown): string {
  return typeof value === 'string' ? value : '';
}

function captureDownloads(payload: Record<string, unknown>): string[] {
  const raw = Array.isArray(payload.downloads) ? payload.downloads : [];
  return raw
    .map((entry) => {
      if (typeof entry === 'string') return entry;
      if (entry && typeof entry === 'object') {
        return asString((entry as Record<string, unknown>).url);
      }
      return '';
    })
    .filter((url) => /^https?:\/\//i.test(url));
}

export function NetworkToolsModal({
  isOpen,
  onClose,
  onAddItem,
}: NetworkToolsModalProps) {
  const [tab, setTab] = useState<TabKey>('proxy');
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const [proxySettings, setProxySettings] = useState<ProxySettingsView>({
    vlessUri: '',
    enabled: false,
    httpPort: 10809,
    socksPort: 10808,
    corePath: '',
  });
  const [proxyStatus, setProxyStatus] = useState<ProxyStatus | null>(null);
  const [ytdlp, setYtdlp] = useState<YtDlpStatus | null>(null);

  const [bridge, setBridge] = useState<BridgeStatus | null>(null);
  const [scripts, setScripts] = useState<ExtractorScript[]>([]);
  const [captures, setCaptures] = useState<ExtensionCapture[]>([]);
  const [scriptDraft, setScriptDraft] = useState('');
  const [bridgePort, setBridgePort] = useState('47823');
  const [copied, setCopied] = useState<string | null>(null);

  const refreshAll = async () => {
    if (!isDesktop()) return;
    try {
      const [settings, status, tool, bridgeStatus, scriptList, captureList] =
        await Promise.all([
          getProxySettings(),
          getProxyStatus(),
          getYtDlpStatus(),
          getExtensionBridgeStatus(),
          listExtractorScripts(),
          listExtensionCaptures(30),
        ]);
      if (settings) setProxySettings(settings);
      setProxyStatus(status);
      setYtdlp(tool);
      setBridge(bridgeStatus);
      if (bridgeStatus) setBridgePort(String(bridgeStatus.port));
      setScripts(scriptList);
      setCaptures(captureList);
    } catch (error) {
      setErrorMsg(error instanceof Error ? error.message : String(error));
    }
  };

  useEffect(() => {
    if (!isOpen) return;
    setNotice(null);
    setErrorMsg(null);
    setScriptDraft('');
    void refreshAll();
  }, [isOpen]);

  // داده تازه از افزونه بدون بستن پنجره هم دیده شود.
  useEffect(() => {
    if (!isOpen || !isDesktop()) return;
    let unlisten: (() => void) | undefined;
    void listenDesktopEvent<unknown>('extension-capture', () => {
      void listExtensionCaptures(30).then(setCaptures).catch(() => undefined);
      void getExtensionBridgeStatus().then(setBridge).catch(() => undefined);
    }).then((stop) => {
      unlisten = stop;
    });
    return () => unlisten?.();
  }, [isOpen]);

  const run = async (action: () => Promise<unknown>, success?: string) => {
    setBusy(true);
    setErrorMsg(null);
    setNotice(null);
    try {
      await action();
      if (success) setNotice(success);
      await refreshAll();
    } catch (error) {
      setErrorMsg(error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(false);
    }
  };

  const handleCopy = async (label: string, value: string) => {
    try {
      await navigator.clipboard.writeText(value);
      setCopied(label);
      setTimeout(() => setCopied(null), 1600);
    } catch {
      setErrorMsg('کپی در کلیپ‌بورد ناموفق بود.');
    }
  };

  const handleImportScript = async () => {
    const raw = scriptDraft.trim();
    if (!raw) {
      setErrorMsg('متن اسکریپت خالی است.');
      return;
    }
    try {
      const parsed: unknown = JSON.parse(raw);
      if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
        throw new Error('اسکریپت باید یک آبجکت JSON باشد.');
      }
      await run(async () => {
        await saveExtractorScript(parsed as Record<string, unknown>);
      }, 'اسکریپت ذخیره شد و افزونه از همین برنامه آن را می‌خواند.');
      setScriptDraft('');
    } catch (error) {
      setErrorMsg(error instanceof Error ? error.message : 'JSON نامعتبر است.');
    }
  };

  const handleAddCapture = async (capture: ExtensionCapture) => {
    const payload = capture.payload ?? {};
    const title = asString(payload.title) || capture.title || 'بدون عنوان';
    const yearRaw = payload.year;
    const year =
      typeof yearRaw === 'number'
        ? yearRaw
        : Number.parseInt(asString(yearRaw), 10) || null;
    const kind = asString(payload.mediaType).includes('series') ? 'series' : 'movie';
    const downloads = captureDownloads(payload);
    const posterUrl = asString(payload.posterUrl) || asString(payload.poster);

    const item: MediaItem = {
      id: `ext-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
      mediaType: kind === 'series' ? 'series' : 'movie',
      animationFormat: undefined,
      title,
      originalTitle: asString(payload.originalTitle) || title,
      year,
      rating: typeof payload.rating === 'number' ? payload.rating : 0,
      runtime: null,
      seasonsCount: null,
      episodesCount: null,
      director: asString(payload.director),
      cast: [],
      genres: [],
      countries: [],
      overview: asString(payload.overview),
      posterUrl,
      trailerUrl: asString(payload.trailerUrl),
      sourceHtmlName: capture.pageUrl,
      notes:
        downloads.length > 0
          ? `لینک‌های استخراج‌شده توسط افزونه:\n${downloads.join('\n')}`
          : 'داده استخراج‌شده توسط افزونه مرورگر',
      organizationStatus: 'unassigned',
      customOrder: 0,
      createdAt: Date.now(),
    };

    onAddItem(item);
    try {
      await markExtensionCaptureConsumed(capture.id);
      setNotice(`«${title}» به کتابخانه اضافه شد.`);
      setCaptures(await listExtensionCaptures(30));
    } catch (error) {
      setErrorMsg(error instanceof Error ? error.message : String(error));
    }
  };

  if (!isOpen) return null;

  return (
    <div className="fixed inset-0 z-[80] flex items-center justify-center bg-black/65 p-4">
      <div className="flex h-[min(86vh,760px)] w-full max-w-4xl flex-col overflow-hidden rounded-2xl border border-white/[0.1] bg-[#12141a] shadow-2xl">
        <div className="flex items-start justify-between gap-3 border-b border-white/[0.08] bg-[#151820] px-4 py-3">
          <div>
            <h2 className="flex items-center gap-2 text-[14px] font-semibold text-white">
              <Globe2 className="h-4 w-4 text-[#0a84ff]" />
              شبکه، تریلر و افزونه مرورگر
            </h2>
            <p className="mt-0.5 text-[11.5px] text-white/45">
              پروکسی VLESS، TMDb، دانلود تریلر یوتیوب و پل دریافت داده از افزونه — همه
              محلی و مخفی.
            </p>
          </div>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => void refreshAll()}
              className="rounded-lg border border-white/[0.1] bg-white/[0.05] p-1.5 text-white/70 hover:text-white"
              title="به‌روزرسانی وضعیت"
            >
              <RefreshCw className={`h-4 w-4 ${busy ? 'animate-spin' : ''}`} />
            </button>
            <button
              type="button"
              onClick={onClose}
              className="rounded-lg p-1.5 text-white/50 hover:text-white"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>

        <div className="flex gap-1 border-b border-white/[0.07] bg-[#101217] px-3 pt-2">
          {[
            { key: 'proxy' as const, label: 'پروکسی و تریلر', icon: ShieldCheck },
            { key: 'extension' as const, label: 'افزونه و اسکریپت سایت', icon: Puzzle },
          ].map((entry) => {
            const Icon = entry.icon;
            return (
              <button
                key={entry.key}
                type="button"
                onClick={() => setTab(entry.key)}
                className={`inline-flex items-center gap-1.5 rounded-t-lg px-3 py-2 text-[12px] transition-colors ${
                  tab === entry.key
                    ? 'bg-[#12141a] text-white font-medium border border-white/[0.08] border-b-transparent'
                    : 'text-white/55 hover:text-white'
                }`}
              >
                <Icon className="h-3.5 w-3.5" />
                {entry.label}
              </button>
            );
          })}
        </div>

        {(errorMsg || notice) && (
          <div
            className={`px-4 py-2 text-[11.5px] leading-relaxed ${
              errorMsg
                ? 'bg-rose-500/10 text-rose-200 border-b border-rose-500/20'
                : 'bg-emerald-500/10 text-emerald-200 border-b border-emerald-500/20'
            }`}
          >
            {errorMsg || notice}
          </div>
        )}

        <div className="flex-1 overflow-y-auto p-4 space-y-4">
          {!isDesktop() ? (
            <div className="rounded-xl border border-white/[0.08] bg-[#101217] p-6 text-center text-[12.5px] text-white/60">
              این بخش فقط در نسخه دسکتاپ در دسترس است.
            </div>
          ) : tab === 'proxy' ? (
            <>
              <section className="rounded-xl border border-white/[0.08] bg-[#101217] p-4 space-y-3">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <h3 className="flex items-center gap-2 text-[12.5px] font-semibold text-white">
                    <ShieldCheck className="h-4 w-4 text-[#0a84ff]" />
                    موتور پروکسی محلی VLESS
                  </h3>
                  <span
                    className={`inline-flex items-center gap-1 rounded-md px-2 py-1 text-[11px] ${
                      proxyStatus?.running
                        ? 'bg-emerald-500/15 text-emerald-300'
                        : 'bg-white/[0.06] text-white/60'
                    }`}
                  >
                    <span
                      className={`h-1.5 w-1.5 rounded-full ${
                        proxyStatus?.running ? 'bg-emerald-400' : 'bg-white/40'
                      }`}
                    />
                    {proxyStatus?.running ? 'در حال اجرا' : 'غیرفعال'}
                  </span>
                </div>

                <label className="block text-[11px] text-white/55">
                  کانفیگ VLESS (vless://...)
                </label>
                <textarea
                  dir="ltr"
                  value={proxySettings.vlessUri}
                  onChange={(event) =>
                    setProxySettings({ ...proxySettings, vlessUri: event.target.value })
                  }
                  rows={4}
                  spellCheck={false}
                  className="font-latin w-full resize-none rounded-lg border border-white/[0.1] bg-[#0b0c0f] p-2 text-[11.5px] text-white/85 focus:border-[#0a84ff] focus:outline-none"
                  placeholder="vless://uuid@host:port?security=tls&type=xhttp&path=/..."
                />

                <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
                  <label className="text-[11px] text-white/50">
                    پورت HTTP
                    <input
                      type="number"
                      dir="ltr"
                      value={proxySettings.httpPort}
                      onChange={(event) =>
                        setProxySettings({
                          ...proxySettings,
                          httpPort: Number(event.target.value) || 0,
                        })
                      }
                      className="font-mono-num mt-1 w-full rounded-lg border border-white/[0.1] bg-[#0b0c0f] px-2 py-1.5 text-[12px] text-white"
                    />
                  </label>
                  <label className="text-[11px] text-white/50">
                    پورت SOCKS5
                    <input
                      type="number"
                      dir="ltr"
                      value={proxySettings.socksPort}
                      onChange={(event) =>
                        setProxySettings({
                          ...proxySettings,
                          socksPort: Number(event.target.value) || 0,
                        })
                      }
                      className="font-mono-num mt-1 w-full rounded-lg border border-white/[0.1] bg-[#0b0c0f] px-2 py-1.5 text-[12px] text-white"
                    />
                  </label>
                  <label className="col-span-2 text-[11px] text-white/50">
                    مسیر xray.exe (اختیاری)
                    <input
                      dir="ltr"
                      value={proxySettings.corePath}
                      onChange={(event) =>
                        setProxySettings({ ...proxySettings, corePath: event.target.value })
                      }
                      className="font-latin mt-1 w-full rounded-lg border border-white/[0.1] bg-[#0b0c0f] px-2 py-1.5 text-[12px] text-white"
                      placeholder="app_data\bin\xray.exe"
                    />
                  </label>
                </div>

                <label className="flex items-center gap-2 text-[11.5px] text-white/65">
                  <input
                    type="checkbox"
                    checked={proxySettings.enabled}
                    onChange={(event) =>
                      setProxySettings({ ...proxySettings, enabled: event.target.checked })
                    }
                    className="accent-[#0a84ff]"
                  />
                  اجرای خودکار پروکسی هنگام باز شدن برنامه
                </label>

                <div className="flex flex-wrap items-center gap-2">
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() =>
                      void run(async () => {
                        const status = await saveProxySettings(proxySettings);
                        setProxyStatus(status);
                        if (proxySettings.enabled && !status.running) {
                          setProxyStatus(await startProxy());
                        }
                      }, 'تنظیمات پروکسی ذخیره و موتور محلی اجرا شد.')
                    }
                    className="rounded-lg bg-[#0a84ff] px-3 py-1.5 text-[12px] font-medium text-white hover:bg-[#2492ff] disabled:opacity-50"
                  >
                    ذخیره تنظیمات
                  </button>
                  {proxyStatus?.running ? (
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => void run(async () => setProxyStatus(await stopProxy()), 'پروکسی متوقف شد.')}
                      className="inline-flex items-center gap-1.5 rounded-lg border border-rose-500/30 bg-rose-500/10 px-3 py-1.5 text-[12px] text-rose-200 hover:bg-rose-500/20 disabled:opacity-50"
                    >
                      <Square className="h-3.5 w-3.5" />
                      توقف پروکسی
                    </button>
                  ) : (
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => void run(async () => setProxyStatus(await startProxy()), 'پروکسی روی 127.0.0.1 فعال شد.')}
                      className="inline-flex items-center gap-1.5 rounded-lg border border-emerald-500/30 bg-emerald-500/10 px-3 py-1.5 text-[12px] text-emerald-200 hover:bg-emerald-500/20 disabled:opacity-50"
                    >
                      <Play className="h-3.5 w-3.5 fill-current" />
                      اجرای پروکسی
                    </button>
                  )}
                  {!proxyStatus?.coreAvailable ? (
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() =>
                        void run(async () => setProxyStatus(await downloadProxyCore()), 'هسته Xray دانلود و نصب شد.')
                      }
                      className="inline-flex items-center gap-1.5 rounded-lg border border-white/[0.12] bg-white/[0.05] px-3 py-1.5 text-[12px] text-white/85 hover:bg-white/[0.1] disabled:opacity-50"
                    >
                      {busy ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Download className="h-3.5 w-3.5" />}
                      دانلود هسته Xray
                    </button>
                  ) : null}
                </div>

                <div className="rounded-lg border border-white/[0.06] bg-[#0b0c0f] px-3 py-2 text-[11px] leading-relaxed text-white/55 space-y-1">
                  <p>{proxyStatus?.message || 'وضعیت پروکسی بارگذاری نشده است.'}</p>
                  {proxyStatus?.corePath ? (
                    <p dir="ltr" className="font-latin truncate text-white/40">
                      core: {proxyStatus.corePath}
                    </p>
                  ) : null}
                  {proxyStatus?.lastError ? (
                    <p className="text-rose-300">{proxyStatus.lastError}</p>
                  ) : null}
                  <p>
                    در صورت فعال بودن، جستجوی TMDb، دریافت پوستر و دانلود تریلر yt-dlp
                    خودکار از همین پروکسی عبور می‌کنند.
                  </p>
                </div>
              </section>

              <section className="rounded-xl border border-white/[0.08] bg-[#101217] p-4 space-y-3">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <h3 className="flex items-center gap-2 text-[12.5px] font-semibold text-white">
                    <Youtube className="h-4 w-4 text-rose-400" />
                    دانلود تریلر یوتیوب (yt-dlp)
                  </h3>
                  <span
                    className={`inline-flex items-center gap-1 rounded-md px-2 py-1 text-[11px] ${
                      ytdlp?.available
                        ? 'bg-emerald-500/15 text-emerald-300'
                        : 'bg-amber-500/15 text-amber-200'
                    }`}
                  >
                    {ytdlp?.available ? (
                      <CheckCircle2 className="h-3.5 w-3.5" />
                    ) : (
                      <XCircle className="h-3.5 w-3.5" />
                    )}
                    {ytdlp?.available ? `آماده ${ytdlp.version ?? ''}` : 'نصب نشده'}
                  </span>
                </div>
                <p className="text-[11.5px] leading-relaxed text-white/55">
                  تریلر به‌صورت <span className="font-latin">trailer.mp4</span> داخل پوشه
                  همان فیلم ذخیره می‌شود. برای یوتیوب به ffmpeg نیاز نیست؛ بهترین فرمت
                  mp4 انتخاب می‌شود.
                </p>
                <div className="flex flex-wrap items-center gap-2">
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() =>
                      void run(async () => setYtdlp(await downloadYtDlp()), 'yt-dlp نصب شد.')
                    }
                    className="inline-flex items-center gap-1.5 rounded-lg border border-[#0a84ff]/40 bg-[#0a84ff]/15 px-3 py-1.5 text-[12px] text-white hover:bg-[#0a84ff]/25 disabled:opacity-50"
                  >
                    {busy ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Download className="h-3.5 w-3.5" />}
                    {ytdlp?.available ? 'به‌روزرسانی yt-dlp' : 'دانلود yt-dlp'}
                  </button>
                  {ytdlp?.path ? (
                    <span dir="ltr" className="font-latin truncate text-[11px] text-white/35">
                      {ytdlp.path}
                    </span>
                  ) : null}
                </div>
                <p className="text-[11px] text-white/40">
                  {ytdlp?.proxyRunning
                    ? `دانلود از طریق پروکسی ${ytdlp.httpProxy} انجام می‌شود.`
                    : 'پروکسی فعال نیست؛ دانلود مستقیم انجام می‌شود.'}
                </p>
              </section>
            </>
          ) : (
            <>
              <section className="rounded-xl border border-white/[0.08] bg-[#101217] p-4 space-y-3">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <h3 className="flex items-center gap-2 text-[12.5px] font-semibold text-white">
                    <Puzzle className="h-4 w-4 text-[#0a84ff]" />
                    پل افزونه مرورگر
                  </h3>
                  <span
                    className={`inline-flex items-center gap-1 rounded-md px-2 py-1 text-[11px] ${
                      bridge?.running
                        ? 'bg-emerald-500/15 text-emerald-300'
                        : 'bg-rose-500/15 text-rose-200'
                    }`}
                  >
                    {bridge?.running ? 'فعال' : 'غیرفعال'}
                  </span>
                </div>

                <div className="grid gap-2 sm:grid-cols-2">
                  <div className="rounded-lg border border-white/[0.07] bg-[#0b0c0f] p-2.5">
                    <p className="text-[10.5px] text-white/40">آدرس پل</p>
                    <div className="mt-1 flex items-center gap-1.5">
                      <code dir="ltr" className="font-latin flex-1 truncate text-[11.5px] text-white/85">
                        {bridge?.endpoint || '—'}
                      </code>
                      <button
                        type="button"
                        onClick={() => void handleCopy('endpoint', bridge?.endpoint || '')}
                        className="text-white/45 hover:text-white"
                      >
                        <ClipboardCopy className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  </div>
                  <div className="rounded-lg border border-white/[0.07] bg-[#0b0c0f] p-2.5">
                    <p className="text-[10.5px] text-white/40">توکن افزونه</p>
                    <div className="mt-1 flex items-center gap-1.5">
                      <code dir="ltr" className="font-latin flex-1 truncate text-[11.5px] text-white/85">
                        {bridge?.token || '—'}
                      </code>
                      <button
                        type="button"
                        onClick={() => void handleCopy('token', bridge?.token || '')}
                        className="text-white/45 hover:text-white"
                      >
                        <ClipboardCopy className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  </div>
                </div>
                {copied ? (
                  <p className="text-[11px] text-emerald-300">در کلیپ‌بورد کپی شد.</p>
                ) : null}

                <div className="flex flex-wrap items-end gap-2">
                  <label className="text-[11px] text-white/50">
                    پورت پل
                    <input
                      type="number"
                      dir="ltr"
                      value={bridgePort}
                      onChange={(event) => setBridgePort(event.target.value)}
                      className="font-mono-num mt-1 w-28 rounded-lg border border-white/[0.1] bg-[#0b0c0f] px-2 py-1.5 text-[12px] text-white"
                    />
                  </label>
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() =>
                      void run(async () => {
                        const status = await saveExtensionPort(Number(bridgePort) || 47823);
                        setBridge(status);
                        setBridgePort(String(status.port));
                      }, 'پورت پل ذخیره و سرور دوباره اجرا شد.')
                    }
                    className="rounded-lg bg-[#0a84ff] px-3 py-1.5 text-[12px] font-medium text-white hover:bg-[#2492ff] disabled:opacity-50"
                  >
                    ذخیره پورت
                  </button>
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() =>
                      void run(async () => setBridge(await restartExtensionBridge()), 'پل افزونه دوباره راه‌اندازی شد.')
                    }
                    className="inline-flex items-center gap-1.5 rounded-lg border border-white/[0.12] bg-white/[0.05] px-3 py-1.5 text-[12px] text-white/85 hover:bg-white/[0.1] disabled:opacity-50"
                  >
                    <RefreshCw className={`h-3.5 w-3.5 ${busy ? 'animate-spin' : ''}`} />
                    راه‌اندازی مجدد
                  </button>
                </div>

                <div className="rounded-lg border border-white/[0.06] bg-[#0b0c0f] px-3 py-2 text-[11px] leading-relaxed text-white/50">
                  <p>
                    ۱) پوشه <code dir="ltr" className="font-latin">extension/</code> را در
                    Chrome/Edge با «Load unpacked» نصب کنید.
                  </p>
                  <p>۲) در تنظیمات افزونه، آدرس پل و توکن بالا را وارد کنید.</p>
                  <p>
                    ۳) HTML صفحه را ذخیره کنید و به هوش مصنوعی بدهید تا اسکریپت استخراج
                    بسازد؛ سپس همان JSON را اینجا یا در افزونه وارد کنید.
                  </p>
                  <p>۴) با بازدید صفحه، داده و لینک‌ها خودکار به این برنامه می‌رسند.</p>
                </div>
              </section>

              <section className="rounded-xl border border-white/[0.08] bg-[#101217] p-4 space-y-3">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <h3 className="text-[12.5px] font-semibold text-white">
                    اسکریپت‌های استخراج ({scripts.length})
                  </h3>
                  <button
                    type="button"
                    onClick={() => setScriptDraft(SAMPLE_SCRIPT)}
                    className="rounded-md border border-white/[0.1] bg-white/[0.04] px-2 py-1 text-[11px] text-white/70 hover:bg-white/[0.09]"
                  >
                    درج نمونه
                  </button>
                </div>

                <textarea
                  dir="ltr"
                  value={scriptDraft}
                  onChange={(event) => setScriptDraft(event.target.value)}
                  rows={8}
                  spellCheck={false}
                  placeholder={SAMPLE_SCRIPT}
                  className="font-latin w-full resize-y rounded-lg border border-white/[0.1] bg-[#0b0c0f] p-2.5 text-[11px] text-white/85 focus:border-[#0a84ff] focus:outline-none"
                />
                <div className="flex flex-wrap items-center gap-2">
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void handleImportScript()}
                    className="inline-flex items-center gap-1.5 rounded-lg bg-emerald-600 px-3 py-1.5 text-[12px] font-medium text-white hover:bg-emerald-500 disabled:opacity-50"
                  >
                    <Upload className="h-3.5 w-3.5" />
                    ذخیره اسکریپت
                  </button>
                  <label className="inline-flex cursor-pointer items-center gap-1.5 rounded-lg border border-white/[0.12] bg-white/[0.05] px-3 py-1.5 text-[12px] text-white/85 hover:bg-white/[0.1]">
                    <Upload className="h-3.5 w-3.5" />
                    بارگذاری فایل JSON
                    <input
                      type="file"
                      accept="application/json,.json"
                      className="hidden"
                      onChange={async (event) => {
                        const file = event.target.files?.[0];
                        event.target.value = '';
                        if (!file) return;
                        setScriptDraft(await file.text());
                      }}
                    />
                  </label>
                  <button
                    type="button"
                    disabled={scripts.length === 0}
                    onClick={() => {
                      const blob = new Blob([JSON.stringify(scripts.map((entry) => entry.script), null, 2)], {
                        type: 'application/json',
                      });
                      const url = URL.createObjectURL(blob);
                      const anchor = document.createElement('a');
                      anchor.href = url;
                      anchor.download = 'cinematec-extractor-scripts.json';
                      anchor.click();
                      URL.revokeObjectURL(url);
                    }}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-white/[0.12] bg-white/[0.05] px-3 py-1.5 text-[12px] text-white/85 hover:bg-white/[0.1] disabled:opacity-40"
                  >
                    <Download className="h-3.5 w-3.5" />
                    خروجی همه
                  </button>
                </div>

                <div className="space-y-1.5">
                  {scripts.length === 0 ? (
                    <p className="text-[11.5px] text-white/35">
                      هنوز اسکریپتی ثبت نشده است.
                    </p>
                  ) : (
                    scripts.map((script) => (
                      <div
                        key={script.id}
                        className="flex items-start justify-between gap-2 rounded-lg border border-white/[0.07] bg-[#0b0c0f] px-3 py-2"
                      >
                        <div className="min-w-0">
                          <p className="truncate text-[12px] text-white/85">{script.name}</p>
                          <p dir="ltr" className="font-latin truncate text-[10.5px] text-white/40">
                            {script.urlPattern}
                          </p>
                        </div>
                        <button
                          type="button"
                          onClick={() =>
                            void run(async () => {
                              await deleteExtractorScript(script.id);
                            }, 'اسکریپت حذف شد.')
                          }
                          className="shrink-0 text-white/35 hover:text-rose-300"
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </button>
                      </div>
                    ))
                  )}
                </div>
              </section>

              <section className="rounded-xl border border-white/[0.08] bg-[#101217] p-4 space-y-2">
                <div className="flex items-center justify-between">
                  <h3 className="text-[12.5px] font-semibold text-white">
                    داده‌های دریافتی از افزونه ({captures.length})
                  </h3>
                  <button
                    type="button"
                    onClick={() => void refreshAll()}
                    className="text-white/45 hover:text-white"
                  >
                    <RefreshCw className="h-3.5 w-3.5" />
                  </button>
                </div>

                {captures.length === 0 ? (
                  <p className="text-[11.5px] text-white/35">
                    هنوز صفحه‌ای از افزونه دریافت نشده است.
                  </p>
                ) : (
                  captures.map((capture) => {
                    const links = captureDownloads(capture.payload);
                    return (
                      <div
                        key={capture.id}
                        className="rounded-lg border border-white/[0.07] bg-[#0b0c0f] px-3 py-2"
                      >
                        <div className="flex items-start justify-between gap-2">
                          <div className="min-w-0">
                            <p className="truncate text-[12px] text-white/85">
                              {capture.title || 'بدون عنوان'}
                            </p>
                            <a
                              href={capture.pageUrl}
                              target="_blank"
                              rel="noreferrer"
                              dir="ltr"
                              className="font-latin inline-flex items-center gap-1 truncate text-[10.5px] text-[#0a84ff] hover:underline"
                            >
                              {capture.pageUrl}
                              <ExternalLink className="h-3 w-3 shrink-0" />
                            </a>
                            <p className="mt-0.5 text-[10.5px] text-white/40">
                              {links.length} لینک دانلود ·{' '}
                              {new Date(capture.receivedAt).toLocaleString('fa-IR')}
                              {capture.consumed ? ' · افزوده شده' : ''}
                            </p>
                          </div>
                          <div className="flex shrink-0 items-center gap-1.5">
                            <button
                              type="button"
                              onClick={() => void handleAddCapture(capture)}
                              className="rounded-md border border-emerald-500/30 bg-emerald-500/10 px-2 py-1 text-[11px] text-emerald-200 hover:bg-emerald-500/20"
                            >
                              افزودن به کتابخانه
                            </button>
                            <button
                              type="button"
                              onClick={() =>
                                void run(async () => {
                                  await deleteExtensionCapture(capture.id);
                                })
                              }
                              className="text-white/35 hover:text-rose-300"
                            >
                              <Trash2 className="h-3.5 w-3.5" />
                            </button>
                          </div>
                        </div>
                        {links.length > 0 ? (
                          <div className="mt-1.5 flex flex-wrap gap-1">
                            {links.slice(0, 4).map((link) => (
                              <a
                                key={link}
                                href={link}
                                target="_blank"
                                rel="noreferrer"
                                className="max-w-full truncate rounded bg-white/[0.05] px-1.5 py-0.5 text-[10px] text-white/55 hover:text-white"
                                dir="ltr"
                              >
                                {link.split('/').pop() || link}
                              </a>
                            ))}
                          </div>
                        ) : null}
                      </div>
                    );
                  })
                )}
              </section>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
