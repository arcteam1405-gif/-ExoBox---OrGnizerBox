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
  seasonsCount:'تعداد فصل', episodesCount:'تعداد قسمت', mediaType:'نوع اثر', animationFormat:'ساختار انیمیشن'
};
const display = (x: unknown) => x == null || x === '' ? 'خالی' : typeof x === 'string' ? x : JSON.stringify(x);
const isDeterministicFix = (p: Proposal) => p.changes.length > 0 && p.changes.every(
  d => d.source === 'classification' || d.source === 'normalization'
);
function complete(ids:string[], prepare = false, proofs?: Record<string,string>) {
  return invokeCommand<Report>('complete_metadata', { ids, prepare, proofs: proofs ?? null });
}

export function projectMetadata(item:MediaItem, changes:Delta[]): MediaItem {
  const next = {...item};
  for (const {field, after} of changes) {
    if (field==='posterPath' || field==='trailerPath') {
      next.mediaFiles = {...next.mediaFiles, [field]:after};
    } else if (field==='animationFormat') {
      next.animationFormat = (after ?? undefined) as MediaItem['animationFormat'];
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
        for(let i=0;i<ids.length;i+=500) {
          if(cancel.current) break;
          const batch=ids.slice(i,i+500);
          const online=(automatic || mode==='prepare') && configured===true && network && !cancel.current;
          setStatus((online?'بررسی محلی و دریافت کمبودها از TMDb':'بررسی اطلاعات محلی')+' · '+i+' / '+ids.length);
          const result=await complete(batch,online);
          previews.push(...result.rows);
          requests+=result.requests;
          hits+=result.cacheHits;
        }
        counters=' · '+requests+' درخواست · '+hits+' استفاده از حافظه';
        proposals=previews.filter(p=>p.review||p.changes.length);
        if (!automatic) setRows(proposals);
      }
      if(cancel.current){setStatus('لغو شد'); setRetry(ids); return;}
      const safe=proposals.filter(p=>p.changes.length && (!p.review || isDeterministicFix(p) || (automatic && p.review.includes('ناموفق'))));
      const review=proposals.filter(p=>p.review);
      const appliedIds=new Set<string>();
      let cancelledDuringApply=false;
      if (applying && safe.length) {
        if (start!==current.current) throw new Error('کتابخانه تغییر کرد. بررسی مجدد لازم است.');
        const original=new Map(start.map(item=>[item.id,item]));
        let expected:MediaItem[]=start;
        let backupVerified=false;
        for (let offset=0; offset<safe.length; offset+=500) {
          if (cancel.current) { cancelledDuringApply=true; break; }
          // فقط تغییرات خودمان از دور قبل مجاز است؛ هر ویرایش بیرونی متوقف می‌شود.
          if (expected!==current.current) throw new Error('کتابخانه تغییر کرد. بررسی مجدد لازم است.');
          const chunk=safe.slice(offset,offset+500);
          setStatus('اعمال تغییرات مطمئن · '+Math.min(offset+500,safe.length)+' / '+safe.length);
          const result=await complete(chunk.map(p=>p.id),false,Object.fromEntries(chunk.map(p=>[p.id,p.proof])));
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
          setRows(prev=>prev.filter(p=>!byId.has(p.id)));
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
    } finally {busy.current=false;setActive(false);}
  },[configured,current,network,pending,store,update]);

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
    const safe=rows.filter(p=>p.changes.length && (!p.review || isDeterministicFix(p)));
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
    return <section dir="rtl" className="shrink-0 px-4 pb-3 pt-2 text-[12px] text-slate-200">
      <div className="exo-surface p-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="min-w-0">
            <h3 className="text-[13px] font-semibold text-white">تکمیل و اصلاح خودکار اطلاعات</h3>
            <p className="mt-0.5 text-[11px]" style={{ color: 'var(--text-muted)' }}>
              بنر، تریلر، پوستر و متادیتای جاافتاده از کاتالوگ محلی و TMDb پر می‌شود؛ نوع اثر (فیلم/سریال/انیمیشن) و نام کشورها هم بررسی و اصلاح می‌شود.
            </p>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            {status ? <span role="status" className="text-[11.5px]" style={{ color: 'var(--text-secondary)' }}>{status}</span> : null}
            {active && <button className="exo-btn" onClick={()=>{cancel.current=true}}>لغو پس از مرحلهٔ جاری</button>}
            <button className="exo-btn" onClick={()=>setOpen(!open)}>{open?'بستن':'باز کردن'}</button>
          </div>
        </div>
        {open && <div className="mt-3 space-y-3">
          <div className="flex flex-wrap items-center gap-2">
            <select aria-label="دامنهٔ تکمیل" className="exo-input rounded-lg px-2.5 py-1.5 text-[12px]" style={{ background: 'var(--elevated)', border: '1px solid var(--border)', color: 'var(--text)' }} value={scope} onChange={e=>{setScope(e.target.value);setRows([]);}}>
              {scopeLabels.map(([v,t])=><option key={v} value={v}>{t}</option>)}
            </select>
            <button className="exo-btn exo-btn-primary" disabled={active||!ids.length} onClick={()=>void run(ids,'automatic')}>
              تکمیل و اصلاح خودکار ({ids.length})
            </button>
            <button className="exo-btn" disabled={active||!ids.length} onClick={()=>void run(ids,'preview')}>
              بررسی بدون تغییر ({ids.length})
            </button>
            <label className="flex items-center gap-1.5 text-[11.5px]" style={{ color: 'var(--text-secondary)' }}>
              <input type="checkbox" checked={network} onChange={e=>setNetwork(e.target.checked)}/>
              دریافت کمبودها از TMDb
            </label>
            {safe.length>0 && safe.length<=10000 && <button className="exo-btn" disabled={active} onClick={()=>void run(safe.map(p=>p.id),'apply',safe)}>اعمال تغییرات مطمئن ({safe.length})</button>}
            {retry.length>0&&<button className="exo-btn" disabled={active} onClick={()=>void run(retry,'prepare')}>تلاش مجدد</button>}
          </div>
          <p className="text-[11px]" style={{ color: 'var(--text-muted)' }}>{catalog} · {configured?'TMDb تنظیم شده':'کلید TMDb در دسترس نیست'}</p>
          <div className="max-h-[42vh] space-y-2 overflow-auto exo-scroll">
            {rows.slice(page*30,page*30+30).map(p=><article key={p.id} className="rounded-lg p-2.5" style={{ background: 'var(--elevated)', border: '1px solid var(--border)' }}>
              <div className="flex flex-wrap items-center justify-between gap-2">
                <b className="text-[12.5px] text-white">{p.title}</b>
                <span className={p.review?'text-amber-300':'text-emerald-300'}>{p.review||'مطمئن'}</span>
              </div>
              <div className="mt-0.5 text-[11px]" style={{ color: 'var(--text-muted)' }}><bdi>{p.source}</bdi></div>
              {p.changes.map(d=><div key={d.field} className="mt-1 break-words text-[11.5px]">{labels[d.field]} ({d.source==='catalog'?'کاتالوگ محلی':d.source}) · <bdi>{display(d.before)}</bdi> ← <bdi>{display(d.after)}</bdi></div>)}
              {(!p.review || isDeterministicFix(p)) && <button disabled={active} className="exo-btn mt-1.5" onClick={()=>void run([p.id],'apply',[p])}>اعمال برای این عنوان</button>}
            </article>)}
          </div>
          {rows.length>30&&<div className="flex items-center gap-2">
            <button disabled={!page} className="exo-btn" onClick={()=>setPage(page-1)}>قبلی</button>
            <span className="text-[11.5px]" style={{ color: 'var(--text-muted)' }}>{page+1} از {Math.ceil(rows.length/30)}</span>
            <button disabled={(page+1)*30>=rows.length} className="exo-btn" onClick={()=>setPage(page+1)}>بعدی</button>
          </div>}
        </div>}
      </div>
    </section>
  }
  return {panel,schedule,persisted};
}
