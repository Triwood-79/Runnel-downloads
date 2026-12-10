const assert=require('node:assert/strict'),fs=require('node:fs'),{chromium}=require('../apps/desktop/node_modules/playwright');
const base='http://127.0.0.1:4193';
function fixture(scene){
const settings={...scene,paused:false,currentTopic:'',hotkeys:{selected:'',annotated:'',screenshot:'',thought:''},handoffMode:'chat',excludedApps:[],packLanguage:scene.language};let serial=0;
const make=(id,state,title)=>({id,title,instruction:'Summarize only',state,packDir:'packs/'+id,createdAt:'2026-10-20T10:00:00+08:00',language:scene.language,standingInstructions:'',count:1,...(state==='copied'?{copiedAt:'2026-10-20T10:05:00+08:00'}:{})});
const batches=[make('B-20261020-91','sealed','Synthetic sealed '+('Long title 长标题 '.repeat(8))),make('B-20261020-92','copied','Synthetic copied'),make('B-20261020-93','receipt_applied','Saved receipt fixture')];
const item={id:'synthetic',kind:'text',contentText:'Original synthetic material',contentMd:'',note:'Own note',topic:'',source:{app:'fixture',title:'Source',url:'',window:'',file:'',page:'',section:''},capturedAt:batches[0].createdAt,updatedAt:batches[0].createdAt,enrichState:'none'};
const clone=v=>JSON.parse(JSON.stringify(v));window.stageTest={confirms:[],undos:[],copies:[],failConfirm:false,failCopy:false};window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener(){}};
window.__TAURI_INTERNALS__={metadata:{currentWindow:{label:'main'},currentWebview:{windowLabel:'main',label:'main'}},transformCallback:()=>++serial,unregisterCallback(){},invoke:async(c,a)=>{
 if(c.startsWith('plugin:'))return serial;
 if(c==='get_snapshot')return {batchApiVersion:1,resultReturnEnabled:true,settings:clone(settings),inbox:0,batches:3,recycle:0,items:[],hotkeyConflicts:[],dataDir:'C:/synthetic',systemLanguage:scene.language,version:'0.1.0'};
 if(c==='query_inbox')return {items:[],total:0,topics:[]};if(c==='list_batches')return clone(batches);
 const b=batches.find(b=>b.id===a?.id);
 if(c==='get_batch')return {batch:clone(b),items:[{ref:'I01',item:clone(item),result:b.state==='receipt_applied'?'done':'pending',outputs:[]}]};
 if(c==='get_batch_pack_info')return {path:'C:/synthetic',tokens:100,attachments:1,purpose:''};
 if(c==='confirm_batch_handoff'){
  if(window.stageTest.failConfirm)throw 'Synthetic failure';if(!['sealed','copied'].includes(b.state))throw 'Changed';window.stageTest.confirms.push(b.id);b.state='handed_off';b.handoffToken='token-'+(++serial);b.handedOffAt='2026-10-20T10:07:00+08:00';return clone(b);
 }
 if(c==='undo_batch_handoff'){
  if(b.state!=='handed_off'||a.token!==b.handoffToken)throw 'Stale';window.stageTest.undos.push(b.id);b.state=b.copiedAt?'copied':'sealed';delete b.handoffToken;return clone(b);
 }
 if(c==='get_batch_cleanup')return {verification:{batchId:a.id,token:'cleanup-fixture',rows:[{ref:'I01',state:'manual',reason:'no_outputs',outputs:[]}]},reports:[],pendingJobs:0};
  if(c==='verify_batch_outputs')return {batchId:a.id,token:'verify-fixture',rows:[{ref:'I01',state:'manual',reason:'no_outputs',outputs:[]}]};
  if(c==='handoff_batch'){
  if(window.stageTest.failCopy)throw 'Clipboard failure';window.stageTest.copies.push(a.action);if(['markdown','instruction'].includes(a.action)){if(b.state==='sealed')b.state='copied';b.copiedAt='2026-10-20T10:08:00+08:00';}return null;
 }
 throw Error('Unexpected '+c);
}};
}
async function run(){
 const report={timestamp:new Date().toISOString(),scope:'Actual React/CSS with synthetic IPC; no real data, clipboard or AI',scenes:[],external:0};
 const browser=await chromium.launch({channel:'msedge',headless:true});
 try{
  for(const scene of [{language:'zh-CN',theme:'light',width:1080},{language:'en',theme:'dark',width:820},{language:'zh-CN',theme:'dark',width:820},{language:'en',theme:'light',width:1080}]){
   const p=await browser.newPage({viewport:{width:scene.width,height:900}}),errors=[];
   p.on('pageerror',e=>errors.push(e.message));
   await p.route('**/*',r=>new URL(r.request().url()).origin===base?r.continue():(report.external++,r.abort()));
   await p.addInitScript(fixture,scene);await p.goto(base);
   await p.locator('.sidebar>nav button').nth(1).click();await p.locator('.batch-row').first().waitFor();
   const first=p.locator('.batch-row').nth(0),second=p.locator('.batch-row').nth(1),saved=p.locator('.batch-row').nth(2);
   assert.equal(await first.locator('.batch-confirm-handoff').isVisible(),false,'Low-frequency row action starts folded');
   assert.equal(await saved.locator('.batch-confirm-handoff').count(),0);
   assert(!(await p.locator('.batch-list').innerText()).includes('B-20261020'),'Batch IDs stay in history');
   await second.locator('.batch-row-menu>summary').click();
   await p.evaluate(()=>window.stageTest.failConfirm=true);await second.locator('.batch-confirm-handoff').click();await p.getByRole('alert').waitFor();
   assert.equal(await second.locator('.batch-undo-handoff').count(),0);
   await p.evaluate(()=>window.stageTest.failConfirm=false);await second.locator('.batch-confirm-handoff').click();await second.locator('.batch-undo-handoff').waitFor();
   assert.equal(await p.locator('.batch-progress').count(),0,'List action must not open detail');
   await second.locator('.batch-undo-handoff').click();await second.locator('.batch-confirm-handoff').waitFor();
   assert.equal(await p.evaluate(()=>window.stageTest.undos.length),1);
   await first.locator('.batch-row-open').click();
   const records=p.locator('.batch-records');assert.equal(await records.evaluate(e=>e.open),false);
   assert.equal(await p.locator('.batch-progress li').count(),3);
   assert.equal(await p.locator('.batch-optional-receipt').evaluate(e=>e.open),false);
   assert.equal(await p.locator('.batch-frozen-items').evaluate(e=>e.open),false);
   assert.equal(await p.locator('.batch-delivery-confirm .batch-confirm-handoff').count(),0,'Confirmation follows a successful text copy');
   const back=p.locator('.batch-back-button');assert.equal(await back.textContent(),scene.language==='en'?'Back to batches':'返回批次');
   const b=await back.boundingBox(),h=await p.locator('.batch-page .page-heading').boundingBox();assert(b.height>=44&&b.y+b.height<=h.y,'Return navigation precedes the title');
   await p.keyboard.press('Tab');await back.focus();assert(await back.evaluate(e=>e.matches(':focus-visible')));await p.keyboard.press('Enter');await p.locator('.batch-list').waitFor();
   await first.locator('.batch-row-open').click();
   const options=p.locator('.batch-more-handoff');await options.locator(':scope>summary').click();
   await options.getByRole('button',{name:scene.language==='en'?'Open pack folder':'打开上下文包文件夹',exact:true}).click();
   assert.equal(await p.locator('.batch-current-state').textContent(),scene.language==='en'?'Not sent':'待发送');
   const copy=p.locator('.handoff-delivery>.handoff-actions .handoff-copy-button').first();
   await p.evaluate(()=>window.stageTest.failCopy=true);await copy.click();await p.locator('.handoff-copy-message[role=alert]').waitFor();
   assert.equal(await p.locator('.batch-delivery-confirm .batch-confirm-handoff').count(),0,'Copy failure must not enable confirmation');
   await p.evaluate(()=>window.stageTest.failCopy=false);await copy.click();await p.locator('.batch-delivery-confirm .batch-confirm-handoff').waitFor();
   assert.equal(await p.locator('.batch-current-state').textContent(),scene.language==='en'?'Copied, not sent':'已复制，待发送');
   assert.equal(await p.locator('.batch-optional-receipt').evaluate(e=>e.open),false);
   const confirm=p.locator('.batch-delivery-confirm .batch-confirm-handoff');
   const c=await confirm.boundingBox(),cp=await copy.boundingBox();assert(c.y<cp.y+cp.height&&c.x>cp.x,'Confirmation stays next to the copy action');
   await confirm.click();await p.locator('.batch-delivery-confirm .batch-undo-handoff').waitFor();
   assert.equal(await p.locator('.batch-current-state').textContent(),scene.language==='en'?'Sent':'已发送');
   await p.locator('.batch-delivery-confirm .batch-undo-handoff').click();await confirm.waitFor();
   assert.equal(await p.locator('.batch-current-state').textContent(),scene.language==='en'?'Copied, not sent':'已复制，待发送');
   await records.locator(':scope>summary').click();assert.equal(await p.locator('.batch-progress li[aria-current=step]').textContent(),scene.language==='en'?'Context copied':'已复制上下文');
   await p.locator('.batch-back-button').click();await first.locator('.batch-row-menu>summary').click();await first.locator('.batch-confirm-handoff').click();await first.locator('.batch-undo-handoff').waitFor();
   assert.equal(await p.locator('.batch-list .batch-row').count(),3);assert.equal(await p.locator('.batch-progress').count(),0);
   assert.equal(await p.evaluate(()=>document.documentElement.scrollWidth>innerWidth),false);assert.deepEqual(errors,[]);
   fs.mkdirSync('artifacts/handoff-stages',{recursive:true});await p.screenshot({path:`artifacts/handoff-stages/${scene.language}-${scene.theme}-list.png`});
   report.scenes.push({...scene,result:'PASS',checks:'folded row actions; failed confirm/copy retained; copy distinct from send; adjacent explicit confirmation and undo; return keyboard and position; folded history/materials/results; no IDs in list; no data removal or automatic result application; bilingual layout'});
   await p.close();
  }
  assert.equal(report.external,0);report.result='PASS';
 }catch(e){report.result='FAIL';report.error=String(e);report.stack=e.stack;process.exitCode=1;}
 finally{fs.writeFileSync('artifacts/handoff-stages-ui.json',JSON.stringify(report,null,2));console.log(JSON.stringify(report,null,2));await browser.close();}
}
module.exports={fixture,run};if(require.main===module)run();
