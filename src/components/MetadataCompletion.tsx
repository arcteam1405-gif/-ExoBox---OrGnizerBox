import { useCallback, useEffect, useRef, useState } from 'react';
import { getOrganizerCatalogInfo } from '../lib/desktop/api';
import { invokeCommand, isDesktop } from '../lib/desktop/tauri';
import type { MediaItem } from '../types/media';
import { isSeriesMediaItem } from './organizer/model';

interface Delta { field: string; before: unknown; after: unknown; source: string }
interface Proposal {
  id: string; title: string; source: string; proof: string; changes: Delta[]; review: string | null;
}
interface Report { rows: Proposal[]; requests: number; cacheHits: number; backup: string | null }
const queueKey = 'organizer.pendingMetadata.v1';
function pendingIds(): Set<string> {
  try {
    const ids: unknown = JSON.parse(localStorage.getItem(queueKey) || '[]');
    return new Set(Array.isArray(ids) ? ids.filter(x => typeof x === 'string') : []);
  } catch { return new Set(); }
}
const labels: Record<string,string> = {
  title:'عنوان', originalTitle:'عنوان اصلی', year:'سال', genres:'ژانر', countries:'کشور', director:'کارگردان',
  overview:'خلاصه', rating:'امتیاز IMDb', runtime:'مدت', cast:'بازیگران', posterPath:'پوستر محلی',
  backdropUrl:'بنر محلی', trailerPath:'تریلر محلی', trailerUrl:'تریلر آنلاین', tmdbId:'شناسه TMDb',
  seasonsCount:'تعداد فصل', episodesCount:'تعداد قسمت',
  mediaType:'نوع اثر', animationFormat:'نوع انیمیشن'
};
const display = (x: unknown) => x == null || x === '' ? 'خالی' : typeof x === 'string' ? x : JSON.stringify(x);
export interface FieldGroup { key: string; label: string; fields: string[] }
export const FIELD_GROUPS: FieldGroup[] = [
  { key: 'poster', label: 'پوستر', fields: ['posterPath'] },
  { key: 'banner', label: 'بنر', fields: ['backdropUrl'] },
  { key: 'trailer', label: 'تریلر', fields: ['trailerPath', 'trailerUrl'] },
  { key: 'title', label: 'عنوان', fields: ['title', 'originalTitle'] },
  { key: 'year', label: 'سال', fields: ['year'] },
  { key: 'genres', label: 'ژانر', fields: ['genres'] },
  { key: 'countries', label: 'کشور', fields: ['countries'] },
  { key: 'director', label: 'کارگردان', fields: ['director'] },
  { key: 'cast', label: 'بازیگران', fields: ['cast'] },
  { key: 'overview', label: 'خلاصه', fields: ['overview'] },
  { key: 'rating', label: 'امتیاز IMDb', fields: ['rating'] },
  { key: 'runtime', label: 'مدت', fields: ['runtime'] },
  { key: 'seasons', label: 'فصل و قسمت', fields: ['seasonsCount', 'episodesCount'] },
  { key: 'classification', label: 'نوع اثر و انیمیشن', fields: ['mediaType', 'animationFormat'] },
  { key: 'tmdb', label: 'شناسه TMDb', fields: ['tmdbId'] },
];
function complete(ids:string[], prepare = false, proofs?: Record<string,string>, fields?: string[]) {
  return invokeCommand<Report>('complete_metadata', {
    ids,
    prepare,
    proofs: proofs ?? null,
    fields: fields && fields.length ? fields : null,
  });
}

export function projectMetadata(item:MediaItem, changes:Delta[]): MediaItem {
  const next = {...item};
  for (const {field, after} of changes) {
    if (field==='posterPath' || field==='trailerPath') {
      next.mediaFiles = {...next.mediaFiles, [field]:after};
    } else if (Object.hasOwn(labels,field)) Object.assign(next, {[field]:after});
  }
  return next;
}

