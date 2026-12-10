const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const TurndownService = require('turndown');
const { gfm } = require('turndown-plugin-gfm');
const converter = new TurndownService();
converter.use(gfm);
const fixtures = path.resolve(__dirname, '../html-probe/fixtures');
const evidence = path.resolve(__dirname, '../../docs/evidence');

function convert(name) {
  const md = converter.turndown(fs.readFileSync(path.join(fixtures, name + '.html'), 'utf8'));
  fs.writeFileSync(path.join(evidence, `fallback-${name}.md`), md + '\n');
  return md;
}

test('real table retains body row headers and every cell value', () => {
  const md = convert('public-table');
  for (const value of ['Person', 'Most interest in', 'Age', 'Chris', 'Dennis', 'Sarah', 'Karen',
                       'HTML tables', 'Web accessibility', 'JavaScript frameworks', 'Web performance',
                       '22', '45', '29', '36', 'Average age', '33']) {
    assert.ok(md.includes(value), `Missing ${value}: ${md}`);
  }
  assert.ok(md.split('\n').some(line => line.includes('|') && line.includes('---')));
});

test('real nested list retains all item text and nesting', () => {
  const md = convert('public-ul');
  for (const value of ['Milk', 'Cheese', 'Blue cheese', 'Feta']) assert.ok(md.includes(value));
  assert.match(md, /^\s{2,}[*-]\s+Blue cheese/m);
});

test('real image retains alt text and image destination', () => {
  const md = convert('public-img');
  assert.ok(md.includes('![Grapefruit slice atop a pile of other slices]'));
  assert.ok(md.includes('/shared-assets/images/examples/grapefruit-slice.jpg'));
});

test('links and synthetic image survive', () => {
  const md = convert('list');
  assert.ok(md.includes('[Source](https://example.invalid/source)'));
  assert.ok(md.includes('![Diagram](https://example.invalid/diagram.png)'));
});

test('Unicode, emphasis, and inline code survive', () => {
  const md = convert('mixed');
  assert.ok(md.includes('中文备注'));
  assert.match(md, /\*\*Keep original\*\*/);
  assert.ok(md.includes('`capture()`'));
});
