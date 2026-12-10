const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const crypto=require('node:crypto');
const {chromium}=require('../apps/desktop/node_modules/playwright');
const {fixture}=require('./test-receipt-ui.cjs');
const base=process.env.RESERVOIR_UI_URL||'http://127.0.0.1:4193';
const root=path.resolve(__dirname,'..');
const original=fs.readFileSync(path.join(root,'apps/desktop/src/assets/THIRD_PARTY_NOTICES.txt'),'utf8');
const inventory=JSON.parse(fs.readFileSync(path.join(root,'apps/desktop/src/assets/third-party-inventory.json'),'utf8'));
const sha=s=>crypto.createHash('sha256').update(s).digest('hex');
const output=path.join(root,'artifacts/licenses230');
fs.mkdirSync(output,{recursive:true});
(async()=>{
 const browser=await chromium.launch({channel:'msedge',headless:true});
 const report={scope:'Actual complete bundled notices, synthetic application IPC; no normal data',scenes:[],externalRequests:0};
 try{
  for(const scene of [{language:'zh-CN',theme:'light',width:1080},{language:'zh-CN',theme:'dark',width:820},{language:'en',theme:'light',width:820},{language:'en',theme:'dark',width:1080}]){
   const page=await browser.newPage({viewport:{width:scene.width,height:760}});
   const errors=[],requests=[];
   page.on('pageerror',e=>errors.push(e.message));
   page.on('request',r=>requests.push(r.url()));
   await page.route('**/*',r=>new URL(r.request().url()).origin===base?r.continue():(report.externalRequests++,r.abort()));
   await page.addInitScript(fixture,scene);
   await page.goto(base);
   await page.locator('.sidebar-bottom nav button').click();
   const notices=page.locator('.about-licenses');
   const about=notices.locator('xpath=ancestor::details[contains(@class,"settings-section")]');
   await about.locator(':scope>summary').click();
   assert.equal(await notices.locator('pre').count(),0);
   assert.equal(requests.some(url=>/LicenseNotices|THIRD_PARTY_NOTICES/.test(url)),false,'Full text stays unloaded before actual expansion');
   await page.evaluate(()=>{window.licenseLongTasks=[];window.licenseObserver=new PerformanceObserver(list=>window.licenseLongTasks.push(...list.getEntries().map(e=>e.duration)));window.licenseObserver.observe({type:'longtask'})});
   const started=Date.now();
   await notices.locator(':scope>summary').click();
   const selector=notices.getByRole('combobox',{name:scene.language==='en'?'Component':'组件',exact:true});
   await selector.waitFor();
   const pre=notices.locator('pre');
   assert.equal(await pre.textContent(),original.slice(0,original.indexOf('\n'+'='.repeat(78)+'\n')));
   await page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));
   const initialOpenMs=Date.now()-started;
   assert.equal(await selector.locator('option').count(),inventory.packages.length+1);
   const options=await selector.locator('option').evaluateAll(all=>all.map(o=>({value:o.value,label:o.textContent})));
   const mpl=options.find(o=>o.label.startsWith('selectors '));
   assert(mpl,'A declared MPL component remains accessible');
   await selector.selectOption(mpl.value);
   assert((await pre.textContent()).includes('Mozilla Public License'));
   // Read all displayed entries once, independently proving the UI loses no text.
   if(report.scenes.length===0){
    let combined='',maxEntryChars=0;
    for(const option of options){
     await selector.selectOption(option.value);
     const text=await pre.textContent();combined+=text;maxEntryChars=Math.max(maxEntryChars,text.length);
     assert(text.length<100000,'One action must not lay out the full multi-megabyte text');
    }
    assert.equal(combined,original,'All entries concatenate to the exact original bundled notices');
    report.fullText={entries:options.length,characters:combined.length,sha256:sha(combined),maxEntryChars,byteExact:true};
   }
   const largestOption=options.find(o=>o.label.startsWith('crossbeam-channel '));assert(largestOption);
   await selector.selectOption(largestOption.value);
   await pre.evaluate(e=>e.scrollTop=e.scrollHeight);
   await selector.selectOption(mpl.value);
   assert.equal(await pre.evaluate(e=>e.scrollTop),0,'Each newly chosen component starts at its beginning');
   await selector.focus();await page.keyboard.press('Home');
   assert.equal(await selector.inputValue(),'0');
   await page.keyboard.press('ArrowDown');assert.equal(await selector.inputValue(),'1');
   assert.equal(await notices.locator('a,img,script').count(),0,'Notices remain plain text');
   await notices.locator(':scope>summary').click();await pre.waitFor({state:'detached'});
   await notices.locator(':scope>summary').click();await pre.waitFor({state:'visible'});
   assert.equal(await selector.inputValue(),'0');
   assert.equal(await page.evaluate(()=>document.documentElement.scrollWidth>innerWidth),false);
   await notices.screenshot({path:path.join(output,`${scene.language}-${scene.theme}.png`)});
   await page.waitForTimeout(80);
   const longTasks=await page.evaluate(()=>{window.licenseObserver.disconnect();return window.licenseLongTasks});
   assert(Math.max(0,...longTasks)<250,'Expanding and browsing notices must not reproduce the prior 335ms blocking task');
   await page.locator('.sidebar>nav button').first().click();
   await page.locator('.inbox-browser').waitFor();
   assert.deepEqual(errors,[]);
   report.scenes.push({...scene,result:'PASS',initialOpenMs,maxLongTaskMs:Math.max(0,...longTasks),checks:'deferred load; overview/component selection; complete MPL text; keyboard selection; bounded layout; scroll reset; collapse/reopen; collection navigation; no overflow/errors'});
   await page.close();
  }
  assert.equal(report.externalRequests,0);report.result='PASS';
 }catch(e){report.result='FAIL';report.error=String(e);report.stack=e.stack;process.exitCode=1}
 finally{fs.writeFileSync(path.join(output,'report.json'),JSON.stringify(report,null,2));console.log(JSON.stringify(report,null,2));await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1});
