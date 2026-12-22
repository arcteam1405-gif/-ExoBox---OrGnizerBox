import 'dotenv/config';
import express from 'express';
import type { Request, Response } from 'express';
import fs from 'fs';
import path from 'path';
import { fileURLToPath } from 'url';
import { createServer as createViteServer } from 'vite';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);

const PORT = Number(process.env.PORT) || 3000;
const HOST = process.env.EXOBOX_HOST || '0.0.0.0';
const TMDB_BASE_URL = 'https://api.themoviedb.org/3';
const TMDB_IMAGE_BASE = 'https://image.tmdb.org/t/p';

interface TmdbRawResult {
  id: number;
  media_type?: string;
  title?: string;
  name?: string;
  original_title?: string;
  original_name?: string;
  release_date?: string;
  first_air_date?: string;
  poster_path?: string | null;
  backdrop_path?: string | null;
  overview?: string;
  vote_average?: number;
}

interface TmdbCreditPerson {
  name: string;
  job?: string;
  character?: string;
  profile_path?: string | null;
}

interface TmdbVideo {
  key: string;
  site: string;
  type: string;
  official?: boolean;
  name?: string;
}

function getTmdbKey(): string | null {
  const key = process.env.TMDB_API_KEY?.trim();
  if (!key || key === 'MY_TMDB_API_KEY') {
    return null;
  }
  return key;
}

async function fetchTmdb(endpoint: string, params: Record<string, string> = {}) {
  const apiKey = getTmdbKey();
  if (!apiKey) {
    throw new Error('TMDB_API_KEY_MISSING');
  }

  const url = new URL(`${TMDB_BASE_URL}${endpoint}`);
  const isBearerToken = apiKey.startsWith('eyJ') && apiKey.length > 60;

  if (!isBearerToken) {
    url.searchParams.set('api_key', apiKey);
  }

  for (const [k, v] of Object.entries(params)) {
    if (v) {
      url.searchParams.set(k, v);
    }
  }

  const headers: Record<string, string> = {
    Accept: 'application/json',
  };

  if (isBearerToken) {
    headers.Authorization = `Bearer ${apiKey}`;
  }

  const response = await fetch(url.toString(), { headers });
  if (!response.ok) {
    const text = await response.text();
    throw new Error(`TMDB_HTTP_${response.status}: ${text}`);
  }
  return response.json();
}

function extractYear(dateStr?: string): number | null {
  if (!dateStr || dateStr.length < 4) return null;
  const parsed = Number(dateStr.slice(0, 4));
  return Number.isFinite(parsed) ? parsed : null;
}

const COUNTRY_FA_OVERRIDES: Record<string, string> = {
  US: 'آمریکا',
  GB: 'بریتانیا',
  UK: 'بریتانیا',
  KR: 'کره جنوبی',
  IR: 'ایران',
  FR: 'فرانسه',
  DE: 'آلمان',
  JP: 'ژاپن',
  IT: 'ایتالیا',
  ES: 'اسپانیا',
  CA: 'کانادا',
  AU: 'استرالیا',
  IN: 'هند',
  CN: 'چین',
  RU: 'روسیه',
  TR: 'ترکیه',
  SE: 'سوئد',
  DK: 'دانمارک',
  NO: 'نروژ',
  BE: 'بلژیک',
  NL: 'هلند',
  MX: 'مکزیک',
  BR: 'برزیل',
};

let faRegionDisplay: Intl.DisplayNames | null = null;
try {
  faRegionDisplay = new Intl.DisplayNames(['fa'], { type: 'region' });
} catch {
  faRegionDisplay = null;
}

function extractCountriesFromTmdb(faData: Record<string, unknown>, enData: Record<string, unknown>): string[] {
  const result: string[] = [];
  const pushCountry = (name: string) => {
    const clean = name.trim();
    if (clean && !result.includes(clean)) {
      result.push(clean);
    }
  };

  const prodCountries =
    (Array.isArray(enData?.production_countries) && enData.production_countries.length > 0
      ? enData.production_countries
      : Array.isArray(faData?.production_countries)
      ? faData.production_countries
      : []) as Array<{ iso_3166_1?: string; name?: string }>;

  for (const c of prodCountries) {
    const code = String(c.iso_3166_1 || '').toUpperCase();
    if (code && COUNTRY_FA_OVERRIDES[code]) {
      pushCountry(COUNTRY_FA_OVERRIDES[code]);
    } else if (code && faRegionDisplay) {
      try {
        pushCountry(faRegionDisplay.of(code) || c.name || code);
      } catch {
        if (c.name) pushCountry(c.name);
      }
    } else if (c.name) {
      pushCountry(c.name);
    }
  }

  if (result.length === 0) {
    const originCodes = (Array.isArray(enData?.origin_country)
      ? enData.origin_country
      : Array.isArray(faData?.origin_country)
      ? faData.origin_country
      : []) as string[];
    for (const rawCode of originCodes) {
      const code = String(rawCode || '').toUpperCase();
      if (!code) continue;
      if (COUNTRY_FA_OVERRIDES[code]) {
        pushCountry(COUNTRY_FA_OVERRIDES[code]);
      } else if (faRegionDisplay) {
        try {
          pushCountry(faRegionDisplay.of(code) || code);
        } catch {
          pushCountry(code);
        }
      } else {
        pushCountry(code);
      }
    }
  }

  return result.slice(0, 8);
}

