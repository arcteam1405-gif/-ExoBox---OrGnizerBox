import type { CastMember, MediaItem, MediaType, SeasonInfo } from '../types/media';
import type { SiteProfile } from '../types/siteProfile';
import { syncSeriesSeasons } from './seasons';
import { loadSiteProfiles, matchSiteProfile } from './siteProfiles';

export interface ParsedHtmlCandidate {
  tempId: string;
  folderName: string;
  sourceHtmlName: string;
  matchedProfileName?: string;
  mediaType: MediaType;
  title: string;
  originalTitle: string;
  year: number | null;
  rating: number;
  runtime: number | null;
  seasonsCount: number | null;
  episodesCount: number | null;
  seasons: SeasonInfo[];
  director: string;
  cast: CastMember[];
  genres: string[];
  countries: string[];
  overview: string;
  posterUrl: string;
  /** همه تصاویر یافت‌شده در صفحه/پوشه برای انتخاب نقش (پوستر یا بنر). */
  images: string[];
  backdropUrl: string;
  trailerUrl: string;
  rawSearchQuery: string;
}

const RELEASE_NOISE_REGEX =
  /\b(2160p|1080p|720p|480p|4k|uhd|hdr|bluray|blu-ray|bdrip|brrip|web-dl|webdl|webrip|hdrip|dvdrip|x264|x265|h264|h265|hevc|10bit|aac|dts|ac3|ddp5\.1|yify|rarbg|farsi|dubbed|subbed|softsub|hardsub|film2movie|zarfilm|digimoviez|imdb|tmdb)\b/gi;

function toLatinDigits(input: string): string {
  return input
    .replace(/[۰-۹]/g, (d) => String(d.charCodeAt(0) - 1776))
    .replace(/[٠-٩]/g, (d) => String(d.charCodeAt(0) - 1632));
}

function extractYearFromText(raw: string): number | null {
  const normalized = toLatinDigits(raw);
  const gregorianMatch = normalized.match(/\b(19[2-9]\d|20[0-3]\d)\b/);
  if (gregorianMatch) return Number(gregorianMatch[1]);
  const solarMatch = normalized.match(/\b(13\d{2}|14[0-4]\d)\b/);
  if (solarMatch) return Number(solarMatch[1]);
  return null;
}

function extractRatingFromText(raw: string): number {
  const normalized = toLatinDigits(raw);
  const m = normalized.match(/(\d+(?:[.,]\d+)?)/);
  if (!m) return 0;
  let val = Number(m[1].replace(',', '.'));
  if (!Number.isFinite(val) || val <= 0) return 0;
  if ((normalized.includes('%') || normalized.includes('٪')) && val > 10 && val <= 100) {
    val = val / 10;
  }
  if (val > 10) return 0;
  return Number(val.toFixed(1));
}

export function cleanMediaTitle(raw: string): { title: string; year: number | null } {
  let cleaned = toLatinDigits(raw)
    .replace(/\.(html?|mkv|mp4|avi|srt)$/i, '')
    .replace(/[-_]+/g, ' ')
    .replace(/\s+/g, ' ')
    .trim();

  cleaned = cleaned
    .replace(
      /\s*[-|–—]\s*(IMDb|TMDB|The Movie Database|Wikipedia|Letterboxd|Rotten Tomatoes|دانلود فیلم|دانلود سریال|دانلود انیمیشن|زرد\s*فیلم|زر\s*فیلم).*$/i,
      ''
    )
    .replace(/^دانلود\s+(رایگان\s+)?(فیلم|سریال|انیمیشن)\s+/i, '')
    .replace(/\s+(قسمت\s+\d+\s+تا\s+آخر|رایگان\s+و\s+کامل|با\s+لینک\s+مستقیم|دوبله\s+فارسی|زیرنویس\s+چسبیده).*$/i, '')
    .trim();

  const year = extractYearFromText(cleaned);
  if (year) {
    cleaned = cleaned.replace(new RegExp(`\\(?\\b${year}\\b\\)?`), ' ');
  }

  cleaned = cleaned
    .replace(RELEASE_NOISE_REGEX, ' ')
    .replace(/[\[\]()]+/g, ' ')
    .replace(/\./g, ' ')
    .replace(/\s+/g, ' ')
    .trim();

  return { title: cleaned || raw.trim(), year };
}

function parseIsoDuration(duration?: string): number | null {
  if (!duration || typeof duration !== 'string') return null;
  const match = duration.match(/PT(?:(\d+)H)?(?:(\d+)M)?/i);
  if (!match) return null;
  const hours = Number(match[1] || 0);
  const mins = Number(match[2] || 0);
  const total = hours * 60 + mins;
  return total > 0 ? total : null;
}

export function fileToDataUrl(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result || ''));
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(file);
  });
}

