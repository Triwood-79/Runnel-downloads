// Uses fresh, temporary browser contexts; never attaches to existing user tabs.
const { chromium } = require(process.env.RESERVOIR_PLAYWRIGHT_MODULE || 'playwright');
const fs = require('node:fs');
const path = require('node:path');
const http = require('node:http');
const { execFileSync } = require('node:child_process');

async function main() {
  const root = path.resolve(__dirname, '..');
  const probe = path.join(root, 'artifacts', 'clipboard-probe.exe');
  const text = 'Reservoir-M0-owned-clipboard-fixture-中文-café';
  const sourcesOnly = process.argv.includes('--sources-only');
  const server = http.createServer((req, res) => {
    res.setHeader('content-type', 'text/html; charset=utf-8');
    res.end('<!doctype html><title>Reservoir M0 isolated fixture</title><p id="fixture">' + text + '</p>');
  });
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  const url = `http://127.0.0.1:${server.address().port}/fixture`;
  const results = { timestamp: new Date().toISOString(), syntheticOnly: true, registeredHotkeyTested: false, browsers: [] };
  try {
    for (const [name, executablePath] of [
      ['Chrome', 'C:/Program Files/Google/Chrome/Application/chrome.exe'],
      ['Edge', 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe'],
    ]) {
      if (!fs.existsSync(executablePath)) { results.browsers.push({ name, status: 'not-installed' }); continue; }
      const browser = await chromium.launch({ executablePath, headless: false });
      try {
        const page = await browser.newPage();
        await page.goto(url);
        await page.bringToFront();
        await page.locator('#fixture').click();
        const select = () => page.evaluate(() => {
          const range = document.createRange(); range.selectNodeContents(document.querySelector('#fixture'));
          const selection = getSelection(); selection.removeAllRanges(); selection.addRange(range);
        });
        await select();
        await page.keyboard.press('Control+c');
        await page.waitForTimeout(250);
        const clipboard = JSON.parse(execFileSync(probe, ['inspect', text], { encoding: 'utf8', windowsHide: true }));
        if (clipboard.sourceUrl !== url) throw new Error(`${name}: SourceURL differs from dedicated fixture`);
        const copies = [];
        const record = { name, sourceStatus: 'passed', clipboard, simulatedCopyTrials: copies,
          simulatedCopyStatus: sourcesOnly ? 'not-run-desktop-foreground-unavailable' : 'in-progress' };
        results.browsers.push(record);
        if (sourcesOnly) continue;
        for (let i = 0; i < 10; i++) {
          await select();
          copies.push(JSON.parse(execFileSync(probe, ['copy', text], { encoding: 'utf8', windowsHide: true })));
        }
        record.simulatedCopyStatus = 'passed';
      } catch (error) {
        results.browsers.push({ name, status: 'failed', error: error.message });
        throw error;
      } finally { await browser.close(); }
    }
  } finally {
    server.close();
    const destination = path.join(root, 'docs', 'evidence', 'browser-clipboard-Windows.json');
    fs.writeFileSync(destination, JSON.stringify(results, null, 2) + '\n');
  }
  console.log(JSON.stringify(results, null, 2));
}
main().catch(error => { console.error(error.message); process.exitCode = 1; });
