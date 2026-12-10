const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const ts = require("../apps/desktop/node_modules/typescript");
const source = fs.readFileSync("apps/desktop/src/lib/sourceTitle.ts", "utf8");
const result = ts.transpileModule(source, { compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 } });
const titleHelpers = {};
vm.runInNewContext(result.outputText, { exports: titleHelpers, require() { throw new Error("Unexpected runtime dependency"); } });
const cases = JSON.parse(fs.readFileSync("crates/core/tests/fixtures/browser-title-cases.json", "utf8"));
for (const item of cases) {
  const cleaned = titleHelpers.sourceTitle({app:item.app,title:item.title});
  assert.equal(cleaned,item.expected,`${item.app}: ${item.title}`);
  assert.equal(titleHelpers.sourceTitle({app:item.app,title:cleaned}),cleaned);
}
const batchCases = [
  ["Article 和另外 8 个页面", "Article"],
  ["Article and 1 more page - Google Chrome", "Article"],
  ["Article 和另外２１个页面 - Microsoft Edge", "Article"],
  ["Article 和另外 8 个页面的说明", "Article 和另外 8 个页面的说明"],
  ["Article (2026)", "Article (2026)"],
  ["Article - Google Chrome", "Article - Google Chrome"],
  ["Article - Work", "Article - Work"],
  ["(大笑)Article 和另外 8 个页面", "Article"],
];
for (const [value,expected] of batchCases) assert.equal(titleHelpers.batchTitle(value),expected);
assert.equal(titleHelpers.sourceTitle({app:"notes.exe",title:"(大笑)Article 和另外 8 个页面"}),"(大笑)Article 和另外 8 个页面");
console.log(JSON.stringify({passed:true,sharedSourceCases:cases.length,batchCases:batchCases.length,nonBrowserPreservation:true,scope:"Actual frontend title helper; shared Rust fixtures; no browser/app/data/clipboard/network access"}));
