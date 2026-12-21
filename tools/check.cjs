// Проверка материалов планирования. Не требует установки npm-зависимостей.
const fs = require('node:fs');
const path = require('node:path');
const assert = require('node:assert/strict');
process.chdir(path.join(__dirname, '..'));
const read = f => fs.readFileSync(f,'utf8').replace(/^\uFEFF/,'').replace(/\r/g,'').trim();
const rows = f => read(f).split('\n').slice(1).map(l => l.slice(1,-1).split('";"').map(s=>s.replaceAll('""','"')));
const tasks = rows('docs/backlog.csv');
const order = new Set();
const plan = read('docs/10-roadmap.md');
let low=0, high=0;
for(const [id,phase,name,dependencies,role,lo,hi,expected] of tasks){
  assert.match(id,/^P\d\.\d\d$/);
  assert(!order.has(id),id);
  const deps=dependencies ? dependencies.split(', ') : [];
  for(const d of deps) assert(order.has(d),id+' требует '+d);
  assert(+lo>0 && +hi>=+lo,id);
  const signature=['**'+id+'** '+(deps.length?'после '+dependencies:'старт'),name,expected,role+' '+lo+'–'+hi].join(' | ');
  assert(plan.includes(signature) && plan.includes(phase),id+' расходится с Markdown');
  order.add(id);low+=+lo;high+=+hi;
}
assert.equal(plan.match(/\*\*P\d\.\d\d\*\*/g).length,tasks.length);
assert(plan.includes('**'+low+'–'+high+'**'));
for(let i=0;i<10;i++){
  const group=tasks.filter(t=>t[0].startsWith('P'+i+'.'));
  const sum=index=>group.reduce((v,t)=>v+Number(t[index]),0);
  assert(plan.includes('| P'+i+' | '+group[0][1]+' | '+group.length+' | '+sum(5)+'–'+sum(6)+' |'));
}
const stand=rows('assets/eskd/standards.csv');
assert.equal(new Set(stand.map(s=>s[0])).size,19);
for(const [name,,,,,url] of stand)assert(read('docs/06-eskd.md').includes('['+name+']('+url+')'),name);
const matrix=rows('tests/acceptance/matrix.csv');
assert.equal(new Set(matrix.map(t=>t[0]+t[1])).size,48);
for(const [id] of matrix)assert(read('docs/11-acceptance.md').includes('| '+id+' |'));
const fixture=JSON.parse(read('tests/fixtures/plate.json'));
for(const c of fixture.cases){
  const v=(fixture.height*c.width-2*Math.PI*(fixture.diameter/2)**2)*fixture.thickness;
  assert(Math.abs(v-c.volume)<fixture.volumeTolerance);
  assert.equal(c.axisDistance,c.width-2*fixture.inset);
}
const proposal=JSON.parse(read('examples/change-width.json'));
assert.equal(proposal.changes[0].value,fixture.cases[1].width);
assert(read('docs/04-data.md').includes(JSON.stringify(proposal,null,2)));
let links=0;
for(const dir of ['apps','assets','crates','docs','packaging','tests','.']){
  const files=dir==='.'?['README.md']:fs.readdirSync(dir,{recursive:true}).map(f=>path.join(dir,f));
  for (const f of files.filter(f=>f.endsWith('.md') && !f.split(path.sep).includes('target'))){
    const src=read(f);
    for(const [,url] of src.matchAll(/\]\(([^)]+)\)/g)){
      if(!url.startsWith('https://')) assert(fs.existsSync(path.resolve(path.dirname(f),url)),f+' → '+url);
      links++;
    }
    for(const [id] of src.matchAll(/\bP\d\.\d\d\b/g)) assert(order.has(id),f+' → '+id);
    assert(!src.includes(String.fromCharCode(167)));
  }
}
console.log({tasks:tasks.length,low,high,standards:stand.length,checks:matrix.length,links,plate:'OK'});
