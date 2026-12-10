const assert=require('node:assert/strict');
const fs=require('node:fs'),path=require('node:path');
const {spawn,spawnSync}=require('node:child_process');
const {chromium}=require('../apps/desktop/node_modules/playwright');
const root=path.resolve(__dirname,'..'),output=path.join(root,'artifacts/licenses230');
const data=path.join(output,'native-'+Date.now());
const exe=path.join(root,'target/debug/reservoir-desktop.exe');
const report={scope:'Actual compiled native Tauri/WebView2, owned empty profile only; no normal user data',checks:[]};
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
fs.mkdirSync(data,{recursive:true});
(async()=>{
 let child,browser;
 try{
  child=spawn(exe,['--autostart'],{cwd:root,windowsHide:true,stdio:'ignore',env:{...process.env,RESERVOIR_TEST_DATA_DIR:data,RESERVOIR_TEST_NO_SELECTION:'1',WEBVIEW2_USER_DATA_FOLDER:path.join(data,'webview'),WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:'--remote-debugging-port=9270 --remote-debugging-address=127.0.0.1'}});
  let main;
  for(let i=0;i<120;i++){
   if(child.exitCode!==null)throw Error('Owned native app exited during setup');
   try{
    browser??=await chromium.connectOverCDP('http://127.0.0.1:9270');
    main=browser.contexts().flatMap(context=>context.pages()).find(p=>p.url()!=='about:blank'&&!p.url().includes('?window='));
    if(main){await main.locator('.sidebar').waitFor({timeout:1000});break}
   }catch{}
   await sleep(250);
  }
  assert(main,'Native main WebView ready');main.setDefaultTimeout(15000);
  const call=(command,args={})=>main.evaluate(({command,args})=>window.__TAURI_INTERNALS__.invoke(command,args),{command,args});
  let snapshot=await call('get_snapshot');
  const cleanPath=s=>s.startsWith('\\\\?\\')?s.slice(4):s;
  assert.equal(path.resolve(cleanPath(snapshot.dataDir)),data);assert.equal(snapshot.inbox,0);assert.equal(snapshot.batches,0);assert.equal(snapshot.resultReturnEnabled,false);
  for(let i=0;i<100;i++){
   const logs=path.join(data,'logs');
   if(fs.existsSync(logs)&&fs.readdirSync(logs).some(name=>name.endsWith('.log')&&fs.readFileSync(path.join(logs,name),'utf8').includes('desktop initialized')))break;
   if(i===99)throw Error('Native setup marker missing');await sleep(100);
  }
  await call('complete_onboarding');await main.reload();await main.locator('.sidebar').waitFor();
  await main.locator('.sidebar-bottom nav button').click();
  const notices=main.locator('.about-licenses');
  await notices.locator('xpath=ancestor::details[contains(@class,"settings-section")]').locator(':scope>summary').click();
  assert.equal(await notices.locator('pre').count(),0);
  await main.evaluate(()=>{window.licenseLongTasks=[];if(!PerformanceObserver.supportedEntryTypes.includes('longtask'))throw Error('Long task observer unavailable');window.licenseObserver=new PerformanceObserver(list=>window.licenseLongTasks.push(...list.getEntries().map(e=>e.duration)));window.licenseObserver.observe({type:'longtask'})});
  const start=Date.now();await notices.locator(':scope>summary').click();
  const selector=notices.locator('select'),pre=notices.locator('pre');await selector.waitFor();
  await pre.evaluate(e=>e.getBoundingClientRect().height);report.initialOpenMs=Date.now()-start;
  assert((await pre.textContent()).length<1000);
  const options=await selector.locator('option').evaluateAll(all=>all.map(o=>({value:o.value,label:o.textContent})));
  assert.equal(options.length,310);const largest=options.find(o=>o.label.startsWith('crossbeam-channel '));assert(largest);
  await selector.selectOption(largest.value);report.largestEntryChars=(await pre.textContent()).length;assert.equal(report.largestEntryChars,45670);
  await pre.evaluate(e=>e.scrollTop=e.scrollHeight);
  const mpl=options.find(o=>o.label.startsWith('selectors '));assert(mpl);await selector.selectOption(mpl.value);assert((await pre.textContent()).includes('Mozilla Public License'));assert.equal(await pre.evaluate(e=>e.scrollTop),0);
  await notices.screenshot({path:path.join(output,'native-notices.png')});
  await notices.locator(':scope>summary').click();await pre.waitFor({state:'detached'});await notices.locator(':scope>summary').click();await pre.waitFor({state:'visible'});assert.equal(await selector.inputValue(),'0');
  await sleep(100);report.longTasksMs=await main.evaluate(()=>{window.licenseObserver.disconnect();return window.licenseLongTasks});report.maxLongTaskMs=Math.max(0,...report.longTasksMs);assert(report.maxLongTaskMs<250);
  await main.locator('.sidebar>nav button').first().click();await main.locator('.inbox-browser').waitFor();snapshot=await call('get_snapshot');assert.equal(snapshot.inbox,0);assert.equal(snapshot.batches,0);
  report.checks.push('Isolated root and zero materials verified; native complete local lazy notices; all310 choices; largest45670-character text; full MPL; scroll reset; collapse/reopen; no blocking task>=250ms; collection remains usable; zero captures/batches');report.result='PASS';
 }catch(e){report.result='FAIL';report.error=String(e);report.stack=e.stack;process.exitCode=1}
 finally{
  if(browser)try{await browser.close()}catch{}
  if(child&&child.exitCode===null){const stopped=spawnSync('taskkill',['/PID',String(child.pid),'/T','/F'],{windowsHide:true,stdio:'ignore'});report.ownedAppStopped=stopped.status===0}else report.ownedAppStopped=true;
  fs.writeFileSync(path.join(output,'native-report.json'),JSON.stringify(report,null,2));console.log(JSON.stringify(report,null,2));
 }
})().catch(e=>{console.error(e);process.exitCode=1});
