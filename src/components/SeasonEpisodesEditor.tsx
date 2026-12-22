import { Plus, Trash2 } from 'lucide-react';
import type { SeasonInfo } from '../types/media';
import {
  deriveInitialSeasons,
  resizeSeasonsList,
  syncSeriesSeasons,
} from '../utils/seasons';

interface SeasonEpisodesEditorProps {
  seasons?: SeasonInfo[];
  seasonsCount?: number | null;
  episodesCount?: number | null;
  onChange: (next: {
    seasons: SeasonInfo[];
    seasonsCount: number | null;
    episodesCount: number | null;
  }) => void;
}

export function SeasonEpisodesEditor({
  seasons,
  seasonsCount,
  episodesCount,
  onChange,
}: SeasonEpisodesEditorProps) {
  const list = deriveInitialSeasons(seasons, seasonsCount, episodesCount);
  const totalEpisodes = list.reduce((sum, s) => sum + (s.episodeCount || 0), 0);

  const commitList = (nextList: SeasonInfo[]) => {
    onChange(syncSeriesSeasons(nextList));
  };

  const handleSeasonCountInput = (raw: string) => {
    if (!raw.trim()) {
      commitList([]);
      return;
    }
    const num = Number(raw);
    if (!Number.isFinite(num) || num < 0) return;
    commitList(resizeSeasonsList(list, num));
  };

  const handleEpisodeChange = (index: number, raw: string) => {
    const ep = raw.trim() === '' ? 0 : Math.max(0, Math.floor(Number(raw) || 0));
    const next = list.map((s, idx) =>
      idx === index ? { ...s, episodeCount: ep } : s
    );
    commitList(next);
  };

  const handleAddSeason = () => {
    const nextNum = list.length + 1;
    commitList([...list, { seasonNumber: nextNum, episodeCount: 0 }]);
  };

  const handleRemoveSeason = (index: number) => {
    const filtered = list
      .filter((_, idx) => idx !== index)
      .map((s, idx) => ({ ...s, seasonNumber: idx + 1 }));
    commitList(filtered);
  };

  return (
    <div className="rounded-xl border border-white/[0.08] bg-[#16181f] p-3 space-y-2.5">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2 min-w-0">
          <span className="text-[11.5px] font-medium text-white/75">
            فصل‌ها و قسمت‌های هر فصل
          </span>
          {list.length > 0 ? (
            <span className="font-mono-num text-[11px] text-white/45">
              ({list.length} فصل · مجموع {totalEpisodes} قسمت)
            </span>
          ) : null}
        </div>

        <div className="flex items-center gap-2">
          <div className="flex items-center gap-1.5">
            <label className="text-[11px] text-white/45">تعداد فصل:</label>
            <input
              type="number"
              min={0}
              max={50}
              dir="ltr"
              value={list.length || ''}
              onChange={(e) => handleSeasonCountInput(e.target.value)}
              placeholder="0"
              className="font-mono-num w-14 rounded-md border border-white/[0.1] bg-[#111318] px-2 py-1 text-center text-[12px] text-white focus:border-[#0a84ff] focus:outline-none"
            />
          </div>

          <button
            type="button"
            onClick={handleAddSeason}
            className="inline-flex items-center gap-1 rounded-md border border-white/[0.1] bg-white/[0.06] px-2 py-1 text-[11px] font-medium text-white/85 hover:bg-[#0a84ff] hover:border-[#0a84ff] hover:text-white transition-colors"
          >
            <Plus className="h-3 w-3" />
            <span>افزودن فصل</span>
          </button>
        </div>
      </div>

      {list.length > 0 ? (
        <div className="grid grid-cols-2 sm:grid-cols-3 gap-2">
          {list.map((season, idx) => (
            <div
              key={season.seasonNumber}
              className="group flex items-center justify-between gap-1.5 rounded-lg border border-white/[0.08] bg-[#111318] px-2.5 py-1.5"
            >
              <span className="text-[11.5px] font-medium text-white/75 shrink-0">
                فصل {season.seasonNumber}
              </span>
              <div className="flex items-center gap-1 min-w-0">
                <input
                  type="number"
                  min={0}
                  max={999}
                  dir="ltr"
                  value={season.episodeCount || ''}
                  onChange={(e) => handleEpisodeChange(idx, e.target.value)}
                  placeholder="0"
                  aria-label={`تعداد قسمت فصل ${season.seasonNumber}`}
                  className="font-mono-num w-12 rounded border border-white/[0.08] bg-[#181a21] px-1.5 py-0.5 text-center text-[12px] text-white focus:border-[#0a84ff] focus:outline-none"
                />
                <span className="text-[10.5px] text-white/40 shrink-0">قسمت</span>
                <button
                  type="button"
                  onClick={() => handleRemoveSeason(idx)}
                  title={`حذف فصل ${season.seasonNumber}`}
                  className="rounded p-0.5 text-white/25 hover:bg-white/[0.08] hover:text-rose-400 transition-colors"
                >
                  <Trash2 className="h-3 w-3" />
                </button>
              </div>
            </div>
          ))}
        </div>
      ) : (
        <p className="text-[11px] text-white/40">
          تعداد فصل را وارد کنید یا «افزودن فصل» را بزنید تا تعداد قسمت هر فصل را جداگانه تنظیم کنید.
        </p>
      )}
    </div>
  );
}