function extractNamesFromLdPerson(value: unknown): CastMember[] {
  if (!value) return [];
  const list = Array.isArray(value) ? value : [value];
  const results: CastMember[] = [];
  for (const entry of list) {
    if (typeof entry === 'string') {
      const name = entry.trim();
      if (name) results.push({ name });
    } else if (entry && typeof entry === 'object' && 'name' in entry) {
      const name = String((entry as { name?: unknown }).name || '').trim();
      if (name) results.push({ name });
    }
  }
  return results;
}

function findTrailerInDoc(doc: Document): string {
  const iframe = doc.querySelector<HTMLIFrameElement>(
    'iframe[src*="youtube.com"], iframe[src*="youtu.be"], iframe[src*="aparat.com"], iframe[src*="vimeo.com"]'
  );
  if (iframe?.src) return iframe.src;

  const videoEl = doc.querySelector<HTMLVideoElement>('video[src], video source[src]');
  const videoSrc = videoEl?.getAttribute('src');
  if (videoSrc && !videoSrc.startsWith('blob:')) return videoSrc;

  const mediaVideoLink = doc.querySelector<HTMLAnchorElement>(
    '.zh-media a[href*=".mp4"], .zh-media a[href*=".webm"], [class*="trailer"] a[href*=".mp4"], a[href*="youtube.com/watch"], a[href*="youtu.be/"], a[href*="aparat.com/v/"]'
  );
  if (mediaVideoLink?.getAttribute('href')) {
    return mediaVideoLink.getAttribute('href')!;
  }

  const anyMp4 = doc.querySelector<HTMLAnchorElement>('a[href$=".mp4"]');
  if (anyMp4?.getAttribute('href')) return anyMp4.getAttribute('href')!;

  return '';
}

function extractLabeledField(doc: Document, labels: string[]): string {
  const exactRegexes = labels.map((l) => new RegExp(`^${l}$`, 'i'));
  const colonRegexes = labels.map((l) => new RegExp(`^${l}\\s*[:：-]\\s*(.+)$`, 'i'));

  // 1. Check <dl><dt>Label</dt><dd>Value</dd></dl> pairs
  const dts = doc.querySelectorAll('dt');
  for (const dt of dts) {
    const labelText = (dt.textContent || '').replace(/\s+/g, ' ').trim();
    if (exactRegexes.some((rx) => rx.test(labelText))) {
      const dd = dt.nextElementSibling;
      if (dd && dd.tagName.toLowerCase() === 'dd') {
        const val = (dd.textContent || '').replace(/\s+/g, ' ').trim();
        if (val) return val;
      }
    }
  }

  // 2. Check structured list/row items like <li><span class="label">محصول</span><span class="val">ایران</span></li>
  const rows = doc.querySelectorAll('li, tr, div');
  for (const row of rows) {
    if (row.children.length >= 2 && row.children.length <= 4) {
      const firstText = (row.children[0].textContent || '').replace(/[:：\s]+/g, ' ').trim();
      if (firstText && exactRegexes.some((rx) => rx.test(firstText))) {
        const restTexts = Array.from(row.children)
          .slice(1)
          .map((c) => (c.textContent || '').replace(/\s+/g, ' ').trim())
          .filter(Boolean);
        const joined = restTexts.join(' ').trim();
        if (joined && joined.length <= 220) return joined;
      }
    }
  }

  // 3. Fallback: "Label: Value" inside single element text
  const candidates = doc.querySelectorAll('li, p, div, tr, span');
  for (const el of candidates) {
    const text = (el.textContent || '').replace(/\s+/g, ' ').trim();
    if (!text || text.length > 220) continue;
    for (const rx of colonRegexes) {
      const match = text.match(rx);
      if (match && match[1]) {
        return match[1].trim();
      }
    }
  }
  return '';
}

function safeQueryText(doc: Document, selector: string): string {
  if (!selector.trim()) return '';
  try {
    const el = doc.querySelector(selector);
    return (el?.textContent || '').replace(/\s+/g, ' ').trim();
  } catch {
    return '';
  }
}

function splitCountriesList(raw: string): string[] {
  const cleaned = raw
    .replace(/^(کشور(?:\s*سازنده)?|محصول(?:\s*کشور)?|country(?:\s*of\s*origin)?|countries?)\s*[:：-]?\s*/i, '')
    .trim();
  if (!cleaned) return [];
  const items = cleaned
    .split(/[,،/|·]+|\s+و\s+/)
    .map((s) => s.trim())
    .filter((s) => s.length > 1 && !/^(کشور|محصول|country)$/i.test(s));
  return Array.from(new Set(items)).slice(0, 8);
}

