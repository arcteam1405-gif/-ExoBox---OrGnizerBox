import { useEffect, useState } from 'react';
import {
  AlertTriangle,
  CheckCircle2,
  ChevronDown,
  ChevronLeft,
  EyeOff,
  FolderOpen,
  Pencil,
  RotateCcw,
} from 'lucide-react';
import {
  AUDIO_LABELS,
  STATUS_LABELS,
  STATUS_TONES,
  humanBytes,
  mergeDecision,
  parseTech,
  titleSourceLabel,
  validateSeasonEpisode,
  type Decision,
  type Entry,
  type LegacyFolderGroup,
  type LegacyFolderFile,
  type ManualGroupMap,
  type ManualGroupOverride,
  type ReadOnlyPreviewSummary,
  type SeriesTree,
  type SeriesTreeFile,
} from './model';

interface PanelProps {
  entries: Entry[];
  seriesTrees: SeriesTree[];
  legacyGroups: LegacyFolderGroup[];
  manualGroups: ManualGroupMap;
  onDecision: (entryPath: string, decision: Decision | null) => void;
  onManualGroup: (key: string, patch: Partial<ManualGroupOverride> | null) => void;
  onSelectEntry: (path: string) => void;
}

function entryByPathMap(entries: Entry[]): Map<string, Entry> {
  const map = new Map<string, Entry>();
  for (const entry of entries) map.set(entry.file.path, entry);
  return map;
}

function parentName(relativePath: string): string {
  const parts = relativePath.replace(/\\/g, '/').split('/').filter(Boolean);
  return parts.length > 1 ? parts[parts.length - 2] : '';
}

function seriesEntryPaths(tree: SeriesTree): Set<string> {
  const paths = new Set<string>();
  for (const season of tree.seasons) {
    for (const episode of season.episodes) {
      for (const file of episode.files) paths.add(file.sourcePath);
    }
  }
  for (const file of tree.extras) paths.add(file.sourcePath);
  return paths;
}

function versionLabel(file: SeriesTreeFile): string {
  const parts: string[] = [];
  if (file.quality !== null) parts.push(`Version ${file.quality}p`);
  parts.push(AUDIO_LABELS[file.audio]);
  return parts.join(' · ');
}

function GroupRenameControl({
  initial,
  label,
  onRename,
}: {
  initial: string;
  label: string;
  onRename: (title: string) => void;
}) {
  const [value, setValue] = useState(initial);
  useEffect(() => {
    setValue(initial);
  }, [initial]);
  return (
    <div className="flex flex-wrap items-center gap-1.5">
      <input
        value={value}
        onChange={(event) => setValue(event.target.value)}
        className="exo-input h-7 min-w-[170px] px-2 text-[11.5px]"
        placeholder={label}
        aria-label={label}
      />
      <button
        type="button"
        className="exo-btn"
        disabled={!value.trim() || value.trim() === initial.trim()}
        onClick={() => onRename(value.trim())}
      >
        <Pencil className="h-3 w-3" />
        اصلاح نام
      </button>
    </div>
  );
}

