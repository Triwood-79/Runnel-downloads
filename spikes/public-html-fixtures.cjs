// Fetch narrowly selected public documentation examples, not user browsing data.
const { chromium } = require(process.env.RESERVOIR_PLAYWRIGHT_MODULE || 'playwright');
const fs = require('node:fs');
const path = require('node:path');

async function main() {
  const root = path.resolve(__dirname, '..');
  const fixtureRoot = path.join(__dirname, 'html-probe', 'fixtures');
  const browser = await chromium.launch({ executablePath: 'C:/Program Files/Google/Chrome/Application/chrome.exe', headless: true });
  const sources = [];
  try {
    for (const tag of ['table', 'ul', 'img']) {
      const page = await browser.newPage();
      const url = `https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/${tag}`;
      await page.goto(url, { waitUntil: 'domcontentloaded', timeout: 45000 });
      const snippets = await page.locator('main pre').allTextContents();
      const html = snippets.find(snippet => snippet.includes(`<${tag}`) && snippet.length < 8000);
      if (!html) throw new Error(`No bounded real ${tag} example found`);
      const file = `public-${tag}.html`;
      fs.writeFileSync(path.join(fixtureRoot, file), html + '\n');
      sources.push({ file: `spikes/html-probe/fixtures/${file}`, source: url, retrieved: new Date().toISOString(), description: 'Public documentation code example; no private page data' });
      await page.close();
    }
  } finally { await browser.close(); }
  fs.writeFileSync(path.join(root, 'docs', 'evidence', 'public-html-sources.json'), JSON.stringify(sources, null, 2) + '\n');
  console.log(JSON.stringify(sources, null, 2));
}
main().catch(error => { console.error(error.message); process.exitCode = 1; });