function safeQueryTexts(doc: Document, selector: string): string[] {
  if (!selector.trim()) return [];
  try {
    const nodes = Array.from(doc.querySelectorAll(selector));
    if (nodes.length === 0) return [];
    if (nodes.length === 1) {
      const text = (nodes[0].textContent || '').replace(/\s+/g, ' ').trim();
      if (!text) return [];
      const split = text
        .split(/[,،/|·]/)
        .map((s) => s.trim())
        .filter((s) => s.length > 1);
      return split.length > 1 ? split : [text];
    }
    return nodes
      .map((n) => (n.textContent || '').replace(/\s+/g, ' ').trim())
      .filter((s) => s.length > 1);
  } catch {
    return [];
  }
}

function classifyMediaTypeByKeywords(
  text: string,
  keywords: SiteProfile['typeKeywords']
): MediaType | null {
  const lower = text.toLowerCase();
  const splitList = (raw: string) =>
    raw
      .split(/[,،/|]+/)
      .map((k) => k.trim().toLowerCase())
      .filter(Boolean);

  for (const kw of splitList(keywords.animation)) {
    if (lower.includes(kw)) return 'animation';
  }
  for (const kw of splitList(keywords.series)) {
    if (lower.includes(kw)) return 'series';
  }
  for (const kw of splitList(keywords.movie)) {
    if (lower.includes(kw)) return 'movie';
  }
  return null;
}

function isPlaceholderImageUrl(url: string): boolean {
  const trimmed = url.trim().toLowerCase();
  if (!trimmed) return true;
  if (trimmed.startsWith('data:image/svg+xml')) return true;
  return false;
}

function extractBestSrcFromSrcset(rawSrcset: string): string {
  if (!rawSrcset) return '';
  const candidates =
    rawSrcset.match(/(?:data:image\/[^,\s]+,[^\s]+|[^\s,]+)(?=\s*(?:\d+(?:\.\d+)?[wx])?(?:\s*,|\s*$))/gi) ||
    [];
  const valid = candidates.map((c) => c.trim()).filter((c) => !isPlaceholderImageUrl(c));
  return valid[valid.length - 1] || valid[0] || '';
}

function resolveCssVarUrl(doc: Document, varName: string): string {
  const cleanVar = varName.replace(/[^a-zA-Z0-9_-]/g, '');
  if (!cleanVar) return '';
  const regex = new RegExp(`--${cleanVar}\\s*:\\s*url\\(["']?([^"')]+)["']?\\)`, 'i');
  const styles = doc.querySelectorAll('style');
  for (const st of styles) {
    const match = (st.textContent || '').match(regex);
    if (match?.[1] && !isPlaceholderImageUrl(match[1])) {
      return match[1];
    }
  }
  return '';
}

function extractImageUrlFromElement(doc: Document, el: Element | null): string {
  if (!el) return '';
  const img = el.tagName.toLowerCase() === 'img' ? el : el.querySelector('img');
  const target = img || el;

  const directAttrs = ['data-src', 'data-lazy-src', 'data-original', 'src'];
  for (const attr of directAttrs) {
    const val = target.getAttribute(attr) || '';
    if (val && !isPlaceholderImageUrl(val)) {
      return val;
    }
  }

  const srcset = target.getAttribute('srcset') || target.getAttribute('data-srcset') || '';
  const fromSrcset = extractBestSrcFromSrcset(srcset);
  if (fromSrcset) return fromSrcset;

  const picture = target.closest('picture');
  if (picture) {
    for (const source of picture.querySelectorAll('source')) {
      const sSrc = extractBestSrcFromSrcset(source.getAttribute('srcset') || '');
      if (sSrc) return sSrc;
    }
  }

  const styleAttr = target.getAttribute('style') || el.getAttribute('style') || '';
  if (styleAttr) {
    const urlMatch = styleAttr.match(/url\(['"]?([^'")]+)['"]?\)/i);
    if (urlMatch?.[1] && !isPlaceholderImageUrl(urlMatch[1])) {
      return urlMatch[1];
    }
    const varMatch = styleAttr.match(/var\((--[a-zA-Z0-9_-]+)\)/i);
    if (varMatch?.[1]) {
      const resolved = resolveCssVarUrl(doc, varMatch[1]);
      if (resolved) return resolved;
    }
  }

  return '';
}

