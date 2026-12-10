const fs=require("node:fs"),http=require("node:http");
const {chromium}=require("../apps/desktop/node_modules/playwright");
(async()=>{
 const server=http.createServer((req,res)=>{
   if(req.url==="/shutdown"){res.end("stopped");void browser.close().then(()=>server.close());return;}
   res.setHeader("Content-Type","text/html; charset=utf-8");
   res.end('<!doctype html><html><head><meta charset="utf-8"><title>Reservoir M2 isolated capture fixture</title><style>body{font:20px Segoe UI;padding:50px;line-height:2}table{border-collapse:collapse}td,th{border:1px solid #aaa;padding:10px}</style></head><body><h1>Reservoir M2 isolated capture fixture</h1><p id="selection">Reservoir-M2-selection 中文 café <a href="/reference">fixture link</a></p><table id="table"><thead><tr><th>Name</th><th>Price</th></tr></thead><tbody><tr><th>Tea</th><td>12</td></tr><tr><th>Coffee</th><td>18</td></tr></tbody></table><p>Only this synthetic fixture may be collected by automated tests.</p></body></html>');
 });
 await new Promise(resolve=>server.listen(0,"127.0.0.1",resolve));
 const url="http://127.0.0.1:"+server.address().port+"/";
 const browser=await chromium.launch({channel:"chrome",headless:false,args:["--no-first-run","--disable-extensions"]});
 const context=await browser.newContext({permissions:["clipboard-read","clipboard-write"]});const page=await context.newPage();await page.goto(url);
 await page.evaluate(async()=>{await navigator.clipboard.writeText("Reservoir-M2-restore-sentinel");const range=document.createRange();range.selectNodeContents(document.getElementById("selection"));const selection=getSelection();selection.removeAllRanges();selection.addRange(range);});
 fs.writeFileSync("artifacts/m2-fixture.json",JSON.stringify({url,pid:process.pid,expectedText:"Reservoir-M2-selection 中文 café fixture link"}));
 console.log("Dedicated synthetic Chrome fixture ready.");
 setTimeout(()=>{void browser.close().then(()=>server.close());},60*60*1000).unref();
 browser.on("disconnected",()=>server.close());
})().catch(e=>{console.error(e);process.exitCode=1});
