export interface ParsedTrailer {
  kind: 'youtube' | 'aparat' | 'vimeo' | 'video' | 'external';
  embedUrl: string;
  originalUrl: string;
}

export function parseTrailerUrl(rawUrl: string): ParsedTrailer | null {
  const url = rawUrl.trim();
  if (!url) return null;

  try {
    const parsed = new URL(url.startsWith('http') ? url : `https://${url}`);
    const host = parsed.hostname.replace(/^www\./, '').toLowerCase();

    // YouTube watch, short, embed, or youtu.be
    if (host === 'youtu.be') {
      const id = parsed.pathname.split('/').filter(Boolean)[0];
      if (id) {
        return {
          kind: 'youtube',
          embedUrl: `https://www.youtube.com/embed/${id}?rel=0`,
          originalUrl: url,
        };
      }
    }

    if (host === 'youtube.com' || host === 'm.youtube.com' || host === 'youtube-nocookie.com') {
      if (parsed.pathname.startsWith('/embed/')) {
        const id = parsed.pathname.split('/embed/')[1]?.split('/')[0];
        if (id) {
          return {
            kind: 'youtube',
            embedUrl: `https://www.youtube.com/embed/${id}?rel=0`,
            originalUrl: url,
          };
        }
      }
      if (parsed.pathname.startsWith('/shorts/')) {
        const id = parsed.pathname.split('/shorts/')[1]?.split('/')[0];
        if (id) {
          return {
            kind: 'youtube',
            embedUrl: `https://www.youtube.com/embed/${id}?rel=0`,
            originalUrl: url,
          };
        }
      }
      const v = parsed.searchParams.get('v');
      if (v) {
        return {
          kind: 'youtube',
          embedUrl: `https://www.youtube.com/embed/${v}?rel=0`,
          originalUrl: url,
        };
      }
    }

    // Aparat
    if (host === 'aparat.com') {
      const match = parsed.pathname.match(/\/v\/([a-zA-Z0-9_-]+)/);
      if (match && match[1]) {
        return {
          kind: 'aparat',
          embedUrl: `https://www.aparat.com/video/video/embed/videohash/${match[1]}/vt/frame`,
          originalUrl: url,
        };
      }
    }

    // Vimeo
    if (host === 'vimeo.com' || host === 'player.vimeo.com') {
      const match = parsed.pathname.match(/\/(\d+)/);
      if (match && match[1]) {
        return {
          kind: 'vimeo',
          embedUrl: `https://player.vimeo.com/video/${match[1]}`,
          originalUrl: url,
        };
      }
    }

    // Direct video stream
    if (/\.(mp4|webm|ogg|mov|m4v)(\?.*)?$/i.test(parsed.pathname)) {
      return {
        kind: 'video',
        embedUrl: parsed.toString(),
        originalUrl: url,
      };
    }

    return {
      kind: 'external',
      embedUrl: parsed.toString(),
      originalUrl: url,
    };
  } catch {
    return null;
  }
}