export function extractFieldsUsingSiteProfile(
  doc: Document,
  profile: SiteProfile
): {
  title: string;
  originalTitle: string;
  mediaType: MediaType | null;
  year: number | null;
  rating: number;
  director: string;
  cast: CastMember[];
  genres: string[];
  countries: string[];
  overview: string;
  posterUrl: string;
  trailerUrl: string;
} {
  const s = profile.selectors;

  const title = safeQueryText(doc, s.title);
  const originalTitle = safeQueryText(doc, s.originalTitle);

  let mediaType: MediaType | null = null;
  const typeText = safeQueryText(doc, s.mediaType);
  if (typeText) {
    mediaType = classifyMediaTypeByKeywords(typeText, profile.typeKeywords);
  }

  let year: number | null = null;
  const yearText = safeQueryText(doc, s.year);
  if (yearText) {
    year = extractYearFromText(yearText);
  }

  let rating = 0;
  const ratingText = safeQueryText(doc, s.rating);
  if (ratingText) {
    rating = extractRatingFromText(ratingText);
  }

  const directorList = safeQueryTexts(doc, s.director);
  const director = directorList.slice(0, 3).join('، ');

  const castList = safeQueryTexts(doc, s.cast);
  const cast: CastMember[] = castList.slice(0, 14).map((name) => ({ name }));

  const genres = safeQueryTexts(doc, s.genres).slice(0, 6);
  if (!mediaType && genres.length > 0) {
    mediaType = classifyMediaTypeByKeywords(genres.join(' '), profile.typeKeywords);
  }

  const rawCountries = safeQueryTexts(doc, s.countries);
  const countries = Array.from(
    new Set(rawCountries.flatMap((entry) => splitCountriesList(entry)))
  ).slice(0, 8);

  const overview = safeQueryText(doc, s.overview);

  let posterUrl = '';
  if (s.posterSelector.trim()) {
    try {
      const matched = Array.from(doc.querySelectorAll(s.posterSelector));
      for (const el of matched) {
        const candidateUrl = extractImageUrlFromElement(doc, el);
        if (candidateUrl) {
          posterUrl = candidateUrl;
          break;
        }
      }
    } catch {
      // Ignore bad selector
    }
  }

  let trailerUrl = '';
  if (s.trailerSelector.trim()) {
    try {
      const matched = Array.from(doc.querySelectorAll(s.trailerSelector));
      for (const el of matched) {
        const direct =
          el.getAttribute('src') ||
          el.getAttribute('href') ||
          el.getAttribute('data-src') ||
          el.getAttribute('data-trailer') ||
          el.getAttribute('data-video') ||
          el.querySelector('iframe, video, source, a[href]')?.getAttribute('src') ||
          el.querySelector('a[href]')?.getAttribute('href') ||
          '';
        if (direct && !direct.startsWith('blob:') && !direct.startsWith('#')) {
          trailerUrl = direct;
          break;
        }
        // If user clicked a trailer trigger/video inside a hero card, check nearby media card
        const card = el.closest('.zh-media, .zh-card, article, main');
        if (card) {
          const cardLink = card.querySelector<HTMLElement>(
            'a[href*=".mp4"], a[href*=".webm"], video[src], source[src], iframe[src]'
          );
          const nearUrl = cardLink?.getAttribute('href') || cardLink?.getAttribute('src') || '';
          if (nearUrl && !nearUrl.startsWith('blob:')) {
            trailerUrl = nearUrl;
            break;
          }
        }
      }
    } catch {
      // Ignore bad selector
    }
  }

  return {
    title,
    originalTitle,
    mediaType,
    year,
    rating,
    director,
    cast,
    genres,
    countries,
    overview,
    posterUrl,
    trailerUrl,
  };
}

