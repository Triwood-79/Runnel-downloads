const assert=require("node:assert/strict"),fs=require("node:fs"),{chromium}=require("../apps/desktop/node_modules/playwright");
const base=process.env.RESERVOIR_UI_URL||"http://127.0.0.1:4173";
function fixture({language,theme,legacy}){
 const settings={language,theme,paused:false,currentTopic:"",autostart:false,restoreClipboard:true,selectionToolbar:false,dimBackground:true,browserContextMenu:false,captureUiVersion:2,excludedApps:[],hotkeys:{selected:"",annotated:"",screenshot:"",thought:""},handoffMode:"chat",packLanguage:language,standingInstructions:"",exportDirectory:""};
 const all=[1,2].map(n=>({id:"synthetic-"+n,kind:"text",contentText:"Synthetic excerpt "+n,contentMd:"",note:"Separate note "+n,topic:"",source:{app:"fixture.exe",window:"",title:"Synthetic page",url:"",file:"",page:"",section:""},enrichState:"none",capturedAt:"2026-10-20T00:00:00+08:00",updatedAt:"2026-10-20T00:00:00+08:00",contentEdited:false}));
 let detail=legacy?{batch:{id:"B-20261020-99",title:"Legacy fixture",instruction:"Compare only; do not plan a route.",state:"handed_off",packDir:"C:/synthetic/pack",createdAt:all[0].capturedAt,language,standingInstructions:"",count:1},items:[{ref:"I01",item:all[0],result:"pending",outputs:[]}]}:null;
 let purpose=legacy?"Previously saved background":"",resend=false,serial=0;
 window.briefTest={requests:[],handoffs:[],edits:[],failSeal:false,failSave:false};
 window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener(){}};
 const clone=v=>JSON.parse(JSON.stringify(v));
 window.__TAURI_INTERNALS__={metadata:{currentWindow:{label:"main"},currentWebview:{windowLabel:"main",label:"main"}},transformCallback:()=>++serial,unregisterCallback(){},invoke:async(c,a)=>{
  if(c.startsWith("plugin:"))return serial;
  const inbox=detail?all.filter(i=>!detail.items.some(e=>e.item.id===i.id)):all;
  if(c==="get_snapshot")return {batchApiVersion:1,settings:clone(settings),inbox:inbox.length,batches:detail?1:0,recycle:0,items:clone(inbox),hotkeyConflicts:[],dataDir:"C:/synthetic",systemLanguage:language,version:"0.1.0"};
  if(c==="query_inbox")return {items:clone(inbox),total:inbox.length,topics:[]};
  if(c==="matching_inbox_ids")return inbox.map(i=>i.id);
  if(c==="selected_batch_items")return clone(all.filter(i=>a.ids.includes(i.id)));
  if(c==="list_templates")return [{id:"shortlist",name:"Shortlist",nameZh:"候选清单",body:"Compare candidates.",bodyZh:"比较候选。",builtin:true}];
  if(c==="seal_batch"){
   if(window.briefTest.failSeal)throw (window.briefTest.sealError||Error("Synthetic seal failure"));
   window.briefTest.requests.push(clone(a.request));
   detail={batch:{id:"B-20261020-99",title:a.request.title||"Synthetic batch",instruction:a.request.instruction,state:"sealed",packDir:"C:/synthetic/pack",createdAt:all[0].capturedAt,language,standingInstructions:"",count:a.request.items.length},items:all.filter(i=>a.request.items.some(v=>v.id===i.id)).map((item,n)=>({ref:"I0"+(n+1),item,result:"pending",outputs:[]}))};return clone(detail);
  }
  if(c==="list_batches")return detail?[clone(detail.batch)]:[];
  if(c==="get_batch")return clone(detail);
  if(c==="get_batch_pack_info")return {path:"C:/synthetic/pack",tokens:1200,attachments:2,purpose,requestNeedsResend:resend};
  if(c==="edit_batch_request"){
   if(window.briefTest.failSave)throw Error("Synthetic save failure");
   if(a.expectedInstruction!==detail.batch.instruction)throw Error("Stale request");
   window.briefTest.edits.push(clone(a));detail.batch.instruction=a.instruction;if(a.unified)purpose="";resend=true;return clone(detail);
  }
  if(c==="handoff_batch"){window.briefTest.handoffs.push({action:a.action,instruction:detail.batch.instruction,purposeArgument:a.purpose??null});detail.batch.state="handed_off";resend=false;return null;}
  throw Error("Unexpected fixture command "+c);
 }};
}
async function run(){
 const report={timestamp:new Date().toISOString(),scope:"Actual React/CSS with synthetic IPC;no real data,clipboard or external AI",scenes:[],external:0};
 const browser=await chromium.launch({channel:"msedge",headless:true});
 try{
  for(const scene of [{language:"zh-CN",theme:"light",width:1080},{language:"en",theme:"dark",width:820},{language:"zh-CN",theme:"dark",width:820},{language:"en",theme:"light",width:1080}])for(const kind of ["written","blank","legacy"]){
   const p=await browser.newPage({viewport:{width:scene.width,height:760}}),errors=[];p.on("pageerror",e=>errors.push(e.message));
   await p.route("**/*",r=>new URL(r.request().url()).origin===base?r.continue():(report.external++,r.abort()));
   await p.addInitScript(fixture,{...scene,legacy:kind==="legacy"});await p.goto(base+"/");await p.locator(".sidebar").waitFor();
   const zh=scene.language==="zh-CN",label=zh?"这批素材，你想让 AI 帮你做什么？":"What would you like AI to do with these materials?";
   const text="春节旅行资料\n先比较几个地点，不要安排路线。\nKeep my wording exactly.";
   if(kind==="legacy"){await p.locator(".sidebar>nav button").nth(1).click();await p.locator(".batch-row").click();}
   else{
    await p.locator(".selection-bar button").first().click();await p.locator(".seal").click();
    const d=p.locator(".seal-dialog"),input=d.getByRole("textbox",{name:label,exact:true});await input.waitFor();
    assert.equal(await d.locator("textarea:visible").count(),1);assert.equal(await d.locator("input[type=text]:visible").count(),0);assert(await input.evaluate(el=>el===document.activeElement));
    assert.equal(await d.locator(".seal-options").evaluate(el=>el.open),false);
    if(kind==="written"){
     await input.fill("Initial own words");await d.locator(".seal-options>summary").click();
     await d.getByRole("combobox").selectOption("shortlist");assert.equal(await input.inputValue(),zh?"比较候选。":"Compare candidates.");
     await input.fill(text);await d.locator(".seal-options>summary").click();
    }
    await d.locator(".seal-preview-item input").last().uncheck();
    fs.mkdirSync("artifacts/single-brief-preview",{recursive:true});await d.evaluate(el=>el.scrollTop=0);
    await p.screenshot({path:`artifacts/single-brief-preview/${scene.language}-${scene.theme}-${kind}-seal.png`});
    if(kind==="written"){
     const messages=require("../apps/desktop/src/i18n/"+scene.language+".json").batch.sealErrors;
     for(const code of ["capture_pending","selection_changed","files_unavailable","invalid_request"]){
      await p.evaluate(code=>{window.briefTest.failSeal=true;window.briefTest.sealError="seal_"+code},code);
      await d.locator("button[type=submit]").click();await d.getByRole("alert").waitFor();
      assert.equal(await d.getByRole("alert").innerText(),messages[code]);assert.equal(await input.inputValue(),text);
     }
     await p.evaluate(()=>window.briefTest.sealError=null);
    }
    await p.evaluate(()=>window.briefTest.failSeal=true);await d.locator("button[type=submit]").click();await d.getByRole("alert").waitFor();assert.equal(await input.inputValue(),kind==="blank"?"":text);
    await p.evaluate(()=>window.briefTest.failSeal=false);await d.locator("button[type=submit]").click();await d.waitFor({state:"detached"});
    const req=await p.evaluate(()=>window.briefTest.requests[0]);assert.equal(req.instruction,kind==="blank"?"":text);assert.equal(req.purpose,"");assert.equal(req.items.length,1);assert.equal(req.items[0].id,"synthetic-1");assert.equal(req.title,"");
   }
   const preview=p.locator(".request-preview");await preview.waitFor();assert.equal(await p.locator(".handoff-purpose").count(),0);
   const original=await preview.textContent();if(kind==="legacy"){assert(original.includes("Previously saved background"));assert(original.includes("Compare only; do not plan a route."));}else if(kind==="written")assert.equal(original,text);
   const markdown=p.getByRole("button",{name:zh?"复制给 AI":"Copy for AI",exact:true});assert(await markdown.isEnabled());await markdown.click();await markdown.locator("..").getByRole("status").waitFor();assert.equal(await p.getByRole("button",{name:zh?"复制图片和文件":"Copy images and files",exact:true}).count(),0);assert((await markdown.locator("..").getByRole("status").innerText()).includes("context.md"));
   const mode=p.locator(".batch-handoff select");await mode.selectOption("local");const copy=p.getByRole("button",{name:zh?"复制交接指令":"Copy handoff instruction",exact:true});assert(await copy.isEnabled());
   const positions=()=>p.locator(".handoff-actions").first().locator("button").evaluateAll(es=>es.map(e=>({x:e.getBoundingClientRect().x,width:e.getBoundingClientRect().width})));
   const before=await positions();await copy.click();await copy.locator("..").locator('[data-copy-phase="copied"][role="status"]').waitFor();const after=await positions();before.forEach((v,n)=>assert(Math.abs(v.x-after[n].x)<1&&Math.abs(v.width-after[n].width)<1));
   const edit=p.getByRole("button",{name:zh?"修改交给 AI 的话":"Edit what to tell AI",exact:true});await edit.click();const input=p.locator(".handoff-request textarea");assert.equal(await input.inputValue(),kind==="blank"?"":original);assert(await copy.isDisabled());
   await input.fill("Cancelled draft");await p.locator(".handoff-request button[type=button]").click();assert.equal(await preview.textContent(),original);
   await edit.click();await input.fill("Updated background and goal\nDescribe only visible pixels.");await p.evaluate(()=>window.briefTest.failSave=true);await p.locator(".handoff-request button[type=submit]").click();await p.getByRole("alert").waitFor();assert.equal(await input.inputValue(),"Updated background and goal\nDescribe only visible pixels.");
   await p.evaluate(()=>window.briefTest.failSave=false);await p.locator(".handoff-request button[type=submit]").click();await input.waitFor({state:"detached"});assert.equal(await preview.textContent(),"Updated background and goal\nDescribe only visible pixels.");
   const edits=await p.evaluate(()=>window.briefTest.edits);assert.equal(edits.at(-1).unified,true);assert(!(await preview.textContent()).includes("Previously saved background"));
   await p.locator(".batch-back-button").click();await p.locator(".batch-row").click();await preview.waitFor();assert.equal(await preview.textContent(),"Updated background and goal\nDescribe only visible pixels.");
   await p.locator(".batch-handoff select").selectOption("local");await copy.click();await copy.locator("..").locator('[data-copy-phase="copied"][role="status"]').waitFor();
   const handoffs=await p.evaluate(()=>window.briefTest.handoffs);assert(handoffs.every(v=>v.purposeArgument===null));assert.equal(handoffs.at(-1).instruction,"Updated background and goal\nDescribe only visible pixels.");
   assert.equal(await p.locator(".batch-frozen-item").count(),1);assert.equal(await p.evaluate(()=>document.documentElement.scrollWidth>innerWidth),false);assert.deepEqual(errors,[]);
   if(kind==="legacy")await p.screenshot({path:`artifacts/single-brief-preview/${scene.language}-${scene.theme}-legacy-detail.png`});
   report.scenes.push({...scene,kind,oneVisibleInput:"PASS",optionalBlankCopyBothModes:"PASS",verbatimRequest:"PASS",selectionBoundary:"PASS",legacyBackgroundAndUnifiedEdit:"PASS",failureAndCancelRetainDraft:"PASS",stableCopyNeighbors:"PASS",reopenAndResend:"PASS",errors});await p.close();
  }
  assert.equal(report.external,0);report.result="PASS";
 }catch(error){report.result="FAIL";report.error=String(error);report.stack=error.stack;process.exitCode=1;}
 finally{fs.writeFileSync(process.env.RESERVOIR_BRIEF_REPORT||"artifacts/single-brief-ui-report.json",JSON.stringify(report,null,2)+"\n");console.log(JSON.stringify(report,null,2));await browser.close();}
}
module.exports={fixture,run};if(require.main===module)run();
