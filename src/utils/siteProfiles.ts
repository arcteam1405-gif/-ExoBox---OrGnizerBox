import {
  DEFAULT_TYPE_KEYWORDS,
  EMPTY_SELECTORS,
  type SiteProfile,
  type TrainableFieldKey,
} from '../types/siteProfile';

const SITE_PROFILES_STORAGE_KEY = 'cinemamac_site_profiles_v1';
const BUILTIN_SEEDED_KEY = 'cinemamac_builtin_zardfilm_seeded_v1';

export const BUILTIN_SITE_PROFILES: SiteProfile[] = [
  {
    id: 'preset-zardfilm',
    name: 'ZardFilm (زردفیلم)',
    urlSignature: 'zardfilm.in, zardfilm',
    selectors: {
      title: '.zh-title .zh-fa, h1.zh-title',
      originalTitle: '.zh-title .zh-en, h1.zh-title .zh-en',
      mediaType: '.zh-eyebrow .zh-kind',
      posterSelector: '.zh-poster img, .zh-media .zh-still',
      cast: '.zh-cast .zh-pp-t b, .zh-cast li bdi',
      director: '.zh-crew > div:nth-of-type(1) dd.zh-names, .zh-crew > div:first-child dd',
      genres: '.zh-eyebrow .zh-genre',
      countries: '.zh-facts a[href*="/country/"], .zh-facts > li:nth-of-type(1) .zh-fv',
      year: '.zh-facts a[href*="/release/"], .zh-facts > li:nth-of-type(2) .zh-fv',
      rating: '.zh-imdb, .zh-ring b',
      overview: '[data-zh-story], .zh-story p',
      trailerSelector: '.zh-media a[href*=".mp4"], .zh-video, button[data-zh="watch"]',
    },
    posterFilePattern: 'post-, poster, cover, zardfilm',
    typeKeywords: { ...DEFAULT_TYPE_KEYWORDS },
    updatedAt: 1700000000000,
  },
];

export function loadSiteProfiles(): SiteProfile[] {
  try {
    const raw = localStorage.getItem(SITE_PROFILES_STORAGE_KEY);
    const seeded = localStorage.getItem(BUILTIN_SEEDED_KEY);
    if (raw === null) {
      localStorage.setItem(SITE_PROFILES_STORAGE_KEY, JSON.stringify(BUILTIN_SITE_PROFILES));
      localStorage.setItem(BUILTIN_SEEDED_KEY, '1');
      return BUILTIN_SITE_PROFILES.map((p) => ({
        ...p,
        selectors: { ...p.selectors },
        typeKeywords: { ...p.typeKeywords },
      }));
    }
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    let list: SiteProfile[] = parsed.map((p) => ({
      ...p,
      selectors: { ...EMPTY_SELECTORS, ...(p.selectors || {}) },
      typeKeywords: { ...DEFAULT_TYPE_KEYWORDS, ...(p.typeKeywords || {}) },
      posterFilePattern: p.posterFilePattern || '',
    }));

    if (!seeded) {
      const hasZard = list.some(
        (p) => p.id === 'preset-zardfilm' || /zardfilm/i.test(p.urlSignature)
      );
      if (!hasZard) {
        list = [...BUILTIN_SITE_PROFILES, ...list];
        localStorage.setItem(SITE_PROFILES_STORAGE_KEY, JSON.stringify(list));
      }
      localStorage.setItem(BUILTIN_SEEDED_KEY, '1');
    }

    return list;
  } catch {
    return [];
  }
}

export function saveSiteProfiles(profiles: SiteProfile[]): void {
  try {
    localStorage.setItem(SITE_PROFILES_STORAGE_KEY, JSON.stringify(profiles));
  } catch {
    // Ignore storage quota issues
  }
}

