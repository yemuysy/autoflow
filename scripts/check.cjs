const fs=require('node:fs'), assert=require('node:assert/strict'),vm=require('node:vm');
const read=f=>fs.readFileSync(f,'utf8');
const v=JSON.parse(read('tauri.conf.json')).version;
assert.equal(read('Cargo.toml').match(/^version\s*=\s*"([^"]+)/m)[1],v);
const js=read(fs.existsSync('ui/app.js')?'ui/app.js':'ui/main.js');
const versionStrings=js.split('if(!window.__TAURI__?.core?.invoke)return;').pop().split('const zh=')[0];
const dict=vm.runInNewContext(versionStrings+'\nmessages');
assert.ok(Object.keys(dict).length>=10);
for(const pair of Object.values(dict))assert.ok(pair.length===2 && pair.every(v=>v.trim()));
for(const [doc,locale] of [['README.md','en'],['README.zh-CN.md','zh-CN']]){
 const refs=[...read(doc).matchAll(/!\[([^\]]+)\]\((docs\/screenshots\/[^)]+)\)/g)];
 assert.ok(new Set(refs.map(m=>m[2])).size>=2,doc);
 for(const [,alt,path] of refs){
   assert.ok(alt && path.startsWith('docs/screenshots/'+locale+'/'));
   const b=fs.readFileSync(path);
   assert.ok(b.subarray(1,4).toString()==='PNG' && b.length>5000);
 }
}
console.log('Ready / 检查通过',v);
