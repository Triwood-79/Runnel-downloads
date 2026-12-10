const assert=require('node:assert/strict'),fs=require('node:fs'),path=require('node:path');
const {chromium}=require('../apps/desktop/node_modules/playwright');
const {fixture}=require('./test-receipt-ui.cjs');
const root=path.resolve(__dirname,'..'),out=path.join(root,'artifacts/refine253');
const base=process.env.RESERVOIR_UI_URL||'http://127.0.0.1:4197';
function inboxFixture(scene){
 const en=scene.language==='en',note=en?'My interpretation stays distinct from the saved original.':'我的理解与收集原文保持区分。';
 const original=en?'A useful tool makes material, personal judgment and the next action easy to distinguish. Keep the content readable while reducing repeated decoration.':'好用的工具，让材料、个人判断和下一步操作容易区分。减少重复装饰的同时，保留原文易读、备注清楚的层级。';
 const items=scene.empty?[]:Array.from({length:60},(_,n)=>({id:'refinement-'+n,kind:n===2?'image':n===3?'file':'text',contentText:n===3?'synthetic-reference.txt':original.repeat(n===4?12:1),contentMd:'',filePath:n===3?'C:/synthetic/reference.txt':undefined,note:n===2?'':note,topic:n%2?(en?'Reading':'阅读摘录'):(en?'Product design':'产品设计'),source:{app:'Fixture',title:(en?'Source ':'来源 ')+(n+1),url:'',window:'',file:'',page:'',section:''},capturedAt:'2026-10-29T10:20:00+08:00',updatedAt:'2026-10-29T10:20:00+08:00',enrichState:'none',contentEdited:false}));
 const old=window.__TAURI_INTERNALS__.invoke;
 window.inboxRefinement={calls:[],items};
 window.__TAURI_INTERNALS__.invoke=async(c,a={})=>{
 window.inboxRefinement.calls.push({c,a});
 const filtered=items.filter(i=>(a.topic===null||a.topic===undefined||i.topic===a.topic)&&(!a.keyword||JSON.stringify(i).toLowerCase().includes(a.keyword.toLowerCase())));
 if(c==='get_snapshot')return {...await old(c,a),onboardingVersion:1,resultReturnEnabled:false,inbox:items.length,batches:0,items};
 if(c==='query_inbox')return {items:filtered.slice(a.offset||0,(a.offset||0)+50),total:filtered.length,topics:[...new Set(items.map(i=>i.topic))]};
 if(c==='query_recycle_bin')return {items:[],total:0,topics:[]};
 if(c==='matching_inbox_ids')return filtered.map(i=>i.id);
 if(c==='get_inbox_item')return items.find(i=>i.id===a.id);
 if(c==='related_inbox_choices')return items;
 if(c==='selected_batch_items')return items.filter(i=>a.ids.includes(i.id));
 if(c==='list_templates'||c==='list_batches')return [];
 if(c==='read_capture_image')return 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVQIHWP4z8DwHwAFgAI/ScLbtAAAAABJRU5ErkJggg==';
 if(c==='begin_quick_note'||c==='attach_capture_files')return;
 return old(c,a);
 };
}
(async()=>{
 fs.mkdirSync(out,{recursive:true});const browser=await chromium.launch({channel:'msedge',headless:true});
 const report={scope:'Actual React inbox, synthetic IPC and 60 records only; no ordinary data, clipboard or native capture',scenes:[],externalRequests:0};
 try{
 for(const scene of [{language:'zh-CN',theme:'light',width:1080,height:800},{language:'zh-CN',theme:'dark',width:820,height:580},{language:'en',theme:'light',width:820,height:760},{language:'en',theme:'dark',width:1360,height:900}]){
 const p=await browser.newPage({viewport:{width:scene.width,height:scene.height}}),errors=[];p.setDefaultTimeout(12000);p.on('pageerror',e=>errors.push(e.message));
 await p.route('**/*',r=>new URL(r.request().url()).origin===base?r.continue():(report.externalRequests++,r.abort()));
 await p.addInitScript({content:'('+fixture.toString()+')('+JSON.stringify(scene)+');('+inboxFixture.toString()+')('+JSON.stringify(scene)+');'});
 await p.goto(base);await p.locator('.capture-card').first().waitFor();
 const originalRecords=await p.evaluate(()=>JSON.stringify(window.inboxRefinement.items));
 const dock=p.locator('.inbox-capture-actions');await dock.waitFor();
 const dockVisible=async()=>{const r=await dock.boundingBox();assert(r.y>=0&&r.y+r.height<=scene.height+1,'Capture actions remain in viewport');assert.equal(await dock.getByRole('button').count(),2);return r;};
 await dockVisible();assert.equal(await p.locator('.capture-card').count(),50);
 const first=p.locator('.capture-card').first(),second=p.locator('.capture-card').nth(1);
 const structure=await first.evaluate(e=>{const c=e.querySelector('.capture-content'),n=e.querySelector('.capture-note-block');return {content:getComputedStyle(c).fontSize,border:getComputedStyle(c).borderTopWidth,background:getComputedStyle(c).backgroundColor,before:!!(c.compareDocumentPosition(n)&Node.DOCUMENT_POSITION_FOLLOWING),label:getComputedStyle(n.querySelector('strong')).display}});
 assert.equal(structure.content,'15px');assert.equal(structure.border,'0px');assert.equal(structure.background,'rgba(0, 0, 0, 0)');assert(structure.before);assert.equal(await first.locator('.capture-note-label').innerText(),scene.language==='en'?'My note':'我的备注');
 const select=first.getByRole('checkbox');assert((await select.getAttribute('aria-label')).includes(scene.language==='en'?'Source 1':'来源 1'));
 assert.notEqual(await select.getAttribute('aria-label'),await second.getByRole('checkbox').getAttribute('aria-label'));
 await select.focus();await p.keyboard.press('Space');await p.waitForFunction(()=>document.querySelector('.capture-card').classList.contains('is-selected'));
 assert(await select.isChecked());assert.equal(await first.locator('.capture-selected-label').innerText(),scene.language==='en'?'Selected':'已选');
 assert.notEqual(await first.evaluate(e=>getComputedStyle(e).borderColor),await second.evaluate(e=>getComputedStyle(e).borderColor));
 await p.screenshot({path:path.join(out,`${scene.language}-${scene.theme}-${scene.width}-selected.png`)});
 const originalData=await first.locator('.capture-content').innerText();await first.getByRole('button',{name:scene.language==='en'?'View / edit':'查看 / 编辑',exact:true}).click();
 const detail=p.locator('dialog.item-detail');await detail.waitFor();await detail.getByRole('button',{name:scene.language==='en'?'Close details':'关闭详情',exact:true}).click();assert.equal(await first.locator('.capture-content').innerText(),originalData);assert(await select.isChecked());
 await p.locator('.inbox-toolbar .seal').click();const seal=p.locator('dialog.seal-dialog');await seal.waitFor();assert.equal(await seal.locator('.seal-preview-item').count(),1);await p.keyboard.press('Escape');await seal.waitFor({state:'detached'});assert(await select.isChecked());
 for(const pos of [0.5,1]){await p.evaluate(pos=>scrollTo(0,(document.documentElement.scrollHeight-innerHeight)*pos),pos);await dockVisible();}
 await dock.getByRole('button').nth(0).click();await dock.getByRole('button').nth(1).click();
 const calls=await p.evaluate(()=>window.inboxRefinement.calls);assert.equal(calls.filter(v=>v.c==='begin_quick_note').length,1);assert.equal(calls.filter(v=>v.c==='attach_capture_files').length,1);
 await p.evaluate(()=>scrollTo(0,0));await p.locator('.selection-bar').getByRole('button',{name:scene.language==='en'?'Clear selection':'取消选择',exact:true}).click();assert.equal(await p.locator('.capture-card.is-selected').count(),0);
 const search=p.locator('.toolbar-search input');await search.fill('NOT_MATCHING_ANY_SYNTHETIC_CONTENT');await p.getByRole('heading',{name:scene.language==='en'?'No matching captures':'没有找到匹配的素材',exact:true}).waitFor();await dockVisible();await search.fill('');await first.waitFor();
 await p.locator('.selection-bar').getByRole('button',{name:scene.language==='en'?'Select matching items':'全选当前结果',exact:true}).click();assert.equal(await p.locator('.capture-card.is-selected').count(),50);
 assert((await p.locator('.selection-bar').innerText()).includes('60'));
 const geometry=await p.evaluate(()=>({overflow:document.documentElement.scrollWidth>innerWidth,toolbar:document.querySelector('.inbox-toolbar').scrollWidth>document.querySelector('.inbox-toolbar').clientWidth}));assert(!geometry.overflow&&!geometry.toolbar,'No horizontal overflow');
 assert.equal(await p.evaluate(()=>JSON.stringify(window.inboxRefinement.items)),originalRecords,'Review-only actions leave capture records unchanged');assert.deepEqual(errors,[]);
 report.scenes.push({...scene,result:'PASS',checks:'Original-first15px; explicit note label; named checkbox/keyboard select/card state; details and batch preview preserve selection; 50/60items; dock at top/mid/end; existing IPC entry actions; filter/clear/bulk selection; no mutation/overflow/errors'});await p.close();
 }
 // Empty state keeps its existing central actions and has no duplicate dock.
 for(const language of ['zh-CN','en']){const scene={language,theme:'light',width:820,height:580,empty:true};const p=await browser.newPage({viewport:{width:820,height:580}});await p.addInitScript({content:'('+fixture.toString()+')('+JSON.stringify(scene)+');('+inboxFixture.toString()+')('+JSON.stringify(scene)+');'});await p.goto(base);await p.locator('.inbox-empty').waitFor();assert.equal(await p.locator('.inbox-empty-actions button').count(),2);assert.equal(await p.locator('.inbox-capture-actions').count(),0);assert.equal(await p.locator('.capture-card').count(),0);report.scenes.push({...scene,result:'PASS',checks:'Empty state preserves central manual entry without duplicate dock'});await p.close();}
 assert.equal(report.externalRequests,0);report.result='PASS';
 }catch(e){report.result='FAIL';report.error=String(e);report.stack=e.stack;process.exitCode=1;}finally{await browser.close();fs.writeFileSync(path.join(out,'ui-report.json'),JSON.stringify(report,null,2));console.log(JSON.stringify(report,null,2));}
})();