export function detectSiteSignatureFromDoc(doc: Document, htmlText: string): {
  name: string;
  signature: string;
} {
  const canonical =
    doc.querySelector('link[rel="canonical"]')?.getAttribute('href') ||
    doc.querySelector('meta[property="og:url"]')?.getAttribute('content') ||
    doc.querySelector('base')?.getAttribute('href') ||
    '';

  const candidates: string[] = [canonical];

  // Look for "saved from url=(00xx)https://..." (Chrome/Edge save)
  const savedCommentMatch = htmlText
    .slice(0, 4000)
    .match(/saved from url=\(\d+\)(https?:\/\/[^\s>]+)/i);
  if (savedCommentMatch && savedCommentMatch[1]) {
    candidates.unshift(savedCommentMatch[1]);
  }

  // Look for SingleFile header comment: "Page saved with SingleFile  url: https://..."
  const singleFileMatch = htmlText
    .slice(0, 4000)
    .match(/Page saved with SingleFile[\s\S]{0,200}?\burl:\s*(https?:\/\/[^\s>]+)/i);
  if (singleFileMatch && singleFileMatch[1]) {
    candidates.unshift(singleFileMatch[1]);
  }

  // Also check html data-ajax-url attribute (e.g., WordPress themes)
  const ajaxUrl = doc.documentElement?.getAttribute('data-ajax-url') || '';
  if (ajaxUrl) {
    candidates.push(ajaxUrl);
  }

  for (const rawUrl of candidates) {
    if (!rawUrl) continue;
    try {
      const parsed = new URL(rawUrl);
      const host = parsed.hostname.replace(/^www\./, '').toLowerCase();
      if (host) {
        const label = host.split('.')[0] || host;
        return {
          name: label.charAt(0).toUpperCase() + label.slice(1),
          signature: host,
        };
      }
    } catch {
      // Ignore malformed URLs
    }
  }

  const ogSiteName =
    doc.querySelector('meta[property="og:site_name"]')?.getAttribute('content')?.trim() || '';
  if (ogSiteName) {
    return {
      name: ogSiteName,
      signature: ogSiteName.toLowerCase(),
    };
  }

  return { name: '', signature: '' };
}

export function matchSiteProfile(
  profiles: SiteProfile[],
  doc: Document,
  htmlText: string
): SiteProfile | null {
  if (profiles.length === 0) return null;

  const { signature, name } = detectSiteSignatureFromDoc(doc, htmlText);
  const ogSite = (
    doc.querySelector('meta[property="og:site_name"]')?.getAttribute('content') || ''
  ).toLowerCase();
  const pageTitle = (doc.querySelector('title')?.textContent || '').toLowerCase();
  const sampleChunk = htmlText.slice(0, 12000).toLowerCase();

  for (const profile of profiles) {
    const sig = profile.urlSignature.trim().toLowerCase();
    if (!sig) continue;
    const tokens = sig
      .split(/[,،\s]+/)
      .map((t) => t.trim())
      .filter(Boolean);
    for (const token of tokens) {
      if (
        (signature && signature.includes(token)) ||
        (name && name.toLowerCase().includes(token)) ||
        (ogSite && ogSite.includes(token)) ||
        pageTitle.includes(token) ||
        sampleChunk.includes(token)
      ) {
        return profile;
      }
    }
  }
  return null;
}

