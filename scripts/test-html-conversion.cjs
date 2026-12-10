const assert=require('node:assert/strict'),fs=require('node:fs');
const {chromium}=require('../apps/desktop/node_modules/playwright');
(async()=>{
 const report={timestamp:new Date().toISOString(),machine:process.env.COMPUTERNAME,scope:'Synthetic HTML in a separate headless Chromium profile; no user browser, clipboard or capture database',checks:[],externalRequests:[]};
 const browser=await chromium.launch({headless:true,channel:"msedge"});
 try{
  const page=await browser.newPage();
  await page.route('**/*',route=>{const u=new URL(route.request().url());if(u.hostname==='127.0.0.1'&&u.port==='4173')return route.continue();report.externalRequests.push(u.origin);return route.abort()});
  await page.goto('http://127.0.0.1:4173/');
  await page.evaluate(async()=>{window.htmlTest=await import('/src/lib/html.ts')});
  const convert=(html,base='https://example.test/folder/page')=>page.evaluate(({html,base})=>window.htmlTest.convertHtml(html,base),{html,base});
  const check=(name)=>report.checks.push({name,passed:true});
  assert.equal(await convert('<h2>中文标题</h2><p>正文<strong>重点</strong>与<em>说明</em>。</p>'),'## 中文标题\n\n正文**重点**与_说明_。');check('Chinese headings and emphasis survive');
  const table=await convert('<table><thead><tr><th>项目</th><th>数量</th></tr></thead><tbody><tr><td>苹果</td><td>2</td></tr><tr><td>梨</td><td>3</td></tr></tbody></table>');
  assert.match(table,/\| 项目 \| 数量 \|/);assert.match(table,/\| 苹果 \| 2 \|/);assert.match(table,/\| 梨 \| 3 \|/);check('Header and multiple rows remain a GFM table');
  assert.match(await convert('<ul><li>一</li><li>二</li></ul>'),/\*\s+一[\s\S]*\*\s+二/);check('List items remain separate');
  assert.match(await convert('<pre><code>const a = "中文";\nnext();</code></pre>'),/```[\s\S]*const a = "中文";\nnext\(\);[\s\S]*```/);check('Code preserves literal content and line breaks');
  assert.match(await convert('<a href="../a?q=中文">链接</a>'),/https:\/\/example\.test\/a\?q=/);check('Relative links resolve against source URL');
  assert.equal(await convert('<a href="javascript:alert(1)">脚本</a><a href="data:text/html,attack">数据</a><a href="file:///C:/secret">文件</a>'),'脚本数据文件');check('Script, data and file link destinations are removed');
  assert.equal(await convert('<a href="&#106;avascript:alert(1)">编码</a>'),'编码');check('Encoded unsafe scheme is rejected after HTML parsing');
  assert.equal(await convert('<p onClick="window.HTML_EXECUTED=1" style="background:url(https://network.invalid/css)">保留</p><script>window.HTML_EXECUTED=1</script><iframe src="https://network.invalid/frame"></iframe><object data="https://network.invalid/obj"></object><link rel="stylesheet" href="https://network.invalid/style"><meta http-equiv="refresh" content="0;url=https://network.invalid/refresh">'),'保留');check('Executable and embedded elements are discarded');
  const image=await convert('<img src="../image.png" srcset="https://network.invalid/2x 2x" onerror="window.HTML_EXECUTED=1" alt="图[一]">');
  assert.equal(image,'![图\\[一\\]](<https://example.test/image.png>)');check('Image is a resolved Markdown reference with escaped alt text');
  assert.equal(await convert('<img src="javascript:attack()" alt="描述">'),'描述');check('Unsafe image falls back to description');
  await convert('<svg><image href="https://network.invalid/svg"></image></svg><input type="image" src="https://network.invalid/input"><img src="https://network.invalid/img"><video poster="https://network.invalid/poster"></video>');
  assert.equal(await page.evaluate(()=>window.HTML_EXECUTED),undefined);check('HTML does not execute in the live page');
  const imageSource=async(html,base)=>page.evaluate(({html,base})=>window.htmlTest.getImageSourceUrl(html,base),{html,base});
  assert.equal(await imageSource('<img src="/asset.png">','https://example.test/a'),'https://example.test/asset.png');
  assert.equal(await imageSource('<img src="file:///C:/secret">','https://example.test/a'),null);check('Image-source lookup allows only HTTP and HTTPS');
  await page.waitForTimeout(250);assert.deepEqual(report.externalRequests,[]);check('Conversion and image lookup issue zero external requests');
  report.passed=true;
 }catch(error){report.passed=false;report.error=String(error);process.exitCode=1}
 finally{await browser.close();fs.writeFileSync(process.env.RESERVOIR_HTML_REPORT||`docs/evidence/m2-html-conversion-${process.env.COMPUTERNAME||'unknown'}.json`,JSON.stringify(report,null,2)+'\n');console.log(JSON.stringify(report,null,2))}
})().catch(error=>{console.error(error.message);process.exitCode=1});