function FileManualControls({
  entry,
  showGroupControls = true,
  onDecision,
}: {
  entry: Entry;
  showGroupControls?: boolean;
  onDecision: (entryPath: string, decision: Decision | null) => void;
}) {
  const tech = parseTech(
    entry.file.fileName,
    entry.result,
    entry.file.relativePath || entry.file.path,
    entry.decision
  );
  const [seasonInput, setSeasonInput] = useState(tech.season === null ? '' : String(tech.season));
  const [episodeInput, setEpisodeInput] = useState(
    tech.episode === null ? '' : String(tech.episode)
  );
  const [targetGroup, setTargetGroup] = useState(entry.decision?.groupTitle ?? '');
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setSeasonInput(tech.season === null ? '' : String(tech.season));
    setEpisodeInput(tech.episode === null ? '' : String(tech.episode));
    setTargetGroup(entry.decision?.groupTitle ?? '');
    setError(null);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [entry.file.path, entry.decision?.season, entry.decision?.episode, entry.decision?.groupTitle]);

  const applyValues = () => {
    const checked = validateSeasonEpisode(seasonInput, episodeInput);
    if (!checked.ok) {
      setError(checked.error);
      return;
    }
    setError(null);
    onDecision(
      entry.file.path,
      mergeDecision(entry.decision, {
        manual: true,
        season: checked.season,
        episode: checked.episode,
        mediaRole: checked.episode !== null ? 'episode' : 'unknown',
        keepUnnumbered: false,
        at: Date.now(),
      })
    );
  };

  const keepUnnumbered = () => {
    setError(null);
    setSeasonInput('');
    setEpisodeInput('');
    onDecision(
      entry.file.path,
      mergeDecision(entry.decision, {
        manual: true,
        season: null,
        episode: null,
        mediaRole: 'unknown',
        keepUnnumbered: true,
        at: Date.now(),
      })
    );
  };

  const moveToGroup = () => {
    const target = targetGroup.trim();
    if (!target) {
      setError('نام گروه مقصد را وارد کنید.');
      return;
    }
    setError(null);
    onDecision(
      entry.file.path,
      mergeDecision(entry.decision, {
        manual: true,
        groupKey: target,
        groupTitle: target,
        removedFromGroup: false,
        at: Date.now(),
      })
    );
  };

  return (
    <div className="mt-1.5 space-y-1.5 rounded-md p-2" style={{ background: 'var(--elevated)' }}>
      <div className="flex flex-wrap items-end gap-1.5">
        <label className="text-[10px] text-[color:var(--text-secondary)]">
          فصل
          <input
            value={seasonInput}
            onChange={(event) => setSeasonInput(event.target.value.replace(/[^0-9۰-۹٠-٩]/g, ''))}
            inputMode="numeric"
            className="exo-input mt-0.5 h-7 w-16 px-1.5 text-[11px]"
            placeholder="نامشخص"
            aria-label={`فصل ${entry.file.fileName}`}
          />
        </label>
        <label className="text-[10px] text-[color:var(--text-secondary)]">
          قسمت
          <input
            value={episodeInput}
            onChange={(event) => setEpisodeInput(event.target.value.replace(/[^0-9۰-۹٠-٩]/g, ''))}
            inputMode="numeric"
            className="exo-input mt-0.5 h-7 w-16 px-1.5 text-[11px]"
            placeholder="نامشخص"
            aria-label={`قسمت ${entry.file.fileName}`}
          />
        </label>
        <button type="button" className="exo-btn h-7 text-[11px]" onClick={applyValues}>
          ذخیره فصل/قسمت
        </button>
        <button type="button" className="exo-btn h-7 text-[11px]" onClick={keepUnnumbered}>
          بدون شماره نگه دار
        </button>
        {entry.decision?.keepUnnumbered ? (
          <span className="exo-badge">بدون شماره (دستی)</span>
        ) : null}
      </div>
      {showGroupControls ? (
        <div className="flex flex-wrap items-center gap-1.5">
          <input
            value={targetGroup}
            onChange={(event) => setTargetGroup(event.target.value)}
            className="exo-input h-7 min-w-[140px] px-2 text-[11px]"
            placeholder="انتقال به گروه (نام گروه مقصد)"
            aria-label={`گروه مقصد ${entry.file.fileName}`}
          />
          <button type="button" className="exo-btn h-7 text-[11px]" onClick={moveToGroup}>
            انتقال به گروه
          </button>
          {entry.decision?.removedFromGroup ? (
            <button
              type="button"
              className="exo-btn h-7 text-[11px]"
              onClick={() =>
                onDecision(
                  entry.file.path,
                  mergeDecision(entry.decision, { removedFromGroup: false, at: Date.now() })
                )
              }
            >
              بازگردانی به گروه
            </button>
          ) : (
            <button
              type="button"
              className="exo-btn h-7 text-[11px]"
              onClick={() =>
                onDecision(
                  entry.file.path,
                  mergeDecision(entry.decision, { removedFromGroup: true, at: Date.now() })
                )
              }
            >
              خارج کردن از گروه
            </button>
          )}
        </div>
      ) : null}
      {error ? (
        <p className="flex items-center gap-1 text-[10.5px] text-red-300">
          <AlertTriangle className="h-3 w-3 shrink-0" />
          {error}
        </p>
      ) : null}
    </div>
  );
}