function escapeCssIdent(str: string): string {
  if (typeof CSS !== 'undefined' && typeof CSS.escape === 'function') {
    return CSS.escape(str);
  }
  return str.replace(/([!"#$%&'()*+,./:;<=>?@[\\\]^`{|}~])/g, '\\$1');
}

function isDynamicClass(cls: string): boolean {
  if (!cls || cls.startsWith('__trainer-') || cls === 'sf-hidden') return true;
  if (/^(css|sc|jsx|__next|tw)-[a-z0-9_-]{4,}$/i.test(cls)) return true;
  if (cls.includes(':') || cls.includes('[') || cls.includes(']')) return true;
  if (/\d{5,}/.test(cls)) return true;
  return false;
}

function getElementSegment(el: Element, forceNthOfType: boolean): { segment: string; isAnchor: boolean } {
  const tag = el.tagName.toLowerCase();

  if (el.id && !/\d{4,}/.test(el.id) && !el.id.startsWith('ember')) {
    return { segment: `#${escapeCssIdent(el.id)}`, isAnchor: true };
  }

  const itemprop = el.getAttribute('itemprop');
  if (itemprop) {
    return { segment: `${tag}[itemprop="${escapeCssIdent(itemprop)}"]`, isAnchor: true };
  }

  const testId = el.getAttribute('data-testid');
  if (testId) {
    return { segment: `${tag}[data-testid="${escapeCssIdent(testId)}"]`, isAnchor: true };
  }

  const validClasses = Array.from(el.classList).filter((c) => !isDynamicClass(c));
  const clsPart =
    validClasses.length > 0
      ? validClasses
          .slice(0, 2)
          .map((c) => `.${escapeCssIdent(c)}`)
          .join('')
      : '';

  if (forceNthOfType && el.parentElement) {
    const siblings = Array.from(el.parentElement.children).filter(
      (ch) => ch.tagName.toLowerCase() === tag
    );
    if (siblings.length > 1) {
      const index = siblings.indexOf(el) + 1;
      return { segment: `${tag}${clsPart}:nth-of-type(${index})`, isAnchor: false };
    }
  }

  return { segment: `${tag}${clsPart}`, isAnchor: false };
}

export function generateSmartCssSelector(
  el: Element,
  field: TrainableFieldKey
): string {
  let target: Element =
    field === 'posterSelector' && el.tagName.toLowerCase() !== 'img'
      ? el.querySelector('img') || el
      : el;

  // Unwrap trivial inline direction/styling wrappers without classes if clicked directly
  const targetTag = target.tagName.toLowerCase();
  const targetClasses = Array.from(target.classList).filter((c) => !isDynamicClass(c));
  if (
    (targetTag === 'bdi' || targetTag === 'strong' || targetTag === 'em') &&
    targetClasses.length === 0 &&
    target.parentElement
  ) {
    target = target.parentElement;
  }

  const isMultiField = field === 'cast' || field === 'genres' || field === 'countries';

  const chain: Element[] = [];
  let curr: Element | null = target;
  while (curr && curr.tagName.toLowerCase() !== 'body' && curr.tagName.toLowerCase() !== 'html' && chain.length < 5) {
    chain.unshift(curr);
    const { isAnchor } = getElementSegment(curr, false);
    if (isAnchor && chain.length >= 1) break;
    curr = curr.parentElement;
  }

  // First try clean semantic selector without nth-of-type
  const cleanParts = chain.map((node) => getElementSegment(node, false).segment);
  const cleanSelector = cleanParts.join(' > ');

  const doc = target.ownerDocument;
  if (!doc) return cleanSelector || target.tagName.toLowerCase();

  try {
    const matchedCount = doc.querySelectorAll(cleanSelector).length;

    // For single-value fields (e.g., year, director, title, rating, overview), disambiguate if > 1 match
    if (!isMultiField && matchedCount > 1) {
      for (let i = chain.length - 1; i >= 0; i--) {
        const candidateParts = chain.map((node, idx) =>
          getElementSegment(node, idx === i).segment
        );
        const testSelector = candidateParts.join(' > ');
        if (doc.querySelectorAll(testSelector).length === 1) {
          return testSelector;
        }
      }
      // Fallback: combine nth-of-type from row container downward
      const strictParts = chain.map((node, idx) =>
        getElementSegment(node, idx >= Math.max(0, chain.length - 3)).segment
      );
      return strictParts.join(' > ');
    }

    // For multi-item fields (especially countries inside a metadata row like ul.zh-facts > li),
    // disambiguate the row wrapper (li/tr/dd) if sibling rows have different semantic labels,
    // while keeping the inner repeating element (a, span, b) general so all items match!
    if (isMultiField && matchedCount > 1) {
      const rowIdx = chain.findIndex((node, idx) => {
        if (idx === chain.length - 1) return false;
        const t = node.tagName.toLowerCase();
        return (t === 'li' || t === 'tr') && node.parentElement !== null;
      });
      if (rowIdx !== -1 && field === 'countries') {
        const rowNode = chain[rowIdx];
        const parentSiblings = Array.from(rowNode.parentElement?.children || []);
        // Check if sibling <li>/<tr/> elements contain numbers/dates/comments rather than sibling items of the same list
        const otherSiblings = parentSiblings.filter((s) => s !== rowNode);
        const looksLikeFactRows = otherSiblings.some((s) => {
          const txt = (s.textContent || '').trim();
          return /\d{3,4}|سال|امتیاز|دیدگاه|کارگردان|زمان|کیفیت/.test(txt);
        });
        if (looksLikeFactRows) {
          const scopedParts = chain.map((node, idx) =>
            getElementSegment(node, idx === rowIdx).segment
          );
          return scopedParts.join(' > ');
        }
      }
    }
  } catch {
    // Ignore invalid intermediate selector check
  }

  return cleanSelector || target.tagName.toLowerCase();
}

function parseFirstValidSrcFromSrcset(rawSrcset: string): string {
  if (!rawSrcset) return '';
  const candidates =
    rawSrcset.match(/(?:data:image\/[^,\s]+,[^\s]+|[^\s,]+)(?=\s*(?:\d+(?:\.\d+)?[wx])?(?:\s*,|\s*$))/gi) ||
    [];
  for (const item of candidates) {
    const trimmed = item.trim();
    if (trimmed && !trimmed.toLowerCase().startsWith('data:image/svg+xml')) {
      return trimmed;
    }
  }
  return '';
}

export function buildSanitizedPreviewHtml(
  htmlText: string,
  imageMap: Map<string, string>
): string {
  const parser = new DOMParser();
  const doc = parser.parseFromString(htmlText, 'text/html');

  // Remove all scripts, noscript, and inline event handlers for strict sandbox safety
  doc.querySelectorAll('script, noscript, meta[http-equiv="refresh"]').forEach((n) => n.remove());

  doc.querySelectorAll('*').forEach((el) => {
    for (const attr of Array.from(el.attributes)) {
      if (attr.name.toLowerCase().startsWith('on')) {
        el.removeAttribute(attr.name);
      }
      if (
        (attr.name === 'href' || attr.name === 'src') &&
        attr.value.trim().toLowerCase().startsWith('javascript:')
      ) {
        el.removeAttribute(attr.name);
      }
    }
  });

  // Resolve local images inside the uploaded folder or SingleFile srcset placeholders
  doc.querySelectorAll('img').forEach((img) => {
    const src = img.getAttribute('src') || img.getAttribute('data-src') || '';
    const fileName = src.split('/').pop()?.split('?')[0]?.toLowerCase() || '';
    if (fileName && imageMap.has(fileName)) {
      img.setAttribute('src', imageMap.get(fileName)!);
    } else if (img.getAttribute('data-src') && !img.getAttribute('src')) {
      img.setAttribute('src', img.getAttribute('data-src')!);
    } else if (src.toLowerCase().startsWith('data:image/svg+xml')) {
      const realFromSrcset = parseFirstValidSrcFromSrcset(img.getAttribute('srcset') || '');
      if (realFromSrcset) {
        img.setAttribute('src', realFromSrcset);
      }
    }
  });

  // Inject subtle hover/selection outline CSS inside the isolated iframe
  const style = doc.createElement('style');
  style.textContent = `
    * { cursor: crosshair !important; }
    .__trainer-hover {
      outline: 2px solid #0a84ff !important;
      outline-offset: 2px !important;
      background-color: rgba(10, 132, 255, 0.14) !important;
    }
    .__trainer-selected {
      outline: 2px solid #30d158 !important;
      outline-offset: 2px !important;
      background-color: rgba(48, 209, 88, 0.15) !important;
    }
  `;
  doc.head.appendChild(style);

  return `<!doctype html>${doc.documentElement.outerHTML}`;
}
