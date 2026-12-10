const assert=require("node:assert/strict"),fs=require("node:fs");
const {chromium}=require("../apps/desktop/node_modules/playwright");
(async()=>{
 const browser=await chromium.connectOverCDP("http://127.0.0.1:9231");
 const pages=browser.contexts().flatMap(c=>c.pages());const main=pages.find(p=>p.url()==="http://127.0.0.1:4173/"),review=pages.find(p=>p.url().includes("window=review"));
 const invoke=(page,command,args={})=>page.evaluate(({command,args})=>window.__TAURI_INTERNALS__.invoke(command,args),{command,args});
 const snap=await invoke(main,"get_snapshot");assert(snap.dataDir.replace("\\\\?\\","").toLowerCase().includes("\\artifacts\\"));assert(snap.settings.paused,"Pause during synthetic fit tests");
 const report={timestamp:new Date().toISOString(),machine:process.env.COMPUTERNAME,scope:"Synthetic review layout and native client-size match at actual DPI; OS outer-frame appearance awaits user",checks:[]};
 let id;
 async function fit(name){
  let metrics;
  for(let i=0;i<80;i++){
   metrics=await review.evaluate(()=>{const r=document.querySelector(".capture-review").getBoundingClientRect();return {viewport:{width:innerWidth,height:innerHeight,dpr:devicePixelRatio},panel:{x:r.x,y:r.y,width:r.width,height:r.height},scrollWidth:document.documentElement.scrollWidth}});
   if(Math.abs(metrics.viewport.height-Math.ceil(metrics.panel.height))<=1)break;
   await new Promise(r=>setTimeout(r,25));
  }
  assert.equal(metrics.panel.x,0);assert.equal(metrics.panel.y,0);
  assert(Math.abs(metrics.viewport.height-Math.ceil(metrics.panel.height))<=1,JSON.stringify(metrics));
  assert.equal(metrics.panel.width,metrics.viewport.width);assert(metrics.scrollWidth<=metrics.viewport.width);
  report.checks.push({name,passed:true,...metrics});return metrics;
 }
 try {
  await invoke(main,"show_capture",{id:"__review_fit_fixture__"});
  await new Promise(r=>setTimeout(r,100));
  await invoke(main,"stage_review_fixture",{kind:"text"});id=(await invoke(main,"get_review")).id;
  await review.getByRole("button",{name:"收集",exact:true}).waitFor();
  const choice=await fit("Choice panel fits its native client area without transparent margin");assert(choice.viewport.height<110);
  await review.getByRole("button",{name:"收集",exact:true}).click();
  await review.getByRole("button",{name:"确认收集",exact:true}).waitFor();
  await fit("Confirmation panel fits after mode expansion");
  await review.getByRole("button",{name:"确认收集",exact:true}).click();await review.getByRole("alert").waitFor();
  await fit("Save-error message expands the window without clipping or blank surround");
  assert.equal((await invoke(main,"get_snapshot")).inbox,snap.inbox);
  await review.getByRole("button",{name:"添加备注",exact:true}).click();await review.getByRole("textbox").fill("Synthetic geometry note");
  await fit("Note panel fits after expansion");
  await review.getByRole("textbox").press("Escape");await review.getByRole("button",{name:"收集并备注",exact:true}).waitFor();
  await fit("Returning to choices shrinks the native window");
  await review.getByRole("button",{name:"收集并备注",exact:true}).click();
  assert.equal(await review.getByRole("textbox").inputValue(),"Synthetic geometry note");
  await assert.rejects(()=>invoke(main,"fit_review",{id,height:100}));
  report.checks.push({name:"Foreign-window resizing rejected; draft/note retained",passed:true});
  await invoke(main,"cancel_review",{id});
  assert.equal((await invoke(main,"get_snapshot")).inbox,snap.inbox);
  report.passed=true;
 }catch(e){report.passed=false;report.error=String(e);process.exitCode=1}
 finally {if(id)try{await invoke(main,"cancel_review",{id})}catch{};fs.writeFileSync("docs/evidence/m2-review-window-fit-Windows.json",JSON.stringify(report,null,2)+"\n");console.log(JSON.stringify(report,null,2));await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1});