function SeriesTreeCard({
  tree,
  entries,
  onDecision,
}: {
  tree: SeriesTree;
  entries: Entry[];
  onDecision: (entryPath: string, decision: Decision | null) => void;
}) {
  const [open, setOpen] = useState(true);
  const [openSeasons, setOpenSeasons] = useState<Record<string, boolean>>({});
  const paths = seriesEntryPaths(tree);
  const treeEntries = entries.filter((entry) => paths.has(entry.file.path));
  const firstEntry = treeEntries[0] ?? null;
  const firstResult = firstEntry?.result ?? null;
  const qualities = Array.from(
    new Set(
      tree.seasons
        .flatMap((season) => season.episodes)
        .flatMap((episode) => episode.files)
        .concat(tree.extras)
        .map((file) => file.quality)
        .filter((quality): quality is number => quality !== null)
    )
  ).sort((left, right) => right - left);
  const formats = Array.from(
    new Set(
      treeEntries
        .map((entry) => entry.file.fileName.split('.').pop()?.toLowerCase())
        .filter((value): value is string => Boolean(value))
    )
  ).sort();
  const folders = Array.from(
    new Set(
      treeEntries
        .map((entry) => parentName(entry.file.relativePath || entry.file.path))
        .filter(Boolean)
    )
  );
  const numbered = tree.seasons
    .flatMap((season) => season.episodes)
    .filter((episode) => episode.episode !== null).length;
  const unnumbered = tree.seasons
    .flatMap((season) => season.episodes)
    .filter((episode) => episode.episode === null).length;
  const totalBytes = treeEntries.reduce((sum, entry) => sum + entry.file.sizeBytes, 0);
  const knownSeasons = tree.seasons.filter((season) => season.season !== null).length;
  const confidence = firstEntry?.confidence ?? 0;
  const allConfirmed =
    treeEntries.length > 0 &&
    treeEntries.every(
      (entry) => entry.decision?.action === 'confirm' && entry.decision.manual && entry.decision.title
    );

  const confirmGroup = () => {
    for (const entry of treeEntries) {
      if (!entry.chosen) continue;
      onDecision(
        entry.file.path,
        mergeDecision(entry.decision, {
          action: 'confirm',
          title: entry.chosen,
          manual: true,
          at: Date.now(),
        })
      );
    }
  };

  const ignoreGroup = () => {
    for (const entry of treeEntries) {
      onDecision(
        entry.file.path,
        mergeDecision(entry.decision, { action: 'ignore', manual: true, at: Date.now() })
      );
    }
  };

  return (
    <div className="exo-surface overflow-hidden">
      <div className="flex flex-wrap items-start justify-between gap-2 border-b p-2.5" style={{ borderColor: 'var(--border)' }}>
        <button
          type="button"
          className="flex min-w-0 flex-1 items-start gap-2 text-right"
          onClick={() => setOpen((value) => !value)}
          aria-expanded={open}
        >
          {open ? (
            <ChevronDown className="mt-0.5 h-3.5 w-3.5 shrink-0" />
          ) : (
            <ChevronLeft className="mt-0.5 h-3.5 w-3.5 shrink-0" />
          )}
          <span className="min-w-0">
            <span className="flex flex-wrap items-center gap-1.5 text-[12.5px] font-semibold">
              {tree.title}
              {tree.originalTitle ? (
                <span className="font-latin text-[11px]" style={{ color: 'var(--text-secondary)' }}>
                  {tree.originalTitle}
                </span>
              ) : null}
              <span className="exo-badge exo-badge-accent">سریال</span>
              {allConfirmed ? <span className="exo-badge exo-badge-success">تأییدشده</span> : null}
              {tree.seasons.some((season) => season.season === null) ? (
                <span className="exo-badge exo-badge-warning">Unassigned Episodes</span>
              ) : null}
              {knownSeasons === 0 ? <span className="exo-badge">فصل نامشخص</span> : null}
            </span>
            <span className="mt-0.5 block text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
              نام اصلی پوشه: {folders.join('، ') || '—'} · فایل ویدئویی: {tree.filesCount.toLocaleString('fa-IR')}
              {' · '}فصل‌ها: {knownSeasons.toLocaleString('fa-IR')}
              {' · '}قسمت شماره‌دار: {numbered.toLocaleString('fa-IR')}
              {' · '}قسمت بدون شماره: {unnumbered.toLocaleString('fa-IR')}
              {' · '}حجم: {humanBytes(totalBytes)}
            </span>
            <span className="mt-0.5 block text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
              فرمت‌ها: {formats.length ? formats.join('، ') : 'نامشخص'}
              {' · '}نسخه‌ها: {qualities.length ? qualities.map((quality) => `${quality}p`).join('، ') : 'نامشخص'}
              {' · '}اطمینان: {Math.round(confidence * 100).toLocaleString('fa-IR')}٪
              {' · '}منبع عنوان: {titleSourceLabel(firstResult?.titleSource)}
              {firstResult?.reason ? ` · علت: ${firstResult.reason}` : ''}
            </span>
          </span>
        </button>
        <div className="flex flex-wrap items-center gap-1">
          <button type="button" className="exo-btn h-7 text-[11px]" onClick={confirmGroup}>
            <CheckCircle2 className="h-3 w-3" />
            تأیید گروه
          </button>
          <button type="button" className="exo-btn h-7 text-[11px]" onClick={ignoreGroup}>
            <EyeOff className="h-3 w-3" />
            نادیده گرفتن موقت گروه
          </button>
        </div>
      </div>
      {open ? (
        <div className="space-y-2 p-2.5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <GroupRenameControl
              initial={tree.title}
              label="نام سریال"
              onRename={(newTitle) => {
                for (const entry of treeEntries) {
                  if (!entry.chosen) continue;
                  onDecision(
                    entry.file.path,
                    mergeDecision(entry.decision, {
                      action: 'confirm',
                      title: { ...entry.chosen, titleFa: newTitle },
                      manual: true,
                      at: Date.now(),
                    })
                  );
                }
              }}
            />
            <span className="text-[10px]" style={{ color: 'var(--text-muted)' }}>
              مسیرهای منبع: {treeEntries.length.toLocaleString('fa-IR')} مسیر
            </span>
          </div>
          {tree.seasons.map((seasonNode) => {
            const isOpen = openSeasons[seasonNode.key] ?? true;
            const label =
              seasonNode.season === null
                ? 'Unassigned Episodes / قسمت‌های بدون فصل'
                : `Season ${String(seasonNode.season).padStart(2, '0')} / فصل ${seasonNode.season}`;
            return (
              <div key={seasonNode.key} className="rounded-md border" style={{ borderColor: 'var(--border)' }}>
                <button
                  type="button"
                  className="flex w-full items-center justify-between gap-2 px-2.5 py-1.5 text-right text-[11.5px] font-medium"
                  onClick={() =>
                    setOpenSeasons((prev) => ({ ...prev, [seasonNode.key]: !isOpen }))
                  }
                  aria-expanded={isOpen}
                >
                  <span className="flex items-center gap-1.5">
                    {isOpen ? <ChevronDown className="h-3 w-3" /> : <ChevronLeft className="h-3 w-3" />}
                    {label}
                  </span>
                  <span className="font-mono-num text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
                    {seasonNode.episodes.length.toLocaleString('fa-IR')} قسمت
                  </span>
                </button>
                {isOpen ? (
                  <div className="space-y-1.5 border-t p-2" style={{ borderColor: 'var(--border)' }}>
                    {seasonNode.episodes.map((episodeNode) => (
                      <div key={episodeNode.key} className="rounded-md p-2" style={{ background: 'var(--elevated)' }}>
                        <p className="text-[11.5px] font-medium">
                          {episodeNode.episode === null
                            ? 'قسمت بدون شماره / Unassigned'
                            : `Episode ${String(episodeNode.episode).padStart(2, '0')} / قسمت ${episodeNode.episode}`}
                          <span className="mr-2 text-[10px]" style={{ color: 'var(--text-muted)' }}>
                            {episodeNode.files.length.toLocaleString('fa-IR')} نسخه
                          </span>
                        </p>
                        <div className="mt-1 space-y-1.5">
                          {episodeNode.files.map((file) => {
                            const entry = treeEntries.find((item) => item.file.path === file.sourcePath);
                            if (!entry) return null;
                            return (
                              <div key={`${file.itemId}-${file.sourcePath}`} className="rounded border p-1.5" style={{ borderColor: 'var(--border)' }}>
                                <div className="flex flex-wrap items-start justify-between gap-2">
                                  <div className="min-w-0">
                                    <p className="truncate text-[11.5px]" dir="ltr">{file.fileName}</p>
                                    <p className="mt-0.5 text-[10px]" style={{ color: 'var(--text-muted)' }}>
                                      {versionLabel(file)}
                                      {' · '}
                                      {entry.file.fileName.split('.').pop()?.toUpperCase() ?? '—'}
                                      {' · '}
                                      {humanBytes(entry.file.sizeBytes)}
                                      {' · '}
                                      ترتیب پیشنهادی: {episodeNode.episode ?? 'طبیعی'}
                                    </p>
                                    <p className="mt-0.5 break-all font-latin text-[10px]" dir="ltr" style={{ color: 'var(--text-muted)' }}>
                                      {file.sourcePath}
                                    </p>
                                  </div>
                                  <button
                                    type="button"
                                    className="exo-btn h-7 text-[10.5px]"
                                    onClick={() => onDecision(entry.file.path, null)}
                                  >
                                    حذف تصمیم
                                  </button>
                                </div>
                                <FileManualControls entry={entry} showGroupControls={false} onDecision={onDecision} />
                              </div>
                            );
                          })}
                        </div>
                      </div>
                    ))}
                  </div>
                ) : null}
              </div>
            );
          })}
          {tree.extras.length > 0 ? (
            <p className="text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
              فایل‌های اضافی/تریلر (بدون شماره قسمت): {tree.extras.map((file) => file.fileName).join('، ')}
            </p>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}

function LegacyFileRow({
  file,
  order,
  entry,
  onDecision,
  onSelectEntry,
}: {
  file: LegacyFolderFile;
  order: number;
  entry: Entry | undefined;
  onDecision: (entryPath: string, decision: Decision | null) => void;
  onSelectEntry: (path: string) => void;
}) {
  if (!entry) return null;
  return (
    <div className="rounded-md border p-2" style={{ borderColor: 'var(--border)', background: 'var(--elevated)' }}>
      <div className="flex flex-wrap items-start justify-between gap-2">
        <div className="min-w-0">
          <p className="text-[11.5px] font-medium" dir="ltr">
            {file.name}
          </p>
          <p className="mt-0.5 flex flex-wrap gap-x-2.5 text-[10px]" style={{ color: 'var(--text-muted)' }}>
            <span className="font-mono-num">ترتیب پیشنهادی: {order.toLocaleString('fa-IR')}</span>
            <span>
              {file.originalNumber !== null
                ? `شماره اصلی فایل: ${file.originalNumber.toLocaleString('fa-IR')}`
                : 'شماره اصلی: ندارد'}
            </span>
            <span>شماره قسمت: تعیین‌نشده (جعلی ساخته نمی‌شود)</span>
            <span className="font-mono-num">{humanBytes(entry.file.sizeBytes)}</span>
            <span>{entry.file.fileName.split('.').pop()?.toUpperCase() ?? '—'}</span>
          </p>
          <p className="mt-0.5 break-all font-latin text-[10px]" dir="ltr" style={{ color: 'var(--text-muted)' }}>
            {entry.file.path}
          </p>
        </div>
        <div className="flex shrink-0 items-center gap-1">
          <button type="button" className="exo-btn h-7 text-[10.5px]" onClick={() => onSelectEntry(entry.file.path)}>
            <FolderOpen className="h-3 w-3" />
            بررسی تطبیق
          </button>
        </div>
      </div>
      <FileManualControls entry={entry} onDecision={onDecision} />
    </div>
  );
}

function LegacyGroupCard({
  group,
  entryMap,
  onDecision,
  onManualGroup,
  onSelectEntry,
}: {
  group: LegacyFolderGroup;
  entryMap: Map<string, Entry>;
  onDecision: (entryPath: string, decision: Decision | null) => void;
  onManualGroup: (key: string, patch: Partial<ManualGroupOverride> | null) => void;
  onSelectEntry: (path: string) => void;
}) {
  const [open, setOpen] = useState(true);
  return (
    <div className="exo-surface overflow-hidden" style={group.ignored ? { opacity: 0.6 } : undefined}>
      <div className="flex flex-wrap items-start justify-between gap-2 border-b p-2.5" style={{ borderColor: 'var(--border)' }}>
        <button
          type="button"
          className="flex min-w-0 flex-1 items-start gap-2 text-right"
          onClick={() => setOpen((value) => !value)}
          aria-expanded={open}
        >
          {open ? (
            <ChevronDown className="mt-0.5 h-3.5 w-3.5 shrink-0" />
          ) : (
            <ChevronLeft className="mt-0.5 h-3.5 w-3.5 shrink-0" />
          )}
          <span className="min-w-0">
            <span className="flex flex-wrap items-center gap-1.5 text-[12.5px] font-semibold">
              {group.folderTitle}
              {group.jalaliYear !== null ? (
                <span className="font-mono-num exo-badge">سال شمسی {group.jalaliYear}</span>
              ) : null}
              <span className={`exo-badge ${group.seriesLikely ? 'exo-badge-accent' : ''}`}>
                {group.seriesLikely ? 'گروه سریال' : 'گروه نامشخص'}
              </span>
              {group.confirmed ? (
                <span className="exo-badge exo-badge-success">تأییدشده</span>
              ) : group.needsReview ? (
                <span className="exo-badge exo-badge-warning">نیازمند بررسی</span>
              ) : null}
              {group.ignored ? <span className="exo-badge">نادیده‌گرفته‌شده</span> : null}
              {group.mixedExtensions ? <span className="exo-badge">چند فرمت</span> : null}
            </span>
            <span className="mt-0.5 block text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
              نام اصلی پوشه: {group.originalFolderName}
              {' · '}فایل ویدئویی: {group.files.length.toLocaleString('fa-IR')}
              {' · '}فصل‌ها: {group.seasonCount.toLocaleString('fa-IR')}
              {' · '}قسمت شماره‌دار: {group.numberedEpisodeCount.toLocaleString('fa-IR')}
              {' · '}بدون شماره: {group.unnumberedEpisodeCount.toLocaleString('fa-IR')}
              {' · '}حجم: {humanBytes(group.totalBytes)}
            </span>
            <span className="mt-0.5 block text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
              فرمت‌ها: {group.extensions.length ? group.extensions.map((ext) => ext.toUpperCase()).join('، ') : 'نامشخص'}
              {' · '}نسخه‌ها: {group.qualities.length ? group.qualities.map((quality) => `${quality}p`).join('، ') : 'نامشخص'}
              {' · '}ترتیب نمایش: طبیعی ({group.files.map((file) => file.name).join('، ') || '—'})
            </span>
            <span className="mt-0.5 block text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
              اطمینان: {Math.round(group.confidence * 100).toLocaleString('fa-IR')}٪
              {' · '}منبع عنوان: {titleSourceLabel(group.titleSource)}
              {' · '}علت: {group.reason || (group.seriesLikely ? 'گروه‌بندی شواهد پوشه' : 'شاهد کافی سریال‌بودن نیست')}
            </span>
            {group.missingNumbers.length > 0 ? (
              <span className="mt-0.5 block text-[10.5px]" style={{ color: 'var(--warning)' }}>
                شماره‌های گمشده: {group.missingNumbers.map((n) => n.toLocaleString('fa-IR')).join('، ')}
                {' '}— شماره‌گذاری مجدد انجام نمی‌شود.
              </span>
            ) : null}
          </span>
        </button>
        <div className="flex flex-wrap items-center gap-1">
          {group.confirmed ? (
            <button
              type="button"
              className="exo-btn h-7 text-[11px]"
              onClick={() => onManualGroup(group.folderKey, { confirmed: false, ignored: false, updatedAt: Date.now() })}
            >
              <RotateCcw className="h-3 w-3" />
              لغو تأیید
            </button>
          ) : (
            <button
              type="button"
              className="exo-btn h-7 text-[11px]"
              onClick={() => onManualGroup(group.folderKey, { confirmed: true, ignored: false, updatedAt: Date.now() })}
            >
              <CheckCircle2 className="h-3 w-3" />
              تأیید گروه
            </button>
          )}
          {group.ignored ? (
            <button
              type="button"
              className="exo-btn h-7 text-[11px]"
              onClick={() => onManualGroup(group.folderKey, { ignored: false, confirmed: false, updatedAt: Date.now() })}
            >
              بازگردانی گروه
            </button>
          ) : (
            <button
              type="button"
              className="exo-btn h-7 text-[11px]"
              onClick={() => onManualGroup(group.folderKey, { ignored: true, confirmed: false, updatedAt: Date.now() })}
            >
              <EyeOff className="h-3 w-3" />
              نادیده گرفتن موقت
            </button>
          )}
        </div>
      </div>
      {open ? (
        <div className="space-y-2 p-2.5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <GroupRenameControl
              initial={group.folderTitle}
              label="نام سریال"
              onRename={(title) => onManualGroup(group.folderKey, { title, updatedAt: Date.now() })}
            />
            <span className="text-[10px]" style={{ color: 'var(--text-muted)' }}>
              مسیر اصلی: {group.sourcePaths[0] || '—'}
            </span>
          </div>
          {group.files.map((file, index) => (
            <LegacyFileRow
              key={`${group.folderKey}-${file.name}-${index}`}
              file={file}
              order={index + 1}
              entry={entryMap.get(file.path)}
              onDecision={onDecision}
              onSelectEntry={onSelectEntry}
            />
          ))}
        </div>
      ) : null}
    </div>
  );
}

export function SeriesOrganizationPanel({
  entries,
  seriesTrees,
  legacyGroups,
  manualGroups,
  onDecision,
  onManualGroup,
  onSelectEntry,
}: PanelProps) {
  const entryMap = entryByPathMap(entries);
  const removed = entries.filter((entry) => entry.decision?.removedFromGroup);
  const ignored = entries.filter((entry) => entry.decision?.action === 'ignore');
  return (
    <div className="space-y-2.5">
      <div className="exo-surface p-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 className="text-[13px] font-semibold">ساختار درختی سریال‌ها و گروه‌های پوشه‌ای</h2>
            <p className="mt-0.5 text-[11px]" style={{ color: 'var(--text-muted)' }}>
              سریال → فصل → قسمت → نسخه‌ها؛ موارد بدون فصل در Unassigned Episodes و سریال‌های قدیمی به‌صورت گروه چندفرمتی نمایش داده می‌شوند.
              کنترل‌ها تصمیم دستی را در حالت پایدار Organizer ذخیره می‌کنند و اسکن مجدد آن را بازنویسی نمی‌کند.
            </p>
          </div>
          <span className="flex flex-wrap gap-1.5 text-[10.5px]">
            <span className="exo-badge">درخت سریال: <span className="font-mono-num">{seriesTrees.length.toLocaleString('fa-IR')}</span></span>
            <span className="exo-badge">گروه پوشه‌ای: <span className="font-mono-num">{legacyGroups.length.toLocaleString('fa-IR')}</span></span>
            <span className="exo-badge">تصمیم گروهی: <span className="font-mono-num">{Object.keys(manualGroups).length.toLocaleString('fa-IR')}</span></span>
          </span>
        </div>
      </div>
      {seriesTrees.length === 0 && legacyGroups.length === 0 ? (
        <div className="exo-surface p-5 text-center text-[12px]" style={{ color: 'var(--text-secondary)' }}>
          هنوز سریال یا گروه پوشه‌ای برای نمایش نیست. پس از اسکن، نتیجه شناسایی اینجا ساخته می‌شود.
        </div>
      ) : null}
      {seriesTrees.map((tree) => (
        <SeriesTreeCard key={tree.seriesId} tree={tree} entries={entries} onDecision={onDecision} />
      ))}
      {legacyGroups.map((group) => (
        <LegacyGroupCard
          key={group.folderKey}
          group={group}
          entryMap={entryMap}
          onDecision={onDecision}
          onManualGroup={onManualGroup}
          onSelectEntry={onSelectEntry}
        />
      ))}
      {removed.length > 0 ? (
        <div className="exo-surface p-3">
          <p className="text-[12px] font-medium">فایل‌های خارج‌شده از گروه ({removed.length.toLocaleString('fa-IR')})</p>
          <div className="mt-2 space-y-1.5">
            {removed.map((entry) => (
              <div key={entry.file.path} className="flex flex-wrap items-center justify-between gap-2 rounded px-2 py-1.5" style={{ background: 'var(--elevated)' }}>
                <span className="min-w-0 truncate font-latin text-[11px]" dir="ltr">{entry.file.path}</span>
                <button
                  type="button"
                  className="exo-btn h-7 text-[10.5px]"
                  onClick={() =>
                    onDecision(
                      entry.file.path,
                      mergeDecision(entry.decision, { removedFromGroup: false, at: Date.now() })
                    )
                  }
                >
                  بازگردانی به گروه
                </button>
              </div>
            ))}
          </div>
        </div>
      ) : null}
      {ignored.length > 0 ? (
        <div className="exo-surface p-3">
          <p className="text-[12px] font-medium">گروه‌ها/موارد نادیده‌گرفته‌شده موقت ({ignored.length.toLocaleString('fa-IR')})</p>
          <div className="mt-2 space-y-1.5">
            {ignored.slice(0, 30).map((entry) => (
              <div key={entry.file.path} className="flex flex-wrap items-center justify-between gap-2 rounded px-2 py-1.5" style={{ background: 'var(--elevated)' }}>
                <span className="min-w-0 truncate font-latin text-[11px]" dir="ltr">{entry.file.path}</span>
                <button
                  type="button"
                  className="exo-btn h-7 text-[10.5px]"
                  onClick={() => {
                    if (!entry.decision) return;
                    if (
                      entry.decision.title ||
                      entry.decision.season !== undefined ||
                      entry.decision.episode !== undefined ||
                      entry.decision.groupKey ||
                      entry.decision.keepUnnumbered ||
                      entry.decision.mediaRole
                    ) {
                      onDecision(
                        entry.file.path,
                        mergeDecision(entry.decision, {
                          action: entry.decision.title ? 'confirm' : entry.decision.action === 'ignore' ? 'confirm' : entry.decision.action,
                          at: Date.now(),
                        })
                      );
                    } else {
                      onDecision(entry.file.path, null);
                    }
                  }}
                >
                  بازگردانی
                </button>
              </div>
            ))}
          </div>
        </div>
      ) : null}
    </div>
  );
}

export function ReadOnlyPreviewPanel({
  summary,
  entries,
}: {
  summary: ReadOnlyPreviewSummary;
  entries: Entry[];
}) {
  const entryMap = entryByPathMap(entries);
  const identifiedEntries = entries.filter(
    (entry) => entry.status === 'identified' && entry.chosen
  );
  const unassigned = entries.filter((entry) =>
    ['unknown', 'needs_review', 'multiple_matches', 'pending', 'technical_error'].includes(
      entry.status
    )
  );
  const cards: Array<[string, number]> = [
    ['فایل‌های پیدا‌شده', summary.filesFound],
    ['شناسایی‌شده', summary.identified],
    ['گروه‌ها (سریال + پوشه)', summary.grouped],
    ['unknown / بدون تطبیق', summary.unassigned],
    ['گروه‌های چندنسخه‌ای', summary.versionGroups],
    ['نیازمند تأیید', summary.needsReview],
    ['اطلاعات از پوشه مادر', summary.folderDerived],
  ];
  return (
    <div className="space-y-3">
      <div className="exo-surface p-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 className="text-[13px] font-semibold">پیش‌نمایش فقط‌خواندنی نتیجه شناسایی</h2>
            <p className="mt-0.5 text-[11px]" style={{ color: 'var(--text-muted)' }}>
              فقط نتایج اسکن و تصمیم‌های ذخیره‌شده؛ این بخش هیچ فایلی را تغییر نمی‌دهد.
            </p>
          </div>
          <span className="exo-badge exo-badge-accent">READ ONLY</span>
        </div>
        <div className="mt-3 grid grid-cols-2 gap-2 sm:grid-cols-4 xl:grid-cols-7">
          {cards.map(([label, value]) => (
            <div
              key={label}
              className="rounded-lg px-3 py-2"
              style={{ background: 'var(--elevated)', border: '1px solid var(--border)' }}
            >
              <p className="text-[10.5px] leading-tight" style={{ color: 'var(--text-muted)' }}>{label}</p>
              <p className="font-mono-num mt-1 text-[17px] font-semibold leading-none">
                {value.toLocaleString('fa-IR')}
              </p>
            </div>
          ))}
        </div>
      </div>

      {summary.seriesTrees.length > 0 ? (
        <details className="exo-surface p-3">
          <summary className="cursor-pointer select-none text-[12.5px] font-semibold">
            سریال‌های شناسایی‌شده ({summary.seriesTrees.length.toLocaleString('fa-IR')})
          </summary>
          <div className="mt-2 space-y-2">
            {summary.seriesTrees.map((tree) => {
              const paths = Array.from(seriesEntryPaths(tree));
              const treeEntries = paths
                .map((path) => entryMap.get(path))
                .filter((entry): entry is Entry => Boolean(entry));
              const first = treeEntries[0] ?? null;
              const folders = Array.from(
                new Set(
                  treeEntries
                    .map((entry) => parentName(entry.file.relativePath || entry.file.path))
                    .filter(Boolean)
                )
              );
              return (
                <div key={tree.seriesId} className="rounded-md p-2" style={{ background: 'var(--elevated)' }}>
                  <p className="flex flex-wrap items-center gap-1.5 text-[12px] font-medium">
                    {tree.title}
                    {tree.originalTitle ? (
                      <span className="font-latin text-[10.5px]" style={{ color: 'var(--text-secondary)' }}>
                        {tree.originalTitle}
                      </span>
                    ) : null}
                    <span className="exo-badge">فایل: {tree.filesCount.toLocaleString('fa-IR')}</span>
                    <span className="exo-badge">قسمت: {tree.episodesCount.toLocaleString('fa-IR')}</span>
                  </p>
                  <p className="mt-1 text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
                    نام اصلی پوشه: {folders.join('، ') || '—'}
                    {' · '}منبع عنوان: {titleSourceLabel(first?.result?.titleSource)}
                    {' · '}علت: {first?.result?.reason || 'تطبیق با کاتالوگ'}
                    {' · '}اطمینان: {Math.round((first?.confidence ?? 0) * 100).toLocaleString('fa-IR')}٪
                  </p>
                  {tree.seasons.map((seasonNode) => (
                    <p key={seasonNode.key} className="mt-1 text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
                      {seasonNode.season === null
                        ? 'Unassigned Episodes'
                        : `Season ${String(seasonNode.season).padStart(2, '0')}`}
                      :{' '}
                      {seasonNode.episodes
                        .map((episodeNode) =>
                          episodeNode.episode === null
                            ? `بدون شماره (${episodeNode.files.map((file) => file.fileName).join('، ')})`
                            : `قسمت ${episodeNode.episode} (${episodeNode.files.length} نسخه)`
                        )
                        .join(' · ')}
                    </p>
                  ))}
                  <p className="mt-1 break-all font-latin text-[10px]" dir="ltr" style={{ color: 'var(--text-muted)' }}>
                    {paths.slice(0, 3).join('  |  ')}
                  </p>
                </div>
              );
            })}
          </div>
        </details>
      ) : null}

      {identifiedEntries.length > 0 ? (
        <details className="exo-surface p-3">
          <summary className="cursor-pointer select-none text-[12.5px] font-semibold">
            فایل‌های شناسایی‌شده و اثر متعلق به هر فایل ({identifiedEntries.length.toLocaleString('fa-IR')})
          </summary>
          <div className="mt-2 space-y-1">
            {identifiedEntries.slice(0, 30).map((entry) => (
              <div key={entry.file.path} className="flex flex-wrap items-center justify-between gap-2 text-[10.5px]">
                <span className="min-w-0 truncate font-latin" dir="ltr">{entry.file.path}</span>
                <span className="flex shrink-0 items-center gap-1.5">
                  <span>
                    {entry.chosen?.titleFa || entry.chosen?.titleEn}
                    {entry.chosen?.kind === 'series' ? ' (سریال)' : ' (فیلم)'}
                  </span>
                  <span className="font-mono-num" style={{ color: 'var(--text-muted)' }}>
                    {humanBytes(entry.file.sizeBytes)}
                  </span>
                </span>
              </div>
            ))}
            {identifiedEntries.length > 30 ? (
              <p className="text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
                و {(identifiedEntries.length - 30).toLocaleString('fa-IR')} فایل دیگر.
              </p>
            ) : null}
          </div>
        </details>
      ) : null}

      {summary.legacyGroups.length > 0 ? (
        <details className="exo-surface p-3">
          <summary className="cursor-pointer select-none text-[12.5px] font-semibold">
            گروه‌های پوشه‌ای / سریال‌های قدیمی ({summary.legacyGroups.length.toLocaleString('fa-IR')})
          </summary>
          <div className="mt-2 space-y-2">
            {summary.legacyGroups.map((group) => (
              <div key={group.folderKey} className="rounded-md p-2" style={{ background: 'var(--elevated)' }}>
                <p className="flex flex-wrap items-center gap-1.5 text-[12px] font-medium">
                  {group.folderTitle}
                  {group.jalaliYear !== null ? (
                    <span className="font-mono-num exo-badge">سال شمسی {group.jalaliYear}</span>
                  ) : null}
                  {group.confirmed ? <span className="exo-badge exo-badge-success">تأییدشده</span> : null}
                  {group.needsReview ? <span className="exo-badge exo-badge-warning">نیازمند بررسی</span> : null}
                  <span className="exo-badge">
                    اطمینان {Math.round(group.confidence * 100).toLocaleString('fa-IR')}٪
                  </span>
                </p>
                <p className="mt-1 text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
                  پوشه اصلی: {group.originalFolderName}
                  {' · '}فرمت‌ها: {group.extensions.map((ext) => ext.toUpperCase()).join('، ') || 'نامشخص'}
                  {' · '}حجم: {humanBytes(group.totalBytes)}
                  {' · '}منبع عنوان: {titleSourceLabel(group.titleSource)}
                  {' · '}علت: {group.reason || (group.seriesLikely ? 'شواهد گروه پوشه‌ای' : 'شاهد سریال‌بودن کافی نیست')}
                </p>
                <p className="mt-1 text-[10.5px]" style={{ color: 'var(--text-secondary)' }}>
                  ترتیب پیشنهادی (فقط نمایش):{' '}
                  {group.files
                    .map((file, index) => `${index + 1}. ${file.name}${file.originalNumber !== null ? ` (شماره اصلی ${file.originalNumber})` : ''}`)
                    .join(' · ') || '—'}
                  {group.missingNumbers.length
                    ? ` · شماره‌های گمشده: ${group.missingNumbers.join('، ')}`
                    : ''}
                </p>
                {group.files.slice(0, 3).map((file) => {
                  const entry = entryMap.get(file.path);
                  return entry ? (
                    <p key={file.path || file.name} className="break-all font-latin text-[10px]" dir="ltr" style={{ color: 'var(--text-muted)' }}>
                      {file.path || entry.file.path}
                    </p>
                  ) : null;
                })}
              </div>
            ))}
          </div>
        </details>
      ) : null}

      {unassigned.length > 0 ? (
        <details className="exo-surface p-3">
          <summary className="cursor-pointer select-none text-[12.5px] font-semibold">
            فایل‌های نامشخص یا نیازمند تأیید ({unassigned.length.toLocaleString('fa-IR')})
          </summary>
          <div className="mt-2 space-y-1">
            {unassigned.slice(0, 25).map((entry) => (
              <p key={entry.file.path} className="flex flex-wrap items-center justify-between gap-2 text-[10.5px]">
                <span className="min-w-0 truncate font-latin" dir="ltr">{entry.file.path}</span>
                <span className={`exo-badge ${STATUS_TONES[entry.status]}`}>
                  {STATUS_LABELS[entry.status]}
                </span>
              </p>
            ))}
            {unassigned.length > 25 ? (
              <p className="text-[10.5px]" style={{ color: 'var(--text-muted)' }}>
                و {(unassigned.length - 25).toLocaleString('fa-IR')} مورد دیگر.
              </p>
            ) : null}
          </div>
        </details>
      ) : null}
    </div>
  );
}
