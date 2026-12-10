const assert=require('node:assert/strict'),fs=require('node:fs'),path=require('node:path'),crypto=require('node:crypto');
const {chromium}=require('../apps/desktop/node_modules/playwright');
const phase=process.argv[2],baselineFile='artifacts/m2-restart-baseline.json';
const hash=value=>crypto.createHash('sha256').update(value).digest('hex');
(async()=>{
 assert(['before','after'].includes(phase),'Use before, terminate only the owned test process, restart the same isolated instance, then after');
 const browser=await chromium.connectOverCDP('http://127.0.0.1:9231');
 try{
  const main=browser.contexts().flatMap(c=>c.pages()).find(p=>['http://127.0.0.1:4173/','http://tauri.localhost/'].includes(p.url()));assert(main,'Owned main page ready');
  const invoke=(command,args={})=>main.evaluate(({command,args})=>window.__TAURI_INTERNALS__.invoke(command,args),{command,args});
  let snapshot=await invoke('get_snapshot');const root=path.resolve(snapshot.dataDir.replace('\\\\?\\',''));
  assert(root.toLowerCase().startsWith(path.resolve('artifacts/m2-review-data').toLowerCase()),'Isolated data only');
  assert(snapshot.settings.paused,'Fixture launcher must be paused');
  for(let n=0;n<100&&snapshot.items.some(i=>i.htmlPath&&!i.contentMd);n++){await new Promise(r=>setTimeout(r,50));snapshot=await invoke('get_snapshot')}
  assert(snapshot.items.every(i=>!i.htmlPath||i.contentMd),'HTML conversion must settle before comparing');
  const state={root,count:snapshot.inbox,itemsHash:hash(JSON.stringify(snapshot.items)),assets:fs.readdirSync(path.join(root,'assets')).sort().map(name=>({name,sha256:hash(fs.readFileSync(path.join(root,'assets',name)))}))};
  if(phase==='before'){
   assert(snapshot.items.some(i=>i.kind==='text'&&i.note==='Synthetic review note — 原文与备注分开'));
   assert(snapshot.items.some(i=>i.kind==='image'&&i.note==='Synthetic image note'));
   assert(snapshot.items.filter(i=>i.htmlPath).every(i=>i.contentMd.includes('**synthetic selection**')));
   assert.equal(await invoke('get_review'),null);await invoke('stage_review_fixture',{kind:'text'});assert(await invoke('get_review'));
   fs.writeFileSync(baselineFile,JSON.stringify(state,null,2)+'\n');
   console.log(JSON.stringify({phase,count:state.count,assetCount:state.assets.length,pendingUnsavedDraft:true,passed:true}));
  }else{
   const before=JSON.parse(fs.readFileSync(baselineFile,'utf8'));assert.deepEqual(state,before);assert.equal(await invoke('get_review'),null);
   for(const label of ['review','shade','screenshot','quicknote'])assert.equal(await invoke('plugin:window|is_visible',{label}),false);
   const report={timestamp:new Date().toISOString(),machine:process.env.COMPUTERNAME,scope:'Forced termination and restart of the owned isolated debug fixture process; selection observer disabled; not power-loss or OS focus acceptance',count:state.count,assetCount:state.assets.length,checks:['Committed original, Markdown, note and source fields unchanged','HTML and PNG asset bytes unchanged','Unconfirmed in-memory draft is absent after restart','No capture layer reopens unexpectedly'],passed:true};
   fs.writeFileSync(process.env.RESERVOIR_RESTART_REPORT||`docs/evidence/m2-capture-restart-${process.env.COMPUTERNAME||'unknown'}.json`,JSON.stringify(report,null,2)+'\n');console.log(JSON.stringify(report,null,2));
  }
 }finally{await browser.close()}
})().catch(error=>{console.error(error.message);process.exitCode=1});
