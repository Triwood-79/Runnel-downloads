const assert=require('node:assert/strict'),fs=require('node:fs'),path=require('node:path');
const {chromium}=require('../apps/desktop/node_modules/playwright');
(async()=>{
 const browser=await chromium.connectOverCDP('http://127.0.0.1:9231');
 const pages=browser.contexts().flatMap(c=>c.pages()),main=pages.find(p=>p.url()==='http://127.0.0.1:4173/'),review=pages.find(p=>p.url().includes('window=review')),toast=pages.find(p=>p.url().includes('window=toast'));
 assert(main&&review&&toast); const invoke=(p,command,args={})=>p.evaluate(({command,args})=>window.__TAURI_INTERNALS__.invoke(command,args),{command,args});
 const report={timestamp:new Date().toISOString(),machine:process.env.COMPUTERNAME,scope:'Actual native WebViews, isolated generated images only; no user captures/clipboard/OS screenshot acceptance',checks:[]};
 const check=name=>report.checks.push({name,passed:true});let id;
 const snap=await invoke(main,'get_snapshot');const dataRoot=path.resolve(snap.dataDir.replace('\\\\?\\',''));
 assert.equal(dataRoot.toLowerCase(),path.resolve('artifacts/m2-preview-data').toLowerCase());
 try{
  await invoke(main,'set_preferences',{settings:{...snap.settings,language:'zh-CN',paused:false,selectionToolbar:false,dimBackground:false}});
  await invoke(main,'stage_review_fixture',{kind:'image'});id=(await invoke(main,'get_review')).id;
  await review.getByRole('button',{name:'收集',exact:true}).click();await review.getByRole('button',{name:'确认收集',exact:true}).click();
  const card=main.locator('.capture-card').first();await card.locator('.capture-image-open img').waitFor();
  await main.waitForFunction(()=>{const i=document.querySelector('.capture-image-open img');return i?.complete&&i.naturalWidth>0});
  assert.match(await card.locator('.capture-source').textContent(),/^来源：/);check('Saved image card explicitly identifies its source');
  const item=(await invoke(main,'get_snapshot')).items[0];assert.equal(item.kind,'image');assert.equal((await invoke(main,'get_snapshot')).inbox,snap.inbox+1);
  const pixel=await card.locator('.capture-image-open img').evaluate(img=>{const c=document.createElement('canvas');c.width=2;c.height=2;const x=c.getContext('2d');x.drawImage(img,0,0);return [...x.getImageData(0,0,2,2).data]});
  assert.deepEqual(pixel,[255,0,0,255,0,255,0,255,0,0,255,255,255,255,255,255]);check('Saved synthetic PNG renders as an actual thumbnail with all four pixel colors');
  await card.getByRole('button',{name:'点击放大',exact:true}).click();const dialog=main.getByRole('dialog',{name:'已收集的图片'});await dialog.waitFor();await main.waitForFunction(()=>document.querySelector('dialog img')?.complete);check('Clicking the thumbnail opens the image dialog');
  await main.keyboard.press('Escape');assert.equal(await dialog.isVisible(),false);check('Escape closes image preview');
  await assert.rejects(()=>invoke(main,'read_capture_image',{id:'../../outside',expanded:false}));await assert.rejects(()=>invoke(main,'fit_capture_notice',{height:72}));check('Unknown image IDs and notification resizing from a foreign window are rejected');
  // Replace only this generated fixture asset; original user-data directory is excluded by the exact guard above.
  assert(item.imagePath===('assets/'+item.id+'.png'));
  const asset=path.resolve(dataRoot,item.imagePath);assert(asset.startsWith(dataRoot+path.sep));
  const png=await main.evaluate(()=>{const c=document.createElement('canvas');c.width=2400;c.height=1600;const x=c.getContext('2d');x.fillStyle='#e8f0e8';x.fillRect(0,0,c.width,c.height);x.fillStyle='#345d4d';x.font='bold 130px sans-serif';x.fillText('SYNTHETIC IMAGE PREVIEW',110,270);x.fillStyle='#dbb451';x.fillRect(110,420,2100,900);return c.toDataURL('image/png').split(',')[1]});fs.writeFileSync(asset,Buffer.from(png,'base64'));
  for(const expanded of [false,true]){const url=await invoke(main,'read_capture_image',{id:item.id,expanded});const dimensions=await main.evaluate(async url=>{const i=new Image;i.src=url;await i.decode();return [i.naturalWidth,i.naturalHeight]},url);assert(dimensions[0]<=(expanded?2000:640));assert(dimensions[1]<=(expanded?1400:400));assert(Math.abs(dimensions[0]/dimensions[1]-1.5)<.01);report.checks.push({name:expanded?'Enlarged preview is bounded and keeps aspect ratio':'Large captured image produces bounded thumbnail',passed:true,dimensions});}
  // Reload only the isolated window to exercise persisted-image rendering after reopening.
  await main.reload();await main.getByRole('button',{name:'点击放大',exact:true}).first().waitFor();await main.waitForFunction(()=>document.querySelector('.capture-image-open img')?.naturalWidth>100);check('Persisted image thumbnail reloads from local storage');
  await main.getByRole('button',{name:'点击放大',exact:true}).first().click();await main.waitForFunction(()=>document.querySelector('dialog img')?.naturalWidth>640);await main.getByRole('button',{name:'关闭图片预览'}).click();check('Enlarged persisted image and close button both work');
  const emit=payload=>invoke(main,'plugin:event|emit',{event:'capture-notice',payload});
  for(const [name,payload] of [['Short success',{key:'saved',topic:''}],['Long topic',{key:'saved',topic:'用于验证完整显示且不需要滚动的长话题'.repeat(6)}],['Action notice',{key:'no_selection',topic:''}]]){
   await emit(payload);await toast.waitForFunction(key=>document.querySelector('.capture-toast')?.textContent.includes(key),payload.key==='no_selection'?'没有检测到':'已收集');
   let m;for(let n=0;n<60;n++){m=await toast.evaluate(()=>{const p=document.querySelector('.capture-toast'),r=p.getBoundingClientRect();return {width:innerWidth,height:innerHeight,panelHeight:r.height,panelWidth:r.width,x:r.x,y:r.y,scrollWidth:document.documentElement.scrollWidth,scrollHeight:document.documentElement.scrollHeight,overflow:getComputedStyle(document.documentElement).overflow,children:[...p.children].map(n=>{const r=n.getBoundingClientRect();return {bottom:r.bottom,right:r.right}}),dpr:devicePixelRatio}});if(Math.abs(m.height-Math.ceil(m.panelHeight))<=1)break;await new Promise(r=>setTimeout(r,30));}
   assert(Math.abs(m.height-Math.ceil(m.panelHeight))<=1,JSON.stringify(m));assert.equal(m.x,0);assert.equal(m.y,0);assert.equal(m.panelWidth,m.width);assert(m.scrollHeight<=m.height);assert(m.scrollWidth<=m.width);assert.equal(m.overflow,'hidden');assert(m.children.every(r=>r.bottom<=m.height&&r.right<=m.width));report.checks.push({name:name+' displays fully inside fitted native client with no scrollbars',passed:true,...m});
  }
  await toast.screenshot({path:'docs/evidence/m2-notice-fit-synthetic.png'});
  await main.screenshot({path:'docs/evidence/m2-image-card-synthetic.png',fullPage:true});
  // Corrupt/missing local asset failures surface a recoverable UI rather than hiding the item.
  const good=fs.readFileSync(asset);fs.writeFileSync(asset,'invalid synthetic png');await assert.rejects(()=>invoke(main,'read_capture_image',{id:item.id,expanded:false}));await main.reload();await main.getByText('图片暂时无法预览，请重试。',{exact:false}).waitFor();check('Corrupt saved image reports an explicit recoverable preview failure');fs.writeFileSync(asset,good);await main.getByRole('button',{name:'重试',exact:true}).click();await main.getByRole('button',{name:'点击放大',exact:true}).first().waitFor();check('Retry reloads the repaired synthetic asset');
  report.passed=true;
 }catch(e){report.passed=false;report.error=String(e);process.exitCode=1;}
 finally{try{const s=await invoke(main,'get_snapshot');await invoke(main,'set_preferences',{settings:{...s.settings,paused:true,selectionToolbar:false}});if(id)await invoke(main,'cancel_review',{id})}catch{};fs.writeFileSync('docs/evidence/m2-capture-presentation-Windows.json',JSON.stringify(report,null,2)+'\n');console.log(JSON.stringify(report,null,2));await browser.close();}
})().catch(e=>{console.error(e);process.exitCode=1});