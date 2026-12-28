// Run with Node and a local Chromium browser. This exercises the actual React
// controls with synthetic IPC responses and a dedicated disposable profile.
const { buildSync } = require('esbuild');
const { spawn } = require('node:child_process');
const fs = require('node:fs');
const http = require('node:http');
const os = require('node:os');
const path = require('node:path');
const browser = process.env.CHROME_PATH || path.join(process.env.ProgramFiles, 'Google/Chrome/Application/chrome.exe');
const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'astra-ui-'));
const js = buildSync({
  stdin: { resolveDir: process.cwd(), loader:'tsx', contents: `
    import React, { useEffect, useRef, useState } from 'react';
    import { createRoot } from 'react-dom/client';
    import { useCompletion } from './src/components/MetadataCompletion';
    const calls=[];
    window.__TAURI_INTERNALS__={invoke:async (cmd,args)=>{
      if(cmd==='organizer_catalog_info')return {exists:true,message:'fixture'};
      if(cmd!=='complete_metadata')throw new Error(cmd);
      calls.push(args);
      const id=args.ids[0];
      return {requests:0,cacheHits:0,rows:[{id,title:'Dark',proof:'snapshot',source:'catalog',review:null,
        changes:[{field:'overview',before:'',after:'خلاصه',source:'catalog'}]}]};
    }};
    function Harness(){
      const [list,setList]=useState([{id:'a',title:'Dark',notes:'keep',overview:''}]);
      const current=useRef(list);
      current.current=list;
      const hook=useCompletion(current,setList,false);
      useEffect(()=>hook.persisted(list),[list]);
      return <><output>{list[0].notes+'|'+list[0].overview}</output>{hook.panel(list,list,'a')}
        <button onClick={()=>{hook.schedule(list);hook.persisted(list);}}>queue</button></>;
    }
    createRoot(document.querySelector('main')).render(<Harness/>);
    const wait=ms=>new Promise(r=>setTimeout(r,ms));
    async function click(text){
      for(let n=0;n<40;n++){
        const b=[...document.querySelectorAll('button')].find(x=>x.textContent.includes(text)&&!x.disabled);
        if(b){b.click();await wait(60);return;}
        await wait(50);
      }
      throw new Error('missing '+text);
    }
    (async()=>{
      await click('تکمیل و اصلاح');
      await click('بررسی بدون تغییر');
      if(calls.length!==1||calls[0].prepare||calls[0].proofs||document.querySelector('output').textContent!=='keep|')throw new Error('preview mutated');
      await click('اعمال برای این عنوان');
      if(calls[1].proofs.a!=='snapshot'||document.querySelector('output').textContent!=='keep|خلاصه')throw new Error('apply failed');
      await click('queue');await wait(700);
      if(calls.length!==4||!calls[3].proofs||calls[2].prepare)throw new Error('automatic '+calls.length);
      document.body.dataset.result='PASS';
    })().catch(e=>document.body.dataset.result='FAIL '+e.message);
  ` },
  bundle:true, write:false, jsx:'automatic', define:{'process.env.NODE_ENV':'"production"'}
}).outputFiles[0].contents;
const server=http.createServer((req,res)=>{
  if(req.url==='/test.js'){res.writeHead(200,{'Content-Type':'text/javascript'});res.end(js);return;}
  res.writeHead(200,{'Content-Type':'text/html;charset=utf-8','Content-Security-Policy':"default-src 'self'; connect-src 'none'"});
  res.end('<body dir="rtl"><main></main><script src="/test.js"></script></body>');
});
server.listen(0,'127.0.0.1',()=>{
  const child=spawn(browser,['--headless=new','--no-first-run','--no-default-browser-check','--disable-background-networking',
    '--user-data-dir='+profile,'--virtual-time-budget=7000','--dump-dom','http://127.0.0.1:'+server.address().port],
    {windowsHide:true,stdio:['ignore','pipe','ignore'],timeout:90000});
  let html='';
  child.stdout.on('data',d=>html+=d);
  child.on('close',code=>{
    server.close();
    const outcome=html.match(/data-result="([^"]+)"/)?.[1];
    console.log('Isolated Chromium / synthetic Tauri IPC',code,outcome || 'no result');
    if(code!==0||outcome!=='PASS')process.exitCode=1;
  });
});
