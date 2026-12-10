const fs=require('node:fs'),path=require('node:path'),crypto=require('node:crypto'),{execFileSync}=require('node:child_process');
const root=path.resolve(__dirname,'..'),out=path.join(root,'apps/desktop/src/assets');
if(!process.env.npm_execpath)throw Error('Use pnpm run notices');
function run(exe,args){return execFileSync(exe,args,{cwd:root,encoding:'utf8',maxBuffer:64*1024*1024,windowsHide:true})}
const components=new Map(),seen=new Set();
const supplements=JSON.parse(fs.readFileSync(path.join(root,'licenses/third-party/sources.json'),'utf8')); 
function add(name,version,license,dir,kind,explicit){
 const files=[];
 for(const entry of fs.readdirSync(dir,{withFileTypes:true})){
  if(/^(licen[sc]e|copying|notice|unlicense)([.\-_]|$)/i.test(entry.name)){
   if(entry.isFile())files.push(path.join(dir,entry.name));
   else if(entry.isDirectory())for(const child of fs.readdirSync(path.join(dir,entry.name),{withFileTypes:true}))if(child.isFile())files.push(path.join(dir,entry.name,child.name));
  }
 }
 if(explicit){const full=path.resolve(dir,explicit);if(full.startsWith(path.resolve(dir)+path.sep)&&fs.existsSync(full)&&fs.statSync(full).isFile())files.push(full)}
 const texts=[...new Set(files)].sort().map(file=>({name:path.relative(dir,file).replaceAll('\\','/'),text:fs.readFileSync(file,'utf8').replace(/^\uFEFF/,'').trim()})).filter(f=>f.text);
 for(const item of supplements[name+'@'+version]||[]){const file=path.resolve(root,item.file);if(!file.startsWith(path.join(root,'licenses')+path.sep))throw Error('Invalid license supplement path');const raw=fs.readFileSync(file);if(crypto.createHash('sha256').update(raw).digest('hex')!==item.sha256)throw Error('License supplement changed');texts.push({name:item.file+' (source: '+item.source+')',text:raw.toString('utf8').trim()});}
 components.set(kind+':'+name+'@'+version,{name,version,license,kind,texts});
}
const graph=JSON.parse(run(process.execPath,[process.env.npm_execpath,'list','--recursive','--prod','--depth','Infinity','--json']));
function visit(node){if(!node.path||!fs.existsSync(node.path))return;const dir=fs.realpathSync(node.path);if(seen.has(dir))return;seen.add(dir);const pkg=JSON.parse(fs.readFileSync(path.join(dir,'package.json'),'utf8'));if(!pkg.private)add(pkg.name,pkg.version,pkg.license||'UNSPECIFIED',dir,'frontend-runtime');for(const section of ['dependencies','optionalDependencies'])for(const child of Object.values(node[section]||{}))visit(child)}
for(const project of graph)for(const section of ['dependencies','optionalDependencies'])for(const child of Object.values(project[section]||{}))visit(child);
const meta=JSON.parse(run('cargo',['metadata','--format-version','1','--locked','--offline','--filter-platform','x86_64-pc-windows-msvc']));
for(const pkg of meta.packages)if(!meta.workspace_members.includes(pkg.id))add(pkg.name,pkg.version,pkg.license||'UNSPECIFIED',path.dirname(pkg.manifest_path),'rust-runtime-and-build',pkg.license_file);
const stub=fs.readFileSync(path.join(root,'licenses/installer/NSIS-3.11-STUB-ZLIB.txt'),'utf8');components.set('installer-stub:NSIS@3.11',{name:'NSIS',version:'3.11',license:'Zlib',kind:'installer-stub',texts:[{name:'NSIS-3.11-STUB-ZLIB.txt',text:stub}]});
const templateLicense=fs.readFileSync(path.join(root,'licenses/installer/TAURI-NSIS-TEMPLATE-MIT.txt'),'utf8');components.set('installer-template:tauri-nsis-template@2.12.2',{name:'tauri-nsis-template',version:'2.12.2',license:'MIT',kind:'installer-template',texts:[{name:'TAURI-NSIS-TEMPLATE-MIT.txt (source: tauri-apps/tauri, tauri-cli-v2.12.2)',text:templateLicense}]});
const all=[...components.values()].sort((a,b)=>(a.kind+a.name+a.version).localeCompare(b.kind+b.name+b.version));
const missing=all.filter(p=>!p.texts.length||p.license==='UNSPECIFIED').map(({name,version,license,kind})=>({name,version,license,kind}));
fs.mkdirSync(out,{recursive:true});fs.mkdirSync(path.join(root,'artifacts'),{recursive:true});
fs.writeFileSync(path.join(root,'artifacts/notices-inventory.json'),JSON.stringify({packages:all.length,missing},null,2));
if(missing.length){console.log(JSON.stringify({packages:all.length,missing},null,2));throw Error('License text/inventory incomplete; do not ship')}
let text='Runnel third-party licenses and notices\n\nGenerated from installed locked dependencies for Windows x64. Frontend runtime packages and Rust runtime/build packages are included. Build-only entries do not imply that their source is distributed in the executable. Full applicable license and notice texts follow. Microsoft WebView2 is a separately licensed runtime; its installer is governed by Microsoft terms. NSIS is an installer build tool; its installer stub license is included in the installer build evidence.\n';
for(const pkg of all){text+='\n'+'='.repeat(78)+'\n'+pkg.name+' '+pkg.version+' ['+pkg.kind+']\nDeclared license: '+pkg.license+'\nSource: '+(pkg.kind.startsWith('rust')?'https://crates.io/crates/'+pkg.name+'/'+pkg.version+'/download':pkg.kind==='installer-template'?'https://github.com/tauri-apps/tauri/tree/tauri-cli-v2.12.2/crates/tauri-bundler/src/bundle/windows/nsis':pkg.kind==='installer-stub'?'https://github.com/tauri-apps/binary-releases/releases/download/nsis-3.11/nsis-3.11.zip':'https://www.npmjs.com/package/'+pkg.name+'/v/'+pkg.version)+'\n';for(const file of pkg.texts)text+='\n--- '+file.name+' ---\n'+file.text+'\n'}
fs.writeFileSync(path.join(out,'THIRD_PARTY_NOTICES.txt'),text);
const inventory=all.map(({texts,...pkg})=>({...pkg,files:texts.map(f=>({name:f.name,sha256:crypto.createHash('sha256').update(f.text).digest('hex')}))}));
fs.writeFileSync(path.join(out,'third-party-inventory.json'),JSON.stringify({target:'x86_64-pc-windows-msvc',packages:inventory},null,2)+'\n');
console.log(JSON.stringify({packages:all.length,bytes:Buffer.byteLength(text),missing:0}));
