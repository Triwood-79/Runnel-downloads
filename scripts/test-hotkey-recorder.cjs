const fs=require('node:fs'),assert=require('node:assert/strict'),{chromium}=require('../apps/desktop/node_modules/playwright');
function fixture({language,theme,filled}){
 const items=filled?[{id:'synthetic-layout-1',kind:'text',contentText:'Synthetic excerpt for layout verification.',contentMd:'',note:'',topic:'',source:{app:'fixture.exe',window:'',title:'Synthetic source',url:'',file:'',page:'',section:''},enrichState:'none',capturedAt:'2026-10-19T06:00:00Z',updatedAt:'2026-10-19T06:00:00Z',contentEdited:false}]:[];
 const settings={language,theme,paused:false,currentTopic:'',autostart:false,restoreClipboard:true,selectionToolbar:false,dimBackground:true,browserContextMenu:false,captureUiVersion:2,excludedApps:[],hotkeys:{selected:'Alt+Shift+A',annotated:'',screenshot:'Ctrl+~',thought:'Alt+Shift+N'},handoffMode:'chat',packLanguage:language,standingInstructions:'',exportDirectory:''};
 let serial=0;window.layoutActions=[];window.recorderActions=[];window.saved=[];
 window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener(){}};
 window.__TAURI_INTERNALS__={metadata:{currentWindow:{label:'main'},currentWebview:{windowLabel:'main',label:'main'}},transformCallback:fn=>{window['fixtureCallback'+(++serial)]=fn;return serial;},unregisterCallback(){},invoke:async(c,a)=>{
 if(c==='plugin:event|listen'){window.fixtureListeners??={};window.fixtureListeners[a.event]=a.handler;return serial;}if(c.startsWith('plugin:'))return serial;
 if(c==='get_snapshot')return {batchApiVersion:1,settings,items,inbox:items.length,batches:0,recycle:0,hotkeyConflicts:[],dataDir:'C:/synthetic-layout',systemLanguage:language,version:'0.1.0'};
 if(c==='set_hotkey_recording'){window.recorderActions.push(a);if(window.failRecording&&a.active)throw Error('fixture failure');return;}
 if(c==='set_preferences'){if(window.failSave)throw Error('fixture save failure');window.saved.push(a.settings);Object.assign(settings,a.settings);return {batchApiVersion:1,settings,items,inbox:0,batches:0,recycle:0,hotkeyConflicts:[],dataDir:'C:/synthetic-layout',systemLanguage:language,version:'0.1.0'};}
 if(c==='query_inbox')return {items,total:items.length,topics:[]};
 if(c==='query_recycle_bin')return {items:[],total:0,topics:[]};
 if(c==='begin_quick_note'||c==='attach_capture_files'){window.layoutActions.push(c);return;}
 throw Error('Unexpected fixture command '+c);
 }};
}

