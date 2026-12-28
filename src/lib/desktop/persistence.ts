import type {
  ActorProfile,
  MediaItem,
  StorageDrive,
} from '../../types/media';
import type { SiteProfile } from '../../types/siteProfile';
import { invokeCommand, isDesktop, toDisplayError } from './tauri';
import type { DesktopSnapshot } from './types';

const LEGACY_KEYS = {
  library: 'cinemamac_library_v1',
  drives: 'cinemamac_drives_v1',
  actors: 'cinemamac_actors_v1',
  siteProfiles: 'cinemamac_site_profiles_v1',
} as const;

const MIGRATED_KEY = 'cinemamac_desktop_migrated_v1';

function readLegacyArray<T>(key: string): T[] {
  try {
    const raw = localStorage.getItem(key);
    if (!raw) return [];
    const parsed: unknown = JSON.parse(raw);
    return Array.isArray(parsed) ? (parsed as T[]) : [];
  } catch {
    return [];
  }
}

/**
 * خواندن کل وضعیت از SQLite. اگر پایگاه‌داده در اولین اجرا خالی باشد،
 * داده‌های نسخه وب (localStorage) یک‌بار منتقل و سپس برگردانده می‌شوند.
 */
export async function loadDesktopSnapshot(): Promise<DesktopSnapshot | null> {
  if (!isDesktop()) return null;

  try {
    const snapshot = await invokeCommand<DesktopSnapshot>('load_app_snapshot');
    const isFreshDatabase =
      snapshot.library.length === 0 &&
      snapshot.drives.length === 0 &&
      snapshot.actors.length === 0 &&
      snapshot.siteProfiles.length === 0;

    if (!isFreshDatabase) return snapshot;

    const legacy: DesktopSnapshot = {
      library: readLegacyArray<MediaItem>(LEGACY_KEYS.library),
      drives: readLegacyArray<StorageDrive>(LEGACY_KEYS.drives),
      actors: readLegacyArray<ActorProfile>(LEGACY_KEYS.actors),
      siteProfiles: readLegacyArray<SiteProfile>(LEGACY_KEYS.siteProfiles),
    };

    if (
      legacy.library.length === 0 &&
      legacy.drives.length === 0 &&
      legacy.siteProfiles.length === 0
    ) {
      return snapshot;
    }

    await persistSnapshot(legacy);
    localStorage.setItem(MIGRATED_KEY, '1');
    return legacy;
  } catch (error) {
    console.error(
      '[desktop] بارگذاری پایگاه‌داده ناموفق بود:',
      toDisplayError(error, 'خطای نامشخص')
    );
    return null;
  }
}

async function persistSnapshot(snapshot: DesktopSnapshot): Promise<void> {
  await persistDrives(snapshot.drives);
  await persistSiteProfiles(snapshot.siteProfiles);
  await persistActors(snapshot.actors);
  await persistLibrary(snapshot.library);
}

let libraryWrite = Promise.resolve(false);
export function persistLibrary(items: MediaItem[]): Promise<boolean> {
  libraryWrite = libraryWrite.then(() => writeLibrary(items));
  return libraryWrite;
}
async function writeLibrary(items: MediaItem[]): Promise<boolean> {
  if (!isDesktop()) return false;
  try {
    await invokeCommand<number>('save_library', { items });
    return true;
  } catch (error) {
    console.error(
      '[desktop] ذخیره آرشیو در SQLite ناموفق بود:',
      toDisplayError(error, 'خطای نامشخص')
    );
    return false;
  }
}

export async function persistDrives(drives: StorageDrive[]): Promise<void> {
  if (!isDesktop()) return;
  try {
    const existing = await invokeCommand<StorageDrive[]>('list_drives');
    const keep = new Set(drives.map((drive) => drive.id));
    for (const drive of existing) {
      if (!keep.has(drive.id)) {
        await invokeCommand('delete_drive', { id: drive.id });
      }
    }
    for (const drive of drives) {
      await invokeCommand('save_drive_config', { drive });
    }
  } catch (error) {
    console.error(
      '[desktop] ذخیره هاردها ناموفق بود:',
      toDisplayError(error, 'خطای نامشخص')
    );
  }
}

export async function persistActors(actors: ActorProfile[]): Promise<void> {
  if (!isDesktop()) return;
  try {
    const existing = await invokeCommand<ActorProfile[]>('list_actors');
    const keep = new Set(actors.map((actor) => actor.id));
    for (const actor of existing) {
      if (!keep.has(actor.id)) {
        await invokeCommand('delete_actor', { actorId: actor.id });
      }
    }
    for (const actor of actors) {
      await invokeCommand('upsert_actor', { actor });
    }
  } catch (error) {
    console.error(
      '[desktop] ذخیره بازیگران ناموفق بود:',
      toDisplayError(error, 'خطای نامشخص')
    );
  }
}

export async function persistSiteProfiles(profiles: SiteProfile[]): Promise<void> {
  if (!isDesktop()) return;
  try {
    await invokeCommand<number>('save_site_profiles', { profiles });
  } catch (error) {
    console.error(
      '[desktop] ذخیره الگوهای سایت ناموفق بود:',
      toDisplayError(error, 'خطای نامشخص')
    );
  }
}