export async function parseHtmlFileToCandidate(
  htmlFile: File,
  siblingFiles: File[],
  folderName: string,
  options?: {
    profiles?: SiteProfile[];
    forcedProfileId?: string | null;
  }
): Promise<ParsedHtmlCandidate> {
  const htmlText = await htmlFile.text();
  const parser = new DOMParser();
  const doc = parser.parseFromString(htmlText, 'text/html');

  const profiles = options?.profiles || loadSiteProfiles();
  const matchedProfile =
    options?.forcedProfileId && options.forcedProfileId !== 'auto'
      ? profiles.find((p) => p.id === options.forcedProfileId) || null
      : matchSiteProfile(profiles, doc, htmlText);

  let mediaType: MediaType = 'movie';
  let mediaTypeAssigned = false;
  let title = '';
  let originalTitle = '';
  let year: number | null = null;
  let rating = 0;
  let runtime: number | null = null;
  let director = '';
  let cast: CastMember[] = [];
  let genres: string[] = [];
  let countries: string[] = [];
  let overview = '';
  let posterUrl = '';
  let trailerUrl = '';

  // 0. Apply learned SiteProfile rules FIRST
  if (matchedProfile) {
    const profileData = extractFieldsUsingSiteProfile(doc, matchedProfile);
    if (profileData.title) title = profileData.title;
    if (profileData.originalTitle) originalTitle = profileData.originalTitle;
    if (profileData.mediaType) {
      mediaType = profileData.mediaType;
      mediaTypeAssigned = true;
    }
    if (profileData.year) year = profileData.year;
    if (profileData.rating > 0) rating = profileData.rating;
    if (profileData.director) director = profileData.director;
    if (profileData.cast.length > 0) cast = profileData.cast;
    if (profileData.genres.length > 0) genres = profileData.genres;
    if (profileData.countries.length > 0) countries = profileData.countries;
    if (profileData.overview) overview = profileData.overview;
    if (profileData.posterUrl) posterUrl = profileData.posterUrl;
    if (profileData.trailerUrl) trailerUrl = profileData.trailerUrl;
  }

  // 1. Parse JSON-LD blocks (IMDb, TMDB, Letterboxd, schema.org) for remaining empty fields
  const ldScripts = doc.querySelectorAll('script[type="application/ld+json"]');
  for (const script of ldScripts) {
    try {
      const rawJson = JSON.parse(script.textContent || '{}');
      const nodes = Array.isArray(rawJson)
        ? rawJson
        : Array.isArray(rawJson['@graph'])
        ? rawJson['@graph']
        : [rawJson];

      for (const node of nodes) {
        if (!node || typeof node !== 'object') continue;
        const schemaType = String(node['@type'] || '').toLowerCase();
        if (
          !schemaType.includes('movie') &&
          !schemaType.includes('tvseries') &&
          !schemaType.includes('creativework')
        ) {
          continue;
        }

        if (!mediaTypeAssigned && (schemaType.includes('tvseries') || schemaType.includes('episode'))) {
          mediaType = 'series';
          mediaTypeAssigned = true;
        }

        if (node.name && !title) title = String(node.name).trim();
        if (node.alternateName && !originalTitle) originalTitle = String(node.alternateName).trim();
        if (node.description && !overview) overview = String(node.description).trim();
        if (node.datePublished && !year) {
          const y = Number(String(node.datePublished).slice(0, 4));
          if (Number.isFinite(y) && y > 1900) year = y;
        }
        if (node.duration && !runtime) {
          runtime = parseIsoDuration(String(node.duration));
        }
        if (node.aggregateRating?.ratingValue && !rating) {
          const r = Number(node.aggregateRating.ratingValue);
          if (Number.isFinite(r)) rating = Math.min(10, Math.max(0, Number(r.toFixed(1))));
        }
        if (node.director && !director) {
          const dirs = extractNamesFromLdPerson(node.director);
          director = dirs.map((d) => d.name).slice(0, 3).join('، ');
        }
        if (node.creator && !director && mediaType === 'series') {
          const creators = extractNamesFromLdPerson(node.creator);
          director = creators.map((c) => c.name).slice(0, 3).join('، ');
        }
        if (node.actor && cast.length === 0) {
          cast = extractNamesFromLdPerson(node.actor).slice(0, 14);
        }
        if (node.genre && genres.length === 0) {
          genres = (Array.isArray(node.genre) ? node.genre : String(node.genre).split(/[,،/]/))
            .map((g: unknown) => String(g).trim())
            .filter((g: string) => Boolean(g))
            .slice(0, 6);
        }
        if (node.countryOfOrigin && countries.length === 0) {
          const rawOrigins: unknown[] = Array.isArray(node.countryOfOrigin)
            ? node.countryOfOrigin
            : [node.countryOfOrigin];
          const extracted: string[] = rawOrigins.flatMap((c: unknown): string[] => {
            if (typeof c === 'string') return splitCountriesList(c);
            if (c && typeof c === 'object' && 'name' in c) {
              return splitCountriesList(String((c as { name?: unknown }).name || ''));
            }
            return [];
          });
          countries = Array.from(new Set(extracted)).slice(0, 8);
        }
        if (node.image && !posterUrl) {
          posterUrl =
            typeof node.image === 'string'
              ? node.image
              : typeof node.image?.url === 'string'
              ? node.image.url
              : '';
        }
        if (node.trailer && !trailerUrl) {
          trailerUrl =
            typeof node.trailer === 'string'
              ? node.trailer
              : node.trailer?.embedUrl || node.trailer?.url || '';
        }
      }
    } catch {
      // Ignore malformed JSON-LD
    }
  }

  // 2. OpenGraph / Meta tags fallback
  const ogTitle =
    doc.querySelector('meta[property="og:title"]')?.getAttribute('content') ||
    doc.querySelector('title')?.textContent ||
    '';

  const ogType = doc.querySelector('meta[property="og:type"]')?.getAttribute('content') || '';
  if (!mediaTypeAssigned) {
    if (/انیمیشن|animation|انیمه|anime/i.test(ogTitle)) {
      mediaType = 'animation';
      mediaTypeAssigned = true;
    } else if (/tv|series/i.test(ogType) || /سریال|season|episodes/i.test(ogTitle)) {
      mediaType = 'series';
      mediaTypeAssigned = true;
    }
  }

  if (!title && ogTitle) {
    const cleaned = cleanMediaTitle(ogTitle);
    title = cleaned.title;
    if (!year && cleaned.year) year = cleaned.year;
  }

  if (!overview) {
    overview =
      doc.querySelector('meta[property="og:description"]')?.getAttribute('content')?.trim() ||
      doc.querySelector('meta[name="description"]')?.getAttribute('content')?.trim() ||
      '';
  }

  if (!posterUrl) {
    const ogImages = Array.from(doc.querySelectorAll('meta[property="og:image"]'))
      .map((m) => m.getAttribute('content')?.trim() || '')
      .filter(Boolean);
    posterUrl =
      ogImages.find((u) => /[-_]v[-_]|poster|cover/i.test(u)) || ogImages[0] || '';
  }

  // 3. DOM Microdata / Persian site heuristics
  if (!director) {
    const dirNodes = doc.querySelectorAll(
      '[itemprop="director"] [itemprop="name"], [itemprop="director"]'
    );
    if (dirNodes.length > 0) {
      director = Array.from(dirNodes)
        .map((n) => n.textContent?.trim() || '')
        .filter(Boolean)
        .slice(0, 2)
        .join('، ');
    } else {
      director = extractLabeledField(doc, ['کارگردان', 'Director', 'Directed by']);
    }
  }

  if (cast.length === 0) {
    const actorNodes = doc.querySelectorAll(
      '[data-testid="title-cast-item__actor"], [itemprop="actor"] [itemprop="name"], .cast_list td:nth-child(2) a'
    );
    if (actorNodes.length > 0) {
      cast = Array.from(actorNodes)
        .map((n) => ({ name: (n.textContent || '').trim() }))
        .filter((c) => c.name.length > 1)
        .slice(0, 12);
    } else {
      const castLine = extractLabeledField(doc, ['بازیگران', 'ستارگان', 'Stars', 'Cast', 'Starring']);
      if (castLine) {
        cast = castLine
          .split(/[,،]/)
          .map((name) => ({ name: name.trim() }))
          .filter((c) => c.name.length > 1)
          .slice(0, 12);
      }
    }
  }

  if (genres.length === 0) {
    const genreNodes = doc.querySelectorAll('[itemprop="genre"], [data-testid="genres"] a');
    if (genreNodes.length > 0) {
      genres = Array.from(genreNodes)
        .map((n) => (n.textContent || '').trim())
        .filter(Boolean)
        .slice(0, 5);
    } else {
      const genreLine = extractLabeledField(doc, ['ژانر', 'موضوع', 'Genres', 'Genre']);
      if (genreLine) {
        genres = genreLine
          .split(/[,،/|]/)
          .map((g) => g.trim())
          .filter(Boolean)
          .slice(0, 5);
      }
    }
  }

  if (!mediaTypeAssigned && genres.some((g) => /انیمیشن|animation|anime|انیمه/i.test(g))) {
    mediaType = 'animation';
  }

  if (countries.length === 0) {
    const countryNodes = doc.querySelectorAll(
      '[itemprop="countryOfOrigin"] [itemprop="name"], [itemprop="countryOfOrigin"], [data-testid="title-details-origin"] a'
    );
    if (countryNodes.length > 0) {
      countries = Array.from(
        new Set(
          Array.from(countryNodes).flatMap((n) => splitCountriesList(n.textContent || ''))
        )
      ).slice(0, 8);
    } else {
      const countryLine = extractLabeledField(doc, [
        'کشور سازنده',
        'محصول کشور',
        'کشور',
        'محصول',
        'Countries',
        'Country',
      ]);
      if (countryLine) {
        countries = splitCountriesList(countryLine);
      }
    }
  }

  if (!year) {
    const yearLine = extractLabeledField(doc, [
      'سال انتشار',
      'سال ساخت',
      'سال تولید',
      'سال',
      'Release Year',
      'Year',
    ]);
    if (yearLine) {
      year = extractYearFromText(yearLine);
    }
  }

  if (!trailerUrl) {
    trailerUrl = findTrailerInDoc(doc);
  }

  // Extract per-season episode counts when available (e.g., ZardFilm season selector tabs/panels)
  let seasons: SeasonInfo[] = [];
  const seasonButtons = Array.from(doc.querySelectorAll('.zdl-seas .zdl-sn, [data-zdl-s]'));
  if (seasonButtons.length > 0) {
    const map = new Map<number, number>();
    seasonButtons.forEach((btn, idx) => {
      const attrNum = Number(btn.getAttribute('data-zdl-s') || '');
      const rawText = toLatinDigits((btn.textContent || '').replace(/\s+/g, ' ').trim());
      const seasonMatch = rawText.match(/(?:فصل|season)\s*(\d+)/i);
      const seasonNumber =
        Number.isFinite(attrNum) && attrNum > 0
          ? attrNum
          : seasonMatch
          ? Number(seasonMatch[1])
          : idx + 1;
      const epMatch = rawText.match(/(\d+)\s*(?:قسمت|episodes?|ep)/i);
      let epCount = epMatch ? Number(epMatch[1]) : 0;
      if (epCount === 0) {
        const panel = doc.querySelector(`[data-zdl-season="${seasonNumber}"]`);
        if (panel) {
          epCount = panel.querySelectorAll('.zdl-ep').length;
        }
      }
      const existing = map.get(seasonNumber) ?? 0;
      if (epCount > existing || !map.has(seasonNumber)) {
        map.set(seasonNumber, epCount);
      }
    });
    seasons = Array.from(map.entries())
      .sort((a, b) => a[0] - b[0])
      .map(([seasonNumber, episodeCount]) => ({ seasonNumber, episodeCount }));
  }

  const seasonSummary = syncSeriesSeasons(seasons);

  // 4. Local image matching inside dropped folder (prioritizing learned posterFilePattern!)
  const imageFiles = siblingFiles.filter((f) => /\.(jpe?g|png|webp|avif)$/i.test(f.name));
  const localImageDataUrls: string[] = [];
  if (imageFiles.length > 0) {
    for (const imageFile of imageFiles.slice(0, 20)) {
      try {
        localImageDataUrls.push(await fileToDataUrl(imageFile));
      } catch {
        // Ignore single image read error
      }
    }

    const normalizedPoster = posterUrl.split('/').pop()?.split('?')[0]?.toLowerCase() || '';
    const exactMatch = normalizedPoster
      ? imageFiles.find((f) => f.name.toLowerCase() === normalizedPoster)
      : undefined;

    const patternTokens = (matchedProfile?.posterFilePattern || '')
      .split(/[,،\s]+/)
      .map((t) => t.trim().toLowerCase())
      .filter(Boolean);

    const patternMatch =
      patternTokens.length > 0
        ? imageFiles.find((f) =>
            patternTokens.some((tok) => f.name.toLowerCase().includes(tok))
          )
        : undefined;

    const namedPoster = imageFiles.find((f) =>
      /^(poster|cover|folder|backdrop|thumb|banner)/i.test(f.name)
    );

    const chosenLocalImage =
      exactMatch ||
      patternMatch ||
      namedPoster ||
      (posterUrl.startsWith('http') ? undefined : imageFiles[0]);

    if (chosenLocalImage) {
      try {
        posterUrl = await fileToDataUrl(chosenLocalImage);
      } catch {
        // Keep existing posterUrl
      }
    }
  }

  const fallbackFromFolder = cleanMediaTitle(folderName || htmlFile.name);
  if (!title) title = fallbackFromFolder.title;
  if (!year) year = fallbackFromFolder.year;
  if (!originalTitle) originalTitle = title;

  // همه تصاویر صفحه + تصاویر محلی پوشه؛ کاربر در مودال نقش هرکدام را انتخاب می‌کند.
  const detectedImages: string[] = [];
  const pushImage = (raw: string | null | undefined) => {
    const value = (raw || '').trim();
    if (!value || value.startsWith('#') || value.startsWith('javascript:')) return;
    if (!detectedImages.includes(value)) detectedImages.push(value);
  };
  for (const meta of Array.from(
    doc.querySelectorAll('meta[property="og:image"], meta[name="twitter:image"]')
  )) {
    pushImage(meta.getAttribute('content'));
  }
  for (const img of Array.from(doc.querySelectorAll('img'))) {
    pushImage(
      img.getAttribute('src') ||
        img.getAttribute('data-src') ||
        img.getAttribute('data-original') ||
        img.getAttribute('data-lazy-src')
    );
  }
  pushImage(posterUrl);
  for (const dataUrl of localImageDataUrls) pushImage(dataUrl);

  const images = detectedImages.slice(0, 24);
  const backdropUrl =
    images.find((image) => image !== posterUrl && /backdrop|banner|cover|wide|landscape/i.test(image)) ||
    images.find((image) => image !== posterUrl) ||
    '';

  return {
    tempId: `${Date.now()}-${Math.random().toString(36).slice(2, 8)}`,
    folderName: folderName || htmlFile.name.replace(/\.html?$/i, ''),
    sourceHtmlName: htmlFile.name,
    matchedProfileName: matchedProfile?.name,
    mediaType,
    title,
    originalTitle,
    year,
    rating,
    runtime,
    seasonsCount: seasonSummary.seasonsCount,
    episodesCount: seasonSummary.episodesCount,
    seasons: seasonSummary.seasons,
    director,
    cast,
    genres,
    countries,
    overview,
    posterUrl,
    images,
    backdropUrl,
    trailerUrl,
    rawSearchQuery: originalTitle || title || fallbackFromFolder.title,
  };
}