(async()=>{
 const browser=await chromium.launch({channel:'msedge',headless:true}),report={external:0,scenes:[]};
 try{
 for(const scene of [{language:'zh-CN',theme:'light',width:1080},{language:'en',theme:'dark',width:820}]){
 const page=await browser.newPage({viewport:{width:scene.width,height:760}}),errors=[];
 page.on('pageerror',e=>errors.push(e.message));
 await page.route('**/*',route=>{if(new URL(route.request().url()).origin!=='http://127.0.0.1:4173'){report.external++;return route.abort();}return route.continue();});
 await page.addInitScript(fixture,scene);await page.goto('http://127.0.0.1:4173/');
 await page.getByRole('button',{name:scene.language==='en'?'Settings':'设置',exact:true}).click();
 const section=page.locator('details').filter({has:page.locator('.hotkey-recorder-row')});
 await section.locator('summary').click();
 const fields=page.locator('.hotkey-controls input'),first=fields.nth(0),second=fields.nth(1);
 const ready=()=>page.locator('.hotkey-controls input.is-recording').waitFor();
 await first.click();await ready();
 for(const [chord,value] of [['Alt+Shift+A','Alt+Shift+A'],['Control+Shift+Digit1','Ctrl+Shift+1'],['Control+Backquote','Ctrl+~'],['Shift+Backquote','Shift+~'],['F8','Shift+~'],['a','Shift+~'],['Backspace',''],['Escape','Alt+Shift+A']]){
 await first.press(chord);assert.equal(await first.inputValue(),value,chord);
 }
 assert.equal(await page.evaluate(()=>window.saved.length),0);
 await first.click();await ready();
 for(const event of [{key:'Q',keyCode:81,ctrlKey:true,shiftKey:true,expected:'Ctrl+Shift+Q'},{key:'!',keyCode:49,shiftKey:true,expected:'Shift+1'},{key:'~',keyCode:192,ctrlKey:true,shiftKey:true,expected:'Ctrl+Shift+~'}]){
 await first.dispatchEvent('keydown',{...event,code:''});assert.equal(await first.inputValue(),event.expected);
 }
 await first.press('Control+Alt+Digit7');
 await second.click();await ready();await second.press('Alt+Shift+B');await second.press('Tab');
 assert.equal(await page.locator('.is-recording').count(),0);
 await page.evaluate(()=>{const h=window.fixtureListeners['preferences-changed'];if(!h)throw Error('No preferences listener');window['fixtureCallback'+h]({event:'preferences-changed',id:h,payload:null});});
 await page.waitForTimeout(100);assert.equal(await first.inputValue(),'Ctrl+Alt+7');assert.equal(await second.inputValue(),'Alt+Shift+B');
 assert.equal(await page.evaluate(()=>window.saved.length),0);
 await first.click();await ready();await first.press('Delete');await first.press('Tab');assert.equal(await first.inputValue(),'');
 const row=page.locator('.hotkey-recorder-row').nth(0),nextRow=page.locator('.hotkey-recorder-row').nth(1);
 const save=row.locator('.hotkey-save'),nextSave=nextRow.locator('.hotkey-save');
 assert.equal(await save.isEnabled(),true);
 assert.equal(await nextSave.isEnabled(),true);
 const box=await first.boundingBox(),button=await save.boundingBox();
 assert(Math.abs(box.y-button.y)<3,'Save must stay beside its input');
 assert(button.y+button.height<=760,'Save visible in editing viewport');
 assert.equal(await row.getByRole('status').textContent(),scene.language==='en'?'Not saved yet. Click Save on the right to apply this shortcut.':'待保存：点击右侧“保存”后生效。');
 await page.evaluate(()=>window.failSave=true);await save.click();await row.getByRole('alert').waitFor();
 assert.equal(await first.inputValue(),'');assert.equal(await save.isEnabled(),true);
 await page.evaluate(()=>window.failSave=false);await save.click();assert.equal(await page.evaluate(()=>window.saved.length),1);
 assert.equal(await page.evaluate(()=>window.saved[0].hotkeys.selected),'');
 assert.equal(await page.evaluate(()=>window.saved[0].hotkeys.annotated),'');
 assert.equal(await second.inputValue(),'Alt+Shift+B','Other pending shortcut must survive a row save');
 assert.equal(await nextSave.isEnabled(),true);
 await nextSave.click();assert.equal(await page.evaluate(()=>window.saved.length),2);
 assert.equal(await page.evaluate(()=>window.saved[1].hotkeys.annotated),'Alt+Shift+B');
 assert.equal(await nextSave.isDisabled(),true);
 assert.equal(await nextRow.getByRole('status').textContent(),scene.language==='en'?'Shortcut saved.':'快捷键已保存。');
 // Excluded-app saving must not apply pending shortcut edits.
 await first.click();await ready();await first.press('Control+Alt+K');await first.press('Tab');
 await section.getByRole('button',{name:scene.language==='en'?'Save excluded apps':'保存排除应用',exact:true}).click();
 assert.equal(await page.evaluate(()=>window.saved[2].hotkeys.selected),'');
 assert.equal(await first.inputValue(),'Ctrl+Alt+K');
 await first.click();await ready();await first.press('Delete');await first.press('Tab');
 await second.click();await ready();await page.evaluate(()=>window.dispatchEvent(new Event('blur')));
 assert.equal(await page.locator('.is-recording').count(),0);
 await page.evaluate(()=>window.failRecording=true);await second.click();await page.getByRole('alert').waitFor();
 await second.press('Control+Shift+Q');assert.equal(await second.inputValue(),'Alt+Shift+B');
 await page.evaluate(()=>window.failRecording=false);await section.locator('summary').focus();await second.click();await ready();
 await section.locator('summary').click();assert.equal(await page.locator('.is-recording').count(),0);
 await section.locator('summary').click();assert.equal(await first.inputValue(),'');
 assert.equal(await page.evaluate(()=>document.documentElement.scrollWidth>innerWidth),false);assert.deepEqual(errors,[]);
 const actions=await page.evaluate(()=>window.recorderActions);assert(actions.some(a=>a.active));assert(actions.some(a=>!a.active));
 report.scenes.push({...scene,keyboardCases:15,draftRefresh:true,saveExplicit:true,rowSaveVisible:true,independentRowDrafts:true,failedSaveRetained:true,blurAndCollapse:true,errors});
 await page.screenshot({path:'artifacts/hotkey-recorder-'+scene.language+'.png',fullPage:true});await page.close();
 }
 assert.equal(report.external,0);report.passed=true;
 }catch(e){report.error=String(e);report.passed=false;process.exitCode=1;}
 finally{fs.writeFileSync('artifacts/hotkey-recorder-report.json',JSON.stringify(report,null,2));console.log(JSON.stringify(report,null,2));await browser.close();}
})();
