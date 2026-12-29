import { useEffect } from 'react';
import { X } from 'lucide-react';
import type { MediaItem, StorageDrive } from '../types/media';
import {
  uniquePhysicalVersions,
  versionDisplayName,
  versionPathLabel,
} from '../utils/libraryVersions';
import { PreviewInspector } from './PreviewInspector';

interface MovieDetailsDrawerProps {
  item: MediaItem | null;
  drives: StorageDrive[];
  onUpdate: (item: MediaItem) => void;
  onDelete: (id: string) => void;
  onSyncTmdb: (item: MediaItem) => void;
  onOpenTrailerModal: (item: MediaItem) => void;
  onFilterByGenre: (genre: string) => void;
  onSelectActor: (name: string) => void;
  onOpenInOrganizer: (item: MediaItem) => void;
  /** All physical versions of the same work (empty or single = no list). */
  versions?: MediaItem[];
  onSelectVersion?: (item: MediaItem) => void;
  /** All episode records of the selected series card. */
  episodes?: MediaItem[];
  onSelectEpisode?: (item: MediaItem) => void;
  onClose: () => void;
}

export function MovieDetailsDrawer({
  item,
  drives,
  onUpdate,
  onDelete,
  onSyncTmdb,
  onOpenTrailerModal,
  onFilterByGenre,
  onSelectActor,
  onOpenInOrganizer,
  versions,
  onSelectVersion,
  episodes,
  onSelectEpisode,
  onClose,
}: MovieDetailsDrawerProps) {
  useEffect(() => {
    if (!item) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [item, onClose]);

  if (!item) return null;
  const physicalVersions = versions ? uniquePhysicalVersions(versions) : [];
  const seriesEpisodes = episodes && episodes.length > 1 ? episodes : [];

  return (
    <div
      className="fixed inset-0 z-[60] flex justify-start bg-black/55 backdrop-blur-[2px]"
      onClick={onClose}
      role="dialog"
      aria-modal="true"
      aria-label={`جزئیات ${item.title}`}
    >
      <div
        className="relative flex h-full w-full max-w-[460px] flex-col border-l"
        style={{ background: 'var(--surface)', borderColor: 'var(--border-strong)', boxShadow: '12px 0 40px rgba(0,0,0,0.35)' }}
        onClick={(event) => event.stopPropagation()}
      >
        <div className="flex h-full min-h-0 flex-1 flex-col">
          {physicalVersions.length > 1 ? (
            <div dir="rtl" className="border-b px-5 py-3" style={{ borderColor: 'var(--border-strong)' }}>
              <p className="mb-2 text-[12px] font-semibold text-white/80">
                {physicalVersions.length} نسخه فیزیکی این اثر
              </p>
              <div className="flex flex-col gap-1.5">
                {physicalVersions.map((version) => (
                  <button
                    key={version.id}
                    type="button"
                    onClick={() => onSelectVersion?.(version)}
                    title={versionPathLabel(version)}
                    className={`flex items-center justify-between gap-2 rounded-lg border px-3 py-1.5 text-right text-[12px] ${
                      version.id === item.id
                        ? 'border-[#2997d5] bg-[#2997d5]/15 text-white'
                        : 'border-white/[0.08] bg-white/[0.03] text-white/75 hover:bg-white/[0.07]'
                    }`}
                  >
                    <span className="truncate">{versionDisplayName(version)}</span>
                    <span className="shrink-0 font-mono-num text-[11px] text-white/50">
                      {version.year ?? ''}
                      {version.mediaFiles?.format ? ` · ${version.mediaFiles.format}` : ''}
                    </span>
                  </button>
                ))}
              </div>
            </div>
          ) : null}
          {seriesEpisodes.length > 0 ? (
            <div dir="rtl" className="max-h-[38vh] overflow-y-auto border-b px-5 py-3 exo-scroll" style={{ borderColor: 'var(--border-strong)' }}>
              <p className="mb-2 text-[12px] font-semibold text-white/80">
                {seriesEpisodes.length.toLocaleString('fa-IR')} قسمت این سریال
              </p>
              <div className="flex flex-col gap-1">
                {seriesEpisodes.map((episode) => (
                  <button
                    key={episode.id}
                    type="button"
                    onClick={() => onSelectEpisode?.(episode)}
                    className={`flex items-center justify-between gap-2 rounded-lg border px-3 py-1.5 text-right text-[12px] ${
                      episode.id === item.id
                        ? 'border-[#2997d5] bg-[#2997d5]/15 text-white'
                        : 'border-white/[0.08] bg-white/[0.03] text-white/75 hover:bg-white/[0.07]'
                    }`}
                  >
                    <span className="truncate">
                      {episode.seasonNumber != null || episode.episodeNumber != null
                        ? `فصل ${(episode.seasonNumber ?? 1).toLocaleString('fa-IR')} · قسمت ${(episode.episodeNumber ?? 0).toLocaleString('fa-IR')}`
                        : episode.mediaFiles?.primaryFileName || episode.folderName || episode.title}
                    </span>
                    <span className="shrink-0 font-mono-num text-[11px] text-white/50">
                      {episode.mediaFiles?.primaryFileName || ''}
                    </span>
                  </button>
                ))}
              </div>
            </div>
          ) : null}
          <PreviewInspector
            item={item}
            drives={drives}
            onUpdate={onUpdate}
            onDelete={onDelete}
            onSyncTmdb={onSyncTmdb}
            onOpenTrailerModal={onOpenTrailerModal}
            onFilterByGenre={(genre) => {
              onFilterByGenre(genre);
              onClose();
            }}
            onSelectActor={(actorName) => {
              onSelectActor(actorName);
              onClose();
            }}
            onOpenInOrganizer={(target) => {
              onOpenInOrganizer(target);
              onClose();
            }}
            onCloseMobile={onClose}
          />
        </div>
      </div>
    </div>
  );
}
