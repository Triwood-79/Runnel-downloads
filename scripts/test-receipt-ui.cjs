async function openReceiptInput(page){const toggle=page.locator(".receipt-import-toggle");if(await toggle.getAttribute("aria-expanded")!=="true")await toggle.click();}
const assert=require('node:assert/strict'),fs=require('node:fs'),{chromium}=require('../apps/desktop/node_modules/playwright');
const base=process.env.RESERVOIR_UI_URL||'http://127.0.0.1:4193';
function fixture(scene){
 const settings={...scene,paused:false,currentTopic:'',hotkeys:{selected:'',annotated:'',screenshot:'',thought:''},handoffMode:'chat',excludedApps:[],packLanguage:scene.language};let serial=0;
 const items=[1,2,3].map(n=>({ref:'I0'+n,item:{id:'fixture-'+n,kind:'text',contentText:'Synthetic material '+n,contentMd:'',note:'Own note',topic:'',source:{app:'fixture',title:'Material '+n,url:'',window:'',file:'',page:'',section:''},capturedAt:'2026-10-20T10:00:00+08:00',updatedAt:'2026-10-20T10:00:00+08:00',enrichState:'none'},result:'pending',outputs:[]}));
 const detail={batch:{id:'B-20261020-99',title:'Synthetic receipt trial',instruction:'Compare the materials',state:'handed_off',packDir:'packs/synthetic',createdAt:'2026-10-20T10:00:00+08:00',language:scene.language,standingInstructions:'',count:3},items};
 const clone=x=>JSON.parse(JSON.stringify(x));window.receiptTest={applies:[],fail:false,previews:0};
 window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener(){}};
 window.__TAURI_INTERNALS__={metadata:{currentWindow:{label:'main'},currentWebview:{windowLabel:'main',label:'main'}},transformCallback:()=>++serial,unregisterCallback(){},invoke:async(c,a)=>{
  if(c.startsWith('plugin:'))return serial;
  if(c==='get_snapshot')return {batchApiVersion:1,resultReturnEnabled:true,settings:clone(settings),inbox:0,batches:1,recycle:0,items:[],hotkeyConflicts:[],dataDir:'C:/synthetic',systemLanguage:scene.language,version:'0.1.0'};
  if(c==='query_inbox')return {items:[],total:0,topics:[]};if(c==='list_batches')return [clone(detail.batch)];if(c==='get_batch')return clone(detail);
  if(c==='get_batch_pack_info')return {path:'C:/synthetic',tokens:1000,attachments:0,purpose:''};
  if(c==='get_batch_cleanup')return {verification:{batchId:a.id,token:'cleanup-fixture',rows:[{ref:'I01',state:'manual',reason:'no_outputs',outputs:[]}]},reports:[],pendingJobs:0};
  if(c==='verify_batch_outputs')return {batchId:a.id,token:'verify-fixture',rows:[{ref:'I01',state:'manual',reason:'no_outputs',outputs:[]}]};
  if(c==='open_result_folder'){(window.receiptTest.folders||=[]).push(clone(a));if(window.receiptTest.folderFail)throw 'unavailable';return;}
  if(c==='read_batch_receipt')throw 'file_missing';
  if(c==='preview_batch_receipt'){
   window.receiptTest.previews++;if(a.input.includes('another'))throw 'batch_mismatch';if(a.input.includes('invalid'))throw 'invalid_receipt';
   return {batchId:detail.batch.id,requiresBatchConfirmation:!a.input.includes('batch:'),unknownRefs:['I99'],token:'synthetic-token',rows:items.map((e,n)=>({ref:e.ref,previous:e.result,status:n===0?'done':n===1?'needs_user':e.result,note:n===0?'Compared <img src=x onerror=alert(1)>':n===1?'Which version?':'',outputs:n===0?['sandbox:/mnt/data/result.md']:[],included:n<2}))};
  }
  if(c==='apply_batch_receipt'){
   if(window.receiptTest.fail)throw 'stale_preview';window.receiptTest.applies.push(clone(a));items[0].result='done';items[0].resultNote='Compared';items[0].outputs=['sandbox:/mnt/data/result.md'];items[1].result='needs_user';detail.batch.state='receipt_applied';return clone(detail);
  }throw Error('Unexpected '+c);
 }};
}
module.exports={fixture};
if(require.main===module)(async()=>{
const report={time:new Date().toISOString(),scope:'Actual React/CSS with synthetic IPC only; parser and database verified independently in Rust',scenes:[],external:0};const browser=await chromium.launch({channel:'msedge',headless:true});
try{for(const scene of [{language:'zh-CN',theme:'light',width:1080},{language:'en',theme:'dark',width:820},{language:'zh-CN',theme:'dark',width:820},{language:'en',theme:'light',width:1080}]){
 const p=await browser.newPage({viewport:{width:scene.width,height:760}}),errors=[];p.on('pageerror',e=>errors.push(e.message));await p.route('**/*',r=>new URL(r.request().url()).origin===base?r.continue():(report.external++,r.abort()));await p.addInitScript(fixture,scene);await p.goto(base);await p.locator('.sidebar').waitFor();await p.locator('.sidebar>nav button').nth(1).click();await p.locator('.batch-row').click();
 await p.locator('.batch-optional-receipt>summary').click();const panel=p.locator('.receipt-panel'),input=panel.locator('.receipt-import textarea'),previewButton=panel.locator('button').filter({hasText:scene.language==='en'?'Preview results':'预览处理结果'});await openReceiptInput(p);await input.waitFor();
 assert(await previewButton.isDisabled());await openReceiptInput(p);await input.fill('batch: another\nI01: done');await previewButton.click();await panel.getByRole('alert').waitFor();assert.equal(await panel.locator('.receipt-preview').count(),0);assert.equal(await p.evaluate(()=>window.receiptTest.applies.length),0);
 await openReceiptInput(p);await input.fill('invalid');await previewButton.click();await panel.getByRole('alert').waitFor();assert.equal(await input.inputValue(),'invalid');
 await openReceiptInput(p);await input.fill('I01: done | Compared');await previewButton.click();const preview=panel.locator('.receipt-preview');await preview.waitFor();const apply=preview.getByRole('button',{name:scene.language==='en'?'Confirm and apply results':'确认并应用结果',exact:true});assert(await apply.isDisabled());assert.equal(await preview.locator('img').count(),0);assert((await preview.innerText()).includes('尚待核验')||(await preview.innerText()).includes('not been verified'));
 await preview.locator('input[type=checkbox]').check();assert(await apply.isEnabled());await openReceiptInput(p);await input.fill('I01: done | Changed after preview');assert.equal(await panel.locator('.receipt-preview').count(),0);assert.equal(await p.evaluate(()=>window.receiptTest.applies.length),0);
 await previewButton.click();await preview.locator('input[type=checkbox]').check();await p.evaluate(()=>window.receiptTest.fail=true);await apply.click();await panel.getByRole('alert').waitFor();assert.equal(await input.inputValue(),'I01: done | Changed after preview');assert.equal(await panel.locator('.receipt-preview').count(),0);
 await p.evaluate(()=>window.receiptTest.fail=false);await openReceiptInput(p);await input.fill('batch: B-20261020-99\nI01: done');await previewButton.click();assert.equal(await preview.locator('input[type=checkbox]').count(),0);assert.equal(await p.evaluate(()=>window.receiptTest.applies.length),0);
 await preview.getByRole('button',{name:scene.language==='en'?'Cancel':'取消',exact:true}).click();assert.equal(await p.evaluate(()=>window.receiptTest.applies.length),0);await previewButton.click();
 fs.mkdirSync('artifacts/receipt-ui',{recursive:true});await panel.scrollIntoViewIfNeeded();await p.screenshot({path:`artifacts/receipt-ui/${scene.language}-${scene.theme}.png`});await apply.click();await panel.locator('.receipt-saved').waitFor();const success=panel.locator('.receipt-success');await success.waitFor();
 assert.equal(await success.evaluate(e=>e===document.activeElement),true);
 assert.equal(await success.locator('strong').textContent(),scene.language==='en'?'Results saved':'处理结果已保存');
 const successBox=await success.boundingBox();assert(successBox.y>=0&&successBox.y+successBox.height<=760,'Saved confirmation stays in view');
 assert.equal(await success.locator('svg').count(),1);assert.equal(await success.evaluate(e=>getComputedStyle(e).backgroundColor===getComputedStyle(document.body).backgroundColor),false);
 assert.equal(await preview.getByRole('button',{name:scene.language==='en'?'Confirm and apply results':'确认并应用结果',exact:true}).count(),0);
 assert.equal(await preview.locator('.receipt-results>li').count(),3,'Keep reviewed rows stable after saving');
 await p.screenshot({path:`artifacts/receipt-ui/${scene.language}-${scene.theme}-saved.png`});
 assert.equal(await p.evaluate(()=>window.receiptTest.applies.length),1);assert.equal(await input.inputValue(),'');await panel.locator('.receipt-technical summary').click();assert((await panel.locator('.receipt-technical').innerText()).includes('sandbox:/mnt/data/result.md'));
 await panel.getByRole('button',{name:scene.language==='en'?'Find local results':'查找本地处理结果',exact:true}).click();await panel.getByRole('alert').waitFor();await panel.locator('.receipt-success').waitFor();
 await p.locator('.batch-back-button').click();await p.locator('.batch-row-open').click();await p.locator('.batch-optional-receipt>summary').click();await panel.locator('.receipt-success').waitFor();
 assert.equal(await panel.locator('.receipt-success strong').textContent(),scene.language==='en'?'Results saved':'处理结果已保存');
 await openReceiptInput(p);await panel.locator('.receipt-import textarea').fill('A new, unsaved receipt draft');assert.equal(await panel.locator('.receipt-success').count(),0,'An unsaved new draft must not show a saved confirmation');
 await openReceiptInput(p);await panel.locator('.receipt-import textarea').fill('');await panel.locator('.receipt-success').waitFor();
 assert.equal(await p.evaluate(()=>document.documentElement.scrollWidth>innerWidth),false);assert.deepEqual(errors,[]);report.scenes.push({...scene,result:'PASS',checks:'wrong batch / invalid / manual batch confirmation / cancel / stale failure / edit invalidation / explicit single apply / prominent saved status / focus and viewport / revisit persistence / no false saved status for new drafts / saved results / unverified output / safe text rendering / file missing / no overflow'});await p.close();
}assert.equal(report.external,0);report.result='PASS';}catch(e){report.result='FAIL';report.error=String(e);report.stack=e.stack;process.exitCode=1;}finally{fs.writeFileSync('artifacts/receipt-ui-report.json',JSON.stringify(report,null,2));console.log(JSON.stringify(report,null,2));await browser.close();}
})();