export function useCompletion(
  current: React.RefObject<MediaItem[]>,
  update: React.Dispatch<React.SetStateAction<MediaItem[]>>,
  configured: boolean | null
) {
  const queue = useRef<Set<string> | null>(null);
  const busy = useRef(false);
  const cancel = useRef(false);
  const [status,setStatus] = useState('');
  const [active,setActive] = useState(false);
  const [open,setOpen] = useState(false);
  const [scope,setScope] = useState('all');
  const [catalog,setCatalog] = useState('');
  const [rows,setRows] = useState<Proposal[]>([]);
  const [page,setPage] = useState(0);
  const [retry,setRetry] = useState<string[]>([]);
  const [selectedFields, setSelectedFields] = useState<string[]>(() => FIELD_GROUPS.map((group) => group.key));
  const [progress, setProgress] = useState<{ done: number; total: number; phase: string } | null>(null);
  const fieldList = useCallback(() => {
    const keys = new Set(selectedFields);
    return FIELD_GROUPS.filter((group) => keys.has(group.key)).flatMap((group) => group.fields);
  }, [selectedFields]);
  const [network,setNetwork] = useState(() => localStorage.getItem('organizer.provider') !== 'off');
  useEffect(() => {
    if (isDesktop()) localStorage.setItem('organizer.provider',network ? 'on' : 'off');
  },[network]);
  const [tick,wake] = useState(0);
  const saved = useRef<MediaItem[] | null>(null);
  const pending = useCallback(() => queue.current ??= pendingIds(),[]);
  const store = useCallback(() => {
    try { localStorage.setItem(queueKey, JSON.stringify([...pending()])); } catch { setStatus('ذخیرهٔ صف ممکن نشد'); }
  },[pending]);
  const schedule = useCallback((items:MediaItem[])=>{
    if (!isDesktop()) return;
    for (const item of items) if (!item.needsReview) pending().add(item.id);
    store();
  },[pending,store]);
  const persisted = useCallback((items:MediaItem[])=>{
    saved.current=items;
    if (pending().size) wake(t=>t+1);
  },[pending]);

  const run = useCallback(async (ids:string[],mode:'preview'|'automatic'|'prepare'|'apply', reviewed:Proposal[] = [])=>{
    if (busy.current || !ids.length) return;
    busy.current=true;
    cancel.current=false;
    setActive(true);
    setPage(0);
    const automatic = mode==='automatic';
    const applying=mode==='apply'||automatic;
    const start=current.current;
    try {
      if (applying && start!==saved.current) throw new Error('ذخیرهٔ ویرایش‌ها در جریان است. دوباره بررسی کنید.');
      setStatus('بررسی کاتالوگ آفلاین');
      let proposals=reviewed;
      let counters='';
      if (mode!=='apply') {
        const previews:Proposal[]=[];
        let requests=0,hits=0;
        for(let i=0;i<ids.length;) {
          if(cancel.current) break;
          const online=(automatic || mode==='prepare') && configured===true && network && !cancel.current;
          const step=online ? 5 : 30;
          const batch=ids.slice(i,i+step);
          setStatus((online?'بررسی محلی و دریافت کمبودها از TMDb':'بررسی اطلاعات محلی')+' · '+i+' / '+ids.length);
          setProgress({ done: i, total: ids.length, phase: online ? 'بررسی محلی و TMDb' : 'بررسی اطلاعات محلی' });
          const result=await complete(batch,online,undefined,fieldList());
          previews.push(...result.rows);
          requests+=result.requests;
          hits+=result.cacheHits;
          proposals=previews.filter(p=>p.review||p.changes.length);
          setRows(proposals);
          setPage(Math.floor(Math.max(0, proposals.length-1)/30));
          i+=step;
          setProgress({ done: Math.min(i, ids.length), total: ids.length, phase: online ? 'بررسی محلی و TMDb' : 'بررسی اطلاعات محلی' });
        }
        counters=' · '+requests+' درخواست · '+hits+' استفاده از حافظه';
        proposals=previews.filter(p=>p.review||p.changes.length);
        setRows(proposals);
      }
      if(cancel.current){setStatus('لغو شد'); setRetry(ids); return;}
      const safe=proposals.filter(p=>p.changes.length && (!p.review || (automatic && p.review.includes('ناموفق'))));
      const review=proposals.filter(p=>p.review);
      const appliedIds=new Set<string>();
      let cancelledDuringApply=false;
      if (applying && safe.length) {
        if (start!==current.current) throw new Error('کتابخانه تغییر کرد. بررسی مجدد لازم است.');
        const original=new Map(start.map(item=>[item.id,item]));
        let expected:MediaItem[]=start;
        let backupVerified=false;
        for (let offset=0; offset<safe.length; offset+=20) {
          if (cancel.current) { cancelledDuringApply=true; break; }
          // فقط تغییرات خودمان از دور قبل مجاز است؛ هر ویرایش بیرونی متوقف می‌شود.
          if (expected!==current.current) throw new Error('کتابخانه تغییر کرد. بررسی مجدد لازم است.');
          const chunk=safe.slice(offset,offset+20);
          setStatus('اعمال تغییرات مطمئن · '+Math.min(offset+40,safe.length)+' / '+safe.length);
          setProgress({ done: offset, total: safe.length, phase: 'اعمال تغییرات امن' });
          const result=await complete(chunk.map(p=>p.id),false,Object.fromEntries(chunk.map(p=>[p.id,p.proof])),fieldList());
          const byId=new Map(result.rows.map(p=>[p.id,p]));
          const holder:{ list: MediaItem[] | null }={ list: null };
          update(list=>{
            holder.list=list.map(item=>{
              const patch=byId.get(item.id);
              return patch && original.get(item.id)===item ? projectMetadata(item,patch.changes) : item;
            });
            return holder.list;
          });
          if (holder.list) expected=holder.list;
          for (const id of byId.keys()) appliedIds.add(id);
          setProgress({ done: Math.min(offset+20, safe.length), total: safe.length, phase: 'اعمال تغییرات امن' });
          if (result.backup) backupVerified=true;
        }
        if (backupVerified) counters+=' · پشتیبان تأیید شد';
      }
      const unapplied=safe.filter(p=>!appliedIds.has(p.id) && (cancelledDuringApply || applying));
      if(automatic) {
        const wait=new Set(review.filter(p=>p.review?.includes('ناموفق')).map(p=>p.id));
        for(const p of unapplied) wait.add(p.id);
        for(const id of ids) if (!wait.has(id)) pending().delete(id);
        store();
        if (review.length) setRows(review);
        setRetry([...wait]);
      } else setRetry(unapplied.map(p=>p.id));
      if (cancelledDuringApply) {
        setStatus('لغو شد · '+appliedIds.size+' مورد از '+safe.length+' مورد اعمال شد؛ باقی‌مانده برای تلاش دوباره نگه داشته شد'+counters);
      } else {
        setStatus((applying?'تکمیل شد':'پیشنهاد مطمئن')+' · '+safe.length+' مورد · '+review.length+' نیازمند بررسی'+counters);
      }
    } catch (e) {
      setRetry(ids);
      setRows([]);
      setStatus('تکمیل متوقف شد · '+String(e));
    } finally {
      busy.current=false;
      setActive(false);
      setProgress(null);
    }
  },[configured,current,fieldList,network,pending,store,update]);

  useEffect(()=>{
    if (!tick || busy.current || saved.current!==current.current || retry.length) return;
    const queueIds=pending();
    const ids=current.current.filter(i=>queueIds.has(i.id)).slice(0,100).map(i=>i.id);
    if (!ids.length) return;
    const timer=setTimeout(()=>void run(ids,'automatic').then(()=>{
      if (!cancel.current && ids.every(id=>!pending().has(id)) && pending().size) wake(t=>t+1);
    }),150);
    return ()=>clearTimeout(timer);
  },[tick,current,pending,retry,run]);

  useEffect(()=>{
    if(open) void getOrganizerCatalogInfo().then(info=>setCatalog(info?.message || 'کاتالوگ در دسترس نیست'));
  },[open]);
  function panel(library:MediaItem[],filtered:MediaItem[],selected:string|null) {
    if(!isDesktop())return null;
    const subset=!open ? [] : scope==='filtered'?filtered:library.filter(item=>{
      switch(scope){
        case 'selected':return item.id===selected;
        case 'movie':return !isSeriesMediaItem(item);
        case 'series':return isSeriesMediaItem(item);
        case 'animation':return item.mediaType==='animation';
        case 'poster':return !item.mediaFiles?.posterPath && !item.posterUrl;
        case 'banner':return !item.backdropUrl;
        case 'trailer':return !item.mediaFiles?.trailerPath;
        case 'missing':return !item.overview || !item.director || !item.runtime || !item.cast?.length;
        default:return true;
      }
    });
    const ids=subset.map(x=>x.id);
    const safe=rows.filter(p=>p.changes.length && !p.review);
    const scopeLabels: Array<[string,string]> = [
      ['all','کل کتابخانه'],
      ['filtered','نمای فعلی'],
      ['selected','عنوان انتخاب‌شده'],
      ['missing','اطلاعات ناقص'],
      ['banner','بدون بنر'],
      ['trailer','بدون تریلر محلی'],
      ['poster','بدون پوستر'],
      ['movie','فیلم‌ها'],
      ['series','سریال‌ها'],
      ['animation','انیمیشن'],
    ];
    const toggleField = (key: string) => {
      setSelectedFields(prev => prev.includes(key) ? prev.filter(value => value !== key) : [...prev, key]);
    };
    const percent = progress && progress.total ? Math.min(100, Math.round((progress.done / progress.total) * 100)) : 0;
    const noFields = selectedFields.length === 0;
    return <>
      <div className="flex shrink-0 flex-wrap items-center gap-2 px-4 pt-2 lg:px-7">
        <button type="button" className="exo-btn h-8 py-0 text-[11.5px]" onClick={()=>setOpen(true)}>
          تکمیل و اصلاح خودکار اطلاعات
        </button>
        {active && <button type="button" className="exo-btn h-8 py-0 text-[11px]" onClick={()=>{cancel.current=true}}>لغو</button>}
        {active && progress ? (
          <div className="flex items-center gap-2">
            <div className="h-1.5 w-32 overflow-hidden rounded-full bg-white/10">
              <div className="h-full rounded-full bg-[#2997d5] transition-all" style={{ width: `${percent}%` }} />
            </div>
            <span className="font-mono-num text-[10.5px] text-slate-400">{progress.done.toLocaleString('fa-IR')} / {progress.total.toLocaleString('fa-IR')}</span>
          </div>
        ) : status ? (
          <span role="status" className="truncate text-[10.5px] text-slate-400">{status}</span>
        ) : null}
      </div>

      {open && <div
        dir="rtl"
        className="fixed inset-0 z-[70] flex items-center justify-center bg-black/70 p-4 backdrop-blur-sm"
        onClick={() => setOpen(false)}
      >
        <div
          role="dialog"
          aria-modal="true"
          aria-label="تکمیل و اصلاح خودکار اطلاعات"
          className="flex max-h-[88vh] w-full max-w-3xl flex-col overflow-hidden rounded-2xl border border-white/10 bg-[#12141a] text-slate-200 shadow-2xl"
          onClick={(event) => event.stopPropagation()}
        >
          <div className="flex shrink-0 items-center justify-between gap-3 border-b border-white/[0.08] px-5 py-3.5">
            <div>
              <h3 className="text-[14px] font-semibold text-white">تکمیل و اصلاح خودکار اطلاعات</h3>
              <p className="mt-0.5 text-[11px]" style={{ color: 'var(--text-muted)' }}>
                بنر، تریلر، پوستر، کشور و متادیتای جاافتاده از کاتالوگ محلی و TMDb پر می‌شود؛ فقط فیلدهای انتخابی اعمال می‌شوند.
              </p>
            </div>
            <button
              type="button"
              className="exo-btn h-8 py-0 text-[11.5px]"
              onClick={() => setOpen(false)}
            >
              بستن
            </button>
          </div>

          <div className="min-h-0 flex-1 space-y-3 overflow-y-auto px-5 py-4 exo-scroll">
            <div className="flex flex-wrap items-center gap-2">
              <select aria-label="دامنهٔ تکمیل" className="exo-input h-8 rounded-lg px-2 text-[12px]" style={{ background: 'var(--elevated)', border: '1px solid var(--border)', color: 'var(--text)' }} value={scope} onChange={e=>{setScope(e.target.value);setRows([]);}}>
                {scopeLabels.map(([v,t])=><option key={v} value={v}>{t}</option>)}
              </select>
              <label className="flex items-center gap-1.5 text-[11.5px]" style={{ color: 'var(--text-secondary)' }}>
                <input type="checkbox" checked={network} onChange={e=>setNetwork(e.target.checked)}/>
                دریافت کمبودها از TMDb
              </label>
              <span className="text-[10.5px]" style={{ color: 'var(--text-muted)' }}>{catalog} · {configured?'TMDb تنظیم شده':'کلید TMDb در دسترس نیست'}</span>
            </div>

            <div>
              <p className="mb-1.5 text-[11px]" style={{ color: 'var(--text-muted)' }}>فیلدهایی که تکمیل شوند (چندتایی انتخاب کنید):</p>
              <div className="flex flex-wrap gap-1.5">
                {FIELD_GROUPS.map((group) => {
                  const selectedField = selectedFields.includes(group.key);
                  return (
                    <button
                      key={group.key}
                      type="button"
                      aria-pressed={selectedField}
                      disabled={active}
                      onClick={() => toggleField(group.key)}
                      className="rounded-full border px-2.5 py-1 text-[11.5px] transition-colors"
                      style={selectedField
                        ? { borderColor: 'var(--accent)', background: 'var(--accent-soft)', color: '#9ad5f5' }
                        : { borderColor: 'var(--border)', color: 'var(--text-secondary)' }}
                    >
                      {group.label}
                    </button>
                  );
                })}
                <button type="button" className="rounded-full border px-2.5 py-1 text-[11px]" style={{ borderColor: 'var(--border)', color: 'var(--text-muted)' }} disabled={active} onClick={() => setSelectedFields(selectedFields.length === FIELD_GROUPS.length ? [] : FIELD_GROUPS.map(g => g.key))}>
                  {selectedFields.length === FIELD_GROUPS.length ? 'هیچ‌کدام' : 'همه'}
                </button>
              </div>
            </div>

            <div className="flex flex-wrap items-center gap-2">
              <button className="exo-btn exo-btn-primary" disabled={active||!ids.length||noFields} onClick={()=>void run(ids,'automatic')}>
                تکمیل و اصلاح ({ids.length.toLocaleString('fa-IR')})
              </button>
              <button className="exo-btn" disabled={active||!ids.length||noFields} onClick={()=>void run(ids,'preview')}>
                بررسی بدون تغییر
              </button>
              {safe.length>0 && safe.length<=10000 && <button className="exo-btn" disabled={active} onClick={()=>void run(safe.map(p=>p.id),'apply',safe)}>اعمال تغییرات مطمئن ({safe.length.toLocaleString('fa-IR')})</button>}
              {retry.length>0&&<button className="exo-btn" disabled={active} onClick={()=>void run(retry,'prepare')}>تلاش مجدد</button>}
              {active&&<button className="exo-btn" onClick={()=>{cancel.current=true}}>لغو</button>}
              {active && <span className="text-[11px]" style={{ color: 'var(--text-secondary)' }}>{status}</span>}
            </div>

            {progress ? (
              <div>
                <div className="flex items-center justify-between text-[11px]" style={{ color: 'var(--text-secondary)' }}>
                  <span>{progress.phase}</span>
                  <span className="font-mono-num">{progress.done.toLocaleString('fa-IR')} / {progress.total.toLocaleString('fa-IR')} ({percent.toLocaleString('fa-IR')}٪)</span>
                </div>
                <div className="mt-1 h-2 w-full overflow-hidden rounded-full bg-white/10" role="progressbar" aria-valuenow={percent} aria-valuemin={0} aria-valuemax={100}>
                  <div className="h-full rounded-full bg-[#2997d5] transition-all" style={{ width: `${percent}%` }} />
                </div>
              </div>
            ) : (
              <p role="status" className="text-[11px]" style={{ color: 'var(--text-muted)' }}>{status || 'آماده برای تکمیل'}</p>
            )}

            <div className="max-h-[36vh] space-y-2 overflow-auto exo-scroll">
              {rows.slice(page*30,page*30+30).map(p=><article key={p.id} className="rounded-lg p-2.5" style={{ background: 'var(--elevated)', border: '1px solid var(--border)' }}>
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <b className="text-[12.5px] text-white">{p.title}</b>
                  <span className={p.review?'text-amber-300':'text-emerald-300'}>{p.review||'مطمئن'}</span>
                </div>
                <div className="mt-0.5 text-[11px]" style={{ color: 'var(--text-muted)' }}><bdi>{p.source}</bdi></div>
                {p.changes.map(d=><div key={d.field} className="mt-1 break-words text-[11.5px]">{labels[d.field]} ({d.source==='catalog'?'کاتالوگ محلی':d.source}) · <bdi>{display(d.before)}</bdi> ← <bdi>{display(d.after)}</bdi></div>)}
                {!p.review && <button disabled={active} className="exo-btn mt-1.5" onClick={()=>void run([p.id],'apply',[p])}>اعمال برای این عنوان</button>}
              </article>)}
            </div>
            {rows.length>30&&<div className="flex items-center gap-2">
              <button disabled={!page} className="exo-btn" onClick={()=>setPage(page-1)}>قبلی</button>
              <span className="text-[11.5px]" style={{ color: 'var(--text-muted)' }}>{page+1} از {Math.ceil(rows.length/30)}</span>
              <button disabled={(page+1)*30>=rows.length} className="exo-btn" onClick={()=>setPage(page+1)}>بعدی</button>
            </div>}
          </div>
        </div>
      </div>}
    </>;
  }
  return {panel,schedule,persisted};
}
