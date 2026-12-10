const assert=require("node:assert/strict"),fs=require("node:fs");
const {chromium}=require("../apps/desktop/node_modules/playwright");
(async()=>{
 const browser=await chromium.connectOverCDP("http://127.0.0.1:9231");
 const pages=browser.contexts().flatMap(c=>c.pages()),main=pages.find(p=>p.url()==="http://127.0.0.1:4173/"),review=pages.find(p=>p.url().includes("window=review"));
 const invoke=(page,command,args={})=>page.evaluate(({command,args})=>window.__TAURI_INTERNALS__.invoke(command,args),{command,args});
 const delay=()=>new Promise(r=>setTimeout(r,150));
 const snapshot=await invoke(main,"get_snapshot");assert(snapshot.settings.paused);assert(snapshot.dataDir.replace("\\\\?\\","").toLowerCase().includes("\\artifacts\\"));
 const report={timestamp:new Date().toISOString(),machine:process.env.COMPUTERNAME,scope:"Real native windows and active selection/focus worker; synthetic drafts only, no clipboard or screenshot data",checks:[]};
 const check=name=>report.checks.push({name,passed:true});
 let id;
 const stage=async()=>{await invoke(main,"show_capture",{id:"__review_state_fixture__"});await delay();await invoke(main,"stage_review_fixture",{kind:"text"});await review.getByRole("button",{name:"收集",exact:true}).waitFor();return (await invoke(main,"get_review")).id};
 const visible=label=>invoke(main,"plugin:window|is_visible",{label});
 try {
  id=await stage();
  await invoke(main,"begin_quick_note");await delay();
  assert.equal((await invoke(main,"get_review")).id,id);assert.equal(await visible("review"),true);
  check("Explicit capture survives foreground transfer to a different native window");
  await invoke(main,"dismiss_quick_note");
  await review.getByRole("button",{name:"收集",exact:true}).click();
  await review.getByRole("button",{name:"确认收集",exact:true}).waitFor();
  assert.equal((await invoke(main,"get_review")).mode,"confirm");
  assert.equal(await review.getByRole("alert").count(),0);
  check("Collect still reaches confirmation after returning from another window");
  await review.getByRole("button",{name:"取消收集",exact:true}).click();await delay();
  assert.equal(await invoke(main,"get_review"),null);assert.equal(await visible("review"),false);assert.equal(await review.getByRole("button").count(),0);
  check("X closes native window, drops draft and clears the stale frontend");
  await invoke(main,"cancel_review",{id});await delay();
  assert.equal(await visible("review"),false);check("Closing an already-expired draft is idempotent and stays closed");
  const oldId=id;id=await stage();
  await assert.rejects(()=>invoke(main,"cancel_review",{id:oldId}));
  assert.equal((await invoke(main,"get_review")).id,id);
  check("An old X cannot cancel a newer draft");
  const operations=[];
  for(let i=0;i<8;i++)operations.push(invoke(review,"fit_review",{id,height:84+i}));
  operations.push(invoke(main,"cancel_review",{id}));
  await Promise.allSettled(operations);await delay();
  assert.equal(await invoke(main,"get_review"),null);assert.equal(await visible("review"),false);assert.equal(await review.getByRole("button").count(),0);
  check("In-flight resize cannot resurrect a cancelled window or stale buttons");
  assert.equal((await invoke(main,"get_snapshot")).inbox,snapshot.inbox);check("No fixture item or asset committed during state regressions");
  report.passed=true;
 }catch(e){report.passed=false;report.error=String(e);process.exitCode=1}
 finally{
  if(id)try{await invoke(main,"cancel_review",{id})}catch{}
  try{await invoke(main,"dismiss_quick_note")}catch{}
  fs.writeFileSync("docs/evidence/m2-review-state-regression-Windows.json",JSON.stringify(report,null,2)+"\n");
  console.log(JSON.stringify(report,null,2));await browser.close()
 }
})().catch(e=>{console.error(e);process.exitCode=1});
