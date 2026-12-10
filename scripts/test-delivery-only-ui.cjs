const fs=require('node:fs'),assert=require('node:assert/strict'),path=require('node:path');
const {chromium}=require('../apps/desktop/node_modules/playwright');
const {fixture}=require('./test-handoff-stages.cjs');
const root=path.resolve(__dirname,'..'),base=process.env.RESERVOIR_UI_URL||'http://127.0.0.1:4193';
(async()=>{const browser=await chromium.launch({channel:'msedge',headless:true}),report={scope:'Delivery-only current React UI with synthetic old states and IPC',scenes:[],external:0};try{for(const scene of [{language:'zh-CN',theme:'light',width:1080},{language:'en',theme:'dark',width:820},{language:'zh-CN',theme:'dark',width:820},{language:'en',theme:'light',width:1080}]){
 const p=await browser.newPage({viewport:{width:scene.width,height:900}}),errors=[];p.on('pageerror',e=>errors.push(e.message));await p.route('**/*',r=>new URL(r.request().url()).origin===base?r.continue():(report.external++,r.abort()));await p.addInitScript(fixture,scene);
 await p.addInitScript(()=>{const old=window.__TAURI_INTERNALS__.invoke;window.noReturnCalls=[];window.__TAURI_INTERNALS__.invoke=async(c,a)=>{window.noReturnCalls.push(c);const value=await old(c,a);if(c==='get_snapshot'){value.resultReturnEnabled=false;value.receiptMonitorVersion=1;}if(c==='get_batch_pack_info')value.attachments=0;return value;};});
 await p.goto(base);await p.locator('.sidebar>nav button').nth(1).click();await p.locator('.batch-row').first().waitFor();
 assert.equal(await p.locator('.nav-receipt-badge,.batch-receipt-badge,.batch-receipt-open').count(),0);
 await p.locator('.batch-row-open').first().click();await p.locator('.request-preview').waitFor();
 const deferred='.batch-optional-receipt,.receipt-panel,.cleanup-panel,.manual-result-editor,.verification-panel,.batch-waiting-results';
 assert.equal(await p.locator(deferred).count(),0);await p.locator('.handoff-copy-button').first().click();await p.locator('.batch-delivery-confirm .batch-confirm-handoff').click();
 await p.locator('.batch-delivery-confirm .batch-undo-handoff').waitFor();assert.equal(await p.locator(deferred).count(),0);
 await p.locator('.batch-frozen-items>summary').click();assert.equal(await p.locator('.batch-frozen-item').count(),1);await p.locator('.batch-back-button').click();await p.locator('.batch-row-open').nth(2).click();await p.locator('.request-preview').waitFor();
 assert.equal(await p.locator('.batch-current-state').innerText(),scene.language==='en'?'Sent':'已发送');assert.equal(await p.locator(deferred).count(),0);
 await p.evaluate(()=>window.dispatchEvent(new Event('focus')));const blocked=await p.evaluate(()=>window.noReturnCalls.filter(c=>/receipt|cleanup|verify_batch_outputs|apply_manual_batch_result/.test(c)));assert.deepEqual(blocked,[],'Deferred result components and pollers must never mount');
 await p.locator('.batch-back-button').click();assert.equal(await p.locator('.batch-row').count(),3);assert.equal(await p.evaluate(()=>document.documentElement.scrollWidth>innerWidth),false);assert.deepEqual(errors,[]);
 fs.mkdirSync(path.join(root,'artifacts/delivery-only225'),{recursive:true});await p.screenshot({path:path.join(root,`artifacts/delivery-only225/${scene.language}-${scene.theme}.png`)});report.scenes.push({...scene,result:'PASS',checks:'copy/confirm/undo kept; result/manual/verify/cleanup/wait/badges hidden; no result-related IPC; historical applied batch mapped to sent with materials retained; no overflow'});await p.close();
 }assert.equal(report.external,0);report.result='PASS';}catch(e){report.result='FAIL';report.error=String(e);report.stack=e.stack;process.exitCode=1;}finally{fs.writeFileSync(path.join(root,'artifacts/delivery-only225-report.json'),JSON.stringify(report,null,2));console.log(JSON.stringify(report,null,2));await browser.close();}})();
