const assert=require('node:assert/strict'),fs=require('fs'),path=require('path');
const {chromium}=require('../apps/desktop/node_modules/playwright');
const base='http://127.0.0.1:4193';const out=path.resolve('artifacts/screenshot233');fs.mkdirSync(out,{recursive:true});
function fixture(language){
 const assert=Object.assign(condition=>{if(!condition)throw Error("Synthetic state invariant failed")},{equal:(a,b)=>{if(a!==b)throw Error("Synthetic equality failed")}});
 let serial=0;const callbacks=new Map(),listeners=[];
 const image='data:image/svg+xml,'+encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="800"><defs><linearGradient id="g"><stop stop-color="#d9ebe0"/><stop offset="1" stop-color="#688879"/></linearGradient></defs><rect width="1200" height="800" fill="url(#g)"/></svg>');
 const state=window.cropTest={frame:{id:41,image,width:1200,height:800},begins:0,finishes:0,fail:false,delay:false,closed:false};
 state.emit=(event,payload)=>listeners.filter(e=>e.event===event).forEach(e=>callbacks.get(e.handler)?.({event,id:1,payload}));
 window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener(){}};
 window.__TAURI_INTERNALS__={metadata:{currentWindow:{label:'screenshot'},currentWebview:{windowLabel:'screenshot',label:'screenshot'}},transformCallback:callback=>{const id=++serial;callbacks.set(id,callback);return id},unregisterCallback:id=>callbacks.delete(id),invoke:async(command,args={})=>{
  if(command==='plugin:event|listen'){listeners.push(args);return ++serial}if(command.startsWith('plugin:'))return null;
  if(command==='get_snapshot')return{settings:{language,theme:'light'},systemLanguage:language};
  if(command==='get_screenshot')return state.closed?null:structuredClone(state.frame);
  if(command==='reveal_screenshot')return;
  if(command==='select_screenshot'){assert(!state.frame.reviewId);state.frame.region=args.region;state.frame.reviewId=501;return 501}
  if(command==='begin_screenshot_adjustment'){assert.equal(args.reviewId,501);assert(!state.frame.adjusting);state.begins++;if(state.delay)await new Promise(resolve=>state.ready=resolve);state.frame.adjusting=true;return}
  if(command==='finish_screenshot_adjustment'){assert(state.frame.adjusting);if(args.region&&state.fail)throw Error('Synthetic crop failure');if(args.region)state.frame.region=args.region;state.frame.adjusting=false;state.finishes++;return structuredClone(state.frame.region)}
  if(command==='cancel_screenshot'){state.closed=true;state.emit('screenshot-closed',41);return}
  throw Error('Unexpected '+command);
 }};
}
(async()=>{const browser=await chromium.launch({channel:'msedge',headless:true});let activePage;const report={scope:'Actual screenshot React and pointer capture; synthetic frozen frame/IPC only',scenes:[]};try{
for(const scene of [{language:'zh-CN',width:1200,height:800,scale:2},{language:'en',width:900,height:600,scale:1}]){
const page=await browser.newPage({viewport:{width:scene.width,height:scene.height},deviceScaleFactor:scene.scale}),errors=[];page.on('pageerror',e=>errors.push(e.message));await page.route('**/*',r=>new URL(r.request().url()).origin===base?r.continue():r.abort());await page.addInitScript(fixture,scene.language);await page.goto(base+'/?window=screenshot');const surface=page.locator('.frozen-screen'),region=page.locator('.frozen-region');await surface.waitFor();
activePage=page;await page.evaluate(()=>{window.pointerEvents=[];for(const event of ["pointerdown","pointermove","pointerup","pointercancel","lostpointercapture"])document.addEventListener(event,e=>window.pointerEvents.push({event,primary:e.isPrimary,button:e.button,id:e.pointerId,x:e.clientX,y:e.clientY,target:e.target.className}))});
const p=(x,y)=>({x:x*scene.width/1200,y:y*scene.height/800});const mouse=async(x,y)=>{const q=p(x,y);await page.mouse.move(q.x,q.y)};
const done=()=>page.waitForFunction(()=>!document.querySelector('.frozen-screen')?.classList.contains('is-busy')&&!window.cropTest.frame.adjusting);
const native=()=>page.evaluate(()=>structuredClone(window.cropTest.frame.region));
await mouse(120,120);await page.mouse.down();await mouse(420,360);await page.mouse.up();await page.locator('.frozen-screen.selected').waitFor({timeout:3000});await done();assert.deepEqual(await native(),{x:120,y:120,width:300,height:240});assert.equal(await page.locator('.frozen-handle').count(),8);
for(const handle of ['nw','n','ne','e','se','s','sw','w']){
 const before=await native(),box=await page.locator('.frozen-handle.'+handle).boundingBox();await page.mouse.move(box.x+box.width/2,box.y+box.height/2);await page.mouse.down();await page.mouse.move(box.x+box.width/2+20*scene.width/1200,box.y+box.height/2+16*scene.height/800,{steps:4});await page.mouse.up();await done();const after=await native();const expected={...before};if(handle.includes('w')){expected.x+=20;expected.width-=20}if(handle.includes('e'))expected.width+=20;if(handle.includes('n')){expected.y+=16;expected.height-=16}if(handle.includes('s'))expected.height+=16;assert.deepEqual(after,expected,handle+' changes the intended edges');assert.equal(await page.evaluate(()=>window.cropTest.frame.reviewId),501);
}
let before=await native();await mouse(before.x+before.width/2,before.y+before.height/2);await page.mouse.down();await mouse(before.x+before.width/2+100,before.y+before.height/2+80);await page.mouse.up();await done();assert.deepEqual(await native(),{...before,x:before.x+100,y:before.y+80});
before=await native();await mouse(before.x+before.width/2,before.y+before.height/2);await page.mouse.down();await mouse(-100,-100);await page.mouse.up();await done();assert.deepEqual(await native(),{...before,x:0,y:0});
before=await native();await mouse(before.width/2,before.height/2);await page.mouse.down();await mouse(1400,1000);await page.mouse.up();await done();assert.deepEqual(await native(),{...before,x:1200-before.width,y:800-before.height});
// Cancel an active pointer gesture and keep the committed crop.
before=await native();await mouse(before.x+before.width/2,before.y+before.height/2);await page.mouse.down();await mouse(before.x+30,before.y+30);await surface.dispatchEvent('pointercancel',{pointerId:1});await page.mouse.up();await done();assert.deepEqual(await native(),before);
// A failed recrop must issue the abort and restore native and visual bounds.
await page.evaluate(()=>window.cropTest.fail=true);await mouse(before.x+before.width/2,before.y+before.height/2);await page.mouse.down();await mouse(before.x+80,before.y+80);await page.mouse.up();await done();assert.deepEqual(await native(),before);assert(await page.locator('.frozen-help').isVisible());await page.evaluate(()=>window.cropTest.fail=false);
// Native preparation is serialized ahead of finish, even on a quick release.
await page.evaluate(()=>{window.cropTest.delay=true});await mouse(before.x+before.width/2,before.y+before.height/2);await page.mouse.down();await mouse(before.x+before.width/2-40,before.y+before.height/2-40);await page.mouse.up();await page.waitForFunction(()=>typeof window.cropTest.ready==='function');assert(await surface.evaluate(e=>e.classList.contains('is-busy')));await page.evaluate(()=>{window.cropTest.delay=false;window.cropTest.ready()});await done();assert.deepEqual(await native(),{...before,x:before.x-40,y:before.y-40});
// Reload mid-adjustment restores its last committed bounds and unblocks review.
const last=await native();await page.evaluate(()=>{window.cropTest.frame.adjusting=true;window.cropTest.emit('screenshot-opened',41)});await done();assert.deepEqual(await native(),last);assert.equal(await page.evaluate(()=>window.cropTest.frame.adjusting),false);
await surface.screenshot({path:path.join(out,'adjust-'+scene.language+'.png')});
// Drag a full edge away from its midpoint handle, then shrink past the opposite edge.
let b=await region.boundingBox();await page.mouse.move(b.x+b.width-1,b.y+b.height*.25);await page.mouse.down();await page.mouse.move(b.x+b.width-31,b.y+b.height*.25,{steps:3});await page.mouse.up();await done();let shrunk=await native();assert.equal(shrunk.width,last.width-30*1200/scene.width,'Full edge hit target remains resizable');
b=await page.locator('.frozen-handle.se').boundingBox();await page.mouse.move(b.x+b.width/2,b.y+b.height/2);await page.mouse.down();await mouse(0,0);await page.mouse.up();await done();assert.equal((await native()).width,2);assert.equal((await native()).height,2);
assert.equal(await page.evaluate(()=>document.documentElement.scrollWidth>innerWidth),false);assert.deepEqual(errors,[]);report.scenes.push({...scene,result:'PASS',checks:'initial draw; all8handles; same review; move; both frame boundaries; pointer cancellation; failed recrop rollback; quick-release serialization; interrupted-gesture recovery; original-pixel mapping; full-edge drag; minimum2px clamp'});await page.keyboard.press('Escape');await surface.waitFor({state:'detached'});await page.close();
}
report.result='PASS'}catch(e){if(activePage)report.diagnostic=await activePage.evaluate(()=>({pointerEvents:window.pointerEvents.slice(-8),frame:{...window.cropTest.frame,image:undefined},errors:document.querySelector(".frozen-help")?.textContent,region:document.querySelector(".frozen-region")?.getAttribute("style")}));report.result='FAIL';report.error=String(e);report.stack=e.stack;process.exitCode=1}finally{fs.writeFileSync(path.join(out,'ui-report.json'),JSON.stringify(report,null,2));console.log(JSON.stringify(report,null,2));await browser.close()}})().catch(e=>{console.error(e);process.exitCode=1});
