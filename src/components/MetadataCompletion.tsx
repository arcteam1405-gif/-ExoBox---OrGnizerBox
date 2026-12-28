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
  seasonsCount:'تعداد فصل', episodesCount:'تعداد قسمت'
};
const display = (x: unknown) => x == null || x === '' ? 'خالی' : typeof x === 'string' ? x : JSON.stringify(x);
function complete(ids:string[], prepare = false, proofs?: Record<string,string>) {
  return invokeCommand<Report>('complete_metadata', { ids, prepare, proofs: proofs ?? null });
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
  const [scope,setScope] = useState('selected');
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
      const safe=proposals.filter(p=>p.changes.length && (!p.review || (automatic && p.review.includes('ناموفق'))));
      const review=proposals.filter(p=>p.review);
      if (applying && safe.length) {
        if (start!==current.current) throw new Error('کتابخانه تغییر کرد. بررسی مجدد لازم است.');
        setStatus('اعمال تغییرات مطمئن');
        const result=await complete(safe.map(p=>p.id),false,Object.fromEntries(safe.map(p=>[p.id,p.proof])));
        const byId=new Map(result.rows.map(p=>[p.id,p]));
        const original=new Map(start.map(item=>[item.id,item]));
        update(list=>list.map(item=>{
          const patch=byId.get(item.id);
          return patch && original.get(item.id)===item ? projectMetadata(item,patch.changes) : item;
        }));
        setRows(prev=>prev.filter(p=>!byId.has(p.id)));
        if (result.backup) counters+=' · پشتیبان تأیید شد';
      }
      if(automatic) {
        const wait=new Set(review.filter(p=>p.review?.includes('ناموفق')).map(p=>p.id));
        for(const id of ids) if (!wait.has(id)) pending().delete(id);
        store();
        if (review.length) setRows(review);
        setRetry([...wait]);
      } else setRetry([]);
      setStatus((applying?'تکمیل شد':'پیشنهاد مطمئن')+' · '+safe.length+' مورد · '+review.length+' نیازمند بررسی'+counters);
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
    const safe=rows.filter(p=>p.changes.length && !p.review);
    const button='rounded border border-white/15 px-3 py-1 hover:bg-white/10 disabled:opacity-40';
    return <section dir="rtl" className="shrink-0 border-b border-white/10 px-4 py-2 text-xs text-slate-200">
      <div className="flex items-center gap-3">
        <button className={button} onClick={()=>setOpen(!open)}>تکمیل و اصلاح خودکار اطلاعات {open?'−':'+'}</button>
        <span role="status">{status}</span>
        {active && <button className={button} onClick={()=>{cancel.current=true}}>لغو پس از مرحلهٔ جاری</button>}
      </div>
      {open && <div className="mt-2 max-h-[42vh] space-y-3 overflow-auto">
        <p>{catalog} · {configured?'TMDb تنظیم شده':'کلید TMDb در دسترس نیست'}</p>
        <div className="flex flex-wrap items-center gap-2">
          <select aria-label="دامنهٔ تکمیل" className="rounded bg-slate-800 p-2" value={scope} onChange={e=>{setScope(e.target.value);setRows([]);}}>
            {Object.entries({selected:'عنوان انتخاب‌شده',filtered:'نمای فعلی',movie:'فیلم‌ها',series:'سریال‌ها',animation:'انیمیشن',poster:'بدون پوستر',banner:'بدون بنر',trailer:'بدون تریلر محلی',missing:'اطلاعات ناقص',all:'کل کتابخانه'}).map(([v,t])=><option key={v} value={v}>{t}</option>)}
          </select>
          <button className={button} disabled={active||!ids.length} onClick={()=>void run(ids,'preview')}>بررسی بدون تغییر ({ids.length})</button>
          <label><input type="checkbox" checked={network} onChange={e=>setNetwork(e.target.checked)}/> دریافت کمبودها از TMDb برای ورودی جدید</label>
          <button className={button} disabled={!configured||!network||active||!ids.length} onClick={()=>void run(ids,'prepare')}>تکمیل حافظهٔ محلی از TMDb</button>
          <button className={button} disabled={active||!safe.length||safe.length>10000} onClick={()=>void run(safe.map(p=>p.id),'apply',safe)}>اعمال تغییرات مطمئن ({safe.length})</button>
          {retry.length>0&&<button className={button} disabled={active} onClick={()=>void run(retry,'prepare')}>تلاش مجدد</button>}
        </div>
        {rows.slice(page*30,page*30+30).map(p=><article key={p.id} className="rounded bg-white/5 p-2">
          <b>{p.title}</b> · {p.review||'مطمئن'} · <bdi>{p.source}</bdi>
          {p.changes.map(d=><div key={d.field} className="my-1 break-words">{labels[d.field]} ({d.source==='catalog'?'کاتالوگ محلی':d.source}) · <bdi>{display(d.before)}</bdi> ← <bdi>{display(d.after)}</bdi></div>)}
          {!p.review && <button disabled={active} className={button} onClick={()=>void run([p.id],'apply',[p])}>اعمال برای این عنوان</button>}
        </article>)}
        {rows.length>30&&<div><button disabled={!page} className={button} onClick={()=>setPage(page-1)}>قبلی</button>
          <button disabled={(page+1)*30>=rows.length} className={button} onClick={()=>setPage(page+1)}>بعدی</button></div>}
      </div>}
    </section>
  }
  return {panel,schedule,persisted};
}