async function startServer() {
  const app = express();
  app.use(express.json({ limit: '2mb' }));

  app.get('/api/health', (_req: Request, res: Response) => {
    res.json({ ok: true });
  });

  app.get('/api/tmdb/status', (_req: Request, res: Response) => {
    const key = getTmdbKey();
    res.json({
      configured: Boolean(key),
    });
  });

  app.get('/api/tmdb/search', async (req: Request, res: Response) => {
    try {
      const query = String(req.query.query || '').trim();
      const type = String(req.query.type || 'multi');
      const year = String(req.query.year || '').trim();
      const language = String(req.query.language || 'fa-IR');

      if (!query) {
        res.status(400).json({ error: 'EMPTY_QUERY', message: 'عبارت جستجو وارد نشده است.' });
        return;
      }

      const endpoint =
        type === 'movie'
          ? '/search/movie'
          : type === 'tv'
          ? '/search/tv'
          : '/search/multi';

      const params: Record<string, string> = {
        query,
        language,
        include_adult: 'false',
      };
      if (year && type === 'movie') params.year = year;
      if (year && type === 'tv') params.first_air_date_year = year;

      const data = await fetchTmdb(endpoint, params);
      const rawResults: TmdbRawResult[] = Array.isArray(data.results) ? data.results : [];

      const items = rawResults
        .filter((item) => {
          if (type === 'multi') {
            return item.media_type === 'movie' || item.media_type === 'tv';
          }
          return true;
        })
        .slice(0, 16)
        .map((item) => {
          const mediaType = type === 'multi' ? (item.media_type === 'tv' ? 'series' : 'movie') : type === 'tv' ? 'series' : 'movie';
          return {
            tmdbId: item.id,
            mediaType,
            title: item.title || item.name || item.original_title || item.original_name || '',
            originalTitle: item.original_title || item.original_name || item.title || item.name || '',
            year: extractYear(item.release_date || item.first_air_date),
            posterUrl: item.poster_path ? `${TMDB_IMAGE_BASE}/w500${item.poster_path}` : '',
            backdropUrl: item.backdrop_path ? `${TMDB_IMAGE_BASE}/w1280${item.backdrop_path}` : '',
            overview: item.overview || '',
            rating: item.vote_average ? Number(item.vote_average.toFixed(1)) : 0,
          };
        });

      res.json({ results: items });
    } catch (err) {
      const message = err instanceof Error ? err.message : 'Unknown error';
      if (message === 'TMDB_API_KEY_MISSING') {
        res.status(503).json({
          error: 'TMDB_API_KEY_MISSING',
          message: 'کلید TMDB_API_KEY در تنظیمات محیطی سرور تعریف نشده است.',
        });
        return;
      }
      res.status(500).json({
        error: 'TMDB_SEARCH_FAILED',
        message: 'خطا در برقراری ارتباط با TMDB.',
        detail: message,
      });
    }
  });

  app.get('/api/tmdb/details/:type/:id', async (req: Request, res: Response) => {
    try {
      const rawType = req.params.type === 'series' || req.params.type === 'tv' ? 'tv' : 'movie';
      const id = String(req.params.id || '').replace(/[^0-9]/g, '');
      if (!id) {
        res.status(400).json({ error: 'INVALID_ID' });
        return;
      }

      const [faData, enData] = await Promise.all([
        fetchTmdb(`/${rawType}/${id}`, {
          language: 'fa-IR',
          append_to_response: 'credits,videos',
        }),
        fetchTmdb(`/${rawType}/${id}`, {
          language: 'en-US',
          append_to_response: 'credits,videos',
        }),
      ]);

      const crew: TmdbCreditPerson[] = faData?.credits?.crew || enData?.credits?.crew || [];
      const castRaw: TmdbCreditPerson[] = enData?.credits?.cast || faData?.credits?.cast || [];

      let director = '';
      if (rawType === 'movie') {
        const directors = crew.filter((c) => c.job === 'Director').map((c) => c.name);
        director = directors.slice(0, 2).join('، ');
      } else {
        const creators: Array<{ name: string }> = faData?.created_by || enData?.created_by || [];
        if (creators.length > 0) {
          director = creators.map((c) => c.name).slice(0, 2).join('، ');
        } else {
          const showrunners = crew
            .filter((c) => c.job === 'Executive Producer' || c.job === 'Director')
            .map((c) => c.name);
          director = Array.from(new Set(showrunners)).slice(0, 2).join('، ');
        }
      }

      const cast = castRaw.slice(0, 12).map((actor) => ({
        name: actor.name,
        character: actor.character || '',
      }));

      const genresSource: Array<{ name: string }> =
        Array.isArray(faData?.genres) && faData.genres.length > 0
          ? faData.genres
          : Array.isArray(enData?.genres)
          ? enData.genres
          : [];

      const genres = genresSource.map((g) => g.name);

      const videos: TmdbVideo[] = [
        ...(Array.isArray(faData?.videos?.results) ? faData.videos.results : []),
        ...(Array.isArray(enData?.videos?.results) ? enData.videos.results : []),
      ];

      const youtubeTrailer =
        videos.find((v) => v.site === 'YouTube' && v.type === 'Trailer' && v.official) ||
        videos.find((v) => v.site === 'YouTube' && v.type === 'Trailer') ||
        videos.find((v) => v.site === 'YouTube' && v.type === 'Teaser') ||
        videos.find((v) => v.site === 'YouTube');

      const trailerUrl = youtubeTrailer
        ? `https://www.youtube.com/watch?v=${youtubeTrailer.key}`
        : '';

      const title =
        faData?.title ||
        faData?.name ||
        enData?.title ||
        enData?.name ||
        '';
      const originalTitle =
        enData?.original_title ||
        enData?.original_name ||
        enData?.title ||
        enData?.name ||
        title;

      const posterPath = faData?.poster_path || enData?.poster_path;
      const backdropPath = faData?.backdrop_path || enData?.backdrop_path;

      const countries = extractCountriesFromTmdb(
        (faData || {}) as Record<string, unknown>,
        (enData || {}) as Record<string, unknown>
      );

      const tmdbSeasons =
        rawType === 'tv' && Array.isArray(enData?.seasons)
          ? enData.seasons
              .filter(
                (s: { season_number?: number; episode_count?: number }) =>
                  typeof s.season_number === 'number' && s.season_number >= 1
              )
              .map((s: { season_number: number; episode_count?: number }) => ({
                seasonNumber: s.season_number,
                episodeCount: typeof s.episode_count === 'number' ? s.episode_count : 0,
              }))
          : [];

      const derivedEpisodesTotal =
        tmdbSeasons.length > 0
          ? tmdbSeasons.reduce(
              (acc: number, s: { episodeCount: number }) => acc + s.episodeCount,
              0
            )
          : enData?.number_of_episodes || null;

      res.json({
        tmdbId: Number(id),
        mediaType: rawType === 'tv' ? 'series' : 'movie',
        title,
        originalTitle,
        year: extractYear(
          faData?.release_date ||
            faData?.first_air_date ||
            enData?.release_date ||
            enData?.first_air_date
        ),
        runtime:
          rawType === 'movie'
            ? faData?.runtime || enData?.runtime || null
            : Array.isArray(enData?.episode_run_time) && enData.episode_run_time.length > 0
            ? enData.episode_run_time[0]
            : null,
        seasonsCount:
          rawType === 'tv'
            ? tmdbSeasons.length > 0
              ? tmdbSeasons.length
              : enData?.number_of_seasons || null
            : null,
        episodesCount: rawType === 'tv' ? derivedEpisodesTotal || null : null,
        seasons: rawType === 'tv' ? tmdbSeasons : [],
        rating: enData?.vote_average ? Number(enData.vote_average.toFixed(1)) : 0,
        genres,
        countries,
        director,
        cast,
        overview: faData?.overview || enData?.overview || '',
        posterUrl: posterPath ? `${TMDB_IMAGE_BASE}/w500${posterPath}` : '',
        backdropUrl: backdropPath ? `${TMDB_IMAGE_BASE}/w1280${backdropPath}` : '',
        trailerUrl,
      });
    } catch (err) {
      const message = err instanceof Error ? err.message : 'Unknown error';
      if (message === 'TMDB_API_KEY_MISSING') {
        res.status(503).json({
          error: 'TMDB_API_KEY_MISSING',
          message: 'کلید TMDB_API_KEY در تنظیمات محیطی سرور تعریف نشده است.',
        });
        return;
      }
      res.status(500).json({
        error: 'TMDB_DETAILS_FAILED',
        message: 'خطا در دریافت جزئیات از TMDB.',
        detail: message,
      });
    }
  });

  app.get('/api/tmdb/person/search', async (req: Request, res: Response) => {
    try {
      const query = String(req.query.query || '').trim();
      if (!query) {
        res.status(400).json({ error: 'EMPTY_QUERY', message: 'نام بازیگر الزامی است.' });
        return;
      }

      const data = await fetchTmdb('/search/person', {
        query,
        language: 'fa-IR',
        include_adult: 'false',
        page: '1',
      });

      const results = Array.isArray(data.results)
        ? data.results.slice(0, 8).map((p: Record<string, unknown>) => ({
            tmdbPersonId: Number(p.id),
            name: String(p.name || ''),
            originalName: String(p.original_name || p.name || ''),
            photoUrl: p.profile_path ? `${TMDB_IMAGE_BASE}/w300${p.profile_path}` : '',
            bio: '',
            nationality: '',
            knownForDepartment: String(p.known_for_department || ''),
          }))
        : [];

      res.json({ results });
    } catch (err) {
      const message = err instanceof Error ? err.message : 'Unknown error';
      if (message === 'TMDB_API_KEY_MISSING') {
        res.status(503).json({
          error: 'TMDB_API_KEY_MISSING',
          message: 'کلید TMDB_API_KEY در تنظیمات محیطی سرور تعریف نشده است.',
        });
        return;
      }
      res.status(500).json({
        error: 'TMDB_PERSON_SEARCH_FAILED',
        message: 'خطا در جستجوی بازیگر از TMDB.',
      });
    }
  });

  app.get('/api/tmdb/person/:id', async (req: Request, res: Response) => {
    try {
      const id = Number(req.params.id);
      if (!Number.isFinite(id) || id <= 0) {
        res.status(400).json({ error: 'INVALID_ID', message: 'شناسه بازیگر نامعتبر است.' });
        return;
      }

      const [faRes, enRes] = await Promise.allSettled([
        fetchTmdb(`/person/${id}`, { language: 'fa-IR' }),
        fetchTmdb(`/person/${id}`, { language: 'en-US' }),
      ]);

      const faData = faRes.status === 'fulfilled' ? faRes.value : null;
      const enData = enRes.status === 'fulfilled' ? enRes.value : null;

      if (!faData && !enData) {
        res.status(404).json({ error: 'NOT_FOUND', message: 'اطلاعات بازیگر یافت نشد.' });
        return;
      }

      const placeOfBirth = String(enData?.place_of_birth || faData?.place_of_birth || '');
      const nationality = placeOfBirth ? placeOfBirth.split(',').pop()?.trim() || '' : '';

      res.json({
        tmdbPersonId: id,
        name: String(faData?.name || enData?.name || ''),
        originalName: String(enData?.name || faData?.name || ''),
        photoUrl:
          faData?.profile_path || enData?.profile_path
            ? `${TMDB_IMAGE_BASE}/w500${faData?.profile_path || enData?.profile_path}`
            : '',
        bio: String(faData?.biography || enData?.biography || ''),
        nationality,
        knownForDepartment: String(enData?.known_for_department || ''),
      });
    } catch (err) {
      const message = err instanceof Error ? err.message : 'Unknown error';
      if (message === 'TMDB_API_KEY_MISSING') {
        res.status(503).json({
          error: 'TMDB_API_KEY_MISSING',
          message: 'کلید TMDB_API_KEY در تنظیمات محیطی سرور تعریف نشده است.',
        });
        return;
      }
      res.status(500).json({
        error: 'TMDB_PERSON_DETAILS_FAILED',
        message: 'خطا در دریافت اطلاعات بازیگر از TMDB.',
      });
    }
  });

  if (process.env.NODE_ENV !== 'production') {
    const vite = await createViteServer({
      server: { middlewareMode: true },
      appType: 'spa',
    });
    app.use(vite.middlewares);
  } else {
    const distPath = path.resolve(__dirname, 'dist');
    app.use(express.static(distPath));
    app.get('*', (_req: Request, res: Response) => {
      res.sendFile(path.join(distPath, 'index.html'));
    });
  }

  app.listen(PORT, HOST, () => {
    console.log(`Server running on http://${HOST}:${PORT}`);
  });
}

startServer();
