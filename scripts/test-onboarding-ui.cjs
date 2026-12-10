const assert=require('node:assert/strict'),fs=require('node:fs'),{chromium}=require('../apps/desktop/node_modules/playwright'),{fixture}=require('./test-receipt-ui.cjs');
const base='http://127.0.0.1:4193';
function m6Fixture(){
 const old=window.__TAURI_INTERNALS__.invoke;window.guideTest={marker:0,settings:null,saves:[],completions:0,failSave:false,failComplete:false,folderResult:"cancel",libraryDirectory:"",folderChoices:[]};
 window.__TAURI_INTERNALS__.invoke=async(c,a)=>{
  const g=window.guideTest;
  if(c==='get_snapshot'){const s=await old(c,a);if(!g.settings)g.settings={...s.settings,excludedApps:['1Password.exe','PrivateReader.exe']};return {...s,settings:structuredClone(g.settings),onboardingVersion:g.marker,libraryDirectory:g.libraryDirectory}}
  if(c==='choose_pack_export_directory'){
   g.folderChoices.push(a.forLibrary);
   if(g.folderResult==='error')throw Error('synthetic picker failure');
   if(g.folderResult==='cancel')return null;
   if(a.forLibrary)return g.libraryDirectory='C:/fixture/agent workspace';
   return g.settings.exportDirectory='C:/fixture/manual exports';
  }
  if(c==='set_hotkey_recording')return;
  if(c==='set_preferences'){if(g.failSave)throw Error('synthetic save failure');g.saves.push(structuredClone(a.settings));g.settings=structuredClone(a.settings);return window.__TAURI_INTERNALS__.invoke('get_snapshot')}
  if(c==='complete_onboarding'){g.completions++;if(g.failComplete)throw Error('synthetic completion failure');g.marker=1;return window.__TAURI_INTERNALS__.invoke('get_snapshot')}
  if(c==='list_templates')return[];
  return old(c,a);
 };
}
async function checkFolderSetup(page,dialog,scene) {
 const labels=require('../apps/desktop/src/i18n/'+scene.language+'.json');
 const panel=dialog.locator('.onboarding-folders');
 await panel.waitFor();
 const paths=panel.locator('.batch-pack-path');
 const defaultPaths=await paths.allTextContents();
 assert.equal(defaultPaths.length,2);
 assert(defaultPaths[1].endsWith('Runnel Library'));
 const footer=dialog.locator('footer button').last();
 assert(await footer.isEnabled(),'Default locations can be skipped');
 const visible=await panel.evaluate(el=>{
  const body=el.closest('.onboarding-body').getBoundingClientRect();
  const title=el.querySelector('h2').getBoundingClientRect();
  return title.top<body.bottom && title.bottom>body.top;
 });
 assert(visible,'Folder setup heading is visible when local mode is selected');
 const chooseExport=panel.getByRole('button',{name:labels.batch.chooseDirectory,exact:true});
 const chooseLibrary=panel.getByRole('button',{name:labels.batch.chooseLibraryWorkspace,exact:true});
 await chooseExport.click();
 assert.deepEqual(await paths.allTextContents(),defaultPaths);
 if(scene.width===820){
  assert.deepEqual(await page.evaluate(()=>window.guideTest.folderChoices),[false]);
  return;
 }
 await page.evaluate(()=>window.guideTest.folderResult='error');
 await chooseLibrary.click();
 await panel.getByRole('alert').waitFor();
 assert.equal(await panel.getByRole('alert').innerText(),labels.onboarding.folderError);
 assert(await footer.isEnabled());
 await page.evaluate(()=>window.guideTest.folderResult='choose');
 await chooseExport.click();
 await panel.getByText('C:/fixture/manual exports',{exact:true}).waitFor();
 await chooseLibrary.click();
 await panel.getByText('C:/fixture/agent workspace/Runnel Library',{exact:true}).waitFor();
 assert.deepEqual(await page.evaluate(()=>window.guideTest.folderChoices),[false,true,false,true]);
}
(async()=>{const report={time:new Date().toISOString(),scope:'Actual three-screen UI, synthetic IPC; no normal data or clipboard',scenes:[]},browser=await chromium.launch({channel:'msedge',headless:true});try{for(const scene of [{language:'zh-CN',theme:'light',width:1080},{language:'zh-CN',theme:'dark',width:820},{language:'en',theme:'light',width:820},{language:'en',theme:'dark',width:1080}]){const p=await browser.newPage({viewport:{width:scene.width,height:scene.width===820?580:760}}),errors=[];p.on('pageerror',e=>errors.push(e.message));await p.route('**/*',r=>new URL(r.request().url()).origin===base?r.continue():r.abort());await p.addInitScript({content:'('+fixture.toString()+')('+JSON.stringify(scene)+');('+m6Fixture.toString()+')();'});await p.goto(base);p.setDefaultTimeout(10000);const dialog=p.locator('dialog.onboarding');await dialog.waitFor();assert(await dialog.evaluate(e=>e.open&&e.matches(':modal')));await p.keyboard.press('Escape');assert(await dialog.isVisible());assert.equal(await dialog.locator('.hotkey-recorder-row').count(),4);await dialog.locator('.hotkey-recorder-row').last().locator('input').focus();await p.keyboard.press('Tab');assert(await dialog.evaluate(e=>e.contains(document.activeElement)));
 const next=dialog.locator('footer button').last(),row=dialog.locator('.hotkey-recorder-row').first();await row.locator('input').focus();await row.locator('input').evaluate(e=>e.classList.contains('is-recording'));await p.waitForFunction(()=>document.querySelector('.onboarding input.is-recording'));await row.locator('input').press('Control+Shift+Q');assert(await next.isDisabled());await row.locator('.hotkey-save').click();await p.waitForFunction(()=>!document.querySelector('.onboarding footer button:last-child').disabled);assert.equal(await p.evaluate(()=>window.guideTest.settings.hotkeys.selected),'Ctrl+Shift+Q');
 fs.mkdirSync('artifacts/onboarding213',{recursive:true});await dialog.screenshot({path:`artifacts/onboarding213/${scene.language}-${scene.theme}-1.png`});await next.click();
 const modeLayout=await dialog.locator('.onboarding-modes').evaluate(field=>({
   cards:[...field.querySelectorAll(':scope>label')].map(label=>{const card=label.getBoundingClientRect(),radio=label.querySelector('input').getBoundingClientRect(),copy=label.querySelector('span').getBoundingClientRect();return{cardWidth:card.width,radioRight:radio.right,copyLeft:copy.left,copyRight:copy.right,cardRight:card.right,copyWidth:copy.width,overflow:label.scrollWidth-label.clientWidth,text:label.innerText}}),
   bodyOverflow:field.closest('.onboarding-body').scrollWidth-field.closest('.onboarding-body').clientWidth
 }));
 assert.equal(modeLayout.cards.length,2);
 assert(modeLayout.bodyOverflow<=1,'Handoff choices must not create horizontal scrolling in the guide');
 for(const card of modeLayout.cards){assert(card.overflow<=1,'Choice text must fit inside its card');assert(card.copyLeft>=card.radioRight,'Choice text follows its radio control');assert(card.copyRight<=card.cardRight-12,'Choice text stays inside the card padding');assert(card.copyWidth>=card.cardWidth*.5,'Choice descriptions retain readable line width');assert(!card.text.includes('\ufffd'),'Choice text has no replacement characters');}
 const expectedLabels=scene.language==='en'?['Chat AI','Local agent']:['聊天型 AI','本地 agent'];
 assert.deepEqual(await dialog.locator('.onboarding-modes strong').allTextContents(),expectedLabels);
 assert.equal(await dialog.locator('.onboarding-folders').count(),0);
 const radio=dialog.locator('input[type=radio][value=local]');await radio.check();
 await checkFolderSetup(p,dialog,scene);
 await dialog.screenshot({path:`artifacts/onboarding213/${scene.language}-${scene.theme}-2.png`});await p.evaluate(()=>window.guideTest.failSave=true);await next.click();await dialog.locator('[role=alert]').waitFor();assert.equal(await p.evaluate(()=>window.guideTest.completions),0);assert(await radio.isVisible());await p.evaluate(()=>window.guideTest.failSave=false);await next.click();assert.equal(await dialog.locator('input,textarea,select').count(),0,'Privacy is informational, with no setup fields');assert.equal(await dialog.locator('.onboarding-privacy p').count(),1);assert.equal(await dialog.locator('.onboarding-privacy small').count(),1);const privacyText=await dialog.innerText();assert(!/\.exe|telemetry|process name|清理|报告|回执|遥测|进程名/i.test(privacyText),'No technical setup or deferred result-return copy');const savesBeforeFinish=await p.evaluate(()=>window.guideTest.saves.length);await p.evaluate(()=>window.guideTest.failSave=true);await dialog.screenshot({path:`artifacts/onboarding213/${scene.language}-${scene.theme}-3.png`});await p.evaluate(()=>window.guideTest.failComplete=true);await next.click();await dialog.locator('[role=alert]').waitFor();assert.equal(await p.evaluate(()=>window.guideTest.marker),0);await p.evaluate(()=>window.guideTest.failComplete=false);await next.click();await dialog.waitFor({state:'detached'});assert.equal(await p.evaluate(()=>window.guideTest.marker),1);assert.equal(await p.evaluate(()=>window.guideTest.settings.handoffMode),'local');assert.deepEqual(await p.evaluate(()=>window.guideTest.settings.excludedApps),['1Password.exe','PrivateReader.exe']);assert.equal(await p.evaluate(()=>window.guideTest.saves.length),savesBeforeFinish,'Finish must not rewrite preferences');
 await p.locator('.sidebar-bottom nav button').click();const about=p.locator('.settings-section').filter({has:p.locator('button', {hasText:scene.language==='en'?'Open getting-started guide':'重新查看入门引导'})});await about.locator('summary').first().click();const notices=about.locator('.about-licenses');await notices.locator('summary').click();const licenseSelector=notices.locator('select');await licenseSelector.waitFor();const mplOption=await licenseSelector.locator('option').evaluateAll(options=>options.find(option=>option.textContent.startsWith('selectors '))?.value);assert(mplOption);await licenseSelector.selectOption(mplOption);assert((await notices.locator('pre').innerText()).includes('Mozilla Public License'));assert.equal(await notices.locator('a,img,script').count(),0);await about.getByRole('button',{name:scene.language==='en'?'Open getting-started guide':'重新查看入门引导',exact:true}).click();await dialog.waitFor();await p.keyboard.press('Escape');await dialog.waitFor({state:'detached'});assert.deepEqual(errors,[]);assert.equal(await p.evaluate(()=>document.documentElement.scrollWidth>innerWidth),false);report.scenes.push({...scene,result:'PASS',checks:'three-screen modal, focus/escape, recorder dirty-save, save failure stays, explicit completion failure/retry, local-only optional directory setup with cancel, error/retry, and independent saved paths, mode/default-and-custom-exclusions preserved, informational privacy with no settings rewrite, readable handoff cards without horizontal overflow, readable local notices, guide replay'});await p.close()}report.result='PASS'}catch(e){report.result='FAIL';report.error=String(e);report.stack=e.stack;process.exitCode=1}finally{fs.writeFileSync('artifacts/onboarding213-report.json',JSON.stringify(report,null,2));console.log(JSON.stringify(report,null,2));await browser.close()}})();
