export type TrainableFieldKey =
  | 'title'
  | 'originalTitle'
  | 'mediaType'
  | 'posterSelector'
  | 'cast'
  | 'director'
  | 'genres'
  | 'countries'
  | 'year'
  | 'rating'
  | 'overview'
  | 'trailerSelector';

export interface SiteProfileSelectors {
  title: string;
  originalTitle: string;
  mediaType: string;
  posterSelector: string;
  cast: string;
  director: string;
  genres: string;
  countries: string;
  year: string;
  rating: string;
  overview: string;
  trailerSelector: string;
}

export interface SiteProfile {
  id: string;
  name: string;
  urlSignature: string;
  selectors: SiteProfileSelectors;
  posterFilePattern: string;
  typeKeywords: {
    movie: string;
    series: string;
    animation: string;
  };
  updatedAt: number;
}

export const EMPTY_SELECTORS: SiteProfileSelectors = {
  title: '',
  originalTitle: '',
  mediaType: '',
  posterSelector: '',
  cast: '',
  director: '',
  genres: '',
  countries: '',
  year: '',
  rating: '',
  overview: '',
  trailerSelector: '',
};

export const DEFAULT_TYPE_KEYWORDS = {
  movie: 'سینمایی، فیلم، movie، film',
  series: 'سریال، series، tv، فصل',
  animation: 'انیمیشن، animation، انیمه، anime، کارتون',
};
