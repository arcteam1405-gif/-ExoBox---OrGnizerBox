// استخراج داده از صفحه بر اساس اسکریپت‌های ذخیره‌شده در برنامه دسکتاپ.
// اگر اسکریپتی برای سایت وجود نداشته باشد، حالت «استخراج سریع» متادیتای
// پایه و لینک‌های ویدیویی صفحه را می‌فرستد.

const VIDEO_EXTENSIONS = /\.(mkv|mp4|avi|mov|m4v|webm|ts|wmv|flv|mpg|mpeg)(\?|#|$)/i;

function absolute(url) {
  if (!url) return '';
  try {
    return new URL(url, location.href).toString();
  } catch {
    return url;
  }
}

function elementText(element) {
  return (element.innerText || element.textContent || '').trim().replace(/\s+/g, ' ');
}

function attributeValue(element, attribute) {
  if (!attribute || attribute === 'text') return elementText(element);
  if (attribute === 'html') return element.innerHTML.trim();
  const raw = element.getAttribute(attribute);
  if (!raw) return '';
  return /\b(href|src|poster|data-src|data-url|content)\b/i.test(attribute)
    ? absolute(raw)
    : raw.trim();
}

function extractField(root, spec) {
  if (!spec) return '';
  const selector = typeof spec === 'string' ? spec : spec.selector;
  if (!selector) return '';
  const attribute = typeof spec === 'string' ? 'text' : spec.attr || 'text';
  const element = root.querySelector(selector);
  if (!element) return '';
  return attributeValue(element, attribute);
}

function collectDownloads(root, rules) {
  const found = new Map();

  function add(url, label) {
    const resolved = absolute(url);
    if (!resolved || !/^https?:\/\//i.test(resolved)) return;
    if (!found.has(resolved)) {
      found.set(resolved, { url: resolved, label: (label || '').trim() });
    }
  }

  for (const rule of Array.isArray(rules) ? rules : []) {
    const selector = typeof rule === 'string' ? rule : rule && rule.selector;
    if (!selector) continue;
    const attribute = (rule && rule.attr) || 'href';
    const labelAttr = (rule && rule.labelAttr) || 'text';
    for (const element of root.querySelectorAll(selector)) {
      const url = attribute === 'text' ? elementText(element) : element.getAttribute(attribute);
      const label =
        labelAttr === 'text'
          ? elementText(element)
          : (element.getAttribute(labelAttr) || '').trim();
      add(url, label);
    }
  }

  for (const anchor of root.querySelectorAll('a[href]')) {
    const href = anchor.getAttribute('href') || '';
    if (VIDEO_EXTENSIONS.test(href) || (anchor.hasAttribute('download') && VIDEO_EXTENSIONS.test(href))) {
      add(href, elementText(anchor));
    }
  }

  for (const source of root.querySelectorAll('video source[src], video[src]')) {
    const src = source.getAttribute('src') || '';
    if (VIDEO_EXTENSIONS.test(src)) add(src, 'video');
  }

  return Array.from(found.values()).slice(0, 60);
}

function jsonLdData(root) {
  const result = {};
  for (const script of root.querySelectorAll('script[type="application/ld+json"]')) {
    try {
      const parsed = JSON.parse(script.textContent || '{}');
      const items = Array.isArray(parsed) ? parsed : [parsed];
      for (const item of items) {
        if (!item || typeof item !== 'object') continue;
        const type = String(item['@type'] || '');
        if (/Movie|TVSeries|CreativeWork|VideoObject/i.test(type)) {
          result.title = result.title || item.name || '';
          result.year = result.year || String(item.datePublished || '').slice(0, 4);
          result.poster = result.poster || (typeof item.image === 'string' ? item.image : item.image && item.image.url) || '';
          result.overview = result.overview || item.description || '';
          result.mediaType = result.mediaType || (/TVSeries/i.test(type) ? 'series' : 'movie');
          break;
        }
      }
    } catch {
      // JSON-LD ناقص را نادیده بگیر.
    }
  }
  return result;
}

function patternMatches(pattern, url) {
  if (!pattern) return false;
  const trimmed = pattern.trim();
  try {
    if (trimmed.startsWith('/') && trimmed.lastIndexOf('/') > 0) {
      const end = trimmed.lastIndexOf('/');
      return new RegExp(trimmed.slice(1, end), trimmed.slice(end + 1) || 'i').test(url);
    }
    if (!trimmed.includes('*')) return url.includes(trimmed);
    const regex = new RegExp(
      '^' +
        trimmed
          .split('*')
          .map((part) => part.replace(/[.+?^${}()|[\]\\]/g, '\\$&'))
          .join('.*') +
        '$',
      'i'
    );
    return regex.test(url);
  } catch {
    return false;
  }
}

function buildPayload(script) {
  const root = document;
  const fields = (script && script.fields) || {};
  const fallback = jsonLdData(root);

  const title =
    extractField(root, fields.title) ||
    fallback.title ||
    (document.querySelector('meta[property="og:title"]')?.getAttribute('content') || '').trim() ||
    document.title;
  const yearRaw =
    extractField(root, fields.year) ||
    fallback.year ||
    (document.querySelector('meta[property="og:release_date"]')?.getAttribute('content') || '');
  const yearMatch = String(yearRaw).match(/(13\d{2}|14[0-4]\d|19\d{2}|20\d{2})/);
  const mediaTypeRaw = (
    extractField(root, fields.mediaType) ||
    fallback.mediaType ||
    (/\/(series|tv|serial)\b/i.test(location.pathname) ? 'series' : 'movie')
  ).toLowerCase();

  return {
    pageUrl: location.href,
    title: title.trim(),
    originalTitle: extractField(root, fields.originalTitle) || '',
    year: yearMatch ? Number(yearMatch[1]) : null,
    mediaType: /series|tv|سریال/.test(mediaTypeRaw) ? 'series' : 'movie',
    posterUrl: absolute(extractField(root, fields.poster) || fallback.poster || ''),
    overview: extractField(root, fields.overview) || fallback.overview || '',
    director: extractField(root, fields.director) || '',
    rating: extractField(root, fields.rating) || '',
    trailerUrl: absolute(extractField(root, fields.trailer) || ''),
    downloads: collectDownloads(root, (script && script.downloads) || []),
    scriptId: (script && script.id) || '',
    scriptName: (script && script.name) || '',
    capturedAt: Date.now(),
    source: 'cinematec-extension',
  };
}

async function sendPayload(payload) {
  // اثر انتخاب‌شده در پاپ‌آپ را به داده صفحه می‌چسبانیم تا Rust همان رکورد
  // موجود را به‌روزرسانی کند و رکورد تکراری نسازد.
  try {
    const stored = await chrome.storage.local.get({ activeTarget: null });
    const target = stored.activeTarget;
    if (target && target.mediaId) {
      payload.mediaId = target.mediaId;
      payload.seasonNumber = target.seasonNumber ?? null;
    }
  } catch {
    // تنظیم انتخاب اثر اجباری نیست.
  }
  const response = await chrome.runtime.sendMessage({ type: 'INGEST', payload });
  return response;
}

async function runCapture(scripts, manual) {
  const matching = (scripts || []).filter((script) => {
    const pattern = script.urlPattern || script.url_pattern || script.urlSignature || '';
    return patternMatches(pattern, location.href);
  });

  if (matching.length === 0 && !manual) return null;

  const payloads = [];
  for (const script of matching) {
    const payload = buildPayload(script.script || script);
    if (payload.title && (payload.downloads.length > 0 || payload.trailerUrl)) {
      payloads.push(payload);
    }
  }
  if (payloads.length === 0) {
    payloads.push(buildPayload(null));
  }

  const merged = payloads[0];
  for (const extra of payloads.slice(1)) {
    const seen = new Set(merged.downloads.map((entry) => entry.url));
    for (const entry of extra.downloads) {
      if (!seen.has(entry.url)) merged.downloads.push(entry);
    }
  }

  return sendPayload(merged);
}

async function autoRun() {
  try {
    const settings = await chrome.runtime.sendMessage({ type: 'GET_SETTINGS' });
    if (!settings || !settings.ok || !settings.settings.autoCapture) return;
    if (!settings.settings.token) return;
    const key = `cinematec:auto:${location.href}`;
    if (sessionStorage.getItem(key)) return;
    const scripts = await chrome.runtime.sendMessage({ type: 'GET_SCRIPTS' });
    if (!scripts || !scripts.ok) return;
    const result = await runCapture(scripts.scripts, false);
    if (result) sessionStorage.setItem(key, '1');
  } catch {
    // افزونه ممکن است در دسترس نباشد؛ نباید صفحه را مختل کند.
  }
}

chrome.runtime.onMessage.addListener((message, _sender, sendResponse) => {
  if (message && message.type === 'CINEMATEC_CAPTURE_NOW') {
    (async () => {
      const scripts = await chrome.runtime.sendMessage({ type: 'GET_SCRIPTS' });
      const result = await runCapture(scripts && scripts.ok ? scripts.scripts : [], true);
      sendResponse({ ok: Boolean(result && result.ok), result });
    })();
    return true;
  }
  if (message && message.type === 'CINEMATEC_PAGE_HTML') {
    sendResponse({ ok: true, html: document.documentElement.outerHTML });
    return true;
  }
  return false;
});

setTimeout(() => {
  void autoRun();
}, 1200);
