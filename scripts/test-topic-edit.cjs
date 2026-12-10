const assert = require('node:assert/strict');
const fs = require('node:fs');
const { chromium } = require('../apps/desktop/node_modules/playwright');
const { fixture } = require('./test-single-brief.cjs');

const base = process.env.RESERVOIR_UI_URL || 'http://127.0.0.1:4197';
const output = 'artifacts/topic-management';

function topicFixture() {
  const original = window.__TAURI_INTERNALS__.invoke;
  const names = ['First topic', 'Second topic'];
  let current = 'First topic';
  window.topicTest = { calls: [], fail: false };
  window.__TAURI_INTERNALS__.invoke = async (command, args) => {
    if (command === 'get_snapshot') {
      const snapshot = await original(command, args);
      return { ...snapshot, onboardingVersion: 1, settings: { ...snapshot.settings, currentTopic: current } };
    }
    if (command === 'list_capture_topics') return [...names];
    if (command !== 'manage_capture_topic') return original(command, args);

    const { action, name, replacement } = args.change;
    window.topicTest.calls.push(args.change);
    if (window.topicTest.fail) throw 'topic_save_failed';
    if (action === 'select') current = name;
    if (action === 'create') {
      if (names.includes(name)) throw 'topic_exists';
      names.push(name);
      current = name;
    }
    if (action === 'rename') {
      if (names.includes(replacement)) throw 'topic_exists';
      names.splice(names.indexOf(name), 1, replacement);
      if (current === name) current = replacement;
    }
    if (action === 'delete') {
      names.splice(names.indexOf(name), 1);
      if (current === name) current = '';
    }
  };
}

(async () => {
  const browser = await chromium.launch({ channel: 'msedge', headless: true });
  const report = { scenes: [], external: 0 };
  fs.mkdirSync(output, { recursive: true });
  try {
    for (const scene of [
      { language: 'zh-CN', theme: 'light', width: 1080 },
      { language: 'en', theme: 'dark', width: 820 },
      { language: 'zh-CN', theme: 'dark', width: 820 },
      { language: 'en', theme: 'light', width: 1080 },
    ]) {
      const page = await browser.newPage({ viewport: { width: scene.width, height: 580 } });
      const errors = [];
      page.on('pageerror', error => errors.push(error.message));
      await page.route('**/*', route => {
        if (new URL(route.request().url()).origin === base) return route.continue();
        report.external++;
        return route.abort();
      });
      await page.addInitScript({ content: '(' + fixture.toString() + ')(' + JSON.stringify(scene) + ');(' + topicFixture.toString() + ')();' });
      await page.goto(base);

      const picker = page.locator('.topic-chip select');
      const dialog = page.locator('.topic-manager');
      const textbox = dialog.getByRole('textbox');
      const save = dialog.locator('button[type=submit]');
      const waitForTopic = value => page.waitForFunction(expected =>
        document.querySelector('.topic-chip select')?.value === expected, value);
      await picker.selectOption('topic:Second topic');
      await waitForTopic('topic:Second topic');

      await picker.selectOption('new');
      await textbox.fill('Unsaved');
      await page.keyboard.press('Escape');
      await dialog.waitFor({ state: 'hidden' });
      assert(await picker.evaluate(element => element === document.activeElement));
      assert.equal(await page.evaluate(() => window.topicTest.calls.length), 1);

      await picker.selectOption('new');
      await textbox.fill('Second topic');
      await save.click();
      await dialog.getByRole('alert').waitFor();
      assert.equal(await textbox.inputValue(), 'Second topic');
      await textbox.fill('  Topic from homepage  ');
      await textbox.press('Enter');
      await dialog.waitFor({ state: 'hidden' });
      await waitForTopic('topic:Topic from homepage');

      await picker.selectOption('manage');
      const created = dialog.locator('li').filter({ hasText: 'Topic from homepage' });
      await created.locator('button').first().click();
      assert.equal(await textbox.inputValue(), 'Topic from homepage');
      await textbox.fill('Renamed');
      await page.evaluate(() => { window.topicTest.fail = true; });
      await save.click();
      await dialog.getByRole('alert').waitFor();
      assert.equal(await textbox.inputValue(), 'Renamed');
      await page.evaluate(() => { window.topicTest.fail = false; });
      await save.click();

      const renamed = dialog.locator('li').filter({ has: page.getByText('Renamed', { exact: true }) });
      await renamed.waitFor();
      await renamed.locator('button').last().click();
      const actions = dialog.locator('footer button');
      assert(await actions.first().evaluate(element => element === document.activeElement));
      await actions.first().click();
      await renamed.waitFor();
      await renamed.locator('button').last().click();
      await actions.last().click();
      await renamed.waitFor({ state: 'detached' });
      await page.keyboard.press('Escape');
      await waitForTopic('none');
      assert.equal(await picker.locator('option[value="topic:Renamed"]').count(), 0);
      assert(await picker.evaluate(element => element === document.activeElement));

      const geometry = await page.evaluate(() => {
        const bar = document.querySelector('.inbox-toolbar');
        return { overflow: document.documentElement.scrollWidth > innerWidth || bar.scrollWidth > bar.clientWidth };
      });
      assert(!geometry.overflow);
      assert.deepEqual(errors, []);
      await picker.selectOption('manage');
      await dialog.waitFor();
      await page.screenshot({ path: output + '/' + scene.language + '-' + scene.theme + '.png' });
      report.scenes.push({ ...scene, result: 'PASS' });
      await page.close();
    }
    assert.equal(report.external, 0);
    report.result = 'PASS';
  } catch (error) {
    report.result = 'FAIL';
    report.error = String(error);
    report.stack = error.stack;
    process.exitCode = 1;
  } finally {
    await browser.close();
    fs.writeFileSync(output + '/ui-report.json', JSON.stringify(report, null, 2) + '\n');
    console.log(JSON.stringify(report));
  }
})();
