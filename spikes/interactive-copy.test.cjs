// Regression for HTML generation and the visible button-to-listener workflow.
const { chromium } = require(process.env.RESERVOIR_PLAYWRIGHT_MODULE || 'playwright');
const { spawn } = require('node:child_process');
const path = require('node:path');
const fs = require('node:fs');
const assert = require('node:assert/strict');
async function main() {
  const child = spawn(process.execPath, [path.join(__dirname,'interactive-copy.cjs'),'--no-browser'], {windowsHide:true});
  let url = '';
  let serverError = '';
  child.stdout.on('data',b=>{url += b.toString()});
  child.stderr.on('data',b=>{serverError += b.toString()});
  const start=Date.now();
  while (!url.includes('\n') && Date.now()-start < 8000) await new Promise(r=>setTimeout(r,50));
  url=url.trim();
  assert.ok(url.startsWith('http://127.0.0.1:'),serverError || 'No test server URL');
  const browser=await chromium.launch({executablePath:'C:/Program Files/Google/Chrome/Application/chrome.exe',headless:true});
  try {
    const page=await browser.newPage();
    const errors=[];page.on('pageerror',e=>errors.push(e.message));
    await page.goto(url);
    assert.deepEqual(errors,[],'Generated HTML must execute without syntax errors');
    assert.ok(await page.locator('#start').evaluate(e=>typeof e.onclick==='function'),'Start handler must be attached');
    await page.locator('#start').click();
    await page.waitForFunction(()=>document.querySelector('#summary').textContent.includes('可以按快捷键'),{},{timeout:6000});
    const selected=await page.evaluate(()=>getSelection().toString());
    assert.equal(selected,'Reservoir-M0-owned-clipboard-fixture-中文-café');
    const state=await(await page.request.get(new URL('/status',url).href)).json();
    assert.equal(state.phase,'ready');
    assert.equal(state.trials.length,0,'Button alone must not collect anything');
    await page.request.post(new URL('/cancel',url).href);
    await page.waitForFunction(()=>document.querySelector('#summary').textContent.includes('测试时间已到'),{},{timeout:6000});
    assert.deepEqual(errors,[]);
    const result={timestamp:new Date().toISOString(),passed:true,checks:['generated script parses','click handler attached','click registers listener','ready status displayed','exact fixture selected','no collection on click','listener cancels cleanly'],userHotkeyAcceptance:false};
    fs.writeFileSync(path.resolve(__dirname,'../docs/evidence/interactive-copy-ui-tests.json'),JSON.stringify(result,null,2)+'\n');
    console.log(JSON.stringify(result,null,2));
  } finally {
    await browser.close();
    try {await fetch(new URL('/stop',url),{method:'POST'})} catch {}
    if(child.exitCode===null)child.kill();
  }
}
main().catch(e=>{console.error(e.message);process.exitCode=1});
