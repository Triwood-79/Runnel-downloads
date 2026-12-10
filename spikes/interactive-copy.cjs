// A short-lived localhost fixture; never uses existing browser profiles.
const fs = require('node:fs');
const path = require('node:path');
const http = require('node:http');
const { spawn } = require('node:child_process');
const root = path.resolve(__dirname, '..');
const expected = 'Reservoir-M0-owned-clipboard-fixture-中文-café';
const evidence = path.join(root, 'docs/evidence/interactive-copy-Chrome-Windows.json');
const state = { timestamp: new Date().toISOString(), browser: 'Chrome', syntheticOnly: true, phase: 'waiting-for-user', trials: [], clipboardContentStored: false };
let listener = null;
let closing = false;
function save() { fs.writeFileSync(evidence, JSON.stringify(state, null, 2) + '\n'); }
function shutdown() {
  if (closing) return; closing = true;
  if (listener && !listener.killed) listener.kill();
  state.closedAt = new Date().toISOString(); save();
  server.close(); setTimeout(() => process.exit(0), 300);
}
function startListener() {
  if (listener && listener.exitCode === null) throw new Error('An active test is already running');
  state.phase = 'starting'; state.trials = []; state.startedAt = new Date().toISOString(); save();
  listener = spawn(path.join(root, 'artifacts/clipboard-probe.exe'), ['hotkey', expected], { windowsHide: true });
  let pending = '';
  listener.stdout.setEncoding('utf8');
  listener.stdout.on('data', chunk => {
    pending += chunk;
    for (;;) {
      const end = pending.indexOf('\n'); if (end < 0) break;
      const line = pending.slice(0, end).trim(); pending = pending.slice(end + 1);
      if (line.startsWith('Ready:')) state.phase = 'ready';
      if (line.startsWith('{')) {
        try { state.trials.push(JSON.parse(line)); } catch { state.phase = 'invalid-probe-output'; }
      }
      save();
    }
  });
  listener.stderr.setEncoding('utf8');
  listener.stderr.on('data', text => { state.error = text.trim(); save(); });
  listener.on('error', error => { state.error = error.message; state.phase = 'failed'; save(); });
  listener.on('exit', code => {
    state.exitCode = code;
    state.phase = state.trials.length === 10 ? 'complete' : (state.error ? 'failed' : 'expired-or-stopped');
    state.successCount = state.trials.filter(t => !t.error && t.clipboard?.fixtureVerified).length;
    save();
  });
}
const html = String.raw`<!doctype html><html lang="zh-CN"><meta charset="utf-8"><title>Reservoir M0 isolated fixture</title>
<style>body{font:19px system-ui;max-width:760px;margin:60px auto;background:#f5f7fb;color:#152c44}button{font:inherit;padding:12px;margin-right:10px}#fixture{background:white;padding:24px;border:2px solid #446eae}pre{white-space:pre-wrap}</style>
<h1>快捷键复制测试（按钮已修复）</h1><p>点击“开始并选中文字”，等状态显示“可以按快捷键”，再按 <b>Alt＋Shift＋C</b>。松开按键后再按下一次，总共 10 次。</p>
<p id="fixture">${expected}</p><button id="start">开始并选中文字</button><button id="select">重新选中文字</button><button id="stop">结束测试</button>
<p id="summary">等待开始</p><pre id="details"></pre>
<script>function selectText(){const r=document.createRange();r.selectNodeContents(document.querySelector('#fixture'));const s=getSelection();s.removeAllRanges();s.addRange(r)}
document.querySelector('#select').onclick=selectText;
document.querySelector('#start').onclick=async()=>{try{const r=await fetch('/start',{method:'POST'});if(!r.ok)throw new Error(await r.text());selectText()}catch(e){document.querySelector('#summary').textContent='启动失败：'+e.message}};
document.querySelector('#stop').onclick=async()=>{await fetch('/stop',{method:'POST'});document.querySelector('#summary').textContent='测试已结束，可关闭此窗口'};
const labels={'ready':'可以按快捷键','waiting-for-user':'等待开始','starting':'准备中','complete':'10 次测试完成','expired-or-stopped':'测试时间已到，请重新开始','failed':'测试失败'};
setInterval(async()=>{try{const s=await(await fetch('/status')).json();const n=s.trials.filter(t=>!t.error).length;document.querySelector('#summary').textContent=(labels[s.phase]||s.phase)+'：成功 '+n+' / 已按 '+s.trials.length+' 次';document.querySelector('#details').textContent=s.trials.map(t=>'第 '+t.trial+' 次：'+(t.error?'失败（'+t.error+'）':'成功，'+t.copyMilliseconds+' 毫秒')).join('\n')+(s.error?'\n'+s.error:'')}catch{}},400)</script></html>`;
const server = http.createServer((req, res) => {
  res.setHeader('Cache-Control', 'no-store');
  if (req.url === '/status') { res.setHeader('Content-Type','application/json'); return res.end(JSON.stringify(state)); }
  if (req.method === 'POST' && req.url === '/start') {
    try { startListener(); return res.end('ok'); } catch (error) { res.statusCode=409; return res.end(error.message); }
  }
  if (req.method === 'POST' && req.url === '/cancel') {
    if (listener && listener.exitCode === null) listener.kill();
    res.end('cancelled'); return;
  }
  if (req.method === 'POST' && req.url === '/stop') { res.end('stopped'); return shutdown(); }
  res.setHeader('Content-Type', 'text/html; charset=utf-8'); res.end(html);
});
server.listen(0,'127.0.0.1',()=>{
  state.fixtureUrl = `http://127.0.0.1:${server.address().port}/fixture`; save();
  const chrome='C:/Program Files/Google/Chrome/Application/chrome.exe';
  const profile=path.join(root,'artifacts/interactive-chrome-profile');
  if (!process.argv.includes('--no-browser')) {
    const browser=spawn(chrome,['--new-window','--no-first-run','--no-default-browser-check','--disable-background-networking','--disable-sync',`--user-data-dir=${profile}`,state.fixtureUrl],{windowsHide:false,stdio:'ignore'});
    browser.on('error',e=>{state.error=e.message;save()});
  }
  console.log(state.fixtureUrl);
});
setTimeout(shutdown,10*60*1000);
process.on('SIGTERM',shutdown);
process.on('SIGINT',shutdown);
