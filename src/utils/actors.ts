import type { ActorProfile, MediaItem } from '../types/media';

const ACTORS_STORAGE_KEY = 'cinemamac_actors_v1';

const STARTER_ACTOR_SEEDS: Record<string, Partial<ActorProfile>> = {
  'تیموتی شالامه': {
    originalName: 'Timothée Chalamet',
    nationality: 'آمریکا / فرانسه',
    bio: 'بازیگر آمریکایی-فرانسوی شناخته‌شده برای نقش‌آفرینی در آثار درام و علمی‌تخیلی از جمله تلماسه و مرا با نامت صدا بزن.',
  },
  'زندایا': {
    originalName: 'Zendaya',
    nationality: 'آمریکا',
    bio: 'بازیگر و خواننده آمریکایی برنده جایزه امی، مشهور برای حضور در مجموعه تلماسه و سریال یوفوریا.',
  },
  'رایان گاسلینگ': {
    originalName: 'Ryan Gosling',
    nationality: 'کانادا',
    bio: 'بازیگر نامزد جایزه اسکار با نقش‌های ماندگار در راندن، بلید رانر ۲۰۴۹ و لا لا لند.',
  },
  'آدام اسکات': {
    originalName: 'Adam Scott',
    nationality: 'آمریکا',
    bio: 'بازیگر و کمدین آمریکایی، نقش اول سریال تحسین‌شده جداسازی (Severance).',
  },
  'لوئیس هافمن': {
    originalName: 'Louis Hofmann',
    nationality: 'آلمان',
    bio: 'بازیگر آلمانی شناخته‌شده برای نقش یوناس کانوالد در سریال معمایی تاریک (Dark).',
  },
};

export function normalizeActorKey(name: string): string {
  return name.trim().toLowerCase().replace(/\s+/g, ' ');
}

export function buildActorsFromLibrary(
  existingActors: ActorProfile[],
  library: MediaItem[]
): ActorProfile[] {
  const map = new Map<string, ActorProfile>();
  for (const actor of existingActors) {
    map.set(normalizeActorKey(actor.name), actor);
  }

  let nextOrder =
    existingActors.reduce((max, a) => Math.max(max, a.customOrder || 0), 0) + 1;

  for (const item of library) {
    for (const member of item.cast) {
      const cleanName = member.name.trim();
      if (!cleanName) continue;
      const key = normalizeActorKey(cleanName);
      if (!map.has(key)) {
        const seed = STARTER_ACTOR_SEEDS[cleanName];
        map.set(key, {
          id: `actor-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
          name: cleanName,
          originalName: seed?.originalName || '',
          photoUrl: seed?.photoUrl || '',
          bio: seed?.bio || '',
          nationality: seed?.nationality || '',
          tmdbPersonId: null,
          customOrder: nextOrder++,
          createdAt: Date.now(),
        });
      }
    }
  }

  return Array.from(map.values()).sort((a, b) => a.customOrder - b.customOrder);
}

export function loadActors(library: MediaItem[]): ActorProfile[] {
  try {
    const raw = localStorage.getItem(ACTORS_STORAGE_KEY);
    if (!raw) {
      const seeded = buildActorsFromLibrary([], library);
      localStorage.setItem(ACTORS_STORAGE_KEY, JSON.stringify(seeded));
      return seeded;
    }
    const parsed = JSON.parse(raw);
    if (Array.isArray(parsed)) {
      return buildActorsFromLibrary(parsed, library);
    }
    return buildActorsFromLibrary([], library);
  } catch {
    return buildActorsFromLibrary([], library);
  }
}

export function saveActors(actors: ActorProfile[]): void {
  try {
    localStorage.setItem(ACTORS_STORAGE_KEY, JSON.stringify(actors));
  } catch {
    // Ignore storage quota issues
  }
}

export function getWorksForActor(actor: Pick<ActorProfile, 'name' | 'originalName'>, library: MediaItem[]): MediaItem[] {
  const targets = [actor.name, actor.originalName]
    .filter((v): v is string => Boolean(v && v.trim()))
    .map((v) => normalizeActorKey(v));

  if (targets.length === 0) return [];

  return library.filter((item) =>
    item.cast.some((member) => {
      const mKey = normalizeActorKey(member.name);
      return targets.includes(mKey);
    })
  );
}
