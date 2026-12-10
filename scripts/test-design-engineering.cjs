const assert=require('node:assert/strict'),fs=require('node:fs'),{chromium}=require('../apps/desktop/node_modules/playwright');
const {fixture:briefFixture}=require('./test-single-brief.cjs'),{fixture:stageFixture}=require('./test-handoff-stages.cjs');
const base=process.env.RESERVOIR_UI_URL||'http://127.0.0.1:4197';
function interactionFixture(){
 const old=window.__TAURI_INTERNALS__.invoke;let settings;
 window.designTest={failSave:false,saves:0,delayCopy:false,releaseCopy:null};
 window.__TAURI_INTERNALS__.invoke=async(c,a)=>{
  if(c==='get_snapshot'){const s=await old(c,a);settings??=s.settings;return {...s,settings,onboardingVersion:1};}
  if(c==='list_capture_topics')return settings?.currentTopic?[settings.currentTopic]:[];
  if(c==='manage_capture_topic'){if(window.designTest.failSave)throw 'topic_save_failed';settings={...settings,currentTopic:a.change.name};window.designTest.saves++;return;}
  if(c==='set_preferences'){if(window.designTest.failSave)throw 'Synthetic save failure';settings=a.settings;window.designTest.saves++;return window.__TAURI_INTERNALS__.invoke('get_snapshot');}
  if(c==='related_inbox_choices')return [];
  if(c==='get_inbox_item')return (await old('query_inbox',{})).items.find(i=>i.id===a.id);
  if(c==='handoff_batch'&&window.designTest.delayCopy)await new Promise(resolve=>window.designTest.releaseCopy=resolve);
  return old(c,a);
 };
}
async function run(){
 const report={timestamp:new Date().toISOString(),scope:'Actual React/CSS; synthetic IPC only; no real data or clipboard',scenes:[],external:0};
 const browser=await chromium.launch({channel:'msedge',headless:true});
 const scenes=[{language:'zh-CN',theme:'light',width:1080},{language:'en',theme:'dark',width:820},{language:'zh-CN',theme:'dark',width:820},{language:'en',theme:'light',width:1080}];
 fs.mkdirSync('artifacts/emil256',{recursive:true});
 try{for(const scene of scenes){
  const p=await browser.newPage({viewport:{width:scene.width,height:580}}),errors=[];p.on('pageerror',e=>errors.push(e.message));
  await p.route('**/*',r=>new URL(r.request().url()).origin===base?r.continue():(report.external++,r.abort()));
  await p.addInitScript({content:'('+briefFixture.toString()+')('+JSON.stringify({...scene,legacy:false})+');('+interactionFixture.toString()+')();'});
  await p.goto(base);await p.locator('.capture-card').first().waitFor();
  const topic=p.locator('.topic-chip select'),topicDialog=p.locator('.topic-manager'),editor=topicDialog.locator('input');
  await topic.selectOption('new');await editor.fill('Discard me');await p.keyboard.press('Escape');await topicDialog.waitFor({state:'hidden'});assert(await topic.evaluate(e=>e===document.activeElement));
  await topic.selectOption('new');await editor.fill('Retain failed topic');await p.evaluate(()=>window.designTest.failSave=true);await editor.press('Enter');await topicDialog.getByRole('alert').waitFor();assert.equal(await editor.inputValue(),'Retain failed topic');
  await p.evaluate(()=>window.designTest.failSave=false);await editor.press('Enter');await topicDialog.waitFor({state:'hidden'});assert(await topic.evaluate(e=>e===document.activeElement));
  const edit=p.locator('.capture-actions>button').first();await edit.focus();await p.keyboard.press('Enter');const dialog=p.locator('dialog.item-detail'),text=dialog.locator('textarea').first();await text.waitFor();assert(await text.evaluate(e=>e===document.activeElement));
  assert.deepEqual(await text.evaluate(e=>({style:getComputedStyle(e).outlineStyle,width:getComputedStyle(e).outlineWidth})),{style:'solid',width:'2px'});
  await text.fill('Unsaved synthetic edit');p.once('dialog',d=>d.dismiss());await p.keyboard.press('Escape');assert.equal(await text.inputValue(),'Unsaved synthetic edit');p.once('dialog',d=>d.accept());await p.keyboard.press('Escape');await dialog.waitFor({state:'detached'});assert(await edit.evaluate(e=>e===document.activeElement));
  const shortcut=p.locator('.shortcuts>button');await shortcut.focus();await p.keyboard.press('Enter');const pop=p.locator('.shortcut-popover');await pop.waitFor();const bounds=await pop.boundingBox();assert(bounds.x>=0&&bounds.x+bounds.width<=scene.width&&bounds.y+bounds.height<=580);await p.keyboard.press('Escape');assert(await shortcut.evaluate(e=>e===document.activeElement));
  await p.locator('.selection-bar button').first().click();const seal=p.locator('.seal');await seal.focus();await p.keyboard.press('Enter');const sealDialog=p.locator('.seal-dialog');await sealDialog.waitFor();await p.keyboard.press('Escape');await sealDialog.waitFor({state:'detached'});assert(await seal.evaluate(e=>e===document.activeElement));
  await p.keyboard.press('Enter');await sealDialog.locator('button[type=submit]').waitFor();await sealDialog.locator('button[type=submit]').click();await p.locator('.batch-heading-line h1').waitFor();assert(await p.locator('.batch-heading-line h1').evaluate(e=>e===document.activeElement),'Sealed detail receives focus');
  await p.locator('.batch-back-button').click();const row=p.locator('.batch-row-open');await row.waitFor();assert(await row.evaluate(e=>e===document.activeElement));await row.press('Enter');await p.locator('.batch-heading-line h1').waitFor();assert(await p.locator('.batch-heading-line h1').evaluate(e=>e===document.activeElement));await p.locator('.batch-back-button').click();assert(await row.evaluate(e=>e===document.activeElement));
  await p.locator('.sidebar-bottom>nav button').click();const panel=p.locator('.batch-settings'),summary=panel.locator(':scope>summary');await summary.focus();await p.keyboard.press('Enter');const standing=panel.locator('textarea').first();await standing.fill('Unsaved standing instruction');await summary.focus();await p.keyboard.press('Enter');assert.equal(await panel.evaluate(e=>e.open),false);await p.keyboard.press('Enter');assert.equal(await standing.inputValue(),'Unsaved standing instruction');assert.equal(await p.evaluate(()=>window.designTest.saves),1);
  await p.locator('.sidebar>nav button').first().click();await topic.focus();
  assert(await topic.evaluate(e=>e===document.activeElement),'Topic dropdown can receive keyboard focus');
  assert.notEqual(await topic.evaluate(e=>getComputedStyle(e.parentElement).boxShadow),'none','Topic focus ring is visible');
  assert.equal(await p.evaluate(()=>document.documentElement.scrollWidth>innerWidth),false);assert.deepEqual(errors,[]);await topic.focus();await p.screenshot({path:`artifacts/emil256/${scene.language}-${scene.theme}-focus.png`});
  report.scenes.push({...scene,flow:'topic cancel/failure/save; detail initial focus, dirty reject/accept and restore; seal cancel/restore and successful detail focus; row/back; settings fold retains draft; shortcut containment/Escape; dropdown keyboard focus',result:'PASS',errors});await p.close();
 }
 // Copy lifecycle: pending, failed retry and explicit confirmation stay distinct.
 const p=await browser.newPage({viewport:{width:1080,height:760}});await p.addInitScript({content:'('+stageFixture.toString()+')({language:"zh-CN",theme:"light"});('+interactionFixture.toString()+')();'});await p.goto(base);await p.locator('.sidebar>nav button').nth(1).click();await p.locator('.batch-row-open').first().click();const copy=p.locator('.handoff-delivery>.handoff-actions .handoff-copy-button').first();
 await p.evaluate(()=>{window.designTest.delayCopy=true;window.stageTest.failCopy=true});await copy.click();await p.waitForFunction(()=>window.designTest.releaseCopy!==null);assert(await copy.isDisabled());await p.evaluate(()=>{window.designTest.releaseCopy();window.designTest.delayCopy=false});await p.locator('.handoff-copy-message[role=alert]').waitFor();assert(await copy.isEnabled());assert.equal(await p.locator('.batch-delivery-confirm .batch-confirm-handoff').count(),0);
 await copy.click();await p.locator('.handoff-copy-message[role=alert]').waitFor();await p.evaluate(()=>window.stageTest.failCopy=false);await copy.click();await p.locator('.batch-delivery-confirm .batch-confirm-handoff').waitFor();assert.equal(await p.evaluate(()=>window.stageTest.confirms.length),0);await p.locator('.batch-delivery-confirm .batch-confirm-handoff').click();await p.locator('.batch-delivery-confirm .batch-undo-handoff').waitFor();assert.equal(await p.evaluate(()=>window.stageTest.confirms.length),1);await p.close();
 assert.equal(report.external,0);report.copyLifecycle='PASS';report.result='PASS';
 }catch(e){report.result='FAIL';report.error=String(e);report.stack=e.stack;process.exitCode=1;}
 finally{fs.writeFileSync('artifacts/emil256/ui-report.json',JSON.stringify(report,null,2));console.log(JSON.stringify(report,null,2));await browser.close();}
}
module.exports={run};if(require.main===module)run();