export async function parseDroppedFilesList(
  files: File[],
  options?: {
    profiles?: SiteProfile[];
    forcedProfileId?: string | null;
  }
): Promise<ParsedHtmlCandidate[]> {
  const folderGroups = new Map<string, File[]>();

  for (const file of files) {
    const relPath =
      (file as File & { relativeFolderPath?: string }).relativeFolderPath ||
      file.webkitRelativePath ||
      '';
    const segments = relPath.split('/').filter(Boolean);
    const groupKey = segments.length > 1 ? segments[0] : file.name.replace(/\.html?$/i, '');
    const list = folderGroups.get(groupKey) || [];
    list.push(file);
    folderGroups.set(groupKey, list);
  }

  const profiles = options?.profiles || loadSiteProfiles();
  const candidates: ParsedHtmlCandidate[] = [];

  for (const [folderName, groupFiles] of folderGroups.entries()) {
    const htmlFiles = groupFiles.filter((f) => /\.html?$/i.test(f.name));
    if (htmlFiles.length > 0) {
      const primaryHtml =
        htmlFiles.find(
          (f) =>
            !(
              (f as File & { relativeFolderPath?: string }).relativeFolderPath ||
              f.webkitRelativePath ||
              ''
            ).includes('_files/')
        ) || htmlFiles[0];
      const parsed = await parseHtmlFileToCandidate(primaryHtml, groupFiles, folderName, {
        profiles,
        forcedProfileId: options?.forcedProfileId,
      });
      candidates.push(parsed);
    } else {
      const imageFile = groupFiles.find((f) => /\.(jpe?g|png|webp|avif)$/i.test(f.name));
      const { title, year } = cleanMediaTitle(folderName);
      let posterUrl = '';
      if (imageFile) {
        try {
          posterUrl = await fileToDataUrl(imageFile);
        } catch {
          posterUrl = '';
        }
      }
      if (title) {
        candidates.push({
          tempId: `${Date.now()}-${Math.random().toString(36).slice(2, 8)}`,
          folderName,
          sourceHtmlName: '',
          mediaType: /S\d{1,2}|Season|Series|سریال/i.test(folderName)
            ? 'series'
            : /انیمیشن|Animation|Anime/i.test(folderName)
            ? 'animation'
            : 'movie',
          title,
          originalTitle: title,
          year,
          rating: 0,
          runtime: null,
          seasonsCount: null,
          episodesCount: null,
          seasons: [],
          director: '',
          cast: [],
          genres: [],
          countries: [],
          overview: '',
          posterUrl,
          images: posterUrl ? [posterUrl] : [],
          backdropUrl: '',
          trailerUrl: '',
          rawSearchQuery: title,
        });
      }
    }
  }

  return candidates;
}

