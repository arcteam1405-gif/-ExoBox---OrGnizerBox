import { useEffect } from 'react';
import { X } from 'lucide-react';
import type { MediaItem, StorageDrive } from '../types/media';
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