export async function collectFilesFromDataTransfer(dataTransfer: DataTransfer): Promise<File[]> {
  const items = Array.from(dataTransfer.items || []);
  const collected: File[] = [];

  async function traverseEntry(entry: FileSystemEntry, prefix = ''): Promise<void> {
    if (entry.isFile) {
      const fileEntry = entry as FileSystemFileEntry;
      const file = await new Promise<File>((resolve, reject) => {
        fileEntry.file(resolve, reject);
      });
      const enriched = file as File & { relativeFolderPath?: string };
      enriched.relativeFolderPath = prefix ? `${prefix}/${file.name}` : file.name;
      collected.push(enriched);
    } else if (entry.isDirectory) {
      const dirEntry = entry as FileSystemDirectoryEntry;
      const reader = dirEntry.createReader();
      const readAllEntries = async (): Promise<FileSystemEntry[]> => {
        const all: FileSystemEntry[] = [];
        while (true) {
          const batch = await new Promise<FileSystemEntry[]>((resolve, reject) => {
            reader.readEntries(resolve, reject);
          });
          if (batch.length === 0) break;
          all.push(...batch);
        }
        return all;
      };
      const subEntries = await readAllEntries();
      const nextPrefix = prefix ? `${prefix}/${entry.name}` : entry.name;
      for (const sub of subEntries) {
        await traverseEntry(sub, nextPrefix);
      }
    }
  }

  const entries = items
    .map((item) =>
      typeof item.webkitGetAsEntry === 'function' ? item.webkitGetAsEntry() : null
    )
    .filter((entry): entry is FileSystemEntry => entry !== null);

  if (entries.length > 0) {
    for (const entry of entries) {
      await traverseEntry(entry);
    }
    return collected;
  }

  return Array.from(dataTransfer.files || []);
}

export function candidateToMediaItem(candidate: ParsedHtmlCandidate, orderIndex: number): MediaItem {
  return {
    id: `media-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
    mediaType: candidate.mediaType,
    title: candidate.title,
    originalTitle: candidate.originalTitle,
    year: candidate.year,
    rating: candidate.rating,
    runtime: candidate.runtime,
    seasonsCount: candidate.seasonsCount,
    episodesCount: candidate.episodesCount,
    seasons: candidate.seasons,
    director: candidate.director,
    cast: candidate.cast,
    genres: candidate.genres,
    countries: candidate.countries,
    overview: candidate.overview,
    posterUrl: candidate.posterUrl,
    backdropUrl: candidate.backdropUrl || undefined,
    trailerUrl: candidate.trailerUrl,
    folderName: candidate.folderName,
    sourceHtmlName: candidate.sourceHtmlName,
    tmdbId: null,
    customOrder: orderIndex,
    notes: '',
    createdAt: Date.now(),
  };
}
